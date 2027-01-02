//! The activity log: audiences, library additions from the outbox, play sessions.

use cabinet_core::activity::{self, ActivityFilter, NewEntry, Viewer, library, sessions};
use cabinet_core::{events, watch};
use serde_json::json;
use sqlx::SqlitePool;
use tempfile::TempDir;

/// An admin (1) and two users (2, 3); a series (1) with episodes 2–4 and a movie
/// (5) with a 6000-second file.
async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO app_user (id, name, role) VALUES (1, 'admin', 'admin'), (2, 'kim', 'user'), (3, 'lee', 'user');
         INSERT INTO library (id, name, kind) VALUES (1, 'Films', 'movies'), (2, 'TV', 'tv');
         INSERT INTO item (id, kind, title, library_id) VALUES (1, 'series', 'Show', 2), (5, 'movie', 'Film', 1);
         INSERT INTO series (item_id) VALUES (1);
         INSERT INTO item (id, parent_id, library_id, kind, title) VALUES
             (2, 1, 2, 'episode', 'one'), (3, 1, 2, 'episode', 'two'), (4, 1, 2, 'episode', 'three');
         INSERT INTO library_root (id, library_id, path, layout_top, layout_file) VALUES (1, 1, '/m', '{movie}/{filename}', '');
         INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime, duration_seconds)
             VALUES (1, 1, 1, 'Film/film.mkv', 1, 1, 6000);
         INSERT INTO file_link (file_id, item_id, library_id, confidence, source) VALUES (1, 5, 1, 1, 'user');",
    )
    .execute(&pool)
    .await
    .unwrap();
    (dir, pool)
}

fn viewer(user: i64) -> Viewer {
    Viewer {
        user,
        admin: user == 1,
    }
}

/// The kinds the user sees, newest first.
async fn seen(pool: &SqlitePool, user: i64) -> Vec<String> {
    activity::list(pool, viewer(user), &ActivityFilter::default())
        .await
        .unwrap()
        .entries
        .into_iter()
        .map(|e| e.kind)
        .collect()
}

async fn write(pool: &SqlitePool, entry: NewEntry) {
    let mut tx = pool.begin().await.unwrap();
    activity::record(&mut tx, &entry).await.unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn each_viewer_sees_their_audience() {
    let (_dir, pool) = db().await;
    write(
        &pool,
        NewEntry::admins(activity::LOGIN_FAILED, 10, None, json!({})),
    )
    .await;
    let mut about_kim = NewEntry::admins(activity::WATCHED, 20, Some(2), json!({}));
    about_kim.subject = Some(2);
    about_kim.audience = activity::Audience::Subject;
    write(&pool, about_kim.clone()).await;
    about_kim.at = 30;
    about_kim.kind = activity::STOPPED_WATCHING;
    about_kim.audience = activity::Audience::Everyone;
    write(&pool, about_kim).await;

    assert_eq!(
        seen(&pool, 1).await,
        ["stopped_watching", "watched", "login_failed"]
    );
    assert_eq!(seen(&pool, 2).await, ["stopped_watching", "watched"]);
    assert_eq!(seen(&pool, 3).await, ["stopped_watching"]);
}

#[tokio::test]
async fn pages_follow_the_cursor() {
    let (_dir, pool) = db().await;
    for at in [5, 5, 6, 7] {
        write(
            &pool,
            NewEntry::admins(activity::LOGIN, at, None, json!({})),
        )
        .await;
    }
    let mut filter = ActivityFilter {
        limit: Some(3),
        ..Default::default()
    };
    let first = activity::list(&pool, viewer(1), &filter).await.unwrap();
    assert_eq!(first.entries.len(), 3);
    filter.before = first.next.clone();
    let second = activity::list(&pool, viewer(1), &filter).await.unwrap();
    assert_eq!(second.entries.len(), 1);
    assert_eq!(second.next, None);
    let ids: Vec<i64> = first
        .entries
        .iter()
        .chain(&second.entries)
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [4, 3, 2, 1]);
}

async fn link(pool: &SqlitePool, item: i64, file: i64, at: i64) {
    let mut tx = pool.begin().await.unwrap();
    let id = events::emit(
        &mut tx,
        events::LINK_CREATED,
        json!({ "file_id": file, "item_id": item }),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE event SET created_at = ? WHERE id = ?")
        .bind(at)
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

async fn additions(pool: &SqlitePool) -> Vec<(Option<i64>, serde_json::Value)> {
    activity::list(pool, viewer(3), &ActivityFilter::default())
        .await
        .unwrap()
        .entries
        .into_iter()
        .filter(|e| e.kind == activity::ITEMS_ADDED)
        .map(|e| (e.item.map(|i| i.id), e.payload))
        .collect()
}

#[tokio::test]
async fn additions_are_grouped_per_series_and_only_first_links_count() {
    let (_dir, pool) = db().await;
    link(&pool, 2, 10, 1000).await;
    link(&pool, 3, 11, 1000).await;
    link(&pool, 5, 1, 1000).await;
    library::sync(&pool).await.unwrap();
    assert_eq!(
        additions(&pool).await,
        [
            (Some(5), json!({ "items": [5], "new_series": false })),
            (Some(1), json!({ "items": [2, 3], "new_series": true })),
        ]
    );

    // A second file for an episode isn't news; a new one soon after joins the entry.
    link(&pool, 2, 12, 1100).await;
    link(&pool, 4, 13, 1200).await;
    library::sync(&pool).await.unwrap();
    let after = additions(&pool).await;
    assert_eq!(after.len(), 2);
    assert_eq!(
        after[0],
        (Some(1), json!({ "items": [2, 3, 4], "new_series": true }))
    );

    // Episode filter: the series' entry that includes it.
    let for_episode = activity::list(
        &pool,
        viewer(3),
        &ActivityFilter {
            item_id: Some(4),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(for_episode.entries.len(), 1);
}

#[tokio::test]
async fn later_additions_get_their_own_entry() {
    let (_dir, pool) = db().await;
    link(&pool, 2, 10, 1000).await;
    library::sync(&pool).await.unwrap();
    link(&pool, 3, 11, 1000 + library::GROUP_WINDOW + 1).await;
    library::sync(&pool).await.unwrap();
    assert_eq!(
        additions(&pool).await,
        [
            (Some(1), json!({ "items": [3], "new_series": false })),
            (Some(1), json!({ "items": [2], "new_series": true })),
        ]
    );
}

async fn play(pool: &SqlitePool, user: i64, from: f64, to: f64, start: i64) {
    let mut position = from;
    let mut now = start;
    while position <= to {
        watch::report_progress(pool, user, 5, position, None, None, now)
            .await
            .unwrap();
        position += 60.0;
        now += 60;
    }
}

#[tokio::test]
async fn short_sessions_leave_no_trace() {
    let (_dir, pool) = db().await;
    // Kim played 20 seconds, then paused for a minute; lee played 30.
    for (user, at, position, paused) in [
        (2, 1000, 0.0, false),
        (2, 1020, 20.0, true),
        (2, 1080, 20.0, true),
        (3, 1000, 0.0, false),
        (3, 1030, 30.0, true),
    ] {
        watch::report_progress(&pool, user, 5, position, None, Some(paused), at)
            .await
            .unwrap();
    }
    sessions::end_quiet(&pool, 1080 + sessions::QUIET_AFTER + 1)
        .await
        .unwrap();
    assert_eq!(seen(&pool, 2).await, ["stopped_watching"]);
    let page = activity::list(&pool, viewer(1), &ActivityFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].subject.as_ref().unwrap().id, 3);
}

#[tokio::test]
async fn stopping_partway_and_finishing() {
    let (_dir, pool) = db().await;
    play(&pool, 2, 0.0, 600.0, 1000).await;
    // Not ended yet: still playing as far as anyone knows.
    assert_eq!(seen(&pool, 3).await, Vec::<String>::new());
    sessions::end_quiet(&pool, 1600 + sessions::QUIET_AFTER + 1)
        .await
        .unwrap();
    assert_eq!(seen(&pool, 3).await, ["stopped_watching"]);

    // The next day: picks up, finishes (90% of 6000 s) and watches the credits.
    play(&pool, 2, 600.0, 5700.0, 100_000).await;
    let page = activity::list(&pool, viewer(3), &ActivityFilter::default())
        .await
        .unwrap();
    let kinds: Vec<&str> = page.entries.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["watched", "stopped_watching"]);
    let watched = &page.entries[0];
    assert_eq!(watched.payload["position_start"], json!(600.0));
    assert_eq!(watched.payload["duration_seconds"], json!(6000.0));
    assert_eq!(watched.actor.as_ref().unwrap().name, "kim");
    assert_eq!(watched.item.as_ref().unwrap().title, "Film");
}

#[tokio::test]
async fn closing_the_player_ends_the_session_at_once() {
    let (_dir, pool) = db().await;
    play(&pool, 2, 0.0, 60.0, 1000).await;
    sessions::stop(&pool, 2, 5).await.unwrap();
    assert_eq!(seen(&pool, 3).await, ["stopped_watching"]);

    // Opened again right away: a new session, too short for an entry.
    play(&pool, 2, 60.0, 60.0, 1070).await;
    sessions::stop(&pool, 2, 5).await.unwrap();
    assert_eq!(seen(&pool, 3).await, ["stopped_watching"]);

    // Closed during the credits: it already ended, as watched.
    play(&pool, 2, 5400.0, 5460.0, 2000).await;
    sessions::stop(&pool, 2, 5).await.unwrap();
    assert_eq!(seen(&pool, 3).await, ["watched", "stopped_watching"]);
}

#[tokio::test]
async fn incognito_hides_from_others_but_not_admins_and_sticks_to_the_session() {
    let (_dir, pool) = db().await;
    cabinet_core::accounts::set_incognito(&pool, 2, true)
        .await
        .unwrap();
    play(&pool, 2, 0.0, 600.0, 1000).await;
    // Turning it off before the session ends doesn't expose it.
    cabinet_core::accounts::set_incognito(&pool, 2, false)
        .await
        .unwrap();
    sessions::end_quiet(&pool, 1_000_000).await.unwrap();
    assert_eq!(seen(&pool, 3).await, Vec::<String>::new());
    assert_eq!(seen(&pool, 2).await, ["stopped_watching"]);
    assert_eq!(seen(&pool, 1).await, ["stopped_watching"]);
}

#[tokio::test]
async fn clearing_and_removing_users() {
    let (_dir, pool) = db().await;
    play(&pool, 2, 0.0, 600.0, 1000).await;
    play(&pool, 3, 0.0, 600.0, 1000).await;
    sessions::end_quiet(&pool, 1_000_000).await.unwrap();
    write(
        &pool,
        NewEntry::admins(activity::USER_CREATED, 50, Some(2), json!({})),
    )
    .await;

    assert_eq!(activity::clear_watch(&pool, 2).await.unwrap(), 1);
    assert_eq!(seen(&pool, 1).await, ["stopped_watching", "user_created"]);

    // What's about lee goes with lee; kim acted in what stays.
    sqlx::query("DELETE FROM app_user WHERE id = 3")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM app_user WHERE id = 2")
        .execute(&pool)
        .await
        .unwrap();
    let page = activity::list(&pool, viewer(1), &ActivityFilter::default())
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert!(page.entries[0].actor.is_none());
}

#[tokio::test]
async fn pruning_keeps_additions_longer_than_watching() {
    let (_dir, pool) = db().await;
    let day = 86400;
    let mut watched = NewEntry::admins(activity::WATCHED, 0, None, json!({}));
    watched.subject = Some(2);
    write(&pool, watched).await;
    write(
        &pool,
        NewEntry::admins(activity::CONFIG_CHANGED, 0, None, json!({})),
    )
    .await;
    assert_eq!(activity::prune(&pool, 100 * day).await.unwrap(), 1);
    assert_eq!(activity::prune(&pool, 400 * day).await.unwrap(), 1);
}

#[tokio::test]
async fn stats_add_up_recent_watching() {
    let (_dir, pool) = db().await;
    let now = 100 * 86400;
    sqlx::query("INSERT INTO app_user (id, name, role) VALUES (4, 'max', 'user')")
        .execute(&pool)
        .await
        .unwrap();
    // User, item, days ago, seconds from start to last report, positions and finished.
    for (user, item, days, lasted, from, to, finished) in [
        // Two episodes of one series.
        (2, 2, 1, 1200, 0.0, 1200.0, true),
        (2, 3, 2, 1200, 0.0, 1200.0, true),
        // Paused for a while: only what was played.
        (3, 5, 3, 7200, 600.0, 3600.0, false),
        // Skipped ahead: no longer than it was open.
        (3, 5, 4, 600, 0.0, 5000.0, false),
        // Only sampled.
        (4, 5, 5, 20, 0.0, 20.0, false),
        // Too long ago.
        (1, 4, 31, 1200, 0.0, 1200.0, true),
    ] {
        let end = now - days * 86400;
        sqlx::query(
            "INSERT INTO play_session (user_id, item_id, started_at, last_report_at, ended_at,
                 position_start, position_end, finished, incognito)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0)",
        )
        .bind(user)
        .bind(item)
        .bind(end - lasted)
        .bind(end)
        .bind(end)
        .bind(from)
        .bind(to)
        .bind(finished)
        .execute(&pool)
        .await
        .unwrap();
    }
    let stats = sessions::stats(&pool, 30, now).await.unwrap();
    assert_eq!((stats.days, stats.users, stats.titles), (30, 2, 2));
    assert_eq!(stats.watched_seconds, 1200 + 1200 + 3000 + 600);

    let day = sessions::stats(&pool, 1, now).await.unwrap();
    assert_eq!((day.users, day.titles, day.watched_seconds), (1, 1, 1200));
}

#[tokio::test]
async fn watch_time_leaves_out_pauses() {
    let (_dir, pool) = db().await;
    let reports = |user: i64, reports: Vec<(i64, f64, Option<bool>)>| {
        let pool = pool.clone();
        async move {
            for (at, position, paused) in reports {
                watch::report_progress(&pool, user, 5, position, None, paused, 1000 + at)
                    .await
                    .unwrap();
            }
            let day = 1000 + 86400;
            let (seconds, sessions): (i64, i64) = (
                sessions::stats(&pool, 1, day)
                    .await
                    .unwrap()
                    .watched_seconds,
                sqlx::query_scalar("SELECT count(*) FROM play_session WHERE user_id = ?")
                    .bind(user)
                    .fetch_one(&pool)
                    .await
                    .unwrap(),
            );
            sqlx::query("DELETE FROM play_session")
                .execute(&pool)
                .await
                .unwrap();
            (seconds, sessions)
        }
    };
    let (on, off) = (Some(false), Some(true));

    // 100 s played, 400 s paused, a skip ahead and 60 s more, then back and 60 s.
    let watched = vec![
        (0, 0.0, on),
        (100, 100.0, off),
        (200, 100.0, off),
        (500, 100.0, on),
        (560, 2000.0, on),
        (620, 50.0, on),
    ];
    assert_eq!(reports(2, watched).await, (220, 1));

    // Closed, and opened again within the same session.
    let closed = vec![
        (0, 0.0, on),
        (100, 100.0, off),
        (400, 100.0, on),
        (460, 160.0, on),
    ];
    assert_eq!(reports(2, closed).await, (160, 1));

    // Gone without a word, and back some minutes later.
    let lost = vec![
        (0, 0.0, on),
        (60, 60.0, on),
        (400, 60.0, on),
        (460, 120.0, on),
    ];
    assert_eq!(reports(2, lost).await, (120, 1));

    // A player that doesn't say: not moving is paused.
    let silent = vec![
        (0, 0.0, None),
        (100, 100.0, None),
        (200, 100.0, None),
        (300, 100.0, None),
        (400, 200.0, None),
    ];
    assert_eq!(reports(2, silent).await, (200, 1));

    // Long credits count, and are still the one session.
    let credits = (0..=15).map(|n| (n * 60, 5340.0 + n as f64 * 60.0, on));
    assert_eq!(reports(2, credits.collect()).await, (900, 1));
    assert_eq!(seen(&pool, 1).await, ["watched"]);
}
