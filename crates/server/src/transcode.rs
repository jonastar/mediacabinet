//! HLS sessions: one ffmpeg per playback that isn't direct, writing segments
//! into its own folder under the data directory.
//!
//! ffmpeg runs ahead of the player but not too far: it's paused (SIGSTOP) once
//! it's about three minutes ahead of the last segment asked for, and continued when
//! the player gets within a minute and a half. Windows has no SIGSTOP, so there it
//! runs on to the end of the file. A session nobody has asked
//! anything of for a minute is stopped and its folder removed.
//!
//! ffmpeg reports its progress on stdout (`-progress`), for the player's stats.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use cabinet_core::playback::{self, Accel, Decision, HwAccel, Tonemapper, Version, VideoPlan};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use utoipa::ToSchema;

const IDLE: Duration = Duration::from_secs(60);
const PAUSE_AHEAD: usize = 45;
const RESUME_AHEAD: usize = 22;

struct Session {
    user: i64,
    item: i64,
    child: Child,
    dir: PathBuf,
    last_access: Instant,
    /// The highest segment the player has asked for.
    requested: usize,
    paused: bool,
    /// Has its first segment. Sessions still starting aren't stopped by a newer
    /// start: two can race (the later request can arrive first), and the
    /// player stops the one it doesn't use.
    ready: bool,
    started: Instant,
    /// How long ffmpeg took to write its first segment.
    ready_after: Option<Duration>,
    /// The program and its arguments.
    command: Vec<String>,
    progress: Arc<Mutex<Progress>>,
}

/// What ffmpeg last reported, from its `-progress` blocks.
#[derive(Debug, Default, Clone, PartialEq)]
struct Progress {
    fps: Option<f64>,
    speed: Option<f64>,
    /// How much of the stream is written, from the stream's time 0.
    out_seconds: f64,
    finished: bool,
}

impl Progress {
    /// Takes in one `key=value` line.
    fn read(&mut self, line: &str) {
        let Some((key, value)) = line.trim().split_once('=') else {
            return;
        };
        let value = value.trim();
        match key {
            "fps" => self.fps = value.parse().ok(),
            "speed" => self.speed = value.trim_end_matches('x').parse().ok(),
            "out_time_us" => {
                if let Ok(us) = value.parse::<i64>() {
                    self.out_seconds = us.max(0) as f64 / 1_000_000.0;
                }
            }
            "progress" => self.finished = value == "end",
            _ => {}
        }
    }
}

/// How an HLS session is doing on the server, for the player's stats.
#[derive(Debug, Serialize, ToSchema)]
pub struct StreamStats {
    /// ffmpeg's speed as a multiple of real time; above 1 keeps ahead.
    speed: Option<f64>,
    /// Frames written per second.
    fps: Option<f64>,
    /// The output's average bitrate so far, from the segments written, in kbit/s.
    bitrate_kbps: Option<f64>,
    /// How much of the stream is written, in the stream's time.
    converted_seconds: f64,
    segments_written: usize,
    /// The highest segment the player has asked for.
    segments_requested: usize,
    /// Paused for being far enough ahead of the player.
    throttled: bool,
    /// ffmpeg reached the end of the file.
    finished: bool,
    running_seconds: f64,
    /// How long ffmpeg took to write its first segment.
    first_segment_seconds: Option<f64>,
    /// The ffmpeg command line, for admins.
    command: Option<String>,
    /// The end of ffmpeg's error log, for admins.
    log: Option<String>,
}

/// The command as a shell would take it, an option and its value to a line,
/// and the output last on its own.
fn pretty_command(command: &[String]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut args = command.iter().map(|a| shell_quote(a)).peekable();
    if let Some(program) = args.next() {
        lines.push(program);
    }
    while let Some(arg) = args.next() {
        let is_option = arg.starts_with('-') && arg.len() > 1;
        let takes_value = args
            .peek()
            .is_some_and(|next| !next.starts_with('-') || next.parse::<f64>().is_ok());
        let line = match args.next_if(|_| is_option && takes_value) {
            Some(value) => format!("  {arg} {value}"),
            None => format!("  {arg}"),
        };
        lines.push(line);
    }
    lines.join(" \\\n")
}

/// Quotes an argument for a POSIX shell when it needs it.
fn shell_quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=+,@%".contains(c));
    if plain {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

#[derive(Clone)]
pub struct Transcoder {
    dir: PathBuf,
    ffmpeg: PathBuf,
    setup: Arc<RwLock<Arc<Setup>>>,
    /// Codecs the GPU failed to decode, so streams of them start without.
    no_gpu_decode: Arc<Mutex<HashSet<String>>>,
    sessions: Arc<Mutex<HashMap<String, Session>>>,
}

/// Pauses ffmpeg, and says whether it did.
#[cfg(unix)]
fn pause(child: &Child) -> bool {
    signal(child, libc::SIGSTOP)
}

#[cfg(not(unix))]
fn pause(_: &Child) -> bool {
    false
}

#[cfg(unix)]
fn resume(child: &Child) {
    signal(child, libc::SIGCONT);
}

#[cfg(not(unix))]
fn resume(_: &Child) {}

#[cfg(unix)]
fn signal(child: &Child, sig: i32) -> bool {
    let Some(pid) = child.id() else {
        return false;
    };
    // SAFETY: sending a signal to our own child process.
    unsafe { libc::kill(pid as i32, sig) == 0 }
}

fn segment_number(name: &str) -> Option<usize> {
    name.strip_prefix("seg")?.strip_suffix(".m4s")?.parse().ok()
}

/// The segments written so far and their total size.
fn segments_size(dir: &Path) -> (usize, u64) {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_str().and_then(segment_number).is_some())
                .fold((0, 0), |(n, bytes), e| {
                    (n + 1, bytes + e.metadata().map(|m| m.len()).unwrap_or(0))
                })
        })
        .unwrap_or((0, 0))
}

/// How long the segments in the playlist add up to; they aren't all the same length.
fn playlist_seconds(dir: &Path) -> f64 {
    let playlist = std::fs::read_to_string(dir.join("index.m3u8")).unwrap_or_default();
    playlist
        .lines()
        .filter_map(|line| line.strip_prefix("#EXTINF:"))
        .filter_map(|rest| rest.split(',').next()?.parse::<f64>().ok())
        .sum()
}

fn segments_written(dir: &Path) -> usize {
    segments_size(dir).0
}

/// Why a stream didn't start.
enum Failure {
    /// ffmpeg ended before its first segment: worth trying with less on the GPU.
    Exited(String),
    Other(String),
}

/// Runs an ffmpeg self-test; its log when it works, why when it doesn't.
async fn self_test(ffmpeg: &Path, args: Vec<String>) -> Result<String, String> {
    let out = Command::new(ffmpeg)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|e| format!("can't run ffmpeg: {e}"))?;
    let log = String::from_utf8_lossy(&out.stderr).into_owned();
    if out.status.success() {
        Ok(log)
    } else {
        let error = log
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        Err(error.trim().to_string())
    }
}

/// Codecs the GPU decodes into frames libplacebo takes, each tried on a moment
/// of video made here. One this ffmpeg can't make isn't tried, so isn't used.
async fn gpu_decodable(ffmpeg: &Path, scratch: &Path) -> Vec<String> {
    const SAMPLES: &[(&str, &[&str])] = &[
        ("h264", &["-c:v", "libx264", "-pix_fmt", "yuv420p"]),
        (
            "hevc",
            &[
                "-c:v",
                "libx265",
                "-pix_fmt",
                "yuv420p10le",
                "-x265-params",
                "log-level=error",
            ],
        ),
        ("av1", &["-c:v", "libsvtav1", "-pix_fmt", "yuv420p10le"]),
        ("vp9", &["-c:v", "libvpx-vp9", "-pix_fmt", "yuv420p10le"]),
    ];
    if tokio::fs::create_dir_all(scratch).await.is_err() {
        return Vec::new();
    }
    let quiet = ["-nostdin", "-hide_banner", "-loglevel", "error"].map(String::from);
    let mut out = Vec::new();
    for (codec, encode) in SAMPLES {
        let sample = scratch
            .join(format!("{codec}.mkv"))
            .to_string_lossy()
            .into_owned();
        let mut make = quiet.to_vec();
        make.extend(
            [
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=256x144:rate=10:duration=0.5",
            ]
            .map(String::from),
        );
        make.extend(encode.iter().map(|a| a.to_string()));
        make.push(sample.clone());
        if self_test(ffmpeg, make).await.is_err() {
            continue;
        }
        let mut decode = quiet.to_vec();
        decode.extend(
            [
                "-hwaccel",
                "vulkan",
                "-hwaccel_output_format",
                "vulkan",
                "-i",
            ]
            .map(String::from),
        );
        decode.push(sample);
        decode.extend(
            [
                "-vf",
                "libplacebo=format=yuv420p,hwdownload,format=yuv420p",
                "-f",
                "null",
                "-",
            ]
            .map(String::from),
        );
        // It reports a codec it can't decode on the GPU, rather than failing.
        if self_test(ffmpeg, decode)
            .await
            .is_ok_and(|log| log.trim().is_empty())
        {
            out.push(codec.to_string());
        }
    }
    let _ = tokio::fs::remove_dir_all(scratch).await;
    out
}

/// What's asked for, each part `None` for auto: found by trying each.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices {
    pub encoder: Option<HwAccel>,
    pub tonemapper: Option<Tonemapper>,
    /// Decode on the GPU the codecs it can, when tone mapping there.
    pub gpu_decode: bool,
}

/// `CABINET_HWACCEL` and `CABINET_TONEMAP` where set (`auto` included), which
/// win over what's picked in Manage.
#[derive(Debug, Clone, Default)]
pub struct EnvChoices {
    pub encoder: Option<Option<HwAccel>>,
    pub tonemapper: Option<Option<Tonemapper>>,
}

impl EnvChoices {
    pub fn from_env() -> Result<EnvChoices, String> {
        let set = |name| {
            std::env::var(name)
                .ok()
                .filter(|v: &String| !v.trim().is_empty())
        };
        let encoder = match set("CABINET_HWACCEL") {
            Some(v) if v.trim() == "auto" => Some(None),
            Some(v) => Some(Some(HwAccel::parse(&v).ok_or(
                "CABINET_HWACCEL must be auto, none, vaapi, vaapi:<device>, nvenc or qsv",
            )?)),
            None => None,
        };
        let tonemapper = match set("CABINET_TONEMAP") {
            Some(v) => Some(
                Tonemapper::parse(&v)
                    .ok_or("CABINET_TONEMAP must be auto, libplacebo, tonemapx or zscale")?,
            ),
            None => None,
        };
        Ok(EnvChoices {
            encoder,
            tonemapper,
        })
    }

    /// What applies: these where set, otherwise what's saved, which is auto
    /// when it's something this version doesn't know.
    pub fn choices(&self, saved: &cabinet_core::server_settings::Transcode) -> Choices {
        Choices {
            encoder: self
                .encoder
                .clone()
                .unwrap_or_else(|| saved.encoder.as_deref().and_then(HwAccel::parse)),
            tonemapper: self.tonemapper.unwrap_or_else(|| {
                saved
                    .tonemapper
                    .as_deref()
                    .and_then(Tonemapper::parse)
                    .flatten()
            }),
            gpu_decode: saved.gpu_decode,
        }
    }
}

/// What streams convert with: found by trying it, at startup and when the
/// choices change in Manage.
#[derive(Debug, Clone)]
pub struct Setup {
    pub choices: Choices,
    /// Most accelerated first; the next is tried when ffmpeg fails to start
    /// a stream with one.
    pub ladder: Vec<Accel>,
    /// The Vulkan GPU libplacebo runs on.
    pub gpu: Option<String>,
    /// What transcoding speeds are measured under.
    pub fingerprint: String,
}

impl Setup {
    /// What streams start with, all told.
    pub fn accel(&self) -> &Accel {
        &self.ladder[0]
    }
}

/// Finds what converts fastest here for `choices`. Each part asked for is
/// checked with a short self-test; one that fails falls back to the CPU, or
/// with `strict` (a choice made in Manage) is an error saying why.
pub async fn detect(
    ffmpeg: &Path,
    scratch: &Path,
    choices: &Choices,
    strict: bool,
) -> Result<Setup, String> {
    let encoder_auto = choices.encoder.is_none();
    let candidates = match &choices.encoder {
        Some(HwAccel::Software) => Vec::new(),
        Some(hw) => vec![hw.clone()],
        None => HwAccel::candidates(),
    };
    let mut chosen = HwAccel::Software;
    for hw in candidates {
        match self_test(ffmpeg, hw.test_args()).await {
            Ok(_) => {
                tracing::info!(encoder = hw.describe(), "hardware encoding works");
                chosen = hw;
                break;
            }
            Err(error) if encoder_auto => {
                tracing::debug!(encoder = hw.describe(), error, "no hardware encoding")
            }
            Err(error) if strict => {
                return Err(format!("{} doesn't work here: {error}", hw.describe()));
            }
            Err(error) => {
                tracing::warn!(
                    encoder = hw.describe(),
                    error,
                    "hardware encoding failed; encoding in software"
                )
            }
        }
    }

    // The CPU's tone mapper, for falling back to.
    let cpu = match self_test(ffmpeg, Tonemapper::Tonemapx.test_args()).await {
        Ok(_) => Tonemapper::Tonemapx,
        Err(_) => Tonemapper::Zscale,
    };
    let mut gpu = None;
    let tonemap = match choices.tonemapper {
        Some(Tonemapper::Zscale) => Tonemapper::Zscale,
        Some(Tonemapper::Tonemapx) => {
            if cpu != Tonemapper::Tonemapx {
                if strict {
                    return Err("This ffmpeg has no tonemapx: it's in jellyfin-ffmpeg, which the image and release archives ship.".into());
                }
                tracing::warn!("this ffmpeg has no tonemapx; tone mapping with zscale");
            }
            cpu
        }
        Some(Tonemapper::Libplacebo) | None => {
            let asked = choices.tonemapper.is_some();
            match self_test(ffmpeg, Tonemapper::Libplacebo.test_args()).await {
                Ok(log) => match playback::vulkan_device(&log) {
                    // A Vulkan emulated on the CPU is slower than the CPU's own.
                    Some((name, false)) if !asked => {
                        tracing::info!(device = name, "only a CPU Vulkan; tone mapping on the CPU");
                        cpu
                    }
                    device => {
                        gpu = device.map(|(name, _)| name);
                        tracing::info!(gpu, "tone mapping on the GPU with libplacebo");
                        Tonemapper::Libplacebo
                    }
                },
                Err(error) if asked && strict => {
                    return Err(format!("libplacebo doesn't work here: {error}"));
                }
                Err(error) => {
                    if asked {
                        tracing::warn!(error, "libplacebo doesn't work; tone mapping on the CPU");
                    }
                    cpu
                }
            }
        }
    };
    let gpu_decode = if tonemap == Tonemapper::Libplacebo && choices.gpu_decode {
        gpu_decodable(ffmpeg, scratch).await
    } else {
        Vec::new()
    };
    tracing::info!(tonemapper = tonemap.name(), ?gpu_decode, "tone mapping HDR");
    let best = Accel {
        encoder: chosen,
        tonemapper: tonemap,
        gpu_decode,
    };
    Ok(Setup {
        choices: choices.clone(),
        fingerprint: cabinet_core::benchmark::fingerprint(ffmpeg, &best).await,
        ladder: best.ladder(cpu),
        gpu,
    })
}

impl Transcoder {
    /// Clears what earlier runs left, and finds what converts fastest here for
    /// `choices`, falling back to the CPU for what doesn't work.
    pub async fn new(dir: PathBuf, ffmpeg: PathBuf, choices: Choices) -> Transcoder {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        let setup = detect(&ffmpeg, &dir.join("gpu-decode-test"), &choices, false)
            .await
            .expect("only strict detection fails");
        Transcoder {
            dir,
            ffmpeg,
            setup: Arc::new(RwLock::new(Arc::new(setup))),
            no_gpu_decode: Arc::default(),
            sessions: Arc::default(),
        }
    }

    /// Switches to `choices` if each part asked for passes its self-test;
    /// otherwise says why, and nothing changes. Streams already running keep
    /// what they started with.
    pub async fn reconfigure(&self, choices: Choices) -> Result<Arc<Setup>, String> {
        let setup = detect(
            &self.ffmpeg,
            &self.dir.join("gpu-decode-test"),
            &choices,
            true,
        )
        .await?;
        let setup = Arc::new(setup);
        *self.setup.write().unwrap() = setup.clone();
        self.no_gpu_decode.lock().unwrap().clear();
        Ok(setup)
    }

    /// What streams start with now.
    pub fn setup(&self) -> Arc<Setup> {
        self.setup.read().unwrap().clone()
    }

    /// Starts ffmpeg and waits for the first segment. Stops the user's earlier
    /// sessions of the same item that have started. When ffmpeg fails before
    /// its first segment, tries again with less on the GPU, down to all on the
    /// CPU. Returns the session ID and what it converts with.
    pub async fn start(
        &self,
        user: i64,
        item: i64,
        version: &Version,
        decision: &Decision,
        start: f64,
    ) -> Result<(String, Accel), String> {
        let old: Vec<String> = {
            let sessions = self.sessions.lock().unwrap();
            sessions
                .iter()
                .filter(|(_, s)| s.user == user && s.item == item && s.ready)
                .map(|(id, _)| id.clone())
                .collect()
        };
        for id in old {
            self.stop(user, &id).await;
        }

        // Copied video doesn't use the GPU, so there's nothing to fall back from.
        let encoding = matches!(decision.video, VideoPlan::Encode { .. });
        let codec = version.video_codec.clone().unwrap_or_default();
        let gpu_decode_ok = !self.no_gpu_decode.lock().unwrap().contains(&codec);
        let mut attempts: Vec<Accel> = Vec::new();
        let setup = self.setup();
        for accel in &setup.ladder {
            let accel = accel.for_codec(&codec, gpu_decode_ok);
            if !attempts.contains(&accel) && (encoding || attempts.is_empty()) {
                attempts.push(accel);
            }
        }
        let mut error = String::new();
        for (i, accel) in attempts.iter().enumerate() {
            match self
                .attempt(user, item, version, decision, start, accel)
                .await
            {
                Ok(id) => return Ok((id, accel.clone())),
                Err(Failure::Exited(e)) if i + 1 < attempts.len() => {
                    tracing::warn!(
                        accel = accel.describe(),
                        error = e,
                        "ffmpeg failed to start a stream; trying with less on the GPU"
                    );
                    if playback::stream_output(version, decision, accel).gpu_decode {
                        self.no_gpu_decode.lock().unwrap().insert(codec.clone());
                    }
                    error = e;
                }
                Err(Failure::Exited(e) | Failure::Other(e)) => return Err(e),
            }
        }
        Err(error)
    }

    /// One go at starting a stream with `accel`.
    async fn attempt(
        &self,
        user: i64,
        item: i64,
        version: &Version,
        decision: &Decision,
        start: f64,
        accel: &Accel,
    ) -> Result<String, Failure> {
        let id = cabinet_core::apikeys::random_secret().replacen("mc_", "", 1)[..20].to_string();
        let dir = self.dir.join(&id);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| Failure::Other(e.to_string()))?;
        let log = std::fs::File::create(dir.join("ffmpeg.log"))
            .map_err(|e| Failure::Other(e.to_string()))?;
        let args = playback::hls_args(version, decision, start, &dir, accel);
        tracing::debug!(session = id, ?args, "starting ffmpeg");
        let mut child = Command::new(&self.ffmpeg)
            .args(["-progress", "pipe:1", "-stats_period", "1"])
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| Failure::Other(format!("can't run ffmpeg: {e}")))?;
        let progress = Arc::new(Mutex::new(Progress::default()));
        if let Some(stdout) = child.stdout.take() {
            let progress = progress.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    progress.lock().unwrap().read(&line);
                }
            });
        }
        let mut command = vec![self.ffmpeg.to_string_lossy().into_owned()];
        command.extend(args);
        self.sessions.lock().unwrap().insert(
            id.clone(),
            Session {
                user,
                item,
                child,
                dir: dir.clone(),
                last_access: Instant::now(),
                requested: 0,
                paused: false,
                ready: false,
                started: Instant::now(),
                ready_after: None,
                command,
                progress,
            },
        );

        // Ready once the playlist lists a segment, or ffmpeg finished a short file.
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let playlist = tokio::fs::read_to_string(dir.join("index.m3u8"))
                .await
                .unwrap_or_default();
            let ready = playlist.contains("#EXTINF");
            let exited = {
                let mut sessions = self.sessions.lock().unwrap();
                let Some(s) = sessions.get_mut(&id) else {
                    return Err(Failure::Other("The stream was stopped.".into()));
                };
                let exited = s.child.try_wait().ok().flatten();
                // A segment from an ffmpeg that has already failed is likely
                // empty, as when the GPU can't decode the video after all.
                if ready && exited.is_none_or(|status| status.success()) {
                    s.ready = true;
                    s.ready_after = Some(s.started.elapsed());
                    return Ok(id);
                }
                exited
            };
            if let Some(status) = exited {
                let log = tokio::fs::read_to_string(dir.join("ffmpeg.log"))
                    .await
                    .unwrap_or_default();
                self.stop(user, &id).await;
                tracing::warn!(%status, log = log.trim(), "ffmpeg failed to start a stream");
                return Err(Failure::Exited(format!(
                    "ffmpeg couldn't convert this file: {}",
                    log.trim().lines().last().unwrap_or("")
                )));
            }
            if Instant::now() > deadline {
                self.stop(user, &id).await;
                return Err(Failure::Other("ffmpeg took too long to start.".into()));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// A file of the user's session (`index.m3u8`, `init.mp4`, `seg00001.m4s`).
    /// Asking for a segment keeps the session going and may wake ffmpeg.
    pub fn file(&self, user: i64, id: &str, name: &str) -> Option<PathBuf> {
        let allowed = name == "index.m3u8" || name == "init.mp4" || segment_number(name).is_some();
        if !allowed {
            return None;
        }
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions.get_mut(id).filter(|s| s.user == user)?;
        session.last_access = Instant::now();
        if let Some(n) = segment_number(name) {
            session.requested = session.requested.max(n);
            if session.paused && segments_written(&session.dir) < session.requested + RESUME_AHEAD {
                resume(&session.child);
                session.paused = false;
            }
        }
        Some(session.dir.join(name))
    }

    /// How the user's session is doing; the command and log only for admins.
    pub async fn stats(&self, user: i64, id: &str, admin: bool) -> Option<StreamStats> {
        let (mut stats, log) = {
            let sessions = self.sessions.lock().unwrap();
            let session = sessions.get(id).filter(|s| s.user == user)?;
            let progress = session.progress.lock().unwrap().clone();
            let command = admin.then(|| pretty_command(&session.command));
            let (written, size) = segments_size(&session.dir);
            let seconds = playlist_seconds(&session.dir);
            let stats = StreamStats {
                speed: progress.speed,
                fps: progress.fps,
                bitrate_kbps: (seconds > 0.0).then(|| size as f64 * 8.0 / 1000.0 / seconds),
                converted_seconds: progress.out_seconds,
                segments_written: written,
                segments_requested: session.requested,
                throttled: session.paused,
                finished: progress.finished,
                running_seconds: session.started.elapsed().as_secs_f64(),
                first_segment_seconds: session.ready_after.map(|d| d.as_secs_f64()),
                command,
                log: None,
            };
            (stats, session.dir.join("ffmpeg.log"))
        };
        if admin {
            let text = tokio::fs::read_to_string(log).await.unwrap_or_default();
            let lines: Vec<&str> = text.trim().lines().collect();
            let tail = lines[lines.len().saturating_sub(20)..].join("\n");
            stats.log = (!tail.is_empty()).then_some(tail);
        }
        Some(stats)
    }

    pub async fn stop(&self, user: i64, id: &str) -> bool {
        let session = {
            let mut sessions = self.sessions.lock().unwrap();
            match sessions.get(id) {
                Some(s) if s.user == user => sessions.remove(id),
                _ => None,
            }
        };
        match session {
            Some(session) => {
                finish(session).await;
                true
            }
            None => false,
        }
    }

    /// Pauses runaway ffmpegs and ends idle sessions, every two seconds.
    pub fn spawn_reaper(&self) {
        let this = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(2));
            loop {
                tick.tick().await;
                let idle: Vec<Session> = {
                    let mut sessions = this.sessions.lock().unwrap();
                    let ids: Vec<String> = sessions
                        .iter()
                        .filter(|(_, s)| s.last_access.elapsed() > IDLE)
                        .map(|(id, _)| id.clone())
                        .collect();
                    for session in sessions.values_mut() {
                        let written = segments_written(&session.dir);
                        if !session.paused && written > session.requested + PAUSE_AHEAD {
                            session.paused = pause(&session.child);
                        } else if session.paused && written < session.requested + RESUME_AHEAD {
                            resume(&session.child);
                            session.paused = false;
                        }
                    }
                    ids.iter().filter_map(|id| sessions.remove(id)).collect()
                };
                for session in idle {
                    tracing::debug!(dir = %session.dir.display(), "ending an idle stream");
                    finish(session).await;
                }
            }
        });
    }

    /// Whether any stream is being remuxed or transcoded.
    pub fn active(&self) -> bool {
        !self.sessions.lock().unwrap().is_empty()
    }

    /// The ffmpegs running, for the server's CPU use.
    pub fn pids(&self) -> Vec<u32> {
        let sessions = self.sessions.lock().unwrap();
        sessions.values().filter_map(|s| s.child.id()).collect()
    }

    pub fn ffmpeg(&self) -> &Path {
        &self.ffmpeg
    }
}

async fn finish(mut session: Session) {
    // A stopped process still dies of SIGKILL.
    let _ = session.child.start_kill();
    let _ = session.child.wait().await;
    let _ = tokio::fs::remove_dir_all(&session.dir).await;
}

#[cfg(test)]
mod tests {
    use super::{Choices, EnvChoices, HwAccel, Progress, Tonemapper};
    use cabinet_core::server_settings::Transcode;

    #[test]
    fn the_environment_wins_over_manage() {
        let saved = Transcode {
            encoder: Some("nvenc".into()),
            tonemapper: Some("tonemapx".into()),
            gpu_decode: false,
        };
        assert_eq!(
            EnvChoices::default().choices(&saved),
            Choices {
                encoder: Some(HwAccel::Nvenc),
                tonemapper: Some(Tonemapper::Tonemapx),
                gpu_decode: false,
            }
        );
        // Set to auto is set: it wins too.
        let env = EnvChoices {
            encoder: Some(None),
            tonemapper: Some(Some(Tonemapper::Zscale)),
        };
        let choices = env.choices(&saved);
        assert_eq!(
            (choices.encoder, choices.tonemapper),
            (None, Some(Tonemapper::Zscale))
        );
        // What this version doesn't know is auto.
        let odd = Transcode {
            encoder: Some("quantum".into()),
            tonemapper: Some("magic".into()),
            gpu_decode: true,
        };
        let choices = EnvChoices::default().choices(&odd);
        assert_eq!((choices.encoder, choices.tonemapper), (None, None));
    }

    #[test]
    fn reads_progress() {
        let mut p = Progress::default();
        for line in [
            "frame=240",
            "fps=59.94",
            "bitrate=4123.5kbits/s",
            "speed= 2.41x",
            "out_time_us=N/A",
            "out_time_us=10010000",
            "progress=continue",
        ] {
            p.read(line);
        }
        assert_eq!(p.fps, Some(59.94));
        assert_eq!(p.out_seconds, 10.01);
        assert_eq!(p.speed, Some(2.41));
        assert!(!p.finished);
        p.read("speed=N/A");
        p.read("progress=end");
        assert_eq!(p.speed, None);
        assert!(p.finished);
    }

    #[test]
    fn lays_out_a_command() {
        let command = [
            "ffmpeg",
            "-nostdin",
            "-ss",
            "10.000",
            "-i",
            "/a b.mkv",
            "-map_metadata",
            "-1",
            "-c:a",
            "copy",
            "/out/index.m3u8",
        ]
        .map(String::from);
        assert_eq!(
            super::pretty_command(&command),
            "ffmpeg \\\n  -nostdin \\\n  -ss 10.000 \\\n  -i '/a b.mkv' \\\n  -map_metadata -1 \\\n  -c:a copy \\\n  /out/index.m3u8"
        );
    }

    #[test]
    fn quotes_for_a_shell() {
        assert_eq!(super::shell_quote("-c:v"), "-c:v");
        assert_eq!(super::shell_quote("/a b/it's.mkv"), "'/a b/it'\\''s.mkv'");
        assert_eq!(
            super::shell_quote("[0:0]null,scale=-2:'min(ih,1080)'"),
            "'[0:0]null,scale=-2:'\\''min(ih,1080)'\\'''"
        );
    }

    #[test]
    fn segment_names() {
        assert_eq!(super::segment_number("seg00012.m4s"), Some(12));
        assert_eq!(super::segment_number("seg../x.m4s"), None);
        assert_eq!(super::segment_number("index.m3u8"), None);
    }
}
