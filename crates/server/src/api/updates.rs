//! Manage → General → Updates: what's newer than this server, and installing
//! it through the updater (`docs/updates.md`). Admin only.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use cabinet_core::server_settings;
use cabinet_updater::client::ClientError;
use cabinet_updater::version::Version;
use cabinet_updater::wire::Status;
use serde::Serialize;
use utoipa::ToSchema;

use super::ApiError;
use super::error::ErrorBody;
use crate::AppState;
use crate::updates::{Install, Release};

#[derive(Serialize, ToSchema)]
pub struct UpdatesView {
    /// This server's version.
    current: String,
    install: Install,
    /// `CABINET_UPDATE_CHECK=false` turns checking GitHub off.
    check_enabled: bool,
    /// When GitHub was last asked; `None` before the first check.
    checked_at: Option<i64>,
    /// Why the last check failed.
    check_error: Option<String>,
    /// Releases newer than this one, newest first, with what changed.
    newer: Vec<Release>,
    /// `None` when no updater is set up.
    updater: Option<UpdaterView>,
    /// The newest release the container's tag gets, which Update now installs.
    /// `None` without the updater, or when the tag gets nothing newer.
    installable: Option<String>,
    /// Updates install on their own in a window.
    auto_update: bool,
    /// The hour the two-hour window starts, in the server's time.
    auto_update_hour: i64,
    /// The time on the server now, like `14:05`, as the window goes by it.
    server_time: String,
    /// Streams playing now, which an update stops.
    watching: usize,
}

#[derive(Serialize, ToSchema)]
pub struct UpdaterView {
    /// Why it can't be reached, when it can't.
    error: Option<String>,
    status: Option<Status>,
    /// The updater is an older version than this server. It doesn't update
    /// itself, so it's updated like any container.
    outdated: bool,
}

async fn view(state: &AppState) -> Result<UpdatesView, ApiError> {
    let updates = &state.updates;
    let checked = updates.checked();
    let saved = server_settings::saved(&state.db).await?;
    let updater = updates.updater_status().await.map(|status| match status {
        Ok(status) => UpdaterView {
            error: None,
            outdated: Version::parse(&status.version).is_some_and(|v| v < updates.current),
            status: Some(status),
        },
        Err(error) => UpdaterView {
            error: Some(error),
            status: None,
            outdated: false,
        },
    });
    let installable = updater
        .as_ref()
        .and_then(|u| u.status.as_ref()?.target.as_ref())
        .and_then(|t| updates.installable(&t.tag));
    Ok(UpdatesView {
        current: updates.current.to_string(),
        install: updates.install,
        check_enabled: updates.check_enabled,
        checked_at: checked.at,
        check_error: checked.error,
        newer: updates.newer(),
        updater,
        installable,
        auto_update: saved.auto_update,
        auto_update_hour: saved.auto_update_hour,
        server_time: chrono::Local::now().format("%H:%M").to_string(),
        watching: state.sessions.snapshot().len(),
    })
}

/// What's newer than this server and how to get it. GitHub is asked now and
/// then on its own; see `POST /updates/check`.
#[utoipa::path(
    get,
    path = "/updates",
    tag = "server",
    responses((status = 200, body = UpdatesView))
)]
pub async fn updates(State(state): State<AppState>) -> Result<Json<UpdatesView>, ApiError> {
    Ok(Json(view(&state).await?))
}

/// Asks GitHub for releases now. A failed check is in `check_error`.
#[utoipa::path(
    post,
    path = "/updates/check",
    tag = "server",
    responses((status = 200, body = UpdatesView))
)]
pub async fn check(State(state): State<AppState>) -> Result<Json<UpdatesView>, ApiError> {
    state.updates.check(&state.db).await;
    Ok(Json(view(&state).await?))
}

/// Has the updater install the newest release the container's tag gets. The
/// server restarts, and playback stops, a little after this answers.
#[utoipa::path(
    post,
    path = "/updates/install",
    tag = "server",
    responses(
        (status = 202),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn install(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    let Some(updater) = state.updates.updater() else {
        return Err(ApiError::Conflict(
            "No updater is set up: see Updates in Manage → General.".into(),
        ));
    };
    match updater.update().await {
        Ok(()) => {
            tracing::info!("an admin asked the updater to update");
            Ok(StatusCode::ACCEPTED)
        }
        Err(e @ ClientError::Unreachable(..)) => Err(ApiError::Unavailable(e.to_string())),
        Err(ClientError::Refused(m)) => Err(ApiError::Conflict(m)),
    }
}
