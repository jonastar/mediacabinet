//! Settings files: exporting a server's setup and importing it into another.

use std::path::Path;

use cabinet_core::{accounts, catalog, library, settings};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    (dir, pool)
}

const FILE: &str = r#"{
  "version": 1,
  "server": { "name": "The Den", "public_url": "https://media.example.com/" },
  "users": [
    { "name": "tester", "admin": true, "password": "correct horse" },
    { "name": "viewer", "email": "viewer@example.com" }
  ],
  "libraries": [
    {
      "name": "TV", "kind": "tv", "layout": "{series}/Season {season:00}/{filename}",
      "inbox": "inbox",
      "roots": [
        { "path": "media/tv", "new_items": true },
        { "path": "./media/old", "read_only": true, "layout": "{series}/{filename}" },
        { "path": "media/unplugged" }
      ]
    },
    { "name": "Clips", "kind": "folders", "roots": [{ "path": "media/clips" }] }
  ],
  "sign_in": {
    "guests": true,
    "providers": [{
      "key": "home", "kind": "oidc", "name": "Home", "issuer": "https://id.example.com",
      "client_id": "cabinet", "client_secret": "hush", "new_users": "pending",
      "groups_claim": "groups", "allowed_groups": ["family"], "scopes": "openid", "enabled": true
    }]
  },
  "webhooks": [{ "name": "Hook", "url": "https://hooks.example.com/x", "secret": "whsec_mine" }]
}"#;

fn folders(base: &Path) {
    for f in ["media/tv", "media/old", "media/clips", "inbox"] {
        std::fs::create_dir_all(base.join(f)).unwrap();
    }
}

async fn import(pool: &SqlitePool, base: &Path, json: &str) -> settings::Report {
    let file = settings::parse(json).unwrap();
    settings::import(pool, &file, base).await.unwrap()
}

#[tokio::test]
async fn sets_up_a_new_server() {
    let (dir, pool) = db().await;
    folders(dir.path());
    // The server has been started once, so it has its unnamed admin.
    catalog::ensure_default_user(&pool).await.unwrap();
    let report = import(&pool, dir.path(), FILE).await;

    let users = accounts::list(&pool).await.unwrap();
    let names: Vec<_> = users
        .iter()
        .map(|u| (u.name.as_str(), u.is_admin()))
        .collect();
    assert_eq!(names, [("tester", true), ("viewer", false)]);
    assert!(!accounts::setup_needed(&pool).await.unwrap());
    assert!(
        accounts::login(&pool, "tester", "correct horse")
            .await
            .is_ok()
    );

    let libraries = library::list(&pool).await.unwrap();
    let tv = libraries.iter().find(|l| l.name == "TV").unwrap();
    assert_eq!(tv.roots.len(), 2, "the unreachable folder is left out");
    assert_eq!(tv.new_items_root_id, Some(tv.roots[0].id));
    assert!(tv.roots[0].inherits_file);
    assert!(tv.roots[1].read_only);
    assert_eq!(tv.roots[1].layout_template, "{series}/{filename}");
    assert!(tv.inbox_path.is_some());
    assert!(report.warnings.iter().any(|w| w.contains("unplugged")));

    let scans: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM task WHERE kind = 'scan' AND state = 'queued' AND trigger = 'added'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(scans, 3);
    let secret: String = sqlx::query_scalar("SELECT secret FROM webhook")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(secret, "whsec_mine");
}

#[tokio::test]
async fn importing_again_changes_nothing() {
    let (dir, pool) = db().await;
    folders(dir.path());
    import(&pool, dir.path(), FILE).await;
    let before = settings::export(&pool).await.unwrap();
    let (_, session) = accounts::login(&pool, "tester", "correct horse")
        .await
        .unwrap();

    let report = import(&pool, dir.path(), FILE).await;
    assert_eq!(report.added, Vec::<String>::new());
    assert_eq!(report.updated, Vec::<String>::new());
    assert_eq!(settings::export(&pool).await.unwrap(), before);
    assert!(
        accounts::session_user(&pool, &session)
            .await
            .unwrap()
            .is_some(),
        "still signed in"
    );
}

#[tokio::test]
async fn exports_hold_no_secrets_and_import_elsewhere() {
    let (dir, pool) = db().await;
    folders(dir.path());
    import(&pool, dir.path(), FILE).await;
    // One without a quality profile stays so, rather than getting the default.
    let first = cabinet_core::library::list(&pool).await.unwrap()[0].id;
    cabinet_core::library::set_quality_profile(&pool, first, None)
        .await
        .unwrap();
    let exported = settings::export(&pool).await.unwrap();
    let json = serde_json::to_string_pretty(&exported).unwrap();
    for secret in ["correct horse", "hush", "whsec_", "argon2", "client_secret"] {
        assert!(!json.contains(secret), "{secret} in {json}");
    }

    let (_other, pool) = db().await;
    let report = import(&pool, Path::new("/"), &json).await;
    let again = settings::export(&pool).await.unwrap();
    assert_eq!(again.server, exported.server);
    assert_eq!(exported.server.name.as_deref(), Some("The Den"));
    assert_eq!(
        exported.server.public_url.as_deref(),
        Some("https://media.example.com")
    );
    assert_eq!(again.users, exported.users);
    assert_eq!(again.libraries, exported.libraries);
    assert!(again.sign_in.providers.is_empty(), "it needs its secret");
    for expected in ["tester has no password", "client_secret", "new secret"] {
        assert!(
            report.warnings.iter().any(|w| w.contains(expected)),
            "{expected}: {:?}",
            report.warnings
        );
    }
    assert!(accounts::setup_needed(&pool).await.unwrap());
    // The setup screen finishes that admin rather than adding another.
    accounts::setup(&pool, "tester", "another password")
        .await
        .unwrap();
}

#[tokio::test]
async fn refuses_newer_files_unknown_fields_and_changed_kinds() {
    assert!(settings::parse(r#"{ "version": 2, "anything": [] }"#).is_err());
    assert!(settings::parse(r#"{ "version": 1, "librarys": [] }"#).is_err());
    let (dir, pool) = db().await;
    let lib = |kind: &str| {
        format!(r#"{{ "version": 1, "libraries": [{{ "name": "A", "kind": "{kind}" }}] }}"#)
    };
    import(&pool, dir.path(), &lib("tv")).await;
    let movies = settings::parse(&lib("movies")).unwrap();
    assert!(settings::import(&pool, &movies, dir.path()).await.is_err());
}

#[tokio::test]
async fn importing_puts_libraries_in_the_files_order() {
    let (dir, pool) = db().await;
    folders(dir.path());
    let extra = library::create(&pool, "Extra", "tv").await.unwrap().id;
    import(&pool, dir.path(), FILE).await;
    let names = async || {
        let all = library::list(&pool).await.unwrap();
        all.into_iter().map(|l| l.name).collect::<Vec<_>>()
    };
    assert_eq!(names().await, ["TV", "Clips", "Extra"]);

    let all = library::list(&pool).await.unwrap();
    library::reorder(&pool, &[all[1].id, extra, all[0].id])
        .await
        .unwrap();
    import(&pool, dir.path(), FILE).await;
    assert_eq!(names().await, ["TV", "Clips", "Extra"]);
}
