//! The derived views (presence, release, monitoring, wanted), wanted events, the
//! wanted list, the calendar and custom status.

use cabinet_core::catalog::{self, AcquisitionPhase};
use cabinet_core::wanted::{self, MonitorMode, StatusUpdate, WantedFilter};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    (dir, pool)
}

async fn exec(pool: &SqlitePool, sql: &'static str) {
    sqlx::raw_sql(sql).execute(pool).await.unwrap();
}

/// Presence, monitored and the wanted reason.
async fn state(pool: &SqlitePool, item: i64) -> (String, bool, Option<String>) {
    sqlx::query_as(
        "SELECT st.presence, st.monitored, w.reason FROM item_state st
         LEFT JOIN item_wanted w ON w.item_id = st.item_id WHERE st.item_id = ?",
    )
    .bind(item)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Sets the series' mode, which sets its episodes, without wanted events.
async fn mode(pool: &SqlitePool, series: i64, mode: MonitorMode) {
    let mut conn = pool.acquire().await.unwrap();
    wanted::set_series_mode(&mut conn, series, mode)
        .await
        .unwrap();
}

async fn monitored(pool: &SqlitePool, item: i64) -> bool {
    sqlx::query_scalar("SELECT monitored FROM item_state WHERE item_id = ?")
        .bind(item)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A series (1) with episodes 2–7, one root, and files for some of them.
async fn library(pool: &SqlitePool) {
    exec(
        pool,
        "INSERT INTO library (id, name, kind) VALUES (1, 'TV', 'tv');
         INSERT INTO library_root (id, library_id, path, layout_top, layout_file) VALUES (1, 1, '/tv', '{series}/{filename}', '');
         INSERT INTO item (id, kind, title, library_id) VALUES (1, 'series', 'Show', 1);
         INSERT INTO series (item_id) VALUES (1);
         INSERT INTO item (id, parent_id, library_id, kind, title, airs_at) VALUES
             (2, 1, 1, 'episode', 'present', 1000),
             (3, 1, 1, 'episode', 'missing', 1000),
             (4, 1, 1, 'episode', 'never had a file', 1000),
             (5, 1, 1, 'episode', 'airs next year', unixepoch() + 365 * 86400),
             (6, 1, 1, 'episode', 'no date', NULL),
             (7, 1, 1, 'episode', 'removed file', 1000);
         INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime, status) VALUES
             (1, 1, 1, 'Show/a.mkv', 1, 1, 'present'),
             (2, 1, 1, 'Show/b.mkv', 1, 1, 'missing'),
             (3, 1, 1, 'Show/c.mkv', 1, 1, 'removed');
         INSERT INTO file_link (file_id, item_id, library_id, confidence, source)
             VALUES (1, 2, 1, 1, 'user'), (2, 3, 1, 1, 'user'), (3, 7, 1, 1, 'user');
         INSERT INTO media_stream (file_id, stream_index, kind, height) VALUES (1, 0, 'video', 720);",
    )
    .await;
}

#[tokio::test]
async fn presence_and_release_follow_the_spec() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    let expected = [
        (2, "present", "released"),
        (3, "offline", "released"),
        (4, "absent", "released"),
        (5, "absent", "upcoming"),
        (6, "absent", "unannounced"),
        // Deleted on purpose through the app: absent, not offline.
        (7, "absent", "released"),
    ];
    for (item, presence, release) in expected {
        let got: (String, String) =
            sqlx::query_as("SELECT presence, release FROM item_state WHERE item_id = ?")
                .bind(item)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(got, (presence.into(), release.into()), "item {item}");
    }

    // An early release: a file for an episode that hasn't aired is both.
    exec(
        &pool,
        "INSERT INTO file_link (file_id, item_id, library_id, confidence, source) VALUES (1, 5, 1, 1, 'user')",
    )
    .await;
    let early: (String, String) =
        sqlx::query_as("SELECT presence, release FROM item_state WHERE item_id = 5")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(early, ("present".into(), "upcoming".into()));
}

#[tokio::test]
async fn offline_is_wanted_whatever_the_date() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::All).await;
    // Had a file before its date (an early release), and lost it.
    exec(
        &pool,
        "UPDATE item SET airs_at = unixepoch() + 86400 WHERE id = 3",
    )
    .await;
    assert_eq!(state(&pool, 3).await.2.as_deref(), Some("offline"));
}

#[tokio::test]
async fn monitoring_is_per_episode_and_wanted_needs_it() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    assert_eq!(
        state(&pool, 4).await,
        ("absent".into(), false, None),
        "unmonitored by default"
    );

    mode(&pool, 1, MonitorMode::All).await;
    catalog::set_monitored(&pool, 3, false).await.unwrap();
    assert_eq!(
        state(&pool, 4).await.2.as_deref(),
        Some("absent"),
        "set by the series' mode"
    );
    assert_eq!(
        state(&pool, 3).await,
        ("offline".into(), false, None),
        "changed on its own"
    );
    assert_eq!(state(&pool, 5).await.2, None, "upcoming isn't wanted yet");
    assert_eq!(state(&pool, 6).await.2, None, "nor is an unknown date");
    assert_eq!(
        state(&pool, 2).await.2,
        None,
        "no profile: any file will do"
    );
    assert!(
        catalog::set_monitored(&pool, 1, true).await.is_err(),
        "a series has a mode"
    );
}

#[tokio::test]
async fn series_modes_set_their_episodes() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    let all = [2, 3, 4, 5, 6, 7];
    let states = |pool: SqlitePool| async move {
        let mut out = Vec::new();
        for item in all {
            out.push(monitored(&pool, item).await);
        }
        out
    };

    mode(&pool, 1, MonitorMode::Future).await;
    assert_eq!(
        states(pool.clone()).await,
        [false, false, false, true, true, false],
        "next year's and the undated one"
    );

    mode(&pool, 1, MonitorMode::All).await;
    catalog::set_monitored(&pool, 4, false).await.unwrap();
    mode(&pool, 1, MonitorMode::All).await;
    assert!(
        !monitored(&pool, 4).await,
        "the same mode again changes nothing"
    );

    mode(&pool, 1, MonitorMode::None).await;
    assert_eq!(states(pool.clone()).await, [false; 6]);
    mode(&pool, 1, MonitorMode::All).await;
    assert_eq!(
        states(pool.clone()).await,
        [true; 6],
        "a new mode replaces single changes"
    );
}

#[tokio::test]
async fn new_episodes_follow_the_mode_and_specials_never_do() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::Future).await;
    exec(
        &pool,
        "INSERT INTO item (id, parent_id, library_id, kind, title, airs_at) VALUES
             (8, 1, 1, 'episode', 'aired, added late', 1000),
             (9, 1, 1, 'episode', 'announced', unixepoch() + 86400),
             (10, 1, 1, 'episode', 'special', unixepoch() + 86400);
         INSERT INTO ordering (id, series_id, name, kind, source, is_default)
             VALUES (1, 1, 'Aired', 'aired', 'tmdb', 1);
         INSERT INTO ordering_season (id, ordering_id, number) VALUES (1, 1, 0);
         INSERT INTO ordering_entry (ordering_id, position, item_id, ordering_season_id, episode_number)
             VALUES (1, 0, 10, 1, 1);
         UPDATE monitor SET monitored = 1 WHERE item_id = 2;",
    )
    .await;
    let mut conn = pool.acquire().await.unwrap();
    wanted::monitor_new_episodes(&mut conn, 1).await.unwrap();
    drop(conn);
    assert!(!monitored(&pool, 8).await, "aired before it was added");
    assert!(monitored(&pool, 9).await);
    assert!(!monitored(&pool, 10).await, "a special");
    assert!(monitored(&pool, 2).await, "existing rows are left alone");
}

#[tokio::test]
async fn files_below_the_cutoff_are_wanted_as_upgrades() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::All).await;
    exec(
        &pool,
        "UPDATE monitor SET quality_profile_id = (SELECT id FROM quality_profile WHERE name = 'HD 1080p')
         WHERE item_id = 1",
    )
    .await;
    assert_eq!(
        state(&pool, 2).await.2.as_deref(),
        Some("upgrade"),
        "720p under a 1080p cutoff"
    );

    // A scope film at 1920x800 counts as 1080p.
    exec(
        &pool,
        "UPDATE media_stream SET height = 800 WHERE file_id = 1",
    )
    .await;
    assert_eq!(state(&pool, 2).await.2, None);

    exec(&pool, "UPDATE monitor SET quality_profile_id = (SELECT id FROM quality_profile WHERE name = 'UHD 2160p') WHERE item_id = 1").await;
    assert_eq!(state(&pool, 2).await.2.as_deref(), Some("upgrade"));
}

#[tokio::test]
async fn profiles_have_their_cutoff_heights() {
    let (_dir, pool) = db().await;
    let profiles: Vec<(String, Option<i64>)> =
        sqlx::query_as("SELECT name, cutoff_height FROM quality_profile ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        profiles,
        vec![
            ("Any".into(), None),
            ("HD 720p".into(), Some(720)),
            ("HD 1080p".into(), Some(1080)),
            ("UHD 2160p".into(), Some(2160)),
        ]
    );
}

#[tokio::test]
async fn a_wanted_playlist_limits_wanted_episodes() {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    cabinet_core::demo::seed(&pool, &dir.path().join("media"), catalog::now())
        .await
        .unwrap();
    let kitsune: i64 = sqlx::query_scalar("SELECT id FROM item WHERE title = 'Kitsune Road'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let wanted = |pool: SqlitePool| async move {
        let filter = WantedFilter {
            series_id: Some(kitsune),
            ..Default::default()
        };
        let page = wanted::list(&pool, &filter, catalog::now()).await.unwrap();
        page.items.into_iter().map(|i| i.title).collect::<Vec<_>>()
    };
    assert_eq!(
        wanted(pool.clone()).await,
        [
            "Market Day",
            "The Mountain Road",
            "Bathhouse Detour",
            "Paper Charms"
        ]
    );

    let no_filler: i64 = sqlx::query_scalar("SELECT id FROM playlist WHERE name = 'No filler'")
        .fetch_one(&pool)
        .await
        .unwrap();
    wanted::set_monitoring(&pool, kitsune, None, None, Some(Some(no_filler)))
        .await
        .unwrap();
    assert_eq!(
        wanted(pool.clone()).await,
        ["The Mountain Road", "Paper Charms"],
        "fillers aren't wanted"
    );
    let unwanted: i64 =
        sqlx::query_scalar("SELECT count(*) FROM event WHERE type = 'item.unwanted'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(unwanted, 2);
}

#[tokio::test]
async fn events_follow_changes_including_time() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::All).await;
    assert_eq!(wanted::sync(&pool).await.unwrap(), (3, 0), "3, 4 and 7");
    assert_eq!(
        wanted::sync(&pool).await.unwrap(),
        (0, 0),
        "nothing changed"
    );

    // The upcoming episode airs.
    exec(&pool, "UPDATE item SET airs_at = 1000 WHERE id = 5").await;
    assert_eq!(wanted::sync(&pool).await.unwrap(), (1, 0));
    // A file arrives for one wanted episode.
    exec(
        &pool,
        "INSERT INTO file_link (file_id, item_id, library_id, confidence, source) VALUES (1, 4, 1, 1, 'user')",
    )
    .await;
    assert_eq!(wanted::sync(&pool).await.unwrap(), (0, 1));
    let kinds: Vec<String> = sqlx::query_scalar("SELECT type FROM event ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kinds.iter().filter(|k| *k == "item.wanted").count(), 4);
    assert_eq!(kinds.iter().filter(|k| *k == "item.unwanted").count(), 1);
}

#[tokio::test]
async fn the_wanted_list_filters_and_pages() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::All).await;
    let now = catalog::now();
    let all = wanted::list(&pool, &WantedFilter::default(), now)
        .await
        .unwrap();
    assert_eq!(all.total, 3);
    let missing = WantedFilter {
        reason: Some("offline".into()),
        ..Default::default()
    };
    assert_eq!(wanted::list(&pool, &missing, now).await.unwrap().total, 1);
    let page = WantedFilter {
        limit: Some(2),
        offset: Some(2),
        ..Default::default()
    };
    let page = wanted::list(&pool, &page, now).await.unwrap();
    assert_eq!((page.items.len(), page.total), (1, 3));
    // Episodes belong to their series' library, file or no file.
    let library = |id| WantedFilter {
        library_id: Some(id),
        ..Default::default()
    };
    assert_eq!(
        wanted::list(&pool, &library(1), now).await.unwrap().total,
        3
    );
    assert_eq!(
        wanted::list(&pool, &library(2), now).await.unwrap().total,
        0
    );
    let bad = WantedFilter {
        reason: Some("bogus".into()),
        ..Default::default()
    };
    assert!(wanted::list(&pool, &bad, now).await.is_err());
}

#[tokio::test]
async fn calendar_and_status() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    let now = catalog::now();
    let year = wanted::calendar(&pool, now, now + 366 * 86400)
        .await
        .unwrap();
    assert_eq!(
        year.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(),
        ["airs next year"]
    );
    assert!(wanted::calendar(&pool, now, now - 1).await.is_err());

    let update = StatusUpdate {
        status: "downloading".into(),
        phase: None,
        detail: Some(serde_json::json!({ "progress": 0.4 })),
        expires_in_seconds: Some(60),
    };
    wanted::set_status(&pool, 4, "sonarr", &update)
        .await
        .unwrap();
    mode(&pool, 1, MonitorMode::All).await;
    let list = wanted::list(&pool, &WantedFilter::default(), now)
        .await
        .unwrap();
    let item = list.items.iter().find(|i| i.item_id == 4).unwrap();
    assert_eq!(
        (item.statuses[0].status.as_str(), item.statuses[0].stale),
        ("downloading", false)
    );
    // The well-known word sets the phase when the tool sends none.
    assert_eq!(item.statuses[0].phase, Some(AcquisitionPhase::Downloading));
    let later = wanted::list(&pool, &WantedFilter::default(), now + 120)
        .await
        .unwrap();
    assert!(
        later
            .items
            .iter()
            .find(|i| i.item_id == 4)
            .unwrap()
            .statuses[0]
            .stale
    );

    wanted::clear_status(&pool, 4, "sonarr").await.unwrap();
    assert!(wanted::clear_status(&pool, 4, "sonarr").await.is_err());
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM event WHERE type = 'status.changed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(events, 2);
}

#[tokio::test]
async fn phases_drive_in_progress_and_failed() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::All).await;
    let now = catalog::now();
    let set = |status: &str, phase: Option<AcquisitionPhase>| StatusUpdate {
        status: status.into(),
        phase,
        detail: None,
        expires_in_seconds: None,
    };
    // Free text with a phase, the phase from a word, and free text alone.
    wanted::set_status(
        &pool,
        3,
        "ripper",
        &set("Ripping disc 2", Some(AcquisitionPhase::Downloading)),
    )
    .await
    .unwrap();
    wanted::set_status(&pool, 4, "sonarr", &set("Failed", None))
        .await
        .unwrap();
    wanted::set_status(&pool, 7, "notes", &set("Ask Sam for the disc", None))
        .await
        .unwrap();

    let phase = |list: &wanted::WantedPage, item: i64| {
        list.items
            .iter()
            .find(|i| i.item_id == item)
            .map(|i| i.statuses[0].phase)
    };
    let all = wanted::list(&pool, &WantedFilter::default(), now)
        .await
        .unwrap();
    assert_eq!(phase(&all, 3), Some(Some(AcquisitionPhase::Downloading)));
    assert_eq!(phase(&all, 4), Some(Some(AcquisitionPhase::Failed)));
    assert_eq!(phase(&all, 7), Some(None));

    let waiting = WantedFilter {
        in_progress: Some(false),
        ..WantedFilter::default()
    };
    let waiting = wanted::list(&pool, &waiting, now).await.unwrap();
    assert!(waiting.items.iter().all(|i| i.item_id != 3));
    assert_eq!(
        waiting.total,
        all.total - 1,
        "failed and free text still listed"
    );
    let fetching = WantedFilter {
        in_progress: Some(true),
        ..WantedFilter::default()
    };
    let fetching = wanted::list(&pool, &fetching, now).await.unwrap();
    assert_eq!(
        fetching.items.iter().map(|i| i.item_id).collect::<Vec<_>>(),
        [3]
    );

    let home = catalog::home(&pool, None, now).await.unwrap();
    assert_eq!((home.attention.in_progress, home.attention.failed), (1, 1));
    assert_eq!(home.attention.status_sources, ["ripper"]);
    // Expired statuses count for nothing.
    let later = catalog::home(&pool, None, now + 7200).await.unwrap();
    assert_eq!(
        (later.attention.in_progress, later.attention.failed),
        (0, 0)
    );
}
