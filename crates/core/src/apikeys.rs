//! API keys for external tools. A key is shown once when created; only its
//! SHA-256 hash is stored.

use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct ApiKey {
    pub id: i64,
    pub name: String,
    /// The key's first characters, to recognise it.
    pub prefix: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct NewApiKey {
    #[serde(flatten)]
    pub key: ApiKey,
    /// The key itself. Shown only now; store it in the tool that uses it.
    pub secret: String,
}

/// A secret as it's stored: its SHA-256, in hex. Secrets are random and long,
/// so looking one up by its hash needs no slow hash or constant-time compare.
pub(crate) fn hash_secret(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

/// 24 random bytes in hex: for session, media and pairing tokens.
pub(crate) fn random_token() -> String {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).expect("the OS random source works");
    hex::encode(bytes)
}

/// A new API key: a random token marked as Media Cabinet's.
pub fn random_secret() -> String {
    format!("mc_{}", random_token())
}

const COLUMNS: &str = "id, name, prefix, created_at, last_used_at";

pub async fn create(pool: &SqlitePool, name: &str) -> Result<NewApiKey, sqlx::Error> {
    let secret = random_secret();
    let prefix: String = secret.chars().take(10).collect();
    let name = if name.trim().is_empty() {
        "Unnamed"
    } else {
        name.trim()
    };
    let key = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO api_key (name, prefix, key_hash) VALUES (?, ?, ?) RETURNING {COLUMNS}"
    )))
    .bind(name)
    .bind(&prefix)
    .bind(hash_secret(&secret))
    .fetch_one(pool)
    .await?;
    Ok(NewApiKey { key, secret })
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<ApiKey>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM api_key ORDER BY id"
    )))
    .fetch_all(pool)
    .await
}

/// Revokes a key. Returns false if there was none with that ID.
pub async fn revoke(pool: &SqlitePool, id: i64) -> Result<bool, sqlx::Error> {
    let done = sqlx::query("DELETE FROM api_key WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Checks a presented key, recording when it was last used.
pub async fn verify(pool: &SqlitePool, secret: &str) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE api_key SET last_used_at = unixepoch() WHERE key_hash = ? RETURNING id",
    )
    .bind(hash_secret(secret))
    .fetch_optional(pool)
    .await
}
