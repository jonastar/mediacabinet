//! What external tools (downloaders, disc rippers) are doing to get an item.
//! Cabinet doesn't fetch anything itself: tools report here, and the server
//! shows it and counts it (docs/media-states.md).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use crate::events;
use crate::wanted::WantedError;

/// How long a finished row stays, to see what a tool did.
const KEEP_COMPLETE: i64 = 86400;
/// How long a row stays after its tool stopped reporting.
const KEEP_STALE: i64 = 7 * 86400;

/// Where a tool is with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum AcquisitionState {
    /// Waiting its turn, or searching.
    Queued,
    /// Downloading, ripping, recording.
    Active,
    /// Moving the finished file into place.
    Importing,
    /// Done. Kept for a day, to see what happened.
    Complete,
    /// The tool gave up; the item is still wanted.
    Failed,
}

impl AcquisitionState {
    /// A tool is still working on it.
    pub fn in_progress(self) -> bool {
        matches!(
            self,
            AcquisitionState::Queued | AcquisitionState::Active | AcquisitionState::Importing
        )
    }
}

/// SQL for "a tool is working on item `{item}` now", given `?` = now.
macro_rules! in_progress_sql {
    ($item:literal) => {
        concat!(
            "EXISTS (SELECT 1 FROM acquisition x WHERE x.item_id = ",
            $item,
            " AND x.expires_at > ? AND x.state IN ('queued', 'active', 'importing'))"
        )
    };
}
pub(crate) use in_progress_sql;

/// One tool's report on an item.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Acquisition {
    pub source: String,
    pub state: AcquisitionState,
    /// The tool's own words, shown in place of the state's name.
    pub message: Option<String>,
    #[schema(value_type = Option<Object>)]
    pub detail: Option<serde_json::Value>,
    pub updated_at: i64,
    pub expires_at: i64,
    /// Past its expiry: the tool stopped reporting.
    pub stale: bool,
}

#[derive(sqlx::FromRow)]
struct Row {
    item_id: i64,
    source: String,
    state: AcquisitionState,
    message: Option<String>,
    detail: Option<String>,
    updated_at: i64,
    expires_at: i64,
}

impl Row {
    fn into_acquisition(self, now: i64) -> Acquisition {
        Acquisition {
            source: self.source,
            state: self.state,
            message: self.message,
            detail: self.detail.and_then(|d| serde_json::from_str(&d).ok()),
            updated_at: self.updated_at,
            expires_at: self.expires_at,
            stale: self.expires_at <= now,
        }
    }
}

const COLUMNS: &str =
    "a.item_id, a.source, a.state, a.message, a.detail, a.updated_at, a.expires_at";

/// An item's acquisitions, newest first.
pub async fn for_item(
    executor: impl sqlx::SqliteExecutor<'_>,
    item: i64,
    now: i64,
) -> Result<Vec<Acquisition>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM acquisition a WHERE a.item_id = ? ORDER BY a.updated_at DESC"
    )))
    .bind(item)
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|r| r.into_acquisition(now)).collect())
}

/// The acquisitions of a series' episodes, by episode, newest first.
pub async fn for_episodes(
    conn: &mut SqliteConnection,
    series: i64,
    now: i64,
) -> Result<HashMap<i64, Vec<Acquisition>>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM acquisition a JOIN item e ON e.id = a.item_id
         WHERE e.parent_id = ? ORDER BY a.updated_at DESC"
    )))
    .bind(series)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<i64, Vec<Acquisition>> = HashMap::new();
    for row in rows {
        out.entry(row.item_id)
            .or_default()
            .push(row.into_acquisition(now));
    }
    Ok(out)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AcquisitionUpdate {
    pub state: AcquisitionState,
    /// The tool's own words, like "Ripping disc 2"; without it the state's name is shown.
    pub message: Option<String>,
    /// JSON detail, e.g. `{"progress": 0.4, "eta_seconds": 540}`.
    #[schema(value_type = Option<Object>)]
    pub detail: Option<serde_json::Value>,
    /// Seconds until it counts as stale. Default one hour, at most a week.
    pub expires_in_seconds: Option<i64>,
}

/// Sets a tool's report on an item. Reports expire so a crashed tool can't
/// leave "downloading" forever.
pub async fn set(
    pool: &SqlitePool,
    item: i64,
    source: &str,
    update: &AcquisitionUpdate,
) -> Result<(), WantedError> {
    let source = source.trim();
    if source.is_empty() {
        return Err(WantedError::Invalid("A source is required.".into()));
    }
    let message = update
        .message
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty());
    let ttl = update
        .expires_in_seconds
        .unwrap_or(3600)
        .clamp(60, 7 * 86400);
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM item WHERE id = ?)")
        .bind(item)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(WantedError::NotFound);
    }
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query(
        "INSERT INTO acquisition (item_id, source, state, message, detail, updated_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, unixepoch(), unixepoch() + ?6)
         ON CONFLICT (item_id, source) DO UPDATE SET
             state = excluded.state, message = excluded.message, detail = excluded.detail,
             updated_at = excluded.updated_at, expires_at = excluded.expires_at",
    )
    .bind(item)
    .bind(source)
    .bind(update.state)
    .bind(message)
    .bind(update.detail.as_ref().map(|d| d.to_string()))
    .bind(ttl)
    .execute(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        events::ACQUISITION_CHANGED,
        json!({
            "item_id": item,
            "source": source,
            "state": update.state,
            "message": message,
            "detail": update.detail,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Removes a tool's report on an item.
pub async fn clear(pool: &SqlitePool, item: i64, source: &str) -> Result<(), WantedError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let done = sqlx::query("DELETE FROM acquisition WHERE item_id = ? AND source = ?")
        .bind(item)
        .bind(source)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(WantedError::NotFound);
    }
    events::emit(
        &mut tx,
        events::ACQUISITION_CHANGED,
        json!({ "item_id": item, "source": source, "state": null }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Removes finished rows after a day, and any other row a week after its
/// tool stopped reporting.
pub async fn prune(pool: &SqlitePool, now: i64) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "DELETE FROM acquisition
         WHERE (state = 'complete' AND updated_at < ?1) OR expires_at < ?2",
    )
    .bind(now - KEEP_COMPLETE)
    .bind(now - KEEP_STALE)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// Prunes once an hour in the background.
pub fn spawn_pruner(pool: SqlitePool) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if let Err(e) = prune(&pool, crate::catalog::now()).await {
                tracing::warn!(error = %e, "can't prune acquisitions");
            }
        }
    })
}
