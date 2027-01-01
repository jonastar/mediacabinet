//! The catalog against the demo data: the behaviour the design mockups show.

use cabinet_core::acquisition::{self, AcquisitionState, AcquisitionUpdate};
use cabinet_core::catalog::{self, EpisodeList, NumberStyle, Presence, ReleaseState, ViewRef};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn demo() -> (TempDir, SqlitePool, i64) {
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
    (dir, pool, kitsune)
}

async fn view_id(pool: &SqlitePool, series: i64, name: &str) -> ViewRef {
    let detail = catalog::series_detail(pool, series, Some(1), catalog::now())
        .await
        .unwrap();
    let view = detail.views.iter().find(|v| v.name == name).unwrap();
    ViewRef::parse(&view.id).unwrap()
}

async fn episodes(pool: &SqlitePool, series: i64, view: ViewRef) -> EpisodeList {
    catalog::episodes(pool, series, Some(view), Some(1), catalog::now())
        .await
        .unwrap()
}

fn titles(list: &EpisodeList) -> Vec<&str> {
    list.entries
        .iter()
        .map(|e| e.episode.title.as_str())
        .collect()
}

#[tokio::test]
async fn aired_order_matches_the_mockup() {
    let (_dir, pool, kitsune) = demo().await;
    let aired = view_id(&pool, kitsune, "Aired").await;
    let list = episodes(&pool, kitsune, aired).await;

    assert_eq!(list.entries.len(), 12);
    let third = &list.entries[2];
    assert_eq!(third.episode.title, "Market Day");
    let number = third.episode.number.as_ref().unwrap();
    assert_eq!(
        (number.style, number.season, number.number),
        (NumberStyle::Season, Some(1), Some(3))
    );
    assert!(third.is_filler && third.is_gap);
    assert_eq!(list.entries[4].presence, Presence::Offline);
    assert_eq!(
        (list.entries[10].presence, list.entries[10].release),
        (Presence::Absent, ReleaseState::Upcoming)
    );
    assert_eq!(list.entries[11].release, ReleaseState::Unannounced);
    assert_eq!(list.entries[7].files.len(), 2, "two versions of Foxfire");
    assert_eq!(
        list.entries[9].acquisitions[0].state,
        AcquisitionState::Active
    );

    // Up next is Bathhouse Detour (a filler), the first available unwatched episode.
    assert_eq!(list.up_next, Some(5));
    assert_eq!(
        (
            list.counts.present,
            list.counts.offline,
            list.counts.absent,
            list.counts.wanted
        ),
        (7, 1, 2, 4)
    );
    // Bathhouse Detour is 720p under an HD 1080p profile: wanted as an upgrade.
    assert_eq!(list.entries[5].wanted_reason.as_deref(), Some("upgrade"));
    assert_eq!(list.gaps, 2);
}

#[tokio::test]
async fn an_episode_being_fetched_is_no_gap() {
    let (_dir, pool, kitsune) = demo().await;
    let aired = view_id(&pool, kitsune, "Aired").await;
    let market_day = episodes(&pool, kitsune, aired).await.entries[2]
        .episode
        .item_id;
    let report = |state| AcquisitionUpdate {
        state,
        message: None,
        detail: None,
        expires_in_seconds: None,
        group: None,
    };
    acquisition::set(
        &pool,
        market_day,
        "sonarr",
        &report(AcquisitionState::Active),
    )
    .await
    .unwrap();
    let list = episodes(&pool, kitsune, aired).await;
    assert!(!list.entries[2].is_gap);
    assert_eq!(list.gaps, 1);

    // A failed fetch is a gap again.
    acquisition::set(
        &pool,
        market_day,
        "sonarr",
        &report(AcquisitionState::Failed),
    )
    .await
    .unwrap();
    assert_eq!(episodes(&pool, kitsune, aired).await.gaps, 2);
}

#[tokio::test]
async fn no_filler_playlist_drops_filler_and_moves_up_next() {
    let (_dir, pool, kitsune) = demo().await;
    let no_filler = view_id(&pool, kitsune, "No filler").await;
    let list = episodes(&pool, kitsune, no_filler).await;

    assert_eq!(list.entries.len(), 10);
    assert!(!titles(&list).contains(&"Market Day"));
    assert!(!titles(&list).contains(&"Bathhouse Detour"));
    let up_next = &list.entries[list.up_next.unwrap()];
    assert_eq!(up_next.episode.title, "Two Tails");
    let number = up_next.episode.number.as_ref().unwrap();
    assert_eq!(
        (number.style, number.number),
        (NumberStyle::Playlist, Some(7))
    );
    assert_eq!(list.gaps, 1, "Market Day's gap is gone");
}

#[tokio::test]
async fn absolute_order_numbers_straight_through() {
    let (_dir, pool, kitsune) = demo().await;
    let absolute = view_id(&pool, kitsune, "Absolute").await;
    let list = episodes(&pool, kitsune, absolute).await;
    let number = list.entries[8].episode.number.as_ref().unwrap();
    assert_eq!(
        (number.style, number.season, number.number),
        (NumberStyle::Absolute, None, Some(9))
    );
}

#[tokio::test]
async fn user_view_drives_the_default_listing() {
    let (_dir, pool, kitsune) = demo().await;
    // The demo user follows the no-filler playlist.
    let list = catalog::episodes(&pool, kitsune, None, Some(1), catalog::now())
        .await
        .unwrap();
    assert_eq!(list.entries.len(), 10);

    let aired = view_id(&pool, kitsune, "Aired").await;
    catalog::set_view(&pool, kitsune, 1, aired).await.unwrap();
    let list = catalog::episodes(&pool, kitsune, None, Some(1), catalog::now())
        .await
        .unwrap();
    assert_eq!(list.entries.len(), 12);

    let other = ViewRef::Ordering(9999);
    assert!(catalog::set_view(&pool, kitsune, 1, other).await.is_err());
}

#[tokio::test]
async fn unmonitoring_an_episode_lowers_wanted_and_emits_an_event() {
    let (_dir, pool, kitsune) = demo().await;
    let aired = view_id(&pool, kitsune, "Aired").await;
    let mountain_road = episodes(&pool, kitsune, aired).await.entries[4]
        .episode
        .item_id;

    let before: i64 = sqlx::query_scalar("SELECT max(id) FROM event")
        .fetch_one(&pool)
        .await
        .unwrap();
    catalog::set_monitored(&pool, mountain_road, false)
        .await
        .unwrap();

    let list = episodes(&pool, kitsune, aired).await;
    assert_eq!(
        list.counts.wanted, 3,
        "two unavailable episodes and one 720p upgrade"
    );
    assert!(!list.entries[4].monitored);
    let events: Vec<(String, String)> =
        sqlx::query_as("SELECT type, payload FROM event WHERE id > ?")
            .bind(before)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "item.unwanted");
    assert!(events[0].1.contains(&mountain_road.to_string()));
}

#[tokio::test]
async fn home_matches_the_mockup() {
    let (_dir, pool, _) = demo().await;
    let home = catalog::home(&pool, Some(1), catalog::now()).await.unwrap();

    let hero = home.hero.unwrap();
    assert_eq!(
        (hero.title.as_str(), hero.episode.unwrap().title.as_str()),
        ("Kitsune Road", "Two Tails")
    );
    assert_eq!(hero.view_name.as_deref(), Some("No filler"));
    let keep: Vec<&str> = home
        .keep_watching
        .iter()
        .map(|c| c.title.as_str())
        .collect();
    assert_eq!(
        keep,
        [
            "Kitsune Road",
            "Harbor Lights",
            "Paper Saints",
            "The Long Orbit"
        ]
    );
    let coming: Vec<&str> = home
        .coming_up
        .iter()
        .map(|c| c.series_title.as_str())
        .collect();
    assert_eq!(
        coming,
        ["Harbor Lights", "Lowland", "Kitsune Road", "The Quiet Year"]
    );
    let series: Vec<_> = home.libraries.iter().flat_map(|l| &l.series).collect();
    assert_eq!(series.len(), 8);
    for library in &home.libraries {
        assert!(library.series.iter().all(|s| s.library_id == library.id));
        assert!(library.movies.iter().all(|m| m.library_id == library.id));
        assert!(library.kind == "tv" || library.series.is_empty());
    }

    let a = home.attention;
    assert_eq!((a.missing_files, a.wanted, a.in_progress), (7, 21, 1));
    assert_eq!(a.offline_roots.len(), 1);
    assert_eq!(a.in_progress_sources, ["sonarr"]);
}

#[tokio::test]
async fn home_libraries_start_with_what_was_added_last() {
    let (_dir, pool, kitsune) = demo().await;
    let now = catalog::now();
    let shows = async || {
        let home = catalog::home(&pool, Some(1), now).await.unwrap();
        let mut libraries = home.libraries.into_iter();
        libraries
            .find(|l| l.series.iter().any(|s| s.id == kitsune))
            .unwrap()
            .series
    };
    let titles = |shows: &[catalog::SeriesSummary]| -> Vec<String> {
        shows.iter().map(|s| s.title.clone()).collect()
    };
    let before = shows().await;
    assert!(before.is_sorted_by_key(|s| std::cmp::Reverse(s.added_at)));
    let at = before.iter().position(|s| s.id == kitsune).unwrap();
    let new_before = before[at].new_episodes;

    // A new version of an episode that was there already.
    let episode: i64 = sqlx::query_scalar(
        "SELECT min(l.item_id) FROM file_link l JOIN item i ON i.id = l.item_id
         JOIN media_file f ON f.id = l.file_id
         WHERE i.parent_id = ? AND f.status = 'present'",
    )
    .bind(kitsune)
    .fetch_one(&pool)
    .await
    .unwrap();
    let file: i64 = sqlx::query_scalar(
        "INSERT INTO media_file (root_id, library_id, relative_path, size, mtime, first_seen)
         SELECT f.root_id, f.library_id, 'new.mkv', 1, 1, ?2 FROM file_link l
         JOIN media_file f ON f.id = l.file_id WHERE l.item_id = ?1 LIMIT 1 RETURNING id",
    )
    .bind(episode)
    .bind(now)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO file_link (file_id, item_id, library_id, confidence, source)
         SELECT ?1, id, library_id, 1, 'user' FROM item WHERE id = ?2",
    )
    .bind(file)
    .bind(episode)
    .execute(&pool)
    .await
    .unwrap();
    let after = shows().await;
    assert_eq!(titles(&after), titles(&before));
    assert_eq!(after[at].new_episodes, new_before);

    // Its first file.
    sqlx::query("DELETE FROM file_link WHERE item_id = ? AND file_id <> ?")
        .bind(episode)
        .bind(file)
        .execute(&pool)
        .await
        .unwrap();
    let after = shows().await;
    assert_eq!(after[0].id, kitsune);
    assert_eq!(after[0].added_at, Some(now));

    // Without files it's last.
    sqlx::query("DELETE FROM file_link WHERE item_id IN (SELECT id FROM item WHERE parent_id = ?)")
        .bind(kitsune)
        .execute(&pool)
        .await
        .unwrap();
    let after = shows().await;
    let last = after.iter().find(|s| s.id == kitsune).unwrap();
    assert_eq!(last.added_at, None);
    let without = after.iter().skip_while(|s| s.added_at.is_some());
    assert!(without.clone().any(|s| s.id == kitsune));
    assert!(without.clone().all(|s| s.added_at.is_none()));
}

#[tokio::test]
async fn edits_locks_tags_and_matching_ordering() {
    use cabinet_core::items::{self, ItemEdit};
    let (_dir, pool, kitsune) = demo().await;

    items::edit(
        &pool,
        kitsune,
        ItemEdit {
            title: Some("Kitsune Road (TV)".into()),
            lock: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let detail = catalog::series_detail(&pool, kitsune, Some(1), catalog::now())
        .await
        .unwrap();
    assert_eq!(detail.summary.title, "Kitsune Road (TV)");
    assert_eq!(detail.locked_fields, ["title"]);
    assert!(
        items::edit(
            &pool,
            kitsune,
            ItemEdit {
                title: Some("  ".into()),
                ..Default::default()
            }
        )
        .await
        .is_err()
    );

    // An external tool marks the finale as filler.
    let aired = view_id(&pool, kitsune, "Aired").await;
    let foxfire = episodes(&pool, kitsune, aired).await.entries[7]
        .episode
        .item_id;
    items::set_tags(&pool, foxfire, "animefillerlist", &["filler".into()])
        .await
        .unwrap();
    assert!(episodes(&pool, kitsune, aired).await.entries[7].is_filler);
    let no_filler = view_id(&pool, kitsune, "No filler").await;
    assert_eq!(episodes(&pool, kitsune, no_filler).await.entries.len(), 9);

    let absolute = match view_id(&pool, kitsune, "Absolute").await {
        ViewRef::Ordering(id) => id,
        _ => unreachable!(),
    };
    items::set_match_ordering(&pool, kitsune, Some(absolute))
        .await
        .unwrap();
    let detail = catalog::series_detail(&pool, kitsune, Some(1), catalog::now())
        .await
        .unwrap();
    assert_eq!(detail.match_view, Some(format!("ordering:{absolute}")));
    let other_series: i64 =
        sqlx::query_scalar("SELECT id FROM ordering WHERE series_id <> ? LIMIT 1")
            .bind(kitsune)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        items::set_match_ordering(&pool, kitsune, Some(other_series))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn search_finds_series_and_episodes() {
    let (_dir, pool, _) = demo().await;
    let results = catalog::movies::search(&pool, "kitsune", Some(1), catalog::now())
        .await
        .unwrap();
    assert_eq!(results.series.len(), 1);
    let results = catalog::movies::search(&pool, "two tails", Some(1), catalog::now())
        .await
        .unwrap();
    assert_eq!(results.episodes.len(), 1);
    assert_eq!(results.episodes[0].series_title, "Kitsune Road");
    let results = catalog::movies::search(&pool, "100%_", Some(1), catalog::now())
        .await
        .unwrap();
    assert!(
        results.series.is_empty() && results.episodes.is_empty(),
        "wildcards are literal"
    );
}

#[tokio::test]
async fn series_stay_in_their_library() {
    let (_dir, pool, kitsune) = demo().await;
    let all = catalog::list_series(&pool, None, catalog::now(), None)
        .await
        .unwrap();
    assert!(all.iter().all(|s| s.library_id == 1));
    sqlx::raw_sql(
        "INSERT INTO library (id, name, kind) VALUES (2, 'Anime', 'tv');
         INSERT INTO library_root (id, library_id, path, read_only, layout_top, layout_file)
         VALUES (99, 2, '/anime', 1, '{series}', '{filename}');",
    )
    .execute(&pool)
    .await
    .unwrap();

    // A folder in another library's root can't belong to the series.
    let moved = sqlx::query("UPDATE series_location SET root_id = 99 WHERE series_item_id = ?")
        .bind(kitsune)
        .execute(&pool)
        .await;
    assert!(moved.is_err());

    let anime = catalog::list_series(&pool, None, catalog::now(), Some(2))
        .await
        .unwrap();
    assert!(anime.is_empty());
    let tv = catalog::list_series(&pool, None, catalog::now(), Some(1))
        .await
        .unwrap();
    assert_eq!(tv.len(), all.len());
}
