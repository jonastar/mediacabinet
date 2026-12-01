//! What converts video and how fast, for Manage → Transcoding
//! (docs/transcoding.md).

use axum::Json;
use axum::extract::State;
use cabinet_core::benchmark::{self, Measurement};
use cabinet_core::playback::{self, HwAccel, Tonemapper};
use cabinet_core::server_settings;
use cabinet_core::tasks::{Kind, Scope, Trigger};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::activity::config_changed;
use super::auth::ActingUser;
use super::error::{ApiError, ErrorBody};
use crate::AppState;

#[derive(Serialize, ToSchema)]
pub struct Transcoding {
    /// The H.264 encoder: `libx264`, `h264_nvenc`, `h264_vaapi` or `h264_qsv`.
    encoder: String,
    /// The encoder for people: `NVIDIA (NVENC)`, `Software (x264)`.
    encoder_name: String,
    /// Found by trying each, as none is picked.
    encoder_auto: bool,
    /// What tone-maps HDR: `libplacebo` (on the GPU), `tonemapx` or `zscale`.
    tonemapper: String,
    /// The GPU libplacebo runs on.
    gpu: Option<String>,
    /// Codecs of HDR video decoded on the GPU: `h264`, `hevc`, `av1`, `vp9`.
    gpu_decode: Vec<String>,
    /// What's picked, and what can be.
    settings: TranscodingSettings,
    /// The multiple of real time a conversion needs to be offered.
    sustained_speed: f64,
    /// Speeds measured, best preset first within each kind of file.
    measurements: Vec<Measurement>,
    /// Kinds of file in the library not measured with this hardware yet:
    /// `4K HDR`, `1080p`.
    unmeasured: Vec<String>,
    /// The measuring under way or waiting for its turn, if any.
    running: Option<Run>,
}

/// What's picked in Manage, or set by the environment.
#[derive(Serialize, ToSchema)]
pub struct TranscodingSettings {
    /// `auto`, `none`, `nvenc`, `qsv` or `vaapi:<device>`.
    encoder: String,
    /// `CABINET_HWACCEL` is set, so the encoder is read-only.
    encoder_from_env: bool,
    encoder_options: Vec<SettingOption>,
    /// `auto`, `libplacebo`, `tonemapx` or `zscale`.
    tonemapper: String,
    /// `CABINET_TONEMAP` is set, so the tone mapper is read-only.
    tonemapper_from_env: bool,
    tonemapper_options: Vec<SettingOption>,
    /// Decode HDR video on the GPU where a test shows it can, when tone
    /// mapping there.
    gpu_decode: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SettingOption {
    value: String,
    label: String,
}

#[derive(Serialize, ToSchema)]
pub struct Run {
    task_id: i64,
    /// Conversions measured so far, of `total`; zero while it waits.
    done: usize,
    total: usize,
}

fn option(value: impl Into<String>, label: impl Into<String>) -> SettingOption {
    SettingOption {
        value: value.into(),
        label: label.into(),
    }
}

/// The encoders to offer: those this machine might have, and the one picked.
fn encoder_options(picked: &str) -> Vec<SettingOption> {
    let mut out = vec![
        option("auto", "Automatic"),
        option("none", HwAccel::Software.describe()),
        option("nvenc", HwAccel::Nvenc.describe()),
        option("qsv", HwAccel::Qsv.describe()),
    ];
    let mut vaapi: Vec<HwAccel> = HwAccel::candidates()
        .into_iter()
        .filter(|hw| matches!(hw, HwAccel::Vaapi { .. }))
        .collect();
    if vaapi.is_empty() {
        vaapi.push(HwAccel::parse("vaapi").expect("a known value"));
    }
    out.extend(vaapi.iter().map(|hw| option(hw.value(), hw.describe())));
    if !out.iter().any(|o| o.value == picked) {
        let label = HwAccel::parse(picked).map_or(picked.to_string(), |hw| hw.describe());
        out.push(option(picked, label));
    }
    out
}

fn tonemapper_options() -> Vec<SettingOption> {
    vec![
        option("auto", "Automatic"),
        option("libplacebo", "On the GPU (libplacebo)"),
        option("tonemapx", "On the CPU (tonemapx)"),
        option("zscale", "On the CPU (zscale, the slowest)"),
    ]
}

async fn view(state: &AppState) -> Result<Transcoding, ApiError> {
    let setup = state.transcoder.setup();
    let accel = setup.accel();
    let print = &setup.fingerprint;
    let choices = &setup.choices;
    let saved = server_settings::transcode(&state.db).await?;
    let encoder = choices
        .encoder
        .as_ref()
        .map_or("auto".into(), HwAccel::value);
    Ok(Transcoding {
        encoder: accel.encoder.encoder().into(),
        encoder_name: accel.encoder.describe(),
        encoder_auto: choices.encoder.is_none(),
        tonemapper: accel.tonemapper.name().into(),
        gpu: setup.gpu.clone(),
        gpu_decode: accel.gpu_decode.clone(),
        settings: TranscodingSettings {
            encoder_options: encoder_options(&encoder),
            encoder,
            encoder_from_env: state.transcode_env.encoder.is_some(),
            tonemapper: choices.tonemapper.map_or("auto", Tonemapper::name).into(),
            tonemapper_from_env: state.transcode_env.tonemapper.is_some(),
            tonemapper_options: tonemapper_options(),
            gpu_decode: saved.gpu_decode,
        },
        sustained_speed: playback::SUSTAINED_SPEED,
        measurements: benchmark::measurements(&state.db, print).await?,
        unmeasured: benchmark::unmeasured(&state.db, print)
            .await?
            .iter()
            .map(|c| playback::class_name(c))
            .collect(),
        running: state
            .tasks
            .running(Kind::TranscodeBenchmark, Scope::Server)
            .map(|r| Run {
                task_id: r.task_id,
                done: r.progress.done,
                total: r.progress.total,
            }),
    })
}

/// What converts video, and how fast each kind of file converts to each
/// quality.
#[utoipa::path(
    get,
    path = "/transcoding",
    tag = "playback",
    responses((status = 200, body = Transcoding))
)]
pub async fn transcoding(State(state): State<AppState>) -> Result<Json<Transcoding>, ApiError> {
    Ok(Json(view(&state).await?))
}

/// What to change; `None` leaves it as it is.
#[derive(Deserialize, ToSchema)]
pub struct TranscodingChanges {
    /// `auto`, `none`, `nvenc`, `qsv`, `vaapi` or `vaapi:<device>`.
    encoder: Option<String>,
    /// `auto`, `libplacebo`, `tonemapx` or `zscale`.
    tonemapper: Option<String>,
    gpu_decode: Option<bool>,
}

/// Picks the transcoding hardware. Each part picked is tested first: when one
/// doesn't work here, nothing is saved and the error says why. Otherwise new
/// streams use it straight away, and speeds are measured again.
#[utoipa::path(
    put,
    path = "/transcoding",
    tag = "playback",
    request_body = TranscodingChanges,
    responses((status = 200, body = Transcoding), (status = 400, body = ErrorBody))
)]
pub async fn update_transcoding(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Json(body): Json<TranscodingChanges>,
) -> Result<Json<Transcoding>, ApiError> {
    let mut saved = server_settings::transcode(&state.db).await?;
    if let Some(value) = &body.encoder {
        if state.transcode_env.encoder.is_some() {
            return Err(ApiError::BadRequest("CABINET_HWACCEL decides this.".into()));
        }
        saved.encoder = match value.trim() {
            "" | "auto" => None,
            value => Some(
                HwAccel::parse(value)
                    .ok_or_else(|| {
                        ApiError::BadRequest(format!("There's no encoder called {value}."))
                    })?
                    .value(),
            ),
        };
    }
    if let Some(value) = &body.tonemapper {
        if state.transcode_env.tonemapper.is_some() {
            return Err(ApiError::BadRequest("CABINET_TONEMAP decides this.".into()));
        }
        saved.tonemapper = Tonemapper::parse(value)
            .ok_or_else(|| ApiError::BadRequest(format!("There's no tone mapper called {value}.")))?
            .map(|t| t.name().to_string());
    }
    if let Some(on) = body.gpu_decode {
        saved.gpu_decode = on;
    }
    let setup = state
        .transcoder
        .reconfigure(state.transcode_env.choices(&saved))
        .await
        .map_err(ApiError::BadRequest)?;
    let changed = server_settings::set_transcode(&state.db, &saved).await?;
    if !changed.is_empty() {
        config_changed(&state, actor, "server", "changed", 1, None, &changed).await;
    }
    // Other hardware, other speeds.
    state.benchmark_asked.lock().unwrap().clear();
    if !benchmark::unmeasured(&state.db, &setup.fingerprint)
        .await?
        .is_empty()
    {
        state
            .tasks
            .request(Kind::TranscodeBenchmark, Scope::Server, Trigger::Manual)
            .await?;
    }
    Ok(Json(view(&state).await?))
}
