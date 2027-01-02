//! Links that let someone into an account once: invites, which make a new
//! account, and password links, which let an existing user choose a new
//! password. Design: `docs/invites.md`.
//!
//! An admin passes the link on themself; nothing is emailed. A link is used up
//! by what it's for, in the same transaction, not by being opened: chat apps
//! open links to preview them, and a refused name mustn't cost the invite.

use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use crate::accounts::{self, AccountError, User, UserStatus};
use crate::apikeys::{hash_secret, random_token};
use crate::db::begin_write;

pub const INVITE_SECONDS: i64 = 7 * 86400;
pub const PASSWORD_LINK_SECONDS: i64 = 86400;
/// The longest message on an invite, in characters.
const MESSAGE_MAX: usize = 1000;

/// An invite nobody has used yet. It may have expired.
#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct Invite {
    pub id: i64,
    /// Suggested to whoever uses it; they may pick another.
    pub name: String,
    /// The admin who made it, unless it was an API key or they're gone.
    pub created_by: Option<String>,
    pub created_at: i64,
    pub expires_at: i64,
}

/// What a link is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// Makes a new account.
    Invite,
    /// Sets an existing user's password.
    Password,
}

#[derive(Debug, Clone)]
pub struct Link {
    pub kind: LinkKind,
    /// The suggested name, or the user's.
    pub name: String,
    /// What the admin wrote on an invite.
    pub message: Option<String>,
}

/// An invite being used through a sign-in provider.
#[derive(Debug, Clone)]
pub struct InviteUse {
    pub token: String,
    /// The name they picked.
    pub name: String,
}

fn gone() -> AccountError {
    AccountError::Invalid(
        "This link has expired or was already used. Ask whoever sent it for a new one.".into(),
    )
}

const SELECT: &str = "SELECT l.id, l.name, u.name AS created_by, l.created_at, l.expires_at
     FROM account_link l LEFT JOIN app_user u ON u.id = l.created_by
     WHERE l.user_id IS NULL";

/// Makes an invite. Returns it with the token for its link, which isn't kept.
pub async fn create(
    pool: &SqlitePool,
    name: &str,
    message: Option<&str>,
    created_by: Option<i64>,
) -> Result<(Invite, String), AccountError> {
    let name = accounts::check_new_name(pool, name).await?;
    let message = message.map(str::trim).filter(|m| !m.is_empty());
    if message.is_some_and(|m| m.chars().count() > MESSAGE_MAX) {
        return Err(AccountError::Invalid(format!(
            "Keep the message to {MESSAGE_MAX} characters."
        )));
    }
    let token = random_token();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO account_link (token_hash, name, message, created_by, expires_at)
         VALUES (?, ?, ?, ?, unixepoch() + ?) RETURNING id",
    )
    .bind(hash_secret(&token))
    .bind(name)
    .bind(message)
    .bind(created_by)
    .bind(INVITE_SECONDS)
    .fetch_one(pool)
    .await?;
    let invite = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} AND l.id = ?")))
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok((invite, token))
}

/// Invites nobody has used, expired ones too, newest first.
pub async fn list(pool: &SqlitePool) -> Result<Vec<Invite>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} ORDER BY l.id DESC")))
        .fetch_all(pool)
        .await
}

/// Takes an invite back. Returns the name it was for.
pub async fn revoke(pool: &SqlitePool, id: i64) -> Result<String, AccountError> {
    sqlx::query_scalar("DELETE FROM account_link WHERE id = ? AND user_id IS NULL RETURNING name")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AccountError::NotFound)
}

/// Makes a link for a user to choose a new password, in place of any earlier
/// one. Their password works until then. Returns the token.
pub async fn password_link(
    pool: &SqlitePool,
    user: &User,
    created_by: Option<i64>,
) -> Result<String, AccountError> {
    if user.is_guest() {
        return Err(AccountError::Invalid("Guests have no password.".into()));
    }
    if user.status == UserStatus::Disabled {
        return Err(AccountError::Invalid(
            "This account is turned off. Turn it on first.".into(),
        ));
    }
    let token = random_token();
    sqlx::query(
        "INSERT INTO account_link (token_hash, user_id, created_by, expires_at)
         VALUES (?, ?, ?, unixepoch() + ?)
         ON CONFLICT (user_id) DO UPDATE SET token_hash = excluded.token_hash,
             created_by = excluded.created_by, created_at = unixepoch(),
             expires_at = excluded.expires_at",
    )
    .bind(hash_secret(&token))
    .bind(user.id)
    .bind(created_by)
    .bind(PASSWORD_LINK_SECONDS)
    .execute(pool)
    .await?;
    Ok(token)
}

/// What a link is for, without using it up.
pub async fn look(pool: &SqlitePool, token: &str) -> Result<Link, AccountError> {
    let row: Option<(bool, String, Option<String>)> = sqlx::query_as(
        "SELECT l.user_id IS NULL, coalesce(u.name, l.name), l.message
         FROM account_link l LEFT JOIN app_user u ON u.id = l.user_id
         WHERE l.token_hash = ? AND l.expires_at > unixepoch()",
    )
    .bind(hash_secret(token))
    .fetch_optional(pool)
    .await?;
    let (invite, name, message) = row.ok_or_else(gone)?;
    let kind = if invite {
        LinkKind::Invite
    } else {
        LinkKind::Password
    };
    Ok(Link {
        kind,
        name,
        message,
    })
}

/// Uses up an invite, as part of making the account it's for.
pub(crate) async fn take_invite(
    conn: &mut SqliteConnection,
    token: &str,
) -> Result<(), AccountError> {
    let taken = sqlx::query(
        "DELETE FROM account_link
         WHERE token_hash = ? AND user_id IS NULL AND expires_at > unixepoch()",
    )
    .bind(hash_secret(token))
    .execute(conn)
    .await?
    .rows_affected();
    if taken == 0 {
        return Err(gone());
    }
    Ok(())
}

/// Uses an invite to make an account with a password.
pub async fn sign_up(
    pool: &SqlitePool,
    token: &str,
    name: &str,
    password: &str,
) -> Result<User, AccountError> {
    // Anyone can call this, so no slow hashing without a good link.
    if look(pool, token).await?.kind != LinkKind::Invite {
        return Err(gone());
    }
    let name = accounts::check_new_name(pool, name).await?;
    let hash = accounts::hash_password(password.to_string()).await?;
    let mut tx = begin_write(pool).await?;
    take_invite(&mut tx, token).await?;
    let id = accounts::insert(&mut tx, &name, &hash).await?;
    tx.commit().await?;
    accounts::user(pool, id).await
}

/// Uses a password link: sets the password and signs the user out everywhere.
pub async fn set_password(
    pool: &SqlitePool,
    token: &str,
    password: &str,
) -> Result<User, AccountError> {
    if look(pool, token).await?.kind != LinkKind::Password {
        return Err(gone());
    }
    let hash = accounts::hash_password(password.to_string()).await?;
    let mut tx = begin_write(pool).await?;
    let id: i64 = sqlx::query_scalar(
        "DELETE FROM account_link
         WHERE token_hash = ? AND user_id IS NOT NULL AND expires_at > unixepoch()
         RETURNING user_id",
    )
    .bind(hash_secret(token))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(gone)?;
    sqlx::query("UPDATE app_user SET password_hash = ? WHERE id = ?")
        .bind(hash)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM session WHERE user_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    accounts::user(pool, id).await
}
