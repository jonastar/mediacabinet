//! Imports that replace the file an episode or movie has: what goes, and what
//! must stay. And that Organise agrees with the names an import gave.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cabinet_core::library::{self, NewRoot, RootChanges};
use cabinet_core::metadata::Provider;
use cabinet_core::metadata::fake::Catalog;
use cabinet_core::organize::{
    self, ImportOptions, ImportResult, Naming, OrganizeError, TransferMode,
};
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

    /// Imports it by the layout as another version, keeping what's there.
    async fn keep(&self, name: &str, items: &[i64]) -> Result<ImportResult, OrganizeError> {
        let source = self.path(&format!("downloads/{name}"));
        if !source.exists() {
            self.write(&format!("downloads/{name}"), name);
        }
        let options = ImportOptions {
            prefer: true,
            ..Default::default()
        };
        organize::import_file(&self.pool, &prober(), &source, items, options).await
    }

    async fn use_layout(&self, layout: &str) {
        let root: i64 = sqlx::query_scalar("SELECT id FROM library_root")
            .fetch_one(&self.pool)
            .await
            .unwrap();
        let changes = RootChanges {
            layout_template: Some(layout),
            ..Default::default()
        };
        library::update_root(&self.pool, root, changes)
            .await
            .unwrap();
    }

    /// What the item plays, first choice first.
    async fn versions(&self, item: i64) -> Vec<i64> {
        let versions = cabinet_core::playback::versions(&self.pool, item)
            .await
            .unwrap();
        versions.iter().map(|v| v.file_id).collect()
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
async fn a_double_episode_goes_once_both_are_replaced() {
    for order in [[1, 2], [2, 1]] {
        let (lib, _) = Lib::new("tv", SERIES).await;
        let both = [lib.episode(1).await, lib.episode(2).await];
        lib.write("downloads/nh.s01e01e02.en.srt", "old");
        let double = lib.import("nh.s01e01e02.mkv", &both).await;
        let path = lib.path("media").join(&double.path);
        let subtitle = path.with_file_name("nh.s01e01e02.en.srt");
        assert!(subtitle.exists());

        let name = |n: i64| format!("nh.s01e0{n}.1080p.mkv");
        let one = lib
            .import(&name(order[0]), &[lib.episode(order[0]).await])
            .await;
        assert_eq!(existing(&one), [path.as_path()]);
        assert!(path.exists() && subtitle.exists());

        let two = lib
            .import(&name(order[1]), &[lib.episode(order[1]).await])
            .await;
        assert_eq!(two.replaced.len(), 1);
        assert!(two.existing.is_empty(), "{:?}", two.existing);
        assert!(!path.exists() && !subtitle.exists());
        assert_eq!(lib.status(double.file_id).await, "removed");
        assert!(lib.path("media").join(&one.path).exists());
        assert!(lib.path("media").join(&two.path).exists());
    }
}

#[tokio::test]
async fn a_double_episode_goes_when_both_are_replaced_at_once() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let (first, second) = (lib.episode(1).await, lib.episode(2).await);
    let double = lib.import("nh.s01e01e02.mkv", &[first, second]).await;
    let (firsts, seconds) = ([first], [second]);
    let (one, two) = tokio::join!(
        lib.import("nh.s01e01.1080p.mkv", &firsts),
        lib.import("nh.s01e02.1080p.mkv", &seconds)
    );
    assert_eq!(one.replaced.len() + two.replaced.len(), 1);
    assert!(!lib.path("media").join(&double.path).exists());
}

#[tokio::test]
async fn a_double_episode_stays_while_one_still_needs_it() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let (first, second) = (lib.episode(1).await, lib.episode(2).await);
    // Another version of the first, that nobody said replaces the double one.
    lib.import("nh.s01e01.mkv", &[first]).await;
    let source = lib.write("downloads/nh.s01e01e02.mkv", "both");
    let options = ImportOptions {
        naming: Some(Naming::Keep),
        ..Default::default()
    };
    let double = organize::import_file(&lib.pool, &prober(), &source, &[first, second], options)
        .await
        .unwrap();
    let path = lib.path("media").join(&double.path);
    let two = lib.import("nh.s01e02.1080p.mkv", &[second]).await;
    assert!(two.replaced.is_empty());
    assert!(path.exists());

    // The second's new file is lost, so the double one is all it has.
    sqlx::query("UPDATE media_file SET status = 'missing' WHERE id = ?")
        .bind(two.file_id)
        .execute(&lib.pool)
        .await
        .unwrap();
    let one = lib.import("nh.s01e01.1080p.mkv", &[first]).await;
    assert_eq!(one.replaced.len(), 1, "only the first's own");
    assert_eq!(existing(&one), [path.as_path()]);
    assert!(path.exists());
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

#[tokio::test]
async fn several_versions_get_names_of_their_own() {
    let (lib, series) = Lib::new("tv", SERIES).await;
    lib.use_layout("{series}/S{season:00}E{episode:00} {title}.{ext}")
        .await;
    let first = lib.episode(1).await;
    let plain = lib.keep("nh.s01e01.720p.mkv", &[first]).await.unwrap();
    assert!(!plain.path.contains(" - "), "{}", plain.path);
    let stem = plain.path.strip_suffix(".mkv").unwrap();

    // Another extension would share its subtitles, so that gets a name too.
    lib.write("downloads/nh.s01e01.1080p.en.srt", "1080p");
    let tall = lib.keep("nh.s01e01.1080p.mp4", &[first]).await.unwrap();
    assert_eq!(tall.path, format!("{stem} - 1080p.mp4"));
    assert_eq!(tall.sidecars, [format!("{stem} - 1080p.en.srt")]);
    assert!(tall.replaced.is_empty());
    // Each version has its own, without waiting for a scan.
    let versions = cabinet_core::playback::versions(&lib.pool, first)
        .await
        .unwrap();
    let subtitles: Vec<(i64, usize)> = versions
        .iter()
        .map(|v| (v.file_id, v.subtitles.len()))
        .collect();
    assert_eq!(subtitles, [(tall.file_id, 1), (plain.file_id, 0)]);
    let other = lib.keep("nh.s01e01.1080p.WEB.mkv", &[first]).await.unwrap();
    assert_eq!(other.path, format!("{stem} - version 2.mkv"));

    // Tried again, as after a lost connection: it's there already.
    for name in ["nh.s01e01.720p.mkv", "nh.s01e01.1080p.mp4"] {
        let again = lib.keep(name, &[first]).await.unwrap_err();
        assert!(matches!(again, OrganizeError::Conflict(_)), "{again}");
    }

    // But not when it turns out to have another episode too.
    let both = [first, lib.episode(2).await];
    let corrected = lib.keep("nh.s01e01.720p.mkv", &both).await.unwrap();
    organize::delete_file(&lib.pool, corrected.file_id)
        .await
        .unwrap();

    let plan = organize::organize(&lib.pool, series, true).await.unwrap();
    assert!(plan.moves.is_empty(), "{:?}", plan.moves);
    assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);

    // Alone again, a version gets the plain name back.
    for file in [plain.file_id, other.file_id] {
        organize::delete_file(&lib.pool, file).await.unwrap();
    }
    let plan = organize::organize(&lib.pool, series, true).await.unwrap();
    assert_eq!(plan.moves.len(), 1);
    assert_eq!(plan.moves[0].to, format!("{stem}.mp4"));
}

#[tokio::test]
async fn a_file_replaced_by_one_of_the_same_name_goes() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    lib.use_layout("{series}/S{season:00}E{episode:00} {title}.{ext}")
        .await;
    let first = lib.episode(1).await;
    let old = lib.keep("nh.s01e01.720p.mkv", &[first]).await.unwrap();
    let source = lib.write("downloads/nh.s01e01.1080p.mkv", "new");
    let options = ImportOptions {
        replace: true,
        ..Default::default()
    };
    let new = organize::import_file(&lib.pool, &prober(), &source, &[first], options)
        .await
        .unwrap();
    assert_eq!(new.replaced.len(), 1);
    assert!(!lib.path("media").join(&old.path).exists());
    assert_eq!(lib.versions(first).await, [new.file_id]);
}

#[tokio::test]
async fn a_file_can_take_the_place_of_one_just_gone() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let first = lib.episode(1).await;
    lib.write("downloads/nh.s01e01.en.srt", "old");
    let old = lib.import("nh.s01e01.mkv", &[first]).await;
    let path = lib.path("media").join(&old.path);
    // No scan has looked since.
    fs::remove_file(&path).unwrap();
    fs::remove_file(lib.path("downloads/nh.s01e01.en.srt")).unwrap();
    lib.write("downloads/nh.s01e01.mkv", "a better one");

    let new = lib.import("nh.s01e01.mkv", &[first]).await;
    assert_eq!(new.path, old.path);
    assert_eq!(fs::read(&path).unwrap(), b"a better one");
    assert_eq!(lib.versions(first).await, [new.file_id]);
    assert_eq!(lib.status(old.file_id).await, "removed");
    assert!(
        !path.with_extension("en.srt").exists(),
        "the old one's subtitles"
    );
}

#[tokio::test]
async fn a_name_taken_by_something_else_is_still_refused() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let first = lib.episode(1).await;
    let there = lib.keep("nh.s01e01.mkv", &[first]).await.unwrap();
    organize::delete_file(&lib.pool, there.file_id)
        .await
        .unwrap();
    lib.write(&format!("media/{}", there.path), "nobody knows this one");
    let err = lib.keep("nh.s01e01.mkv", &[first]).await.unwrap_err();
    assert!(matches!(err, OrganizeError::Conflict(_)), "{err}");
}

#[tokio::test]
async fn the_newest_import_plays_first_until_another_is_chosen() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let (first, second) = (lib.episode(1).await, lib.episode(2).await);
    // The largest, so it would play first by itself.
    let double = lib
        .keep("nh.s01e01e02.a.much.longer.name.mkv", &[first, second])
        .await
        .unwrap();
    let single = lib.keep("nh.s01e02.mkv", &[second]).await.unwrap();
    assert_eq!(lib.versions(first).await, [double.file_id]);
    assert_eq!(lib.versions(second).await, [single.file_id, double.file_id]);

    // Another cut isn't a better version of this one.
    lib.keep("nh.s01e02.{edition-Extended}.mkv", &[second])
        .await
        .unwrap();
    assert_eq!(lib.versions(second).await[0], single.file_id);

    cabinet_core::matcher::review::prefer(&lib.pool, double.file_id, second)
        .await
        .unwrap();
    assert_eq!(lib.versions(second).await[0], double.file_id);
    let not_linked = cabinet_core::matcher::review::prefer(&lib.pool, single.file_id, first).await;
    assert!(not_linked.is_err());
    assert_eq!(lib.versions(second).await[0], double.file_id);
}

#[tokio::test]
async fn deleting_a_file_leaves_the_others_subtitles() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let first = lib.episode(1).await;
    for name in ["nh.s01e01", "nh.s01e01.1080p"] {
        lib.write(&format!("downloads/{name}.en.srt"), name);
    }
    let plain = lib.keep("nh.s01e01.mkv", &[first]).await.unwrap();
    let tall = lib.keep("nh.s01e01.1080p.mkv", &[first]).await.unwrap();
    let folder = lib.path("media").join(&plain.path);
    let folder = folder.parent().unwrap();

    organize::delete_file(&lib.pool, plain.file_id)
        .await
        .unwrap();
    assert!(!folder.join("nh.s01e01.mkv").exists());
    assert!(!folder.join("nh.s01e01.en.srt").exists());
    assert!(folder.join("nh.s01e01.1080p.mkv").exists());
    assert!(folder.join("nh.s01e01.1080p.en.srt").exists());
    assert_eq!(lib.status(plain.file_id).await, "removed");
    assert_eq!(lib.versions(first).await, [tall.file_id]);

    // Gone already, or not there to delete just now.
    let again = organize::delete_file(&lib.pool, plain.file_id).await;
    assert!(matches!(again, Err(OrganizeError::NotFound)));
    fs::remove_file(folder.join("nh.s01e01.1080p.mkv")).unwrap();
    let away = organize::delete_file(&lib.pool, tall.file_id).await;
    assert!(matches!(away, Err(OrganizeError::Conflict(_))));
    assert_eq!(lib.status(tall.file_id).await, "present");
}

#[tokio::test]
async fn subtitles_stay_while_a_video_has_their_name() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let first = lib.episode(1).await;
    let mkv = lib.keep("nh.s01e01.mkv", &[first]).await.unwrap();
    let folder = lib.path("media").join(&mkv.path);
    let folder = folder.parent().unwrap().to_path_buf();
    fs::write(folder.join("nh.s01e01.mp4"), "the other version").unwrap();
    fs::write(folder.join("nh.s01e01.en.srt"), "both's").unwrap();

    organize::delete_file(&lib.pool, mkv.file_id).await.unwrap();
    assert!(!folder.join("nh.s01e01.mkv").exists());
    assert!(folder.join("nh.s01e01.en.srt").exists());

    // The same when an import replaces one of them.
    let mkv = lib.keep("nh.s01e01.mkv", &[first]).await.unwrap();
    let new = lib.import("nh.s01e01.1080p.mkv", &[first]).await;
    assert_eq!(new.replaced.len(), 1);
    assert!(!lib.path("media").join(&mkv.path).exists());
    assert!(folder.join("nh.s01e01.en.srt").exists());
}

#[tokio::test]
async fn files_in_a_read_only_folder_are_never_deleted() {
    let (lib, _) = Lib::new("tv", SERIES).await;
    let root = lib.root("archive", true).await;
    let video = lib.write("archive/nh.s01e01.mkv", "old");
    cabinet_core::scan::scan_root(&lib.pool, root)
        .await
        .unwrap();
    let file: i64 = sqlx::query_scalar("SELECT id FROM media_file WHERE root_id = ?")
        .bind(root)
        .fetch_one(&lib.pool)
        .await
        .unwrap();
    let refused = organize::delete_file(&lib.pool, file).await;
    assert!(matches!(refused, Err(OrganizeError::Invalid(_))));
    assert!(video.exists());
}

/// Changes a path's permissions, restoring them on drop so cleanup works.
#[cfg(unix)]
struct Mode(PathBuf, fs::Permissions);

#[cfg(unix)]
impl Mode {
    /// None when it makes no difference, as for root.
    fn set(path: &Path, mode: u32) -> Option<Mode> {
        use std::os::unix::fs::PermissionsExt;
        let before = fs::metadata(path).unwrap().permissions();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        let guard = Mode(path.to_path_buf(), before);
        let allowed = if path.is_dir() {
            let probe = path.join("probe");
            fs::write(&probe, "").and_then(|()| fs::remove_file(&probe))
        } else {
            fs::read(path).map(|_| ())
        };
        if allowed.is_ok() {
            eprintln!("skipping: running with permissions that bypass chmod");
            return None;
        }
        Some(guard)
    }
}

#[cfg(unix)]
impl Drop for Mode {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, self.1.clone());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn an_import_without_access_says_where() {
    let (lib, film) = Lib::new("movies", MOVIE).await;
    let source = lib.write("downloads/film.mkv", "film");
    let import = async |mode| {
        let options = ImportOptions {
            mode,
            ..Default::default()
        };
        let done = organize::import_file(&lib.pool, &prober(), &source, &[film], options).await;
        let err = done.unwrap_err();
        assert!(matches!(err, OrganizeError::File(_)), "{err:?}");
        err.to_string()
    };
    let media = lib.path("media");
    let downloads = lib.path("downloads");

    let Some(locked) = Mode::set(&media, 0o555) else {
        return;
    };
    let message = format!("The server isn't allowed to write to {}.", media.display());
    for mode in [
        TransferMode::Hardlink,
        TransferMode::Copy,
        TransferMode::Move,
    ] {
        assert_eq!(import(mode).await, message);
    }
    drop(locked);

    // The movie's own folder, made by someone else.
    let preview = organize::item_destination(&lib.pool, film).await.unwrap();
    let folder = media.join(&preview);
    fs::create_dir_all(&folder).unwrap();
    let locked = Mode::set(&folder, 0o555);
    let message = format!("The server isn't allowed to write to {}.", folder.display());
    for mode in [
        TransferMode::Hardlink,
        TransferMode::Copy,
        TransferMode::Move,
    ] {
        assert_eq!(import(mode).await, message);
    }
    drop(locked);

    let locked = Mode::set(&source, 0o000);
    assert_eq!(
        import(TransferMode::Copy).await,
        format!("The server isn't allowed to read {}.", source.display())
    );
    drop(locked);

    let locked = Mode::set(&downloads, 0o555);
    assert_eq!(
        import(TransferMode::Move).await,
        format!(
            "The server isn't allowed to remove files from {}.",
            downloads.display()
        )
    );
    drop(locked);

    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "nothing is left");
    assert!(source.exists());
}
