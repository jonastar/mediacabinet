//! Plugins: separate programs that connect to the server with a token of their
//! own. Design: `docs/plugins.md`. This is what's kept about them; the connection
//! is in the server crate.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::acquisition;
use crate::apikeys::{hash_secret, random_token};
use crate::catalog::EpisodeNumber;
use crate::scan::sidecar::normalize_language;
use crate::wanted::WantedError;

pub mod protocol;

use protocol::{
    FetcherCovers, FetcherResult, FetcherResults, PROTOCOL, PickedEpisode, PluginCapabilities,
    PluginEpisode, PluginHello, PluginItem, PluginSeries, PluginSetting, PluginSettingType,
    PluginState,
};

/// Marks a token as a plugin's.
const TOKEN_PREFIX: &str = "mcplugin_";
const NAME_MAX: usize = 100;
const TEXT_MAX: usize = 500;
const SETTINGS_MAX: usize = 50;
const OPTIONS_MAX: usize = 100;
/// The longest value of a text or secret setting.
const VALUE_MAX: usize = 10_000;
/// The longest link of a search result.
const URL_MAX: usize = 2000;
/// How many languages a result may list.
const LANGUAGES_MAX: usize = 100;
/// How many search results are shown.
const RESULTS_MAX: usize = 200;

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

fn invalid<T>(message: impl Into<String>) -> Result<T, PluginError> {
    Err(PluginError::Invalid(message.into()))
}

/// How a plugin introduced itself.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PluginAbout {
    pub name: String,
    pub version: String,
    /// Its own page, if it has one.
    pub url: Option<String>,
    pub capabilities: PluginCapabilities,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Plugin {
    pub id: i64,
    /// The admin's name for it.
    pub name: String,
    /// What it reports acquisitions as: `plugin:<id>`.
    pub source: String,
    /// The token's first characters, to recognise it.
    pub token_prefix: String,
    pub created_at: i64,
    pub connected: bool,
    pub last_connected_at: Option<i64>,
    /// None until it has connected.
    pub about: Option<PluginAbout>,
    /// The settings it has.
    pub setting_fields: Vec<PluginSetting>,
    /// Their values, without secrets.
    pub settings: BTreeMap<String, Value>,
    /// Keys of the secrets that have a value.
    pub secrets_set: Vec<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct NewPlugin {
    pub plugin: Plugin,
    /// What the plugin connects with. Shown only now.
    pub token: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    name: String,
    token_prefix: String,
    hello: Option<String>,
    settings: String,
    created_at: i64,
    last_connected_at: Option<i64>,
}

const COLUMNS: &str = "id, name, token_prefix, hello, settings, created_at, last_connected_at";

impl Row {
    fn hello(&self) -> Option<PluginHello> {
        serde_json::from_str(self.hello.as_deref()?).ok()
    }

    fn fields(&self) -> Vec<PluginSetting> {
        self.hello().map(|h| h.settings).unwrap_or_default()
    }

    fn stored(&self) -> BTreeMap<String, Value> {
        serde_json::from_str(&self.settings).unwrap_or_default()
    }

    fn into_plugin(self) -> Plugin {
        let hello = self.hello();
        let fields = self.fields();
        let mut settings = effective(&fields, &self.stored());
        let mut secrets_set = Vec::new();
        for field in fields
            .iter()
            .filter(|f| f.kind == PluginSettingType::Secret)
        {
            if settings.remove(&field.key).is_some() {
                secrets_set.push(field.key.clone());
            }
        }
        Plugin {
            id: self.id,
            source: source(self.id),
            name: self.name,
            token_prefix: self.token_prefix,
            created_at: self.created_at,
            connected: false,
            last_connected_at: self.last_connected_at,
            about: hello.map(|h| PluginAbout {
                name: h.name,
                version: h.version,
                url: h.url,
                capabilities: h.capabilities,
            }),
            setting_fields: fields,
            settings,
            secrets_set,
        }
    }
}

/// The acquisition source of plugin `id`.
pub fn source(id: i64) -> String {
    format!("plugin:{id}")
}

async fn row(pool: &SqlitePool, id: i64) -> Result<Row, PluginError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM plugin WHERE id = ?"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(PluginError::NotFound)
}

/// Every plugin. `connected` is for the caller to fill in.
pub async fn list(pool: &SqlitePool) -> Result<Vec<Plugin>, PluginError> {
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM plugin ORDER BY id"
    )))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Row::into_plugin).collect())
}

pub async fn get(pool: &SqlitePool, id: i64) -> Result<Plugin, PluginError> {
    Ok(row(pool, id).await?.into_plugin())
}

fn new_token() -> (String, String) {
    let token = format!("{TOKEN_PREFIX}{}", random_token());
    let prefix = token.chars().take(TOKEN_PREFIX.len() + 6).collect();
    (token, prefix)
}

fn check_name(name: &str) -> Result<&str, PluginError> {
    let name = name.trim();
    if name.is_empty() {
        return invalid("Give the plugin a name.");
    }
    if name.chars().count() > NAME_MAX {
        return invalid(format!("The name can be at most {NAME_MAX} characters."));
    }
    Ok(name)
}

pub async fn create(pool: &SqlitePool, name: &str) -> Result<NewPlugin, PluginError> {
    let name = check_name(name)?;
    let (token, prefix) = new_token();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO plugin (name, token_hash, token_prefix) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(name)
    .bind(hash_secret(&token))
    .bind(prefix)
    .fetch_one(pool)
    .await?;
    Ok(NewPlugin {
        plugin: get(pool, id).await?,
        token,
    })
}

/// Gives a plugin a new token; the old one stops working.
pub async fn renew_token(pool: &SqlitePool, id: i64) -> Result<NewPlugin, PluginError> {
    let (token, prefix) = new_token();
    let done = sqlx::query("UPDATE plugin SET token_hash = ?, token_prefix = ? WHERE id = ?")
        .bind(hash_secret(&token))
        .bind(prefix)
        .bind(id)
        .execute(pool)
        .await?;
    if done.rows_affected() == 0 {
        return Err(PluginError::NotFound);
    }
    Ok(NewPlugin {
        plugin: get(pool, id).await?,
        token,
    })
}

/// Removes a plugin with its token, settings and acquisition reports.
pub async fn remove(pool: &SqlitePool, id: i64) -> Result<(), PluginError> {
    let done = sqlx::query("DELETE FROM plugin WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    if done.rows_affected() == 0 {
        return Err(PluginError::NotFound);
    }
    let source = source(id);
    let items: Vec<i64> = sqlx::query_scalar("SELECT item_id FROM acquisition WHERE source = ?")
        .bind(&source)
        .fetch_all(pool)
        .await?;
    for item in items {
        match acquisition::clear(pool, item, &source).await {
            // Pruned meanwhile.
            Ok(()) | Err(WantedError::NotFound) => {}
            Err(WantedError::Invalid(m)) => return invalid(m),
            Err(WantedError::Db(e)) => return Err(e.into()),
        }
    }
    Ok(())
}

// ── Connecting ─────────────────────────────────────────────────────────────

/// A plugin making a request.
#[derive(Debug, Clone, Default)]
pub struct Identity {
    pub id: i64,
    /// Tells whether the token was replaced since.
    pub token_hash: String,
}

/// Whether a token looks like a plugin's, valid or not.
pub fn is_plugin_token(token: &str) -> bool {
    token.starts_with(TOKEN_PREFIX)
}

pub async fn verify(pool: &SqlitePool, token: &str) -> Result<Option<Identity>, sqlx::Error> {
    let token_hash = hash_secret(token);
    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM plugin WHERE token_hash = ?")
        .bind(&token_hash)
        .fetch_optional(pool)
        .await?;
    Ok(id.map(|id| Identity { id, token_hash }))
}

fn check_text(what: &str, text: &str, max: usize) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{what} is empty"));
    }
    if text.chars().count() > max {
        return Err(format!("{what} is longer than {max} characters"));
    }
    Ok(())
}

/// Whether a browser may be sent there: not `javascript:` or the like.
fn is_web_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Checks how a plugin introduces itself. The error is for its developer.
pub fn check_hello(hello: &PluginHello) -> Result<(), String> {
    check_text("name", &hello.name, NAME_MAX)?;
    check_text("version", &hello.version, NAME_MAX)?;
    if let Some(url) = &hello.url {
        check_text("url", url, TEXT_MAX)?;
        if !is_web_url(url) {
            return Err("url must start with http:// or https://".into());
        }
    }
    if hello.settings.len() > SETTINGS_MAX {
        return Err(format!("more than {SETTINGS_MAX} settings"));
    }
    let mut keys = HashSet::new();
    for field in &hello.settings {
        let key = &field.key;
        check_text("a setting's key", key, NAME_MAX)?;
        if !key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!("setting key {key} may only have a-z, 0-9 and _"));
        }
        if !keys.insert(key) {
            return Err(format!("two settings have the key {key}"));
        }
        check_text(&format!("{key}: label"), &field.label, NAME_MAX)?;
        if let Some(help) = &field.help {
            check_text(&format!("{key}: help"), help, TEXT_MAX)?;
        }
        if (field.kind == PluginSettingType::Choice) == field.options.is_empty() {
            return Err(format!(
                "{key}: a choice needs options, and nothing else has them"
            ));
        }
        if field.options.len() > OPTIONS_MAX {
            return Err(format!("{key}: more than {OPTIONS_MAX} options"));
        }
        for option in &field.options {
            check_text(
                &format!("{key}: an option's value"),
                &option.value,
                NAME_MAX,
            )?;
            check_text(
                &format!("{key}: an option's label"),
                &option.label,
                NAME_MAX,
            )?;
        }
        if let Some(default) = &field.default {
            if field.kind == PluginSettingType::Secret {
                return Err(format!("{key}: a secret can't have a default"));
            }
            if let Some(problem) = value_problem(field, default) {
                return Err(format!("{key}: the default doesn't fit: {problem}"));
            }
        }
    }
    Ok(())
}

/// Records how a plugin introduced itself. False if its token was replaced or
/// it was removed since it connected.
pub async fn record_hello(
    pool: &SqlitePool,
    plugin: &Identity,
    hello: &PluginHello,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE plugin SET hello = ?, last_connected_at = unixepoch()
         WHERE id = ? AND token_hash = ?",
    )
    .bind(json!(hello).to_string())
    .bind(plugin.id)
    .bind(&plugin.token_hash)
    .execute(pool)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// What the plugin is told it has.
pub async fn state(
    pool: &SqlitePool,
    id: i64,
    server_version: &str,
) -> Result<PluginState, PluginError> {
    let row = row(pool, id).await?;
    Ok(PluginState {
        protocol: PROTOCOL,
        server_version: server_version.to_string(),
        source: source(id),
        settings: effective(&row.fields(), &row.stored()),
    })
}

// ── Fetching ───────────────────────────────────────────────────────────────

/// The episode or movie as fetchers are told about it. Not a series, nor a
/// video in a folder library, which nobody can look up.
pub async fn item(pool: &SqlitePool, id: i64) -> Result<PluginItem, PluginError> {
    #[derive(sqlx::FromRow)]
    struct ItemRow {
        kind: String,
        title: String,
        airs_at: Option<i64>,
        series_id: Option<i64>,
        series_title: Option<String>,
        season: Option<i64>,
        number: Option<i64>,
        best_height: Option<i64>,
        cutoff_height: Option<i64>,
    }
    let row: Option<ItemRow> = sqlx::query_as(
        "SELECT st.kind, i.title, i.airs_at, s.id AS series_id, s.title AS series_title,
                os.number AS season, oe.episode_number AS number, st.best_height, q.cutoff_height
         FROM item_state st
         JOIN item i ON i.id = st.item_id
         JOIN library l ON l.id = i.library_id AND l.kind <> 'folders'
         LEFT JOIN item s ON s.id = st.parent_id
         LEFT JOIN ordering o ON o.series_id = s.id AND o.is_default
         LEFT JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = i.id
         LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
         LEFT JOIN quality_profile q ON q.id = st.quality_profile_id
         WHERE st.item_id = ? LIMIT 1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return invalid("Only episodes and movies with metadata can be searched for.");
    };
    Ok(PluginItem {
        item_id: id,
        external_ids: external_ids(pool, row.series_id.unwrap_or(id)).await?,
        kind: row.kind,
        title: row.title,
        airs_at: row.airs_at,
        series_id: row.series_id,
        series_title: row.series_title,
        number: EpisodeNumber::from_parts(row.season, row.number),
        best_height: row.best_height,
        cutoff_height: row.cutoff_height,
    })
}

/// A series' episode, for choosing what to get from a pack.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FoundEpisode {
    pub item_id: i64,
    pub number: Option<EpisodeNumber>,
    /// False when it's missing. One whose disk is away has a file.
    pub has_file: bool,
    pub best_height: Option<i64>,
    /// A tool is getting it already.
    pub in_progress: bool,
}

/// What a plugin found, for the web UI.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FoundResults {
    /// `covers` has every episode of a pack, seasons included.
    pub results: Vec<FetcherResult>,
    /// The episodes `covers` names, in order.
    pub episodes: Vec<FoundEpisode>,
}

/// A series' episodes: what plugins are told, and what decides about packs.
pub struct Series {
    pub told: PluginSeries,
    /// Alongside `told.episodes`.
    found: Vec<FoundEpisode>,
    /// Those that aren't out and have no file.
    ahead: HashSet<i64>,
}

/// A series as fetchers are told about it, with all its episodes.
pub async fn series(pool: &SqlitePool, id: i64, now: i64) -> Result<Series, PluginError> {
    #[derive(sqlx::FromRow)]
    struct EpisodeRow {
        item_id: i64,
        title: String,
        airs_at: Option<i64>,
        season: Option<i64>,
        number: Option<i64>,
        presence: String,
        release: String,
        best_height: Option<i64>,
        cutoff_height: Option<i64>,
        in_progress: bool,
    }
    let title: Option<String> = sqlx::query_scalar(
        "SELECT i.title FROM item i JOIN library l ON l.id = i.library_id AND l.kind <> 'folders'
         WHERE i.id = ? AND i.kind = 'series'",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some(title) = title else {
        return Err(PluginError::NotFound);
    };
    let rows: Vec<EpisodeRow> = sqlx::query_as(concat!(
        "SELECT st.item_id, i.title, i.airs_at, os.number AS season, oe.episode_number AS number,
                st.presence, st.release, st.best_height, q.cutoff_height, ",
        acquisition::in_progress_sql!("i.id"),
        " AS in_progress
         FROM item_state st
         JOIN item i ON i.id = st.item_id
         LEFT JOIN ordering o ON o.series_id = st.parent_id AND o.is_default
         LEFT JOIN ordering_entry oe ON oe.ordering_id = o.id AND oe.item_id = i.id
         LEFT JOIN ordering_season os ON os.id = oe.ordering_season_id
         LEFT JOIN quality_profile q ON q.id = st.quality_profile_id
         WHERE st.parent_id = ?
         GROUP BY st.item_id
         ORDER BY oe.position IS NULL, oe.position, i.airs_at, i.id"
    ))
    .bind(now)
    .bind(id)
    .fetch_all(pool)
    .await?;
    let mut series = Series {
        told: PluginSeries {
            series_id: id,
            title,
            external_ids: external_ids(pool, id).await?,
            cutoff_height: rows.iter().find_map(|r| r.cutoff_height),
            episodes: Vec::with_capacity(rows.len()),
        },
        found: Vec::with_capacity(rows.len()),
        ahead: HashSet::new(),
    };
    for r in rows {
        let number = EpisodeNumber::from_parts(r.season, r.number);
        let has_file = r.presence != "absent";
        if !has_file && r.release != "released" {
            series.ahead.insert(r.item_id);
        }
        series.found.push(FoundEpisode {
            item_id: r.item_id,
            number: number.clone(),
            has_file,
            best_height: r.best_height,
            in_progress: r.in_progress,
        });
        series.told.episodes.push(PluginEpisode {
            item_id: r.item_id,
            title: r.title,
            number,
            airs_at: r.airs_at,
            best_height: r.best_height,
        });
    }
    Ok(series)
}

impl Series {
    /// Which episodes a result has, in order. A whole season or series is only
    /// what's out of it; an episode named by itself counts anyway.
    fn covered(&self, covers: &FetcherCovers) -> Vec<i64> {
        self.found
            .iter()
            .filter(|e| {
                let season = e.number.as_ref().map(|n| n.season);
                let whole = match season {
                    None => false,
                    Some(None) => covers.series,
                    Some(Some(s)) => covers.seasons.contains(&s) || (covers.series && s != 0),
                };
                covers.episodes.contains(&e.item_id) || (whole && !self.ahead.contains(&e.item_id))
            })
            .map(|e| e.item_id)
            .collect()
    }

    /// Puts every episode a pack has in its `covers`, and leaves out results that
    /// have nothing to do with `item`, or with the series when there's no item.
    pub fn found(&self, mut found: FetcherResults, item: Option<i64>) -> FoundResults {
        let mut named = HashSet::new();
        found.results.retain_mut(|r| {
            let Some(covers) = &mut r.covers else {
                return item.is_some();
            };
            covers.episodes = self.covered(covers);
            covers.seasons.sort_unstable();
            covers.seasons.dedup();
            covers.seasons.retain(|s| {
                let has = |e: &&FoundEpisode| {
                    e.number.as_ref().is_some_and(|n| n.season == Some(*s))
                        && covers.episodes.contains(&e.item_id)
                };
                self.found.iter().any(|e| has(&e))
            });
            let fits = match item {
                Some(item) => covers.episodes.contains(&item),
                None => !covers.episodes.is_empty(),
            };
            // Nothing but the episode that was asked for: no pack.
            if item.is_some() && covers.episodes.len() == 1 {
                r.covers = None;
            } else if fits {
                named.extend(covers.episodes.iter().copied());
            }
            fits
        });
        FoundResults {
            results: found.results,
            episodes: self
                .found
                .iter()
                .filter(|e| named.contains(&e.item_id))
                .cloned()
                .collect(),
        }
    }

    /// Checks that `items` are episodes of this series, and at least one.
    pub fn check(&self, items: impl Iterator<Item = i64>) -> Result<(), PluginError> {
        let known: HashSet<i64> = self.found.iter().map(|e| e.item_id).collect();
        let mut any = false;
        for item in items {
            if !known.contains(&item) {
                return invalid(format!("{item} isn't an episode of {}.", self.told.title));
            }
            any = true;
        }
        if !any {
            return invalid("Choose at least one episode.");
        }
        Ok(())
    }
}

/// Each episode once; the first counts.
pub fn tidy_picked(mut episodes: Vec<PickedEpisode>) -> Vec<PickedEpisode> {
    let mut seen = HashSet::new();
    episodes.retain(|e| seen.insert(e.item_id));
    episodes
}

/// Provider IDs, the main one first.
async fn external_ids(pool: &SqlitePool, id: i64) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT provider, value FROM external_id WHERE item_id = ?
         ORDER BY is_primary DESC, provider",
    )
    .bind(id)
    .fetch_all(pool)
    .await
}

/// Language codes as files have them (`eng`), each once. One we don't know stays
/// if it looks like a code, such as `pt-BR`. None if there are none. What's past
/// the first [`LANGUAGES_MAX`] isn't looked at.
fn tidy_languages(given: Option<Vec<String>>) -> Option<Vec<String>> {
    let mut codes: Vec<String> = Vec::new();
    for language in given?.into_iter().take(LANGUAGES_MAX) {
        let language = language.trim().to_ascii_lowercase();
        let is_code = (2..=20).contains(&language.len())
            && language != "und"
            && language
                .split('-')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()));
        let code = normalize_language(&language).or_else(|| is_code.then_some(language));
        if let Some(code) = code.filter(|c| !codes.contains(c)) {
            codes.push(code);
        }
    }
    (!codes.is_empty()).then_some(codes)
}

/// Search results as they may be shown: not too many or too long, and none
/// that can't be picked.
pub fn tidy_results(mut found: FetcherResults) -> FetcherResults {
    let short = |text: &str| -> String { text.trim().chars().take(TEXT_MAX).collect() };
    found
        .results
        .retain(|r| !r.id.is_empty() && !r.title.trim().is_empty());
    found.results.truncate(RESULTS_MAX);
    for r in &mut found.results {
        r.title = short(&r.title);
        r.note = r.note.as_deref().map(short).filter(|n| !n.is_empty());
        r.url = r.url.take().filter(|u| is_web_url(u) && u.len() <= URL_MAX);
        r.size = r.size.filter(|s| *s > 0);
        r.height = r.height.filter(|h| *h > 0);
        r.audio_languages = tidy_languages(r.audio_languages.take());
        r.subtitle_languages = tidy_languages(r.subtitle_languages.take());
    }
    found
}

// ── Settings ───────────────────────────────────────────────────────────────

/// Why `value` can't be this setting's, if it can't.
fn value_problem(field: &PluginSetting, value: &Value) -> Option<String> {
    match field.kind {
        PluginSettingType::Text | PluginSettingType::Secret => match value.as_str() {
            None => Some("It has to be text.".into()),
            Some(s) if s.chars().count() > VALUE_MAX => Some("It's too long.".into()),
            Some(_) => None,
        },
        PluginSettingType::Number => {
            (!value.is_number()).then(|| "It has to be a number.".to_string())
        }
        PluginSettingType::Switch => {
            (!value.is_boolean()).then(|| "It has to be on or off.".to_string())
        }
        PluginSettingType::Choice => {
            let known = value
                .as_str()
                .is_some_and(|v| field.options.iter().any(|o| o.value == v));
            (!known).then(|| "It has to be one of the options.".to_string())
        }
    }
}

/// Every setting with a value: what's stored if it still fits, else the default.
fn effective(
    fields: &[PluginSetting],
    stored: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    fields
        .iter()
        .filter_map(|field| {
            let value = stored
                .get(&field.key)
                .filter(|v| value_problem(field, v).is_none())
                .or(field.default.as_ref())?;
            Some((field.key.clone(), value.clone()))
        })
        .collect()
}

/// New settings, not saved yet.
pub struct SettingsDraft {
    stored: BTreeMap<String, Value>,
    /// Every setting with a value, for the plugin to check.
    pub effective: BTreeMap<String, Value>,
    /// What's wrong with them, by key, before asking the plugin.
    pub errors: BTreeMap<String, String>,
}

/// The plugin's settings with `changes` made: null or empty text clears one,
/// and those not named stay, so a secret needn't be entered again.
pub async fn draft_settings(
    pool: &SqlitePool,
    id: i64,
    changes: BTreeMap<String, Value>,
) -> Result<SettingsDraft, PluginError> {
    let row = row(pool, id).await?;
    let fields = row.fields();
    let mut stored = row.stored();
    let mut errors = BTreeMap::new();
    for (key, value) in changes {
        let Some(field) = fields.iter().find(|f| f.key == key) else {
            errors.insert(key, "The plugin has no such setting.".to_string());
            continue;
        };
        if value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty()) {
            stored.remove(&key);
        } else if let Some(problem) = value_problem(field, &value) {
            errors.insert(key, problem);
        } else {
            stored.insert(key, value);
        }
    }
    let effective = effective(&fields, &stored);
    for field in fields.iter().filter(|f| f.required) {
        if !effective.contains_key(&field.key) {
            errors
                .entry(field.key.clone())
                .or_insert_with(|| "It's required.".to_string());
        }
    }
    Ok(SettingsDraft {
        stored,
        effective,
        errors,
    })
}

pub async fn save_settings(
    pool: &SqlitePool,
    id: i64,
    draft: &SettingsDraft,
) -> Result<(), PluginError> {
    let done = sqlx::query("UPDATE plugin SET settings = ? WHERE id = ?")
        .bind(json!(draft.stored).to_string())
        .bind(id)
        .execute(pool)
        .await?;
    if done.rows_affected() == 0 {
        return Err(PluginError::NotFound);
    }
    Ok(())
}
