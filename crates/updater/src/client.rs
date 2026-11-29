//! How the server talks to the updater: HTTP over the Unix socket in the
//! volume they share. Reaching the socket is the permission, so there's no
//! token: only containers given the volume can.

use std::path::{Path, PathBuf};

use crate::wire::{ErrorBody, Status};

#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    socket: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// It isn't running, or the socket is left from one that was.
    #[error("The updater can't be reached at {0}: {1}")]
    Unreachable(String, String),
    /// It answered, and said no.
    #[error("{0}")]
    Refused(String),
}

/// The host in URLs, which the socket makes meaningless.
const BASE: &str = "http://updater";

impl Client {
    /// A client for the socket at `socket`; `None` where there are no Unix
    /// sockets, as the updater doesn't run there.
    pub fn new(socket: &Path) -> Option<Client> {
        #[cfg(unix)]
        {
            let http = reqwest::Client::builder()
                .unix_socket(socket)
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .expect("an HTTP client");
            Some(Client {
                http,
                socket: socket.to_path_buf(),
            })
        }
        #[cfg(not(unix))]
        {
            let _ = socket;
            None
        }
    }

    /// Whether an updater has made its socket, so is set up.
    pub fn present(&self) -> bool {
        self.socket.exists()
    }

    pub async fn health(&self) -> bool {
        self.http
            .get(format!("{BASE}/v1/health"))
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
    }

    pub async fn status(&self) -> Result<Status, ClientError> {
        let response = self
            .send(self.http.get(format!("{BASE}/v1/status")))
            .await?;
        response.json().await.map_err(|e| self.unreachable(e))
    }

    /// Starts an update; it carries on after this returns, and stops this server.
    pub async fn update(&self) -> Result<(), ClientError> {
        self.send(self.http.post(format!("{BASE}/v1/update")))
            .await?;
        Ok(())
    }

    fn unreachable(&self, e: reqwest::Error) -> ClientError {
        ClientError::Unreachable(self.socket.display().to_string(), e.to_string())
    }

    async fn send(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, ClientError> {
        let response = request.send().await.map_err(|e| self.unreachable(e))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let error = response
            .json::<ErrorBody>()
            .await
            .map(|b| b.error)
            .unwrap_or_else(|_| status.to_string());
        Err(ClientError::Refused(error))
    }
}
