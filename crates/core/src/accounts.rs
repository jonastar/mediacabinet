//! Users, passwords and sessions.
//!
//! Passwords are hashed with Argon2id. A session is a random token in an
//! HttpOnly cookie; only its SHA-256 is stored. Sessions last 30 days from last
//! use. The first run has one admin without a password: setup gives it one.
//!
//! A device (TV or app) has a session too, with a name: its token is sent as
//! `Authorization: Bearer` and lasts a year from last use, since a TV can sit
//! unused for months. For requests that can't send a header, such as `<img>`
//! and `<video>`, a session can get a short-lived media token.
//!
//! Users who sign in with another account ([`crate::sign_in`]) may have no
//! password, and may be pending until an admin lets them in.

use std::net::IpAddr;

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use serde::{Deserialize, Serialize};
use sqlx::{SqliteConnection, SqlitePool};
use utoipa::ToSchema;

use crate::apikeys::{hash_secret, random_token};

pub const SESSION_DAYS: i64 = 30;
pub const DEVICE_SESSION_DAYS: i64 = 365;
pub const MEDIA_TOKEN_SECONDS: i64 = 86400;

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error("Wrong username or password.")]
    BadLogin,
    #[error("This account has been turned off. Ask an admin.")]
    Disabled,
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// What a user may do.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum Role {
    /// Runs the server: Manage, every write.
    Admin,
    #[default]
    User,
    /// A throwaway account from "Continue as guest" ([`crate::guests`]).
    Guest,
}

impl Role {
    /// Admin when `admin`, otherwise a user.
    pub fn admin_if(admin: bool) -> Role {
        if admin {
            Role::Admin
        } else {
            Role::User
        }
    }
}

/// Whether a user may use the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum UserStatus {
    Active,
    /// Signed in with another account; waiting for an admin.
    Pending,
    /// Declined or turned off by an admin; can't sign in.
    Disabled,
}

#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub role: Role,
    pub created_at: i64,
    /// Hides what the user watches from other users, not from admins.
    pub incognito: bool,
    pub email: Option<String>,
    pub status: UserStatus,
}

impl User {
    pub fn is_admin(&self) -> bool {
        self.role == Role::Admin
    }

    pub fn is_guest(&self) -> bool {
        self.role == Role::Guest
    }
}

const USER_COLUMNS: &str = "id, name, role, created_at, incognito, email, status";

/// Accounts are made admins or users; only "Continue as guest" makes guests.
fn check_role(role: Role) -> Result<Role, AccountError> {
    if role == Role::Guest {
        return Err(AccountError::Invalid(
            "Guest accounts come from \"Continue as guest\" only.".into(),
        ));
    }
    Ok(role)
}

pub(crate) async fn hash_password(password: String) -> Result<String, AccountError> {
    if password.chars().count() < 8 {
        return Err(AccountError::Invalid(
            "Use a password of at least 8 characters.".into(),
        ));
    }
    tokio::task::spawn_blocking(move || {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).expect("the OS random source works");
        let salt = SaltString::encode_b64(&salt).expect("16 bytes is a valid salt");
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| AccountError::Invalid(e.to_string()))
    })
    .await
    .map_err(|e| AccountError::Invalid(e.to_string()))?
}

async fn verify_password(password: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash)
            .map(|parsed| {
                Argon2::default()
                    .verify_password(password.as_bytes(), &parsed)
                    .is_ok()
            })
            .unwrap_or(false)
    })
    .await
    .unwrap_or(false)
}

fn check_email(email: &str) -> Result<Option<String>, AccountError> {
    let email = email.trim();
    if email.is_empty() {
        return Ok(None);
    }
    if email.len() > 254 || !email.contains('@') {
        return Err(AccountError::Invalid(
            "That doesn't look like an email address.".into(),
        ));
    }
    Ok(Some(email.to_string()))
}

fn check_name(name: &str) -> Result<String, AccountError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(AccountError::Invalid(
            "Choose a username of 1 to 64 characters.".into(),
        ));
    }
    Ok(name.to_string())
}

/// A unique violation becomes `taken`, which says what clashed; other errors
/// pass through.
fn unique_or(taken: &str) -> impl FnOnce(sqlx::Error) -> AccountError {
    move |e| match &e {
        sqlx::Error::Database(d) if d.is_unique_violation() => AccountError::Invalid(taken.into()),
        _ => e.into(),
    }
}

/// True until some account has a password: the app needs setting up.
pub async fn setup_needed(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM app_user WHERE password_hash IS NOT NULL)")
        .fetch_one(pool)
        .await
}

/// First run: gives the first admin a name and password. Refused once any
/// account has a password.
pub async fn setup(pool: &SqlitePool, name: &str, password: &str) -> Result<User, AccountError> {
    if !setup_needed(pool).await? {
        return Err(AccountError::Invalid(
            "Already set up; log in instead.".into(),
        ));
    }
    let name = check_name(name)?;
    let hash = hash_password(password.to_string()).await?;
    let admin = crate::catalog::ensure_default_user(pool).await?;
    check_name_free(pool, &name, Some(admin)).await?;
    sqlx::query("UPDATE app_user SET name = ?, password_hash = ?, role = 'admin' WHERE id = ?")
        .bind(&name)
        .bind(hash)
        .bind(admin)
        .execute(pool)
        .await?;
    user(pool, admin).await
}

/// Names sign in whatever their case, so `Sam` and `sam` can't both be taken.
/// `except` is the user being renamed.
async fn check_name_free(
    pool: &SqlitePool,
    name: &str,
    except: Option<i64>,
) -> Result<(), AccountError> {
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM app_user WHERE name = ? COLLATE NOCASE AND id IS NOT ?)",
    )
    .bind(name)
    .bind(except)
    .fetch_one(pool)
    .await?;
    if taken {
        return Err(AccountError::Invalid("That username is taken.".into()));
    }
    Ok(())
}

/// A name for a new account, tidied; refused if it's taken.
pub async fn check_new_name(pool: &SqlitePool, name: &str) -> Result<String, AccountError> {
    let name = check_name(name)?;
    check_name_free(pool, &name, None).await?;
    Ok(name)
}

/// A user with a password, as part of a larger change. Returns their ID.
pub(crate) async fn insert(
    conn: &mut SqliteConnection,
    name: &str,
    password_hash: &str,
) -> Result<i64, AccountError> {
    let taken: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM app_user WHERE name = ? COLLATE NOCASE)")
            .bind(name)
            .fetch_one(&mut *conn)
            .await?;
    if taken {
        return Err(AccountError::Invalid("That username is taken.".into()));
    }
    sqlx::query_scalar("INSERT INTO app_user (name, password_hash) VALUES (?, ?) RETURNING id")
        .bind(name)
        .bind(password_hash)
        .fetch_one(&mut *conn)
        .await
        .map_err(unique_or("That username is taken."))
}

pub async fn user(pool: &SqlitePool, id: i64) -> Result<User, AccountError> {
    user_in(&mut *pool.acquire().await?, id).await
}

/// [`user`] as part of a larger change.
async fn user_in(conn: &mut SqliteConnection, id: i64) -> Result<User, AccountError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {USER_COLUMNS} FROM app_user WHERE id = ?"
    )))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(AccountError::NotFound)
}

/// Every user but guests.
pub async fn list(pool: &SqlitePool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {USER_COLUMNS} FROM app_user WHERE role != 'guest' ORDER BY id"
    )))
    .fetch_all(pool)
    .await
}

pub async fn create(
    pool: &SqlitePool,
    name: &str,
    password: &str,
    role: Role,
) -> Result<User, AccountError> {
    let role = check_role(role)?;
    let name = check_name(name)?;
    check_name_free(pool, &name, None).await?;
    let hash = hash_password(password.to_string()).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO app_user (name, password_hash, role) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(&name)
    .bind(hash)
    .bind(role)
    .fetch_one(pool)
    .await
    .map_err(unique_or("That username is taken."))?;
    user(pool, id).await
}

/// Changes to an account, made together by [`change`]: all of them or none.
#[derive(Debug, Default, Clone, Copy)]
pub struct Changes<'a> {
    pub name: Option<&'a str>,
    /// A new password, which signs the user out everywhere.
    pub password: Option<&'a str>,
    /// With a new password: leave TVs and apps signed in, and only sign out
    /// browsers. Turning someone off signs out everything.
    pub keep_devices: bool,
    /// Admin or user; guests stay guests.
    pub role: Option<Role>,
    /// Turning someone off signs them out everywhere.
    pub status: Option<UserStatus>,
    /// Empty to remove it.
    pub email: Option<&'a str>,
    pub incognito: Option<bool>,
}

/// Changes an account in one transaction, so a change that's refused leaves
/// everything as it was. The last admin can't lose it, and admins can't be
/// turned off.
pub async fn change(
    pool: &SqlitePool,
    id: i64,
    changes: Changes<'_>,
) -> Result<User, AccountError> {
    // Checked, and the password hashed (which is slow), before taking the write lock.
    let name = changes.name.map(check_name).transpose()?;
    let email = changes.email.map(check_email).transpose()?;
    let role = changes.role.map(check_role).transpose()?;
    let hash = match changes.password {
        Some(password) => Some(hash_password(password.to_string()).await?),
        None => None,
    };

    let mut tx = crate::db::begin_write(pool).await?;
    let current = user_in(&mut tx, id).await?;
    if role.is_some() && current.is_guest() {
        return Err(AccountError::Invalid(
            "A guest account can't be given a role.".into(),
        ));
    }
    let admin = role.map_or(current.is_admin(), |r| r == Role::Admin);
    if current.is_admin() && !admin && admins(&mut tx).await? <= 1 {
        return Err(AccountError::Invalid(
            "There must be at least one admin.".into(),
        ));
    }
    if changes.status == Some(UserStatus::Disabled) && admin {
        return Err(AccountError::Invalid(
            "Admins can't be turned off. Make them a viewer first.".into(),
        ));
    }

    if let Some(name) = name {
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM app_user WHERE name = ? COLLATE NOCASE AND id IS NOT ?)",
        )
        .bind(&name)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if taken {
            return Err(AccountError::Invalid("That username is taken.".into()));
        }
        sqlx::query("UPDATE app_user SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(unique_or("That username is taken."))?;
    }
    if let Some(email) = email {
        sqlx::query("UPDATE app_user SET email = ? WHERE id = ?")
            .bind(email)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(unique_or("Another account has that email address."))?;
    }
    if let Some(hash) = hash {
        sqlx::query("UPDATE app_user SET password_hash = ? WHERE id = ?")
            .bind(hash)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(role) = role {
        sqlx::query("UPDATE app_user SET role = ? WHERE id = ?")
            .bind(role)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(status) = changes.status {
        sqlx::query("UPDATE app_user SET status = ? WHERE id = ?")
            .bind(status)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(on) = changes.incognito {
        sqlx::query("UPDATE app_user SET incognito = ? WHERE id = ?")
            .bind(on)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if changes.password.is_some() || changes.status == Some(UserStatus::Disabled) {
        let keep_devices = changes.keep_devices && changes.status != Some(UserStatus::Disabled);
        end_sessions(&mut tx, id, keep_devices).await?;
        // A link made for the old password mustn't undo this.
        sqlx::query("DELETE FROM account_link WHERE user_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    user(pool, id).await
}

/// Signs a user out everywhere, or only in browsers.
pub(crate) async fn end_sessions(
    conn: &mut sqlx::SqliteConnection,
    user: i64,
    keep_devices: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM session WHERE user_id = ? AND (device_name IS NULL OR NOT ?)")
        .bind(user)
        .bind(keep_devices)
        .execute(conn)
        .await?;
    Ok(())
}

/// Changes a user's name, password or role. See [`change`].
pub async fn update(
    pool: &SqlitePool,
    id: i64,
    name: Option<&str>,
    password: Option<&str>,
    role: Option<Role>,
) -> Result<User, AccountError> {
    let changes = Changes {
        name,
        password,
        role,
        ..Changes::default()
    };
    change(pool, id, changes).await
}

/// Turns incognito on or off. Sessions keep the setting they started with, so
/// this neither exposes nor hides what was watched before.
pub async fn set_incognito(pool: &SqlitePool, id: i64, on: bool) -> Result<User, AccountError> {
    let changes = Changes {
        incognito: Some(on),
        ..Changes::default()
    };
    change(pool, id, changes).await
}

/// How many admins can sign in. Counted in the transaction that takes one away,
/// or two at once could leave none.
async fn admins(tx: &mut SqliteConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM app_user WHERE role = 'admin' AND status = 'active'")
        .fetch_one(tx)
        .await
}

pub async fn delete(pool: &SqlitePool, id: i64) -> Result<(), AccountError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let current = user_in(&mut tx, id).await?;
    if current.is_admin() && admins(&mut tx).await? <= 1 {
        return Err(AccountError::Invalid(
            "There must be at least one admin.".into(),
        ));
    }
    sqlx::query("DELETE FROM app_user WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Checks a name and password and opens a session. Returns the user and the
/// session token for the cookie.
pub async fn login(
    pool: &SqlitePool,
    name: &str,
    password: &str,
) -> Result<(User, String), AccountError> {
    let id = check_login(pool, name, password).await?;
    open_session(pool, id).await
}

/// Checks a name and password and opens a session for a device. Returns the
/// user and the device's token.
pub async fn login_device(
    pool: &SqlitePool,
    name: &str,
    password: &str,
    device_name: &str,
) -> Result<(User, String), AccountError> {
    let device_name = check_device_name(device_name)?;
    let id = check_login(pool, name, password).await?;
    open_device_session(pool, id, &device_name).await
}

async fn check_login(pool: &SqlitePool, name: &str, password: &str) -> Result<i64, AccountError> {
    // Names that differ only in case may be left from before they couldn't;
    // the exact one wins.
    let row: Option<(i64, Option<String>)> = sqlx::query_as(
        "SELECT id, password_hash FROM app_user WHERE name = ?1 COLLATE NOCASE
         ORDER BY name = ?1 DESC, id LIMIT 1",
    )
    .bind(name.trim())
    .fetch_optional(pool)
    .await?;
    let Some((id, Some(hash))) = row else {
        // Spend the same time as a real check, so timing doesn't reveal names.
        let _ = hash_password("not a real password".into()).await;
        return Err(AccountError::BadLogin);
    };
    if !verify_password(password.to_string(), hash).await {
        return Err(AccountError::BadLogin);
    }
    Ok(id)
}

/// Opens a session for a user whose identity is already proven. Refused for
/// disabled users. Returns the user and the session token for the cookie.
pub async fn open_session(pool: &SqlitePool, id: i64) -> Result<(User, String), AccountError> {
    open(pool, id, None, SESSION_DAYS).await
}

/// Opens a session for a device whose user is already proven. Refused for
/// disabled users. Returns the user and the device's token.
pub async fn open_device_session(
    pool: &SqlitePool,
    id: i64,
    device_name: &str,
) -> Result<(User, String), AccountError> {
    let device_name = check_device_name(device_name)?;
    open(pool, id, Some(&device_name), DEVICE_SESSION_DAYS).await
}

/// Opens a session for a paired device, if the session that approved it is
/// still there: signing that out, as a new password does, takes back what it
/// approved. `approved_by` is the hash of its token.
pub async fn open_paired_session(
    pool: &SqlitePool,
    id: i64,
    device_name: &str,
    approved_by: &str,
) -> Result<Option<(User, String)>, AccountError> {
    let device_name = check_device_name(device_name)?;
    let user = signing_in(pool, id).await?;
    let token = random_token();
    let done = sqlx::query(
        "INSERT INTO session (user_id, token_hash, device_name, expires_at)
         SELECT user_id, ?1, ?2, unixepoch() + ?3 FROM session
         WHERE token_hash = ?4 AND user_id = ?5 AND expires_at > unixepoch()",
    )
    .bind(hash_secret(&token))
    .bind(device_name)
    .bind(DEVICE_SESSION_DAYS * 86400)
    .bind(approved_by)
    .bind(id)
    .execute(pool)
    .await?;
    Ok((done.rows_affected() > 0).then_some((user, token)))
}

pub(crate) fn check_device_name(name: &str) -> Result<String, AccountError> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(AccountError::Invalid(
            "Choose a device name of 1 to 64 characters.".into(),
        ));
    }
    Ok(name.to_string())
}

/// The user about to get a session. Refused for disabled users.
async fn signing_in(pool: &SqlitePool, id: i64) -> Result<User, AccountError> {
    let user = user(pool, id).await?;
    if user.status == UserStatus::Disabled {
        return Err(AccountError::Disabled);
    }
    Ok(user)
}

async fn open(
    pool: &SqlitePool,
    id: i64,
    device_name: Option<&str>,
    days: i64,
) -> Result<(User, String), AccountError> {
    let user = signing_in(pool, id).await?;
    let token = random_token();
    sqlx::query(
        "INSERT INTO session (user_id, token_hash, device_name, expires_at)
         VALUES (?, ?, ?, unixepoch() + ?)",
    )
    .bind(id)
    .bind(hash_secret(&token))
    .bind(device_name)
    .bind(days * 86400)
    .execute(pool)
    .await?;
    sqlx::query("DELETE FROM session WHERE expires_at < unixepoch()")
        .execute(pool)
        .await?;
    Ok((user, token))
}

/// How often using a session is written down. Each request would be a write, and
/// those wait for one another, and for a scan that's saving what it found.
const SESSION_USE_SECONDS: i64 = 5 * 60;

/// The user a session token belongs to, extending the session as it's used.
pub async fn session_user(pool: &SqlitePool, token: &str) -> Result<Option<User>, sqlx::Error> {
    session_user_at(pool, token, None).await
}

/// [`session_user`], noting the address a device is used from.
pub async fn session_user_at(
    pool: &SqlitePool,
    token: &str,
    address: Option<IpAddr>,
) -> Result<Option<User>, sqlx::Error> {
    let hash = hash_secret(token);
    let address = address.map(|a| a.to_canonical().to_string());
    // A device's first request says where it is, without waiting to be stale.
    let session: Option<(i64, bool)> = sqlx::query_as(
        "SELECT user_id, last_seen_at <= unixepoch() - ?1
                OR (?2 IS NOT NULL AND last_address IS NULL AND device_name IS NOT NULL)
         FROM session WHERE token_hash = ?3 AND expires_at > unixepoch()",
    )
    .bind(SESSION_USE_SECONDS)
    .bind(&address)
    .bind(&hash)
    .fetch_optional(pool)
    .await?;
    let Some((id, stale)) = session else {
        return Ok(None);
    };
    if stale {
        sqlx::query(
            "UPDATE session SET last_seen_at = unixepoch(),
                 last_address = CASE WHEN device_name IS NOT NULL THEN coalesce(?, last_address) END,
                 expires_at = unixepoch() + 86400 * CASE WHEN device_name IS NULL THEN ? ELSE ? END
             WHERE token_hash = ?",
        )
        .bind(&address)
        .bind(SESSION_DAYS)
        .bind(DEVICE_SESSION_DAYS)
        .bind(&hash)
        .execute(pool)
        .await?;
    }
    allowed_user(pool, id).await
}

/// The user a session token belongs to, without that counting as using it.
pub async fn peek_session(pool: &SqlitePool, token: &str) -> Result<Option<User>, sqlx::Error> {
    let id: Option<i64> = sqlx::query_scalar(
        "SELECT user_id FROM session WHERE token_hash = ? AND expires_at > unixepoch()",
    )
    .bind(hash_secret(token))
    .fetch_optional(pool)
    .await?;
    match id {
        Some(id) => allowed_user(pool, id).await,
        None => Ok(None),
    }
}

/// The user, unless they're gone or turned off.
async fn allowed_user(pool: &SqlitePool, id: i64) -> Result<Option<User>, sqlx::Error> {
    match user(pool, id).await {
        Ok(user) => Ok(Some(user).filter(|u| u.status != UserStatus::Disabled)),
        Err(AccountError::Db(e)) => Err(e),
        Err(_) => Ok(None),
    }
}

/// Ends a session. A guest's last session takes the guest with it.
pub async fn logout(pool: &SqlitePool, token: &str) -> Result<(), sqlx::Error> {
    let user: Option<i64> =
        sqlx::query_scalar("DELETE FROM session WHERE token_hash = ? RETURNING user_id")
            .bind(hash_secret(token))
            .fetch_optional(pool)
            .await?;
    if let Some(user) = user {
        crate::guests::forget_if_gone(pool, user).await?;
    }
    Ok(())
}

/// A TV or app signed in to an account.
#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct Device {
    pub id: i64,
    pub name: String,
    pub signed_in_at: i64,
    pub last_seen_at: i64,
    /// The address it was last used from. Behind a proxy, as the proxy says.
    pub last_address: Option<String>,
}

/// The user's signed-in devices, most recently used first.
pub async fn devices(pool: &SqlitePool, user: i64) -> Result<Vec<Device>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, device_name AS name, created_at AS signed_in_at, last_seen_at, last_address
         FROM session
         WHERE user_id = ? AND device_name IS NOT NULL AND expires_at > unixepoch()
         ORDER BY last_seen_at DESC, id DESC",
    )
    .bind(user)
    .fetch_all(pool)
    .await
}

/// The session a token belongs to, and its device's name (none for a browser).
pub async fn session_device(
    pool: &SqlitePool,
    token: &str,
) -> Result<Option<(i64, Option<String>)>, sqlx::Error> {
    sqlx::query_as("SELECT id, device_name FROM session WHERE token_hash = ?")
        .bind(hash_secret(token))
        .fetch_optional(pool)
        .await
}

/// Signs out one of the user's devices. False if they have no such device.
pub async fn sign_out_device(pool: &SqlitePool, user: i64, id: i64) -> Result<bool, sqlx::Error> {
    let done =
        sqlx::query("DELETE FROM session WHERE id = ? AND user_id = ? AND device_name IS NOT NULL")
            .bind(id)
            .bind(user)
            .execute(pool)
            .await?;
    Ok(done.rows_affected() > 0)
}

/// Signs out all the user's devices. Their browsers stay signed in.
pub async fn sign_out_devices(pool: &SqlitePool, user: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM session WHERE user_id = ? AND device_name IS NOT NULL")
        .bind(user)
        .execute(pool)
        .await?;
    Ok(())
}

/// A token for media requests, which can't send a header.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MediaToken {
    /// Sent as `?media_token=` on artwork, streams and subtitles only.
    pub token: String,
    pub expires_at: i64,
}

/// Creates a media token under a session, given that session's token. None if
/// the session has ended. It ends with the session, or after a day.
pub async fn create_media_token(
    pool: &SqlitePool,
    session_token: &str,
) -> Result<Option<MediaToken>, sqlx::Error> {
    let session: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM session WHERE token_hash = ? AND expires_at > unixepoch()",
    )
    .bind(hash_secret(session_token))
    .fetch_optional(pool)
    .await?;
    let Some(session) = session else {
        return Ok(None);
    };
    sqlx::query("DELETE FROM media_token WHERE expires_at < unixepoch()")
        .execute(pool)
        .await?;
    let token = random_token();
    let expires_at: i64 = sqlx::query_scalar(
        "INSERT INTO media_token (session_id, token_hash, expires_at)
         VALUES (?, ?, unixepoch() + ?) RETURNING expires_at",
    )
    .bind(session)
    .bind(hash_secret(&token))
    .bind(MEDIA_TOKEN_SECONDS)
    .fetch_one(pool)
    .await?;
    Ok(Some(MediaToken { token, expires_at }))
}

/// The user a media token belongs to. Using one doesn't extend anything.
pub async fn media_token_user(pool: &SqlitePool, token: &str) -> Result<Option<User>, sqlx::Error> {
    let id: Option<i64> = sqlx::query_scalar(
        "SELECT s.user_id FROM media_token m JOIN session s ON s.id = m.session_id
         WHERE m.token_hash = ? AND m.expires_at > unixepoch() AND s.expires_at > unixepoch()",
    )
    .bind(hash_secret(token))
    .fetch_optional(pool)
    .await?;
    match id {
        Some(id) => allowed_user(pool, id).await,
        None => Ok(None),
    }
}

/// Whether `password` is the user's current one.
pub async fn check_password(
    pool: &SqlitePool,
    id: i64,
    password: &str,
) -> Result<bool, sqlx::Error> {
    let hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM app_user WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?
            .flatten();
    match hash {
        Some(hash) => Ok(verify_password(password.to_string(), hash).await),
        None => Ok(false),
    }
}

/// Whether the user has a password, as well as or instead of linked accounts.
pub async fn has_password(pool: &SqlitePool, id: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT password_hash IS NOT NULL FROM app_user WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map(|v| v.unwrap_or(false))
}

/// Sets or clears a user's email address. Unique among users.
pub async fn set_email(pool: &SqlitePool, id: i64, email: &str) -> Result<User, AccountError> {
    let changes = Changes {
        email: Some(email),
        ..Changes::default()
    };
    change(pool, id, changes).await
}

/// The user with this email address, ignoring case.
pub async fn by_email(pool: &SqlitePool, email: &str) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {USER_COLUMNS} FROM app_user WHERE email = ? COLLATE NOCASE"
    )))
    .bind(email.trim())
    .fetch_optional(pool)
    .await
}

/// Approves, declines or turns off a user. Admins can't be turned off;
/// turning someone off ends their sessions.
pub async fn set_status(
    pool: &SqlitePool,
    id: i64,
    status: UserStatus,
) -> Result<User, AccountError> {
    let changes = Changes {
        status: Some(status),
        ..Changes::default()
    };
    change(pool, id, changes).await
}

/// Makes a user an admin or not without the checks of [`update`], apart from
/// keeping one admin. Returns false if that rule kept them an admin.
pub async fn set_admin(pool: &SqlitePool, id: i64, admin: bool) -> Result<bool, AccountError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let current = user_in(&mut tx, id).await?;
    if current.is_admin() == admin || current.is_guest() {
        return Ok(true);
    }
    if !admin && current.status == UserStatus::Active && admins(&mut tx).await? <= 1 {
        return Ok(false);
    }
    sqlx::query("UPDATE app_user SET role = ? WHERE id = ?")
        .bind(Role::admin_if(admin))
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// A user for someone who signed in with another account: no password, a
/// name based on `name` (numbered if taken), and the email if no one has it.
pub async fn create_external(
    pool: &SqlitePool,
    name: &str,
    email: Option<&str>,
    is_admin: bool,
    status: UserStatus,
) -> Result<User, AccountError> {
    let mut tx = crate::db::begin_write(pool).await?;
    let id = insert_external(&mut tx, name, email, is_admin, status).await?;
    tx.commit().await?;
    user(pool, id).await
}

/// [`create_external`] as part of a larger change. Returns the user's ID.
pub(crate) async fn insert_external(
    conn: &mut SqliteConnection,
    name: &str,
    email: Option<&str>,
    is_admin: bool,
    status: UserStatus,
) -> Result<i64, AccountError> {
    let base: String = name.trim().chars().take(60).collect();
    let base = if base.is_empty() {
        "user".to_string()
    } else {
        base
    };
    let mut email = email.and_then(|e| check_email(e).ok().flatten());
    if let Some(address) = &email {
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM app_user WHERE email = ? COLLATE NOCASE)",
        )
        .bind(address)
        .fetch_one(&mut *conn)
        .await?;
        if taken {
            email = None;
        }
    }
    for n in 1.. {
        let name = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM app_user WHERE name = ? COLLATE NOCASE)",
        )
        .bind(&name)
        .fetch_one(&mut *conn)
        .await?;
        if taken {
            continue;
        }
        return Ok(sqlx::query_scalar(
            "INSERT INTO app_user (name, email, role, status) VALUES (?, ?, ?, ?) RETURNING id",
        )
        .bind(&name)
        .bind(&email)
        .bind(Role::admin_if(is_admin))
        .bind(status)
        .fetch_one(&mut *conn)
        .await?);
    }
    unreachable!("some number is free")
}
