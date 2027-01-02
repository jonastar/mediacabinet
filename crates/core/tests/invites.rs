//! Invites and password links: one use each, and what ends them.

use cabinet_core::accounts::{self, AccountError, Changes, Role, UserStatus};
use cabinet_core::invites::{self, LinkKind};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn db() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    (dir, pool)
}

async fn expire(pool: &SqlitePool) {
    sqlx::query("UPDATE account_link SET expires_at = unixepoch() - 1")
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn an_invite_makes_one_account() {
    let (_dir, pool) = db().await;
    let admin = accounts::create(&pool, "jo", "long enough", Role::Admin)
        .await
        .unwrap();
    let (invite, token) = invites::create(&pool, " Sam ", None, Some(admin.id))
        .await
        .unwrap();
    assert_eq!(invite.name, "Sam");
    assert_eq!(invite.created_by.as_deref(), Some("jo"));

    // Opening the link, or being refused, doesn't use it up.
    let link = invites::look(&pool, &token).await.unwrap();
    assert_eq!((link.kind, link.name.as_str()), (LinkKind::Invite, "Sam"));
    for (name, password) in [("JO", "long enough"), ("sam", "short")] {
        assert!(
            invites::sign_up(&pool, &token, name, password)
                .await
                .is_err()
        );
    }
    assert_eq!(invites::list(&pool).await.unwrap().len(), 1);

    let user = invites::sign_up(&pool, &token, "samantha", "sam's password")
        .await
        .unwrap();
    assert_eq!(user.role, Role::User);
    assert_eq!(user.status, UserStatus::Active);
    accounts::login(&pool, "samantha", "sam's password")
        .await
        .unwrap();

    assert!(invites::list(&pool).await.unwrap().is_empty());
    assert!(invites::look(&pool, &token).await.is_err());
    assert!(
        invites::sign_up(&pool, &token, "eve", "long enough")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn two_at_once_make_one_account() {
    let (_dir, pool) = db().await;
    let (_, token) = invites::create(&pool, "sam", None, None).await.unwrap();
    let (a, b) = tokio::join!(
        invites::sign_up(&pool, &token, "one", "long enough"),
        invites::sign_up(&pool, &token, "two", "long enough"),
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
}

#[tokio::test]
async fn expired_and_revoked_invites_dont_work() {
    let (_dir, pool) = db().await;
    accounts::create(&pool, "jo", "long enough", Role::Admin)
        .await
        .unwrap();
    assert!(
        invites::create(&pool, "Jo", None, None).await.is_err(),
        "taken"
    );

    let (_, token) = invites::create(&pool, "sam", None, None).await.unwrap();
    expire(&pool).await;
    assert!(
        invites::sign_up(&pool, &token, "sam", "long enough")
            .await
            .is_err()
    );
    assert_eq!(invites::list(&pool).await.unwrap().len(), 1, "still shown");

    let (invite, token) = invites::create(&pool, "kim", None, None).await.unwrap();
    assert_eq!(invites::revoke(&pool, invite.id).await.unwrap(), "kim");
    assert!(invites::look(&pool, &token).await.is_err());
    assert!(matches!(
        invites::revoke(&pool, invite.id).await,
        Err(AccountError::NotFound)
    ));
}

#[tokio::test]
async fn a_password_link_sets_the_password_once() {
    let (_dir, pool) = db().await;
    let sam = accounts::create(&pool, "sam", "old password", Role::User)
        .await
        .unwrap();
    let (_, session) = accounts::login(&pool, "sam", "old password").await.unwrap();

    let first = invites::password_link(&pool, &sam, None).await.unwrap();
    let token = invites::password_link(&pool, &sam, None).await.unwrap();
    assert!(invites::look(&pool, &first).await.is_err(), "replaced");
    assert!(invites::list(&pool).await.unwrap().is_empty(), "no invite");
    // The old password works until the link is used.
    accounts::login(&pool, "sam", "old password").await.unwrap();

    // It can't make an account, and a short password doesn't use it up.
    assert!(
        invites::sign_up(&pool, &token, "eve", "long enough")
            .await
            .is_err()
    );
    assert!(
        invites::set_password(&pool, &token, "short", false)
            .await
            .is_err()
    );
    let user = invites::set_password(&pool, &token, "new password", false)
        .await
        .unwrap();
    assert_eq!(user.id, sam.id);
    accounts::login(&pool, "sam", "new password").await.unwrap();
    assert!(accounts::login(&pool, "sam", "old password").await.is_err());
    assert!(
        accounts::session_user(&pool, &session)
            .await
            .unwrap()
            .is_none(),
        "signed out elsewhere"
    );
    assert!(
        invites::set_password(&pool, &token, "another one", false)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn password_links_end_with_the_password_or_the_account() {
    let (_dir, pool) = db().await;
    let sam = accounts::create(&pool, "sam", "old password", Role::User)
        .await
        .unwrap();
    let token = invites::password_link(&pool, &sam, None).await.unwrap();
    accounts::update(&pool, sam.id, None, Some("newer password"), None)
        .await
        .unwrap();
    assert!(invites::look(&pool, &token).await.is_err());

    let token = invites::password_link(&pool, &sam, None).await.unwrap();
    let off = Changes {
        status: Some(UserStatus::Disabled),
        ..Changes::default()
    };
    let sam = accounts::change(&pool, sam.id, off).await.unwrap();
    assert!(invites::look(&pool, &token).await.is_err());
    assert!(invites::password_link(&pool, &sam, None).await.is_err());

    let (invite, token) = invites::create(&pool, "kim", None, None).await.unwrap();
    assert!(
        invites::set_password(&pool, &token, "long enough", false)
            .await
            .is_err(),
        "an invite sets no one's password"
    );
    assert_eq!(invites::list(&pool).await.unwrap()[0].id, invite.id);
}

#[tokio::test]
async fn an_invite_can_have_a_message() {
    let (_dir, pool) = db().await;
    let text = "Hi Sam!\nSign in on the TV too.";
    let (_, token) = invites::create(&pool, "sam", Some(&format!("  {text}\n")), None)
        .await
        .unwrap();
    let link = invites::look(&pool, &token).await.unwrap();
    assert_eq!(link.message.as_deref(), Some(text));

    let (_, token) = invites::create(&pool, "kim", Some(" \n"), None)
        .await
        .unwrap();
    assert_eq!(invites::look(&pool, &token).await.unwrap().message, None);

    let longest = "é".repeat(1000);
    assert!(
        invites::create(&pool, "lee", Some(&longest), None)
            .await
            .is_ok()
    );
    let too_long = format!("{longest}é");
    assert!(
        invites::create(&pool, "ana", Some(&too_long), None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_password_link_can_leave_devices_signed_in() {
    let (_dir, pool) = db().await;
    let sam = accounts::create(&pool, "sam", "old password", Role::User)
        .await
        .unwrap();
    let (_, web) = accounts::login(&pool, "sam", "old password").await.unwrap();
    let (_, tv) = accounts::login_device(&pool, "sam", "old password", "TV")
        .await
        .unwrap();
    let token = invites::password_link(&pool, &sam, None).await.unwrap();
    invites::set_password(&pool, &token, "new password", true)
        .await
        .unwrap();
    assert!(accounts::session_user(&pool, &web).await.unwrap().is_none());
    assert!(accounts::session_user(&pool, &tv).await.unwrap().is_some());
}
