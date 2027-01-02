//! Feedback to the developers: kept here, sent to the feedback API, and
//! updated with what it answers.

use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use cabinet_core::feedback::{
    self, Feedback, FeedbackAuthor, FeedbackError, FeedbackKind, FeedbackState, NewFeedback,
};
use cabinet_core::server_settings::{self, Changes};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tempfile::TempDir;

/// Stands in for the feedback API: keeps what it's sent, and answers what it's told.
#[derive(Default)]
struct Fake {
    got: Vec<(String, Value)>,
    fails: Option<StatusCode>,
    news: Value,
}

type Shared = Arc<Mutex<Fake>>;

async fn answer(
    State(fake): State<Shared>,
    path: Option<Path<String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    // The version is a detail that people can leave out.
    assert_eq!(headers["user-agent"], "media-cabinet");
    let mut fake = fake.lock().unwrap();
    if let Some(status) = fake.fails {
        return status.into_response();
    }
    let path = path.map_or("new".into(), |Path(path)| path);
    fake.got.push((path.clone(), body));
    if path == "updates" {
        return Json(fake.news.clone()).into_response();
    }
    StatusCode::NO_CONTENT.into_response()
}

struct Setup {
    pool: SqlitePool,
    feedback: Feedback,
    fake: Shared,
    _dir: TempDir,
}

const ROBIN: i64 = 2;
const SAM: i64 = 3;

async fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO app_user (id, name, role) VALUES (1, 'admin', 'admin'), (2, 'robin', 'user'), (3, 'sam', 'guest')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let fake = Shared::default();
    fake.lock().unwrap().news = json!({ "threads": [], "gone": [] });
    let router = Router::new()
        .route("/api/feedback", post(answer))
        .route("/api/feedback/{path}", post(answer))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    Setup {
        feedback: Feedback::new(pool.clone(), Some(url)),
        pool,
        fake,
        _dir: dir,
    }
}

fn new(message: &str) -> NewFeedback {
    NewFeedback {
        kind: FeedbackKind::Bug,
        message: message.into(),
        details: [("app".to_string(), "web".to_string())].into(),
    }
}

impl Setup {
    /// What the API got at `path`.
    fn got(&self, path: &str) -> Vec<Value> {
        let fake = self.fake.lock().unwrap();
        let got = fake.got.iter().filter(|(p, _)| p == path);
        got.map(|(_, body)| body.clone()).collect()
    }

    /// The API says this about the first thread it got.
    fn says(&self, state: &str, version: Option<&str>, messages: Value) {
        let key = self.got("new")[0]["key"].clone();
        self.fake.lock().unwrap().news = json!({ "gone": [], "threads": [
            { "key": key, "state": state, "version": version, "messages": messages }
        ] });
    }

    async fn sync(&self) {
        self.feedback.sync(false).await.unwrap();
    }
}

#[tokio::test]
async fn a_conversation() {
    let s = setup().await;
    let id = s
        .feedback
        .start(ROBIN, &new("It broke\nAgain"))
        .await
        .unwrap();
    let first = feedback::conversation(&s.pool, ROBIN, id).await.unwrap();
    assert_eq!(first.thread.title, "It broke");
    assert!(!first.thread.sent);

    s.sync().await;
    s.sync().await;
    let got = s.got("new");
    assert_eq!(got.len(), 1, "sent once");
    assert_eq!(got[0]["kind"], "bug");
    assert_eq!(got[0]["message"], "It broke\nAgain");
    assert_eq!(got[0]["details"], json!({ "app": "web" }));
    assert_eq!(got[0]["key"].as_str().unwrap().len(), 64);
    assert!(feedback::list(&s.pool, ROBIN).await.unwrap()[0].sent);

    s.says(
        "in_progress",
        None,
        json!([
            { "id": 7, "revision": 9, "author": "developer", "text": "When?", "created_at": 1 },
            { "id": 8, "revision": 10, "author": "status", "text": "", "state": "in_progress", "created_at": 2 },
            { "id": 9, "revision": 11, "author": "poll", "text": "From the future", "created_at": 3 },
        ]),
    );
    s.sync().await;
    let answered = feedback::conversation(&s.pool, ROBIN, id).await.unwrap();
    assert!(answered.thread.unread);
    assert_eq!(answered.thread.state, FeedbackState::InProgress);
    assert_eq!(answered.messages.len(), 3);
    // The API is asked for what came after.
    s.says("in_progress", None, json!([]));
    s.sync().await;
    let asked = s.got("updates");
    assert_eq!(asked.last().unwrap()["threads"][0]["after"], 11);
    feedback::seen(&s.pool, ROBIN, id).await.unwrap();
    assert!(!feedback::list(&s.pool, ROBIN).await.unwrap()[0].unread);

    // An edited message replaces the one before.
    s.says(
        "in_progress",
        None,
        json!([{ "id": 7, "revision": 12, "author": "developer", "text": "Since when?", "created_at": 1 }]),
    );
    s.sync().await;
    let edited = feedback::conversation(&s.pool, ROBIN, id).await.unwrap();
    assert_eq!(edited.messages.len(), 3);
    let developer = |m: &&feedback::FeedbackMessage| m.author == FeedbackAuthor::Developer;
    let said = edited.messages.iter().find(developer).unwrap();
    assert_eq!(said.text, "Since when?");

    s.feedback.reply(ROBIN, id, "Yesterday").await.unwrap();
    s.sync().await;
    s.sync().await;
    let replies = s.got("replies");
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["message"], "Yesterday");
}

#[tokio::test]
async fn a_reply_opens_a_finished_thread() {
    let s = setup().await;
    let id = s.feedback.start(ROBIN, &new("It broke")).await.unwrap();
    s.sync().await;
    s.says("done", Some("2026.4.0"), json!([]));
    s.sync().await;
    let done = &feedback::list(&s.pool, ROBIN).await.unwrap()[0];
    assert_eq!(done.state, FeedbackState::Done);
    assert_eq!(done.version.as_deref(), Some("2026.4.0"));

    s.feedback.reply(ROBIN, id, "Still broken").await.unwrap();
    let open = &feedback::list(&s.pool, ROBIN).await.unwrap()[0];
    assert_eq!(
        (open.state, open.version.as_ref()),
        (FeedbackState::Open, None)
    );
}

#[tokio::test]
async fn waits_until_it_can_be_sent() {
    let s = setup().await;
    s.fake.lock().unwrap().fails = Some(StatusCode::BAD_GATEWAY);
    let id = s.feedback.start(ROBIN, &new("First")).await.unwrap();
    s.feedback.reply(ROBIN, id, "Second").await.unwrap();
    assert!(s.feedback.sync(false).await.is_err());
    assert!(!feedback::list(&s.pool, ROBIN).await.unwrap()[0].sent);
    s.fake.lock().unwrap().fails = None;
    s.sync().await;
    assert!(feedback::list(&s.pool, ROBIN).await.unwrap()[0].sent);
    assert_eq!((s.got("new").len(), s.got("replies").len()), (1, 1));
}

#[tokio::test]
async fn deleted_by_the_developers() {
    let s = setup().await;
    let id = s.feedback.start(ROBIN, &new("Hi")).await.unwrap();
    s.sync().await;
    let key = s.got("new")[0]["key"].clone();
    s.fake.lock().unwrap().news = json!({ "threads": [], "gone": [key] });
    s.sync().await;
    assert!(feedback::list(&s.pool, ROBIN).await.unwrap()[0].gone);
    let reply = s.feedback.reply(ROBIN, id, "Hello?").await;
    assert!(matches!(reply, Err(FeedbackError::Invalid(_))));
}

#[tokio::test]
async fn people_only_see_their_own() {
    let s = setup().await;
    let id = s.feedback.start(ROBIN, &new("Private")).await.unwrap();
    assert!(feedback::list(&s.pool, 1).await.unwrap().is_empty());
    let read = feedback::conversation(&s.pool, 1, id).await;
    assert!(matches!(read, Err(FeedbackError::NotFound)));
    let reply = s.feedback.reply(1, id, "Hi").await;
    assert!(matches!(reply, Err(FeedbackError::NotFound)));
    let seen = feedback::seen(&s.pool, 1, id).await;
    assert!(matches!(seen, Err(FeedbackError::NotFound)));
}

#[tokio::test]
async fn a_guests_is_sent_after_they_left() {
    let s = setup().await;
    s.feedback.start(SAM, &new("Nice demo")).await.unwrap();
    sqlx::query("DELETE FROM app_user WHERE id = ?")
        .bind(SAM)
        .execute(&s.pool)
        .await
        .unwrap();
    s.sync().await;
    assert_eq!(s.got("new").len(), 1);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM feedback")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn guests_share_one_limit() {
    let s = setup().await;
    for guest in 10..15 {
        sqlx::query("INSERT INTO app_user (id, name, role) VALUES (?1, 'guest-' || ?1, 'guest')")
            .bind(guest)
            .execute(&s.pool)
            .await
            .unwrap();
        s.feedback.start(guest, &new("Hi")).await.unwrap();
        // Signed out and sent, so nothing is left of it.
        sqlx::query("DELETE FROM app_user WHERE id = ?")
            .bind(guest)
            .execute(&s.pool)
            .await
            .unwrap();
        s.sync().await;
    }
    let sixth = s.feedback.start(SAM, &new("Hi")).await;
    assert!(matches!(sixth, Err(FeedbackError::TooManyFromGuests)));
    s.feedback.start(ROBIN, &new("Not a guest")).await.unwrap();
}

#[tokio::test]
async fn limits_and_turning_it_off() {
    let s = setup().await;
    for _ in 0..5 {
        s.feedback.start(ROBIN, &new("Hi")).await.unwrap();
    }
    let sixth = s.feedback.start(ROBIN, &new("Hi")).await;
    assert!(matches!(sixth, Err(FeedbackError::TooMany)));
    s.feedback.reply(ROBIN, 1, "A reply is fine").await.unwrap();
    s.feedback.start(SAM, &new("So is Sam")).await.unwrap();
    let empty = s.feedback.start(SAM, &new(" \n")).await;
    assert!(matches!(empty, Err(FeedbackError::Invalid(_))));

    let off = Changes {
        feedback: Some(false),
        ..Default::default()
    };
    server_settings::update(&s.pool, &off, 1).await.unwrap();
    let refused = s.feedback.start(SAM, &new("Hi")).await;
    assert!(matches!(refused, Err(FeedbackError::Off)));
    s.sync().await;
    assert!(s.fake.lock().unwrap().got.is_empty(), "nothing leaves");
    assert_eq!(feedback::list(&s.pool, ROBIN).await.unwrap().len(), 5);
}
