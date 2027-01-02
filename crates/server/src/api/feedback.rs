//! A user's own feedback to the developers of Media Cabinet
//! (`docs/feedback.md`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use cabinet_core::feedback::{
    self, FeedbackConversation, FeedbackError, FeedbackThread, NewFeedback,
};
use serde::Deserialize;
use utoipa::ToSchema;

use super::ApiError;
use super::auth::Viewer;
use super::error::ErrorBody;
use crate::AppState;

impl From<FeedbackError> for ApiError {
    fn from(err: FeedbackError) -> Self {
        match err {
            FeedbackError::NotFound => ApiError::NotFound,
            FeedbackError::Invalid(m) => ApiError::BadRequest(m),
            FeedbackError::TooMany | FeedbackError::TooManyFromGuests => {
                ApiError::TooManyRequests(err.to_string())
            }
            FeedbackError::Off => ApiError::ForbiddenBecause(err.to_string()),
            FeedbackError::Db(e) => e.into(),
        }
    }
}

/// What you've sent to the developers, the latest activity first. This is the
/// server's copy. Reload on `feedback.changed`.
#[utoipa::path(
    get,
    operation_id = "my_feedback",
    path = "/me/feedback",
    tag = "feedback",
    responses((status = 200, body = Vec<FeedbackThread>))
)]
pub async fn list(
    State(state): State<AppState>,
    Viewer(user): Viewer,
) -> Result<Json<Vec<FeedbackThread>>, ApiError> {
    Ok(Json(feedback::list(&state.db, user).await?))
}

/// Tells the developers of Media Cabinet about a bug or an idea. For a problem
/// with a movie or episode, use `POST /items/{id}/flags`, which goes to the
/// server's admin. It's sent in the background, and again later if that fails.
#[utoipa::path(
    post,
    operation_id = "send_feedback",
    path = "/me/feedback",
    tag = "feedback",
    request_body = NewFeedback,
    responses((status = 200, body = FeedbackConversation), (status = 400, body = ErrorBody), (status = 403, body = ErrorBody), (status = 429, body = ErrorBody))
)]
pub async fn send(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Json(mut body): Json<NewFeedback>,
) -> Result<Json<FeedbackConversation>, ApiError> {
    // None at all means the user left them out.
    if !body.details.is_empty() {
        body.details
            .insert("server_version".into(), env!("CARGO_PKG_VERSION").into());
    }
    let id = state.feedback.start(user, &body).await?;
    Ok(Json(feedback::conversation(&state.db, user, id).await?))
}

/// One of your threads, with its replies and changes of status.
#[utoipa::path(
    get,
    operation_id = "feedback_thread",
    path = "/me/feedback/{id}",
    tag = "feedback",
    params(("id" = i64, Path)),
    responses((status = 200, body = FeedbackConversation), (status = 404, body = ErrorBody))
)]
pub async fn thread(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
) -> Result<Json<FeedbackConversation>, ApiError> {
    Ok(Json(feedback::conversation(&state.db, user, id).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct FeedbackReply {
    /// Up to 5,000 characters.
    message: String,
}

/// Replies in a thread. A finished one is opened again.
#[utoipa::path(
    post,
    operation_id = "reply_to_feedback",
    path = "/me/feedback/{id}/replies",
    tag = "feedback",
    params(("id" = i64, Path)),
    request_body = FeedbackReply,
    responses((status = 200, body = FeedbackConversation), (status = 400, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 429, body = ErrorBody))
)]
pub async fn reply(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
    Json(body): Json<FeedbackReply>,
) -> Result<Json<FeedbackConversation>, ApiError> {
    state.feedback.reply(user, id, &body.message).await?;
    Ok(Json(feedback::conversation(&state.db, user, id).await?))
}

/// Marks a thread as read.
#[utoipa::path(
    put,
    operation_id = "feedback_seen",
    path = "/me/feedback/{id}/seen",
    tag = "feedback",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn seen(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    feedback::seen(&state.db, user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Asks the developers' server for news right away, in the background, rather
/// than within 15 minutes. For when someone opens their feedback.
/// `feedback.changed` follows if there is any.
#[utoipa::path(
    post,
    operation_id = "refresh_feedback",
    path = "/me/feedback/refresh",
    tag = "feedback",
    responses((status = 204))
)]
pub async fn refresh(State(state): State<AppState>) -> StatusCode {
    state.feedback.refresh();
    StatusCode::NO_CONTENT
}
