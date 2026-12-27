//! The activity log, filtered for whoever is looking.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Query, State};
use cabinet_core::activity::sessions::{self, WatchStats};
use cabinet_core::activity::{self, ActivityError, ActivityFilter, ActivityPage, UserRef};
use cabinet_core::playback::{Mode, StreamOutput};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::ApiError;
use super::auth::{Actor, Viewer};
use super::error::ErrorBody;
use crate::AppState;
use crate::monitor::MonitorPage;
use crate::sessions::{PlayingItem, Source, is_local};
use crate::transcode::StreamStats;

impl From<ActivityError> for ApiError {
    fn from(err: ActivityError) -> Self {
        match err {
            ActivityError::Invalid(m) => ApiError::BadRequest(m),
            ActivityError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

/// Records a configuration change for admins: what changed and which fields,
/// never their values (keys and secrets stay out of the log).
pub async fn config_changed(
    state: &AppState,
    actor: Option<i64>,
    target: &str,
    action: &str,
    id: i64,
    name: Option<&str>,
    fields: &[&str],
) {
    let entry = activity::config_changed(
        cabinet_core::catalog::now(),
        actor,
        target,
        action,
        id,
        name,
        fields,
    );
    activity::record_or_warn(&state.db, entry).await;
}

/// What happened, newest first: only the entries the caller may see. Admins see
/// everything; others see what's for everyone and what's about themselves.
#[utoipa::path(
    get,
    operation_id = "list_activity",
    path = "/activity",
    tag = "activity",
    params(ActivityFilter),
    responses((status = 200, body = ActivityPage), (status = 400, body = ErrorBody))
)]
pub async fn list(
    State(state): State<AppState>,
    Actor(actor): Actor,
    Query(filter): Query<ActivityFilter>,
) -> Result<Json<ActivityPage>, ApiError> {
    let viewer = activity::Viewer {
        user: actor.user,
        admin: actor.admin,
    };
    Ok(Json(activity::list(&state.db, viewer, &filter).await?))
}

#[derive(Serialize, ToSchema)]
pub struct Cleared {
    removed: u64,
}

/// Clears what you watched from the activity log. Resume points and played
/// marks stay.
#[utoipa::path(
    delete,
    path = "/activity/mine/watch",
    tag = "activity",
    responses((status = 200, body = Cleared))
)]
pub async fn clear_my_watch(
    State(state): State<AppState>,
    Viewer(user): Viewer,
) -> Result<Json<Cleared>, ApiError> {
    Ok(Json(Cleared {
        removed: activity::clear_watch(&state.db, user).await?,
    }))
}

/// Something being played right now.
#[derive(Serialize, ToSchema)]
pub struct NowPlayingStream {
    /// The playback session: the same through seeks and quality changes.
    id: String,
    user: UserRef,
    /// The user is incognito; only admins see these streams of others.
    incognito: bool,
    item: PlayingItem,
    /// The device or browser playing it.
    client: String,
    position_seconds: f64,
    duration_seconds: Option<f64>,
    paused: bool,
    started_at: i64,
    /// How it's streamed; admins only.
    detail: Option<StreamDetail>,
}

/// How a stream is sent, for admins.
#[derive(Serialize, ToSchema)]
pub struct StreamDetail {
    address: Option<String>,
    /// From this network (or an address that couldn't be told).
    local: bool,
    /// What the server sent over the last half minute, in kbit/s.
    bitrate_kbps: Option<f64>,
    mode: Mode,
    /// Why it isn't played directly.
    reasons: Vec<String>,
    source: Source,
    /// What an HLS stream carries.
    output: Option<StreamOutput>,
    /// How ffmpeg is doing, when remuxing or transcoding.
    transcode: Option<StreamStats>,
}

#[derive(Serialize, ToSchema)]
pub struct NowPlaying {
    /// Longest playing first.
    streams: Vec<NowPlayingStream>,
}

/// What's being played right now. Incognito users' streams are shown only to
/// themselves and admins; how each is streamed only to admins.
#[utoipa::path(
    get,
    path = "/activity/now",
    tag = "activity",
    responses((status = 200, body = NowPlaying))
)]
pub async fn now_playing(
    State(state): State<AppState>,
    Actor(actor): Actor,
) -> Result<Json<NowPlaying>, ApiError> {
    let snapshot = state.sessions.snapshot();
    if snapshot.is_empty() {
        return Ok(Json(NowPlaying { streams: vec![] }));
    }
    let users: HashMap<i64, (String, bool)> =
        sqlx::query_as::<_, (i64, String, bool)>("SELECT id, name, incognito FROM app_user")
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .map(|(id, name, incognito)| (id, (name, incognito)))
            .collect();
    let mut streams = Vec::new();
    for s in snapshot {
        let Some((name, incognito)) = users.get(&s.user) else {
            continue;
        };
        if *incognito && !actor.admin && s.user != actor.user {
            continue;
        }
        let detail = if actor.admin {
            let plan = &s.plan;
            let transcode = match &s.job {
                Some(job) => state.transcoder.stats(job, false).await,
                None => None,
            };
            Some(StreamDetail {
                address: s.address.map(|a| a.to_string()),
                local: s.address.is_none_or(is_local),
                bitrate_kbps: s.bitrate_kbps,
                mode: plan.mode,
                reasons: plan.reasons.clone(),
                source: plan.source.clone(),
                output: plan.output.clone(),
                transcode,
            })
        } else {
            None
        };
        streams.push(NowPlayingStream {
            id: s.id,
            user: UserRef {
                id: s.user,
                name: name.clone(),
            },
            incognito: *incognito,
            item: PlayingItem::from(&s.context),
            client: s.client,
            position_seconds: s.position,
            duration_seconds: s.duration,
            paused: s.paused,
            started_at: s.started_at,
            detail,
        });
    }
    Ok(Json(NowPlaying { streams }))
}

#[derive(Deserialize, IntoParams)]
pub struct WatchStatsQuery {
    /// How many days back, 1 to 90; 30 when left out.
    days: Option<i64>,
}

/// How many users watched something lately, how many titles, and for how long.
#[utoipa::path(
    get,
    path = "/activity/stats",
    tag = "activity",
    params(WatchStatsQuery),
    responses((status = 200, body = WatchStats))
)]
pub async fn watch_stats(
    State(state): State<AppState>,
    Query(q): Query<WatchStatsQuery>,
) -> Result<Json<WatchStats>, ApiError> {
    let days = q.days.unwrap_or(30).clamp(1, 90);
    Ok(Json(
        sessions::stats(&state.db, days, cabinet_core::catalog::now())
            .await
            .map_err(ActivityError::Db)?,
    ))
}

#[derive(Deserialize, IntoParams)]
pub struct MonitorQuery {
    /// Only samples after this time (unix seconds), to add to what you have.
    since: Option<i64>,
}

/// The server's load over the last hour, sampled every few seconds: media
/// bandwidth, and CPU and memory for the server (with its ffmpegs) and the
/// whole machine.
#[utoipa::path(
    get,
    path = "/monitor",
    tag = "activity",
    params(MonitorQuery),
    responses((status = 200, body = MonitorPage))
)]
pub async fn monitor(
    State(state): State<AppState>,
    Query(q): Query<MonitorQuery>,
) -> Json<MonitorPage> {
    Json(state.monitor.page(q.since))
}
