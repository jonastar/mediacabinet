//! What an admin sets for the whole server in Manage → General: its name, the
//! public address people reach it at, a banner (the message of the day) for
//! everyone signed in, whether updates install on their own, and whether the
//! calendar is shown and preview frames for scrubbing are made.
//!
//! The name and address can be set by `CABINET_SERVER_NAME` and
//! `CABINET_PUBLIC_URL` instead; those win, and the page shows them read-only.
//! Without an address, links the server makes go by the address each request
//! came to (`Host`, or `X-Forwarded-Host` and `X-Forwarded-Proto` behind a proxy).

use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::{db, events};

/// The name when none is set.
pub const DEFAULT_NAME: &str = "Media Cabinet";
/// Characters in a name.
pub const NAME_MAX: usize = 60;
/// Characters in the banner.
pub const MOTD_MAX: usize = 500;

#[derive(Debug, thiserror::Error)]
pub enum ServerSettingsError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// How the banner looks: news, or something to act on.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum MotdTone {
    #[default]
    Info,
    Warning,
}

/// The banner at the top of the page.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Motd {
    pub message: String,
    pub tone: MotdTone,
    /// When it last changed. Someone who dismissed it sees it again once this does.
    pub changed_at: i64,
}

/// The hour automatic updates start at, unless set.
pub const AUTO_UPDATE_HOUR: i64 = 3;

/// What's saved, before the environment has its say.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Saved {
    pub name: Option<String>,
    pub public_url: Option<String>,
    pub motd: Option<String>,
    pub motd_tone: MotdTone,
    pub motd_changed_at: Option<i64>,
    /// Updates install on their own, in a window (`docs/updates.md`).
    pub auto_update: bool,
    /// The hour, in the server's time, that window starts; it lasts two.
    pub auto_update_hour: i64,
    /// The first admin finished or skipped the setup at `/onboard`.
    pub onboarded: bool,
    /// The calendar, and Home's week of airings, are shown to everyone.
    pub show_calendar: bool,
    /// Preview frames for scrubbing are made in the background (`docs/trickplay.md`).
    pub trickplay: bool,
    /// People can send feedback to the developers (`docs/feedback.md`).
    pub feedback: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            name: None,
            public_url: None,
            motd: None,
            motd_tone: MotdTone::default(),
            motd_changed_at: None,
            auto_update: false,
            auto_update_hour: AUTO_UPDATE_HOUR,
            onboarded: false,
            show_calendar: true,
            trickplay: true,
            feedback: true,
        }
    }
}

impl Saved {
    pub fn motd(&self) -> Option<Motd> {
        Some(Motd {
            message: self.motd.clone()?,
            tone: self.motd_tone,
            changed_at: self.motd_changed_at.unwrap_or(0),
        })
    }
}

/// What the environment sets; it wins over what's saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Env {
    pub name: Option<String>,
    pub public_url: Option<String>,
}

impl Env {
    /// Reads `CABINET_SERVER_NAME` and `CABINET_PUBLIC_URL`. An address that
    /// isn't one is an error, so the server doesn't start with it.
    pub fn from_env() -> Result<Env, ServerSettingsError> {
        let var = |key: &str| std::env::var(key).unwrap_or_default();
        let public_url = public_url(&var("CABINET_PUBLIC_URL"))
            .map_err(|e| ServerSettingsError::Invalid(format!("CABINET_PUBLIC_URL: {e}")))?;
        Ok(Env {
            name: name(&var("CABINET_SERVER_NAME")),
            public_url,
        })
    }

    /// The name to show: from the environment, else saved, else the default.
    pub fn name(&self, saved: &Saved) -> String {
        self.name
            .clone()
            .or_else(|| saved.name.clone())
            .unwrap_or_else(|| DEFAULT_NAME.into())
    }

    /// The public address, if one is set either way.
    pub fn public_url(&self, saved: &Saved) -> Option<String> {
        self.public_url.clone().or_else(|| saved.public_url.clone())
    }
}

/// A name with spaces trimmed; `None` when blank.
fn name(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// An address as `scheme://host[:port]`, with nothing after; `None` when blank.
/// Media Cabinet is served at the root of its address, so a path is refused
/// rather than ignored.
pub fn public_url(text: &str) -> Result<Option<String>, ServerSettingsError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let invalid = |why: &str| Err(ServerSettingsError::Invalid(why.into()));
    let Ok(url) = Url::parse(text) else {
        return invalid("Enter a full address, like https://media.example.com.");
    };
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return invalid("Enter a full address, like https://media.example.com.");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return invalid("The address can't have a name or password in it.");
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return invalid(
            "Media Cabinet is served at the root of its address: leave off anything after the host and port.",
        );
    }
    Ok(Some(url.origin().ascii_serialization()))
}

pub async fn saved(pool: &SqlitePool) -> Result<Saved, sqlx::Error> {
    let row = sqlx::query_as(
        "SELECT name, public_url, motd, motd_tone, motd_changed_at, auto_update, auto_update_hour,
                onboarded, show_calendar, trickplay, feedback
         FROM server_setting WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.unwrap_or_default())
}

/// What to change; `None` leaves a setting as it is, and blank text clears it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, ToSchema)]
#[schema(as = ServerSettingsChanges)]
pub struct Changes {
    /// Blank for "Media Cabinet".
    pub name: Option<String>,
    /// Like `https://media.example.com`; blank to go by each request's address.
    pub public_url: Option<String>,
    /// Blank for no banner.
    pub motd: Option<String>,
    pub motd_tone: Option<MotdTone>,
    /// Install updates on their own; needs the updater.
    pub auto_update: Option<bool>,
    /// The hour (0 to 23, server time) the two-hour window for them starts.
    pub auto_update_hour: Option<i64>,
    /// The setup at `/onboard` is finished or skipped, so admins aren't sent there.
    pub onboarded: Option<bool>,
    /// Show the calendar, and Home's week of airings, to everyone.
    pub show_calendar: Option<bool>,
    /// Make preview frames for scrubbing in the background.
    pub trickplay: Option<bool>,
    /// Let people send feedback to the developers of Media Cabinet. Off, nothing is
    /// sent or fetched.
    pub feedback: Option<bool>,
}

/// Saves `changes`. Returns the settings that actually changed, by name.
pub async fn update(
    pool: &SqlitePool,
    changes: &Changes,
    now: i64,
) -> Result<Vec<&'static str>, ServerSettingsError> {
    let before = saved(pool).await?;
    let mut after = before.clone();
    if let Some(text) = &changes.name {
        let text = name(text);
        if text.as_ref().is_some_and(|t| t.chars().count() > NAME_MAX) {
            return Err(ServerSettingsError::Invalid(format!(
                "Keep the name to {NAME_MAX} characters."
            )));
        }
        after.name = text.filter(|t| t != DEFAULT_NAME);
    }
    if let Some(text) = &changes.public_url {
        after.public_url = public_url(text)?;
    }
    if let Some(text) = &changes.motd {
        let text = text.trim();
        if text.chars().count() > MOTD_MAX {
            return Err(ServerSettingsError::Invalid(format!(
                "Keep the banner to {MOTD_MAX} characters."
            )));
        }
        after.motd = (!text.is_empty()).then(|| text.to_string());
    }
    if let Some(tone) = changes.motd_tone {
        after.motd_tone = tone;
    }
    if let Some(on) = changes.auto_update {
        after.auto_update = on;
    }
    if let Some(hour) = changes.auto_update_hour {
        if !(0..=23).contains(&hour) {
            return Err(ServerSettingsError::Invalid(
                "The hour is from 0 to 23.".into(),
            ));
        }
        after.auto_update_hour = hour;
    }
    if let Some(done) = changes.onboarded {
        after.onboarded = done;
    }
    if let Some(show) = changes.show_calendar {
        after.show_calendar = show;
    }
    if let Some(on) = changes.trickplay {
        after.trickplay = on;
    }
    if let Some(on) = changes.feedback {
        after.feedback = on;
    }
    let mut changed = vec![];
    if after.name != before.name {
        changed.push("name");
    }
    if after.public_url != before.public_url {
        changed.push("public_url");
    }
    if after.motd != before.motd || after.motd_tone != before.motd_tone {
        changed.push("motd");
        after.motd_changed_at = after.motd.as_ref().map(|_| now);
    }
    if after.auto_update != before.auto_update || after.auto_update_hour != before.auto_update_hour
    {
        changed.push("auto_update");
    }
    if after.onboarded != before.onboarded {
        changed.push("onboarded");
    }
    if after.show_calendar != before.show_calendar {
        changed.push("show_calendar");
    }
    if after.trickplay != before.trickplay {
        changed.push("trickplay");
    }
    if after.feedback != before.feedback {
        changed.push("feedback");
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    let mut tx = db::begin_write(pool).await?;
    sqlx::query(
        "UPDATE server_setting
         SET name = ?, public_url = ?, motd = ?, motd_tone = ?, motd_changed_at = ?,
             auto_update = ?, auto_update_hour = ?, onboarded = ?, show_calendar = ?,
             trickplay = ?, feedback = ?
         WHERE id = 1",
    )
    .bind(&after.name)
    .bind(&after.public_url)
    .bind(&after.motd)
    .bind(after.motd_tone)
    .bind(after.motd_changed_at)
    .bind(after.auto_update)
    .bind(after.auto_update_hour)
    .bind(after.onboarded)
    .bind(after.show_calendar)
    .bind(after.trickplay)
    .bind(after.feedback)
    .execute(&mut *tx)
    .await?;
    events::emit(
        &mut tx,
        events::SERVER_CHANGED,
        json!({ "changed": changed }),
    )
    .await?;
    tx.commit().await?;
    Ok(changed)
}

/// Marks the setup at `/onboard` as done: a server set up some other way
/// (a settings file, the demo) doesn't need it.
pub async fn mark_onboarded(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE server_setting SET onboarded = 1 WHERE id = 1")
        .execute(pool)
        .await?;
    Ok(())
}

/// Records `version` as the newest release announced; whether it wasn't already.
pub async fn announce_update(pool: &SqlitePool, version: &str) -> Result<bool, sqlx::Error> {
    let mut tx = db::begin_write(pool).await?;
    let changed = sqlx::query(
        "UPDATE server_setting SET update_announced = ?1
         WHERE id = 1 AND update_announced IS NOT ?1",
    )
    .bind(version)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;
    if changed {
        events::emit(
            &mut tx,
            events::UPDATE_AVAILABLE,
            json!({ "version": version }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(changed)
}

/// Transcoding hardware picked in Manage → Transcoding; `None` is auto.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Transcode {
    /// `none`, `nvenc`, `qsv` or `vaapi:<device>`.
    pub encoder: Option<String>,
    /// `libplacebo`, `tonemapx` or `zscale`.
    pub tonemapper: Option<String>,
    /// Decode on the GPU the codecs it can, when tone mapping there.
    pub gpu_decode: bool,
}

impl Default for Transcode {
    fn default() -> Transcode {
        Transcode {
            encoder: None,
            tonemapper: None,
            gpu_decode: true,
        }
    }
}

pub async fn transcode(pool: &SqlitePool) -> Result<Transcode, sqlx::Error> {
    let row = sqlx::query_as(
        "SELECT transcode_encoder AS encoder, transcode_tonemapper AS tonemapper,
                transcode_gpu_decode AS gpu_decode
         FROM server_setting WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.unwrap_or_default())
}

/// Saves `settings`. Returns the ones that changed, by name.
pub async fn set_transcode(
    pool: &SqlitePool,
    settings: &Transcode,
) -> Result<Vec<&'static str>, sqlx::Error> {
    let before = transcode(pool).await?;
    let mut changed = Vec::new();
    if before.encoder != settings.encoder {
        changed.push("transcode_encoder");
    }
    if before.tonemapper != settings.tonemapper {
        changed.push("transcode_tonemapper");
    }
    if before.gpu_decode != settings.gpu_decode {
        changed.push("transcode_gpu_decode");
    }
    sqlx::query(
        "UPDATE server_setting SET transcode_encoder = ?, transcode_tonemapper = ?,
                transcode_gpu_decode = ?
         WHERE id = 1",
    )
    .bind(&settings.encoder)
    .bind(&settings.tonemapper)
    .bind(settings.gpu_decode)
    .execute(pool)
    .await?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_kept_to_scheme_host_and_port() {
        let ok = |text: &str| public_url(text).unwrap();
        assert_eq!(ok(""), None);
        assert_eq!(ok("  "), None);
        assert_eq!(
            ok(" https://Media.Example.com/ "),
            Some("https://media.example.com".into())
        );
        assert_eq!(
            ok("http://192.168.1.5:8420"),
            Some("http://192.168.1.5:8420".into())
        );
        assert_eq!(
            ok("https://media.example.com:443"),
            Some("https://media.example.com".into())
        );
        for bad in [
            "media.example.com",
            "ftp://media.example.com",
            "https://media.example.com/cabinet",
            "https://media.example.com/?a=1",
            "https://jo:pw@media.example.com",
        ] {
            assert!(public_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_environment_wins() {
        let saved = Saved {
            name: Some("Den".into()),
            public_url: Some("https://a.example".into()),
            ..Saved::default()
        };
        assert_eq!(Env::default().name(&saved), "Den");
        assert_eq!(Env::default().name(&Saved::default()), DEFAULT_NAME);
        let env = Env {
            name: Some("Attic".into()),
            public_url: Some("https://b.example".into()),
        };
        assert_eq!(env.name(&saved), "Attic");
        assert_eq!(env.public_url(&saved).as_deref(), Some("https://b.example"));
    }
}
