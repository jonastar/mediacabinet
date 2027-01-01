//! The messages plugins and the server send each other, as JSON-RPC params and
//! results. `docs/plugins.md` says which method takes which.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::catalog::EpisodeNumber;

/// The protocol's version. Only a breaking change raises it.
pub const PROTOCOL: i64 = 1;

/// What a plugin says it can do. Capabilities the server doesn't know are ignored.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PluginCapabilities {
    pub fetcher: Option<FetcherCapability>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FetcherCapability {
    /// Answers `fetcher.search` and `fetcher.pick`.
    #[serde(default)]
    pub search: bool,
    /// Answers `fetcher.cancel`.
    #[serde(default)]
    pub cancel: bool,
    /// Answers `fetcher.retry`.
    #[serde(default)]
    pub retry: bool,
    /// Handles results that cover several episodes: answers
    /// `fetcher.search_series`, and takes `episodes` in `fetcher.pick`.
    #[serde(default)]
    pub packs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PluginSettingType {
    Text,
    Number,
    Switch,
    /// One of `options`.
    Choice,
    /// Like text, but never sent to a browser.
    Secret,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PluginSettingOption {
    pub value: String,
    pub label: String,
}

/// A setting a plugin has, shown in Manage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PluginSetting {
    /// Lower case letters, digits and `_`.
    pub key: String,
    #[serde(rename = "type")]
    pub kind: PluginSettingType,
    pub label: String,
    pub help: Option<String>,
    #[serde(default)]
    pub required: bool,
    /// Used while no value is set. Not for secrets.
    pub default: Option<Value>,
    /// What a `choice` can be.
    #[serde(default)]
    pub options: Vec<PluginSettingOption>,
}

/// `hello`, from the plugin: must be its first message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PluginHello {
    /// The protocol version it speaks.
    pub protocol: i64,
    pub name: String,
    pub version: String,
    /// The plugin's own page, if it has one: `http` or `https`.
    pub url: Option<String>,
    #[serde(default)]
    pub capabilities: PluginCapabilities,
    #[serde(default)]
    pub settings: Vec<PluginSetting>,
}

/// The plugin's source and settings: the answer to `hello`, and sent again with
/// `plugin.updated` when any of it changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PluginState {
    pub protocol: i64,
    pub server_version: String,
    /// The source it reports acquisitions as.
    pub source: String,
    /// Every setting with a value, defaults and secrets included.
    pub settings: BTreeMap<String, Value>,
}

/// `settings.check`, from the server: would these settings work?
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PluginSettingsCheck {
    pub settings: BTreeMap<String, Value>,
}

/// The answer to `settings.check`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PluginSettingsCheckResult {
    /// What's wrong, by setting key. Empty when they're fine.
    #[serde(default)]
    pub errors: BTreeMap<String, String>,
}

/// An episode or movie, as plugins are told about it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PluginItem {
    pub item_id: i64,
    /// `episode` or `movie`.
    pub kind: String,
    pub title: String,
    /// When it aired or came out.
    pub airs_at: Option<i64>,
    pub series_id: Option<i64>,
    pub series_title: Option<String>,
    /// Number in the series' default ordering.
    pub number: Option<EpisodeNumber>,
    /// Provider IDs, of the series for an episode.
    pub external_ids: Vec<(String, String)>,
    /// Height of the best file it has, and what its quality profile asks for.
    pub best_height: Option<i64>,
    pub cutoff_height: Option<i64>,
}

/// An episode of a series, as plugins are told about it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PluginEpisode {
    pub item_id: i64,
    pub title: String,
    /// Number in the series' default ordering.
    pub number: Option<EpisodeNumber>,
    pub airs_at: Option<i64>,
    /// Height of the best file it has.
    pub best_height: Option<i64>,
}

/// A series with every episode it has, out or not, in its default order.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PluginSeries {
    pub series_id: i64,
    pub title: String,
    pub external_ids: Vec<(String, String)>,
    /// What its quality profile asks for.
    pub cutoff_height: Option<i64>,
    pub episodes: Vec<PluginEpisode>,
}

/// `fetcher.search`, from the server: what can you get for this?
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FetcherSearch {
    pub item: PluginItem,
    /// The episode's series, for plugins with `packs`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<PluginSeries>,
}

/// `fetcher.search_series`, from the server: what can you get for these
/// episodes? Answered like `fetcher.search`, with `covers` on each result.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FetcherSearchSeries {
    pub series: PluginSeries,
    /// The episodes asked for, by item ID.
    pub find: Vec<i64>,
}

/// The episodes a result has, as its source says it. Any of these together.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FetcherCovers {
    /// Whole seasons, by number in the default ordering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seasons: Vec<i64>,
    /// The whole series, without specials.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub series: bool,
    /// Single episodes, by item ID. The web UI gets every episode covered here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<i64>,
}

/// Something a fetcher can get.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FetcherResult {
    /// Means something only to the plugin; sent back with `fetcher.pick`.
    pub id: String,
    pub title: String,
    /// Bytes.
    pub size: Option<i64>,
    /// Lines of video, like 1080.
    pub height: Option<i64>,
    /// Languages of its audio, as ISO 639 codes like `en` or `eng`. Left out when
    /// not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_languages: Option<Vec<String>>,
    /// Languages of the subtitles it comes with, likewise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_languages: Option<Vec<String>>,
    /// Anything else worth knowing, as text.
    pub note: Option<String>,
    /// Its own page, for a closer look: `http` or `https`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The episodes it has. Left out for only the one searched for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub covers: Option<FetcherCovers>,
}

/// The answer to `fetcher.search` and `fetcher.search_series`, best first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct FetcherResults {
    pub results: Vec<FetcherResult>,
}

/// `fetcher.pick`, from the server: get this one. Answered once it's accepted.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FetcherPick {
    /// What was searched for; none after `fetcher.search_series`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<PluginItem>,
    pub result_id: String,
    /// Without `episodes`, when `item` has a file: whether to replace it, or
    /// keep both. Left out when it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace: Option<bool>,
    /// With `episodes`: the series they're in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_id: Option<i64>,
    /// The episodes to get from a pack, and no others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<PickedEpisode>,
}

/// An episode to get from a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PickedEpisode {
    pub item_id: i64,
    /// Replace the files it has, instead of keeping both.
    #[serde(default)]
    pub replace: bool,
}

/// `fetcher.cancel`, from the server: stop getting this item, or all that's left
/// of this group.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FetcherCancel {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<i64>,
    /// The `id` the plugin gave the group in its reports.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// `fetcher.retry`, from the server: try again to get this item, or all that
/// failed of this group.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FetcherRetry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<i64>,
    /// The `id` the plugin gave the group in its reports.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}
