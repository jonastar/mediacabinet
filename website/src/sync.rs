//! Keeps the threads and their issues in step: what users write goes to
//! GitHub, and `/reply` comments and statuses come back.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use chrono::DateTime;
use sqlx::SqlitePool;
use tokio::sync::Notify;

use crate::github::{Comment, Error, GitHub, Issue, NewIssue, PAGE};
use crate::store::{self, Thread};
use crate::text;

const EVERY: Duration = Duration::from_secs(60);
/// Feedback can come in bursts; GitHub doesn't like bursts of new issues.
const AT_ONCE: usize = 20;
const CLEAN_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Threads are kept this long after they're closed.
const KEEP_CLOSED: i64 = 365 * 24 * 60 * 60;
/// Pages read in one go. The rest waits for the next time.
const PAGES: usize = 10;

pub fn spawn(db: SqlitePool, github: GitHub, news: Arc<Notify>) {
    tokio::spawn(async move {
        let mut private = false;
        let mut cleaned: Option<tokio::time::Instant> = None;
        loop {
            // People were promised that only the developers read this.
            if !private {
                match github.is_private().await {
                    Ok(true) => private = true,
                    Ok(false) => {
                        tracing::error!("FEEDBACK_REPO is public, so nothing is sent to it");
                    }
                    Err(error) => tracing::error!("can't read FEEDBACK_REPO: {error}"),
                }
            }
            if private {
                if let Err(error) = once(&db, &github).await {
                    tracing::error!("feedback sync: {error:#}");
                }
                if cleaned.is_none_or(|at| at.elapsed() >= CLEAN_EVERY) {
                    cleaned = Some(tokio::time::Instant::now());
                    if let Err(error) = clean(&db, &github, store::now()).await {
                        tracing::error!("deleting old feedback: {error:#}");
                    }
                }
            }
            // Right away for something new, but not over and over when it fails.
            tokio::time::sleep(Duration::from_secs(2)).await;
            tokio::select! {
                () = news.notified() => {}
                () = tokio::time::sleep(EVERY) => {}
            }
        }
    });
}

pub async fn once(db: &SqlitePool, github: &GitHub) -> anyhow::Result<()> {
    send(db, github).await?;
    receive_issues(db, github).await?;
    receive_comments(db, github).await
}

async fn send(db: &SqlitePool, github: &GitHub) -> anyhow::Result<()> {
    for thread in store::unfiled(db).await?.into_iter().take(AT_ONCE) {
        match send_one(db, github, &thread).await? {
            Ok(()) => {}
            Err(error) if error.is_deleted() => {
                tracing::info!(thread = thread.id, "its issue was deleted, so it is too");
                store::delete(db, thread.id).await?;
            }
            Err(error) if error.is_about_one() => {
                tracing::error!(thread = thread.id, "feedback wasn't filed: {error}");
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// The outer error is the database's, the inner one GitHub's.
async fn send_one(
    db: &SqlitePool,
    github: &GitHub,
    thread: &Thread,
) -> sqlx::Result<Result<(), Error>> {
    let mut messages = store::unfiled_messages(db, thread.id).await?.into_iter();
    let issue = match thread.issue {
        Some(issue) => issue,
        None => {
            let Some((id, message)) = messages.next() else {
                return Ok(Ok(()));
            };
            match github.create(&issue_for(thread, &message)).await {
                Ok(issue) => {
                    store::filed(db, thread.id, id, issue.number).await?;
                    issue.number
                }
                Err(error) => return Ok(Err(error)),
            }
        }
    };
    for (id, message) in messages {
        let body = format!(
            "The user replied:\n\n{}",
            text::fenced(&text::wrap(&message))
        );
        match github.comment(issue, &body).await {
            Ok(comment) => store::commented(db, id, comment.id).await?,
            Err(error) => return Ok(Err(error)),
        }
    }
    if thread.reopen {
        match github.reopen(issue, &labels(&thread.kind)).await {
            Ok(issue) => store::reopened(db, thread.id, &issue.updated_at).await?,
            Err(error) => return Ok(Err(error)),
        }
    }
    Ok(Ok(()))
}

fn labels(kind: &str) -> Vec<&'static str> {
    match kind {
        "bug" => vec!["feedback", "bug"],
        "idea" => vec!["feedback", "idea"],
        _ => vec!["feedback"],
    }
}

fn issue_for(thread: &Thread, message: &str) -> NewIssue {
    let mut body = text::fenced(&text::wrap(message));
    if let Some(email) = &thread.email {
        body += &format!("\n\nReply to:\n\n{}", text::fenced(email));
    }
    let details: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&thread.details).unwrap_or_default();
    if !details.is_empty() {
        let lines: Vec<String> = details
            .iter()
            .map(|(name, value)| format!("{name}: {value}"))
            .collect();
        body += &format!("\n\nDetails:\n\n{}", text::fenced(&lines.join("\n")));
    }
    NewIssue {
        title: text::no_mentions(&thread.title),
        body,
        labels: labels(&thread.kind),
    }
}

/// Where to read from the first time: before anything was filed.
const START: &str = "2026-01-01T00:00:00Z";

async fn receive_issues(db: &SqlitePool, github: &GitHub) -> anyhow::Result<()> {
    let since = store::cursor(db, "issues").await?;
    let since = since.as_deref().unwrap_or(START);
    for page in 1..=PAGES {
        let issues = github.issues(since, page).await?;
        for issue in &issues {
            let Some(thread) = store::by_issue(db, issue.number).await? else {
                continue;
            };
            // GitHub's list can be a little behind what we just changed.
            let stale = thread
                .issue_changed_at
                .as_ref()
                .is_some_and(|at| issue.updated_at < *at);
            if thread.reopen || stale {
                continue;
            }
            let (state, version) = status(issue);
            store::set_state(db, &thread, state, version).await?;
        }
        // Kept for each page, so a failure later doesn't start over.
        if let Some(last) = issues.last() {
            store::set_cursor(db, "issues", &last.updated_at).await?;
        }
        if issues.len() < PAGE {
            break;
        }
    }
    Ok(())
}

/// What the user sees of the issue's status.
fn status(issue: &Issue) -> (&'static str, Option<&str>) {
    if issue.state == "closed" {
        return match issue.state_reason.as_deref() {
            Some("not_planned" | "duplicate") => ("closed", None),
            _ => ("done", issue.milestone.as_ref().map(|m| m.title.as_str())),
        };
    }
    let has = |name: &str| {
        issue
            .labels
            .iter()
            .any(|label| label.name.eq_ignore_ascii_case(name))
    };
    if has("in progress") {
        ("in_progress", None)
    } else if has("planned") {
        ("planned", None)
    } else {
        ("open", None)
    }
}

async fn receive_comments(db: &SqlitePool, github: &GitHub) -> anyhow::Result<()> {
    let since = store::cursor(db, "comments").await?;
    let since = since.as_deref().unwrap_or(START);
    for page in 1..=PAGES {
        let comments = github.comments(since, page).await?;
        for comment in &comments {
            let Some(text) = for_user(comment) else {
                continue;
            };
            let issue = comment.issue_url.rsplit('/').next();
            let Some(issue) = issue.and_then(|number| number.parse().ok()) else {
                continue;
            };
            let Some(thread) = store::by_issue(db, issue).await? else {
                continue;
            };
            let at = DateTime::parse_from_rfc3339(&comment.created_at)
                .map_or_else(|_| store::now(), |at| at.timestamp());
            store::from_developer(db, thread.id, comment.id, &text, at).await?;
        }
        if let Some(last) = comments.last() {
            store::set_cursor(db, "comments", &last.updated_at).await?;
        }
        if comments.len() < PAGE {
            break;
        }
    }
    Ok(())
}

/// What a comment says to the user: only when it starts with `/reply`, and
/// only from someone who works in the repository.
fn for_user(comment: &Comment) -> Option<String> {
    let trusted = matches!(
        comment.author_association.as_str(),
        "OWNER" | "MEMBER" | "COLLABORATOR"
    );
    let text = comment
        .body
        .as_deref()?
        .trim_start()
        .strip_prefix("/reply")?;
    let separate = text.starts_with(char::is_whitespace);
    let text = text::clean(text);
    (trusted && separate && !text.is_empty()).then_some(text)
}

/// Deletes threads that were closed long ago, on GitHub first, so one that
/// couldn't be is tried again.
pub async fn clean(db: &SqlitePool, github: &GitHub, now: i64) -> anyhow::Result<()> {
    for (thread, issue) in store::closed_before(db, now - KEEP_CLOSED).await? {
        if let Some(issue) = issue
            && let Err(error) = github.delete(issue).await
        {
            tracing::error!(thread, issue, "old feedback wasn't deleted: {error:#}");
            continue;
        }
        store::delete(db, thread).await?;
    }
    Ok(())
}

/// Deletes one issue and its thread, when someone asks us to.
pub async fn forget(db: &SqlitePool, github: &GitHub, issue: i64) -> anyhow::Result<()> {
    let thread = store::by_issue(db, issue).await?;
    let Some(thread) = thread else {
        anyhow::bail!("no feedback has issue {issue}");
    };
    // Here first: this is the copy that's sure to be deletable.
    store::delete(db, thread.id).await?;
    github.delete(issue).await.with_context(|| {
        format!("the thread is deleted, but issue {issue} isn't: delete it on GitHub")
    })
}
