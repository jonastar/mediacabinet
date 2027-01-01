//! Plugins: managing them, and the connection they make (`docs/plugins.md`).

use std::collections::BTreeMap;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::Response;
use cabinet_core::catalog;
use cabinet_core::plugins::protocol::{
    FetcherCancel, FetcherCapability, FetcherPick, FetcherResults, FetcherRetry, FetcherSearch,
    FetcherSearchSeries, PickedEpisode, PluginSettingsCheck, PluginSettingsCheckResult,
};
use cabinet_core::plugins::{self, FoundResults, NewPlugin, Plugin, PluginError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use super::ApiError;
use super::activity::config_changed;
use super::auth::{ActingUser, PluginCaller};
use super::error::ErrorBody;
use super::integration::{PositionQuery, resolve};
use crate::AppState;
use crate::plugins::TOKEN_REVOKED;
use crate::rpc::{self, CallError, Peer};

/// How long a plugin has to check its settings.
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const SEARCH_TIMEOUT: Duration = Duration::from_secs(30);
/// How long it has to accept, cancel or retry a job.
const JOB_TIMEOUT: Duration = Duration::from_secs(10);

impl From<PluginError> for ApiError {
    fn from(err: PluginError) -> Self {
        match err {
            PluginError::NotFound => ApiError::NotFound,
            PluginError::Invalid(m) => ApiError::BadRequest(m),
            PluginError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

fn away() -> ApiError {
    ApiError::Conflict("The plugin isn't connected.".into())
}

/// Why asking plugin `id` something failed, for the admin who asked.
fn call_failed(id: i64, error: CallError) -> ApiError {
    match error {
        CallError::Disconnected => away(),
        CallError::TimedOut => ApiError::Unavailable("The plugin didn't answer in time.".into()),
        CallError::Refused(e) if e.message.trim().is_empty() => {
            ApiError::Unavailable(format!("The plugin answered with error {}.", e.code))
        }
        CallError::Refused(e) => ApiError::Unavailable(format!("The plugin says: {}", e.message)),
        CallError::Unreadable(e) => {
            tracing::warn!(plugin = id, error = e, "unreadable answer from a plugin");
            ApiError::Unavailable("The plugin's answer couldn't be read.".into())
        }
    }
}

fn connected(state: &AppState, mut plugin: Plugin) -> Plugin {
    plugin.connected = state.plugins.is_connected(plugin.id);
    plugin
}

/// Where a plugin connects, with its token as `Authorization: Bearer`: a
/// WebSocket carrying JSON-RPC 2.0. The messages are the `Plugin…` schemas.
#[utoipa::path(
    get,
    path = "/plugin/connect",
    tag = "plugins",
    responses(
        (status = 101, description = "A WebSocket"),
        (status = 400, body = ErrorBody),
        (status = 401, body = ErrorBody)
    )
)]
pub async fn connect(
    PluginCaller(plugin): PluginCaller,
    State(state): State<AppState>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade
        .max_message_size(rpc::MAX_MESSAGE)
        .max_frame_size(rpc::MAX_MESSAGE)
        .on_upgrade(move |socket| async move {
            state
                .plugins
                .serve(socket, state.db.clone(), plugin, state.shutdown.clone())
                .await;
        })
}

#[utoipa::path(
    get,
    operation_id = "list_plugins",
    path = "/plugins",
    tag = "plugins",
    responses((status = 200, body = Vec<Plugin>))
)]
pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<Plugin>>, ApiError> {
    let plugins = plugins::list(&state.db).await?;
    Ok(Json(
        plugins.into_iter().map(|p| connected(&state, p)).collect(),
    ))
}

#[derive(Deserialize, ToSchema)]
pub struct AddPlugin {
    name: String,
}

/// Adds a plugin. Its token is in the response only; give it to the plugin.
#[utoipa::path(
    post,
    path = "/plugins",
    tag = "plugins",
    request_body = AddPlugin,
    responses((status = 201, body = NewPlugin), (status = 400, body = ErrorBody))
)]
pub async fn add_plugin(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Json(body): Json<AddPlugin>,
) -> Result<(StatusCode, Json<NewPlugin>), ApiError> {
    let added = plugins::create(&state.db, &body.name).await?;
    let Plugin { id, name, .. } = &added.plugin;
    config_changed(&state, actor, "plugin", "created", *id, Some(name), &[]).await;
    Ok((StatusCode::CREATED, Json(added)))
}

/// Removes a plugin with its token, settings and acquisition reports.
#[utoipa::path(
    delete,
    path = "/plugins/{id}",
    tag = "plugins",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn remove_plugin(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let name = plugins::get(&state.db, id).await?.name;
    let removed = plugins::remove(&state.db, id).await;
    state.plugins.close(id, TOKEN_REVOKED);
    removed?;
    config_changed(&state, actor, "plugin", "removed", id, Some(&name), &[]).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Gives a plugin a new token. The old one stops working at once.
#[utoipa::path(
    post,
    path = "/plugins/{id}/token",
    tag = "plugins",
    params(("id" = i64, Path)),
    responses((status = 200, body = NewPlugin), (status = 404, body = ErrorBody))
)]
pub async fn renew_plugin_token(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
) -> Result<Json<NewPlugin>, ApiError> {
    let renewed = plugins::renew_token(&state.db, id).await?;
    state.plugins.close(id, TOKEN_REVOKED);
    let name = &renewed.plugin.name;
    config_changed(
        &state,
        actor,
        "plugin",
        "changed",
        id,
        Some(name),
        &["token"],
    )
    .await;
    Ok(Json(renewed))
}

#[derive(Deserialize, ToSchema)]
pub struct PluginSettingsUpdate {
    /// Values by key. Null clears one; those left out stay as they are.
    settings: BTreeMap<String, Value>,
}

#[derive(Serialize, ToSchema)]
pub struct PluginSettingsSaved {
    /// False if there were errors; nothing was changed then.
    saved: bool,
    /// What's wrong, by setting key.
    errors: BTreeMap<String, String>,
}

/// Changes a plugin's settings, once the plugin has checked them. It has to be
/// connected.
#[utoipa::path(
    put,
    path = "/plugins/{id}/settings",
    tag = "plugins",
    params(("id" = i64, Path)),
    request_body = PluginSettingsUpdate,
    responses(
        (status = 200, body = PluginSettingsSaved),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn set_plugin_settings(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<PluginSettingsUpdate>,
) -> Result<Json<PluginSettingsSaved>, ApiError> {
    let fields: Vec<String> = body.settings.keys().cloned().collect();
    let draft = plugins::draft_settings(&state.db, id, body.settings).await?;
    let peer = state.plugins.peer(id).ok_or_else(away)?;
    let mut errors = draft.errors.clone();
    if errors.is_empty() {
        let check = PluginSettingsCheck {
            settings: draft.effective.clone(),
        };
        let checked = peer
            .request::<PluginSettingsCheckResult>("settings.check", check, CHECK_TIMEOUT)
            .await;
        errors = match checked {
            Ok(result) => result.errors,
            // It has nothing to check.
            Err(CallError::Refused(e)) if e.code == rpc::METHOD_NOT_FOUND => BTreeMap::new(),
            Err(e) => return Err(call_failed(id, e)),
        };
    }
    if !errors.is_empty() {
        return Ok(Json(PluginSettingsSaved {
            saved: false,
            errors,
        }));
    }
    plugins::save_settings(&state.db, id, &draft).await?;
    state.plugins.tell_state(&state.db, id).await?;
    let name = plugins::get(&state.db, id).await?.name;
    let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
    config_changed(&state, actor, "plugin", "changed", id, Some(&name), &fields).await;
    Ok(Json(PluginSettingsSaved {
        saved: true,
        errors,
    }))
}

// ── Fetchers ───────────────────────────────────────────────────────────────

/// A connected fetcher that `can` do what's asked, and all it can do.
async fn fetcher(
    state: &AppState,
    id: i64,
    can: impl Fn(&FetcherCapability) -> bool,
) -> Result<(Peer, FetcherCapability), ApiError> {
    let plugin = plugins::get(&state.db, id).await?;
    let able = plugin
        .about
        .and_then(|a| a.capabilities.fetcher)
        .filter(|f| can(f))
        .ok_or_else(|| ApiError::Conflict("The plugin can't do that.".into()))?;
    Ok((state.plugins.peer(id).ok_or_else(away)?, able))
}

/// Has a plugin get something it found.
async fn pick(peer: &Peer, plugin: i64, pick: FetcherPick) -> Result<StatusCode, ApiError> {
    peer.request::<Value>("fetcher.pick", pick, JOB_TIMEOUT)
        .await
        .map_err(|e| match e {
            // Not sent again: it may have been accepted all the same.
            CallError::TimedOut => ApiError::Unavailable(
                "The plugin didn't answer in time. It may still be getting it.".into(),
            ),
            e => call_failed(plugin, e),
        })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Asks a plugin what it can get for an episode or movie, wanted or not.
#[utoipa::path(
    post,
    path = "/items/{id}/fetchers/{plugin}/search",
    tag = "plugins",
    params(("id" = String, Path, description = "A reference: an item ID, item:<id>, or <provider>:<id> such as tmdb:57243"), ("plugin" = i64, Path), PositionQuery),
    responses(
        (status = 200, body = FoundResults),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_search(
    State(state): State<AppState>,
    Path((r, plugin)): Path<(String, i64)>,
    Query(position): Query<PositionQuery>,
) -> Result<Json<FoundResults>, ApiError> {
    let id = resolve(&state, &r, &position).await?;
    let item = plugins::item(&state.db, id).await?;
    let (peer, can) = fetcher(&state, plugin, |f| f.search).await?;
    let series = match item.series_id.filter(|_| can.packs) {
        Some(series) => Some(plugins::series(&state.db, series, catalog::now()).await?),
        None => None,
    };
    let search = FetcherSearch {
        item,
        series: series.as_ref().map(|s| s.told.clone()),
    };
    let found: FetcherResults = peer
        .request("fetcher.search", search, SEARCH_TIMEOUT)
        .await
        .map_err(|e| call_failed(plugin, e))?;
    let mut found = plugins::tidy_results(found);
    Ok(Json(match series {
        Some(series) => series.found(found, Some(id)),
        None => {
            for result in &mut found.results {
                result.covers = None;
            }
            FoundResults {
                results: found.results,
                episodes: Vec::new(),
            }
        }
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct SearchSeries {
    /// The episodes to find, by item ID.
    episodes: Vec<i64>,
}

/// Asks a plugin what it can get for some of a series' episodes, such as those
/// that are missing. The plugin needs the `packs` capability.
#[utoipa::path(
    post,
    path = "/series/{id}/fetchers/{plugin}/search",
    tag = "plugins",
    params(("id" = i64, Path), ("plugin" = i64, Path)),
    request_body = SearchSeries,
    responses(
        (status = 200, body = FoundResults),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_search_series(
    State(state): State<AppState>,
    Path((id, plugin)): Path<(i64, i64)>,
    Json(body): Json<SearchSeries>,
) -> Result<Json<FoundResults>, ApiError> {
    let series = plugins::series(&state.db, id, catalog::now()).await?;
    series.check(body.episodes.iter().copied())?;
    let (peer, _) = fetcher(&state, plugin, |f| f.search && f.packs).await?;
    let search = FetcherSearchSeries {
        series: series.told.clone(),
        find: body.episodes,
    };
    let found = peer
        .request("fetcher.search_series", search, SEARCH_TIMEOUT)
        .await
        .map_err(|e| call_failed(plugin, e))?;
    Ok(Json(series.found(plugins::tidy_results(found), None)))
}

#[derive(Deserialize, ToSchema)]
pub struct PickResult {
    /// The result's `id`, as the search gave it.
    result_id: String,
    /// What to get from a pack, and which files to replace. Left out for a result
    /// that's only the episode or movie searched for.
    #[serde(default)]
    episodes: Vec<PickedEpisode>,
    /// Without `episodes`, for an episode or movie that has a file: whether to
    /// replace it, or keep both.
    replace: Option<bool>,
}

/// Has a plugin get one of the results it found. It reports how that goes as an
/// acquisition of the item.
#[utoipa::path(
    post,
    path = "/items/{id}/fetchers/{plugin}/pick",
    tag = "plugins",
    params(("id" = String, Path, description = "A reference: an item ID, item:<id>, or <provider>:<id> such as tmdb:57243"), ("plugin" = i64, Path), PositionQuery),
    request_body = PickResult,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_pick(
    State(state): State<AppState>,
    Path((r, plugin)): Path<(String, i64)>,
    Query(position): Query<PositionQuery>,
    Json(body): Json<PickResult>,
) -> Result<StatusCode, ApiError> {
    let id = resolve(&state, &r, &position).await?;
    let item = plugins::item(&state.db, id).await?;
    let episodes = plugins::tidy_picked(body.episodes);
    let is_pack = !episodes.is_empty();
    let mut series_id = None;
    if is_pack {
        let Some(series) = item.series_id else {
            return Err(ApiError::BadRequest("Only a series has episodes.".into()));
        };
        plugins::series(&state.db, series, catalog::now())
            .await?
            .check(episodes.iter().map(|e| e.item_id))?;
        series_id = Some(series);
    }
    let (peer, _) = fetcher(&state, plugin, |f| f.search && (f.packs || !is_pack)).await?;
    let wanted = FetcherPick {
        item: Some(item),
        result_id: body.result_id,
        replace: body.replace.filter(|_| !is_pack),
        series_id,
        episodes,
    };
    pick(&peer, plugin, wanted).await
}

/// Has a plugin get episodes from one of the results it found for a series.
#[utoipa::path(
    post,
    path = "/series/{id}/fetchers/{plugin}/pick",
    tag = "plugins",
    params(("id" = i64, Path), ("plugin" = i64, Path)),
    request_body = PickResult,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_pick_series(
    State(state): State<AppState>,
    Path((id, plugin)): Path<(i64, i64)>,
    Json(body): Json<PickResult>,
) -> Result<StatusCode, ApiError> {
    let episodes = plugins::tidy_picked(body.episodes);
    plugins::series(&state.db, id, catalog::now())
        .await?
        .check(episodes.iter().map(|e| e.item_id))?;
    let (peer, _) = fetcher(&state, plugin, |f| f.search && f.packs).await?;
    let wanted = FetcherPick {
        item: None,
        result_id: body.result_id,
        replace: None,
        series_id: Some(id),
        episodes,
    };
    pick(&peer, plugin, wanted).await
}

/// Has a plugin stop getting an item.
#[utoipa::path(
    post,
    path = "/items/{id}/fetchers/{plugin}/cancel",
    tag = "plugins",
    params(("id" = String, Path, description = "A reference: an item ID, item:<id>, or <provider>:<id> such as tmdb:57243"), ("plugin" = i64, Path), PositionQuery),
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_cancel(
    State(state): State<AppState>,
    Path((r, plugin)): Path<(String, i64)>,
    Query(position): Query<PositionQuery>,
) -> Result<StatusCode, ApiError> {
    let item_id = resolve(&state, &r, &position).await?;
    let cancel = FetcherCancel {
        item_id: Some(item_id),
        group: None,
    };
    stop(&state, plugin, cancel).await
}

#[derive(Deserialize, ToSchema)]
pub struct FetcherGroup {
    /// The group's `id`, from the plugin's reports.
    group: String,
}

/// Has a plugin stop getting what's left of a group, such as a season.
#[utoipa::path(
    post,
    path = "/fetchers/{plugin}/cancel",
    tag = "plugins",
    params(("plugin" = i64, Path)),
    request_body = FetcherGroup,
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_cancel_group(
    State(state): State<AppState>,
    Path(plugin): Path<i64>,
    Json(body): Json<FetcherGroup>,
) -> Result<StatusCode, ApiError> {
    let cancel = FetcherCancel {
        item_id: None,
        group: Some(body.group),
    };
    stop(&state, plugin, cancel).await
}

async fn stop(
    state: &AppState,
    plugin: i64,
    cancel: FetcherCancel,
) -> Result<StatusCode, ApiError> {
    let is_group = cancel.group.is_some();
    let (peer, _) = fetcher(state, plugin, |f| f.cancel && (f.packs || !is_group)).await?;
    peer.request::<Value>("fetcher.cancel", cancel, JOB_TIMEOUT)
        .await
        .map_err(|e| call_failed(plugin, e))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Has a plugin try again to get an item that failed.
#[utoipa::path(
    post,
    path = "/items/{id}/fetchers/{plugin}/retry",
    tag = "plugins",
    params(("id" = String, Path, description = "A reference: an item ID, item:<id>, or <provider>:<id> such as tmdb:57243"), ("plugin" = i64, Path), PositionQuery),
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_retry(
    State(state): State<AppState>,
    Path((r, plugin)): Path<(String, i64)>,
    Query(position): Query<PositionQuery>,
) -> Result<StatusCode, ApiError> {
    let item_id = resolve(&state, &r, &position).await?;
    let retry = FetcherRetry {
        item_id: Some(item_id),
        group: None,
    };
    try_again(&state, plugin, retry).await
}

/// Has a plugin try again what failed of a group, such as a season.
#[utoipa::path(
    post,
    path = "/fetchers/{plugin}/retry",
    tag = "plugins",
    params(("plugin" = i64, Path)),
    request_body = FetcherGroup,
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn fetcher_retry_group(
    State(state): State<AppState>,
    Path(plugin): Path<i64>,
    Json(body): Json<FetcherGroup>,
) -> Result<StatusCode, ApiError> {
    let retry = FetcherRetry {
        item_id: None,
        group: Some(body.group),
    };
    try_again(&state, plugin, retry).await
}

async fn try_again(
    state: &AppState,
    plugin: i64,
    retry: FetcherRetry,
) -> Result<StatusCode, ApiError> {
    let is_group = retry.group.is_some();
    let (peer, _) = fetcher(state, plugin, |f| f.retry && (f.packs || !is_group)).await?;
    peer.request::<Value>("fetcher.retry", retry, JOB_TIMEOUT)
        .await
        .map_err(|e| call_failed(plugin, e))?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use futures::{SinkExt, StreamExt};
    use serde_json::json;
    use tempfile::TempDir;
    use tokio::sync::watch;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tower::ServiceExt;

    use super::*;

    /// A server with one movie, item 1, and an admin's API key.
    struct Server {
        app: Router,
        db: sqlx::SqlitePool,
        key: String,
        url: String,
        _stop: watch::Sender<bool>,
        _dir: TempDir,
    }

    async fn server() -> Server {
        let dir = tempfile::tempdir().unwrap();
        let db = cabinet_core::db::open(&dir.path().join("cabinet.db"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO library (id, name, kind) VALUES (1, 'Movies', 'movies');
             INSERT INTO item (id, library_id, kind, title) VALUES (1, 1, 'movie', 'A');",
        )
        .execute(&db)
        .await
        .unwrap();
        let key = cabinet_core::apikeys::create(&db, "test")
            .await
            .unwrap()
            .secret;
        let (stop, shutdown) = watch::channel(false);
        let state = AppState::for_tests(db.clone(), dir.path(), shutdown).await;
        let app = crate::api::router(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let served = app.clone();
        tokio::spawn(async move { axum::serve(listener, served).await.unwrap() });
        Server {
            app,
            db,
            key,
            url,
            _stop: stop,
            _dir: dir,
        }
    }

    impl Server {
        /// Connects a plugin that can do `fetcher`. It answers each request with
        /// the params it got as an error, or accepts those for item 1.
        async fn plugin(&self, fetcher: Value) -> i64 {
            let added = plugins::create(&self.db, "Test").await.unwrap();
            let mut request = format!("{}/api/plugin/connect", self.url)
                .into_client_request()
                .unwrap();
            let bearer = format!("Bearer {}", added.token).parse().unwrap();
            request.headers_mut().insert("authorization", bearer);
            let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            let hello = json!({
                "jsonrpc": "2.0", "id": 1, "method": "hello",
                "params": {
                    "protocol": 1, "name": "Test", "version": "1",
                    "capabilities": { "fetcher": fetcher },
                },
            });
            socket.send(Message::text(hello.to_string())).await.unwrap();
            let answer = socket.next().await.unwrap().unwrap();
            assert!(answer.to_text().unwrap().contains("result"), "{answer}");
            tokio::spawn(async move {
                while let Some(Ok(message)) = socket.next().await {
                    let Ok(asked) = serde_json::from_slice::<Value>(&message.into_data()) else {
                        continue;
                    };
                    let mut answer = json!({ "jsonrpc": "2.0", "id": asked["id"] });
                    if asked["params"] == json!({ "item_id": 1 }) {
                        answer["result"] = json!({});
                    } else {
                        let said = format!("{} {}", asked["method"], asked["params"]);
                        answer["error"] = json!({ "code": 1, "message": said });
                    }
                    let _ = socket.send(Message::text(answer.to_string())).await;
                }
            });
            added.plugin.id
        }

        async fn post(&self, path: &str, key: Option<&str>, body: Value) -> (u16, Value) {
            let mut request = Request::post(path).header("content-type", "application/json");
            if let Some(key) = key {
                request = request.header("x-api-key", key);
            }
            let request = request.body(Body::from(body.to_string())).unwrap();
            let response = self.app.clone().oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice(&bytes).unwrap_or_default())
        }

        async fn retry(&self, plugin: i64) -> (u16, Value) {
            let path = format!("/api/items/1/fetchers/{plugin}/retry");
            self.post(&path, Some(&self.key), Value::Null).await
        }

        async fn retry_group(&self, plugin: i64) -> (u16, Value) {
            let path = format!("/api/fetchers/{plugin}/retry");
            self.post(&path, Some(&self.key), json!({ "group": "job-17" }))
                .await
        }
    }

    #[tokio::test]
    async fn retry_reaches_the_plugin() {
        let server = server().await;
        let plugin = server.plugin(json!({ "retry": true, "packs": true })).await;
        assert_eq!(server.retry(plugin).await, (204, Value::Null));
        // Refused, with the plugin's own words.
        let (status, body) = server.retry_group(plugin).await;
        assert_eq!(status, 503);
        assert_eq!(
            body["error"],
            r#"The plugin says: "fetcher.retry" {"group":"job-17"}"#
        );
    }

    #[tokio::test]
    async fn retry_needs_the_capability() {
        let server = server().await;
        let without = server
            .plugin(json!({ "cancel": true, "packs": true }))
            .await;
        assert_eq!(server.retry(without).await.0, 409);
        assert_eq!(server.retry_group(without).await.0, 409);
        // A group also needs packs.
        let single = server.plugin(json!({ "retry": true })).await;
        assert_eq!(server.retry(single).await.0, 204);
        assert_eq!(server.retry_group(single).await.0, 409);
        assert_eq!(server.retry(99).await.0, 404);
    }

    #[tokio::test]
    async fn retry_is_for_admins() {
        let server = server().await;
        let plugin = server.plugin(json!({ "retry": true, "packs": true })).await;
        for path in [
            format!("/api/items/1/fetchers/{plugin}/retry"),
            format!("/api/fetchers/{plugin}/retry"),
        ] {
            let body = json!({ "group": "job-17" });
            assert_eq!(server.post(&path, None, body).await.0, 401, "{path}");
        }
    }
}
