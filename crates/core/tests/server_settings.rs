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
        ..Changes::default()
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

#[tokio::test]
async fn automatic_updates_have_an_hour() {
    let (_dir, pool) = db().await;
    let on = Changes {
        auto_update: Some(true),
        auto_update_hour: Some(23),
        ..Changes::default()
    };
    let changed = server_settings::update(&pool, &on, 100).await.unwrap();
    assert_eq!(changed, ["auto_update"]);
    let saved = server_settings::saved(&pool).await.unwrap();
    assert!(saved.auto_update);
    assert_eq!(saved.auto_update_hour, 23);
    let bad = Changes {
        auto_update_hour: Some(24),
        ..Changes::default()
    };
    assert!(server_settings::update(&pool, &bad, 200).await.is_err());
}

#[tokio::test]
async fn each_release_is_announced_once() {
    let (_dir, pool) = db().await;
    assert!(
        server_settings::announce_update(&pool, "2026.2.0")
            .await
            .unwrap()
    );
    assert!(
        !server_settings::announce_update(&pool, "2026.2.0")
            .await
            .unwrap()
    );
    assert!(
        server_settings::announce_update(&pool, "2026.3.0")
            .await
            .unwrap()
    );
    let announced: Vec<String> = sqlx::query_scalar(
        "SELECT payload ->> 'version' FROM event WHERE type = 'update.available'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(announced, ["2026.2.0", "2026.3.0"]);
}

#[tokio::test]
async fn a_new_server_waits_for_its_setup() {
    let (_dir, pool) = db().await;
    assert!(!server_settings::saved(&pool).await.unwrap().onboarded);
    let done = Changes {
        onboarded: Some(true),
        ..Changes::default()
    };
    let changed = server_settings::update(&pool, &done, 100).await.unwrap();
    assert_eq!(changed, ["onboarded"]);
    assert!(server_settings::saved(&pool).await.unwrap().onboarded);
    // Again changes nothing.
    let changed = server_settings::update(&pool, &done, 100).await.unwrap();
    assert!(changed.is_empty());
}

#[tokio::test]
async fn the_calendar_can_be_hidden() {
    let (_dir, pool) = db().await;
    assert!(server_settings::saved(&pool).await.unwrap().show_calendar);
    let hide = Changes {
        show_calendar: Some(false),
        ..Changes::default()
    };
    let changed = server_settings::update(&pool, &hide, 100).await.unwrap();
    assert_eq!(changed, ["show_calendar"]);
    assert!(!server_settings::saved(&pool).await.unwrap().show_calendar);
}
