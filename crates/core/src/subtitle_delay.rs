//! How much later or earlier a user has a file's subtitles shown. Design:
//! `docs/playback-preferences.md`.

use std::collections::HashMap;

use sqlx::SqlitePool;

/// The most subtitles can be moved either way, in milliseconds.
pub const MAX_MS: i64 = 10 * 60 * 1000;

/// A track's ID (`stream:<index>` or `sidecar:<id>`) as the two columns.
fn columns(track: &str) -> Option<(Option<i64>, Option<i64>)> {
    let (kind, id) = track.split_once(':')?;
    let id = id.parse().ok()?;
    match kind {
        "stream" => Some((Some(id), None)),
        "sidecar" => Some((None, Some(id))),
        _ => None,
    }
}

/// The delays a user has set in a file, in milliseconds by track ID. Tracks
/// without one aren't in it.
pub async fn of_file(
    pool: &SqlitePool,
    user: i64,
    file: i64,
) -> Result<HashMap<String, i64>, sqlx::Error> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT CASE WHEN sidecar_id IS NULL THEN 'stream:' || stream_index
                     ELSE 'sidecar:' || sidecar_id END, delay_ms
         FROM subtitle_delay WHERE user_id = ? AND file_id = ?",
    )
    .bind(user)
    .bind(file)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Remembers a track's delay; 0 forgets it. `track` is one of the file's.
pub async fn save(
    pool: &SqlitePool,
    user: i64,
    file: i64,
    track: &str,
    delay_ms: i64,
) -> Result<(), sqlx::Error> {
    let Some((stream, sidecar)) = columns(track) else {
        return Ok(());
    };
    let mut tx = crate::db::begin_write(pool).await?;
    sqlx::query(
        "DELETE FROM subtitle_delay
         WHERE user_id = ? AND file_id = ? AND stream_index IS ? AND sidecar_id IS ?",
    )
    .bind(user)
    .bind(file)
    .bind(stream)
    .bind(sidecar)
    .execute(&mut *tx)
    .await?;
    if delay_ms != 0 {
        sqlx::query(
            "INSERT INTO subtitle_delay (user_id, file_id, stream_index, sidecar_id, delay_ms)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(user)
        .bind(file)
        .bind(stream)
        .bind(sidecar)
        .bind(delay_ms)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
