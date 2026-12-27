//! Creates the issues.

use std::time::Duration;

use anyhow::Context;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};
use serde::Serialize;

pub const API: &str = "https://api.github.com";

pub struct GitHub {
    client: reqwest::Client,
    url: String,
}

#[derive(Serialize)]
pub struct Issue {
    pub title: String,
    pub body: String,
    pub labels: Vec<&'static str>,
}

impl GitHub {
    /// `repo` is `owner/name`. The token needs to write issues in it, and
    /// nothing else.
    pub fn new(api: &str, repo: &str, token: String) -> anyhow::Result<Self> {
        let valid = repo
            .split_once('/')
            .is_some_and(|(owner, name)| !owner.is_empty() && !name.is_empty())
            && repo
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c))
            && repo.matches('/').count() == 1;
        anyhow::ensure!(valid, "FEEDBACK_REPO has to be owner/name");
        let mut token = HeaderValue::try_from(format!("Bearer {token}"))
            .context("FEEDBACK_GITHUB_TOKEN has characters a token can't have")?;
        token.set_sensitive(true);
        let headers = HeaderMap::from_iter([
            (AUTHORIZATION, token),
            (
                ACCEPT,
                HeaderValue::from_static("application/vnd.github+json"),
            ),
        ]);
        Ok(Self {
            client: reqwest::Client::builder()
                .user_agent("media-cabinet-website")
                .default_headers(headers)
                .timeout(Duration::from_secs(15))
                .build()?,
            url: format!("{api}/repos/{repo}/issues"),
        })
    }

    pub async fn create(&self, issue: &Issue) -> anyhow::Result<()> {
        let response = self.client.post(&self.url).json(issue).send().await?;
        let status = response.status();
        if !status.is_success() {
            let answer = response.text().await.unwrap_or_default();
            let answer: String = answer.chars().take(300).collect();
            anyhow::bail!("GitHub answered {status}: {answer}");
        }
        Ok(())
    }
}
