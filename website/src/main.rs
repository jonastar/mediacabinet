//! mediacabinet.tv: serves the pages in `public/` and takes feedback, which it
//! keeps in threads and mirrors to issues in a private GitHub repository. See `docs/feedback.md`.

mod feedback;
mod github;
mod limits;
mod store;
mod sync;
mod text;

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, HeaderMap, HeaderName, HeaderValue, REFERRER_POLICY,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::post;
use sqlx::SqlitePool;
use tokio::sync::Notify;
use tower_http::services::{ServeDir, ServeFile};

use crate::github::GitHub;
use crate::limits::Limits;

/// Pages that also work without `.html`.
const PAGES: [&str; 3] = ["privacy", "terms", "feedback"];

/// Requests still open this long after being told to stop are dropped.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

pub struct App {
    db: SqlitePool,
    /// Wakes the sync with GitHub when a user wrote something.
    news: Arc<Notify>,
    limits: Limits,
    /// The header the proxy in front puts the visitor's address in.
    ip_header: Option<HeaderName>,
}

/// Who sent a request, as far as the proxy in front can be trusted.
#[derive(Clone, Copy)]
pub struct ClientIp(pub IpAddr);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let bind = setting("WEBSITE_BIND").unwrap_or_else(|| "127.0.0.1:8080".into());
    let dir = PathBuf::from(setting("WEBSITE_DIR").unwrap_or_else(|| "public".into()));
    let ip_header = setting("WEBSITE_IP_HEADER")
        .map(|name| name.parse::<HeaderName>())
        .transpose()
        .context("WEBSITE_IP_HEADER isn't a header name")?;
    let github = match (setting("FEEDBACK_REPO"), setting("FEEDBACK_GITHUB_TOKEN")) {
        (Some(repo), Some(token)) => {
            let api = setting("FEEDBACK_GITHUB_API").unwrap_or_else(|| github::API.into());
            Some(GitHub::new(&api, &repo, &token)?)
        }
        (None, None) => None,
        _ => anyhow::bail!("FEEDBACK_REPO and FEEDBACK_GITHUB_TOKEN have to be set together"),
    };
    let path = PathBuf::from(setting("FEEDBACK_DB").unwrap_or_else(|| "feedback.db".into()));
    let db = store::open(&path).await?;

    let mut args = std::env::args().skip(1);
    if let Some(command) = args.next() {
        let issue = args.next().and_then(|number| number.parse().ok());
        let (Some(issue), "forget") = (issue, command.as_str()) else {
            anyhow::bail!("usage: media-cabinet-website [forget <issue number>]");
        };
        let github = github.context("FEEDBACK_REPO and FEEDBACK_GITHUB_TOKEN aren't set")?;
        sync::forget(&db, &github, issue).await?;
        println!("Deleted issue {issue} and its thread.");
        return Ok(());
    }

    let news = Arc::new(Notify::new());
    match github {
        Some(github) => sync::spawn(db.clone(), github, news.clone()),
        None => tracing::warn!(
            "FEEDBACK_REPO and FEEDBACK_GITHUB_TOKEN aren't set: feedback is kept, but nobody sees it"
        ),
    }
    let app = router(
        App {
            db,
            news,
            limits: Limits::default(),
            ip_header,
        },
        &dir,
    );
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("can't listen on {bind}"))?;
    tracing::info!(%bind, dir = %dir.display(), "website listening");

    let (stop, mut stopping) = tokio::sync::watch::channel(());
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        stopped().await;
        drop(stop);
    });
    tokio::select! {
        served = server.into_future() => served?,
        _ = async {
            let _ = stopping.changed().await;
            tokio::time::sleep(SHUTDOWN_GRACE).await;
        } => {}
    }
    Ok(())
}

/// An environment variable, where blank is the same as not set.
fn setting(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Resolves on Ctrl+C, or SIGTERM from Docker.
async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn router(app: App, dir: &Path) -> Router {
    let app = Arc::new(app);
    let mut router = Router::new()
        .route("/api/feedback", post(feedback::start))
        .route("/api/feedback/replies", post(feedback::reply))
        .route("/api/feedback/updates", post(feedback::updates))
        .layer(DefaultBodyLimit::max(feedback::MAX_BODY));
    for page in PAGES {
        router = router.route_service(
            &format!("/{page}"),
            ServeFile::new(dir.join(format!("{page}.html"))),
        );
    }
    router
        .fallback_service(ServeDir::new(dir))
        .layer(middleware::from_fn(headers))
        .layer(middleware::from_fn_with_state(app.clone(), client))
        .with_state(app)
}

/// Works out who's asking, and logs the request.
async fn client(State(app): State<Arc<App>>, mut request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::from([0, 0, 0, 0]), |info| info.0.ip());
    let ip = app
        .ip_header
        .as_ref()
        .and_then(|name| forwarded(request.headers(), name))
        .unwrap_or(peer);
    request.extensions_mut().insert(ClientIp(ip));
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let response = next.run(request).await;
    tracing::info!(%ip, %method, path, status = response.status().as_u16(), "request");
    response
}

/// The last address in the header: the one our own proxy added. Those before
/// it are whatever the client sent.
fn forwarded(headers: &HeaderMap, name: &HeaderName) -> Option<IpAddr> {
    headers
        .get_all(name)
        .iter()
        .next_back()?
        .to_str()
        .ok()?
        .rsplit(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

async fn headers(request: Request, next: Next) -> Response {
    let image = [".svg", ".ico", ".png"]
        .iter()
        .any(|extension| request.uri().path().ends_with(extension));
    let mut response = next.run(request).await;
    let cache = if image && response.status().is_success() {
        "public, max-age=604800"
    } else {
        "no-cache"
    };
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
    );
    response
}

#[cfg(test)]
mod tests;
