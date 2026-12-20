//! Background tasks, for the Tasks tab: what's running, what happened, and why.
//! Admins only. Requests live with what they act on, such as
//! `POST /libraries/{id}/thumbnails`.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use cabinet_core::metadata::MetadataError;
use cabinet_core::tasks::history::{TaskDetail, TaskFilter, TaskPage};
use cabinet_core::tasks::{Cancel, Kind, Scope, Trigger};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::ApiError;
use super::error::ErrorBody;
use crate::AppState;

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 1000;

#[derive(Deserialize, IntoParams)]
pub struct TasksQuery {
    /// `scan`, `metadata_refresh` or `thumbnails`.
    kind: Option<String>,
    /// For finished tasks: `ok`, `failed` or `cancelled`.
    state: Option<String>,
    /// Finished tasks to return: 50 unless asked, 1000 at most.
    limit: Option<i64>,
}

/// What's queued and running, and the latest finished tasks.
#[utoipa::path(get, operation_id = "list_tasks", path = "/tasks", tag = "tasks", params(TasksQuery), responses((status = 200, body = TaskPage)))]
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<TasksQuery>,
) -> Result<Json<TaskPage>, ApiError> {
    let filter = TaskFilter {
        kind: query.kind,
        state: query.state,
        limit: query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
    };
    Ok(Json(state.tasks.page(&filter).await?))
}

/// One task, with its outcome and log.
#[utoipa::path(
    get,
    path = "/tasks/{id}",
    tag = "tasks",
    params(("id" = i64, Path)),
    responses((status = 200, body = TaskDetail), (status = 404, body = ErrorBody))
)]
pub async fn detail(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<TaskDetail>, ApiError> {
    let task = state.tasks.detail(id).await?.ok_or(ApiError::NotFound)?;
    Ok(Json(task))
}

/// Stops a task: one that hasn't started won't, and one running stops at its next
/// item. A running scan can't be stopped.
#[utoipa::path(
    post,
    path = "/tasks/{id}/cancel",
    tag = "tasks",
    params(("id" = i64, Path)),
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody)
    )
)]
pub async fn cancel(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    match state.tasks.cancel(id).await? {
        Cancel::Cancelled | Cancel::Stopping => Ok(StatusCode::NO_CONTENT),
        Cancel::CantStop => Err(ApiError::Conflict(
            "A running scan can't be stopped.".into(),
        )),
        Cancel::NotOpen => {
            state.tasks.detail(id).await?.ok_or(ApiError::NotFound)?;
            Err(ApiError::Conflict("This task has already finished.".into()))
        }
    }
}

/// Work that starts on its own.
#[derive(Serialize, ToSchema)]
pub struct Schedule {
    /// As in a task's `kind`.
    kind: String,
    /// Seconds between runs, or between checks for something to do. None when it
    /// runs after something else, or is off.
    interval_seconds: Option<i64>,
    /// When it runs, or checks, next.
    next_at: Option<i64>,
    /// Also runs when a folder changes.
    watches: bool,
    /// Why it can't run, when it can't.
    unavailable: Option<String>,
}

/// What the server does on its own, and when it does it next.
#[utoipa::path(get, path = "/tasks/schedules", tag = "tasks", responses((status = 200, body = Vec<Schedule>)))]
pub async fn schedules(State(state): State<AppState>) -> Result<Json<Vec<Schedule>>, ApiError> {
    let s = &state.schedules;
    let now = cabinet_core::catalog::now();
    let tick = |every: i64| now + every - (now - s.started_at).rem_euclid(every);
    let scan = (s.scan > 0).then_some(s.scan);
    let last_scans = state.scans.known_roots().await?;
    let next_scan = scan.and_then(|every| {
        let next = last_scans.iter().map(|(.., last)| last + every).min()?;
        Some(next.max(now))
    });
    let inboxes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM library WHERE inbox_path IS NOT NULL")
            .fetch_one(&state.db)
            .await?;
    let trickplay_on = cabinet_core::trickplay::enabled(&state.db).await?;
    let no_provider =
        (!state.provider.is_configured()).then(|| MetadataError::NotConfigured.to_string());
    let schedule = |kind: Kind, interval_seconds: Option<i64>| Schedule {
        kind: kind.as_str().into(),
        next_at: interval_seconds.map(tick),
        interval_seconds,
        watches: false,
        unavailable: None,
    };
    let mut out = vec![
        Schedule {
            next_at: next_scan,
            watches: s.watch,
            ..schedule(Kind::Scan, scan)
        },
        Schedule {
            unavailable: no_provider.clone(),
            next_at: no_provider.is_none().then(|| tick(s.metadata)),
            ..schedule(Kind::MetadataRefresh, Some(s.metadata))
        },
        schedule(Kind::Artwork, Some(s.artwork)),
        schedule(Kind::Index, None),
        schedule(Kind::Thumbnails, None),
        Schedule {
            unavailable: (!trickplay_on).then(|| "Turned off in Manage → General.".into()),
            ..schedule(Kind::Trickplay, None)
        },
        schedule(Kind::TranscodeBenchmark, None),
    ];
    if inboxes > 0 {
        out.push(schedule(Kind::Inbox, Some(s.inbox)));
    }
    Ok(Json(out))
}

#[derive(Deserialize, ToSchema)]
pub struct RunTasks {
    /// `scan`, `index`, `metadata_refresh`, `artwork`, `thumbnails`, `trickplay`,
    /// `inbox` or `transcode_benchmark`.
    kind: String,
}

#[derive(Serialize, ToSchema)]
pub struct TasksRequested {
    /// How many folders or libraries it was asked of.
    requested: usize,
}

/// Runs a kind of task now, on every folder or library it applies to.
#[utoipa::path(
    post,
    path = "/tasks/run",
    tag = "tasks",
    request_body = RunTasks,
    responses(
        (status = 202, body = TasksRequested),
        (status = 400, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn run(
    State(state): State<AppState>,
    Json(body): Json<RunTasks>,
) -> Result<(StatusCode, Json<TasksRequested>), ApiError> {
    let kind = Kind::parse(&body.kind)
        .ok_or_else(|| ApiError::BadRequest("There's no task of that kind.".into()))?;
    let ids = match kind {
        Kind::Scan | Kind::Index => "SELECT id FROM library_root ORDER BY id",
        Kind::MetadataRefresh => {
            if !state.provider.is_configured() {
                return Err(ApiError::Unavailable(
                    MetadataError::NotConfigured.to_string(),
                ));
            }
            "SELECT id FROM library WHERE kind <> 'folders' ORDER BY id"
        }
        Kind::Thumbnails => "SELECT id FROM library WHERE kind <> 'tv' ORDER BY id",
        Kind::Trickplay => "SELECT id FROM library ORDER BY id",
        Kind::Artwork => "SELECT id FROM library WHERE kind <> 'folders' ORDER BY id",
        Kind::Inbox => "SELECT id FROM library WHERE inbox_path IS NOT NULL ORDER BY id",
        Kind::TranscodeBenchmark => {
            state
                .tasks
                .request(kind, Scope::Server, Trigger::Manual)
                .await?;
            return Ok((StatusCode::ACCEPTED, Json(TasksRequested { requested: 1 })));
        }
    };
    let ids: Vec<i64> = sqlx::query_scalar(ids).fetch_all(&state.db).await?;
    for id in &ids {
        if kind == Kind::Scan {
            state.scans.request(*id, Trigger::Manual).await?;
        } else if kind == Kind::Index {
            state
                .tasks
                .request(kind, Scope::Root(*id), Trigger::Manual)
                .await?;
        } else {
            state
                .tasks
                .request(kind, Scope::Library(*id), Trigger::Manual)
                .await?;
        }
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(TasksRequested {
            requested: ids.len(),
        }),
    ))
}
