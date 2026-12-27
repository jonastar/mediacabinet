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
    pub issue: Option<i64>,
    pub issue_changed_at: Option<String>,
    pub reopen: bool,
}

const THREAD: &str = "SELECT id, kind, title, email, details, state, version, issue, issue_changed_at, reopen FROM thread";

#[derive(sqlx::FromRow, Serialize)]
pub struct Message {
    pub id: i64,
    pub revision: i64,
    /// `developer` or `status`.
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
        "INSERT INTO message (thread, author, text, created_at, revision, sent_as, unfiled)
         VALUES (?, 'user', ?, ?, ?, ?, 1)",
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

pub async fn by_issue(db: &SqlitePool, issue: i64) -> sqlx::Result<Option<Thread>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{THREAD} WHERE issue = ?")))
        .bind(issue)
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
        "UPDATE thread SET state = 'open', version = NULL, closed_at = NULL, reopen = 1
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

/// Threads with something to tell GitHub, oldest first.
pub async fn unfiled(db: &SqlitePool) -> sqlx::Result<Vec<Thread>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{THREAD} WHERE reopen OR id IN (SELECT thread FROM message WHERE unfiled) ORDER BY id"
    )))
    .fetch_all(db)
    .await
}

/// The user's messages in a thread that aren't on GitHub, as `(id, text)`.
pub async fn unfiled_messages(db: &SqlitePool, thread: i64) -> sqlx::Result<Vec<(i64, String)>> {
    sqlx::query_as("SELECT id, text FROM message WHERE thread = ? AND unfiled ORDER BY id")
        .bind(thread)
        .fetch_all(db)
        .await
}

/// The thread's issue was made, from its first message.
pub async fn filed(db: &SqlitePool, thread: i64, message: i64, issue: i64) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE thread SET issue = ? WHERE id = ?")
        .bind(issue)
        .bind(thread)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE message SET unfiled = 0 WHERE id = ?")
        .bind(message)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub async fn commented(db: &SqlitePool, message: i64, comment: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE message SET unfiled = 0, comment = ? WHERE id = ?")
        .bind(comment)
        .bind(message)
        .execute(db)
        .await?;
    Ok(())
}

/// The issue is open again on GitHub, which changed it at `at`.
pub async fn reopened(db: &SqlitePool, thread: i64, at: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE thread SET reopen = 0, issue_changed_at = ? WHERE id = ?")
        .bind(at)
        .bind(thread)
        .execute(db)
        .await?;
    Ok(())
}

/// A developer's comment for the user, new or edited.
pub async fn from_developer(
    db: &SqlitePool,
    thread: i64,
    comment: i64,
    text: &str,
    at: i64,
) -> sqlx::Result<()> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let before: Option<String> = sqlx::query_scalar("SELECT text FROM message WHERE comment = ?")
        .bind(comment)
        .fetch_optional(&mut *tx)
        .await?;
    if before.as_deref() == Some(text) {
        return Ok(());
    }
    let revision = next_revision(&mut tx).await?;
    sqlx::query(
        "INSERT INTO message (thread, author, text, created_at, revision, comment)
         VALUES (?, 'developer', ?, ?, ?, ?)
         ON CONFLICT (comment) DO UPDATE SET text = excluded.text, revision = excluded.revision",
    )
    .bind(thread)
    .bind(text)
    .bind(at)
    .bind(revision)
    .bind(comment)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// The issue's status changed. It becomes a line in the thread, unless it only
/// went back to being open without having been closed.
pub async fn set_state(
    db: &SqlitePool,
    thread: &Thread,
    state: &str,
    version: Option<&str>,
) -> sqlx::Result<()> {
    if thread.state == state && thread.version.as_deref() == version {
        return Ok(());
    }
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let closed = is_closed(state);
    // A reply since the thread was read opens it again, and wins.
    let changed = sqlx::query(
        "UPDATE thread SET state = ?1, version = ?2,
             closed_at = CASE WHEN ?3 THEN COALESCE(closed_at, ?4) END
         WHERE id = ?5 AND NOT reopen",
    )
    .bind(state)
    .bind(version)
    .bind(closed)
    .bind(now())
    .bind(thread.id)
    .execute(&mut *tx)
    .await?;
    if changed.rows_affected() > 0 && (state != "open" || is_closed(&thread.state)) {
        let revision = next_revision(&mut tx).await?;
        sqlx::query(
            "INSERT INTO message (thread, author, text, state, version, created_at, revision)
             VALUES (?, 'status', '', ?, ?, ?, ?)",
        )
        .bind(thread.id)
        .bind(state)
        .bind(version)
        .bind(now())
        .bind(revision)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

fn is_closed(state: &str) -> bool {
    matches!(state, "done" | "closed")
}

/// Threads closed before `before`, as `(id, issue)`.
pub async fn closed_before(db: &SqlitePool, before: i64) -> sqlx::Result<Vec<(i64, Option<i64>)>> {
    sqlx::query_as("SELECT id, issue FROM thread WHERE closed_at < ? ORDER BY id")
        .bind(before)
        .fetch_all(db)
        .await
}

pub async fn delete(db: &SqlitePool, thread: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM thread WHERE id = ?")
        .bind(thread)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn cursor(db: &SqlitePool, name: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT value FROM cursor WHERE name = ?")
        .bind(name)
        .fetch_optional(db)
        .await
}

pub async fn set_cursor(db: &SqlitePool, name: &str, value: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO cursor (name, value) VALUES (?, ?)
         ON CONFLICT (name) DO UPDATE SET value = excluded.value",
    )
    .bind(name)
    .bind(value)
    .execute(db)
    .await?;
    Ok(())
}
