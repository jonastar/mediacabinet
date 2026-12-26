//! Browsing the server's files: listings with library folders and inboxes
//! marked, places, and importing a single video.

use std::fs;
use std::path::Path;

use cabinet_core::browse;
use cabinet_core::library::{self, NewRoot};

#[tokio::test]
async fn listings_mark_library_folders_and_inboxes_and_list_videos() {
    let dir = tempfile::tempdir().unwrap();
    let base = cabinet_core::scan::canonical(dir.path()).await.unwrap();
    let pool = cabinet_core::db::open(&base.join("cabinet.db"))
        .await
        .unwrap();
    for f in [
        "media/tv/Show/a.mkv",
        "downloads/b.mkv",
        "downloads/c.txt",
        "downloads/.d.mkv",
    ] {
        let p = base.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }
    fs::create_dir_all(base.join(".hidden")).unwrap();
    let tv = library::create(&pool, "TV", "tv").await.unwrap();
    let tv_path = base.join("media/tv");
    library::add_root(
        &pool,
        tv.id,
        NewRoot {
            path: tv_path.to_str().unwrap(),
            read_only: true,
            layout_template: "{series}/{filename}",
            new_items: false,
        },
    )
    .await
    .unwrap();
    library::set_inbox(&pool, tv.id, Some(base.join("downloads").to_str().unwrap()))
        .await
        .unwrap();

    let top = browse::list(&pool, base.to_str().unwrap(), true)
        .await
        .unwrap();
    let names: Vec<(&str, &str)> = top
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.kind.as_str()))
        .collect();
    assert_eq!(names, [("downloads", "folder"), ("media", "folder")]);
    let inbox = top.entries[0].mark.as_ref().unwrap();
    assert_eq!(
        (inbox.kind.as_str(), inbox.library_name.as_str()),
        ("inbox", "TV")
    );
    assert_eq!(Path::new(&top.crumbs.last().unwrap().path), base);
    assert!(top.within.is_none());

    let media = browse::list(&pool, base.join("media").to_str().unwrap(), false)
        .await
        .unwrap();
    let mark = media.entries[0].mark.as_ref().unwrap();
    assert_eq!(
        (mark.kind.as_str(), mark.read_only),
        ("library_folder", true)
    );

    let show = browse::list(&pool, tv_path.join("Show").to_str().unwrap(), true)
        .await
        .unwrap();
    assert_eq!(show.entries[0].kind, "video");
    assert_eq!(show.entries[0].size, Some(1));
    // As paths: `/` and `\` are the same on Windows then.
    assert_eq!(Path::new(&show.within.unwrap().path), tv_path);

    let downloads = browse::list(&pool, base.join("downloads").to_str().unwrap(), false)
        .await
        .unwrap();
    assert!(downloads.entries.is_empty(), "videos only when asked for");
    assert!(browse::list(&pool, "relative/path", false).await.is_err());

    let places = browse::places(&pool, base.join("cache")).await.unwrap();
    let ours: Vec<&str> = places
        .places
        .iter()
        .filter(|p| p.kind == "library_folder" || p.kind == "inbox")
        .map(|p| p.kind.as_str())
        .collect();
    assert_eq!(ours, ["inbox", "library_folder"]);

    // The import tool takes a single video too.
    let movies = library::create(&pool, "Movies", "movies").await.unwrap();
    let one = cabinet_core::imports::list(
        &pool,
        movies.id,
        base.join("downloads/b.mkv").to_str().unwrap(),
        120,
    )
    .await
    .unwrap();
    let files: Vec<&str> = one.files.iter().map(|f| f.relative_path.as_str()).collect();
    assert_eq!(files, ["b.mkv"]);
    assert!(
        cabinet_core::imports::list(
            &pool,
            movies.id,
            base.join("downloads/c.txt").to_str().unwrap(),
            120
        )
        .await
        .is_err()
    );
}
