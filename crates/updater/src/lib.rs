//! The updater: a small process with the Docker socket that replaces the Media
//! Cabinet container when the server asks, so the server itself never needs
//! the socket. It runs as `media-cabinet updater`, from the same image. See
//! `docs/updates.md`.

pub mod client;
pub mod version;
pub mod wire;

#[cfg(unix)]
mod daemon;
#[cfg(unix)]
mod docker;
#[cfg(unix)]
mod recreate;

/// Runs the updater until it's stopped.
#[cfg(unix)]
pub async fn run() -> anyhow::Result<()> {
    daemon::run().await
}

/// Where the updater listens: `CABINET_UPDATER_SOCKET`, or
/// [`wire::SOCKET`] in the volume it shares with the server.
pub fn socket_path() -> std::path::PathBuf {
    std::env::var("CABINET_UPDATER_SOCKET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| wire::SOCKET.into())
        .into()
}

#[cfg(not(unix))]
pub async fn run() -> anyhow::Result<()> {
    anyhow::bail!("the updater talks to Docker over its Unix socket, so it only runs on Linux")
}
