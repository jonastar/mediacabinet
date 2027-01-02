//! Invites and password links: making them (admins), and using one from the
//! page it opens. Design: `docs/invites.md`.
//!
//! The token comes after `#` in a link, which browsers don't send, and in the
//! body of the requests here, so it stays out of access logs.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use cabinet_core::accounts::{self, User};
use cabinet_core::activity::{self, NewEntry};
use cabinet_core::catalog::now;
use cabinet_core::invites::{self, Invite, LinkKind};
use cabinet_core::server_settings;
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;

use super::ApiError;
use super::accounts::{record_login, signed_in};
use super::auth::ActingUser;
use super::error::ErrorBody;
use crate::AppState;

/// A link to pass on.
#[derive(Serialize, ToSchema)]
pub struct NewLink {
    /// Shown only now. Works once.
    url: String,
    expires_at: i64,
    /// Whether it starts with the server's public address. Otherwise it's the
    /// address this request came to, which others may not reach.
    public_address: bool,
}

async fn new_link(
    state: &AppState,
    headers: &HeaderMap,
    page: &str,
    token: &str,
    expires_at: i64,
) -> Result<NewLink, ApiError> {
    let saved = server_settings::saved(&state.db).await?;
    let base = super::server::base_url(state, headers).await?;
    Ok(NewLink {
        url: format!("{base}/{page}#{token}"),
        expires_at,
        public_address: state.server.public_url(&saved).is_some(),
    })
}

/// Invites nobody has used yet, expired ones too.
#[utoipa::path(get, path = "/invites", tag = "accounts", responses((status = 200, body = Vec<Invite>)))]
pub async fn list_invites(State(state): State<AppState>) -> Result<Json<Vec<Invite>>, ApiError> {
    Ok(Json(invites::list(&state.db).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct NewInvite {
    /// Suggested to whoever uses it; they may pick another.
    name: String,
    /// Shown to whoever opens the link. Plain text, up to 1000 characters.
    message: Option<String>,
}

/// Makes a link for one person to sign up with. It works once, for a week.
#[utoipa::path(
    post,
    path = "/invites",
    tag = "accounts",
    request_body = NewInvite,
    responses((status = 201, body = NewLink), (status = 400, body = ErrorBody))
)]
pub async fn create_invite(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    headers: HeaderMap,
    Json(body): Json<NewInvite>,
) -> Result<(StatusCode, Json<NewLink>), ApiError> {
    let (invite, token) =
        invites::create(&state.db, &body.name, body.message.as_deref(), actor).await?;
    let data = json!({ "name": invite.name });
    let entry = NewEntry::admins(activity::INVITE_CREATED, now(), actor, data);
    activity::record_or_warn(&state.db, entry).await;
    let link = new_link(&state, &headers, "invite", &token, invite.expires_at).await?;
    Ok((StatusCode::CREATED, Json(link)))
}

/// Takes an invite back, so its link stops working.
#[utoipa::path(
    delete,
    path = "/invites/{id}",
    tag = "accounts",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn revoke_invite(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let name = invites::revoke(&state.db, id).await?;
    let data = json!({ "name": name });
    let entry = NewEntry::admins(activity::INVITE_REVOKED, now(), actor, data);
    activity::record_or_warn(&state.db, entry).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Makes a link for a user to choose a new password, in place of any earlier
/// one. It works once, for a day. Their password stays as it is until then.
#[utoipa::path(
    post,
    path = "/users/{id}/password-link",
    tag = "accounts",
    params(("id" = i64, Path)),
    responses((status = 201, body = NewLink), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn password_link(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<NewLink>), ApiError> {
    let user = accounts::user(&state.db, id).await?;
    let token = invites::password_link(&state.db, &user, actor).await?;
    let data = json!({ "name": user.name });
    let mut entry = NewEntry::admins(activity::PASSWORD_LINK, now(), actor, data);
    entry.subject = Some(user.id);
    activity::record_or_warn(&state.db, entry).await;
    let expires_at = now() + invites::PASSWORD_LINK_SECONDS;
    let link = new_link(&state, &headers, "reset-password", &token, expires_at).await?;
    Ok((StatusCode::CREATED, Json(link)))
}

#[derive(Deserialize, ToSchema)]
pub struct LinkToken {
    /// What follows `#` in the link.
    token: String,
}

/// What a link is for.
#[derive(Serialize, ToSchema)]
pub struct LinkInfo {
    kind: LinkKind,
    /// The suggested name, or for a password link, the user's.
    name: String,
    /// What the admin wrote on an invite, as plain text.
    message: Option<String>,
    server_name: String,
}

/// Looks at an invite or password link without using it up.
#[utoipa::path(
    post,
    path = "/auth/link",
    tag = "accounts",
    request_body = LinkToken,
    responses((status = 200, body = LinkInfo), (status = 400, body = ErrorBody))
)]
pub async fn look_at_link(
    State(state): State<AppState>,
    Json(body): Json<LinkToken>,
) -> Result<Json<LinkInfo>, ApiError> {
    let link = invites::look(&state.db, &body.token).await?;
    Ok(Json(LinkInfo {
        kind: link.kind,
        name: link.name,
        message: link.message,
        server_name: super::server::name(&state).await?,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct AcceptLink {
    /// What follows `#` in the link.
    token: String,
    /// For an invite: the name for the new account. The suggested one if left out.
    name: Option<String>,
    password: String,
    /// For a password link: also sign out the user's TVs and apps. On by default.
    sign_out_devices: Option<bool>,
}

/// Uses a link and signs in: makes an account with this password, or sets the
/// user's, which signs them out in other browsers, and on TVs and apps unless
/// told not to.
#[utoipa::path(
    post,
    path = "/auth/link/accept",
    tag = "accounts",
    request_body = AcceptLink,
    responses((status = 200, body = User), (status = 400, body = ErrorBody), (status = 403, body = ErrorBody))
)]
pub async fn accept_link(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AcceptLink>,
) -> Result<Response, ApiError> {
    let link = invites::look(&state.db, &body.token).await?;
    let (user, kind, data) = match link.kind {
        LinkKind::Invite => {
            let name = body.name.as_deref().unwrap_or(&link.name);
            let user = invites::sign_up(&state.db, &body.token, name, &body.password).await?;
            let data = json!({ "name": user.name, "is_admin": false, "invited": true });
            (user, activity::USER_CREATED, data)
        }
        LinkKind::Password => {
            let keep_devices = !body.sign_out_devices.unwrap_or(true);
            let user =
                invites::set_password(&state.db, &body.token, &body.password, keep_devices).await?;
            // Wrong guesses were at the old password.
            state.guesses.succeeded(&user.name);
            let data = json!({ "name": user.name, "fields": ["password"], "by_link": true });
            (user, activity::USER_CHANGED, data)
        }
    };
    let mut entry = NewEntry::admins(kind, now(), Some(user.id), data);
    entry.subject = Some(user.id);
    activity::record_or_warn(&state.db, entry).await;
    let (user, token) = accounts::open_session(&state.db, user.id).await?;
    record_login(&state, user.id, json!({ "via": "password" })).await;
    Ok(signed_in(&headers, user, &token))
}
