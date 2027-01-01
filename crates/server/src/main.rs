use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod api;
mod artwork;
mod monitor;
mod plugins;
mod rpc;
mod sessions;
mod split;
mod transcode;
mod updates;
mod web;

#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::SqlitePool,
    pub scans: cabinet_core::scan::ScanService,
    pub tasks: cabinet_core::tasks::Tasks,
    /// When work starts on its own.
    pub schedules: Schedules,
    pub provider: cabinet_core::metadata::Provider,
    /// Rotten Tomatoes, Metacritic and IMDb ratings, when `CABINET_OMDB_KEY` is set.
    pub omdb: Option<cabinet_core::metadata::omdb::Omdb>,
    pub match_settings: cabinet_core::matcher::MatchSettings,
    /// Signing in with other accounts: sign-ins in progress, env providers.
    pub sign_in: cabinet_core::sign_in::SignIn,
    /// The server's name and public address, when the environment sets them.
    pub server: cabinet_core::server_settings::Env,
    /// Devices pairing through a browser.
    pub pairings: cabinet_core::pairing::Pairings,
    /// Wrong passwords by account name.
    pub guesses: cabinet_core::guesses::Guesses,
    pub artwork: artwork::ArtworkCache,
    pub transcoder: transcode::Transcoder,
    /// Playback sessions: what's playing right now.
    pub sessions: sessions::Sessions,
    /// Plugins that are connected.
    pub plugins: plugins::Plugins,
    /// Bandwidth, CPU and memory over the last hour.
    pub monitor: monitor::Monitor,
    /// Where extracted frames are kept.
    pub thumbnailer: cabinet_core::thumbnails::Thumbnailer,
    /// Where preview frames for scrubbing are kept.
    pub trickplayer: cabinet_core::trickplay::Trickplayer,
    /// Derived files that can be rebuilt, such as subtitles as WebVTT.
    pub cache: PathBuf,
    /// Reads what's in a video, for imports.
    pub prober: cabinet_core::scan::Prober,
    /// Seconds a file must stay unchanged to count as finished downloading
    /// (`CABINET_IMPORT_SETTLE_SECONDS`).
    pub import_settle: i64,
    /// Releases newer than this one, and the updater.
    pub updates: updates::Updates,
    /// Sends people's feedback to the developers, and fetches the answers.
    pub feedback: cabinet_core::feedback::Feedback,
    /// Turns true when the server starts shutting down, so endless streams can end.
    pub shutdown: tokio::sync::watch::Receiver<bool>,
    /// The transcoding hardware the environment decides, over Manage.
    pub transcode_env: transcode::EnvChoices,
    /// Kinds of file playback has asked to measure, so it asks once per run.
    pub benchmark_asked: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
}

#[cfg(test)]
impl AppState {
    /// A server's state with its files in `dir`, for trying requests. Nothing
    /// runs in the background, and there's no ffmpeg or metadata provider.
    pub async fn for_tests(
        db: sqlx::SqlitePool,
        dir: &std::path::Path,
        shutdown: tokio::sync::watch::Receiver<bool>,
    ) -> AppState {
        use cabinet_core::{artwork as art, scan, sign_in, tasks, thumbnails, trickplay};
        let no_ffmpeg = dir.join("no-ffmpeg");
        let prober = scan::Prober {
            program: no_ffmpeg.clone(),
            ..Default::default()
        };
        let provider = cabinet_core::metadata::Provider::None;
        let tasks = tasks::Tasks::new(
            db.clone(),
            tasks::Services {
                prober: prober.clone(),
                provider: provider.clone(),
                match_settings: Default::default(),
                omdb: None,
                thumbnailer: None,
                trickplayer: None,
                artwork: None,
                transcoding: std::sync::Arc::new(|| false),
                inbox_settle: 0,
                benchmarker: None,
            },
        );
        let transcode_env = transcode::EnvChoices::default();
        let choices = transcode_env.choices(&Default::default());
        let transcoder =
            transcode::Transcoder::new(dir.join("transcode"), no_ffmpeg.clone(), choices).await;
        AppState {
            scans: scan::ScanService::new(tasks.clone()),
            tasks,
            schedules: Schedules {
                started_at: 0,
                scan: 0,
                watch: false,
                artwork: 0,
                metadata: 0,
                inbox: 0,
            },
            provider,
            omdb: None,
            match_settings: Default::default(),
            sign_in: sign_in::SignIn::new(Vec::new(), None, None),
            server: Default::default(),
            pairings: Default::default(),
            guesses: Default::default(),
            artwork: artwork::ArtworkCache(art::ArtworkStore::new(dir.join("artwork"))),
            sessions: sessions::Sessions::new(transcoder.clone()),
            transcoder,
            plugins: Default::default(),
            monitor: Default::default(),
            thumbnailer: thumbnails::Thumbnailer {
                ffmpeg: no_ffmpeg.clone(),
                dir: dir.join("thumbnails"),
            },
            trickplayer: trickplay::Trickplayer {
                ffmpeg: no_ffmpeg,
                dir: dir.join("trickplay"),
            },
            cache: dir.join("cache"),
            prober,
            import_settle: 0,
            updates: updates::Updates::from_env().unwrap(),
            feedback: cabinet_core::feedback::Feedback::new(db.clone(), "0.0.0", None),
            shutdown,
            transcode_env,
            benchmark_asked: Default::default(),
            db,
        }
    }
}

/// The intervals background work runs at, as configured.
#[derive(Clone)]
pub struct Schedules {
    pub started_at: i64,
    /// Seconds between scans of a folder; 0 when they're off.
    pub scan: i64,
    /// Folders are watched for changes.
    pub watch: bool,
    pub artwork: i64,
    pub metadata: i64,
    pub inbox: i64,
}

/// Resolves once `shutdown` turns true.
pub async fn shutting_down(mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let _ = shutdown.wait_for(|down| *down).await;
}

/// Ctrl-C, or SIGTERM (e.g. `docker stop`).
async fn stop_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("installing a SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// How often libraries are checked for artwork to download.
const ARTWORK_SECONDS: u64 = 60 * 60;
/// How often titles are checked for a metadata refresh being due.
const METADATA_SECONDS: u64 = 10 * 60;
/// How often inboxes are looked in.
const INBOX_SECONDS: u64 = 60;

/// How long open requests (a video stream, a long poll) get to finish on shutdown.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

/// Media Cabinet's own TMDB key (v3 key or v4 read access token), used when
/// `CABINET_TMDB_KEY` isn't set, as Jellyfin and Kodi ship theirs. Shared by
/// every install, so TMDB may limit or revoke it; an admin's own key then
/// takes over. Attribution is in Manage → General.
const DEFAULT_TMDB_KEY: &str = "eyJhbGciOiJIUzI1NiJ9.eyJhdWQiOiJhNDU4OGE3YmI4MzQ5N2VkZmNhMDg2ZWQyMjMxYTczMyIsIm5iZiI6MTc5Mjk2NDg3OS44MDYwMDAyLCJzdWIiOiI2YWRlNzkwZmI4MTBmYzlhNmM4NjVmYmMiLCJzY29wZXMiOlsiYXBpX3JlYWQiXSwidmVyc2lvbiI6MX0.F2py-zC1sZOg5PIWdAo1-3YBG5psGoaL2xIOUnylnXc";

/// TMDB with CABINET_TMDB_KEY or the built-in key, or an offline catalog with
/// CABINET_METADATA_CATALOG.
fn metadata_provider() -> anyhow::Result<cabinet_core::metadata::Provider> {
    use cabinet_core::metadata::{Provider, fake::Catalog, tmdb::Tmdb};
    if let Ok(path) = std::env::var("CABINET_METADATA_CATALOG") {
        let json = std::fs::read_to_string(&path).with_context(|| format!("reading {path}"))?;
        let catalog = Catalog::from_json(&json).with_context(|| format!("parsing {path}"))?;
        tracing::warn!(
            path,
            "using an offline metadata catalog instead of a provider"
        );
        return Ok(Provider::Fake(std::sync::Arc::new(catalog)));
    }
    // The admin's own key, else the one Media Cabinet ships with.
    let own = std::env::var("CABINET_TMDB_KEY").unwrap_or_default();
    let key = match own.trim() {
        "" => DEFAULT_TMDB_KEY,
        own => own,
    };
    let mut tmdb = match env_url("CABINET_TMDB_URL") {
        Some(base) => Tmdb::with_base(key, base),
        None => Tmdb::new(key),
    };
    if let Ok(region) = std::env::var("CABINET_TMDB_REGION")
        && !region.trim().is_empty()
    {
        tmdb = tmdb.with_region(region.trim());
    }
    Ok(Provider::Tmdb(tmdb))
}

/// OMDb, for Rotten Tomatoes and Metacritic ratings, with CABINET_OMDB_KEY.
fn omdb() -> Option<cabinet_core::metadata::omdb::Omdb> {
    let key = std::env::var("CABINET_OMDB_KEY").ok()?;
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    Some(cabinet_core::metadata::omdb::Omdb::new(key))
}

/// Providers from CABINET_OIDC_*, written to the database; problems are
/// logged and the server starts anyway.
async fn sign_in_providers(db: &sqlx::SqlitePool) -> anyhow::Result<cabinet_core::sign_in::SignIn> {
    use cabinet_core::sign_in::{SignIn, env, providers};
    let vars: Vec<(String, String)> = std::env::vars().collect();
    let password = env::password_sign_in(&vars).map_err(anyhow::Error::msg)?;
    let guests = env::guest_access(&vars).map_err(anyhow::Error::msg)?;
    let (from_env, problems) = env::parse(&vars);
    for problem in problems {
        tracing::warn!("{problem}");
    }
    for warning in providers::sync_env(db, &from_env).await? {
        tracing::warn!("{warning}");
    }
    if !from_env.is_empty() {
        let keys: Vec<&str> = from_env.iter().map(|p| p.key.as_str()).collect();
        tracing::info!(?keys, "sign-in providers from the environment");
    }
    // Guests outlive a restart only while guest access stays on.
    if cabinet_core::guests::enabled(db, guests).await? {
        cabinet_core::guests::sweep(db).await?;
    } else {
        cabinet_core::guests::remove_all(db).await?;
    }
    Ok(SignIn::new(from_env, password, guests))
}

/// Where to reach a service instead of its usual address, for tests.
fn env_url(name: &str) -> Option<String> {
    let url = std::env::var(name).ok()?;
    let url = url.trim().trim_end_matches('/');
    (!url.is_empty()).then(|| url.to_string())
}

/// `export-settings <file>`; never over an existing one.
async fn export_settings(db: &sqlx::SqlitePool, path: &str) -> anyhow::Result<()> {
    use std::io::Write;
    let settings = cabinet_core::settings::export(db).await?;
    let mut file = std::fs::File::create_new(path).with_context(|| format!("creating {path}"))?;
    writeln!(file, "{}", serde_json::to_string_pretty(&settings)?)?;
    println!("Exported settings to {path}. Passwords and secrets are left out.");
    Ok(())
}

/// `import-settings <file>`.
async fn import_settings(db: &sqlx::SqlitePool, path: &str) -> anyhow::Result<()> {
    let json = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    let settings =
        cabinet_core::settings::parse(&json).with_context(|| format!("reading {path}"))?;
    let base = std::path::absolute(path)?;
    let base = base.parent().context("the file is in a folder")?;
    let report = cabinet_core::settings::import(db, &settings, base).await?;
    for added in &report.added {
        println!("Added {added}");
    }
    for updated in &report.updated {
        println!("Updated {updated}");
    }
    for warning in &report.warnings {
        println!("Note: {warning}");
    }
    println!("Imported settings from {path}. New folders are scanned when the server starts.");
    Ok(())
}

/// `healthcheck`, the image's `HEALTHCHECK`: whether the server on this
/// machine answers `/api/health`, or else the updater on its socket, as both
/// run from the same image.
async fn healthcheck() -> anyhow::Result<()> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()?;
    let local = |var: &str, default: &str| {
        let addr: SocketAddr = std::env::var(var)
            .unwrap_or_else(|_| default.into())
            .parse()
            .ok()?;
        let ip = match addr.ip() {
            std::net::IpAddr::V4(ip) if ip.is_unspecified() => std::net::Ipv4Addr::LOCALHOST.into(),
            std::net::IpAddr::V6(ip) if ip.is_unspecified() => std::net::Ipv6Addr::LOCALHOST.into(),
            ip => ip,
        };
        Some(SocketAddr::new(ip, addr.port()))
    };
    if let Some(addr) = local("CABINET_BIND", "0.0.0.0:8420")
        && let Ok(response) = http.get(format!("http://{addr}/api/health")).send().await
    {
        let health: serde_json::Value = response.json().await.unwrap_or_default();
        if health["status"] == "ok" {
            return Ok(());
        }
        anyhow::bail!("the server answered, but isn't healthy: {health}");
    }
    if let Some(updater) = cabinet_updater::client::Client::new(&cabinet_updater::socket_path())
        && updater.present()
        && updater.health().await
    {
        return Ok(());
    }
    anyhow::bail!("nothing answered")
}

fn env_number(name: &str, default: u64) -> anyhow::Result<u64> {
    match std::env::var(name) {
        Ok(v) => v
            .parse()
            .with_context(|| format!("{name} must be a whole number")),
        Err(_) => Ok(default),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let command = std::env::args().nth(1);
    if command.as_deref() == Some("openapi") {
        println!("{}", api::spec().to_pretty_json()?);
        return Ok(());
    }
    if command.as_deref() == Some("healthcheck") {
        return healthcheck().await;
    }

    // Local development settings; real environment variables win.
    let env_file = dotenvy::dotenv().ok();

    let (task_log, task_log_lines) = cabinet_core::tasks::log::layer();
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(tracing_subscriber::fmt::layer())
        .with(task_log)
        .init();

    if let Some(path) = env_file {
        tracing::info!(path = %path.display(), "loaded settings from .env");
    }
    if command.as_deref() == Some("updater") {
        return cabinet_updater::run().await;
    }

    let data_dir =
        PathBuf::from(std::env::var("CABINET_DATA_DIR").unwrap_or_else(|_| "./data".into()));
    let bind: SocketAddr = std::env::var("CABINET_BIND")
        .unwrap_or_else(|_| "0.0.0.0:8420".into())
        .parse()
        .context("CABINET_BIND must be an address like 0.0.0.0:8420")?;
    let server = cabinet_core::server_settings::Env::from_env()?;
    let updates = updates::Updates::from_env()?;

    std::fs::create_dir_all(&data_dir)
        .with_context(|| format!("creating {}", data_dir.display()))?;
    let db = cabinet_core::db::open(&data_dir.join("cabinet.db")).await?;

    if command.as_deref() == Some("seed-demo") {
        let media = data_dir.join("demo-media");
        cabinet_core::demo::seed(&db, &media, cabinet_core::catalog::now()).await?;
        println!("Seeded demo data into {}", data_dir.display());
        return Ok(());
    }

    if let Some(command @ ("export-settings" | "import-settings")) = command.as_deref() {
        let path = std::env::args()
            .nth(2)
            .with_context(|| format!("usage: media-cabinet {command} <file>"))?;
        return match command {
            "export-settings" => export_settings(&db, &path).await,
            _ => import_settings(&db, &path).await,
        };
    }

    // The first admin; the setup screen gives it a name and password.
    cabinet_core::catalog::ensure_default_user(&db).await?;
    let sign_in = sign_in_providers(&db).await?;

    let prober = cabinet_core::scan::Prober {
        program: cabinet_core::tools::program("CABINET_FFPROBE", "ffprobe"),
        ..Default::default()
    };
    let provider = metadata_provider()?;
    let match_settings = cabinet_core::matcher::MatchSettings {
        accept: match std::env::var("CABINET_MATCH_THRESHOLD") {
            Ok(v) => v
                .parse()
                .context("CABINET_MATCH_THRESHOLD must be a number between 0 and 1")?,
            Err(_) => cabinet_core::matcher::MatchSettings::default().accept,
        },
    };
    let transcode_env = transcode::EnvChoices::from_env().map_err(anyhow::Error::msg)?;
    let saved = cabinet_core::server_settings::transcode(&db).await?;
    let ffmpeg = cabinet_core::tools::program("CABINET_FFMPEG", "ffmpeg");
    let transcoder = transcode::Transcoder::new(
        data_dir.join("transcode"),
        ffmpeg.clone(),
        transcode_env.choices(&saved),
    )
    .await;
    transcoder.spawn_reaper();

    let benchmarker = cabinet_core::benchmark::Benchmarker {
        ffmpeg: ffmpeg.clone(),
        current: {
            let transcoder = transcoder.clone();
            std::sync::Arc::new(move || {
                let setup = transcoder.setup();
                (setup.ladder.clone(), setup.fingerprint.clone())
            })
        },
        dir: data_dir.join("transcode-benchmark"),
    };
    let trickplayer = cabinet_core::trickplay::Trickplayer {
        ffmpeg: ffmpeg.clone(),
        dir: data_dir.join("trickplay"),
    };
    let thumbnailer = cabinet_core::thumbnails::Thumbnailer {
        ffmpeg,
        dir: data_dir.join("thumbnails"),
    };
    let artwork = match env_url("CABINET_TMDB_IMAGES_URL") {
        Some(images) => {
            cabinet_core::artwork::ArtworkStore::with_images(data_dir.join("artwork"), images)
        }
        None => cabinet_core::artwork::ArtworkStore::new(data_dir.join("artwork")),
    };
    cabinet_core::tasks::log::spawn_writer(db.clone(), task_log_lines);
    let omdb = omdb();
    let inbox_settle = env_number(
        "CABINET_IMPORT_SETTLE_SECONDS",
        cabinet_core::imports::SETTLE_SECONDS as u64,
    )? as i64;
    let tasks = cabinet_core::tasks::Tasks::new(
        db.clone(),
        cabinet_core::tasks::Services {
            prober: prober.clone(),
            provider: provider.clone(),
            match_settings,
            omdb: omdb.clone(),
            thumbnailer: Some(thumbnailer.clone()),
            trickplayer: Some(trickplayer.clone()),
            artwork: Some(artwork.clone()),
            transcoding: {
                let transcoder = transcoder.clone();
                std::sync::Arc::new(move || transcoder.active())
            },
            inbox_settle,
            benchmarker: Some(benchmarker),
        },
    );
    tasks.resume().await?;
    // Files a newer index reads again, or that weren't indexed before a restart.
    cabinet_core::index::request_due(&tasks, None, cabinet_core::tasks::Trigger::Scheduled).await;
    // Preview frames for files that have none yet, such as everything before
    // they were made.
    cabinet_core::trickplay::request_due(&tasks, None, cabinet_core::tasks::Trigger::Scheduled)
        .await;
    // Measures transcoding when the library has kinds of file it hasn't been
    // measured on with this ffmpeg and encoder.
    if !cabinet_core::benchmark::unmeasured(&db, &transcoder.setup().fingerprint)
        .await?
        .is_empty()
    {
        tasks
            .request(
                cabinet_core::tasks::Kind::TranscodeBenchmark,
                cabinet_core::tasks::Scope::Server,
                cabinet_core::tasks::Trigger::Scheduled,
            )
            .await?;
    }
    cabinet_core::artwork::spawn_sweeper(
        tasks.clone(),
        artwork.clone(),
        Duration::from_secs(ARTWORK_SECONDS),
    );
    cabinet_core::inbox::spawn_checker(
        tasks.clone(),
        Duration::from_secs(INBOX_SECONDS),
        inbox_settle,
    );
    let scans = cabinet_core::scan::ScanService::new(tasks.clone());
    let interval = env_number("CABINET_SCAN_INTERVAL_MINUTES", 360)?;
    if interval > 0 {
        scans.spawn_scheduler(Duration::from_secs(interval * 60));
    }
    let watch = env_number("CABINET_WATCH", 1)? == 1;
    if watch {
        scans.spawn_watcher(Duration::from_secs(10));
    }

    // Episodes that air become wanted without anything else changing.
    cabinet_core::wanted::spawn_syncer(db.clone(), Duration::from_secs(60));
    cabinet_core::activity::spawn_worker(db.clone());
    cabinet_core::acquisition::spawn_pruner(db.clone());
    cabinet_core::webhooks::Deliverer::new(db.clone()).spawn(Duration::from_secs(2));
    cabinet_core::metadata::refresh::spawn_refresher(
        db.clone(),
        provider.clone(),
        Duration::from_secs(METADATA_SECONDS),
    );
    if let Some(omdb) = &omdb {
        cabinet_core::metadata::omdb::spawn_refresher(
            db.clone(),
            omdb.clone(),
            Duration::from_secs(10 * 60),
        );
    }

    let sessions = sessions::Sessions::new(transcoder.clone());
    let monitor = monitor::Monitor::default();
    monitor.spawn(sessions.clone(), transcoder.clone());
    let feedback = cabinet_core::feedback::Feedback::new(
        db.clone(),
        env!("CARGO_PKG_VERSION"),
        env_url("CABINET_FEEDBACK_URL"),
    );
    feedback.spawn();
    updates.spawn(db.clone(), sessions.clone(), transcoder.clone());

    let (stop, shutdown) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        stop_signal().await;
        tracing::info!("shutting down; press Ctrl-C again to quit now");
        let _ = stop.send(true);
        stop_signal().await;
        std::process::exit(130);
    });

    let app = api::router(AppState {
        db,
        scans,
        tasks,
        schedules: Schedules {
            started_at: cabinet_core::catalog::now(),
            scan: (interval * 60) as i64,
            watch,
            artwork: ARTWORK_SECONDS as i64,
            metadata: METADATA_SECONDS as i64,
            inbox: INBOX_SECONDS as i64,
        },
        provider,
        omdb,
        match_settings,
        sign_in,
        server,
        pairings: cabinet_core::pairing::Pairings::default(),
        guesses: cabinet_core::guesses::Guesses::default(),
        artwork: artwork::ArtworkCache(artwork),
        transcoder,
        sessions,
        plugins: plugins::Plugins::default(),
        monitor,
        thumbnailer,
        trickplayer,
        cache: data_dir.join("cache"),
        prober,
        import_settle: inbox_settle,
        updates,
        feedback,
        shutdown: shutdown.clone(),
        transcode_env,
        benchmark_asked: Default::default(),
    })
    .fallback(web::serve);
    let app = web::security_headers(app).layer(tower_http::trace::TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(%bind, data_dir = %data_dir.display(), "Media Cabinet listening");
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutting_down(shutdown.clone()));
    tokio::select! {
        served = server.into_future() => served?,
        _ = async {
            shutting_down(shutdown).await;
            tokio::time::sleep(SHUTDOWN_GRACE).await;
        } => tracing::warn!("requests still open after {SHUTDOWN_GRACE:?}; quitting anyway"),
    }
    Ok(())
}
