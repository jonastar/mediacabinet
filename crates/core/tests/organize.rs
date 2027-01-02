//! Imports, organising roots, and moving series, on real folders.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cabinet_core::layout::{LibraryKind, Template};
use cabinet_core::library::{self, NewRoot, RootChanges};
use cabinet_core::metadata::Provider;
use cabinet_core::metadata::fake::Catalog;
use cabinet_core::organize::{self, ImportOptions, Naming, OrganizeScope, TransferMode};
use cabinet_core::scan::Prober;
use sqlx::SqlitePool;
use tempfile::TempDir;

struct Lib {
    _dir: TempDir,
    /// The folder's canonical path, as roots are stored: the temporary folder
    /// is a link on macOS, and can be a short name (`RUNNER~1`) on Windows.
    base: PathBuf,
    pool: SqlitePool,
    adaptive: i64,
    managed: i64,
    read_only: i64,
    series: i64,
}

const MANAGED: &str =
    "{series}/Season {season:00}/{series} - S{season:00}E{episode:00} - {title}.{ext}";

fn options(mode: TransferMode, replace: bool, dry_run: bool) -> ImportOptions {
    ImportOptions {
        mode,
        naming: None,
        replace,
        dry_run,
        ..Default::default()
    }
}

fn prober() -> Prober {
    Prober {
        program: "/nonexistent/ffprobe".into(),
        ..Prober::default()
    }
}

impl Lib {
    async fn new() -> Lib {
        let dir = tempfile::tempdir().unwrap();
        let base = cabinet_core::scan::canonical(dir.path()).await.unwrap();
        let pool = cabinet_core::db::open(&base.join("cabinet.db"))
            .await
            .unwrap();
        let tv = library::create(&pool, "TV", "tv").await.unwrap();
        let mut roots = Vec::new();
        for (name, policy, template, target) in [
            (
                "adaptive",
                "adaptive",
                "{series}/Season {season:00}/{filename}",
                true,
            ),
            ("managed", "managed", MANAGED, false),
            ("readonly", "read_only", "{series}/{filename}", false),
        ] {
            let path = base.join(name);
            fs::create_dir_all(&path).unwrap();
            let root = library::add_root(
                &pool,
                tv.id,
                NewRoot {
                    path: path.to_str().unwrap(),
                    read_only: policy == "read_only",
                    layout_template: template,
                    new_items: target,
                },
            )
            .await
            .unwrap();
            roots.push(root.id);
        }
        let provider = Provider::Fake(Arc::new(
            Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
        ));
        let series =
            cabinet_core::items::add(&pool, &provider, "series", "99010", None, true, None)
                .await
                .unwrap()
                .item_id;
        Lib {
            pool,
            adaptive: roots[0],
            managed: roots[1],
            read_only: roots[2],
            series,
            _dir: dir,
            base,
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.join(rel)
    }

    fn download(&self, name: &str) -> PathBuf {
        let p = self.path(&format!("downloads/{name}"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, format!("video {name}").repeat(30)).unwrap();
        p
    }

    async fn episode(&self, season: i64, number: i64) -> i64 {
        sqlx::query_scalar(
            "SELECT oe.item_id FROM ordering_entry oe JOIN ordering o ON o.id = oe.ordering_id AND o.is_default
             JOIN ordering_season os ON os.id = oe.ordering_season_id WHERE os.number = ? AND oe.episode_number = ?",
        )
        .bind(season)
        .bind(number)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Gives the adaptive root a layout that names files, as a managed one has.
    async fn name_files_on_adaptive(&self) {
        library::update_root(
            &self.pool,
            self.adaptive,
            RootChanges {
                layout_template: Some(MANAGED),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }

    async fn import(
        &self,
        source: &Path,
        items: &[i64],
        mode: TransferMode,
        replace: bool,
    ) -> organize::ImportResult {
        organize::import_file(
            &self.pool,
            &prober(),
            source,
            items,
            options(mode, replace, false),
        )
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn imports_hardlink_into_the_import_target_with_sidecars() {
    let lib = Lib::new().await;
    let source = lib.download("Night.Harbor.S01E01.1080p.WEB.mkv");
    fs::write(
        lib.path("downloads/Night.Harbor.S01E01.1080p.WEB.en.srt"),
        "subs",
    )
    .unwrap();
    let pilot = lib.episode(1, 1).await;

    let r = lib
        .import(&source, &[pilot], TransferMode::Hardlink, false)
        .await;

    assert_eq!(r.root_id, lib.adaptive);
    assert_eq!(
        r.path,
        "Night Harbor/Season 01/Night.Harbor.S01E01.1080p.WEB.mkv"
    );
    assert!(lib.path("adaptive").join(&r.path).exists());
    assert!(
        lib.path("adaptive/Night Harbor/Season 01/Night.Harbor.S01E01.1080p.WEB.en.srt")
            .exists()
    );
    assert!(source.exists(), "hard links leave the download for seeding");
    let (source_kind, pinned): (String, bool) =
        sqlx::query_as("SELECT source, pinned FROM file_link WHERE file_id = ?")
            .bind(r.file_id)
            .fetch_one(&lib.pool)
            .await
            .unwrap();
    assert_eq!((source_kind.as_str(), pinned), ("path_id", true));
    let wanted: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM item_wanted WHERE item_id = ?)")
            .bind(pilot)
            .fetch_one(&lib.pool)
            .await
            .unwrap();
    assert!(!wanted);
    let location: String =
        sqlx::query_scalar("SELECT path FROM series_location WHERE series_item_id = ?")
            .bind(lib.series)
            .fetch_one(&lib.pool)
            .await
            .unwrap();
    assert_eq!(location, "Night Harbor", "resolved once and stored");

    // The next episode goes next to its sibling; moving removes the download.
    let second = lib.download("nh.s01e02.mkv");
    let r2 = lib
        .import(
            &second,
            &[lib.episode(1, 2).await],
            TransferMode::Move,
            false,
        )
        .await;
    assert_eq!(r2.path, "Night Harbor/Season 01/nh.s01e02.mkv");
    assert!(!second.exists());

    // Never overwrite.
    let again = lib.download("nh.s01e02.mkv");
    let err = organize::import_file(
        &lib.pool,
        &prober(),
        &again,
        &[lib.episode(1, 2).await],
        options(TransferMode::Copy, false, false),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
}

#[tokio::test]
async fn dry_runs_change_nothing_and_replacing_removes_the_old_version() {
    let lib = Lib::new().await;
    let pilot = lib.episode(1, 1).await;
    let old = lib
        .import(
            &lib.download("pilot.720p.mkv"),
            &[pilot],
            TransferMode::Move,
            false,
        )
        .await;

    let source = lib.download("pilot.1080p.mkv");
    let preview = organize::import_file(
        &lib.pool,
        &prober(),
        &source,
        &[pilot],
        options(TransferMode::Move, true, true),
    )
    .await
    .unwrap();
    assert_eq!(preview.replaced.len(), 1);
    assert!(
        source.exists() && lib.path("adaptive").join(&old.path).exists(),
        "dry run"
    );

    lib.import(&source, &[pilot], TransferMode::Move, true)
        .await;
    assert!(!lib.path("adaptive").join(&old.path).exists());
    let status: String = sqlx::query_scalar("SELECT status FROM media_file WHERE id = ?")
        .bind(old.file_id)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(status, "removed", "deleted on purpose: not missing");
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT type FROM event WHERE type IN ('file.removed', 'file.upgraded')",
    )
    .fetch_all(&lib.pool)
    .await
    .unwrap();
    assert_eq!(kinds, ["file.removed", "file.upgraded"]);
}

#[tokio::test]
async fn read_only_roots_are_never_written() {
    let lib = Lib::new().await;
    sqlx::query(
        "INSERT INTO series_location (series_item_id, root_id, library_id, path, is_primary)
         SELECT ?1, ?2, library_id, 'Night Harbor', 1 FROM library_root WHERE id = ?2",
    )
    .bind(lib.series)
    .bind(lib.read_only)
    .execute(&lib.pool)
    .await
    .unwrap();
    let r = lib
        .import(
            &lib.download("nh.s01e03.mkv"),
            &[lib.episode(1, 3).await],
            TransferMode::Copy,
            false,
        )
        .await;
    assert_eq!(r.root_id, lib.adaptive);
    assert!(r.note.contains("read-only"), "{}", r.note);
    assert!(fs::read_dir(lib.path("readonly")).unwrap().next().is_none());
    let locations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM series_location WHERE series_item_id = ?")
            .bind(lib.series)
            .fetch_one(&lib.pool)
            .await
            .unwrap();
    assert_eq!(locations, 2, "a second location on the import target");
}

#[tokio::test]
async fn organising_renames_managed_files_by_the_template() {
    let lib = Lib::new().await;
    // A badly named file already on the managed root, linked to S01E03.
    let messy = lib.path("managed/Night Harbor/misc/nh 1x03.mkv");
    fs::create_dir_all(messy.parent().unwrap()).unwrap();
    fs::write(&messy, "video").unwrap();
    fs::write(lib.path("managed/Night Harbor/misc/nh 1x03.en.srt"), "subs").unwrap();
    cabinet_core::scan::scan_root(&lib.pool, lib.managed)
        .await
        .unwrap();
    let file: i64 = sqlx::query_scalar("SELECT id FROM media_file WHERE root_id = ?")
        .bind(lib.managed)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    cabinet_core::matcher::review::link_file(&lib.pool, file, &[lib.episode(1, 3).await], false)
        .await
        .unwrap();

    // The naming settings show the same file, from its whole path to its whole path.
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.managed)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let template = Template::parse(MANAGED, LibraryKind::Tv).unwrap();
    let shown = organize::layout_examples(&lib.pool, &template, library, Some(lib.managed))
        .await
        .unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(
        shown[0].current.as_deref(),
        Some("Night Harbor/misc/nh 1x03.mkv")
    );
    assert_eq!(
        shown[0].path.as_deref(),
        Some("Night Harbor/Season 01/Night Harbor - S01E03 - Lighthouse.mkv")
    );

    let plan = organize::organize(&lib.pool, lib.series, true)
        .await
        .unwrap();
    assert_eq!(plan.moves.len(), 1);
    assert_eq!(
        plan.moves[0].to,
        "Night Harbor/Season 01/Night Harbor - S01E03 - Lighthouse.mkv"
    );
    assert!(messy.exists(), "preview only");

    let plan = organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert!(plan.applied);
    assert!(
        lib.path("managed/Night Harbor/Season 01/Night Harbor - S01E03 - Lighthouse.mkv")
            .exists()
    );
    assert!(
        lib.path("managed/Night Harbor/Season 01/Night Harbor - S01E03 - Lighthouse.en.srt")
            .exists()
    );
    assert!(
        !lib.path("managed/Night Harbor/misc").exists(),
        "empty folder pruned"
    );
    let path: String = sqlx::query_scalar("SELECT relative_path FROM media_file WHERE id = ?")
        .bind(file)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(
        path, plan.moves[0].to,
        "same row, so links and history stay"
    );
    assert!(
        organize::organize(&lib.pool, lib.series, true)
            .await
            .unwrap()
            .moves
            .is_empty()
    );
}

#[tokio::test]
async fn moving_a_series_to_another_root() {
    let lib = Lib::new().await;
    let r = lib
        .import(
            &lib.download("nh.s01e01.mkv"),
            &[lib.episode(1, 1).await],
            TransferMode::Move,
            false,
        )
        .await;

    let plan = organize::move_series(&lib.pool, lib.series, lib.managed, false)
        .await
        .unwrap();
    assert_eq!(plan.moves.len(), 1);
    assert!(
        lib.path("managed/Night Harbor/Season 01/nh.s01e01.mkv")
            .exists()
    );
    assert!(!lib.path("adaptive/Night Harbor").exists());
    let (root, primary): (i64, bool) =
        sqlx::query_as("SELECT root_id, is_primary FROM series_location WHERE series_item_id = ?")
            .bind(lib.series)
            .fetch_one(&lib.pool)
            .await
            .unwrap();
    assert_eq!(
        (root, primary),
        (lib.managed, true),
        "old location gone, new one primary"
    );
    let file_root: i64 = sqlx::query_scalar("SELECT root_id FROM media_file WHERE id = ?")
        .bind(r.file_id)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(file_root, lib.managed);
    assert!(
        organize::move_series(&lib.pool, lib.series, lib.read_only, true)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn subtitles_keep_their_saved_delay_when_moved() {
    use cabinet_core::subtitle_delay;

    let lib = Lib::new().await;
    fs::create_dir_all(lib.path("downloads")).unwrap();
    fs::write(lib.path("downloads/nh.s01e01.en.srt"), "1").unwrap();
    let r = lib
        .import(
            &lib.download("nh.s01e01.mkv"),
            &[lib.episode(1, 1).await],
            TransferMode::Copy,
            false,
        )
        .await;
    let sidecar = async || -> (i64, i64, String) {
        sqlx::query_as("SELECT id, root_id, relative_path FROM sidecar WHERE file_id = ?")
            .bind(r.file_id)
            .fetch_one(&lib.pool)
            .await
            .unwrap()
    };
    let (id, _, _) = sidecar().await;
    sqlx::query("INSERT INTO app_user (id, name, role) VALUES (50, 'someone', 'user')")
        .execute(&lib.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO subtitle_delay (user_id, file_id, sidecar_id, delay_ms) VALUES (50, ?, ?, 700)",
    )
    .bind(r.file_id)
    .bind(id)
    .execute(&lib.pool)
    .await
    .unwrap();
    let delays = async || {
        subtitle_delay::of_file(&lib.pool, 50, r.file_id)
            .await
            .unwrap()
            .len()
    };
    assert_eq!(delays().await, 1);

    // Renamed within its folder, then moved to another.
    lib.name_files_on_adaptive().await;
    organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    let name = "Night Harbor/Season 01/Night Harbor - S01E01 - Pilot.en.srt";
    assert_eq!(sidecar().await, (id, lib.adaptive, name.to_string()));
    assert_eq!(delays().await, 1);
    organize::move_series(&lib.pool, lib.series, lib.managed, false)
        .await
        .unwrap();
    assert_eq!(sidecar().await, (id, lib.managed, name.to_string()));
    assert!(lib.path("managed").join(name).exists());

    // A scan finds it where it's stored.
    for root in [lib.adaptive, lib.managed] {
        cabinet_core::scan::scan_root(&lib.pool, root)
            .await
            .unwrap();
    }
    assert_eq!(sidecar().await.0, id);
    assert_eq!(delays().await, 1);
}

#[tokio::test]
async fn a_file_that_cant_be_moved_doesnt_stop_the_rest() {
    let lib = Lib::new().await;
    let mut files = Vec::new();
    for n in 1..=3 {
        let source = lib.download(&format!("nh.s01e0{n}.mkv"));
        let r = lib
            .import(
                &source,
                &[lib.episode(1, n).await],
                TransferMode::Move,
                false,
            )
            .await;
        files.push(r);
    }
    // The first is gone since the last scan.
    fs::remove_file(lib.path("adaptive").join(&files[0].path)).unwrap();
    let plan = organize::move_series(&lib.pool, lib.series, lib.managed, false)
        .await
        .unwrap();
    assert_eq!(plan.moves.len(), 2, "{:?}", plan.skipped);
    assert_eq!(plan.skipped.len(), 1);
    assert!(plan.skipped[0].contains("nh.s01e01.mkv"));
    for file in &files[1..] {
        assert!(lib.path("managed").join(&file.path).exists());
        let root: i64 = sqlx::query_scalar("SELECT root_id FROM media_file WHERE id = ?")
            .bind(file.file_id)
            .fetch_one(&lib.pool)
            .await
            .unwrap();
        assert_eq!(root, lib.managed);
    }

    // Nothing could be moved: that's an error, and the folder stays the series'.
    for file in &files[1..] {
        fs::remove_file(lib.path("managed").join(&file.path)).unwrap();
    }
    let none = organize::move_series(&lib.pool, lib.series, lib.adaptive, false).await;
    assert!(none.is_err());
    let primary: i64 = sqlx::query_scalar(
        "SELECT root_id FROM series_location WHERE series_item_id = ? AND is_primary",
    )
    .bind(lib.series)
    .fetch_one(&lib.pool)
    .await
    .unwrap();
    assert_eq!(primary, lib.managed);
}

/// A subtitle whose new name would be too long stays, and the video's row
/// follows the video all the same.
#[cfg(unix)]
#[tokio::test]
async fn a_video_moves_without_subtitles_that_cant() {
    let lib = Lib::new().await;
    let source = lib.download("nh.s01e01.mkv");
    let pilot = lib.episode(1, 1).await;
    let r = lib
        .import(&source, &[pilot], TransferMode::Copy, false)
        .await;
    let long = format!("nh.s01e01.{}.srt", "x".repeat(235));
    let subtitle = lib.path("adaptive/Night Harbor/Season 01").join(long);
    fs::write(&subtitle, "1").unwrap();

    lib.name_files_on_adaptive().await;
    let plan = organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert_eq!(plan.moves.len(), 1);
    assert_eq!(plan.skipped.len(), 1, "{:?}", plan.skipped);
    assert!(subtitle.exists());
    let path: String = sqlx::query_scalar("SELECT relative_path FROM media_file WHERE id = ?")
        .bind(r.file_id)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(path, plan.moves[0].to);
    assert!(lib.path("adaptive").join(path).exists());
}

#[tokio::test]
async fn series_of_the_same_name_get_folders_of_their_own() {
    let lib = Lib::new().await;
    lib.import(
        &lib.download("nh.s01e01.mkv"),
        &[lib.episode(1, 1).await],
        TransferMode::Copy,
        false,
    )
    .await;
    let provider = Provider::Fake(Arc::new(
        Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
    ));
    // Night Harbor too, from 2004.
    let other = cabinet_core::items::add(&lib.pool, &provider, "series", "99011", None, true, None)
        .await
        .unwrap()
        .item_id;
    let destination = async || {
        let folder = organize::item_destination(&lib.pool, other).await.unwrap();
        PathBuf::from(folder)
    };
    assert_eq!(
        destination().await,
        lib.path("adaptive/Night Harbor (2004)")
    );

    // The year is taken as well.
    sqlx::query("UPDATE series_location SET path = 'night harbor (2004)'")
        .execute(&lib.pool)
        .await
        .unwrap();
    assert_eq!(destination().await, lib.path("adaptive/Night Harbor"));
    sqlx::query(
        "INSERT INTO series_location (series_item_id, root_id, library_id, path)
         SELECT series_item_id, root_id, library_id, 'Night Harbor' FROM series_location",
    )
    .execute(&lib.pool)
    .await
    .unwrap();
    assert_eq!(
        destination().await,
        lib.path("adaptive/Night Harbor (2004) [tmdb-99011]")
    );
    sqlx::query("DELETE FROM series_location WHERE path <> 'Night Harbor'")
        .execute(&lib.pool)
        .await
        .unwrap();

    let episode: i64 = sqlx::query_scalar("SELECT min(id) FROM item WHERE parent_id = ?")
        .bind(other)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let source = lib.download("nh.2004.s01e01.mkv");
    let r = lib
        .import(&source, &[episode], TransferMode::Copy, false)
        .await;
    assert!(r.path.starts_with("Night Harbor (2004)/"), "{}", r.path);
    // Organise doesn't want the plain name for it.
    let plan = organize::organize(&lib.pool, other, true).await.unwrap();
    assert!(plan.folders.is_empty() && plan.skipped.is_empty());
}

#[tokio::test]
async fn fixes_a_wrong_id_in_a_series_folder_name() {
    let lib = Lib::new().await;
    let source = lib.download("Night.Harbor.S01E01.mkv");
    let pilot = lib.episode(1, 1).await;
    let r = lib
        .import(&source, &[pilot], TransferMode::Hardlink, false)
        .await;
    // The folder had a wrong tag all along.
    fs::rename(
        lib.path("adaptive/Night Harbor"),
        lib.path("adaptive/Night Harbor [tmdb-123123]"),
    )
    .unwrap();
    sqlx::query(
        "UPDATE media_file SET relative_path = replace(relative_path, 'Night Harbor/', 'Night Harbor [tmdb-123123]/');
         UPDATE series_location SET path = 'Night Harbor [tmdb-123123]';",
    )
    .execute(&lib.pool)
    .await
    .unwrap();
    let value: String =
        sqlx::query_scalar("SELECT value FROM external_id WHERE item_id = ? AND provider = 'tmdb'")
            .bind(lib.series)
            .fetch_one(&lib.pool)
            .await
            .unwrap();

    let done = organize::fix_folder_ids(&lib.pool, lib.series, lib.adaptive)
        .await
        .unwrap();
    let fixed = format!("Night Harbor [tmdb-{value}]");
    assert_eq!(done.to, fixed);
    let path: String = sqlx::query_scalar("SELECT relative_path FROM media_file WHERE id = ?")
        .bind(r.file_id)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(path, format!("{fixed}/Season 01/Night.Harbor.S01E01.mkv"));
    assert!(lib.path(&format!("adaptive/{path}")).is_file());
    let location: String =
        sqlx::query_scalar("SELECT path FROM series_location WHERE series_item_id = ?")
            .bind(lib.series)
            .fetch_one(&lib.pool)
            .await
            .unwrap();
    assert_eq!(location, fixed);
    assert!(
        organize::fix_folder_ids(&lib.pool, lib.series, lib.adaptive)
            .await
            .is_err(),
        "nothing left to fix"
    );
}

#[tokio::test]
async fn read_only_folders_are_never_renamed() {
    let lib = Lib::new().await;
    let wrong = "Night Harbor {tmdb-1}".to_string();
    fs::create_dir_all(lib.path(&format!("readonly/{wrong}"))).unwrap();
    sqlx::query(
        "INSERT INTO series_location (series_item_id, root_id, library_id, path, is_primary)
         SELECT ?, id, library_id, ?, 1 FROM library_root WHERE id = ?",
    )
    .bind(lib.series)
    .bind(&wrong)
    .bind(lib.read_only)
    .execute(&lib.pool)
    .await
    .unwrap();

    let err = organize::fix_folder_ids(&lib.pool, lib.series, lib.read_only)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Turn read-only off"), "{err}");
    assert!(lib.path(&format!("readonly/{wrong}")).is_dir());

    // Once it's writable, it can be.
    library::update_root(
        &lib.pool,
        lib.read_only,
        RootChanges {
            read_only: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let done = organize::fix_folder_ids(&lib.pool, lib.series, lib.read_only)
        .await
        .unwrap();
    assert!(lib.path(&format!("readonly/{}", done.to)).is_dir());
    assert!(!lib.path(&format!("readonly/{wrong}")).exists());
}

#[tokio::test]
async fn any_writable_root_is_organised() {
    let lib = Lib::new().await;
    let r = lib
        .import(
            &lib.download("nh.s01e01.mkv"),
            &[lib.episode(1, 1).await],
            TransferMode::Move,
            false,
        )
        .await;
    assert_eq!(r.root_id, lib.adaptive);
    assert_eq!(r.path, "Night Harbor/Season 01/nh.s01e01.mkv", "name kept");
    lib.name_files_on_adaptive().await;

    let plan = organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert_eq!(plan.moves.len(), 1, "{:?}", plan.skipped);
    assert_eq!(
        plan.moves[0].to,
        "Night Harbor/Season 01/Night Harbor - S01E01 - Pilot.mkv"
    );
    assert!(lib.path("adaptive").join(&plan.moves[0].to).exists());
    assert!(
        !lib.path("adaptive/Night Harbor/Season 01/nh.s01e01.mkv")
            .exists()
    );
}

#[tokio::test]
async fn naming_is_chosen_per_import() {
    let lib = Lib::new().await;
    lib.name_files_on_adaptive().await;
    let renamed = organize::import_file(
        &lib.pool,
        &prober(),
        &lib.download("nh.s01e01.mkv"),
        &[lib.episode(1, 1).await],
        ImportOptions {
            naming: Some(Naming::Layout),
            ..options(TransferMode::Copy, false, true)
        },
    )
    .await
    .unwrap();
    assert_eq!(renamed.root_id, lib.adaptive);
    assert_eq!(
        renamed.path,
        "Night Harbor/Season 01/Night Harbor - S01E01 - Pilot.mkv"
    );

    let kept = organize::import_file(
        &lib.pool,
        &prober(),
        &lib.download("nh.s01e01.mkv"),
        &[lib.episode(1, 1).await],
        ImportOptions {
            naming: Some(Naming::Keep),
            ..options(TransferMode::Copy, false, true)
        },
    )
    .await
    .unwrap();
    assert_eq!(kept.path, "Night Harbor/Season 01/nh.s01e01.mkv");
}

#[tokio::test]
async fn previews_a_library_and_applies_what_was_chosen() {
    let lib = Lib::new().await;
    // Two badly named episodes on the managed root, and one on the read-only root.
    for (rel, episode) in [
        ("managed/Night Harbor/misc/nh 1x01.mkv", 1),
        ("managed/Night Harbor/misc/nh 1x02.mkv", 2),
        ("readonly/Night Harbor/nh 1x03.mkv", 3),
    ] {
        let p = lib.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, format!("video {rel}")).unwrap();
        let root = if rel.starts_with("managed") {
            lib.managed
        } else {
            lib.read_only
        };
        cabinet_core::scan::scan_root(&lib.pool, root)
            .await
            .unwrap();
        let file: i64 = sqlx::query_scalar(
            "SELECT id FROM media_file WHERE root_id = ? AND relative_path LIKE '%' || ?",
        )
        .bind(root)
        .bind(format!("1x0{episode}.mkv"))
        .fetch_one(&lib.pool)
        .await
        .unwrap();
        cabinet_core::matcher::review::link_file(
            &lib.pool,
            file,
            &[lib.episode(1, episode).await],
            false,
        )
        .await
        .unwrap();
    }
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.managed)
        .fetch_one(&lib.pool)
        .await
        .unwrap();

    let preview = organize::preview_organize(&lib.pool, OrganizeScope::Library(library))
        .await
        .unwrap();
    assert_eq!(preview.files, 3);
    let managed = preview
        .groups
        .iter()
        .find(|g| g.root_id == lib.managed)
        .unwrap();
    assert_eq!(managed.title, "Night Harbor");
    assert_eq!(managed.moves.len(), 2);
    let read_only = preview
        .groups
        .iter()
        .find(|g| g.root_id == lib.read_only)
        .unwrap();
    assert!(read_only.moves.is_empty());
    assert_eq!(read_only.skipped.len(), 1);
    assert!(
        lib.path("managed/Night Harbor/misc/nh 1x01.mkv").exists(),
        "preview only"
    );

    // One folder alone; a read-only one can't be.
    let root_only = organize::preview_organize(&lib.pool, OrganizeScope::Root(lib.managed))
        .await
        .unwrap();
    assert_eq!(root_only.groups.len(), 1);
    assert!(
        organize::preview_organize(&lib.pool, OrganizeScope::Root(lib.read_only))
            .await
            .is_err()
    );

    // Apply only the first; a stale or escaping move fails on its own.
    let chosen = managed.moves[0].clone();
    let stale = organize::PlannedMove {
        from: "elsewhere.mkv".into(),
        ..managed.moves[1].clone()
    };
    let escaping = organize::PlannedMove {
        to: "../outside.mkv".into(),
        ..managed.moves[1].clone()
    };
    let done = organize::apply_organize(&lib.pool, &[chosen.clone(), stale, escaping], &[])
        .await
        .unwrap();
    assert_eq!(done.moved.len(), 1);
    assert_eq!(done.failed.len(), 2, "{:?}", done.failed);
    assert!(lib.path("managed").join(&chosen.to).exists());
    assert!(
        lib.path("managed/Night Harbor/misc/nh 1x02.mkv").exists(),
        "not chosen"
    );
    assert!(!lib.path("outside.mkv").exists());

    let after = organize::preview_organize(&lib.pool, OrganizeScope::Root(lib.managed))
        .await
        .unwrap();
    assert_eq!((after.files, after.in_place), (2, 1));
}

#[tokio::test]
async fn the_inbox_imports_what_is_finished_and_recognised() {
    use cabinet_core::tasks::{Kind, Scope, Services, Tasks, Trigger};

    let lib = Lib::new().await;
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.adaptive)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let inbox = lib.path("inbox");
    fs::create_dir_all(&inbox).unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for (name, finished) in [
        ("Night.Harbor.S01E01.1080p.mkv", true),
        ("Some.Other.Show.S01E01.mkv", true),
        ("Night.Harbor.S01E02.mkv", false),
        ("Night.Harbor.S01E03.mkv.part", true),
    ] {
        let p = inbox.join(name);
        fs::write(&p, format!("video {name}").repeat(30)).unwrap();
        if finished {
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
        }
    }

    // An inbox is a folder of its own.
    assert!(
        library::set_inbox(
            &lib.pool,
            library,
            Some(lib.path("adaptive").to_str().unwrap())
        )
        .await
        .is_err()
    );
    let set = library::set_inbox(&lib.pool, library, Some(inbox.to_str().unwrap()))
        .await
        .unwrap();
    assert!(set.inbox_path.is_some());
    assert!(
        cabinet_core::inbox::has_work(&lib.pool, library, 120)
            .await
            .unwrap()
    );

    let tasks = Tasks::new(
        lib.pool.clone(),
        Services {
            prober: prober(),
            ..Services::default()
        },
    );
    let run = || async {
        tasks
            .request(Kind::Inbox, Scope::Library(library), Trigger::Scheduled)
            .await
            .unwrap();
        tasks.wait_idle(Kind::Inbox, Scope::Library(library)).await;
    };
    run().await;

    let pilot = lib.episode(1, 1).await;
    let path: String = sqlx::query_scalar(
        "SELECT f.relative_path FROM file_link l JOIN media_file f ON f.id = l.file_id WHERE l.item_id = ?",
    )
    .bind(pilot)
    .fetch_one(&lib.pool)
    .await
    .unwrap();
    assert!(lib.path("adaptive").join(&path).exists(), "{path}");
    assert!(
        inbox.join("Night.Harbor.S01E01.1080p.mkv").exists(),
        "hard linked: the client keeps seeding"
    );
    let state = cabinet_core::inbox::state(&lib.pool, library)
        .await
        .unwrap();
    let held: Vec<&str> = state
        .attention
        .iter()
        .map(|f| f.relative_path.as_str())
        .collect();
    assert_eq!(held, ["Some.Other.Show.S01E01.mkv"]);
    assert!(state.attention[0].reason.contains("Not recognised"));
    let second: i64 = sqlx::query_scalar("SELECT count(*) FROM file_link WHERE item_id = ?")
        .bind(lib.episode(1, 2).await)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(second, 0, "still changing, so left for later");

    // Nothing new: no task is asked for, and running one imports nothing twice.
    assert!(
        !cabinet_core::inbox::has_work(&lib.pool, library, 120)
            .await
            .unwrap()
    );
    run().await;
    let files: i64 = sqlx::query_scalar("SELECT count(*) FROM media_file")
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(files, 1);
}

#[tokio::test]
async fn the_inbox_copies_adds_new_series_and_sends_the_rest_to_review() {
    use cabinet_core::tasks::{Kind, Scope, Services, Tasks, Trigger};

    let lib = Lib::new().await;
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.adaptive)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let inbox = lib.path("inbox");
    fs::create_dir_all(&inbox).unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let drop_in = |name: &str| {
        let p = inbox.join(name);
        fs::write(&p, format!("video {name}").repeat(30)).unwrap();
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    };
    for name in [
        "Night.Harbor.S01E01.mkv",
        "Glass.Orchard.S01E01.mkv",
        "Some.Other.Show.S01E01.mkv",
        "Night.Harbor.mkv",
    ] {
        drop_in(name);
    }
    library::set_inbox(&lib.pool, library, Some(inbox.to_str().unwrap()))
        .await
        .unwrap();
    let set = library::set_inbox_options(&lib.pool, library, Some(TransferMode::Copy), None)
        .await
        .unwrap();
    assert_eq!(set.inbox_transfer, TransferMode::Copy);
    assert!(set.inbox_adds, "adds new titles by default");

    let tasks = Tasks::new(
        lib.pool.clone(),
        Services {
            prober: prober(),
            provider: Provider::Fake(Arc::new(
                Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
            )),
            ..Services::default()
        },
    );
    let run = |trigger| {
        let tasks = tasks.clone();
        async move {
            tasks
                .request(Kind::Inbox, Scope::Library(library), trigger)
                .await
                .unwrap();
            tasks.wait_idle(Kind::Inbox, Scope::Library(library)).await;
        }
    };
    run(Trigger::Scheduled).await;

    // The series already there, and one the provider was sure of, added first.
    let titles: Vec<String> = sqlx::query_scalar(
        "SELECT i.title FROM file_link l JOIN item e ON e.id = l.item_id
         JOIN item i ON i.id = e.parent_id ORDER BY i.title",
    )
    .fetch_all(&lib.pool)
    .await
    .unwrap();
    assert_eq!(titles, ["Glass Orchard", "Night Harbor"]);
    let state = cabinet_core::inbox::state(&lib.pool, library)
        .await
        .unwrap();
    assert_eq!(state.recent.len(), 2);
    assert!(
        state
            .recent
            .iter()
            .all(|r| r.transfer == Some(TransferMode::Copy) && r.destination.is_some())
    );
    assert!(
        inbox.join("Night.Harbor.S01E01.mkv").exists(),
        "copied: the original stays"
    );

    // The rest waits in the review queue, with what it's thought to be.
    let waiting = cabinet_core::inbox::review(&lib.pool).await.unwrap();
    let issues: Vec<(&str, &str)> = waiting
        .iter()
        .map(|w| (w.relative_path.as_str(), w.issue.as_str()))
        .collect();
    assert_eq!(
        issues,
        [
            ("Night.Harbor.mkv", "episode"),
            ("Some.Other.Show.S01E01.mkv", "unknown")
        ]
    );
    assert_eq!(waiting[0].item_id, Some(lib.series));

    // A copied file renamed in the inbox is the file already imported: its
    // record moves to the new name, and nothing is imported again.
    fs::rename(
        inbox.join("Night.Harbor.S01E01.mkv"),
        inbox.join("renamed.mkv"),
    )
    .unwrap();
    run(Trigger::Scheduled).await;
    assert!(
        !cabinet_core::inbox::has_work(&lib.pool, library, 120)
            .await
            .unwrap()
    );
    run(Trigger::Manual).await;
    let files = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM media_file")
            .fetch_one(&lib.pool)
            .await
            .unwrap()
    };
    assert_eq!(files().await, 2);

    // Deciding: one is imported as the episode chosen, the other ignored.
    let second = lib.episode(1, 2).await;
    let done =
        cabinet_core::inbox::import_waiting(&lib.pool, &prober(), waiting[0].id, &[second], false)
            .await
            .unwrap();
    assert_eq!(done.transfer, TransferMode::Copy);
    cabinet_core::inbox::ignore(&lib.pool, waiting[1].id)
        .await
        .unwrap();
    assert!(
        cabinet_core::inbox::review(&lib.pool)
            .await
            .unwrap()
            .is_empty()
    );
    run(Trigger::Manual).await;
    assert_eq!(files().await, 3);
    assert!(
        cabinet_core::inbox::review(&lib.pool)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn an_import_folder_is_grouped_by_title_without_adding_anything() {
    use cabinet_core::{import_plan, imports};

    let lib = Lib::new().await;
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.adaptive)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    for name in [
        "Night.Harbor.S01E01.mkv",
        "Night.Harbor.S01E02.mkv",
        "Night.Harbor.S01E02.PROPER.mkv",
        "Glass.Orchard.S01E03.mkv",
        "Glass Orchard S01/Glass.Orchard.S01E04.mkv",
        "Glass.Orchard.mkv",
        "xyzzy.S01E01.mkv",
    ] {
        lib.download(name);
    }
    let provider = Provider::Fake(Arc::new(
        Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
    ));
    let items_before: i64 = sqlx::query_scalar("SELECT count(*) FROM item")
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let downloads = lib.path("downloads");
    let listing = imports::list(&lib.pool, library, downloads.to_str().unwrap(), 0)
        .await
        .unwrap();
    let groups = import_plan::plan(&lib.pool, &provider, 0.85, library, &listing)
        .await
        .unwrap();
    let name = |i: usize| listing.files[i].relative_path.clone();
    let summary: Vec<(String, String, usize)> = groups
        .iter()
        .map(|g| (g.status.clone(), g.title.clone(), g.rows.len()))
        .collect();
    assert_eq!(
        summary,
        [
            ("new".into(), "Glass Orchard".into(), 3),
            ("library".into(), "Night Harbor".into(), 3),
            ("unknown".into(), "xyzzy".into(), 1),
        ]
    );

    // A new series: its episodes come from the provider, its folder from the layout.
    let glass = &groups[0];
    assert_eq!(glass.provider_id.as_deref(), Some("99001"));
    let adaptive = lib.path("adaptive");
    assert_eq!(
        glass.folder.as_deref().map(Path::new),
        Some(adaptive.join("Glass Orchard").as_path()),
        "compared as paths, as the folder has a `/` on Windows too"
    );
    assert!(!glass.folder_exists);
    assert!(
        glass
            .episodes
            .iter()
            .any(|e| e.label == "S01E03" && e.title == "Grafting")
    );
    let rows: Vec<(String, Vec<String>, Option<String>)> = glass
        .rows
        .iter()
        .map(|r| {
            (
                name(r.file),
                r.episodes
                    .iter()
                    .map(|e| format!("{} {}", e.label, e.title))
                    .collect(),
                r.issue.as_ref().map(|i| i.code.clone()),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Glass Orchard S01/Glass.Orchard.S01E04.mkv".into(),
                vec!["S01E04 Episode 4".to_string()],
                None
            ),
            (
                "Glass.Orchard.S01E03.mkv".into(),
                vec!["S01E03 Grafting".to_string()],
                None
            ),
            (
                "Glass.Orchard.mkv".into(),
                vec![],
                Some("no_episode".into())
            ),
        ]
    );

    // In the library: its episodes by ID; two files of one episode both need a look.
    let harbor = &groups[1];
    assert_eq!(harbor.item_id, Some(lib.series));
    let issues: Vec<(String, Option<String>)> = harbor
        .rows
        .iter()
        .map(|r| (name(r.file), r.issue.as_ref().map(|i| i.code.clone())))
        .collect();
    assert_eq!(
        issues,
        [
            ("Night.Harbor.S01E01.mkv".into(), None),
            (
                "Night.Harbor.S01E02.PROPER.mkv".into(),
                Some("duplicate".into())
            ),
            ("Night.Harbor.S01E02.mkv".into(), Some("duplicate".into())),
        ]
    );
    assert!(harbor.rows[0].episodes[0].id.is_some());
    assert_eq!(harbor.episodes[0].label, "S01E01");
    assert!(harbor.episodes.iter().all(|e| e.id.is_some()));
    assert_eq!(
        harbor.rows[1].issue.as_ref().unwrap().message,
        "Same episode as Night.Harbor.S01E02.mkv"
    );

    // Not found: no folder, and every row needs a title.
    let unknown = &groups[2];
    assert!(unknown.folder.is_none());
    assert_eq!(unknown.rows[0].issue.as_ref().unwrap().code, "unknown");

    let items_after: i64 = sqlx::query_scalar("SELECT count(*) FROM item")
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(items_before, items_after, "nothing is added to the library");
}

#[tokio::test]
async fn files_are_planned_as_a_title_someone_chose() {
    use cabinet_core::import_plan::{self, Choice};

    let lib = Lib::new().await;
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.adaptive)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let provider = Provider::Fake(Arc::new(
        Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
    ));
    let paths = vec![
        "lantern/ls.S01E03.mkv".to_string(),
        "lantern/extra.mkv".into(),
    ];

    // A provider's series, not added: its episodes by the names.
    let group = import_plan::plan_as(
        &lib.pool,
        &provider,
        library,
        Choice::Provider("99030".into()),
        &paths,
    )
    .await
    .unwrap();
    assert_eq!(
        (group.status.as_str(), group.title.as_str()),
        ("new", "Lantern Street")
    );
    assert_eq!(group.rows[0].file, 0);
    assert_eq!(group.rows[0].episodes[0].label, "S01E03");
    assert_eq!(group.rows[1].issue.as_ref().unwrap().code, "no_episode");

    // The library's series, also when chosen by its provider ID.
    for choice in [Choice::Item(lib.series), Choice::Provider("99010".into())] {
        let group = import_plan::plan_as(&lib.pool, &provider, library, choice, &paths)
            .await
            .unwrap();
        assert_eq!(group.status, "library");
        assert_eq!(group.item_id, Some(lib.series));
        assert!(group.rows[0].episodes[0].id.is_some());
    }
    let items: i64 = sqlx::query_scalar("SELECT count(*) FROM item WHERE kind = 'series'")
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(items, 1, "nothing added");
}

#[tokio::test]
async fn chosen_subtitles_are_named_by_their_language() {
    let lib = Lib::new().await;
    let source = lib.download("Night.Harbor.S01E01.mkv");
    lib.download("Subs/2_English.srt");
    fs::write(lib.path("downloads/Subs/2_English.srt"), "english").unwrap();
    fs::write(lib.path("downloads/Subs/3_English.srt"), "english sdh").unwrap();
    fs::write(lib.path("downloads/Subs/4_French.srt"), "french").unwrap();
    // Named after the video, but not chosen: it stays behind.
    fs::write(lib.path("downloads/Night.Harbor.S01E01.de.srt"), "german").unwrap();
    let pilot = lib.episode(1, 1).await;
    let choice = |name: &str, language: &str, forced: bool| organize::SubtitleChoice {
        path: lib
            .path(&format!("downloads/Subs/{name}"))
            .to_string_lossy()
            .into(),
        language: Some(language.into()),
        forced,
        hearing_impaired: false,
    };

    let r = organize::import_file(
        &lib.pool,
        &prober(),
        &source,
        &[pilot],
        ImportOptions {
            subtitles: Some(vec![
                choice("2_English.srt", "eng", false),
                choice("3_English.srt", "eng", false),
                choice("4_French.srt", "fre", true),
            ]),
            ..options(TransferMode::Copy, false, false)
        },
    )
    .await
    .unwrap();

    let folder = "Night Harbor/Season 01";
    assert_eq!(
        r.sidecars,
        [
            format!("{folder}/Night.Harbor.S01E01.en.srt"),
            format!("{folder}/Night.Harbor.S01E01.en.2.srt"),
            format!("{folder}/Night.Harbor.S01E01.fr.forced.srt"),
        ]
    );
    let read = |name: &str| fs::read_to_string(lib.path(&format!("adaptive/{folder}/{name}")));
    assert_eq!(read("Night.Harbor.S01E01.en.srt").unwrap(), "english");
    assert_eq!(read("Night.Harbor.S01E01.fr.forced.srt").unwrap(), "french");
    assert!(read("Night.Harbor.S01E01.de.srt").is_err());
}

#[tokio::test]
async fn a_part_is_in_the_name_the_layout_gives() {
    let lib = Lib::new().await;
    lib.name_files_on_adaptive().await;
    let pilot = lib.episode(1, 1).await;
    let part = |file_id: i64| {
        sqlx::query_scalar::<_, Option<i64>>("SELECT part FROM file_link WHERE file_id = ?")
            .bind(file_id)
            .fetch_one(&lib.pool)
    };

    let source = lib.download("Night.Harbor.S01E01.mkv");
    let r = organize::import_file(
        &lib.pool,
        &prober(),
        &source,
        &[pilot],
        ImportOptions {
            part: Some(2),
            ..options(TransferMode::Copy, false, false)
        },
    )
    .await
    .unwrap();
    assert!(r.path.ends_with(" - part2.mkv"), "{}", r.path);
    assert_eq!(part(r.file_id).await.unwrap(), Some(2));

    // 0: not a part, whatever the name says.
    let source = lib.download("Night.Harbor.S01E01.CD1.mkv");
    let r = organize::import_file(
        &lib.pool,
        &prober(),
        &source,
        &[pilot],
        ImportOptions {
            part: Some(0),
            ..options(TransferMode::Copy, false, false)
        },
    )
    .await
    .unwrap();
    assert!(!r.path.contains("part"), "{}", r.path);
    assert_eq!(part(r.file_id).await.unwrap(), None);
}

#[tokio::test]
async fn subtitles_and_extras_are_listed_with_their_videos() {
    use cabinet_core::{import_plan, imports};

    let lib = Lib::new().await;
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.adaptive)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    for name in [
        "Night Harbor S01/Night.Harbor.S01E02.mkv",
        "Night Harbor S01/Night.Harbor.S01E02.en.forced.srt",
        "Night Harbor S01/Subs/Night.Harbor.S01E02/2_French.srt",
        "Night Harbor S01/Sample/night.harbor.s01e02.mkv",
        "Night Harbor S01/Featurettes/Making the harbour.mkv",
        "stray.srt",
    ] {
        lib.download(name);
    }
    let provider = Provider::Fake(Arc::new(
        Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
    ));
    let downloads = lib.path("downloads");
    let listing = imports::list(&lib.pool, library, downloads.to_str().unwrap(), 0)
        .await
        .unwrap();
    let name = |i: usize| listing.files[i].relative_path.clone();

    let extras: Vec<(String, bool)> = listing
        .files
        .iter()
        .map(|f| (f.relative_path.clone(), f.extra.is_some()))
        .collect();
    assert_eq!(
        extras,
        [
            (
                "Night Harbor S01/Featurettes/Making the harbour.mkv".into(),
                true
            ),
            ("Night Harbor S01/Night.Harbor.S01E02.mkv".into(), false),
            (
                "Night Harbor S01/Sample/night.harbor.s01e02.mkv".into(),
                true
            ),
        ]
    );
    let subtitles: Vec<(String, Option<String>, Option<String>, bool)> = listing
        .subtitles
        .iter()
        .map(|s| {
            (
                s.relative_path.clone(),
                s.video.map(name),
                s.language.clone(),
                s.forced,
            )
        })
        .collect();
    let episode = Some("Night Harbor S01/Night.Harbor.S01E02.mkv".to_string());
    assert_eq!(
        subtitles,
        [
            (
                "Night Harbor S01/Night.Harbor.S01E02.en.forced.srt".into(),
                episode.clone(),
                Some("eng".into()),
                true
            ),
            (
                "Night Harbor S01/Subs/Night.Harbor.S01E02/2_French.srt".into(),
                episode,
                Some("fre".into()),
                false
            ),
            ("stray.srt".into(), None, None, false),
        ]
    );
    assert!(
        listing
            .languages
            .iter()
            .any(|l| l.code == "eng" && l.name == "English")
    );

    // The extras go with the series, and the sample isn't a second S01E02.
    let groups = import_plan::plan(&lib.pool, &provider, 0.85, library, &listing)
        .await
        .unwrap();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].title, "Night Harbor");
    assert_eq!(groups[0].rows.len(), 3);
    let issues: Vec<Option<String>> = groups[0]
        .rows
        .iter()
        .filter(|r| listing.files[r.file].extra.is_none())
        .map(|r| r.issue.as_ref().map(|i| i.code.clone()))
        .collect();
    assert_eq!(issues, [None]);
}

#[tokio::test]
async fn a_name_that_says_its_part_keeps_it() {
    let lib = Lib::new().await;
    let pilot = lib.episode(1, 1).await;
    let source = lib.download("Night.Harbor.S01E01.CD1.mkv");
    let r = lib
        .import(&source, &[pilot], TransferMode::Copy, false)
        .await;
    assert_eq!(r.path, "Night Harbor/Season 01/Night.Harbor.S01E01.CD1.mkv");
}

#[tokio::test]
async fn new_folders_get_the_ids_the_layout_asks_for() {
    use cabinet_core::{import_plan, imports};

    let lib = Lib::new().await;
    library::update_root(
        &lib.pool,
        lib.adaptive,
        RootChanges {
            layout_template: Some(
                "{series} [tmdbid-{tmdb}] [tvdbid-{tvdb}] [imdbid-{imdb}]/{filename}",
            ),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    // In the library; it has no IMDb ID.
    let folder = organize::item_destination(&lib.pool, lib.series)
        .await
        .unwrap();
    assert_eq!(
        Path::new(&folder),
        lib.path("adaptive/Night Harbor [tmdbid-99010] [tvdbid-399010]")
    );

    // Not added yet: the import sheet shows the same.
    lib.download("Glass.Orchard.S01E03.mkv");
    let library: i64 = sqlx::query_scalar("SELECT library_id FROM library_root WHERE id = ?")
        .bind(lib.adaptive)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let provider = Provider::Fake(Arc::new(
        Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
    ));
    let downloads = lib.path("downloads");
    let listing = imports::list(&lib.pool, library, downloads.to_str().unwrap(), 0)
        .await
        .unwrap();
    let groups = import_plan::plan(&lib.pool, &provider, 0.85, library, &listing)
        .await
        .unwrap();
    assert_eq!(
        groups[0].folder.as_deref().map(Path::new),
        Some(
            lib.path("adaptive/Glass Orchard [tmdbid-99001] [tvdbid-401001]")
                .as_path()
        )
    );
}

/// Night Harbor's pilot in the adaptive root, with an .nfo, in a folder without IDs.
async fn series_folder_to_rename(lib: &Lib) -> i64 {
    let r = lib
        .import(
            &lib.download("Night.Harbor.S01E01.mkv"),
            &[lib.episode(1, 1).await],
            TransferMode::Copy,
            false,
        )
        .await;
    fs::write(lib.path("adaptive/Night Harbor/tvshow.nfo"), "nfo").unwrap();
    r.file_id
}

async fn set_layout(lib: &Lib, template: &str) {
    library::update_root(
        &lib.pool,
        lib.adaptive,
        RootChanges {
            layout_template: Some(template),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

async fn location(lib: &Lib) -> String {
    sqlx::query_scalar("SELECT path FROM series_location WHERE series_item_id = ? AND root_id = ?")
        .bind(lib.series)
        .bind(lib.adaptive)
        .fetch_one(&lib.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn organising_renames_the_series_folder_with_everything_in_it() {
    let lib = Lib::new().await;
    let file = series_folder_to_rename(&lib).await;
    set_layout(
        &lib,
        "{letter}/{series} [tmdbid-{tmdb}]/Season {season:00}/{series} - S{season:00}E{episode:00}.{ext}",
    )
    .await;

    let preview = organize::preview_organize(&lib.pool, OrganizeScope::Root(lib.adaptive))
        .await
        .unwrap();
    let group = &preview.groups[0];
    let folder = group.folder.clone().unwrap();
    assert_eq!(
        (folder.from.as_str(), folder.to.as_str()),
        ("Night Harbor", "N/Night Harbor [tmdbid-99010]")
    );
    assert_eq!(
        group.moves[0].to, "Night Harbor/Season 01/Night Harbor - S01E01.mkv",
        "files are renamed in the folder as it is"
    );
    assert_eq!(preview.in_place, 0);

    // A stale or escaping rename fails on its own.
    let stale = organize::FolderRename {
        from: "Elsewhere".into(),
        ..folder.clone()
    };
    let escaping = organize::FolderRename {
        to: "../Night Harbor".into(),
        ..folder.clone()
    };
    let done = organize::apply_organize(&lib.pool, &group.moves, &[stale, escaping, folder])
        .await
        .unwrap();
    assert_eq!((done.moved.len(), done.renamed_folders.len()), (1, 1));
    assert_eq!(done.failed_folders.len(), 2, "{:?}", done.failed_folders);

    let new = "N/Night Harbor [tmdbid-99010]";
    assert!(!lib.path("adaptive/Night Harbor").exists());
    assert!(lib.path(&format!("adaptive/{new}/tvshow.nfo")).exists());
    let path: String = sqlx::query_scalar("SELECT relative_path FROM media_file WHERE id = ?")
        .bind(file)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    assert_eq!(path, format!("{new}/Season 01/Night Harbor - S01E01.mkv"));
    assert!(lib.path("adaptive").join(&path).exists());
    assert_eq!(location(&lib).await, new);

    // Nothing is left to do, and a scan finds everything where it's stored.
    cabinet_core::scan::scan_root(&lib.pool, lib.adaptive)
        .await
        .unwrap();
    let after = organize::preview_organize(&lib.pool, OrganizeScope::Root(lib.adaptive))
        .await
        .unwrap();
    assert!(after.groups.is_empty(), "{:?}", after.groups);
    assert_eq!((after.files, after.in_place), (1, 1));

    // One series at a time, back out of the letter: the empty level goes.
    set_layout(
        &lib,
        "{series} [tvdbid-{tvdb}]/Season {season:00}/{filename}",
    )
    .await;
    let plan = organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert_eq!(plan.folders.len(), 1, "{:?}", plan.skipped);
    assert_eq!(location(&lib).await, "Night Harbor [tvdbid-399010]");
    assert!(!lib.path("adaptive/N").exists());

    // A layout without IDs doesn't take them out of the name.
    set_layout(&lib, "{series}/Season {season:00}/{filename}").await;
    let plan = organize::organize(&lib.pool, lib.series, true)
        .await
        .unwrap();
    assert!(plan.folders.is_empty() && plan.moves.is_empty());
}

#[tokio::test]
async fn a_series_folder_stays_when_its_new_name_is_taken_or_it_is_shared() {
    let lib = Lib::new().await;
    series_folder_to_rename(&lib).await;
    set_layout(
        &lib,
        "{series} [tmdbid-{tmdb}]/Season {season:00}/{filename}",
    )
    .await;
    let taken = lib.path("adaptive/Night Harbor [tmdbid-99010]");
    fs::create_dir_all(&taken).unwrap();
    let plan = organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert!(plan.folders.is_empty());
    assert!(
        plan.skipped[0].contains("already exists"),
        "{:?}",
        plan.skipped
    );
    assert_eq!(location(&lib).await, "Night Harbor");
    fs::remove_dir(&taken).unwrap();

    // Another series' folder inside it.
    let provider = Provider::Fake(Arc::new(
        Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
    ));
    let other = cabinet_core::items::add(&lib.pool, &provider, "series", "99001", None, true, None)
        .await
        .unwrap()
        .item_id;
    sqlx::query(
        "INSERT INTO series_location (series_item_id, root_id, library_id, path)
         SELECT ?, id, library_id, 'Night Harbor/Glass Orchard' FROM library_root WHERE id = ?",
    )
    .bind(other)
    .bind(lib.adaptive)
    .execute(&lib.pool)
    .await
    .unwrap();
    let plan = organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert!(plan.folders.is_empty());
    assert!(
        plan.skipped[0].contains("another series"),
        "{:?}",
        plan.skipped
    );
    assert!(lib.path("adaptive/Night Harbor/tvshow.nfo").exists());
}

/// A download as a link to the real file elsewhere, as some tools leave them.
#[cfg(unix)]
fn linked_download(lib: &Lib, name: &str, relative: bool) -> (PathBuf, PathBuf) {
    let real = lib.path(&format!("store/{name}"));
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::write(&real, format!("real {name}").repeat(30)).unwrap();
    let link = lib.path(&format!("downloads/{name}"));
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    let target = if relative {
        PathBuf::from(format!("../store/{name}"))
    } else {
        real.clone()
    };
    std::os::unix::fs::symlink(target, &link).unwrap();
    (link, real)
}

#[cfg(unix)]
#[tokio::test]
async fn importing_a_link_brings_in_the_file_it_points_to() {
    let lib = Lib::new().await;
    lib.name_files_on_adaptive().await;
    let episode = lib.episode(1, 1).await;
    let old = lib.download("Night.Harbor.S01E01.480p.mkv");
    let old = lib
        .import(&old, &[episode], TransferMode::Move, false)
        .await;
    let mut before = lib.path("adaptive").join(&old.path);

    for (n, mode) in [
        TransferMode::Hardlink,
        TransferMode::Copy,
        TransferMode::Move,
    ]
    .into_iter()
    .enumerate()
    {
        for relative in [false, true] {
            let name = format!("Night.Harbor.S01E01.v{n}{relative}.mkv");
            let (link, real) = linked_download(&lib, &name, relative);
            let (subtitle, _) = linked_download(&lib, &name.replace(".mkv", ".en.srt"), relative);
            let r = lib.import(&link, &[episode], mode, true).await;

            let placed = lib.path("adaptive").join(&r.path);
            assert!(!placed.is_symlink(), "{mode:?} {relative}");
            assert_eq!(fs::read(&placed).unwrap(), fs::read(&real).unwrap());
            assert_eq!(r.sidecars.len(), 1);
            assert!(!lib.path("adaptive").join(&r.sidecars[0]).is_symlink());
            assert!(before == placed || !before.exists());
            // Moving takes the links, and only them.
            let moved = mode == TransferMode::Move;
            assert_eq!(link.is_symlink(), !moved);
            assert_eq!(subtitle.is_symlink(), !moved);
            if moved {
                assert_eq!(r.transfer, TransferMode::Hardlink);
            }
            before = placed;
        }
    }

    // Scans find it: it's a file like any other.
    cabinet_core::scan::scan_root(&lib.pool, lib.adaptive)
        .await
        .unwrap();
    let missing: i64 =
        sqlx::query_scalar("SELECT count(*) FROM media_file WHERE status = 'missing'")
            .fetch_one(&lib.pool)
            .await
            .unwrap();
    assert_eq!(missing, 0);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_to_another_kind_of_file_is_refused() {
    let lib = Lib::new().await;
    let episode = lib.episode(1, 1).await;
    let downloads = lib.path("downloads");
    fs::create_dir_all(&downloads).unwrap();
    let link = downloads.join("Night.Harbor.S01E01.mkv");
    std::os::unix::fs::symlink(lib.path("cabinet.db"), &link).unwrap();
    let import = |source: PathBuf| {
        let pool = lib.pool.clone();
        async move {
            let options = options(TransferMode::Copy, false, false);
            organize::import_file(&pool, &prober(), &source, &[episode], options).await
        }
    };
    let err = import(link).await.unwrap_err();
    assert!(err.to_string().contains("isn't a video"), "{err}");

    // A subtitle that links to one is left behind, and its video comes.
    let video = lib.download("Night.Harbor.S01E01.720p.mkv");
    std::os::unix::fs::symlink(
        lib.path("cabinet.db"),
        video.with_file_name("Night.Harbor.S01E01.720p.en.srt"),
    )
    .unwrap();
    assert!(import(video).await.unwrap().sidecars.is_empty());
}

#[tokio::test]
async fn files_in_a_library_are_not_imported() {
    let lib = Lib::new().await;
    let episode = lib.episode(1, 1).await;
    let kept = lib.path("readonly/Night Harbor/Night.Harbor.S01E02.mkv");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::write(&kept, "someone else's").unwrap();
    let mut sources = vec![kept.clone()];
    #[cfg(unix)]
    {
        let link = lib.path("linked.S01E02.mkv");
        std::os::unix::fs::symlink(&kept, &link).unwrap();
        sources.push(link);
    }
    for source in sources {
        for mode in [TransferMode::Move, TransferMode::Hardlink] {
            let options = options(mode, false, false);
            let err = organize::import_file(&lib.pool, &prober(), &source, &[episode], options)
                .await
                .unwrap_err();
            assert!(err.to_string().contains("already in a library"), "{err}");
        }
    }
    assert!(kept.exists());
}

#[tokio::test]
async fn a_title_that_starts_with_a_dot_gets_a_folder_scans_find() {
    let lib = Lib::new().await;
    sqlx::query("UPDATE item SET title = '.hack//SIGN' WHERE id = ?")
        .bind(lib.series)
        .execute(&lib.pool)
        .await
        .unwrap();
    let scan = async || {
        cabinet_core::scan::scan_root(&lib.pool, lib.adaptive)
            .await
            .unwrap();
        let status: String = sqlx::query_scalar("SELECT status FROM media_file")
            .fetch_one(&lib.pool)
            .await
            .unwrap();
        status
    };
    // Imported, and then renamed from a folder with another name.
    let r = lib
        .import(
            &lib.download("hack.S01E01.mkv"),
            &[lib.episode(1, 1).await],
            TransferMode::Copy,
            false,
        )
        .await;
    assert_eq!(r.path, "hack--SIGN/Season 01/hack.S01E01.mkv");
    assert_eq!(scan().await, "present");

    set_layout(&lib, "{letter}/{series}/Season {season:00}/{filename}").await;
    organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert_eq!(location(&lib).await, "H/hack--SIGN");
    assert_eq!(scan().await, "present");
}

/// Each file's row below the folder renamed in these tests: status and path.
async fn rows(lib: &Lib) -> Vec<(i64, String, String)> {
    sqlx::query_as("SELECT id, status, relative_path FROM media_file ORDER BY id")
        .fetch_all(&lib.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn renaming_a_folder_leaves_deleted_episodes_missing() {
    let lib = Lib::new().await;
    let first = lib.episode(1, 1).await;
    let second = lib.episode(1, 2).await;
    series_folder_to_rename(&lib).await;
    let gone = lib.download("Night.Harbor.S01E02.mkv");
    lib.import(&gone, &[second], TransferMode::Copy, false)
        .await;
    // Both are deleted by hand, and the first is added again by the same name.
    let season = lib.path("adaptive/Night Harbor/Season 01");
    for name in ["Night.Harbor.S01E01.mkv", "Night.Harbor.S01E02.mkv"] {
        fs::remove_file(season.join(name)).unwrap();
    }
    // Something has to be left, or the scan takes the folder for unmounted.
    let other = lib.download("Night.Harbor.S01E03.mkv");
    lib.import(
        &other,
        &[lib.episode(1, 3).await],
        TransferMode::Copy,
        false,
    )
    .await;
    cabinet_core::scan::scan_root(&lib.pool, lib.adaptive)
        .await
        .unwrap();
    let again = lib.download("Night.Harbor.S01E01.mkv");
    lib.import(&again, &[first], TransferMode::Copy, false)
        .await;
    let statuses = async || -> Vec<String> { rows(&lib).await.into_iter().map(|r| r.1).collect() };
    let before = ["missing", "missing", "present", "present"];
    assert_eq!(statuses().await, before);

    set_layout(
        &lib,
        "{series} [tmdbid-{tmdb}]/Season {season:00}/{filename}",
    )
    .await;
    let plan = organize::organize(&lib.pool, lib.series, false)
        .await
        .unwrap();
    assert_eq!(plan.folders.len(), 1, "{:?}", plan.skipped);
    let new = "Night Harbor [tmdbid-99010]";
    assert_eq!(location(&lib).await, new);
    assert_eq!(statuses().await, before);
    assert!(rows(&lib).await.iter().all(|r| r.2.starts_with(new)));
    assert!(!lib.path("adaptive/Night Harbor").exists());
}

#[tokio::test]
async fn renaming_a_folder_brings_back_what_a_scan_just_missed() {
    let lib = Lib::new().await;
    let file = series_folder_to_rename(&lib).await;
    // As a scan leaves it that looked between the rename and saving it, with
    // an older row of the same path from before.
    sqlx::query(
        "INSERT INTO media_file (root_id, library_id, relative_path, size, mtime, status, last_seen)
         SELECT root_id, library_id, relative_path, size, mtime, 'missing', last_seen - 1000
         FROM media_file WHERE id = ?",
    )
    .bind(file)
    .execute(&lib.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE media_file SET status = 'missing' WHERE id = ?")
        .bind(file)
        .execute(&lib.pool)
        .await
        .unwrap();
    let folder = organize::FolderRename {
        root_id: lib.adaptive,
        from: "Night Harbor".into(),
        to: "Renamed".into(),
    };
    let done = organize::apply_organize(&lib.pool, &[], &[folder])
        .await
        .unwrap();
    assert_eq!(done.renamed_folders.len(), 1, "{:?}", done.failed_folders);
    let rows = rows(&lib).await;
    assert_eq!((rows[0].0, rows[0].1.as_str()), (file, "present"));
    assert_eq!(rows[1].1, "missing");
}

#[tokio::test]
async fn a_folder_goes_back_when_its_new_name_cant_be_saved() {
    let lib = Lib::new().await;
    series_folder_to_rename(&lib).await;
    let before = rows(&lib).await;
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE UPDATE ON series_location
         BEGIN SELECT RAISE(ABORT, 'refused'); END",
    )
    .execute(&lib.pool)
    .await
    .unwrap();
    let folder = organize::FolderRename {
        root_id: lib.adaptive,
        from: "Night Harbor".into(),
        to: "N/Night Harbor".into(),
    };
    assert!(
        organize::apply_organize(&lib.pool, &[], &[folder])
            .await
            .is_err()
    );
    assert!(lib.path("adaptive/Night Harbor/tvshow.nfo").exists());
    assert!(!lib.path("adaptive/N").exists());
    assert_eq!(rows(&lib).await, before);
    assert_eq!(location(&lib).await, "Night Harbor");
}
