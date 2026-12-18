//! Problems people report with a movie or episode: it won't play, it's the wrong
//! one, the audio or subtitles are off, the details are wrong. Reports on the
//! same item collect in one open flag until an admin resolves or dismisses it
//! (docs/media-states.md, Flags).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use crate::catalog::EpisodeNumber;
use crate::events;
use crate::wanted::WantedError;

/// The longest note kept, in characters.
const NOTE_MAX: usize = 2000;
/// How many closed flags Manage lists.
const CLOSED_LIMIT: i64 = 200;

/// What's wrong, as the reporter sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum FlagReason {
    /// Won't play, or freezes.
    WontPlay,
    /// It's a different movie or episode.
    WrongMatch,
    /// Audio or subtitles.
    AudioSubs,
    /// Wrong details or artwork.
    WrongDetails,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum FlagState {
    Open,
    Resolved,
    Dismissed,
}

/// An item's open flag, as anyone who can see the item sees it: what's wrong
/// and how many reported it, without who or their notes.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Problem {
    pub flag_id: i64,
    /// Every reason given, the latest first.
    pub reasons: Vec<FlagReason>,
    pub reports: i64,
    /// When it was first reported.
    pub since: i64,
    /// The viewer reported it too.
    pub mine: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct NewReport {
    pub reason: FlagReason,
    pub note: Option<String>,
    /// The file being played, when reported from the player.
    pub file_id: Option<i64>,
    /// Where in that file, in seconds.
    pub position_seconds: Option<f64>,
}

#[derive(sqlx::FromRow)]
struct ProblemRow {
    item_id: i64,
    flag_id: i64,
    since: i64,
    reason: FlagReason,
    user_id: Option<i64>,
}

fn collect(rows: Vec<ProblemRow>, user: Option<i64>) -> HashMap<i64, Problem> {
    let mut out: HashMap<i64, Problem> = HashMap::new();
    for row in rows {
        let problem = out.entry(row.item_id).or_insert_with(|| Problem {
            flag_id: row.flag_id,
            reasons: Vec::new(),
            reports: 0,
            since: row.since,
            mine: false,
        });
        problem.reports += 1;
        if !problem.reasons.contains(&row.reason) {
            problem.reasons.push(row.reason);
        }
        if user.is_some() && row.user_id == user {
            problem.mine = true;
        }
    }
    out
}

const PROBLEM_ROWS: &str =
    "SELECT f.item_id, f.id AS flag_id, f.created_at AS since, r.reason, r.user_id
     FROM flag f JOIN flag_report r ON r.flag_id = f.id";

/// An item's open flag, if it has one.
pub async fn for_item(
    conn: &mut SqliteConnection,
    item: i64,
    user: Option<i64>,
) -> Result<Option<Problem>, sqlx::Error> {
    let rows: Vec<ProblemRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{PROBLEM_ROWS} WHERE f.item_id = ? AND f.state = 'open' ORDER BY r.created_at DESC, r.id DESC"
    )))
    .bind(item)
    .fetch_all(conn)
    .await?;
    Ok(collect(rows, user).remove(&item))
}

/// The open flags on a series' episodes, by episode.
pub async fn for_episodes(
    conn: &mut SqliteConnection,
    series: i64,
    user: Option<i64>,
) -> Result<HashMap<i64, Problem>, sqlx::Error> {
    let rows: Vec<ProblemRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{PROBLEM_ROWS} JOIN item e ON e.id = f.item_id
         WHERE e.parent_id = ? AND f.state = 'open' ORDER BY r.created_at DESC, r.id DESC"
    )))
    .bind(series)
    .fetch_all(conn)
    .await?;
    Ok(collect(rows, user))
}

/// Items with an open flag.
pub async fn open_count(conn: &mut SqliteConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM flag WHERE state = 'open'")
        .fetch_one(conn)
        .await
}

/// Records a report on a movie or episode: it joins the item's open flag, or
/// opens one. `app` is the device or browser it came from.
pub async fn report(
    pool: &SqlitePool,
    item: i64,
    user: Option<i64>,
    app: &str,
    report: &NewReport,
) -> Result<Problem, WantedError> {
    let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM item WHERE id = ?")
        .bind(item)
        .fetch_optional(pool)
        .await?;
    match kind.as_deref() {
        None => {
            return Err(WantedError::NotFound);
        }
        Some("movie" | "episode") => {}
        Some(_) => {
            return Err(WantedError::Invalid(
                "Report a problem with a movie or an episode.".into(),
            ));
        }
    }
    let note = report
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > NOTE_MAX) {
        return Err(WantedError::Invalid(format!(
            "Keep the note under {NOTE_MAX} characters."
        )));
    }
    if let Some(p) = report.position_seconds
        && !(p.is_finite() && p >= 0.0)
    {
        return Err(WantedError::Invalid(
            "The position must be zero or more seconds.".into(),
        ));
    }
    if let Some(file) = report.file_id {
        let linked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM file_link WHERE file_id = ? AND item_id = ?)",
        )
        .bind(file)
        .bind(item)
        .fetch_one(pool)
        .await?;
        if !linked {
            return Err(WantedError::Invalid(
                "That file isn't one of this item's.".into(),
            ));
        }
    }
    let app = Some(app.trim())
        .filter(|a| !a.is_empty())
        .unwrap_or("unknown");

    let mut tx = crate::db::begin_write(pool).await?;
    let open: Option<i64> =
        sqlx::query_scalar("SELECT id FROM flag WHERE item_id = ? AND state = 'open'")
            .bind(item)
            .fetch_optional(&mut *tx)
            .await?;
    let (flag, created) = match open {
        Some(id) => (id, false),
        None => {
            let id: i64 = sqlx::query_scalar("INSERT INTO flag (item_id) VALUES (?) RETURNING id")
                .bind(item)
                .fetch_one(&mut *tx)
                .await?;
            (id, true)
        }
    };
    let report_id: i64 = sqlx::query_scalar(
        "INSERT INTO flag_report (flag_id, user_id, reason, note, app, file_id, position_seconds)
         VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(flag)
    .bind(user)
    .bind(report.reason)
    .bind(note)
    .bind(app)
    .bind(report.file_id)
    .bind(report.position_seconds)
    .fetch_one(&mut *tx)
    .await?;
    let kind = if created {
        events::FLAG_CREATED
    } else {
        events::FLAG_REPORTED
    };
    events::emit(
        &mut tx,
        kind,
        json!({
            "flag_id": flag,
            "report_id": report_id,
            "item_id": item,
            "user_id": user,
            "reason": report.reason,
            "note": note,
            "app": app,
            "file_id": report.file_id,
            "position_seconds": report.position_seconds,
        }),
    )
    .await?;
    let problem = for_item(&mut tx, item, user).await?;
    tx.commit().await?;
    problem.ok_or(WantedError::NotFound)
}

/// One person's report, as admins see it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FlagReport {
    pub id: i64,
    /// The reporter's name; null once their account is gone.
    pub user: Option<String>,
    pub reason: FlagReason,
    pub note: Option<String>,
    /// The device or browser it came from.
    pub app: String,
    pub file_id: Option<i64>,
    /// The file's full path on the server.
    pub file_path: Option<String>,
    pub position_seconds: Option<f64>,
    pub created_at: i64,
}

/// An item's flag and every report on it, for Manage.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FlaggedItem {
    pub id: i64,
    pub item_id: i64,
    /// `episode` or `movie`.
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub series_id: Option<i64>,
    pub series_title: Option<String>,
    /// Number in the series' default ordering.
    pub number: Option<EpisodeNumber>,
    pub library_id: Option<i64>,
    pub library_name: Option<String>,
    pub state: FlagState,
    pub created_at: i64,
    pub closed_at: Option<i64>,
    /// Who resolved or dismissed it.
    pub closed_by: Option<String>,
    pub close_note: Option<String>,
    /// Newest first.
    pub reports: Vec<FlagReport>,
}

#[derive(sqlx::FromRow)]
struct FlagRow {
    id: i64,
    item_id: i64,
    kind: String,
    title: String,
    year: Option<i64>,
    series_id: Option<i64>,
    series_title: Option<String>,
    season: Option<i64>,
    number: Option<i64>,
    library_id: Option<i64>,
    library_name: Option<String>,
    state: FlagState,
    created_at: i64,
    closed_at: Option<i64>,
    closed_by: Option<String>,
    close_note: Option<String>,
}

#[derive(sqlx::FromRow)]
struct ReportRow {
    flag_id: i64,
    id: i64,
    user: Option<String>,
    reason: FlagReason,
    note: Option<String>,
    app: String,
    file_id: Option<i64>,
    root_path: Option<String>,
    relative_path: Option<String>,
    position_seconds: Option<f64>,
    created_at: i64,
}

/// Flags in one state, the most recently reported first. Closed ones are
/// limited to the latest few hundred.
pub async fn list(pool: &SqlitePool, state: FlagState) -> Result<Vec<FlaggedItem>, sqlx::Error> {
    let limit = if state == FlagState::Open {
        -1
    } else {
        CLOSED_LIMIT
    };
    let flags: Vec<FlagRow> = sqlx::query_as(
        "SELECT f.id, f.item_id, i.kind, i.title, i.year, s.id AS series_id, s.title AS series_title,
                (SELECT os.number FROM ordering o
                   JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = i.id
                   LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
                  WHERE o.series_id = s.id AND o.is_default LIMIT 1) AS season,
                (SELECT oe.episode_number FROM ordering o
                   JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = i.id
                  WHERE o.series_id = s.id AND o.is_default LIMIT 1) AS number,
                i.library_id, l.name AS library_name, f.state, f.created_at, f.closed_at,
                u.name AS closed_by, f.close_note
         FROM flag f
         JOIN item i ON i.id = f.item_id
         LEFT JOIN item s ON s.id = i.parent_id
         LEFT JOIN library l ON l.id = i.library_id
         LEFT JOIN app_user u ON u.id = f.closed_by
         WHERE f.state = ?
         ORDER BY (SELECT max(r.created_at) FROM flag_report r WHERE r.flag_id = f.id) DESC, f.id DESC
         LIMIT ?",
    )
    .bind(state)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    if flags.is_empty() {
        return Ok(Vec::new());
    }
    let reports: Vec<ReportRow> = sqlx::query_as(
        "SELECT r.flag_id, r.id, u.name AS user, r.reason, r.note, r.app, r.file_id,
                rt.path AS root_path, mf.relative_path, r.position_seconds, r.created_at
         FROM flag_report r
         JOIN flag f ON f.id = r.flag_id
         LEFT JOIN app_user u ON u.id = r.user_id
         LEFT JOIN media_file mf ON mf.id = r.file_id
         LEFT JOIN library_root rt ON rt.id = mf.root_id
         WHERE f.state = ?
         ORDER BY r.created_at DESC, r.id DESC",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    let mut by_flag: HashMap<i64, Vec<FlagReport>> = HashMap::new();
    for r in reports {
        let file_path = match (r.root_path, r.relative_path) {
            (Some(root), Some(rel)) => Some(format!("{}/{rel}", root.trim_end_matches('/'))),
            _ => None,
        };
        by_flag.entry(r.flag_id).or_default().push(FlagReport {
            id: r.id,
            user: r.user,
            reason: r.reason,
            note: r.note,
            app: r.app,
            file_id: r.file_id,
            file_path,
            position_seconds: r.position_seconds,
            created_at: r.created_at,
        });
    }
    Ok(flags
        .into_iter()
        .map(|f| FlaggedItem {
            reports: by_flag.remove(&f.id).unwrap_or_default(),
            id: f.id,
            item_id: f.item_id,
            kind: f.kind,
            title: f.title,
            year: f.year,
            series_id: f.series_id,
            series_title: f.series_title,
            number: EpisodeNumber::from_parts(f.season, f.number),
            library_id: f.library_id,
            library_name: f.library_name,
            state: f.state,
            created_at: f.created_at,
            closed_at: f.closed_at,
            closed_by: f.closed_by,
            close_note: f.close_note,
        })
        .collect())
}

/// Resolves or dismisses an open flag. `by` is the admin, none for an API key.
pub async fn close(
    pool: &SqlitePool,
    flag: i64,
    state: FlagState,
    note: Option<&str>,
    by: Option<i64>,
) -> Result<(), WantedError> {
    let kind = match state {
        FlagState::Resolved => events::FLAG_RESOLVED,
        FlagState::Dismissed => events::FLAG_DISMISSED,
        FlagState::Open => {
            return Err(WantedError::Invalid(
                "A flag can be resolved or dismissed.".into(),
            ));
        }
    };
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > NOTE_MAX) {
        return Err(WantedError::Invalid(format!(
            "Keep the note under {NOTE_MAX} characters."
        )));
    }
    let mut tx = crate::db::begin_write(pool).await?;
    let current: Option<(i64, FlagState)> =
        sqlx::query_as("SELECT item_id, state FROM flag WHERE id = ?")
            .bind(flag)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((item, current)) = current else {
        return Err(WantedError::NotFound);
    };
    if current != FlagState::Open {
        return Err(WantedError::Invalid("That flag is already closed.".into()));
    }
    sqlx::query(
        "UPDATE flag SET state = ?, closed_at = unixepoch(), closed_by = ?, close_note = ?
         WHERE id = ?",
    )
    .bind(state)
    .bind(by)
    .bind(note)
    .bind(flag)
    .execute(&mut *tx)
    .await?;
    let reporters: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT user_id FROM flag_report WHERE flag_id = ? AND user_id IS NOT NULL",
    )
    .bind(flag)
    .fetch_all(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        kind,
        json!({
            "flag_id": flag,
            "item_id": item,
            "by": by,
            "note": note,
            "reporters": reporters,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
