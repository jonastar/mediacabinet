//! The server's own settings (Manage → General): its name, public address and
//! banner. Also where links the server makes start, which every handler that
//! makes one goes through.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use cabinet_core::catalog::now;
use cabinet_core::server_settings::{self, Changes, Motd, MotdTone, ServerSettingsError};
use serde::Serialize;
use utoipa::ToSchema;

use super::ApiError;
use super::activity::config_changed;
use super::auth::ActingUser;
use super::error::ErrorBody;
use crate::AppState;

impl From<ServerSettingsError> for ApiError {
    fn from(err: ServerSettingsError) -> Self {
        match err {
            ServerSettingsError::Invalid(m) => ApiError::BadRequest(m),
            ServerSettingsError::Db(e) => e.into(),
        }
    }
}

/// The address this request came to, as `scheme://host`, behind a proxy or not.
pub(super) fn request_url(headers: &HeaderMap) -> String {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let scheme = if super::accounts::https(headers) {
        "https"
    } else {
        "http"
    };
    let host = header("x-forwarded-host")
        .or_else(|| header("host"))
        .unwrap_or_else(|| "localhost".into());
    format!("{scheme}://{host}")
}

/// Where links the server makes start, without a trailing slash: the public
/// address when one is set, else the address this request came to.
pub(super) async fn base_url(state: &AppState, headers: &HeaderMap) -> Result<String, ApiError> {
    let saved = server_settings::saved(&state.db).await?;
    Ok(state
        .server
        .public_url(&saved)
        .unwrap_or_else(|| request_url(headers)))
}

/// What to call this server.
pub(super) async fn name(state: &AppState) -> Result<String, ApiError> {
    let saved = server_settings::saved(&state.db).await?;
    Ok(state.server.name(&saved))
}

#[derive(Serialize, ToSchema)]
pub struct ServerSettings {
    /// What apps and browser tabs call this server.
    name: String,
    /// `CABINET_SERVER_NAME` is set, so the name is read-only.
    name_from_env: bool,
    /// The address people reach this server at, for links it makes: sign-in
    /// redirects, pairing and the URLs to paste into other apps. `None` goes
    /// by the address each request came to.
    public_url: Option<String>,
    /// `CABINET_PUBLIC_URL` is set, so the address is read-only.
    public_url_from_env: bool,
    /// The address this request came to, to suggest.
    request_url: String,
    /// Shown at the top of the page to everyone signed in.
    motd: Option<String>,
    motd_tone: MotdTone,
    motd_changed_at: Option<i64>,
    /// The first-run setup at `/onboard` is finished or skipped. Until then the
    /// web app takes admins there.
    onboarded: bool,
    /// The calendar, and Home's week of airings, are shown.
    show_calendar: bool,
    /// Preview frames for scrubbing are made in the background.
    trickplay: bool,
    /// People can send feedback to the developers of Media Cabinet.
    feedback: bool,
}

#[utoipa::path(
    get,
    path = "/server-settings",
    tag = "server",
    responses((status = 200, body = ServerSettings))
)]
pub async fn settings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ServerSettings>, ApiError> {
    let saved = server_settings::saved(&state.db).await?;
    Ok(Json(ServerSettings {
        name: state.server.name(&saved),
        name_from_env: state.server.name.is_some(),
        public_url: state.server.public_url(&saved),
        public_url_from_env: state.server.public_url.is_some(),
        request_url: request_url(&headers),
        motd_tone: saved.motd_tone,
        motd_changed_at: saved.motd_changed_at,
        motd: saved.motd,
        onboarded: saved.onboarded,
        show_calendar: saved.show_calendar,
        trickplay: saved.trickplay,
        feedback: saved.feedback,
    }))
}

/// Changes the settings given; the rest stay. Blank text clears a setting.
/// Emits `server.changed`.
#[utoipa::path(
    put,
    path = "/server-settings",
    tag = "server",
    request_body = Changes,
    responses((status = 204), (status = 400, body = ErrorBody))
)]
pub async fn update_settings(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Json(body): Json<Changes>,
) -> Result<StatusCode, ApiError> {
    if body.name.is_some() && state.server.name.is_some() {
        return Err(ApiError::BadRequest(
            "CABINET_SERVER_NAME decides this.".into(),
        ));
    }
    if body.public_url.is_some() && state.server.public_url.is_some() {
        return Err(ApiError::BadRequest(
            "CABINET_PUBLIC_URL decides this.".into(),
        ));
    }
    if body.auto_update == Some(true) && state.updates.updater().is_none() {
        return Err(ApiError::BadRequest(
            "Updates can only install on their own with the updater set up.".into(),
        ));
    }
    let changed = server_settings::update(&state.db, &body, now()).await?;
    if !changed.is_empty() {
        config_changed(&state, actor, "server", "changed", 1, None, &changed).await;
    }
    // Turned on: make what's missing. Turned off, a run stops before its next file.
    if changed.contains(&"trickplay") {
        cabinet_core::trickplay::request_due(
            &state.tasks,
            None,
            cabinet_core::tasks::Trigger::Manual,
        )
        .await;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
pub struct MotdView {
    /// `None` when there's no banner.
    motd: Option<Motd>,
}

/// The banner to show at the top of the page, for anyone signed in. Reload
/// on `server.changed`.
#[utoipa::path(get, path = "/motd", tag = "server", responses((status = 200, body = MotdView)))]
pub async fn motd(State(state): State<AppState>) -> Result<Json<MotdView>, ApiError> {
    let saved = server_settings::saved(&state.db).await?;
    Ok(Json(MotdView { motd: saved.motd() }))
}
