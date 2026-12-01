//! How fast this server converts video, for Manage (docs/transcoding.md).

use axum::Json;
use axum::extract::State;
use cabinet_core::benchmark::{self, Measurement};
use cabinet_core::playback;
use cabinet_core::tasks::{Kind, Scope};
use serde::Serialize;
use utoipa::ToSchema;

use super::error::ApiError;
use crate::AppState;

#[derive(Serialize, ToSchema)]
pub struct Transcoding {
    /// The H.264 encoder: `libx264`, `h264_nvenc`, `h264_vaapi` or `h264_qsv`.
    encoder: String,
    /// The encoder for people: `NVIDIA (NVENC)`, `software (x264)`.
    encoder_name: String,
    /// Found by trying each, as `CABINET_HWACCEL` isn't set.
    encoder_auto: bool,
    /// What tone-maps HDR: `libplacebo` (on the GPU), `tonemapx` or `zscale`.
    tonemapper: String,
    /// The GPU libplacebo runs on.
    gpu: Option<String>,
    /// Codecs of HDR video decoded on the GPU: `h264`, `hevc`, `av1`, `vp9`.
    gpu_decode: Vec<String>,
    /// ffmpeg's version, the encoder and the tone mapper, which speeds depend on.
    fingerprint: String,
    /// The multiple of real time a conversion needs to be offered.
    sustained_speed: f64,
    /// Speeds measured, best preset first within each kind of file.
    measurements: Vec<Measurement>,
    /// Kinds of file in the library not measured with this fingerprint yet:
    /// `4K HDR`, `1080p`.
    unmeasured: Vec<String>,
    /// The measuring under way or waiting for its turn, if any.
    running: Option<Run>,
}

#[derive(Serialize, ToSchema)]
pub struct Run {
    task_id: i64,
    /// Conversions measured so far, of `total`; zero while it waits.
    done: usize,
    total: usize,
}

/// How fast this server converts each kind of file to each quality.
#[utoipa::path(
    get,
    path = "/transcoding",
    tag = "playback",
    responses((status = 200, body = Transcoding))
)]
pub async fn transcoding(State(state): State<AppState>) -> Result<Json<Transcoding>, ApiError> {
    let print = &state.transcode_fingerprint;
    let accel = state.transcoder.accel();
    let detected = state.transcoder.detected();
    Ok(Json(Transcoding {
        encoder: accel.encoder.encoder().into(),
        encoder_name: accel.encoder.describe(),
        encoder_auto: detected.encoder_auto,
        tonemapper: accel.tonemapper.name().into(),
        gpu: detected.gpu.clone(),
        gpu_decode: accel.gpu_decode.clone(),
        fingerprint: print.clone(),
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
    }))
}
