//! Finding files to import: what's in a folder outside the library, which of it
//! looks finished, and which series episode or movie each video probably is.
//! Importing one is `organize::import_file`. Design: `docs/library-management.md`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::matcher::episodes::{self, SeriesIndex};
use crate::matcher::score::similarity;
use crate::parse::{Extra, Parsed, parse};
use crate::scan;

#[derive(Debug, thiserror::Error)]
pub enum ImportsError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// How long a file must stay unchanged before it counts as finished, by default.
pub const SETTLE_SECONDS: i64 = 120;

/// Suffixes download tools give a file while they write it.
const UNFINISHED_SUFFIXES: &[&str] = &[
    ".part",
    ".partial",
    ".!qb",
    ".!ut",
    ".!bt",
    ".crdownload",
    ".tmp",
];

/// Folders download tools unpack or park failures in (SABnzbd, NZBGet).
fn is_work_folder(name: &str) -> bool {
    name.starts_with("_UNPACK_") || name.starts_with("_FAILED_")
}

/// Whether a name marks a file still being written, whatever it ends up as.
pub fn has_unfinished_marker(name: &str) -> bool {
    let lower = name.to_lowercase();
    name.starts_with('.') || UNFINISHED_SUFFIXES.iter().any(|s| lower.ends_with(s))
}

/// Why a video doesn't look finished yet, if it doesn't: a download tool's
/// control file next to it, or it changed within `settle` seconds of `now`.
pub fn not_finished(path: &Path, mtime: i64, now: i64, settle: i64) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    if path.with_file_name(format!("{name}.aria2")).exists() {
        return Some("aria2 is still downloading it".into());
    }
    let age = now - mtime;
    if age < settle {
        return Some(format!(
            "It changed {} ago; waiting until it has been still for {}",
            seconds(age.max(0)),
            seconds(settle)
        ));
    }
    None
}

fn seconds(s: i64) -> String {
    if s < 90 {
        format!("{s} s")
    } else {
        format!("{} min", (s + 30) / 60)
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GuessedEpisode {
    pub id: i64,
    /// `S01E02`, or `E12` without a season.
    pub label: String,
    pub title: String,
}

/// Which series episode(s) or movie a file probably is.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportGuess {
    /// The series or movie.
    pub item_id: i64,
    /// `series` or `movie`.
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    /// For a series: the episodes, if the name says which; empty otherwise.
    pub episodes: Vec<GuessedEpisode>,
    /// 0–1.
    pub confidence: f64,
    /// The movie, or one of the episodes, already has a file: importing adds
    /// another version, or replaces it.
    pub has_file: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportCandidate {
    /// Absolute.
    pub path: String,
    /// Relative to the folder looked at.
    pub relative_path: String,
    pub size: i64,
    pub mtime: i64,
    /// Why it doesn't look finished yet.
    pub waiting: Option<String>,
    /// On the same filesystem as a writable folder of the library, so a hard
    /// link can work.
    pub same_disk: bool,
    pub guess: Option<ImportGuess>,
    /// What the path says about its title, for searching.
    pub hints: crate::layout::Hints,
    /// A sample, trailer or other extra, by its name or folder. The library
    /// doesn't keep extras, so these aren't imported unless a person says
    /// they're the episode or movie.
    pub extra: Option<Extra>,
    /// For a movie split over files: which part its name says (`CD1`, `part2`).
    pub part: Option<i64>,
}

/// A subtitle file found with the videos.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportSubtitle {
    /// Absolute.
    pub path: String,
    /// Relative to the folder looked at.
    pub relative_path: String,
    pub size: i64,
    /// The video it belongs to, by its name or its `Subs` folder: an index in
    /// `files`. None when nothing says.
    pub video: Option<usize>,
    /// ISO 639-2/B, as the name says.
    pub language: Option<String>,
    pub forced: bool,
    pub hearing_impaired: bool,
}

/// A language a subtitle can be named with.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SubtitleLanguage {
    /// ISO 639-2/B.
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportListing {
    pub path: String,
    pub files: Vec<ImportCandidate>,
    /// Files skipped because their name says they're still being written.
    pub unfinished: usize,
    /// More videos than are listed.
    pub truncated: bool,
    /// The files by series or movie, with where each goes and what needs a
    /// look (`import_plan::plan`).
    pub groups: Vec<crate::import_plan::ImportGroup>,
    /// Subtitle files, each with the video it belongs to.
    pub subtitles: Vec<ImportSubtitle>,
    /// The languages a subtitle can be given.
    pub languages: Vec<SubtitleLanguage>,
}

/// At most this many videos are listed.
const MAX_FILES: usize = 1000;
/// Nor deeper than this.
const MAX_DEPTH: usize = 6;

struct LibraryItem {
    id: i64,
    kind: String,
    title: String,
    year: Option<i64>,
}

/// The videos under `folder` (or the video it names) that could be imported
/// into `library_id`, each with a guess at what it is.
pub async fn list(
    pool: &SqlitePool,
    library_id: i64,
    folder: &str,
    settle: i64,
) -> Result<ImportListing, ImportsError> {
    let (listing, _) = list_unhandled(pool, library_id, folder, settle, |_, _, _| false).await?;
    Ok(listing)
}

/// [`list`] without the videos `handled` picks by path, size and modification
/// time. They don't count towards the most that are listed, and their paths
/// come second.
pub(crate) async fn list_unhandled(
    pool: &SqlitePool,
    library_id: i64,
    folder: &str,
    settle: i64,
    handled: impl Fn(&Path, i64, i64) -> bool,
) -> Result<(ImportListing, Vec<String>), ImportsError> {
    let kind: String = sqlx::query_scalar("SELECT kind FROM library WHERE id = ?")
        .bind(library_id)
        .fetch_optional(pool)
        .await?
        .ok_or(ImportsError::NotFound)?;
    if kind == "folders" {
        return Err(ImportsError::Invalid(
            "A folder library doesn't import: add the folder to it instead.".into(),
        ));
    }
    let raw = Path::new(folder.trim());
    if !raw.is_absolute() {
        return Err(ImportsError::Invalid(
            "Use a full path, starting with /.".into(),
        ));
    }
    let dir = scan::canonical(raw).await.map_err(|_| {
        ImportsError::Invalid(
            "That folder doesn't exist or can't be reached from the server.".into(),
        )
    })?;
    let roots: Vec<(i64, String, bool, i64)> =
        sqlx::query_as("SELECT id, path, read_only, library_id FROM library_root")
            .fetch_all(pool)
            .await?;
    if let Some((_, root, _, _)) = roots.iter().find(|(_, root, _, _)| dir.starts_with(root)) {
        return Err(ImportsError::Invalid(format!(
            "That folder is inside {root}, which is already in a library. Use Organise to change files there."
        )));
    }
    let skip: Vec<PathBuf> = roots.iter().map(|r| PathBuf::from(&r.1)).collect();
    let devices: HashSet<u64> = roots
        .iter()
        .filter(|(_, _, read_only, library)| *library == library_id && !read_only)
        .filter_map(|(_, path, _, _)| device(Path::new(path)))
        .collect();

    // One video, or the videos in a folder; relative paths are below its folder.
    let (dir, found, subtitles, unfinished) = if dir.is_file() {
        if !scan::is_video(&dir) {
            return Err(ImportsError::Invalid(
                "That isn't a video. Choose a video, or a folder of them.".into(),
            ));
        }
        let meta = std::fs::metadata(&dir).map_err(|e| ImportsError::Invalid(e.to_string()))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64);
        let parent = dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| dir.clone());
        let subtitles = subtitles_beside(&parent);
        (parent, vec![(dir, meta.len() as i64, mtime)], subtitles, 0)
    } else {
        let walk_dir = dir.clone();
        let walked = tokio::task::spawn_blocking(move || walk(&walk_dir, &skip))
            .await
            .map_err(|e| ImportsError::Invalid(e.to_string()))?;
        (dir, walked.videos, walked.subtitles, walked.unfinished)
    };
    let (done, mut found): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|(path, size, mtime)| handled(path, *size, *mtime));
    let done = done
        .into_iter()
        .map(|(path, _, _)| path.to_string_lossy().into_owned())
        .collect();
    let truncated = found.len() > MAX_FILES;
    found.truncate(MAX_FILES);

    let wanted_kind = if kind == "movies" {
        "movie"
    } else {
        "series"
    };
    let items: Vec<LibraryItem> = sqlx::query_as::<_, (i64, String, String, Option<i64>)>(
        "SELECT id, kind, title, year FROM item WHERE library_id = ? AND kind = ?",
    )
    .bind(library_id)
    .bind(wanted_kind)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(id, kind, title, year)| LibraryItem {
        id,
        kind,
        title,
        year,
    })
    .collect();

    let now = chrono::Utc::now().timestamp();
    let mut indexes: HashMap<i64, SeriesIndex> = HashMap::new();
    let mut files = Vec::new();
    for (path, size, mtime) in found {
        let relative_path = scan::relative_path(&dir, &path).unwrap_or_default();
        let guess = guess(pool, &items, &mut indexes, &relative_path).await?;
        let name = relative_path.rsplit('/').next().unwrap_or(&relative_path);
        files.push(ImportCandidate {
            extra: extra_of(&relative_path),
            part: parse(name).part,
            waiting: not_finished(&path, mtime, now, settle),
            same_disk: device(&path).is_some_and(|d| devices.contains(&d)),
            path: path.to_string_lossy().into_owned(),
            hints: hints(&relative_path),
            relative_path,
            size,
            mtime,
            guess,
        });
    }
    let subtitles = pair_subtitles(&dir, &files, subtitles);
    let listing = ImportListing {
        path: dir.to_string_lossy().into_owned(),
        files,
        unfinished,
        truncated,
        groups: Vec::new(),
        subtitles,
        languages: scan::sidecar::languages()
            .into_iter()
            .map(|(code, name)| SubtitleLanguage {
                code: code.into(),
                name,
            })
            .collect(),
    };
    Ok((listing, done))
}

/// Each subtitle with the video it belongs to, as a scan pairs them; with a
/// single video, only those that belong to it.
fn pair_subtitles(
    dir: &Path,
    files: &[ImportCandidate],
    found: Vec<(PathBuf, i64)>,
) -> Vec<ImportSubtitle> {
    let videos: Vec<String> = files.iter().map(|f| f.relative_path.clone()).collect();
    let relative: Vec<String> = found
        .iter()
        .map(|(p, _)| scan::relative_path(dir, p).unwrap_or_default())
        .collect();
    let assigned = scan::sidecar::assign(&videos, &relative);
    let single = files.len() == 1 && !files[0].relative_path.contains('/');
    found
        .into_iter()
        .zip(relative)
        .filter_map(|((path, size), relative_path)| {
            let paired = assigned.iter().find(|a| a.relative_path == relative_path);
            let video = paired.and_then(|a| videos.iter().position(|v| *v == a.video));
            if single && video.is_none() {
                return None;
            }
            let (language, forced, hearing_impaired) = match paired {
                Some(a) => (a.language.clone(), a.is_forced, a.is_hearing_impaired),
                None => {
                    let name = relative_path.rsplit('/').next().unwrap_or(&relative_path);
                    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                    scan::sidecar::subtitle_tags(stem)
                }
            };
            Some(ImportSubtitle {
                path: path.to_string_lossy().into_owned(),
                relative_path,
                size,
                video,
                language,
                forced,
                hearing_impaired,
            })
        })
        .collect()
}

/// Folders of extras, as media servers name them.
const EXTRA_FOLDERS: &[(&str, Extra)] = &[
    ("behind the scenes", Extra::BehindTheScenes),
    ("deleted scenes", Extra::DeletedScene),
    ("extras", Extra::Other),
    ("featurettes", Extra::Featurette),
    ("interviews", Extra::Interview),
    ("sample", Extra::Sample),
    ("samples", Extra::Sample),
    ("shorts", Extra::Short),
    ("trailers", Extra::Trailer),
];

/// Whether a video is a sample, trailer or other extra: by its name, or a
/// folder it's in (`Featurettes/`, `Sample/`).
pub fn extra_of(relative_path: &str) -> Option<Extra> {
    let mut parts = relative_path.rsplit('/');
    let name = parts.next().unwrap_or(relative_path);
    parse(name).extra.or_else(|| {
        parts.find_map(|folder| {
            let folder = folder.to_lowercase();
            EXTRA_FOLDERS
                .iter()
                .find(|(n, _)| *n == folder)
                .map(|(_, e)| *e)
        })
    })
}

#[cfg(unix)]
fn device(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.dev())
}

/// The drive or share, which is what a hard link can't cross. (A volume
/// mounted in a folder is missed; linking then fails and falls back to a copy.)
#[cfg(windows)]
fn device(path: &Path) -> Option<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    let key = match prefix.kind() {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => d.to_ascii_uppercase().to_string(),
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
            "{}\\{}",
            server.to_string_lossy().to_lowercase(),
            share.to_string_lossy().to_lowercase()
        ),
        _ => return None,
    };
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    Some(h.finish())
}

#[cfg(not(any(unix, windows)))]
fn device(_: &Path) -> Option<u64> {
    None
}

/// What's under a folder to import.
struct Walked {
    /// Videos, extras among them, as (path, size, mtime), sorted.
    videos: Vec<(PathBuf, i64, i64)>,
    /// Subtitles as (path, size), sorted.
    subtitles: Vec<(PathBuf, i64)>,
    /// Files skipped as unfinished.
    unfinished: usize,
}

/// The subtitles next to a single video: in its folder, and its `Subs` folder.
fn subtitles_beside(folder: &Path) -> Vec<(PathBuf, i64)> {
    let mut found = Vec::new();
    let mut stack = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if meta.is_dir() {
                let subs = depth == 0 && (name == "subs" || name == "subtitles");
                if subs || depth == 1 {
                    stack.push((path, depth + 1));
                }
            } else if scan::sidecar::is_subtitle(&path) {
                found.push((path, meta.len() as i64));
            }
        }
    }
    found.sort();
    found
}

/// Videos and subtitles under `dir`, and how many were skipped as unfinished.
fn walk(dir: &Path, skip: &[PathBuf]) -> Walked {
    let mut found = Vec::new();
    let mut subtitles = Vec::new();
    let mut unfinished = 0;
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((folder, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                if name.starts_with('.') || is_work_folder(&name) || skip.contains(&path) {
                    continue;
                }
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if has_unfinished_marker(&name) {
                // `.part` and the like: a video in the making, or a stray.
                unfinished += usize::from(!name.starts_with('.'));
                continue;
            }
            if scan::sidecar::is_subtitle(&path) {
                if subtitles.len() < MAX_FILES * 4 {
                    subtitles.push((path, meta.len() as i64));
                }
                continue;
            }
            if !scan::is_video(&path) {
                continue;
            }
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            found.push((path, meta.len() as i64, mtime));
        }
    }
    found.sort();
    subtitles.sort();
    Walked {
        videos: found,
        subtitles,
        unfinished,
    }
}

/// The name to judge a file by: its own, or its folder's when its own has no
/// title (`Show S01/01.mkv`, `Movie (2020)/movie.mkv`).
pub(crate) fn parsed_with_folder(relative_path: &str) -> (Parsed, Option<Parsed>) {
    let mut parts = relative_path.rsplit('/');
    let name = parts.next().unwrap_or(relative_path);
    let folder = parts.next().map(parse);
    (parse(name), folder)
}

async fn guess(
    pool: &SqlitePool,
    items: &[LibraryItem],
    indexes: &mut HashMap<i64, SeriesIndex>,
    relative_path: &str,
) -> Result<Option<ImportGuess>, sqlx::Error> {
    let (file, folder) = parsed_with_folder(relative_path);
    let titles = [
        file.title.as_deref(),
        folder.as_ref().and_then(|f| f.title.as_deref()),
    ];
    let year = file.year.or(folder.as_ref().and_then(|f| f.year));
    let mut best: Option<(&LibraryItem, f64)> = None;
    for title in titles.into_iter().flatten() {
        for item in items {
            let mut score = similarity(title, &item.title);
            if let (Some(a), Some(b)) = (year, item.year) {
                score += if a == b {
                    0.05
                } else {
                    -0.15
                };
            }
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((item, score));
            }
        }
    }
    let Some((item, score)) = best.filter(|(_, s)| *s >= 0.8) else {
        return Ok(None);
    };
    with_episodes(pool, item, score.min(1.0), indexes, relative_path)
        .await
        .map(Some)
}

/// A guess at `item`, with the episodes the name says for a series.
async fn with_episodes(
    pool: &SqlitePool,
    item: &LibraryItem,
    confidence: f64,
    indexes: &mut HashMap<i64, SeriesIndex>,
    relative_path: &str,
) -> Result<ImportGuess, sqlx::Error> {
    let (file, folder) = parsed_with_folder(relative_path);
    let mut guess = ImportGuess {
        item_id: item.id,
        kind: item.kind.clone(),
        title: item.title.clone(),
        year: item.year,
        episodes: Vec::new(),
        confidence,
        has_file: false,
    };
    if item.kind == "series" {
        if let std::collections::hash_map::Entry::Vacant(e) = indexes.entry(item.id) {
            e.insert(crate::matcher::load_index(pool, item.id).await?);
        }
        let folder_season = folder.as_ref().and_then(|f| f.season);
        if let Some(found) = episodes::resolve(&indexes[&item.id], &file, folder_season, None) {
            for id in found.items {
                guess.episodes.push(episode(pool, id).await?);
            }
            guess.confidence = guess.confidence.min(found.confidence);
        }
    }
    let items: Vec<i64> = if item.kind == "movie" {
        vec![item.id]
    } else {
        guess.episodes.iter().map(|e| e.id).collect()
    };
    if !items.is_empty() {
        guess.has_file = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM file_link l JOIN media_file f ON f.id = l.file_id
                            WHERE l.item_id IN (SELECT value FROM json_each(?)) AND f.status = 'present')",
        )
        .bind(serde_json::to_string(&items).expect("ids serialise"))
        .fetch_one(pool)
        .await?;
    }
    Ok(guess)
}

/// A file taken to be `item`, a series or movie: for a series, the episodes
/// its name says, if it says. Used once a person or the provider has said what
/// the title is.
pub async fn guess_as(
    pool: &SqlitePool,
    item: i64,
    relative_path: &str,
) -> Result<ImportGuess, ImportsError> {
    let (id, kind, title, year): (i64, String, String, Option<i64>) = sqlx::query_as(
        "SELECT id, kind, title, year FROM item WHERE id = ? AND kind IN ('series', 'movie')",
    )
    .bind(item)
    .fetch_optional(pool)
    .await?
    .ok_or(ImportsError::NotFound)?;
    let item = LibraryItem {
        id,
        kind,
        title,
        year,
    };
    Ok(with_episodes(pool, &item, 1.0, &mut HashMap::new(), relative_path).await?)
}

/// What a file's path says about its title, for searching the metadata
/// provider: the file's name, or its folder's when the file's says less
/// (`Movie (2020)/movie.mkv`), with IDs from both.
pub fn hints(relative_path: &str) -> crate::layout::Hints {
    let (file, folder) = parsed_with_folder(relative_path);
    let folder = folder.unwrap_or_default();
    let file_says_more = file.title.is_some()
        && (file.year.is_some() || !file.episodes.is_empty() || folder.title.is_none());
    let title = if file_says_more {
        file.title.clone()
    } else {
        folder.title.clone().or(file.title.clone())
    };
    let mut ids = file.ids.clone();
    ids.extend(
        folder
            .ids
            .iter()
            .filter(|id| !file.ids.contains(id))
            .cloned(),
    );
    crate::layout::Hints {
        title: title.unwrap_or_default(),
        year: file.year.or(folder.year),
        genre: None,
        season: file.season.or(folder.season),
        ids,
    }
}

/// An episode with its label in the series' default ordering.
pub async fn episode(pool: &SqlitePool, id: i64) -> Result<GuessedEpisode, sqlx::Error> {
    let (title, season, number): (String, Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT e.title, os.number, oe.episode_number FROM item e
         LEFT JOIN ordering_entry oe ON oe.item_id = e.id
             AND oe.ordering_id = (SELECT id FROM ordering WHERE series_id = e.parent_id AND is_default)
         LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
         WHERE e.id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let label = match (season, number) {
        (Some(s), Some(n)) => format!("S{s:02}E{n:02}"),
        (None, Some(n)) => format!("E{n:02}"),
        _ => String::new(),
    };
    Ok(GuessedEpisode { id, label, title })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_and_settling() {
        assert!(has_unfinished_marker("Show.S01E01.mkv.part"));
        assert!(has_unfinished_marker("Show.S01E01.mkv.!qB"));
        assert!(has_unfinished_marker("movie.mp4.crdownload"));
        assert!(has_unfinished_marker(".Show.S01E01.mkv.Xa81b2"), "rsync");
        assert!(!has_unfinished_marker("Show.S01E01.mkv"));
        assert!(is_work_folder("_UNPACK_Show.S01E01"));

        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("a.mkv");
        std::fs::write(&video, "x").unwrap();
        assert!(not_finished(&video, 1000, 1000 + SETTLE_SECONDS, SETTLE_SECONDS).is_none());
        let waiting = not_finished(&video, 1000, 1030, SETTLE_SECONDS).unwrap();
        assert!(waiting.contains("30 s ago"), "{waiting}");
        std::fs::write(dir.path().join("a.mkv.aria2"), "").unwrap();
        assert!(not_finished(&video, 0, 1_000_000, SETTLE_SECONDS).is_some());
    }

    #[test]
    fn walks_videos_and_skips_what_is_unfinished() {
        let dir = tempfile::tempdir().unwrap();
        for f in [
            "Show.S01E01.mkv",
            "Show.S01E02.mkv.part",
            "_UNPACK_Show.S01E03/Show.S01E03.mkv",
            "Show S01/Show.S01E04.mkv",
            "Show S01/Show.S01E04.en.srt",
        ] {
            let p = dir.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let walked = walk(dir.path(), &[]);
        let names: Vec<String> = walked
            .videos
            .iter()
            .map(|(p, _, _)| scan::relative_path(dir.path(), p).unwrap())
            .collect();
        assert_eq!(names, ["Show S01/Show.S01E04.mkv", "Show.S01E01.mkv"]);
        let subtitles: Vec<String> = walked
            .subtitles
            .iter()
            .map(|(p, _)| scan::relative_path(dir.path(), p).unwrap())
            .collect();
        assert_eq!(subtitles, ["Show S01/Show.S01E04.en.srt"]);
        assert_eq!(walked.unfinished, 1);
    }

    #[test]
    fn extras_by_name_or_folder() {
        assert_eq!(
            extra_of("Film (2020)/Film-trailer.mkv"),
            Some(Extra::Trailer)
        );
        assert_eq!(
            extra_of("Film (2020)/Featurettes/Making of.mkv"),
            Some(Extra::Featurette)
        );
        assert_eq!(extra_of("Show/Sample/show.s01e01.mkv"), Some(Extra::Sample));
        assert_eq!(extra_of("Show/Specials/Show.S00E01.mkv"), None);
        assert_eq!(extra_of("Show/Show.S01E01.mkv"), None);
    }
}
