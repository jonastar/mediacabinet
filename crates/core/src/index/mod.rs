//! The index: what's read from inside a file after the probe, for playback
//! but not needed to play it. For now, where its video can be cut and
//! whether it's open GOP (`keyframes`, `docs/streaming.md`). Runs as the
//! `index` task over a root, which scans ask for when they leave files due.
//!
//! A file is due when it's been probed, and its `index_version` is older than
//! [`INDEX_VERSION`]: new files, files whose content changed (the scan sets it
//! back to 0), and every file when the version is raised.

pub mod keyframes;

use std::path::{Path, PathBuf};

use futures::StreamExt;
use serde::Serialize;
use serde_json::json;
use sqlx::SqlitePool;

use crate::tasks::{Ended, Finished, Handle, Kind, Scope, Tasks, Trigger};

/// What the index reads. Raising it indexes every file again: do that when
/// the index reads something new.
pub const INDEX_VERSION: i64 = 1;

/// Files read at once: each read is a few seeks.
const CONCURRENCY: usize = 4;

const DUE: &str = "FROM media_file f JOIN library_root r ON r.id = f.root_id
     WHERE f.root_id = ? AND f.status = 'present' AND f.probed_at IS NOT NULL
       AND f.index_version < ?";

#[derive(Debug, Default, Serialize)]
pub struct IndexReport {
    /// Files read, or found to have nothing to read.
    pub indexed: usize,
    /// Of those, the ones with a keyframe list.
    pub keyframes: usize,
    /// Of those, the ones whose keyframes aren't all IDR frames.
    pub open_gop: usize,
}

/// Whether any of `root_id`'s files is due.
pub async fn has_work(pool: &SqlitePool, root_id: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 {DUE})"
    )))
    .bind(root_id)
    .bind(INDEX_VERSION)
    .fetch_one(pool)
    .await
}

/// Asks for the index of each root with files due: all roots, or `root_id`'s.
/// A problem here is only logged; the next request tries again.
pub async fn request_due(tasks: &Tasks, root_id: Option<i64>, trigger: Trigger) {
    let requested = async {
        let roots: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM library_root WHERE ?1 IS NULL OR id = ?1")
                .bind(root_id)
                .fetch_all(tasks.pool())
                .await?;
        for root in roots {
            if has_work(tasks.pool(), root).await? {
                tasks
                    .request(Kind::Index, Scope::Root(root), trigger)
                    .await?;
            }
        }
        Ok::<(), sqlx::Error>(())
    };
    if let Err(e) = requested.await {
        tracing::warn!(?root_id, error = %e, "can't request the index");
    }
}

/// One file due: where it is, and what the probe found.
struct Due {
    id: i64,
    path: PathBuf,
    /// When it was probed: if that changes while it's read, the read is stale.
    probed_at: i64,
    duration: Option<f64>,
    /// Its video's, when it has video.
    video: Option<Option<f64>>,
}

/// Indexes `root_id`'s files that are due, calling `progress(done, total)` as
/// they finish, until `cancelled` says to stop.
pub async fn index_root(
    pool: &SqlitePool,
    root_id: i64,
    progress: impl Fn(usize, usize),
    cancelled: impl Fn() -> bool,
) -> Result<IndexReport, sqlx::Error> {
    type Row = (i64, String, String, i64, Option<f64>, bool, Option<f64>);
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.id, r.path, f.relative_path, f.probed_at, f.duration_seconds,
                EXISTS (SELECT 1 FROM media_stream s WHERE s.file_id = f.id AND s.kind = 'video'),
                (SELECT s.frame_rate FROM media_stream s WHERE s.file_id = f.id AND s.kind = 'video'
                 ORDER BY s.stream_index LIMIT 1)
         {DUE} ORDER BY f.relative_path"
    )))
    .bind(root_id)
    .bind(INDEX_VERSION)
    .fetch_all(pool)
    .await?;
    let total = rows.len();
    progress(0, total);
    let due = rows.into_iter().map(
        |(id, root, relative, probed_at, duration, has_video, rate)| Due {
            id,
            path: Path::new(&root).join(relative),
            probed_at,
            duration,
            video: has_video.then_some(rate),
        },
    );
    let mut read = futures::stream::iter(due)
        .map(|due| async move {
            let index = match due.video {
                Some(rate) => {
                    let (path, duration) = (due.path.clone(), due.duration);
                    tokio::task::spawn_blocking(move || keyframes::read(&path, duration, rate))
                        .await
                        .ok()
                        .flatten()
                }
                None => None,
            };
            (due, index)
        })
        .buffer_unordered(CONCURRENCY);

    let mut report = IndexReport::default();
    let mut done = 0;
    while let Some((due, index)) = read.next().await {
        done += 1;
        progress(done, total);
        if save(pool, &due, index.as_ref()).await? {
            report.indexed += 1;
            if let Some(index) = &index {
                report.keyframes += 1;
                report.open_gop += usize::from(index.open_gop);
            }
        }
        if cancelled() {
            break;
        }
    }
    tracing::info!(root_id, ?report, "index finished");
    Ok(report)
}

/// Stores what was read, unless the file was probed again meanwhile.
async fn save(
    pool: &SqlitePool,
    due: &Due,
    index: Option<&keyframes::Index>,
) -> Result<bool, sqlx::Error> {
    let mut tx = crate::db::begin_write(pool).await?;
    let current =
        sqlx::query("UPDATE media_file SET index_version = ? WHERE id = ? AND probed_at = ?")
            .bind(INDEX_VERSION)
            .bind(due.id)
            .bind(due.probed_at)
            .execute(&mut *tx)
            .await?;
    if current.rows_affected() == 0 {
        // Changed or gone since: the next run reads it again.
        return Ok(false);
    }
    // Keyframes found by decoding stay when there's no index to replace them;
    // the scan removes them when the file changes.
    sqlx::query("DELETE FROM media_keyframes WHERE file_id = ? AND (decoded = 0 OR ?)")
        .bind(due.id)
        .bind(index.is_some())
        .execute(&mut *tx)
        .await?;
    if let Some(index) = index {
        sqlx::query("INSERT INTO media_keyframes (file_id, times, open_gop) VALUES (?, ?, ?)")
            .bind(due.id)
            .bind(keyframes::encode(&index.times))
            .bind(index.open_gop)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(true)
}

/// The `index` task on a root.
pub(crate) async fn run_task(task: &Handle, root_id: i64) -> Result<Finished, sqlx::Error> {
    task.progress(|p| p.phase = "indexing");
    let report = index_root(
        task.pool(),
        root_id,
        |done, total| {
            task.progress(|p| {
                p.done = done;
                p.total = total;
            })
        },
        || task.cancelled(),
    )
    .await?;
    Ok(Finished {
        state: if task.cancelled() {
            Ended::Cancelled
        } else {
            Ended::Ok
        },
        outcome: Some(json!(report)),
        error: None,
    })
}
