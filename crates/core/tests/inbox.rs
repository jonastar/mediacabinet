//! An inbox holding more videos than are listed at once.

use std::fs;

use cabinet_core::library::{self, NewRoot};
use cabinet_core::tasks::{Kind, Scope, Services, Tasks, Trigger};

#[tokio::test]
async fn files_dealt_with_dont_hide_new_ones() {
    let dir = tempfile::tempdir().unwrap();
    let base = cabinet_core::scan::canonical(dir.path()).await.unwrap();
    let pool = cabinet_core::db::open(&base.join("cabinet.db"))
        .await
        .unwrap();
    let library = library::create(&pool, "Movies", "movies").await.unwrap().id;
    let (media, inbox) = (base.join("media"), base.join("inbox"));
    fs::create_dir_all(&media).unwrap();
    fs::create_dir_all(&inbox).unwrap();
    library::add_root(
        &pool,
        library,
        NewRoot {
            path: media.to_str().unwrap(),
            read_only: false,
            layout_template: "{movie}/{filename}",
            new_items: true,
        },
    )
    .await
    .unwrap();
    library::set_inbox(&pool, library, Some(inbox.to_str().unwrap()))
        .await
        .unwrap();
    let write = |name: &str| {
        let path = inbox.join(name);
        fs::write(&path, name).unwrap();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    };
    // More than are listed at once, all left for the review queue.
    for i in 0..1005 {
        write(&format!("a{i:04}.mkv"));
    }
    let tasks = Tasks::new(pool.clone(), Services::default());
    let run = async || {
        tasks
            .request(Kind::Inbox, Scope::Library(library), Trigger::Scheduled)
            .await
            .unwrap();
        tasks.wait_idle(Kind::Inbox, Scope::Library(library)).await;
    };
    let known = async || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM inbox_file")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let has_work = async || {
        cabinet_core::inbox::has_work(&pool, library, 0)
            .await
            .unwrap()
    };
    run().await;
    assert_eq!(known().await, 1000);
    assert!(has_work().await, "five are left");
    run().await;
    assert_eq!(known().await, 1005);
    assert!(!has_work().await);

    write("z.mkv");
    assert!(has_work().await);
    run().await;
    assert_eq!(known().await, 1006);

    // What leaves the inbox is forgotten, and only that.
    fs::remove_file(inbox.join("a0000.mkv")).unwrap();
    run().await;
    assert_eq!(known().await, 1005);
}
