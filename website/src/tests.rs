use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::extract::{Json, Path as UrlPath, State};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get as on_get, post};
use axum::{Router, response::Response};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;

/// Stands in for GitHub, with a clock that ticks on every change.
#[derive(Default)]
struct Fake {
    clock: u32,
    issues: Vec<Value>,
    comments: Vec<Value>,
    /// What to answer instead, when something is wrong.
    fails: Option<StatusCode>,
}

type Shared = Arc<Mutex<Fake>>;

impl Fake {
    fn tick(&mut self) -> String {
        self.clock += 1;
        format!(
            "2026-12-27T{:02}:{:02}:{:02}Z",
            self.clock / 3600,
            self.clock / 60 % 60,
            self.clock % 60
        )
    }

    fn change(&mut self, number: usize, changes: Value) {
        let now = self.tick();
        let issue = &mut self.issues[number - 1];
        for (name, value) in changes.as_object().unwrap() {
            issue[name] = value.clone();
        }
        issue["updated_at"] = json!(now);
    }

    fn say(&mut self, number: usize, body: &str, association: &str) {
        let now = self.tick();
        self.comments.push(json!({
            "id": self.comments.len() + 1, "body": body, "author_association": association,
            "issue_url": format!("https://api.github.com/repos/someone/feedback/issues/{number}"),
            "created_at": now, "updated_at": now,
        }));
    }
}

fn labels(names: &Value) -> Value {
    names
        .as_array()
        .unwrap()
        .iter()
        .map(|name| json!({ "name": name }))
        .collect()
}

async fn github() -> (GitHub, Shared) {
    let fake = Shared::default();
    let issues = async |State(fake): State<Shared>, Json(new): Json<Value>| {
        let mut fake = fake.lock().unwrap();
        if let Some(status) = fake.fails {
            return status.into_response();
        }
        let number = fake.issues.len() + 1;
        let issue = json!({
            "number": number, "node_id": format!("I_{number}"), "state": "open",
            "title": new["title"], "body": new["body"], "labels": labels(&new["labels"]),
            "updated_at": fake.tick(),
        });
        fake.issues.push(issue.clone());
        (StatusCode::CREATED, Json(issue)).into_response()
    };
    let list = async |State(fake): State<Shared>| Json(fake.lock().unwrap().issues.clone());
    let comments = async |State(fake): State<Shared>| Json(fake.lock().unwrap().comments.clone());
    let comment = async |State(fake): State<Shared>,
                         UrlPath(number): UrlPath<usize>,
                         Json(new): Json<Value>| {
        let mut fake = fake.lock().unwrap();
        if let Some(status) = fake.fails {
            return status.into_response();
        }
        fake.say(number, new["body"].as_str().unwrap(), "OWNER");
        Json(fake.comments.last().unwrap().clone()).into_response()
    };
    let read = async |State(fake): State<Shared>, UrlPath(number): UrlPath<usize>| {
        Json(fake.lock().unwrap().issues[number - 1].clone())
    };
    let change = async |State(fake): State<Shared>,
                        UrlPath(number): UrlPath<usize>,
                        Json(new): Json<Value>| {
        let mut fake = fake.lock().unwrap();
        fake.change(
            number,
            json!({ "state": new["state"], "labels": labels(&new["labels"]) }),
        );
        Json(fake.issues[number - 1].clone())
    };
    let graphql = async |State(fake): State<Shared>, headers: HeaderMap, Json(ask): Json<Value>| {
        assert_eq!(headers["authorization"], "Bearer secret");
        let mut fake = fake.lock().unwrap();
        if fake.fails.is_some() {
            return Json(json!({ "errors": [{ "message": "no" }] }));
        }
        fake.issues
            .retain(|issue| issue["node_id"] != ask["variables"]["id"]);
        Json(json!({ "data": {} }))
    };
    let repo = "/repos/someone/feedback";
    let router = Router::new()
        .route(&format!("{repo}/issues"), post(issues).get(list))
        .route(&format!("{repo}/issues/comments"), on_get(comments))
        .route(&format!("{repo}/issues/{{number}}/comments"), post(comment))
        .route(
            &format!("{repo}/issues/{{number}}"),
            on_get(read).patch(change),
        )
        .route("/graphql", post(graphql))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    (
        GitHub::new(&api, "someone/feedback", "secret").unwrap(),
        fake,
    )
}

struct Site {
    router: Router,
    db: SqlitePool,
    _dir: tempfile::TempDir,
}

impl Site {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = store::open(&dir.path().join("feedback.db")).await.unwrap();
        let app = App {
            db: db.clone(),
            news: Arc::default(),
            limits: Limits::default(),
            ip_header: Some(HeaderName::from_static("x-forwarded-for")),
        };
        Self {
            router: router(app, &Path::new(env!("CARGO_MANIFEST_DIR")).join("public")),
            db,
            _dir: dir,
        }
    }

    async fn post_from(&self, ip: &str, path: &str, body: Value) -> Response {
        let request = Request::post(path)
            .header("content-type", "application/json")
            .header("x-forwarded-for", ip)
            .body(Body::from(body.to_string()))
            .unwrap();
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn post(&self, path: &str, body: Value) -> Response {
        self.post_from("192.0.2.1", path, body).await
    }

    /// Sends feedback that has to be taken.
    async fn send(&self, body: Value) {
        let response = self.post("/api/feedback", body).await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    async fn reply(&self, key: &str, id: &str, message: &str) -> StatusCode {
        let body = json!({ "key": key, "id": id, "message": message });
        self.post("/api/feedback/replies", body).await.status()
    }

    async fn updates(&self, key: &str, after: i64) -> Value {
        let ask = json!({ "threads": [{ "key": key, "after": after }] });
        let response = self.post("/api/feedback/updates", ask).await;
        assert_eq!(response.status(), StatusCode::OK);
        json_of(response).await
    }

    async fn get(&self, path: &str) -> Response {
        let request = Request::get(path).body(Body::empty()).unwrap();
        self.router.clone().oneshot(request).await.unwrap()
    }
}

async fn json_of(response: Response) -> Value {
    let body = to_bytes(response.into_body(), 100_000).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

fn key(n: u8) -> String {
    format!("{n:064x}")
}

#[tokio::test]
async fn feedback_becomes_an_issue() {
    let (github, fake) = github().await;
    let site = Site::new().await;
    site.send(json!({
        "kind": "bug",
        "message": "Subtitles are late\r\nBy two seconds.",
        "email": "viewer@example.com",
        "details": { "app": "android", "app_version": "2026.1.0" },
    }))
    .await;
    sync::once(&site.db, &github).await.unwrap();
    sync::once(&site.db, &github).await.unwrap();
    let fake = fake.lock().unwrap();
    assert_eq!(fake.issues.len(), 1, "filed once");
    assert_eq!(fake.issues[0]["title"], "Subtitles are late");
    assert_eq!(
        fake.issues[0]["body"],
        "```text\nSubtitles are late\nBy two seconds.\n```\n\n\
         Reply to:\n\n```text\nviewer@example.com\n```\n\n\
         Details:\n\n```text\napp: android\napp_version: 2026.1.0\n```"
    );
    assert_eq!(
        fake.issues[0]["labels"],
        json!([{ "name": "feedback" }, { "name": "bug" }])
    );
}

#[tokio::test]
async fn a_conversation() {
    let (github, fake) = github().await;
    let site = Site::new().await;
    let key = key(1);
    let new = json!({ "key": key, "kind": "idea", "message": "A sleep timer" });
    site.send(new.clone()).await;
    // Sent again, since the answer to the first got lost.
    site.send(new).await;
    sync::once(&site.db, &github).await.unwrap();
    assert_eq!(fake.lock().unwrap().issues.len(), 1);
    let news = site.updates(&key, 0).await;
    assert_eq!(news["threads"][0]["state"], "open");
    assert_eq!(news["threads"][0]["messages"], json!([]));

    {
        let mut fake = fake.lock().unwrap();
        fake.say(1, "Not sure about this one.", "OWNER");
        fake.say(1, "/replying isn't replying", "OWNER");
        fake.say(1, "/reply Not from us", "NONE");
        fake.say(1, "/reply\nIn the player, or everywhere?", "OWNER");
        fake.change(1, json!({ "labels": [{ "name": "Planned" }] }));
    }
    sync::once(&site.db, &github).await.unwrap();
    sync::once(&site.db, &github).await.unwrap();
    let news = site.updates(&key, 0).await;
    assert_eq!(news["threads"][0]["state"], "planned");
    let messages = news["threads"][0]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["author"], "status");
    assert_eq!(messages[0]["state"], "planned");
    assert_eq!(messages[1]["author"], "developer");
    assert_eq!(messages[1]["text"], "In the player, or everywhere?");
    let seen = messages[1]["revision"].as_i64().unwrap();
    assert_eq!(
        site.updates(&key, seen).await["threads"][0]["messages"],
        json!([])
    );

    // Editing a comment sends it again, with the same id.
    {
        let mut fake = fake.lock().unwrap();
        let now = fake.tick();
        fake.comments[3]["body"] = json!("/reply In the player?");
        fake.comments[3]["updated_at"] = json!(now);
    }
    sync::once(&site.db, &github).await.unwrap();
    let edited = &site.updates(&key, seen).await["threads"][0]["messages"];
    assert_eq!(edited.as_array().unwrap().len(), 1);
    assert_eq!(edited[0]["id"], messages[1]["id"]);
    assert_eq!(edited[0]["text"], "In the player?");

    // Replies arrive as comments, once.
    for _ in 0..2 {
        let status = site.reply(&key, "a", "/reply @someone In the player").await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    sync::once(&site.db, &github).await.unwrap();
    sync::once(&site.db, &github).await.unwrap();
    {
        let fake = fake.lock().unwrap();
        assert_eq!(fake.comments.len(), 5);
        assert_eq!(
            fake.comments[4]["body"],
            "The user replied:\n\n```text\n/reply @someone In the player\n```"
        );
    }
    let after = site.updates(&key, 0).await;
    let after = after["threads"][0]["messages"].as_array().unwrap();
    assert_eq!(after.len(), 2, "what the user wrote isn't news to them");
}

#[tokio::test]
async fn statuses_and_opening_again() {
    let (github, fake) = github().await;
    let site = Site::new().await;
    let key = key(1);
    site.send(json!({ "key": key, "kind": "bug", "message": "It broke" }))
        .await;
    sync::once(&site.db, &github).await.unwrap();
    let steps = [
        (
            json!({ "labels": [{ "name": "planned" }, { "name": "in progress" }] }),
            json!(["in_progress", null]),
        ),
        (
            json!({ "state": "closed", "state_reason": "not_planned" }),
            json!(["closed", null]),
        ),
        (
            json!({ "state_reason": "completed", "milestone": { "title": "2026.4.0" } }),
            json!(["done", "2026.4.0"]),
        ),
    ];
    for (change, shown) in steps {
        fake.lock().unwrap().change(1, change);
        sync::once(&site.db, &github).await.unwrap();
        let news = site.updates(&key, 0).await;
        let thread = &news["threads"][0];
        assert_eq!(json!([thread["state"], thread["version"]]), shown);
        let last = thread["messages"].as_array().unwrap().last().unwrap();
        assert_eq!(json!([last["state"], last["version"]]), shown);
    }

    site.reply(&key, "a", "Still broken").await;
    assert_eq!(site.updates(&key, 0).await["threads"][0]["state"], "open");
    sync::once(&site.db, &github).await.unwrap();
    let news = site.updates(&key, 0).await;
    assert_eq!(news["threads"][0]["state"], "open");
    assert_eq!(news["threads"][0]["messages"].as_array().unwrap().len(), 3);
    let fake = fake.lock().unwrap();
    assert_eq!(fake.issues[0]["state"], "open");
    assert_eq!(
        fake.issues[0]["labels"],
        json!([{ "name": "feedback" }, { "name": "bug" }])
    );
}

#[tokio::test]
async fn nothing_is_lost_while_github_is_down() {
    let (github, fake) = github().await;
    let site = Site::new().await;
    fake.lock().unwrap().fails = Some(StatusCode::BAD_GATEWAY);
    site.send(json!({ "key": key(1), "message": "First" }))
        .await;
    site.reply(&key(1), "a", "And another thing").await;
    assert!(sync::once(&site.db, &github).await.is_err());
    fake.lock().unwrap().fails = None;
    sync::once(&site.db, &github).await.unwrap();
    let fake = fake.lock().unwrap();
    assert_eq!((fake.issues.len(), fake.comments.len()), (1, 1));
}

#[tokio::test]
async fn deleting() {
    let (github, fake) = github().await;
    let site = Site::new().await;
    for n in 1..=3 {
        site.send(json!({ "key": key(n), "message": "Hi" })).await;
    }
    sync::once(&site.db, &github).await.unwrap();
    let closed = json!({ "state": "closed", "state_reason": "completed" });
    fake.lock().unwrap().change(1, closed);
    sync::once(&site.db, &github).await.unwrap();

    // Closed long enough ago. When GitHub refuses, it stays to be tried again.
    let day = 24 * 60 * 60;
    sync::clean(&site.db, &github, store::now() + 364 * day)
        .await
        .unwrap();
    fake.lock().unwrap().fails = Some(StatusCode::FORBIDDEN);
    let later = store::now() + 366 * day;
    sync::clean(&site.db, &github, later).await.unwrap();
    assert_eq!(site.updates(&key(1), 0).await["gone"], json!([]));
    fake.lock().unwrap().fails = None;
    sync::clean(&site.db, &github, later).await.unwrap();
    assert_eq!(fake.lock().unwrap().issues.len(), 2);
    assert_eq!(site.updates(&key(1), 0).await["gone"], json!([key(1)]));
    assert_eq!(site.reply(&key(1), "a", "Hi?").await, StatusCode::GONE);

    // Deleted by hand on GitHub: a reply finds out. A 404 doesn't count.
    for (status, gone) in [
        (StatusCode::NOT_FOUND, json!([])),
        (StatusCode::GONE, json!([key(2)])),
    ] {
        fake.lock().unwrap().fails = Some(status);
        site.reply(&key(2), "a", "Hi?").await;
        let _ = sync::once(&site.db, &github).await;
        assert_eq!(site.updates(&key(2), 0).await["gone"], gone);
    }
}

#[tokio::test]
async fn text_cannot_leave_its_code_block() {
    let (github, fake) = github().await;
    let site = Site::new().await;
    let message = "@someone look\n````\n![x](https://example.com/x.png)";
    let details = json!({ "app": "web\n```\n@someone" });
    site.send(json!({ "message": message, "details": details }))
        .await;
    site.send(json!({ "message": "word ".repeat(60) })).await;
    sync::once(&site.db, &github).await.unwrap();
    let fake = fake.lock().unwrap();
    assert_eq!(fake.issues[0]["title"], "@\u{200b}someone look");
    let body = fake.issues[0]["body"].as_str().unwrap();
    assert!(body.starts_with(&format!("`````text\n{message}\n`````\n")));
    assert!(body.ends_with("````text\napp: web ``` @someone\n````"));
    assert!(fake.issues[1]["title"].as_str().unwrap().chars().count() <= 81);
    let body = fake.issues[1]["body"].as_str().unwrap();
    assert!(body.lines().all(|line| line.len() <= 100));
    assert_eq!(body.matches("word").count(), 60);
}

#[tokio::test]
async fn refuses_what_it_cannot_use() {
    let site = Site::new().await;
    for body in [
        json!({}),
        json!({ "message": "  \n " }),
        json!({ "message": "a".repeat(5001) }),
        json!({ "message": "Hi", "key": "short" }),
        json!({ "message": "Hi", "email": "not an address" }),
        json!({ "message": "Hi", "details": { "app": "a".repeat(501) } }),
        json!({ "message": "a".repeat(70_000) }),
    ] {
        let response = site.post("/api/feedback", body).await;
        assert!(response.status().is_client_error());
        assert!(json_of(response).await["error"].is_string());
    }
    // A bot is told it worked.
    site.send(json!({ "message": "Buy now", "leave_empty": "https://example.com" }))
        .await;
    assert!(store::unfiled(&site.db).await.unwrap().is_empty());
    // Kinds and fields from newer apps are fine.
    site.send(json!({ "message": "Nice", "kind": "praise", "new_field": 1 }))
        .await;
    assert_eq!(store::unfiled(&site.db).await.unwrap()[0].kind, "other");
}

#[tokio::test]
async fn limits_by_the_address_the_proxy_added() {
    let site = Site::new().await;
    let send = async |ip: String| {
        let body = json!({ "message": "Hi" });
        site.post_from(&ip, "/api/feedback", body).await.status()
    };
    for n in 0..10 {
        // Made up by the client, so it doesn't count.
        let status = send(format!("10.0.0.{n}, 192.0.2.1")).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let status = send("192.0.2.1".into()).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(send("192.0.2.2".into()).await, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn serves_the_pages() {
    let site = Site::new().await;
    for path in ["/", "/privacy", "/privacy.html", "/terms", "/feedback"] {
        let response = site.get(path).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["content-type"], "text/html", "{path}");
        assert_eq!(response.headers()["cache-control"], "no-cache", "{path}");
        assert!(response.headers().contains_key("content-security-policy"));
    }
    let icon = site.get("/favicon.svg").await;
    assert_eq!(icon.headers()["cache-control"], "public, max-age=604800");
    for path in ["/nothing", "/../Cargo.toml", "/%2e%2e/Cargo.toml"] {
        assert_eq!(site.get(path).await.status(), StatusCode::NOT_FOUND);
    }
}
