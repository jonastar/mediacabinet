//! What a folder to import holds, title by title: the listed files grouped by
//! the series or movie they belong to, with where each group goes and what
//! needs a look. The import sheet is drawn from it (`docs/library-management.md`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::imports::{self, ImportListing, ImportsError};
use crate::layout::LibraryKind;
use crate::matcher::{self, Identified};
use crate::metadata::{MetadataError, PageKind, Provider, page_url};
use crate::organize;

/// A series or movie at the metadata provider a file might be.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TitleCandidate {
    pub provider_id: String,
    /// With the year, if the provider has one.
    pub title: String,
    /// 0–1.
    pub confidence: f64,
    pub reason: String,
    pub overview: Option<String>,
    /// Its page at the provider.
    pub url: Option<String>,
}

impl TitleCandidate {
    pub fn new(provider: &Provider, kind: LibraryKind, found: Identified) -> TitleCandidate {
        let page = if kind == LibraryKind::Movies {
            PageKind::Movie
        } else {
            PageKind::Series
        };
        TitleCandidate {
            url: page_url(provider.name(), &found.id, page),
            provider_id: found.id,
            title: found.title,
            confidence: found.confidence,
            reason: found.reason,
            overview: found.overview,
        }
    }
}

/// An episode a file is: one in the library (with its item), or one the
/// metadata provider lists for a series that isn't added yet.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlannedEpisode {
    pub id: Option<i64>,
    /// `S01E02`.
    pub label: String,
    pub title: String,
}

/// Why a file can't simply be imported.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportIssue {
    /// `waiting` (doesn't look finished), `unknown` (no title), `unsure` (the
    /// title isn't certain), `no_episode`, `duplicate` (another file is the
    /// same episode), `has_file` (the episode or movie has a file already).
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportRow {
    /// The file: its index in the listing's `files`.
    pub file: usize,
    /// For a series: the episodes it is; empty when the name doesn't say.
    pub episodes: Vec<PlannedEpisode>,
    /// None when it's ready to import.
    pub issue: Option<ImportIssue>,
}

/// The files of one series or movie, or those whose title isn't known.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ImportGroup {
    /// `library` (in the library), `new` (the metadata provider is sure of it;
    /// added when the import runs), `unsure` (the provider has candidates but
    /// isn't sure), `unknown` (nothing found).
    pub status: String,
    /// `series` or `movie`.
    pub kind: String,
    /// In the library: the series or movie.
    pub item_id: Option<i64>,
    /// New: its ID at the metadata provider.
    pub provider_id: Option<String>,
    /// The title, or for an unknown group what the file names say.
    pub title: String,
    pub year: Option<i64>,
    /// Absolute path of the folder its files go to; none while the title isn't known.
    pub folder: Option<String>,
    pub folder_exists: bool,
    /// For an unsure or unknown group: the provider's closest results, best first.
    pub candidates: Vec<TitleCandidate>,
    /// Why the title isn't known, for an unsure or unknown group.
    pub note: Option<String>,
    /// A series' episodes, to choose from: the library's (with their items) or
    /// the provider's for a new series. Empty for a movie.
    pub episodes: Vec<PlannedEpisode>,
    pub rows: Vec<ImportRow>,
}

/// One title, as worked out from the library or the provider.
enum Title {
    Library {
        item: i64,
    },
    New {
        id: String,
        title: String,
        year: Option<i64>,
        genre: Option<String>,
        /// Its (provider, ID) pairs, the provider's own first.
        ids: Vec<(String, String)>,
        /// (season, number) → title, for a series.
        episodes: HashMap<(i64, i64), String>,
    },
    Unsure {
        candidates: Vec<TitleCandidate>,
        note: String,
    },
    Unknown {
        note: String,
    },
}

/// Groups the files of `listing` by series or movie: one search at the
/// metadata provider per title the names say, none for files the library
/// already matched. Nothing is added to the library.
pub async fn plan(
    pool: &SqlitePool,
    provider: &Provider,
    accept: f64,
    library: i64,
    listing: &ImportListing,
) -> Result<Vec<ImportGroup>, ImportsError> {
    let kind: String = sqlx::query_scalar("SELECT kind FROM library WHERE id = ?")
        .bind(library)
        .fetch_optional(pool)
        .await?
        .ok_or(ImportsError::NotFound)?;
    let kind = LibraryKind::parse(&kind).unwrap_or(LibraryKind::Tv);

    // Files by what their names say, in the order they're listed. An extra
    // whose name says no title of its own goes with the videos of its folder
    // (`Film (2020)/Featurettes/Making of.mkv`).
    let key = |f: &imports::ImportCandidate| match &f.guess {
        Some(g) => format!("item:{}", g.item_id),
        None => {
            let h = imports::hints(&f.relative_path);
            format!("name:{}:{}", normalize(&h.title), h.year.unwrap_or(0))
        }
    };
    let mut buckets: Vec<(String, Vec<usize>)> = Vec::new();
    let mut extras = Vec::new();
    for (i, f) in listing.files.iter().enumerate() {
        if f.extra.is_some() {
            extras.push(i);
            continue;
        }
        let key = key(f);
        match buckets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, files)) => files.push(i),
            None => buckets.push((key, vec![i])),
        }
    }
    let folder = |i: usize| {
        let p = &listing.files[i].relative_path;
        p.rsplit_once('/').map_or("", |(d, _)| d)
    };
    for i in extras {
        let own = key(&listing.files[i]);
        let at = buckets.iter().position(|(k, _)| *k == own).or_else(|| {
            // The bucket of the nearest video in this folder or one above it.
            let mine = folder(i);
            buckets
                .iter()
                .enumerate()
                .flat_map(|(b, (_, files))| files.iter().map(move |&f| (b, f)))
                .filter(|&(_, f)| {
                    let theirs = folder(f);
                    theirs.is_empty() || mine == theirs || mine.starts_with(&format!("{theirs}/"))
                })
                .max_by_key(|&(_, f)| folder(f).len())
                .map(|(b, _)| b)
        });
        match at {
            Some(b) => buckets[b].1.push(i),
            None => buckets.push((own, vec![i])),
        }
    }
    for (_, files) in &mut buckets {
        files.sort();
    }

    let mut groups: Vec<ImportGroup> = Vec::new();
    for (_, files) in buckets {
        let refs: Vec<FileRef> = files
            .iter()
            .map(|&i| {
                let f = &listing.files[i];
                FileRef {
                    index: i,
                    relative_path: &f.relative_path,
                    guess: f.guess.as_ref(),
                    waiting: f.waiting.as_deref(),
                    extra: f.extra.is_some(),
                }
            })
            .collect();
        // The title of a video, not an extra's, when there is one.
        let first = refs.iter().find(|f| !f.extra).unwrap_or(&refs[0]);
        let title = match first.guess {
            Some(g) => Title::Library { item: g.item_id },
            None => identify(pool, provider, accept, library, kind, first.relative_path).await?,
        };
        let mut group = build(pool, library, kind, title, &refs).await?;
        // Names that differ but are the same title (`Show.S01E01`, `Show (2019)/01.mkv`).
        let same = groups.iter_mut().find(|g| {
            (group.item_id.is_some() && g.item_id == group.item_id)
                || (group.provider_id.is_some() && g.provider_id == group.provider_id)
        });
        match same {
            Some(g) => {
                g.rows.append(&mut group.rows);
                g.rows.sort_by_key(|r| r.file);
            }
            None => groups.push(group),
        }
    }

    let all: Vec<FileRef> = listing
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| FileRef {
            index: i,
            relative_path: &f.relative_path,
            guess: f.guess.as_ref(),
            waiting: f.waiting.as_deref(),
            extra: f.extra.is_some(),
        })
        .collect();
    for group in &mut groups {
        mark_issues(group, &all);
    }
    // Known titles first, then those that need one.
    groups.sort_by_key(|g| matches!(g.status.as_str(), "unsure" | "unknown"));
    Ok(groups)
}

/// A title chosen for some files, by a person.
#[derive(Debug, Clone)]
pub enum Choice {
    /// A series or movie in the library.
    Item(i64),
    /// One at the metadata provider: the library's, if it's there already.
    Provider(String),
}

/// `relative_paths` (below the folder looked at) as `choice`: their episodes
/// read from the names, where the group goes, what needs a look. Rows' `file`
/// is the index in `relative_paths`. Nothing is added to the library.
pub async fn plan_as(
    pool: &SqlitePool,
    provider: &Provider,
    library: i64,
    choice: Choice,
    relative_paths: &[String],
) -> Result<ImportGroup, ImportsError> {
    let kind: String = sqlx::query_scalar("SELECT kind FROM library WHERE id = ?")
        .bind(library)
        .fetch_optional(pool)
        .await?
        .ok_or(ImportsError::NotFound)?;
    let kind = LibraryKind::parse(&kind).unwrap_or(LibraryKind::Tv);
    let item_kind = if kind == LibraryKind::Movies {
        "movie"
    } else {
        "series"
    };
    let title = match choice {
        Choice::Item(item) => {
            let found: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM item WHERE id = ? AND library_id = ? AND kind = ?",
            )
            .bind(item)
            .bind(library)
            .bind(item_kind)
            .fetch_optional(pool)
            .await?;
            if found.is_none() {
                return Err(ImportsError::NotFound);
            }
            Title::Library { item }
        }
        Choice::Provider(id) => match in_library(pool, provider, library, item_kind, &id).await? {
            Some(item) => Title::Library { item },
            None => provider_title(provider, kind, &id).await.map_err(|e| {
                ImportsError::Invalid(format!(
                    "The metadata provider couldn't be asked for it: {e}"
                ))
            })?,
        },
    };
    let refs: Vec<FileRef> = relative_paths
        .iter()
        .enumerate()
        .map(|(i, p)| FileRef {
            index: i,
            relative_path: p,
            guess: None,
            waiting: None,
            extra: imports::extra_of(p).is_some(),
        })
        .collect();
    let mut group = build(pool, library, kind, title, &refs).await?;
    mark_issues(&mut group, &refs);
    Ok(group)
}

/// A file being grouped: its index in the list, its path below the folder
/// looked at, the library's guess, why it doesn't look finished, and whether
/// it's an extra.
struct FileRef<'a> {
    index: usize,
    relative_path: &'a str,
    guess: Option<&'a imports::ImportGuess>,
    waiting: Option<&'a str>,
    extra: bool,
}

/// The group of `files` as `title`, before what needs a look is marked.
async fn build(
    pool: &SqlitePool,
    library: i64,
    kind: LibraryKind,
    title: Title,
    files: &[FileRef<'_>],
) -> Result<ImportGroup, ImportsError> {
    let item_kind = if kind == LibraryKind::Movies {
        "movie"
    } else {
        "series"
    };
    Ok(match title {
        Title::Library { item } => {
            let (title, year): (String, Option<i64>) =
                sqlx::query_as("SELECT title, year FROM item WHERE id = ?")
                    .bind(item)
                    .fetch_one(pool)
                    .await?;
            let folder = organize::item_destination(pool, item).await.ok();
            let mut rows = Vec::new();
            for f in files {
                let guess = match f.guess {
                    Some(g) if g.item_id == item => g.clone(),
                    _ => imports::guess_as(pool, item, f.relative_path).await?,
                };
                rows.push(ImportRow {
                    file: f.index,
                    episodes: guess
                        .episodes
                        .iter()
                        .map(|e| PlannedEpisode {
                            id: Some(e.id),
                            label: e.label.clone(),
                            title: e.title.clone(),
                        })
                        .collect(),
                    issue: guess.has_file.then(|| ImportIssue {
                        code: "has_file".into(),
                        message: if guess.kind == "movie" {
                            "The movie has a file already: replace it, or keep both".into()
                        } else {
                            "The episode has a file already: replace it, or keep both".into()
                        },
                    }),
                });
            }
            ImportGroup {
                status: "library".into(),
                kind: item_kind.into(),
                item_id: Some(item),
                provider_id: None,
                title,
                year,
                folder_exists: folder.as_deref().is_some_and(|p| Path::new(p).is_dir()),
                folder,
                candidates: Vec::new(),
                note: None,
                episodes: if item_kind == "series" {
                    library_episodes(pool, item).await?
                } else {
                    Vec::new()
                },
                rows,
            }
        }
        Title::New {
            id,
            title,
            year,
            genre,
            ids,
            episodes,
        } => {
            let folder = organize::new_title_destination(
                pool,
                library,
                kind,
                &title,
                year,
                genre.as_deref(),
                &ids,
            )
            .await
            .ok();
            let rows = files
                .iter()
                .map(|f| ImportRow {
                    file: f.index,
                    episodes: if item_kind == "series" {
                        provider_episodes(f.relative_path, &episodes)
                    } else {
                        Vec::new()
                    },
                    issue: None,
                })
                .collect();
            ImportGroup {
                status: "new".into(),
                kind: item_kind.into(),
                item_id: None,
                provider_id: Some(id),
                title,
                year,
                folder_exists: folder.as_deref().is_some_and(|p| Path::new(p).is_dir()),
                folder,
                candidates: Vec::new(),
                note: None,
                episodes: all_provider_episodes(&episodes),
                rows,
            }
        }
        Title::Unsure { candidates, note } => {
            unknown_group(files, item_kind, "unsure", candidates, note)
        }
        Title::Unknown { note } => unknown_group(files, item_kind, "unknown", Vec::new(), note),
    })
}

fn unknown_group(
    files: &[FileRef<'_>],
    item_kind: &str,
    status: &str,
    candidates: Vec<TitleCandidate>,
    note: String,
) -> ImportGroup {
    let hints = imports::hints(files.first().map_or("", |f| f.relative_path));
    ImportGroup {
        status: status.into(),
        kind: item_kind.into(),
        item_id: None,
        provider_id: None,
        title: hints.title,
        year: hints.year,
        folder: None,
        folder_exists: false,
        candidates,
        note: Some(note),
        episodes: Vec::new(),
        rows: files
            .iter()
            .map(|f| ImportRow {
                file: f.index,
                episodes: Vec::new(),
                issue: None,
            })
            .collect(),
    }
}

/// A series or movie of the library by its primary ID at the provider.
async fn in_library(
    pool: &SqlitePool,
    provider: &Provider,
    library: i64,
    item_kind: &str,
    id: &str,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT i.id FROM external_id x JOIN item i ON i.id = x.item_id
         WHERE x.provider = ? AND x.value = ? AND x.is_primary AND i.library_id = ? AND i.kind = ?",
    )
    .bind(provider.name())
    .bind(id)
    .bind(library)
    .bind(item_kind)
    .fetch_optional(pool)
    .await
}

fn all_ids(provider: &str, id: &str, others: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut ids = vec![(provider.to_string(), id.to_string())];
    ids.extend(others);
    ids
}

/// A provider's series (with its episodes) or movie, not added.
async fn provider_title(
    provider: &Provider,
    kind: LibraryKind,
    id: &str,
) -> Result<Title, MetadataError> {
    if kind == LibraryKind::Movies {
        let m = provider.movie(id).await?;
        return Ok(Title::New {
            ids: all_ids(&m.provider, &m.id, m.external_ids),
            id: m.id,
            title: m.title,
            year: m.year,
            genre: m.genres.first().cloned(),
            episodes: HashMap::new(),
        });
    }
    let s = provider.series(id).await?;
    Ok(Title::New {
        ids: all_ids(&s.provider, &s.id, s.external_ids),
        id: s.id,
        title: s.title,
        year: s.year,
        genre: s.genres.first().cloned(),
        episodes: s
            .episodes
            .into_iter()
            .map(|e| ((e.season, e.number), e.title))
            .collect(),
    })
}

/// What the files' names say a title is, at the metadata provider; a title
/// it's sure of that's in the library already is that one.
async fn identify(
    pool: &SqlitePool,
    provider: &Provider,
    accept: f64,
    library: i64,
    kind: LibraryKind,
    relative_path: &str,
) -> Result<Title, ImportsError> {
    let hints = imports::hints(relative_path);
    if hints.title.is_empty() && hints.ids.is_empty() {
        return Ok(Title::Unknown {
            note: "The name doesn't say what it is.".into(),
        });
    }
    let found = match matcher::identify_title(provider, kind, &hints).await {
        Ok(found) => found,
        Err(MetadataError::NotConfigured) => {
            return Ok(Title::Unknown {
                note: "Not in the library, and no metadata provider is set up to look it up."
                    .into(),
            });
        }
        Err(e) => {
            return Ok(Title::Unknown {
                note: format!(
                    "Not in the library, and the metadata provider couldn't be asked: {e}"
                ),
            });
        }
    };
    let Some(best) = found.first().cloned() else {
        return Ok(Title::Unknown {
            note: format!("The metadata provider found nothing for “{}”.", hints.title),
        });
    };
    if best.confidence < accept {
        return Ok(Title::Unsure {
            note: format!(
                "The metadata provider isn't sure what it is: {}.",
                best.reason
            ),
            candidates: found
                .into_iter()
                .take(5)
                .map(|c| TitleCandidate::new(provider, kind, c))
                .collect(),
        });
    }
    let item_kind = if kind == LibraryKind::Movies {
        "movie"
    } else {
        "series"
    };
    if let Some(item) = in_library(pool, provider, library, item_kind, &best.id).await? {
        return Ok(Title::Library { item });
    }
    Ok(match provider_title(provider, kind, &best.id).await {
        Ok(title) => title,
        Err(e) => Title::Unsure {
            note: format!(
                "Probably {}, but the metadata provider couldn't be asked for it: {e}",
                best.title
            ),
            candidates: vec![TitleCandidate::new(provider, kind, best)],
        },
    })
}

/// The episodes a file's name says, as the provider lists them for a series
/// that isn't added yet: by season and number, the season from the file's
/// name or its folder's.
fn provider_episodes(
    relative_path: &str,
    episodes: &HashMap<(i64, i64), String>,
) -> Vec<PlannedEpisode> {
    let (file, folder) = imports::parsed_with_folder(relative_path);
    let Some(season) = file.season.or(folder.and_then(|f| f.season)) else {
        return Vec::new();
    };
    file.episodes
        .iter()
        .filter_map(|&n| {
            episodes.get(&(season, n)).map(|title| PlannedEpisode {
                id: None,
                label: label(Some(season), n),
                title: title.clone(),
            })
        })
        .collect()
}

/// A series' episodes in its default ordering, specials last.
async fn library_episodes(
    pool: &SqlitePool,
    series: i64,
) -> Result<Vec<PlannedEpisode>, sqlx::Error> {
    let rows: Vec<(i64, String, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT e.id, e.title, os.number, oe.episode_number FROM item e
         JOIN ordering_entry oe ON oe.item_id = e.id
             AND oe.ordering_id = (SELECT id FROM ordering WHERE series_id = ?1 AND is_default)
         LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
         WHERE e.parent_id = ?1 AND oe.episode_number IS NOT NULL
         ORDER BY os.number = 0, os.number, oe.episode_number",
    )
    .bind(series)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, title, season, number)| PlannedEpisode {
            id: Some(id),
            label: label(season, number.unwrap_or(0)),
            title,
        })
        .collect())
}

/// The provider's episodes of a series that isn't added yet, in order, specials last.
fn all_provider_episodes(episodes: &HashMap<(i64, i64), String>) -> Vec<PlannedEpisode> {
    let mut keys: Vec<&(i64, i64)> = episodes.keys().collect();
    keys.sort_by_key(|&&(season, number)| (season == 0, season, number));
    keys.into_iter()
        .map(|&(season, number)| PlannedEpisode {
            id: None,
            label: label(Some(season), number),
            title: episodes[&(season, number)].clone(),
        })
        .collect()
}

/// `S01E02`, or `E12` without a season, as `imports::episode` writes it.
fn label(season: Option<i64>, number: i64) -> String {
    match season {
        Some(s) => format!("S{s:02}E{number:02}"),
        None => format!("E{number:02}"),
    }
}

/// What needs a look, row by row: the title, a file still downloading, no
/// episode, two files for one episode. Earlier issues (a file there already)
/// are kept unless one of these matters more. Extras (left out) aren't counted
/// as a second file for an episode.
fn mark_issues(group: &mut ImportGroup, files: &[FileRef<'_>]) {
    let file = |i: usize| files.iter().find(|f| f.index == i);
    let is_extra = |i: usize| file(i).is_some_and(|f| f.extra);
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut duplicated: HashSet<String> = HashSet::new();
    for row in group.rows.iter().filter(|r| !is_extra(r.file)) {
        for e in &row.episodes {
            *seen.entry(e.label.clone()).or_default() += 1;
            if seen[&e.label] > 1 {
                duplicated.insert(e.label.clone());
            }
        }
    }
    let name = |i: usize| {
        let p = file(i).map_or("", |f| f.relative_path);
        p.rsplit('/').next().unwrap_or(p).to_string()
    };
    let rows: Vec<(usize, Vec<String>)> = group
        .rows
        .iter()
        .filter(|r| !is_extra(r.file))
        .map(|r| (r.file, r.episodes.iter().map(|e| e.label.clone()).collect()))
        .collect();
    for row in &mut group.rows {
        let waiting = file(row.file).and_then(|f| f.waiting);
        let issue = |code: &str, message: String| {
            Some(ImportIssue {
                code: code.into(),
                message,
            })
        };
        let labels: Vec<&String> = row.episodes.iter().map(|e| &e.label).collect();
        row.issue = if let Some(waiting) = waiting {
            issue("waiting", format!("Doesn't look finished: {waiting}"))
        } else if group.status == "unknown" {
            issue("unknown", "Not recognised: choose what it is".into())
        } else if group.status == "unsure" {
            issue("unsure", "Not sure what this is: choose it".into())
        } else if group.kind == "series" && row.episodes.is_empty() {
            issue("no_episode", "The name doesn't say which episode".into())
        } else if let Some(label) = labels
            .iter()
            .find(|l| !is_extra(row.file) && duplicated.contains(**l))
        {
            let other = rows
                .iter()
                .find(|(f, ls)| *f != row.file && ls.contains(label))
                .map(|(f, _)| name(*f))
                .unwrap_or_default();
            issue("duplicate", format!("Same episode as {other}"))
        } else {
            row.issue.take()
        };
    }
}

/// A title for grouping: letters and digits, lower case.
fn normalize(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes_from_the_provider_list() {
        let episodes = HashMap::from([((1, 1), "Liftoff".to_string()), ((1, 2), "Drift".into())]);
        let found = provider_episodes("Show S01/Show.S01E02.mkv", &episodes);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].label.as_str(), found[0].title.as_str()),
            ("S01E02", "Drift")
        );
        assert!(provider_episodes("Show.S01E09.mkv", &episodes).is_empty());
        assert_eq!(normalize("Paper Moons!"), "papermoons");
    }
}
