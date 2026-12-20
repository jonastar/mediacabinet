//! Reporting problems with a movie or episode, and handling the reports in
//! Manage → Flagged (`docs/media-states.md`, Flags).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use cabinet_core::flags::{self, FlagState, FlaggedItem, NewReport, Problem};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use super::ApiError;
use super::auth::{ActingUser, Viewer};
use super::error::ErrorBody;
use crate::AppState;
use crate::sessions::Client;

/// Reports a problem with a movie or episode, for an admin to look at. From the
/// player, send the file and position so they can find it. Reports on the same
/// item collect in one flag until it's resolved or dismissed.
#[utoipa::path(
    post,
    path = "/items/{id}/flags",
    tag = "flags",
    params(("id" = i64, Path)),
    request_body = NewReport,
    responses((status = 200, body = Problem), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn report(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    client: Client,
    Path(id): Path<i64>,
    Json(body): Json<NewReport>,
) -> Result<Json<Problem>, ApiError> {
    Ok(Json(
        flags::report(&state.db, id, Some(user), &client.name, &body).await?,
    ))
}

#[derive(Deserialize, IntoParams)]
pub struct FlagsQuery {
    /// `open` (the default), `resolved` or `dismissed`.
    state: Option<FlagState>,
}

/// Flagged items in one state with every report on them, the most recently
/// reported first. Admins only.
#[utoipa::path(
    get,
    operation_id = "list_flags",
    path = "/flags",
    tag = "flags",
    params(FlagsQuery),
    responses((status = 200, body = Vec<FlaggedItem>))
)]
pub async fn list(
    State(state): State<AppState>,
    Query(q): Query<FlagsQuery>,
) -> Result<Json<Vec<FlaggedItem>>, ApiError> {
    Ok(Json(
        flags::list(&state.db, q.state.unwrap_or(FlagState::Open)).await?,
    ))
}

#[derive(Deserialize, ToSchema)]
pub struct CloseFlag {
    /// `resolved` (fixed) or `dismissed` (nothing to fix).
    state: FlagState,
    /// What was done, or why it was dismissed.
    note: Option<String>,
}

/// Resolves or dismisses an open flag. Admins only.
#[utoipa::path(
    put,
    path = "/flags/{id}",
    tag = "flags",
    params(("id" = i64, Path)),
    request_body = CloseFlag,
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn close(
    State(state): State<AppState>,
    ActingUser(by): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<CloseFlag>,
) -> Result<StatusCode, ApiError> {
    flags::close(&state.db, id, body.state, body.note.as_deref(), by).await?;
    Ok(StatusCode::NO_CONTENT)
}
