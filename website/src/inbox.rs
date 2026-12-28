//! The inbox, where developers read feedback, answer it and set its status.
//! Its page is `public/inbox.html`.

use std::sync::Arc;
use std::time::Instant;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, Json, Path, Request, State};
use axum::http::StatusCode;
use axum::http::header::{COOKIE, HeaderMap, HeaderValue, SET_COOKIE};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};

use crate::feedback::{Refused, message};
use crate::store::{self, Summary, Update, Updated};
use crate::{App, ClientIp, text};

/// The prefix has browsers refuse it from another subdomain, or without HTTPS
/// (except on localhost).
const COOKIE_NAME: &str = "__Host-inbox";
const STAY_SIGNED_IN: i64 = 30 * 24 * 60 * 60;
/// It's on the internet, and one password opens everything.
const MIN_PASSWORD: usize = 16;
const MAX_VERSION: usize = 40;

/// The one username and password, as a hash.
pub struct Login([u8; 32]);

impl Login {
    pub fn new(user: &str, password: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(
            password.chars().count() >= MIN_PASSWORD,
            "FEEDBACK_PASSWORD has to be at least {MIN_PASSWORD} characters"
        );
        Ok(Self(Self::hash(user, password)))
    }

    fn hash(user: &str, password: &str) -> [u8; 32] {
        // Hashed first, so what's compared has the same length and says
        // nothing about how much of a guess was right.
        let mut both = Sha256::new();
        both.update(Sha256::digest(user));
        both.update(Sha256::digest(password));
        both.finalize().into()
    }

    /// What's kept of a session's cookie.
    fn session(&self, cookie: &str) -> Vec<u8> {
        let mut hash = Sha256::new();
        hash.update(self.0);
        hash.update(cookie);
        hash.finalize().to_vec()
    }
}

fn login(app: &App) -> Result<&Login, Refused> {
    app.login.as_ref().ok_or_else(|| {
        Refused(
            StatusCode::SERVICE_UNAVAILABLE,
            "The inbox isn't set up: FEEDBACK_USER and FEEDBACK_PASSWORD aren't set.".into(),
        )
    })
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE_NAME)
        .map(|(_, value)| value)
}

fn set_cookie(value: &str, seconds: i64) -> Response {
    let cookie = format!(
        "{COOKIE_NAME}={value}; Path=/; Max-Age={seconds}; Secure; HttpOnly; SameSite=Strict"
    );
    let mut response = StatusCode::NO_CONTENT.into_response();
    if let Ok(cookie) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(SET_COOKIE, cookie);
    }
    response
}

/// Lets a request through when it has a session.
pub async fn only_developers(
    State(app): State<Arc<App>>,
    request: Request,
    next: Next,
) -> Result<Response, Refused> {
    let login = login(&app)?;
    let session = cookie(request.headers()).map(|cookie| login.session(cookie));
    let signed_in = match session {
        Some(session) => store::signed_in(&app.db, &session).await?,
        None => false,
    };
    if !signed_in {
        return Err(Refused(StatusCode::UNAUTHORIZED, "Sign in first.".into()));
    }
    Ok(next.run(request).await)
}

#[derive(Deserialize)]
pub struct Credentials {
    user: String,
    password: String,
}

/// `POST /api/inbox/session`
pub async fn sign_in(
    State(app): State<Arc<App>>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> Result<Response, Refused> {
    let Json(given) = body?;
    let login = login(&app)?;
    if !app.limits.sign_ins.take(ip, Instant::now()) {
        return Err(Refused(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many tries. Wait an hour.".into(),
        ));
    }
    if Login::hash(&given.user, &given.password) != login.0 {
        tracing::warn!(%ip, "wrong username or password for the inbox");
        return Err(Refused(
            StatusCode::UNAUTHORIZED,
            "Wrong username or password.".into(),
        ));
    }
    let mut random = [0; 32];
    getrandom::fill(&mut random).map_err(|error| {
        tracing::error!("no random numbers: {error}");
        Refused(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong. Try again later.".into(),
        )
    })?;
    let cookie: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let expires_at = store::now() + STAY_SIGNED_IN;
    store::sign_in(&app.db, &login.session(&cookie), expires_at).await?;
    Ok(set_cookie(&cookie, STAY_SIGNED_IN))
}

/// `DELETE /api/inbox/session`
pub async fn sign_out(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> Result<Response, Refused> {
    if let Some(cookie) = cookie(&headers) {
        store::sign_out(&app.db, &login(&app)?.session(cookie)).await?;
    }
    Ok(set_cookie("", 0))
}

/// `GET /api/inbox`
pub async fn list(State(app): State<Arc<App>>) -> Result<Json<Vec<Summary>>, Refused> {
    Ok(Json(store::list(&app.db).await?))
}

#[derive(Serialize)]
pub struct Conversation {
    id: i64,
    kind: String,
    title: String,
    state: String,
    version: Option<String>,
    email: Option<String>,
    details: Box<RawValue>,
    created_at: i64,
    can_reply: bool,
    messages: Vec<store::Message>,
}

fn deleted() -> Refused {
    Refused(
        StatusCode::NOT_FOUND,
        "This feedback has been deleted.".into(),
    )
}

/// `GET /api/inbox/{id}`
pub async fn read(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<Json<Conversation>, Refused> {
    let thread = store::by_id(&app.db, id).await?.ok_or_else(deleted)?;
    Ok(Json(Conversation {
        id: thread.id,
        kind: thread.kind,
        title: thread.title,
        state: thread.state,
        version: thread.version,
        email: thread.email,
        details: RawValue::from_string(thread.details).unwrap_or_default(),
        created_at: thread.created_at,
        can_reply: thread.can_reply,
        messages: store::messages(&app.db, id).await?,
    }))
}

#[derive(Deserialize)]
pub struct Change {
    #[serde(default)]
    reply: String,
    state: NewState,
    /// Where it's done, for "Fixed in 2026.4.0".
    #[serde(default)]
    version: String,
    /// The highest `revision` in the thread as it was read.
    seen: i64,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum NewState {
    Open,
    Planned,
    InProgress,
    Done,
    Closed,
}

impl NewState {
    fn name(self) -> &'static str {
        match self {
            NewState::Open => "open",
            NewState::Planned => "planned",
            NewState::InProgress => "in_progress",
            NewState::Done => "done",
            NewState::Closed => "closed",
        }
    }
}

/// `POST /api/inbox/{id}`: a reply, a new status, or both.
pub async fn update(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
    body: Result<Json<Change>, JsonRejection>,
) -> Result<StatusCode, Refused> {
    let Json(change) = body?;
    let reply = if change.reply.trim().is_empty() {
        None
    } else {
        Some(message(&change.reply)?)
    };
    let version = text::one_line(&change.version);
    if version.chars().count() > MAX_VERSION {
        return Err(Refused::invalid("The version is too long."));
    }
    let update = Update {
        reply,
        state: change.state.name(),
        version: (change.state == NewState::Done && !version.is_empty()).then_some(version),
        seen: change.seen,
    };
    match store::update(&app.db, id, &update).await? {
        Updated::Done => Ok(StatusCode::NO_CONTENT),
        Updated::NoThread => Err(deleted()),
        Updated::Behind => Err(Refused(
            StatusCode::CONFLICT,
            "Something new was written here, so nothing was saved. Read it, then save again."
                .into(),
        )),
        Updated::CannotReply => Err(Refused::invalid(
            "This came from the website's form, so a reply can't reach them here.",
        )),
    }
}

/// `DELETE /api/inbox/{id}`
pub async fn delete(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<StatusCode, Refused> {
    if store::delete(&app.db, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(deleted())
    }
}
