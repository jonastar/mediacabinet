//! The derived views (presence, release, monitoring, wanted), wanted events, the
//! wanted list, the calendar and custom status.

use cabinet_core::acquisition::{self, AcquisitionState, AcquisitionUpdate, AcquisitionsPaging};
use cabinet_core::catalog;
use cabinet_core::server_paths::HideServerPaths;
use cabinet_core::wanted::{self, MonitorMode, WantedFilter};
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

    // Not probed yet, so nothing says it's too small.
    exec(
        &pool,
        "UPDATE media_stream SET height = NULL WHERE file_id = 1",
    )
    .await;
    assert_eq!(state(&pool, 2).await.2, None);
    exec(
        &pool,
        "UPDATE media_stream SET height = 800 WHERE file_id = 1",
    )
    .await;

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
async fn calendar_lists_a_time_range() {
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
}

fn report(state: AcquisitionState, message: Option<&str>) -> AcquisitionUpdate {
    AcquisitionUpdate {
        state,
        message: message.map(String::from),
        detail: None,
        expires_in_seconds: None,
        group: None,
    }
}

#[tokio::test]
async fn groups_stay_together_until_all_of_it_is_done() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    let episodes: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM item WHERE kind = 'episode' ORDER BY id LIMIT 4")
            .fetch_all(&pool)
            .await
            .unwrap();
    let group = |id: &str| {
        Some(acquisition::AcquisitionGroup {
            id: id.into(),
            title: " Season 1 ".into(),
        })
    };
    use AcquisitionState::{Active, Complete, Failed};
    for (item, state, group) in [
        (episodes[0], Complete, group("a")),
        (episodes[1], Active, group("a")),
        (episodes[2], Failed, group("a")),
        (episodes[3], Complete, None),
    ] {
        let update = AcquisitionUpdate {
            group,
            ..report(state, None)
        };
        acquisition::set(&pool, item, "plugin:1", &update)
            .await
            .unwrap();
    }
    let now = catalog::now();
    let first = AcquisitionsPaging {
        limit: Some(1),
        offset: None,
    };
    let page = acquisition::list(&pool, &first, now).await.unwrap();
    assert_eq!((page.items.len(), page.total), (1, 4));
    let [g] = page.groups.as_slice() else {
        panic!("one group")
    };
    assert_eq!(
        (g.title.as_str(), g.total, g.complete, g.failed),
        ("Season 1", 3, 1, 1)
    );
    let page = acquisition::list(&pool, &AcquisitionsPaging::default(), now)
        .await
        .unwrap();
    let last = page.items.last().unwrap();
    assert_eq!(
        last.item_id, episodes[3],
        "the group's finished one isn't among the finished"
    );

    // Two days on, the one that's done stays while another is on its way.
    let old = now - 2 * 86400;
    sqlx::query("UPDATE acquisition SET updated_at = ? WHERE state = 'complete'")
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(acquisition::prune(&pool, now).await.unwrap(), 1);
    let done = report(Failed, None);
    acquisition::set(&pool, episodes[1], "plugin:1", &done)
        .await
        .unwrap();
    assert_eq!(acquisition::prune(&pool, now).await.unwrap(), 1);

    let blank = AcquisitionUpdate {
        group: group(" "),
        ..report(Active, None)
    };
    assert!(
        acquisition::set(&pool, episodes[0], "plugin:1", &blank)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn tools_report_and_clear_acquisitions() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::All).await;
    let now = catalog::now();
    let update = AcquisitionUpdate {
        detail: Some(serde_json::json!({ "progress": 0.4 })),
        expires_in_seconds: Some(60),
        ..report(AcquisitionState::Active, Some("  "))
    };
    acquisition::set(&pool, 4, "sonarr", &update).await.unwrap();
    let list = wanted::list(&pool, &WantedFilter::default(), now)
        .await
        .unwrap();
    let got = &list
        .items
        .iter()
        .find(|i| i.item_id == 4)
        .unwrap()
        .acquisitions[0];
    assert_eq!(
        (got.state, got.message.as_deref(), got.stale),
        (AcquisitionState::Active, None, false),
        "a blank message is none"
    );
    let later = wanted::list(&pool, &WantedFilter::default(), now + 120)
        .await
        .unwrap();
    assert!(
        later
            .items
            .iter()
            .find(|i| i.item_id == 4)
            .unwrap()
            .acquisitions[0]
            .stale
    );

    acquisition::clear(&pool, 4, "sonarr").await.unwrap();
    assert!(acquisition::clear(&pool, 4, "sonarr").await.is_err());
    assert!(
        acquisition::set(&pool, 999, "sonarr", &update)
            .await
            .is_err()
    );
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM event WHERE type = 'acquisition.changed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(events, 2);
}

#[tokio::test]
async fn a_movie_has_its_reports() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    exec(
        &pool,
        "INSERT INTO item (id, library_id, kind, title) VALUES (8, 1, 'movie', 'A film');",
    )
    .await;
    let update = report(AcquisitionState::Active, None);
    acquisition::set(&pool, 8, "radarr", &update).await.unwrap();
    let movie = catalog::movies::movie_detail(&pool, 8, None).await.unwrap();
    assert_eq!(movie.acquisitions.len(), 1);
    assert_eq!(movie.acquisitions[0].state, AcquisitionState::Active);
}

#[tokio::test]
async fn why_it_failed_is_for_admins() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    exec(
        &pool,
        "INSERT INTO item (id, library_id, kind, title) VALUES (8, 1, 'movie', 'A film');",
    )
    .await;
    for (source, state, seen) in [
        ("plugin:1", AcquisitionState::Failed, None),
        ("plugin:2", AcquisitionState::Active, Some("No seeds")),
    ] {
        let update = report(state, Some("No seeds"));
        acquisition::set(&pool, 8, source, &update).await.unwrap();
        let mut movie = catalog::movies::movie_detail(&pool, 8, None).await.unwrap();
        movie.hide_server_paths();
        let own = movie.acquisitions.iter().find(|a| a.source == source);
        assert_eq!(own.unwrap().message.as_deref(), seen);
    }

    // Anyone who's signed in can read Wanted too.
    mode(&pool, 1, MonitorMode::All).await;
    let filter = WantedFilter::default();
    let list = || wanted::list(&pool, &filter, catalog::now());
    let item = list().await.unwrap().items[0].item_id;
    let update = report(AcquisitionState::Failed, Some("/downloads/a.mkv"));
    acquisition::set(&pool, item, "plugin:1", &update)
        .await
        .unwrap();
    let mut page = list().await.unwrap();
    assert!(page.items[0].acquisitions[0].message.is_some());
    page.hide_server_paths();
    assert_eq!(page.items[0].acquisitions[0].message, None);
}

#[tokio::test]
async fn lists_every_report_in_progress_first() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    exec(
        &pool,
        "INSERT INTO item (id, library_id, kind, title) VALUES (8, 1, 'movie', 'A film');
         INSERT INTO plugin (id, name, token_hash, token_prefix) VALUES (4, 'Mine', 'x', 'x');",
    )
    .await;
    let now = catalog::now();
    // None of these is monitored, so none is wanted; 2 even has a file.
    for (item, source, state) in [
        (2, "sonarr", AcquisitionState::Complete),
        (3, "sonarr", AcquisitionState::Failed),
        (4, "sonarr", AcquisitionState::Active),
        (8, "plugin:4", AcquisitionState::Queued),
        (1, "ripper", AcquisitionState::Importing),
    ] {
        acquisition::set(&pool, item, source, &report(state, None))
            .await
            .unwrap();
    }
    let list = |limit, offset, now| {
        let pool = pool.clone();
        async move {
            let paging = AcquisitionsPaging { limit, offset };
            acquisition::list(&pool, &paging, now).await.unwrap()
        }
    };
    let ids = |page: &acquisition::AcquisitionsPage| -> Vec<i64> {
        page.items.iter().map(|i| i.item_id).collect()
    };
    let all = list(None, None, now).await;
    assert_eq!((ids(&all), all.total), (vec![8, 1, 4, 3, 2], 5));
    let film = &all.items[0];
    assert_eq!((film.kind.as_str(), film.series_id), ("movie", None));
    assert_eq!(film.acquisition.source_name.as_deref(), Some("Mine"));
    assert_eq!(all.items[2].series_title.as_deref(), Some("Show"));

    let part = list(Some(2), Some(3), now).await;
    assert_eq!((ids(&part), part.total), (vec![3, 2], 5));

    // Once they stop reporting, they're no longer in progress.
    let later = list(None, None, now + 7200).await;
    assert_eq!(later.items.last().unwrap().item_id, 2);
    assert!(later.items.iter().all(|i| i.acquisition.stale));

    let home = catalog::home(&pool, None, now).await.unwrap();
    assert_eq!(
        home.attention.in_progress_sources,
        ["Mine", "ripper", "sonarr"]
    );
}

#[tokio::test]
async fn states_drive_in_progress_and_failed() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    mode(&pool, 1, MonitorMode::All).await;
    let now = catalog::now();
    let set = |item, source: &'static str, state, message| {
        let pool = pool.clone();
        async move {
            acquisition::set(&pool, item, source, &report(state, message))
                .await
                .unwrap();
        }
    };
    set(
        3,
        "ripper",
        AcquisitionState::Active,
        Some("Ripping disc 2"),
    )
    .await;
    set(4, "sonarr", AcquisitionState::Failed, None).await;
    set(7, "sonarr", AcquisitionState::Complete, None).await;

    let all = wanted::list(&pool, &WantedFilter::default(), now)
        .await
        .unwrap();
    let waiting = WantedFilter {
        in_progress: Some(false),
        ..WantedFilter::default()
    };
    let waiting = wanted::list(&pool, &waiting, now).await.unwrap();
    assert!(waiting.items.iter().all(|i| i.item_id != 3));
    assert_eq!(
        waiting.total,
        all.total - 1,
        "failed and complete aren't in progress"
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
    assert_eq!(home.attention.in_progress_sources, ["ripper"]);
    // Stale reports count for nothing.
    let later = catalog::home(&pool, None, now + 7200).await.unwrap();
    assert_eq!(
        (later.attention.in_progress, later.attention.failed),
        (0, 0)
    );
}

#[tokio::test]
async fn finished_rows_go_after_a_day_and_stale_ones_after_a_week() {
    let (_dir, pool) = db().await;
    library(&pool).await;
    let now = catalog::now();
    for (item, state) in [
        (2, AcquisitionState::Complete),
        (3, AcquisitionState::Failed),
        (4, AcquisitionState::Active),
    ] {
        acquisition::set(&pool, item, "sonarr", &report(state, None))
            .await
            .unwrap();
    }
    let left = |pool: SqlitePool| async move {
        sqlx::query_scalar::<_, i64>("SELECT item_id FROM acquisition ORDER BY item_id")
            .fetch_all(&pool)
            .await
            .unwrap()
    };
    assert_eq!(acquisition::prune(&pool, now + 3600).await.unwrap(), 0);
    acquisition::prune(&pool, now + 86400 + 60).await.unwrap();
    assert_eq!(
        left(pool.clone()).await,
        [3, 4],
        "complete goes after a day"
    );
    acquisition::prune(&pool, now + 8 * 86400 + 60)
        .await
        .unwrap();
    assert_eq!(
        left(pool.clone()).await,
        Vec::<i64>::new(),
        "stale goes after a week"
    );
}
