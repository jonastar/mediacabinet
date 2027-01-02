//! Deciding how a file plays in a client, and the ffmpeg command to make it so.
//!
//! - **Direct**: the client plays the file as it is, over HTTP range requests.
//! - **Remux**: the video is fine but the container (or audio) isn't, so ffmpeg
//!   copies the video into HLS and converts the audio if it must.
//! - **Transcode**: the video is re-encoded to H.264: an unsupported codec, a
//!   lower quality asked for, HDR on an SDR screen (tone-mapped), or picture
//!   subtitles that have to be burned in.
//!
//! Text subtitles are never burned in: they're served as WebVTT for the player
//! to draw. Everything here is pure apart from loading versions; running
//! ffmpeg is the server's job.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use utoipa::ToSchema;

/// Seconds per HLS segment.
pub const SEGMENT_SECONDS: u32 = 4;
/// Seconds per segment for the first `SEGMENT_SECONDS` of an encoded stream,
/// so the first is ready, and downloaded, sooner.
pub const INITIAL_SEGMENT_SECONDS: u32 = 1;

/// What the client says it can play. Codec names are ffprobe's (`h264`, `hevc`,
/// `av1`, `vp9`, `aac`, `mp3`, `opus`, `flac`, `ac3`, `eac3`, `dts`, `truehd`);
/// containers are `mp4`, `webm`, `mkv`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, ToSchema)]
pub struct ClientCaps {
    #[serde(default)]
    pub containers: Vec<String>,
    #[serde(default)]
    pub video_codecs: Vec<String>,
    #[serde(default)]
    pub audio_codecs: Vec<String>,
    /// HDR (PQ/HLG) plays correctly: the screen shows it, or the client
    /// converts it to SDR itself. Otherwise the server tone-maps it. Ignored
    /// when `hdr_formats` lists any.
    #[serde(default)]
    pub hdr: bool,
    /// HDR formats that play correctly: `hdr10`, `hlg`, `dolby_vision`. Shown as
    /// HDR, or converted to SDR by the client itself; a client that converts
    /// one badly shouldn't list it. Other HDR video is tone-mapped.
    #[serde(default)]
    pub hdr_formats: Vec<String>,
    /// Audio with more channels than this is converted, to stereo when it's
    /// under 6. No limit if unset.
    #[serde(default)]
    pub max_audio_channels: Option<i64>,
    /// Video codecs whose open-GOP keyframes this player can start playing
    /// at, as after a seek: HEVC CRA frames, and H.264 keyframes that aren't
    /// IDR. A repackaged stream of another codec with such keyframes is
    /// converted instead.
    #[serde(default)]
    pub open_gop: Vec<String>,
}

impl ClientCaps {
    fn shows_hdr(&self, format: &str) -> bool {
        if self.hdr_formats.is_empty() {
            self.hdr
        } else {
            has(&self.hdr_formats, format)
        }
    }
}

/// The parts of a request that shape the decision.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
pub struct Choice {
    /// Which file; defaults to the best present one.
    pub file_id: Option<i64>,
    /// An audio stream index; defaults to the language the user last picked
    /// (`docs/playback-preferences.md`), then to the file's default.
    pub audio_stream: Option<i64>,
    /// `stream:<index>`, `sidecar:<id>` or `off`; defaults to what the user last
    /// picked, then to none.
    pub subtitle: Option<String>,
    /// A quality preset's id (see `PlayPlan.qualities`), or `original`. Wins
    /// over `max_height`.
    pub quality: Option<String>,
    /// Older clients' quality choice, e.g. 720: the best preset at or under it.
    pub max_height: Option<i64>,
    /// The quality last picked on this device, as in `quality`: the most to
    /// send when this request picks none. The server may still send less when it
    /// can't keep up. One it doesn't know is ignored.
    pub quality_limit: Option<String>,
    /// One of `PlayPlan.audio_qualities`; none for what suits the video's
    /// quality. One the track doesn't have counts as `original`.
    pub audio_quality: Option<AudioQuality>,
}

/// How much of an audio track to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudioQuality {
    /// The track as it is, or converted as little as this player needs.
    Original,
    /// 5.1 in E-AC-3 or AC-3.
    Surround,
    /// Stereo AAC.
    Stereo,
}

/// A choice for the audio quality menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct AudioQualityOption {
    /// To send back as `audio_quality`.
    pub id: AudioQuality,
    /// `Original`, `5.1 · 640 kbps`.
    pub label: String,
    /// None for the original.
    pub bitrate_kbps: Option<u32>,
}

impl Choice {
    /// The preset picked; none for the original. An error names an unknown id.
    pub fn preset(&self) -> Result<Option<&'static Preset>, String> {
        match self.quality.as_deref() {
            Some("original") => Ok(None),
            Some(id) => PRESETS
                .iter()
                .find(|p| p.id == id)
                .map(Some)
                .ok_or_else(|| format!("There's no quality called {id}.")),
            None => Ok(self.max_height.map(|max| {
                PRESETS
                    .iter()
                    .find(|p| p.height <= max)
                    .unwrap_or(&PRESETS[PRESETS.len() - 1])
            })),
        }
    }

    /// Whether a quality was picked for this video, the original included.
    fn picks_quality(&self) -> bool {
        self.quality.is_some() || self.max_height.is_some()
    }

    /// The most to send when no quality was picked; none for no limit.
    pub fn limit(&self) -> Option<&'static Preset> {
        if self.picks_quality() {
            return None;
        }
        let id = self.quality_limit.as_deref()?;
        PRESETS.iter().find(|p| p.id == id)
    }
}

/// Which of an item's versions (as `versions` sorts them) to play when none was
/// picked. Within a limit, that's the smallest file that still fills it, so a
/// 1080p file plays rather than a 4K one converted to 1080p. A file marked as
/// preferred always wins.
pub fn default_version(versions: Vec<Version>, limit: Option<&'static Preset>) -> Option<Version> {
    let at = limit
        .filter(|_| versions.first().is_some_and(|v| !v.preferred))
        .and_then(|limit| {
            let fills = |v: &Version| v.own_preset().height >= limit.height;
            versions
                .iter()
                .position(|v| fills(v) && !v.reduced_by(limit))
                .or_else(|| versions.iter().rposition(fills))
        })
        .unwrap_or(0);
    versions.into_iter().nth(at)
}

/// A quality the server converts to: the video fits in `width` × `height`
/// (never scaled up) at up to `video_kbps`.
#[derive(Debug, PartialEq, Eq)]
pub struct Preset {
    pub id: &'static str,
    /// The size, as people say it: `4K`, `1080p`.
    pub name: &'static str,
    pub width: i64,
    pub height: i64,
    pub video_kbps: u32,
    /// Audio converted to stereo AAC; copied audio counts towards it too.
    pub audio_kbps: u32,
}

impl Preset {
    /// Small enough that surround sound would be a large part of the stream.
    fn stereo(&self) -> bool {
        self.height <= 720
    }
}

/// The presets, best first. Two at 1080p for watching away from home, where
/// the connection is the limit rather than the server.
pub static PRESETS: &[Preset] = &[
    Preset {
        id: "2160p",
        name: "4K",
        width: 3840,
        height: 2160,
        video_kbps: 20_000,
        audio_kbps: 192,
    },
    Preset {
        id: "1080p_high",
        name: "1080p",
        width: 1920,
        height: 1080,
        video_kbps: 12_000,
        audio_kbps: 192,
    },
    Preset {
        id: "1080p",
        name: "1080p",
        width: 1920,
        height: 1080,
        video_kbps: 8_000,
        audio_kbps: 192,
    },
    Preset {
        id: "720p",
        name: "720p",
        width: 1280,
        height: 720,
        video_kbps: 4_000,
        audio_kbps: 160,
    },
    Preset {
        id: "480p",
        name: "480p",
        width: 854,
        height: 480,
        video_kbps: 1_500,
        audio_kbps: 128,
    },
];

impl Preset {
    /// `4K · 20 Mbps`, `480p · 1.5 Mbps`.
    pub fn label(&self) -> String {
        let mbps = self.video_kbps as f64 / 1000.0;
        format!("{} · {mbps} Mbps", self.name)
    }

    fn total_kbps(&self) -> u32 {
        self.video_kbps + self.audio_kbps
    }
}

/// A choice for the quality menu.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct QualityOption {
    /// `original` or a preset's id, to send back as `quality`.
    pub id: String,
    /// `Original`, `1080p · 8 Mbps`.
    pub label: String,
    /// The height it plays at.
    pub height: Option<i64>,
    /// The video's bitrate ceiling, in kbit/s; none for the original.
    pub bitrate_kbps: Option<u32>,
    /// Why this server can't convert to it smoothly; shown disabled. None when
    /// it can, or hasn't been measured.
    pub unavailable: Option<String>,
}

/// A conversion keeps up at this multiple of real time or more, which leaves
/// room for seeking and a busy disk.
pub const SUSTAINED_SPEED: f64 = 1.3;

/// What a file is, for how fast it converts: `2160p_hdr`, `1080p`. None for
/// smaller files, which any server converts fast enough.
pub fn source_class(width: Option<i64>, height: Option<i64>, hdr: bool) -> Option<String> {
    let over = |w: i64, h: i64| {
        let (w, h) = oriented(width, height, w, h);
        width.is_some_and(|x| x > w) || height.is_some_and(|y| y > h)
    };
    let size = if over(1920, 1080) {
        "2160p"
    } else if over(1280, 720) {
        "1080p"
    } else {
        return None;
    };
    Some(if hdr {
        format!("{size}_hdr")
    } else {
        size.into()
    })
}

/// A landscape box `w` × `h`, turned on its side when the video is portrait.
fn oriented(width: Option<i64>, height: Option<i64>, w: i64, h: i64) -> (i64, i64) {
    match (width, height) {
        (Some(x), Some(y)) if y > x => (h, w),
        _ => (w, h),
    }
}

/// `4K HDR`, `1080p`.
pub fn class_name(class: &str) -> String {
    let (size, hdr) = match class.strip_suffix("_hdr") {
        Some(size) => (size, " HDR"),
        None => (class, ""),
    };
    let size = if size == "2160p" {
        "4K"
    } else {
        size
    };
    format!("{size}{hdr}")
}

/// How fast this server converts, as multiples of real time, by source class
/// and preset. Measured by the benchmark task.
#[derive(Debug, Clone, Default)]
pub struct Speeds(HashMap<(String, String), f64>);

impl Speeds {
    pub fn insert(&mut self, class: &str, preset: &str, speed: f64) {
        self.0.insert((class.into(), preset.into()), speed);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether anything was measured for files like this one.
    pub fn knows(&self, class: &str) -> bool {
        self.0.keys().any(|(c, _)| c == class)
    }

    /// None when not measured, or the file is small enough not to need it.
    pub fn speed(&self, version: &Version, preset: &Preset) -> Option<f64> {
        let class = version.class()?;
        self.0.get(&(class, preset.id.to_string())).copied()
    }

    /// What isn't measured counts as keeping up.
    pub fn sustains(&self, version: &Version, preset: &Preset) -> bool {
        self.speed(version, preset)
            .is_none_or(|speed| speed >= SUSTAINED_SPEED)
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AudioTrack {
    pub index: i64,
    pub codec: Option<String>,
    pub language: Option<String>,
    pub channels: Option<i64>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SubtitleTrack {
    /// `stream:<index>` or `sidecar:<id>`.
    pub id: String,
    pub codec: Option<String>,
    pub language: Option<String>,
    pub forced: bool,
    pub hearing_impaired: bool,
    /// Text subtitles are sent as WebVTT; picture ones (PGS, DVD) are burned in.
    pub text: bool,
    pub external: bool,
}

/// A chapter of a file, on the player's timeline.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Chapter {
    pub start_seconds: f64,
    pub end_seconds: f64,
    /// None when the file only numbers it ("Chapter 3", or a time).
    pub title: Option<String>,
}

/// A file of the item, with what's in it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Version {
    pub file_id: i64,
    pub file_name: String,
    pub size: i64,
    /// `mp4`, `webm`, `mkv`, or ffprobe's own name for anything else.
    pub container: Option<String>,
    pub duration_seconds: Option<f64>,
    pub video_stream: Option<i64>,
    pub video_codec: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub hdr_format: Option<String>,
    pub audio: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
    /// In order; empty unless the file has two or more.
    pub chapters: Vec<Chapter>,
    /// Preview frames for scrubbing; none until they're made.
    pub trickplay: Option<crate::trickplay::Trickplay>,
    /// The admin marked it as the one to play.
    #[serde(skip)]
    pub preferred: bool,
    #[serde(skip)]
    pub path: PathBuf,
    /// The video's frames per second.
    #[serde(skip)]
    pub frame_rate: Option<f64>,
    /// Where the file's timestamps start: a copied stream keeps the file's
    /// own timestamps, and its keyframes are on them too.
    #[serde(skip)]
    pub start_seconds: f64,
    /// Where the video can be cut when copied, in seconds on the file's own
    /// timeline (`index::keyframes`); none without a usable index.
    #[serde(skip)]
    pub keyframes: Option<Arc<[f64]>>,
    /// Some keyframes aren't IDR frames (open GOP), which some players can't
    /// start playing at (`ClientCaps::open_gop`).
    #[serde(skip)]
    pub open_gop: bool,
}

impl Version {
    /// See `source_class`.
    pub fn class(&self) -> Option<String> {
        source_class(self.width, self.height, self.hdr_format.is_some())
    }

    /// The whole file's average bitrate, in kbit/s.
    pub fn bitrate_kbps(&self) -> Option<u32> {
        let seconds = self.duration_seconds.filter(|d| *d > 0.0)?;
        Some((self.size as f64 * 8.0 / seconds / 1000.0) as u32)
    }

    /// Bigger than the preset's box, in either direction.
    pub(crate) fn exceeds(&self, preset: &Preset) -> bool {
        let (w, h) = self.box_for(preset);
        self.width.is_some_and(|x| x > w) || self.height.is_some_and(|y| y > h)
    }

    /// The preset's box, turned on its side for portrait video, so a phone's
    /// 1080×1920 counts as 1080p rather than as more.
    fn box_for(&self, preset: &Preset) -> (i64, i64) {
        oriented(self.width, self.height, preset.width, preset.height)
    }

    /// The best preset for the file's own size: what it's converted at when it
    /// has to be but no quality was picked.
    pub(crate) fn own_preset(&self) -> &'static Preset {
        if self.width.is_none() && self.height.is_none() {
            return &PRESETS[1];
        }
        PRESETS
            .iter()
            .rev()
            .find(|p| !self.exceeds(p))
            .map(|fits| {
                PRESETS
                    .iter()
                    .find(|p| p.width == fits.width && p.height == fits.height)
                    .unwrap_or(fits)
            })
            .unwrap_or(&PRESETS[0])
    }

    /// The height the video plays at, scaled to fit `preset`.
    fn height_in(&self, preset: &Preset) -> Option<i64> {
        let h = self.height?;
        Some(((h as f64 * self.scale_in(preset)?) as i64) & !1)
    }

    /// The width the video plays at, scaled to fit `preset`.
    fn width_in(&self, preset: &Preset) -> Option<i64> {
        let w = self.width.filter(|w| *w > 0)?;
        Some(((w as f64 * self.scale_in(preset)?) as i64) & !1)
    }

    /// How much the video shrinks to fit `preset`; never above 1.
    fn scale_in(&self, preset: &Preset) -> Option<f64> {
        let (w, h) = (self.width.unwrap_or(0), self.height?);
        let (box_w, box_h) = self.box_for(preset);
        let mut scale = (box_h as f64 / h as f64).min(1.0);
        if w > 0 {
            scale = scale.min(box_w as f64 / w as f64);
        }
        Some(scale)
    }

    /// Whether `preset` changes anything: a smaller size or a lower bitrate.
    pub(crate) fn reduced_by(&self, preset: &Preset) -> bool {
        self.exceeds(preset)
            || (self.own_preset().height == preset.height
                && self.bitrate_kbps().is_some_and(|b| b > preset.total_kbps()))
    }

    /// The quality menu: the original, then the presets that change something.
    pub fn qualities(&self) -> Vec<QualityOption> {
        let mut options = vec![QualityOption {
            id: "original".into(),
            label: "Original".into(),
            height: self.height,
            bitrate_kbps: None,
            unavailable: None,
        }];
        options.extend(
            PRESETS
                .iter()
                .filter(|p| self.height.is_none() || self.reduced_by(p))
                .map(|p| QualityOption {
                    id: p.id.into(),
                    label: p.label(),
                    height: self.height_in(p).or(Some(p.height)),
                    bitrate_kbps: Some(p.video_kbps),
                    unavailable: None,
                }),
        );
        options
    }
}

/// Subtitle files with pictures. An `.idx` is the index of a VobSub's `.sub`.
const PICTURE_SIDECARS: &[&str] = &["idx", "sub", "sup"];
/// Picture subtitle codecs, which can't become WebVTT.
const PICTURE_SUBTITLES: &[&str] = &["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"];
/// Codecs HLS (fMP4) can carry as they are.
const HLS_VIDEO: &[&str] = &["h264", "hevc", "av1", "vp9"];
const HLS_AUDIO: &[&str] = &["aac", "mp3", "ac3", "eac3", "opus", "flac"];
/// Codecs that are small already. Others are lossless, or as large as DTS.
const COMPACT_AUDIO: &[&str] = &["aac", "mp3", "ac3", "eac3", "opus", "vorbis"];

pub fn container_name(format: &str) -> String {
    if format.contains("mp4") || format.contains("mov") {
        "mp4".into()
    } else if format.contains("matroska") {
        // ffprobe can't tell WebM from Matroska by name.
        "mkv".into()
    } else {
        format.into()
    }
}

#[derive(sqlx::FromRow)]
struct FileRow {
    id: i64,
    root_path: String,
    relative_path: String,
    size: i64,
    container: Option<String>,
    duration_seconds: Option<f64>,
    start_seconds: Option<f64>,
}

#[derive(sqlx::FromRow)]
struct StreamRow {
    stream_index: i64,
    kind: String,
    codec: Option<String>,
    language: Option<String>,
    channels: Option<i64>,
    width: Option<i64>,
    height: Option<i64>,
    hdr_format: Option<String>,
    frame_rate: Option<f64>,
    is_default: bool,
    is_forced: bool,
}

/// The item's present files: the preferred one, then the best (tallest picture,
/// then largest).
pub async fn versions(pool: &SqlitePool, item: i64) -> Result<Vec<Version>, sqlx::Error> {
    let files: Vec<FileRow> = sqlx::query_as(
        "SELECT f.id, r.path AS root_path, f.relative_path, f.size, f.container, f.duration_seconds,
                f.start_seconds
         FROM file_link l JOIN media_file f ON f.id = l.file_id JOIN library_root r ON r.id = f.root_id
         WHERE l.item_id = ? AND f.status = 'present' AND r.offline_since IS NULL",
    )
    .bind(item)
    .fetch_all(pool)
    .await?;
    let preferred: Option<i64> =
        sqlx::query_scalar("SELECT file_id FROM file_link WHERE item_id = ? AND preferred = 1")
            .bind(item)
            .fetch_optional(pool)
            .await?;
    let mut out = Vec::new();
    for file in files {
        let mut version = version(pool, file).await?;
        version.preferred = Some(version.file_id) == preferred;
        out.push(version);
    }
    out.sort_by_key(|v| {
        (
            !v.preferred,
            std::cmp::Reverse(v.height.unwrap_or(0)),
            std::cmp::Reverse(v.size),
        )
    });
    Ok(out)
}

/// One present file, linked or not, even on a root that's offline.
pub async fn version_of_file(pool: &SqlitePool, file: i64) -> Result<Option<Version>, sqlx::Error> {
    let row: Option<FileRow> = sqlx::query_as(
        "SELECT f.id, r.path AS root_path, f.relative_path, f.size, f.container, f.duration_seconds,
                f.start_seconds
         FROM media_file f JOIN library_root r ON r.id = f.root_id
         WHERE f.id = ? AND f.status = 'present'",
    )
    .bind(file)
    .fetch_optional(pool)
    .await?;
    match row {
        Some(row) => Ok(Some(version(pool, row).await?)),
        None => Ok(None),
    }
}

/// Whether an item plays this file, so its subtitles and preview frames may be
/// read: not one waiting for review, ignored or gone, or on a root that's offline.
pub async fn is_playable(pool: &SqlitePool, file: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM media_file f JOIN library_root r ON r.id = f.root_id
             WHERE f.id = ? AND f.status = 'present' AND r.offline_since IS NULL
               AND EXISTS (SELECT 1 FROM file_link l WHERE l.file_id = f.id))",
    )
    .bind(file)
    .fetch_one(pool)
    .await
}

async fn version(pool: &SqlitePool, file: FileRow) -> Result<Version, sqlx::Error> {
    let streams: Vec<StreamRow> = sqlx::query_as(
        "SELECT stream_index, kind, codec, language, channels, width, height, hdr_format, frame_rate,
                is_default, is_forced
         FROM media_stream WHERE file_id = ? ORDER BY stream_index",
    )
    .bind(file.id)
    .fetch_all(pool)
    .await?;
    let keyframes: Option<(Vec<u8>, bool)> =
        sqlx::query_as("SELECT times, open_gop FROM media_keyframes WHERE file_id = ?")
            .bind(file.id)
            .fetch_optional(pool)
            .await?;
    let chapters: Vec<(f64, f64, Option<String>)> = sqlx::query_as(
        "SELECT start_seconds, end_seconds, title FROM media_chapter
         WHERE file_id = ? ORDER BY ordinal",
    )
    .bind(file.id)
    .fetch_all(pool)
    .await?;
    let sidecars: Vec<(i64, String, Option<String>, bool, bool)> = sqlx::query_as(
        "SELECT id, relative_path, language, is_forced, is_hearing_impaired FROM sidecar
         WHERE file_id = ? AND kind = 'subtitle' AND location = 'root' ORDER BY relative_path",
    )
    .bind(file.id)
    .fetch_all(pool)
    .await?;

    let video = streams.iter().find(|s| s.kind == "video");
    let audio = streams
        .iter()
        .filter(|s| s.kind == "audio")
        .map(|s| AudioTrack {
            index: s.stream_index,
            codec: s.codec.clone(),
            language: s.language.clone(),
            channels: s.channels,
            is_default: s.is_default,
        })
        .collect();
    let mut subtitles: Vec<SubtitleTrack> = streams
        .iter()
        .filter(|s| s.kind == "subtitle")
        .map(|s| SubtitleTrack {
            id: format!("stream:{}", s.stream_index),
            codec: s.codec.clone(),
            language: s.language.clone(),
            forced: s.is_forced,
            hearing_impaired: false,
            text: !s
                .codec
                .as_deref()
                .is_some_and(|c| PICTURE_SUBTITLES.contains(&c)),
            external: false,
        })
        .collect();
    subtitles.extend(
        sidecars
            .into_iter()
            .map(|(id, path, language, forced, hi)| {
                let ext = Path::new(&path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase);
                SubtitleTrack {
                    id: format!("sidecar:{id}"),
                    text: !ext
                        .as_deref()
                        .is_some_and(|e| PICTURE_SIDECARS.contains(&e)),
                    codec: ext,
                    language,
                    forced,
                    hearing_impaired: hi,
                    external: true,
                }
            }),
    );
    let file_name = Path::new(&file.relative_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Version {
        file_id: file.id,
        file_name,
        size: file.size,
        container: file.container.as_deref().map(container_name),
        duration_seconds: file.duration_seconds,
        video_stream: video.map(|v| v.stream_index),
        video_codec: video.and_then(|v| v.codec.clone()),
        width: video.and_then(|v| v.width),
        height: video.and_then(|v| v.height),
        hdr_format: video.and_then(|v| v.hdr_format.clone()),
        audio,
        subtitles,
        chapters: player_chapters(
            &chapters,
            file.start_seconds.unwrap_or(0.0),
            file.duration_seconds,
        ),
        trickplay: crate::trickplay::for_file(pool, file.id).await?,
        preferred: false,
        path: Path::new(&file.root_path).join(&file.relative_path),
        frame_rate: video.and_then(|v| v.frame_rate),
        start_seconds: file.start_seconds.unwrap_or(0.0),
        open_gop: keyframes.as_ref().is_some_and(|(_, open)| *open),
        keyframes: keyframes.map(|(k, _)| crate::index::keyframes::decode(&k).into()),
    })
}

/// A file's chapters on the player's timeline, which starts at the file's
/// start time, within its duration. Fewer than two say nothing. A first
/// chapter that starts within a second of the start starts at 0, so one is
/// always playing.
fn player_chapters(
    stored: &[(f64, f64, Option<String>)],
    start: f64,
    duration: Option<f64>,
) -> Vec<Chapter> {
    let end = duration.unwrap_or(f64::INFINITY);
    let chapters: Vec<Chapter> = stored
        .iter()
        .filter_map(|(from, to, title)| {
            let chapter = Chapter {
                start_seconds: (from - start).max(0.0),
                end_seconds: (to - start).min(end),
                title: title.clone().filter(|t| !numbered_only(t)),
            };
            (chapter.end_seconds > chapter.start_seconds).then_some(chapter)
        })
        .collect();
    if chapters.len() < 2 {
        return Vec::new();
    }
    let mut chapters = chapters;
    if chapters[0].start_seconds < 1.0 {
        chapters[0].start_seconds = 0.0;
    }
    chapters
}

/// A title that only numbers the chapter: "Chapter 03", "Kapitel 3", "3",
/// or a time like "00:12:30.000", as muxers write when there's no name.
fn numbered_only(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    if t.contains(':') {
        return t
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | ','));
    }
    const WORDS: [&str; 10] = [
        "chapter",
        "chapitre",
        "kapitel",
        "kapittel",
        "capitolo",
        "capítulo",
        "capitulo",
        "hoofdstuk",
        "rozdział",
        "глава",
    ];
    let rest = WORDS
        .iter()
        .find_map(|w| t.strip_prefix(w))
        .unwrap_or(&t)
        .trim_start_matches([' ', '.', '#']);
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
}

/// A sidecar subtitle's file and its video's ID, if it's known and next to it.
pub async fn sidecar_path(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<(PathBuf, i64)>, sqlx::Error> {
    let row: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT r.path, s.relative_path, s.file_id FROM sidecar s JOIN library_root r ON r.id = s.root_id
         WHERE s.id = ? AND s.kind = 'subtitle' AND s.location = 'root'",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(root, relative, file)| (Path::new(&root).join(relative), file)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Direct,
    Remux,
    Transcode,
}

/// A picture subtitle stream drawn onto the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Burn {
    pub stream: i64,
    /// How much later than the file has them, in milliseconds.
    pub delay_ms: i64,
}

/// What ffmpeg does to the video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoPlan {
    Copy,
    Encode {
        /// Fit within its size, at up to its bitrate.
        preset: &'static Preset,
        tonemap: bool,
        /// A picture subtitle stream to draw onto the video.
        burn_subtitle: Option<Burn>,
    },
}

/// What ffmpeg does to the audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPlan {
    Copy,
    Encode {
        /// `eac3`, `ac3` or `aac`: ffmpeg's name for the codec and its encoder.
        codec: &'static str,
        channels: i64,
        kbps: u32,
    },
}

/// The bitrate of 5.1 converted to E-AC-3 or AC-3, in kbit/s: AC-3's highest,
/// where both are hard to tell from the original.
const SURROUND_KBPS: u32 = 640;
/// The bitrate of stereo AAC when no preset sets it, in kbit/s.
const STEREO_KBPS: u32 = 192;

/// 5.1 for a client that takes it: E-AC-3, or else AC-3.
fn surround(caps: &ClientCaps) -> Option<AudioPlan> {
    if caps.max_audio_channels.is_some_and(|max| max < 6) {
        return None;
    }
    let codec = ["eac3", "ac3"]
        .into_iter()
        .find(|c| has(&caps.audio_codecs, c))?;
    Some(AudioPlan::Encode {
        codec,
        channels: 6,
        kbps: SURROUND_KBPS,
    })
}

/// How one audio track can be sent.
struct AudioChoices {
    plan: AudioPlan,
    quality: AudioQuality,
    options: Vec<AudioQualityOption>,
}

/// Decides how `track` is sent. `direct` when the file could otherwise be
/// played as it is, which carries any codec the client plays; HLS doesn't.
/// `preset` is the video quality picked, if any.
fn decide_audio(
    track: &AudioTrack,
    picked: Option<AudioQuality>,
    preset: Option<&Preset>,
    caps: &ClientCaps,
    direct: bool,
) -> AudioChoices {
    let codec = track.codec.as_deref().unwrap_or("unknown");
    let compact = COMPACT_AUDIO.contains(&codec);
    let many = track.channels.is_some_and(|c| c > 2);
    let fits = !matches!(
        (caps.max_audio_channels, track.channels),
        (Some(max), Some(channels)) if channels > max
    );
    let stereo = AudioPlan::Encode {
        codec: "aac",
        channels: 2,
        kbps: preset.map_or(STEREO_KBPS, |p| p.audio_kbps),
    };
    let surround = surround(caps).filter(|_| many);
    let playable = has(&caps.audio_codecs, codec) && fits;
    let original = if playable && (direct || HLS_AUDIO.contains(&codec)) {
        AudioPlan::Copy
    } else {
        surround.unwrap_or(stereo)
    };

    let mut plans = vec![(AudioQuality::Original, original)];
    if let Some(surround) = surround.filter(|s| !compact && *s != original) {
        plans.push((AudioQuality::Surround, surround));
    }
    if (many || !compact) && stereo != original {
        plans.push((AudioQuality::Stereo, stereo));
    }
    let offered = |quality| plans.iter().find(|(q, _)| *q == quality).copied();
    let chosen = match (picked, preset) {
        (Some(quality), _) => offered(quality),
        (None, Some(p)) if p.stereo() => offered(AudioQuality::Stereo),
        // Lossless sound is only kept with the original video.
        (None, Some(_)) if !compact => offered(AudioQuality::Surround).or_else(|| match original {
            AudioPlan::Copy => offered(AudioQuality::Stereo),
            AudioPlan::Encode { .. } => None,
        }),
        _ => None,
    };
    let (quality, plan) = chosen.unwrap_or(plans[0]);
    let options = plans
        .iter()
        .map(|(id, plan)| match plan {
            AudioPlan::Encode { channels, kbps, .. } if *id != AudioQuality::Original => {
                let layout = if *channels == 2 {
                    "Stereo"
                } else {
                    "5.1"
                };
                AudioQualityOption {
                    id: *id,
                    label: format!("{layout} · {kbps} kbps"),
                    bitrate_kbps: Some(*kbps),
                }
            }
            _ => AudioQualityOption {
                id: *id,
                label: "Original".into(),
                bitrate_kbps: None,
            },
        })
        .collect();
    AudioChoices {
        plan,
        quality,
        options,
    }
}

/// Why `track` is converted, for the player to explain.
fn audio_reason(track: &AudioTrack, plan: AudioPlan, caps: &ClientCaps) -> Option<String> {
    let AudioPlan::Encode {
        codec: to,
        channels: sent,
        ..
    } = plan
    else {
        return None;
    };
    let codec = track.codec.as_deref().unwrap_or("unknown");
    let to = match sent {
        6 => format!("5.1 {}", upper(to)),
        _ if track.channels.is_some_and(|c| c > 2) => format!("stereo {}", upper(to)),
        _ => upper(to),
    };
    Some(match (track.channels, caps.max_audio_channels) {
        (Some(channels), Some(max)) if channels > max && has(&caps.audio_codecs, codec) => {
            format!("{channels}-channel audio is converted to {to}.")
        }
        _ => format!("{} audio is converted to {to}.", upper(codec)),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub mode: Mode,
    pub video: VideoPlan,
    /// The audio stream, and what's done to it.
    pub audio: Option<(i64, AudioPlan)>,
    /// The audio quality in effect, one of `audio_qualities`.
    pub audio_quality: AudioQuality,
    /// The audio quality menu: the original, then what makes the track smaller.
    pub audio_qualities: Vec<AudioQualityOption>,
    /// Why it isn't played directly, for the player to explain.
    pub reasons: Vec<String>,
    /// The preset in effect; none for the original, also when the one picked
    /// wouldn't make this file any smaller.
    pub quality: Option<&'static Preset>,
}

impl Decision {
    /// Draws picture subtitles this much later than the file has them.
    pub fn delay_subtitles(&mut self, by_ms: i64) {
        if let VideoPlan::Encode {
            burn_subtitle: Some(burn),
            ..
        } = &mut self.video
        {
            burn.delay_ms = by_ms;
        }
    }
}

fn upper(codec: &str) -> String {
    match codec {
        "hevc" => "HEVC".into(),
        "h264" => "H.264".into(),
        "eac3" => "E-AC-3".into(),
        "ac3" => "AC-3".into(),
        "truehd" => "TrueHD".into(),
        other => other.to_uppercase(),
    }
}

fn has(list: &[String], value: &str) -> bool {
    list.iter().any(|v| v.eq_ignore_ascii_case(value))
}

/// Decides how `version` plays on a client with `caps`, as if the server kept
/// up with any conversion.
pub fn decide(version: &Version, choice: &Choice, caps: &ClientCaps) -> Decision {
    decide_within(version, choice, caps, &Speeds::default())
}

/// Decides how `version` plays on a client with `caps`. When no quality was
/// picked and the file has to be converted faster than this server can, it
/// steps down to the best preset that keeps up.
pub fn decide_within(
    version: &Version,
    choice: &Choice,
    caps: &ClientCaps,
    speeds: &Speeds,
) -> Decision {
    let decision = decide_once(version, choice, caps, None);
    let VideoPlan::Encode { preset, .. } = decision.video else {
        return decision;
    };
    if choice.picks_quality() || speeds.sustains(version, preset) {
        return decision;
    }
    let lower = PRESETS
        .iter()
        .skip_while(|p| *p != preset)
        .skip(1)
        .find(|p| version.reduced_by(p) && speeds.sustains(version, p));
    let Some(lower) = lower else {
        return decision;
    };
    let mut decision = decide_once(version, choice, caps, Some(lower));
    decision
        .reasons
        .push("This server can't convert it any better in real time.".into());
    decision
}

/// The quality menu for `version` on this client: `Version::qualities`, with
/// those this server can't convert in real time marked unavailable.
pub fn menu(
    version: &Version,
    choice: &Choice,
    caps: &ClientCaps,
    speeds: &Speeds,
) -> Vec<QualityOption> {
    let mut options = version.qualities();
    let Some(class) = version.class() else {
        return options;
    };
    for option in &mut options {
        let picked = Choice {
            quality: Some(option.id.clone()),
            max_height: None,
            ..choice.clone()
        };
        let VideoPlan::Encode { preset, .. } = decide_once(version, &picked, caps, None).video
        else {
            continue;
        };
        if let Some(speed) = speeds.speed(version, preset)
            && speed < SUSTAINED_SPEED
        {
            option.unavailable = Some(format!(
                "This server converts {} to {} at {speed:.1}× real time, too slow to play smoothly.",
                class_name(&class),
                preset.name
            ));
        }
    }
    options
}

/// `step` is a preset the server steps down to because it can't keep up. The
/// connection isn't the limit then, so the audio is left as it was.
fn decide_once(
    version: &Version,
    choice: &Choice,
    caps: &ClientCaps,
    step: Option<&'static Preset>,
) -> Decision {
    let mut reasons = Vec::new();
    let codec = version.video_codec.as_deref().unwrap_or("unknown");

    // Video.
    let mut copy_video = version.video_stream.is_some();
    let mut tonemap = false;
    if !has(&caps.video_codecs, codec) {
        reasons.push(format!("This player can't play {} video.", upper(codec)));
        copy_video = false;
    } else if !HLS_VIDEO.contains(&codec)
        && !has(&caps.containers, version.container.as_deref().unwrap_or(""))
    {
        reasons.push(format!(
            "{} video can't be streamed without converting.",
            upper(codec)
        ));
        copy_video = false;
    }
    if version
        .hdr_format
        .as_deref()
        .is_some_and(|format| !caps.shows_hdr(format))
    {
        reasons.push("HDR is tone-mapped for this player.".into());
        copy_video = false;
        tonemap = true;
    }
    let picked_preset = choice
        .preset()
        .ok()
        .flatten()
        .or(choice.limit())
        .filter(|p| version.reduced_by(p));
    let chosen_preset = step.or(picked_preset);
    if let Some(p) = chosen_preset {
        if version.exceeds(p) {
            reasons.push(format!("Converted down to {}.", p.name));
        } else {
            reasons.push(format!("Converted to {}.", p.label()));
        }
        copy_video = false;
    }
    let preset = chosen_preset.unwrap_or_else(|| version.own_preset());
    let burn = choice
        .subtitle
        .as_deref()
        .and_then(|s| version.subtitles.iter().find(|t| t.id == s))
        .filter(|t| !t.text);
    let burn_subtitle = match burn {
        Some(track) if !track.external => {
            reasons.push("Picture subtitles are drawn onto the video.".into());
            copy_video = false;
            track
                .id
                .strip_prefix("stream:")
                .and_then(|i| i.parse().ok())
                .map(|stream| Burn {
                    stream,
                    delay_ms: 0,
                })
        }
        _ => None,
    };
    if !copy_video && version.hdr_format.is_some() {
        // Encoding to 8-bit H.264 always needs SDR.
        tonemap = true;
    }

    // Audio.
    let chosen = choice
        .audio_stream
        .and_then(|i| version.audio.iter().find(|a| a.index == i))
        .or_else(|| version.audio.iter().find(|a| a.is_default))
        .or(version.audio.first());
    let first_audio = version.audio.first().map(|a| a.index);
    // Container: only for playing directly.
    let container = version.container.as_deref().unwrap_or("unknown");
    let container_ok = has(&caps.containers, container);
    let other_audio = chosen.map(|a| a.index) != first_audio;
    let audio = chosen.map(|track| {
        let direct = copy_video && container_ok && !other_audio;
        let audio = decide_audio(track, choice.audio_quality, picked_preset, caps, direct);
        reasons.extend(audio_reason(track, audio.plan, caps));
        (track.index, audio)
    });
    let convert_audio = audio
        .as_ref()
        .is_some_and(|(_, a)| a.plan != AudioPlan::Copy);
    let mut repackaged = Vec::new();
    if !container_ok {
        repackaged.push(format!(
            "The {container} container is repackaged for this player."
        ));
    }
    if other_audio && !convert_audio {
        repackaged.push("Another audio track is picked, so the file is repackaged.".into());
    }
    let mode = if !copy_video {
        Mode::Transcode
    } else if !container_ok || convert_audio || other_audio {
        // Repackaged into HLS, a segment may start at any keyframe.
        if version.open_gop && !has(&caps.open_gop, codec) {
            reasons.push(format!(
                "This player can't start {} video partway through, so it's converted.",
                upper(codec)
            ));
            copy_video = false;
            if version.hdr_format.is_some() {
                tonemap = true;
            }
            Mode::Transcode
        } else {
            reasons.append(&mut repackaged);
            Mode::Remux
        }
    } else {
        Mode::Direct
    };
    let video = if copy_video {
        VideoPlan::Copy
    } else {
        VideoPlan::Encode {
            preset,
            tonemap,
            burn_subtitle,
        }
    };
    Decision {
        mode,
        video,
        audio: audio.as_ref().map(|(index, a)| (*index, a.plan)),
        audio_quality: audio
            .as_ref()
            .map_or(AudioQuality::Original, |(_, a)| a.quality),
        audio_qualities: audio.map(|(_, a)| a.options).unwrap_or_default(),
        reasons,
        quality: chosen_preset,
    }
}

/// How HDR is tone-mapped to SDR, fastest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tonemapper {
    /// libplacebo on a Vulkan GPU, which scales too, from frames the GPU
    /// decoded where it can.
    Libplacebo,
    /// jellyfin-ffmpeg's SIMD tone mapper, on the CPU.
    Tonemapx,
    /// zscale and tonemap, which any ffmpeg has: the slowest.
    Zscale,
}

impl Tonemapper {
    /// `auto` (none), `libplacebo`, `tonemapx` or `zscale`.
    pub fn parse(value: &str) -> Option<Option<Tonemapper>> {
        match value.trim() {
            "" | "auto" => Some(None),
            "libplacebo" | "gpu" => Some(Some(Tonemapper::Libplacebo)),
            "tonemapx" => Some(Some(Tonemapper::Tonemapx)),
            "zscale" | "software" => Some(Some(Tonemapper::Zscale)),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tonemapper::Libplacebo => "libplacebo",
            Tonemapper::Tonemapx => "tonemapx",
            Tonemapper::Zscale => "zscale",
        }
    }

    /// The filters that tone-map a frame, after any scaling.
    fn filter(self) -> &'static str {
        match self {
            Tonemapper::Libplacebo => TONEMAP_LIBPLACEBO,
            Tonemapper::Tonemapx => TONEMAP_TONEMAPX,
            Tonemapper::Zscale => TONEMAP,
        }
    }

    /// ffmpeg arguments that tone-map a moment of HDR test picture, to check it
    /// works before relying on it. For libplacebo, on the Vulkan device ffmpeg
    /// picks, which the verbose log names (`Device 0 selected: … (discrete)`).
    pub fn test_args(self) -> Vec<String> {
        let mut args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "verbose"]
            .map(String::from)
            .to_vec();
        if self == Tonemapper::Libplacebo {
            args.extend(
                ["-init_hw_device", "vulkan=vk", "-filter_hw_device", "vk"].map(String::from),
            );
        }
        args.extend(
            [
                "-f",
                "lavfi",
                "-i",
                "testsrc2=duration=0.2:size=320x240:rate=10,format=yuv420p10le,\
                 setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc",
                "-vf",
            ]
            .map(String::from),
        );
        args.push(match self {
            Tonemapper::Libplacebo => format!("libplacebo={}", self.filter()),
            _ => self.filter().into(),
        });
        args.extend(["-f", "null", "-"].map(String::from));
        args
    }
}

/// The Vulkan device in a verbose ffmpeg log, and whether it's a real GPU
/// rather than one emulated on the CPU (llvmpipe).
pub fn vulkan_device(log: &str) -> Option<(String, bool)> {
    let line = log
        .lines()
        .find_map(|l| l.split_once(" selected: ").map(|(_, d)| d))?;
    let name = line.split(" (").next().unwrap_or(line).trim().to_string();
    Some((name, !line.contains("(software)")))
}

/// libplacebo's tone mapping and output, after its size options.
const TONEMAP_LIBPLACEBO: &str = "tonemapping=bt.2390:colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv:format=yuv420p";
/// jellyfin-ffmpeg's tone mapper, as Jellyfin sets it up.
const TONEMAP_TONEMAPX: &str =
    "tonemapx=tonemap=bt2390:desat=0:peak=100:t=bt709:m=bt709:p=bt709:r=tv:format=yuv420p";

/// Everything that can move off the CPU: the encoder, the tone mapper and, with
/// libplacebo, decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accel {
    pub encoder: HwAccel,
    pub tonemapper: Tonemapper,
    /// Codecs to decode on the GPU (Vulkan) when tone mapping with libplacebo,
    /// so frames stay there: those it decoded in a test. Not with picture
    /// subtitles, which are drawn on the CPU.
    pub gpu_decode: Vec<String>,
}

impl From<HwAccel> for Accel {
    fn from(encoder: HwAccel) -> Accel {
        Accel {
            encoder,
            tonemapper: Tonemapper::Zscale,
            gpu_decode: Vec::new(),
        }
    }
}

impl Accel {
    /// `h264_nvenc · libplacebo · vulkan decode (h264, hevc)`: what speeds
    /// depend on.
    pub fn describe(&self) -> String {
        let mut out = format!("{} · {}", self.encoder.encoder(), self.tonemapper.name());
        if !self.gpu_decode.is_empty() {
            out.push_str(&format!(
                " · vulkan decode ({})",
                self.gpu_decode.join(", ")
            ));
        }
        out
    }

    /// As it applies to `codec`: decoding on the GPU only if it's one the GPU
    /// decodes, and `allowed`.
    pub fn for_codec(&self, codec: &str, allowed: bool) -> Accel {
        let mut out = self.clone();
        out.gpu_decode.retain(|c| allowed && c == codec);
        out
    }

    /// What to try in turn when ffmpeg fails to start a stream: this, then
    /// without decoding on the GPU, then all on the CPU with `cpu_tonemapper`.
    pub fn ladder(&self, cpu_tonemapper: Tonemapper) -> Vec<Accel> {
        let mut out = vec![self.clone()];
        if !self.gpu_decode.is_empty() {
            out.push(Accel {
                gpu_decode: Vec::new(),
                ..self.clone()
            });
        }
        let cpu = Accel {
            encoder: HwAccel::Software,
            tonemapper: cpu_tonemapper,
            gpu_decode: Vec::new(),
        };
        if !out.contains(&cpu) {
            out.push(cpu);
        }
        out
    }
}

/// Hardware video encoding, for the H.264 encode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HwAccel {
    Software,
    Vaapi { device: String },
    Nvenc,
    Qsv,
}

impl HwAccel {
    /// `none`, `vaapi` (or `vaapi:/dev/dri/renderD129`), `nvenc` or `qsv`. Not
    /// `auto`, which `candidates` serves.
    pub fn parse(value: &str) -> Option<HwAccel> {
        match value.trim() {
            "none" | "software" => Some(HwAccel::Software),
            "vaapi" => Some(HwAccel::Vaapi {
                device: "/dev/dri/renderD128".into(),
            }),
            "nvenc" => Some(HwAccel::Nvenc),
            "qsv" => Some(HwAccel::Qsv),
            other => other.strip_prefix("vaapi:").map(|device| HwAccel::Vaapi {
                device: device.into(),
            }),
        }
    }

    /// The hardware encoders this machine might have, to try in turn: NVIDIA,
    /// Intel's Quick Sync, then VA-API on each GPU (Intel or AMD).
    pub fn candidates() -> Vec<HwAccel> {
        let mut out = Vec::new();
        if !cfg!(target_os = "linux") {
            return vec![HwAccel::Nvenc, HwAccel::Qsv];
        }
        if Path::new("/dev/nvidia0").exists() {
            out.push(HwAccel::Nvenc);
        }
        let mut renders: Vec<String> = std::fs::read_dir("/dev/dri")
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().to_string_lossy().into_owned())
            .filter(|p| p.contains("renderD"))
            .collect();
        renders.sort();
        if !renders.is_empty() {
            out.push(HwAccel::Qsv);
        }
        out.extend(renders.into_iter().map(|device| HwAccel::Vaapi { device }));
        out
    }

    /// As `parse` takes it: `none`, `nvenc`, `qsv`, `vaapi:<device>`.
    pub fn value(&self) -> String {
        match self {
            HwAccel::Software => "none".into(),
            HwAccel::Vaapi { device } => format!("vaapi:{device}"),
            HwAccel::Nvenc => "nvenc".into(),
            HwAccel::Qsv => "qsv".into(),
        }
    }

    /// For people: `NVIDIA (NVENC)`, `VA-API (/dev/dri/renderD128)`.
    pub fn describe(&self) -> String {
        match self {
            HwAccel::Software => "Software (x264)".into(),
            HwAccel::Vaapi { device } => format!("VA-API ({device})"),
            HwAccel::Nvenc => "NVIDIA (NVENC)".into(),
            HwAccel::Qsv => "Intel Quick Sync".into(),
        }
    }

    fn global_args(&self) -> Vec<String> {
        match self {
            HwAccel::Vaapi { device } => vec!["-vaapi_device".into(), device.clone()],
            HwAccel::Qsv => ["-init_hw_device", "qsv=hw", "-filter_hw_device", "hw"]
                .map(String::from)
                .to_vec(),
            _ => Vec::new(),
        }
    }

    /// The end of the filter chain: pixel format, and the upload to the GPU.
    fn upload(&self) -> &'static str {
        match self {
            HwAccel::Software | HwAccel::Nvenc => "format=yuv420p",
            HwAccel::Vaapi { .. } => "format=nv12,hwupload",
            HwAccel::Qsv => "format=nv12,hwupload=extra_hw_frames=64",
        }
    }

    /// ffmpeg's name for the H.264 encoder.
    pub fn encoder(&self) -> &'static str {
        match self {
            HwAccel::Software => "libx264",
            HwAccel::Vaapi { .. } => "h264_vaapi",
            HwAccel::Nvenc => "h264_nvenc",
            HwAccel::Qsv => "h264_qsv",
        }
    }

    fn encoder_args(&self, bitrate: u32) -> Vec<String> {
        let rate = format!("{bitrate}k");
        let buffer = format!("{}k", bitrate * 2);
        let mut args = vec!["-c:v".to_string(), self.encoder().to_string()];
        args.extend(match self {
            // x264 holds back a frame per thread before writing any; its default
            // on a many-core machine (1.5 per core) delays the first segment.
            HwAccel::Software => [
                "-preset",
                "veryfast",
                "-crf",
                "22",
                "-profile:v",
                "high",
                "-threads:v",
                "8",
            ]
            .map(String::from)
            .to_vec(),
            HwAccel::Vaapi { .. } => ["-b:v", &rate].map(String::from).to_vec(),
            // Forced keyframes are plain I-frames on NVENC and QSV unless asked
            // for as IDR frames, and segments are only cut at IDR frames.
            HwAccel::Nvenc => [
                "-preset",
                "p4",
                "-cq",
                "23",
                "-b:v",
                "0",
                "-forced-idr",
                "1",
            ]
            .map(String::from)
            .to_vec(),
            HwAccel::Qsv => ["-preset", "veryfast", "-forced_idr", "1", "-b:v", &rate]
                .map(String::from)
                .to_vec(),
        });
        args.extend(["-maxrate".into(), rate, "-bufsize".into(), buffer]);
        args
    }

    /// ffmpeg arguments that encode a moment of test picture, to check the
    /// hardware works before relying on it.
    pub fn test_args(&self) -> Vec<String> {
        let mut args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
            .map(String::from)
            .to_vec();
        args.extend(self.global_args());
        args.extend(
            [
                "-f",
                "lavfi",
                "-i",
                "testsrc2=duration=0.2:size=320x240:rate=10",
                "-vf",
            ]
            .map(String::from),
        );
        args.push(self.upload().into());
        args.extend(self.encoder_args(1000));
        args.extend(["-f", "null", "-"].map(String::from));
        args
    }
}

/// Audio cut from the very start of a file when it's converted, in seconds.
/// The encoder's first packet is timed before its input (1024 samples for AAC,
/// 256 for E-AC-3 and AC-3),
/// so a stream from 0 would start at a negative time, which Media3 refuses in an
/// fMP4 fragment. This is 1024 samples at 7350 Hz, AAC's lowest rate. Only for
/// piped runs, which keep the file's times, so a run that starts later loses
/// nothing; the HLS muxer shifts its own times instead.
const PRIMING_TRIM: &str = "0.140";

/// What an HLS stream is made of, for the player to show beside the source.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct StreamOutput {
    /// The video codec sent: the file's own when copied, otherwise `h264`.
    pub video_codec: Option<String>,
    /// The H.264 encoder (`libx264`, `h264_nvenc`…); none when the video is copied.
    pub video_encoder: Option<String>,
    /// The height the video is encoded at; the file's own when copied.
    pub height: Option<i64>,
    /// The width the video is encoded at; the file's own when copied.
    pub width: Option<i64>,
    /// The encoder's bitrate ceiling, in kbit/s.
    pub max_bitrate_kbps: Option<u32>,
    pub tonemap: bool,
    /// What tone-maps: `libplacebo` (on the GPU), `tonemapx` or `zscale`.
    pub tonemapper: Option<String>,
    /// The video is decoded on the GPU.
    pub gpu_decode: bool,
    /// A picture subtitle drawn onto the video.
    pub burned_subtitle: bool,
    /// The audio codec sent: the track's own when copied, otherwise `eac3`,
    /// `ac3` or `aac`.
    pub audio_codec: Option<String>,
    pub audio_channels: Option<i64>,
    /// Set when the audio is converted.
    pub audio_bitrate_kbps: Option<u32>,
    pub segment_seconds: u32,
    /// The length of the first segments, when shorter.
    pub initial_segment_seconds: Option<u32>,
}

/// What `hls_args` makes of `version` under `decision`.
pub fn stream_output(version: &Version, decision: &Decision, accel: &Accel) -> StreamOutput {
    let hw = &accel.encoder;
    let audio = decision
        .audio
        .and_then(|(index, plan)| Some((version.audio.iter().find(|a| a.index == index)?, plan)));
    let (audio_codec, audio_channels, audio_bitrate_kbps) = match audio {
        Some((
            _,
            AudioPlan::Encode {
                codec,
                channels,
                kbps,
            },
        )) => (Some(codec.to_string()), Some(channels), Some(kbps)),
        Some((track, AudioPlan::Copy)) => (track.codec.clone(), track.channels, None),
        None => (None, None, None),
    };
    let mut output = StreamOutput {
        video_codec: version.video_codec.clone(),
        video_encoder: None,
        height: version.height,
        width: version.width,
        max_bitrate_kbps: None,
        tonemap: false,
        tonemapper: None,
        gpu_decode: false,
        burned_subtitle: false,
        audio_codec,
        audio_channels,
        audio_bitrate_kbps,
        segment_seconds: SEGMENT_SECONDS,
        initial_segment_seconds: None,
    };
    if let VideoPlan::Encode {
        preset,
        tonemap,
        burn_subtitle,
    } = &decision.video
    {
        output.video_codec = Some("h264".into());
        output.video_encoder = Some(hw.encoder().into());
        output.height = version.height_in(preset).or(Some(preset.height));
        output.width = version.width_in(preset);
        output.max_bitrate_kbps = Some(preset.video_kbps);
        output.tonemap = *tonemap;
        output.tonemapper = tonemap.then(|| accel.tonemapper.name().into());
        output.gpu_decode = gpu_decodes(accel, version, &decision.video);
        output.burned_subtitle = burn_subtitle.is_some();
        output.initial_segment_seconds = Some(INITIAL_SEGMENT_SECONDS);
    }
    output
}

/// The full-length layout of a stream (`hls::Layout`), for a file of known
/// duration: encoded video, or copied video whose keyframes are known. Copied
/// video can only be cut at those, so without them it gets a playlist that
/// grows as ffmpeg works.
pub fn full_length(version: &Version, decision: &Decision) -> Option<crate::hls::Layout> {
    let duration = version.duration_seconds?;
    match (&decision.video, version.video_stream) {
        (VideoPlan::Encode { .. }, _) => crate::hls::Layout::new(duration),
        // Cut where the video can be cut, on a timeline starting at 0.
        (VideoPlan::Copy, Some(_)) => {
            let keyframes: Vec<f64> = version
                .keyframes
                .as_deref()?
                .iter()
                .map(|t| t - version.start_seconds)
                .collect();
            crate::hls::Layout::from_keyframes(&keyframes, duration)
        }
        (VideoPlan::Copy, None) => None,
    }
}

/// The main playlist's variant, from the init segment ffmpeg wrote (`init`),
/// which has the video's profile, level and size.
pub fn hls_variant(version: &Version, decision: &Decision, init: &[u8]) -> crate::hls::Variant {
    let (video, resolution) = match crate::mp4::video_codec(init) {
        Some((codec, size)) => (Some(codec), size),
        None => (None, None),
    };
    let video_kbps = match &decision.video {
        VideoPlan::Encode { preset, .. } => preset.video_kbps,
        VideoPlan::Copy => version.bitrate_kbps().unwrap_or(0),
    };
    let (audio, audio_kbps) = match decision.audio {
        Some((_, AudioPlan::Encode { codec, kbps, .. })) => (crate::hls::audio_codec(codec), kbps),
        Some((index, AudioPlan::Copy)) => {
            let codec = version
                .audio
                .iter()
                .find(|a| a.index == index)
                .and_then(|a| a.codec.as_deref());
            // Copied audio's bitrate isn't known: Dolby Digital's highest.
            (codec.and_then(crate::hls::audio_codec), 640)
        }
        None => (None, 0),
    };
    // A variant whose codecs are partly known lists none, rather than misleading.
    let codecs = match (video, audio, decision.audio.is_some()) {
        (Some(v), Some(a), true) => vec![v, a.to_string()],
        (Some(v), _, false) => vec![v],
        _ => Vec::new(),
    };
    let video_range = match (&decision.video, version.hdr_format.as_deref()) {
        // Encoding to 8-bit H.264 always tone-maps to SDR.
        (VideoPlan::Encode { .. }, _) | (_, None) => "SDR",
        (VideoPlan::Copy, Some("hlg")) => "HLG",
        (VideoPlan::Copy, Some(_)) => "PQ",
    };
    crate::hls::Variant {
        bandwidth: u64::from(video_kbps + audio_kbps) * 1000,
        codecs,
        resolution,
        frame_rate: version.frame_rate,
        video_range,
    }
}

/// Whether `video` is decoded on the GPU: tone mapping with libplacebo, a codec
/// the GPU decodes, and nothing to draw on the CPU first.
fn gpu_decodes(accel: &Accel, version: &Version, video: &VideoPlan) -> bool {
    matches!(
        video,
        VideoPlan::Encode {
            tonemap: true,
            burn_subtitle: None,
            ..
        }
    ) && accel.tonemapper == Tonemapper::Libplacebo
        && version
            .video_codec
            .as_ref()
            .is_some_and(|c| accel.gpu_decode.contains(c))
}

/// Software tone mapping from PQ or HLG to SDR BT.709.
pub(crate) const TONEMAP: &str = "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv";

/// Where an ffmpeg run of an HLS stream starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    /// This many seconds into the file, with the stream's time 0 there, in a
    /// playlist that grows as ffmpeg works (`index.m3u8`). For copied video
    /// without a keyframe list.
    From(f64),
    /// At segment `k` of the full-length layout (`hls::Layout`), which starts
    /// this many seconds in, timed as the file. Encoded video goes to ffmpeg's
    /// HLS muxer, whose playlist (`ffmpeg.m3u8`) only says which segments are
    /// done; its init segment is `init-{k}.mp4`, so a run started later
    /// doesn't rewrite the one players have. Copied video goes to stdout as
    /// fragmented MP4, a fragment at each keyframe, for the server to put
    /// into segments.
    Segment(usize, f64),
}

/// The ffmpeg arguments (without the program) that write an HLS stream into
/// `out_dir`.
pub fn hls_args(
    version: &Version,
    decision: &Decision,
    start: Start,
    out_dir: &Path,
    accel: &Accel,
) -> Vec<String> {
    let hw = &accel.encoder;
    let mut args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
        .map(String::from)
        .to_vec();
    let encoding = matches!(decision.video, VideoPlan::Encode { .. });
    if encoding {
        args.extend(hw.global_args());
    }
    let gpu_decode = gpu_decodes(accel, version, &decision.video);
    if gpu_decode {
        args.extend(["-hwaccel", "vulkan", "-hwaccel_output_format", "vulkan"].map(String::from));
    }
    let (seconds, first) = match start {
        Start::From(seconds) => (seconds, None),
        Start::Segment(k, seconds) => (seconds, Some(k)),
    };
    // Copied video of a full-length playlist goes to stdout.
    let piped = first.is_some() && matches!(decision.video, VideoPlan::Copy);
    let seconds = if piped {
        copy_seek(version, seconds)
    } else {
        seconds
    };
    if seconds > 0.0 {
        args.extend(["-ss".into(), format!("{seconds:.3}")]);
    }
    let input = version.path.to_string_lossy().into_owned();
    args.extend(["-i".into(), input.clone()]);
    if let VideoPlan::Encode {
        burn_subtitle: Some(burn),
        ..
    } = &decision.video
        && burn.delay_ms != 0
    {
        // The file again, read from as much earlier as its subtitles are later,
        // so ones from before the start are there too. What's left is for a
        // start too close to the file's. One on screen right at the start is
        // missing, as ffmpeg seeks past where it begins.
        let from = seconds - burn.delay_ms as f64 / 1000.0;
        let seek = from.max(0.0);
        args.extend(["-itsoffset".into(), format!("{:.3}", seek - from)]);
        args.extend(["-ss".into(), format!("{seek:.3}")]);
        args.extend(["-vn", "-an", "-i"].map(String::from));
        args.push(input);
    }

    match (&decision.video, version.video_stream) {
        (VideoPlan::Copy, Some(v)) => {
            args.extend([
                "-map".into(),
                format!("0:{v}"),
                "-c:v".into(),
                "copy".into(),
            ]);
            if version.video_codec.as_deref() == Some("hevc") {
                // Safari only plays HEVC in fMP4 tagged hvc1.
                args.extend(["-tag:v".into(), "hvc1".into()]);
            }
        }
        (
            VideoPlan::Encode {
                preset,
                tonemap,
                burn_subtitle,
            },
            Some(v),
        ) => {
            let mut graph = match burn_subtitle {
                Some(Burn { stream, delay_ms }) => {
                    let input = i32::from(*delay_ms != 0);
                    format!("[0:{v}][{input}:{stream}]overlay")
                }
                None => format!("[0:{v}]null"),
            };
            // Fitted in the box, so a wide film is limited by its width.
            let (box_w, box_h) = version.box_for(preset);
            let fit = format!(
                "'min(iw,{box_w})':'min(ih,{box_h})':force_original_aspect_ratio=decrease:force_divisible_by=2"
            );
            if *tonemap && accel.tonemapper == Tonemapper::Libplacebo {
                // libplacebo scales as it tone-maps, on the GPU.
                let fit =
                    fit.replacen("'min(iw", "w='min(iw", 1)
                        .replacen(":'min(ih", ":h='min(ih", 1);
                graph.push_str(&format!(",libplacebo={fit}:{TONEMAP_LIBPLACEBO}"));
                if gpu_decode {
                    graph.push_str(",hwdownload,format=yuv420p");
                }
            } else {
                // Scaled down before tone mapping, the slowest filter by far:
                // 4K to 1080p first makes it a quarter of the work.
                graph.push_str(&format!(",scale={fit}"));
                if *tonemap {
                    graph.push(',');
                    graph.push_str(accel.tonemapper.filter());
                }
            }
            graph.push(',');
            graph.push_str(hw.upload());
            graph.push_str("[v]");
            args.extend(["-filter_complex".into(), graph, "-map".into(), "[v]".into()]);
            args.extend(hw.encoder_args(preset.video_kbps));
            // A keyframe at every segment boundary, so segments start cleanly:
            // every second at first, then every segment. `t` counts from this
            // run's start, and `n_forced` from its first segment.
            let (init, seg) = (INITIAL_SEGMENT_SECONDS, SEGMENT_SECONDS);
            let short = seg / init;
            let (k, at) = match first {
                Some(k) => (k, format!("{seconds:.3}")),
                // A growing playlist is timed from where it starts.
                None => (0, "0".to_string()),
            };
            let n = format!("(n_forced+{k})");
            args.extend([
                "-force_key_frames".into(),
                format!(
                    "expr:gte(t+{at},if(lt({n},{short}),{n}*{init},{seg}+({n}-{short})*{seg}))"
                ),
            ]);
            if k < short as usize {
                // Only when encoding: copied video would be cut at every source
                // keyframe for the whole stream.
                args.extend(["-hls_init_time".into(), init.to_string()]);
            }
        }
        _ => {}
    }

    if let Some((index, plan)) = decision.audio {
        args.extend(["-map".into(), format!("0:{index}")]);
        if let AudioPlan::Encode {
            codec,
            channels,
            kbps,
        } = plan
        {
            if piped {
                args.extend(["-af".into(), format!("atrim=start={PRIMING_TRIM}")]);
            }
            args.extend(["-c:a".into(), codec.into()]);
            args.extend(["-ac".into(), channels.to_string()]);
            args.extend(["-b:a".into(), format!("{kbps}k")]);
        } else {
            args.extend(["-c:a".into(), "copy".into()]);
        }
    }

    if piped {
        // The file's own timestamps, so the server can tell which keyframe
        // each fragment starts at; the seek may land a keyframe or so early.
        args.extend(["-copyts", "-avoid_negative_ts", "disabled"].map(String::from));
    } else if let Some(k) = first {
        // On the file's timeline, so each run's segments fit the playlist.
        // Without `frag_discont`, each fragment's decode time (`tfdt`) counts
        // from the run's start and the offset goes into the init segment's
        // edit list, so every run's segments would claim the same times.
        args.extend([
            "-output_ts_offset".into(),
            format!("{seconds:.3}"),
            "-hls_segment_options".into(),
            "movflags=+frag_discont".into(),
            "-start_number".into(),
            k.to_string(),
        ]);
    }
    let common = [
        "-sn",
        "-dn",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-max_muxing_queue_size",
        "2048",
    ];
    if piped {
        // A fragment at each keyframe. `frag_discont` keeps the timestamps in
        // each fragment's decode time, and `delay_moov` writes the edit list
        // that takes out the B-frame delay, as the HLS muxer does.
        args.extend(common.map(String::from));
        args.extend(
            [
                "-f",
                "mp4",
                "-movflags",
                "+frag_keyframe+empty_moov+default_base_moof+frag_discont+delay_moov",
                "pipe:1",
            ]
            .map(String::from),
        );
        return args;
    }
    let dir = out_dir.to_string_lossy();
    let (init_name, playlist) = match first {
        Some(k) => (format!("init-{k}.mp4"), "ffmpeg.m3u8"),
        None => ("init.mp4".to_string(), "index.m3u8"),
    };
    args.extend(common.map(String::from));
    args.extend(
        [
            "-f",
            "hls",
            "-hls_time",
            &SEGMENT_SECONDS.to_string(),
            "-hls_segment_type",
            "fmp4",
            "-hls_playlist_type",
            "event",
            "-hls_flags",
            "independent_segments+temp_file",
            "-hls_fmp4_init_filename",
            &init_name,
            "-hls_segment_filename",
            &format!("{dir}/seg%05d.m4s"),
            &format!("{dir}/{playlist}"),
        ]
        .map(String::from),
    );
    args
}

/// Where a run of copied video starting at `at` seeks to: two keyframes
/// before it. Audio starts where the seek asks and video at a keyframe before
/// that, and ffmpeg's first fragment waits for the audio (`delay_moov`), so it
/// runs on past the keyframe after the seek point. Starting two back, that
/// first fragment ends at or before the keyframe before `at`, and the server
/// drops it; the fragments from `at` on are the playlist's segments.
fn copy_seek(version: &Version, at: f64) -> f64 {
    let Some(keyframes) = version.keyframes.as_deref() else {
        return 0.0;
    };
    let up_to = keyframes
        .iter()
        .take_while(|t| **t - version.start_seconds <= at + 0.001)
        .count();
    match up_to.checked_sub(3) {
        Some(i) => (keyframes[i] - version.start_seconds).max(0.0),
        None => 0.0,
    }
}

/// The ffmpeg arguments (without the program) that write one subtitle stream of
/// `input` as WebVTT to stdout, timed from `start` seconds in.
pub fn webvtt_args(input: &Path, stream: Option<i64>, start: f64) -> Vec<String> {
    let mut args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
        .map(String::from)
        .to_vec();
    if start > 0.0 {
        args.extend(["-ss".into(), format!("{start:.3}")]);
    }
    args.extend(["-i".into(), input.to_string_lossy().into_owned()]);
    let map = match stream {
        Some(index) => format!("0:{index}"),
        None => "0:s:0".into(),
    };
    args.extend(["-map".into(), map]);
    args.extend(["-c:s", "webvtt", "-f", "webvtt", "pipe:1"].map(String::from));
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEREO: AudioPlan = AudioPlan::Encode {
        codec: "aac",
        channels: 2,
        kbps: 192,
    };
    const SURROUND: AudioPlan = AudioPlan::Encode {
        codec: "eac3",
        channels: 6,
        kbps: 640,
    };

    /// An Android TV box with a receiver.
    fn receiver() -> ClientCaps {
        let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
        ClientCaps {
            containers: list(&["mp4", "mkv"]),
            video_codecs: list(&["h264", "hevc"]),
            audio_codecs: list(&["aac", "flac", "ac3", "eac3", "dts", "truehd"]),
            ..ClientCaps::default()
        }
    }

    fn surround_file(codec: &str) -> Version {
        let mut file = sized(1920, 1080, 30.0);
        file.container = Some("mkv".into());
        file.audio[0].codec = Some(codec.into());
        file.audio[0].channels = Some(8);
        file
    }

    fn audio_ids(d: &Decision) -> Vec<AudioQuality> {
        d.audio_qualities.iter().map(|o| o.id).collect()
    }

    #[test]
    fn lossless_surround_plays_directly() {
        use AudioQuality::{Original, Stereo, Surround};
        for codec in ["dts", "truehd"] {
            let d = decide(&surround_file(codec), &Choice::default(), &receiver());
            assert_eq!(
                (d.mode, d.audio),
                (Mode::Direct, Some((1, AudioPlan::Copy)))
            );
            assert_eq!(d.reasons, Vec::<String>::new());
            assert_eq!(audio_ids(&d), [Original, Surround, Stereo]);
        }
        // HLS can't carry it.
        let mut caps = receiver();
        caps.containers.clear();
        let d = decide(&surround_file("dts"), &Choice::default(), &caps);
        assert_eq!((d.mode, d.audio), (Mode::Remux, Some((1, SURROUND))));
        assert_eq!(d.reasons[0], "DTS audio is converted to 5.1 E-AC-3.");
        // Already as good as 5.1 gets, so that isn't offered twice.
        assert_eq!(
            (d.audio_quality, audio_ids(&d)),
            (Original, vec![Original, Stereo])
        );
    }

    #[test]
    fn surround_is_converted_to_what_the_client_takes() {
        let mut caps = receiver();
        caps.containers.clear();
        let audio = |caps: &ClientCaps| {
            decide(&surround_file("truehd"), &Choice::default(), caps)
                .audio
                .unwrap()
                .1
        };
        caps.max_audio_channels = Some(6);
        assert_eq!(audio(&caps), SURROUND);
        caps.max_audio_channels = Some(2);
        assert_eq!(audio(&caps), STEREO);
        caps.max_audio_channels = None;
        caps.audio_codecs = vec!["aac".into(), "ac3".into()];
        assert!(matches!(
            audio(&caps),
            AudioPlan::Encode {
                codec: "ac3",
                channels: 6,
                ..
            }
        ));
        caps.audio_codecs = vec!["aac".into()];
        assert_eq!(audio(&caps), STEREO);
        // A stereo track isn't made into surround.
        let mut file = surround_file("dts");
        file.audio[0].channels = Some(2);
        let d = decide(
            &file,
            &Choice::default(),
            &ClientCaps {
                containers: Vec::new(),
                ..receiver()
            },
        );
        assert_eq!(d.audio, Some((1, STEREO)));
    }

    #[test]
    fn a_smaller_audio_quality_can_be_picked() {
        let pick = |file: &Version, quality| {
            let choice = Choice {
                audio_quality: Some(quality),
                ..Choice::default()
            };
            decide(file, &choice, &receiver())
        };
        let d = pick(&surround_file("truehd"), AudioQuality::Surround);
        assert_eq!((d.mode, d.audio), (Mode::Remux, Some((1, SURROUND))));
        assert_eq!(d.audio_quality, AudioQuality::Surround);
        let d = pick(&surround_file("truehd"), AudioQuality::Stereo);
        assert_eq!((d.mode, d.audio), (Mode::Remux, Some((1, STEREO))));
        // AC-3 has nothing to gain from being converted to 5.1.
        let d = pick(&surround_file("ac3"), AudioQuality::Surround);
        assert_eq!(
            (d.mode, d.audio_quality),
            (Mode::Direct, AudioQuality::Original)
        );
        assert_eq!(
            audio_ids(&d),
            [AudioQuality::Original, AudioQuality::Stereo]
        );
    }

    #[test]
    fn audio_follows_the_video_quality() {
        let at = |codec: &str, quality: &str, audio_quality| {
            let choice = Choice {
                quality: Some(quality.into()),
                audio_quality,
                ..Choice::default()
            };
            decide(&surround_file(codec), &choice, &receiver())
        };
        assert_eq!(at("flac", "1080p", None).audio, Some((1, SURROUND)));
        assert_eq!(at("ac3", "1080p", None).audio, Some((1, AudioPlan::Copy)));
        for (preset, rate) in [("720p", 160), ("480p", 128)] {
            let d = at("ac3", preset, None);
            assert_eq!(d.audio_quality, AudioQuality::Stereo);
            assert!(matches!(
                d.audio,
                Some((1, AudioPlan::Encode { codec: "aac", channels: 2, kbps })) if kbps == rate
            ));
        }
        // Unless it's picked.
        let d = at("ac3", "720p", Some(AudioQuality::Original));
        assert_eq!(d.audio, Some((1, AudioPlan::Copy)));
        let d = at("dts", "720p", Some(AudioQuality::Original));
        assert_eq!(d.audio, Some((1, SURROUND)));
    }

    fn chrome() -> ClientCaps {
        ClientCaps {
            containers: vec!["mp4".into(), "webm".into()],
            video_codecs: vec!["h264".into(), "vp9".into(), "av1".into()],
            audio_codecs: vec!["aac".into(), "mp3".into(), "opus".into(), "flac".into()],
            ..ClientCaps::default()
        }
    }

    fn version(container: &str, video: &str, audio: &[&str]) -> Version {
        Version {
            preferred: false,
            file_id: 1,
            file_name: "f".into(),
            size: 1,
            container: Some(container.into()),
            duration_seconds: Some(60.0),
            video_stream: Some(0),
            video_codec: Some(video.into()),
            width: Some(1920),
            height: Some(1080),
            hdr_format: None,
            audio: audio
                .iter()
                .enumerate()
                .map(|(i, codec)| AudioTrack {
                    index: i as i64 + 1,
                    codec: Some((*codec).into()),
                    language: None,
                    channels: Some(2),
                    is_default: i == 0,
                })
                .collect(),
            subtitles: Vec::new(),
            path: "/media/f.mkv".into(),
            frame_rate: Some(24.0),
            start_seconds: 0.0,
            keyframes: None,
            open_gop: false,
            chapters: Vec::new(),
            trickplay: None,
        }
    }

    #[test]
    fn remuxing_honours_audio_codecs() {
        // Opus can go in HLS, but this client (say, AVPlayer) can't play it.
        let caps = ClientCaps {
            containers: vec!["mp4".into()],
            video_codecs: vec!["hevc".into()],
            audio_codecs: vec!["aac".into(), "ac3".into()],
            ..ClientCaps::default()
        };
        let d = decide(
            &version("mkv", "hevc", &["opus"]),
            &Choice::default(),
            &caps,
        );
        assert_eq!(d.mode, Mode::Remux);
        assert_eq!(d.video, VideoPlan::Copy);
        assert_eq!(d.audio, Some((1, STEREO)));
        assert!(d.reasons.iter().any(|r| r.contains("OPUS audio")));
        // AC-3 it can play, so that's copied as it is.
        let d = decide(&version("mkv", "hevc", &["ac3"]), &Choice::default(), &caps);
        assert_eq!(d.audio, Some((1, AudioPlan::Copy)));
    }

    #[test]
    fn audio_over_the_channel_limit_becomes_stereo() {
        let mut file = version("mp4", "h264", &["aac"]);
        file.audio[0].channels = Some(6);
        let mut caps = chrome();
        assert_eq!(
            decide(&file, &Choice::default(), &caps).mode,
            Mode::Direct,
            "no limit, plays as it is"
        );
        caps.max_audio_channels = Some(6);
        assert_eq!(decide(&file, &Choice::default(), &caps).mode, Mode::Direct);
        caps.max_audio_channels = Some(2);
        let d = decide(&file, &Choice::default(), &caps);
        assert_eq!(d.mode, Mode::Remux);
        assert_eq!(d.audio, Some((1, STEREO)));
        assert_eq!(d.reasons, ["6-channel audio is converted to stereo AAC."]);
    }

    #[test]
    fn hdr_formats_are_checked_one_by_one() {
        let mut file = version("mp4", "hevc", &["aac"]);
        file.hdr_format = Some("dolby_vision".into());
        let mut caps = ClientCaps {
            containers: vec!["mp4".into()],
            video_codecs: vec!["hevc".into()],
            audio_codecs: vec!["aac".into()],
            hdr_formats: vec!["hdr10".into(), "hlg".into()],
            ..ClientCaps::default()
        };
        let tonemapped = decide(&file, &Choice::default(), &caps);
        assert_eq!(tonemapped.mode, Mode::Transcode);
        assert!(matches!(
            tonemapped.video,
            VideoPlan::Encode { tonemap: true, .. }
        ));
        file.hdr_format = Some("hdr10".into());
        assert_eq!(decide(&file, &Choice::default(), &caps).mode, Mode::Direct);
        // The formats win over the older yes or no, in either direction.
        caps.hdr = true;
        file.hdr_format = Some("dolby_vision".into());
        assert_eq!(
            decide(&file, &Choice::default(), &caps).mode,
            Mode::Transcode
        );
        // Without formats, the yes or no is all there is, as the web sends it.
        caps.hdr_formats.clear();
        assert_eq!(decide(&file, &Choice::default(), &caps).mode, Mode::Direct);
    }

    #[test]
    fn plays_directly_when_everything_fits() {
        let d = decide(
            &version("mp4", "h264", &["aac"]),
            &Choice::default(),
            &chrome(),
        );
        assert_eq!(
            (d.mode, d.video, d.audio),
            (Mode::Direct, VideoPlan::Copy, Some((1, AudioPlan::Copy)))
        );
        assert!(d.reasons.is_empty());
    }

    #[test]
    fn remuxes_for_the_container_or_the_audio() {
        let d = decide(
            &version("mkv", "h264", &["aac"]),
            &Choice::default(),
            &chrome(),
        );
        assert_eq!(d.mode, Mode::Remux);
        let d = decide(
            &version("mp4", "h264", &["eac3"]),
            &Choice::default(),
            &chrome(),
        );
        assert_eq!((d.mode, d.audio), (Mode::Remux, Some((1, STEREO))));
        assert_eq!(d.reasons, ["E-AC-3 audio is converted to AAC."]);
        // A second audio track can't be picked in a plain <video>.
        let choice = Choice {
            audio_stream: Some(2),
            ..Default::default()
        };
        let d = decide(&version("mp4", "h264", &["aac", "aac"]), &choice, &chrome());
        assert_eq!((d.mode, d.audio), (Mode::Remux, Some((2, AudioPlan::Copy))));
    }

    #[test]
    fn chapters_on_the_players_timeline() {
        let stored = [
            (0.5, 300.023, Some("Chapter 01".to_string())),
            (300.023, 900.023, Some("The Heist".to_string())),
            (900.023, 2000.0, None),
        ];
        assert_eq!(
            player_chapters(&stored, 0.023, Some(1500.0)),
            [
                Chapter {
                    start_seconds: 0.0,
                    end_seconds: 300.0,
                    title: None
                },
                Chapter {
                    start_seconds: 300.0,
                    end_seconds: 900.0,
                    title: Some("The Heist".into())
                },
                Chapter {
                    start_seconds: 900.0,
                    end_seconds: 1500.0,
                    title: None
                },
            ]
        );
        // One chapter, or one left within the file, says nothing.
        assert_eq!(player_chapters(&stored[..1], 0.0, None), []);
        assert_eq!(player_chapters(&stored, 0.0, Some(250.0)), []);
    }

    #[test]
    fn titles_that_only_number_the_chapter() {
        for title in [
            "Chapter 01",
            "chapter 1",
            "Kapitel 3",
            "Chapter #4",
            "07",
            "00:12:30.000",
            "1:05",
        ] {
            assert!(numbered_only(title), "{title}");
        }
        for title in [
            "Chapter One",
            "Opening Credits",
            "Part 2",
            "Chapter 3: The End",
        ] {
            assert!(!numbered_only(title), "{title}");
        }
    }

    #[test]
    fn open_gop_copies_need_the_player_to_start_on_them() {
        let mut file = version("mkv", "h264", &["aac"]);
        file.open_gop = true;
        let d = decide(&file, &Choice::default(), &chrome());
        assert_eq!(d.mode, Mode::Transcode);
        assert!(matches!(d.video, VideoPlan::Encode { .. }));
        assert_eq!(
            d.reasons,
            ["This player can't start H.264 video partway through, so it's converted."]
        );
        let mut caps = chrome();
        caps.open_gop.push("h264".into());
        let d = decide(&file, &Choice::default(), &caps);
        assert_eq!((d.mode, d.video), (Mode::Remux, VideoPlan::Copy));
        // Played as it is, the player finds its own way in.
        file.container = Some("mp4".into());
        assert_eq!(
            decide(&file, &Choice::default(), &chrome()).mode,
            Mode::Direct
        );
    }

    #[test]
    fn describes_the_stream_it_sends() {
        let v = version("mkv", "hevc", &["eac3"]);
        let d = decide(&v, &Choice::default(), &chrome());
        let out = stream_output(&v, &d, &HwAccel::Nvenc.into());
        assert_eq!(
            (out.video_codec.as_deref(), out.video_encoder.as_deref()),
            (Some("h264"), Some("h264_nvenc"))
        );
        assert_eq!(
            (out.height, out.max_bitrate_kbps),
            (Some(1080), Some(12_000))
        );
        assert_eq!(
            (
                out.audio_codec.as_deref(),
                out.audio_channels,
                out.audio_bitrate_kbps
            ),
            (Some("aac"), Some(2), Some(192))
        );

        let v = version("mkv", "h264", &["aac"]);
        let d = decide(&v, &Choice::default(), &chrome());
        let out = stream_output(&v, &d, &HwAccel::Software.into());
        assert_eq!(
            (
                out.video_codec.as_deref(),
                out.video_encoder,
                out.audio_bitrate_kbps
            ),
            (Some("h264"), None, None)
        );
    }

    #[test]
    fn delayed_picture_subtitles_are_read_from_as_much_earlier() {
        let mut pgs = version("mkv", "h264", &["aac"]);
        pgs.subtitles.push(SubtitleTrack {
            id: "stream:5".into(),
            codec: Some("hdmv_pgs_subtitle".into()),
            language: None,
            forced: false,
            hearing_impaired: false,
            text: false,
            external: false,
        });
        let choice = Choice {
            subtitle: Some("stream:5".into()),
            ..Choice::default()
        };
        let args = |delay_ms, start| {
            let mut d = decide(&pgs, &choice, &chrome());
            d.delay_subtitles(delay_ms);
            hls_args(
                &pgs,
                &d,
                Start::Segment(0, start),
                Path::new("/tmp/out"),
                &HwAccel::Software.into(),
            )
            .join(" ")
        };
        let none = args(0, 8.0);
        assert!(none.contains("[0:0][0:5]overlay"), "{none}");
        assert!(!none.contains("-itsoffset"), "{none}");
        let later = args(1500, 8.0);
        assert!(later.contains("-itsoffset 0.000 -ss 6.500 -vn -an -i"));
        assert!(later.contains("[0:0][1:5]overlay"), "{later}");
        // There's nothing before the file's start to read.
        assert!(args(1500, 0.5).contains("-itsoffset 1.000 -ss 0.000"));
        assert!(args(-1500, 0.0).contains("-itsoffset 0.000 -ss 1.500"));
    }

    #[test]
    fn transcodes_for_codec_quality_hdr_and_picture_subtitles() {
        let d = decide(
            &version("mkv", "hevc", &["aac"]),
            &Choice::default(),
            &chrome(),
        );
        assert_eq!(d.mode, Mode::Transcode);
        assert_eq!(d.reasons[0], "This player can't play HEVC video.");

        let mut hdr = version("mp4", "hevc", &["aac"]);
        hdr.hdr_format = Some("hdr10".into());
        let mut caps = chrome();
        caps.video_codecs.push("hevc".into());
        let d = decide(&hdr, &Choice::default(), &caps);
        assert_eq!(
            d.video,
            VideoPlan::Encode {
                preset: &PRESETS[1],
                tonemap: true,
                burn_subtitle: None
            }
        );
        caps.hdr = true;
        assert_eq!(decide(&hdr, &Choice::default(), &caps).mode, Mode::Direct);
        // Any re-encode of HDR tone-maps, even on an HDR screen.
        let lower = Choice {
            max_height: Some(720),
            ..Default::default()
        };
        assert_eq!(
            decide(&hdr, &lower, &caps).video,
            VideoPlan::Encode {
                preset: &PRESETS[3],
                tonemap: true,
                burn_subtitle: None
            }
        );

        let mut pgs = version("mkv", "h264", &["aac"]);
        pgs.subtitles.push(SubtitleTrack {
            id: "stream:5".into(),
            codec: Some("hdmv_pgs_subtitle".into()),
            language: None,
            forced: false,
            hearing_impaired: false,
            text: false,
            external: false,
        });
        let choice = Choice {
            subtitle: Some("stream:5".into()),
            ..Default::default()
        };
        assert_eq!(
            decide(&pgs, &choice, &chrome()).video,
            VideoPlan::Encode {
                preset: &PRESETS[1],
                tonemap: false,
                burn_subtitle: Some(Burn {
                    stream: 5,
                    delay_ms: 0
                })
            }
        );
    }

    #[test]
    fn hls_commands() {
        let v = version("mkv", "hevc", &["eac3"]);
        let d = decide(&v, &Choice::default(), &chrome());
        let args = hls_args(
            &v,
            &d,
            Start::Segment(25, 88.0),
            Path::new("/tmp/s"),
            &HwAccel::Software.into(),
        )
        .join(" ");
        assert!(args.contains("-ss 88.000 -i /media/f.mkv"), "{args}");
        assert!(
            args.contains(
                "-output_ts_offset 88.000 -hls_segment_options movflags=+frag_discont -start_number 25"
            ),
            "{args}"
        );
        assert!(
            args.contains("[0:0]null,scale='min(iw,1920)':'min(ih,1080)':force_original_aspect_ratio=decrease:force_divisible_by=2,format=yuv420p[v]"),
            "{args}"
        );
        assert!(args.contains("-c:v libx264"), "{args}");
        assert!(args.contains("-maxrate 12000k"), "{args}");
        assert!(args.contains("-threads:v 8"), "{args}");
        assert!(
            args.contains(
                "-force_key_frames expr:gte(t+88.000,if(lt((n_forced+25),4),(n_forced+25)*1,4+((n_forced+25)-4)*4))"
            ),
            "{args}"
        );
        assert!(!args.contains("-hls_init_time"), "{args}");
        assert!(args.contains("-map 0:1 -c:a aac -ac 2"), "{args}");
        assert!(
            args.ends_with(
                "init-25.mp4 -hls_segment_filename /tmp/s/seg%05d.m4s /tmp/s/ffmpeg.m3u8"
            ),
            "{args}"
        );

        let mut hdr = version("mkv", "hevc", &["aac"]);
        (hdr.width, hdr.height, hdr.hdr_format) = (Some(3840), Some(2160), Some("hdr10".into()));
        let d = decide(&hdr, &Choice::default(), &chrome());
        let args = hls_args(
            &hdr,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &HwAccel::Software.into(),
        )
        .join(" ");
        assert!(
            args.contains("[0:0]null,scale='min(iw,3840)':'min(ih,2160)':force_original_aspect_ratio=decrease:force_divisible_by=2,zscale=t=linear"),
            "{args}"
        );

        let vaapi = HwAccel::parse("vaapi").unwrap();
        let args = hls_args(
            &v,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &vaapi.into(),
        )
        .join(" ");
        assert!(args.starts_with(
            "-nostdin -hide_banner -loglevel error -vaapi_device /dev/dri/renderD128 -i"
        ));
        assert!(
            args.contains("format=nv12,hwupload[v]") && args.contains("-c:v h264_vaapi"),
            "{args}"
        );

        let mut caps = chrome();
        caps.video_codecs.push("hevc".into());
        let d = decide(&v, &Choice::default(), &caps);
        let args = hls_args(
            &v,
            &d,
            Start::From(0.0),
            Path::new("/tmp/s"),
            &HwAccel::Software.into(),
        )
        .join(" ");
        assert!(args.contains("-map 0:0 -c:v copy -tag:v hvc1"), "{args}");
        assert!(!args.contains("-hls_init_time"), "{args}");
        assert_eq!(full_length(&v, &d), None, "no keyframes known");

        // With keyframes, a full-length playlist, made from fragments on stdout.
        let mut keyed = v.clone();
        keyed.keyframes = Some(vec![0.0, 2.0, 4.5, 9.0, 13.0, 17.5].into());
        let layout = full_length(&keyed, &d).unwrap();
        assert_eq!(layout.start(3), 9.0);
        let args = hls_args(
            &keyed,
            &d,
            Start::Segment(3, 9.0),
            Path::new("/tmp/s"),
            &HwAccel::Software.into(),
        )
        .join(" ");
        // Two keyframes back, at 2 s.
        assert!(args.contains("-ss 2.000 -i /media/f.mkv"), "{args}");
        // AAC from the encoder would start before 0 in the first fragment.
        assert!(
            args.contains("-af atrim=start=0.140 -c:a aac -ac 2"),
            "{args}"
        );
        assert!(
            args.contains("-copyts -avoid_negative_ts disabled -sn -dn"),
            "{args}"
        );
        assert!(
            args.ends_with("-f mp4 -movflags +frag_keyframe+empty_moov+default_base_moof+frag_discont+delay_moov pipe:1"),
            "{args}"
        );
        // Near the start, from the start.
        let args = hls_args(
            &keyed,
            &d,
            Start::Segment(1, 2.0),
            Path::new("/tmp/s"),
            &HwAccel::Software.into(),
        )
        .join(" ");
        assert!(!args.contains("-ss"), "{args}");
        assert_eq!(HwAccel::parse("bogus"), None);
    }

    fn sized(width: i64, height: i64, mbps: f64) -> Version {
        let mut v = version("mp4", "h264", &["aac"]);
        (v.width, v.height) = (Some(width), Some(height));
        // A minute long.
        v.size = (mbps * 1_000_000.0 / 8.0 * 60.0) as i64;
        v
    }

    fn ids(v: &Version) -> Vec<String> {
        v.qualities().into_iter().map(|q| q.id).collect()
    }

    #[test]
    fn picking_a_preset() {
        let pick = |quality: Option<&str>, max_height: Option<i64>| {
            Choice {
                quality: quality.map(String::from),
                max_height,
                ..Default::default()
            }
            .preset()
            .map(|p| p.map(|p| p.id))
        };
        assert_eq!(pick(None, None), Ok(None));
        assert_eq!(pick(Some("original"), Some(720)), Ok(None));
        assert_eq!(pick(Some("1080p"), None), Ok(Some("1080p")));
        assert!(pick(Some("8k"), None).is_err());
        // Older clients' heights map to the best preset at or under them.
        assert_eq!(pick(None, Some(1080)), Ok(Some("1080p_high")));
        assert_eq!(pick(None, Some(720)), Ok(Some("720p")));
        assert_eq!(pick(None, Some(240)), Ok(Some("480p")));
    }

    #[test]
    fn the_menu_lists_presets_that_change_something() {
        assert_eq!(
            ids(&sized(3840, 2160, 60.0)),
            ["original", "2160p", "1080p_high", "1080p", "720p", "480p"]
        );
        // Already under 20 Mbps: 4K at 20 Mbps would change nothing.
        assert_eq!(
            ids(&sized(3840, 2160, 15.0)),
            ["original", "1080p_high", "1080p", "720p", "480p"]
        );
        // A 1080p file at 10 Mbps: only the lower 1080p rung is smaller.
        assert_eq!(
            ids(&sized(1920, 1080, 10.0)),
            ["original", "1080p", "720p", "480p"]
        );
        assert_eq!(ids(&sized(854, 480, 1.0)), ["original"]);
    }

    #[test]
    fn wide_films_fit_by_width() {
        let scope = sized(3840, 1600, 40.0);
        let heights: Vec<_> = scope.qualities().iter().map(|q| q.height).collect();
        assert_eq!(
            heights,
            [
                Some(1600),
                Some(1600),
                Some(800),
                Some(800),
                Some(532),
                Some(354)
            ]
        );
        // Portrait video fits the box on its side.
        let phone = sized(1080, 1920, 20.0);
        assert_eq!(phone.own_preset().id, "1080p_high");
        let heights: Vec<_> = phone.qualities().iter().map(|q| q.height).collect();
        assert_eq!(
            heights,
            [Some(1920), Some(1920), Some(1920), Some(1280), Some(852)]
        );
        let d = decide(
            &phone,
            &Choice {
                quality: Some("720p".into()),
                ..Default::default()
            },
            &chrome(),
        );
        let args = hls_args(
            &phone,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &HwAccel::Software.into(),
        )
        .join(" ");
        assert!(
            args.contains("scale='min(iw,720)':'min(ih,1280)'"),
            "{args}"
        );
        // Its own size is 4K, though it isn't 2160 tall.
        assert_eq!(scope.own_preset().id, "2160p");
        assert_eq!(sized(1920, 800, 5.0).own_preset().id, "1080p_high");
    }

    #[test]
    fn presets_convert_for_size_or_bitrate() {
        let caps = chrome();
        let choose = |id: &str| Choice {
            quality: Some(id.into()),
            ..Default::default()
        };
        let file = sized(1920, 1080, 10.0);
        let d = decide(&file, &choose("720p"), &caps);
        assert_eq!(d.mode, Mode::Transcode);
        assert_eq!(d.reasons, ["Converted down to 720p."]);
        let d = decide(&file, &choose("1080p"), &caps);
        assert_eq!(d.reasons, ["Converted to 1080p · 8 Mbps."]);
        let out = stream_output(&file, &d, &HwAccel::Software.into());
        assert_eq!(
            (out.height, out.max_bitrate_kbps),
            (Some(1080), Some(8_000))
        );
        assert_eq!(d.quality.map(|p| p.id), Some("1080p"));
        // Within both: played as it is, as the original.
        let d = decide(&file, &choose("1080p_high"), &caps);
        assert_eq!((d.mode, d.quality), (Mode::Direct, None));
        assert_eq!(decide(&file, &choose("2160p"), &caps).mode, Mode::Direct);
        // Converted anyway, a preset that changes nothing doesn't raise the bitrate.
        let mut hevc = sized(854, 480, 1.0);
        hevc.video_codec = Some("hevc".into());
        let d = decide(&hevc, &choose("720p"), &caps);
        assert_eq!(d.quality, None);
        let out = stream_output(&hevc, &d, &HwAccel::Software.into());
        assert_eq!((out.height, out.max_bitrate_kbps), (Some(480), Some(1_500)));
    }

    #[test]
    fn a_limit_is_the_most_to_send() {
        let limited = |id: &str| Choice {
            quality_limit: Some(id.into()),
            ..Default::default()
        };
        let caps = chrome();
        let file = sized(3840, 2160, 60.0);
        let quality = |v: &Version, c: &Choice| decide(v, c, &caps).quality.map(|p| p.id);
        assert_eq!(quality(&file, &limited("1080p")), Some("1080p"));
        assert_eq!(quality(&file, &limited("original")), None);
        // One from a newer server, say.
        assert_eq!(quality(&file, &limited("8k")), None);
        // Already within it: played as it is.
        assert_eq!(quality(&sized(1280, 720, 3.0), &limited("1080p")), None);
        // What's picked for this video wins.
        let picked = Choice {
            quality: Some("original".into()),
            ..limited("720p")
        };
        assert_eq!(quality(&file, &picked), None);
        // Unlike a picked quality, the server steps down from it.
        let (file, mut speeds) = slow_server();
        speeds.insert("2160p_hdr", "1080p", 0.8);
        let d = decide_within(&file, &limited("1080p"), &caps, &speeds);
        assert_eq!(d.quality.map(|p| p.id), Some("720p"));
    }

    #[test]
    fn a_limit_picks_the_file_that_fills_it() {
        let files = [
            sized(3840, 2160, 60.0),
            sized(1920, 1080, 20.0),
            sized(1920, 1080, 6.0),
            sized(1280, 720, 3.0),
        ];
        let pick = |files: &[Version], id: &str| {
            let limit = PRESETS.iter().find(|p| p.id == id);
            let v = default_version(files.to_vec(), limit).unwrap();
            (v.height.unwrap(), v.size / 7_500_000)
        };
        assert_eq!(pick(&files, "original"), (2160, 60));
        assert_eq!(pick(&files, "1080p"), (1080, 6));
        assert_eq!(pick(&files, "720p"), (720, 3));
        // Nothing is within it: the closest is converted.
        assert_eq!(pick(&files[..2], "1080p"), (1080, 20));
        // A 720p file doesn't stand in for 1080p, which the 4K one can give.
        assert_eq!(
            pick(&[files[0].clone(), files[3].clone()], "1080p"),
            (2160, 60)
        );
        // Everything is smaller than the limit: the best.
        assert_eq!(pick(&files[3..], "1080p"), (720, 3));
        let mut marked = files.clone();
        marked[0].preferred = true;
        assert_eq!(pick(&marked, "1080p"), (2160, 60));
        assert!(default_version(Vec::new(), None).is_none());
    }

    #[test]
    fn source_classes() {
        assert_eq!(
            source_class(Some(3840), Some(2160), true).as_deref(),
            Some("2160p_hdr")
        );
        assert_eq!(
            source_class(Some(3840), Some(1600), false).as_deref(),
            Some("2160p")
        );
        assert_eq!(
            source_class(Some(1920), Some(1080), false).as_deref(),
            Some("1080p")
        );
        assert_eq!(source_class(Some(1280), Some(720), true), None);
        // Phones film upright: that's 720p and 1080p, not more.
        assert_eq!(source_class(Some(720), Some(1280), false), None);
        assert_eq!(
            source_class(Some(1080), Some(1920), false).as_deref(),
            Some("1080p")
        );
        assert_eq!(class_name("2160p_hdr"), "4K HDR");
        assert_eq!(class_name("1080p"), "1080p");
    }

    /// A 4K HDR file on a client that needs it converted, and a server that
    /// keeps up with 1080p but not 4K.
    fn slow_server() -> (Version, Speeds) {
        let mut file = sized(3840, 2160, 60.0);
        (file.video_codec, file.hdr_format) = (Some("hevc".into()), Some("hdr10".into()));
        let mut speeds = Speeds::default();
        speeds.insert("2160p_hdr", "2160p", 0.7);
        speeds.insert("2160p_hdr", "1080p_high", 1.9);
        speeds.insert("2160p_hdr", "1080p", 2.0);
        (file, speeds)
    }

    #[test]
    fn steps_down_to_what_the_server_keeps_up_with() {
        let (file, speeds) = slow_server();
        let d = decide_within(&file, &Choice::default(), &chrome(), &speeds);
        assert_eq!(d.quality.map(|p| p.id), Some("1080p_high"));
        assert_eq!(
            d.reasons.last().map(String::as_str),
            Some("This server can't convert it any better in real time.")
        );
        // A quality picked is played as picked, original included.
        let original = Choice {
            quality: Some("original".into()),
            ..Default::default()
        };
        let d = decide_within(&file, &original, &chrome(), &speeds);
        assert_eq!(d.quality, None);
        assert!(matches!(d.video, VideoPlan::Encode { preset, .. } if preset.id == "2160p"));
        // Nothing measured: nothing changes.
        let d = decide_within(&file, &Choice::default(), &chrome(), &Speeds::default());
        assert_eq!(d.quality, None);
        // Played as it is, the speed doesn't matter.
        let mut caps = chrome();
        caps.video_codecs.push("hevc".into());
        caps.hdr = true;
        caps.containers.push("mkv".into());
        let d = decide_within(&file, &Choice::default(), &caps, &speeds);
        assert_eq!((d.mode, d.quality), (Mode::Direct, None));
    }

    #[test]
    fn the_menu_marks_what_the_server_cant_keep_up_with() {
        let (file, speeds) = slow_server();
        let menu = menu(&file, &Choice::default(), &chrome(), &speeds);
        let off: Vec<_> = menu
            .iter()
            .filter(|q| q.unavailable.is_some())
            .map(|q| q.id.as_str())
            .collect();
        // The original is converted at 4K, as is the 4K preset.
        assert_eq!(off, ["original", "2160p"]);
        assert_eq!(
            menu[0].unavailable.as_deref(),
            Some("This server converts 4K HDR to 4K at 0.7× real time, too slow to play smoothly.")
        );
        // Where the original plays as it is, it's always on offer.
        let mut caps = chrome();
        caps.video_codecs.push("hevc".into());
        caps.hdr = true;
        caps.containers.push("mkv".into());
        let menu = super::menu(&file, &Choice::default(), &caps, &speeds);
        assert_eq!(menu[0].unavailable, None);
        assert!(menu[1].unavailable.is_some());
    }

    fn gpu() -> Accel {
        Accel {
            encoder: HwAccel::Nvenc,
            tonemapper: Tonemapper::Libplacebo,
            gpu_decode: vec!["h264".into(), "hevc".into()],
        }
    }

    #[test]
    fn tone_mapping_on_the_gpu() {
        let mut hdr = version("mkv", "hevc", &["aac"]);
        (hdr.width, hdr.height, hdr.hdr_format) = (Some(3840), Some(2160), Some("hdr10".into()));
        let lower = Choice {
            quality: Some("1080p".into()),
            ..Default::default()
        };
        let d = decide(&hdr, &lower, &chrome());
        let args = hls_args(
            &hdr,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &gpu(),
        )
        .join(" ");
        assert!(
            args.contains("-hwaccel vulkan -hwaccel_output_format vulkan -i /media/f.mkv"),
            "{args}"
        );
        assert!(
            args.contains(
                "[0:0]null,libplacebo=w='min(iw,1920)':h='min(ih,1080)':force_original_aspect_ratio=decrease:force_divisible_by=2:tonemapping=bt.2390:"
            ),
            "{args}"
        );
        assert!(
            args.contains("format=yuv420p,hwdownload,format=yuv420p,format=yuv420p[v]"),
            "{args}"
        );
        assert!(
            !args.contains("zscale") && !args.contains(",scale="),
            "{args}"
        );
        let out = stream_output(&hdr, &d, &gpu());
        assert_eq!(
            (out.tonemapper.as_deref(), out.gpu_decode),
            (Some("libplacebo"), true)
        );

        // Picture subtitles are drawn on the CPU first, so it decodes there.
        let mut pgs = hdr.clone();
        pgs.subtitles.push(SubtitleTrack {
            id: "stream:5".into(),
            codec: Some("hdmv_pgs_subtitle".into()),
            language: None,
            forced: false,
            hearing_impaired: false,
            text: false,
            external: false,
        });
        let burn = Choice {
            subtitle: Some("stream:5".into()),
            ..Default::default()
        };
        let d = decide(&pgs, &burn, &chrome());
        let args = hls_args(
            &pgs,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &gpu(),
        )
        .join(" ");
        assert!(!args.contains("-hwaccel"), "{args}");
        assert!(
            args.contains("overlay,libplacebo=") && !args.contains("hwdownload"),
            "{args}"
        );

        // AV1, which this GPU doesn't decode, is decoded on the CPU.
        let mut av1 = hdr.clone();
        av1.video_codec = Some("av1".into());
        let d = decide(&av1, &lower, &chrome());
        let args = hls_args(
            &av1,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &gpu(),
        )
        .join(" ");
        assert!(
            !args.contains("-hwaccel") && args.contains(",libplacebo="),
            "{args}"
        );
        assert_eq!(
            gpu().for_codec("av1", true).gpu_decode,
            Vec::<String>::new()
        );
        assert_eq!(gpu().for_codec("hevc", true).gpu_decode, ["hevc"]);
        assert!(gpu().for_codec("hevc", false).gpu_decode.is_empty());

        // SDR video doesn't need it.
        let sdr = version("mkv", "hevc", &["aac"]);
        let d = decide(&sdr, &Choice::default(), &chrome());
        let args = hls_args(
            &sdr,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &gpu(),
        )
        .join(" ");
        assert!(
            !args.contains("libplacebo") && !args.contains("-hwaccel"),
            "{args}"
        );
        assert!(!stream_output(&sdr, &d, &gpu()).gpu_decode);
    }

    #[test]
    fn tone_mapping_with_tonemapx() {
        let mut hdr = version("mkv", "hevc", &["aac"]);
        hdr.hdr_format = Some("hdr10".into());
        let d = decide(&hdr, &Choice::default(), &chrome());
        let accel = Accel {
            tonemapper: Tonemapper::Tonemapx,
            ..HwAccel::Software.into()
        };
        let args = hls_args(
            &hdr,
            &d,
            Start::Segment(0, 0.0),
            Path::new("/tmp/s"),
            &accel,
        )
        .join(" ");
        assert!(
            args.contains("force_divisible_by=2,tonemapx=tonemap=bt2390:"),
            "{args}"
        );
        assert_eq!(
            stream_output(&hdr, &d, &accel).tonemapper.as_deref(),
            Some("tonemapx")
        );
    }

    #[test]
    fn falling_back_from_the_gpu() {
        let ladder: Vec<String> = gpu()
            .ladder(Tonemapper::Tonemapx)
            .iter()
            .map(Accel::describe)
            .collect();
        assert_eq!(
            ladder,
            [
                "h264_nvenc · libplacebo · vulkan decode (h264, hevc)",
                "h264_nvenc · libplacebo",
                "libx264 · tonemapx"
            ]
        );
        // Software already: nothing to fall back to.
        let cpu = Accel {
            tonemapper: Tonemapper::Zscale,
            ..HwAccel::Software.into()
        };
        assert_eq!(cpu.ladder(Tonemapper::Zscale), std::slice::from_ref(&cpu));
    }

    #[test]
    fn reading_the_vulkan_device() {
        let log = "[AVHWDeviceContext @ 0x1]     0: NVIDIA GeForce RTX 2070 SUPER (discrete) (0x1e84)\n\
                   [AVHWDeviceContext @ 0x1] Device 0 selected: NVIDIA GeForce RTX 2070 SUPER (discrete) (0x1e84)";
        assert_eq!(
            vulkan_device(log),
            Some(("NVIDIA GeForce RTX 2070 SUPER".into(), true))
        );
        let cpu = "[AVHWDeviceContext @ 0x1] Device 0 selected: llvmpipe (LLVM 19.1.7, 256 bits) (software) (0x0)";
        assert_eq!(vulkan_device(cpu), Some(("llvmpipe".into(), false)));
        assert_eq!(vulkan_device("nothing"), None);
        assert_eq!(Tonemapper::parse("auto"), Some(None));
        assert_eq!(Tonemapper::parse("gpu"), Some(Some(Tonemapper::Libplacebo)));
        assert_eq!(Tonemapper::parse("magic"), None);
        assert_eq!(HwAccel::parse(""), None);
    }
}
