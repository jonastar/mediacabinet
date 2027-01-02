//! ffmpeg jobs: one per playback session that isn't played directly, writing
//! segments into its own folder under the data directory. The session decides
//! when a job ends (`crate::sessions`); stopping it removes its folder.
//!
//! ffmpeg runs ahead of the player but not too far: it's paused (SIGSTOP) once
//! it's about three minutes ahead of the last segment asked for, and continued when
//! the player gets within a minute and a half. Windows has no SIGSTOP, so there it
//! runs on to the end of the file.
//!
//! ffmpeg reports its progress on stdout (`-progress`), for the player's stats.
//!
//! Encoded video, and copied video whose keyframes are known, get a
//! full-length playlist (`docs/streaming.md`): the server lists every segment,
//! and a request for one ffmpeg hasn't made waits for it. One far ahead of
//! ffmpeg, or before where it started, starts ffmpeg again there; segments
//! made by earlier runs stay. Encoded video goes through ffmpeg's HLS muxer,
//! and copied video through `crate::split`. Other copied video gets ffmpeg's
//! own playlist, which grows as it works. A full-length playlist's ffmpeg
//! stops after a minute without segment requests, as when paused, and starts
//! again at the next one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

use cabinet_core::hls::{self, Layout, Variant};
use cabinet_core::playback::{
    self, Accel, Decision, HwAccel, Start, Tonemapper, Version, VideoPlan,
};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::split::{self, Split};
use tokio::process::{Child, Command};
use utoipa::ToSchema;

const PAUSE_AHEAD: usize = 45;
const RESUME_AHEAD: usize = 22;
/// How long a request for a segment waits for ffmpeg; players ask again.
const SEGMENT_WAIT: Duration = Duration::from_secs(20);
/// A segment ffmpeg wouldn't reach within this many seconds starts it again there.
const RESTART_AFTER: f64 = 6.0;
/// A full-length playlist's ffmpeg is stopped after this long without a
/// segment request, freeing the CPU or GPU; the next request starts it again.
const IDLE: Duration = Duration::from_secs(60);

struct Job {
    child: Child,
    dir: PathBuf,
    /// Set for a full-length playlist.
    full: Option<Full>,
    /// The segment the player asked for last.
    requested: usize,
    paused: bool,
    started: Instant,
    /// How long ffmpeg took to write its first segment.
    ready_after: Option<Duration>,
    /// The program and its arguments.
    command: Vec<String>,
    progress: Arc<Mutex<Progress>>,
}

/// A full-length playlist's job: how to start ffmpeg again elsewhere, and how
/// far the run going now has got.
struct Full {
    layout: Layout,
    version: Version,
    decision: Decision,
    accel: Accel,
    /// Where the player starts, for `EXT-X-START`.
    start: f64,
    /// The first run's first segment: its init segment is the one served.
    first: usize,
    variant: Variant,
    /// What the run going now has made.
    made: Made,
    /// The last segment request.
    asked_at: Instant,
    /// ffmpeg was stopped for being idle.
    idle: bool,
}

/// The segments an ffmpeg run has made, in order from where it started. Ones
/// earlier runs left in its way don't count: it makes those again, and would
/// seem far ahead when it only reached them.
struct Made {
    /// The segment the run started at.
    start: usize,
    /// The first segment from `start` on that it hasn't made yet.
    next: usize,
    /// When segments that were there before it were written.
    earlier: HashMap<usize, SystemTime>,
}

impl Made {
    /// A run about to start at segment `k`.
    fn starting(dir: &Path, k: usize) -> Made {
        let earlier = segments(dir)
            .into_iter()
            .filter(|(n, _)| *n >= k)
            .filter_map(|(n, _)| Some((n, written_at(dir, n)?)))
            .collect();
        Made {
            start: k,
            next: k,
            earlier,
        }
    }

    /// Moves `next` past the segments made since, of `count` in all.
    fn advance(&mut self, dir: &Path, count: usize) {
        while self.next < count {
            let at = written_at(dir, self.next);
            if at.is_none() || at.as_ref() == self.earlier.get(&self.next) {
                return;
            }
            self.next += 1;
        }
    }
}

fn written_at(dir: &Path, n: usize) -> Option<SystemTime> {
    std::fs::metadata(dir.join(hls::segment_name(n)))
        .ok()?
        .modified()
        .ok()
}

impl Full {
    /// Every segment starts on a frame that plays without earlier ones: false
    /// when open-GOP video is copied, as its keyframes may need them.
    fn independent(&self) -> bool {
        !(self.version.open_gop && matches!(self.decision.video, VideoPlan::Copy))
    }

    /// Takes in what the run going now has made since.
    fn advance(&mut self, dir: &Path) {
        self.made.advance(dir, self.layout.len());
    }

    /// How far into the file the run going now has made segments.
    fn converted_until(&self) -> f64 {
        if self.made.next > self.made.start {
            self.layout.end(self.made.next - 1)
        } else {
            self.layout.start(self.made.start)
        }
    }
}

/// An ffmpeg run just started.
struct Run {
    child: Child,
    /// The program and its arguments.
    command: Vec<String>,
    progress: Arc<Mutex<Progress>>,
}

/// A file of a job, for the player.
pub enum Served {
    /// A playlist the server writes.
    Text(String),
    File(PathBuf),
}

/// Why a job's file can't be served.
pub enum Unserved {
    NotFound,
    /// ffmpeg failed, or is taking too long; worth asking again.
    Unavailable(String),
}

/// A stream started for a session.
pub struct Started {
    pub job: String,
    /// What it converts with.
    pub accel: Accel,
    /// The playlist lists the whole file (`main.m3u8`), timed as the file;
    /// otherwise it grows from the start asked for (`index.m3u8`).
    pub full_length: bool,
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

/// How a session's ffmpeg job is doing, for the player's stats.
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
    jobs: Arc<Mutex<HashMap<String, Job>>>,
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

use hls::segment_number;

/// The segments written so far, and the size of each.
fn segments(dir: &Path) -> Vec<(usize, u64)> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let n = e.file_name().to_str().and_then(segment_number)?;
                    Some((n, e.metadata().map(|m| m.len()).unwrap_or(0)))
                })
                .collect()
        })
        .unwrap_or_default()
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
    segments(dir).len()
}

/// How a run of copied video is put into segments; none for encoded video,
/// which ffmpeg's HLS muxer cuts.
fn splitting(
    layout: &Layout,
    first: usize,
    version: &Version,
    decision: &Decision,
) -> Option<Split> {
    matches!(decision.video, VideoPlan::Copy).then(|| Split {
        layout: layout.clone(),
        first,
        offset: version.start_seconds,
    })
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
            jobs: Arc::default(),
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

    /// Starts ffmpeg and waits for the first segment. When ffmpeg fails before
    /// its first segment, tries again with less on the GPU, down to all on the
    /// CPU.
    pub async fn start(
        &self,
        version: &Version,
        decision: &Decision,
        start: f64,
    ) -> Result<Started, String> {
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
            match self.attempt(version, decision, start, accel).await {
                Ok((job, full_length)) => {
                    return Ok(Started {
                        job,
                        accel: accel.clone(),
                        full_length,
                    });
                }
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

    /// Starts an ffmpeg run writing into `dir`, its log added to the job's.
    /// With `split`, ffmpeg writes copied video to stdout for `split::run`.
    fn spawn(&self, args: Vec<String>, dir: &Path, split: Option<Split>) -> Result<Run, String> {
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("ffmpeg.log"))
            .map_err(|e| e.to_string())?;
        tracing::debug!(dir = %dir.display(), ?args, "starting ffmpeg");
        let mut command = Command::new(&self.ffmpeg);
        if split.is_none() {
            command.args(["-progress", "pipe:1", "-stats_period", "1"]);
        }
        let mut child = command
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("can't run ffmpeg: {e}"))?;
        let progress = Arc::new(Mutex::new(Progress::default()));
        match (child.stdout.take(), split) {
            (Some(stdout), Some(split)) => {
                // Progress from the fragments: how far, and how fast.
                let progress = progress.clone();
                let (from, began) = (split.layout.start(split.first), Instant::now());
                let report = move |at: f64, finished: bool| {
                    let mut p = progress.lock().unwrap();
                    p.out_seconds = at;
                    p.finished = finished;
                    let elapsed = began.elapsed().as_secs_f64();
                    if elapsed > 0.5 {
                        p.speed = Some((at - from).max(0.0) / elapsed);
                    }
                };
                tokio::spawn(split::run(stdout, dir.to_path_buf(), split, report));
            }
            (Some(stdout), None) => {
                let progress = progress.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        progress.lock().unwrap().read(&line);
                    }
                });
            }
            (None, _) => {}
        }
        let mut command = vec![self.ffmpeg.to_string_lossy().into_owned()];
        command.extend(args);
        Ok(Run {
            child,
            command,
            progress,
        })
    }

    /// One go at starting a stream with `accel`: the job's ID, and whether
    /// its playlist is full-length.
    async fn attempt(
        &self,
        version: &Version,
        decision: &Decision,
        start: f64,
        accel: &Accel,
    ) -> Result<(String, bool), Failure> {
        let id = cabinet_core::apikeys::random_secret().replacen("mc_", "", 1)[..20].to_string();
        let dir = self.dir.join(&id);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| Failure::Other(e.to_string()))?;
        let layout = playback::full_length(version, decision);
        let first = layout.as_ref().map(|l| l.segment_at(start));
        let run = match (&layout, first) {
            (Some(layout), Some(k)) => Start::Segment(k, layout.start(k)),
            _ => Start::From(start),
        };
        let args = playback::hls_args(version, decision, run, &dir, accel);
        let split = match (&layout, first) {
            (Some(layout), Some(k)) => splitting(layout, k, version, decision),
            _ => None,
        };
        let Run {
            child,
            command,
            progress,
        } = self.spawn(args, &dir, split).map_err(Failure::Other)?;
        self.jobs.lock().unwrap().insert(
            id.clone(),
            Job {
                child,
                dir: dir.clone(),
                full: None,
                requested: first.unwrap_or(0),
                paused: false,
                started: Instant::now(),
                ready_after: None,
                command,
                progress,
            },
        );
        // Until it's ready nobody else knows of the job, so it ends with this
        // call, also when the request is dropped because the client left.
        let starting = Starting::new(self, &id);

        // Ready once the first segment is there (a full-length playlist's
        // own, or the first ffmpeg lists), or ffmpeg finished a short file.
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let ready = match first {
                Some(k) => tokio::fs::try_exists(dir.join(hls::segment_name(k)))
                    .await
                    .unwrap_or(false),
                None => tokio::fs::read_to_string(dir.join("index.m3u8"))
                    .await
                    .unwrap_or_default()
                    .contains("#EXTINF"),
            };
            let exited = {
                let mut jobs = self.jobs.lock().unwrap();
                let Some(s) = jobs.get_mut(&id) else {
                    return Err(Failure::Other("The stream was stopped.".into()));
                };
                let exited = s.child.try_wait().ok().flatten();
                // A segment from an ffmpeg that has already failed is likely
                // empty, as when the GPU can't decode the video after all.
                if ready && exited.is_none_or(|status| status.success()) {
                    s.ready_after = Some(s.started.elapsed());
                    if let (Some(layout), Some(k)) = (layout, first) {
                        let init =
                            std::fs::read(dir.join(format!("init-{k}.mp4"))).unwrap_or_default();
                        let mut full = Full {
                            variant: playback::hls_variant(version, decision, &init),
                            layout,
                            version: version.clone(),
                            decision: decision.clone(),
                            accel: accel.clone(),
                            start,
                            first: k,
                            // Its folder was empty.
                            made: Made {
                                start: k,
                                next: k,
                                earlier: HashMap::new(),
                            },
                            asked_at: Instant::now(),
                            idle: false,
                        };
                        full.advance(&dir);
                        s.full = Some(full);
                    }
                    starting.ready();
                    return Ok((id, first.is_some()));
                }
                exited
            };
            if let Some(status) = exited {
                let log = tokio::fs::read_to_string(dir.join("ffmpeg.log"))
                    .await
                    .unwrap_or_default();
                self.stop(&id).await;
                tracing::warn!(%status, log = log.trim(), "ffmpeg failed to start a stream");
                return Err(Failure::Exited(format!(
                    "ffmpeg couldn't convert this file: {}",
                    log.trim().lines().last().unwrap_or("")
                )));
            }
            if Instant::now() > deadline {
                self.stop(&id).await;
                return Err(Failure::Other("ffmpeg took too long to start.".into()));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// A file of a job. A full-length playlist's are `main.m3u8`, `video.m3u8`,
    /// `chapters.json` when the file has chapters, `init.mp4` and its
    /// segments; asking for a segment waits for ffmpeg to
    /// make it, and may start ffmpeg again there. A growing playlist's are
    /// ffmpeg's `index.m3u8`, `init.mp4` and the segments made so far.
    /// Asking for a segment may wake ffmpeg.
    pub async fn file(&self, id: &str, name: &str) -> Result<Served, Unserved> {
        let segment = segment_number(name);
        {
            let mut jobs = self.jobs.lock().unwrap();
            let job = jobs.get_mut(id).ok_or(Unserved::NotFound)?;
            match (&job.full, name, segment) {
                (Some(full), "main.m3u8", _) => {
                    return Ok(Served::Text(hls::main_playlist(
                        &full.variant,
                        full.start,
                        "video.m3u8",
                        full.independent(),
                        !full.version.chapters.is_empty(),
                    )));
                }
                (Some(full), hls::CHAPTERS, _) if !full.version.chapters.is_empty() => {
                    return Ok(Served::Text(hls::apple_chapters(&full.version.chapters)));
                }
                (Some(full), "video.m3u8", _) => {
                    return Ok(Served::Text(
                        full.layout.media_playlist(full.start, full.independent()),
                    ));
                }
                (Some(full), "init.mp4", _) => {
                    return Ok(Served::File(
                        job.dir.join(format!("init-{}.mp4", full.first)),
                    ));
                }
                (Some(full), _, Some(k)) if k < full.layout.len() => {}
                (None, "index.m3u8" | "init.mp4", _) => {
                    return Ok(Served::File(job.dir.join(name)));
                }
                (None, _, Some(n)) => {
                    job.requested = n;
                    if job.paused && segments_written(&job.dir) < n + RESUME_AHEAD {
                        resume(&job.child);
                        job.paused = false;
                    }
                    return Ok(Served::File(job.dir.join(name)));
                }
                _ => return Err(Unserved::NotFound),
            }
            job.requested = segment.unwrap_or(0);
            if let Some(full) = job.full.as_mut() {
                full.asked_at = Instant::now();
            }
        }
        let k = segment.unwrap_or(0);
        let deadline = Instant::now() + SEGMENT_WAIT;
        loop {
            {
                let mut jobs = self.jobs.lock().unwrap();
                let job = jobs.get_mut(id).ok_or(Unserved::NotFound)?;
                let path = job.dir.join(name);
                if path.exists() {
                    return Ok(Served::File(path));
                }
                // Only the latest request moves ffmpeg: an earlier one still
                // waiting is from a player that has moved on.
                if job.requested == k {
                    self.steer(job, k)?;
                }
            }
            if Instant::now() > deadline {
                return Err(Unserved::Unavailable(
                    "ffmpeg hasn't made this part of the stream yet.".into(),
                ));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Gets ffmpeg on its way to segment `k` of a full-length playlist: wakes
    /// it, or starts it again at `k` when it's far off.
    fn steer(&self, job: &mut Job, k: usize) -> Result<(), Unserved> {
        let Some(full) = job.full.as_mut() else {
            return Ok(());
        };
        full.advance(&job.dir);
        let exited = job.child.try_wait().ok().flatten();
        let speed = job.progress.lock().unwrap().speed.unwrap_or(1.0).max(0.1);
        let behind = k < full.made.start;
        let far = (full.layout.start(k) - full.converted_until()) / speed > RESTART_AFTER;
        let ended = exited.is_some() && k >= full.made.next;
        if !(behind || far || ended || full.idle) {
            if job.paused {
                resume(&job.child);
                job.paused = false;
            }
            return Ok(());
        }
        match exited {
            _ if full.idle => {}
            // A run that started right here ended without it: the file ends
            // before the playlist does, or ffmpeg can't convert this part.
            Some(status) if full.made.start == k && status.success() => {
                return Err(Unserved::NotFound);
            }
            Some(_) if full.made.start == k => {
                let log = std::fs::read_to_string(job.dir.join("ffmpeg.log")).unwrap_or_default();
                let last = log.trim().lines().last().unwrap_or("").to_string();
                return Err(Unserved::Unavailable(format!(
                    "ffmpeg couldn't convert this part: {last}"
                )));
            }
            _ => {}
        }
        let args = playback::hls_args(
            &full.version,
            &full.decision,
            Start::Segment(k, full.layout.start(k)),
            &job.dir,
            &full.accel,
        );
        let split = splitting(&full.layout, k, &full.version, &full.decision);
        let made = Made::starting(&job.dir, k);
        let run = self
            .spawn(args, &job.dir, split)
            .map_err(Unserved::Unavailable)?;
        tracing::debug!(segment = k, "starting ffmpeg again for a seek");
        let mut old = std::mem::replace(&mut job.child, run.child);
        tokio::spawn(async move {
            // A paused process still dies of SIGKILL.
            let _ = old.start_kill();
            let _ = old.wait().await;
        });
        job.paused = false;
        job.command = run.command;
        job.progress = run.progress;
        job.started = Instant::now();
        full.made = made;
        full.idle = false;
        Ok(())
    }

    /// How a job is doing; the command and log only for admins.
    pub async fn stats(&self, id: &str, admin: bool) -> Option<StreamStats> {
        let (mut stats, log) = {
            let mut jobs = self.jobs.lock().unwrap();
            let job = jobs.get_mut(id)?;
            let progress = job.progress.lock().unwrap().clone();
            let command = admin.then(|| pretty_command(&job.command));
            let written = segments(&job.dir);
            let size: u64 = written.iter().map(|(_, bytes)| bytes).sum();
            let (seconds, converted) = match job.full.as_mut() {
                Some(full) => {
                    full.advance(&job.dir);
                    let seconds = written
                        .iter()
                        .filter(|(k, _)| *k < full.layout.len())
                        .map(|(k, _)| full.layout.end(*k) - full.layout.start(*k))
                        .sum();
                    (seconds, full.converted_until())
                }
                None => (playlist_seconds(&job.dir), progress.out_seconds),
            };
            let stats = StreamStats {
                speed: progress.speed,
                fps: progress.fps,
                bitrate_kbps: (seconds > 0.0).then(|| size as f64 * 8.0 / 1000.0 / seconds),
                converted_seconds: converted,
                segments_written: written.len(),
                segments_requested: job.requested,
                throttled: job.paused,
                finished: progress.finished,
                running_seconds: job.started.elapsed().as_secs_f64(),
                first_segment_seconds: job.ready_after.map(|d| d.as_secs_f64()),
                command,
                log: None,
            };
            (stats, job.dir.join("ffmpeg.log"))
        };
        if admin {
            let text = tokio::fs::read_to_string(log).await.unwrap_or_default();
            let lines: Vec<&str> = text.trim().lines().collect();
            let tail = lines[lines.len().saturating_sub(20)..].join("\n");
            stats.log = (!tail.is_empty()).then_some(tail);
        }
        Some(stats)
    }

    /// Stops a job and removes its folder.
    pub async fn stop(&self, id: &str) {
        let job = self.jobs.lock().unwrap().remove(id);
        if let Some(job) = job {
            finish(job).await;
        }
    }

    /// Pauses runaway ffmpegs, and continues them as the player catches up,
    /// every two seconds.
    pub fn spawn_reaper(&self) {
        let this = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(2));
            loop {
                tick.tick().await;
                let mut jobs = this.jobs.lock().unwrap();
                for job in jobs.values_mut() {
                    // How far ffmpeg has got: a full-length playlist's run
                    // going now, or the segments of a growing one.
                    let written = match job.full.as_mut() {
                        Some(full) if full.idle => continue,
                        Some(full) if full.asked_at.elapsed() > IDLE => {
                            // Started again by the next segment request.
                            let _ = job.child.start_kill();
                            full.idle = true;
                            job.paused = false;
                            continue;
                        }
                        Some(full) => {
                            full.advance(&job.dir);
                            full.made.next
                        }
                        None => segments_written(&job.dir),
                    };
                    if !job.paused && written > job.requested + PAUSE_AHEAD {
                        job.paused = pause(&job.child);
                    } else if job.paused && written < job.requested + RESUME_AHEAD {
                        resume(&job.child);
                        job.paused = false;
                    }
                }
            }
        });
    }

    /// Whether any stream is being remuxed or transcoded.
    pub fn active(&self) -> bool {
        !self.jobs.lock().unwrap().is_empty()
    }

    /// The ffmpegs running, for the server's CPU use.
    pub fn pids(&self) -> Vec<u32> {
        let jobs = self.jobs.lock().unwrap();
        jobs.values().filter_map(|j| j.child.id()).collect()
    }

    pub fn ffmpeg(&self) -> &Path {
        &self.ffmpeg
    }
}

/// A job whose stream isn't ready yet: dropping this stops it.
struct Starting {
    jobs: Arc<Mutex<HashMap<String, Job>>>,
    id: Option<String>,
}

impl Starting {
    fn new(transcoder: &Transcoder, id: &str) -> Starting {
        Starting {
            jobs: transcoder.jobs.clone(),
            id: Some(id.to_string()),
        }
    }

    /// The caller has the job from here on, and stops it.
    fn ready(mut self) {
        self.id = None;
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        let Some(id) = self.id.take() else {
            return;
        };
        let job = self
            .jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        // Without a runtime the server is going down, and dropping the job
        // kills ffmpeg.
        if let (Some(job), Ok(runtime)) = (job, tokio::runtime::Handle::try_current()) {
            runtime.spawn(finish(job));
        }
    }
}

async fn finish(mut job: Job) {
    // A stopped process still dies of SIGKILL.
    let _ = job.child.start_kill();
    let _ = job.child.wait().await;
    let _ = tokio::fs::remove_dir_all(&job.dir).await;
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

    /// As when the viewer closes the player before the stream is ready.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_start_that_is_dropped_stops_its_ffmpeg() {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::{Arc, RwLock};
        use std::time::Duration;

        use cabinet_core::playback::{Accel, Decision, Mode, Version, VideoPlan};

        let dir = tempfile::tempdir().unwrap();
        // Runs, and never writes a segment.
        let ffmpeg = dir.path().join("ffmpeg");
        std::fs::write(&ffmpeg, "#!/bin/sh\nexec sleep 60\n").unwrap();
        std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
        let accel = Accel::from(HwAccel::Software);
        let transcoder = super::Transcoder {
            dir: dir.path().join("jobs"),
            ffmpeg,
            setup: Arc::new(RwLock::new(Arc::new(super::Setup {
                choices: EnvChoices::default().choices(&Transcode::default()),
                fingerprint: Default::default(),
                ladder: vec![accel],
                gpu: None,
            }))),
            no_gpu_decode: Arc::default(),
            jobs: Arc::default(),
        };
        let version = Version {
            preferred: false,
            file_id: 1,
            file_name: "a.mkv".into(),
            size: 1,
            container: Some("mkv".into()),
            duration_seconds: Some(600.0),
            video_stream: Some(0),
            video_codec: Some("h264".into()),
            width: Some(1920),
            height: Some(1080),
            hdr_format: None,
            audio: Vec::new(),
            subtitles: Vec::new(),
            chapters: Vec::new(),
            trickplay: None,
            path: dir.path().join("a.mkv"),
            frame_rate: None,
            start_seconds: 0.0,
            keyframes: None,
            open_gop: false,
        };
        let decision = Decision {
            mode: Mode::Remux,
            video: VideoPlan::Copy,
            audio: None,
            audio_quality: cabinet_core::playback::AudioQuality::Original,
            audio_qualities: Vec::new(),
            reasons: Vec::new(),
            quality: None,
        };

        let start = transcoder.start(&version, &decision, 0.0);
        let left = tokio::time::timeout(Duration::from_millis(400), start).await;
        assert!(left.is_err(), "it was still waiting for a segment");
        assert!(!transcoder.active());
        for _ in 0..100 {
            if std::fs::read_dir(&transcoder.dir).unwrap().next().is_none() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the job's folder is still there");
    }

    /// Skip ahead, then back: ffmpeg reaches what it made ahead the first time.
    #[test]
    fn segments_of_earlier_runs_are_not_this_runs_progress() {
        use std::time::{Duration, SystemTime};

        use cabinet_core::hls::segment_name;

        let dir = tempfile::tempdir().unwrap();
        let write = |n: usize, at: u64| {
            let file = std::fs::File::create(dir.path().join(segment_name(n))).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at))
                .unwrap();
        };
        (5..9).for_each(|n| write(n, 100));
        let mut run = super::Made::starting(dir.path(), 3);
        run.advance(dir.path(), 20);
        assert_eq!(run.next, 3);
        (3..5).for_each(|n| write(n, 200));
        run.advance(dir.path(), 20);
        assert_eq!(run.next, 5, "5 to 8 are the earlier run's");
        (5..7).for_each(|n| write(n, 201));
        run.advance(dir.path(), 20);
        assert_eq!(run.next, 7);
        (7..20).for_each(|n| write(n, 202));
        run.advance(dir.path(), 20);
        assert_eq!(run.next, 20);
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
}
