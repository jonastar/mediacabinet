//! The few Docker Engine API calls the updater makes, over its Unix socket.
//! Containers and images are kept as JSON, so settings this code doesn't know
//! about are carried over unchanged when a container is recreated.

use std::time::Duration;

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct DockerError(pub String);

type Result<T> = std::result::Result<T, DockerError>;

#[derive(Clone)]
pub struct Docker {
    http: reqwest::Client,
}

/// Unversioned paths: the daemon answers in its own API version, which is
/// what the JSON passed back to it is in.
const BASE: &str = "http://docker";

impl Docker {
    /// `DOCKER_HOST` when it's `unix://…`, else `/var/run/docker.sock`.
    pub fn from_env() -> Result<Docker> {
        let socket = match std::env::var("DOCKER_HOST") {
            Ok(host) if !host.trim().is_empty() => match host.trim().strip_prefix("unix://") {
                Some(path) => path.to_string(),
                None => {
                    return Err(DockerError(format!(
                        "DOCKER_HOST must be a unix:// socket for the updater, not {host}"
                    )));
                }
            },
            _ => "/var/run/docker.sock".to_string(),
        };
        let http = reqwest::Client::builder()
            .unix_socket(socket)
            .build()
            .map_err(|e| DockerError(e.to_string()))?;
        Ok(Docker { http })
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<(StatusCode, String)> {
        let mut request = self.http.request(method, format!("{BASE}{path}"));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .map_err(|e| DockerError(format!("Docker can't be reached: {e}")))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| DockerError(e.to_string()))?;
        Ok((status, text))
    }

    /// A call that must succeed; its body as JSON, or null when empty.
    async fn ok(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        let (status, text) = self.call(method, path, body).await?;
        if !status.is_success() && status != StatusCode::NOT_MODIFIED {
            return Err(DockerError(message(status, &text)));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| DockerError(e.to_string()))
    }

    /// Containers with a label, stopped ones too.
    pub async fn containers_labelled(&self, label: &str) -> Result<Vec<Value>> {
        let filters = json!({ "label": [label] }).to_string();
        let path = format!("/containers/json?all=true&filters={}", encode(&filters));
        let list = self.ok(Method::GET, &path, None).await?;
        Ok(list.as_array().cloned().unwrap_or_default())
    }

    /// A container by id or name; `None` when there's none.
    pub async fn container(&self, id: &str) -> Result<Option<Value>> {
        let (status, text) = self
            .call(
                Method::GET,
                &format!("/containers/{}/json", encode(id)),
                None,
            )
            .await?;
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(DockerError(message(status, &text)));
        }
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| DockerError(e.to_string()))
    }

    /// An image by id or reference; `None` when it isn't here.
    pub async fn image(&self, reference: &str) -> Result<Option<Value>> {
        let (status, text) = self
            .call(
                Method::GET,
                &format!("/images/{}/json", encode(reference)),
                None,
            )
            .await?;
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(DockerError(message(status, &text)));
        }
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| DockerError(e.to_string()))
    }

    /// Pulls `image:tag`. Docker reports a failed pull inside a successful
    /// response, as a line with `error`.
    pub async fn pull(&self, image: &str, tag: &str) -> Result<()> {
        let path = format!(
            "/images/create?fromImage={}&tag={}",
            encode(image),
            encode(tag)
        );
        let (status, text) = self.call(Method::POST, &path, None).await?;
        if !status.is_success() {
            return Err(DockerError(message(status, &text)));
        }
        for line in text.lines() {
            if let Ok(progress) = serde_json::from_str::<Value>(line)
                && let Some(error) = progress.get("error").and_then(Value::as_str)
            {
                return Err(DockerError(format!(
                    "Pulling {image}:{tag} failed: {error}"
                )));
            }
        }
        Ok(())
    }

    /// Creates a container; its id.
    pub async fn create(&self, name: &str, body: Value) -> Result<String> {
        let created = self
            .ok(
                Method::POST,
                &format!("/containers/create?name={}", encode(name)),
                Some(body),
            )
            .await?;
        created["Id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| DockerError("Docker didn't say which container it made".into()))
    }

    pub async fn connect(&self, network: &str, container: &str, endpoint: Value) -> Result<()> {
        let body = json!({ "Container": container, "EndpointConfig": endpoint });
        self.ok(
            Method::POST,
            &format!("/networks/{}/connect", encode(network)),
            Some(body),
        )
        .await?;
        Ok(())
    }

    pub async fn start(&self, id: &str) -> Result<()> {
        self.ok(
            Method::POST,
            &format!("/containers/{}/start", encode(id)),
            None,
        )
        .await?;
        Ok(())
    }

    /// Stops a container, killing it after `grace`.
    pub async fn stop(&self, id: &str, grace: Duration) -> Result<()> {
        let path = format!("/containers/{}/stop?t={}", encode(id), grace.as_secs());
        self.ok(Method::POST, &path, None).await?;
        Ok(())
    }

    pub async fn rename(&self, id: &str, name: &str) -> Result<()> {
        let path = format!("/containers/{}/rename?name={}", encode(id), encode(name));
        self.ok(Method::POST, &path, None).await?;
        Ok(())
    }

    /// Removes a container, running or not.
    pub async fn remove(&self, id: &str) -> Result<()> {
        let path = format!("/containers/{}?force=true", encode(id));
        self.ok(Method::DELETE, &path, None).await?;
        Ok(())
    }

    /// Removes an image if nothing uses it; it's fine when something does.
    pub async fn remove_image_if_unused(&self, id: &str) {
        match self
            .call(Method::DELETE, &format!("/images/{}", encode(id)), None)
            .await
        {
            Ok((status, _)) if status.is_success() => {
                tracing::info!(image = id, "removed the previous image");
            }
            Ok(_) | Err(_) => {}
        }
    }

    /// A container's last `lines` lines of output.
    pub async fn logs(&self, id: &str, lines: usize) -> Result<Vec<String>> {
        let path = format!(
            "/containers/{}/logs?stdout=true&stderr=true&tail={lines}",
            encode(id)
        );
        let response = self
            .http
            .get(format!("{BASE}{path}"))
            .send()
            .await
            .map_err(|e| DockerError(e.to_string()))?;
        let bytes = response
            .bytes()
            .await
            .map_err(|e| DockerError(e.to_string()))?;
        let text = demux(&bytes);
        Ok(text.lines().map(str::to_string).collect())
    }
}

/// Docker's error message from a response, or the status.
fn message(status: StatusCode, text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("Docker answered {status}"))
}

/// A container's output without the 8-byte frame headers Docker puts on each
/// chunk when the container has no TTY. Output from a TTY has none.
fn demux(bytes: &[u8]) -> String {
    let framed = bytes.len() >= 8 && matches!(bytes[0], 0..=2) && bytes[1..4] == [0, 0, 0];
    if !framed {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while rest.len() >= 8 {
        let size = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let end = (8 + size).min(rest.len());
        out.extend_from_slice(&rest[8..end]);
        rest = &rest[end..];
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encodes a path segment or query value.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_loses_its_frame_headers() {
        let mut framed = vec![1, 0, 0, 0, 0, 0, 0, 6];
        framed.extend_from_slice(b"hello\n");
        framed.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 4]);
        framed.extend_from_slice(b"bad\n");
        assert_eq!(demux(&framed), "hello\nbad\n");
        assert_eq!(demux(b"plain tty output\n"), "plain tty output\n");
    }

    #[test]
    fn encodes_names_and_filters() {
        assert_eq!(
            encode("ghcr.io/jonastar/mediacabinet"),
            "ghcr.io%2Fjonastar%2Fmediacabinet"
        );
        assert_eq!(encode("sha256:ab"), "sha256%3Aab");
    }
}
