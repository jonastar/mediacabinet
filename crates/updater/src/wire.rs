//! What the updater's API sends, shared with the server that reads it. Fields
//! are only ever added, as a server and an updater from different releases
//! have to understand each other (see `docs/updates.md`).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The label that marks the container to update.
pub const TARGET_LABEL: &str = "tv.mediacabinet.updater.target";

/// Where the updater listens, in the volume it shares with the server, unless
/// `CABINET_UPDATER_SOCKET` says otherwise.
pub const SOCKET: &str = "/run/cabinet-updater/updater.sock";

/// `GET /v1/status`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(as = UpdaterStatus)]
pub struct Status {
    /// The updater's own version.
    pub version: String,
    pub state: State,
    /// The container it updates, when it found exactly one.
    pub target: Option<Target>,
    /// Why it can't update right now, in words for an admin.
    pub problem: Option<String>,
    /// The last update since the updater started.
    pub last: Option<Outcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = UpdaterState)]
pub enum State {
    Idle,
    Pulling,
    Replacing,
    WaitingForHealth,
    RollingBack,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(as = UpdaterTarget)]
pub struct Target {
    /// The container's name.
    pub container: String,
    /// Its image without the tag, such as `ghcr.io/mediacabinet/mediacabinet`.
    pub image: String,
    /// The tag it runs, which is what updating pulls.
    pub tag: String,
    /// The running image's version, from its label.
    pub version: Option<String>,
    /// The tag is an exact version, so it never gets anything newer.
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(as = UpdateOutcome)]
pub struct Outcome {
    pub started_at: i64,
    pub finished_at: i64,
    pub from: Option<String>,
    pub to: Option<String>,
    pub result: OutcomeResult,
    pub error: Option<String>,
    /// The last lines the new container logged, when it failed.
    pub logs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = UpdateResult)]
pub enum OutcomeResult {
    /// The new version runs.
    Updated,
    /// The tag had nothing newer.
    UpToDate,
    /// The new version didn't come up, and the old one runs again.
    RolledBack,
    /// Nothing changed, because a step before the switch failed; or the
    /// switch failed and so did going back.
    Failed,
}

/// The body of an error response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
}
