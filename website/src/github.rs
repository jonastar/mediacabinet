//! GitHub's API, as far as feedback needs it.

use std::time::Duration;

use anyhow::Context;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const API: &str = "https://api.github.com";
/// Things on one page of a list, the most GitHub gives.
pub const PAGE: usize = 100;

pub struct GitHub {
    client: reqwest::Client,
    api: String,
    repo: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("GitHub answered {0}: {1}")]
    Refused(StatusCode, String),
    #[error(transparent)]
    Unreachable(#[from] reqwest::Error),
}

impl Error {
    /// The issue was deleted. Not said for 404, which is also the answer when
    /// the token may no longer see the repository.
    pub fn is_deleted(&self) -> bool {
        matches!(self, Error::Refused(StatusCode::GONE, _))
    }

    /// Wrong for this one thing, so others may still work.
    pub fn is_about_one(&self) -> bool {
        matches!(
            self,
            Error::Refused(StatusCode::GONE | StatusCode::UNPROCESSABLE_ENTITY, _)
        )
    }
}

#[derive(Serialize)]
pub struct NewIssue {
    pub title: String,
    pub body: String,
    pub labels: Vec<&'static str>,
}

#[derive(Deserialize)]
pub struct Issue {
    pub number: i64,
    pub node_id: String,
    pub state: String,
    pub state_reason: Option<String>,
    #[serde(default)]
    pub labels: Vec<Named>,
    pub milestone: Option<Milestone>,
    pub updated_at: String,
}

#[derive(Deserialize)]
pub struct Named {
    pub name: String,
}

#[derive(Deserialize)]
pub struct Milestone {
    pub title: String,
}

#[derive(Deserialize)]
pub struct Comment {
    pub id: i64,
    pub issue_url: String,
    #[serde(default)]
    pub body: Option<String>,
    pub author_association: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Deserialize)]
struct Repository {
    private: bool,
}

impl GitHub {
    /// `repo` is `owner/name`. The token needs to write issues in it, and
    /// nothing else.
    pub fn new(api: &str, repo: &str, token: &str) -> anyhow::Result<Self> {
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
            api: api.to_string(),
            repo: repo.to_string(),
        })
    }

    async fn send(
        &self,
        method: Method,
        url: String,
        body: Option<Value>,
    ) -> Result<reqwest::Response, Error> {
        let mut request = self.client.request(method, url);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let answer = response.text().await.unwrap_or_default();
        Err(Error::Refused(status, answer.chars().take(300).collect()))
    }

    /// For a path in the repository.
    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T, Error> {
        let url = format!("{}/repos/{}{path}", self.api, self.repo);
        Ok(self.send(method, url, body).await?.json().await?)
    }

    pub async fn is_private(&self) -> Result<bool, Error> {
        let repository: Repository = self.call(Method::GET, "", None).await?;
        Ok(repository.private)
    }

    pub async fn create(&self, issue: &NewIssue) -> Result<Issue, Error> {
        self.call(Method::POST, "/issues", Some(json!(issue))).await
    }

    pub async fn issue(&self, number: i64) -> Result<Issue, Error> {
        self.call(Method::GET, &format!("/issues/{number}"), None)
            .await
    }

    pub async fn comment(&self, issue: i64, body: &str) -> Result<Comment, Error> {
        let path = format!("/issues/{issue}/comments");
        self.call(Method::POST, &path, Some(json!({ "body": body })))
            .await
    }

    /// Opens an issue, with these labels and no others.
    pub async fn reopen(&self, issue: i64, labels: &[&str]) -> Result<Issue, Error> {
        let body = json!({ "state": "open", "labels": labels });
        self.call(Method::PATCH, &format!("/issues/{issue}"), Some(body))
            .await
    }

    /// Changed at `since` or later, oldest change first.
    pub async fn issues(&self, since: &str, page: usize) -> Result<Vec<Issue>, Error> {
        let path = format!(
            "/issues?state=all&since={since}&sort=updated&direction=asc&per_page={PAGE}&page={page}"
        );
        self.call(Method::GET, &path, None).await
    }

    /// Changed at `since` or later, oldest change first.
    pub async fn comments(&self, since: &str, page: usize) -> Result<Vec<Comment>, Error> {
        let path = format!(
            "/issues/comments?since={since}&sort=updated&direction=asc&per_page={PAGE}&page={page}"
        );
        self.call(Method::GET, &path, None).await
    }

    /// Deletes an issue and its comments for good. Only GraphQL can, and only
    /// for the repository's owner or an admin.
    pub async fn delete(&self, number: i64) -> anyhow::Result<()> {
        let id = match self.issue(number).await {
            Ok(issue) => issue.node_id,
            Err(error) if error.is_deleted() => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let query =
            "mutation($id: ID!) { deleteIssue(input: { issueId: $id }) { clientMutationId } }";
        let body = json!({ "query": query, "variables": { "id": id } });
        let answer: Value = self
            .send(Method::POST, format!("{}/graphql", self.api), Some(body))
            .await?
            .json()
            .await?;
        // GraphQL's failures come with a 200.
        if let Some(errors) = answer.get("errors") {
            anyhow::bail!("GitHub wouldn't delete issue {number}: {errors}");
        }
        Ok(())
    }
}
