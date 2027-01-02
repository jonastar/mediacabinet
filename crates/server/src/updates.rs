//! Updates (`docs/updates.md`): checking GitHub for server releases newer
//! than this one, and installing them through the updater, by hand or on
//! their own in a window.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use cabinet_core::server_settings;
use cabinet_updater::client::Client;
use cabinet_updater::version::{Channel, Version};
use cabinet_updater::wire::{OutcomeResult, State, Status};
use chrono::Timelike;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::sessions::Sessions;
use crate::transcode::Transcoder;

/// Where releases are published.
pub const REPOSITORY: &str = "mediacabinet/mediacabinet";
/// The first check, a while after starting so a restart loop doesn't hammer GitHub.
const FIRST_CHECK: Duration = Duration::from_secs(10 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(12 * 60 * 60);
/// How often the window for automatic updates is looked at.
const AUTO_EVERY: Duration = Duration::from_secs(10 * 60);
/// How long that window lasts.
const WINDOW_HOURS: u32 = 2;

/// How this server was installed, for the instructions to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Install {
    /// The image, which sets `CABINET_INSTALL=docker`.
    Docker,
    /// A release archive, or built from source.
    Archive,
}

/// A server release.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Release {
    pub version: String,
    /// What changed, as Markdown: the version's changelog section.
    pub notes: String,
    /// Its page on GitHub, with the downloads.
    pub url: String,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Checked {
    pub at: Option<i64>,
    pub error: Option<String>,
    /// Every server release, newest first.
    releases: Vec<(Version, Release)>,
    etag: Option<String>,
}

#[derive(Clone)]
pub struct Updates {
    pub current: Version,
    /// `CABINET_UPDATE_CHECK` isn't `false`.
    pub check_enabled: bool,
    pub install: Install,
    /// The updater's socket; see [`Updates::updater`].
    updater: Option<Client>,
    http: reqwest::Client,
    /// GitHub's API, or `CABINET_UPDATE_URL` in tests.
    api: String,
    checked: Arc<Mutex<Checked>>,
    checking: Arc<tokio::sync::Mutex<()>>,
}

/// One entry of GitHub's release list.
#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
}

/// Server releases from GitHub's list, newest first. The players release
/// from the same repository under their own tags.
fn server_releases(list: Vec<GithubRelease>) -> Vec<(Version, Release)> {
    let mut out: Vec<(Version, Release)> = list
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let version = Version::parse(r.tag_name.strip_prefix("server/")?)?;
            Some((
                version,
                Release {
                    version: version.to_string(),
                    notes: r.body.unwrap_or_default().trim().to_string(),
                    url: r.html_url,
                    published_at: r.published_at,
                },
            ))
        })
        .filter(|(v, _)| !v.dev)
        .collect();
    out.sort_by_key(|(v, _)| std::cmp::Reverse(*v));
    out
}

/// Whether `hour` is in the window starting at `start`.
fn in_window(hour: u32, start: u32) -> bool {
    (hour + 24 - start) % 24 < WINDOW_HOURS
}

impl Updates {
    pub fn from_env() -> anyhow::Result<Updates> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let check_enabled = match var("CABINET_UPDATE_CHECK").as_deref() {
            None | Some("true" | "1") => true,
            Some("false" | "0") => false,
            Some(other) => anyhow::bail!("CABINET_UPDATE_CHECK must be true or false, not {other}"),
        };
        let updater = Client::new(&cabinet_updater::socket_path());
        let install = match var("CABINET_INSTALL").as_deref() {
            Some("docker") => Install::Docker,
            _ => Install::Archive,
        };
        let version = env!("CARGO_PKG_VERSION");
        Ok(Updates {
            current: Version::parse(version).context("the server's own version")?,
            check_enabled,
            install,
            updater,
            http: reqwest::Client::builder()
                .user_agent(format!("media-cabinet/{version}"))
                .timeout(Duration::from_secs(30))
                .build()?,
            api: var("CABINET_UPDATE_URL")
                .map(|u| u.trim_end_matches('/').to_string())
                .unwrap_or_else(|| "https://api.github.com".into()),
            checked: Arc::default(),
            checking: Arc::default(),
        })
    }

    pub fn checked(&self) -> Checked {
        self.checked.lock().unwrap().clone()
    }

    /// Releases newer than this server, newest first.
    pub fn newer(&self) -> Vec<Release> {
        let checked = self.checked.lock().unwrap();
        checked
            .releases
            .iter()
            .filter(|(v, _)| *v > self.current)
            .map(|(_, r)| r.clone())
            .collect()
    }

    /// The newest release newer than this server that a container on `tag` gets.
    pub fn installable(&self, tag: &str) -> Option<String> {
        let channel = Channel::of_tag(tag);
        let checked = self.checked.lock().unwrap();
        checked
            .releases
            .iter()
            .find(|(v, _)| *v > self.current && channel.follows(v))
            .map(|(v, _)| v.to_string())
    }

    /// Asks GitHub for the releases. A failure is kept to show, and the
    /// releases from the last check that worked stay.
    pub async fn check(&self, db: &sqlx::SqlitePool) {
        if !self.check_enabled {
            return;
        }
        let _one_at_a_time = self.checking.lock().await;
        let etag = self.checked.lock().unwrap().etag.clone();
        let result = self.fetch(etag).await;
        let now = cabinet_core::catalog::now();
        let newest = {
            let mut checked = self.checked.lock().unwrap();
            checked.at = Some(now);
            match result {
                Ok(Some((releases, etag))) => {
                    checked.releases = releases;
                    checked.etag = etag;
                    checked.error = None;
                }
                Ok(None) => checked.error = None,
                Err(e) => {
                    tracing::warn!("checking for updates: {e:#}");
                    checked.error = Some(format!("{e:#}"));
                }
            }
            checked
                .releases
                .first()
                .filter(|(v, _)| *v > self.current)
                .map(|(v, _)| v.to_string())
        };
        if let Some(version) = newest {
            match server_settings::announce_update(db, &version).await {
                Ok(true) => tracing::info!(version, "a newer version is out"),
                Ok(false) => {}
                Err(e) => tracing::warn!("announcing an update: {e}"),
            }
        }
    }

    /// The releases and their ETag, or `None` when they haven't changed.
    async fn fetch(
        &self,
        etag: Option<String>,
    ) -> anyhow::Result<Option<(Vec<(Version, Release)>, Option<String>)>> {
        let mut request = self
            .http
            .get(format!(
                "{}/repos/{REPOSITORY}/releases?per_page=100",
                self.api
            ))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let response = request.send().await.context("GitHub can't be reached")?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        if !response.status().is_success() {
            anyhow::bail!("GitHub answered {}", response.status());
        }
        let etag = response
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let list: Vec<GithubRelease> = response.json().await.context("reading GitHub's answer")?;
        Ok(Some((server_releases(list), etag)))
    }

    /// The updater, when one is set up: it has made its socket in the volume
    /// they share. It's looked for each time, as it may start after this.
    pub fn updater(&self) -> Option<&Client> {
        self.updater.as_ref().filter(|u| u.present())
    }

    /// The updater's status, or why it can't be had.
    pub async fn updater_status(&self) -> Option<Result<Status, String>> {
        let updater = self.updater()?;
        Some(updater.status().await.map_err(|e| e.to_string()))
    }

    /// Checks now and then, and installs updates in the window when that's on.
    pub fn spawn(&self, db: sqlx::SqlitePool, sessions: Sessions, transcoder: Transcoder) {
        if self.check_enabled {
            let updates = self.clone();
            let db = db.clone();
            tokio::spawn(async move {
                tokio::time::sleep(FIRST_CHECK).await;
                loop {
                    updates.check(&db).await;
                    tokio::time::sleep(CHECK_EVERY).await;
                }
            });
        }
        if self.updater.is_some() {
            let updates = self.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(AUTO_EVERY).await;
                    updates.maybe_install(&db, &sessions, &transcoder).await;
                }
            });
        }
    }

    /// Installs the newest release now, if automatic updates are on, it's in
    /// their window, there is one the container's tag gets, it didn't fail
    /// before, and nobody is watching.
    async fn maybe_install(
        &self,
        db: &sqlx::SqlitePool,
        sessions: &Sessions,
        transcoder: &Transcoder,
    ) {
        let Some(updater) = self.updater() else {
            return;
        };
        let Ok(saved) = server_settings::saved(db).await else {
            return;
        };
        let hour = chrono::Local::now().hour();
        if !saved.auto_update || !in_window(hour, saved.auto_update_hour as u32) {
            return;
        }
        let status = match updater.status().await {
            Ok(status) => status,
            Err(e) => {
                tracing::warn!("automatic update: {e}");
                return;
            }
        };
        if status.state != State::Idle || status.problem.is_some() {
            return;
        }
        let Some(target) = &status.target else {
            return;
        };
        let Some(version) = self.installable(&target.tag) else {
            return;
        };
        let failed_before = status.last.as_ref().is_some_and(|last| {
            last.to.as_deref() == Some(version.as_str())
                && matches!(
                    last.result,
                    OutcomeResult::RolledBack | OutcomeResult::Failed
                )
        });
        if failed_before {
            return;
        }
        if !sessions.snapshot().is_empty() || transcoder.active() {
            tracing::info!(version, "automatic update waits until nobody is watching");
            return;
        }
        tracing::info!(version, "installing an update on its own");
        if let Err(e) = updater.update().await {
            tracing::warn!("automatic update: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, draft: bool) -> GithubRelease {
        GithubRelease {
            tag_name: tag.into(),
            draft,
            prerelease: false,
            body: Some(" notes ".into()),
            html_url: format!("https://example.com/{tag}"),
            published_at: None,
        }
    }

    #[test]
    fn keeps_published_server_releases_newest_first() {
        let releases = server_releases(vec![
            release("server/v2026.1.0", false),
            release("android/v2026.9.0", false),
            release("server/v2026.3.0", true),
            release("server/v2026.2.1", false),
            release("server/v2026.10.0", false),
        ]);
        let versions: Vec<String> = releases.iter().map(|(_, r)| r.version.clone()).collect();
        assert_eq!(versions, ["2026.10.0", "2026.2.1", "2026.1.0"]);
        assert_eq!(releases[0].1.notes, "notes");
    }

    #[test]
    fn the_window_wraps_past_midnight() {
        assert!(in_window(3, 3) && in_window(4, 3) && !in_window(5, 3) && !in_window(2, 3));
        assert!(in_window(23, 23) && in_window(0, 23) && !in_window(1, 23));
    }
}
