//! Feedback to the developers of Media Cabinet, from the server's users
//! (`docs/feedback.md`). Each thread is kept here and sent to the feedback API
//! on mediacabinet.tv, which is asked for replies and changes of status; it
//! never calls this server. Not to be confused with [`crate::flags`], which
//! tell the server's admin about a movie or episode.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{SqliteConnection, SqlitePool};
use tokio::sync::Notify;
use utoipa::ToSchema;

use crate::catalog::now;
use crate::{db, events, server_settings};

/// Where the feedback API is, unless `CABINET_FEEDBACK_URL` says otherwise.
pub const URL: &str = "https://mediacabinet.tv";

/// The feedback API's own limits.
const MESSAGE_MAX: usize = 5000;
const DETAILS_MAX: usize = 20;
const DETAIL_NAME_MAX: usize = 40;
const DETAIL_MAX: usize = 500;
const ASK_AT_ONCE: usize = 100;

const TITLE_MAX: usize = 80;
/// The API limits each address, which everyone on this server shares, so no
/// one user may use it all up.
const THREADS_AN_HOUR: i64 = 5;
const REPLIES_AN_HOUR: i64 = 15;
/// From all guests together, threads and replies: a new guest is one click
/// away. Leaves room for the server's users.
const FROM_GUESTS_AN_HOUR: usize = 5;

const EVERY: Duration = Duration::from_secs(15 * 60);
/// Sooner when something couldn't be sent.
const RETRY: Duration = Duration::from_secs(5 * 60);
/// How often opening My feedback asks for news, at most.
const REFRESH_AFTER: i64 = 30;
/// Finished threads are asked about this long after anything happened in
/// them, and after that only when someone opens My feedback.
const ASK_FINISHED: i64 = 30 * 24 * 60 * 60;

#[derive(Debug, thiserror::Error)]
pub enum FeedbackError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error("You've sent a lot recently. Try again in an hour.")]
    TooMany,
    #[error("Guests have sent a lot of feedback recently. Try again in an hour.")]
    TooManyFromGuests,
    #[error("An admin has turned feedback off on this server.")]
    Off,
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum FeedbackKind {
    Bug,
    Idea,
    Other,
}

/// Where the developers are with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum FeedbackState {
    Open,
    Planned,
    InProgress,
    /// Fixed, or made.
    Done,
    /// Nothing will be done.
    Closed,
}

impl FeedbackState {
    /// What the API says. One this version doesn't know is shown as open.
    fn read(name: &str) -> FeedbackState {
        match name {
            "planned" => FeedbackState::Planned,
            "in_progress" => FeedbackState::InProgress,
            "done" => FeedbackState::Done,
            "closed" => FeedbackState::Closed,
            _ => FeedbackState::Open,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum FeedbackAuthor {
    User,
    Developer,
    /// A change of status, with no text.
    Status,
}

#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct FeedbackThread {
    pub id: i64,
    pub kind: FeedbackKind,
    /// The first line of the message, shortened.
    pub title: String,
    pub state: FeedbackState,
    /// The release it's in, when it's done and that's known.
    pub version: Option<String>,
    /// Everything in it has reached the developers. Until then the server
    /// keeps trying.
    pub sent: bool,
    /// There's a reply or a change of status the user hasn't seen.
    pub unread: bool,
    /// The developers have deleted it, so it takes no more replies.
    pub gone: bool,
    pub created_at: i64,
    /// When something was last said or changed.
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct FeedbackMessage {
    pub id: i64,
    pub author: FeedbackAuthor,
    /// Plain text; empty for a change of status.
    pub text: String,
    /// For a change of status: what it became.
    pub state: Option<FeedbackState>,
    pub version: Option<String>,
    /// It has reached the developers.
    pub sent: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FeedbackConversation {
    pub thread: FeedbackThread,
    /// Oldest first.
    pub messages: Vec<FeedbackMessage>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct NewFeedback {
    pub kind: FeedbackKind,
    /// Up to 5,000 characters.
    pub message: String,
    /// Technical details, by name, such as `app`, `app_version`, `platform`,
    /// `browser` and `screen`. Show them to the user before sending. The
    /// server adds `server_version` to any that are sent.
    #[serde(default)]
    pub details: BTreeMap<String, String>,
}

const THREAD: &str = "SELECT f.id, f.kind, f.title, f.state, f.version, f.unread, f.gone, f.created_at, f.updated_at,
            NOT EXISTS (SELECT 1 FROM feedback_message m WHERE m.feedback_id = f.id AND NOT m.sent) AS sent
     FROM feedback f";

/// A user's feedback, the latest activity first.
pub async fn list(pool: &SqlitePool, user: i64) -> Result<Vec<FeedbackThread>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{THREAD} WHERE f.user_id = ? ORDER BY f.updated_at DESC, f.id DESC"
    )))
    .bind(user)
    .fetch_all(pool)
    .await
}

/// One of the user's own threads, with everything in it.
pub async fn conversation(
    pool: &SqlitePool,
    user: i64,
    id: i64,
) -> Result<FeedbackConversation, FeedbackError> {
    let thread = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{THREAD} WHERE f.id = ? AND f.user_id = ?"
    )))
    .bind(id)
    .bind(user)
    .fetch_optional(pool)
    .await?
    .ok_or(FeedbackError::NotFound)?;
    let messages = sqlx::query_as(
        "SELECT id, author, text, state, version, sent, created_at FROM feedback_message
         WHERE feedback_id = ? ORDER BY created_at, id",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(FeedbackConversation { thread, messages })
}

/// The user has seen everything in a thread.
pub async fn seen(pool: &SqlitePool, user: i64, id: i64) -> Result<(), FeedbackError> {
    let mut tx = db::begin_write(pool).await?;
    let unread: bool =
        sqlx::query_scalar("SELECT unread FROM feedback WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(FeedbackError::NotFound)?;
    if unread {
        sqlx::query("UPDATE feedback SET unread = 0 WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        changed(&mut tx, id).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn changed(tx: &mut SqliteConnection, id: i64) -> Result<(), sqlx::Error> {
    events::emit(tx, events::FEEDBACK_CHANGED, json!({ "feedback_id": id })).await?;
    Ok(())
}

fn message(text: &str) -> Result<String, FeedbackError> {
    let text = text.replace("\r\n", "\n").trim().to_string();
    if text.is_empty() {
        return Err(FeedbackError::Invalid("Write a message first.".into()));
    }
    if text.chars().count() > MESSAGE_MAX {
        return Err(FeedbackError::Invalid(
            "The message is too long: 5,000 characters at most.".into(),
        ));
    }
    Ok(text)
}

fn title(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_MAX {
        return line.to_string();
    }
    let start: String = line.chars().take(TITLE_MAX).collect();
    format!("{}…", start.trim_end())
}

/// Refused when an admin turned feedback off, or the user sent `most` in the
/// last hour. `first` counts threads, else replies in them.
async fn allowed(
    tx: &mut SqliteConnection,
    user: i64,
    first: bool,
    most: i64,
) -> Result<(), FeedbackError> {
    let on: Option<bool> = sqlx::query_scalar("SELECT feedback FROM server_setting WHERE id = 1")
        .fetch_optional(&mut *tx)
        .await?;
    if on == Some(false) {
        return Err(FeedbackError::Off);
    }
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM feedback_message m JOIN feedback f ON f.id = m.feedback_id
         WHERE f.user_id = ?1 AND m.author = 'user' AND m.created_at > ?2
           AND ?3 = (m.id = (SELECT min(id) FROM feedback_message WHERE feedback_id = f.id))",
    )
    .bind(user)
    .bind(now() - 3600)
    .bind(first)
    .fetch_one(&mut *tx)
    .await?;
    if recent >= most {
        return Err(FeedbackError::TooMany);
    }
    Ok(())
}

async fn from_user(
    tx: &mut SqliteConnection,
    thread: i64,
    text: &str,
    at: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO feedback_message (feedback_id, author, text, created_at, sent)
         VALUES (?, 'user', ?, ?, 0)",
    )
    .bind(thread)
    .bind(text)
    .bind(at)
    .execute(tx)
    .await?;
    Ok(())
}

/// Sends feedback, and asks what became of it.
#[derive(Clone)]
pub struct Feedback {
    pool: SqlitePool,
    http: reqwest::Client,
    /// `None` when `CABINET_FEEDBACK_URL` is `off`: it's kept, and not sent.
    url: Option<String>,
    wake: Arc<Notify>,
    /// One at a time, so nothing is sent twice.
    syncing: Arc<tokio::sync::Mutex<()>>,
    refreshed: Arc<std::sync::atomic::AtomicI64>,
    /// When guests sent something in the last hour. Not in the database, where
    /// it goes along with the guest. A restart starts over.
    from_guests: Arc<std::sync::Mutex<VecDeque<i64>>>,
}

#[derive(Deserialize)]
struct News {
    #[serde(default)]
    threads: Vec<ThreadNews>,
    #[serde(default)]
    gone: Vec<String>,
}

#[derive(Deserialize)]
struct ThreadNews {
    key: String,
    state: String,
    version: Option<String>,
    #[serde(default)]
    messages: Vec<RemoteMessage>,
}

#[derive(Deserialize)]
struct RemoteMessage {
    id: i64,
    revision: i64,
    author: String,
    #[serde(default)]
    text: String,
    state: Option<String>,
    version: Option<String>,
    created_at: i64,
}

#[derive(sqlx::FromRow)]
struct Unsent {
    message_id: i64,
    feedback_id: i64,
    key: String,
    kind: FeedbackKind,
    details: String,
    text: String,
    created_at: i64,
    first: bool,
}

impl Feedback {
    /// `url` replaces the feedback API's address; `off` sends nothing.
    pub fn new(pool: SqlitePool, url: Option<String>) -> Feedback {
        let url = url.unwrap_or_else(|| URL.into());
        Feedback {
            pool,
            http: reqwest::Client::builder()
                // Without the version, which is a detail people can leave out.
                .user_agent("media-cabinet")
                .timeout(Duration::from_secs(20))
                .build()
                .expect("HTTP client builds"),
            url: (url != "off").then(|| url.trim_end_matches('/').to_string()),
            wake: Arc::default(),
            syncing: Arc::default(),
            refreshed: Arc::default(),
            from_guests: Arc::default(),
        }
    }

    /// Counts one more from `user` if they're a guest, or says it's one too many.
    async fn allow_guest(&self, tx: &mut SqliteConnection, user: i64) -> Result<(), FeedbackError> {
        let guest: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM app_user WHERE id = ? AND role = 'guest')",
        )
        .bind(user)
        .fetch_one(tx)
        .await?;
        if !guest {
            return Ok(());
        }
        let at = now();
        let mut sent = self
            .from_guests
            .lock()
            .unwrap_or_else(|broken| broken.into_inner());
        sent.retain(|time| *time > at - 3600);
        if sent.len() >= FROM_GUESTS_AN_HOUR {
            return Err(FeedbackError::TooManyFromGuests);
        }
        sent.push_back(at);
        Ok(())
    }

    /// Keeps a new thread and sends it in the background.
    pub async fn start(&self, user: i64, new: &NewFeedback) -> Result<i64, FeedbackError> {
        let text = message(&new.message)?;
        let long = |text: &str, max: usize| text.chars().count() > max;
        if new.details.len() > DETAILS_MAX
            || new
                .details
                .iter()
                .any(|(name, value)| long(name, DETAIL_NAME_MAX) || long(value, DETAIL_MAX))
        {
            return Err(FeedbackError::Invalid("Too many details.".into()));
        }
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).expect("the OS random source works");
        let at = now();
        let mut tx = db::begin_write(&self.pool).await?;
        allowed(&mut tx, user, true, THREADS_AN_HOUR).await?;
        self.allow_guest(&mut tx, user).await?;
        let id = sqlx::query_scalar(
            "INSERT INTO feedback (user_id, key, kind, title, details, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6) RETURNING id",
        )
        .bind(user)
        .bind(hex::encode(key))
        .bind(new.kind)
        .bind(title(&text))
        .bind(json!(new.details).to_string())
        .bind(at)
        .fetch_one(&mut *tx)
        .await?;
        from_user(&mut tx, id, &text, at).await?;
        changed(&mut tx, id).await?;
        tx.commit().await?;
        self.wake.notify_one();
        Ok(id)
    }

    /// Adds a reply, which opens a finished thread again.
    pub async fn reply(&self, user: i64, id: i64, text: &str) -> Result<(), FeedbackError> {
        let text = message(text)?;
        let mut tx = db::begin_write(&self.pool).await?;
        let gone: bool =
            sqlx::query_scalar("SELECT gone FROM feedback WHERE id = ? AND user_id = ?")
                .bind(id)
                .bind(user)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(FeedbackError::NotFound)?;
        if gone {
            return Err(FeedbackError::Invalid(
                "The developers have deleted this thread. Send new feedback instead.".into(),
            ));
        }
        allowed(&mut tx, user, false, REPLIES_AN_HOUR).await?;
        self.allow_guest(&mut tx, user).await?;
        let at = now();
        from_user(&mut tx, id, &text, at).await?;
        sqlx::query(
            "UPDATE feedback SET updated_at = ?,
                 version = CASE WHEN state IN ('done', 'closed') THEN NULL ELSE version END,
                 state = CASE WHEN state IN ('done', 'closed') THEN 'open' ELSE state END
             WHERE id = ?",
        )
        .bind(at)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        changed(&mut tx, id).await?;
        tx.commit().await?;
        self.wake.notify_one();
        Ok(())
    }

    /// Someone opened My feedback: asks for news in the background, about
    /// finished threads too. `feedback.changed` tells when there is some.
    pub fn refresh(&self) {
        use std::sync::atomic::Ordering;
        let at = now();
        let due = |last: i64| (at - last >= REFRESH_AFTER).then_some(at);
        let taken = self
            .refreshed
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, due);
        if taken.is_err() {
            return;
        }
        let feedback = self.clone();
        tokio::spawn(async move { feedback.sync_logged(true).await });
    }

    /// Sends and asks in the background, for as long as the server runs.
    pub fn spawn(&self) {
        let feedback = self.clone();
        tokio::spawn(async move {
            loop {
                let wait = if feedback.sync_logged(false).await {
                    EVERY
                } else {
                    RETRY
                };
                tokio::select! {
                    () = feedback.wake.notified() => {}
                    () = tokio::time::sleep(wait) => {}
                }
            }
        });
    }

    async fn sync_logged(&self, all: bool) -> bool {
        match self.sync(all).await {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!("feedback: {e:#}");
                false
            }
        }
    }

    /// Sends what hasn't been, then asks for news. `all` asks about threads
    /// finished long ago too.
    pub async fn sync(&self, all: bool) -> Result<(), SyncError> {
        let Some(url) = &self.url else {
            return Ok(());
        };
        let _one_at_a_time = self.syncing.lock().await;
        if !server_settings::saved(&self.pool).await?.feedback {
            return Ok(());
        }
        let sent = self.send(url).await;
        if !matches!(sent, Ok(()) | Err(SyncError::Refused(_))) {
            return sent;
        }
        self.receive(url, all).await?;
        // Of users who are gone, and sent by now.
        sqlx::query(
            "DELETE FROM feedback WHERE user_id IS NULL AND NOT EXISTS
                 (SELECT 1 FROM feedback_message m WHERE m.feedback_id = feedback.id AND NOT m.sent)",
        )
        .execute(&self.pool)
        .await?;
        sent
    }

    async fn send(&self, url: &str) -> Result<(), SyncError> {
        let unsent: Vec<Unsent> = sqlx::query_as(
            "SELECT m.id AS message_id, f.id AS feedback_id, f.key, f.kind, f.details, m.text, m.created_at,
                    m.id = (SELECT min(id) FROM feedback_message WHERE feedback_id = f.id) AS first
             FROM feedback_message m JOIN feedback f ON f.id = m.feedback_id
             WHERE NOT m.sent ORDER BY m.id",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut refused = None;
        let mut skip = HashSet::new();
        for m in unsent {
            if skip.contains(&m.feedback_id) {
                continue;
            }
            let request = if m.first {
                let details: serde_json::Value =
                    serde_json::from_str(&m.details).unwrap_or_else(|_| json!({}));
                self.http.post(format!("{url}/api/feedback")).json(&json!({
                    "key": m.key, "kind": m.kind, "message": m.text, "details": details,
                }))
            } else {
                self.http
                    .post(format!("{url}/api/feedback/replies"))
                    // The time too, as a database from a backup uses the same ids again.
                    .json(&json!({
                        "key": m.key,
                        "id": format!("{}-{}", m.message_id, m.created_at),
                        "message": m.text,
                    }))
            };
            let response = request.send().await?;
            let gone = response.status() == reqwest::StatusCode::GONE;
            if matches!(response.status().as_u16(), 400 | 413 | 422) {
                // Something about this one; the others may still be fine.
                refused = Some(SyncError::Refused(response.status()));
                skip.insert(m.feedback_id);
                continue;
            }
            if !gone && !response.status().is_success() {
                return Err(SyncError::Refused(response.status()));
            }
            let mut tx = db::begin_write(&self.pool).await?;
            sqlx::query("UPDATE feedback_message SET sent = 1 WHERE id = ?")
                .bind(m.message_id)
                .execute(&mut *tx)
                .await?;
            if gone {
                mark_gone(&mut tx, &m.key).await?;
            }
            changed(&mut tx, m.feedback_id).await?;
            tx.commit().await?;
        }
        refused.map_or(Ok(()), Err)
    }

    async fn receive(&self, url: &str, all: bool) -> Result<(), SyncError> {
        let asked: Vec<(String, i64)> = sqlx::query_as(
            "SELECT key, revision FROM feedback
             WHERE NOT gone AND user_id IS NOT NULL
               AND (?1 OR state NOT IN ('done', 'closed') OR updated_at > ?2)
             ORDER BY id",
        )
        .bind(all)
        .bind(now() - ASK_FINISHED)
        .fetch_all(&self.pool)
        .await?;
        for some in asked.chunks(ASK_AT_ONCE) {
            let threads: Vec<_> = some
                .iter()
                .map(|(key, after)| json!({ "key": key, "after": after }))
                .collect();
            let response = self
                .http
                .post(format!("{url}/api/feedback/updates"))
                .json(&json!({ "threads": threads }))
                .send()
                .await?;
            if !response.status().is_success() {
                return Err(SyncError::Refused(response.status()));
            }
            let news: News = response.json().await?;
            let mut tx = db::begin_write(&self.pool).await?;
            for thread in &news.threads {
                keep(&mut tx, thread).await?;
            }
            for key in &news.gone {
                if let Some(id) = mark_gone(&mut tx, key).await? {
                    changed(&mut tx, id).await?;
                }
            }
            tx.commit().await?;
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("the feedback API answered {0}")]
    Refused(reqwest::StatusCode),
    #[error("couldn't reach the feedback API: {0}")]
    Unreachable(#[from] reqwest::Error),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

async fn mark_gone(tx: &mut SqliteConnection, key: &str) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("UPDATE feedback SET gone = 1 WHERE key = ? AND NOT gone RETURNING id")
        .bind(key)
        .fetch_optional(tx)
        .await
}

/// Saves what the API said about a thread.
async fn keep(tx: &mut SqliteConnection, news: &ThreadNews) -> Result<(), sqlx::Error> {
    // A reply written while asking opens the thread again, and wins until it's sent.
    let found: Option<(i64, FeedbackState, Option<String>, bool)> = sqlx::query_as(
        "SELECT id, state, version, EXISTS
             (SELECT 1 FROM feedback_message m WHERE m.feedback_id = feedback.id AND NOT m.sent)
         FROM feedback WHERE key = ?",
    )
    .bind(&news.key)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, state, version, unsent)) = found else {
        return Ok(());
    };
    let new_state = FeedbackState::read(&news.state);
    let moved = !unsent && (state != new_state || version != news.version);
    if moved {
        sqlx::query("UPDATE feedback SET state = ?, version = ? WHERE id = ?")
            .bind(new_state)
            .bind(&news.version)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    for m in &news.messages {
        let author = match m.author.as_str() {
            "developer" => FeedbackAuthor::Developer,
            "status" => FeedbackAuthor::Status,
            // Something newer than this version; the revision still moves on.
            _ => continue,
        };
        sqlx::query(
            "INSERT INTO feedback_message
                 (feedback_id, author, text, state, version, created_at, remote_id)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (feedback_id, remote_id) DO UPDATE SET text = excluded.text",
        )
        .bind(id)
        .bind(author)
        .bind(&m.text)
        .bind(m.state.as_deref().map(FeedbackState::read))
        .bind(&m.version)
        .bind(m.created_at)
        .bind(m.id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(revision) = news.messages.iter().map(|m| m.revision).max() {
        sqlx::query(
            "UPDATE feedback SET revision = max(revision, ?), unread = 1, updated_at = ?
             WHERE id = ?",
        )
        .bind(revision)
        .bind(now())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    if moved || !news.messages.is_empty() {
        changed(tx, id).await?;
    }
    Ok(())
}
