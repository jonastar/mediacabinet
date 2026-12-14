//! Wanted items, the calendar, and custom status from external tools.
//!
//! What's wanted is defined by the `item_wanted` view (see migration 0004). This
//! module lists it, and turns changes in it into `item.wanted` / `item.unwanted`
//! events by comparing with `wanted_snapshot`, the set as of the last events.

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::{IntoParams, ToSchema};

use crate::catalog::{EpisodeNumber, ExternalStatus, Presence, ReleaseState, State};
use crate::events;

#[derive(Debug, thiserror::Error)]
pub enum WantedError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// Emits `item.wanted` / `item.unwanted` for items whose wanted state changed since
/// the last call, and records the new set. Call it inside the transaction that made
/// the change, or periodically for changes time makes (episodes airing).
pub async fn sync_events(conn: &mut SqliteConnection) -> Result<(usize, usize), sqlx::Error> {
    let became: Vec<(i64, Option<i64>, String)> = sqlx::query_as(
        "SELECT item_id, parent_id, reason FROM item_wanted
         WHERE item_id NOT IN (SELECT item_id FROM wanted_snapshot) ORDER BY item_id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let stopped: Vec<i64> = sqlx::query_scalar(
        "SELECT item_id FROM wanted_snapshot
         WHERE item_id NOT IN (SELECT item_id FROM item_wanted) ORDER BY item_id",
    )
    .fetch_all(&mut *conn)
    .await?;
    for (item, series, reason) in &became {
        events::emit(
            conn,
            events::ITEM_WANTED,
            json!({ "item_id": item, "series_id": series, "reason": reason }),
        )
        .await?;
        sqlx::query("INSERT INTO wanted_snapshot (item_id) VALUES (?)")
            .bind(item)
            .execute(&mut *conn)
            .await?;
    }
    for item in &stopped {
        events::emit(conn, events::ITEM_UNWANTED, json!({ "item_id": item })).await?;
        sqlx::query("DELETE FROM wanted_snapshot WHERE item_id = ?")
            .bind(item)
            .execute(&mut *conn)
            .await?;
    }
    Ok((became.len(), stopped.len()))
}

/// `sync_events` in its own transaction.
pub async fn sync(pool: &SqlitePool) -> Result<(usize, usize), sqlx::Error> {
    let mut tx = crate::db::begin_write(pool).await?;
    let changes = sync_events(&mut tx).await?;
    tx.commit().await?;
    Ok(changes)
}

/// Syncs wanted events every `every`, for changes time makes: an episode airing
/// becomes wanted without anything else happening.
pub fn spawn_syncer(pool: SqlitePool, every: std::time::Duration) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(every);
        loop {
            tick.tick().await;
            if let Err(e) = sync(&pool).await {
                tracing::error!(error = %e, "can't sync wanted events");
            }
        }
    })
}

/// Syncs after a change, logging rather than failing it: the change itself is
/// done, and the periodic sync catches up if this one fails.
pub async fn sync_after_change(pool: &SqlitePool) {
    if let Err(e) = sync(pool).await {
        tracing::warn!(error = %e, "can't sync wanted events; the periodic sync will");
    }
}

#[derive(Debug, Default, Deserialize, IntoParams)]
pub struct WantedFilter {
    /// Only this library.
    pub library_id: Option<i64>,
    /// Only this series (its episodes).
    pub series_id: Option<i64>,
    /// `absent`, `offline` or `upgrade`.
    pub reason: Option<String>,
    /// `episode` or `movie`.
    pub kind: Option<String>,
    /// False to leave out items a tool is fetching; true for only those.
    pub in_progress: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WantedItem {
    pub item_id: i64,
    /// `episode` or `movie`.
    pub kind: String,
    pub title: String,
    pub series_id: Option<i64>,
    pub series_title: Option<String>,
    /// Number in the series' default ordering.
    pub number: Option<EpisodeNumber>,
    pub airs_at: Option<i64>,
    pub airs_time_known: bool,
    pub presence: Presence,
    pub release: ReleaseState,
    /// `absent`, `offline` or `upgrade`.
    pub reason: String,
    pub quality_profile: Option<String>,
    /// Height of the best present file (upgrades), and the cutoff it must reach.
    pub best_height: Option<i64>,
    pub cutoff_height: Option<i64>,
    /// Current external statuses (stale ones included, flagged).
    pub statuses: Vec<ExternalStatus>,
    /// Provider IDs, so acquisition tools can look the item up.
    pub external_ids: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WantedPage {
    pub items: Vec<WantedItem>,
    pub total: i64,
}

#[derive(sqlx::FromRow)]
struct WantedRow {
    item_id: i64,
    kind: String,
    title: String,
    series_id: Option<i64>,
    series_title: Option<String>,
    season: Option<i64>,
    number: Option<i64>,
    airs_at: Option<i64>,
    airs_tz: Option<String>,
    presence: String,
    release: String,
    reason: String,
    quality_profile: Option<String>,
    best_height: Option<i64>,
    cutoff_height: Option<i64>,
}

/// The library's wanted items, by series (or movie) title, then episode order.
pub async fn list(
    pool: &SqlitePool,
    filter: &WantedFilter,
    now: i64,
) -> Result<WantedPage, WantedError> {
    let limit = filter.limit.unwrap_or(100).clamp(1, 1000);
    let offset = filter.offset.unwrap_or(0).max(0);
    if let Some(r) = &filter.reason
        && !["absent", "offline", "upgrade"].contains(&r.as_str())
    {
        return Err(WantedError::Invalid(
            "reason is absent, offline or upgrade".into(),
        ));
    }
    const WHERE: &str = "
        WHERE (?1 IS NULL OR w.parent_id = ?1)
          AND (?2 IS NULL OR w.reason = ?2)
          AND (?3 IS NULL OR w.kind = ?3)
          AND (?4 IS NULL OR (SELECT library_id FROM item WHERE id = w.item_id) = ?4)
          AND (?5 IS NULL OR ?5 = EXISTS (SELECT 1 FROM item_status x WHERE x.item_id = w.item_id
               AND x.expires_at > ?6 AND x.phase IN ('queued', 'downloading', 'importing')))";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM item_wanted w {WHERE}"
    )))
    .bind(filter.series_id)
    .bind(&filter.reason)
    .bind(&filter.kind)
    .bind(filter.library_id)
    .bind(filter.in_progress)
    .bind(now)
    .fetch_one(pool)
    .await?;
    let rows: Vec<WantedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.item_id, w.kind, i.title, s.id AS series_id, s.title AS series_title,
                os.number AS season, oe.episode_number AS number, i.airs_at, i.airs_tz,
                w.presence, w.release, w.reason, qp.name AS quality_profile, w.best_height, w.cutoff_height
         FROM item_wanted w
         JOIN item i ON i.id = w.item_id
         LEFT JOIN item s ON s.id = w.parent_id
         LEFT JOIN ordering o ON o.series_id = s.id AND o.is_default
         LEFT JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = i.id
         LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
         LEFT JOIN quality_profile qp ON qp.id = w.quality_profile_id
         {WHERE}
         GROUP BY w.item_id
         ORDER BY coalesce(s.title, i.title) COLLATE NOCASE, w.parent_id, oe.position, i.airs_at
         LIMIT ?7 OFFSET ?8"
    )))
    .bind(filter.series_id)
    .bind(&filter.reason)
    .bind(&filter.kind)
    .bind(filter.library_id)
    .bind(filter.in_progress)
    .bind(now)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        items.push(WantedItem {
            statuses: crate::catalog::item_statuses(pool, r.item_id, now).await?,
            external_ids: sqlx::query_as(
                "SELECT provider, value FROM external_id WHERE item_id = ? ORDER BY is_primary DESC, provider",
            )
            .bind(r.series_id.unwrap_or(r.item_id))
            .fetch_all(pool)
            .await?,
            item_id: r.item_id,
            kind: r.kind,
            title: r.title,
            series_id: r.series_id,
            series_title: r.series_title,
            number: EpisodeNumber::from_parts(r.season, r.number),
            airs_at: r.airs_at,
            airs_time_known: r.airs_tz.is_some(),
            presence: State::parse(&r.presence, &r.release).presence,
            release: State::parse(&r.presence, &r.release).release,
            reason: r.reason,
            quality_profile: r.quality_profile,
            best_height: r.best_height,
            cutoff_height: r.cutoff_height,
        });
    }
    Ok(WantedPage { items, total })
}

// ── Calendar ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CalendarEntry {
    pub item_id: i64,
    /// `episode` or `movie`.
    pub kind: String,
    pub title: String,
    pub series_id: Option<i64>,
    pub series_title: Option<String>,
    pub number: Option<EpisodeNumber>,
    pub airs_at: i64,
    pub airs_time_known: bool,
    pub presence: Presence,
    pub release: ReleaseState,
    pub monitored: bool,
    pub wanted: bool,
}

#[derive(sqlx::FromRow)]
struct CalendarRow {
    item_id: i64,
    kind: String,
    title: String,
    series_id: Option<i64>,
    series_title: Option<String>,
    season: Option<i64>,
    number: Option<i64>,
    airs_at: i64,
    airs_tz: Option<String>,
    presence: String,
    release: String,
    monitored: bool,
    wanted: bool,
}

/// Episodes and movie releases between `from` and `to` (Unix seconds), by air time.
pub async fn calendar(
    pool: &SqlitePool,
    from: i64,
    to: i64,
) -> Result<Vec<CalendarEntry>, WantedError> {
    if to <= from || to - from > 400 * 86400 {
        return Err(WantedError::Invalid(
            "Choose a range of up to 400 days, with from before to.".into(),
        ));
    }
    let rows: Vec<CalendarRow> = sqlx::query_as(
        "SELECT i.id AS item_id, i.kind, i.title, s.id AS series_id, s.title AS series_title,
                os.number AS season, oe.episode_number AS number, i.airs_at, i.airs_tz,
                st.presence, st.release, st.monitored,
                EXISTS (SELECT 1 FROM item_wanted w WHERE w.item_id = i.id) AS wanted
             FROM item i
             JOIN item_state st ON st.item_id = i.id
             LEFT JOIN item s ON s.id = i.parent_id
             LEFT JOIN ordering o ON o.series_id = s.id AND o.is_default
             LEFT JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = i.id
             LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
             WHERE i.airs_at >= ? AND i.airs_at < ?
             GROUP BY i.id
             ORDER BY i.airs_at, s.title, oe.position",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| CalendarEntry {
            item_id: r.item_id,
            kind: r.kind,
            title: r.title,
            series_id: r.series_id,
            series_title: r.series_title,
            number: EpisodeNumber::from_parts(r.season, r.number),
            airs_at: r.airs_at,
            airs_time_known: r.airs_tz.is_some(),
            presence: State::parse(&r.presence, &r.release).presence,
            release: State::parse(&r.presence, &r.release).release,
            monitored: r.monitored,
            wanted: r.wanted,
        })
        .collect())
}

// ── Custom status ──────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, ToSchema)]
pub struct StatusUpdate {
    /// Free text shown as the label, like "Downloading 40%" or "Ripping disc 2".
    pub status: String,
    /// Where the tool is: `queued`, `downloading`, `importing` or `failed`. Left
    /// out, a status that is one of those words (or "searching", for queued)
    /// sets it; any other leaves the phase empty, and the status is only shown.
    pub phase: Option<crate::catalog::AcquisitionPhase>,
    /// JSON detail, e.g. `{"progress": 0.4, "eta_seconds": 540}`.
    #[schema(value_type = Option<Object>)]
    pub detail: Option<serde_json::Value>,
    /// Seconds until the status counts as stale. Default one hour, at most a week.
    pub expires_in_seconds: Option<i64>,
}

/// Sets an external tool's status for an item. Statuses expire so a crashed tool
/// can't leave "downloading" forever.
pub async fn set_status(
    pool: &SqlitePool,
    item: i64,
    source: &str,
    update: &StatusUpdate,
) -> Result<(), WantedError> {
    if source.trim().is_empty() || update.status.trim().is_empty() {
        return Err(WantedError::Invalid(
            "Source and status are required.".into(),
        ));
    }
    let phase = update
        .phase
        .or_else(|| crate::catalog::AcquisitionPhase::from_status(&update.status));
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
        "INSERT INTO item_status (item_id, source, status, detail, updated_at, expires_at, phase)
         VALUES (?1, ?2, ?3, ?4, unixepoch(), unixepoch() + ?5, ?6)
         ON CONFLICT (item_id, source) DO UPDATE SET
             status = excluded.status, detail = excluded.detail, phase = excluded.phase,
             updated_at = excluded.updated_at, expires_at = excluded.expires_at",
    )
    .bind(item)
    .bind(source.trim())
    .bind(update.status.trim())
    .bind(update.detail.as_ref().map(|d| d.to_string()))
    .bind(ttl)
    .bind(phase)
    .execute(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        events::STATUS_CHANGED,
        json!({ "item_id": item, "source": source, "status": update.status, "phase": phase, "detail": update.detail }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn clear_status(pool: &SqlitePool, item: i64, source: &str) -> Result<(), WantedError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let done = sqlx::query("DELETE FROM item_status WHERE item_id = ? AND source = ?")
        .bind(item)
        .bind(source)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(WantedError::NotFound);
    }
    events::emit(
        &mut tx,
        events::STATUS_CHANGED,
        json!({ "item_id": item, "source": source, "status": null }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// What a series monitors: the rule for its episodes (docs/media-states.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MonitorMode {
    /// No episodes.
    None,
    /// Every episode but specials.
    All,
    /// Episodes that haven't aired yet, or have no air date.
    Future,
}

impl MonitorMode {
    pub fn as_str(self) -> &'static str {
        match self {
            MonitorMode::None => "none",
            MonitorMode::All => "all",
            MonitorMode::Future => "future",
        }
    }

    pub fn parse(s: &str) -> Option<MonitorMode> {
        match s {
            "none" => Some(MonitorMode::None),
            "all" => Some(MonitorMode::All),
            "future" => Some(MonitorMode::Future),
            _ => None,
        }
    }
}

/// Whether episode `e` is monitored under its series' mode (`s.mode`, null for
/// none). Like the *arrs, specials (season 0 of the default ordering) never are:
/// many are minisodes and extras.
macro_rules! mode_monitors {
    () => {
        "CASE WHEN NOT EXISTS (
         SELECT 1 FROM ordering_entry oe
         JOIN ordering o ON o.id = oe.ordering_id AND o.is_default
         JOIN ordering_season os ON os.id = oe.ordering_season_id AND os.number = 0
         WHERE oe.item_id = e.id)
     THEN CASE s.mode
         WHEN 'all' THEN 1
         WHEN 'future' THEN e.airs_at IS NULL OR e.airs_at > unixepoch()
         ELSE 0
     END
     ELSE 0 END"
    };
}

/// Gives the series' episodes that have no monitor row one, from the series' mode.
/// Run after anything that adds episodes; existing rows are left alone.
pub async fn monitor_new_episodes(
    conn: &mut SqliteConnection,
    series: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(concat!(
        "INSERT INTO monitor (item_id, monitored) SELECT e.id, ",
        mode_monitors!(),
        " FROM item e LEFT JOIN monitor s ON s.item_id = e.parent_id
         WHERE e.parent_id = ?
           AND NOT EXISTS (SELECT 1 FROM monitor m WHERE m.item_id = e.id)"
    ))
    .bind(series)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Sets a series' mode. When it changes, every episode is set from it again,
/// replacing changes made to single episodes. Doesn't sync wanted events.
pub async fn set_series_mode(
    conn: &mut SqliteConnection,
    series: i64,
    mode: MonitorMode,
) -> Result<(), sqlx::Error> {
    let current: Option<String> = sqlx::query_scalar("SELECT mode FROM monitor WHERE item_id = ?")
        .bind(series)
        .fetch_optional(&mut *conn)
        .await?
        .flatten();
    let current = current.as_deref().and_then(MonitorMode::parse);
    if current == Some(mode) {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO monitor (item_id, mode) VALUES (?1, ?2)
         ON CONFLICT (item_id) DO UPDATE SET mode = ?2",
    )
    .bind(series)
    .bind(mode.as_str())
    .execute(&mut *conn)
    .await?;
    sqlx::query(concat!(
        "INSERT INTO monitor (item_id, monitored) SELECT e.id, ",
        mode_monitors!(),
        " FROM item e JOIN monitor s ON s.item_id = e.parent_id
         WHERE e.parent_id = ?
         ON CONFLICT (item_id) DO UPDATE SET monitored = excluded.monitored"
    ))
    .bind(series)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Sets a series' mode, or a series' or movie's quality profile, and for a series
/// which playlist wanted follows (None: all episodes).
pub async fn set_monitoring(
    pool: &SqlitePool,
    item: i64,
    mode: Option<MonitorMode>,
    quality_profile_id: Option<Option<i64>>,
    wanted_playlist: Option<Option<i64>>,
) -> Result<(), WantedError> {
    let kind: String = sqlx::query_scalar("SELECT kind FROM item WHERE id = ?")
        .bind(item)
        .fetch_optional(pool)
        .await?
        .ok_or(WantedError::NotFound)?;
    if mode.is_some() && kind != "series" {
        return Err(WantedError::Invalid("Only a series has a mode.".into()));
    }
    if quality_profile_id.is_some() && kind == "episode" {
        return Err(WantedError::Invalid(
            "An episode uses its series' quality profile.".into(),
        ));
    }
    let mut tx = crate::db::begin_write(pool).await?;
    if let Some(mode) = mode {
        set_series_mode(&mut tx, item, mode).await?;
    }
    if let Some(profile) = quality_profile_id {
        sqlx::query(
            "INSERT INTO monitor (item_id, quality_profile_id) VALUES (?1, ?2)
             ON CONFLICT (item_id) DO UPDATE SET quality_profile_id = ?2",
        )
        .bind(item)
        .bind(profile)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.is_foreign_key_violation() => {
                WantedError::Invalid("No such quality profile.".into())
            }
            _ => e.into(),
        })?;
    }
    if let Some(playlist) = wanted_playlist {
        if kind != "series" {
            return Err(WantedError::Invalid(
                "Only a series can follow a playlist.".into(),
            ));
        }
        if let Some(p) = playlist {
            let belongs: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM playlist pl LEFT JOIN ordering o ON o.id = pl.base_ordering_id
                 WHERE pl.id = ?1 AND (o.series_id = ?2 OR EXISTS (
                     SELECT 1 FROM playlist_entry pe JOIN item e ON e.id = pe.item_id
                     WHERE pe.playlist_id = pl.id AND e.parent_id = ?2)))",
            )
            .bind(p)
            .bind(item)
            .fetch_one(&mut *tx)
            .await?;
            if !belongs {
                return Err(WantedError::Invalid(
                    "That playlist isn't for this series.".into(),
                ));
            }
        }
        sqlx::query("UPDATE series SET wanted_playlist_id = ? WHERE item_id = ?")
            .bind(playlist)
            .bind(item)
            .execute(&mut *tx)
            .await?;
    }
    sync_events(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}
