//! Database connection and migrations.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha384};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A newer version migrated the database, and there's no recent backup
    /// from before it to go back to.
    #[error("{0}")]
    Newer(String),
}

/// How many backups from before migrating are kept.
const BACKUPS_KEPT: usize = 3;
/// How old a backup may be for an older version to go back to it on its own,
/// as after an update that's rolled back (`docs/updates.md`).
const RESTORE_WITHIN_SECONDS: i64 = 60 * 60;

/// Opens (or creates) the database at `path` and applies pending migrations.
///
/// An existing database is copied to a backup before any migration runs,
/// named after the newest migration it had. When a newer version migrated it,
/// a backup from this version's newest migration made in the last hour is
/// restored: that's an update being undone.
pub async fn open(path: &Path) -> Result<SqlitePool, DbError> {
    let existed = path.exists();
    let mut pool = connect(path).await?;
    let applied = applied(&pool).await;
    let latest = latest_migration();

    if applied.iter().any(|v| *v > latest) {
        pool.close().await;
        restore(path, latest, chrono::Utc::now().timestamp())?;
        pool = connect(path).await?;
    } else if existed && MIGRATOR.iter().any(|m| !applied.contains(&m.version)) {
        let had = applied.iter().copied().max().unwrap_or(0);
        let backup = backup_path(path, had);
        tracing::info!(backup = %backup.display(), "backing up database before migrating");
        sqlx::query("VACUUM INTO ?")
            .bind(backup.to_string_lossy().into_owned())
            .execute(&pool)
            .await?;
        prune_backups(path);
    }

    accept_crlf_checksums(&pool).await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Windows versions up to 2026.3.2 were built with CRLF line endings in the
/// migrations, which gave them other checksums. Databases made with those get
/// the ones of this version, as the migrations are the same.
async fn accept_crlf_checksums(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    // None in a new database: there's no such table yet.
    if applied(pool).await.is_empty() {
        return Ok(());
    }
    let mut tx = begin_write(pool).await?;
    for m in MIGRATOR.iter() {
        sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ? AND checksum = ?")
            .bind(&*m.checksum)
            .bind(m.version)
            .bind(crlf_checksum(m.sql.as_str()))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

fn crlf_checksum(sql: &str) -> Vec<u8> {
    Sha384::digest(sql.replace('\n', "\r\n")).to_vec()
}

async fn connect(path: &Path) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await
}

/// The migrations applied; none when there's no migrations table yet.
async fn applied(pool: &SqlitePool) -> Vec<i64> {
    sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success")
        .fetch_all(pool)
        .await
        .unwrap_or_default()
}

fn latest_migration() -> i64 {
    MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0)
}

/// A backup taken before migrating: `cabinet.db.<UTC time>.m<newest migration>.bak`.
#[derive(Debug, PartialEq)]
struct Backup {
    path: PathBuf,
    taken_at: i64,
    /// The newest migration the database had; `None` for backups from before
    /// they were named after it.
    migration: Option<i64>,
}

fn backup_path(path: &Path, migration: i64) -> PathBuf {
    let stamp = chrono::Utc::now().format(STAMP);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{stamp}.m{migration:04}.bak"));
    path.with_file_name(name)
}

const STAMP: &str = "%Y%m%dT%H%M%SZ";

/// The backups of the database at `path`, oldest first.
fn backups(path: &Path) -> Vec<Backup> {
    let Some(dir) = path.parent() else {
        return vec![];
    };
    let prefix = format!(
        "{}.",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    // A bare file name is in the working directory.
    let dir = Some(dir)
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out: Vec<Backup> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix(&prefix)?.strip_suffix(".bak")?;
            let (stamp, migration) = match rest.split_once(".m") {
                Some((stamp, m)) => (stamp, Some(m.parse().ok()?)),
                None => (rest, None),
            };
            let taken_at = chrono::NaiveDateTime::parse_from_str(stamp, STAMP)
                .ok()?
                .and_utc()
                .timestamp();
            Some(Backup {
                path: e.path(),
                taken_at,
                migration,
            })
        })
        .collect();
    out.sort_by_key(|b| b.taken_at);
    out
}

/// Keeps the newest few backups.
fn prune_backups(path: &Path) {
    let all = backups(path);
    let extra = all.len().saturating_sub(BACKUPS_KEPT);
    for old in &all[..extra] {
        match std::fs::remove_file(&old.path) {
            Ok(()) => tracing::info!(backup = %old.path.display(), "removed an old backup"),
            Err(e) => tracing::warn!(backup = %old.path.display(), "removing an old backup: {e}"),
        }
    }
}

/// Puts back the newest backup taken at `migration` in the last hour, for a
/// database a newer version migrated. The backup is renamed after, so it's
/// only ever restored once.
fn restore(path: &Path, migration: i64, now: i64) -> Result<(), DbError> {
    let all = backups(path);
    let Some(backup) = all
        .iter()
        .rev()
        .find(|b| b.migration == Some(migration) && now - b.taken_at <= RESTORE_WITHIN_SECONDS)
    else {
        let hint = match all.iter().rev().find(|b| b.migration == Some(migration)) {
            Some(b) => format!(
                " A backup from before it is {}: to go back to it and lose what changed since, \
                 stop the server and copy it over {}.",
                b.path.display(),
                path.display()
            ),
            None => String::new(),
        };
        return Err(DbError::Newer(format!(
            "A newer version of Media Cabinet has updated this database, and this version can't \
             read it. Run the newer version.{hint}"
        )));
    };
    tracing::warn!(
        backup = %backup.path.display(),
        "a newer version updated the database; going back to the backup from before it"
    );
    for suffix in ["-wal", "-shm"] {
        let mut side = path.as_os_str().to_os_string();
        side.push(suffix);
        match std::fs::remove_file(PathBuf::from(side)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    std::fs::copy(&backup.path, path)?;
    let mut used = backup.path.as_os_str().to_os_string();
    used.push(".restored");
    std::fs::rename(&backup.path, PathBuf::from(used))?;
    Ok(())
}

/// Starts a transaction that will write. `BEGIN IMMEDIATE` takes the write lock
/// up front, so concurrent writers wait (up to the busy timeout) instead of
/// failing with "database is locked" when a read would upgrade to a write.
pub async fn begin_write(
    pool: &SqlitePool,
) -> Result<sqlx::Transaction<'static, sqlx::Sqlite>, sqlx::Error> {
    pool.begin_with("BEGIN IMMEDIATE").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn opens_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cabinet.db");

        let pool = open(&path).await.unwrap();
        let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(mode, "wal");
        pool.close().await;

        open(&path).await.unwrap().close().await;
        assert_eq!(backup_count(dir.path()), 0, "nothing pending, so no backup");
    }

    #[tokio::test]
    async fn backs_up_existing_database_before_migrating() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cabinet.db");

        // An existing database that has not had any migrations applied.
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let pool = SqlitePool::connect_with(options).await.unwrap();
        sqlx::query("CREATE TABLE keep_me (x INTEGER)")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        open(&path).await.unwrap().close().await;
        assert_eq!(backup_count(dir.path()), 1);
    }

    #[tokio::test]
    async fn an_older_version_goes_back_to_its_recent_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cabinet.db");
        let pool = open(&path).await.unwrap();
        let latest = latest_migration();
        sqlx::query("CREATE TABLE before_update (x INTEGER)")
            .execute(&pool)
            .await
            .unwrap();
        // What a newer version does: back up, then migrate past this one.
        let backup = backup_path(&path, latest);
        sqlx::query("VACUUM INTO ?")
            .bind(backup.to_string_lossy().into_owned())
            .execute(&pool)
            .await
            .unwrap();
        newer_migration(&pool, latest + 1).await;
        pool.close().await;

        let pool = open(&path).await.unwrap();
        let tables: Vec<String> =
            sqlx::query_scalar("SELECT name FROM sqlite_master WHERE name = 'before_update'")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(tables, ["before_update"]);
        assert_eq!(applied(&pool).await.into_iter().max(), Some(latest));
        assert!(!backup.exists(), "a backup is only restored once");
    }

    #[tokio::test]
    async fn a_database_from_a_windows_build_with_crlf_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cabinet.db");
        let pool = open(&path).await.unwrap();
        for m in MIGRATOR.iter() {
            sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
                .bind(crlf_checksum(m.sql.as_str()))
                .bind(m.version)
                .execute(&pool)
                .await
                .unwrap();
        }
        assert!(MIGRATOR.run(&pool).await.is_err());
        pool.close().await;
        let pool = open(&path).await.unwrap();

        // One that was really changed is still refused.
        sqlx::query("UPDATE _sqlx_migrations SET checksum = x'00' WHERE version = 1")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        assert!(open(&path).await.is_err());
    }

    #[tokio::test]
    async fn a_newer_database_without_a_recent_backup_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cabinet.db");
        let pool = open(&path).await.unwrap();
        let latest = latest_migration();
        // A backup from long ago.
        std::fs::write(
            dir.path()
                .join(format!("cabinet.db.20200101T000000Z.m{latest:04}.bak")),
            "",
        )
        .unwrap();
        newer_migration(&pool, latest + 1).await;
        pool.close().await;

        let err = open(&path).await.unwrap_err();
        assert!(
            matches!(err, DbError::Newer(ref m) if m.contains("20200101T000000Z")),
            "{err}"
        );
    }

    #[test]
    fn keeps_the_newest_backups() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cabinet.db");
        for name in [
            "cabinet.db.20260101T000000Z.bak",
            "cabinet.db.20260201T000000Z.m0020.bak",
            "cabinet.db.20260301T000000Z.m0024.bak",
            "cabinet.db.20260401T000000Z.m0026.bak",
            "other.db.20260101T000000Z.bak",
        ] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        prune_backups(&path);
        let left: Vec<Option<i64>> = backups(&path).iter().map(|b| b.migration).collect();
        assert_eq!(left, [Some(20), Some(24), Some(26)]);
        assert!(dir.path().join("other.db.20260101T000000Z.bak").exists());
    }

    async fn newer_migration(pool: &SqlitePool, version: i64) {
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (?, 'from a newer version', 1, x'00', 0)",
        )
        .bind(version)
        .execute(pool)
        .await
        .unwrap();
    }

    fn backup_count(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().extension() == Some("bak".as_ref()))
            .count()
    }
}
