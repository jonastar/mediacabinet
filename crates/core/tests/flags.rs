//! Reporting problems: flags collect reports per item, show on the item, and
//! close when an admin resolves or dismisses them.

use cabinet_core::catalog;
use cabinet_core::flags::{self, FlagReason, FlagState, NewReport};
use cabinet_core::wanted::WantedError;
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO app_user (id, name, role) VALUES (1, 'admin', 'admin'), (2, 'robin', 'user'), (3, 'sam', 'guest');
         INSERT INTO library (id, name, kind) VALUES (1, 'TV', 'tv'), (2, 'Movies', 'movies');
         INSERT INTO library_root (id, library_id, path, layout_top, layout_file) VALUES
             (1, 1, '/tv', '{series}/{filename}', ''),
             (2, 2, '/movies/', '{title}/{filename}', '');
         INSERT INTO item (id, kind, title, library_id) VALUES (1, 'series', 'Show', 1);
         INSERT INTO series (item_id) VALUES (1);
         INSERT INTO item (id, parent_id, library_id, kind, title) VALUES
             (2, 1, 1, 'episode', 'Pilot'), (3, 1, 1, 'episode', 'Second');
         INSERT INTO item (id, kind, title, year, library_id) VALUES (4, 'movie', 'Film', 2016, 2);
         INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime, status) VALUES
             (1, 1, 1, 'Show/pilot.mkv', 1, 1, 'present'),
             (2, 2, 2, 'Film/film.mkv', 1, 1, 'present');
         INSERT INTO file_link (file_id, item_id, library_id, confidence, source)
             VALUES (1, 2, 1, 1, 'user'), (2, 4, 2, 1, 'user');",
    )
    .execute(&pool)
    .await
    .unwrap();
    (dir, pool)
}

fn report(reason: FlagReason) -> NewReport {
    NewReport {
        reason,
        note: None,
        file_id: None,
        position_seconds: None,
    }
}

async fn event_types(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT type FROM event WHERE type LIKE 'flag.%' ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn reports_on_one_item_share_a_flag() {
    let (_dir, pool) = db().await;
    let first = flags::report(
        &pool,
        4,
        Some(2),
        "Living room TV",
        &NewReport {
            reason: FlagReason::WontPlay,
            note: Some("  Freezes at the same spot.  ".into()),
            file_id: Some(2),
            position_seconds: Some(2480.5),
        },
    )
    .await
    .unwrap();
    assert_eq!(first.reports, 1);
    assert!(first.mine);

    let second = flags::report(&pool, 4, Some(3), "Firefox", &report(FlagReason::AudioSubs))
        .await
        .unwrap();
    assert_eq!(second.flag_id, first.flag_id);
    assert_eq!(second.reports, 2);
    assert_eq!(
        second.reasons,
        [FlagReason::AudioSubs, FlagReason::WontPlay],
        "latest reason first"
    );
    assert_eq!(event_types(&pool).await, ["flag.created", "flag.reported"]);

    // The movie's page shows it, and whether the viewer reported it.
    let movie = catalog::movies::movie_detail(&pool, 4, Some(1))
        .await
        .unwrap();
    let problem = movie.problem.unwrap();
    assert_eq!(problem.reports, 2);
    assert!(!problem.mine);

    let open = flags::list(&pool, FlagState::Open).await.unwrap();
    assert_eq!(open.len(), 1);
    let flag = &open[0];
    assert_eq!((flag.item_id, flag.title.as_str()), (4, "Film"));
    assert_eq!(flag.library_name.as_deref(), Some("Movies"));
    assert_eq!(flag.reports.len(), 2);
    let robin = &flag.reports[1];
    assert_eq!(robin.user.as_deref(), Some("robin"));
    assert_eq!(robin.note.as_deref(), Some("Freezes at the same spot."));
    assert_eq!(robin.app, "Living room TV");
    assert_eq!(robin.position_seconds, Some(2480.5));
    assert_eq!(robin.file_path.as_deref(), Some("/movies/Film/film.mkv"));
}

#[tokio::test]
async fn episodes_carry_their_own_flags() {
    let (_dir, pool) = db().await;
    flags::report(&pool, 2, Some(2), "web", &report(FlagReason::WrongMatch))
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let problems = flags::for_episodes(&mut conn, 1, Some(2)).await.unwrap();
    assert_eq!(problems.len(), 1);
    assert!(problems[&2].mine);
    assert_eq!(problems[&2].reasons, [FlagReason::WrongMatch]);

    let open = flags::list(&pool, FlagState::Open).await.unwrap();
    assert_eq!(open[0].series_title.as_deref(), Some("Show"));
    assert_eq!(flags::open_count(&mut conn).await.unwrap(), 1);
}

#[tokio::test]
async fn closing_a_flag_clears_the_notice_and_a_new_report_opens_another() {
    let (_dir, pool) = db().await;
    let first = flags::report(&pool, 4, Some(2), "web", &report(FlagReason::WontPlay))
        .await
        .unwrap();
    flags::close(
        &pool,
        first.flag_id,
        FlagState::Resolved,
        Some("Replaced the file"),
        Some(1),
    )
    .await
    .unwrap();
    let movie = catalog::movies::movie_detail(&pool, 4, Some(2))
        .await
        .unwrap();
    assert!(movie.problem.is_none());

    let resolved = flags::list(&pool, FlagState::Resolved).await.unwrap();
    assert_eq!(resolved[0].closed_by.as_deref(), Some("admin"));
    assert_eq!(resolved[0].close_note.as_deref(), Some("Replaced the file"));

    // Closing twice, or "closing" to open, is refused.
    assert!(matches!(
        flags::close(&pool, first.flag_id, FlagState::Dismissed, None, Some(1)).await,
        Err(WantedError::Invalid(_))
    ));
    assert!(matches!(
        flags::close(&pool, first.flag_id, FlagState::Open, None, Some(1)).await,
        Err(WantedError::Invalid(_))
    ));

    let again = flags::report(&pool, 4, Some(2), "web", &report(FlagReason::WontPlay))
        .await
        .unwrap();
    assert_ne!(again.flag_id, first.flag_id);
    flags::close(&pool, again.flag_id, FlagState::Dismissed, None, None)
        .await
        .unwrap();
    assert_eq!(
        event_types(&pool).await,
        [
            "flag.created",
            "flag.resolved",
            "flag.created",
            "flag.dismissed"
        ]
    );
}

#[tokio::test]
async fn bad_reports_are_refused() {
    let (_dir, pool) = db().await;
    let refused =
        |r: Result<flags::Problem, WantedError>| matches!(r, Err(WantedError::Invalid(_)));
    // A series isn't something you watch.
    assert!(refused(
        flags::report(&pool, 1, Some(2), "web", &report(FlagReason::Other)).await
    ));
    // A file that isn't the item's.
    let mut other_file = report(FlagReason::WontPlay);
    other_file.file_id = Some(1);
    assert!(refused(
        flags::report(&pool, 4, Some(2), "web", &other_file).await
    ));
    let mut negative = report(FlagReason::WontPlay);
    negative.position_seconds = Some(-1.0);
    assert!(refused(
        flags::report(&pool, 4, Some(2), "web", &negative).await
    ));
    let mut long = report(FlagReason::Other);
    long.note = Some("x".repeat(2001));
    assert!(refused(
        flags::report(&pool, 4, Some(2), "web", &long).await
    ));
    assert!(matches!(
        flags::report(&pool, 99, Some(2), "web", &report(FlagReason::Other)).await,
        Err(WantedError::NotFound)
    ));
    assert!(event_types(&pool).await.is_empty());
}

#[tokio::test]
async fn reports_outlive_their_reporter() {
    let (_dir, pool) = db().await;
    flags::report(&pool, 4, Some(3), "web", &report(FlagReason::WontPlay))
        .await
        .unwrap();
    sqlx::query("DELETE FROM app_user WHERE id = 3")
        .execute(&pool)
        .await
        .unwrap();
    let open = flags::list(&pool, FlagState::Open).await.unwrap();
    assert_eq!(open[0].reports.len(), 1);
    assert_eq!(open[0].reports[0].user, None);
}
