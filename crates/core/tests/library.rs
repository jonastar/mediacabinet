//! Library and root management, and the scan service.

use std::fs;
use std::path::Path;
use std::time::Duration;

use cabinet_core::library::{self, LibraryError, NewRoot, RootChanges};
use cabinet_core::scan::{Prober, ScanService};
use cabinet_core::tasks::{Services, Tasks, Trigger};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    (dir, pool)
}

fn folder(base: &Path, name: &str, files: &[&str]) -> String {
    let root = base.join(name);
    for f in files {
        let path = root.join(f);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("video {f}").repeat(50)).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    root.to_string_lossy().into_owned()
}

fn new_root(path: &str) -> NewRoot<'_> {
    NewRoot {
        path,
        read_only: false,
        layout_template: "{series}/Season {season:00}/{filename}",
        new_items: false,
    }
}

fn message(err: LibraryError) -> String {
    err.to_string()
}

#[tokio::test]
async fn roots_must_not_overlap() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let outer = folder(dir.path(), "media", &[]);
    let inner = folder(dir.path(), "media/anime", &[]);
    let other = folder(dir.path(), "other", &[]);

    library::add_root(&pool, tv.id, new_root(&inner))
        .await
        .unwrap();
    let err = library::add_root(&pool, tv.id, new_root(&outer))
        .await
        .unwrap_err();
    assert!(matches!(err, LibraryError::Conflict(_)), "{err}");
    assert!(message(err).contains("overlaps"));
    let err = library::add_root(&pool, tv.id, new_root(&inner))
        .await
        .unwrap_err();
    assert!(message(err).contains("already in a library"));
    let err = library::add_root(&pool, tv.id, new_root("relative/path"))
        .await
        .unwrap_err();
    assert!(message(err).contains("full path"));
    let err = library::add_root(&pool, tv.id, new_root(&format!("{other}/nope")))
        .await
        .unwrap_err();
    assert!(message(err).contains("doesn't exist"));
    library::add_root(&pool, tv.id, new_root(&other))
        .await
        .unwrap();
}

#[tokio::test]
async fn templates_and_policies_are_validated() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let path = folder(dir.path(), "tv", &[]);

    let err = library::add_root(
        &pool,
        tv.id,
        NewRoot {
            layout_template: "{movie}/{filename}",
            ..new_root(&path)
        },
    )
    .await
    .unwrap_err();
    assert!(message(err).contains("{movie} doesn't belong"));

    let err = library::add_root(
        &pool,
        tv.id,
        NewRoot {
            read_only: true,
            new_items: true,
            ..new_root(&path)
        },
    )
    .await
    .unwrap_err();
    assert!(message(err).contains("read-only"));
}

#[tokio::test]
async fn roots_are_switched_between_writable_and_read_only() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let path = folder(dir.path(), "tv", &[]);
    let root = library::add_root(
        &pool,
        tv.id,
        NewRoot {
            read_only: true,
            ..new_root(&path)
        },
    )
    .await
    .unwrap();
    assert!(root.read_only);

    let writable = |read_only| RootChanges {
        read_only: Some(read_only),
        ..Default::default()
    };
    let root = library::update_root(&pool, root.id, writable(false))
        .await
        .unwrap();
    assert!(!root.read_only);

    // New items can't go to a read-only folder, in either order: with another
    // writable folder, they move there first.
    library::set_new_items_root(&pool, tv.id, root.id)
        .await
        .unwrap();
    let other = folder(dir.path(), "other", &[]);
    let other = library::add_root(&pool, tv.id, new_root(&other))
        .await
        .unwrap();
    let err = library::update_root(&pool, root.id, writable(true))
        .await
        .unwrap_err();
    assert!(message(err).contains("Choose another folder for new items"));

    // The last writable folder made read-only stops new items.
    library::update_root(&pool, other.id, writable(true))
        .await
        .unwrap();
    library::update_root(&pool, root.id, writable(true))
        .await
        .unwrap();
    assert_eq!(
        library::get(&pool, tv.id).await.unwrap().new_items_root_id,
        None
    );
}

#[tokio::test]
async fn one_folder_for_new_items_per_library() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let a = folder(dir.path(), "a", &[]);
    let b = folder(dir.path(), "b", &[]);
    let a = library::add_root(
        &pool,
        tv.id,
        NewRoot {
            new_items: true,
            ..new_root(&a)
        },
    )
    .await
    .unwrap();
    let b = library::add_root(&pool, tv.id, new_root(&b)).await.unwrap();

    assert_eq!(
        library::get(&pool, tv.id).await.unwrap().new_items_root_id,
        Some(a.id)
    );
    let library = library::set_new_items_root(&pool, tv.id, b.id)
        .await
        .unwrap();
    assert_eq!(library.new_items_root_id, Some(b.id));
    // The folder new items go to is listed first.
    assert_eq!(library.roots[0].id, b.id);
}

#[tokio::test]
async fn removing_a_root_keeps_user_matches_safe() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let path = folder(dir.path(), "tv", &["Show/Season 01/e01.mkv"]);
    let root = library::add_root(&pool, tv.id, new_root(&path))
        .await
        .unwrap();
    cabinet_core::scan::scan_root(&pool, root.id).await.unwrap();
    sqlx::query(
        "INSERT INTO item (id, kind, title, library_id) VALUES (1, 'series', 'Show', ?1);
         INSERT INTO series (item_id) VALUES (1);
         INSERT INTO item (id, parent_id, library_id, kind, title) VALUES (2, 1, ?1, 'episode', 'Pilot');
         INSERT INTO file_link (file_id, item_id, library_id, confidence, source)
             SELECT id, 2, library_id, 1, 'user' FROM media_file;",
    )
    .bind(tv.id)
    .execute(&pool)
    .await
    .unwrap();

    let err = library::remove_root(&pool, root.id).await.unwrap_err();
    assert!(matches!(err, LibraryError::Conflict(_)), "{err}");
    let err = library::delete(&pool, tv.id).await.unwrap_err();
    assert!(message(err).contains("folders first"));

    sqlx::query("DELETE FROM file_link")
        .execute(&pool)
        .await
        .unwrap();
    library::remove_root(&pool, root.id).await.unwrap();
    let files: i64 = sqlx::query_scalar("SELECT count(*) FROM media_file")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(files, 0);
    let err = library::delete(&pool, tv.id).await.unwrap_err();
    assert!(message(err).contains("still holds 1"));
    sqlx::raw_sql("DELETE FROM item WHERE id = 2; DELETE FROM item WHERE id = 1;")
        .execute(&pool)
        .await
        .unwrap();
    library::delete(&pool, tv.id).await.unwrap();
}

#[tokio::test]
async fn placement_example_follows_the_stored_location() {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    cabinet_core::demo::seed(
        &pool,
        &dir.path().join("media"),
        cabinet_core::catalog::now(),
    )
    .await
    .unwrap();

    let example = library::placement_example(&pool, 1).await.unwrap().unwrap();
    assert_eq!(example.series_title, "Kitsune Road");
    assert_eq!(example.episode_label, "S01E03");
    let paths: Vec<Option<&str>> = example
        .outcomes
        .iter()
        .map(|o| o.placement.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            Some("anime/Kitsune Road/Season 01/Kitsune.Road.S01E03.1080p.WEB-DL.mkv"),
            Some("anime/Kitsune Road/Season 01/Kitsune.Road.S01E03.1080p.WEB-DL.mkv"),
            None
        ]
    );
}

fn scan_service(pool: &SqlitePool, prober: Prober) -> ScanService {
    ScanService::new(Tasks::new(
        pool.clone(),
        Services {
            prober,
            ..Services::default()
        },
    ))
}

async fn scan_runs(pool: &SqlitePool) -> Vec<(String, String, Option<String>)> {
    sqlx::query_as("SELECT trigger, state, error FROM task WHERE kind = 'scan' ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_service_records_runs_and_offline_roots() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let path = folder(
        dir.path(),
        "tv",
        &["Show/Season 01/e01.mkv", "Show/Season 01/e02.mkv"],
    );
    let root = library::add_root(&pool, tv.id, new_root(&path))
        .await
        .unwrap();
    let prober = Prober {
        program: "/nonexistent/ffprobe".into(),
        ..Prober::default()
    };
    let scans = scan_service(&pool, prober);

    assert!(scans.request(root.id, Trigger::Added).await.unwrap());
    // A second request while running is folded into one more scan.
    assert!(!scans.request(root.id, Trigger::Manual).await.unwrap());
    assert!(!scans.request(root.id, Trigger::Manual).await.unwrap());
    scans.wait_idle(root.id).await;

    let runs = scan_runs(&pool).await;
    assert_eq!(runs.len(), 2);
    assert_eq!((runs[0].0.as_str(), runs[0].1.as_str()), ("added", "ok"));
    assert!(
        runs[0].2.as_deref().unwrap().contains("not probed"),
        "missing ffprobe is noted"
    );
    let root_now = library::root(&pool, root.id).await.unwrap();
    assert_eq!(root_now.files.present, 2);

    // Unmounted: the scan fails, nothing goes missing, and the root is offline.
    fs::rename(&path, format!("{path}-away")).unwrap();
    scans.request(root.id, Trigger::Manual).await.unwrap();
    scans.wait_idle(root.id).await;
    let offline = library::root(&pool, root.id).await.unwrap();
    assert!(offline.offline_since.is_some() && !offline.online);
    assert_eq!((offline.files.present, offline.files.missing), (2, 0));
    assert_eq!(offline.last_scan.unwrap().state, "failed");

    fs::rename(format!("{path}-away"), &path).unwrap();
    scans.request(root.id, Trigger::Manual).await.unwrap();
    scans.wait_idle(root.id).await;
    assert!(
        library::root(&pool, root.id)
            .await
            .unwrap()
            .offline_since
            .is_none()
    );
}

#[tokio::test]
async fn interrupted_runs_run_again() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let path = folder(dir.path(), "tv", &[]);
    let root = library::add_root(&pool, tv.id, new_root(&path))
        .await
        .unwrap();
    // One left running and one queued after it by a stopped server.
    sqlx::query(
        "INSERT INTO task (kind, root_id, trigger, state, started_at) VALUES ('scan', ?1, 'manual', 'running', 1);
         INSERT INTO task (kind, root_id, trigger) VALUES ('scan', ?1, 'watch');
         INSERT INTO task (kind, root_id, trigger) VALUES ('scan', ?1, 'scheduled');",
    )
    .bind(root.id)
    .execute(&pool)
    .await
    .unwrap();

    let tasks = Tasks::new(pool.clone(), Services::default());
    tasks.resume().await.unwrap();
    ScanService::new(tasks).wait_idle(root.id).await;

    // The extra queued one is folded into the other.
    let runs = scan_runs(&pool).await;
    let triggers: Vec<(&str, &str)> = runs.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect();
    assert_eq!(triggers, [("manual", "ok"), ("watch", "ok")]);
}

#[tokio::test]
async fn the_watcher_rescans_after_changes() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let path = folder(dir.path(), "tv", &["Show/Season 01/e01.mkv"]);
    let root = library::add_root(&pool, tv.id, new_root(&path))
        .await
        .unwrap();
    let prober = Prober {
        program: "/nonexistent/ffprobe".into(),
        ..Prober::default()
    };
    let scans = scan_service(&pool, prober);
    scans.request(root.id, Trigger::Added).await.unwrap();
    scans.wait_idle(root.id).await;

    let watcher = scans.spawn_watcher(Duration::from_millis(200));
    tokio::time::sleep(Duration::from_millis(500)).await;
    fs::write(
        Path::new(&path).join("Show/Season 01/e02.mkv"),
        "new video".repeat(50),
    )
    .unwrap();

    let mut present = 0;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        scans.wait_idle(root.id).await;
        present = library::root(&pool, root.id).await.unwrap().files.present;
        if present == 2 {
            break;
        }
    }
    watcher.abort();
    assert_eq!(present, 2);
    assert!(scan_runs(&pool).await.iter().any(|r| r.0 == "watch"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_scans_of_several_roots_dont_lock_each_other_out() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let prober = Prober {
        program: "/nonexistent/ffprobe".into(),
        ..Prober::default()
    };
    let catalog =
        cabinet_core::metadata::fake::Catalog::from_json(include_str!("data/catalog.json"))
            .unwrap();
    let provider = cabinet_core::metadata::Provider::Fake(std::sync::Arc::new(catalog));
    let scans = ScanService::new(Tasks::new(
        pool.clone(),
        Services {
            prober,
            provider,
            match_settings: Default::default(),
            omdb: None,
            ..Services::default()
        },
    ));
    // Each root holds a different catalog series, so imports run side by side.
    let shows = [
        "Night Harbor (2019)",
        "Glass Orchard (2021)",
        "Lantern Street (2021)",
        "Paper Moons (2008)",
    ];
    let mut roots = Vec::new();
    for (r, show) in shows.iter().enumerate() {
        let files: Vec<String> = (1..=6)
            .map(|e| format!("{show}/Season 01/{show} - S01E{e:02}.mkv"))
            .collect();
        let refs: Vec<&str> = files.iter().map(String::as_str).collect();
        let path = folder(dir.path(), &format!("root{r}"), &refs);
        roots.push(
            library::add_root(&pool, tv.id, new_root(&path))
                .await
                .unwrap()
                .id,
        );
    }

    for id in &roots {
        scans.request(*id, Trigger::Manual).await.unwrap();
    }
    for id in &roots {
        scans.wait_idle(*id).await;
    }

    for (trigger, state, error) in scan_runs(&pool).await {
        assert_eq!(state, "ok", "{trigger}: {error:?}");
        // ffprobe is missing on purpose; any other problem is a failure.
        let error = error.unwrap_or_default();
        assert!(error.is_empty() || error.contains("not probed"), "{error}");
    }
    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM file_link")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 24);
}

#[tokio::test]
async fn folders_follow_the_librarys_layout_or_override_it() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let first = folder(dir.path(), "first", &[]);
    let second = folder(dir.path(), "second", &[]);
    let nas = folder(dir.path(), "nas", &[]);

    // The first writable folder sets the library's layout; one that agrees in a part follows it.
    let a = library::add_root(
        &pool,
        tv.id,
        NewRoot {
            layout_template: "{series}/S{season:00}/{filename}",
            ..new_root(&first)
        },
    )
    .await
    .unwrap();
    assert!(a.inherits_top && a.inherits_file);
    let library = library::get(&pool, tv.id).await.unwrap();
    assert_eq!(library.layout_template, "{series}/S{season:00}/{filename}");
    let b = library::add_root(
        &pool,
        tv.id,
        NewRoot {
            layout_template: "{genre}/{series}/S{season:00}/{filename}",
            ..new_root(&second)
        },
    )
    .await
    .unwrap();
    assert!(!b.inherits_top && b.inherits_file);
    let c = library::add_root(
        &pool,
        tv.id,
        NewRoot {
            read_only: true,
            ..new_root(&nas)
        },
    )
    .await
    .unwrap();
    assert!(
        !c.inherits_top && !c.inherits_file,
        "read-only never follows"
    );

    // A change to the library reaches the inherited parts only.
    library::set_layout(&pool, tv.id, "{letter}/{series}/{filename}")
        .await
        .unwrap();
    let layout = |id| {
        let pool = pool.clone();
        async move { library::root(&pool, id).await.unwrap().layout_template }
    };
    assert_eq!(layout(a.id).await, "{letter}/{series}/{filename}");
    assert_eq!(layout(b.id).await, "{genre}/{series}/{filename}");
    assert_eq!(layout(c.id).await, "{series}/Season {season:00}/{filename}");

    // Overriding starts from the library's value; resetting goes back to it.
    let inherit = |top| RootChanges {
        inherit_top: Some(top),
        ..Default::default()
    };
    let a = library::update_root(&pool, a.id, inherit(false))
        .await
        .unwrap();
    assert_eq!(a.layout_template, "{letter}/{series}/{filename}");
    assert!(!a.inherits_top && a.inherits_file);
    library::set_layout(&pool, tv.id, "{series}/{filename}")
        .await
        .unwrap();
    assert_eq!(layout(a.id).await, "{letter}/{series}/{filename}");
    library::update_root(&pool, a.id, inherit(true))
        .await
        .unwrap();
    assert_eq!(layout(a.id).await, "{series}/{filename}");

    // Read-only keeps the layout it had, and follows again once writable.
    let read_only = |on| RootChanges {
        read_only: Some(on),
        ..Default::default()
    };
    let a = library::update_root(&pool, a.id, read_only(true))
        .await
        .unwrap();
    assert!(!a.inherits_top && !a.inherits_file);
    let err = library::update_root(&pool, a.id, inherit(true))
        .await
        .unwrap_err();
    assert!(message(err).contains("read-only"));
    let a = library::update_root(&pool, a.id, read_only(false))
        .await
        .unwrap();
    assert!(a.inherits_top && a.inherits_file);

    // A whole template overrides the parts that differ.
    let b = library::update_root(
        &pool,
        b.id,
        RootChanges {
            layout_template: Some("{genre}/{series}/{series} {season}x{episode}.{ext}"),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!b.inherits_top && !b.inherits_file);

    let err = library::set_layout(&pool, tv.id, "{movie}/{filename}")
        .await
        .unwrap_err();
    assert!(message(err).contains("{movie} doesn't belong"));
}

#[tokio::test]
async fn libraries_keep_the_order_they_are_given() {
    let (_dir, pool) = db().await;
    let mut ids = Vec::new();
    for (name, kind) in [("TV", "tv"), ("Movies", "movies"), ("Clips", "folders")] {
        ids.push(library::create(&pool, name, kind).await.unwrap().id);
    }
    let order = async || {
        let all = library::list(&pool).await.unwrap();
        all.iter().map(|l| l.id).collect::<Vec<_>>()
    };
    assert_eq!(order().await, ids, "new ones go last");

    let wanted = [ids[2], ids[0], ids[1]];
    library::reorder(&pool, &wanted).await.unwrap();
    assert_eq!(order().await, wanted);

    for wrong in [
        vec![ids[0], ids[1]],
        vec![ids[0], ids[0], ids[1]],
        vec![ids[0], ids[1], ids[2], 99],
    ] {
        let err = library::reorder(&pool, &wrong).await.unwrap_err();
        assert!(matches!(err, LibraryError::Conflict(_)), "{err}");
    }
    assert_eq!(order().await, wanted);
}

#[tokio::test]
async fn stats_count_what_there_is_to_watch() {
    let (dir, pool) = db().await;
    let tv = library::create(&pool, "TV", "tv").await.unwrap().id;
    let movies = library::create(&pool, "Movies", "movies").await.unwrap().id;
    library::create(&pool, "Clips", "folders").await.unwrap();
    for (library, name) in [(tv, "tv"), (movies, "movies")] {
        let path = folder(dir.path(), name, &[]);
        sqlx::query("INSERT INTO library_root (id, library_id, path) VALUES (?1, ?1, ?2)")
            .bind(library)
            .bind(path)
            .execute(&pool)
            .await
            .unwrap();
    }
    for (id, library, parent, kind) in [
        (1, tv, None, "series"),
        (2, tv, Some(1), "episode"),
        (3, tv, Some(1), "episode"),
        (4, tv, Some(1), "episode"),
        (5, tv, None, "series"),
        (6, movies, None, "movie"),
        (7, movies, None, "movie"),
    ] {
        sqlx::query(
            "INSERT INTO item (id, library_id, parent_id, kind, title) VALUES (?, ?, ?, ?, 'T')",
        )
        .bind(id)
        .bind(library)
        .bind(parent)
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap();
        if kind == "series" {
            sqlx::query("INSERT INTO series (item_id) VALUES (?)")
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
        }
    }
    // File, library, status, seconds, and the items and part it's linked as.
    let files = [
        // Two episodes in one file count once.
        (1, tv, "present", 3000.0, vec![2, 3], None),
        // A missing file isn't there to watch.
        (2, tv, "missing", 1500.0, vec![4], None),
        // Unmatched: takes space, but isn't a title.
        (3, tv, "present", 900.0, vec![], None),
        // Two versions of a movie: the longer one.
        (4, movies, "present", 6000.0, vec![6], None),
        (5, movies, "present", 6100.0, vec![6], None),
        // A movie in two parts: both.
        (6, movies, "present", 2000.0, vec![7], Some(1)),
        (7, movies, "present", 2500.0, vec![7], Some(2)),
        (8, movies, "removed", 9000.0, vec![], None),
    ];
    for (id, library, status, seconds, items, part) in files {
        sqlx::query(
            "INSERT INTO media_file
                 (id, root_id, library_id, relative_path, size, mtime, status, duration_seconds)
             VALUES (?1, ?2, ?2, 'f' || ?1, 100, 0, ?3, ?4)",
        )
        .bind(id)
        .bind(library)
        .bind(status)
        .bind(seconds)
        .execute(&pool)
        .await
        .unwrap();
        for item in items {
            sqlx::query(
                "INSERT INTO file_link (file_id, item_id, library_id, part, confidence, source)
                 VALUES (?, ?, ?, ?, 1, 'user')",
            )
            .bind(id)
            .bind(item)
            .bind(library)
            .bind(part)
            .execute(&pool)
            .await
            .unwrap();
        }
    }

    let stats: Vec<_> = library::stats(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|s| (s.series, s.episodes, s.movies, s.size, s.runtime_seconds))
        .collect();
    assert_eq!(
        stats,
        [(1, 2, 0, 200, 3000), (0, 0, 2, 400, 10600), (0, 0, 0, 0, 0)]
    );
}

#[tokio::test]
async fn new_libraries_default_to_1080p() {
    let (_dir, pool) = db().await;
    let name = async |id: Option<i64>| -> Option<String> {
        sqlx::query_scalar("SELECT name FROM quality_profile WHERE id = ?")
            .bind(id)
            .fetch_optional(&pool)
            .await
            .unwrap()
    };
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    assert_eq!(
        name(tv.quality_profile_id).await.as_deref(),
        Some("HD 1080p")
    );
    let tv = library::set_quality_profile(&pool, tv.id, None)
        .await
        .unwrap();
    assert_eq!(tv.quality_profile_id, None);
    assert_eq!(
        message(
            library::set_quality_profile(&pool, tv.id, Some(999))
                .await
                .unwrap_err()
        ),
        "No such quality profile."
    );
    // Nothing in a folder library is monitored.
    let clips = library::create(&pool, "Clips", "folders").await.unwrap();
    assert_eq!(clips.quality_profile_id, None);
    assert!(
        library::set_quality_profile(&pool, clips.id, Some(1))
            .await
            .is_err()
    );
}
