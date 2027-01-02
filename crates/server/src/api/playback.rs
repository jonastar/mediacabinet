//! Playing things: the versions of an item, playback sessions (deciding how to
//! play one, its stream and progress) and subtitles as WebVTT.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::Ordering;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use cabinet_core::activity;
use cabinet_core::catalog::{self, PlayContext};
use cabinet_core::playback::{self, Choice, ClientCaps, Decision, Mode, Version};
use cabinet_core::subtitle_delay;
use cabinet_core::tracks::{self, Scope, Subtitles, Tracks};
use cabinet_core::watch::{self, ItemWatch};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tower::ServiceExt;
use tower_http::services::ServeFile;
use utoipa::ToSchema;

use super::ApiError;
use super::auth::{Actor, Viewer};
use super::error::ErrorBody;
use crate::AppState;
use crate::sessions::{Address, Client, Plan, PlayerState, Source, Target};
use crate::transcode::{Served, StreamStats, Unserved};

/// The item's playable files, best first.
#[utoipa::path(
    get,
    path = "/items/{id}/versions",
    tag = "playback",
    params(("id" = i64, Path)),
    responses((status = 200, body = Vec<Version>))
)]
pub async fn versions(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<Version>>, ApiError> {
    Ok(Json(playback::versions(&state.db, id).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct PlayRequest {
    #[serde(flatten)]
    choice: Choice,
    #[serde(default)]
    caps: ClientCaps,
    /// Where to start; defaults to the resume position.
    start_seconds: Option<f64>,
}

#[derive(Serialize, ToSchema)]
pub struct SubtitleSource {
    /// `stream:<index>` or `sidecar:<id>`.
    id: String,
    language: Option<String>,
    forced: bool,
    hearing_impaired: bool,
    /// WebVTT, timed as the file: take off `offset_seconds` for the stream's
    /// time, and add `delay_ms`. None when burned into the video.
    url: Option<String>,
    /// How much later the user wants them than the file has them, in
    /// milliseconds; earlier when negative. Burned ones are drawn that much
    /// later already.
    delay_ms: i64,
}

#[derive(Serialize, ToSchema)]
pub struct PlayPlan {
    mode: Mode,
    /// Why it isn't played directly.
    reasons: Vec<String>,
    /// The file itself (direct) or an HLS playlist, for this plan of the
    /// session. A 404 from it means the session is gone: start a new one.
    url: String,
    /// The HLS playlist lists the whole file, timed as the file, and starts
    /// at `start_seconds` (`EXT-X-START`): seek anywhere in it. Otherwise it
    /// grows as ffmpeg works, from `offset_seconds`; to go past what's
    /// converted, change the plan to start there.
    full_length: bool,
    /// The playback session: report progress to it, change its plan, and end
    /// it when done.
    session_id: String,
    /// The stream's time 0 is this far into the file. Zero when direct or
    /// full-length: seek to `start_seconds` instead.
    offset_seconds: f64,
    start_seconds: f64,
    version: Version,
    audio_stream: Option<i64>,
    subtitle: Option<String>,
    /// The title (a movie, or an episode's series) has audio and subtitle
    /// settings of its own, in place of its library's.
    tracks_for_title: bool,
    subtitles: Vec<SubtitleSource>,
    /// The quality in effect: `original` or a preset's id.
    quality: String,
    /// The quality menu for this file: the original, then the presets that
    /// make it smaller.
    qualities: Vec<playback::QualityOption>,
    /// The audio quality in effect.
    audio_quality: playback::AudioQuality,
    /// The audio quality menu for the track playing: the original, then what
    /// makes it smaller.
    audio_qualities: Vec<playback::AudioQualityOption>,
    /// What the HLS stream carries; none when playing directly.
    output: Option<playback::StreamOutput>,
    /// The video encoder in use when transcoding: `software`, `vaapi`, `nvenc` or `qsv`.
    encoder: String,
    watch: ItemWatch,
    context: PlayContext,
}

/// How to play an item on this client, before anything is started.
struct Choosing {
    version: Version,
    decision: Decision,
    qualities: Vec<playback::QualityOption>,
    start: f64,
    subtitle: Option<String>,
    /// By track ID, in milliseconds.
    subtitle_delays: HashMap<String, i64>,
    tracks_for_title: bool,
    watch: ItemWatch,
    context: PlayContext,
}

/// What a title's track settings are kept for: an episode's are its series'.
fn title(context: &PlayContext) -> i64 {
    context.series_id.unwrap_or(context.item_id)
}

async fn choose(
    state: &AppState,
    user: i64,
    item: i64,
    body: &PlayRequest,
) -> Result<Choosing, ApiError> {
    body.choice.preset().map_err(ApiError::BadRequest)?;
    let versions = playback::versions(&state.db, item).await?;
    let version = match body.choice.file_id {
        Some(file) => versions
            .into_iter()
            .find(|v| v.file_id == file)
            .ok_or(ApiError::NotFound)?,
        None => playback::default_version(versions, body.choice.limit())
            .ok_or_else(|| ApiError::Conflict("There's no file to play.".into()))?,
    };
    let context = catalog::play_context(&state.db, item, Some(user), catalog::now()).await?;
    let (tracks, tracks_for_title) =
        tracks::for_title(&state.db, user, context.library_id, title(&context)).await?;
    let choice = Choice {
        audio_stream: body
            .choice
            .audio_stream
            .or_else(|| tracks.audio_in(&version)),
        subtitle: match body.choice.subtitle.as_deref() {
            Some("off") => None,
            Some(id) => Some(id.to_string()),
            None => tracks.subtitle_in(&version),
        },
        ..body.choice.clone()
    };
    let watch = watch::get(&state.db, user, item).await?;
    let start = body
        .start_seconds
        .unwrap_or(watch.position_seconds)
        .max(0.0);
    let setup = state.transcoder.setup();
    let speeds = cabinet_core::benchmark::load(&state.db, &setup.fingerprint).await?;
    let mut decision = playback::decide_within(&version, &choice, &body.caps, &speeds);
    let subtitle_delays = subtitle_delay::of_file(&state.db, user, version.file_id).await?;
    if let Some(delay) = choice
        .subtitle
        .as_ref()
        .and_then(|id| subtitle_delays.get(id))
    {
        decision.delay_subtitles(*delay);
    }
    let qualities = playback::menu(&version, &choice, &body.caps, &speeds);
    if decision.mode == Mode::Transcode {
        measure_if_new(state, &version, &speeds).await?;
    }
    Ok(Choosing {
        version,
        decision,
        qualities,
        start,
        subtitle: choice.subtitle,
        subtitle_delays,
        tracks_for_title,
        watch,
        context,
    })
}

/// Starts what the session's new plan needs (ffmpeg, unless it's played
/// directly) and puts the plan in place.
async fn start_plan(
    state: &AppState,
    session: &str,
    ticket: u64,
    c: Choosing,
) -> Result<PlayPlan, ApiError> {
    let mut accel = state.transcoder.setup().accel().clone();
    let (job, offset, full_length) = match c.decision.mode {
        Mode::Direct => (None, 0.0, false),
        Mode::Remux | Mode::Transcode => {
            let started = state
                .transcoder
                .start(&c.version, &c.decision, c.start)
                .await
                .map_err(ApiError::Unavailable)?;
            accel = started.accel;
            let offset = if started.full_length {
                0.0
            } else {
                c.start
            };
            (Some(started.job), offset, started.full_length)
        }
    };
    let hls = job.is_some();
    let output = hls.then(|| playback::stream_output(&c.version, &c.decision, &accel));
    let plan = Plan {
        file: c.version.file_id,
        path: c.version.path.clone(),
        mode: c.decision.mode,
        reasons: c.decision.reasons.clone(),
        source: Source::of(&c.version, &c.decision),
        output: output.clone(),
    };
    let generation = state
        .sessions
        .install(session, ticket, plan, job, c.start)
        .map_err(|_| ApiError::Conflict("A later request changed this session.".into()))?;
    let url = if full_length {
        format!("/api/sessions/{session}/{generation}/main.m3u8")
    } else if hls {
        format!("/api/sessions/{session}/{generation}/index.m3u8")
    } else {
        format!("/api/sessions/{session}/{generation}/stream")
    };

    let version = &c.version;
    let burned = match &c.decision.video {
        playback::VideoPlan::Encode { burn_subtitle, .. } => {
            burn_subtitle.map(|b| format!("stream:{}", b.stream))
        }
        playback::VideoPlan::Copy => None,
    };
    let subtitles = version
        .subtitles
        .iter()
        .filter(|t| t.text || burned.as_deref() == Some(t.id.as_str()))
        .map(|t| {
            let url = t.text.then(|| match t.id.split_once(':') {
                Some(("sidecar", sidecar)) => format!("/api/sidecars/{sidecar}/subtitles"),
                _ => format!(
                    "/api/files/{}/subtitles/{}",
                    version.file_id,
                    t.id.trim_start_matches("stream:")
                ),
            });
            SubtitleSource {
                id: t.id.clone(),
                language: t.language.clone(),
                forced: t.forced,
                hearing_impaired: t.hearing_impaired,
                url,
                delay_ms: c.subtitle_delays.get(&t.id).copied().unwrap_or(0),
            }
        })
        .collect();
    let encoder = match &accel.encoder {
        playback::HwAccel::Software => "software",
        playback::HwAccel::Vaapi { .. } => "vaapi",
        playback::HwAccel::Nvenc => "nvenc",
        playback::HwAccel::Qsv => "qsv",
    };
    Ok(PlayPlan {
        quality: c.decision.quality.map_or("original", |p| p.id).into(),
        qualities: c.qualities,
        audio_quality: c.decision.audio_quality,
        audio_qualities: c.decision.audio_qualities,
        mode: c.decision.mode,
        output,
        reasons: c.decision.reasons,
        url,
        full_length,
        session_id: session.to_string(),
        offset_seconds: offset,
        start_seconds: c.start,
        audio_stream: c.decision.audio.map(|(i, _)| i),
        subtitle: c.subtitle,
        tracks_for_title: c.tracks_for_title,
        subtitles,
        version: c.version,
        encoder: encoder.into(),
        watch: c.watch,
        context: c.context,
    })
}

/// Starts a playback session for an episode or movie on this client: decides
/// how to play it, and starts ffmpeg when it can't be played directly. Ends
/// the session the device had.
#[utoipa::path(
    post,
    path = "/items/{id}/play",
    tag = "playback",
    params(("id" = i64, Path)),
    request_body = PlayRequest,
    responses(
        (status = 200, body = PlayPlan),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn play(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    client: Client,
    Path(id): Path<i64>,
    Json(body): Json<PlayRequest>,
) -> Result<Json<PlayPlan>, ApiError> {
    let choosing = choose(&state, user, id, &body).await?;
    let (session, ticket) = state.sessions.open(
        user,
        &client,
        choosing.context.clone(),
        choosing.version.duration_seconds,
        choosing.start,
        catalog::now(),
    );
    match start_plan(&state, &session, ticket, choosing).await {
        Ok(plan) => Ok(Json(plan)),
        Err(e) => {
            state.sessions.close(user, &session);
            Err(e)
        }
    }
}

/// Changes how a session plays: another version, quality or audio track, or
/// a start elsewhere in the file. The session stays; its stream's URL changes.
/// When it fails, the plan in place keeps playing. 409 when a later request
/// overtook this one.
#[utoipa::path(
    put,
    path = "/sessions/{id}/plan",
    tag = "playback",
    params(("id" = String, Path)),
    request_body = PlayRequest,
    responses(
        (status = 200, body = PlayPlan),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn replan(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(session): Path<String>,
    Json(body): Json<PlayRequest>,
) -> Result<Json<PlayPlan>, ApiError> {
    let (item, ticket) = state
        .sessions
        .ask(user, &session)
        .ok_or(ApiError::NotFound)?;
    let choosing = choose(&state, user, item, &body).await?;
    start_plan(&state, &session, ticket, choosing)
        .await
        .map(Json)
}

/// Asks for transcoding to be measured on a kind of file it hasn't been, once
/// per kind while the server runs. Until then, every quality is offered.
async fn measure_if_new(
    state: &AppState,
    version: &Version,
    speeds: &playback::Speeds,
) -> Result<(), ApiError> {
    let Some(class) = version.class() else {
        return Ok(());
    };
    if speeds.knows(&class) || !state.benchmark_asked.lock().unwrap().insert(class) {
        return Ok(());
    }
    state
        .tasks
        .request(
            cabinet_core::tasks::Kind::TranscodeBenchmark,
            cabinet_core::tasks::Scope::Server,
            cabinet_core::tasks::Trigger::Scheduled,
        )
        .await?;
    Ok(())
}

/// A file of a session's stream, for the plan in place (`generation`): the
/// file itself as `stream`, with range requests, or the HLS playlists, init
/// segment and segments. A segment of a full-length playlist that isn't made
/// yet is waited for, up to 20 seconds; 503 when it takes longer. 404 for an
/// older plan or a session that's gone.
#[utoipa::path(
    get,
    path = "/sessions/{id}/{generation}/{file}",
    tag = "playback",
    params(
        ("id" = String, Path),
        ("generation" = u32, Path),
        ("file" = String, Path, description = "`stream`; `main.m3u8`, `video.m3u8`, `index.m3u8`, `init.mp4` or a segment")
    ),
    responses(
        (status = 200),
        (status = 206),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody)
    )
)]
pub async fn session_file(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Address(address): Address,
    Path((id, generation, file)): Path<(String, u32, String)>,
    request: Request,
) -> Result<Response, ApiError> {
    let (target, counter) = state
        .sessions
        .target(user, &id, generation)
        .ok_or(ApiError::NotFound)?;
    match target {
        Target::File(path) if file == "stream" => {
            let response = ServeFile::new(&path)
                .oneshot(request)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
            // Counted as it's sent, for the bitrate and the bandwidth graph.
            let sessions = state.sessions.clone();
            Ok(response.map(|body| {
                let sent = Body::new(body).into_data_stream().inspect(move |chunk| {
                    if let Ok(bytes) = chunk {
                        let n = bytes.len() as u64;
                        sessions.sent(address, n);
                        counter.fetch_add(n, Ordering::Relaxed);
                    }
                });
                Body::from_stream(sent)
            }))
        }
        Target::Job(job) => {
            let bytes = match state.transcoder.file(&job, &file).await {
                Ok(Served::Text(text)) => text.into_bytes(),
                Ok(Served::File(path)) => tokio::fs::read(&path)
                    .await
                    .map_err(|_| ApiError::NotFound)?,
                Err(Unserved::NotFound) => return Err(ApiError::NotFound),
                Err(Unserved::Unavailable(why)) => return Err(ApiError::Unavailable(why)),
            };
            state.sessions.sent(address, bytes.len() as u64);
            counter.fetch_add(bytes.len() as u64, Ordering::Relaxed);
            let (content_type, cache) = if file.ends_with(".m3u8") {
                ("application/vnd.apple.mpegurl", "no-cache")
            } else if file.ends_with(".json") {
                ("application/json", "no-cache")
            } else {
                ("video/mp4", "private, max-age=3600")
            };
            Ok((
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::CACHE_CONTROL, cache),
                ],
                bytes,
            )
                .into_response())
        }
        Target::File(_) => Err(ApiError::NotFound),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct Progress {
    position_seconds: f64,
    /// What the player knows; otherwise the file's probed duration is used.
    duration_seconds: Option<f64>,
    /// Whether it's playing, for what's playing now and for watch time. Players
    /// report while paused too, and `stopped` when they close, which ends the
    /// session. Without it, a position that doesn't move counts as paused.
    state: Option<PlayerState>,
}

/// Reports a session's progress, which also saves the item's watch position.
/// Past 90% it counts as played and the resume position clears. Players
/// report every 30 seconds while the session is open, paused or not, and at
/// once when paused or played; a session without reports or requests for two minutes ends. 404 when the
/// session is gone: start a new one.
#[utoipa::path(
    put,
    path = "/sessions/{id}/progress",
    tag = "playback",
    params(("id" = String, Path)),
    request_body = Progress,
    responses((status = 200, body = ItemWatch), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn progress(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Address(address): Address,
    Path(id): Path<String>,
    Json(body): Json<Progress>,
) -> Result<Json<ItemWatch>, ApiError> {
    let item = state
        .sessions
        .report(
            user,
            &id,
            body.position_seconds,
            body.duration_seconds,
            body.state,
            address,
        )
        .ok_or(ApiError::NotFound)?;
    let watch = watch::report_progress(
        &state.db,
        user,
        item,
        body.position_seconds,
        body.duration_seconds,
        body.state.map(|s| s != PlayerState::Playing),
        catalog::now(),
    )
    .await?;
    if body.state == Some(PlayerState::Stopped) {
        activity::sessions::stop(&state.db, user, item).await?;
    }
    Ok(Json(watch))
}

#[derive(Deserialize, ToSchema)]
pub struct PickedTracks {
    /// Remember them for the title (a movie, or the whole series) instead of
    /// its library.
    for_title: bool,
    /// The audio stream picked; left out when it wasn't.
    audio_stream: Option<i64>,
    /// The subtitles picked, or `off`; left out when they weren't.
    subtitle: Option<String>,
}

/// Remembers the audio and subtitles picked in a session's file, by language,
/// for the user's next videos. With `for_title`, the title gets settings of its
/// own, and what this session had changed in its library's is put back. Without
/// it, the title's are forgotten. This doesn't change the stream playing now.
#[utoipa::path(
    put,
    path = "/sessions/{id}/tracks",
    tag = "playback",
    params(("id" = String, Path)),
    request_body = PickedTracks,
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn save_tracks(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<String>,
    Json(body): Json<PickedTracks>,
) -> Result<StatusCode, ApiError> {
    let (context, file) = state
        .sessions
        .playing(user, &id)
        .ok_or(ApiError::NotFound)?;
    let version = playback::version_of_file(&state.db, file)
        .await?
        .ok_or(ApiError::NotFound)?;
    let no_track = || ApiError::BadRequest("The file has no such track.".into());
    let audio = match body.audio_stream {
        None => None,
        // One without a language can't be found again in another file.
        Some(index) => version
            .audio
            .iter()
            .find(|t| t.index == index)
            .ok_or_else(no_track)?
            .language
            .clone(),
    };
    let subtitles = match body.subtitle.as_deref() {
        None => None,
        Some("off") => Some(Subtitles::Off),
        Some(id) => Some(Subtitles::of(
            version
                .subtitles
                .iter()
                .find(|t| t.id == id)
                .ok_or_else(no_track)?,
        )),
    };
    let picked = Tracks { audio, subtitles };
    let own = Scope::Title(title(&context));
    let library = Scope::Library(context.library_id);
    if body.for_title {
        tracks::save(&state.db, user, own, picked).await?;
        if let Some(before) = state.sessions.take_library_tracks(&id) {
            tracks::replace(&state.db, user, library, before).await?;
        }
    } else {
        tracks::replace(&state.db, user, own, None).await?;
        if picked != Tracks::default() {
            let before = tracks::get(&state.db, user, library).await?;
            state.sessions.keep_library_tracks(&id, before);
            tracks::save(&state.db, user, library, picked).await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct SubtitleDelay {
    file_id: i64,
    /// `stream:<index>` or `sidecar:<id>`.
    subtitle: String,
    /// How much later to show them than the file has them, up to ten minutes;
    /// earlier when negative. 0 forgets it.
    delay_ms: i64,
}

/// Remembers how much later or earlier the user wants a file's subtitles, for
/// that track only. Plans have it as `delay_ms`. Text subtitles are moved by the
/// player; for picture ones, ask for a new plan after this.
#[utoipa::path(
    put,
    path = "/me/subtitle-delay",
    tag = "playback",
    request_body = SubtitleDelay,
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn save_subtitle_delay(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Json(body): Json<SubtitleDelay>,
) -> Result<StatusCode, ApiError> {
    if body.delay_ms.unsigned_abs() > subtitle_delay::MAX_MS.unsigned_abs() {
        return Err(ApiError::BadRequest(
            "Subtitles can be moved by ten minutes at most.".into(),
        ));
    }
    check_playable(&state, body.file_id).await?;
    let version = playback::version_of_file(&state.db, body.file_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !version.subtitles.iter().any(|t| t.id == body.subtitle) {
        return Err(ApiError::BadRequest("The file has no such track.".into()));
    }
    subtitle_delay::save(&state.db, user, body.file_id, &body.subtitle, body.delay_ms).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// How a session's ffmpeg job is doing: its speed and how far ahead it is.
/// Admins also get the ffmpeg command and the end of its log. 404 when the
/// session is played directly, or gone.
#[utoipa::path(
    get,
    path = "/sessions/{id}",
    tag = "playback",
    params(("id" = String, Path)),
    responses((status = 200, body = StreamStats), (status = 404, body = ErrorBody))
)]
pub async fn stats(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Path(id): Path<String>,
) -> Result<Json<StreamStats>, ApiError> {
    let job = state
        .sessions
        .job(actor.user, &id)
        .flatten()
        .ok_or(ApiError::NotFound)?;
    state
        .transcoder
        .stats(&job, actor.admin)
        .await
        .map(Json)
        .ok_or(ApiError::NotFound)
}

/// Ends a session, and its ffmpeg job.
#[utoipa::path(
    delete,
    path = "/sessions/{id}",
    tag = "playback",
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn stop(
    State(state): State<AppState>,
    Viewer(user): Viewer,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    if state.sessions.close(user, &id) {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::NotFound)
    }
}

/// Subtitle conversions running at once, across the server. Each can read a
/// whole file, so requests for many tracks wait their turn.
const SUBTITLE_CONVERSIONS: usize = 2;

/// How long a request waits for its subtitles, queueing included.
const SUBTITLE_WAIT: std::time::Duration = std::time::Duration::from_secs(300);

/// Converts subtitles to WebVTT once, caching the result. Requests for the same
/// track share one conversion.
async fn webvtt(
    state: &AppState,
    input: &FsPath,
    stream: Option<i64>,
    cache: PathBuf,
) -> Result<String, ApiError> {
    if let Ok(text) = tokio::fs::read_to_string(&cache).await {
        return Ok(text);
    }
    tokio::time::timeout(SUBTITLE_WAIT, convert_once(state, input, stream, cache))
        .await
        .map_err(|_| ApiError::Unavailable("Reading the subtitles took too long.".into()))?
}

/// Tracks being converted, so a second request waits for the first.
static CONVERTING: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<PathBuf, std::sync::Arc<tokio::sync::Mutex<()>>>>,
> = std::sync::LazyLock::new(Default::default);

static CONVERSIONS: tokio::sync::Semaphore =
    tokio::sync::Semaphore::const_new(SUBTITLE_CONVERSIONS);

async fn convert_once(
    state: &AppState,
    input: &FsPath,
    stream: Option<i64>,
    cache: PathBuf,
) -> Result<String, ApiError> {
    let track = CONVERTING
        .lock()
        .unwrap()
        .entry(cache.clone())
        .or_default()
        .clone();
    let result = async {
        let _track = track.lock().await;
        // Done while this one waited.
        if let Ok(text) = tokio::fs::read_to_string(&cache).await {
            return Ok(text);
        }
        let _slot = CONVERSIONS
            .acquire()
            .await
            .map_err(|_| ApiError::Unavailable("The server is shutting down.".into()))?;
        convert(state, input, stream, &cache).await
    }
    .await;
    let mut converting = CONVERTING.lock().unwrap();
    // The map's own and this one: nobody else is waiting on it.
    if std::sync::Arc::strong_count(&track) <= 2 {
        converting.remove(&cache);
    }
    result
}

async fn convert(
    state: &AppState,
    input: &FsPath,
    stream: Option<i64>,
    cache: &FsPath,
) -> Result<String, ApiError> {
    let output = Command::new(state.transcoder.ffmpeg())
        .args(playback::webvtt_args(input, stream, 0.0))
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| ApiError::Unavailable(format!("can't run ffmpeg: {e}")))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(ApiError::Conflict(format!(
            "ffmpeg couldn't read the subtitles: {}",
            error.trim()
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if let Some(dir) = cache.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
        let partial = cache.with_extension("part");
        if tokio::fs::write(&partial, &text).await.is_ok() {
            let _ = tokio::fs::rename(&partial, &cache).await;
        }
    }
    Ok(text)
}

fn vtt_response(text: String) -> Response {
    ([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], text).into_response()
}

/// Refuses files no item plays: IDs count up, so they can be guessed.
async fn check_playable(state: &AppState, file: i64) -> Result<(), ApiError> {
    if playback::is_playable(&state.db, file).await? {
        Ok(())
    } else {
        Err(ApiError::NotFound)
    }
}

/// An embedded subtitle stream as WebVTT.
#[utoipa::path(
    get,
    path = "/files/{id}/subtitles/{index}",
    tag = "playback",
    params(("id" = i64, Path), ("index" = i64, Path)),
    responses((status = 200, content_type = "text/vtt"), (status = 404, body = ErrorBody))
)]
pub async fn file_subtitles(
    State(state): State<AppState>,
    Path((id, index)): Path<(i64, i64)>,
) -> Result<Response, ApiError> {
    check_playable(&state, id).await?;
    let version = playback::version_of_file(&state.db, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let track = format!("stream:{index}");
    if !version.subtitles.iter().any(|t| t.id == track && t.text) {
        return Err(ApiError::NotFound);
    }
    let modified = file_modified(&version.path).await;
    let cache = state
        .cache
        .join("subtitles")
        .join(format!("{id}-{index}-{}-{modified}.vtt", version.size));
    let text = webvtt(&state, &version.path, Some(index), cache).await?;
    Ok(vtt_response(text))
}

/// Sheet `n` of a file's preview frames (`Version.trickplay`), counting from 0.
/// Its URL changes when the frames are made again, so it can be kept for good.
#[utoipa::path(
    get,
    path = "/files/{id}/trickplay/{sheet}",
    tag = "playback",
    params(("id" = i64, Path), ("sheet" = String, Path, description = "Like `0.jpg`.")),
    responses((status = 200, content_type = "image/jpeg"), (status = 404, body = ErrorBody))
)]
pub async fn file_trickplay(
    State(state): State<AppState>,
    Path((id, sheet)): Path<(i64, String)>,
) -> Result<Response, ApiError> {
    let n: i64 = sheet
        .strip_suffix(".jpg")
        .and_then(|n| n.parse().ok())
        .filter(|n| *n >= 0)
        .ok_or(ApiError::NotFound)?;
    check_playable(&state, id).await?;
    let bytes = tokio::fs::read(state.trickplayer.sheet(id, n))
        .await
        .map_err(|_| ApiError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        bytes,
    )
        .into_response())
}

/// A subtitle file next to the video, as WebVTT.
#[utoipa::path(
    get,
    path = "/sidecars/{id}/subtitles",
    tag = "playback",
    params(("id" = i64, Path)),
    responses((status = 200, content_type = "text/vtt"), (status = 404, body = ErrorBody))
)]
pub async fn sidecar_subtitles(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let (path, file) = playback::sidecar_path(&state.db, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    check_playable(&state, file).await?;
    let size = tokio::fs::metadata(&path).await.map_or(0, |m| m.len());
    let modified = file_modified(&path).await;
    let cache = state
        .cache
        .join("subtitles")
        .join(sidecar_cache_name(id, file, &path, size, modified));
    let text = webvtt(&state, &path, None, cache).await?;
    Ok(vtt_response(text))
}

/// What a converted sidecar is kept as. IDs of sidecars that are gone are used
/// again, so the ID alone could be another file's.
fn sidecar_cache_name(id: i64, file: i64, path: &FsPath, size: u64, modified: u64) -> String {
    let mut hasher = std::hash::DefaultHasher::new();
    path.hash(&mut hasher);
    let path = hasher.finish();
    format!("sidecar-{id}-{file}-{path:016x}-{size}-{modified}.vtt")
}

async fn file_modified(path: &FsPath) -> u64 {
    tokio::fs::metadata(path)
        .await
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::sidecar_cache_name;

    #[test]
    fn converted_sidecars_of_different_files_have_different_names() {
        let name = |file, path, size| sidecar_cache_name(7, file, Path::new(path), size, 1_700_000);
        let names = [
            name(1, "/tv/a.en.srt", 100),
            name(2, "/tv/a.en.srt", 100),
            name(1, "/tv/b.en.srt", 100),
            name(1, "/tv/a.en.srt", 101),
        ];
        for (i, a) in names.iter().enumerate() {
            assert!(!names[i + 1..].contains(a), "{a}");
        }
        assert_eq!(names[0], name(1, "/tv/a.en.srt", 100));
    }
}
