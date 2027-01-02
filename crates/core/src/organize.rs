//! Writing to the library: importing files, organising roots by their template,
//! and moving a series to another root. Nothing here runs on its own: every
//! operation is asked for, and can be previewed first (`dry_run`). See
//! `docs/library-management.md`.
//!
//! Safety rules:
//! - Never overwrite. If a destination exists, the operation stops.
//! - Within a filesystem, moves are renames. Across filesystems, files are
//!   copied, the copy's size checked, then the original removed.
//! - File rows are updated in place, so links and watch history follow the file.
//! - Read-only roots are never written; imports go to the library's root for new
//!   items instead.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use crate::events;
use crate::file_error::FileError;
use crate::layout::inherit::{STORED_LAYOUT, StoredLayout};
use crate::layout::{self, Incoming, LayoutExample, LibraryKind, Template, WritePolicy};
use crate::parse::parse;
use crate::scan::{self, Found};

#[derive(Debug, thiserror::Error)]
pub enum OrganizeError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    /// The destination exists, or another conflict on disk.
    #[error("{0}")]
    Conflict(String),
    /// Reading or writing failed, with a text that says where.
    #[error(transparent)]
    File(#[from] FileError),
    #[error("file operation failed: {0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

fn invalid<T>(m: impl Into<String>) -> Result<T, OrganizeError> {
    Err(OrganizeError::Invalid(m.into()))
}

// ── File operations ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransferMode {
    /// A hard link: no extra space, the download client keeps seeding. Falls back
    /// to a copy across filesystems.
    #[default]
    Hardlink,
    Copy,
    Move,
}

fn is_cross_device(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::CrossesDevices
}

/// Names of copies in progress start with this. Scans skip hidden files.
const PARTIAL_PREFIX: &str = ".media-cabinet-";
const PARTIAL_SUFFIX: &str = ".partial";
/// A copy in progress keeps changing, so one untouched for this long was cut
/// short, by a crash or a power cut.
const PARTIAL_ABANDONED: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Copies under a temporary name and checks the size. `to` only appears once
/// the whole copy is on disk, and an existing file there is never overwritten.
fn copy_checked(from: &Path, to: &Path) -> Result<(), FileError> {
    let dir = to
        .parent()
        .ok_or_else(|| FileError::write(to, io::Error::other("no folder to copy into")))?;
    remove_abandoned(dir, PARTIAL_ABANDONED);
    let partial = partial_in(dir);
    let result = copy_to_disk(from, &partial)
        .and_then(|()| put_in_place(&partial, to).map_err(|e| FileError::write(to, e)));
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result?;
    sync_folder(dir);
    Ok(())
}

/// A new name in `dir` for a copy in progress.
fn partial_in(dir: &Path) -> PathBuf {
    let id = crate::apikeys::random_secret().replacen("mc_", "", 1);
    dir.join(format!("{PARTIAL_PREFIX}{}{PARTIAL_SUFFIX}", &id[..16]))
}

fn copy_to_disk(from: &Path, to: &Path) -> Result<(), FileError> {
    // Opened first, as a failed copy doesn't say which side it was.
    let expected = std::fs::File::open(from)
        .and_then(|f| f.metadata())
        .map_err(|e| FileError::read(from, e))?
        .len();
    let written = || -> io::Result<()> {
        let copied = std::fs::copy(from, to)?;
        if copied != expected || std::fs::metadata(to)?.len() != expected {
            return Err(io::Error::other("copy is incomplete"));
        }
        // Windows only flushes files opened for writing.
        std::fs::OpenOptions::new()
            .read(true)
            .write(cfg!(windows))
            .open(to)?
            .sync_all()
    };
    written().map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied
        | io::ErrorKind::StorageFull
        | io::ErrorKind::QuotaExceeded
        | io::ErrorKind::ReadOnlyFilesystem => FileError::write(to, e),
        // Such as a broken disk, which can be either one.
        _ => not_done("copy", from, to, e),
    })
}

/// `from` couldn't be copied, linked or moved to `to`, and either may be why.
fn not_done(action: &str, from: &Path, to: &Path, e: io::Error) -> FileError {
    let folder = to.parent().unwrap_or(to);
    let message = format!(
        "The server couldn't {action} {} to {}: {e}.",
        from.display(),
        folder.display()
    );
    FileError::new(message, e)
}

/// Tries to make a file next to `to`, whose folder exists.
fn try_writing_beside(to: &Path) -> io::Result<()> {
    let probe = partial_in(to.parent().unwrap_or(to));
    std::fs::File::create_new(&probe)?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// Why `from` couldn't be hard linked to `to`. The system says "permission
/// denied" for either side, so each is tried.
fn link_error(from: &Path, to: &Path, e: io::Error) -> FileError {
    match e.kind() {
        io::ErrorKind::PermissionDenied => {
            if let Err(e) = try_writing_beside(to) {
                return FileError::write(to, e);
            }
            if let Err(e) = std::fs::File::open(from) {
                return FileError::read(from, e);
            }
            // Linux only lets a file's owner link it, or who can write to it.
            let message = format!(
                "The server isn't allowed to hard link {}. It has to own the file or be allowed \
                 to write to it, on a file system that has hard links.",
                from.display()
            );
            FileError::new(message, e)
        }
        io::ErrorKind::StorageFull
        | io::ErrorKind::QuotaExceeded
        | io::ErrorKind::ReadOnlyFilesystem
        | io::ErrorKind::AlreadyExists => FileError::write(to, e),
        _ => not_done("hard link", from, to, e),
    }
}

/// Why `from` couldn't be renamed to `to`: both folders are written to.
fn move_error(from: &Path, to: &Path, e: io::Error) -> FileError {
    match e.kind() {
        io::ErrorKind::PermissionDenied => {
            if let Err(e) = try_writing_beside(to) {
                return FileError::write(to, e);
            }
            if let Err(e) = try_writing_beside(from) {
                return FileError::remove(from, e);
            }
            not_done("move", from, to, e)
        }
        io::ErrorKind::StorageFull
        | io::ErrorKind::QuotaExceeded
        | io::ErrorKind::ReadOnlyFilesystem
        | io::ErrorKind::AlreadyExists => FileError::write(to, e),
        _ => not_done("move", from, to, e),
    }
}

/// Gives a finished copy its name, failing if that's taken.
fn put_in_place(partial: &Path, to: &Path) -> io::Result<()> {
    match std::fs::hard_link(partial, to) {
        Ok(()) => {
            let _ = std::fs::remove_file(partial);
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        // No hard links here (exFAT, some network shares).
        Err(_) if to.exists() => Err(io::ErrorKind::AlreadyExists.into()),
        Err(_) => std::fs::rename(partial, to),
    }
}

/// Removes what copies that were cut short left in `dir`.
fn remove_abandoned(dir: &Path, untouched_for: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age >= untouched_for));
        if old && name.starts_with(PARTIAL_PREFIX) && name.ends_with(PARTIAL_SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Makes new names in `dir` survive a power cut, where the system can.
fn sync_folder(dir: &Path) {
    if cfg!(unix)
        && let Ok(dir) = std::fs::File::open(dir)
    {
        let _ = dir.sync_all();
    }
}

/// Transfers one file, and says what was done: a hard link across filesystems
/// is a copy. The destination must not exist.
pub fn transfer(from: &Path, to: &Path, mode: TransferMode) -> Result<TransferMode, FileError> {
    if to.exists() {
        return Err(FileError::write(to, io::ErrorKind::AlreadyExists.into()));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| FileError::write(to, e))?;
    }
    if from.is_symlink() {
        return transfer_link(from, to, mode);
    }
    match mode {
        TransferMode::Hardlink => match std::fs::hard_link(from, to) {
            Ok(()) => Ok(TransferMode::Hardlink),
            Err(e) if is_cross_device(&e) => {
                copy_checked(from, to)?;
                Ok(TransferMode::Copy)
            }
            Err(e) => Err(link_error(from, to, e)),
        },
        TransferMode::Copy => {
            copy_checked(from, to)?;
            Ok(TransferMode::Copy)
        }
        TransferMode::Move => match std::fs::rename(from, to) {
            Ok(()) => Ok(TransferMode::Move),
            Err(e) if is_cross_device(&e) => {
                copy_checked(from, to)?;
                std::fs::remove_file(from).map_err(|e| FileError::remove(from, e))?;
                Ok(TransferMode::Move)
            }
            Err(e) => Err(move_error(from, to, e)),
        },
    }
}

/// `transfer` for a symlink: `to` becomes the file it points to, as scans skip
/// links and a relative one would break. Moving takes the link away and leaves
/// that file, which is where something else keeps it.
fn transfer_link(link: &Path, to: &Path, mode: TransferMode) -> Result<TransferMode, FileError> {
    let file = std::fs::canonicalize(link).map_err(|e| FileError::read(link, e))?;
    if mode != TransferMode::Move {
        return transfer(&file, to, mode);
    }
    let done = match std::fs::hard_link(&file, to) {
        Ok(()) => TransferMode::Hardlink,
        Err(_) => {
            copy_checked(&file, to)?;
            TransferMode::Copy
        }
    };
    std::fs::remove_file(link).map_err(|e| FileError::remove(link, e))?;
    Ok(done)
}

/// What `transfer` would do from `from` into the folder `root`: a hard link
/// only within one filesystem, and never a move of what a symlink points to.
pub fn planned_transfer(from: &Path, root: &Path, mode: TransferMode) -> TransferMode {
    if mode == TransferMode::Move && from.is_symlink() {
        return planned_transfer(from, root, TransferMode::Hardlink);
    }
    if mode == TransferMode::Hardlink && !same_filesystem(from, root) {
        return TransferMode::Copy;
    }
    mode
}

#[cfg(unix)]
fn same_filesystem(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => false,
    }
}

/// Elsewhere the attempt tells: a hard link that can't be made is a copy.
#[cfg(not(unix))]
fn same_filesystem(_: &Path, _: &Path) -> bool {
    true
}

/// Removes now-empty folders from `dir` up to (not including) `stop`.
fn prune_empty(mut dir: &Path, stop: &Path) {
    while dir != stop && dir.starts_with(stop) {
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
        match dir.parent() {
            Some(p) => dir = p,
            None => break,
        }
    }
}

/// Files next to `video` sharing its name: subtitles, .nfo, thumbnails.
fn sidecars_of(video: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str()))
    else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p != video && p.is_file())
        .collect();
    let named_after = |p: &Path, stem: &str| {
        p.file_name()
            .and_then(|n| n.to_str())
            .and_then(|name| name.strip_prefix(stem))
            .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('-'))
    };
    // `Film.1080p.en.srt` is `Film.1080p.mkv`'s when there is one, not `Film.mkv`'s.
    let closer: Vec<&str> = files
        .iter()
        .filter(|p| scan::is_video(p))
        .filter_map(|p| p.file_stem()?.to_str())
        .filter(|s| s.len() > stem.len())
        .collect();
    files
        .iter()
        .filter(|p| crate::scan::is_sidecar(p) && named_after(p, stem))
        .filter(|p| !closer.iter().any(|s| named_after(p, s)))
        .cloned()
        .collect()
}

/// Whether a video other than `except` has `video`'s name with another
/// extension, and so its sidecars too.
fn shares_name(video: &Path, except: Option<&Path>) -> bool {
    let Some(Ok(entries)) = video.parent().map(std::fs::read_dir) else {
        return false;
    };
    entries.filter_map(|e| e.ok().map(|e| e.path())).any(|p| {
        p != video && Some(p.as_path()) != except && scan::is_video(&p) && same_name(&p, video)
    })
}

/// Where a sidecar goes when its video moves from `old_video` to `new_video`.
fn sidecar_destination(sidecar: &Path, old_video: &Path, new_video: &Path) -> Option<PathBuf> {
    let old_stem = old_video.file_stem()?.to_str()?;
    let new_stem = new_video.file_stem()?.to_str()?;
    let name = sidecar.file_name()?.to_str()?;
    let rest = name.strip_prefix(old_stem)?;
    Some(new_video.with_file_name(format!("{new_stem}{rest}")))
}

/// A file of several episodes is named after the first, as the layout allows.
fn mark_multi_episode(values: &mut HashMap<&'static str, String>) {
    values
        .entry("title")
        .and_modify(|t| t.push_str(" (multi-episode)"));
}

/// The layout names a movie, not its parts: adds the part, as in
/// `Film (2020) - part1.mkv`, unless the name says it already (`{filename}`).
fn keep_part(relative: String, part: Option<i64>) -> String {
    match part {
        Some(n) if parse(&file_name(&relative)).part != Some(n) => with_part(&relative, n),
        _ => relative,
    }
}

/// `relative` with ` - part{n}` after its name, before the extension.
fn with_part(relative: &str, n: i64) -> String {
    let (folder, name) = relative
        .rsplit_once('/')
        .map_or(("", relative), |(d, f)| (d, f));
    let name = match name.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem} - part{n}.{ext}"),
        None => format!("{name} - part{n}"),
    };
    if folder.is_empty() {
        name
    } else {
        format!("{folder}/{name}")
    }
}

/// Whether two videos differ by extension at most, so that subtitles named
/// after one would be the other's too.
fn same_name(a: &Path, b: &Path) -> bool {
    a.with_extension("") == b.with_extension("")
}

/// A free name for another version of an item whose file has `relative`:
/// `Film (2020) - 1080p.mkv`, or `Film (2020) - version 2.mkv`.
fn version_name(root: &Path, relative: &str, tag: Option<&str>) -> String {
    let (stem, ext) = relative.rsplit_once('.').unwrap_or((relative, ""));
    let free = |stem: &str| {
        let path = root.join(format!("{stem}.{ext}"));
        let Some(Ok(entries)) = path.parent().map(std::fs::read_dir) else {
            return true;
        };
        !entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .any(|p| scan::is_video(&p) && same_name(&p, &path))
    };
    let name = tag
        .filter(|tag| !file_name(stem).contains(tag))
        .map(|tag| format!("{stem} - {tag}"))
        .filter(|stem| free(stem))
        .or_else(|| {
            (2..)
                .map(|n| format!("{stem} - version {n}"))
                .find(|s| free(s))
        })
        .expect("some number is free");
    format!("{name}.{ext}")
}

/// Whether `path` is named as another version of the file at `plain`.
fn is_version_of(path: &str, plain: &str) -> bool {
    let stem = |p: &str| p.rsplit_once('.').map_or(p, |(s, _)| s).to_string();
    stem(path)
        .strip_prefix(&stem(plain))
        .is_some_and(|rest| rest.starts_with(" - ") && !rest.contains('/'))
}

/// Where a chosen subtitle goes: named after the video with its language and
/// flags (`Film (2020).en.forced.srt`), numbered when that name is taken.
fn subtitle_destination(
    subtitle: &Path,
    choice: &SubtitleChoice,
    video: &Path,
    taken: &[(PathBuf, PathBuf)],
) -> PathBuf {
    let stem = video
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let ext = subtitle
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("srt")
        .to_ascii_lowercase();
    let mut tags: Vec<String> = Vec::new();
    if let Some(language) = &choice.language {
        tags.push(scan::sidecar::short_language(language));
    }
    if choice.forced {
        tags.push("forced".into());
    }
    if choice.hearing_impaired {
        tags.push("sdh".into());
    }
    let base: String = std::iter::once(stem.to_string())
        .chain(tags)
        .collect::<Vec<_>>()
        .join(".");
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base}.{n}.{ext}")
        };
        let to = video.with_file_name(name);
        if !to.exists() && !taken.iter().any(|(_, d)| *d == to) {
            return to;
        }
        n += 1;
    }
}

/// How an imported file is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Naming {
    /// Renamed and placed by the root's layout.
    Layout,
    /// Keeps the name it arrived with: next to the files of its season if there
    /// are any, otherwise in the series' folder made by the layout.
    Keep,
}

impl Naming {
    fn policy(self) -> WritePolicy {
        match self {
            Naming::Layout => WritePolicy::Managed,
            Naming::Keep => WritePolicy::Adaptive,
        }
    }
}

// ── Roots and locations ────────────────────────────────────────────────────

#[derive(Debug, Clone, sqlx::FromRow)]
struct RootRow {
    id: i64,
    path: String,
    read_only: bool,
    #[sqlx(flatten)]
    layout: StoredLayout,
    kind: String,
}

impl RootRow {
    fn template(&self) -> Result<Template, OrganizeError> {
        let kind = LibraryKind::parse(&self.kind).unwrap_or(LibraryKind::Tv);
        Template::parse(&self.layout.effective(kind), kind).map_err(|e| OrganizeError::Invalid(e.0))
    }
}

fn root_select() -> String {
    format!(
        "SELECT r.id, r.path, r.read_only, {STORED_LAYOUT}, l.kind
         FROM library_root r JOIN library l ON l.id = r.library_id"
    )
}

async fn root(pool: &SqlitePool, id: i64) -> Result<RootRow, OrganizeError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE r.id = ?",
        root_select()
    )))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(OrganizeError::NotFound)
}

/// The root of `library` new items go to.
async fn import_target(pool: &SqlitePool, library: i64) -> Result<RootRow, OrganizeError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} WHERE l.id = ? AND r.id = l.new_items_root_id AND NOT r.read_only",
        root_select()
    )))
    .bind(library)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        OrganizeError::Invalid(
            "Its library has no folder for new items; choose one in the library's settings.".into(),
        )
    })
}

/// Token values for a series or movie and (for episodes) an episode.
async fn values(
    pool: &SqlitePool,
    item: i64,
) -> Result<HashMap<&'static str, String>, OrganizeError> {
    let (kind, title, year, parent): (String, String, Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT kind, title, year, parent_id FROM item WHERE id = ?")
            .bind(item)
            .fetch_optional(pool)
            .await?
            .ok_or(OrganizeError::NotFound)?;
    let mut v = HashMap::new();
    let top = parent.unwrap_or(item);
    let (top_title, top_year): (String, Option<i64>) =
        sqlx::query_as("SELECT title, year FROM item WHERE id = ?")
            .bind(top)
            .fetch_one(pool)
            .await?;
    v.insert(
        if kind == "movie" {
            "movie"
        } else {
            "series"
        },
        top_title,
    );
    if let Some(y) = top_year.or(year) {
        v.insert("year", y.to_string());
    }
    let ids: Vec<(String, String)> = sqlx::query_as(
        "SELECT provider, value FROM external_id WHERE item_id = ? ORDER BY is_primary DESC, value",
    )
    .bind(top)
    .fetch_all(pool)
    .await?;
    insert_ids(&mut v, &ids);
    if let Some(genre) = sqlx::query_scalar::<_, String>(
        "SELECT substr(tag, 7) FROM item_tag WHERE item_id = ? AND tag LIKE 'genre:%' ORDER BY rowid LIMIT 1",
    )
    .bind(top)
    .fetch_optional(pool)
    .await?
    {
        v.insert("genre", genre);
    }
    if kind == "episode" {
        v.insert("title", title);
        let numbers: Vec<(String, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT o.kind, os.number, oe.episode_number FROM ordering_entry oe
             JOIN ordering o ON o.id = oe.ordering_id
             LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
             WHERE oe.item_id = ? ORDER BY o.is_default DESC, o.id",
        )
        .bind(item)
        .fetch_all(pool)
        .await?;
        if let Some((_, season, number)) = numbers.iter().find(|(k, _, _)| k != "absolute") {
            if let Some(s) = season {
                v.insert("season", s.to_string());
            }
            if let Some(n) = number {
                v.insert("episode", n.to_string());
            }
        }
        if let Some((_, _, Some(n))) = numbers.iter().find(|(k, _, _)| k == "absolute") {
            v.insert("absolute", n.to_string());
        }
    }
    Ok(v)
}

/// Adds the values of the ID tokens; the first ID of a provider counts.
fn insert_ids(values: &mut HashMap<&'static str, String>, ids: &[(String, String)]) {
    for token in layout::ID_TOKENS {
        if let Some((_, id)) = ids.iter().find(|(provider, _)| provider == token) {
            values.insert(token, id.clone());
        }
    }
}

/// A series' stored folder on a root, if it has one there.
async fn stored_series_folder(
    pool: &SqlitePool,
    series: i64,
    root: i64,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT path FROM series_location WHERE series_item_id = ? AND root_id = ? ORDER BY is_primary DESC LIMIT 1",
    )
    .bind(series)
    .bind(root)
    .fetch_optional(pool)
    .await
}

/// The folder the root's layout makes for a title with these values.
fn layout_folder(
    root: &RootRow,
    values: HashMap<&'static str, String>,
) -> Result<String, OrganizeError> {
    let template = root.template()?;
    Ok(template
        .render_segments(0..template.item_index + 1, &with_letter(values))
        .map_err(|e| OrganizeError::Invalid(e.0))?
        .join("/"))
}

/// The folder the root's layout makes for a series. When another series of the
/// same name has it, the year tells them apart, and the ID if that's not enough.
async fn new_series_folder(
    pool: &SqlitePool,
    series: i64,
    root: &RootRow,
) -> Result<String, OrganizeError> {
    let values = values(pool, series).await?;
    let plain = layout_folder(root, values.clone())?;
    Ok(own_folder(pool, Some(series), root, plain, &values).await?)
}

/// `plain`, or that with a year or ID added if it's another series' folder.
async fn own_folder(
    pool: &SqlitePool,
    series: Option<i64>,
    root: &RootRow,
    plain: String,
    values: &HashMap<&'static str, String>,
) -> Result<String, sqlx::Error> {
    let mut names = vec![plain.clone()];
    if let Some(year) = values.get("year")
        && !plain.contains(year.as_str())
    {
        names.push(format!("{plain} ({year})"));
    }
    if let Some((token, id)) = layout::ID_TOKENS
        .iter()
        .find_map(|token| Some((token, values.get(token)?)))
    {
        let longest = names.last().expect("it has the plain one");
        names.push(format!("{longest} [{token}-{id}]"));
    }
    for name in names {
        // Without regard to case, as Windows and macOS see it.
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM series_location
                            WHERE root_id = ? AND path = ? COLLATE NOCASE
                              AND series_item_id IS NOT ?)",
        )
        .bind(root.id)
        .bind(&name)
        .bind(series)
        .fetch_one(pool)
        .await?;
        if !taken {
            return Ok(name);
        }
    }
    // Nothing tells them apart, so they share it.
    Ok(plain)
}

/// A series' folder on a root, resolved and stored once if it has none there.
async fn series_folder(
    pool: &SqlitePool,
    series: i64,
    root: &RootRow,
) -> Result<String, OrganizeError> {
    if let Some(path) = stored_series_folder(pool, series, root.id).await? {
        return Ok(path);
    }
    let folder = new_series_folder(pool, series, root).await?;
    crate::matcher::store_location(pool, series, root.id, &folder).await?;
    Ok(folder)
}

/// A series' folder on a root without storing one: the stored folder, or the
/// one the layout would make.
async fn series_folder_preview(
    pool: &SqlitePool,
    series: i64,
    root: &RootRow,
) -> Result<String, OrganizeError> {
    match stored_series_folder(pool, series, root.id).await? {
        Some(path) => Ok(path),
        None => new_series_folder(pool, series, root).await,
    }
}

/// The folder an import puts a series' or movie's files in, as an absolute
/// path, without storing anything: the series' folder on its primary root if
/// that's writable, the folder of a movie's file on a writable root, or the
/// folder the layout makes on the library's root for new items.
pub async fn item_destination(pool: &SqlitePool, item: i64) -> Result<String, OrganizeError> {
    let (kind, library): (String, Option<i64>) =
        sqlx::query_as("SELECT kind, library_id FROM item WHERE id = ?")
            .bind(item)
            .fetch_optional(pool)
            .await?
            .ok_or(OrganizeError::NotFound)?;
    let Some(library) = library else {
        return invalid("It isn't in a library.");
    };
    if kind == "movie" {
        let existing: Option<(String, String)> = sqlx::query_as(
            "SELECT r.path, f.relative_path FROM file_link l JOIN media_file f ON f.id = l.file_id
             JOIN library_root r ON r.id = f.root_id
             WHERE l.item_id = ? AND f.status = 'present' AND NOT r.read_only LIMIT 1",
        )
        .bind(item)
        .fetch_optional(pool)
        .await?;
        if let Some((root, relative)) = existing {
            let folder = relative.rsplit_once('/').map_or("", |(d, _)| d);
            return Ok(join_path(&root, folder));
        }
        let root = import_target(pool, library).await?;
        let folder = layout_folder(&root, values(pool, item).await?)?;
        return Ok(join_path(&root.path, &folder));
    }
    let primary: Option<i64> = sqlx::query_scalar(
        "SELECT s.root_id FROM series_location s JOIN library_root r ON r.id = s.root_id
         WHERE s.series_item_id = ? AND NOT r.read_only ORDER BY s.is_primary DESC LIMIT 1",
    )
    .bind(item)
    .fetch_optional(pool)
    .await?;
    let root = match primary {
        Some(id) => root(pool, id).await?,
        None => import_target(pool, library).await?,
    };
    let folder = series_folder_preview(pool, item, &root).await?;
    Ok(join_path(&root.path, &folder))
}

/// The folder the layout would make for a series or movie that isn't in the
/// library yet, on the library's root for new items, as an absolute path.
pub async fn new_title_destination(
    pool: &SqlitePool,
    library: i64,
    kind: LibraryKind,
    title: &str,
    year: Option<i64>,
    genre: Option<&str>,
    ids: &[(String, String)],
) -> Result<String, OrganizeError> {
    let root = import_target(pool, library).await?;
    let mut values = HashMap::new();
    values.insert(kind.item_token(), title.to_string());
    if let Some(year) = year {
        values.insert("year", year.to_string());
    }
    if let Some(genre) = genre {
        values.insert("genre", genre.to_string());
    }
    insert_ids(&mut values, ids);
    let mut folder = layout_folder(&root, values.clone())?;
    if kind == LibraryKind::Tv {
        folder = own_folder(pool, None, &root, folder, &values).await?;
    }
    Ok(join_path(&root.path, &folder))
}

/// `{letter}`, from the series' or movie's name, as placing a file adds it.
fn with_letter(mut values: HashMap<&'static str, String>) -> HashMap<&'static str, String> {
    let first = values
        .get("series")
        .or_else(|| values.get("movie"))
        .and_then(|name| name.chars().find(|c| c.is_alphanumeric()));
    if let Some(first) = first {
        values
            .entry("letter")
            .or_insert_with(|| first.to_uppercase().to_string());
    }
    values
}

fn join_path(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        return root.to_string();
    }
    format!("{}/{relative}", root.trim_end_matches(['/', '\\']))
}

// ── Import ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportResult {
    pub file_id: i64,
    pub root_id: i64,
    pub path: String,
    pub items: Vec<i64>,
    pub note: String,
    pub sidecars: Vec<String>,
    /// Files of the same items removed because `replace` was asked.
    pub replaced: Vec<String>,
    /// Files the items already have, kept next to this one: all of them unless
    /// `replace` was asked, and otherwise those that also hold other episodes
    /// not replaced yet, other parts of the movie, and files on read-only
    /// folders.
    pub existing: Vec<String>,
    /// What was done to the file, or would be in a dry run: a hard link that
    /// can't be made (another filesystem) is a copy.
    pub transfer: TransferMode,
}

/// What to import and how.
#[derive(Debug, Clone, Default)]
pub struct ImportOptions {
    pub mode: TransferMode,
    /// None renames by the layout.
    pub naming: Option<Naming>,
    /// Remove the items' existing files (an upgrade).
    pub replace: bool,
    /// Play this one first when the items keep other files of the same edition.
    pub prefer: bool,
    pub dry_run: bool,
    /// The subtitles to bring, named for the video by their language. None
    /// brings those named after the video, as they are.
    pub subtitles: Option<Vec<SubtitleChoice>>,
    /// Which part of a movie split over files it is; 0 for none. None reads
    /// it from the name (`CD1`, `part2`).
    pub part: Option<i64>,
}

/// A subtitle to import with its video.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SubtitleChoice {
    /// Absolute path of the subtitle on the server.
    pub path: String,
    /// ISO 639-2/B (`eng`); none when it isn't known.
    pub language: Option<String>,
    #[serde(default)]
    pub forced: bool,
    #[serde(default)]
    pub hearing_impaired: bool,
}

/// A file an import may replace.
struct OldFile {
    id: i64,
    /// Below its root.
    path: String,
    full: PathBuf,
    /// It's linked to every item of the import.
    has_all: bool,
}

/// The files `items` have besides `new`: those an import replaces, and those it
/// keeps as other versions, which is all of them unless `replace` was asked.
///
/// Kept even then are the movie's other parts, what's on a read-only root, and
/// files that also hold other episodes. Those go once each of the others has
/// been replaced too, and still has a file that wasn't.
async fn older_files(
    db: &mut SqliteConnection,
    items: &[i64],
    part: Option<i64>,
    replace: bool,
    new: Option<i64>,
) -> Result<(Vec<OldFile>, Vec<OldFile>), sqlx::Error> {
    let files: Vec<(i64, String, String, bool, bool)> = sqlx::query_as(
        "SELECT f.id, r.path, f.relative_path,
                NOT EXISTS (SELECT 1 FROM json_each(?1) i WHERE i.value NOT IN
                            (SELECT item_id FROM file_link WHERE file_id = f.id)),
                NOT r.read_only
                AND NOT EXISTS (
                    SELECT 1 FROM file_link o WHERE o.file_id = f.id
                    AND o.item_id NOT IN (SELECT value FROM json_each(?1))
                    AND NOT (o.replaced AND EXISTS (
                        SELECT 1 FROM file_link n JOIN media_file nf ON nf.id = n.file_id
                        WHERE n.item_id = o.item_id AND NOT n.replaced
                          AND nf.status = 'present')))
                AND NOT EXISTS (SELECT 1 FROM file_link p WHERE p.file_id = f.id AND p.part <> ?2)
         FROM media_file f JOIN library_root r ON r.id = f.root_id
         WHERE f.status = 'present' AND f.id IS NOT ?3
           AND f.id IN (SELECT file_id FROM file_link
                        WHERE item_id IN (SELECT value FROM json_each(?1)))
         ORDER BY f.id",
    )
    .bind(serde_json::to_string(items).expect("ids serialise"))
    .bind(part)
    .bind(new)
    .fetch_all(db)
    .await?;
    let (old, kept): (Vec<_>, Vec<_>) = files
        .into_iter()
        .map(|(id, root, path, has_all, replaceable)| {
            let full = Path::new(&root).join(&path);
            let file = OldFile {
                id,
                path,
                full,
                has_all,
            };
            (file, replaceable)
        })
        .partition(|(_, replaceable)| replace && *replaceable);
    let files = |list: Vec<(OldFile, bool)>| list.into_iter().map(|(f, _)| f).collect();
    Ok((files(old), files(kept)))
}

/// The one of `files` that is `source` already, for the same items: an import
/// that was tried again after it had worked.
async fn same_file(
    source: &Path,
    files: impl Iterator<Item = &OldFile>,
) -> Result<Option<PathBuf>, OrganizeError> {
    let source = source.to_path_buf();
    let files: Vec<PathBuf> = files
        .filter(|f| f.has_all)
        .map(|f| f.full.clone())
        .collect();
    let found = tokio::task::spawn_blocking(move || -> Result<Option<PathBuf>, FileError> {
        let unreadable = |e| FileError::read(&source, e);
        let size = std::fs::metadata(&source).map_err(unreadable)?.len();
        let mut hash = None;
        for file in files {
            // One that can't be read isn't this import's problem.
            if std::fs::metadata(&file).map_or(true, |m| m.len() != size) {
                continue;
            }
            if hash.is_none() {
                hash = Some(scan::partial_hash(&source).map_err(unreadable)?);
            }
            if scan::partial_hash(&file).ok() == hash {
                return Ok(Some(file));
            }
        }
        Ok(None)
    })
    .await
    .map_err(|e| io::Error::other(e.to_string()))??;
    Ok(found)
}

/// Makes `file` the one `item` plays when nobody picks another.
pub async fn prefer(db: &mut SqliteConnection, file: i64, item: i64) -> Result<bool, sqlx::Error> {
    sqlx::query("UPDATE file_link SET preferred = 0 WHERE item_id = ? AND preferred = 1")
        .bind(item)
        .execute(&mut *db)
        .await?;
    let done = sqlx::query("UPDATE file_link SET preferred = 1 WHERE file_id = ? AND item_id = ?")
        .bind(file)
        .bind(item)
        .execute(&mut *db)
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Deletes a file from the disk, with its subtitles and other sidecars unless
/// another video has the same name. Every item in it loses it.
pub async fn delete_file(pool: &SqlitePool, file: i64) -> Result<(), OrganizeError> {
    let row: Option<(String, String, bool, bool)> = sqlx::query_as(
        "SELECT r.path, f.relative_path, r.read_only, r.offline_since IS NOT NULL
         FROM media_file f JOIN library_root r ON r.id = f.root_id
         WHERE f.id = ? AND f.status = 'present'",
    )
    .bind(file)
    .fetch_optional(pool)
    .await?;
    let Some((root, path, read_only, offline)) = row else {
        return Err(OrganizeError::NotFound);
    };
    if read_only {
        return invalid(format!("{root} is read-only, so its files aren't deleted."));
    }
    let full = Path::new(&root).join(&path);
    if offline || !full.is_file() {
        return Err(OrganizeError::Conflict(format!(
            "{} can't be reached now.",
            full.display()
        )));
    }
    tokio::task::spawn_blocking(move || -> Result<(), FileError> {
        let sidecars = if shares_name(&full, None) {
            Vec::new()
        } else {
            sidecars_of(&full)
        };
        std::fs::remove_file(&full).map_err(|e| FileError::remove(&full, e))?;
        for s in sidecars {
            if let Err(error) = std::fs::remove_file(&s) {
                tracing::warn!(path = %s.display(), %error, "couldn't delete a sidecar");
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| io::Error::other(e.to_string()))??;
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query("UPDATE media_file SET status = 'removed' WHERE id = ?")
        .bind(file)
        .execute(&mut *tx)
        .await?;
    events::emit(
        &mut tx,
        events::FILE_REMOVED,
        json!({ "file_id": file, "path": path }),
    )
    .await?;
    crate::wanted::sync_events(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}

/// Remembers that `items` no longer need these files, which stay for now.
/// Another part of the same movie isn't replaced.
async fn mark_replaced(
    db: &mut SqliteConnection,
    kept: &[OldFile],
    items: &[i64],
    part: Option<i64>,
) -> Result<(), sqlx::Error> {
    for f in kept {
        sqlx::query(
            "UPDATE file_link SET replaced = 1
             WHERE file_id = ?1 AND item_id IN (SELECT value FROM json_each(?2))
               AND (part IS NULL OR ?3 IS NULL OR part = ?3)",
        )
        .bind(f.id)
        .bind(serde_json::to_string(items).expect("ids serialise"))
        .bind(part)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// Whether an import may take `path`: a file of the kind `is_kind` looks for, by
/// its own name and by that of the file it links to, and not one that's in a
/// library already. A link could otherwise bring in any file on the server.
async fn check_source(
    pool: &SqlitePool,
    path: &Path,
    is_kind: fn(&Path) -> bool,
    kind: &str,
) -> Result<(), OrganizeError> {
    let file = match scan::canonical(path).await {
        Ok(file) if path.is_absolute() && file.is_file() => file,
        _ => {
            return invalid(format!(
                "{} isn't a file the server can read.",
                path.display()
            ));
        }
    };
    if !is_kind(path) {
        return invalid(format!("{} isn't a {kind}.", path.display()));
    }
    if !is_kind(&file) {
        return invalid(format!(
            "{} links to something that isn't a {kind}.",
            path.display()
        ));
    }
    let roots: Vec<String> = sqlx::query_scalar("SELECT path FROM library_root")
        .fetch_all(pool)
        .await?;
    if roots
        .iter()
        .any(|r| path.starts_with(r) || file.starts_with(r))
    {
        return invalid(format!(
            "{} is already in a library folder. Use Organise to move it.",
            path.display()
        ));
    }
    Ok(())
}

/// Imports a file for `items` (episodes of one series, or a movie): places it by
/// the naming asked for and the destination root's template, transfers it with
/// its sidecars, records, probes and links it.
pub async fn import_file(
    pool: &SqlitePool,
    prober: &scan::Prober,
    source: &Path,
    items: &[i64],
    options: ImportOptions,
) -> Result<ImportResult, OrganizeError> {
    let ImportOptions {
        mode,
        naming,
        replace,
        prefer: first_choice,
        dry_run,
        subtitles,
        part,
    } = options;
    check_source(pool, source, scan::is_video, "video").await?;
    let Some(&first) = items.first() else {
        return invalid("Name the episode(s) or movie the file is.");
    };
    let (kind, parent): (String, Option<i64>) =
        sqlx::query_as("SELECT kind, parent_id FROM item WHERE id = ?")
            .bind(first)
            .fetch_optional(pool)
            .await?
            .ok_or(OrganizeError::NotFound)?;
    let top = match kind.as_str() {
        "episode" => parent.expect("episodes have a series"),
        "movie" => first,
        _ => return invalid("Import into episodes or a movie, not a series."),
    };
    for item in &items[1..] {
        let p: Option<i64> = sqlx::query_scalar("SELECT parent_id FROM item WHERE id = ?")
            .bind(item)
            .fetch_optional(pool)
            .await?
            .ok_or(OrganizeError::NotFound)?;
        if kind == "movie" || p != Some(top) {
            return invalid("A file can cover several episodes of one series, or one movie.");
        }
    }
    let library: Option<i64> = sqlx::query_scalar("SELECT library_id FROM item WHERE id = ?")
        .bind(top)
        .fetch_one(pool)
        .await?;
    let Some(library) = library else {
        return invalid("It isn't in a library.");
    };

    // Where: the series' primary folder's root if writable, else the root for new items.
    let primary: Option<i64> = sqlx::query_scalar(
        "SELECT root_id FROM series_location WHERE series_item_id = ? ORDER BY is_primary DESC LIMIT 1",
    )
    .bind(top)
    .fetch_optional(pool)
    .await?;
    let movie_root: Option<i64> = if kind == "movie" {
        sqlx::query_scalar(
            "SELECT f.root_id FROM file_link l JOIN media_file f ON f.id = l.file_id
             JOIN library_root r ON r.id = f.root_id
             WHERE l.item_id = ? AND f.status = 'present' AND NOT r.read_only LIMIT 1",
        )
        .bind(top)
        .fetch_optional(pool)
        .await?
    } else {
        None
    };
    let mut dest_root = match primary.or(movie_root) {
        Some(id) => root(pool, id).await?,
        None => import_target(pool, library).await?,
    };
    let mut read_only_note = None;
    if dest_root.read_only {
        read_only_note = Some(format!(
            "{} is read-only, so it went to the folder for new items.",
            dest_root.path
        ));
        dest_root = import_target(pool, library).await?;
    }
    let template = dest_root.template()?;

    let filename = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("video.mkv")
        .to_string();
    let mut v = file_values(pool, first, &filename).await?;
    let parsed = parse(&filename);
    let part = match part {
        Some(0) => None,
        Some(n) => Some(n),
        None => parsed.part,
    };
    let mut chosen_subtitles = Vec::new();
    for s in subtitles.iter().flatten() {
        let path = PathBuf::from(&s.path);
        check_source(pool, &path, scan::sidecar::is_subtitle, "subtitle file").await?;
        chosen_subtitles.push((path, s));
    }
    if items.len() > 1 {
        mark_multi_episode(&mut v);
    }

    let (location, sibling) = if kind == "episode" {
        let folder = if dry_run {
            stored_series_folder(pool, top, dest_root.id).await?
        } else {
            Some(series_folder(pool, top, &dest_root).await?)
        };
        // A folder already holding the same season, for adaptive placement.
        let season = v.get("season").cloned();
        let files: Vec<String> = sqlx::query_scalar(
            "SELECT f.relative_path FROM media_file f JOIN file_link l ON l.file_id = f.id
             JOIN item e ON e.id = l.item_id
             WHERE e.parent_id = ? AND f.root_id = ? AND f.status = 'present'",
        )
        .bind(top)
        .bind(dest_root.id)
        .fetch_all(pool)
        .await?;
        let sibling = files.iter().find_map(|path| {
            let g = layout::group(&template, path)?;
            (season.is_some() && g.hints.season.map(|s| s.to_string()) == season)
                .then(|| path.rsplit_once('/').map(|(d, _)| d.to_string()))?
        });
        (folder, sibling)
    } else {
        (None, None)
    };

    // Renamed to the layout unless the import says to keep the name.
    let policy = naming.unwrap_or(Naming::Layout).policy();
    let placement = layout::place(
        policy,
        &template,
        location.as_deref(),
        sibling.as_deref(),
        &Incoming {
            filename: &filename,
            values: v,
        },
    )
    .map_err(|e| OrganizeError::Invalid(e.0))?;
    let Some(mut relative) = placement.path.clone() else {
        return invalid("The destination root is read-only.");
    };
    if policy == WritePolicy::Managed {
        relative = keep_part(relative, part);
    }
    let (old, kept) = older_files(&mut *pool.acquire().await?, items, part, replace, None).await?;
    let shown = |f: &OldFile| f.full.to_string_lossy().into_owned();
    if let Some(same) = same_file(source, old.iter().chain(&kept)).await? {
        return Err(OrganizeError::Conflict(format!(
            "{} already exists, and it's the same file.",
            same.display()
        )));
    }
    let mut destination = Path::new(&dest_root.path).join(&relative);
    let taken = destination.exists();
    if taken
        && !old
            .iter()
            .chain(&kept)
            .any(|f| same_name(&f.full, &destination))
    {
        return Err(OrganizeError::Conflict(format!(
            "{} already exists.",
            destination.display()
        )));
    }
    // Another version of the same item, or one that's only gone afterwards.
    if taken || kept.iter().any(|f| same_name(&f.full, &destination)) {
        let tag = parsed.edition.as_deref().or(parsed.resolution.as_deref());
        relative = version_name(Path::new(&dest_root.path), &relative, tag);
        destination = Path::new(&dest_root.path).join(&relative);
    }
    let note = match read_only_note {
        Some(ro) => format!("{ro} {}", placement.note),
        None => placement.note.clone(),
    };

    // Listed before the new file's arrive: they may share the folder and name.
    let old_sidecars: Vec<(i64, PathBuf)> = old
        .iter()
        .chain(&kept)
        .flat_map(|f| sidecars_of(&f.full).into_iter().map(|s| (f.id, s)))
        .collect();

    let mut sidecar_moves: Vec<(PathBuf, PathBuf)> = sidecars_of(source)
        .into_iter()
        .filter(|s| subtitles.is_none() || !scan::sidecar::is_subtitle(s))
        // One that links to some other kind of file stays behind.
        .filter(|s| std::fs::canonicalize(s).is_ok_and(|file| scan::is_sidecar(&file)))
        .filter_map(|s| sidecar_destination(&s, source, &destination).map(|d| (s, d)))
        .collect();
    for (path, choice) in chosen_subtitles {
        let to = subtitle_destination(&path, choice, &destination, &sidecar_moves);
        sidecar_moves.push((path, to));
    }
    let rel = |p: &Path| scan::relative_path(Path::new(&dest_root.path), p).unwrap_or_default();
    let mut result = ImportResult {
        file_id: 0,
        root_id: dest_root.id,
        path: relative.clone(),
        items: items.to_vec(),
        note,
        sidecars: sidecar_moves.iter().map(|(_, d)| rel(d)).collect(),
        replaced: old.iter().map(shown).collect(),
        existing: kept.iter().map(shown).collect(),
        transfer: planned_transfer(source, Path::new(&dest_root.path), mode),
    };
    if dry_run {
        return Ok(result);
    }

    let (src, dst) = (source.to_path_buf(), destination.clone());
    let moves = sidecar_moves.clone();
    let outdated: Vec<PathBuf> = old_sidecars
        .iter()
        .filter(|(id, _)| old.iter().any(|f| f.id == *id))
        .map(|(_, s)| s.clone())
        .collect();
    result.transfer = tokio::task::spawn_blocking(move || -> Result<TransferMode, FileError> {
        let done = transfer(&src, &dst, mode)?;
        for (s, d) in &moves {
            // The replaced file's own, by the same name: this one takes over.
            if s != d && outdated.contains(d) {
                std::fs::remove_file(d).map_err(|e| FileError::remove(d, e))?;
            }
            if !d.exists() {
                transfer(s, d, mode)?;
            }
        }
        Ok(done)
    })
    .await
    .map_err(|e| io::Error::other(e.to_string()))??;

    let file_id = record_file(pool, dest_root.id, &relative).await?;
    let mut tx = crate::db::begin_write(pool).await?;
    for item in items {
        sqlx::query(
            "INSERT INTO file_link (file_id, item_id, library_id, edition, part, confidence, source, pinned)
             SELECT ?1, ?2, library_id, ?3, ?4, 1, 'path_id', 1 FROM media_file WHERE id = ?1
             ON CONFLICT DO NOTHING",
        )
        .bind(file_id)
        .bind(item)
        .bind(&parsed.edition)
        .bind(part)
        .execute(&mut *tx)
        .await?;
        events::emit(
            &mut tx,
            events::LINK_CREATED,
            json!({ "file_id": file_id, "item_id": item, "source": "import" }),
        )
        .await?;
    }
    scan::add_sidecars(&mut tx, dest_root.id, file_id, &relative, &result.sidecars).await?;
    // One that was gone from the disk already, and whose place this file took.
    let gone = old.into_iter().find(|f| f.full == destination);
    // Looked up again: another import may have finished since.
    let (old, kept) = older_files(&mut tx, items, part, replace, Some(file_id)).await?;
    result.replaced = old.iter().map(shown).collect();
    result.existing = kept.iter().map(shown).collect();
    if replace {
        mark_replaced(&mut tx, &kept, items, part).await?;
    }
    for f in &old {
        sqlx::query("UPDATE media_file SET status = 'removed' WHERE id = ?")
            .bind(f.id)
            .execute(&mut *tx)
            .await?;
        events::emit(
            &mut tx,
            events::FILE_REMOVED,
            json!({ "file_id": f.id, "path": f.path, "replaced_by": file_id }),
        )
        .await?;
    }
    if first_choice && part.is_none() {
        for item in items {
            let others: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                     SELECT 1 FROM file_link l JOIN media_file f ON f.id = l.file_id
                     WHERE l.item_id = ? AND l.file_id <> ? AND l.edition IS ? AND l.part IS NULL
                       AND f.status = 'present')",
            )
            .bind(item)
            .bind(file_id)
            .bind(&parsed.edition)
            .fetch_one(&mut *tx)
            .await?;
            if others {
                prefer(&mut tx, file_id, *item).await?;
            }
        }
    }
    if !old.is_empty() || gone.is_some() {
        events::emit(
            &mut tx,
            events::FILE_UPGRADED,
            json!({ "file_id": file_id, "items": items }),
        )
        .await?;
    }
    crate::wanted::sync_events(&mut tx).await?;
    tx.commit().await?;

    // Only now that the new file is recorded: a deleted one can't be put back.
    for f in &old {
        match std::fs::remove_file(&f.full) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(path = %f.full.display(), %error, "couldn't delete a replaced file");
                sqlx::query("UPDATE media_file SET status = 'present' WHERE id = ?")
                    .bind(f.id)
                    .execute(pool)
                    .await?;
                result.replaced.retain(|p| *p != shown(f));
                result.existing.push(shown(f));
                continue;
            }
        }
        if shares_name(&f.full, Some(&destination)) {
            continue;
        }
        for (_, s) in old_sidecars.iter().filter(|(id, _)| *id == f.id) {
            if !sidecar_moves.iter().any(|(_, to)| to == s) {
                let _ = std::fs::remove_file(s);
            }
        }
    }

    if let Some(f) = gone {
        for (_, s) in old_sidecars.iter().filter(|(id, _)| *id == f.id) {
            if !sidecar_moves.iter().any(|(_, to)| to == s) && !shares_name(&destination, None) {
                let _ = std::fs::remove_file(s);
            }
        }
    }

    // Its streams, now that the file is in place.
    let _ = scan::probe_root(pool, dest_root.id, prober).await;
    result.file_id = file_id;
    Ok(result)
}

/// Records one new file on a root without a full scan; returns its ID. A file
/// that was there before is gone, though no scan has noticed yet.
async fn record_file(
    pool: &SqlitePool,
    root_id: i64,
    relative: &str,
) -> Result<i64, OrganizeError> {
    let root_path: String = sqlx::query_scalar("SELECT path FROM library_root WHERE id = ?")
        .bind(root_id)
        .fetch_one(pool)
        .await?;
    let full = Path::new(&root_path).join(relative);
    let found: Found =
        scan::stat(Path::new(&root_path), &full).map_err(|e| FileError::read(&full, e))?;
    let hash = scan::partial_hash(&full).map_err(|e| FileError::read(&full, e))?;
    let mut tx = crate::db::begin_write(pool).await?;
    let gone: Option<i64> = sqlx::query_scalar(
        "UPDATE media_file SET status = 'removed'
         WHERE root_id = ? AND relative_path = ? AND status = 'present' RETURNING id",
    )
    .bind(root_id)
    .bind(relative)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(gone) = gone {
        events::emit(
            &mut tx,
            events::FILE_REMOVED,
            json!({ "file_id": gone, "path": relative }),
        )
        .await?;
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO media_file
             (root_id, library_id, relative_path, size, mtime, device_id, inode, content_hash)
         SELECT ?1, library_id, ?2, ?3, ?4, ?5, ?6, ?7 FROM library_root WHERE id = ?1
         RETURNING id",
    )
    .bind(root_id)
    .bind(relative)
    .bind(found.size)
    .bind(found.mtime)
    .bind(found.device_id)
    .bind(found.inode)
    .bind(hash)
    .fetch_one(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        events::FILE_ADDED,
        json!({ "file_id": id, "root_id": root_id, "path": relative }),
    )
    .await?;
    tx.commit().await?;
    Ok(id)
}

// ── Organise and move ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PlannedMove {
    pub file_id: i64,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MovePlan {
    pub moves: Vec<PlannedMove>,
    /// Series folders Organise renames, after `moves`.
    pub folders: Vec<FolderRename>,
    /// Files left where they are, and why.
    pub skipped: Vec<String>,
    pub applied: bool,
}

#[derive(sqlx::FromRow)]
struct LinkedFileRow {
    id: i64,
    root_id: i64,
    relative_path: String,
    /// The first of its items.
    item_id: i64,
    items: i64,
    part: Option<i64>,
}

async fn files_of(pool: &SqlitePool, top: i64) -> Result<Vec<LinkedFileRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT f.id, f.root_id, f.relative_path, min(l.item_id) AS item_id,
                count(*) AS items, max(l.part) AS part
         FROM media_file f JOIN file_link l ON l.file_id = f.id JOIN item i ON i.id = l.item_id
         WHERE (i.id = ?1 OR i.parent_id = ?1) AND f.status = 'present'
         GROUP BY f.id ORDER BY f.relative_path",
    )
    .bind(top)
    .fetch_all(pool)
    .await
}

/// What Organise works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrganizeScope {
    Library(i64),
    Root(i64),
    /// A series or a movie.
    Item(i64),
}

/// One series or movie's changes on one root.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OrganizeGroup {
    pub item_id: i64,
    /// `series` or `movie`.
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub root_id: i64,
    pub root_path: String,
    /// The series' folder, renamed as a whole. Applied after `moves`, whose paths
    /// are in the folder as it's named now.
    pub folder: Option<FolderRename>,
    /// Paths relative to the root.
    pub moves: Vec<PlannedMove>,
    /// Files and folders left as they are, and why.
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OrganizePreview {
    /// Only series and movies with something to change or skip, by title.
    pub groups: Vec<OrganizeGroup>,
    /// Files looked at.
    pub files: usize,
    /// Of those, already where the layout puts them.
    pub in_place: usize,
}

/// Roots read once per plan.
#[derive(Default)]
struct Roots(HashMap<i64, RootRow>);

impl Roots {
    async fn get(&mut self, pool: &SqlitePool, id: i64) -> Result<&RootRow, OrganizeError> {
        if let std::collections::hash_map::Entry::Vacant(e) = self.0.entry(id) {
            e.insert(root(pool, id).await?);
        }
        Ok(&self.0[&id])
    }
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// Token values for a file of an item, with what only its name tells.
async fn file_values(
    pool: &SqlitePool,
    item: i64,
    name: &str,
) -> Result<HashMap<&'static str, String>, OrganizeError> {
    let mut v = values(pool, item).await?;
    let parsed = parse(name);
    if let Some(res) = parsed.resolution {
        v.insert("resolution", res);
    }
    if let Some(e) = parsed.edition {
        v.insert("edition", e);
    }
    Ok(v)
}

/// What `template` does with a few real files, each of another title, as if the
/// titles were new. Empty when there are no matched files to show.
pub async fn layout_examples(
    pool: &SqlitePool,
    template: &Template,
    library: i64,
    only_root: Option<i64>,
) -> Result<Vec<LayoutExample>, OrganizeError> {
    let files: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT min(f.id), f.relative_path, l.item_id
         FROM media_file f JOIN file_link l ON l.file_id = f.id JOIN item i ON i.id = l.item_id
         JOIN library_root r ON r.id = f.root_id
         WHERE r.library_id = ?1 AND (?2 IS NULL OR r.id = ?2) AND f.status = 'present'
         GROUP BY coalesce(i.parent_id, i.id) ORDER BY 1 LIMIT 2",
    )
    .bind(library)
    .bind(only_root)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::new();
    for (_, path, item) in files {
        let name = file_name(&path);
        let incoming = Incoming {
            values: file_values(pool, item, &name).await?,
            filename: &name,
        };
        out.push(LayoutExample {
            current: Some(path.clone()),
            ..layout::example(template, &incoming)
        });
    }
    Ok(out)
}

/// Plans renaming one series' or movie's files to the layout, grouped by root.
/// With `store`, a series with no folder on a root gets one stored, as applying
/// needs; a preview leaves the database alone.
async fn plan_item(
    pool: &SqlitePool,
    roots: &mut Roots,
    top: i64,
    only_root: Option<i64>,
    store: bool,
) -> Result<(Vec<OrganizeGroup>, usize, usize), OrganizeError> {
    let (kind, title, year): (String, String, Option<i64>) =
        sqlx::query_as("SELECT kind, title, year FROM item WHERE id = ?")
            .bind(top)
            .fetch_optional(pool)
            .await?
            .ok_or(OrganizeError::NotFound)?;
    if kind != "series" && kind != "movie" {
        return invalid("Organise a series or a movie.");
    }
    let mut groups: Vec<OrganizeGroup> = Vec::new();
    let mut targets = std::collections::HashSet::new();
    let mut files = 0;
    // Files already in place, by root.
    let mut in_place: HashMap<i64, usize> = HashMap::new();
    let rows = files_of(pool, top).await?;
    let names: Vec<(i64, i64, String)> = rows
        .iter()
        .map(|f| (f.id, f.root_id, f.relative_path.clone()))
        .collect();
    for f in rows {
        if only_root.is_some_and(|r| r != f.root_id) {
            continue;
        }
        files += 1;
        let r = roots.get(pool, f.root_id).await?;
        let group = match groups.iter().position(|g| g.root_id == r.id) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(OrganizeGroup {
                    item_id: top,
                    kind: kind.clone(),
                    title: title.clone(),
                    year,
                    root_id: r.id,
                    root_path: r.path.clone(),
                    folder: None,
                    moves: Vec::new(),
                    skipped: Vec::new(),
                });
                groups.last_mut().expect("just pushed")
            }
        };
        if r.read_only {
            group.skipped.push(format!(
                "{}: on a read-only folder, files aren't renamed",
                f.relative_path
            ));
            continue;
        }
        let template = r.template()?;
        let location = match (kind.as_str(), store) {
            ("series", true) => Some(series_folder(pool, top, r).await?),
            ("series", false) => Some(series_folder_preview(pool, top, r).await?),
            _ => None,
        };
        let name = file_name(&f.relative_path);
        let mut v = file_values(pool, f.item_id, &name).await?;
        if f.items > 1 {
            mark_multi_episode(&mut v);
        }
        let placed = layout::place(
            WritePolicy::Managed,
            &template,
            location.as_deref(),
            None,
            &Incoming {
                filename: &name,
                values: v,
            },
        );
        let to = match placed {
            Ok(layout::Placement { path: Some(to), .. }) => keep_part(to, f.part),
            Ok(_) => continue,
            Err(e) => {
                group.skipped.push(format!(
                    "{}: the layout can't name it ({})",
                    f.relative_path, e.0
                ));
                continue;
            }
        };
        if to == f.relative_path {
            *in_place.entry(r.id).or_default() += 1;
            continue;
        }
        let taken = targets.contains(&(r.id, to.clone()))
            || names.iter().any(|(id, root, path)| {
                *id != f.id && *root == r.id && same_name(Path::new(path), Path::new(&to))
            });
        if taken && is_version_of(&f.relative_path, &to) {
            *in_place.entry(r.id).or_default() += 1;
            continue;
        }
        if !targets.insert((r.id, to.clone())) || Path::new(&r.path).join(&to).exists() {
            group
                .skipped
                .push(format!("{}: {to} is taken", f.relative_path));
            continue;
        }
        group.moves.push(PlannedMove {
            file_id: f.id,
            from: f.relative_path,
            to,
        });
    }
    if kind == "series" {
        for group in &mut groups {
            let r = roots.get(pool, group.root_id).await?;
            if r.read_only {
                continue;
            }
            match plan_folder(pool, top, r).await? {
                Some(Ok(folder)) => {
                    in_place.remove(&r.id);
                    group.folder = Some(folder);
                }
                Some(Err(problem)) => group.skipped.push(format!("The series folder: {problem}")),
                None => {}
            }
        }
    }
    Ok((groups, files, in_place.values().sum()))
}

/// The rename that brings a series' stored folder in line with the layout, or
/// why it can't be. None when it's in line already.
async fn plan_folder(
    pool: &SqlitePool,
    series: i64,
    root: &RootRow,
) -> Result<Option<Result<FolderRename, String>>, OrganizeError> {
    let Some(from) = stored_series_folder(pool, series, root.id).await? else {
        return Ok(None);
    };
    // Two series that share a folder already stay there.
    if layout_folder(root, values(pool, series).await?).is_ok_and(|plain| plain == from) {
        return Ok(None);
    }
    let to = match new_series_folder(pool, series, root).await {
        Ok(to) => to,
        Err(OrganizeError::Invalid(e)) => {
            return Ok(Some(Err(format!("the layout can't name it ({e})"))));
        }
        Err(e) => return Err(e),
    };
    // IDs in the name identify the series, so a layout without any doesn't take
    // them away.
    if to == from || (layout::has_ids(&from) && !layout::has_ids(&to)) {
        return Ok(None);
    }
    if let Some(problem) = folder_conflict(pool, series, root, &from, &to).await? {
        return Ok(Some(Err(problem)));
    }
    Ok(Some(Ok(FolderRename {
        root_id: root.id,
        from,
        to,
    })))
}

/// Renames a series' or movie's files on writable roots to match the template,
/// then the series' folder.
pub async fn organize(
    pool: &SqlitePool,
    top: i64,
    dry_run: bool,
) -> Result<MovePlan, OrganizeError> {
    let (groups, _, _) = plan_item(pool, &mut Roots::default(), top, None, !dry_run).await?;
    let mut plan = MovePlan {
        moves: Vec::new(),
        folders: Vec::new(),
        skipped: Vec::new(),
        applied: false,
    };
    for g in groups {
        plan.moves.extend(g.moves);
        plan.folders.extend(g.folder);
        plan.skipped.extend(g.skipped);
    }
    if !dry_run {
        apply_plan(pool, &mut plan, None).await?;
        for f in std::mem::take(&mut plan.folders) {
            let r = root(pool, f.root_id).await?;
            match rename_folder(pool, top, &r, &f.from, &f.to).await {
                Ok(()) => plan.folders.push(f),
                Err(OrganizeError::Db(e)) => return Err(e.into()),
                Err(e) => plan.skipped.push(format!("The series folder: {e}")),
            }
        }
        plan.applied = true;
    }
    Ok(plan)
}

/// What renaming the files in `scope` to their root's layout would change.
/// Nothing is written; apply the moves wanted with [`apply_organize`].
pub async fn preview_organize(
    pool: &SqlitePool,
    scope: OrganizeScope,
) -> Result<OrganizePreview, OrganizeError> {
    let (items, only_root): (Vec<i64>, Option<i64>) = match scope {
        OrganizeScope::Item(id) => (vec![id], None),
        OrganizeScope::Library(id) => {
            let kind: String = sqlx::query_scalar("SELECT kind FROM library WHERE id = ?")
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(OrganizeError::NotFound)?;
            if kind == "folders" {
                return invalid("A folder library is never organised.");
            }
            let items = sqlx::query_scalar(
                "SELECT DISTINCT coalesce(i.parent_id, i.id) FROM media_file f
                 JOIN file_link l ON l.file_id = f.id JOIN item i ON i.id = l.item_id
                 JOIN library_root r ON r.id = f.root_id
                 WHERE r.library_id = ? AND f.status = 'present'",
            )
            .bind(id)
            .fetch_all(pool)
            .await?;
            (items, None)
        }
        OrganizeScope::Root(id) => {
            let r = root(pool, id).await?;
            if r.kind == "folders" {
                return invalid("A folder library is never organised.");
            }
            if r.read_only {
                return invalid(format!(
                    "{} is read-only. Make it writable in its settings to organise it.",
                    r.path
                ));
            }
            let items = sqlx::query_scalar(
                "SELECT DISTINCT coalesce(i.parent_id, i.id) FROM media_file f
                 JOIN file_link l ON l.file_id = f.id JOIN item i ON i.id = l.item_id
                 WHERE f.root_id = ? AND f.status = 'present'",
            )
            .bind(id)
            .fetch_all(pool)
            .await?;
            (items, Some(id))
        }
    };
    let mut roots = Roots::default();
    let mut preview = OrganizePreview {
        groups: Vec::new(),
        files: 0,
        in_place: 0,
    };
    for item in items {
        let (groups, files, in_place) = plan_item(pool, &mut roots, item, only_root, false).await?;
        preview.files += files;
        preview.in_place += in_place;
        preview.groups.extend(
            groups
                .into_iter()
                .filter(|g| g.folder.is_some() || !g.moves.is_empty() || !g.skipped.is_empty()),
        );
    }
    preview.groups.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then(a.year.cmp(&b.year))
            .then(a.root_path.cmp(&b.root_path))
    });
    Ok(preview)
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FailedMove {
    pub file_id: i64,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OrganizeApplied {
    pub moved: Vec<PlannedMove>,
    pub failed: Vec<FailedMove>,
    pub renamed_folders: Vec<FolderRename>,
    pub failed_folders: Vec<FailedFolder>,
}

/// A series' folder that couldn't be renamed.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FailedFolder {
    pub root_id: i64,
    pub from: String,
    pub error: String,
}

/// Whether `path` names something inside a root it's relative to.
fn is_inside(path: &str) -> bool {
    !path.is_empty()
        && !Path::new(path).is_absolute()
        && !path
            .split('/')
            .any(|part| part == ".." || part == "." || part.is_empty())
}

/// Applies moves from a preview, each within its file's root. Each is checked
/// against the file as it is now: still at `from`, on a writable root, with
/// nothing at `to`. A move that fails is reported and the rest go on. Then
/// series' folders are renamed, checked the same way.
pub async fn apply_organize(
    pool: &SqlitePool,
    moves: &[PlannedMove],
    folders: &[FolderRename],
) -> Result<OrganizeApplied, OrganizeError> {
    let mut roots = Roots::default();
    let mut done = OrganizeApplied {
        moved: Vec::new(),
        failed: Vec::new(),
        renamed_folders: Vec::new(),
        failed_folders: Vec::new(),
    };
    let mut series_seen = std::collections::HashSet::new();
    for m in moves {
        let fail = |error: String| FailedMove {
            file_id: m.file_id,
            error,
        };
        let row: Option<(i64, String, String)> =
            sqlx::query_as("SELECT root_id, relative_path, status FROM media_file WHERE id = ?")
                .bind(m.file_id)
                .fetch_optional(pool)
                .await?;
        let Some((root_id, path, status)) = row else {
            done.failed
                .push(fail("The file is no longer known.".into()));
            continue;
        };
        if status != "present" || path != m.from {
            done.failed
                .push(fail(format!("{} changed since the preview.", m.from)));
            continue;
        }
        let r = roots.get(pool, root_id).await?;
        if r.read_only {
            done.failed.push(fail(format!("{} is read-only.", r.path)));
            continue;
        }
        if !is_inside(&m.to) {
            done.failed
                .push(fail(format!("{} isn't a path inside the folder.", m.to)));
            continue;
        }
        // A series gets its folder on this root stored, as Organise would.
        if r.kind == "tv" {
            let series: Option<i64> = sqlx::query_scalar(
                "SELECT i.parent_id FROM file_link l JOIN item i ON i.id = l.item_id
                 WHERE l.file_id = ? AND i.parent_id IS NOT NULL LIMIT 1",
            )
            .bind(m.file_id)
            .fetch_optional(pool)
            .await?;
            if let Some(series) = series
                && series_seen.insert((series, root_id))
            {
                series_folder(pool, series, r).await?;
            }
        }
        match apply_move(pool, m, None).await {
            Ok(problems) => {
                done.moved.push(m.clone());
                done.failed.extend(problems.into_iter().map(fail));
            }
            Err(OrganizeError::Db(e)) => return Err(e.into()),
            Err(e) => {
                tracing::warn!(path = %m.from, error = ?e, "couldn't move a file");
                done.failed.push(fail(e.to_string()));
            }
        }
    }
    for f in folders {
        match apply_folder(pool, &mut roots, f).await {
            Ok(()) => done.renamed_folders.push(f.clone()),
            Err(OrganizeError::Db(e)) => return Err(e.into()),
            Err(e) => {
                tracing::warn!(path = %f.from, error = ?e, "couldn't rename a folder");
                done.failed_folders.push(FailedFolder {
                    root_id: f.root_id,
                    from: f.from.clone(),
                    error: e.to_string(),
                });
            }
        }
    }
    Ok(done)
}

/// Renames a series' folder as a preview had it, if it's still the series'.
async fn apply_folder(
    pool: &SqlitePool,
    roots: &mut Roots,
    f: &FolderRename,
) -> Result<(), OrganizeError> {
    let r = roots.get(pool, f.root_id).await?;
    if r.read_only {
        return invalid(format!("{} is read-only.", r.path));
    }
    if !is_inside(&f.to) {
        return invalid(format!("{} isn't a path inside the folder.", f.to));
    }
    let series: Option<i64> = sqlx::query_scalar(
        "SELECT series_item_id FROM series_location WHERE root_id = ? AND path = ?",
    )
    .bind(f.root_id)
    .bind(&f.from)
    .fetch_optional(pool)
    .await?;
    let Some(series) = series else {
        return Err(OrganizeError::Conflict(format!(
            "{} changed since the preview.",
            f.from
        )));
    };
    rename_folder(pool, series, r, &f.from, &f.to).await
}

/// Moves a series' files to another root, into its folder there (resolved by
/// the template once), keeping their layout below the series folder. The new
/// folder becomes the primary location.
pub async fn move_series(
    pool: &SqlitePool,
    series: i64,
    to_root: i64,
    dry_run: bool,
) -> Result<MovePlan, OrganizeError> {
    let library: Option<i64> =
        sqlx::query_scalar("SELECT library_id FROM item WHERE id = ? AND kind = 'series'")
            .bind(series)
            .fetch_optional(pool)
            .await?
            .ok_or(OrganizeError::NotFound)?;
    let target = root(pool, to_root).await?;
    let target_library: i64 =
        sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
            .bind(to_root)
            .fetch_one(pool)
            .await?;
    if library != Some(target_library) {
        return invalid("Move a series into a root of its own library.");
    }
    if target.read_only {
        return invalid("That root is read-only.");
    }
    if target.kind != "tv" {
        return invalid("Move a series into a TV library's root.");
    }
    let new_folder = if dry_run {
        series_folder_preview(pool, series, &target).await?
    } else {
        series_folder(pool, series, &target).await?
    };
    let locations: HashMap<i64, String> = sqlx::query_as::<_, (i64, String)>(
        "SELECT root_id, path FROM series_location WHERE series_item_id = ?",
    )
    .bind(series)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();

    let mut plan = MovePlan {
        moves: Vec::new(),
        folders: Vec::new(),
        skipped: Vec::new(),
        applied: false,
    };
    for f in files_of(pool, series).await? {
        if f.root_id == to_root {
            continue;
        }
        let source_root = root(pool, f.root_id).await?;
        if source_root.read_only {
            plan.skipped.push(format!(
                "{}: on a read-only root; it stays, and keeps its location",
                f.relative_path
            ));
            continue;
        }
        // Keep the layout below the old series folder, if the file is inside it.
        let below = locations
            .get(&f.root_id)
            .and_then(|loc| f.relative_path.strip_prefix(&format!("{loc}/")))
            .map(str::to_string)
            .unwrap_or_else(|| {
                f.relative_path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&f.relative_path)
                    .to_string()
            });
        let to = format!("{new_folder}/{below}");
        if Path::new(&target.path).join(&to).exists() {
            plan.skipped
                .push(format!("{}: {to} is taken", f.relative_path));
            continue;
        }
        plan.moves.push(PlannedMove {
            file_id: f.id,
            from: format!(
                "{}/{}",
                source_root.path.trim_end_matches('/'),
                f.relative_path
            ),
            to,
        });
    }
    if !dry_run {
        apply_plan(pool, &mut plan, Some(&target)).await?;
        // The new folder is the primary location; old ones with no files left go.
        let mut tx = crate::db::begin_write(pool).await?;
        sqlx::query("UPDATE series_location SET is_primary = 0 WHERE series_item_id = ?")
            .bind(series)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE series_location SET is_primary = 1 WHERE series_item_id = ? AND root_id = ? AND path = ?")
            .bind(series)
            .bind(to_root)
            .bind(&new_folder)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "DELETE FROM series_location WHERE series_item_id = ?1 AND NOT (root_id = ?2 AND path = ?3)
               AND NOT EXISTS (SELECT 1 FROM media_file f JOIN file_link l ON l.file_id = f.id
                               JOIN item e ON e.id = l.item_id
                               WHERE e.parent_id = ?1 AND f.root_id = series_location.root_id
                                 AND f.status <> 'removed'
                                 AND substr(f.relative_path, 1, length(series_location.path) + 1) = series_location.path || '/')",
        )
        .bind(series)
        .bind(to_root)
        .bind(&new_folder)
        .execute(&mut *tx)
        .await?;
        events::emit(
            &mut tx,
            events::SERIES_MOVED,
            json!({ "series_id": series, "root_id": to_root, "path": new_folder }),
        )
        .await?;
        tx.commit().await?;
        plan.applied = true;
    }
    Ok(plan)
}

/// A series folder (relative to its root) with the provider IDs in its name set
/// to `ids`; None when they already agree.
pub fn corrected_folder(path: &str, ids: &[(String, String)]) -> Option<String> {
    let (parent, name) = match path.rsplit_once('/') {
        Some((parent, name)) => (Some(parent), name),
        None => (None, path),
    };
    let name = layout::corrected_ids(name, ids)?;
    Some(match parent {
        Some(parent) => format!("{parent}/{name}"),
        None => name,
    })
}

/// A series' folder renamed as a whole; paths are relative to the root.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FolderRename {
    pub root_id: i64,
    pub from: String,
    pub to: String,
}

/// Renames a series' folder on a root so the provider IDs in its name are the
/// series' own, e.g. after a wrong `[tmdb-…]` tag led to a wrong match. The
/// folder moves as a whole; file rows follow it. Read-only roots are never
/// written: turn read-only off first.
pub async fn fix_folder_ids(
    pool: &SqlitePool,
    series: i64,
    root_id: i64,
) -> Result<FolderRename, OrganizeError> {
    let from: String = sqlx::query_scalar(
        "SELECT path FROM series_location WHERE series_item_id = ? AND root_id = ?",
    )
    .bind(series)
    .bind(root_id)
    .fetch_optional(pool)
    .await?
    .ok_or(OrganizeError::NotFound)?;
    let r = root(pool, root_id).await?;
    if r.read_only {
        return invalid(format!(
            "{} is read-only. Turn read-only off in its settings to rename the folder.",
            r.path
        ));
    }
    let ids: Vec<(String, String)> =
        sqlx::query_as("SELECT provider, value FROM external_id WHERE item_id = ?")
            .bind(series)
            .fetch_all(pool)
            .await?;
    let Some(to) = corrected_folder(&from, &ids) else {
        return invalid("The folder's name already has the series' IDs.");
    };
    rename_folder(pool, series, &r, &from, &to).await?;
    Ok(FolderRename { root_id, from, to })
}

/// Why a series' folder can't be renamed from `from` to `to` on `root`, going by
/// what else is in the folder or has the name.
async fn folder_conflict(
    pool: &SqlitePool,
    series: i64,
    root: &RootRow,
    from: &str,
    to: &str,
) -> Result<Option<String>, sqlx::Error> {
    let shared: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM series_location
                        WHERE root_id = ?1 AND series_item_id <> ?2
                          AND (path = ?3 OR substr(path, 1, length(?3) + 1) = ?3 || '/'))
             OR EXISTS (SELECT 1 FROM media_file f JOIN file_link l ON l.file_id = f.id
                        JOIN item i ON i.id = l.item_id
                        WHERE f.root_id = ?1 AND f.status = 'present'
                          AND coalesce(i.parent_id, i.id) <> ?2
                          AND substr(f.relative_path, 1, length(?3) + 1) = ?3 || '/')",
    )
    .bind(root.id)
    .bind(series)
    .bind(from)
    .fetch_one(pool)
    .await?;
    if shared {
        return Ok(Some(format!("{from} has files of another series too")));
    }
    let stored: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM series_location WHERE root_id = ? AND path = ?)",
    )
    .bind(root.id)
    .bind(to)
    .fetch_one(pool)
    .await?;
    if stored || Path::new(&root.path).join(to).exists() {
        return Ok(Some(format!("{to} already exists")));
    }
    Ok(None)
}

/// Renames a series' folder within a root as a whole, with everything in it;
/// file rows and whatever else is stored by path follow it.
async fn rename_folder(
    pool: &SqlitePool,
    series: i64,
    root: &RootRow,
    from: &str,
    to: &str,
) -> Result<(), OrganizeError> {
    let base = PathBuf::from(&root.path);
    let (old, new) = (base.join(from), base.join(to));
    if !old.is_dir() {
        return Err(OrganizeError::Conflict(format!(
            "{} isn't there.",
            old.display()
        )));
    }
    if let Some(problem) = folder_conflict(pool, series, root, from, to).await? {
        return Err(OrganizeError::Conflict(format!("{problem}.")));
    }
    rename_on_disk(&base, &old, &new).await?;
    if let Err(error) = follow_rename(pool, series, root, from, to).await {
        // The database still has the old folder, so that's where it goes back.
        tracing::warn!(%from, %to, %error, "couldn't save a renamed folder, so it's renamed back");
        if let Err(error) = rename_on_disk(&base, &new, &old).await {
            tracing::error!(%from, %to, %error, "couldn't rename the folder back");
        }
        return Err(error);
    }
    Ok(())
}

/// Renames the folder `old` to `new`, both below `base`, making the folders it
/// goes in and removing those it leaves empty.
async fn rename_on_disk(base: &Path, old: &Path, new: &Path) -> Result<(), OrganizeError> {
    let (base, old, new) = (base.to_path_buf(), old.to_path_buf(), new.to_path_buf());
    tokio::task::spawn_blocking(move || -> Result<(), FileError> {
        // Grouping levels of the layout may be new, and old ones left empty.
        let parent = new.parent().unwrap_or(&base);
        std::fs::create_dir_all(parent).map_err(|e| FileError::write(&new, e))?;
        let renamed = std::fs::rename(&old, &new).map_err(|e| move_error(&old, &new, e));
        let left = if renamed.is_ok() {
            old.parent()
        } else {
            new.parent()
        };
        if let Some(dir) = left {
            prune_empty(dir, &base);
        }
        renamed
    })
    .await
    .map_err(|e| io::Error::other(e.to_string()))??;
    Ok(())
}

/// Makes everything stored below the folder `from` of a root follow it to `to`,
/// where it is by now.
async fn follow_rename(
    pool: &SqlitePool,
    series: i64,
    root: &RootRow,
    from: &str,
    to: &str,
) -> Result<(), OrganizeError> {
    let root_id = root.id;
    let (old_prefix, new_prefix) = (format!("{from}/"), format!("{to}/"));
    // Looked up before taking the write lock: the disk may be slow.
    let there = files_there(pool, root, &old_prefix, &new_prefix).await?;
    let mut tx = crate::db::begin_write(pool).await?;
    // The new folder wasn't there before: rows in it are from a scan that looked
    // between the rename and now, or long out of date.
    sqlx::query(
        "UPDATE media_file SET status = 'removed'
         WHERE root_id = ?1 AND substr(relative_path, 1, length(?2)) = ?2 AND status <> 'removed'",
    )
    .bind(root_id)
    .bind(&new_prefix)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM sidecar
         WHERE root_id = ?1 AND location = 'root' AND substr(relative_path, 1, length(?2)) = ?2",
    )
    .bind(root_id)
    .bind(&new_prefix)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM ignored_folder
         WHERE root_id = ?1 AND (folder_path = ?2 OR substr(folder_path, 1, length(?2) + 1) = ?2 || '/')",
    )
    .bind(root_id)
    .bind(to)
    .execute(&mut *tx)
    .await?;
    let moved: Vec<(i64, String)> = sqlx::query_as(
        "UPDATE media_file SET relative_path = ?3 || substr(relative_path, length(?2) + 1)
         WHERE root_id = ?1 AND substr(relative_path, 1, length(?2)) = ?2
         RETURNING id, relative_path",
    )
    .bind(root_id)
    .bind(&old_prefix)
    .bind(&new_prefix)
    .fetch_all(&mut *tx)
    .await?;
    // A scan that looked in between has the files as missing. Ones that were
    // missing already stay so, and so does an older row of a path that has a
    // file again: of those, the one seen last is the file.
    for id in there {
        sqlx::query(
            "UPDATE media_file SET status = 'present'
             WHERE id = ?1 AND status = 'missing' AND NOT EXISTS (
                 SELECT 1 FROM media_file other
                 WHERE other.root_id = media_file.root_id AND other.status = 'present'
                   AND other.relative_path = media_file.relative_path)",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE sidecar SET relative_path = ?3 || substr(relative_path, length(?2) + 1)
         WHERE root_id = ?1 AND location = 'root' AND substr(relative_path, 1, length(?2)) = ?2",
    )
    .bind(root_id)
    .bind(&old_prefix)
    .bind(&new_prefix)
    .execute(&mut *tx)
    .await?;
    for table in ["series_location", "ignored_folder", "match_candidate"] {
        let column = if table == "series_location" {
            "path"
        } else {
            "folder_path"
        };
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET {column} = CASE WHEN {column} = ?2 THEN ?3
                 ELSE ?3 || substr({column}, length(?2) + 1) END
             WHERE root_id = ?1 AND ({column} = ?2 OR substr({column}, 1, length(?2) + 1) = ?2 || '/')"
        )))
        .bind(root_id)
        .bind(from)
        .bind(to)
        .execute(&mut *tx)
        .await?;
    }
    for (file_id, path) in &moved {
        let before = format!("{from}{}", &path[to.len()..]);
        events::emit(
            &mut tx,
            events::FILE_MOVED,
            json!({ "file_id": file_id, "root_id": root_id, "path": path, "from": before }),
        )
        .await?;
    }
    events::emit(
        &mut tx,
        events::SERIES_MOVED,
        json!({ "series_id": series, "root_id": root_id, "path": to, "from": from }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The rows below the folder `old_prefix` whose files are on disk below
/// `new_prefix` now, the last seen first.
async fn files_there(
    pool: &SqlitePool,
    root: &RootRow,
    old_prefix: &str,
    new_prefix: &str,
) -> Result<Vec<i64>, OrganizeError> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, substr(relative_path, length(?2) + 1) FROM media_file
         WHERE root_id = ?1 AND substr(relative_path, 1, length(?2)) = ?2 AND status <> 'removed'
         ORDER BY last_seen DESC, id DESC",
    )
    .bind(root.id)
    .bind(old_prefix)
    .fetch_all(pool)
    .await?;
    let folder = Path::new(&root.path).join(new_prefix);
    let there = tokio::task::spawn_blocking(move || {
        rows.into_iter()
            .filter(|(_, path)| folder.join(path).is_file())
            .map(|(id, _)| id)
            .collect()
    })
    .await
    .map_err(|e| io::Error::other(e.to_string()))?;
    Ok(there)
}

/// Moves a file on disk, with its sidecars, and updates its rows in place.
/// Within a root, `from` and `to` are relative to it; with `target`, `from` is
/// absolute and `to` is relative to the target root.
///
/// Answers why any sidecars stayed behind: the video has moved all the same.
async fn apply_move(
    pool: &SqlitePool,
    m: &PlannedMove,
    target: Option<&RootRow>,
) -> Result<Vec<String>, OrganizeError> {
    let (root_id, root_path): (i64, String) = sqlx::query_as(
        "SELECT r.id, r.path FROM media_file f JOIN library_root r ON r.id = f.root_id WHERE f.id = ?",
    )
    .bind(m.file_id)
    .fetch_one(pool)
    .await?;
    let from = match target {
        Some(_) => PathBuf::from(&m.from),
        None => Path::new(&root_path).join(&m.from),
    };
    let (dest_root_id, dest_root_path) = match target {
        Some(t) => (t.id, t.path.clone()),
        None => (root_id, root_path.clone()),
    };
    let (base, dest_base) = (PathBuf::from(root_path), PathBuf::from(dest_root_path));
    let to = dest_base.join(&m.to);
    let (old_base, new_base) = (base.clone(), dest_base.clone());
    let to_stat = to.clone();
    // The sidecars that moved, as paths below their roots, and what didn't.
    type Moved = (Vec<(String, String)>, Vec<String>);
    let (sidecars, problems) = tokio::task::spawn_blocking(move || -> Result<Moved, FileError> {
        let sidecars: Vec<(PathBuf, PathBuf)> = sidecars_of(&from)
            .into_iter()
            .filter_map(|s| sidecar_destination(&s, &from, &to).map(|d| (s, d)))
            .collect();
        transfer(&from, &to, TransferMode::Move)?;
        let (mut moved, mut problems) = (Vec::new(), Vec::new());
        for (s, d) in &sidecars {
            if d.exists() {
                continue;
            }
            if let Err(error) = transfer(s, d, TransferMode::Move) {
                tracing::warn!(path = %s.display(), %error, "couldn't move a sidecar");
                problems.push(error.to_string());
                continue;
            }
            if let (Some(old), Some(new)) = (
                scan::relative_path(&old_base, s),
                scan::relative_path(&new_base, d),
            ) {
                moved.push((old, new));
            }
        }
        if let Some(dir) = from.parent() {
            prune_empty(dir, &old_base);
        }
        Ok((moved, problems))
    })
    .await
    .map_err(|e| io::Error::other(e.to_string()))??;

    let found = scan::stat(&dest_base, &to_stat).map_err(|e| FileError::read(&to_stat, e))?;
    let mut tx = crate::db::begin_write(pool).await?;
    // A sidecar's row names its file's root too, so they change together.
    sqlx::query("PRAGMA defer_foreign_keys = ON")
        .execute(&mut *tx)
        .await?;
    // The same rows, not new ones: what users have saved for a subtitle file
    // belongs to its row.
    for (old, new) in &sidecars {
        let row: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM sidecar WHERE root_id = ? AND location = 'root' AND relative_path = ?",
        )
        .bind(root_id)
        .bind(old)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            continue;
        };
        sqlx::query(
            "DELETE FROM sidecar WHERE root_id = ? AND location = 'root' AND relative_path = ?",
        )
        .bind(dest_root_id)
        .bind(new)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE sidecar SET file_id = ?, root_id = ?, relative_path = ? WHERE id = ?")
            .bind(m.file_id)
            .bind(dest_root_id)
            .bind(new)
            .bind(row)
            .execute(&mut *tx)
            .await?;
    }
    // Ones that stayed on another root aren't this file's any more.
    sqlx::query("DELETE FROM sidecar WHERE file_id = ? AND root_id <> ?")
        .bind(m.file_id)
        .bind(dest_root_id)
        .execute(&mut *tx)
        .await?;
    // A scan may have looked between the move and now: it saw the file gone
    // from the old place, or new in this one.
    sqlx::query(
        "UPDATE media_file SET status = 'removed'
         WHERE root_id = ? AND relative_path = ? AND id <> ? AND status <> 'removed'",
    )
    .bind(dest_root_id)
    .bind(&m.to)
    .bind(m.file_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE media_file SET root_id = ?, relative_path = ?, device_id = ?, inode = ?, mtime = ?,
             status = CASE status WHEN 'missing' THEN 'present' ELSE status END,
             last_seen = unixepoch() WHERE id = ?",
    )
    .bind(dest_root_id)
    .bind(&m.to)
    .bind(found.device_id)
    .bind(found.inode)
    .bind(found.mtime)
    .bind(m.file_id)
    .execute(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        events::FILE_MOVED,
        json!({ "file_id": m.file_id, "root_id": dest_root_id, "path": m.to, "from": m.from }),
    )
    .await?;
    tx.commit().await?;
    Ok(problems)
}

/// Applies a plan's moves one by one. What can't be moved goes from its moves to
/// `skipped`, with the reason, and the rest go on. An error if nothing moved.
async fn apply_plan(
    pool: &SqlitePool,
    plan: &mut MovePlan,
    target: Option<&RootRow>,
) -> Result<(), OrganizeError> {
    let mut first_error = None;
    for m in std::mem::take(&mut plan.moves) {
        match apply_move(pool, &m, target).await {
            Ok(problems) => {
                plan.skipped.extend(problems);
                plan.moves.push(m);
            }
            Err(OrganizeError::Db(e)) => return Err(e.into()),
            Err(e) => {
                tracing::warn!(path = %m.from, error = ?e, "couldn't move a file");
                plan.skipped.push(format!("{}: {e}", m.from));
                first_error.get_or_insert(e);
            }
        }
    }
    match first_error {
        Some(e) if plan.moves.is_empty() => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfers_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.mkv");
        let b = dir.path().join("sub/b.mkv");
        std::fs::write(&a, "video").unwrap();
        transfer(&a, &b, TransferMode::Hardlink).unwrap();
        assert!(a.exists() && b.exists());
        let err = transfer(&a, &b, TransferMode::Copy).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        let c = dir.path().join("c.mkv");
        transfer(&a, &c, TransferMode::Move).unwrap();
        assert!(!a.exists() && c.exists());
    }

    #[test]
    fn a_copy_appears_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let names = || {
            let mut names: Vec<String> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        let a = dir.path().join("a.mkv");
        let b = dir.path().join("b.mkv");
        std::fs::write(&a, "video").unwrap();
        copy_checked(&a, &b).unwrap();
        assert_eq!(std::fs::read(&b).unwrap(), b"video");
        assert_eq!(names(), ["a.mkv", "b.mkv"], "no temporary file left");

        // Taken while copying: neither overwritten nor left half done.
        std::fs::write(&b, "someone else's").unwrap();
        let err = copy_checked(&a, &b).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&b).unwrap(), b"someone else's");
        assert_eq!(names(), ["a.mkv", "b.mkv"]);

        // What a crash left goes, but not a copy that may still be running.
        let left = format!("{PARTIAL_PREFIX}x{PARTIAL_SUFFIX}");
        std::fs::write(dir.path().join(&left), "vid").unwrap();
        remove_abandoned(dir.path(), PARTIAL_ABANDONED);
        assert_eq!(names().len(), 3);
        remove_abandoned(dir.path(), std::time::Duration::ZERO);
        assert_eq!(names(), ["a.mkv", "b.mkv"]);
    }

    #[test]
    fn sidecars_follow_their_video_name() {
        let d = sidecar_destination(
            Path::new("/in/x.en.srt"),
            Path::new("/in/x.mkv"),
            Path::new("/lib/Show - S01E01.mkv"),
        );
        assert_eq!(d.unwrap(), Path::new("/lib/Show - S01E01.en.srt"));
        let dir = tempfile::tempdir().unwrap();
        for f in ["x.mkv", "x.en.srt", "x-thumb.jpg", "xy.srt", "other.srt"] {
            std::fs::write(dir.path().join(f), "").unwrap();
        }
        let mut found: Vec<String> = sidecars_of(&dir.path().join("x.mkv"))
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        found.sort();
        assert_eq!(found, ["x-thumb.jpg", "x.en.srt"]);
    }
}
