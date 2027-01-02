//! Trickplay: preview frames for scrubbing, a frame every 10 seconds laid out
//! on sheets of 10×10. Runs as the `trickplay` task over a library. Design:
//! `docs/trickplay.md`.
//!
//! One file is one decode: ffmpeg decodes only the keyframes and hands them to
//! the server as raw pictures, with their times in its log. The server puts
//! them back in order (ffmpeg's HEVC decoder swaps some when it skips the
//! frames between), keeps the one nearest to each slot, and hands those to a
//! second ffmpeg that lays out and writes the sheets. The keyframe times are
//! also the keyframe list of files whose container has no index (TS, M2TS).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use sqlx::SqlitePool;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use utoipa::ToSchema;

use crate::scan::{LONGEST_DURATION, known_duration};
use crate::tasks::{Ended, Finished, Handle, Kind, Scope, Tasks, Trigger};

/// A frame every this many milliseconds.
pub const INTERVAL_MS: i64 = 10_000;
/// How wide a frame is, at most.
pub const WIDTH: u32 = 320;
pub const COLUMNS: i64 = 10;
pub const ROWS: i64 = 10;
/// JPEG quality, 2 (best) to 31.
const QUALITY: &str = "5";
/// Keyframes held to put them in order. The decoder only ever swaps neighbours.
const HELD: usize = 4;
/// How long ffmpeg may go without handing over a frame.
const STALL: Duration = Duration::from_secs(120);
/// Failures kept in a task's outcome; the rest are only counted.
const FAILURES_KEPT: usize = 200;
/// Lines of ffmpeg's log kept to say why it failed.
const LOG_KEPT: usize = 8;

#[derive(Debug, Clone)]
pub struct Trickplayer {
    pub ffmpeg: PathBuf,
    /// Where sheets are kept: `trickplay` in the data directory.
    pub dir: PathBuf,
}

impl Trickplayer {
    /// Sheet `n` of a file, counting from 0.
    pub fn sheet(&self, file_id: i64, n: i64) -> PathBuf {
        self.folder(file_id).join(format!("{n}.jpg"))
    }

    fn folder(&self, file_id: i64) -> PathBuf {
        self.dir.join(file_id.to_string())
    }
}

/// A file's preview frames, for players.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Trickplay {
    /// A frame every this many seconds. Frame `i` is the keyframe nearest to
    /// `i × interval` on the player's timeline, so for time `t` show frame
    /// `round(t / interval)`, at most `frames - 1`.
    pub interval_seconds: f64,
    /// One frame's size in pixels.
    pub width: i64,
    pub height: i64,
    /// Frames across and down a sheet. Frame `i` is on sheet `i / (columns × rows)`,
    /// in column `i % columns` and row `(i % (columns × rows)) / columns`.
    pub columns: i64,
    pub rows: i64,
    pub frames: i64,
    /// Where sheet `{n}` is, counting from 0. Changes when the frames are made again.
    pub url: String,
}

/// The preview frames made for `file_id`, if any.
pub async fn for_file(pool: &SqlitePool, file_id: i64) -> Result<Option<Trickplay>, sqlx::Error> {
    type Row = (i64, i64, i64, i64, i64, i64, i64);
    let row: Option<Row> = sqlx::query_as(
        "SELECT interval_ms, width, height, columns, rows, frames, made_at FROM file_trickplay
         WHERE file_id = ? AND error IS NULL",
    )
    .bind(file_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(interval_ms, width, height, columns, rows, frames, made_at)| Trickplay {
            interval_seconds: interval_ms as f64 / 1000.0,
            width,
            height,
            columns,
            rows,
            frames,
            url: format!("/api/files/{file_id}/trickplay/{{n}}.jpg?v={made_at}"),
        },
    ))
}

/// Whether making preview frames is turned on (Manage → General).
pub async fn enabled(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    Ok(crate::server_settings::saved(pool).await?.trickplay)
}

/// Files in library `?1` due preview frames: video, linked to something,
/// without frames made from the file as it is now. `?2` tries failed ones again.
const DUE: &str = "FROM media_file f
     JOIN library_root r ON r.id = f.root_id
     LEFT JOIN file_trickplay t ON t.file_id = f.id
     WHERE f.library_id = ?1 AND f.status = 'present' AND r.offline_since IS NULL
       AND f.probed_at IS NOT NULL
       AND EXISTS (SELECT 1 FROM media_stream s WHERE s.file_id = f.id AND s.kind = 'video')
       AND EXISTS (SELECT 1 FROM file_link l WHERE l.file_id = f.id)
       AND (t.file_id IS NULL OR t.size <> f.size OR t.mtime <> f.mtime
            OR (t.error IS NOT NULL AND ?2))";

/// Whether a run started by a scan would find anything to do.
pub async fn has_work(pool: &SqlitePool, library: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 {DUE})"
    )))
    .bind(library)
    .bind(false)
    .fetch_one(pool)
    .await
}

/// Asks for a run on each library with files due, all or `library`'s, when
/// it's turned on. A problem here is only logged; the next request tries again.
pub async fn request_due(tasks: &Tasks, library: Option<i64>, trigger: Trigger) {
    let requested = async {
        if !enabled(tasks.pool()).await? {
            return Ok(());
        }
        let libraries: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM library WHERE ?1 IS NULL OR id = ?1")
                .bind(library)
                .fetch_all(tasks.pool())
                .await?;
        for library in libraries {
            if has_work(tasks.pool(), library).await? {
                tasks
                    .request(Kind::Trickplay, Scope::Library(library), trigger)
                    .await?;
            }
        }
        Ok::<(), sqlx::Error>(())
    };
    if let Err(e) = requested.await {
        tracing::warn!(?library, error = %e, "can't request preview frames");
    }
}

/// Puts frames back in time order, holding a few: ffmpeg's HEVC decoder hands
/// some keyframes out after the one that follows them.
pub(crate) struct Reorder<F> {
    held: Vec<(f64, F)>,
}

impl<F> Reorder<F> {
    pub(crate) fn new() -> Self {
        Reorder { held: Vec::new() }
    }

    /// Takes a frame; gives back the earliest once more than [`HELD`] are held.
    pub(crate) fn push(&mut self, time: f64, frame: F) -> Option<(f64, F)> {
        let at = self.held.partition_point(|(t, _)| *t <= time);
        self.held.insert(at, (time, frame));
        (self.held.len() > HELD).then(|| self.held.remove(0))
    }

    /// The frames still held, in order.
    pub(crate) fn finish(self) -> Vec<(f64, F)> {
        self.held
    }
}

/// Picks, for each slot, the frame nearest to it, from frames in time order.
/// Slot `i` is at `start + i × interval`. Where frames are further apart than
/// the interval, a frame fills more than one slot.
pub(crate) struct Picker<F> {
    start: f64,
    interval: f64,
    /// How many slots there are; when unknown, until the last frame.
    slots: Option<usize>,
    /// How many there can be at most: a damaged file's frames may be anywhere.
    most: usize,
    next: usize,
    previous: Option<(f64, F)>,
}

impl<F: Clone> Picker<F> {
    pub(crate) fn new(start: f64, interval: f64, slots: Option<usize>) -> Self {
        Picker {
            start,
            interval,
            slots,
            most: (LONGEST_DURATION / interval) as usize + 1,
            next: 0,
            previous: None,
        }
    }

    fn target(&self) -> f64 {
        self.start + self.next as f64 * self.interval
    }

    fn open(&self) -> bool {
        self.next < self.slots.unwrap_or(self.most)
    }

    /// Takes the next frame; gives back the frames for the slots it settles.
    /// A frame no later than the one before is dropped.
    pub(crate) fn push(&mut self, time: f64, frame: F) -> Vec<F> {
        if self.previous.as_ref().is_some_and(|(t, _)| time <= *t) {
            return Vec::new();
        }
        let mut out = Vec::new();
        while self.open() && self.target() <= time {
            let target = self.target();
            let pick = match &self.previous {
                Some((t, previous)) if target - t <= time - target => previous.clone(),
                _ => frame.clone(),
            };
            out.push(pick);
            self.next += 1;
        }
        self.previous = Some((time, frame));
        out
    }

    /// The frames for the slots after the last frame.
    pub(crate) fn finish(mut self) -> Vec<F> {
        let Some((last, frame)) = self.previous.take() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        match self.slots {
            Some(n) => {
                out.resize(n.saturating_sub(self.next), frame);
            }
            // The slot just after the last frame, if that's the nearest one to it.
            None => {
                if self.open() && self.target() - last < self.interval / 2.0 {
                    out.push(frame);
                }
            }
        }
        out
    }
}

/// What `showinfo` says about a frame: its time, unless it has none, and size.
#[derive(Debug, PartialEq)]
struct Shown {
    time: Option<f64>,
    width: usize,
    height: usize,
}

/// Reads a `showinfo` line about a frame; `None` for any other line.
fn shown(line: &str) -> Option<Shown> {
    if !line.contains("showinfo") {
        return None;
    }
    let field = |name: &str| {
        line.split_whitespace()
            .find_map(|word| word.strip_prefix(name))
            .map(str::to_string)
    };
    let time = field("pts_time:")?;
    let (width, height) = field("s:")?
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))?;
    Some(Shown {
        time: time.parse().ok().filter(|t: &f64| t.is_finite()),
        width,
        height,
    })
}

/// The filters for the decoded keyframes: square pixels, at most [`WIDTH`]
/// wide, then tone-mapped if HDR (on the small picture, which is much quicker),
/// then logged.
fn filters(hdr: bool) -> String {
    let tonemap = if hdr {
        format!(",{}", crate::playback::TONEMAP)
    } else {
        String::new()
    };
    format!(
        "scale=trunc(iw*sar/2)*2:ih,setsar=1,scale='min({WIDTH},iw)':-2{tonemap},\
         format=yuv420p,showinfo"
    )
}

/// How many slots a file has: up to its end, when that's known.
fn slots(duration: Option<f64>) -> Option<usize> {
    let duration = duration.and_then(known_duration)?;
    Some((duration * 1000.0 / INTERVAL_MS as f64) as usize + 1)
}

struct Due {
    file_id: i64,
    path: PathBuf,
    size: i64,
    mtime: i64,
    duration: Option<f64>,
    /// Where the player's timeline starts on the file's own.
    start: f64,
    hdr: bool,
    codec: Option<String>,
}

#[derive(Debug, thiserror::Error)]
enum MakeError {
    /// ffmpeg itself couldn't be started. Affects every file, so the run stops.
    #[error("can't run {program}: {source}")]
    Unavailable {
        program: PathBuf,
        source: std::io::Error,
    },
    #[error("{0}")]
    Failed(String),
    #[error("cancelled")]
    Cancelled,
}

/// What a file's pass made.
struct Made {
    width: i64,
    height: i64,
    frames: i64,
    /// Every keyframe decoded, in order.
    keyframes: Vec<f64>,
}

/// ffmpeg's last lines of log, to say why it failed.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<VecDeque<String>>>);

impl Log {
    fn keep(&self, line: String) {
        let mut lines = self.0.lock().unwrap();
        if lines.len() == LOG_KEPT {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    fn last(&self) -> String {
        let lines = self.0.lock().unwrap();
        lines
            .iter()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
            .unwrap_or_else(|| "no output".into())
    }
}

/// The second ffmpeg: lays out the chosen pictures and writes the sheets.
struct Sheets {
    child: Child,
    stdin: ChildStdin,
    log: Log,
    written: i64,
}

impl Sheets {
    fn start(
        trickplayer: &Trickplayer,
        width: usize,
        height: usize,
        out: &Path,
    ) -> Result<Sheets, MakeError> {
        let mut child = Command::new(&trickplayer.ffmpeg)
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "rawvideo", "-pix_fmt", "yuv420p"])
            .args([
                "-s",
                &format!("{width}x{height}"),
                "-r",
                "1",
                "-i",
                "pipe:0",
            ])
            .args(["-vf", &format!("tile={COLUMNS}x{ROWS}")])
            .args([
                "-pix_fmt",
                "yuvj420p",
                "-q:v",
                QUALITY,
                "-start_number",
                "0",
            ])
            .arg(out.join("%d.jpg"))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|source| MakeError::Unavailable {
                program: trickplayer.ffmpeg.clone(),
                source,
            })?;
        let stdin = child.stdin.take().expect("piped");
        let log = Log::default();
        if let Some(stderr) = child.stderr.take() {
            let log = log.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    log.keep(line);
                }
            });
        }
        Ok(Sheets {
            child,
            stdin,
            log,
            written: 0,
        })
    }

    async fn write(&mut self, picture: &[u8]) -> Result<(), MakeError> {
        self.stdin.write_all(picture).await.map_err(|e| {
            MakeError::Failed(format!(
                "making the sheets failed: {e}: {}",
                self.log.last()
            ))
        })?;
        self.written += 1;
        Ok(())
    }

    async fn finish(mut self) -> Result<i64, MakeError> {
        drop(self.stdin);
        let status = self
            .child
            .wait()
            .await
            .map_err(|e| MakeError::Failed(format!("making the sheets failed: {e}")))?;
        if !status.success() {
            return Err(MakeError::Failed(format!(
                "making the sheets failed: {}",
                self.log.last()
            )));
        }
        Ok(self.written)
    }
}

/// Makes `due`'s sheets in `out`, which exists and is empty.
async fn make(
    trickplayer: &Trickplayer,
    due: &Due,
    out: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Made, MakeError> {
    let mut decoder = Command::new(&trickplayer.ffmpeg)
        .args(["-nostdin", "-hide_banner", "-nostats", "-loglevel", "info"])
        .args(["-skip_frame", "nokey", "-copyts", "-i"])
        .arg(&due.path)
        // Capital V: never a cover picture stored as a video stream.
        .args(["-map", "0:V:0", "-an", "-sn", "-dn"])
        .args(["-vf", &filters(due.hdr), "-fps_mode", "passthrough"])
        .args(["-f", "rawvideo", "-pix_fmt", "yuv420p", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|source| MakeError::Unavailable {
            program: trickplayer.ffmpeg.clone(),
            source,
        })?;
    let mut pictures = decoder.stdout.take().expect("piped");
    let stderr = decoder.stderr.take().expect("piped");
    let log = Log::default();
    let (shown_tx, mut shown_rx) = tokio::sync::mpsc::unbounded_channel();
    {
        let log = log.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                match shown(&line) {
                    Some(s) => {
                        let _ = shown_tx.send(s);
                    }
                    None => log.keep(line),
                }
            }
        });
    }

    let mut reorder = Reorder::new();
    let mut picker = Picker::new(due.start, INTERVAL_MS as f64 / 1000.0, slots(due.duration));
    let mut keyframes = Vec::new();
    let mut size: Option<(usize, usize)> = None;
    let mut sheets: Option<Sheets> = None;
    let stalled = || MakeError::Failed(format!("ffmpeg made no progress for {STALL:?}"));
    loop {
        if cancelled() {
            return Err(MakeError::Cancelled);
        }
        let Some(frame) = tokio::time::timeout(STALL, shown_rx.recv())
            .await
            .map_err(|_| stalled())?
        else {
            break;
        };
        // Every frame's picture is read, even one that's then dropped.
        let mut picture = vec![0u8; frame.width * frame.height * 3 / 2];
        tokio::time::timeout(STALL, pictures.read_exact(&mut picture))
            .await
            .map_err(|_| stalled())?
            .map_err(|e| MakeError::Failed(format!("reading the frames failed: {e}")))?;
        let first = *size.get_or_insert((frame.width, frame.height));
        // A picture of another size can't go on the sheet.
        let (Some(time), true) = (frame.time, first == (frame.width, frame.height)) else {
            continue;
        };
        keyframes.push(time);
        if sheets.is_none() {
            sheets = Some(Sheets::start(trickplayer, first.0, first.1, out)?);
        }
        let sheets = sheets.as_mut().expect("started");
        if let Some((time, picture)) = reorder.push(time, Arc::new(picture)) {
            for chosen in picker.push(time, picture) {
                sheets.write(&chosen).await?;
            }
        }
    }
    let status = decoder
        .wait()
        .await
        .map_err(|e| MakeError::Failed(format!("ffmpeg failed: {e}")))?;
    if !status.success() {
        return Err(MakeError::Failed(format!("ffmpeg failed: {}", log.last())));
    }
    let (Some(mut sheets), Some((width, height))) = (sheets, size) else {
        return Err(MakeError::Failed(format!(
            "no keyframes could be decoded: {}",
            log.last()
        )));
    };
    for (time, picture) in reorder.finish() {
        for chosen in picker.push(time, picture) {
            sheets.write(&chosen).await?;
        }
    }
    for chosen in picker.finish() {
        sheets.write(&chosen).await?;
    }
    let frames = sheets.finish().await?;
    keyframes.sort_by(f64::total_cmp);
    Ok(Made {
        width: width as i64,
        height: height as i64,
        frames,
        keyframes,
    })
}

/// Makes the sheets in a folder of their own and puts it in place, so a
/// half-made set is never served.
async fn make_in_place(
    trickplayer: &Trickplayer,
    due: &Due,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Made, MakeError> {
    let partial = trickplayer.dir.join(format!("{}.partial", due.file_id));
    let old = trickplayer.dir.join(format!("{}.old", due.file_id));
    let folder = trickplayer.folder(due.file_id);
    let _ = tokio::fs::remove_dir_all(&partial).await;
    tokio::fs::create_dir_all(&partial)
        .await
        .map_err(|e| MakeError::Failed(format!("can't create {}: {e}", partial.display())))?;
    let made = match make(trickplayer, due, &partial, cancelled).await {
        Ok(made) => made,
        Err(e) => {
            let _ = tokio::fs::remove_dir_all(&partial).await;
            return Err(e);
        }
    };
    let _ = tokio::fs::remove_dir_all(&old).await;
    if tokio::fs::metadata(&folder).await.is_ok() {
        tokio::fs::rename(&folder, &old)
            .await
            .map_err(|e| MakeError::Failed(format!("can't replace the old frames: {e}")))?;
    }
    tokio::fs::rename(&partial, &folder)
        .await
        .map_err(|e| MakeError::Failed(format!("can't save them: {e}")))?;
    let _ = tokio::fs::remove_dir_all(&old).await;
    Ok(made)
}

/// Whether a codec's keyframes can be other than IDR frames. Keyframes found
/// by decoding don't say which they are, so these count as open GOP.
fn may_be_open_gop(codec: Option<&str>) -> bool {
    !matches!(codec, Some("av1" | "vp8" | "vp9"))
}

async fn record(
    pool: &SqlitePool,
    due: &Due,
    made: Result<&Made, &str>,
) -> Result<(), sqlx::Error> {
    let mut tx = crate::db::begin_write(pool).await?;
    let (layout, error) = match made {
        Ok(made) => (Some(made), None),
        Err(error) => (None, Some(error)),
    };
    sqlx::query(
        "INSERT INTO file_trickplay
             (file_id, size, mtime, interval_ms, width, height, columns, rows, frames, error)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (file_id) DO UPDATE SET size = excluded.size, mtime = excluded.mtime,
             made_at = unixepoch(), interval_ms = excluded.interval_ms, width = excluded.width,
             height = excluded.height, columns = excluded.columns, rows = excluded.rows,
             frames = excluded.frames, error = excluded.error",
    )
    .bind(due.file_id)
    .bind(due.size)
    .bind(due.mtime)
    .bind(layout.map(|_| INTERVAL_MS))
    .bind(layout.map(|m| m.width))
    .bind(layout.map(|m| m.height))
    .bind(layout.map(|_| COLUMNS))
    .bind(layout.map(|_| ROWS))
    .bind(layout.map(|m| m.frames))
    .bind(error)
    .execute(&mut *tx)
    .await?;
    // The keyframes, for a file whose container has no index, as long as it
    // hasn't changed since.
    if let Some(made) = layout {
        sqlx::query("DELETE FROM media_keyframes WHERE file_id = ? AND decoded = 1")
            .bind(due.file_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO media_keyframes (file_id, times, open_gop, decoded)
             SELECT ?1, ?2, ?3, 1
             WHERE NOT EXISTS (SELECT 1 FROM media_keyframes WHERE file_id = ?1)
               AND EXISTS (SELECT 1 FROM media_file WHERE id = ?1 AND size = ?4 AND mtime = ?5)",
        )
        .bind(due.file_id)
        .bind(crate::index::keyframes::encode(
            &crate::index::keyframes::thin(&made.keyframes),
        ))
        .bind(may_be_open_gop(due.codec.as_deref()))
        .bind(due.size)
        .bind(due.mtime)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Removes a file's sheets, for frames that couldn't be made again.
async fn remove(trickplayer: &Trickplayer, file_id: i64) {
    let _ = tokio::fs::remove_dir_all(trickplayer.folder(file_id)).await;
}

/// The `trickplay` task on a library.
pub(crate) async fn run_task(task: &Handle, library: i64) -> Result<Finished, sqlx::Error> {
    let failed_to_start = |error: String| Finished {
        state: Ended::Failed,
        outcome: None,
        error: Some(error),
    };
    let Some(trickplayer) = task.services().trickplayer.as_ref() else {
        return Ok(failed_to_start("Preview frames aren't set up.".into()));
    };
    let pool = task.pool();
    if !enabled(pool).await? {
        return Ok(Finished {
            state: Ended::Cancelled,
            outcome: None,
            error: Some("Making preview frames is turned off in Manage → General.".into()),
        });
    }
    if let Err(e) = tokio::fs::create_dir_all(&trickplayer.dir).await {
        return Ok(failed_to_start(format!(
            "Can't create {}: {e}",
            trickplayer.dir.display()
        )));
    }
    type Row = (
        i64,
        String,
        String,
        i64,
        i64,
        Option<f64>,
        Option<f64>,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.id, r.path, f.relative_path, f.size, f.mtime, f.duration_seconds,
                f.start_seconds,
                (SELECT s.hdr_format FROM media_stream s WHERE s.file_id = f.id AND s.kind = 'video'
                 ORDER BY s.stream_index LIMIT 1),
                (SELECT s.codec FROM media_stream s WHERE s.file_id = f.id AND s.kind = 'video'
                 ORDER BY s.stream_index LIMIT 1)
         {DUE}
         ORDER BY f.first_seen DESC, f.id DESC"
    )))
    .bind(library)
    // Asking by hand tries again what failed before.
    .bind(task.trigger() == Trigger::Manual)
    .fetch_all(pool)
    .await?;
    let total = rows.len();
    tracing::info!(total, "preview frames due");
    task.progress(|p| {
        p.phase = "making";
        p.done = 0;
        p.total = total;
    });

    let mut made = 0;
    let mut failed = 0;
    let mut failures = Vec::new();
    let mut problem = None;
    let mut cancelled = false;
    for (done, row) in rows.into_iter().enumerate() {
        let (file_id, root, relative_path, size, mtime, duration, start, hdr, codec) = row;
        // Playback and more important tasks come first.
        task.wait_for_turn().await;
        task.progress(|p| p.phase = "making");
        if task.cancelled() || !enabled(pool).await? {
            cancelled = true;
            break;
        }
        if !task.file_unchanged(file_id, size, mtime).await? {
            // The scan that found the change asks for another run.
            task.progress(|p| p.done = done + 1);
            continue;
        }
        let due = Due {
            file_id,
            path: Path::new(&root).join(&relative_path),
            size,
            mtime,
            duration,
            start: start.unwrap_or(0.0),
            hdr: hdr.is_some(),
            codec,
        };
        match make_in_place(trickplayer, &due, &|| task.cancelled()).await {
            Ok(result) => {
                record(pool, &due, Ok(&result)).await?;
                made += 1;
                tracing::info!(
                    file_id,
                    path = relative_path,
                    frames = result.frames,
                    "preview frames made"
                );
            }
            Err(MakeError::Cancelled) => {
                cancelled = true;
                break;
            }
            Err(e @ MakeError::Unavailable { .. }) => {
                problem = Some(e.to_string());
                break;
            }
            Err(MakeError::Failed(error)) => {
                // A file that can't be reached says nothing about the file, so
                // it isn't marked: a drive may have just gone away.
                if tokio::fs::metadata(&due.path).await.is_ok() {
                    record(pool, &due, Err(&error)).await?;
                    remove(trickplayer, file_id).await;
                }
                failed += 1;
                tracing::warn!(file_id, path = relative_path, error, "no preview frames");
                if failures.len() < FAILURES_KEPT {
                    failures.push(json!({
                        "file_id": file_id,
                        "path": relative_path,
                        "error": error,
                    }));
                }
            }
        }
        task.progress(|p| p.done = done + 1);
    }

    let state = if problem.is_some() {
        Ended::Failed
    } else if cancelled {
        Ended::Cancelled
    } else {
        Ended::Ok
    };
    let error = problem.or_else(|| {
        (failed > 0).then(|| format!("{failed} of {total} files got no preview frames."))
    });
    Ok(Finished {
        state,
        outcome: Some(json!({ "made": made, "failed": failed, "failures": failures })),
        error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picks(start: f64, slots: Option<usize>, keyframes: &[f64]) -> Vec<f64> {
        let mut picker = Picker::new(start, 10.0, slots);
        let mut out = Vec::new();
        for &t in keyframes {
            out.extend(picker.push(t, t));
        }
        out.extend(picker.finish());
        out
    }

    #[test]
    fn each_slot_gets_the_nearest_keyframe() {
        // The made-up clip from docs/trickplay.md.
        let keyframes = [0.0, 7.0, 9.0, 13.0, 21.0, 26.0, 34.0, 38.0, 46.0, 52.0];
        assert_eq!(
            picks(0.0, Some(6), &keyframes),
            [0.0, 9.0, 21.0, 26.0, 38.0, 52.0]
        );
    }

    #[test]
    fn sparse_keyframes_fill_more_than_one_slot() {
        assert_eq!(
            picks(0.0, Some(5), &[0.0, 24.0, 41.0]),
            [0.0, 0.0, 24.0, 24.0, 41.0]
        );
    }

    #[test]
    fn slots_go_to_the_end_of_the_file() {
        // Keyframes stop before the end: the last one fills the rest.
        assert_eq!(picks(0.0, Some(4), &[0.0, 10.0]), [0.0, 10.0, 10.0, 10.0]);
        // Without a duration, up to the last keyframe and the slot it's nearest.
        assert_eq!(picks(0.0, None, &[0.0, 10.0, 18.0]), [0.0, 10.0, 18.0]);
        assert_eq!(picks(0.0, None, &[0.0, 10.0, 13.0]), [0.0, 10.0]);
        assert!(picks(0.0, Some(3), &[]).is_empty());
    }

    #[test]
    fn a_frame_far_past_the_end_fills_a_weeks_slots_at_most() {
        let picked = picks(0.0, None, &[0.0, 10.0, 1e15]);
        assert_eq!(picked.len(), 60_481);
    }

    #[test]
    fn slots_start_where_the_players_timeline_does() {
        // A file whose timestamps start at 1.4 s.
        assert_eq!(
            picks(1.4, Some(3), &[1.4, 9.0, 11.5, 20.0]),
            [1.4, 11.5, 20.0]
        );
    }

    #[test]
    fn swapped_keyframes_are_put_back_in_order() {
        // How the HEVC decoder hands them out: neighbours swapped.
        let decoded = [
            0.0, 1.06, 15.87, 17.04, 21.17, 92.66, 86.4, 93.87, 101.91, 103.88,
        ];
        let mut reorder = Reorder::new();
        let mut out = Vec::new();
        for t in decoded {
            out.extend(reorder.push(t, ()).map(|(t, _)| t));
        }
        out.extend(reorder.finish().into_iter().map(|(t, _)| t));
        let mut sorted = decoded.to_vec();
        sorted.sort_by(f64::total_cmp);
        assert_eq!(out, sorted);
    }

    #[test]
    fn a_keyframe_out_of_order_beyond_what_is_held_is_dropped() {
        let mut picker = Picker::new(0.0, 10.0, None);
        assert_eq!(picker.push(0.0, 0.0), [0.0]);
        assert_eq!(picker.push(12.0, 12.0), [12.0]);
        assert!(picker.push(9.0, 9.0).is_empty());
    }

    #[test]
    fn reads_showinfo_lines() {
        let line = "[Parsed_showinfo_5 @ 0x55d3] n:  37 pts:  92655 pts_time:92.655   duration:     41 \
                    duration_time:0.041   fmt:yuv420p cl:left sar:1/1 s:320x180 i:P iskey:1 type:I \
                    checksum:9C5E0F4A plane_checksum:[1A2B 3C4D 5E6F] mean:[94 127 128] stdev:[49.1 4.2 3.9]";
        assert_eq!(
            shown(line),
            Some(Shown {
                time: Some(92.655),
                width: 320,
                height: 180
            })
        );
        let no_time = line.replace("pts_time:92.655", "pts_time:NOPTS");
        assert_eq!(shown(&no_time).unwrap().time, None);
        assert_eq!(shown("[Parsed_showinfo_5 @ 0x55d3] color_range:tv"), None);
        assert_eq!(shown("Stream #0:0: Video: hevc"), None);
    }

    #[test]
    fn hdr_is_tone_mapped_after_scaling() {
        assert!(!filters(false).contains("tonemap"));
        let hdr = filters(true);
        assert!(hdr.find("scale='min").unwrap() < hdr.find("tonemap").unwrap());
        assert!(hdr.ends_with("showinfo"));
    }

    #[test]
    fn a_slot_for_each_interval_and_the_end() {
        assert_eq!(slots(Some(1260.9)), Some(127));
        assert_eq!(slots(Some(10.0)), Some(2));
        assert_eq!(slots(None), None);
        assert_eq!(slots(Some(0.0)), None);
        // As a damaged file can claim.
        assert_eq!(slots(Some(5e10)), None);
    }
}
