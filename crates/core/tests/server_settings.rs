//! The server's name, public address and banner.

use cabinet_core::server_settings::{self, Changes, DEFAULT_NAME, MotdTone};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    (dir, pool)
}

#[tokio::test]
async fn nothing_is_set_on_a_new_server() {
    let (_dir, pool) = db().await;
    let saved = server_settings::saved(&pool).await.unwrap();
    assert_eq!(saved, server_settings::Saved::default());
    assert_eq!(saved.motd(), None);
}

#[tokio::test]
async fn changes_are_saved_and_reported() {
    let (_dir, pool) = db().await;
    let changes = Changes {
        name: Some("  The Den ".into()),
        public_url: Some("https://media.example.com/".into()),
        motd: Some("Down for upgrades on Sunday".into()),
        motd_tone: Some(MotdTone::Warning),
    };
    let changed = server_settings::update(&pool, &changes, 100).await.unwrap();
    assert_eq!(changed, ["name", "public_url", "motd"]);
    let saved = server_settings::saved(&pool).await.unwrap();
    assert_eq!(saved.name.as_deref(), Some("The Den"));
    assert_eq!(
        saved.public_url.as_deref(),
        Some("https://media.example.com")
    );
    let motd = saved.motd().unwrap();
    assert_eq!(motd.message, "Down for upgrades on Sunday");
    assert_eq!(motd.tone, MotdTone::Warning);
    assert_eq!(motd.changed_at, 100);

    // The same again changes nothing, so the banner isn't shown again.
    let changed = server_settings::update(&pool, &changes, 200).await.unwrap();
    assert!(changed.is_empty());
    let saved = server_settings::saved(&pool).await.unwrap();
    assert_eq!(saved.motd().unwrap().changed_at, 100);

    // Leaving a setting out keeps it; blank clears it.
    let clear = Changes {
        name: Some(DEFAULT_NAME.into()),
        motd: Some(" ".into()),
        ..Changes::default()
    };
    let changed = server_settings::update(&pool, &clear, 300).await.unwrap();
    assert_eq!(changed, ["name", "motd"]);
    let saved = server_settings::saved(&pool).await.unwrap();
    assert_eq!(saved.name, None);
    assert_eq!(
        saved.public_url.as_deref(),
        Some("https://media.example.com")
    );
    assert_eq!(saved.motd(), None);
}

#[tokio::test]
async fn invalid_settings_change_nothing() {
    let (_dir, pool) = db().await;
    let changes = Changes {
        name: Some("Den".into()),
        public_url: Some("https://media.example.com/cabinet".into()),
        ..Changes::default()
    };
    assert!(server_settings::update(&pool, &changes, 1).await.is_err());
    let long = Changes {
        motd: Some("x".repeat(server_settings::MOTD_MAX + 1)),
        ..Changes::default()
    };
    assert!(server_settings::update(&pool, &long, 1).await.is_err());
    let saved = server_settings::saved(&pool).await.unwrap();
    assert_eq!(saved, server_settings::Saved::default());
}
