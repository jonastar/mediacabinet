//! A library's inbox: a folder Media Cabinet owns, whose finished videos are
//! imported on their own. What it can't place it leaves where it is, marked as
//! needing attention. Design: `docs/library-management.md`.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::imports::{self, GuessedEpisode, ImportCandidate, ImportGuess, ImportsError};
use crate::layout::{Hints, LibraryKind};
use crate::matcher::review::Candidate;
use crate::matcher::{self, Identified};
use crate::metadata::{MetadataError, PageKind, page_url};
use crate::organize::{self, ImportOptions, ImportResult, Naming, OrganizeError, TransferMode};
use crate::scan::{self, ProbeError};
use crate::tasks::{Ended, Finished, Handle, Kind, Scope, Tasks, Trigger};

/// A file shorter than this share of the expected runtime may be incomplete.
const SHORT: f64 = 0.5;
/// How many of the last imports the inbox lists.
const RECENT: i64 = 10;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InboxFile {
    pub path: String,
    /// Relative to the inbox.
    pub relative_path: String,
    pub reason: String,
    pub seen_at: i64,
}

/// A file the inbox imported, and what it did.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InboxImport {
    /// Relative to the inbox.
    pub relative_path: String,
    /// Absolute path in the library.
    pub destination: Option<String>,
    /// `hardlink`, `copy` or `move`.
    pub transfer: Option<TransferMode>,
    pub seen_at: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Inbox {
    pub path: Option<String>,
    /// Whether the folder can be reached now.
    pub online: bool,
    /// Videos it couldn't import alone, waiting in the review queue.
    pub attention: Vec<InboxFile>,
    /// The last files it imported, newest first.
    pub recent: Vec<InboxImport>,
}

#[derive(Debug, thiserror::Error)]
pub enum InboxError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Organize(#[from] OrganizeError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

impl From<ImportsError> for InboxError {
    fn from(e: ImportsError) -> Self {
        match e {
            ImportsError::NotFound => InboxError::NotFound,
            ImportsError::Invalid(m) => InboxError::Invalid(m),
            ImportsError::Db(e) => InboxError::Db(e),
        }
    }
}

pub async fn inbox_path(pool: &SqlitePool, library: i64) -> Result<Option<String>, sqlx::Error> {
    Ok(
        sqlx::query_scalar::<_, Option<String>>("SELECT inbox_path FROM library WHERE id = ?")
            .bind(library)
            .fetch_optional(pool)
            .await?
            .flatten(),
    )
}

/// How a library's inbox works: its kind, how it hands files over, and
/// whether it may add titles that aren't in the library yet.
struct Settings {
    kind: LibraryKind,
    transfer: TransferMode,
    adds: bool,
}

async fn settings(pool: &SqlitePool, library: i64) -> Result<Settings, sqlx::Error> {
    let (kind, transfer, adds): (String, String, bool) =
        sqlx::query_as("SELECT kind, inbox_transfer, inbox_adds FROM library WHERE id = ?")
            .bind(library)
            .fetch_one(pool)
            .await?;
    Ok(Settings {
        kind: LibraryKind::parse(&kind).unwrap_or(LibraryKind::Tv),
        transfer: transfer_mode(&transfer),
        adds,
    })
}

fn transfer_mode(stored: &str) -> TransferMode {
    match stored {
        "copy" => TransferMode::Copy,
        "move" => TransferMode::Move,
        _ => TransferMode::Hardlink,
    }
}

fn stored_mode(mode: TransferMode) -> &'static str {
    match mode {
        TransferMode::Hardlink => "hardlink",
        TransferMode::Copy => "copy",
        TransferMode::Move => "move",
    }
}

/// The inbox of a library: what in it waits for a person, and what it imported last.
pub async fn state(pool: &SqlitePool, library: i64) -> Result<Inbox, sqlx::Error> {
    let path = inbox_path(pool, library).await?;
    let base = path.clone().unwrap_or_default();
    let relative = |p: &str| {
        scan::relative_path(Path::new(&base), Path::new(p)).unwrap_or_else(|| p.to_string())
    };
    let rows: Vec<(String, Option<String>, i64)> = sqlx::query_as(
        "SELECT path, reason, seen_at FROM inbox_file
         WHERE library_id = ? AND state = 'attention' ORDER BY path",
    )
    .bind(library)
    .fetch_all(pool)
    .await?;
    let attention = rows
        .into_iter()
        .filter(|(p, _, _)| Path::new(p).exists())
        .map(|(p, reason, seen_at)| InboxFile {
            relative_path: relative(&p),
            path: p,
            reason: reason.unwrap_or_default(),
            seen_at,
        })
        .collect();
    let rows: Vec<(String, Option<String>, Option<String>, i64)> = sqlx::query_as(
        "SELECT path, destination, transfer, seen_at FROM inbox_file
         WHERE library_id = ? AND state = 'imported' ORDER BY seen_at DESC, id DESC LIMIT ?",
    )
    .bind(library)
    .bind(RECENT)
    .fetch_all(pool)
    .await?;
    let recent = rows
        .into_iter()
        .map(|(p, destination, transfer, seen_at)| InboxImport {
            relative_path: relative(&p),
            destination,
            transfer: transfer.as_deref().map(transfer_mode),
            seen_at,
        })
        .collect();
    Ok(Inbox {
        online: path.as_deref().is_some_and(|p| Path::new(p).is_dir()),
        path,
        attention,
        recent,
    })
}

/// A recorded file: its identity when last looked at, and what came of it.
struct Seen {
    path: String,
    device: Option<i64>,
    inode: Option<i64>,
    size: i64,
    mtime: i64,
    /// `imported`, `attention` or `ignored`.
    state: String,
    file_id: Option<i64>,
    transfer: Option<String>,
    destination: Option<String>,
}

/// What the inbox remembers, by path, and the same files by identity: a file
/// renamed or moved within the inbox is still the file dealt with.
struct Remembered {
    by_path: HashMap<String, usize>,
    by_identity: HashMap<(i64, i64), usize>,
    rows: Vec<Seen>,
}

impl Remembered {
    /// The record of `f`: at its path, or the same file under another path.
    fn of(&self, f: &ImportCandidate) -> Option<&Seen> {
        let path = Path::new(&f.path);
        if let Some(s) = self.at(path, f.size, f.mtime) {
            return Some(s);
        }
        let identity = identity(path);
        let (Some(device), Some(inode)) = identity else {
            return None;
        };
        self.by_identity
            .get(&(device, inode))
            .map(|&i| &self.rows[i])
            .filter(|s| s.same_file(f.size, f.mtime, identity))
    }

    /// The record of the file at `path`, if it's still the same file.
    fn at(&self, path: &Path, size: i64, mtime: i64) -> Option<&Seen> {
        let i = *self.by_path.get(path.to_str()?)?;
        Some(&self.rows[i]).filter(|s| s.same_file(size, mtime, identity(path)))
    }
}

async fn remembered(pool: &SqlitePool, library: i64) -> Result<Remembered, sqlx::Error> {
    type Row = (
        String,
        Option<i64>,
        Option<i64>,
        i64,
        i64,
        String,
        Option<i64>,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT path, device_id, inode, size, mtime, state, file_id, transfer, destination
         FROM inbox_file WHERE library_id = ?",
    )
    .bind(library)
    .fetch_all(pool)
    .await?;
    let rows: Vec<Seen> = rows
        .into_iter()
        .map(
            |(path, device, inode, size, mtime, state, file_id, transfer, destination)| Seen {
                path,
                device,
                inode,
                size,
                mtime,
                state,
                file_id,
                transfer,
                destination,
            },
        )
        .collect();
    let by_path = rows
        .iter()
        .enumerate()
        .map(|(i, s)| (s.path.clone(), i))
        .collect();
    let by_identity = rows
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some(((s.device?, s.inode?), i)))
        .collect();
    Ok(Remembered {
        by_path,
        by_identity,
        rows,
    })
}

fn identity(path: &Path) -> (Option<i64>, Option<i64>) {
    match std::fs::metadata(path) {
        Ok(m) => crate::scan::identity(path, &m),
        Err(_) => (None, None),
    }
}

impl Seen {
    fn same_file(&self, size: i64, mtime: i64, identity: (Option<i64>, Option<i64>)) -> bool {
        (self.device, self.inode) == identity && self.size == size && self.mtime == mtime
    }
}

/// Whether the inbox holds a finished video it hasn't looked at yet. Cheap
/// enough to ask every minute, so a task is only started when there's work.
pub async fn has_work(pool: &SqlitePool, library: i64, settle: i64) -> Result<bool, sqlx::Error> {
    let Some(path) = inbox_path(pool, library).await? else {
        return Ok(false);
    };
    let seen = remembered(pool, library).await?;
    let handled = |path: &Path, size, mtime| seen.at(path, size, mtime).is_some();
    let Ok((listing, _)) = imports::list_unhandled(pool, library, &path, settle, handled).await
    else {
        return Ok(false);
    };
    Ok(listing.files.iter().any(|f| f.waiting.is_none()))
}

/// Looks at every library's inbox now and then, and starts a task for those
/// with something new.
pub fn spawn_checker(tasks: Tasks, every: Duration, settle: i64) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if let Err(e) = check(&tasks, settle).await {
                tracing::warn!(error = %e, "can't look at the inboxes");
            }
        }
    });
}

async fn check(tasks: &Tasks, settle: i64) -> Result<(), sqlx::Error> {
    let libraries: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM library WHERE inbox_path IS NOT NULL")
            .fetch_all(tasks.pool())
            .await?;
    for library in libraries {
        if tasks
            .running(Kind::Inbox, Scope::Library(library))
            .is_none()
            && has_work(tasks.pool(), library, settle).await?
        {
            tasks
                .request(Kind::Inbox, Scope::Library(library), Trigger::Scheduled)
                .await?;
        }
    }
    Ok(())
}

/// How a guess reads to a person: `Night Harbor · S01E02`.
fn label(g: &ImportGuess) -> String {
    let name = match g.year {
        Some(y) => format!("{} ({y})", g.title),
        None => g.title.clone(),
    };
    if g.episodes.is_empty() {
        return name;
    }
    let eps: Vec<&str> = g.episodes.iter().map(|e| e.label.as_str()).collect();
    format!("{name} · {}", eps.join(" + "))
}

/// Why a file waits for a person, and what it's thought to be.
#[derive(Debug, Default)]
struct Held {
    /// `unknown`, `unsure`, `episode`, `has_file`, `unreadable`, `short` or `failed`.
    issue: &'static str,
    reason: String,
    /// The series or movie, if known.
    item: Option<i64>,
    /// Its episodes, or the movie.
    items: Vec<i64>,
    /// The metadata provider's closest results, when nothing in the library matched.
    candidates: Vec<Identified>,
}

impl Held {
    fn new(issue: &'static str, reason: impl Into<String>) -> Held {
        Held {
            issue,
            reason: reason.into(),
            ..Held::default()
        }
    }

    fn about(mut self, g: &ImportGuess, items: &[i64]) -> Held {
        self.item = Some(g.item_id);
        self.items = items.to_vec();
        self
    }
}

fn items_of(g: &ImportGuess) -> Vec<i64> {
    if g.kind == "movie" {
        vec![g.item_id]
    } else {
        g.episodes.iter().map(|e| e.id).collect()
    }
}

/// What the file is: the library's guess, or else the metadata provider's. A
/// confident provider result is added to the library first, if the library
/// allows it.
async fn identify(
    task: &Handle,
    library: i64,
    settings: &Settings,
    f: &ImportCandidate,
) -> Result<Result<ImportGuess, Held>, sqlx::Error> {
    if let Some(g) = &f.guess {
        return Ok(Ok(g.clone()));
    }
    let pool = task.pool();
    let services = task.services();
    let hints = imports::hints(&f.relative_path);
    let not_in_library = "Not recognised: nothing in the library has this name";
    let found = match matcher::identify_title(&services.provider, settings.kind, &hints).await {
        Ok(found) => found,
        Err(MetadataError::NotConfigured) => {
            return Ok(Err(Held::new(
                "unknown",
                format!("{not_in_library}, and no metadata provider is set up to look it up."),
            )));
        }
        Err(e) => {
            return Ok(Err(Held::new(
                "unknown",
                format!("{not_in_library}, and the metadata provider couldn't be asked: {e}"),
            )));
        }
    };
    let Some(best) = found.first().cloned() else {
        return Ok(Err(Held::new(
            "unknown",
            format!(
                "{not_in_library}, and the metadata provider found nothing for “{}”.",
                hints.title
            ),
        )));
    };
    let accept = services.match_settings.accept;
    if best.confidence < accept || !settings.adds {
        let reason = if best.confidence < accept {
            format!(
                "Not in the library, and the metadata provider isn't sure what it is: {}.",
                best.reason
            )
        } else {
            format!(
                "Probably {}, which isn't in the library. This inbox doesn't add new titles on its own.",
                best.title
            )
        };
        return Ok(Err(Held {
            candidates: found.into_iter().take(3).collect(),
            ..Held::new("unknown", reason)
        }));
    }
    let item = match matcher::add_title(pool, &services.provider, library, settings.kind, &best.id)
        .await
    {
        Ok(item) => item,
        Err(e) => {
            return Ok(Err(Held {
                candidates: found.into_iter().take(3).collect(),
                ..Held::new(
                    "unknown",
                    format!("Probably {}, but it couldn't be added: {e}", best.title),
                )
            }));
        }
    };
    tracing::info!(path = %f.relative_path, title = %best.title, "added to the library from the inbox");
    match imports::guess_as(pool, item, &f.relative_path).await {
        Ok(mut g) => {
            g.confidence = g.confidence.min(best.confidence);
            Ok(Ok(g))
        }
        Err(ImportsError::Db(e)) => Err(e),
        Err(e) => Ok(Err(Held::new("unknown", e.to_string()))),
    }
}

/// Whether a person should look at this file rather than have it imported:
/// the reason, or the episodes or movie to import it as.
async fn hold(
    task: &Handle,
    library: i64,
    settings: &Settings,
    f: &ImportCandidate,
) -> Result<Result<(ImportGuess, Vec<i64>), Held>, sqlx::Error> {
    let pool = task.pool();
    let g = match identify(task, library, settings, f).await? {
        Ok(g) => g,
        Err(held) => return Ok(Err(held)),
    };
    let items = items_of(&g);
    if items.is_empty() {
        return Ok(Err(Held::new(
            "episode",
            format!(
                "It looks like {}, but the name doesn't say which episode.",
                label(&g)
            ),
        )
        .about(&g, &items)));
    }
    // As sure as a scan has to be to link a file without asking.
    if g.confidence < task.services().match_settings.accept {
        return Ok(Err(Held::new(
            "unsure",
            format!(
                "Probably {}, but not sure enough to import it alone.",
                label(&g)
            ),
        )
        .about(&g, &items)));
    }
    let list = serde_json::to_string(&items).expect("ids serialise");
    let has_file: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM file_link l JOIN media_file f ON f.id = l.file_id
                        WHERE l.item_id IN (SELECT value FROM json_each(?)) AND f.status = 'present')",
    )
    .bind(list.clone())
    .fetch_one(pool)
    .await?;
    if has_file {
        return Ok(Err(Held::new(
            "has_file",
            format!(
                "{} already has a file: replace it, or keep both.",
                label(&g)
            ),
        )
        .about(&g, &items)));
    }
    // A partial file can look finished: check its length against the runtime.
    let expected: Option<i64> = sqlx::query_scalar(
        "SELECT sum(runtime_seconds) FROM item WHERE id IN (SELECT value FROM json_each(?))",
    )
    .bind(list)
    .fetch_one(pool)
    .await?;
    match task.services().prober.probe(Path::new(&f.path)).await {
        Ok(probe) => {
            if let (Some(d), Some(e)) = (probe.duration_seconds, expected)
                && e > 0
                && d < e as f64 * SHORT
            {
                return Ok(Err(Held::new(
                    "short",
                    format!(
                        "It's {} min long where {} min was expected, so it may not have finished.",
                        (d / 60.0).round(),
                        (e as f64 / 60.0).round()
                    ),
                )
                .about(&g, &items)));
            }
        }
        // Without ffprobe nothing can be checked; scans say so already.
        Err(ProbeError::Unavailable { .. }) => {}
        Err(e) => {
            return Ok(Err(Held::new(
                "unreadable",
                format!("It can't be read as a video: {e}"),
            )
            .about(&g, &items)));
        }
    }
    Ok(Ok((g, items)))
}

/// What came of a file.
enum Outcome<'a> {
    Imported {
        file_id: Option<i64>,
        transfer: Option<&'a str>,
        destination: Option<&'a str>,
    },
    Held(&'a Held),
    /// Remembered as it was under another path: `imported` or `ignored`.
    Same(&'a Seen),
}

async fn record(
    pool: &SqlitePool,
    library: i64,
    f: &ImportCandidate,
    outcome: Outcome<'_>,
    provider: &str,
) -> Result<(), sqlx::Error> {
    let (device, inode) = identity(Path::new(&f.path));
    let none = Held::default();
    let (state, held, file_id, transfer, destination) = match &outcome {
        Outcome::Imported {
            file_id,
            transfer,
            destination,
        } => ("imported", &none, *file_id, *transfer, *destination),
        Outcome::Held(held) => ("attention", *held, None, None, None),
        Outcome::Same(s) => (
            s.state.as_str(),
            &none,
            s.file_id,
            s.transfer.as_deref(),
            s.destination.as_deref(),
        ),
    };
    let attention = state == "attention";
    let items = (attention && !held.items.is_empty())
        .then(|| serde_json::to_string(&held.items).expect("ids serialise"));
    let mut tx = crate::db::begin_write(pool).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO inbox_file (library_id, path, device_id, inode, size, mtime, state, reason,
                                 issue, item_id, items, file_id, transfer, destination)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (library_id, path) DO UPDATE SET
             device_id = excluded.device_id, inode = excluded.inode, size = excluded.size,
             mtime = excluded.mtime, state = excluded.state, reason = excluded.reason,
             issue = excluded.issue, item_id = excluded.item_id, items = excluded.items,
             file_id = excluded.file_id, transfer = excluded.transfer,
             destination = excluded.destination, seen_at = unixepoch()
         RETURNING id",
    )
    .bind(library)
    .bind(&f.path)
    .bind(device)
    .bind(inode)
    .bind(f.size)
    .bind(f.mtime)
    .bind(state)
    .bind(attention.then_some(held.reason.as_str()))
    .bind(attention.then_some(held.issue))
    .bind(if attention {
        held.item
    } else {
        None
    })
    .bind(items)
    .bind(file_id)
    .bind(transfer)
    .bind(destination)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM inbox_candidate WHERE inbox_file_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for c in &held.candidates {
        sqlx::query(
            "INSERT INTO inbox_candidate (inbox_file_id, provider, provider_value, provider_title,
                                          provider_overview, confidence, source, reason)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(provider)
        .bind(&c.id)
        .bind(&c.title)
        .bind(&c.overview)
        .bind(c.confidence.clamp(0.0, 1.0))
        .bind(c.source)
        .bind(&c.reason)
        .execute(&mut *tx)
        .await?;
    }
    if attention {
        crate::events::emit(
            &mut tx,
            crate::events::MATCH_NEEDS_REVIEW,
            json!({ "library_id": library, "inbox_path": f.path }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Imports what's new and finished in the inbox. Run by hand, it also looks
/// again at what waits in the review queue, in case the library has changed since.
pub(crate) async fn run_task(task: &Handle, library: i64) -> Result<Finished, sqlx::Error> {
    let pool = task.pool();
    let failed = |error: String| Finished {
        state: Ended::Failed,
        outcome: None,
        error: Some(error),
    };
    let Some(path) = inbox_path(pool, library).await? else {
        return Ok(Finished {
            state: Ended::Ok,
            outcome: None,
            error: None,
        });
    };
    let settings = settings(pool, library).await?;
    let again = task.trigger() == Trigger::Manual;
    let seen = remembered(pool, library).await?;
    // Left out of the listing, so however many there are, new ones are seen.
    let handled = |path: &Path, size, mtime| {
        seen.at(path, size, mtime)
            .is_some_and(|s| !(s.state == "attention" && again))
    };
    let settle = task.services().inbox_settle;
    let (listing, handled) =
        match imports::list_unhandled(pool, library, &path, settle, handled).await {
            Ok(found) => found,
            Err(ImportsError::Db(e)) => return Err(e),
            Err(e) => return Ok(failed(format!("Can't look in the inbox {path}: {e}"))),
        };
    let provider = task.services().provider.name().to_string();
    let (mut imported, mut attention, mut waiting, mut added) = (0, 0, 0, 0);
    let mut todo: Vec<&ImportCandidate> = Vec::new();
    for f in &listing.files {
        if f.waiting.is_some() {
            waiting += 1;
            continue;
        }
        match seen.of(f) {
            // Renamed or moved within the inbox: still the file dealt with.
            Some(s) if s.path != f.path && s.state != "attention" => {
                record(pool, library, f, Outcome::Same(s), &provider).await?;
            }
            _ => todo.push(f),
        }
    }
    task.progress(|p| {
        p.phase = "importing";
        p.total = todo.len();
    });

    for (n, f) in todo.into_iter().enumerate() {
        if task.cancelled() {
            break;
        }
        // Already in the library as this very file: a hard link made before.
        let (device, inode) = identity(Path::new(&f.path));
        let linked: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM media_file WHERE device_id = ? AND inode = ? AND status = 'present' LIMIT 1",
        )
        .bind(device)
        .bind(inode)
        .fetch_optional(pool)
        .await?;
        if let (Some(file), Some(_)) = (linked, inode) {
            let done = Outcome::Imported {
                file_id: Some(file),
                transfer: Some("hardlink"),
                destination: None,
            };
            record(pool, library, f, done, &provider).await?;
            task.progress(|p| p.done = n + 1);
            continue;
        }
        let known_before = f.guess.is_some();
        match hold(task, library, &settings, f).await? {
            Err(held) => {
                tracing::info!(path = %f.relative_path, reason = %held.reason, "left for the review queue");
                record(pool, library, f, Outcome::Held(&held), &provider).await?;
                attention += 1;
            }
            Ok((guess, items)) => {
                added += usize::from(!known_before);
                let result = organize::import_file(
                    pool,
                    &task.services().prober,
                    Path::new(&f.path),
                    &items,
                    ImportOptions {
                        mode: settings.transfer,
                        naming: Some(Naming::Layout),
                        replace: false,
                        dry_run: false,
                        ..Default::default()
                    },
                )
                .await;
                match result {
                    Ok(done) => {
                        tracing::info!(path = %f.relative_path, to = %done.path, item = %label(&guess), "imported");
                        let destination = destination_of(pool, &done).await?;
                        let outcome = Outcome::Imported {
                            file_id: Some(done.file_id),
                            transfer: Some(stored_mode(done.transfer)),
                            destination: destination.as_deref(),
                        };
                        record(pool, library, f, outcome, &provider).await?;
                        imported += 1;
                    }
                    Err(OrganizeError::Db(e)) => return Err(e),
                    Err(e) => {
                        let held = Held::new("failed", format!("{}: {e}", label(&guess)))
                            .about(&guess, &items);
                        tracing::warn!(path = %f.relative_path, reason = %held.reason, error = ?e, "couldn't import");
                        record(pool, library, f, Outcome::Held(&held), &provider).await?;
                        attention += 1;
                    }
                }
            }
        }
        task.progress(|p| p.done = n + 1);
    }

    // Forget what has left the inbox.
    let listed = listing.files.iter().map(|f| &f.path);
    let present: Vec<&String> = listed.chain(&handled).collect();
    let present = serde_json::to_string(&present).expect("paths serialise");
    if !listing.truncated {
        sqlx::query(
            "DELETE FROM inbox_file WHERE library_id = ?
               AND path NOT IN (SELECT value FROM json_each(?))",
        )
        .bind(library)
        .bind(present)
        .execute(pool)
        .await?;
    }

    if imported > 0 {
        crate::index::request_due(task.tasks(), None, Trigger::Added).await;
    }

    Ok(Finished {
        state: if task.cancelled() {
            Ended::Cancelled
        } else {
            Ended::Ok
        },
        outcome: Some(json!({
            "imported": imported,
            "attention": attention,
            "waiting": waiting,
            "added": added,
        })),
        error: None,
    })
}

/// The absolute path an import went to.
async fn destination_of(
    pool: &SqlitePool,
    done: &ImportResult,
) -> Result<Option<String>, sqlx::Error> {
    let root: Option<String> = sqlx::query_scalar("SELECT path FROM library_root WHERE id = ?")
        .bind(done.root_id)
        .fetch_optional(pool)
        .await?;
    Ok(root.map(|r| {
        Path::new(&r)
            .join(&done.path)
            .to_string_lossy()
            .into_owned()
    }))
}

// ── The review queue ────────────────────────────────────────────────────────

/// A file in an inbox that waits for a person.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InboxReview {
    /// The inbox file's ID, for deciding.
    pub id: i64,
    pub library_id: i64,
    pub library_name: String,
    /// `tv` or `movies`.
    pub kind: String,
    pub inbox_path: String,
    /// How importing it hands it over: the library's inbox setting.
    pub transfer: TransferMode,
    /// Relative to the inbox.
    pub relative_path: String,
    /// `unknown`, `unsure`, `episode`, `has_file`, `unreadable`, `short` or `failed`.
    pub issue: String,
    pub reason: String,
    /// What the path says, for searching.
    pub hints: Hints,
    /// The series or movie it's thought to be.
    pub item_id: Option<i64>,
    pub item_title: Option<String>,
    pub item_year: Option<i64>,
    /// Its episodes, if known.
    pub episodes: Vec<GuessedEpisode>,
    /// The metadata provider's closest results, when nothing in the library matched.
    pub candidates: Vec<Candidate>,
    pub size: i64,
    pub seen_at: i64,
}

/// id, provider, value, title, overview, confidence, source, reason.
type CandidateRow = (
    i64,
    String,
    String,
    String,
    Option<String>,
    f64,
    String,
    String,
);

/// Inbox files waiting for a person, in every library, by inbox and path.
pub async fn review(pool: &SqlitePool) -> Result<Vec<InboxReview>, sqlx::Error> {
    type Row = (
        i64,
        i64,
        String,
        String,
        String,
        String,
        String,
        String,
        Option<i64>,
        Option<String>,
        Option<i64>,
        Option<String>,
        i64,
        i64,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT f.id, l.id, l.name, l.kind, l.inbox_path, f.path, f.issue, coalesce(f.reason, ''),
                f.item_id, i.title, i.year, f.items, f.size, f.seen_at, l.inbox_transfer
         FROM inbox_file f JOIN library l ON l.id = f.library_id
         LEFT JOIN item i ON i.id = f.item_id
         WHERE f.state = 'attention' AND l.inbox_path IS NOT NULL
         ORDER BY l.name, f.path",
    )
    .fetch_all(pool)
    .await?;
    let mut out = Vec::new();
    for (
        id,
        library_id,
        library_name,
        kind,
        inbox_path,
        path,
        issue,
        reason,
        item_id,
        item_title,
        item_year,
        items,
        size,
        seen_at,
        transfer,
    ) in rows
    {
        if !Path::new(&path).exists() {
            continue;
        }
        let relative_path = scan::relative_path(Path::new(&inbox_path), Path::new(&path))
            .unwrap_or_else(|| path.clone());
        let ids: Vec<i64> = items
            .as_deref()
            .and_then(|i| serde_json::from_str(i).ok())
            .unwrap_or_default();
        let mut episodes = Vec::new();
        if kind == "tv" {
            for e in ids {
                episodes.push(imports::episode(pool, e).await?);
            }
        }
        let page = if kind == "movies" {
            PageKind::Movie
        } else {
            PageKind::Series
        };
        let candidates: Vec<CandidateRow> = sqlx::query_as(
            "SELECT id, provider, provider_value, provider_title, provider_overview,
                        confidence, source, reason
                 FROM inbox_candidate WHERE inbox_file_id = ? ORDER BY confidence DESC, id",
        )
        .bind(id)
        .fetch_all(pool)
        .await?;
        out.push(InboxReview {
            id,
            library_id,
            library_name,
            hints: imports::hints(&relative_path),
            relative_path,
            kind,
            inbox_path,
            transfer: transfer_mode(&transfer),
            issue,
            reason,
            item_id,
            item_title,
            item_year,
            episodes,
            candidates: candidates
                .into_iter()
                .map(
                    |(cid, provider, value, title, overview, confidence, source, reason)| {
                        Candidate {
                            id: cid,
                            url: page_url(&provider, &value, page),
                            provider: Some(provider),
                            provider_value: Some(value),
                            item_id: None,
                            title,
                            confidence,
                            source,
                            reason,
                            description: overview,
                        }
                    },
                )
                .collect(),
            size,
            seen_at,
        });
    }
    Ok(out)
}

/// A waiting inbox file: library, path, and whether it still waits.
async fn waiting_file(pool: &SqlitePool, id: i64) -> Result<(i64, String), InboxError> {
    let (library, path, state): (i64, String, String) =
        sqlx::query_as("SELECT library_id, path, state FROM inbox_file WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?
            .ok_or(InboxError::NotFound)?;
    if state != "attention" {
        return Err(InboxError::Invalid(
            "That file has already been dealt with.".into(),
        ));
    }
    if !Path::new(&path).is_file() {
        return Err(InboxError::Invalid(
            "That file isn't in the inbox any more.".into(),
        ));
    }
    Ok((library, path))
}

/// Imports a waiting inbox file as `items` (episodes of one series, or a
/// movie), as the inbox would: by the library's transfer setting, renamed to
/// the layout. `replace` removes the items' existing files.
pub async fn import_waiting(
    pool: &SqlitePool,
    prober: &scan::Prober,
    id: i64,
    items: &[i64],
    replace: bool,
) -> Result<ImportResult, InboxError> {
    let (library, path) = waiting_file(pool, id).await?;
    let settings = settings(pool, library).await?;
    let done = organize::import_file(
        pool,
        prober,
        Path::new(&path),
        items,
        ImportOptions {
            mode: settings.transfer,
            naming: Some(Naming::Layout),
            replace,
            prefer: true,
            dry_run: false,
            ..Default::default()
        },
    )
    .await?;
    let destination = destination_of(pool, &done).await?;
    sqlx::query(
        "UPDATE inbox_file SET state = 'imported', reason = NULL, issue = NULL, item_id = NULL,
             items = NULL, file_id = ?, transfer = ?, destination = ?, seen_at = unixepoch()
         WHERE id = ?",
    )
    .bind(done.file_id)
    .bind(stored_mode(done.transfer))
    .bind(destination)
    .bind(id)
    .execute(pool)
    .await?;
    sqlx::query("DELETE FROM inbox_candidate WHERE inbox_file_id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(done)
}

/// Marks a waiting inbox file as dealt with, without importing it.
pub async fn ignore(pool: &SqlitePool, id: i64) -> Result<(), InboxError> {
    waiting_file(pool, id).await?;
    sqlx::query(
        "UPDATE inbox_file SET state = 'ignored', reason = NULL, issue = NULL, item_id = NULL,
             items = NULL, seen_at = unixepoch()
         WHERE id = ?",
    )
    .bind(id)
    .execute(pool)
    .await?;
    sqlx::query("DELETE FROM inbox_candidate WHERE inbox_file_id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}
