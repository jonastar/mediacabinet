//! Serves the built web UI, and the TV app at `/tv-mode/` for TV browsers, both
//! embedded in release builds and read from disk in debug builds.

use axum::Router;
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Redirect, Response};
use rust_embed::{EmbeddedFile, RustEmbed};

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Assets;

/// The TV app from `players/web`. Not `/tv`, which is the web UI's shows.
#[derive(RustEmbed)]
#[folder = "../../players/web/dist"]
#[allow_missing = true]
struct TvAssets;

const TV_PATH: &str = "tv-mode";

/// What the web UI may load: its own files, and media, images and hls.js's
/// worker from blobs.
const WEB_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob:; font-src 'self' data:; media-src 'self' blob:; worker-src 'self' blob:; \
    connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

/// The TV app's page has an inline script that shows crashes on screen, and has
/// to run on TV engines too old for script hashes.
const TV_CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; \
    media-src 'self' blob:; \
    worker-src 'self' blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; \
    frame-ancestors 'none'";

/// Anything else, such as API responses, artwork and streams: nothing to run,
/// even if a browser is talked into showing one as a page.
const API_CSP: &str = "default-src 'none'; frame-ancestors 'none'; sandbox";

/// Headers on every response: no sniffing types, no framing, no paths in the
/// Referer (media tokens are in URLs), and a CSP unless the response has its own.
pub fn security_headers(router: Router) -> Router {
    use tower_http::set_header::SetResponseHeaderLayer;
    router
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(API_CSP),
        ))
}

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if path == TV_PATH {
        // The app's files are relative to its folder, so it needs the slash.
        return Redirect::permanent(&format!("/{TV_PATH}/")).into_response();
    }
    if let Some(rest) = path.strip_prefix(TV_PATH).and_then(|p| p.strip_prefix('/')) {
        return app(
            rest,
            TvAssets::get,
            TV_CSP,
            "TV app not built. Run `pnpm build` in players/web/.",
        );
    }
    app(
        path,
        Assets::get,
        WEB_CSP,
        "Web UI not built. Run `pnpm build` in web/.",
    )
}

/// A file of one app, or its shell for anything else, since its routes are its own.
fn app(
    path: &str,
    get: fn(&str) -> Option<EmbeddedFile>,
    csp: &'static str,
    missing: &'static str,
) -> Response {
    if let Some(file) = get(path).filter(|_| !path.is_empty()) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let cache = if path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return (
            [
                (header::CONTENT_TYPE, mime.as_ref()),
                (header::CACHE_CONTROL, cache),
                (header::CONTENT_SECURITY_POLICY, csp),
            ],
            file.data,
        )
            .into_response();
    }
    match get("index.html") {
        Some(index) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
                (header::CONTENT_SECURITY_POLICY, csp),
            ],
            index.data,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, missing).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tv_mode_needs_its_slash_and_leaves_the_shows_alone() {
        let bare = serve(Uri::from_static("/tv-mode")).await;
        assert_eq!(bare.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(bare.headers()[header::LOCATION], "/tv-mode/");

        // `/tv-modes` and `/tv/1` are the web UI's, not the TV app's.
        for path in ["/tv-modes", "/tv/1"] {
            let response = serve(Uri::from_static(path)).await;
            assert_ne!(response.status(), StatusCode::PERMANENT_REDIRECT, "{path}");
        }
    }
}
