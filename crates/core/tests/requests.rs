//! Requests: people asking for the same thing share one, and approving monitors
//! what was asked for without undoing what's monitored already.

use std::sync::Arc;

use cabinet_core::activity::library as library_activity;
use cabinet_core::events;
use cabinet_core::items::ItemError;
use cabinet_core::library;
use cabinet_core::metadata::Provider;
use cabinet_core::metadata::fake::Catalog;
use cabinet_core::requests::{self, NewRequest, RequestKind, RequestScope, RequestState};
use serde_json::json;
use sqlx::SqlitePool;
use tempfile::TempDir;

const NIGHT_HARBOR: &str = "99010";
const MERIDIAN: &str = "99020";
const ROBIN: i64 = 2;
const SAM: i64 = 3;

async fn setup() -> (TempDir, SqlitePool, Provider) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO app_user (id, name, role) VALUES
             (1, 'admin', 'admin'), (2, 'robin', 'user'), (3, 'sam', 'user');
         INSERT INTO library (id, name, kind) VALUES
             (1, 'TV', 'tv'), (2, 'Movies', 'movies'), (3, 'Anime', 'tv');
         INSERT INTO library_root (id, library_id, path, layout_top, layout_file) VALUES
             (1, 2, '/movies/', '{title}/{filename}', '');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let catalog = Catalog::from_json(include_str!("data/catalog.json")).unwrap();
    (dir, pool, Provider::Fake(Arc::new(catalog)))
}

fn movie(note: Option<&str>) -> NewRequest {
    NewRequest {
        kind: RequestKind::Movie,
        provider_id: Some(MERIDIAN.into()),
        title: None,
        scope: None,
        season: None,
        note: note.map(Into::into),
        library_id: None,
    }
}

fn series(scope: RequestScope, season: Option<i64>) -> NewRequest {
    NewRequest {
        kind: RequestKind::Series,
        provider_id: Some(NIGHT_HARBOR.into()),
        title: None,
        scope: Some(scope),
        season,
        note: None,
        library_id: None,
    }
}

/// Monitored episodes per season of the default ordering.
async fn monitored(pool: &SqlitePool) -> Vec<(i64, i64)> {
    sqlx::query_as(
        "SELECT os.number, sum(m.monitored) FROM ordering_entry oe
         JOIN ordering o ON o.id = oe.ordering_id AND o.is_default
         JOIN ordering_season os ON os.id = oe.ordering_season_id
         JOIN monitor m ON m.item_id = oe.item_id
         GROUP BY os.number HAVING sum(m.monitored) > 0 ORDER BY os.number",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn asking_for_the_same_title_is_a_vote() {
    let (_dir, pool, p) = setup().await;
    let first = requests::create(&pool, &p, ROBIN, &movie(Some(" 4K please ")))
        .await
        .unwrap();
    assert!(first.mine && first.voted);
    let second = requests::create(&pool, &p, SAM, &movie(None))
        .await
        .unwrap();
    assert_eq!((first.id, 2), (second.id, second.votes));
    assert!(second.voted && !second.mine);
    // Only admins see who asked, and whoever did.
    assert_eq!(second.requested_by, None);
    assert_eq!(first.requested_by.as_deref(), Some("robin"));

    // Voting again changes nothing; everyone sees every request.
    assert_eq!(requests::vote(&pool, first.id, SAM).await.unwrap().votes, 2);
    let admin = requests::list(&pool, Some(1)).await.unwrap();
    assert!(!admin[0].voted);
    assert_eq!(admin[0].requested_by.as_deref(), Some("robin"));
    assert_eq!(admin[0].comments, 1);

    // It stays for Sam when Robin takes it back, and goes with the last vote.
    requests::withdraw(&pool, first.id, ROBIN).await.unwrap();
    let left = requests::list(&pool, Some(SAM)).await.unwrap();
    assert!(left[0].mine);
    assert!(matches!(
        requests::withdraw(&pool, first.id, ROBIN).await,
        Err(ItemError::NotFound)
    ));
    requests::withdraw(&pool, first.id, SAM).await.unwrap();
    assert!(requests::list(&pool, None).await.unwrap().is_empty());
}

#[tokio::test]
async fn the_most_wanted_comes_first() {
    let (_dir, pool, p) = setup().await;
    let show = requests::create(&pool, &p, ROBIN, &series(RequestScope::All, None))
        .await
        .unwrap();
    let film = requests::create(&pool, &p, ROBIN, &movie(None))
        .await
        .unwrap();
    requests::vote(&pool, show.id, SAM).await.unwrap();
    let ids: Vec<i64> = requests::list(&pool, None)
        .await
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, [show.id, film.id]);
    requests::decline(&pool, show.id, None, Some(1))
        .await
        .unwrap();
    assert!(matches!(
        requests::vote(&pool, show.id, 1).await,
        Err(ItemError::Invalid(_))
    ));
}

#[tokio::test]
async fn people_talk_it_over() {
    let (_dir, pool, p) = setup().await;
    let r = requests::create(&pool, &p, ROBIN, &movie(Some("4K please")))
        .await
        .unwrap();
    requests::comment(&pool, r.id, 1, "Is 1080p fine?")
        .await
        .unwrap();
    // Also once it's decided.
    requests::decline(&pool, r.id, None, Some(1)).await.unwrap();
    requests::comment(&pool, r.id, SAM, " Fine by me ")
        .await
        .unwrap();
    assert!(matches!(
        requests::comment(&pool, r.id, SAM, "  ").await,
        Err(ItemError::Invalid(_))
    ));
    let thread = requests::thread(&pool, r.id, SAM).await.unwrap();
    let said: Vec<(&str, &str, bool, bool)> = thread
        .comments
        .iter()
        .map(|c| {
            (
                c.author.as_deref().unwrap_or("hidden"),
                c.text.as_str(),
                c.admin,
                c.mine,
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("hidden", "4K please", false, false),
            ("admin", "Is 1080p fine?", true, false),
            ("sam", "Fine by me", false, true),
        ]
    );
    assert!(thread.comments[0].asker);
    let seen = requests::thread(&pool, r.id, 1).await.unwrap();
    assert_eq!(seen.comments[0].author.as_deref(), Some("robin"));
    // The event stream gives everyone the IDs in an event.
    let named: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM event WHERE type LIKE 'request.%' AND payload LIKE '%user_id%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(named, 0);
    // Only one's own, unless an admin.
    let sams = thread.comments[2].id;
    assert!(matches!(
        requests::delete_comment(&pool, r.id, sams, ROBIN).await,
        Err(ItemError::NotFound)
    ));
    requests::delete_comment(&pool, r.id, sams, 1)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_folder_library_takes_plain_text() {
    let (_dir, pool, p) = setup().await;
    sqlx::query("INSERT INTO library (id, name, kind) VALUES (4, 'Clips', 'folders')")
        .execute(&pool)
        .await
        .unwrap();
    let text = |title: &str, library| NewRequest {
        kind: RequestKind::Other,
        provider_id: None,
        title: Some(title.into()),
        scope: None,
        season: None,
        note: None,
        library_id: library,
    };
    for bad in [
        text(" ", Some(4)),
        text("Summer 2019", Some(1)),
        text("Summer 2019", None),
    ] {
        assert!(matches!(
            requests::create(&pool, &p, ROBIN, &bad).await,
            Err(ItemError::Invalid(_))
        ));
    }
    let r = requests::create(&pool, &p, ROBIN, &text(" Summer 2019 ", Some(4)))
        .await
        .unwrap();
    assert_eq!(r.title, "Summer 2019");
    let r = requests::approve(&pool, &p, r.id, None, None, Some(1))
        .await
        .unwrap();
    assert_eq!((r.state, r.item_id), (RequestState::Approved, None));
    let r = requests::mark_ready(&pool, r.id, Some(1)).await.unwrap();
    assert_eq!(r.state, RequestState::Available);
    // Anything else is ready when its files are.
    let film = requests::create(&pool, &p, ROBIN, &movie(None))
        .await
        .unwrap();
    assert!(matches!(
        requests::mark_ready(&pool, film.id, Some(1)).await,
        Err(ItemError::Invalid(_))
    ));
}

#[tokio::test]
async fn an_approved_movie_is_wanted_until_its_here() {
    let (_dir, pool, p) = setup().await;
    let r = requests::create(&pool, &p, ROBIN, &movie(None))
        .await
        .unwrap();
    let r = requests::approve(&pool, &p, r.id, None, None, Some(1))
        .await
        .unwrap();
    assert_eq!(r.state, RequestState::Approved);
    assert_eq!(r.library_id, Some(2));
    assert_eq!(r.decided_by.as_deref(), Some("admin"));
    let item = r.item_id.unwrap();
    let wanted: Vec<i64> = sqlx::query_scalar("SELECT item_id FROM item_wanted")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(wanted, [item]);
    assert!(matches!(
        requests::decline(&pool, r.id, None, Some(1)).await,
        Err(ItemError::Invalid(_))
    ));

    sqlx::query(
        "INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime, status)
         VALUES (1, 1, 2, 'm.mkv', 1, 1, 'present')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO file_link (file_id, item_id, library_id, confidence, source)
         VALUES (1, ?, 2, 1, 'user')",
    )
    .bind(item)
    .execute(&pool)
    .await
    .unwrap();
    let mine = requests::list(&pool, Some(ROBIN)).await.unwrap();
    assert_eq!(mine[0].state, RequestState::Available);
    assert!(matches!(
        requests::create(&pool, &p, SAM, &movie(None)).await,
        Err(ItemError::Invalid(_))
    ));
}

#[tokio::test]
async fn approving_only_adds_to_whats_monitored() {
    let (_dir, pool, p) = setup().await;
    let season = requests::create(&pool, &p, ROBIN, &series(RequestScope::Season, Some(1)))
        .await
        .unwrap();
    // Into the library the admin picks, not the first one.
    let season = requests::approve(&pool, &p, season.id, Some(3), None, Some(1))
        .await
        .unwrap();
    assert_eq!(season.library_id, Some(3));
    let after_season = monitored(&pool).await;
    assert_eq!(after_season.len(), 1);
    assert_eq!(after_season[0], (1, season.total));

    // The mode change sets every episode again, but season 1 stays.
    let future = requests::create(&pool, &p, SAM, &series(RequestScope::Future, None))
        .await
        .unwrap();
    assert_ne!(future.id, season.id);
    requests::approve(&pool, &p, future.id, Some(3), None, Some(1))
        .await
        .unwrap();
    assert!(monitored(&pool).await.contains(&(1, season.total)));

    let all = requests::create(&pool, &p, SAM, &series(RequestScope::All, None))
        .await
        .unwrap();
    requests::approve(&pool, &p, all.id, Some(3), None, Some(1))
        .await
        .unwrap();
    let everything = monitored(&pool).await;
    assert!(everything.len() > 1);
    // Specials aren't part of "all".
    assert!(everything.iter().all(|(season, _)| *season != 0));
}

#[tokio::test]
async fn a_declined_title_can_be_asked_for_again() {
    let (_dir, pool, p) = setup().await;
    let r = requests::create(&pool, &p, ROBIN, &movie(None))
        .await
        .unwrap();
    requests::decline(&pool, r.id, Some("Not out anywhere yet"), Some(1))
        .await
        .unwrap();
    let mine = requests::list(&pool, Some(ROBIN)).await.unwrap();
    assert_eq!(mine[0].state, RequestState::Declined);
    assert_eq!(
        mine[0].decline_reason.as_deref(),
        Some("Not out anywhere yet")
    );
    let again = requests::create(&pool, &p, ROBIN, &movie(None))
        .await
        .unwrap();
    assert_ne!(again.id, r.id);
}

#[tokio::test]
async fn a_series_request_says_how_much() {
    let (_dir, pool, p) = setup().await;
    let mut none = series(RequestScope::All, None);
    none.scope = None;
    for bad in [
        none,
        series(RequestScope::Season, None),
        series(RequestScope::All, Some(1)),
        series(RequestScope::Season, Some(99)),
    ] {
        assert!(matches!(
            requests::create(&pool, &p, ROBIN, &bad).await,
            Err(ItemError::Invalid(_))
        ));
    }
}

#[tokio::test]
async fn a_request_remembers_the_library_it_was_asked_from() {
    let (_dir, pool, p) = setup().await;
    let mut new = series(RequestScope::All, None);
    new.library_id = Some(2);
    // A movie library doesn't hold shows.
    assert!(matches!(
        requests::create(&pool, &p, ROBIN, &new).await,
        Err(ItemError::Invalid(_))
    ));
    new.library_id = Some(3);
    let r = requests::create(&pool, &p, ROBIN, &new).await.unwrap();
    assert_eq!((r.library_id, r.asked_library_id), (None, Some(3)));
}

#[tokio::test]
async fn search_prefers_the_library_searched_from() {
    let (_dir, pool, p) = setup().await;
    for library in [1, 3] {
        cabinet_core::items::add(&pool, &p, "series", NIGHT_HARBOR, Some(library), true, None)
            .await
            .unwrap();
    }
    let kind = Some(RequestKind::Series);
    for library in [1, 3] {
        let found = requests::search(&pool, &p, "Night Harbor", kind, Some(library))
            .await
            .unwrap();
        let hit = found.iter().find(|t| t.provider_id == NIGHT_HARBOR);
        assert_eq!(hit.unwrap().library_id, Some(library));
    }
    let movies = requests::search(&pool, &p, "a", Some(RequestKind::Movie), None)
        .await
        .unwrap();
    assert!(!movies.is_empty());
    assert!(movies.iter().all(|t| t.kind == RequestKind::Movie));
    let dated = movies.iter().find(|t| t.title == "Halfway Coast").unwrap();
    assert!(dated.released_at.is_some());
}

#[tokio::test]
async fn an_asker_stays_unnamed_after_taking_back_their_vote() {
    let (_dir, pool, p) = setup().await;
    let r = requests::create(&pool, &p, ROBIN, &movie(Some("4K please")))
        .await
        .unwrap();
    requests::vote(&pool, r.id, SAM).await.unwrap();
    requests::withdraw(&pool, r.id, ROBIN).await.unwrap();
    let thread = requests::thread(&pool, r.id, SAM).await.unwrap();
    assert_eq!(thread.comments[0].author, None);
}

#[tokio::test]
async fn adding_a_title_approves_what_it_covers() {
    use cabinet_core::items::add;
    use cabinet_core::wanted::{MonitorMode, set_monitoring};
    let (_dir, pool, p) = setup().await;
    for new in [
        series(RequestScope::All, None),
        series(RequestScope::Season, Some(1)),
        series(RequestScope::Future, None),
        movie(None),
    ] {
        requests::create(&pool, &p, ROBIN, &new).await.unwrap();
    }
    let waiting = async || {
        let mut left: Vec<Option<RequestScope>> = requests::list(&pool, None)
            .await
            .unwrap()
            .into_iter()
            .filter(|r| r.state == RequestState::Pending)
            .map(|r| r.scope)
            .collect();
        left.sort_by_key(|s| s.map(|s| s as i32));
        left
    };
    // Not monitored: nobody gets what they asked for.
    let show = add(&pool, &p, "series", NIGHT_HARBOR, Some(1), false, None)
        .await
        .unwrap()
        .item_id;
    let covered = async |item| {
        requests::approve_covered(&pool, item, Some(1))
            .await
            .unwrap()
    };
    assert_eq!(covered(show).await, 0);
    set_monitoring(&pool, show, Some(MonitorMode::Future), None, None)
        .await
        .unwrap();
    assert_eq!(covered(show).await, 1);
    assert_eq!(
        waiting().await,
        [None, Some(RequestScope::All), Some(RequestScope::Season)]
    );
    set_monitoring(&pool, show, Some(MonitorMode::All), None, None)
        .await
        .unwrap();
    assert_eq!(covered(show).await, 2);
    assert_eq!(waiting().await, [None]);
    let film = add(&pool, &p, "movie", MERIDIAN, None, true, None)
        .await
        .unwrap()
        .item_id;
    assert_eq!(covered(film).await, 1);
    assert!(waiting().await.is_empty());
}

#[tokio::test]
async fn an_approved_title_gets_the_chosen_quality_profile() {
    let (_dir, pool, p) = setup().await;
    let profile: i64 = sqlx::query_scalar("SELECT max(id) FROM quality_profile")
        .fetch_one(&pool)
        .await
        .unwrap();
    let r = requests::create(&pool, &p, ROBIN, &series(RequestScope::Season, Some(1)))
        .await
        .unwrap();
    // A wrong one adds nothing and leaves it waiting.
    assert!(matches!(
        requests::approve(&pool, &p, r.id, Some(3), Some(Some(9999)), Some(1)).await,
        Err(ItemError::Invalid(_))
    ));
    let items: i64 = sqlx::query_scalar("SELECT count(*) FROM item")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(items, 0);
    let r = requests::approve(&pool, &p, r.id, Some(3), Some(Some(profile)), Some(1))
        .await
        .unwrap();

    // Approving more of it without choosing one keeps it.
    let all = requests::create(&pool, &p, SAM, &series(RequestScope::All, None))
        .await
        .unwrap();
    requests::approve(&pool, &p, all.id, Some(3), None, Some(1))
        .await
        .unwrap();
    let kept: Option<i64> =
        sqlx::query_scalar("SELECT quality_profile_id FROM monitor WHERE item_id = ?")
            .bind(r.item_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, Some(profile));
}

#[tokio::test]
async fn an_approved_title_gets_its_librarys_quality_profile() {
    let (_dir, pool, p) = setup().await;
    let movies = library::create(&pool, "Films", "movies").await.unwrap();
    let default: i64 =
        sqlx::query_scalar("SELECT id FROM quality_profile WHERE cutoff_height = 1080")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(movies.quality_profile_id, Some(default));
    let profile = async |item: Option<i64>| -> Option<i64> {
        sqlx::query_scalar("SELECT quality_profile_id FROM monitor WHERE item_id = ?")
            .bind(item)
            .fetch_one(&pool)
            .await
            .unwrap()
    };

    let r = requests::create(&pool, &p, ROBIN, &movie(None))
        .await
        .unwrap();
    let r = requests::approve(&pool, &p, r.id, Some(movies.id), None, Some(1))
        .await
        .unwrap();
    assert_eq!(profile(r.item_id).await, Some(default));

    // None can be chosen, and it stays when more is approved or it's added again.
    library::set_quality_profile(&pool, 3, Some(default))
        .await
        .unwrap();
    let season = requests::create(&pool, &p, ROBIN, &series(RequestScope::Season, Some(1)))
        .await
        .unwrap();
    let season = requests::approve(&pool, &p, season.id, Some(3), Some(None), Some(1))
        .await
        .unwrap();
    assert_eq!(profile(season.item_id).await, None);
    let all = requests::create(&pool, &p, SAM, &series(RequestScope::All, None))
        .await
        .unwrap();
    requests::approve(&pool, &p, all.id, Some(3), None, Some(1))
        .await
        .unwrap();
    assert_eq!(profile(season.item_id).await, None);
    cabinet_core::items::add(&pool, &p, "series", NIGHT_HARBOR, Some(3), true, None)
        .await
        .unwrap();
    assert_eq!(profile(season.item_id).await, None);

    // One a scan found was never monitored, so it gets the default.
    sqlx::query("DELETE FROM monitor")
        .execute(&pool)
        .await
        .unwrap();
    cabinet_core::items::add(&pool, &p, "series", NIGHT_HARBOR, Some(3), true, None)
        .await
        .unwrap();
    assert_eq!(profile(season.item_id).await, Some(default));
}

#[tokio::test]
async fn a_title_is_news_once_it_has_a_file() {
    let (_dir, pool, p) = setup().await;
    let r = requests::create(&pool, &p, ROBIN, &movie(None))
        .await
        .unwrap();
    let r = requests::approve(&pool, &p, r.id, None, None, Some(1))
        .await
        .unwrap();
    let added = async || {
        library_activity::sync(&pool).await.unwrap();
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity WHERE kind = 'items_added'")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    // Home's Recently added reads these.
    assert_eq!(added().await, 0);
    let mut tx = pool.begin().await.unwrap();
    events::emit(
        &mut tx,
        events::LINK_CREATED,
        json!({ "file_id": 1, "item_id": r.item_id }),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(added().await, 1);
}

#[tokio::test]
async fn any_title_can_go_in_a_folder_library() {
    let (_dir, pool, p) = setup().await;
    sqlx::query("INSERT INTO library (id, name, kind) VALUES (4, 'Clips', 'folders')")
        .execute(&pool)
        .await
        .unwrap();
    let mut new = movie(None);
    new.library_id = Some(4);
    let r = requests::create(&pool, &p, ROBIN, &new).await.unwrap();
    assert_eq!(r.asked_library_id, Some(4));
    // Not before it's approved.
    assert!(matches!(
        requests::mark_ready(&pool, r.id, Some(1)).await,
        Err(ItemError::Invalid(_))
    ));
    let r = requests::approve(&pool, &p, r.id, Some(4), None, Some(1))
        .await
        .unwrap();
    assert_eq!(
        (r.state, r.item_id, r.library_id),
        (RequestState::Approved, None, Some(4))
    );
    let items: i64 = sqlx::query_scalar("SELECT count(*) FROM item")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(items, 0);

    // Asking again joins it, and doesn't put it back to waiting.
    let again = requests::create(&pool, &p, SAM, &movie(None))
        .await
        .unwrap();
    assert_eq!((again.id, again.state), (r.id, RequestState::Approved));
    let r = requests::mark_ready(&pool, r.id, Some(1)).await.unwrap();
    assert_eq!(r.state, RequestState::Available);
    assert!(matches!(
        requests::create(&pool, &p, SAM, &movie(None)).await,
        Err(ItemError::Invalid(_))
    ));

    // The admin can still put one asked for there in a normal library.
    let mut show = series(RequestScope::All, None);
    show.library_id = Some(4);
    let show = requests::create(&pool, &p, ROBIN, &show).await.unwrap();
    let show = requests::approve(&pool, &p, show.id, Some(3), None, Some(1))
        .await
        .unwrap();
    assert_eq!(show.library_id, Some(3));
    assert!(show.item_id.is_some());
}
