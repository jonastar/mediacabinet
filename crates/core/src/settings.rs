//! Settings as a file: how a server is set up, to move it or to set one up for
//! tests. Not what it found or remembers (titles, files, watch history).
//!
//! Entries are matched by name (folders by path, webhooks by URL, sign-in
//! providers by key), so importing twice changes nothing more. Nothing is ever
//! removed. Exports hold no passwords or secrets; an import may.
//! Format: docs/settings-file.md.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::accounts::{self, AccountError, Role, User, UserStatus};
use crate::library::{self, Library, LibraryError, NewRoot, RootChanges};
use crate::organize::TransferMode;
use crate::server_settings::{self, ServerSettingsError};
use crate::sign_in::SignInError;
use crate::sign_in::providers;
use crate::tasks::{self, Kind, Scope, Trigger};
use crate::webhooks::{self, WebhookError, WebhookInput};
use crate::{catalog, guests};

/// The newest format this version reads, and the one it writes.
pub const VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsFile {
    pub version: u32,
    #[serde(default, skip_serializing_if = "ServerEntry::is_empty")]
    pub server: ServerEntry,
    #[serde(default)]
    pub users: Vec<UserEntry>,
    #[serde(default)]
    pub libraries: Vec<LibraryEntry>,
    #[serde(default)]
    pub sign_in: SignInEntry,
    #[serde(default)]
    pub webhooks: Vec<WebhookEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserEntry {
    pub name: String,
    #[serde(default)]
    pub admin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<UserStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incognito: Option<bool>,
    /// Never exported.
    #[serde(default, skip_serializing)]
    pub password: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryEntry {
    pub name: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbox: Option<String>,
    /// How the inbox hands files over: `hardlink` (the default), `copy` or `move`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbox_transfer: Option<TransferMode>,
    /// Whether the inbox adds series or movies that aren't in the library yet
    /// (the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbox_adds: Option<bool>,
    /// The name of the quality profile new titles get, empty for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality_profile: Option<String>,
    #[serde(default)]
    pub roots: Vec<RootEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootEntry {
    /// Relative paths are from the settings file's folder.
    pub path: String,
    /// Media Cabinet never writes here. Left out: false, or true in a folder
    /// library, whose folders always are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    /// Left out: follows the library's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// New series and movies of the library go here.
    #[serde(default)]
    pub new_items: bool,
}

/// The server's name and public address. Not its banner, which is news.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_url: Option<String>,
}

impl ServerEntry {
    fn is_empty(&self) -> bool {
        self.name.is_none() && self.public_url.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignInEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guests: Option<bool>,
    #[serde(default)]
    pub providers: Vec<ProviderEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderEntry {
    pub key: String,
    #[serde(flatten)]
    pub settings: providers::Settings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebhookEntry {
    #[serde(default)]
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub event_types: Vec<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Never exported.
    #[serde(default, skip_serializing)]
    pub secret: Option<String>,
}

fn yes() -> bool {
    true
}

/// What an import did, and what it couldn't.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub added: Vec<String>,
    pub updated: Vec<String>,
    /// Entries left out, and things to do by hand.
    pub warnings: Vec<String>,
}

pub fn parse(json: &str) -> Result<SettingsFile, SettingsError> {
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    // Read first: a newer file may have fields this version doesn't know.
    let Version { version } = serde_json::from_str(json)?;
    if version == 0 || version > VERSION {
        return Err(SettingsError::Invalid(format!(
            "This file is settings version {version}; this server reads up to {VERSION}."
        )));
    }
    Ok(serde_json::from_str(json)?)
}

// ── Export ────────────────────────────────────────────────────────────────

pub async fn export(pool: &SqlitePool) -> Result<SettingsFile, SettingsError> {
    let saved = server_settings::saved(pool).await?;
    let server = ServerEntry {
        name: saved.name,
        public_url: saved.public_url,
    };
    let users = accounts::list(pool)
        .await?
        .into_iter()
        .map(|u| UserEntry {
            admin: u.is_admin(),
            name: u.name,
            email: u.email,
            status: (u.status != UserStatus::Active).then_some(u.status),
            incognito: u.incognito.then_some(true),
            password: None,
        })
        .collect();
    let profiles: HashMap<i64, String> = sqlx::query_as("SELECT id, name FROM quality_profile")
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();
    let libraries = library::list(pool)
        .await
        .map_err(library_error)?
        .into_iter()
        .map(|l| LibraryEntry {
            quality_profile: (l.kind != "folders").then(|| {
                l.quality_profile_id
                    .and_then(|id| profiles.get(&id).cloned())
                    .unwrap_or_default()
            }),
            layout: (l.kind != "folders").then_some(l.layout_template.clone()),
            name: l.name,
            kind: l.kind,
            inbox_transfer: l
                .inbox_path
                .is_some()
                .then_some(l.inbox_transfer)
                .filter(|t| *t != TransferMode::Hardlink),
            inbox_adds: (l.inbox_path.is_some() && !l.inbox_adds).then_some(false),
            inbox: l.inbox_path,
            roots: l
                .roots
                .into_iter()
                .map(|r| RootEntry {
                    new_items: l.new_items_root_id == Some(r.id),
                    path: r.path,
                    read_only: Some(r.read_only),
                    layout: (!(r.inherits_top && r.inherits_file)).then_some(r.layout_template),
                })
                .collect(),
        })
        .collect();
    let sign_in = SignInEntry {
        password: Some(providers::password_sign_in(pool, None).await?),
        guests: Some(guests::enabled(pool, None).await?),
        providers: providers::list(pool)
            .await?
            .into_iter()
            .filter(|p| !p.from_env())
            .map(|p| ProviderEntry {
                key: p.key,
                settings: p.settings,
            })
            .collect(),
    };
    let webhooks = webhooks::list(pool)
        .await
        .map_err(webhook_error)?
        .into_iter()
        .map(|w| WebhookEntry {
            name: w.name,
            url: w.url,
            event_types: w.event_types,
            enabled: w.enabled,
            secret: None,
        })
        .collect();
    Ok(SettingsFile {
        version: VERSION,
        server,
        users,
        libraries,
        sign_in,
        webhooks,
    })
}

// ── Import ────────────────────────────────────────────────────────────────

/// Applies `file`, taking relative paths from `base`. New folders are queued for
/// a scan, which starts when the server next does.
pub async fn import(
    pool: &SqlitePool,
    file: &SettingsFile,
    base: &Path,
) -> Result<Report, SettingsError> {
    let mut report = Report::default();
    import_server(pool, &file.server, &mut report).await?;
    for user in &file.users {
        import_user(pool, user, &mut report).await?;
    }
    for entry in &file.libraries {
        import_library(pool, entry, base, &mut report).await?;
    }
    order_libraries(pool, &file.libraries).await?;
    import_sign_in(pool, &file.sign_in, &mut report).await?;
    for webhook in &file.webhooks {
        import_webhook(pool, webhook, &mut report).await?;
    }
    // A server set up from a file doesn't need the first-run setup.
    server_settings::mark_onboarded(pool).await?;
    Ok(report)
}

/// The same name with other capitals is the same user, as for signing in.
async fn user_named(pool: &SqlitePool, name: &str) -> Result<Option<User>, SettingsError> {
    Ok(accounts::list(pool)
        .await?
        .into_iter()
        .find(|u| u.name.to_lowercase() == name.trim().to_lowercase()))
}

async fn import_user(
    pool: &SqlitePool,
    entry: &UserEntry,
    report: &mut Report,
) -> Result<(), SettingsError> {
    let what = format!("user {}", entry.name);
    let fail = |e| account_error(&entry.name, e);
    let status = entry.status.unwrap_or(UserStatus::Active);
    let user = match user_named(pool, &entry.name).await? {
        Some(user) => user,
        None => {
            report.added.push(what.clone());
            if entry.admin && accounts::setup_needed(pool).await? && unclaimed(pool).await? {
                // A new server's admin, still waiting for its name.
                let id = catalog::ensure_default_user(pool).await?;
                accounts::update(pool, id, Some(&entry.name), None, None)
                    .await
                    .map_err(fail)?
            } else {
                match &entry.password {
                    Some(password) => {
                        accounts::create(pool, &entry.name, password, Role::admin_if(entry.admin))
                            .await
                            .map_err(fail)?
                    }
                    None => accounts::create_external(pool, &entry.name, None, entry.admin, status)
                        .await
                        .map_err(fail)?,
                }
            }
        }
    };
    let mut changes = accounts::Changes::default();
    // Setting it signs the user out everywhere, so only when it's a new one.
    if let Some(password) = &entry.password
        && !accounts::check_password(pool, user.id, password).await?
    {
        changes.password = Some(password);
    }
    if user.is_admin() != entry.admin {
        changes.role = Some(Role::admin_if(entry.admin));
    }
    if user.status != status {
        changes.status = Some(status);
    }
    if let Some(email) = &entry.email
        && user.email.as_ref() != Some(email)
    {
        changes.email = Some(email);
    }
    if let Some(incognito) = entry.incognito
        && user.incognito != incognito
    {
        changes.incognito = Some(incognito);
    }
    accounts::change(pool, user.id, changes)
        .await
        .map_err(fail)?;
    if !accounts::has_password(pool, user.id).await? {
        report.warnings.push(format!(
            "{what} has no password: an admin has to set one, or they sign in with another account"
        ));
    }
    Ok(())
}

/// Whether the server has only the admin it started with, or nobody yet.
async fn unclaimed(pool: &SqlitePool) -> Result<bool, SettingsError> {
    let users = accounts::list(pool).await?;
    Ok(users.is_empty() || (users.len() == 1 && users[0].name == "admin"))
}

/// Puts the libraries in the file's order, with any it doesn't have after them.
async fn order_libraries(pool: &SqlitePool, entries: &[LibraryEntry]) -> Result<(), SettingsError> {
    let mut libraries = library::list(pool).await.map_err(library_error)?;
    let before: Vec<i64> = libraries.iter().map(|l| l.id).collect();
    libraries.sort_by_key(|l| {
        entries
            .iter()
            .position(|e| e.name.trim() == l.name)
            .unwrap_or(entries.len())
    });
    let after: Vec<i64> = libraries.iter().map(|l| l.id).collect();
    if after != before {
        library::reorder(pool, &after)
            .await
            .map_err(library_error)?;
    }
    Ok(())
}

async fn import_library(
    pool: &SqlitePool,
    entry: &LibraryEntry,
    base: &Path,
    report: &mut Report,
) -> Result<(), SettingsError> {
    let what = format!("library {}", entry.name);
    let existing = library::list(pool)
        .await
        .map_err(library_error)?
        .into_iter()
        .find(|l| l.name == entry.name.trim());
    let mut library = match existing {
        Some(library) if library.kind != entry.kind => {
            return Err(SettingsError::Invalid(format!(
                "The {what} already exists with kind {}, not {}.",
                library.kind, entry.kind
            )));
        }
        Some(library) => library,
        None => {
            report.added.push(what.clone());
            library::create(pool, &entry.name, &entry.kind)
                .await
                .map_err(library_error)?
        }
    };
    if let Some(layout) = &entry.layout {
        library = library::set_layout(pool, library.id, layout)
            .await
            .map_err(library_error)?;
    }
    for root in &entry.roots {
        match import_root(pool, &library, root, base, report).await {
            Ok(()) => {}
            Err(LibraryError::Db(e)) => return Err(e.into()),
            // Say what's wrong with it and carry on: a disk may not be there yet.
            Err(e) => report.warnings.push(format!("folder {}: {e}", root.path)),
        }
    }
    if let Some(inbox) = &entry.inbox {
        let path = base.join(inbox).to_string_lossy().into_owned();
        if library.inbox_path.as_ref() != Some(&path) {
            match library::set_inbox(pool, library.id, Some(&path)).await {
                Ok(_) => {}
                Err(LibraryError::Db(e)) => return Err(e.into()),
                Err(e) => report.warnings.push(format!("inbox {inbox}: {e}")),
            }
        }
    }
    if entry.inbox_transfer.is_some() || entry.inbox_adds.is_some() {
        match library::set_inbox_options(pool, library.id, entry.inbox_transfer, entry.inbox_adds)
            .await
        {
            Ok(_) => {}
            Err(LibraryError::Db(e)) => return Err(e.into()),
            Err(e) => report.warnings.push(format!("inbox settings: {e}")),
        }
    }
    if let Some(name) = &entry.quality_profile {
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM quality_profile WHERE name = ?")
            .bind(name)
            .fetch_optional(pool)
            .await?;
        if id.is_none() && !name.is_empty() {
            report
                .warnings
                .push(format!("{what}: there is no quality profile {name}"));
        } else {
            library::set_quality_profile(pool, library.id, id)
                .await
                .map_err(library_error)?;
        }
    }
    Ok(())
}

async fn import_root(
    pool: &SqlitePool,
    library: &Library,
    entry: &RootEntry,
    base: &Path,
    report: &mut Report,
) -> Result<(), LibraryError> {
    let joined = base.join(&entry.path);
    // As stored, or as given when it can't be reached.
    let path = crate::scan::canonical(&joined)
        .await
        .unwrap_or(joined)
        .to_string_lossy()
        .into_owned();
    let read_only = entry.read_only.unwrap_or(library.kind == "folders");
    let Some(current) = library.roots.iter().find(|r| r.path == path) else {
        let root = library::add_root(
            pool,
            library.id,
            NewRoot {
                path: &path,
                read_only,
                layout_template: entry.layout.as_ref().unwrap_or(&library.layout_template),
                new_items: entry.new_items,
            },
        )
        .await?;
        tasks::queue(pool, Kind::Scan, Scope::Root(root.id), Trigger::Added).await?;
        report.added.push(format!("folder {path}"));
        return Ok(());
    };
    let follows = entry.layout.is_none() && !read_only;
    let layout = entry.layout.as_ref().unwrap_or(&library.layout_template);
    let new_items = library.new_items_root_id == Some(current.id);
    let same = current.read_only == read_only
        && current.layout_template == *layout
        && (!follows || (current.inherits_top && current.inherits_file));
    if !same {
        library::update_root(
            pool,
            current.id,
            RootChanges {
                read_only: Some(read_only),
                layout_template: Some(layout),
                inherit_top: follows.then_some(true),
                inherit_file: follows.then_some(true),
            },
        )
        .await?;
    }
    if entry.new_items && !new_items {
        library::set_new_items_root(pool, library.id, current.id).await?;
    }
    if !same || entry.new_items != new_items {
        report.updated.push(format!("folder {path}"));
    }
    Ok(())
}

async fn import_server(
    pool: &SqlitePool,
    entry: &ServerEntry,
    report: &mut Report,
) -> Result<(), SettingsError> {
    let changes = server_settings::Changes {
        name: entry.name.clone(),
        public_url: entry.public_url.clone(),
        ..Default::default()
    };
    let changed = server_settings::update(pool, &changes, catalog::now())
        .await
        .map_err(|e| match e {
            ServerSettingsError::Invalid(m) => SettingsError::Invalid(format!("server: {m}")),
            ServerSettingsError::Db(e) => SettingsError::Db(e),
        })?;
    for what in changed {
        report
            .updated
            .push(format!("server {}", what.replace('_', " ")));
    }
    Ok(())
}

async fn import_sign_in(
    pool: &SqlitePool,
    entry: &SignInEntry,
    report: &mut Report,
) -> Result<(), SettingsError> {
    if let Some(on) = entry.password {
        providers::set_password_sign_in(pool, on).await?;
    }
    if let Some(on) = entry.guests {
        guests::set_enabled(pool, on).await?;
    }
    for provider in &entry.providers {
        let what = format!("sign-in provider {}", provider.key);
        let mut settings = provider.settings.clone();
        match providers::by_key(pool, &provider.key).await? {
            Some(current) if current.from_env() => report.warnings.push(format!(
                "{what} comes from environment variables, so it was left as it is"
            )),
            Some(current) => {
                if settings.client_secret.is_empty() {
                    settings.client_secret = current.settings.client_secret.clone();
                }
                if settings != current.settings {
                    providers::update(pool, &provider.key, None, settings)
                        .await
                        .map_err(sign_in_error)?;
                    report.updated.push(what);
                }
            }
            None if settings.client_secret.is_empty() => report.warnings.push(format!(
                "{what} was left out: add its client_secret to the file, or add it in Manage"
            )),
            None => {
                providers::create(pool, &provider.key, settings)
                    .await
                    .map_err(sign_in_error)?;
                report.added.push(what);
            }
        }
    }
    Ok(())
}

async fn import_webhook(
    pool: &SqlitePool,
    entry: &WebhookEntry,
    report: &mut Report,
) -> Result<(), SettingsError> {
    let what = format!("webhook {}", entry.url);
    let current = webhooks::list(pool)
        .await
        .map_err(webhook_error)?
        .into_iter()
        .find(|w| w.url == entry.url);
    let input = WebhookInput {
        name: Some(entry.name.clone()),
        url: Some(entry.url.clone()),
        event_types: Some(entry.event_types.clone()),
        enabled: Some(entry.enabled),
        from_start: false,
    };
    let id = match current {
        Some(w) => {
            let same = w.name == entry.name
                && w.event_types == entry.event_types
                && w.enabled == entry.enabled;
            if !same {
                webhooks::update(pool, w.id, input)
                    .await
                    .map_err(webhook_error)?;
                report.updated.push(what);
            }
            w.id
        }
        None => {
            let new = webhooks::create(pool, input).await.map_err(webhook_error)?;
            if entry.secret.is_none() {
                report.warnings.push(format!(
                    "{what} has a new secret for its receiver: {}",
                    new.secret
                ));
            }
            report.added.push(what);
            new.webhook.id
        }
    };
    if let Some(secret) = &entry.secret {
        sqlx::query("UPDATE webhook SET secret = ? WHERE id = ?")
            .bind(secret)
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

fn library_error(e: LibraryError) -> SettingsError {
    match e {
        LibraryError::Db(e) => e.into(),
        e => SettingsError::Invalid(e.to_string()),
    }
}

fn account_error(name: &str, e: AccountError) -> SettingsError {
    match e {
        AccountError::Db(e) => e.into(),
        e => SettingsError::Invalid(format!("User {name}: {e}")),
    }
}

fn sign_in_error(e: SignInError) -> SettingsError {
    SettingsError::Invalid(e.to_string())
}

fn webhook_error(e: WebhookError) -> SettingsError {
    match e {
        WebhookError::Db(e) => e.into(),
        e => SettingsError::Invalid(e.to_string()),
    }
}
