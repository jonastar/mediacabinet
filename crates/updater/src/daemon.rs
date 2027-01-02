//! `media-cabinet updater`: holds the Docker socket and replaces the Media
//! Cabinet container when the server asks. See `docs/updates.md`.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use axum::extract::State as AxumState;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value;
use tokio::net::UnixListener;

use crate::docker::Docker;
use crate::recreate;
use crate::version::{Channel, Version};
use crate::wire::{ErrorBody, Outcome, OutcomeResult, State, Status, TARGET_LABEL, Target};

/// The image it updates, unless `CABINET_UPDATER_IMAGE` says otherwise.
pub const OFFICIAL_IMAGE: &str = "ghcr.io/mediacabinet/mediacabinet";
/// The label every release image carries its version in.
const VERSION_LABEL: &str = "org.opencontainers.image.version";
/// The name the running container has while its replacement starts.
const PREVIOUS: &str = "-previous";
/// How long the old container gets to stop.
const STOP_GRACE: Duration = Duration::from_secs(30);
/// How long the new one gets to be healthy: migrations on a large database are slow.
const HEALTH_WAIT: Duration = Duration::from_secs(11 * 60);
/// Without a health check, running this long counts as healthy.
const RUNNING_FOR: Duration = Duration::from_secs(30);
const LOG_LINES: usize = 200;

#[derive(Clone)]
struct Updater {
    docker: Docker,
    image: Arc<str>,
    progress: Arc<Mutex<Progress>>,
}

struct Progress {
    state: Option<State>,
    last: Option<Outcome>,
}

pub async fn run() -> anyhow::Result<()> {
    let socket = crate::socket_path();
    let image = std::env::var("CABINET_UPDATER_IMAGE")
        .ok()
        .map(|i| i.trim().to_string())
        .filter(|i| !i.is_empty())
        .unwrap_or_else(|| OFFICIAL_IMAGE.into());
    let updater = Updater {
        docker: Docker::from_env()?,
        image: image.into(),
        progress: Arc::new(Mutex::new(Progress {
            state: None,
            last: None,
        })),
    };

    if let Err(e) = updater.recover().await {
        tracing::warn!("finishing an interrupted update: {e:#}");
    }

    let app = Router::new()
        .route("/v1/health", get(|| async { "ok" }))
        .route("/v1/status", get(status))
        .route("/v1/update", post(update))
        .with_state(updater);
    let listener = listen(&socket)?;
    tracing::info!(socket = %socket.display(), "Media Cabinet updater listening");
    axum::serve(listener, app).await?;
    Ok(())
}

/// Listens on `socket`, in place of one left by an updater that's gone. Anyone
/// who can reach the socket may use it, whatever user the server runs as: the
/// volume it's in is what limits who that is.
fn listen(socket: &Path) -> anyhow::Result<UnixListener> {
    if let Some(dir) = socket.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    }
    match std::fs::remove_file(socket) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(e).with_context(|| format!("removing the old {}", socket.display()));
        }
        _ => {}
    }
    let listener =
        UnixListener::bind(socket).with_context(|| format!("listening on {}", socket.display()))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o666))?;
    Ok(listener)
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

struct Refusal(StatusCode, String);

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.0, Json(ErrorBody { error: self.1 })).into_response()
    }
}

impl Updater {
    fn set_state(&self, state: Option<State>) {
        self.progress.lock().unwrap().state = state;
    }

    /// The container to update: exactly one with the label, running an image
    /// from the repository it updates. With it, whether it can be updated.
    async fn target(&self) -> Result<(Value, Target), String> {
        let found = self
            .docker
            .containers_labelled(&format!("{TARGET_LABEL}=true"))
            .await
            .map_err(|e| e.to_string())?;
        let current: Vec<&Value> = found
            .iter()
            .filter(|c| !names(c).iter().any(|n| n.ends_with(PREVIOUS)))
            .collect();
        let summary = match current.as_slice() {
            [one] => *one,
            [] => {
                return Err(format!(
                    "No container has the label {TARGET_LABEL}=true, so there's nothing to update."
                ));
            }
            _ => {
                return Err(format!(
                    "More than one container has the label {TARGET_LABEL}=true; give it to one only."
                ));
            }
        };
        let id = summary["Id"].as_str().unwrap_or_default();
        let container = self
            .docker
            .container(id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "The container went away.".to_string())?;
        let reference = container["Config"]["Image"].as_str().unwrap_or_default();
        let (image, tag) = recreate::split_reference(reference);
        if image != *self.image {
            return Err(format!(
                "The labelled container runs {reference}, and the updater only updates {}.",
                self.image
            ));
        }
        let Some(tag) = tag else {
            return Err(format!(
                "The container runs {reference}, an exact image: give it a tag such as latest."
            ));
        };
        let running = self
            .docker
            .image(container["Image"].as_str().unwrap_or_default())
            .await
            .map_err(|e| e.to_string())?;
        let version = running
            .as_ref()
            .and_then(|i| i["Config"]["Labels"][VERSION_LABEL].as_str())
            .map(str::to_string);
        let target = Target {
            container: container["Name"]
                .as_str()
                .unwrap_or_default()
                .trim_start_matches('/')
                .to_string(),
            image,
            pinned: Channel::of_tag(&tag).pinned(),
            tag,
            version,
        };
        Ok((container, target))
    }

    async fn status(&self) -> Status {
        let (state, last) = {
            let p = self.progress.lock().unwrap();
            (p.state, p.last.clone())
        };
        let (target, problem) = match self.target().await {
            Ok((_, target)) => {
                let problem = target.pinned.then(|| {
                    format!(
                        "The container runs the tag {}, an exact version that never changes. \
                         Use latest, or a year such as 2026, to get updates.",
                        target.tag
                    )
                });
                (Some(target), problem)
            }
            Err(problem) => (None, Some(problem)),
        };
        Status {
            version: env!("CARGO_PKG_VERSION").into(),
            state: state.unwrap_or(State::Idle),
            target,
            problem,
            last,
        }
    }

    /// Updates the target; records how it went.
    async fn update(self, started_at: i64, container: Value, target: Target) {
        let from = target.version.clone();
        let mut outcome = Outcome {
            started_at,
            finished_at: 0,
            from,
            to: None,
            result: OutcomeResult::Failed,
            error: None,
            logs: vec![],
        };
        if let Err(e) = self.replace(&container, &target, &mut outcome).await {
            tracing::warn!("update failed: {e:#}");
            // Going back failed after the switch did: keep both reasons.
            outcome.error = Some(match outcome.error.take() {
                Some(first) => format!("{first}; then going back failed: {e:#}"),
                None => format!("{e:#}"),
            });
            outcome.result = OutcomeResult::Failed;
        }
        outcome.finished_at = now();
        tracing::info!(result = ?outcome.result, to = ?outcome.to, "update finished");
        {
            let mut p = self.progress.lock().unwrap();
            p.last = Some(outcome);
            p.state = None;
        }
    }

    /// Pulls the target's tag and, when it has something newer, switches the
    /// container to it, going back if it doesn't come up.
    async fn replace(
        &self,
        container: &Value,
        target: &Target,
        outcome: &mut Outcome,
    ) -> anyhow::Result<()> {
        let docker = &self.docker;
        let reference = format!("{}:{}", target.image, target.tag);
        self.set_state(Some(State::Pulling));
        docker.pull(&target.image, &target.tag).await?;
        let new_image = docker
            .image(&reference)
            .await?
            .with_context(|| format!("{reference} isn't here after pulling it"))?;
        let new_id = new_image["Id"].as_str().unwrap_or_default().to_string();
        let to = new_image["Config"]["Labels"][VERSION_LABEL]
            .as_str()
            .map(str::to_string);
        outcome.to = to.clone();
        let old_id = container["Image"].as_str().unwrap_or_default().to_string();
        if new_id == old_id {
            outcome.result = OutcomeResult::UpToDate;
            return Ok(());
        }
        let older = match (
            target.version.as_deref().and_then(Version::parse),
            to.as_deref().and_then(Version::parse),
        ) {
            (Some(old), Some(new)) => new < old,
            _ => false,
        };
        if older {
            anyhow::bail!(
                "{reference} is {}, older than the {} running, so it wasn't installed.",
                to.unwrap_or_default(),
                target.version.clone().unwrap_or_default()
            );
        }
        let old_image = docker.image(&old_id).await?.unwrap_or(Value::Null);
        let spec = recreate::spec(container, &old_image, &reference);
        let name = spec.name.clone();
        let previous = format!("{name}{PREVIOUS}");
        let old = container["Id"].as_str().unwrap_or_default().to_string();

        self.set_state(Some(State::Replacing));
        tracing::info!(container = name, from = ?target.version, to = ?outcome.to, "replacing");
        docker.rename(&old, &previous).await?;
        let new = match self.create(&spec).await {
            Ok(id) => id,
            Err(e) => {
                docker.rename(&old, &name).await?;
                return Err(e.context("creating the new container"));
            }
        };
        if let Err(e) = docker.stop(&old, STOP_GRACE).await {
            docker.remove(&new).await?;
            docker.rename(&old, &name).await?;
            return Err(anyhow::Error::from(e).context("stopping the running container"));
        }
        let started = docker.start(&new).await;
        let healthy = match started {
            Ok(()) => {
                self.set_state(Some(State::WaitingForHealth));
                self.wait_healthy(&new).await
            }
            Err(e) => Err(anyhow::Error::from(e).context("starting the new container")),
        };
        match healthy {
            Ok(()) => {
                docker.remove(&old).await?;
                docker.remove_image_if_unused(&old_id).await;
                outcome.result = OutcomeResult::Updated;
                Ok(())
            }
            Err(e) => {
                outcome.logs = docker.logs(&new, LOG_LINES).await.unwrap_or_default();
                outcome.error = Some(format!("{e:#}"));
                self.set_state(Some(State::RollingBack));
                tracing::warn!("the new container didn't come up ({e:#}); going back");
                docker.remove(&new).await?;
                docker.rename(&old, &name).await?;
                docker.start(&old).await?;
                outcome.result = OutcomeResult::RolledBack;
                Ok(())
            }
        }
    }

    async fn create(&self, spec: &recreate::Spec) -> anyhow::Result<String> {
        let id = self.docker.create(&spec.name, spec.body.clone()).await?;
        for (network, endpoint) in &spec.more_networks {
            if let Err(e) = self.docker.connect(network, &id, endpoint.clone()).await {
                let _ = self.docker.remove(&id).await;
                return Err(anyhow::Error::from(e).context(format!("joining {network}")));
            }
        }
        Ok(id)
    }

    /// Until Docker says it's healthy, or it has run a while without a health check.
    async fn wait_healthy(&self, id: &str) -> anyhow::Result<()> {
        let start = Instant::now();
        let mut running_since: Option<Instant> = None;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let c = self
                .docker
                .container(id)
                .await?
                .context("the new container went away")?;
            let state = &c["State"];
            match state["Status"].as_str().unwrap_or_default() {
                "running" => {}
                "restarting" | "exited" | "dead" => {
                    anyhow::bail!(
                        "the new container stopped (exit code {})",
                        state["ExitCode"].as_i64().unwrap_or(-1)
                    );
                }
                _ => {}
            }
            match state["Health"]["Status"].as_str() {
                Some("healthy") => return Ok(()),
                Some("unhealthy") => anyhow::bail!("the new container's health check failed"),
                Some(_) => {}
                // Counted from when it's first seen running, not from the first look.
                None if state["Status"] == "running" => {
                    let since = *running_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= RUNNING_FOR {
                        return Ok(());
                    }
                }
                None => {}
            }
            if start.elapsed() > HEALTH_WAIT {
                anyhow::bail!(
                    "the new container wasn't healthy after {} minutes",
                    HEALTH_WAIT.as_secs() / 60
                );
            }
        }
    }

    /// After the updater restarted in the middle of an update: a container
    /// left as `…-previous` means it didn't finish. The new one is kept if
    /// it's healthy; otherwise the previous one comes back.
    async fn recover(&self) -> anyhow::Result<()> {
        let found = self
            .docker
            .containers_labelled(&format!("{TARGET_LABEL}=true"))
            .await?;
        for summary in &found {
            let summary_names = names(summary);
            let Some(name) = summary_names.iter().find_map(|n| n.strip_suffix(PREVIOUS)) else {
                continue;
            };
            let previous_id = summary["Id"].as_str().unwrap_or_default();
            let current = self.docker.container(name).await?;
            let healthy = current.as_ref().is_some_and(|c| {
                c["State"]["Status"] == "running"
                    && c["State"]["Health"]["Status"]
                        .as_str()
                        .is_none_or(|h| h == "healthy")
            });
            if healthy {
                tracing::info!(
                    container = name,
                    "the new container is up; removing the old one"
                );
                self.docker.remove(previous_id).await?;
                continue;
            }
            tracing::warn!(container = name, "the update didn't finish; going back");
            if let Some(current) = current {
                self.docker
                    .remove(current["Id"].as_str().unwrap_or_default())
                    .await?;
            }
            self.docker.rename(previous_id, name).await?;
            self.docker.start(previous_id).await?;
        }
        Ok(())
    }
}

/// A container summary's names, without Docker's leading `/`.
fn names(summary: &Value) -> Vec<String> {
    summary["Names"]
        .as_array()
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .map(|n| n.trim_start_matches('/').to_string())
                .collect()
        })
        .unwrap_or_default()
}

async fn status(AxumState(updater): AxumState<Updater>) -> Json<Status> {
    Json(updater.status().await)
}

/// Starts an update and answers straight away; progress is in the status.
async fn update(AxumState(updater): AxumState<Updater>) -> Result<StatusCode, Refusal> {
    {
        let mut p = updater.progress.lock().unwrap();
        if p.state.is_some() {
            return Err(Refusal(
                StatusCode::CONFLICT,
                "An update is already running.".into(),
            ));
        }
        p.state = Some(State::Pulling);
    }
    let found = updater.target().await;
    let (container, target) = match found {
        Ok(found) if !found.1.pinned => found,
        Ok((_, target)) => {
            updater.set_state(None);
            return Err(Refusal(
                StatusCode::CONFLICT,
                format!(
                    "The container runs {}, an exact version that never changes.",
                    target.tag
                ),
            ));
        }
        Err(problem) => {
            updater.set_state(None);
            return Err(Refusal(StatusCode::CONFLICT, problem));
        }
    };
    tokio::spawn(updater.update(now(), container, target));
    Ok(StatusCode::ACCEPTED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn listens_in_place_of_a_stale_socket() {
        let dir = std::env::temp_dir().join(format!("cabinet-updater-{}", std::process::id()));
        let socket = dir.join("shared/updater.sock");
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        std::fs::write(&socket, "left by an updater that's gone").unwrap();

        let _listener = listen(&socket).unwrap();
        let mode = std::fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o666);
        tokio::net::UnixStream::connect(&socket).await.unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
