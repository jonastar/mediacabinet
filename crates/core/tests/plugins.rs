//! Plugins: tokens, introductions, settings and what fetchers are told.

use std::collections::BTreeMap;

use cabinet_core::acquisition::{self, AcquisitionState, AcquisitionUpdate};
use cabinet_core::plugins::protocol::{FetcherResults, PluginHello, PluginState};
use cabinet_core::plugins::{self, Identity, PluginError};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn setup() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = cabinet_core::db::open(&dir.path().join("cabinet.db"))
        .await
        .unwrap();
    (dir, pool)
}

fn hello(settings: Value) -> PluginHello {
    serde_json::from_value(json!({
        "protocol": 1,
        "name": "Folder",
        "version": "1",
        "capabilities": { "fetcher": { "search": true }, "teleport": {} },
        "settings": settings,
    }))
    .unwrap()
}

async fn identify(pool: &SqlitePool, token: &str) -> Identity {
    plugins::verify(pool, token).await.unwrap().unwrap()
}

fn values(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

#[tokio::test]
async fn a_new_token_replaces_the_old_one() {
    let (_dir, pool) = setup().await;
    let added = plugins::create(&pool, " Folder ").await.unwrap();
    assert_eq!(added.plugin.name, "Folder");
    assert_eq!(added.plugin.source, "plugin:1");
    assert!(plugins::is_plugin_token(&added.token));
    assert!(added.token.starts_with(&added.plugin.token_prefix));
    let old = identify(&pool, &added.token).await;

    let renewed = plugins::renew_token(&pool, old.id).await.unwrap();
    assert!(
        plugins::verify(&pool, &added.token)
            .await
            .unwrap()
            .is_none()
    );
    // Nor can a connection made with the old one still introduce itself.
    let hello = hello(json!([]));
    assert!(!plugins::record_hello(&pool, &old, &hello).await.unwrap());
    let new = identify(&pool, &renewed.token).await;
    assert!(plugins::record_hello(&pool, &new, &hello).await.unwrap());

    assert!(plugins::create(&pool, "  ").await.is_err());
}

#[tokio::test]
async fn removing_one_clears_only_its_reports() {
    let (_dir, pool) = setup().await;
    sqlx::raw_sql(
        "INSERT INTO library (id, name, kind) VALUES (1, 'Movies', 'movies');
         INSERT INTO item (id, library_id, kind, title) VALUES (1, 1, 'movie', 'A');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let id = plugins::create(&pool, "Folder").await.unwrap().plugin.id;
    let report = AcquisitionUpdate {
        state: AcquisitionState::Active,
        message: None,
        detail: None,
        expires_in_seconds: None,
    };
    for source in [plugins::source(id).as_str(), "sonarr"] {
        acquisition::set(&pool, 1, source, &report).await.unwrap();
    }
    plugins::remove(&pool, id).await.unwrap();
    let left: Vec<String> = sqlx::query_scalar("SELECT source FROM acquisition")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, ["sonarr"]);
    assert!(matches!(
        plugins::remove(&pool, id).await,
        Err(PluginError::NotFound)
    ));
}

#[tokio::test]
async fn settings_keep_secrets_and_defaults() {
    let (_dir, pool) = setup().await;
    let added = plugins::create(&pool, "Folder").await.unwrap();
    let id = added.plugin.id;
    let hello = hello(json!([
        { "key": "folder", "type": "text", "label": "Folder", "required": true },
        { "key": "auto", "type": "switch", "label": "Auto", "default": true },
        { "key": "limit", "type": "number", "label": "Limit" },
        { "key": "password", "type": "secret", "label": "Password" },
        { "key": "mode", "type": "choice", "label": "Mode",
          "options": [{ "value": "copy", "label": "Copy" }] },
    ]));
    plugins::check_hello(&hello).unwrap();
    let a = identify(&pool, &added.token).await;
    plugins::record_hello(&pool, &a, &hello).await.unwrap();

    let draft = plugins::draft_settings(
        &pool,
        id,
        values(json!({ "limit": "3", "mode": "move", "nope": 1 })),
    )
    .await
    .unwrap();
    let wrong: Vec<&str> = draft.errors.keys().map(String::as_str).collect();
    assert_eq!(wrong, ["folder", "limit", "mode", "nope"]);

    let draft = plugins::draft_settings(
        &pool,
        id,
        values(json!({ "folder": "/in", "password": "hunter2", "mode": "copy" })),
    )
    .await
    .unwrap();
    assert!(draft.errors.is_empty());
    plugins::save_settings(&pool, id, &draft).await.unwrap();

    // Changing one leaves the rest, the secret included.
    let draft = plugins::draft_settings(&pool, id, values(json!({ "mode": null, "limit": 2 })))
        .await
        .unwrap();
    assert!(draft.errors.is_empty());
    plugins::save_settings(&pool, id, &draft).await.unwrap();

    let told = plugins::state(&pool, id, "1").await.unwrap().settings;
    let all = json!({ "folder": "/in", "auto": true, "limit": 2, "password": "hunter2" });
    assert_eq!(told, values(all));

    let shown = plugins::get(&pool, id).await.unwrap();
    assert_eq!(
        shown.settings,
        values(json!({ "folder": "/in", "auto": true, "limit": 2 }))
    );
    assert_eq!(shown.secrets_set, ["password"]);
    assert!(!json!(shown).to_string().contains("hunter2"));
}

#[tokio::test]
async fn fetchers_are_told_about_episodes_and_movies() {
    let (_dir, pool) = setup().await;
    sqlx::raw_sql(
        "INSERT INTO library (id, name, kind) VALUES (1, 'Movies', 'movies'), (2, 'Clips', 'folders');
         INSERT INTO item (id, library_id, kind, title, airs_at) VALUES
             (1, 1, 'movie', 'A', 100), (2, 2, 'movie', 'clip', NULL);
         INSERT INTO external_id (item_id, provider, value, is_primary, library_id, kind)
             VALUES (1, 'tmdb', '7', 1, 1, 'movie');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let item = plugins::item(&pool, 1).await.unwrap();
    assert_eq!((item.title.as_str(), item.airs_at), ("A", Some(100)));
    assert_eq!(item.external_ids, [("tmdb".into(), "7".into())]);
    // A folder library's videos can't be looked up, and 3 isn't there.
    assert!(plugins::item(&pool, 2).await.is_err());
    assert!(plugins::item(&pool, 3).await.is_err());
}

#[test]
fn results_are_cut_to_what_can_be_shown() {
    let mut results = vec![
        json!({ "id": "", "title": "no id" }),
        json!({ "id": "x", "title": " " }),
        json!({ "id": "a", "title": "t".repeat(9000), "size": -1, "note": "" }),
    ];
    results.extend((0..500).map(|i| json!({ "id": i.to_string(), "title": "b" })));
    let found = serde_json::from_value(json!({ "results": results })).unwrap();
    let found = plugins::tidy_results(found).results;
    assert_eq!(found.len(), 200);
    assert_eq!(found[0].id, "a");
    assert_eq!(found[0].title.len(), 500);
    assert_eq!((found[0].size, found[0].note.as_ref()), (None, None));
}

#[test]
fn results_link_only_to_web_pages() {
    let links = [
        ("https://example.com/a", true),
        ("http://192.168.1.10:9000/a", true),
        ("javascript:alert(1)", false),
        (" javascript:alert(1)", false),
        ("data:text/html,x", false),
        ("//example.com", false),
        ("", false),
    ];
    for (url, kept) in links {
        let found = json!({ "results": [{ "id": "a", "title": "A", "url": url }] });
        let found = plugins::tidy_results(serde_json::from_value(found).unwrap());
        assert_eq!(found.results[0].url.is_some(), kept, "{url}");
    }
}

#[test]
fn results_languages_become_the_codes_files_have() {
    let tidy = |languages: Value| {
        let found = json!({ "results": [{
            "id": "a", "title": "A", "audio_languages": languages, "subtitle_languages": languages,
        }] });
        let found = plugins::tidy_results(serde_json::from_value(found).unwrap());
        let result = found.results.into_iter().next().unwrap();
        assert_eq!(result.audio_languages, result.subtitle_languages);
        result.audio_languages
    };
    let codes = |list: &[&str]| Some(list.iter().map(|c| c.to_string()).collect::<Vec<_>>());
    assert_eq!(
        tidy(json!(["en", " ENG ", "English", "no", "pt-BR", "isl"])),
        codes(&["eng", "nor", "pt-br", "isl"])
    );
    assert_eq!(
        tidy(json!(["", "und", "<b>", "a b", "x-", "en"])),
        codes(&["eng"])
    );
    for nothing in [json!(null), json!([]), json!(["und"])] {
        assert_eq!(tidy(nothing), None);
    }
}

#[test]
fn refuses_a_hello_that_makes_no_sense() {
    let field = |extra: Value| {
        let mut field = json!({ "key": "a", "type": "text", "label": "A" });
        field
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        field
    };
    assert_eq!(
        plugins::check_hello(&hello(json!([field(json!({}))]))),
        Ok(())
    );
    for bad in [
        json!([field(json!({ "key": "A b" }))]),
        json!([field(json!({ "label": "" }))]),
        json!([field(json!({})), field(json!({}))]),
        json!([field(json!({ "type": "choice" }))]),
        json!([field(
            json!({ "options": [{ "value": "a", "label": "A" }] })
        )]),
        json!([field(json!({ "default": 3 }))]),
        json!([field(json!({ "type": "secret", "default": "x" }))]),
    ] {
        assert!(plugins::check_hello(&hello(bad.clone())).is_err(), "{bad}");
    }
    let mut script = hello(json!([]));
    script.url = Some("javascript:alert(1)".into());
    assert!(plugins::check_hello(&script).is_err());
}

/// The examples in docs/plugins.md are what the code reads and writes.
#[test]
fn the_documented_messages_parse() {
    let doc = include_str!("../../../docs/plugins.md");
    let examples: Vec<Value> = doc
        .split("```json\n")
        .skip(1)
        .map(|rest| serde_json::from_str(rest.split("```").next().unwrap()).unwrap())
        .collect();
    let said = examples
        .iter()
        .find(|e| e["method"] == "hello")
        .expect("a hello");
    let said: PluginHello = serde_json::from_value(said["params"].clone()).unwrap();
    plugins::check_hello(&said).unwrap();

    let answer = examples
        .iter()
        .find(|e| e["result"]["source"].is_string())
        .expect("an answer to hello");
    let state: PluginState = serde_json::from_value(answer["result"].clone()).unwrap();
    assert_eq!(serde_json::to_value(state).unwrap(), answer["result"]);

    let found = examples
        .iter()
        .find(|e| e["results"].is_array())
        .expect("search results");
    let results: FetcherResults = serde_json::from_value(found.clone()).unwrap();
    assert_eq!(serde_json::to_value(results).unwrap(), *found);
}
