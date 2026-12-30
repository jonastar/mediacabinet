//! Asking for titles, and deciding in Manage → Requests (`docs/media-states.md`,
//! Requests).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use cabinet_core::requests::{
    self, NewRequest, RequestKind, RequestState, RequestThread, RequestableSeason,
    RequestableTitle, TitleRequest,
};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use super::ApiError;
use super::auth::{ActingUser, Viewer};
use super::error::ErrorBody;
use super::wanted::present;
use crate::AppState;

#[derive(Deserialize, IntoParams)]
pub struct TitleQuery {
    q: String,
    /// Only `series` or `movie`; both if left out.
    kind: Option<RequestKind>,
    /// For a title in several libraries, which one to show it in.
    library_id: Option<i64>,
}

/// Searches the metadata provider for movies and series to ask for.
#[utoipa::path(
    get,
    path = "/me/requests/titles",
    operation_id = "search_requestable",
    tag = "requests",
    params(TitleQuery),
    responses((status = 200, body = Vec<RequestableTitle>), (status = 503, body = ErrorBody))
)]
pub async fn titles(
    State(state): State<AppState>,
    Query(q): Query<TitleQuery>,
) -> Result<Json<Vec<RequestableTitle>>, ApiError> {
    Ok(Json(
        requests::search(&state.db, &state.provider, &q.q, q.kind, q.library_id).await?,
    ))
}

/// A series' seasons, by its ID at the metadata provider.
#[utoipa::path(
    get,
    path = "/me/requests/titles/{provider_id}/seasons",
    operation_id = "requestable_seasons",
    tag = "requests",
    params(("provider_id" = String, Path)),
    responses((status = 200, body = Vec<RequestableSeason>), (status = 404, body = ErrorBody))
)]
pub async fn seasons(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<RequestableSeason>>, ApiError> {
    Ok(Json(requests::seasons(&state.provider, &id).await?))
}

/// Asks for a movie, or some or all of a series. Joins the request for the same
/// thing if someone else asked already.
#[utoipa::path(
    post,
    path = "/me/requests",
    operation_id = "create_request",
    tag = "requests",
    request_body = NewRequest,
    responses((status = 200, body = TitleRequest), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn create(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Json(body): Json<NewRequest>,
) -> Result<Json<TitleRequest>, ApiError> {
    Ok(Json(
        requests::create(&state.db, &state.provider, user, &body).await?,
    ))
}

/// Every request, those waiting first, by votes. Not for guests.
#[utoipa::path(
    get,
    path = "/requests",
    operation_id = "list_requests",
    tag = "requests",
    responses((status = 200, body = Vec<TitleRequest>))
)]
pub async fn list(
    State(state): State<AppState>,
    Viewer(user): Viewer,
) -> Result<Json<Vec<TitleRequest>>, ApiError> {
    Ok(Json(requests::list(&state.db, Some(user)).await?))
}

/// A request and its comments. Not for guests.
#[utoipa::path(
    get,
    path = "/requests/{id}",
    operation_id = "request_thread",
    tag = "requests",
    params(("id" = i64, Path)),
    responses((status = 200, body = RequestThread), (status = 404, body = ErrorBody))
)]
pub async fn thread(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
) -> Result<Json<RequestThread>, ApiError> {
    Ok(Json(requests::thread(&state.db, id, user).await?))
}

/// Votes for a request that isn't decided yet.
#[utoipa::path(
    put,
    path = "/requests/{id}/vote",
    operation_id = "vote_for_request",
    tag = "requests",
    params(("id" = i64, Path)),
    responses((status = 200, body = TitleRequest), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn vote(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
) -> Result<Json<TitleRequest>, ApiError> {
    Ok(Json(requests::vote(&state.db, id, user).await?))
}

/// Takes back a vote, or one's own request, before it's decided. The request is
/// removed with its last vote.
#[utoipa::path(
    delete,
    path = "/requests/{id}/vote",
    operation_id = "withdraw_request",
    tag = "requests",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn withdraw(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    requests::withdraw(&state.db, id, user).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct NewRequestComment {
    text: String,
}

/// Comments on a request.
#[utoipa::path(
    post,
    path = "/requests/{id}/comments",
    operation_id = "comment_on_request",
    tag = "requests",
    params(("id" = i64, Path)),
    request_body = NewRequestComment,
    responses((status = 200, body = RequestThread), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn comment(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
    Json(body): Json<NewRequestComment>,
) -> Result<Json<RequestThread>, ApiError> {
    requests::comment(&state.db, id, user, &body.text).await?;
    Ok(Json(requests::thread(&state.db, id, user).await?))
}

/// Removes one's own comment; an admin can remove anyone's.
#[utoipa::path(
    delete,
    path = "/requests/{id}/comments/{comment}",
    operation_id = "delete_request_comment",
    tag = "requests",
    params(("id" = i64, Path), ("comment" = i64, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn delete_comment(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path((id, comment)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    requests::delete_comment(&state.db, id, comment, user).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct DecideRequest {
    /// `approved` or `declined`; `available` marks one approved for a folder library
    /// once it's here.
    state: RequestState,
    /// Where to add it when approving: a library for its kind, or any folder library,
    /// where it isn't monitored. The default library for its kind if left out.
    library_id: Option<i64>,
    /// The quality profile to give it when approving, or null for none. Left out, a new
    /// title gets the library's default and one already monitored keeps its own.
    #[schema(value_type = Option<i64>)]
    #[serde(default, deserialize_with = "present")]
    quality_profile_id: Option<Option<i64>>,
    /// Why it's declined. Everyone who sees the request can read it.
    reason: Option<String>,
}

/// Approves or declines a request. Approving adds the title and monitors what
/// was asked for. Admins only.
#[utoipa::path(
    put,
    path = "/requests/{id}",
    operation_id = "decide_request",
    tag = "requests",
    params(("id" = i64, Path)),
    request_body = DecideRequest,
    responses((status = 200, body = TitleRequest), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody), (status = 503, body = ErrorBody))
)]
pub async fn decide(
    State(state): State<AppState>,
    ActingUser(by): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<DecideRequest>,
) -> Result<Json<TitleRequest>, ApiError> {
    let decided = match body.state {
        RequestState::Approved => {
            requests::approve(
                &state.db,
                &state.provider,
                id,
                body.library_id,
                body.quality_profile_id,
                by,
            )
            .await?
        }
        RequestState::Declined => {
            requests::decline(&state.db, id, body.reason.as_deref(), by).await?
        }
        RequestState::Available => requests::mark_ready(&state.db, id, by).await?,
        RequestState::Pending => {
            return Err(ApiError::BadRequest(
                "A decision can't be taken back.".into(),
            ));
        }
    };
    Ok(Json(decided))
}
