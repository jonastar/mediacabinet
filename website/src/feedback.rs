//! `POST /api/feedback`: checks a message and files it as an issue. The format
//! is described in `docs/feedback.md`; servers of any version send it, so
//! fields are only ever added.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Json, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use crate::github::Issue;
use crate::{App, ClientIp};

pub const MAX_BODY: usize = 64 * 1024;
const MAX_MESSAGE: usize = 5000;
const MAX_EMAIL: usize = 254;
const MAX_DETAILS: usize = 30;
const MAX_DETAIL_NAME: usize = 40;
const MAX_DETAIL: usize = 500;
const TITLE: usize = 80;
/// Code blocks don't wrap on GitHub, so long lines are wrapped here.
const WRAP: usize = 100;

#[derive(Deserialize)]
pub struct Feedback {
    #[serde(default)]
    kind: Kind,
    message: String,
    /// Only for a reply.
    #[serde(default)]
    email: Option<String>,
    /// Versions, platform and so on, by name.
    #[serde(default)]
    details: BTreeMap<String, String>,
    /// Hidden on the page, so only a bot fills it in.
    #[serde(default)]
    leave_empty: String,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Bug,
    Idea,
    /// Also any kind from a newer app that this doesn't know.
    #[default]
    #[serde(other)]
    Other,
}

pub async fn send(
    State(app): State<Arc<App>>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    body: Result<Json<Feedback>, JsonRejection>,
) -> Response {
    let feedback = match body {
        Ok(Json(feedback)) => feedback,
        Err(rejection) => return refuse(rejection.status(), &rejection.body_text()),
    };
    if !feedback.leave_empty.is_empty() {
        // Looks like it worked, so the bot doesn't try something else.
        return StatusCode::NO_CONTENT.into_response();
    }
    let issue = match feedback.into_issue() {
        Ok(issue) => issue,
        Err(problem) => return refuse(StatusCode::BAD_REQUEST, problem),
    };
    let Some(github) = &app.github else {
        return refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "Feedback can't be sent right now.",
        );
    };
    if !app.limits.take(ip, Instant::now()) {
        return refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "Too much feedback was sent recently. Try again later.",
        );
    }
    match github.create(&issue).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => {
            tracing::error!("feedback wasn't filed: {error:#}");
            refuse(
                StatusCode::BAD_GATEWAY,
                "Your feedback couldn't be sent. Try again later.",
            )
        }
    }
}

fn refuse(status: StatusCode, error: &str) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

impl Feedback {
    fn into_issue(self) -> Result<Issue, &'static str> {
        let message = clean(&self.message);
        let message = message.trim();
        if message.is_empty() {
            return Err("Write a message first.");
        }
        if message.chars().count() > MAX_MESSAGE {
            return Err("The message is too long: 5,000 characters at most.");
        }
        let email = self.email.as_deref().unwrap_or_default().trim();
        if !email.is_empty() && !looks_like_email(email) {
            return Err("That doesn't look like an email address.");
        }
        if self.details.len() > MAX_DETAILS
            || self.details.iter().any(|(name, value)| {
                name.chars().count() > MAX_DETAIL_NAME || value.chars().count() > MAX_DETAIL
            })
        {
            return Err("Too many details.");
        }

        let mut body = fenced(&wrap(message));
        if !email.is_empty() {
            body += &format!("\n\nReply to:\n\n{}", fenced(email));
        }
        if !self.details.is_empty() {
            let lines: Vec<String> = self
                .details
                .iter()
                .map(|(name, value)| format!("{}: {}", one_line(name), one_line(value)))
                .collect();
            body += &format!("\n\nDetails:\n\n{}", fenced(&lines.join("\n")));
        }
        Ok(Issue {
            title: title(message),
            body,
            labels: match self.kind {
                Kind::Bug => vec!["feedback", "bug"],
                Kind::Idea => vec!["feedback", "idea"],
                Kind::Other => vec!["feedback"],
            },
        })
    }
}

fn looks_like_email(email: &str) -> bool {
    email.len() <= MAX_EMAIL
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'))
}

/// Without control characters, and with plain line breaks.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first line, shortened.
fn title(message: &str) -> String {
    // A space that takes no room keeps `@name` from being a mention.
    let line = one_line(message.lines().next().unwrap_or_default());
    let short = if line.chars().count() > TITLE {
        let start: String = line.chars().take(TITLE).collect();
        format!("{}…", start.trim_end())
    } else {
        line
    };
    short.replace('@', "@\u{200b}")
}

/// In a code block, so nothing people write becomes a mention, a link to
/// another issue, an image or HTML.
fn fenced(text: &str) -> String {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}text\n{text}\n{fence}")
}

/// Breaks long lines between words. Lines that fit are left alone.
fn wrap(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.chars().count() <= WRAP {
            lines.push(line.to_string());
            continue;
        }
        let mut current = String::new();
        for word in line.split(' ') {
            if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > WRAP {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current += word;
        }
        lines.push(current);
    }
    lines.join("\n")
}
