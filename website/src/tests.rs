use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::extract::{Json, State};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::post;
use axum::{Router, response::Response};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;

type Filed = Arc<Mutex<Vec<Value>>>;

/// Stands in for GitHub: keeps the issues, and answers with `status`.
async fn github(status: StatusCode) -> (GitHub, Filed) {
    let filed = Filed::default();
    let router =
        Router::new()
            .route(
                "/repos/someone/feedback/issues",
                post(
                    move |State(filed): State<Filed>,
                          headers: HeaderMap,
                          Json(issue): Json<Value>| async move {
                        assert_eq!(headers["authorization"], "Bearer secret");
                        filed.lock().unwrap().push(issue);
                        status
                    },
                ),
            )
            .with_state(filed.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    let github = GitHub::new(&api, "someone/feedback", "secret".into()).unwrap();
    (github, filed)
}

fn site(github: Option<GitHub>) -> Router {
    let app = App {
        github,
        limits: Limits::default(),
        ip_header: Some(HeaderName::from_static("x-forwarded-for")),
    };
    router(app, &Path::new(env!("CARGO_MANIFEST_DIR")).join("public"))
}

async fn send(site: &Router, body: Value) -> Response {
    let request = Request::post("/api/feedback")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    site.clone().oneshot(request).await.unwrap()
}

async fn get(path: &str) -> Response {
    let request = Request::get(path).body(Body::empty()).unwrap();
    site(None).oneshot(request).await.unwrap()
}

async fn error(response: Response) -> String {
    let body = to_bytes(response.into_body(), 10_000).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    body["error"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn files_an_issue() {
    let (github, filed) = github(StatusCode::CREATED).await;
    let response = send(
        &site(Some(github)),
        json!({
            "kind": "bug",
            "message": "Subtitles are late\r\nBy two seconds.",
            "email": "viewer@example.com",
            "details": { "app": "android", "app_version": "2026.1.0" },
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        *filed.lock().unwrap(),
        [json!({
            "title": "Subtitles are late",
            "body": "```text\nSubtitles are late\nBy two seconds.\n```\n\n\
                     Reply to:\n\n```text\nviewer@example.com\n```\n\n\
                     Details:\n\n```text\napp: android\napp_version: 2026.1.0\n```",
            "labels": ["feedback", "bug"],
        })]
    );
}

#[tokio::test]
async fn a_message_is_enough_and_unknown_kinds_are_taken() {
    let (github, filed) = github(StatusCode::CREATED).await;
    let site = site(Some(github));
    for body in [
        json!({ "message": "Nice" }),
        json!({ "message": "Nice", "kind": "praise", "new_field": 1 }),
    ] {
        assert_eq!(send(&site, body).await.status(), StatusCode::NO_CONTENT);
    }
    for issue in filed.lock().unwrap().iter() {
        assert_eq!(issue["labels"], json!(["feedback"]));
    }
}

#[tokio::test]
async fn text_cannot_leave_its_code_block() {
    let (github, filed) = github(StatusCode::CREATED).await;
    let message = "@someone look\n````\n![x](https://example.com/x.png)";
    let details = json!({ "app": "web\n```\n@someone" });
    send(
        &site(Some(github)),
        json!({ "message": message, "details": details }),
    )
    .await;
    let filed = filed.lock().unwrap();
    assert_eq!(filed[0]["title"], "@\u{200b}someone look");
    let body = filed[0]["body"].as_str().unwrap();
    assert!(body.starts_with(&format!("`````text\n{message}\n`````\n")));
    assert!(body.ends_with("````text\napp: web ``` @someone\n````"));
}

#[tokio::test]
async fn long_lines_are_wrapped_and_titles_shortened() {
    let (github, filed) = github(StatusCode::CREATED).await;
    let message = "word ".repeat(60);
    send(&site(Some(github)), json!({ "message": message })).await;
    let filed = filed.lock().unwrap();
    assert!(filed[0]["title"].as_str().unwrap().chars().count() <= 81);
    let body = filed[0]["body"].as_str().unwrap();
    assert!(body.lines().all(|line| line.len() <= 100));
    assert_eq!(body.matches("word").count(), 60);
}

#[tokio::test]
async fn refuses_what_it_cannot_use() {
    let (github, filed) = github(StatusCode::CREATED).await;
    let site = site(Some(github));
    for body in [
        json!({}),
        json!({ "message": "  \n " }),
        json!({ "message": "a".repeat(5001) }),
        json!({ "message": "Hi", "email": "not an address" }),
        json!({ "message": "Hi", "details": { "app": "a".repeat(501) } }),
        json!({ "message": "a".repeat(70_000) }),
    ] {
        let response = send(&site, body).await;
        assert!(response.status().is_client_error());
        assert!(!error(response).await.is_empty());
    }
    assert!(filed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn bots_think_it_worked() {
    let (github, filed) = github(StatusCode::CREATED).await;
    let body = json!({ "message": "Buy now", "leave_empty": "https://example.com" });
    let response = send(&site(Some(github)), body).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(filed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn says_when_it_was_not_sent() {
    let body = json!({ "message": "Hi" });
    let off = send(&site(None), body.clone()).await;
    assert_eq!(off.status(), StatusCode::SERVICE_UNAVAILABLE);

    let (github, _) = github(StatusCode::UNAUTHORIZED).await;
    let failed = send(&site(Some(github)), body).await;
    assert_eq!(failed.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn limits_by_the_address_the_proxy_added() {
    let (github, _) = github(StatusCode::CREATED).await;
    let site = site(Some(github));
    let send = async |forwarded: String| {
        let request = Request::post("/api/feedback")
            .header("content-type", "application/json")
            .header("x-forwarded-for", forwarded)
            .body(Body::from(r#"{"message":"Hi"}"#))
            .unwrap();
        site.clone().oneshot(request).await.unwrap().status()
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
    for path in ["/", "/privacy", "/privacy.html", "/terms", "/feedback"] {
        let response = get(path).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["content-type"], "text/html", "{path}");
        assert_eq!(response.headers()["cache-control"], "no-cache", "{path}");
        assert!(response.headers().contains_key("content-security-policy"));
    }
    let icon = get("/favicon.svg").await;
    assert_eq!(icon.headers()["cache-control"], "public, max-age=604800");
    for path in ["/nothing", "/../Cargo.toml", "/%2e%2e/Cargo.toml"] {
        assert_eq!(get(path).await.status(), StatusCode::NOT_FOUND, "{path}");
    }
}
