//! Progress reports, played thresholds, play counts and marking played.

use cabinet_core::catalog;
use cabinet_core::watch::{self, Scope, WatchError};
use sqlx::SqlitePool;
use tempfile::TempDir;

/// A series (1) with episodes 2–4 in a season of its ordering (episode 4 in
/// season 2), a movie (5) with a 100-second file, and a user (1).
async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO app_user (id, name, role) VALUES (1, 'jo', 'admin');
         INSERT INTO library (id, name, kind) VALUES (1, 'Films', 'movies'), (2, 'TV', 'tv');
         INSERT INTO item (id, kind, title, library_id) VALUES (1, 'series', 'Show', 2), (5, 'movie', 'Film', 1);
         INSERT INTO series (item_id) VALUES (1);
         INSERT INTO item (id, parent_id, library_id, kind, title) VALUES
             (2, 1, 2, 'episode', 'one'), (3, 1, 2, 'episode', 'two'), (4, 1, 2, 'episode', 'three');
         INSERT INTO ordering (id, series_id, name, kind, source, is_default) VALUES (1, 1, 'Aired', 'aired', 'tmdb', 1);
         INSERT INTO ordering_season (id, ordering_id, number) VALUES (1, 1, 1), (2, 1, 2);
         INSERT INTO ordering_entry (ordering_id, position, item_id, ordering_season_id, episode_number)
             VALUES (1, 1, 2, 1, 1), (1, 2, 3, 1, 2), (1, 3, 4, 2, 1);
         INSERT INTO library_root (id, library_id, path, layout_top, layout_file) VALUES (1, 1, '/m', '{movie}/{filename}', '');
         INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime, duration_seconds)
             VALUES (1, 1, 1, 'Film/film.mkv', 1, 1, 100);
         INSERT INTO file_link (file_id, item_id, library_id, confidence, source) VALUES (1, 5, 1, 1, 'user');",
    )
    .execute(&pool)
    .await
    .unwrap();
    (dir, pool)
}

#[tokio::test]
async fn progress_resumes_and_finishes_once() {
    let (_dir, pool) = db().await;
    let w = watch::report_progress(&pool, 1, 5, 10.0, None, None, 100)
        .await
        .unwrap();
    assert_eq!(
        (w.position_seconds, w.last_played_at),
        (0.0, Some(100)),
        "too early to resume"
    );
    let w = watch::report_progress(&pool, 1, 5, 45.0, None, None, 101)
        .await
        .unwrap();
    assert_eq!((w.position_seconds, w.played), (45.0, false));

    // 90 of the file's 100 seconds.
    let w = watch::report_progress(&pool, 1, 5, 90.0, None, None, 102)
        .await
        .unwrap();
    assert_eq!((w.position_seconds, w.played, w.play_count), (0.0, true, 1));
    let w = watch::report_progress(&pool, 1, 5, 98.0, None, None, 103)
        .await
        .unwrap();
    assert_eq!(w.play_count, 1, "the credits don't count again");

    // Watching again counts again.
    watch::report_progress(&pool, 1, 5, 40.0, None, None, 200)
        .await
        .unwrap();
    let w = watch::report_progress(&pool, 1, 5, 95.0, None, None, 201)
        .await
        .unwrap();
    assert_eq!((w.play_count, w.played), (2, true));

    // The player's duration wins; without one, an episode never finishes.
    let w = watch::report_progress(&pool, 1, 2, 500.0, Some(1000.0), None, 300)
        .await
        .unwrap();
    assert!(!w.played);
    let w = watch::report_progress(&pool, 1, 2, 5000.0, None, None, 300)
        .await
        .unwrap();
    assert!(!w.played);

    assert!(matches!(
        watch::report_progress(&pool, 1, 1, 50.0, None, None, 1).await,
        Err(WatchError::Invalid(_))
    ));
    assert!(
        watch::report_progress(&pool, 1, 5, -1.0, None, None, 1)
            .await
            .is_err()
    );
    assert!(matches!(
        watch::report_progress(&pool, 1, 99, 1.0, None, None, 1).await,
        Err(WatchError::NotFound)
    ));
}

#[tokio::test]
async fn marking_played() {
    let (_dir, pool) = db().await;
    watch::report_progress(&pool, 1, 2, 300.0, Some(1000.0), None, 50)
        .await
        .unwrap();
    assert_eq!(
        watch::set_played(&pool, 1, 1, Scope::Season(1), true, 100)
            .await
            .unwrap(),
        2,
        "season 1"
    );
    assert!(
        !watch::get(&pool, 1, 4).await.unwrap().played,
        "season 2 untouched"
    );
    let w = watch::get(&pool, 1, 2).await.unwrap();
    assert_eq!(
        (w.played, w.position_seconds, w.play_count, w.last_played_at),
        (true, 0.0, 1, Some(50))
    );

    assert_eq!(
        watch::set_played(&pool, 1, 1, Scope::All, true, 100)
            .await
            .unwrap(),
        1,
        "only the rest"
    );
    assert_eq!(
        watch::set_played(&pool, 1, 1, Scope::All, false, 100)
            .await
            .unwrap(),
        3
    );
    let w = watch::get(&pool, 1, 3).await.unwrap();
    assert_eq!((w.played, w.play_count), (false, 1), "the count is history");

    assert!(
        watch::set_played(&pool, 1, 1, Scope::Season(99), true, 1)
            .await
            .is_err()
    );
    assert!(
        watch::set_played(&pool, 1, 5, Scope::Season(1), true, 1)
            .await
            .is_err()
    );
    assert_eq!(
        watch::set_played(&pool, 1, 5, Scope::All, true, 1)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn only_files_an_item_plays_are_served() {
    use cabinet_core::playback::is_playable;

    let (_dir, pool) = db().await;
    sqlx::raw_sql(
        "INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime)
             VALUES (2, 1, 1, 'unknown.mkv', 1, 1);",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(is_playable(&pool, 1).await.unwrap());
    assert!(!is_playable(&pool, 2).await.unwrap(), "waiting for review");
    assert!(!is_playable(&pool, 3).await.unwrap());
    for hide in [
        "UPDATE library_root SET offline_since = 1",
        "UPDATE library_root SET offline_since = NULL; UPDATE media_file SET status = 'missing'",
    ] {
        sqlx::raw_sql(hide).execute(&pool).await.unwrap();
        assert!(!is_playable(&pool, 1).await.unwrap(), "{hide}");
    }
}

#[tokio::test]
async fn started_movies_and_videos_are_in_keep_watching() {
    let (_dir, pool) = db().await;
    sqlx::raw_sql(
        "INSERT INTO library (id, name, kind) VALUES (3, 'Clips', 'folders');
         INSERT INTO item (id, kind, title, library_id) VALUES (6, 'movie', 'Clip', 3);
         INSERT INTO library_root (id, library_id, path, layout_top, layout_file) VALUES
             (2, 2, '/tv', '{show}/{filename}', ''), (3, 3, '/c', '{video}', '');
         INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime, duration_seconds) VALUES
             (2, 2, 2, 'Show/one.mkv', 1, 1, 100), (3, 3, 3, 'clip.mkv', 1, 1, 100);
         INSERT INTO file_link (file_id, item_id, library_id, confidence, source) VALUES
             (2, 2, 2, 1, 'user'), (3, 6, 3, 1, 'user');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let keep = async || {
        let home = catalog::home(&pool, Some(1), 200).await.unwrap();
        let ids: Vec<i64> = home.keep_watching.iter().map(|c| c.item_id).collect();
        assert_eq!(home.hero.map(|c| c.item_id), ids.first().copied());
        ids
    };
    let report = async |item, position, now| {
        watch::report_progress(&pool, 1, item, position, None, None, now)
            .await
            .unwrap();
    };
    assert!(keep().await.is_empty());

    // Too early to resume.
    report(5, 10.0, 100).await;
    assert!(keep().await.is_empty());

    // Mixed with series, the last watched first.
    report(5, 45.0, 101).await;
    report(2, 45.0, 102).await;
    report(6, 45.0, 103).await;
    assert_eq!(keep().await, [6, 2, 5]);
    let home = catalog::home(&pool, Some(1), 200).await.unwrap();
    let film = &home.keep_watching[2];
    assert_eq!(
        (film.title.as_str(), film.position_seconds, film.library_id),
        ("Film", 45.0, 1)
    );
    assert!(film.series_id.is_none() && film.episode.is_none());

    // Someone else's are their own.
    let other = catalog::home(&pool, Some(2), 200).await.unwrap();
    assert!(other.keep_watching.is_empty());

    // Finished, or without its file, there's nothing to carry on with.
    report(5, 95.0, 104).await;
    assert_eq!(keep().await, [6, 2]);
    sqlx::query("UPDATE media_file SET status = 'missing' WHERE id = 3")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(keep().await, [2]);
}
