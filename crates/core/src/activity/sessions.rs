//! Play sessions: from the first progress report for an item until the player is
//! closed, the item is finished, or reports stop for [`QUIET_AFTER`]. A session that played for
//! [`MIN_SECONDS`] or reached the end becomes a `watched` or `stopped_watching`
//! entry; sampling and skipping around produce nothing.
//!
//! Sessions remember whether the user was incognito when they started; their
//! entries are then only for the user and admins, whatever the setting is later.

use serde::Serialize;
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use super::{Audience, NewEntry, STOPPED_WATCHING, WATCHED};

pub const QUIET_AFTER: i64 = 10 * 60;
pub const MIN_SECONDS: i64 = 30;
/// Players report at least every 30 seconds, so after this long without one it wasn't playing.
const LOST_AFTER: i64 = 2 * 60;

/// How long a `play_session` played, in seconds. Sessions from before pauses were
/// recorded are estimated: a pause makes one last longer than the position moved,
/// a skip ahead the reverse, so the lesser is closest.
const PLAYED: &str = "CASE
    WHEN paused_seconds IS NULL
    THEN max(0, min(last_report_at - started_at, position_end - position_start))
    ELSE last_report_at - started_at - paused_seconds
END";

#[derive(sqlx::FromRow)]
struct Session {
    id: i64,
    user_id: i64,
    item_id: i64,
    last_report_at: i64,
    position_start: f64,
    position_end: f64,
    paused: bool,
    incognito: bool,
}

const COLUMNS: &str = "id, user_id, item_id, last_report_at, position_start, position_end, paused,
     incognito";

/// What a player said about an item.
pub struct Report {
    pub position: f64,
    pub duration: Option<f64>,
    /// Reached the played threshold.
    pub finished: bool,
    /// Whether it's paused or closed; None when the player doesn't say.
    pub paused: Option<bool>,
}

/// Starts or extends the user's session for the item. A finished report ends it.
pub async fn report(
    conn: &mut SqliteConnection,
    user: i64,
    item: i64,
    report: Report,
    now: i64,
) -> Result<(), sqlx::Error> {
    let open: Option<Session> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM play_session WHERE user_id = ? AND item_id = ? AND ended_at IS NULL"
    )))
    .bind(user)
    .bind(item)
    .fetch_optional(&mut *conn)
    .await?;
    let open = match open {
        Some(s) if now - s.last_report_at > QUIET_AFTER => {
            end(conn, &s, s.last_report_at, false, report.duration).await?;
            None
        }
        open => open,
    };
    if let Some(mut session) = open {
        extend(conn, &session, &report, now).await?;
        if report.finished {
            session.last_report_at = now;
            session.position_end = report.position;
            end(conn, &session, now, true, report.duration).await?;
        }
        return Ok(());
    }
    if report.finished {
        // Reports keep coming through the credits; they belong to the session
        // that just finished.
        let just_finished: Option<Session> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM play_session WHERE user_id = ? AND item_id = ?
                 AND finished AND last_report_at >= ? ORDER BY id DESC LIMIT 1"
        )))
        .bind(user)
        .bind(item)
        .bind(now - QUIET_AFTER)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(session) = just_finished {
            return extend(conn, &session, &report, now).await;
        }
    }
    let session: Session = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO play_session (user_id, item_id, started_at, last_report_at, position_start,
             position_end, paused_seconds, paused, incognito)
         VALUES (?1, ?2, ?3, ?3, ?4, ?4, 0, ?5, (SELECT incognito FROM app_user WHERE id = ?1))
         RETURNING {COLUMNS}"
    )))
    .bind(user)
    .bind(item)
    .bind(now)
    .bind(report.position)
    .bind(report.paused.unwrap_or(false))
    .fetch_one(&mut *conn)
    .await?;
    if report.finished {
        end(conn, &session, now, true, report.duration).await?;
    }
    Ok(())
}

/// Adds a report to the session, and the time since the last one to its pauses
/// if it wasn't playing.
async fn extend(
    conn: &mut SqliteConnection,
    session: &Session,
    report: &Report,
    now: i64,
) -> Result<(), sqlx::Error> {
    let since = now - session.last_report_at;
    // Players that don't say whether they're paused: not moving is paused.
    let still = report.paused.is_none() && (report.position - session.position_end).abs() < 0.5;
    let paused = if session.paused || still || since > LOST_AFTER {
        since
    } else {
        0
    };
    // Null, for a session from before pauses were recorded, stays null.
    sqlx::query(
        "UPDATE play_session SET last_report_at = ?, position_end = ?,
             paused_seconds = paused_seconds + ?, paused = ? WHERE id = ?",
    )
    .bind(now)
    .bind(report.position)
    .bind(paused)
    .bind(report.paused.unwrap_or(false))
    .bind(session.id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Ends the user's session for the item, as of its last report: the player was
/// closed. Does nothing when it already ended, as when the item was finished.
pub async fn stop(pool: &SqlitePool, user: i64, item: i64) -> Result<(), sqlx::Error> {
    let mut tx = crate::db::begin_write(pool).await?;
    let open: Option<Session> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM play_session WHERE user_id = ? AND item_id = ? AND ended_at IS NULL"
    )))
    .bind(user)
    .bind(item)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(session) = open {
        end(&mut tx, &session, session.last_report_at, false, None).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Ends sessions with no report for [`QUIET_AFTER`], as of their last report.
pub async fn end_quiet(pool: &SqlitePool, now: i64) -> Result<usize, sqlx::Error> {
    let mut tx = crate::db::begin_write(pool).await?;
    let quiet: Vec<Session> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM play_session WHERE ended_at IS NULL AND last_report_at < ?"
    )))
    .bind(now - QUIET_AFTER)
    .fetch_all(&mut *tx)
    .await?;
    for session in &quiet {
        end(&mut tx, session, session.last_report_at, false, None).await?;
    }
    tx.commit().await?;
    Ok(quiet.len())
}

async fn end(
    conn: &mut SqliteConnection,
    session: &Session,
    at: i64,
    finished: bool,
    duration: Option<f64>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE play_session SET ended_at = ?, finished = ? WHERE id = ?")
        .bind(at)
        .bind(finished)
        .bind(session.id)
        .execute(&mut *conn)
        .await?;
    if !finished {
        let long_enough: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT {PLAYED} >= ? FROM play_session WHERE id = ?"
        )))
        .bind(MIN_SECONDS)
        .bind(session.id)
        .fetch_one(&mut *conn)
        .await?;
        if !long_enough {
            return Ok(());
        }
    }
    let (library, known_duration): (Option<i64>, Option<f64>) = sqlx::query_as(
        "SELECT i.library_id, CAST(coalesce(
             (SELECT max(f.duration_seconds) FROM file_link l JOIN media_file f ON f.id = l.file_id
              WHERE l.item_id = i.id AND f.status = 'present'),
             i.runtime_seconds) AS REAL)
         FROM item i WHERE i.id = ?",
    )
    .bind(session.item_id)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_default();
    let duration = duration.or(known_duration);
    let audience = if session.incognito {
        Audience::Subject
    } else {
        Audience::Everyone
    };
    super::record(
        conn,
        &NewEntry {
            kind: if finished {
                WATCHED
            } else {
                STOPPED_WATCHING
            },
            at,
            actor: Some(session.user_id),
            subject: Some(session.user_id),
            library,
            item: Some(session.item_id),
            audience,
            payload: json!({
                "session_id": session.id,
                "position_start": session.position_start,
                "position_end": session.position_end,
                "duration_seconds": duration,
            }),
            event_ids: None,
        },
    )
    .await?;
    Ok(())
}

/// How much was watched lately, by everyone together.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WatchStats {
    /// The days up to now that this covers.
    pub days: i64,
    /// Users who watched something.
    pub users: i64,
    /// Series and movies watched; a series once, however many episodes.
    pub titles: i64,
    /// Time spent watching, without pauses.
    pub watched_seconds: i64,
}

/// Adds up the sessions of the last `days`. Like the activity log, it leaves out
/// those that played for less than [`MIN_SECONDS`] and didn't reach the end.
pub async fn stats(pool: &SqlitePool, days: i64, now: i64) -> Result<WatchStats, sqlx::Error> {
    let (users, titles, watched_seconds) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT count(DISTINCT p.user_id),
                count(DISTINCT coalesce(i.parent_id, i.id)),
                CAST(coalesce(sum({PLAYED}), 0) AS INTEGER)
         FROM play_session p JOIN item i ON i.id = p.item_id
         WHERE p.last_report_at >= ?
           AND (p.finished OR {PLAYED} >= ?)"
    )))
    .bind(now - days * 86400)
    .bind(MIN_SECONDS)
    .fetch_one(pool)
    .await?;
    Ok(WatchStats {
        days,
        users,
        titles,
        watched_seconds,
    })
}
