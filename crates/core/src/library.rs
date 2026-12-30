//! Libraries and their roots: what the Libraries & roots screen shows and changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::json;
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::events;
use crate::layout::inherit::{self, STORED_LAYOUT, StoredLayout};
use crate::layout::{self, Incoming, LibraryKind, Placement, Template, TemplatePiece, WritePolicy};
use crate::organize::TransferMode;

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("not found")]
    NotFound,
    /// The request can't be applied as given; the message says why.
    #[error("{0}")]
    Invalid(String),
    /// It conflicts with existing data, e.g. removing a root that has linked files.
    #[error("{0}")]
    Conflict(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

fn invalid<T>(message: impl Into<String>) -> Result<T, LibraryError> {
    Err(LibraryError::Invalid(message.into()))
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Library {
    pub id: i64,
    pub name: String,
    /// `tv`, `movies` or `folders`.
    pub kind: String,
    /// The layout its folders follow, unless they override it.
    pub layout_template: String,
    /// The writable folder new series and movies go to.
    pub new_items_root_id: Option<i64>,
    pub roots: Vec<Root>,
    /// A folder whose finished videos are imported on their own.
    pub inbox_path: Option<String>,
    /// How the inbox hands files over: `hardlink` (copies when it can't),
    /// `copy` or `move`.
    pub inbox_transfer: TransferMode,
    /// Whether the inbox adds a series or movie that isn't in the library yet,
    /// when the metadata provider is sure of it.
    pub inbox_adds: bool,
    /// The quality profile titles get when they're requested or added by hand, unless
    /// another is chosen. Null for none, always so in a folder library.
    pub quality_profile_id: Option<i64>,
    /// The last metadata refresh of the whole library.
    pub last_refresh: Option<ScanRun>,
    /// Set while the library's metadata is refreshed; filled in by whoever runs tasks.
    pub refreshing: Option<crate::metadata::refresh::RefreshProgress>,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct FileCounts {
    pub present: i64,
    pub missing: i64,
    pub ignored: i64,
}

/// A finished or running task: a root's scan or a library's metadata refresh.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ScanRun {
    pub id: i64,
    /// `added`, `manual`, `scheduled` or `watch`.
    pub trigger: String,
    /// `running`, `ok` or `failed`.
    pub state: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    #[schema(value_type = Option<Object>)]
    pub report: Option<serde_json::Value>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Root {
    pub id: i64,
    pub library_id: i64,
    pub path: String,
    /// Media Cabinet never writes here.
    pub read_only: bool,
    /// The layout that applies, whether its own or inherited.
    pub layout_template: String,
    /// The part up to the item folder comes from the library.
    pub inherits_top: bool,
    /// The part below the item folder comes from the library.
    pub inherits_file: bool,
    /// The template split for display.
    pub template_pieces: Vec<TemplatePiece>,
    /// Whether the folder is reachable right now.
    pub online: bool,
    /// When a scan last found it unreachable; cleared by a successful scan.
    pub offline_since: Option<i64>,
    pub files: FileCounts,
    pub last_scan: Option<ScanRun>,
    /// Set while a scan runs; filled in by whoever runs scans.
    pub scanning: Option<crate::scan::ScanProgress>,
}

#[derive(sqlx::FromRow)]
struct RootRow {
    id: i64,
    library_id: i64,
    path: String,
    read_only: bool,
    #[sqlx(flatten)]
    layout: StoredLayout,
    offline_since: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct ScanRunRow {
    id: i64,
    root_id: i64,
    trigger: String,
    state: String,
    started_at: i64,
    finished_at: Option<i64>,
    report: Option<String>,
    error: Option<String>,
}

impl From<ScanRunRow> for ScanRun {
    fn from(r: ScanRunRow) -> Self {
        ScanRun {
            id: r.id,
            trigger: r.trigger,
            state: r.state,
            started_at: r.started_at,
            finished_at: r.finished_at,
            report: r.report.and_then(|s| serde_json::from_str(&s).ok()),
            error: r.error,
        }
    }
}

async fn is_dir(path: &str) -> bool {
    tokio::fs::metadata(path).await.is_ok_and(|m| m.is_dir())
}

fn kind_of(kind: &str) -> LibraryKind {
    LibraryKind::parse(kind).unwrap_or(LibraryKind::Tv)
}

const NEW_ITEMS_READ_ONLY: &str =
    "New items can't go to a read-only folder. Choose another folder for new items first.";

/// A folder library only ever reads its folders: nothing is imported, renamed or moved.
fn check_read_only(kind: LibraryKind, read_only: bool) -> Result<(), LibraryError> {
    if kind == LibraryKind::Folders && !read_only {
        return invalid("A folder library's folders are always read-only.");
    }
    Ok(())
}

/// Id, name, kind, inbox, layout, the root new items go to, and the inbox's
/// transfer, whether it adds titles, and the default quality profile.
type LibraryRow = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<i64>,
    String,
    bool,
    Option<i64>,
);

/// Every library, in the order an admin chose.
pub async fn list(pool: &SqlitePool) -> Result<Vec<Library>, LibraryError> {
    let libraries: Vec<LibraryRow> = sqlx::query_as(
        "SELECT id, name, kind, inbox_path, layout_template, new_items_root_id, inbox_transfer,
                inbox_adds, quality_profile_id
         FROM library ORDER BY position, name COLLATE NOCASE, id",
    )
    .fetch_all(pool)
    .await?;
    let roots: Vec<RootRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.id, r.library_id, r.path, r.read_only, {STORED_LAYOUT}, r.offline_since
         FROM library_root r JOIN library l ON l.id = r.library_id
         ORDER BY r.id IS l.new_items_root_id DESC, r.path"
    )))
    .fetch_all(pool)
    .await?;
    let counts: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT root_id, status, count(*) FROM media_file
         WHERE status <> 'removed' GROUP BY root_id, status",
    )
    .fetch_all(pool)
    .await?;
    let mut files: HashMap<i64, FileCounts> = HashMap::new();
    for (root, status, n) in counts {
        let c = files.entry(root).or_default();
        match status.as_str() {
            "present" => c.present = n,
            "missing" => c.missing = n,
            _ => c.ignored = n,
        }
    }
    let runs: Vec<ScanRunRow> = sqlx::query_as(
        "SELECT t.id, t.root_id, t.trigger, t.state, t.started_at, t.finished_at,
                t.outcome AS report, t.error
         FROM task t
         WHERE t.id = (SELECT max(id) FROM task
                       WHERE root_id = t.root_id AND kind = 'scan'
                         AND state IN ('running', 'ok', 'failed'))",
    )
    .fetch_all(pool)
    .await?;
    let mut last_scan: HashMap<i64, ScanRun> =
        runs.into_iter().map(|r| (r.root_id, r.into())).collect();
    let refreshes: Vec<ScanRunRow> = sqlx::query_as(
        "SELECT t.id, t.library_id AS root_id, t.trigger, t.state, t.started_at, t.finished_at,
                t.outcome AS report, t.error
         FROM task t
         WHERE t.id = (SELECT max(id) FROM task
                       WHERE library_id = t.library_id AND kind = 'metadata_refresh'
                         AND state IN ('running', 'ok', 'failed'))",
    )
    .fetch_all(pool)
    .await?;
    let mut last_refresh: HashMap<i64, ScanRun> = refreshes
        .into_iter()
        .map(|r| (r.root_id, r.into()))
        .collect();

    let kinds: HashMap<i64, LibraryKind> = libraries
        .iter()
        .map(|(id, _, k, ..)| (*id, kind_of(k)))
        .collect();
    let mut by_library: HashMap<i64, Vec<Root>> = HashMap::new();
    for r in roots {
        let kind = kinds[&r.library_id];
        let template = r.layout.effective(kind);
        let pieces = Template::parse(&template, kind)
            .map(|t| t.pieces())
            .unwrap_or_default();
        let online = is_dir(&r.path).await;
        by_library.entry(r.library_id).or_default().push(Root {
            id: r.id,
            library_id: r.library_id,
            online,
            template_pieces: pieces,
            files: files.remove(&r.id).unwrap_or_default(),
            last_scan: last_scan.remove(&r.id),
            scanning: None,
            path: r.path,
            read_only: r.read_only,
            layout_template: template,
            inherits_top: r.layout.inherits_top(),
            inherits_file: r.layout.inherits_file(),
            offline_since: r.offline_since,
        });
    }
    Ok(libraries
        .into_iter()
        .map(
            |(
                id,
                name,
                kind,
                inbox_path,
                layout,
                new_items_root_id,
                transfer,
                inbox_adds,
                quality_profile_id,
            )| {
                Library {
                    id,
                    name,
                    new_items_root_id,
                    inbox_transfer: match transfer.as_str() {
                        "copy" => TransferMode::Copy,
                        "move" => TransferMode::Move,
                        _ => TransferMode::Hardlink,
                    },
                    inbox_adds,
                    quality_profile_id,
                    layout_template: layout
                        .unwrap_or_else(|| kind_of(&kind).default_template().to_string()),
                    kind,
                    inbox_path,
                    roots: by_library.remove(&id).unwrap_or_default(),
                    last_refresh: last_refresh.remove(&id),
                    refreshing: None,
                }
            },
        )
        .collect())
}

/// How much of one library is there to watch. Counts only what has a file present.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema, sqlx::FromRow)]
pub struct LibraryStats {
    pub library_id: i64,
    pub series: i64,
    pub episodes: i64,
    /// Movies, or the videos of a folder library.
    pub movies: i64,
    /// Bytes of every video file, matched or not.
    pub size: i64,
    /// How long everything matched takes to watch: one version of each title, all its
    /// parts, and a file with several episodes once. Unread files don't count.
    pub runtime_seconds: i64,
}

/// The stats of every library, in the order an admin chose.
pub async fn stats(pool: &SqlitePool) -> Result<Vec<LibraryStats>, LibraryError> {
    Ok(sqlx::query_as(
        "WITH linked AS (
             SELECT f.id, f.library_id, f.duration_seconds, l.item_id, l.part
             FROM media_file f JOIN file_link l ON l.file_id = f.id
             WHERE f.status = 'present'
         ),
         items AS (
             SELECT i.library_id,
                    count(DISTINCT i.parent_id) AS series,
                    sum(i.kind = 'episode') AS episodes,
                    sum(i.kind = 'movie') AS movies
             FROM item i WHERE i.id IN (SELECT item_id FROM linked)
             GROUP BY i.library_id
         ),
         sizes AS (
             SELECT library_id, sum(size) AS size FROM media_file
             WHERE status = 'present' GROUP BY library_id
         ),
         files AS (
             SELECT library_id, duration_seconds, min(item_id) AS item_id, part
             FROM linked GROUP BY id
         ),
         parts AS (
             SELECT library_id, max(duration_seconds) AS seconds
             FROM files GROUP BY library_id, item_id, part
         ),
         runtimes AS (
             SELECT library_id, sum(seconds) AS seconds FROM parts GROUP BY library_id
         )
         SELECT lib.id AS library_id,
                coalesce(i.series, 0) AS series,
                coalesce(i.episodes, 0) AS episodes,
                coalesce(i.movies, 0) AS movies,
                coalesce(s.size, 0) AS size,
                CAST(coalesce(r.seconds, 0) AS INTEGER) AS runtime_seconds
         FROM library lib
         LEFT JOIN items i ON i.library_id = lib.id
         LEFT JOIN sizes s ON s.library_id = lib.id
         LEFT JOIN runtimes r ON r.library_id = lib.id
         ORDER BY lib.position, lib.name COLLATE NOCASE, lib.id",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &SqlitePool, id: i64) -> Result<Library, LibraryError> {
    list(pool)
        .await?
        .into_iter()
        .find(|l| l.id == id)
        .ok_or(LibraryError::NotFound)
}

pub async fn create(pool: &SqlitePool, name: &str, kind: &str) -> Result<Library, LibraryError> {
    let name = name.trim();
    if name.is_empty() {
        return invalid("Give the library a name.");
    }
    if LibraryKind::parse(kind).is_none() {
        return invalid("A library holds tv, movies or folders.");
    }
    let mut tx = crate::db::begin_write(pool).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO library (name, kind, position, quality_profile_id)
         VALUES (?1, ?2, (SELECT coalesce(max(position), 0) + 1 FROM library),
             (SELECT id FROM quality_profile
              WHERE cutoff_height = 1080 AND ?2 <> 'folders' ORDER BY id LIMIT 1))
         RETURNING id",
    )
    .bind(name)
    .bind(kind)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| unique_violation(e, "A library with that name already exists."))?;
    events::emit(&mut tx, events::LIBRARY_ADDED, json!({ "library_id": id })).await?;
    tx.commit().await?;
    get(pool, id).await
}

/// Puts the libraries in the order of `ids`, which has every library once.
pub async fn reorder(pool: &SqlitePool, ids: &[i64]) -> Result<(), LibraryError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let mut existing: Vec<i64> = sqlx::query_scalar("SELECT id FROM library")
        .fetch_all(&mut *tx)
        .await?;
    let mut given = ids.to_vec();
    existing.sort_unstable();
    given.sort_unstable();
    if given != existing {
        return Err(LibraryError::Conflict(
            "The order must have every library once. Reload and try again.".into(),
        ));
    }
    for (index, id) in ids.iter().enumerate() {
        sqlx::query("UPDATE library SET position = ? WHERE id = ?")
            .bind(index as i64 + 1)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    events::emit(
        &mut tx,
        events::LIBRARIES_REORDERED,
        json!({ "library_ids": ids }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn rename(pool: &SqlitePool, id: i64, name: &str) -> Result<Library, LibraryError> {
    let name = name.trim();
    if name.is_empty() {
        return invalid("Give the library a name.");
    }
    let done = sqlx::query("UPDATE library SET name = ? WHERE id = ?")
        .bind(name)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|e| unique_violation(e, "A library with that name already exists."))?;
    if done.rows_affected() == 0 {
        return Err(LibraryError::NotFound);
    }
    get(pool, id).await
}

/// Changes the layout a library's folders follow. Files stay where they are until
/// Organise is run.
pub async fn set_layout(
    pool: &SqlitePool,
    id: i64,
    template: &str,
) -> Result<Library, LibraryError> {
    let library = get(pool, id).await?;
    let kind = kind_of(&library.kind);
    if kind == LibraryKind::Folders {
        return invalid("A folder library has no layout to choose: it shows folders as they are.");
    }
    let template = Template::parse(template, kind).map_err(|e| LibraryError::Invalid(e.0))?;
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query("UPDATE library SET layout_template = ? WHERE id = ?")
        .bind(template.source())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for root in library
        .roots
        .iter()
        .filter(|r| r.inherits_top || r.inherits_file)
    {
        events::emit(&mut tx, events::ROOT_CHANGED, json!({ "root_id": root.id })).await?;
    }
    tx.commit().await?;
    get(pool, id).await
}

/// Sets or clears (`None`) a library's inbox. It must be a reachable folder,
/// not inside or around any library folder or another inbox, since the inbox
/// moves files out and a scan must never see them as library content.
pub async fn set_inbox(
    pool: &SqlitePool,
    id: i64,
    path: Option<&str>,
) -> Result<Library, LibraryError> {
    let library = get(pool, id).await?;
    let path = match path.map(str::trim).filter(|p| !p.is_empty()) {
        None => None,
        Some(path) => {
            if library.kind == "folders" {
                return invalid("A folder library has no inbox.");
            }
            let canonical = reachable_folder(path).await?;
            let taken: Vec<(String, String)> = sqlx::query_as(
                "SELECT path, 'a library folder' FROM library_root
                 UNION ALL SELECT inbox_path, 'another library''s inbox' FROM library
                     WHERE inbox_path IS NOT NULL AND id <> ?",
            )
            .bind(id)
            .fetch_all(pool)
            .await?;
            for (other, what) in taken {
                let other = Path::new(&other);
                if canonical.starts_with(other) || other.starts_with(&canonical) {
                    return Err(LibraryError::Conflict(format!(
                        "That folder overlaps {}, which is {what}. The inbox has to be a folder of its own.",
                        other.display()
                    )));
                }
            }
            Some(canonical.to_string_lossy().into_owned())
        }
    };
    sqlx::query("UPDATE library SET inbox_path = ? WHERE id = ?")
        .bind(&path)
        .bind(id)
        .execute(pool)
        .await?;
    if path.is_none() {
        sqlx::query("DELETE FROM inbox_file WHERE library_id = ?")
            .bind(id)
            .execute(pool)
            .await?;
    }
    get(pool, id).await
}

/// How a library's inbox hands files over, and whether it adds new titles.
pub async fn set_inbox_options(
    pool: &SqlitePool,
    id: i64,
    transfer: Option<TransferMode>,
    adds: Option<bool>,
) -> Result<Library, LibraryError> {
    get(pool, id).await?;
    if let Some(transfer) = transfer {
        let stored = match transfer {
            TransferMode::Hardlink => "hardlink",
            TransferMode::Copy => "copy",
            TransferMode::Move => "move",
        };
        sqlx::query("UPDATE library SET inbox_transfer = ? WHERE id = ?")
            .bind(stored)
            .bind(id)
            .execute(pool)
            .await?;
    }
    if let Some(adds) = adds {
        sqlx::query("UPDATE library SET inbox_adds = ? WHERE id = ?")
            .bind(adds)
            .bind(id)
            .execute(pool)
            .await?;
    }
    get(pool, id).await
}

/// Sets or clears (`None`) the quality profile new titles get. Titles already in
/// the library keep theirs.
pub async fn set_quality_profile(
    pool: &SqlitePool,
    id: i64,
    profile: Option<i64>,
) -> Result<Library, LibraryError> {
    let library = get(pool, id).await?;
    if profile.is_some() && library.kind == "folders" {
        return invalid("A folder library has no quality profile: nothing in it is monitored.");
    }
    sqlx::query("UPDATE library SET quality_profile_id = ? WHERE id = ?")
        .bind(profile)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.is_foreign_key_violation() => {
                LibraryError::Invalid("No such quality profile.".into())
            }
            _ => e.into(),
        })?;
    get(pool, id).await
}

pub async fn delete(pool: &SqlitePool, id: i64) -> Result<(), LibraryError> {
    let roots: i64 = sqlx::query_scalar("SELECT count(*) FROM library_root WHERE library_id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if roots > 0 {
        return Err(LibraryError::Conflict(
            "Remove the library's folders first.".into(),
        ));
    }
    let items: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM item WHERE library_id = ? AND kind IN ('series', 'movie')",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    if items > 0 {
        return Err(LibraryError::Conflict(format!(
            "It still holds {items} series or movies, with their watch history."
        )));
    }
    let mut tx = crate::db::begin_write(pool).await?;
    let done = sqlx::query("DELETE FROM library WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(LibraryError::NotFound);
    }
    events::emit(
        &mut tx,
        events::LIBRARY_REMOVED,
        json!({ "library_id": id }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

fn unique_violation(err: sqlx::Error, message: &str) -> LibraryError {
    match &err {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            LibraryError::Conflict(message.into())
        }
        _ => err.into(),
    }
}

/// The canonical path of `path`, an absolute path to a folder the server can reach.
async fn reachable_folder(path: &str) -> Result<PathBuf, LibraryError> {
    let raw = Path::new(path);
    if !raw.is_absolute() {
        return invalid("Use a full path, starting with /.");
    }
    match crate::scan::canonical(raw).await {
        Ok(p) if is_dir(&p.to_string_lossy()).await => Ok(p),
        _ => invalid("That folder doesn't exist or can't be reached from the server."),
    }
}

/// Checks a folder can become a root: absolute, reachable, and not inside or
/// around another root (a file must belong to exactly one root). Returns the
/// canonical path.
pub async fn check_folder(
    pool: &SqlitePool,
    path: &str,
    except_root: Option<i64>,
) -> Result<PathBuf, LibraryError> {
    let canonical = reachable_folder(path.trim()).await?;
    let roots: Vec<(i64, String)> = sqlx::query_as("SELECT id, path FROM library_root")
        .fetch_all(pool)
        .await?;
    for (id, other) in roots {
        if Some(id) == except_root {
            continue;
        }
        let other = Path::new(&other);
        if canonical == other {
            return Err(LibraryError::Conflict(
                "That folder is already in a library.".into(),
            ));
        }
        if canonical.starts_with(other) || other.starts_with(&canonical) {
            return Err(LibraryError::Conflict(format!(
                "That folder overlaps {}, which is already in a library. Each file can belong to one folder only.",
                other.display()
            )));
        }
    }
    let inboxes: Vec<String> =
        sqlx::query_scalar("SELECT inbox_path FROM library WHERE inbox_path IS NOT NULL")
            .fetch_all(pool)
            .await?;
    for inbox in inboxes {
        let inbox = Path::new(&inbox);
        if canonical.starts_with(inbox) || inbox.starts_with(&canonical) {
            return Err(LibraryError::Conflict(format!(
                "That folder overlaps {}, a library's inbox. Files leave an inbox as they're imported.",
                inbox.display()
            )));
        }
    }
    Ok(canonical)
}

pub struct NewRoot<'a> {
    pub path: &'a str,
    /// Always true in a folder library.
    pub read_only: bool,
    pub layout_template: &'a str,
    /// Makes it the folder new series and movies go to.
    pub new_items: bool,
}

pub async fn add_root(
    pool: &SqlitePool,
    library_id: i64,
    new: NewRoot<'_>,
) -> Result<Root, LibraryError> {
    let (kind, library_template): (String, Option<String>) =
        sqlx::query_as("SELECT kind, layout_template FROM library WHERE id = ?")
            .bind(library_id)
            .fetch_optional(pool)
            .await?
            .ok_or(LibraryError::NotFound)?;
    let kind = kind_of(&kind);
    let template =
        Template::parse(new.layout_template, kind).map_err(|e| LibraryError::Invalid(e.0))?;
    let read_only = new.read_only || kind == LibraryKind::Folders;
    if new.new_items && read_only {
        return invalid(NEW_ITEMS_READ_ONLY);
    }
    let path = check_folder(pool, new.path, None).await?;
    let follows = !read_only;
    // The first folder that can be renamed sets the library's layout.
    let adopt = follows && library_template.is_none();
    let own = inherit::split(&template.source(), kind);
    let library_layout = match &library_template {
        Some(t) if follows => inherit::split(t, kind),
        _ => own.clone(),
    };

    let mut tx = crate::db::begin_write(pool).await?;
    if adopt {
        sqlx::query("UPDATE library SET layout_template = ? WHERE id = ?")
            .bind(template.source())
            .bind(library_id)
            .execute(&mut *tx)
            .await?;
    }
    // A part that matches the library's is inherited (NULL).
    let own_part = |own: &str, library: &str| (!follows || own != library).then(|| own.to_string());
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO library_root (library_id, path, read_only, layout_top, layout_file)
         VALUES (?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(library_id)
    .bind(path.to_string_lossy().into_owned())
    .bind(read_only)
    .bind(own_part(&own.0, &library_layout.0))
    .bind(own_part(&own.1, &library_layout.1))
    .fetch_one(&mut *tx)
    .await?;
    if new.new_items {
        sqlx::query("UPDATE library SET new_items_root_id = ? WHERE id = ?")
            .bind(id)
            .bind(library_id)
            .execute(&mut *tx)
            .await?;
    }
    events::emit(
        &mut tx,
        events::ROOT_ADDED,
        json!({ "root_id": id, "library_id": library_id }),
    )
    .await?;
    tx.commit().await?;
    root(pool, id).await
}

/// Chooses the writable folder of the library new series and movies go to.
pub async fn set_new_items_root(
    pool: &SqlitePool,
    library_id: i64,
    root_id: i64,
) -> Result<Library, LibraryError> {
    let library = get(pool, library_id).await?;
    let Some(root) = library.roots.iter().find(|r| r.id == root_id) else {
        return invalid("That folder isn't in this library.");
    };
    if root.read_only {
        return invalid("New items can't go to a read-only folder.");
    }
    sqlx::query("UPDATE library SET new_items_root_id = ? WHERE id = ?")
        .bind(root_id)
        .bind(library_id)
        .execute(pool)
        .await?;
    get(pool, library_id).await
}

pub async fn root(pool: &SqlitePool, id: i64) -> Result<Root, LibraryError> {
    list(pool)
        .await?
        .into_iter()
        .flat_map(|l| l.roots)
        .find(|r| r.id == id)
        .ok_or(LibraryError::NotFound)
}

#[derive(Default)]
pub struct RootChanges<'a> {
    pub read_only: Option<bool>,
    /// Its own layout: a part that differs from the library's becomes an override.
    pub layout_template: Option<&'a str>,
    /// Takes the part up to the item folder from the library, or (false) keeps it
    /// as the folder's own.
    pub inherit_top: Option<bool>,
    /// The same for the part below the item folder.
    pub inherit_file: Option<bool>,
}

pub async fn update_root(
    pool: &SqlitePool,
    id: i64,
    changes: RootChanges<'_>,
) -> Result<Root, LibraryError> {
    let current = root(pool, id).await?;
    let library = get(pool, current.library_id).await?;
    let kind = kind_of(&library.kind);
    let template = match changes.layout_template {
        Some(t) => Template::parse(t, kind)
            .map_err(|e| LibraryError::Invalid(e.0))?
            .source(),
        None => current.layout_template.clone(),
    };
    let read_only = changes.read_only.unwrap_or(current.read_only);
    check_read_only(kind, read_only)?;
    // With another writable folder, new items move there first. Without one, they
    // stop until a folder is writable again.
    let stops_new_items = read_only && library.new_items_root_id == Some(id);
    if stops_new_items && library.roots.iter().any(|r| r.id != id && !r.read_only) {
        return invalid(NEW_ITEMS_READ_ONLY);
    }
    if read_only && (changes.inherit_top == Some(true) || changes.inherit_file == Some(true)) {
        return invalid("A read-only folder keeps its own layout, since its files can't change.");
    }
    let before = inherit::split(&current.layout_template, kind);
    let after = inherit::split(&template, kind);
    let from_library = inherit::split(&library.layout_template, kind);
    // Read-only folders keep what they had. Made writable again, a folder follows
    // its library wherever the two already agree.
    let inherits = |asked: Option<bool>, had: bool, before: &str, after: &str, library: &str| {
        let keeps = had && after == before;
        let rejoins = current.read_only && after == library;
        !read_only && asked.unwrap_or(keeps || rejoins)
    };
    let inherit_top = inherits(
        changes.inherit_top,
        current.inherits_top,
        &before.0,
        &after.0,
        &from_library.0,
    );
    let inherit_file = inherits(
        changes.inherit_file,
        current.inherits_file,
        &before.1,
        &after.1,
        &from_library.1,
    );
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query(
        "UPDATE library_root SET read_only = ?, layout_top = ?, layout_file = ? WHERE id = ?",
    )
    .bind(read_only)
    .bind((!inherit_top).then_some(&after.0))
    .bind((!inherit_file).then_some(&after.1))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if stops_new_items {
        sqlx::query("UPDATE library SET new_items_root_id = NULL WHERE id = ?")
            .bind(library.id)
            .execute(&mut *tx)
            .await?;
    }
    events::emit(&mut tx, events::ROOT_CHANGED, json!({ "root_id": id })).await?;
    tx.commit().await?;
    root(pool, id).await
}

/// Removes a root and the files recorded on it. Refused while any of its files
/// are linked to items or a series has a folder on it: removing it would lose
/// matches the user may have made.
pub async fn remove_root(pool: &SqlitePool, id: i64) -> Result<(), LibraryError> {
    let (linked, locations): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM file_link l JOIN media_file f ON f.id = l.file_id WHERE f.root_id = ?1),
                (SELECT count(*) FROM series_location WHERE root_id = ?1)",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    if linked > 0 || locations > 0 {
        return Err(LibraryError::Conflict(format!(
            "This folder holds {linked} linked files and {locations} series folders. \
             Move or unlink them first; removing it would lose those matches."
        )));
    }
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query("DELETE FROM match_candidate WHERE root_id = ?1 OR file_id IN (SELECT id FROM media_file WHERE root_id = ?1)")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM media_file WHERE root_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let done = sqlx::query("DELETE FROM library_root WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(LibraryError::NotFound);
    }
    events::emit(&mut tx, events::ROOT_REMOVED, json!({ "root_id": id })).await?;
    tx.commit().await?;
    Ok(())
}

// ── Placement example ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PolicyPlacement {
    /// `managed`, `adaptive` or `read_only`.
    pub policy: String,
    #[serde(flatten)]
    pub placement: Placement,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlacementExample {
    pub series_title: String,
    /// e.g. `S02E01`.
    pub episode_label: String,
    pub episode_title: String,
    /// The name the file arrives with.
    pub filename: String,
    pub root_path: String,
    /// The series' stored folder on that root.
    pub location: String,
    pub outcomes: Vec<PolicyPlacement>,
}

#[derive(sqlx::FromRow)]
struct ExampleRow {
    series_id: i64,
    series: String,
    year: Option<i64>,
    location: String,
    root_id: i64,
    episode_id: i64,
    episode_title: String,
}

/// "Where does a new file go?": the next episode a series in this library doesn't
/// have, placed under each write policy on the root holding the series' folder.
pub async fn placement_example(
    pool: &SqlitePool,
    library_id: i64,
) -> Result<Option<PlacementExample>, LibraryError> {
    let library = get(pool, library_id).await?;
    let kind = kind_of(&library.kind);
    let candidate: Option<ExampleRow> = sqlx::query_as(
        "SELECT s.id AS series_id, s.title AS series, s.year, sl.path AS location, sl.root_id,
                e.id AS episode_id, e.title AS episode_title
         FROM series_location sl
         JOIN item s ON s.id = sl.series_item_id
         JOIN ordering o ON o.series_id = s.id AND o.is_default
         JOIN ordering_entry oe ON oe.ordering_id = o.id
         JOIN item e ON e.id = oe.item_id
         WHERE sl.library_id = ? AND sl.is_primary
           AND NOT EXISTS (SELECT 1 FROM file_link l JOIN media_file f ON f.id = l.file_id
                           WHERE l.item_id = e.id AND f.status = 'present')
         ORDER BY e.airs_at IS NULL, e.airs_at, oe.position
         LIMIT 1",
    )
    .bind(library_id)
    .fetch_optional(pool)
    .await?;
    let Some(ExampleRow {
        series_id,
        series,
        year,
        location,
        root_id,
        episode_id,
        episode_title,
    }) = candidate
    else {
        return Ok(None);
    };
    let (season, number): (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT os.number, oe.episode_number FROM ordering_entry oe
         JOIN ordering o ON o.id = oe.ordering_id AND o.is_default AND o.series_id = ?
         LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
         WHERE oe.item_id = ? LIMIT 1",
    )
    .bind(series_id)
    .bind(episode_id)
    .fetch_one(pool)
    .await?;
    let root = library
        .roots
        .iter()
        .find(|r| r.id == root_id)
        .ok_or(LibraryError::NotFound)?;
    let template =
        Template::parse(&root.layout_template, kind).map_err(|e| LibraryError::Invalid(e.0))?;

    // A folder already holding this season's files, for adaptive placement.
    let files: Vec<String> = sqlx::query_scalar(
        "SELECT f.relative_path FROM media_file f
         JOIN file_link l ON l.file_id = f.id JOIN item e ON e.id = l.item_id
         WHERE e.parent_id = ? AND f.root_id = ? AND f.status = 'present'",
    )
    .bind(series_id)
    .bind(root_id)
    .fetch_all(pool)
    .await?;
    let sibling = files.iter().find_map(|path| {
        let g = layout::group(&template, path)?;
        (g.hints.season == season && season.is_some())
            .then(|| path.rsplit_once('/').map(|(dir, _)| dir.to_string()))?
    });

    let label = match (season, number) {
        (Some(s), Some(e)) => format!("S{s:02}E{e:02}"),
        (None, Some(e)) => format!("E{e:02}"),
        _ => String::new(),
    };
    let filename = format!(
        "{}.{label}.1080p.WEB-DL.mkv",
        series.split_whitespace().collect::<Vec<_>>().join(".")
    );
    let mut values = HashMap::from([("series", series.clone()), ("title", episode_title.clone())]);
    if let Some(y) = year {
        values.insert("year", y.to_string());
    }
    if let Some(s) = season {
        values.insert("season", s.to_string());
    }
    if let Some(e) = number {
        values.insert("episode", e.to_string());
        values.insert("absolute", e.to_string());
    }
    values.insert("resolution", "1080p".into());
    let incoming = Incoming {
        filename: &filename,
        values,
    };

    let mut outcomes = Vec::new();
    for policy in [
        WritePolicy::Adaptive,
        WritePolicy::Managed,
        WritePolicy::ReadOnly,
    ] {
        let placement = layout::place(
            policy,
            &template,
            Some(&location),
            sibling.as_deref(),
            &incoming,
        )
        .unwrap_or_else(|e| Placement {
            path: None,
            note: format!("The template can't name this file: {}", e.0),
        });
        outcomes.push(PolicyPlacement {
            policy: policy.as_str().into(),
            placement,
        });
    }
    Ok(Some(PlacementExample {
        series_title: series,
        episode_label: label,
        episode_title,
        filename,
        root_path: root.path.clone(),
        location,
        outcomes,
    }))
}

// ── Folder browsing, for picking a root ────────────────────────────────────
