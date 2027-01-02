//! Setup, logins, sessions and user management.

use cabinet_core::accounts::{self, AccountError, Changes, Role, UserStatus};
use cabinet_core::pairing::{Pairings, Poll};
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
async fn setup_happens_once() {
    let (_dir, pool) = db().await;
    cabinet_core::catalog::ensure_default_user(&pool)
        .await
        .unwrap();
    assert!(accounts::setup_needed(&pool).await.unwrap());
    assert!(matches!(
        accounts::setup(&pool, "jo", "short").await,
        Err(AccountError::Invalid(_))
    ));
    let admin = accounts::setup(&pool, "jo", "long enough").await.unwrap();
    assert!(admin.is_admin());
    assert!(!accounts::setup_needed(&pool).await.unwrap());
    assert!(accounts::setup(&pool, "eve", "long enough").await.is_err());
    assert_eq!(
        accounts::list(&pool).await.unwrap().len(),
        1,
        "reuses the first user"
    );
}

#[tokio::test]
async fn admins_removing_each_other_leave_one() {
    let (_dir, pool) = db().await;
    accounts::setup(&pool, "jo", "long enough").await.unwrap();
    let (admin, active) = (Role::Admin, UserStatus::Active);
    for round in 0..10 {
        let first = accounts::list(&pool).await.unwrap()[0].id;
        let name = format!("sam{round}");
        let second = accounts::create_external(&pool, &name, None, true, active)
            .await
            .unwrap()
            .id;
        if round % 2 == 0 {
            let _ = tokio::join!(
                accounts::delete(&pool, first),
                accounts::delete(&pool, second)
            );
        } else {
            let _ = tokio::join!(
                accounts::set_admin(&pool, first, false),
                accounts::set_admin(&pool, second, false)
            );
        }
        let users = accounts::list(&pool).await.unwrap();
        let left: Vec<i64> = users
            .iter()
            .filter(|u| u.role == admin)
            .map(|u| u.id)
            .collect();
        assert_eq!(left.len(), 1, "round {round}");
        for user in users.iter().filter(|u| u.role != admin) {
            accounts::delete(&pool, user.id).await.unwrap();
        }
    }
}

#[tokio::test]
async fn logins_open_sessions() {
    let (_dir, pool) = db().await;
    accounts::setup(&pool, "Jo", "long enough").await.unwrap();
    assert!(matches!(
        accounts::login(&pool, "jo", "wrong password").await,
        Err(AccountError::BadLogin)
    ));
    assert!(matches!(
        accounts::login(&pool, "nobody", "long enough").await,
        Err(AccountError::BadLogin)
    ));
    let (user, token) = accounts::login(&pool, "jo", "long enough").await.unwrap();
    assert_eq!(user.name, "Jo", "names match without case");
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM session")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_ne!(stored, token, "only the hash is stored");
    assert_eq!(
        accounts::session_user(&pool, &token)
            .await
            .unwrap()
            .map(|u| u.id),
        Some(user.id)
    );
    accounts::logout(&pool, &token).await.unwrap();
    assert!(
        accounts::session_user(&pool, &token)
            .await
            .unwrap()
            .is_none()
    );

    // Expired sessions don't count.
    let (_, token) = accounts::login(&pool, "jo", "long enough").await.unwrap();
    sqlx::query("UPDATE session SET expires_at = unixepoch() - 1")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        accounts::session_user(&pool, &token)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn managing_users() {
    let (_dir, pool) = db().await;
    let admin = accounts::setup(&pool, "jo", "long enough").await.unwrap();
    let kid = accounts::create(&pool, "kid", "kid password", Role::User)
        .await
        .unwrap();
    assert!(
        accounts::create(&pool, "kid", "kid password", Role::User)
            .await
            .is_err(),
        "taken"
    );
    assert!(
        accounts::update(&pool, admin.id, None, None, Some(Role::User))
            .await
            .is_err(),
        "the last admin"
    );
    assert!(accounts::delete(&pool, admin.id).await.is_err());

    let (_, token) = accounts::login(&pool, "kid", "kid password").await.unwrap();
    accounts::update(&pool, kid.id, Some("Kid"), Some("new password"), None)
        .await
        .unwrap();
    assert!(
        accounts::session_user(&pool, &token)
            .await
            .unwrap()
            .is_none(),
        "a new password signs out"
    );
    accounts::login(&pool, "kid", "new password").await.unwrap();
    accounts::delete(&pool, kid.id).await.unwrap();
    assert_eq!(accounts::list(&pool).await.unwrap().len(), 1);
}

#[tokio::test]
async fn device_sessions_are_listed_and_last_a_year() {
    let (_dir, pool) = db().await;
    let jo = accounts::setup(&pool, "Jo", "long enough").await.unwrap();
    let (_, web) = accounts::login(&pool, "jo", "long enough").await.unwrap();
    let (user, tv) = accounts::login_device(&pool, "jo", "long enough", " TV ")
        .await
        .unwrap();
    assert_eq!(user.id, jo.id);
    assert!(matches!(
        accounts::login_device(&pool, "jo", "wrong password", "TV").await,
        Err(AccountError::BadLogin)
    ));
    assert!(matches!(
        accounts::login_device(&pool, "jo", "long enough", "  ").await,
        Err(AccountError::Invalid(_))
    ));

    // Only devices are listed; the web session isn't one.
    let devices = accounts::devices(&pool, jo.id).await.unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "TV");

    // Using a session extends it by its own length, written down now and then.
    for (age, written) in [(60, 0), (3600, 2)] {
        sqlx::query(
            "UPDATE session SET last_seen_at = unixepoch() - ?, expires_at = unixepoch() + 60",
        )
        .bind(age)
        .execute(&pool)
        .await
        .unwrap();
        accounts::session_user(&pool, &web).await.unwrap().unwrap();
        accounts::session_user(&pool, &tv).await.unwrap().unwrap();
        let extended: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM session WHERE expires_at > unixepoch() + 86400",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(extended, written, "last used {age} seconds ago");
    }
    accounts::session_user(&pool, &web).await.unwrap().unwrap();
    accounts::session_user(&pool, &tv).await.unwrap().unwrap();
    let days: Vec<(Option<String>, i64)> = sqlx::query_as(
        "SELECT device_name, (expires_at - last_seen_at) / 86400 FROM session ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(days[0], (None, accounts::SESSION_DAYS));
    assert_eq!(days[1], (Some("TV".into()), accounts::DEVICE_SESSION_DAYS));

    // Signing out: only your own, only devices.
    let other = accounts::create(&pool, "Sam", "long enough", Role::User)
        .await
        .unwrap();
    assert!(
        !accounts::sign_out_device(&pool, other.id, devices[0].id)
            .await
            .unwrap()
    );
    assert!(
        accounts::sign_out_device(&pool, jo.id, devices[0].id)
            .await
            .unwrap()
    );
    assert!(accounts::session_user(&pool, &tv).await.unwrap().is_none());
    assert!(accounts::session_user(&pool, &web).await.unwrap().is_some());
}

#[tokio::test]
async fn a_new_password_signs_out_devices() {
    let (_dir, pool) = db().await;
    let jo = accounts::setup(&pool, "Jo", "long enough").await.unwrap();
    let (_, tv) = accounts::login_device(&pool, "jo", "long enough", "TV")
        .await
        .unwrap();
    accounts::update(&pool, jo.id, None, Some("another long one"), None)
        .await
        .unwrap();
    assert!(accounts::session_user(&pool, &tv).await.unwrap().is_none());
    assert!(accounts::devices(&pool, jo.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn media_tokens_end_with_their_session() {
    let (_dir, pool) = db().await;
    let jo = accounts::setup(&pool, "Jo", "long enough").await.unwrap();
    let (_, tv) = accounts::login_device(&pool, "jo", "long enough", "TV")
        .await
        .unwrap();
    assert!(
        accounts::create_media_token(&pool, "not a session")
            .await
            .unwrap()
            .is_none()
    );
    let media = accounts::create_media_token(&pool, &tv)
        .await
        .unwrap()
        .unwrap();
    let user = accounts::media_token_user(&pool, &media.token)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(user.id, jo.id);

    // Not interchangeable with the session's own token, either way round.
    assert!(
        accounts::session_user(&pool, &media.token)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        accounts::media_token_user(&pool, &tv)
            .await
            .unwrap()
            .is_none()
    );

    // An expired one stops working by itself.
    sqlx::query("UPDATE media_token SET expires_at = unixepoch() - 1")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        accounts::media_token_user(&pool, &media.token)
            .await
            .unwrap()
            .is_none()
    );

    let media = accounts::create_media_token(&pool, &tv)
        .await
        .unwrap()
        .unwrap();
    let device = accounts::devices(&pool, jo.id).await.unwrap()[0].id;
    accounts::sign_out_device(&pool, jo.id, device)
        .await
        .unwrap();
    assert!(
        accounts::media_token_user(&pool, &media.token)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn names_are_taken_whatever_their_case() {
    let (_dir, pool) = db().await;
    accounts::setup(&pool, "Admin", "long enough")
        .await
        .unwrap();
    assert!(matches!(
        accounts::create(&pool, "admin", "long enough", Role::User).await,
        Err(AccountError::Invalid(_))
    ));
    let sam = accounts::create(&pool, "sam", "long enough", Role::User)
        .await
        .unwrap();
    assert!(matches!(
        accounts::update(&pool, sam.id, Some("ADMIN"), None, None).await,
        Err(AccountError::Invalid(_))
    ));
    // Renaming to another case of one's own name is fine.
    let renamed = accounts::update(&pool, sam.id, Some("Sam"), None, None)
        .await
        .unwrap();
    assert_eq!(renamed.name, "Sam");

    // Left from before: the exact name wins, and other cases still sign in.
    sqlx::query("INSERT INTO app_user (name, password_hash) SELECT 'ADMIN', password_hash FROM app_user WHERE id = ?")
        .bind(sam.id)
        .execute(&pool)
        .await
        .unwrap();
    let (exact, _) = accounts::login(&pool, "ADMIN", "long enough")
        .await
        .unwrap();
    assert_eq!(exact.name, "ADMIN");
    let (other, _) = accounts::login(&pool, "Admin", "long enough")
        .await
        .unwrap();
    assert_eq!(other.name, "Admin");
}

#[tokio::test]
async fn names_are_counted_in_characters() {
    let (_dir, pool) = db().await;
    // 64 characters, but more than 64 bytes.
    let long = "é".repeat(64);
    let user = accounts::create(&pool, &long, "long enough", Role::User)
        .await
        .unwrap();
    assert_eq!(user.name, long);
    assert!(matches!(
        accounts::create(&pool, &"é".repeat(65), "long enough", Role::User).await,
        Err(AccountError::Invalid(_))
    ));
}

#[tokio::test]
async fn a_refused_change_changes_nothing() {
    let (_dir, pool) = db().await;
    accounts::setup(&pool, "Admin", "long enough")
        .await
        .unwrap();
    let sam = accounts::create(&pool, "sam", "long enough", Role::User)
        .await
        .unwrap();
    let (_, session) = accounts::login(&pool, "sam", "long enough").await.unwrap();
    // The name is taken, so the email, password and incognito stay as they were.
    let changes = accounts::Changes {
        name: Some("admin"),
        email: Some("sam@example.com"),
        password: Some("a new password"),
        incognito: Some(true),
        ..accounts::Changes::default()
    };
    assert!(matches!(
        accounts::change(&pool, sam.id, changes).await,
        Err(AccountError::Invalid(_))
    ));
    let after = accounts::user(&pool, sam.id).await.unwrap();
    assert_eq!(after.email, None);
    assert!(!after.incognito);
    assert!(
        accounts::check_password(&pool, sam.id, "long enough")
            .await
            .unwrap()
    );
    assert!(
        accounts::session_user(&pool, &session)
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn a_new_password_can_leave_devices_signed_in() {
    let (_dir, pool) = db().await;
    accounts::setup(&pool, "Jo", "long enough").await.unwrap();
    let sam = accounts::create(&pool, "Sam", "long enough", Role::User)
        .await
        .unwrap();
    let (_, web) = accounts::login(&pool, "sam", "long enough").await.unwrap();
    let (_, tv) = accounts::login_device(&pool, "sam", "long enough", "TV")
        .await
        .unwrap();
    let changes = Changes {
        password: Some("another long one"),
        keep_devices: true,
        ..Changes::default()
    };
    accounts::change(&pool, sam.id, changes).await.unwrap();
    assert!(accounts::session_user(&pool, &web).await.unwrap().is_none());
    assert!(accounts::session_user(&pool, &tv).await.unwrap().is_some());

    // Turning someone off takes everything.
    let changes = Changes {
        status: Some(UserStatus::Disabled),
        keep_devices: true,
        ..Changes::default()
    };
    accounts::change(&pool, sam.id, changes).await.unwrap();
    assert!(accounts::devices(&pool, sam.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_pairing_ends_with_the_session_that_approved_it() {
    let (_dir, pool) = db().await;
    let jo = accounts::setup(&pool, "Jo", "long enough").await.unwrap();
    let pairings = Pairings::default();
    // Approved in `session`, then collected by the device.
    let approve = |session: &str| {
        let started = pairings.start("TV").unwrap();
        pairings
            .answer(jo.id, session, &started.code, true)
            .unwrap();
        let Poll::Approved {
            user,
            device_name,
            approved_by,
        } = pairings.poll(&started.secret)
        else {
            panic!("not approved");
        };
        let pool = pool.clone();
        async move {
            accounts::open_paired_session(&pool, user, &device_name, &approved_by)
                .await
                .unwrap()
        }
    };

    let (_, web) = accounts::login(&pool, "jo", "long enough").await.unwrap();
    let (user, tv) = approve(&web).await.expect("signed in");
    assert_eq!(user.id, jo.id);
    assert!(accounts::session_user(&pool, &tv).await.unwrap().is_some());

    // Approved in a stolen session, and collected after the password changed.
    let pending = approve(&web);
    let changes = Changes {
        password: Some("another long one"),
        keep_devices: true,
        ..Changes::default()
    };
    accounts::change(&pool, jo.id, changes).await.unwrap();
    // The new session may get the old one's ID.
    accounts::login(&pool, "jo", "another long one")
        .await
        .unwrap();
    assert!(pending.await.is_none());
    assert_eq!(accounts::devices(&pool, jo.id).await.unwrap().len(), 1);
}

#[tokio::test]
async fn devices_say_where_they_were_last_used() {
    let (_dir, pool) = db().await;
    let jo = accounts::setup(&pool, "Jo", "long enough").await.unwrap();
    let (_, web) = accounts::login(&pool, "jo", "long enough").await.unwrap();
    let (_, tv) = accounts::login_device(&pool, "jo", "long enough", "TV")
        .await
        .unwrap();
    let address = async || {
        let devices = accounts::devices(&pool, jo.id).await.unwrap();
        devices[0].last_address.clone()
    };
    let seen = async |token: &str, from: &str| {
        accounts::session_user_at(&pool, token, Some(from.parse().unwrap()))
            .await
            .unwrap()
            .unwrap();
    };
    assert_eq!(address().await, None);
    // Written at once, then no more often than the rest of the session's use.
    seen(&tv, "::ffff:192.168.1.5").await;
    assert_eq!(address().await.as_deref(), Some("192.168.1.5"));
    seen(&tv, "203.0.113.9").await;
    assert_eq!(address().await.as_deref(), Some("192.168.1.5"));
    sqlx::query("UPDATE session SET last_seen_at = unixepoch() - 3600")
        .execute(&pool)
        .await
        .unwrap();
    seen(&tv, "203.0.113.9").await;
    assert_eq!(address().await.as_deref(), Some("203.0.113.9"));

    // Browsers aren't listed, so nothing is kept about them.
    seen(&web, "203.0.113.9").await;
    let kept: i64 =
        sqlx::query_scalar("SELECT count(*) FROM session WHERE last_address IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, 1);

    accounts::sign_out_devices(&pool, jo.id).await.unwrap();
    assert!(accounts::devices(&pool, jo.id).await.unwrap().is_empty());
    assert!(accounts::session_user(&pool, &web).await.unwrap().is_some());
}
