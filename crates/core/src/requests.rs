//! Titles people ask for, and an admin's decision (docs/media-states.md,
//! Requests). Approving adds the title if needed and monitors what was asked
//! for, so it reaches Wanted the way everything else does.

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use crate::events;
use crate::items::{ItemError, library_for, set_added_profile};
use crate::metadata::import::{import_movie, import_series};
use crate::metadata::{MetadataError, Provider};
use crate::wanted::{self, MonitorMode};

/// The longest note or reason kept, in characters.
const NOTE_MAX: usize = 2000;
/// The longest title of a plain text request, in characters.
const TITLE_MAX: usize = 200;
/// How many requests a list returns.
const LIST_LIMIT: i64 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum RequestKind {
    Series,
    Movie,
    /// Something for a folder library, in the asker's own words.
    Other,
}

impl RequestKind {
    fn as_str(self) -> &'static str {
        match self {
            RequestKind::Series => "series",
            RequestKind::Movie => "movie",
            RequestKind::Other => "other",
        }
    }
}

/// How much of a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum RequestScope {
    /// Every episode but specials.
    All,
    /// Episodes that air from now on.
    Future,
    /// One season.
    Season,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum RequestState {
    Pending,
    /// Approved, and not all here yet.
    Approved,
    /// Approved, and everything asked for is here. Computed, except for plain text.
    Available,
    Declined,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct NewRequest {
    pub kind: RequestKind,
    /// The metadata provider's ID, from a search. Not for `other`.
    pub provider_id: Option<String>,
    /// What it is, for `other`.
    pub title: Option<String>,
    /// Required for a series; left out for a movie.
    pub scope: Option<RequestScope>,
    /// The season's number, with the scope `season`.
    pub season: Option<i64>,
    /// Posted as a comment, which everyone can read.
    pub note: Option<String>,
    /// The library it was asked for from, suggested to the admin. Required for
    /// `other`: a folder library.
    pub library_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct RequestComment {
    pub id: i64,
    /// None when they've been removed, or asked for it and the viewer isn't an admin.
    pub author: Option<String>,
    /// The author is an admin.
    pub admin: bool,
    /// The author is the one who asked.
    pub asker: bool,
    /// The viewer wrote it.
    pub mine: bool,
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RequestThread {
    pub request: TitleRequest,
    pub comments: Vec<RequestComment>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TitleRequest {
    pub id: i64,
    pub kind: RequestKind,
    pub provider_id: Option<String>,
    pub title: String,
    pub year: Option<i64>,
    pub scope: Option<RequestScope>,
    pub season: Option<i64>,
    pub state: RequestState,
    pub created_at: i64,
    pub decided_at: Option<i64>,
    pub decided_by: Option<String>,
    pub decline_reason: Option<String>,
    /// The title in a library, if it's in one.
    pub item_id: Option<i64>,
    pub library_id: Option<i64>,
    /// The library it was asked for from.
    pub asked_library_id: Option<i64>,
    /// How many of the movie or episodes asked for are here, of `total`.
    pub present: i64,
    pub total: i64,
    /// Who asked first, of those who still want it. Only admins and themselves see it.
    pub requested_by: Option<String>,
    /// The viewer is the one who asked.
    pub mine: bool,
    /// How many people want it, whoever asked included.
    pub votes: i64,
    /// The viewer is one of them.
    pub voted: bool,
    pub comments: i64,
}

/// A title from the metadata provider, with what this server knows about it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RequestableTitle {
    pub kind: RequestKind,
    pub provider_id: String,
    pub title: String,
    pub year: Option<i64>,
    /// When a movie is released, or a series starts. Null if there's no date yet.
    pub released_at: Option<i64>,
    pub overview: Option<String>,
    /// The title in a library, if it's in one.
    pub item_id: Option<i64>,
    pub library_id: Option<i64>,
    /// A movie that can be watched already.
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RequestableSeason {
    pub number: i64,
    pub title: Option<String>,
    pub episodes: i64,
}

fn provider_error(err: MetadataError) -> ItemError {
    match err {
        MetadataError::NotFound => ItemError::NotFound,
        e => ItemError::Provider(e.to_string()),
    }
}

fn trimmed(text: Option<&str>) -> Option<String> {
    text.map(|t| t.trim().chars().take(NOTE_MAX).collect::<String>())
        .filter(|t| !t.is_empty())
}

/// Whether a library is a folder library. It holds whatever is on disk, so a
/// title approved for one has no item, isn't monitored, and is marked by hand.
async fn is_folder_library(pool: &SqlitePool, library: Option<i64>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM library WHERE id = ? AND kind = 'folders')")
        .bind(library)
        .fetch_one(pool)
        .await
}

/// The title in a library: its item and library. If it's in several, the one in
/// `prefer`, else the first.
async fn in_library(
    conn: &mut SqliteConnection,
    provider: &str,
    kind: RequestKind,
    provider_id: &str,
    prefer: Option<i64>,
) -> Result<Option<(i64, i64)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT i.id, i.library_id FROM item i JOIN external_id x ON x.item_id = i.id
         WHERE x.provider = ? AND x.value = ? AND i.kind = ? ORDER BY i.library_id IS ? DESC, i.id LIMIT 1",
    )
    .bind(provider)
    .bind(provider_id)
    .bind(kind)
    .bind(prefer)
    .fetch_optional(conn)
    .await
}

async fn is_admin(conn: &mut SqliteConnection, user: Option<i64>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM app_user WHERE id = ? AND role = 'admin')")
        .bind(user)
        .fetch_one(conn)
        .await
}

async fn is_present(conn: &mut SqliteConnection, item: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM item_state WHERE item_id = ? AND presence = 'present')",
    )
    .bind(item)
    .fetch_one(conn)
    .await
}

/// Movies and series matching `query` at the provider, or only one `kind`. A title
/// in several libraries is shown as in `library` if it's there.
pub async fn search(
    pool: &SqlitePool,
    provider: &Provider,
    query: &str,
    kind: Option<RequestKind>,
    library: Option<i64>,
) -> Result<Vec<RequestableTitle>, ItemError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let (series, movies) = tokio::try_join!(
        async {
            if kind.is_some_and(|k| k != RequestKind::Series) {
                return Ok(Vec::new());
            }
            provider.search_series(query, None).await
        },
        async {
            if kind.is_some_and(|k| k != RequestKind::Movie) {
                return Ok(Vec::new());
            }
            provider.search_movies(query, None).await
        }
    )
    .map_err(provider_error)?;
    let mut conn = pool.acquire().await?;
    let mut out = Vec::new();
    let found = (series.into_iter().map(|r| (RequestKind::Series, r)))
        .chain(movies.into_iter().map(|r| (RequestKind::Movie, r)));
    for (kind, r) in found {
        let item = in_library(&mut conn, provider.name(), kind, &r.id, library).await?;
        let available = match item {
            Some((id, _)) if kind == RequestKind::Movie => is_present(&mut conn, id).await?,
            _ => false,
        };
        out.push(RequestableTitle {
            kind,
            provider_id: r.id,
            title: r.title,
            year: r.year,
            released_at: r.released_at,
            overview: r.overview,
            item_id: item.map(|i| i.0),
            library_id: item.map(|i| i.1),
            available,
        });
    }
    Ok(out)
}

/// The seasons of a series that can be asked for, at the provider.
pub async fn seasons(
    provider: &Provider,
    provider_id: &str,
) -> Result<Vec<RequestableSeason>, ItemError> {
    let data = provider.series(provider_id).await.map_err(provider_error)?;
    let mut numbers: Vec<i64> = data.episodes.iter().map(|e| e.season).collect();
    numbers.sort_unstable();
    numbers.dedup();
    Ok(numbers
        .into_iter()
        .map(|number| RequestableSeason {
            number,
            title: data
                .seasons
                .iter()
                .find(|s| s.number == number)
                .and_then(|s| s.title.clone()),
            episodes: data.episodes.iter().filter(|e| e.season == number).count() as i64,
        })
        .collect())
}

/// What's asked for, checked and with the title as the provider has it.
struct Asked {
    provider: Option<String>,
    provider_id: Option<String>,
    title: String,
    year: Option<i64>,
}

async fn look_up(
    pool: &SqlitePool,
    provider: &Provider,
    new: &NewRequest,
) -> Result<Asked, ItemError> {
    let valid = match new.kind {
        RequestKind::Movie | RequestKind::Other => new.scope.is_none() && new.season.is_none(),
        RequestKind::Series => {
            new.scope.is_some() && (new.scope == Some(RequestScope::Season)) == new.season.is_some()
        }
    };
    if !valid {
        return Err(ItemError::Invalid(
            "Say how much of the series you want; nothing else has seasons.".into(),
        ));
    }
    if new.kind == RequestKind::Other {
        let title: String = new.title.as_deref().unwrap_or_default().trim().into();
        if title.is_empty() || title.chars().count() > TITLE_MAX {
            return Err(ItemError::Invalid(format!(
                "Say what you're looking for, in at most {TITLE_MAX} characters."
            )));
        }
        if !is_folder_library(pool, new.library_id).await? {
            return Err(ItemError::Invalid(
                "Only a folder library takes requests in your own words.".into(),
            ));
        }
        return Ok(Asked {
            provider: None,
            provider_id: None,
            title,
            year: None,
        });
    }
    if new.library_id.is_some() && !is_folder_library(pool, new.library_id).await? {
        library_for(pool, new.kind.as_str(), new.library_id).await?;
    }
    let id = new
        .provider_id
        .as_deref()
        .ok_or_else(|| ItemError::Invalid("provider_id is missing.".into()))?;
    let (title, year) = if new.kind == RequestKind::Movie {
        let data = provider.movie(id).await.map_err(provider_error)?;
        (data.title, data.year)
    } else {
        let data = provider.series(id).await.map_err(provider_error)?;
        if let Some(season) = new.season
            && !data.episodes.iter().any(|e| e.season == season)
        {
            return Err(ItemError::Invalid("No such season.".into()));
        }
        (data.title, data.year)
    };
    Ok(Asked {
        provider: Some(provider.name().into()),
        provider_id: Some(id.into()),
        title,
        year,
    })
}

/// Asks for a title, which is also a vote for it. If someone asked for the same
/// thing already, it's a vote for theirs. A note becomes a comment.
pub async fn create(
    pool: &SqlitePool,
    provider: &Provider,
    user: i64,
    new: &NewRequest,
) -> Result<TitleRequest, ItemError> {
    let asked = look_up(pool, provider, new).await?;
    let mut tx = crate::db::begin_write(pool).await?;
    if new.kind == RequestKind::Movie
        && let (Some(name), Some(id)) = (&asked.provider, &asked.provider_id)
        && let Some((item, _)) = in_library(&mut tx, name, new.kind, id, None).await?
        && is_present(&mut tx, item).await?
    {
        return Err(ItemError::Invalid(format!(
            "{} is already here.",
            asked.title
        )));
    }
    // Plain text has no provider, so it never equals another.
    let open: Option<(i64, RequestState, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT id, state, coalesce(item_id, folder_library_id), ready_at FROM title_request
         WHERE provider = ? AND kind = ? AND provider_id = ? AND scope IS ? AND season IS ?
           AND state <> 'declined'",
    )
    .bind(&asked.provider)
    .bind(new.kind)
    .bind(&asked.provider_id)
    .bind(new.scope)
    .bind(new.season)
    .fetch_optional(&mut *tx)
    .await?;
    let id = match open {
        Some((_, _, Some(_), Some(_))) => {
            return Err(ItemError::Invalid(format!(
                "{} is already here.",
                asked.title
            )));
        }
        Some((id, state, place, _)) => {
            // Approved once, then removed from the library: it needs deciding again.
            if state == RequestState::Approved && place.is_none() {
                sqlx::query(
                    "UPDATE title_request SET state = 'pending', decided_at = NULL,
                         decided_by = NULL, ready_at = NULL, created_at = unixepoch()
                     WHERE id = ?",
                )
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            id
        }
        None => {
            sqlx::query_scalar(
                "INSERT INTO title_request (kind, provider, provider_id, title, year, scope,
                     season, asked_library_id)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
            )
            .bind(new.kind)
            .bind(&asked.provider)
            .bind(&asked.provider_id)
            .bind(&asked.title)
            .bind(asked.year)
            .bind(new.scope)
            .bind(new.season)
            .bind(new.library_id)
            .fetch_one(&mut *tx)
            .await?
        }
    };
    add_vote(&mut tx, id, user).await?;
    if let Some(note) = trimmed(new.note.as_deref()) {
        add_comment(&mut tx, id, user, &note).await?;
    }
    let kind = if open.is_some() {
        events::REQUEST_VOTED
    } else {
        events::REQUEST_CREATED
    };
    events::emit(
        &mut tx,
        kind,
        json!({ "request_id": id, "by": user, "kind": new.kind.as_str(), "title": asked.title }),
    )
    .await?;
    tx.commit().await?;
    get(pool, id, Some(user)).await
}

async fn add_vote(conn: &mut SqliteConnection, id: i64, user: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO title_request_vote (request_id, user_id) VALUES (?, ?)
         ON CONFLICT (request_id, user_id) DO NOTHING",
    )
    .bind(id)
    .bind(user)
    .execute(conn)
    .await?;
    Ok(())
}

/// Votes for a request that's waiting for a decision. Voting twice changes nothing.
pub async fn vote(pool: &SqlitePool, id: i64, user: i64) -> Result<TitleRequest, ItemError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let row = pending(&mut tx, id).await?;
    add_vote(&mut tx, id, user).await?;
    events::emit(
        &mut tx,
        events::REQUEST_VOTED,
        json!({ "request_id": id, "by": user, "title": row.title }),
    )
    .await?;
    tx.commit().await?;
    get(pool, id, Some(user)).await
}

/// Takes back a vote. The request goes with the last one; if whoever asked takes
/// theirs back, it stays for the others.
pub async fn withdraw(pool: &SqlitePool, id: i64, user: i64) -> Result<(), ItemError> {
    let mut tx = crate::db::begin_write(pool).await?;
    pending(&mut tx, id).await?;
    let removed =
        sqlx::query("DELETE FROM title_request_vote WHERE request_id = ? AND user_id = ?")
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await?;
    if removed.rows_affected() == 0 {
        return Err(ItemError::NotFound);
    }
    sqlx::query(
        "DELETE FROM title_request WHERE id = ?1
           AND NOT EXISTS (SELECT 1 FROM title_request_vote WHERE request_id = ?1)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        events::REQUEST_WITHDRAWN,
        json!({ "request_id": id, "by": user }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn add_comment(
    conn: &mut SqliteConnection,
    id: i64,
    user: i64,
    text: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO title_request_comment (request_id, user_id, text, asker)
         VALUES (?1, ?2, ?3, coalesce(?2 = (
             SELECT user_id FROM title_request_vote WHERE request_id = ?1 ORDER BY id LIMIT 1), 0))",
    )
    .bind(id)
    .bind(user)
    .bind(text)
    .execute(conn)
    .await?;
    Ok(())
}

/// Says something about a request, whatever its state.
pub async fn comment(pool: &SqlitePool, id: i64, user: i64, text: &str) -> Result<(), ItemError> {
    let text =
        trimmed(Some(text)).ok_or_else(|| ItemError::Invalid("Write something first.".into()))?;
    let mut tx = crate::db::begin_write(pool).await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM title_request WHERE id = ?)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if !exists {
        return Err(ItemError::NotFound);
    }
    add_comment(&mut tx, id, user, &text).await?;
    events::emit(
        &mut tx,
        events::REQUEST_COMMENTED,
        json!({ "request_id": id, "by": user }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Removes a comment: one's own, or anyone's for an admin.
pub async fn delete_comment(
    pool: &SqlitePool,
    id: i64,
    comment: i64,
    user: i64,
) -> Result<(), ItemError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let removed = sqlx::query(
        "DELETE FROM title_request_comment WHERE id = ?1 AND request_id = ?2
           AND (user_id = ?3
                OR EXISTS (SELECT 1 FROM app_user WHERE id = ?3 AND role = 'admin'))",
    )
    .bind(comment)
    .bind(id)
    .bind(user)
    .execute(&mut *tx)
    .await?;
    if removed.rows_affected() == 0 {
        return Err(ItemError::NotFound);
    }
    events::emit(
        &mut tx,
        events::REQUEST_COMMENTED,
        json!({ "request_id": id, "by": user }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// One request with its comments, the oldest first.
pub async fn thread(pool: &SqlitePool, id: i64, user: i64) -> Result<RequestThread, ItemError> {
    let request = get(pool, id, Some(user)).await?;
    let names_askers = is_admin(&mut *pool.acquire().await?, Some(user)).await?;
    let comments = sqlx::query_as(
        "SELECT c.id, CASE WHEN c.shown THEN u.name END AS author,
                coalesce(c.shown AND u.role = 'admin', 0) AS admin,
                coalesce(c.user_id = ?1, 0) AS mine, c.asker, c.text, c.created_at
         FROM (SELECT *, asker = 0 OR user_id IS ?1 OR ?3 AS shown
               FROM title_request_comment WHERE request_id = ?2) c
         LEFT JOIN app_user u ON u.id = c.user_id
         ORDER BY c.id",
    )
    .bind(user)
    .bind(id)
    .bind(names_askers)
    .fetch_all(pool)
    .await?;
    Ok(RequestThread { request, comments })
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    kind: RequestKind,
    provider: Option<String>,
    provider_id: Option<String>,
    title: String,
    year: Option<i64>,
    scope: Option<RequestScope>,
    season: Option<i64>,
    state: RequestState,
    item_id: Option<i64>,
    created_at: i64,
    decided_at: Option<i64>,
    decided_by: Option<String>,
    decline_reason: Option<String>,
    asked_library_id: Option<i64>,
    folder_library_id: Option<i64>,
    ready_at: Option<i64>,
}

const ROWS: &str = "SELECT r.id, r.kind, r.provider, r.provider_id, r.title, r.year, r.scope,
        r.season, r.state, r.item_id, r.created_at, r.decided_at, u.name AS decided_by,
        r.decline_reason, r.asked_library_id, r.folder_library_id, r.ready_at
     FROM title_request r LEFT JOIN app_user u ON u.id = r.decided_by";

/// (present, total) of what a request asks for. A season counts episodes that
/// haven't aired, so it isn't available halfway; a whole series counts only what's
/// out, or a running one never would be.
async fn progress(
    conn: &mut SqliteConnection,
    row: &Row,
    item: i64,
) -> Result<(i64, i64), sqlx::Error> {
    let Some(scope) = row.scope else {
        return Ok((is_present(conn, item).await? as i64, 1));
    };
    sqlx::query_as(
        "SELECT coalesce(sum(st.presence = 'present'), 0), count(*)
         FROM item_state st JOIN item e ON e.id = st.item_id
         LEFT JOIN series s ON s.item_id = st.parent_id
         WHERE st.parent_id = ?1 AND CASE ?2
             WHEN 'season' THEN EXISTS (
                 SELECT 1 FROM ordering_entry oe
                 JOIN ordering o ON o.id = oe.ordering_id AND o.is_default
                 JOIN ordering_season os ON os.id = oe.ordering_season_id AND os.number = ?3
                 WHERE oe.item_id = e.id)
             ELSE st.release = 'released'
                 AND (?2 = 'all' OR e.airs_at >= ?4)
                 AND NOT EXISTS (
                 SELECT 1 FROM ordering_entry oe
                 JOIN ordering o ON o.id = oe.ordering_id AND o.is_default
                 JOIN ordering_season os ON os.id = oe.ordering_season_id AND os.number = 0
                 WHERE oe.item_id = e.id)
         END",
    )
    .bind(item)
    .bind(scope)
    .bind(row.season)
    .bind(row.decided_at.unwrap_or(row.created_at))
    .fetch_one(conn)
    .await
}

async fn complete(
    conn: &mut SqliteConnection,
    row: Row,
    viewer: Option<i64>,
) -> Result<TitleRequest, sqlx::Error> {
    let known: Option<(i64, i64)> = match row.item_id {
        Some(item) => {
            sqlx::query_as("SELECT id, library_id FROM item WHERE id = ?")
                .bind(item)
                .fetch_optional(&mut *conn)
                .await?
        }
        // It may be in another library too, but that's not what was asked for.
        None if row.folder_library_id.is_some() => None,
        None => match (&row.provider, &row.provider_id) {
            (Some(provider), Some(id)) => {
                in_library(&mut *conn, provider, row.kind, id, row.asked_library_id).await?
            }
            _ => None,
        },
    };
    let (present, total) = match known {
        Some((item, _)) => progress(&mut *conn, &row, item).await?,
        None => (0, 0),
    };
    // Future episodes keep coming, so that request is never finished.
    let all_here = total > 0 && present == total && row.scope != Some(RequestScope::Future);
    let state = if row.state == RequestState::Approved && (all_here || row.ready_at.is_some()) {
        RequestState::Available
    } else {
        row.state
    };
    let voters: Vec<(i64, String)> = sqlx::query_as(
        "SELECT u.id, u.name FROM title_request_vote v JOIN app_user u ON u.id = v.user_id
         WHERE v.request_id = ? ORDER BY v.id",
    )
    .bind(row.id)
    .fetch_all(&mut *conn)
    .await?;
    let comments =
        sqlx::query_scalar("SELECT count(*) FROM title_request_comment WHERE request_id = ?")
            .bind(row.id)
            .fetch_one(&mut *conn)
            .await?;
    let mine = viewer.is_some() && voters.first().map(|v| v.0) == viewer;
    let named = mine || is_admin(&mut *conn, viewer).await?;
    Ok(TitleRequest {
        id: row.id,
        kind: row.kind,
        provider_id: row.provider_id,
        title: row.title,
        year: row.year,
        scope: row.scope,
        season: row.season,
        state,
        created_at: row.created_at,
        decided_at: row.decided_at,
        decided_by: row.decided_by,
        decline_reason: row.decline_reason,
        item_id: known.map(|k| k.0),
        library_id: known.map(|k| k.1).or(row.folder_library_id),
        asked_library_id: row.asked_library_id,
        present,
        total,
        mine,
        votes: voters.len() as i64,
        voted: voters.iter().any(|v| Some(v.0) == viewer),
        requested_by: voters.into_iter().next().map(|v| v.1).filter(|_| named),
        comments,
    })
}

async fn get(pool: &SqlitePool, id: i64, viewer: Option<i64>) -> Result<TitleRequest, ItemError> {
    let mut conn = pool.acquire().await?;
    let row: Row = sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROWS} WHERE r.id = ?")))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(ItemError::NotFound)?;
    Ok(complete(&mut conn, row, viewer).await?)
}

/// Every request, as `viewer` sees them: those waiting first, by votes, then the
/// latest decided.
pub async fn list(
    pool: &SqlitePool,
    viewer: Option<i64>,
) -> Result<Vec<TitleRequest>, sqlx::Error> {
    let mut conn = pool.acquire().await?;
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ROWS} ORDER BY r.state = 'pending' DESC,
             CASE r.state WHEN 'pending' THEN (
                 SELECT count(*) FROM title_request_vote v WHERE v.request_id = r.id) END DESC,
             coalesce(r.decided_at, r.created_at) DESC, r.id DESC
         LIMIT ?"
    )))
    .bind(LIST_LIMIT)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(complete(&mut conn, row, viewer).await?);
    }
    Ok(out)
}

/// Requests waiting for a decision.
pub async fn pending_count(conn: &mut SqliteConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM title_request WHERE state = 'pending'")
        .fetch_one(conn)
        .await
}

/// Monitors what a request asks for. It only ever adds: episodes monitored
/// already stay so, though changing a series' mode sets every episode again.
async fn monitor(
    conn: &mut SqliteConnection,
    item: i64,
    scope: Option<RequestScope>,
    season: Option<i64>,
) -> Result<(), sqlx::Error> {
    let mode = match scope {
        None => {
            sqlx::query(
                "INSERT INTO monitor (item_id, monitored) VALUES (?, 1)
                 ON CONFLICT (item_id) DO UPDATE SET monitored = 1",
            )
            .bind(item)
            .execute(conn)
            .await?;
            return Ok(());
        }
        Some(RequestScope::Season) => {
            sqlx::query(
                "INSERT INTO monitor (item_id, monitored)
                 SELECT DISTINCT oe.item_id, 1 FROM ordering_entry oe
                 JOIN ordering o ON o.id = oe.ordering_id AND o.is_default AND o.series_id = ?
                 JOIN ordering_season os ON os.id = oe.ordering_season_id AND os.number = ?
                 WHERE true
                 ON CONFLICT (item_id) DO UPDATE SET monitored = 1",
            )
            .bind(item)
            .bind(season)
            .execute(conn)
            .await?;
            return Ok(());
        }
        Some(RequestScope::All) => MonitorMode::All,
        Some(RequestScope::Future) => MonitorMode::Future,
    };
    let current: Option<String> = sqlx::query_scalar("SELECT mode FROM monitor WHERE item_id = ?")
        .bind(item)
        .fetch_optional(&mut *conn)
        .await?
        .flatten();
    if current.as_deref() == Some("all") {
        return Ok(());
    }
    let monitored: Vec<i64> = sqlx::query_scalar(
        "SELECT m.item_id FROM monitor m JOIN item e ON e.id = m.item_id
         WHERE e.parent_id = ? AND m.monitored = 1",
    )
    .bind(item)
    .fetch_all(&mut *conn)
    .await?;
    wanted::set_series_mode(&mut *conn, item, mode).await?;
    for episode in monitored {
        sqlx::query("UPDATE monitor SET monitored = 1 WHERE item_id = ?")
            .bind(episode)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn pending(conn: &mut SqliteConnection, id: i64) -> Result<Row, ItemError> {
    let row: Row = sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROWS} WHERE r.id = ?")))
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(ItemError::NotFound)?;
    if row.state != RequestState::Pending {
        return Err(ItemError::Invalid(
            "That request is already decided.".into(),
        ));
    }
    Ok(row)
}

async fn decided(
    conn: &mut SqliteConnection,
    row: &Row,
    state: RequestState,
    item: Option<i64>,
    by: Option<i64>,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE title_request SET state = ?, item_id = ?, decided_at = unixepoch(),
             decided_by = ?, decline_reason = ? WHERE id = ?",
    )
    .bind(state)
    .bind(item)
    .bind(by)
    .bind(reason)
    .bind(row.id)
    .execute(&mut *conn)
    .await?;
    announce(conn, row, state, item, by, reason).await
}

async fn announce(
    conn: &mut SqliteConnection,
    row: &Row,
    state: RequestState,
    item: Option<i64>,
    by: Option<i64>,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    let requesters: Vec<i64> =
        sqlx::query_scalar("SELECT user_id FROM title_request_vote WHERE request_id = ?")
            .bind(row.id)
            .fetch_all(&mut *conn)
            .await?;
    events::emit(
        conn,
        events::REQUEST_DECIDED,
        json!({
            "request_id": row.id,
            "item_id": item,
            "title": row.title,
            "state": state,
            "reason": reason,
            "by": by,
            "voters": requesters,
        }),
    )
    .await?;
    Ok(())
}

/// Adds the title to `library` (or the default one for its kind) and monitors
/// what was asked for. The quality profile is `Some(None)` for none; left out, a new
/// title gets the library's default and one already monitored keeps its own. In a
/// folder library there's nothing to add or monitor: see [`mark_ready`].
pub async fn approve(
    pool: &SqlitePool,
    provider: &Provider,
    id: i64,
    library: Option<i64>,
    quality_profile: Option<Option<i64>>,
    by: Option<i64>,
) -> Result<TitleRequest, ItemError> {
    let row = pending(&mut *pool.acquire().await?, id).await?;
    let own_words = row.kind == RequestKind::Other;
    let folder = library.or(row.asked_library_id.filter(|_| own_words));
    let into_folder = is_folder_library(pool, folder).await?;
    if own_words && !into_folder {
        return Err(ItemError::Invalid(
            "Only a folder library takes requests in someone's own words.".into(),
        ));
    }
    let Some(provider_id) = row.provider_id.as_deref().filter(|_| !into_folder) else {
        let mut tx = crate::db::begin_write(pool).await?;
        let row = pending(&mut tx, id).await?;
        sqlx::query("UPDATE title_request SET folder_library_id = ? WHERE id = ?")
            .bind(folder)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        decided(&mut tx, &row, RequestState::Approved, None, by, None).await?;
        tx.commit().await?;
        return get(pool, id, by).await;
    };
    // Before the import, which would leave the title behind.
    let known: bool = sqlx::query_scalar(
        "SELECT ?1 IS NULL OR EXISTS (SELECT 1 FROM quality_profile WHERE id = ?1)",
    )
    .bind(quality_profile.flatten())
    .fetch_one(pool)
    .await?;
    if !known {
        return Err(ItemError::Invalid("No such quality profile.".into()));
    }
    let library = library_for(pool, row.kind.as_str(), library).await?;
    let report = if row.kind == RequestKind::Movie {
        let data = provider.movie(provider_id).await.map_err(provider_error)?;
        import_movie(pool, library, &data).await
    } else {
        let data = provider.series(provider_id).await.map_err(provider_error)?;
        import_series(pool, library, &data).await
    }
    .map_err(|e| ItemError::Invalid(e.to_string()))?;
    let mut tx = crate::db::begin_write(pool).await?;
    // Again: someone may have decided it while the provider answered.
    let row = pending(&mut tx, id).await?;
    set_added_profile(&mut tx, report.item_id, quality_profile).await?;
    monitor(&mut tx, report.item_id, row.scope, row.season).await?;
    decided(
        &mut tx,
        &row,
        RequestState::Approved,
        Some(report.item_id),
        by,
        None,
    )
    .await?;
    wanted::sync_events(&mut tx).await?;
    tx.commit().await?;
    get(pool, id, by).await
}

/// Declines a request, with a reason the people who asked can read.
pub async fn decline(
    pool: &SqlitePool,
    id: i64,
    reason: Option<&str>,
    by: Option<i64>,
) -> Result<TitleRequest, ItemError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let row = pending(&mut tx, id).await?;
    let reason = trimmed(reason);
    decided(
        &mut tx,
        &row,
        RequestState::Declined,
        None,
        by,
        reason.as_deref(),
    )
    .await?;
    tx.commit().await?;
    get(pool, id, by).await
}

/// Marks a title in a folder library as here, since nothing can tell by itself.
pub async fn mark_ready(
    pool: &SqlitePool,
    id: i64,
    by: Option<i64>,
) -> Result<TitleRequest, ItemError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let row: Row = sqlx::query_as(sqlx::AssertSqlSafe(format!("{ROWS} WHERE r.id = ?")))
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ItemError::NotFound)?;
    if row.state != RequestState::Approved
        || row.folder_library_id.is_none()
        || row.ready_at.is_some()
    {
        return Err(ItemError::Invalid(
            "Only a request approved for a folder library is marked by hand.".into(),
        ));
    }
    sqlx::query("UPDATE title_request SET ready_at = unixepoch() WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    announce(&mut tx, &row, RequestState::Available, None, by, None).await?;
    tx.commit().await?;
    get(pool, id, by).await
}

/// Approves the pending requests an item covers, after an admin added it by hand:
/// those whose whole scope is monitored. Returns how many.
pub async fn approve_covered(
    pool: &SqlitePool,
    item: i64,
    by: Option<i64>,
) -> Result<usize, sqlx::Error> {
    let mut tx = crate::db::begin_write(pool).await?;
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ROWS} JOIN item i ON i.id = ? AND i.kind = r.kind
         LEFT JOIN monitor m ON m.item_id = i.id
         WHERE r.state = 'pending'
           AND EXISTS (SELECT 1 FROM external_id x
                       WHERE x.item_id = i.id AND x.provider = r.provider
                         AND x.value = r.provider_id)
           AND CASE coalesce(r.scope, 'movie')
               WHEN 'movie' THEN m.monitored = 1
               WHEN 'all' THEN m.mode = 'all'
               WHEN 'future' THEN m.mode IN ('all', 'future')
               -- Every episode of the season.
               ELSE (SELECT count(*) > 0 AND count(*) = sum(coalesce(em.monitored, 0))
                     FROM ordering_entry oe
                     JOIN ordering o ON o.id = oe.ordering_id AND o.is_default
                         AND o.series_id = i.id
                     JOIN ordering_season os ON os.id = oe.ordering_season_id
                         AND os.number = r.season
                     LEFT JOIN monitor em ON em.item_id = oe.item_id)
           END"
    )))
    .bind(item)
    .fetch_all(&mut *tx)
    .await?;
    for row in &rows {
        decided(&mut tx, row, RequestState::Approved, Some(item), by, None).await?;
    }
    tx.commit().await?;
    Ok(rows.len())
}
