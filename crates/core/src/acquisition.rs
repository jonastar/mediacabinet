//! What external tools (downloaders, disc rippers) are doing to get an item.
//! Cabinet doesn't fetch anything itself: tools report here, and the server
//! shows it and counts it (docs/media-states.md).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::{IntoParams, ToSchema};

use crate::catalog::EpisodeNumber;
use crate::events;
use crate::wanted::WantedError;

/// How long a finished row stays, to see what a tool did.
const KEEP_COMPLETE: i64 = 86400;
/// How long a row stays after its tool stopped reporting.
const KEEP_STALE: i64 = 7 * 86400;
/// The longest ID or title of a group.
const GROUP_TEXT_MAX: usize = 500;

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

/// Items a tool gets together, such as a season in one download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AcquisitionGroup {
    /// The tool's own, the same in the report on each of the items.
    pub id: String,
    /// Shown for all of them, like "Example Show · Season 2".
    pub title: String,
}

/// One tool's report on an item.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Acquisition {
    pub source: String,
    /// The plugin's name, when a plugin reported it.
    pub source_name: Option<String>,
    pub state: AcquisitionState,
    /// The tool's own words, shown in place of the state's name. When it
    /// failed, they say why, and only admins get them.
    pub message: Option<String>,
    #[schema(value_type = Option<Object>)]
    pub detail: Option<serde_json::Value>,
    pub group: Option<AcquisitionGroup>,
    pub updated_at: i64,
    pub expires_at: i64,
    /// Past its expiry: the tool stopped reporting.
    pub stale: bool,
}

#[derive(sqlx::FromRow)]
struct Row {
    item_id: i64,
    source: String,
    source_name: Option<String>,
    state: AcquisitionState,
    message: Option<String>,
    detail: Option<String>,
    group_id: Option<String>,
    group_title: Option<String>,
    updated_at: i64,
    expires_at: i64,
}

impl Row {
    fn into_acquisition(self, now: i64) -> Acquisition {
        Acquisition {
            source: self.source,
            source_name: self.source_name,
            state: self.state,
            message: self.message,
            detail: self.detail.and_then(|d| serde_json::from_str(&d).ok()),
            group: self
                .group_id
                .zip(self.group_title)
                .map(|(id, title)| AcquisitionGroup { id, title }),
            updated_at: self.updated_at,
            expires_at: self.expires_at,
            stale: self.expires_at <= now,
        }
    }
}

const COLUMNS: &str =
    "a.item_id, a.source, a.state, a.message, a.detail, a.group_id, a.group_title,
     a.updated_at, a.expires_at,
     (SELECT p.name FROM plugin p WHERE a.source = 'plugin:' || p.id) AS source_name";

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

#[derive(Debug, Default, Deserialize, IntoParams)]
pub struct AcquisitionsPaging {
    /// At most 1000; 100 by default.
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// A tool's report, and what it's about.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ItemAcquisition {
    pub item_id: i64,
    pub library_id: i64,
    /// `episode`, `movie` or `series`.
    pub kind: String,
    pub title: String,
    pub series_id: Option<i64>,
    pub series_title: Option<String>,
    /// Number in the series' default ordering.
    pub number: Option<EpisodeNumber>,
    pub acquisition: Acquisition,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AcquisitionsPage {
    pub items: Vec<ItemAcquisition>,
    pub total: i64,
    /// The groups `items` are in, counting those on other pages.
    pub groups: Vec<AcquisitionGroupCounts>,
}

/// How far a tool is with a group.
#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct AcquisitionGroupCounts {
    pub source: String,
    pub id: String,
    pub title: String,
    pub total: i64,
    pub complete: i64,
    /// Failed, or went quiet.
    pub failed: i64,
}

#[derive(sqlx::FromRow)]
struct ItemRow {
    library_id: i64,
    kind: String,
    title: String,
    series_id: Option<i64>,
    series_title: Option<String>,
    season: Option<i64>,
    number: Option<i64>,
    #[sqlx(flatten)]
    report: Row,
}

/// Every report, whether the item is wanted or not. First what's in progress, by
/// title so that rows stay put; then what failed or went quiet, and what's
/// done, newest first. A group stays together, by its least finished item.
pub async fn list(
    pool: &SqlitePool,
    paging: &AcquisitionsPaging,
    now: i64,
) -> Result<AcquisitionsPage, sqlx::Error> {
    let total = sqlx::query_scalar(
        "SELECT count(*) FROM acquisition a JOIN item i ON i.id = a.item_id
         JOIN library l ON l.id = i.library_id",
    )
    .fetch_one(pool)
    .await?;
    let rows: Vec<ItemRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH report AS (
             SELECT {COLUMNS}, CASE
                 WHEN a.state = 'complete' THEN 2
                 WHEN a.state = 'failed' OR a.expires_at <= ?1 THEN 1
                 ELSE 0 END AS place
             FROM acquisition a
         ),
         placed AS (
             SELECT r.*, min(place) OVER w AS group_place, max(updated_at) OVER w AS group_at
             FROM report r
             WINDOW w AS (PARTITION BY source, group_id,
                          CASE WHEN group_id IS NULL THEN item_id END)
         )
         SELECT r.*, i.library_id, i.kind, i.title, s.id AS series_id, s.title AS series_title,
                os.number AS season, oe.episode_number AS number
         FROM placed r
         JOIN item i ON i.id = r.item_id
         JOIN library l ON l.id = i.library_id
         LEFT JOIN item s ON s.id = i.parent_id
         LEFT JOIN ordering o ON o.series_id = s.id AND o.is_default
         LEFT JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = i.id
         LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
         GROUP BY r.item_id, r.source
         ORDER BY r.group_place,
                  CASE WHEN r.group_place = 0 THEN coalesce(s.title, i.title) END COLLATE NOCASE,
                  CASE WHEN r.group_place > 0 THEN r.group_at END DESC,
                  r.group_id,
                  oe.position,
                  r.item_id, r.source
         LIMIT ?2 OFFSET ?3"
    )))
    .bind(now)
    .bind(paging.limit.unwrap_or(100).clamp(1, 1000))
    .bind(paging.offset.unwrap_or(0).max(0))
    .fetch_all(pool)
    .await?;
    let items: Vec<ItemAcquisition> = rows
        .into_iter()
        .map(|r| ItemAcquisition {
            item_id: r.report.item_id,
            library_id: r.library_id,
            kind: r.kind,
            title: r.title,
            series_id: r.series_id,
            series_title: r.series_title,
            number: EpisodeNumber::from_parts(r.season, r.number),
            acquisition: r.report.into_acquisition(now),
        })
        .collect();
    let mut groups: Vec<AcquisitionGroupCounts> = sqlx::query_as(
        "SELECT source, group_id AS id, max(group_title) AS title, count(*) AS total,
                sum(state = 'complete') AS complete,
                sum(state = 'failed' OR (state <> 'complete' AND expires_at <= ?)) AS failed
         FROM acquisition WHERE group_id IS NOT NULL GROUP BY source, group_id",
    )
    .bind(now)
    .fetch_all(pool)
    .await?;
    groups.retain(|g| {
        items.iter().any(|i| {
            let a = &i.acquisition;
            a.source == g.source && a.group.as_ref().is_some_and(|own| own.id == g.id)
        })
    });
    Ok(AcquisitionsPage {
        items,
        total,
        groups,
    })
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
    /// What it's got together with. Like the rest, it has to be in each report.
    #[serde(default)]
    pub group: Option<AcquisitionGroup>,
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
    if let Some(group) = &update.group
        && [&group.id, &group.title]
            .iter()
            .any(|t| t.trim().is_empty() || t.chars().count() > GROUP_TEXT_MAX)
    {
        return Err(WantedError::Invalid(format!(
            "A group needs an id and a title, of up to {GROUP_TEXT_MAX} characters."
        )));
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM item WHERE id = ?)")
        .bind(item)
        .fetch_one(pool)
        .await?;
    if !exists {
        return Err(WantedError::NotFound);
    }
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query(
        "INSERT INTO acquisition (item_id, source, state, message, detail, updated_at, expires_at,
                                  group_id, group_title)
         VALUES (?1, ?2, ?3, ?4, ?5, unixepoch(), unixepoch() + ?6, ?7, ?8)
         ON CONFLICT (item_id, source) DO UPDATE SET
             state = excluded.state, message = excluded.message, detail = excluded.detail,
             updated_at = excluded.updated_at, expires_at = excluded.expires_at,
             group_id = excluded.group_id, group_title = excluded.group_title",
    )
    .bind(item)
    .bind(source)
    .bind(update.state)
    .bind(message)
    .bind(update.detail.as_ref().map(|d| d.to_string()))
    .bind(ttl)
    .bind(update.group.as_ref().map(|g| &g.id))
    .bind(update.group.as_ref().map(|g| g.title.trim()))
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
/// tool stopped reporting. What's finished of a group stays while the tool is
/// working on the rest, so that the group's count is right.
pub async fn prune(pool: &SqlitePool, now: i64) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "DELETE FROM acquisition
         WHERE ((state = 'complete' AND updated_at < ?1) OR expires_at < ?2)
           AND NOT EXISTS (SELECT 1 FROM acquisition x
                           WHERE x.source = acquisition.source AND x.group_id = acquisition.group_id
                             AND x.expires_at > ?3 AND x.state IN ('queued', 'active', 'importing'))",
    )
    .bind(now - KEEP_COMPLETE)
    .bind(now - KEEP_STALE)
    .bind(now)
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
