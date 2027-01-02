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
        group: None,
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
    // A plugin gone wrong doesn't keep the server busy.
    let many: Vec<String> = (0..200_000).map(|n| format!("x-{n}")).collect();
    assert_eq!(tidy(json!(many)).unwrap().len(), 100);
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

/// Season 0 with one special, season 1 with three episodes and season 2 with two:
/// 11 and 13 have files, 22 isn't out yet.
async fn a_series(pool: &SqlitePool) {
    sqlx::raw_sql(
        "INSERT INTO library (id, name, kind) VALUES (1, 'TV', 'tv');
         INSERT INTO library_root (id, library_id, path) VALUES (1, 1, '/tv');
         INSERT INTO item (id, library_id, kind, title) VALUES (1, 1, 'series', 'Show'),
             (2, 1, 'series', 'Other');
         INSERT INTO series (item_id) VALUES (1), (2);
         INSERT INTO item (id, library_id, kind, parent_id, title, airs_at) VALUES
             (5, 1, 'episode', 1, 'Special', 100),
             (11, 1, 'episode', 1, 'A', 100), (12, 1, 'episode', 1, 'B', 100),
             (13, 1, 'episode', 1, 'C', 100), (21, 1, 'episode', 1, 'D', 100),
             (22, 1, 'episode', 1, 'E', 4000000000), (31, 1, 'episode', 2, 'X', 100);
         INSERT INTO ordering (id, series_id, name, kind, source, is_default)
             VALUES (1, 1, 'Aired', 'aired', 'tmdb', 1);
         INSERT INTO ordering_season (id, ordering_id, number) VALUES (1, 1, 0), (2, 1, 1), (3, 1, 2);
         INSERT INTO ordering_entry (ordering_id, position, ordering_season_id, episode_number, item_id)
             VALUES (1, 1, 1, 1, 5), (1, 2, 2, 1, 11), (1, 3, 2, 2, 12), (1, 4, 2, 3, 13),
                    (1, 5, 3, 1, 21), (1, 6, 3, 2, 22);
         INSERT INTO media_file (id, root_id, library_id, relative_path, size, mtime) VALUES
             (1, 1, 1, 'a.mkv', 1, 1), (2, 1, 1, 'c.mkv', 1, 1);
         INSERT INTO file_link (file_id, item_id, library_id, confidence, source) VALUES
             (1, 11, 1, 1, 'user'), (2, 13, 1, 1, 'user');",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn packs_cover_what_is_out_of_a_season() {
    let (_dir, pool) = setup().await;
    a_series(&pool).await;
    let series = plugins::series(&pool, 1, 1000).await.unwrap();
    let told: Vec<i64> = series.told.episodes.iter().map(|e| e.item_id).collect();
    assert_eq!(told, [5, 11, 12, 13, 21, 22], "all of them, in order");
    assert!(
        plugins::series(&pool, 11, 1000).await.is_err(),
        "an episode"
    );

    let found = |covers: Value, item: Option<i64>| {
        let result = json!({ "id": "a", "title": "A", "covers": covers });
        let found = serde_json::from_value(json!({ "results": [result] })).unwrap();
        let found = series.found(found, item);
        let covers = found.results.into_iter().next().map(|r| r.covers);
        (
            covers.map(|c| c.map(|c| (c.seasons, c.episodes))),
            found.episodes,
        )
    };
    let pack =
        |seasons: &[i64], episodes: &[i64]| Some(Some((seasons.to_vec(), episodes.to_vec())));
    let (covers, episodes) = found(json!({ "seasons": [1] }), None);
    assert_eq!(covers, pack(&[1], &[11, 12, 13]));
    let files: Vec<bool> = episodes.iter().map(|e| e.has_file).collect();
    assert_eq!(files, [true, false, true]);

    for (covers, item, expected) in [
        // Not what isn't out, nor specials, unless they're named.
        (
            json!({ "seasons": [2, 1, 2] }),
            None,
            pack(&[1, 2], &[11, 12, 13, 21]),
        ),
        (
            json!({ "series": true }),
            None,
            pack(&[], &[11, 12, 13, 21]),
        ),
        (
            json!({ "seasons": [2], "episodes": [22, 5] }),
            None,
            pack(&[2], &[5, 21, 22]),
        ),
        // Seasons that aren't there and episodes of another series.
        (json!({ "seasons": [9] }), None, None),
        (
            json!({ "seasons": [1, 9], "episodes": [31] }),
            None,
            pack(&[1], &[11, 12, 13]),
        ),
        (json!(null), None, None),
        // Searched for from an episode.
        (json!(null), Some(12), Some(None)),
        (
            json!({ "seasons": [1] }),
            Some(12),
            pack(&[1], &[11, 12, 13]),
        ),
        (json!({ "seasons": [1] }), Some(21), None),
        (json!({ "episodes": [12] }), Some(12), Some(None)),
        (json!({ "episodes": [12] }), None, pack(&[], &[12])),
    ] {
        assert_eq!(found(covers.clone(), item).0, expected, "{covers} {item:?}");
    }

    assert!(series.check([11, 22].into_iter()).is_ok());
    assert!(series.check([11, 31].into_iter()).is_err());
    assert!(series.check([].into_iter()).is_err());
}

#[test]
fn an_episode_is_picked_once() {
    let picked = serde_json::from_value(json!([
        { "item_id": 1, "replace": true }, { "item_id": 2 }, { "item_id": 1 },
    ]))
    .unwrap();
    let picked = plugins::tidy_picked(picked);
    let got: Vec<(i64, bool)> = picked.iter().map(|e| (e.item_id, e.replace)).collect();
    assert_eq!(got, [(1, true), (2, false)]);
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
    let report = examples
        .iter()
        .find(|e| e["group"].is_object() && e["state"].is_string())
        .expect("a report on part of a pack");
    let report: AcquisitionUpdate = serde_json::from_value(report.clone()).unwrap();
    assert!(report.group.is_some());

    let results: FetcherResults = serde_json::from_value(found.clone()).unwrap();
    assert_eq!(serde_json::to_value(results).unwrap(), *found);
}
