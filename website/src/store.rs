//! The threads, in SQLite.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Context;
use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{SqliteConnection, SqlitePool};

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub async fn open(path: &Path) -> anyhow::Result<SqlitePool> {
    // Made here rather than by SQLite, so only this user can read it.
    let mut file = std::fs::OpenOptions::new();
    file.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        file.mode(0o600);
    }
    file.open(path)
        .with_context(|| format!("can't write the database at {}", path.display()))?;
    let options = SqliteConnectOptions::new()
        .filename(path)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        // What's deleted is personal data, so it's overwritten.
        .pragma("secure_delete", "on");
    let db = SqlitePoolOptions::new().connect_with(options).await?;
    sqlx::migrate!().run(&db).await?;
    Ok(db)
}

pub struct NewThread {
    pub key_hash: Option<Vec<u8>>,
    pub kind: &'static str,
    pub title: String,
    pub message: String,
    pub email: Option<String>,
    pub details: BTreeMap<String, String>,
}

#[derive(sqlx::FromRow)]
pub struct Thread {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub email: Option<String>,
    /// As JSON.
    pub details: String,
    pub state: String,
    pub version: Option<String>,
    pub created_at: i64,
    /// It came from a Media Cabinet server, which fetches replies.
    pub can_reply: bool,
}

const THREAD: &str = "SELECT id, kind, title, email, details, state, version, created_at, key_hash IS NOT NULL AS can_reply FROM thread";

#[derive(sqlx::FromRow, Serialize)]
pub struct Message {
    pub id: i64,
    pub revision: i64,
    /// `user`, `developer` or `status`.
    pub author: String,
    pub text: String,
    pub state: Option<String>,
    pub version: Option<String>,
    pub created_at: i64,
}

async fn next_revision(tx: &mut SqliteConnection) -> sqlx::Result<i64> {
    sqlx::query_scalar("UPDATE revision SET last = last + 1 RETURNING last")
        .fetch_one(tx)
        .await
}

/// Saves a thread. One with a key that's already there is left as it is.
pub async fn start(db: &SqlitePool, new: &NewThread) -> sqlx::Result<()> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let details = serde_json::to_string(&new.details).unwrap_or_else(|_| "{}".into());
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO thread (key_hash, kind, title, email, details, created_at)
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(&new.key_hash)
    .bind(new.kind)
    .bind(&new.title)
    .bind(&new.email)
    .bind(details)
    .bind(now())
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = id {
        from_user(&mut tx, id, None, &new.message).await?;
    }
    tx.commit().await
}

async fn from_user(
    tx: &mut SqliteConnection,
    thread: i64,
    sent_as: Option<&str>,
    text: &str,
) -> sqlx::Result<()> {
    let revision = next_revision(tx).await?;
    sqlx::query(
        "INSERT INTO message (thread, author, text, created_at, revision, sent_as)
         VALUES (?, 'user', ?, ?, ?, ?)",
    )
    .bind(thread)
    .bind(text)
    .bind(now())
    .bind(revision)
    .bind(sent_as)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn by_key(db: &SqlitePool, key_hash: &[u8]) -> sqlx::Result<Option<Thread>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{THREAD} WHERE key_hash = ?")))
        .bind(key_hash)
        .fetch_optional(db)
        .await
}

pub async fn by_id(db: &SqlitePool, id: i64) -> sqlx::Result<Option<Thread>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{THREAD} WHERE id = ?")))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub enum Replied {
    Added,
    Already,
    NoThread,
}

/// Adds the user's reply, which opens a closed thread again.
pub async fn reply(
    db: &SqlitePool,
    key_hash: &[u8],
    sent_as: &str,
    text: &str,
) -> sqlx::Result<Replied> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let thread: Option<i64> = sqlx::query_scalar("SELECT id FROM thread WHERE key_hash = ?")
        .bind(key_hash)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(thread) = thread else {
        return Ok(Replied::NoThread);
    };
    let already: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM message WHERE thread = ? AND sent_as = ?)",
    )
    .bind(thread)
    .bind(sent_as)
    .fetch_one(&mut *tx)
    .await?;
    if already {
        return Ok(Replied::Already);
    }
    from_user(&mut tx, thread, Some(sent_as), text).await?;
    sqlx::query(
        "UPDATE thread SET state = 'open', version = NULL, closed_at = NULL
         WHERE id = ? AND state IN ('done', 'closed')",
    )
    .bind(thread)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Replied::Added)
}

/// What the user hasn't written themselves, after a revision.
pub async fn news(db: &SqlitePool, thread: i64, after: i64) -> sqlx::Result<Vec<Message>> {
    sqlx::query_as(
        "SELECT id, revision, author, text, state, version, created_at FROM message
         WHERE thread = ? AND revision > ? AND author != 'user' ORDER BY revision",
    )
    .bind(thread)
    .bind(after)
    .fetch_all(db)
    .await
}

/// Everything in a thread, oldest first.
pub async fn messages(db: &SqlitePool, thread: i64) -> sqlx::Result<Vec<Message>> {
    sqlx::query_as(
        "SELECT id, revision, author, text, state, version, created_at FROM message
         WHERE thread = ? ORDER BY id",
    )
    .bind(thread)
    .fetch_all(db)
    .await
}

/// A thread in the inbox's list.
#[derive(sqlx::FromRow, Serialize)]
pub struct Summary {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub state: String,
    pub version: Option<String>,
    pub updated_at: i64,
    /// The last word is the user's.
    pub waiting: bool,
}

/// Every thread, with those waiting for us first, then the latest.
pub async fn list(db: &SqlitePool) -> sqlx::Result<Vec<Summary>> {
    sqlx::query_as(
        "SELECT t.id, t.kind, t.title, t.state, t.version,
                m.created_at AS updated_at, m.author = 'user' AS waiting
         FROM thread t
         JOIN message m ON m.id = (SELECT MAX(id) FROM message WHERE thread = t.id)
         ORDER BY waiting DESC, m.id DESC",
    )
    .fetch_all(db)
    .await
}

/// What a developer does to a thread in one go.
pub struct Update {
    pub reply: Option<String>,
    pub state: &'static str,
    pub version: Option<String>,
    /// The highest revision they had seen.
    pub seen: i64,
}

pub enum Updated {
    Done,
    /// Something was written that they hadn't seen.
    Behind,
    NoThread,
    /// Nothing would fetch the reply.
    CannotReply,
}

pub async fn update(db: &SqlitePool, thread: i64, update: &Update) -> sqlx::Result<Updated> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let before: Option<Thread> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{THREAD} WHERE id = ?")))
            .bind(thread)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(before) = before else {
        return Ok(Updated::NoThread);
    };
    if update.reply.is_some() && !before.can_reply {
        return Ok(Updated::CannotReply);
    }
    let behind: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM message WHERE thread = ? AND revision > ?)",
    )
    .bind(thread)
    .bind(update.seen)
    .fetch_one(&mut *tx)
    .await?;
    if behind {
        return Ok(Updated::Behind);
    }
    if let Some(reply) = &update.reply {
        from_us(&mut tx, thread, "developer", reply, None, None).await?;
    }
    let version = update.version.as_deref();
    if before.state != update.state || before.version.as_deref() != version {
        sqlx::query(
            "UPDATE thread SET state = ?1, version = ?2,
                 closed_at = CASE WHEN ?3 THEN COALESCE(closed_at, ?4) END
             WHERE id = ?5",
        )
        .bind(update.state)
        .bind(version)
        .bind(is_closed(update.state))
        .bind(now())
        .bind(thread)
        .execute(&mut *tx)
        .await?;
        // Going back to open isn't news, unless it was closed.
        if update.state != "open" || is_closed(&before.state) {
            from_us(&mut tx, thread, "status", "", Some(update.state), version).await?;
        }
    }
    tx.commit().await?;
    Ok(Updated::Done)
}

async fn from_us(
    tx: &mut SqliteConnection,
    thread: i64,
    author: &str,
    text: &str,
    state: Option<&str>,
    version: Option<&str>,
) -> sqlx::Result<()> {
    let revision = next_revision(tx).await?;
    sqlx::query(
        "INSERT INTO message (thread, author, text, state, version, created_at, revision)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(thread)
    .bind(author)
    .bind(text)
    .bind(state)
    .bind(version)
    .bind(now())
    .bind(revision)
    .execute(tx)
    .await?;
    Ok(())
}

fn is_closed(state: &str) -> bool {
    matches!(state, "done" | "closed")
}

/// Whether there was one to delete.
pub async fn delete(db: &SqlitePool, thread: i64) -> sqlx::Result<bool> {
    let deleted = sqlx::query("DELETE FROM thread WHERE id = ?")
        .bind(thread)
        .execute(db)
        .await?;
    Ok(deleted.rows_affected() > 0)
}

/// Threads are kept this long after they're closed.
const KEEP_CLOSED: i64 = 365 * 24 * 60 * 60;

/// Deletes threads that were closed long ago, and sign-ins that ran out.
pub async fn clean(db: &SqlitePool, now: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM thread WHERE closed_at < ?")
        .bind(now - KEEP_CLOSED)
        .execute(db)
        .await?;
    sqlx::query("DELETE FROM session WHERE expires_at <= ?")
        .bind(now)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn sign_in(db: &SqlitePool, hash: &[u8], expires_at: i64) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO session (hash, expires_at) VALUES (?, ?)")
        .bind(hash)
        .bind(expires_at)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn signed_in(db: &SqlitePool, hash: &[u8]) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM session WHERE hash = ? AND expires_at > ?)")
        .bind(hash)
        .bind(now())
        .fetch_one(db)
        .await
}

pub async fn sign_out(db: &SqlitePool, hash: &[u8]) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM session WHERE hash = ?")
        .bind(hash)
        .execute(db)
        .await?;
    Ok(())
}
