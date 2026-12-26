//! Imports that replace the file an episode or movie has: what goes, and what
//! must stay. And that Organise agrees with the names an import gave.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cabinet_core::library::{self, NewRoot, RootChanges};
use cabinet_core::metadata::Provider;
use cabinet_core::metadata::fake::Catalog;
use cabinet_core::organize::{self, ImportOptions, ImportResult, Naming, TransferMode};
use cabinet_core::scan::Prober;
use sqlx::SqlitePool;
use tempfile::TempDir;

fn prober() -> Prober {
    Prober {
        program: "/nonexistent/ffprobe".into(),
        ..Prober::default()
    }
}

struct Lib {
    _dir: TempDir,
    base: PathBuf,
    pool: SqlitePool,
    library: i64,
}

impl Lib {
    /// A library with a writable folder, `media`, and the title in it.
    async fn new(kind: &str, title: (&str, &str)) -> (Lib, i64) {
        let dir = tempfile::tempdir().unwrap();
        let base = cabinet_core::scan::canonical(dir.path()).await.unwrap();
        let pool = cabinet_core::db::open(&base.join("cabinet.db"))
            .await
            .unwrap();
        let library = library::create(&pool, "Library", kind).await.unwrap().id;
        let lib = Lib {
            _dir: dir,
            base,
            pool,
            library,
        };
        lib.root("media", false).await;
        let provider = Provider::Fake(Arc::new(
            Catalog::from_json(include_str!("data/catalog.json")).unwrap(),
        ));
        let item =
            cabinet_core::items::add(&lib.pool, &provider, title.0, title.1, None, true, None)
                .await
                .unwrap()
                .item_id;
        (lib, item)
    }

    async fn root(&self, name: &str, read_only: bool) -> i64 {
        let path = self.path(name);
        let kind: String = sqlx::query_scalar("SELECT kind FROM library WHERE id = ?")
            .bind(self.library)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        let layout_template = if kind == "tv" {
            "{series}/{filename}"
        } else {
            "{movie}/{filename}"
        };
        fs::create_dir_all(&path).unwrap();
        library::add_root(
            &self.pool,
            self.library,
            NewRoot {
                path: path.to_str().unwrap(),
                read_only,
                layout_template,
                new_items: !read_only,
            },
        )
        .await
        .unwrap()
        .id
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.join(rel)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    async fn episode(&self, number: i64) -> i64 {
        sqlx::query_scalar(
            "SELECT oe.item_id FROM ordering_entry oe
             JOIN ordering o ON o.id = oe.ordering_id AND o.is_default
             JOIN ordering_season os ON os.id = oe.ordering_season_id
             WHERE os.number = 1 AND oe.episode_number = ?",
        )
        .bind(number)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Imports `downloads/{name}` under its own name, replacing what's there.
    async fn import(&self, name: &str, items: &[i64]) -> ImportResult {
        let source = self.path(&format!("downloads/{name}"));
        if !source.exists() {
            self.write(&format!("downloads/{name}"), name);
        }
        organize::import_file(
            &self.pool,
            &prober(),
            &source,
            items,
            ImportOptions {
                mode: TransferMode::Copy,
                naming: Some(Naming::Keep),
                replace: true,
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    async fn status(&self, file: i64) -> String {
        sqlx::query_scalar("SELECT status FROM media_file WHERE id = ?")
            .bind(file)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

/// The files left in place, as paths: `/` and `\` are the same on Windows then.
fn existing(result: &ImportResult) -> Vec<&Path> {
    result.existing.iter().map(Path::new).collect()
}

const SERIES: (&str, &str) = ("series", "99010");
const MOVIE: (&str, &str) = ("movie", "99020");

#[tokio::test]
async fn a_file_with_other_episodes_stays() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let (first, second) = (lib.episode(1).await, lib.episode(2).await);
    let both = lib.import("nh.s01e01e02.mkv", &[first, second]).await;
    let both_path = lib.path("media").join(&both.path);

    let better = lib.import("nh.s01e01.1080p.mkv", &[first]).await;
    assert!(both_path.exists(), "it's the second episode's only file");
    assert_eq!(lib.status(both.file_id).await, "present");
    assert!(better.replaced.is_empty());
    assert_eq!(existing(&better), [both_path.as_path()]);

    // One that covers both episodes takes its place, and the first's.
    let all = lib.import("nh.s01e01e02.2160p.mkv", &[first, second]).await;
    assert_eq!(all.replaced.len(), 2);
    assert!(!both_path.exists());
    assert!(!lib.path("media").join(&better.path).exists());
}

#[tokio::test]
async fn the_other_parts_of_a_movie_stay() {
    let (lib, movie) = Lib::new("movies", MOVIE).await;
    let whole = lib.import("The Quiet Meridian (2014).mkv", &[movie]).await;
    let one = lib
        .import("The Quiet Meridian (2014) CD1.mkv", &[movie])
        .await;
    assert_eq!(one.replaced.len(), 1, "the whole movie in one file goes");
    assert_eq!(lib.status(whole.file_id).await, "removed");

    let two = lib
        .import("The Quiet Meridian (2014) CD2.mkv", &[movie])
        .await;
    assert!(two.replaced.is_empty());
    assert!(lib.path("media").join(&one.path).exists());

    // The same part again, and then the whole movie.
    let better = lib
        .import("The Quiet Meridian (2014) 1080p CD2.mkv", &[movie])
        .await;
    assert_eq!(better.replaced.len(), 1);
    assert!(!lib.path("media").join(&two.path).exists());
    let whole = lib
        .import("The Quiet Meridian (2014) 2160p.mkv", &[movie])
        .await;
    assert_eq!(whole.replaced.len(), 2);
}

#[tokio::test]
async fn a_read_only_folder_is_left_alone() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let first = lib.episode(1).await;
    let root = lib.root("archive", true).await;
    let video = lib.write("archive/nh.s01e01.mkv", "old");
    let subtitle = lib.write("archive/nh.s01e01.en.srt", "old");
    cabinet_core::scan::scan_root(&lib.pool, root)
        .await
        .unwrap();
    let file: i64 = sqlx::query_scalar("SELECT id FROM media_file WHERE root_id = ?")
        .bind(root)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    cabinet_core::matcher::review::link_file(&lib.pool, file, &[first], false)
        .await
        .unwrap();

    let better = lib.import("nh.s01e01.1080p.mkv", &[first]).await;
    assert!(video.exists() && subtitle.exists());
    assert_eq!(lib.status(file).await, "present");
    assert_eq!(existing(&better), [video.as_path()]);
}

#[tokio::test]
async fn new_subtitles_take_the_place_of_old_ones() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let first = lib.episode(1).await;
    lib.write("downloads/nh.s01e01.en.srt", "old");
    lib.write("downloads/nh.s01e01.fr.srt", "old");
    let old = lib.import("nh.s01e01.mp4", &[first]).await;
    let folder = lib.path("media").join(&old.path);
    let folder = folder.parent().unwrap();
    assert!(folder.join("nh.s01e01.fr.srt").exists());

    // The same name with another extension, so the subtitles' names match too.
    lib.write("downloads/nh.s01e01.en.srt", "new");
    fs::remove_file(lib.path("downloads/nh.s01e01.fr.srt")).unwrap();
    fs::remove_file(lib.path("downloads/nh.s01e01.mp4")).unwrap();
    let new = lib.import("nh.s01e01.mkv", &[first]).await;
    assert_eq!(new.replaced.len(), 1);
    assert!(lib.path("media").join(&new.path).exists());
    let english = fs::read_to_string(folder.join("nh.s01e01.en.srt")).unwrap();
    assert_eq!(english, "new");
    assert!(!folder.join("nh.s01e01.fr.srt").exists());
    assert!(!folder.join("nh.s01e01.mp4").exists());
}

#[tokio::test]
async fn organising_keeps_the_names_an_import_gave() {
    let layouts = [
        (
            SERIES,
            "tv",
            "{series}/S{season:00}E{episode:00} {title}.{ext}",
        ),
        (MOVIE, "movies", "{movie}/{movie}.{ext}"),
    ];
    for (title, kind, layout) in layouts {
        let (lib, top) = Lib::new(kind, title).await;
        let root: i64 = sqlx::query_scalar("SELECT id FROM library_root")
            .fetch_one(&lib.pool)
            .await
            .unwrap();
        let changes = RootChanges {
            layout_template: Some(layout),
            ..Default::default()
        };
        library::update_root(&lib.pool, root, changes)
            .await
            .unwrap();
        let files = if kind == "tv" {
            let both = vec![lib.episode(1).await, lib.episode(2).await];
            vec![("nh.s01e01e02.mkv", both, " (multi-episode).mkv")]
        } else {
            vec![
                (
                    "The Quiet Meridian (2014) CD1.mkv",
                    vec![top],
                    " - part1.mkv",
                ),
                (
                    "The Quiet Meridian (2014) CD2.mkv",
                    vec![top],
                    " - part2.mkv",
                ),
            ]
        };
        for (name, items, ending) in files {
            let source = lib.write(&format!("downloads/{name}"), name);
            let options = ImportOptions {
                naming: Some(Naming::Layout),
                ..Default::default()
            };
            let r = organize::import_file(&lib.pool, &prober(), &source, &items, options)
                .await
                .unwrap();
            assert!(r.path.ends_with(ending), "{}", r.path);
        }
        let plan = organize::organize(&lib.pool, top, true).await.unwrap();
        assert!(plan.moves.is_empty(), "{:?}", plan.moves);
        assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
    }
}
