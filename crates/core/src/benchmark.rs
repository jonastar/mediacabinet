//! Measuring how fast this server converts video (docs/transcoding.md): the
//! real ffmpeg command for each quality preset, on a file from the library of
//! each kind (4K or 1080p, HDR or not), as a multiple of real time.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use sqlx::SqlitePool;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use utoipa::ToSchema;

use crate::playback::{
    self, Accel, AudioPlan, AudioQuality, Decision, Mode, PRESETS, Preset, Speeds, Version,
    VideoPlan,
};
use crate::tasks::{Ended, Finished, Handle};

/// Seconds of video converted per measurement.
const SAMPLE_SECONDS: u32 = 12;
/// A measurement stops after this long, whatever it got to.
const RUN_LIMIT: Duration = Duration::from_secs(45);

/// The ladder streams start down and its fingerprint, as they are now: they
/// change when the hardware is picked again in Manage.
pub type Current = Arc<dyn Fn() -> (Vec<Accel>, String) + Send + Sync>;

/// What measuring needs: ffmpeg as playback runs it.
#[derive(Clone)]
pub struct Benchmarker {
    pub ffmpeg: PathBuf,
    /// As playback tries them, the first that works being measured, and what
    /// the speeds are stored under; see `fingerprint`.
    pub current: Current,
    /// Scratch space for the stream it writes.
    pub dir: PathBuf,
}

/// ffmpeg's version, the encoder, the tone mapper and where decoding happens:
/// when any of them changes, the speeds measured before are stale.
pub async fn fingerprint(ffmpeg: &std::path::Path, accel: &Accel) -> String {
    let version = Command::new(ffmpeg)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .await
        .ok()
        .and_then(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .map(String::from)
        })
        .unwrap_or_else(|| "ffmpeg unknown".into());
    format!("{version} · {}", accel.describe())
}

/// The speeds measured with `fingerprint`.
pub async fn load(pool: &SqlitePool, fingerprint: &str) -> Result<Speeds, sqlx::Error> {
    let rows: Vec<(String, String, f64)> =
        sqlx::query_as("SELECT class, preset, speed FROM transcode_speed WHERE fingerprint = ?")
            .bind(fingerprint)
            .fetch_all(pool)
            .await?;
    let mut speeds = Speeds::default();
    for (class, preset, speed) in rows {
        speeds.insert(&class, &preset, speed);
    }
    Ok(speeds)
}

/// A measured speed, for Manage.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Measurement {
    /// `2160p_hdr`, `2160p`, `1080p_hdr` or `1080p`.
    pub class: String,
    /// `4K HDR`, `1080p`.
    pub class_name: String,
    pub preset: String,
    /// `1080p · 8 Mbps`.
    pub preset_label: String,
    /// A multiple of real time.
    pub speed: f64,
    /// At least `SUSTAINED_SPEED`: offered in the player.
    pub sustained: bool,
    /// Measured with this ffmpeg, encoder and tone mapper.
    pub current: bool,
    pub file_name: Option<String>,
    pub measured_at: i64,
}

/// Everything measured, best preset first within each kind of file.
pub async fn measurements(
    pool: &SqlitePool,
    fingerprint: &str,
) -> Result<Vec<Measurement>, sqlx::Error> {
    type Row = (String, String, f64, String, Option<String>, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT t.class, t.preset, t.speed, t.fingerprint, f.relative_path, t.measured_at
         FROM transcode_speed t LEFT JOIN media_file f ON f.id = t.file_id
         ORDER BY t.class DESC",
    )
    .fetch_all(pool)
    .await?;
    let mut out: Vec<Measurement> = rows
        .into_iter()
        .filter_map(|(class, preset, speed, print, path, measured_at)| {
            let p = PRESETS.iter().find(|p| p.id == preset)?;
            Some(Measurement {
                class_name: playback::class_name(&class),
                class,
                preset_label: p.label(),
                preset,
                speed,
                sustained: speed >= playback::SUSTAINED_SPEED,
                current: print == fingerprint,
                file_name: path.map(|p| {
                    std::path::Path::new(&p)
                        .file_name()
                        .map_or(p.clone(), |n| n.to_string_lossy().into_owned())
                }),
                measured_at,
            })
        })
        .collect();
    let rank = |id: &str| PRESETS.iter().position(|p| p.id == id);
    out.sort_by(|a, b| {
        class_rank(&a.class)
            .cmp(&class_rank(&b.class))
            .then(rank(&a.preset).cmp(&rank(&b.preset)))
    });
    Ok(out)
}

fn class_rank(class: &str) -> usize {
    ["2160p_hdr", "2160p", "1080p_hdr", "1080p"]
        .iter()
        .position(|c| *c == class)
        .unwrap_or(usize::MAX)
}

/// A file of each kind in the library, the longest of each: most likely a film,
/// and with room to start away from the opening titles.
async fn samples(pool: &SqlitePool) -> Result<Vec<(String, i64)>, sqlx::Error> {
    type Row = (i64, Option<i64>, Option<i64>, Option<String>, f64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT f.id, s.width, s.height, s.hdr_format, f.duration_seconds
         FROM media_file f
         JOIN library_root r ON r.id = f.root_id
         JOIN media_stream s ON s.file_id = f.id AND s.kind = 'video'
         WHERE f.status = 'present' AND r.offline_since IS NULL
           AND f.duration_seconds >= 15
           AND EXISTS (SELECT 1 FROM file_link l WHERE l.file_id = f.id)
         ORDER BY f.duration_seconds DESC, f.id",
    )
    .fetch_all(pool)
    .await?;
    let mut out: Vec<(String, i64)> = Vec::new();
    for (id, width, height, hdr, _) in rows {
        let Some(class) = playback::source_class(width, height, hdr.is_some()) else {
            continue;
        };
        if !out.iter().any(|(c, _)| *c == class) {
            out.push((class, id));
        }
    }
    out.sort_by_key(|(class, _)| class_rank(class));
    Ok(out)
}

/// The kinds of file in the library with nothing measured for them yet.
pub async fn unmeasured(pool: &SqlitePool, fingerprint: &str) -> Result<Vec<String>, sqlx::Error> {
    let speeds = load(pool, fingerprint).await?;
    Ok(samples(pool)
        .await?
        .into_iter()
        .map(|(class, _)| class)
        .filter(|class| !speeds.knows(class))
        .collect())
}

/// The presets worth measuring on `version`: the one its original converts at,
/// and each it can be converted down to.
fn presets_for(version: &Version) -> Vec<&'static Preset> {
    let own = version.own_preset();
    PRESETS
        .iter()
        .filter(|p| *p == own || version.exceeds(p) || version.reduced_by(p))
        .collect()
}

pub(crate) async fn run_task(task: &Handle) -> Result<Finished, sqlx::Error> {
    let Some(bench) = task.services().benchmarker.as_ref() else {
        return Ok(Finished {
            state: Ended::Failed,
            outcome: None,
            error: Some("Transcoding isn't set up.".into()),
        });
    };
    let pool = task.pool();
    let mut plan = Vec::new();
    for (class, file_id) in samples(pool).await? {
        if let Some(version) = playback::version_of_file(pool, file_id).await? {
            for preset in presets_for(&version) {
                plan.push((class.clone(), version.clone(), preset));
            }
        }
    }
    tracing::info!(runs = plan.len(), "measuring transcoding");
    task.progress(|p| {
        p.phase = "measuring";
        p.done = 0;
        p.total = plan.len();
    });

    let mut results = Vec::new();
    let mut problems = Vec::new();
    let mut cancelled = false;
    let (ladder, fingerprint) = (bench.current)();
    for (done, (class, version, preset)) in plan.into_iter().enumerate() {
        task.wait_for_playback().await;
        task.progress(|p| p.phase = "measuring");
        if task.cancelled() {
            cancelled = true;
            break;
        }
        match measure(bench, &ladder, &version, preset).await {
            Ok(speed) => {
                tracing::info!(class, preset = preset.id, speed, "measured");
                sqlx::query(
                    "INSERT INTO transcode_speed (class, preset, speed, fingerprint, file_id, measured_at)
                     VALUES (?, ?, ?, ?, ?, unixepoch())
                     ON CONFLICT (class, preset) DO UPDATE SET speed = excluded.speed,
                         fingerprint = excluded.fingerprint, file_id = excluded.file_id,
                         measured_at = excluded.measured_at",
                )
                .bind(&class)
                .bind(preset.id)
                .bind(speed)
                .bind(&fingerprint)
                .bind(version.file_id)
                .execute(pool)
                .await?;
                results.push(json!({ "class": class, "preset": preset.id, "speed": speed }));
            }
            Err(e) => {
                tracing::warn!(class, preset = preset.id, error = %e, "couldn't measure");
                problems.push(format!(
                    "{} to {}: {e}",
                    playback::class_name(&class),
                    preset.label()
                ));
            }
        }
        task.progress(|p| p.done = done + 1);
    }
    let _ = tokio::fs::remove_dir_all(&bench.dir).await;
    Ok(Finished {
        state: if cancelled {
            Ended::Cancelled
        } else if results.is_empty() && !problems.is_empty() {
            Ended::Failed
        } else {
            Ended::Ok
        },
        outcome: Some(json!({ "measured": results })),
        error: (!problems.is_empty()).then(|| problems.join("; ")),
    })
}

/// Measures `preset` on `version` as playback would convert it: with the first
/// of the ladder that works.
async fn measure(
    bench: &Benchmarker,
    ladder: &[Accel],
    version: &Version,
    preset: &'static Preset,
) -> Result<f64, String> {
    let mut failed = String::new();
    for accel in ladder {
        match measure_with(bench, version, preset, accel).await {
            Ok(speed) => return Ok(speed),
            Err(e) => {
                tracing::debug!(accel = accel.describe(), error = %e, "trying with less on the GPU");
                failed = e;
            }
        }
    }
    Err(failed)
}

/// Converts `SAMPLE_SECONDS` of `version` to `preset` with `accel`, from a
/// quarter of the way in, and returns how many seconds of video it made per
/// second, once it got going.
async fn measure_with(
    bench: &Benchmarker,
    version: &Version,
    preset: &'static Preset,
    accel: &Accel,
) -> Result<f64, String> {
    let duration = version.duration_seconds.unwrap_or(0.0);
    let start = (duration * 0.25).min((duration - SAMPLE_SECONDS as f64 - 1.0).max(0.0));
    let decision = Decision {
        mode: Mode::Transcode,
        video: VideoPlan::Encode {
            preset,
            // Any conversion of HDR to H.264 tone-maps.
            tonemap: version.hdr_format.is_some(),
            burn_subtitle: None,
        },
        audio: version.audio.first().map(|a| {
            let stereo = AudioPlan::Encode {
                codec: "aac",
                channels: 2,
                kbps: preset.audio_kbps,
            };
            (a.index, stereo)
        }),
        audio_quality: AudioQuality::Stereo,
        audio_qualities: Vec::new(),
        reasons: Vec::new(),
        quality: Some(preset),
    };
    let _ = tokio::fs::remove_dir_all(&bench.dir).await;
    tokio::fs::create_dir_all(&bench.dir)
        .await
        .map_err(|e| format!("can't create {}: {e}", bench.dir.display()))?;
    let mut args = playback::hls_args(
        version,
        &decision,
        playback::Start::From(start),
        &bench.dir,
        accel,
    );
    // Only so much of the input, and progress on stdout.
    let input = args.iter().position(|a| a == "-i").unwrap_or(0);
    args.splice(input..input, ["-t".to_string(), SAMPLE_SECONDS.to_string()]);
    args.splice(
        0..0,
        ["-progress", "pipe:1", "-stats_period", "0.25"].map(String::from),
    );

    let started = Instant::now();
    let mut child = Command::new(&bench.ffmpeg)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("can't run ffmpeg: {e}"))?;
    let stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let errors = tokio::spawn(async move {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text).await;
        text
    });

    // (wall clock, seconds of video made), first and last once it's going.
    let mut first: Option<(Instant, f64)> = None;
    let mut last: Option<(Instant, f64)> = None;
    let mut lines = BufReader::new(stdout).lines();
    let read = async {
        while let Ok(Some(line)) = lines.next_line().await {
            let Some(us) = line.strip_prefix("out_time_us=") else {
                continue;
            };
            let Ok(us) = us.trim().parse::<i64>() else {
                continue;
            };
            let at = (Instant::now(), us.max(0) as f64 / 1_000_000.0);
            if at.1 > 0.0 && first.is_none() {
                first = Some(at);
            }
            last = Some(at);
        }
    };
    let finished = tokio::time::timeout(RUN_LIMIT, read).await.is_ok();
    if !finished {
        let _ = child.start_kill();
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    let errors = errors.await.unwrap_or_default();
    if finished && !status.success() {
        let error = errors
            .trim()
            .lines()
            .last()
            .unwrap_or("ffmpeg failed")
            .to_string();
        return Err(error);
    }
    match (first, last) {
        (Some((t0, v0)), Some((t1, v1))) if v1 > v0 && t1 > t0 => {
            Ok((v1 - v0) / (t1 - t0).as_secs_f64())
        }
        // Too slow to get past the first second of video in the time allowed.
        _ if !finished => Ok(0.0),
        // Done before a second report: its whole run, starting up included.
        (_, Some((t1, v1))) if v1 > 0.0 => Ok(v1 / (t1 - started).as_secs_f64().max(f64::EPSILON)),
        _ => Err("ffmpeg reported no progress".into()),
    }
}
