//! The feedback API: starting a thread, replying in it, and asking what's new.
//! The format is in `docs/feedback.md`; servers of any version use it, so
//! fields are only ever added.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Json, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::limits::Limit;
use crate::store::{self, NewThread, Replied, Thread};
use crate::{App, ClientIp, text};

pub const MAX_BODY: usize = 64 * 1024;
const MAX_MESSAGE: usize = 5000;
const MAX_EMAIL: usize = 254;
const MAX_DETAILS: usize = 30;
const MAX_DETAIL_NAME: usize = 40;
const MAX_DETAIL: usize = 500;
/// Threads one request may ask about.
const MAX_THREADS: usize = 100;

/// Refused, with what to tell the person.
pub struct Refused(StatusCode, String);

impl Refused {
    fn invalid(why: &str) -> Self {
        Self(StatusCode::BAD_REQUEST, why.into())
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<JsonRejection> for Refused {
    fn from(rejection: JsonRejection) -> Self {
        Self(rejection.status(), rejection.body_text())
    }
}

impl From<sqlx::Error> for Refused {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!("feedback database: {error}");
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong. Try again later.".into(),
        )
    }
}

fn limited(limit: &Limit, ip: IpAddr) -> Result<(), Refused> {
    if limit.take(ip, Instant::now()) {
        return Ok(());
    }
    Err(Refused(
        StatusCode::TOO_MANY_REQUESTS,
        "Too much feedback was sent recently. Try again later.".into(),
    ))
}

#[derive(Deserialize)]
pub struct NewFeedback {
    /// Made by the server that sends it, to come back to the thread with.
    /// Sending the same one again changes nothing.
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    kind: Kind,
    message: String,
    /// For a reply, when there's no key.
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

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Bug => "bug",
            Kind::Idea => "idea",
            Kind::Other => "other",
        }
    }
}

/// `POST /api/feedback`
pub async fn start(
    State(app): State<Arc<App>>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    body: Result<Json<NewFeedback>, JsonRejection>,
) -> Result<StatusCode, Refused> {
    let Json(new) = body?;
    if !new.leave_empty.is_empty() {
        // Looks like it worked, so the bot doesn't try something else.
        return Ok(StatusCode::NO_CONTENT);
    }
    let thread = new.check()?;
    if let Some(key) = &thread.key_hash
        && store::by_key(&app.db, key).await?.is_some()
    {
        return Ok(StatusCode::NO_CONTENT);
    }
    limited(&app.limits.threads, ip)?;
    store::start(&app.db, &thread).await?;
    app.news.notify_one();
    Ok(StatusCode::NO_CONTENT)
}

impl NewFeedback {
    fn check(self) -> Result<NewThread, Refused> {
        let message = message(&self.message)?;
        let email = self.email.as_deref().unwrap_or_default().trim();
        if !email.is_empty() && !looks_like_email(email) {
            return Err(Refused::invalid("That doesn't look like an email address."));
        }
        if self.details.len() > MAX_DETAILS
            || self.details.iter().any(|(name, value)| {
                name.chars().count() > MAX_DETAIL_NAME || value.chars().count() > MAX_DETAIL
            })
        {
            return Err(Refused::invalid("Too many details."));
        }
        Ok(NewThread {
            key_hash: self.key.as_deref().map(key_hash).transpose()?,
            kind: self.kind.name(),
            title: text::title(&message),
            message,
            email: (!email.is_empty()).then(|| email.to_string()),
            details: self
                .details
                .iter()
                .map(|(name, value)| (text::one_line(name), text::one_line(value)))
                .collect(),
        })
    }
}

fn message(written: &str) -> Result<String, Refused> {
    let message = text::clean(written);
    if message.is_empty() {
        return Err(Refused::invalid("Write a message first."));
    }
    if message.chars().count() > MAX_MESSAGE {
        return Err(Refused::invalid(
            "The message is too long: 5,000 characters at most.",
        ));
    }
    Ok(message)
}

fn looks_like_email(email: &str) -> bool {
    email.len() <= MAX_EMAIL
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'))
}

/// What's kept of a key: 32 random bytes as hex.
fn key_hash(key: &str) -> Result<Vec<u8>, Refused> {
    if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Refused::invalid("That isn't a thread's key."));
    }
    use sha2::{Digest, Sha256};
    Ok(Sha256::digest(key.to_ascii_lowercase()).to_vec())
}

#[derive(Deserialize)]
pub struct NewReply {
    key: String,
    /// The sender's own id for it. Sending the same one again changes nothing.
    id: String,
    message: String,
}

/// `POST /api/feedback/replies`
pub async fn reply(
    State(app): State<Arc<App>>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    body: Result<Json<NewReply>, JsonRejection>,
) -> Result<StatusCode, Refused> {
    let Json(new) = body?;
    let key = key_hash(&new.key)?;
    let message = message(&new.message)?;
    if new.id.is_empty() || new.id.len() > 64 {
        return Err(Refused::invalid("A reply needs an id."));
    }
    limited(&app.limits.replies, ip)?;
    match store::reply(&app.db, &key, &new.id, &message).await? {
        Replied::Added => {
            app.news.notify_one();
            Ok(StatusCode::NO_CONTENT)
        }
        Replied::Already => Ok(StatusCode::NO_CONTENT),
        Replied::NoThread => Err(Refused(
            StatusCode::GONE,
            "This thread has been deleted.".into(),
        )),
    }
}

#[derive(Deserialize)]
pub struct Ask {
    threads: Vec<AskThread>,
}

#[derive(Deserialize)]
struct AskThread {
    key: String,
    /// The highest `revision` seen in it.
    #[serde(default)]
    after: i64,
}

#[derive(Serialize)]
pub struct News {
    threads: Vec<ThreadNews>,
    /// Keys of threads that have been deleted.
    gone: Vec<String>,
}

#[derive(Serialize)]
struct ThreadNews {
    key: String,
    state: String,
    version: Option<String>,
    /// From developers, and changes of status. One seen before was edited.
    messages: Vec<store::Message>,
}

/// `POST /api/feedback/updates`: a POST so that keys stay out of logs.
pub async fn updates(
    State(app): State<Arc<App>>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    body: Result<Json<Ask>, JsonRejection>,
) -> Result<Json<News>, Refused> {
    let Json(ask) = body?;
    if ask.threads.len() > MAX_THREADS {
        return Err(Refused::invalid("Ask about 100 threads at most."));
    }
    limited(&app.limits.updates, ip)?;
    let mut news = News {
        threads: Vec::new(),
        gone: Vec::new(),
    };
    for AskThread { key, after } in ask.threads {
        let Some(Thread {
            id, state, version, ..
        }) = store::by_key(&app.db, &key_hash(&key)?).await?
        else {
            news.gone.push(key);
            continue;
        };
        news.threads.push(ThreadNews {
            key,
            state,
            version,
            messages: store::news(&app.db, id, after).await?,
        });
    }
    Ok(Json(news))
}
