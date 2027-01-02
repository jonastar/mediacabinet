//! Logging in, the first-run setup, your own account, and managing users.
//! Signing in with another account is in [`super::sign_in`].

use axum::Json;
use axum::extract::{Path, State};
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use cabinet_core::accounts::{self, AccountError, Changes, Role, User, UserStatus};
use cabinet_core::activity::{self, NewEntry};
use cabinet_core::catalog::now;
use cabinet_core::guests;
use cabinet_core::sign_in::providers::{self, ProviderButton};
use cabinet_core::sign_in::{self, Login};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;

use super::ApiError;
use super::auth::{self, ActingUser, SESSION_COOKIE, SignedIn};
use super::error::ErrorBody;
use crate::AppState;

#[derive(Serialize, ToSchema)]
pub struct AuthStatus {
    /// What to call this server, as on the login page and in the browser tab.
    /// Always sent; optional for servers before 2026.2.
    server_name: Option<String>,
    /// No account has a password yet: show the setup screen.
    setup_needed: bool,
    /// The signed-in user, if any. A pending one may only sign out.
    user: Option<User>,
    /// Other accounts people can sign in with.
    providers: Vec<ProviderButton>,
    /// Whether the login page shows the password form up front.
    password_sign_in: bool,
    /// Whether people may continue as a guest (`POST /auth/guest`).
    guest_access: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct Credentials {
    name: String,
    password: String,
}

/// Whether the request reached us over HTTPS (directly or via a proxy).
pub(super) fn https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("https"))
}

/// An HttpOnly, SameSite=Lax cookie; Secure over HTTPS.
pub(super) fn cookie(
    headers: &HeaderMap,
    name: &str,
    path: &str,
    value: &str,
    max_age: i64,
) -> HeaderValue {
    let secure = if https(headers) {
        "; Secure"
    } else {
        ""
    };
    HeaderValue::from_str(&format!(
        "{name}={value}; Path={path}; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    ))
    .expect("cookie is ASCII")
}

pub(super) fn session_cookie(headers: &HeaderMap, value: &str, max_age: i64) -> HeaderValue {
    cookie(headers, SESSION_COOKIE, "/", value, max_age)
}

pub(super) fn signed_in(headers: &HeaderMap, user: User, token: &str) -> Response {
    let cookie = session_cookie(headers, token, accounts::SESSION_DAYS * 86400);
    ([(SET_COOKIE, cookie)], Json(user)).into_response()
}

/// Whether the app needs setting up, and who is signed in.
#[utoipa::path(get, path = "/auth/status", tag = "accounts", responses((status = 200, body = AuthStatus)))]
pub async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let user = match auth::session_token(&headers) {
        Some(token) => accounts::session_user(&state.db, &token).await?,
        None => None,
    };
    // The session lasts longer each time it's used, so the cookie has to as well.
    // The web UI asks for this whenever it opens.
    let renewed = auth::browser_token(&headers)
        .filter(|_| user.is_some())
        .map(|token| session_cookie(&headers, &token, accounts::SESSION_DAYS * 86400));
    let status = Json(AuthStatus {
        server_name: Some(super::server::name(&state).await?),
        setup_needed: accounts::setup_needed(&state.db).await?,
        user,
        providers: providers::buttons(&state.db).await?,
        password_sign_in: providers::password_sign_in(&state.db, state.sign_in.password_env())
            .await?,
        guest_access: guest_access(&state).await?,
    });
    Ok(match renewed {
        Some(cookie) => ([(SET_COOKIE, cookie)], status).into_response(),
        None => status.into_response(),
    })
}

/// Whether people may continue as a guest: it's turned on, and the server has
/// been set up, so an admin exists to turn it off again.
pub(super) async fn guest_access(state: &AppState) -> Result<bool, ApiError> {
    Ok(guests::enabled(&state.db, state.sign_in.guest_env()).await?
        && !accounts::setup_needed(&state.db).await?)
}

/// Refused unless guest access is on.
pub(super) async fn check_guest_access(state: &AppState) -> Result<(), ApiError> {
    if guest_access(state).await? {
        Ok(())
    } else {
        Err(ApiError::ForbiddenBecause(
            "This server doesn't let guests in.".into(),
        ))
    }
}

/// Signs in as a new guest, setting the session cookie, when guest access is
/// on. Each call makes a separate guest; signing out removes them.
#[utoipa::path(
    post,
    path = "/auth/guest",
    tag = "accounts",
    responses((status = 200, body = User), (status = 403, body = ErrorBody))
)]
pub async fn guest(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    check_guest_access(&state).await?;
    let (user, token) = guests::sign_in(&state.db).await?;
    Ok(signed_in(&headers, user, &token))
}

/// First run: creates the admin account and signs it in. Refused once set up.
#[utoipa::path(
    post,
    path = "/auth/setup",
    tag = "accounts",
    request_body = Credentials,
    responses((status = 200, body = User), (status = 400, body = ErrorBody))
)]
pub async fn setup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> Result<Response, ApiError> {
    accounts::setup(&state.db, &body.name, &body.password).await?;
    let (user, token) = accounts::login(&state.db, &body.name, &body.password).await?;
    Ok(signed_in(&headers, user, &token))
}

/// Signs in with a name and password, setting the session cookie.
#[utoipa::path(
    post,
    path = "/auth/login",
    tag = "accounts",
    request_body = Credentials,
    responses((status = 200, body = User), (status = 401, body = ErrorBody), (status = 429, body = ErrorBody))
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> Result<Response, ApiError> {
    state.guesses.check(&body.name)?;
    match accounts::login(&state.db, &body.name, &body.password).await {
        Ok((user, token)) => {
            state.guesses.succeeded(&body.name);
            record_login(&state, user.id, json!({ "via": "password" })).await;
            Ok(signed_in(&headers, user, &token))
        }
        Err(AccountError::BadLogin) => {
            record_failed_login(&state, &body.name).await;
            Err(AccountError::BadLogin.into())
        }
        Err(e) => Err(e.into()),
    }
}

pub(super) async fn record_login(state: &AppState, user: i64, details: serde_json::Value) {
    let mut entry = NewEntry::admins(activity::LOGIN, now(), Some(user), details);
    entry.subject = Some(user);
    activity::record_or_warn(&state.db, entry).await;
}

/// Records a wrong password in Activity, and counts it towards the limit on guessing.
pub(super) async fn record_failed_login(state: &AppState, name: &str) {
    state.guesses.missed(name);
    let name: String = name.trim().chars().take(64).collect();
    let entry = NewEntry::admins(activity::LOGIN_FAILED, now(), None, json!({ "name": name }));
    activity::record_or_warn(&state.db, entry).await;
}

/// Ends this session, or for a device, signs it out.
#[utoipa::path(post, path = "/auth/logout", tag = "accounts", responses((status = 204)))]
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Some(token) = auth::session_token(&headers) {
        accounts::logout(&state.db, &token).await?;
    }
    let cookie = session_cookie(&headers, "", 0);
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]).into_response())
}

#[derive(Deserialize, ToSchema)]
pub struct MeUpdate {
    name: Option<String>,
    /// Empty to remove it.
    email: Option<String>,
    /// A new password; needs `current_password` if there is one.
    password: Option<String>,
    current_password: Option<String>,
    /// With a new password: also sign out your TVs and apps. Off by default.
    #[serde(default)]
    sign_out_devices: bool,
    /// Hide what you watch from other users (not from admins), from now on.
    incognito: Option<bool>,
}

/// Changes your own name, email or password. A new password signs out your
/// other browsers, and your TVs and apps if asked; this one gets a new cookie.
#[utoipa::path(
    patch,
    path = "/me",
    tag = "accounts",
    request_body = MeUpdate,
    responses((status = 200, body = User), (status = 400, body = ErrorBody), (status = 429, body = ErrorBody))
)]
pub async fn update_me(
    State(state): State<AppState>,
    SignedIn(me): SignedIn,
    headers: HeaderMap,
    Json(body): Json<MeUpdate>,
) -> Result<Response, ApiError> {
    // Checked before anything changes, so a wrong password changes nothing.
    // Someone who only signs in with another account sets a first password.
    if body.password.is_some() {
        let current = body.current_password.as_deref().unwrap_or_default();
        if accounts::has_password(&state.db, me.id).await? {
            // A stolen session mustn't be a way to guess the password either.
            state.guesses.check(&me.name)?;
            if !accounts::check_password(&state.db, me.id, current).await? {
                state.guesses.missed(&me.name);
                return Err(ApiError::BadRequest(
                    "Your current password isn't right.".into(),
                ));
            }
        }
    }
    let changes = accounts::Changes {
        name: body.name.as_deref(),
        password: body.password.as_deref(),
        keep_devices: !body.sign_out_devices,
        email: body.email.as_deref(),
        incognito: body.incognito,
        ..accounts::Changes::default()
    };
    let user = accounts::change(&state.db, me.id, changes).await?;
    let Some(password) = body.password else {
        return Ok(Json(user).into_response());
    };
    // Every browser was signed out; this one carries on with a new session.
    let (user, token) = accounts::login(&state.db, &user.name, &password).await?;
    Ok(signed_in(&headers, user, &token))
}

/// A user as admins see them.
#[derive(Serialize, ToSchema)]
pub struct ManagedUser {
    #[serde(flatten)]
    user: User,
    has_password: bool,
    /// Accounts at sign-in providers.
    logins: Vec<Login>,
    /// The provider whose groups decide whether they're an admin, if any.
    role_from: Option<String>,
}

/// Everyone with an account.
#[utoipa::path(get, path = "/users", tag = "accounts", responses((status = 200, body = Vec<ManagedUser>)))]
pub async fn list_users(State(state): State<AppState>) -> Result<Json<Vec<ManagedUser>>, ApiError> {
    let mut all = vec![];
    for user in accounts::list(&state.db).await? {
        all.push(ManagedUser {
            has_password: accounts::has_password(&state.db, user.id).await?,
            logins: sign_in::logins(&state.db, user.id).await?,
            role_from: sign_in::role_source(&state.db, user.id).await?,
            user,
        });
    }
    Ok(Json(all))
}

#[derive(Deserialize, ToSchema)]
pub struct NewUser {
    name: String,
    password: String,
    /// `admin` or `user` (the default).
    #[serde(default)]
    role: Role,
}

/// Adds an account.
#[utoipa::path(
    post,
    path = "/users",
    tag = "accounts",
    request_body = NewUser,
    responses((status = 201, body = User), (status = 400, body = ErrorBody))
)]
pub async fn create_user(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Json(body): Json<NewUser>,
) -> Result<(StatusCode, Json<User>), ApiError> {
    let user = accounts::create(&state.db, &body.name, &body.password, body.role).await?;
    let mut entry = NewEntry::admins(
        activity::USER_CREATED,
        now(),
        actor,
        json!({ "name": user.name, "is_admin": user.is_admin() }),
    );
    entry.subject = Some(user.id);
    activity::record_or_warn(&state.db, entry).await;
    Ok((StatusCode::CREATED, Json(user)))
}

#[derive(Deserialize, ToSchema)]
pub struct UserUpdate {
    name: Option<String>,
    /// Empty to remove it.
    email: Option<String>,
    /// Sets a new password, signing the user out everywhere.
    password: Option<String>,
    /// `admin` or `user`.
    role: Option<Role>,
}

/// Renames a user, resets their password or changes their role.
#[utoipa::path(
    patch,
    path = "/users/{id}",
    tag = "accounts",
    params(("id" = i64, Path)),
    request_body = UserUpdate,
    responses((status = 200, body = User), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn update_user(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<UserUpdate>,
) -> Result<Json<User>, ApiError> {
    let before = accounts::user(&state.db, id).await?;
    if body.role.is_some_and(|role| role != before.role)
        && let Some(provider) = sign_in::role_source(&state.db, id).await?
    {
        return Err(ApiError::BadRequest(format!(
            "{provider} decides whether {} is an admin, from their groups.",
            before.name
        )));
    }
    let changes = Changes {
        name: body.name.as_deref(),
        password: body.password.as_deref(),
        role: body.role,
        email: body.email.as_deref(),
        ..Changes::default()
    };
    let user = accounts::change(&state.db, id, changes).await?;
    let changed = [
        ("name", user.name != before.name),
        ("email", user.email != before.email),
        ("password", body.password.is_some()),
        ("is_admin", user.is_admin() != before.is_admin()),
    ];
    let fields: Vec<&str> = changed.iter().filter(|c| c.1).map(|c| c.0).collect();
    if !fields.is_empty() {
        let mut entry = NewEntry::admins(
            activity::USER_CHANGED,
            now(),
            actor,
            json!({ "name": user.name, "is_admin": user.is_admin(), "fields": fields }),
        );
        entry.subject = Some(user.id);
        activity::record_or_warn(&state.db, entry).await;
    }
    Ok(Json(user))
}

/// Removes an account and its watch state. The last admin can't be removed.
#[utoipa::path(
    delete,
    path = "/users/{id}",
    tag = "accounts",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn delete_user(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let user = accounts::user(&state.db, id).await?;
    accounts::delete(&state.db, id).await?;
    // Not about them: what's about a removed user goes with them.
    let entry = NewEntry::admins(
        activity::USER_REMOVED,
        now(),
        actor,
        json!({ "name": user.name }),
    );
    activity::record_or_warn(&state.db, entry).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct StatusChange {
    status: UserStatus,
}

/// Approves or declines someone waiting, or turns a user off or back on.
/// Turning someone off signs them out; admins can't be turned off.
#[utoipa::path(
    put,
    path = "/users/{id}/status",
    tag = "accounts",
    params(("id" = i64, Path)),
    request_body = StatusChange,
    responses((status = 200, body = User), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn set_user_status(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path(id): Path<i64>,
    Json(body): Json<StatusChange>,
) -> Result<Json<User>, ApiError> {
    let before = accounts::user(&state.db, id).await?;
    if body.status == UserStatus::Pending {
        return Err(ApiError::BadRequest(
            "Approve or decline; nobody goes back to waiting.".into(),
        ));
    }
    let user = accounts::set_status(&state.db, id, body.status).await?;
    if user.status != before.status {
        let mut entry = NewEntry::admins(
            activity::USER_STATUS,
            now(),
            actor,
            json!({ "name": user.name, "status": user.status, "from": before.status }),
        );
        entry.subject = Some(user.id);
        activity::record_or_warn(&state.db, entry).await;
    }
    Ok(Json(user))
}

/// How you sign in: a password, linked accounts, and providers to link.
#[derive(Serialize, ToSchema)]
pub struct MySignIn {
    has_password: bool,
    logins: Vec<Login>,
    providers: Vec<ProviderButton>,
}

#[utoipa::path(get, path = "/me/sign-in", tag = "accounts", responses((status = 200, body = MySignIn)))]
pub async fn my_sign_in(
    State(state): State<AppState>,
    SignedIn(me): SignedIn,
) -> Result<Json<MySignIn>, ApiError> {
    Ok(Json(MySignIn {
        has_password: accounts::has_password(&state.db, me.id).await?,
        logins: sign_in::logins(&state.db, me.id).await?,
        providers: providers::buttons(&state.db).await?,
    }))
}

/// Unlinks one of your accounts, if you still have another way in.
#[utoipa::path(
    delete,
    path = "/me/logins/{id}",
    tag = "accounts",
    params(("id" = i64, Path)),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn unlink_mine(
    State(state): State<AppState>,
    SignedIn(me): SignedIn,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    sign_in::unlink(&state.db, me.id, id, Some(me.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Unlinks a user's account, if they still have another way in.
#[utoipa::path(
    delete,
    path = "/users/{id}/logins/{login}",
    tag = "accounts",
    params(("id" = i64, Path), ("login" = i64, Path)),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn unlink_user(
    State(state): State<AppState>,
    ActingUser(actor): ActingUser,
    Path((id, login)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    sign_in::unlink(&state.db, id, login, actor).await?;
    Ok(StatusCode::NO_CONTENT)
}
