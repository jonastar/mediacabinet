use std::path::Path;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use axum::{Router, response::Response};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;

const USER: &str = "dev";
const PASSWORD: &str = "correct horse battery";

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
            login: Some(Login::new(USER, PASSWORD).unwrap()),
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

    async fn sign_in(&self, user: &str, password: &str) -> Response {
        let body = json!({ "user": user, "password": password });
        self.post("/api/inbox/session", body).await
    }

    /// Signs in, and returns the cookie.
    async fn developer(&self) -> String {
        let response = self.sign_in(USER, PASSWORD).await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let cookie = response.headers()["set-cookie"].to_str().unwrap();
        for flag in ["; Secure", "; HttpOnly", "; SameSite=Strict"] {
            assert!(cookie.contains(flag));
        }
        cookie.split(';').next().unwrap().to_string()
    }

    async fn inbox(&self, cookie: &str, method: Method, path: &str, body: Value) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/inbox{path}"))
            .header("content-type", "application/json")
            .header("cookie", format!("other=1; {cookie}"))
            .body(Body::from(body.to_string()))
            .unwrap();
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn read(&self, cookie: &str, path: &str) -> Value {
        let response = self.inbox(cookie, Method::GET, path, json!(null)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        json_of(response).await
    }

    /// Changes a thread, having seen all of it.
    async fn update(&self, cookie: &str, id: i64, mut change: Value) -> StatusCode {
        let thread = self.read(cookie, &format!("/{id}")).await;
        change["seen"] = thread["messages"].as_array().unwrap().last().unwrap()["revision"].clone();
        let path = format!("/{id}");
        self.inbox(cookie, Method::POST, &path, change)
            .await
            .status()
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
async fn a_conversation() {
    let site = Site::new().await;
    let me = site.developer().await;
    let key = key(1);
    let new = json!({
        "key": key, "kind": "idea", "message": "A sleep timer\r\nPlease",
        "details": { "app": "android" },
    });
    site.send(new.clone()).await;
    // Sent again, since the answer to the first got lost.
    site.send(new).await;
    let list = site.read(&me, "").await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["title"], "A sleep timer");
    assert_eq!(list[0]["waiting"], true);
    let thread = site.read(&me, "/1").await;
    assert_eq!(thread["messages"][0]["text"], "A sleep timer\nPlease");
    assert_eq!(thread["details"], json!({ "app": "android" }));
    assert_eq!(thread["can_reply"], true);
    let news = site.updates(&key, 0).await;
    assert_eq!(news["threads"][0]["state"], "open");
    assert_eq!(news["threads"][0]["messages"], json!([]));

    let change = json!({ "reply": " In the player? ", "state": "planned" });
    assert_eq!(site.update(&me, 1, change).await, StatusCode::NO_CONTENT);
    assert_eq!(site.read(&me, "").await[0]["waiting"], false);
    let news = site.updates(&key, 0).await;
    assert_eq!(news["threads"][0]["state"], "planned");
    let messages = news["threads"][0]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["author"], "developer");
    assert_eq!(messages[0]["text"], "In the player?");
    assert_eq!(messages[1]["author"], "status");
    assert_eq!(messages[1]["state"], "planned");
    let seen = messages[1]["revision"].as_i64().unwrap();
    let news = site.updates(&key, seen).await;
    assert_eq!(news["threads"][0]["messages"], json!([]));

    for _ in 0..2 {
        let status = site.reply(&key, "a", "Everywhere").await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    assert_eq!(site.read(&me, "").await[0]["waiting"], true);
    let messages = &site.read(&me, "/1").await["messages"];
    assert_eq!(
        messages.as_array().unwrap().len(),
        4,
        "the reply is there once"
    );
    // Closing it without having seen the reply.
    let change = json!({ "state": "closed", "seen": seen });
    let response = site.inbox(&me, Method::POST, "/1", change).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(site.read(&me, "/1").await["state"], "planned");
}

#[tokio::test]
async fn statuses_and_opening_again() {
    let site = Site::new().await;
    let me = site.developer().await;
    let key = key(1);
    site.send(json!({ "key": key, "kind": "bug", "message": "It broke" }))
        .await;
    for (state, version, shown) in [
        ("in_progress", "ignored", json!(["in_progress", null])),
        ("closed", "", json!(["closed", null])),
        ("done", " 2026.4.0 ", json!(["done", "2026.4.0"])),
    ] {
        let change = json!({ "state": state, "version": version });
        // The second time changes nothing.
        for _ in 0..2 {
            let status = site.update(&me, 1, change.clone()).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
        }
        let news = site.updates(&key, 0).await;
        let thread = &news["threads"][0];
        assert_eq!(json!([thread["state"], thread["version"]]), shown);
        let last = thread["messages"].as_array().unwrap().last().unwrap();
        assert_eq!(json!([last["state"], last["version"]]), shown);
    }

    site.reply(&key, "a", "Still broken").await;
    let news = site.updates(&key, 0).await;
    assert_eq!(news["threads"][0]["state"], "open");
    assert_eq!(news["threads"][0]["messages"].as_array().unwrap().len(), 3);
    let change = json!({ "state": "lost" });
    assert!(site.update(&me, 1, change).await.is_client_error());
}

#[tokio::test]
async fn from_the_website() {
    let site = Site::new().await;
    let me = site.developer().await;
    site.send(json!({ "message": "Hi", "email": "viewer@example.com" }))
        .await;
    let thread = site.read(&me, "/1").await;
    assert_eq!(thread["email"], "viewer@example.com");
    assert_eq!(thread["can_reply"], false);
    let change = json!({ "reply": "Hello", "state": "open" });
    assert_eq!(site.update(&me, 1, change).await, StatusCode::BAD_REQUEST);
    let change = json!({ "state": "done" });
    assert_eq!(site.update(&me, 1, change).await, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn deleting() {
    let site = Site::new().await;
    let me = site.developer().await;
    for n in 1..=3 {
        site.send(json!({ "key": key(n), "message": "Hi" })).await;
    }
    let response = site.inbox(&me, Method::DELETE, "/2", json!(null)).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response = site.inbox(&me, Method::DELETE, "/2", json!(null)).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(site.updates(&key(2), 0).await["gone"], json!([key(2)]));
    assert_eq!(site.reply(&key(2), "a", "Hi?").await, StatusCode::GONE);

    // Only what was closed long enough ago.
    site.update(&me, 1, json!({ "state": "done" })).await;
    let day = 24 * 60 * 60;
    store::clean(&site.db, store::now() + 364 * day)
        .await
        .unwrap();
    assert_eq!(site.updates(&key(1), 0).await["gone"], json!([]));
    store::clean(&site.db, store::now() + 366 * day)
        .await
        .unwrap();
    assert_eq!(site.updates(&key(1), 0).await["gone"], json!([key(1)]));
    assert_eq!(site.updates(&key(3), 0).await["gone"], json!([]));
}

#[tokio::test]
async fn only_developers_get_in() {
    let site = Site::new().await;
    site.send(json!({ "key": key(1), "message": "Private" }))
        .await;
    let refused = async |cookie: &str| {
        for (method, path) in [
            (Method::GET, ""),
            (Method::GET, "/1"),
            (Method::POST, "/1"),
            (Method::DELETE, "/1"),
        ] {
            let body = json!({ "state": "closed", "seen": 100 });
            let response = site.inbox(cookie, method, path, body).await;
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
        }
    };
    refused("").await;
    refused("__Host-inbox=").await;
    for (user, password) in [(USER, "wrong"), ("someone", PASSWORD), ("", "")] {
        let response = site.sign_in(user, password).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(!response.headers().contains_key("set-cookie"));
    }

    let me = site.developer().await;
    assert_eq!(site.read(&me, "").await.as_array().unwrap().len(), 1);
    site.inbox(&me, Method::DELETE, "/session", json!(null))
        .await;
    refused(&me).await;

    // Runs out by itself.
    let me = site.developer().await;
    sqlx::query("UPDATE session SET expires_at = ?")
        .bind(store::now())
        .execute(&site.db)
        .await
        .unwrap();
    refused(&me).await;

    // Five tries so far; the right password doesn't help after ten.
    for _ in 0..5 {
        site.sign_in(USER, "wrong").await;
    }
    let response = site.sign_in(USER, PASSWORD).await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(Login::new(USER, "too short").is_err());
}

#[tokio::test]
async fn a_new_password_signs_everyone_out() {
    let mut site = Site::new().await;
    let me = site.developer().await;
    let app = App {
        db: site.db.clone(),
        login: Some(Login::new(USER, "another long password").unwrap()),
        limits: Limits::default(),
        ip_header: None,
    };
    site.router = router(app, Path::new("public"));
    let response = site.inbox(&me, Method::GET, "", json!(null)).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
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
    assert!(store::list(&site.db).await.unwrap().is_empty());
    // Kinds and fields from newer apps are fine.
    site.send(json!({ "message": "Nice", "kind": "praise", "new_field": 1 }))
        .await;
    assert_eq!(store::list(&site.db).await.unwrap()[0].kind, "other");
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
async fn replies_with_a_made_up_key_dont_count() {
    let site = Site::new().await;
    for n in 0..31 {
        assert_eq!(
            site.reply(&key(9), &n.to_string(), "Hi").await,
            StatusCode::GONE
        );
    }
    site.send(json!({ "message": "Hi", "key": key(1) })).await;
    assert_eq!(
        site.reply(&key(1), "1", "More").await,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn serves_the_pages() {
    let site = Site::new().await;
    for path in [
        "/",
        "/privacy",
        "/privacy.html",
        "/terms",
        "/feedback",
        "/inbox",
    ] {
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
