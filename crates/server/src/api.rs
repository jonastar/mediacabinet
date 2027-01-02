//! HTTP API, mounted under `/api`. Every handler is registered with utoipa so it appears in the OpenAPI spec.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use cabinet_core::plugins::protocol;
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::AppState;

mod accounts;
mod activity;
pub(crate) mod auth;
mod catalog;
mod devices;
mod error;
mod events;
mod feedback;
mod flags;
mod integration;
mod invites;
mod items;
mod library;
mod organize;
mod people;
mod playback;
mod playlists;
mod plugins;
mod requests;
mod review;
mod server;
mod sign_in;
mod tasks;
mod transcoding;
mod updates;
mod wanted;
mod watch;

pub use error::ApiError;

/// The oldest version of each app this server still works with. Raise an app's
/// only when removing or changing something its older versions use (see
/// `docs/releasing.md`).
const MIN_APP_VERSIONS: devices::MinAppVersions = devices::MinAppVersions {
    android: "2027.1.0",
    apple: "0.0.0",
    tizen: "0.0.0",
    webos: "2027.1.0",
};

#[derive(OpenApi)]
#[openapi(
    info(title = "Media Cabinet API"),
    // Sent over the plugins' WebSocket, so no endpoint mentions them.
    components(schemas(
        protocol::PluginHello,
        protocol::PluginState,
        protocol::PluginSettingsCheck,
        protocol::PluginSettingsCheckResult,
        protocol::FetcherSearch,
        protocol::FetcherSearchSeries,
        protocol::FetcherPick,
        protocol::FetcherCancel,
        protocol::FetcherRetry
    ))
)]
struct ApiDoc;

fn routes() -> OpenApiRouter<AppState> {
    let api = OpenApiRouter::new()
        .routes(routes!(health))
        .routes(routes!(devices::server_info))
        .routes(routes!(server::settings, server::update_settings))
        .routes(routes!(server::motd))
        .routes(routes!(updates::updates))
        .routes(routes!(updates::check))
        .routes(routes!(updates::install))
        .routes(routes!(accounts::status))
        .routes(routes!(accounts::setup))
        .routes(routes!(accounts::login))
        .routes(routes!(accounts::logout))
        .routes(routes!(accounts::guest))
        .routes(routes!(accounts::update_me))
        .routes(routes!(accounts::list_users, accounts::create_user))
        .routes(routes!(accounts::update_user, accounts::delete_user))
        .routes(routes!(accounts::set_user_status))
        .routes(routes!(invites::list_invites, invites::create_invite))
        .routes(routes!(invites::revoke_invite))
        .routes(routes!(invites::password_link))
        .routes(routes!(invites::look_at_link))
        .routes(routes!(invites::accept_link))
        .routes(routes!(accounts::my_sign_in))
        .routes(routes!(accounts::unlink_mine))
        .routes(routes!(accounts::unlink_user))
        .routes(routes!(devices::device_login))
        .routes(routes!(devices::device_guest))
        .routes(routes!(devices::start_pairing))
        .routes(routes!(devices::poll_pairing))
        .routes(routes!(devices::pairing, devices::answer_pairing))
        .routes(routes!(devices::my_devices, devices::sign_out_devices))
        .routes(routes!(devices::sign_out_device))
        .routes(routes!(devices::media_token))
        .routes(routes!(sign_in::start))
        .routes(routes!(sign_in::start_invite))
        .routes(routes!(sign_in::callback, sign_in::posted_callback))
        .routes(routes!(sign_in::confirmation, sign_in::confirm))
        .routes(routes!(sign_in::decline))
        .routes(routes!(sign_in::list_providers, sign_in::create_provider))
        .routes(routes!(sign_in::update_provider, sign_in::delete_provider))
        .routes(routes!(sign_in::take_over, sign_in::give_back))
        .routes(routes!(sign_in::test_issuer))
        .routes(routes!(sign_in::check_provider))
        .routes(routes!(sign_in::try_provider))
        .routes(routes!(sign_in::test_report))
        .routes(routes!(sign_in::set_auth_settings))
        .routes(routes!(activity::list))
        .routes(routes!(activity::clear_my_watch))
        .routes(routes!(activity::now_playing))
        .routes(routes!(activity::monitor))
        .routes(routes!(activity::watch_stats))
        .routes(routes!(catalog::home))
        .routes(routes!(catalog::list_series))
        .routes(routes!(catalog::series_detail))
        .routes(routes!(catalog::series_episodes))
        .routes(routes!(catalog::set_series_view))
        .routes(routes!(catalog::set_item_monitor))
        .routes(routes!(library::list_libraries, library::create_library))
        .routes(routes!(library::reorder_libraries))
        .routes(routes!(library::library_stats))
        .routes(routes!(library::rename_library, library::delete_library))
        .routes(routes!(library::add_root))
        .routes(routes!(library::update_root, library::remove_root))
        .routes(routes!(library::scan_root))
        .routes(routes!(library::refresh_library))
        .routes(routes!(library::generate_thumbnails))
        .routes(routes!(library::library_inbox))
        .routes(routes!(library::check_inbox))
        .routes(routes!(tasks::list))
        .routes(routes!(tasks::schedules))
        .routes(routes!(tasks::run))
        .routes(routes!(tasks::detail))
        .routes(routes!(tasks::cancel))
        .routes(routes!(catalog::gap_series))
        .routes(routes!(catalog::missing_files))
        .routes(routes!(library::propose_template))
        .routes(routes!(library::check_template))
        .routes(routes!(library::list_folders))
        .routes(routes!(library::folder_places))
        .routes(routes!(library::placement_example))
        .routes(routes!(library::browse_library))
        .routes(routes!(library::file_probe))
        .routes(routes!(review::queue))
        .routes(routes!(review::accept))
        .routes(routes!(review::reject))
        .routes(routes!(review::link_file))
        .routes(routes!(review::unlink_file, review::edit_link))
        .routes(routes!(review::prefer_file))
        .routes(routes!(review::delete_file))
        .routes(routes!(review::ignore_file))
        .routes(routes!(review::identify_folder))
        .routes(routes!(review::ignore_folder))
        .routes(routes!(review::ignored_folders))
        .routes(routes!(review::unignore_folder))
        .routes(routes!(review::search))
        .routes(routes!(review::import_inbox_file))
        .routes(routes!(review::ignore_inbox_file))
        .routes(routes!(items::list_movies))
        .routes(routes!(items::movie_detail))
        .routes(routes!(items::search))
        .routes(routes!(items::artwork))
        .routes(routes!(people::about))
        .routes(routes!(people::person))
        .routes(routes!(people::photo))
        .routes(routes!(items::edit_item))
        .routes(routes!(items::set_locks))
        .routes(routes!(items::set_tags))
        .routes(routes!(items::refresh_item))
        .routes(routes!(items::set_match_ordering))
        .routes(routes!(items::rematch_series))
        .routes(routes!(items::rescan_series))
        .routes(routes!(wanted::list))
        .routes(routes!(wanted::acquisitions))
        .routes(routes!(wanted::calendar))
        .routes(routes!(wanted::set_acquisition, wanted::clear_acquisition))
        .routes(routes!(wanted::set_monitoring))
        .routes(routes!(feedback::list, feedback::send))
        .routes(routes!(feedback::refresh))
        .routes(routes!(feedback::thread))
        .routes(routes!(feedback::reply))
        .routes(routes!(feedback::seen))
        .routes(routes!(flags::report))
        .routes(routes!(flags::list))
        .routes(routes!(flags::close))
        .routes(routes!(requests::titles))
        .routes(routes!(requests::seasons))
        .routes(routes!(requests::create))
        .routes(routes!(requests::vote, requests::withdraw))
        .routes(routes!(requests::comment))
        .routes(routes!(requests::delete_comment))
        .routes(routes!(requests::list))
        .routes(routes!(requests::thread, requests::decide))
        .routes(routes!(wanted::quality_profiles))
        .routes(routes!(integration::item))
        .routes(routes!(integration::gaps))
        .routes(routes!(integration::add_series))
        .routes(routes!(integration::add_movie))
        .routes(routes!(integration::list_keys, integration::create_key))
        .routes(routes!(integration::revoke_key))
        .routes(routes!(integration::sonarr_list))
        .routes(routes!(integration::radarr_list))
        .routes(routes!(integration::arr_webhook))
        .routes(routes!(plugins::connect))
        .routes(routes!(plugins::list, plugins::add_plugin))
        .routes(routes!(plugins::remove_plugin))
        .routes(routes!(plugins::renew_plugin_token))
        .routes(routes!(plugins::set_plugin_settings))
        .routes(routes!(plugins::fetcher_search))
        .routes(routes!(plugins::fetcher_pick))
        .routes(routes!(plugins::fetcher_cancel))
        .routes(routes!(plugins::fetcher_retry))
        .routes(routes!(plugins::fetcher_search_series))
        .routes(routes!(plugins::fetcher_pick_series))
        .routes(routes!(plugins::fetcher_cancel_group))
        .routes(routes!(plugins::fetcher_retry_group))
        .routes(routes!(events::events))
        .routes(routes!(events::item_events))
        .routes(routes!(events::list_webhooks, events::create_webhook))
        .routes(routes!(events::update_webhook, events::delete_webhook))
        .routes(routes!(events::test_webhook))
        .routes(routes!(organize::import))
        .routes(routes!(organize::list_imports))
        .routes(routes!(organize::import_file))
        .routes(routes!(organize::identify_import))
        .routes(routes!(organize::add_for_import))
        .routes(routes!(organize::plan_import_as))
        .routes(routes!(organize::organize_item))
        .routes(routes!(organize::preview_organize))
        .routes(routes!(organize::apply_organize))
        .routes(routes!(organize::move_series))
        .routes(routes!(organize::fix_folder_ids))
        .routes(routes!(watch::set_played))
        .routes(routes!(playlists::list, playlists::create))
        .routes(routes!(
            playlists::get,
            playlists::update,
            playlists::delete
        ))
        .routes(routes!(playback::versions))
        .routes(routes!(playback::play))
        .routes(routes!(playback::replan))
        .routes(routes!(playback::session_file))
        .routes(routes!(playback::progress))
        .routes(routes!(playback::save_tracks))
        .routes(routes!(playback::save_subtitle_delay))
        .routes(routes!(playback::stats, playback::stop))
        .routes(routes!(playback::file_subtitles))
        .routes(routes!(playback::file_trickplay))
        .routes(routes!(playback::sidecar_subtitles))
        .routes(routes!(
            transcoding::transcoding,
            transcoding::update_transcoding
        ));
    OpenApiRouter::with_openapi(ApiDoc::openapi()).nest("/api", api)
}

pub fn router(state: AppState) -> Router {
    let (api, spec) = routes()
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ))
        .layer(axum::middleware::from_fn(interactive))
        .with_state(state)
        .split_for_parts();
    api.route("/api/openapi.json", get(move || async move { Json(spec) }))
        .layer(devices::cors())
}

/// Provider requests made while answering an API call go ahead of the scanner
/// and background refreshes: someone is waiting on them. Work a handler starts
/// in the background runs at its own priority.
async fn interactive(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    cabinet_core::metadata::with_priority(
        cabinet_core::metadata::Priority::Interactive,
        next.run(request),
    )
    .await
}

/// The OpenAPI document, for generating clients without running the server.
pub fn spec() -> utoipa::openapi::OpenApi {
    routes().split_for_parts().1
}

#[derive(Serialize, ToSchema)]
struct Health {
    status: &'static str,
    version: &'static str,
}

/// Liveness check that also confirms the database answers.
#[utoipa::path(get, path = "/health", responses((status = 200, body = Health)))]
async fn health(State(state): State<AppState>) -> Json<Health> {
    let ok = sqlx::query("SELECT 1").execute(&state.db).await.is_ok();
    Json(Health {
        status: if ok {
            "ok"
        } else {
            "degraded"
        },
        version: env!("CARGO_PKG_VERSION"),
    })
}
