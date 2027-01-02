//! Who is calling, and what they may do.
//!
//! Every `/api` request needs a session cookie (the web UI), a device token
//! (`Authorization: Bearer <token>`, for TVs and apps) or an API key
//! (`X-Api-Key: <key>` or `?apikey=<key>`, for tools), except health, server
//! info, the login endpoints and the OpenAPI document. API keys act as an admin.
//!
//! A plugin's token (`Authorization: Bearer`, `docs/plugins.md`) isn't a user or
//! an admin: it may do what `plugin_may` lists and nothing else.
//!
//! Requests that can't send a header (`<img>`, `<video>`) may use a media token
//! (`?media_token=<token>`) instead, to read artwork, streams, subtitles and
//! preview frames, and nothing else.
//!
//! Changes need an admin, apart from a user's own things: their account, watch
//! state, views, playlists, watch activity and reporting problems. A few reads need an admin too: keys, webhooks,
//! users, the review queue, tasks, an item's event history, a file's probe,
//! browsing the server's folders and the server's load (`/monitor`).
//!
//! Users who aren't active (waiting for approval) may do nothing but sign out.
//!
//! Guests (`docs/guests.md`) may do what users do, except change their account
//! or link another one to it.

use std::net::IpAddr;

use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use cabinet_core::accounts::{User, UserStatus};
use cabinet_core::plugins::{self, Identity};

use super::ApiError;
use crate::AppState;
use crate::sessions::client_address;

pub const SESSION_COOKIE: &str = "mc_session";

#[derive(Clone)]
pub enum Caller {
    User(User),
    Key,
    Plugin(Identity),
}

const NOT_FOR_PLUGINS: &str = "Plugins can't do that.";

/// Everything a plugin may do. Its own source only, so that it can't change what
/// another tool reported.
fn plugin_may(plugin: &Identity, method: &Method, path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["", "api", "plugin", "connect"] => method == Method::GET,
        ["", "api", "wanted"] => method == Method::GET,
        ["", "api", "items", _, "acquisition", source] => {
            let own = plugins::source(plugin.id);
            let encoded = own.replace(':', "%3A");
            (method == Method::PUT || method == Method::DELETE)
                && (*source == own || source.eq_ignore_ascii_case(&encoded))
        }
        ["", "api", "imports"] => method == Method::POST,
        _ => false,
    }
}

fn is_public(path: &str) -> bool {
    path == "/api/health"
        || path == "/api/server-info"
        || path == "/api/openapi.json"
        || path.starts_with("/api/auth/")
}

/// What a media token may read.
fn is_media_read(method: &Method, path: &str) -> bool {
    if method != Method::GET && method != Method::HEAD {
        return false;
    }
    let Some(path) = path.strip_prefix("/api/") else {
        return false;
    };
    let parts: Vec<&str> = path.split('/').collect();
    matches!(
        parts.as_slice(),
        ["artwork", _, _]
            | ["people", _, "photo"]
            | ["files", _, "subtitles", _]
            | ["files", _, "trickplay", _]
            | ["sessions", _, _, _]
            | ["sidecars", _, "subtitles"]
    )
}

const ADMIN_READS: &[&str] = &[
    "/api/acquisitions",
    "/api/activity/stats",
    "/api/api-keys",
    "/api/plugins",
    "/api/auth-providers",
    "/api/webhooks",
    "/api/users",
    "/api/invites",
    "/api/review",
    "/api/folders",
    "/api/libraries/stats",
    "/api/metadata/",
    "/api/tasks",
    "/api/gaps",
    "/api/missing-files",
    "/api/server-settings",
    "/api/monitor",
    "/api/updates",
    "/api/transcoding",
    "/api/flags",
];

/// Changes any signed-in user may make.
fn is_own_change(path: &str) -> bool {
    if path == "/api/me"
        || path.starts_with("/api/me/")
        || path.starts_with("/api/playlists")
        || path.starts_with("/api/sessions/")
    {
        return true;
    }
    if path == "/api/activity/mine/watch" {
        return true;
    }
    // Whole segments, so that `/api/items/4/acquisition/progress` isn't one.
    let parts: Vec<&str> = path.split('/').collect();
    matches!(
        parts.as_slice(),
        ["", "api", "series", _, "view"]
            | ["", "api", "items", _, "played" | "play" | "flags"]
            | ["", "api", "requests", _, "vote" | "comments"]
            | ["", "api", "requests", _, "comments", _]
    )
}

/// What a guest may not do, though other users may.
fn refused_to_guests(method: &Method, path: &str) -> bool {
    // Reading too: it searches the metadata provider, and names people.
    if path.starts_with("/api/me/requests") || path.starts_with("/api/requests") {
        return true;
    }
    if method == Method::GET || method == Method::HEAD {
        return false;
    }
    path == "/api/me" || path.starts_with("/api/me/logins")
}

fn needs_admin(method: &Method, path: &str) -> bool {
    if method == Method::GET || method == Method::HEAD {
        ADMIN_READS.iter().any(|prefix| path.starts_with(prefix))
            || (path.starts_with("/api/items/") && path.ends_with("/events"))
            || (path.starts_with("/api/files/") && path.ends_with("/probe"))
            || (path.starts_with("/api/libraries/") && path.ends_with("/inbox"))
            || (path.starts_with("/api/libraries/") && path.ends_with("/placement-example"))
    } else {
        !is_own_change(path)
    }
}

pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| {
            let (k, v) = pair.trim().split_once('=')?;
            (k == name).then(|| v.to_string())
        })
}

/// The token of the session this request claims: a device's bearer token, or
/// else the session cookie.
pub fn session_token(headers: &HeaderMap) -> Option<String> {
    bearer(headers).or_else(|| cookie(headers, SESSION_COOKIE))
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim().to_string())
}

/// The session cookie's token, unless the request is a device's.
pub fn browser_token(headers: &HeaderMap) -> Option<String> {
    let token = cookie(headers, SESSION_COOKIE);
    token.filter(|_| session_token(headers) == cookie(headers, SESSION_COOKIE))
}

fn api_key(headers: &HeaderMap, uri: &Uri) -> Option<String> {
    let header = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    header.or_else(|| {
        uri.query()
            .and_then(|q| url_param(q, "apikey").or_else(|| url_param(q, "api_key")))
    })
}

async fn identify(
    state: &AppState,
    method: &Method,
    headers: &HeaderMap,
    uri: &Uri,
    address: Option<IpAddr>,
) -> Result<Option<Caller>, ApiError> {
    if let Some(token) = bearer(headers).filter(|t| plugins::is_plugin_token(t)) {
        return match plugins::verify(&state.db, &token).await? {
            Some(plugin) => Ok(Some(Caller::Plugin(plugin))),
            None => Err(ApiError::Unauthorized(
                "That plugin token isn't valid.".into(),
            )),
        };
    }
    if let Some(token) = session_token(headers)
        && let Some(user) =
            cabinet_core::accounts::session_user_at(&state.db, &token, address).await?
    {
        return Ok(Some(Caller::User(user)));
    }
    if let Some(key) = api_key(headers, uri) {
        if cabinet_core::apikeys::verify(&state.db, &key)
            .await?
            .is_some()
        {
            return Ok(Some(Caller::Key));
        }
        return Err(ApiError::Unauthorized("That API key isn't valid.".into()));
    }
    if is_media_read(method, uri.path())
        && let Some(token) = uri.query().and_then(|q| url_param(q, "media_token"))
        && let Some(user) = cabinet_core::accounts::media_token_user(&state.db, &token).await?
    {
        return Ok(Some(Caller::User(user)));
    }
    Ok(None)
}

/// Middleware: identifies the caller and enforces the rules above.
pub async fn require_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();
    if !path.starts_with("/api/") || is_public(&path) {
        return next.run(request).await;
    }
    let address = client_address(request.extensions(), request.headers());
    let caller = match identify(
        &state,
        request.method(),
        request.headers(),
        request.uri(),
        address,
    )
    .await
    {
        Ok(Some(caller)) => caller,
        Ok(None) => {
            return ApiError::Unauthorized("Log in, or send a device token or an API key.".into())
                .into_response();
        }
        Err(e) => return e.into_response(),
    };
    if let Caller::User(user) = &caller
        && user.status != UserStatus::Active
    {
        return ApiError::ForbiddenBecause("Waiting for an admin to let you in.".into())
            .into_response();
    }
    if let Caller::User(user) = &caller
        && user.is_guest()
        && refused_to_guests(request.method(), &path)
    {
        return ApiError::ForbiddenBecause("Guests can't do that.".into()).into_response();
    }
    let refused = match &caller {
        Caller::Key => None,
        Caller::User(user) => (!user.is_admin() && needs_admin(request.method(), &path))
            .then_some(ApiError::Forbidden),
        Caller::Plugin(plugin) => (!plugin_may(plugin, request.method(), &path))
            .then(|| ApiError::ForbiddenBecause(NOT_FOR_PLUGINS.into())),
    };
    if let Some(refused) = refused {
        return refused.into_response();
    }
    request.extensions_mut().insert(caller);
    next.run(request).await
}

fn caller(parts: &Parts) -> Result<Caller, ApiError> {
    parts
        .extensions
        .get::<Caller>()
        .cloned()
        .ok_or_else(|| ApiError::Unauthorized("Log in first.".into()))
}

/// The user per-user state belongs to: the signed-in user, or for an API key,
/// the first admin.
pub struct Viewer(pub i64);

impl FromRequestParts<AppState> for Viewer {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match caller(parts)? {
            Caller::User(user) => Ok(Viewer(user.id)),
            Caller::Key => cabinet_core::catalog::default_user(&state.db)
                .await?
                .map(Viewer)
                .ok_or_else(|| ApiError::BadRequest("There are no users yet.".into())),
            Caller::Plugin(_) => Err(ApiError::ForbiddenBecause(NOT_FOR_PLUGINS.into())),
        }
    }
}

/// The viewer plus whether they're an admin (API keys are).
pub struct Actor(pub cabinet_core::playlists::Actor);

impl FromRequestParts<AppState> for Actor {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let admin = match caller(parts)? {
            Caller::User(user) => user.is_admin(),
            Caller::Key => true,
            Caller::Plugin(_) => return Err(ApiError::ForbiddenBecause(NOT_FOR_PLUGINS.into())),
        };
        let Viewer(user) = Viewer::from_request_parts(parts, state).await?;
        Ok(Actor(cabinet_core::playlists::Actor { user, admin }))
    }
}

/// What a caller had when they asked, for a response that stays open to look
/// whether they still do.
#[derive(Clone)]
pub struct Access {
    /// The session's user and whether they're an admin, with its token.
    session: Option<(i64, bool, String)>,
    /// Otherwise it was this API key.
    key: Option<String>,
}

impl Access {
    pub fn session(user: &User, token: &str) -> Access {
        Access {
            session: Some((user.id, user.is_admin(), token.into())),
            key: None,
        }
    }

    /// False once they're signed out, turned off or have another role, or the
    /// key is gone. A database that can't answer changes nothing.
    pub async fn unchanged(&self, db: &sqlx::SqlitePool) -> bool {
        let unchanged = match (&self.session, &self.key) {
            (Some((id, admin, token)), _) => cabinet_core::accounts::peek_session(db, token)
                .await
                .map(|user| {
                    user.is_some_and(|u| {
                        u.id == *id && u.is_admin() == *admin && u.status == UserStatus::Active
                    })
                }),
            (None, Some(key)) => cabinet_core::apikeys::verify(db, key)
                .await
                .map(|key| key.is_some()),
            (None, None) => Ok(false),
        };
        unchanged.unwrap_or(true)
    }
}

impl FromRequestParts<AppState> for Access {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match caller(parts)? {
            Caller::User(user) => {
                let token = session_token(&parts.headers).unwrap_or_default();
                Ok(Access::session(&user, &token))
            }
            Caller::Key => Ok(Access {
                session: None,
                key: api_key(&parts.headers, &parts.uri),
            }),
            Caller::Plugin(_) => Err(ApiError::ForbiddenBecause(NOT_FOR_PLUGINS.into())),
        }
    }
}

/// Whether the caller may see absolute paths on the server, for endpoints that
/// plugins may use too: admins, API keys and plugins do.
pub struct SeesServerPaths(pub bool);

impl FromRequestParts<AppState> for SeesServerPaths {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(SeesServerPaths(match caller(parts)? {
            Caller::User(user) => user.is_admin(),
            Caller::Key | Caller::Plugin(_) => true,
        }))
    }
}

/// A response as the caller may see it: absolute paths on the server are for
/// admins (`cabinet_core::server_paths`).
pub fn for_viewer<T: cabinet_core::server_paths::HideServerPaths>(mut value: T, admin: bool) -> T {
    if !admin {
        value.hide_server_paths();
    }
    value
}

/// Who to credit with a change in the activity log: the signed-in user, or no
/// one for an API key.
pub struct ActingUser(pub Option<i64>);

impl FromRequestParts<AppState> for ActingUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match caller(parts)? {
            Caller::User(user) => Ok(ActingUser(Some(user.id))),
            Caller::Key => Ok(ActingUser(None)),
            Caller::Plugin(_) => Err(ApiError::ForbiddenBecause(NOT_FOR_PLUGINS.into())),
        }
    }
}

/// A signed-in user; API keys don't count.
pub struct SignedIn(pub User);

impl FromRequestParts<AppState> for SignedIn {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match caller(parts)? {
            Caller::User(user) => Ok(SignedIn(user)),
            Caller::Key => Err(ApiError::BadRequest(
                "This needs a signed-in user, not an API key.".into(),
            )),
            Caller::Plugin(_) => Err(ApiError::ForbiddenBecause(NOT_FOR_PLUGINS.into())),
        }
    }
}

/// A plugin, by its token.
pub struct PluginCaller(pub Identity);

impl FromRequestParts<AppState> for PluginCaller {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match caller(parts)? {
            Caller::Plugin(plugin) => Ok(PluginCaller(plugin)),
            Caller::User(_) | Caller::Key => {
                Err(ApiError::BadRequest("This needs a plugin's token.".into()))
            }
        }
    }
}

/// Whoever may hand a file over: a plugin, or a tool with a valid API key.
pub struct Importer;

impl FromRequestParts<AppState> for Importer {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if !matches!(caller(parts)?, Caller::Plugin(_)) {
            ApiKeyAuth::from_request_parts(parts, state).await?;
        }
        Ok(Importer)
    }
}

/// Extractor for endpoints made for tools: requires a valid API key.
pub struct ApiKeyAuth;

impl FromRequestParts<AppState> for ApiKeyAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Some(key) = api_key(&parts.headers, &parts.uri) else {
            return Err(ApiError::Unauthorized(
                "An API key is required: X-Api-Key header or ?apikey=.".into(),
            ));
        };
        match cabinet_core::apikeys::verify(&state.db, &key).await? {
            Some(_) => Ok(ApiKeyAuth),
            None => Err(ApiError::Unauthorized("That API key isn't valid.".into())),
        }
    }
}

fn url_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy() {
        assert!(!needs_admin(&Method::GET, "/api/series/1"));
        assert!(needs_admin(&Method::GET, "/api/api-keys"));
        assert!(needs_admin(&Method::GET, "/api/folders?path=/"));
        assert!(needs_admin(&Method::GET, "/api/items/4/events"));
        assert!(needs_admin(&Method::GET, "/api/files/3/probe"));
        assert!(needs_admin(&Method::GET, "/api/transcoding"));
        assert!(needs_admin(
            &Method::GET,
            "/api/libraries/1/placement-example"
        ));
        assert!(!needs_admin(&Method::GET, "/api/libraries"));
        assert!(needs_admin(&Method::GET, "/api/libraries/stats"));
        assert!(!needs_admin(&Method::GET, "/api/activity"));
        assert!(needs_admin(&Method::GET, "/api/activity/stats?days=7"));
        assert!(needs_admin(&Method::PUT, "/api/transcoding"));
        assert!(needs_admin(&Method::DELETE, "/api/files/3/links/4"));
        assert!(needs_admin(&Method::POST, "/api/libraries"));
        assert!(needs_admin(&Method::PUT, "/api/libraries/order"));
        assert!(needs_admin(&Method::PATCH, "/api/items/4"));
        assert!(!needs_admin(&Method::PUT, "/api/series/1/view"));
        assert!(needs_admin(&Method::PUT, "/api/items/4/progress"));
        assert!(!needs_admin(&Method::PUT, "/api/sessions/abc/progress"));
        assert!(!needs_admin(&Method::PUT, "/api/sessions/abc/plan"));
        assert!(!needs_admin(&Method::POST, "/api/items/4/play"));
        assert!(needs_admin(
            &Method::PUT,
            "/api/items/4/acquisition/progress"
        ));
        assert!(needs_admin(
            &Method::DELETE,
            "/api/items/4/acquisition/played"
        ));
        assert!(needs_admin(&Method::PUT, "/api/items/4/acquisition/play"));
        assert!(!needs_admin(&Method::POST, "/api/items/4/flags"));
        assert!(needs_admin(&Method::POST, "/api/items/4/acquisition/flags"));
        assert!(needs_admin(&Method::GET, "/api/flags"));
        assert!(needs_admin(&Method::PUT, "/api/flags/3"));
        assert!(!needs_admin(&Method::POST, "/api/me/requests"));
        assert!(!needs_admin(&Method::GET, "/api/requests"));
        assert!(!needs_admin(&Method::PUT, "/api/requests/3/vote"));
        assert!(!needs_admin(&Method::POST, "/api/requests/3/comments"));
        assert!(!needs_admin(&Method::DELETE, "/api/requests/3/comments/4"));
        assert!(needs_admin(&Method::PUT, "/api/requests/3"));
        assert!(needs_admin(&Method::PUT, "/api/series/1/x/view"));
        assert!(!needs_admin(&Method::DELETE, "/api/sessions/abc"));
        assert!(!needs_admin(&Method::POST, "/api/playlists"));
        assert!(!needs_admin(&Method::PATCH, "/api/me"));
        assert!(!needs_admin(&Method::DELETE, "/api/me/logins/3"));
        assert!(needs_admin(&Method::GET, "/api/invites"));
        assert!(needs_admin(&Method::POST, "/api/invites"));
        assert!(needs_admin(&Method::DELETE, "/api/invites/3"));
        assert!(needs_admin(&Method::POST, "/api/users/3/password-link"));
        assert!(needs_admin(&Method::GET, "/api/auth-providers"));
        assert!(needs_admin(&Method::POST, "/api/auth-providers"));
        assert!(needs_admin(&Method::POST, "/api/auth-providers/try"));
        assert!(needs_admin(&Method::GET, "/api/auth-providers/tests/abc"));
        assert!(needs_admin(&Method::PUT, "/api/auth-settings"));
        assert!(needs_admin(&Method::GET, "/api/server-settings"));
        assert!(needs_admin(&Method::PUT, "/api/server-settings"));
        assert!(!needs_admin(&Method::GET, "/api/motd"));
        assert!(!is_public("/api/motd"));
        assert!(needs_admin(&Method::PUT, "/api/users/2/status"));
        assert!(is_public("/api/auth/oidc/authentik/callback"));
        assert!(!is_public("/api/auth-providers"));
        assert!(needs_admin(&Method::PATCH, "/api/users/2"));
        assert!(!needs_admin(&Method::GET, "/api/activity"));
        assert!(!needs_admin(&Method::DELETE, "/api/activity/mine/watch"));
        assert!(needs_admin(&Method::DELETE, "/api/activity/3"));
        assert!(needs_admin(&Method::GET, "/api/tasks"));
        assert!(needs_admin(&Method::GET, "/api/tasks/3"));
        assert!(needs_admin(&Method::POST, "/api/tasks/3/cancel"));
        assert!(needs_admin(&Method::POST, "/api/items/4/fetchers/2/retry"));
        assert!(needs_admin(&Method::POST, "/api/fetchers/2/retry"));
        assert!(needs_admin(&Method::POST, "/api/libraries/3/thumbnails"));
        assert!(!needs_admin(&Method::GET, "/api/artwork/3/thumbnail"));
        assert!(!needs_admin(&Method::GET, "/api/me/devices"));
        assert!(!needs_admin(&Method::DELETE, "/api/me/devices/3"));
        assert!(!needs_admin(&Method::POST, "/api/me/pair"));
        assert!(!needs_admin(&Method::POST, "/api/me/media-token"));
        assert!(is_public("/api/server-info"));
        assert!(is_public("/api/auth/pair"));
        assert!(is_public("/api/auth/pair/poll"));
        assert!(is_public("/api/auth/guest"));
        assert!(is_public("/api/auth/device/guest"));
        assert!(!is_public("/api/me/pair"));
    }

    #[test]
    fn plugins_reach_only_whats_listed() {
        let plugin = Identity {
            id: 4,
            ..Identity::default()
        };
        let mut allowed = Vec::new();
        let spec = serde_json::to_value(crate::api::spec()).unwrap();
        for (path, methods) in spec["paths"].as_object().unwrap() {
            let real = path.replace("{source}", "plugin:4").replace("{id}", "4");
            for method in methods.as_object().unwrap().keys() {
                let method: Method = method.to_uppercase().parse().unwrap();
                if plugin_may(&plugin, &method, &real) {
                    allowed.push(format!("{method} {path}"));
                }
            }
        }
        allowed.sort();
        assert_eq!(
            allowed,
            [
                "DELETE /api/items/{id}/acquisition/{source}",
                "GET /api/plugin/connect",
                "GET /api/wanted",
                "POST /api/imports",
                "PUT /api/items/{id}/acquisition/{source}",
            ]
        );
        assert!(needs_admin(&Method::GET, "/api/plugins"));
        assert!(needs_admin(&Method::GET, "/api/acquisitions"));
        assert!(needs_admin(&Method::PUT, "/api/plugins/4/settings"));
    }

    #[test]
    fn plugins_report_as_themselves_only() {
        let plugin = Identity {
            id: 4,
            ..Identity::default()
        };
        let may = |source: &str| {
            let path = format!("/api/items/tmdb:1/acquisition/{source}");
            plugin_may(&plugin, &Method::PUT, &path)
        };
        assert!(may("plugin:4"));
        assert!(may("plugin%3A4"));
        assert!(may("plugin%3a4"));
        for other in [
            "sonarr",
            "plugin:5",
            "plugin:44",
            "plugin%3A5",
            "",
            "plugin:4/x",
        ] {
            assert!(!may(other), "{other}");
        }
    }

    #[test]
    fn guests_keep_their_account_as_it_is() {
        assert!(refused_to_guests(&Method::PATCH, "/api/me"));
        assert!(refused_to_guests(&Method::POST, "/api/me/requests"));
        assert!(refused_to_guests(&Method::GET, "/api/me/requests/titles"));
        assert!(refused_to_guests(&Method::GET, "/api/requests"));
        assert!(refused_to_guests(&Method::DELETE, "/api/me/logins/3"));
        assert!(!refused_to_guests(&Method::GET, "/api/me"));
        assert!(!refused_to_guests(&Method::GET, "/api/me/logins"));
        assert!(!refused_to_guests(&Method::POST, "/api/me/media-token"));
        assert!(!refused_to_guests(&Method::POST, "/api/me/pair"));
        assert!(!refused_to_guests(
            &Method::PUT,
            "/api/sessions/abc/progress"
        ));
        assert!(!refused_to_guests(&Method::POST, "/api/playlists"));
    }

    #[test]
    fn media_tokens_reach_media_only() {
        for path in [
            "/api/artwork/3/poster",
            "/api/people/3/photo",
            "/api/sessions/abc/1/stream",
            "/api/files/3/subtitles/2",
            "/api/files/3/trickplay/0.jpg",
            "/api/sessions/abc/1/index.m3u8",
            "/api/sidecars/3/subtitles",
        ] {
            assert!(is_media_read(&Method::GET, path), "{path}");
            assert!(is_media_read(&Method::HEAD, path), "{path}");
            assert!(!is_media_read(&Method::POST, path), "{path}");
            assert!(!is_media_read(&Method::DELETE, path), "{path}");
        }
        for path in [
            "/api/me",
            "/api/me/media-token",
            "/api/me/devices",
            "/api/home",
            "/api/users",
            "/api/api-keys",
            // A session's stats tell admins the ffmpeg command, and DELETE stops it.
            "/api/sessions/abc",
            "/api/sessions/abc/progress",
            "/api/files/3/probe",
            "/api/sessions/abc/1/stream/extra",
            "/api/artwork/3",
            "/artwork/3/poster",
        ] {
            assert!(!is_media_read(&Method::GET, path), "{path}");
        }
    }

    #[test]
    fn session_tokens_come_from_the_header_or_the_cookie() {
        let headers = |pairs: &[(&'static str, &'static str)]| {
            let mut map = HeaderMap::new();
            for (name, value) in pairs {
                map.insert(*name, value.parse().unwrap());
            }
            map
        };
        assert_eq!(session_token(&headers(&[])), None);
        assert_eq!(
            session_token(&headers(&[("authorization", "Bearer abc")])).as_deref(),
            Some("abc")
        );
        assert_eq!(
            session_token(&headers(&[("authorization", "bearer abc")])).as_deref(),
            Some("abc")
        );
        assert_eq!(
            session_token(&headers(&[("cookie", "mc_session=def")])).as_deref(),
            Some("def")
        );
        assert_eq!(
            session_token(&headers(&[
                ("authorization", "Bearer abc"),
                ("cookie", "mc_session=def")
            ]))
            .as_deref(),
            Some("abc")
        );
        // Only a browser's cookie is renewed, not a device's token.
        assert_eq!(
            browser_token(&headers(&[("cookie", "mc_session=def")])).as_deref(),
            Some("def")
        );
        assert_eq!(
            browser_token(&headers(&[
                ("authorization", "Bearer abc"),
                ("cookie", "mc_session=def")
            ])),
            None
        );
        // Another scheme, such as a proxy's own password, isn't a device token.
        assert_eq!(
            session_token(&headers(&[
                ("authorization", "Basic abc"),
                ("cookie", "mc_session=def")
            ]))
            .as_deref(),
            Some("def")
        );
    }
}
