//! Sign-in: first-run setup (with its one-time code, ADR 0019), login, logout, the current user,
//! own sessions, password change.
//! Everything user-visible about accounts that is not admin-only lives here; see [`crate::users`]
//! for the admin routes and [`crate::session`] for how requests are authenticated.

use axum::Json;
use axum::extract::{FromRef, FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::{UserRole, devices, users};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::limiter::Denied;
use crate::password::{self, Redacted};
use crate::session::{AuthUser, clear_cookie, client_ip, is_https, session_cookie};
use crate::state::AppState;
use crate::token;

/// What a user may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Manages users and the library.
    Admin,
    /// Reads and listens.
    User,
}

impl From<UserRole> for Role {
    fn from(r: UserRole) -> Self {
        match r {
            UserRole::Admin => Self::Admin,
            UserRole::User => Self::User,
        }
    }
}

impl From<Role> for UserRole {
    fn from(r: Role) -> Self {
        match r {
            Role::Admin => Self::Admin,
            Role::User => Self::User,
        }
    }
}

/// The signed-in user.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub role: Role,
    /// May search the metadata providers and apply a result to a book (ADR 0022): always true
    /// for admins.
    pub can_identify: bool,
}

impl From<&users::User> for UserInfo {
    fn from(u: &users::User) -> Self {
        Self {
            id: u.id,
            username: u.username.clone(),
            role: u.role.into(),
            can_identify: u.can_identify || u.role == db::UserRole::Admin,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    /// Shown in the list of sessions, e.g. "Pixel 8". Web clients may leave it out: the name is
    /// then derived from the browser's User-Agent.
    pub device_name: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct SetupRequest {
    /// The one-time code the server wrote to its log and to `<config>/setup-code.txt` when it
    /// started without users. Case, spaces and dashes do not matter.
    pub setup_code: String,
    /// Letters, digits and `. _ - @ +`, 1 to 64 characters.
    pub username: String,
    /// At least 8 characters.
    pub password: String,
    pub device_name: Option<String>,
}

/// A new session.
#[derive(Serialize, ToSchema)]
pub struct LoginResponse {
    /// Send it as `Authorization: Bearer <token>`. Shown only once: the server keeps a hash.
    /// Browsers also get it as the `moreader_session` cookie.
    pub token: String,
    pub user: UserInfo,
}

/// Query of `DELETE /api/v1/auth/devices`.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct SignOutQuery {
    /// Keep the session making this request. Default false: it is signed out too.
    #[serde(default)]
    keep_current: bool,
}

/// A signed-in device (session) of the current user.
#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceInfo {
    pub id: i64,
    pub name: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds. Updated at most once a minute.
    pub last_seen: i64,
    /// True for the session making this request.
    pub current: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    pub current: String,
    /// At least 8 characters.
    pub new: String,
}

// Passwords and tokens never appear in `Debug` output (logs, panics, `dbg!`).
impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRequest")
            .field("username", &self.username)
            .field("password", &Redacted)
            .field("device_name", &self.device_name)
            .finish()
    }
}

impl std::fmt::Debug for SetupRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetupRequest")
            .field("setup_code", &Redacted)
            .field("username", &self.username)
            .field("password", &Redacted)
            .field("device_name", &self.device_name)
            .finish()
    }
}

impl std::fmt::Debug for LoginResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginResponse")
            .field("token", &Redacted)
            .field("user", &self.user)
            .finish()
    }
}

impl std::fmt::Debug for ChangePasswordRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChangePasswordRequest")
            .field("current", &Redacted)
            .field("new", &Redacted)
            .finish()
    }
}

/// The client address, for the login rate limit.
pub(crate) struct ClientIp(pub String);

impl<S> FromRequestParts<S> for ClientIp
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let state = AppState::from_ref(state);
        Ok(Self(client_ip(parts, state.auth_config().trust_proxy)))
    }
}

const MAX_USERNAME_CHARS: usize = 64;
const MAX_DEVICE_NAME_CHARS: usize = 100;

/// Trim and check a username: 1 to 64 letters, digits or `. _ - @ +`.
pub(crate) fn validate_username(raw: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    let ok_chars = name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '@' | '+'));
    if name.is_empty() || name.chars().count() > MAX_USERNAME_CHARS || !ok_chars {
        return Err(ApiError::bad_request(
            "invalid_username",
            "A username has 1 to 64 letters, digits or . _ - @ + characters.",
        ));
    }
    Ok(name.to_owned())
}

/// The name for a new session: the one the client gave, else one derived from the User-Agent.
fn device_name(given: Option<&str>, headers: &HeaderMap) -> String {
    if let Some(name) = given.map(str::trim).filter(|n| !n.is_empty()) {
        return name.chars().take(MAX_DEVICE_NAME_CHARS).collect();
    }
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    device_name_from_user_agent(ua)
}

/// "Firefox on Linux" and similar. Rough on purpose: it only labels a list.
pub(crate) fn device_name_from_user_agent(ua: &str) -> String {
    let browser = if ua.contains("Edg/") {
        Some("Edge")
    } else if ua.contains("OPR/") {
        Some("Opera")
    } else if ua.contains("Firefox/") {
        Some("Firefox")
    } else if ua.contains("Chrome/") || ua.contains("Chromium/") || ua.contains("CriOS/") {
        Some("Chrome")
    } else if ua.contains("Safari/") {
        Some("Safari")
    } else {
        None
    };
    // Android before Linux (Android UAs say Linux), iOS before macOS (iPhone UAs say "like Mac OS X").
    let os = if ua.contains("Android") {
        Some("Android")
    } else if ua.contains("iPhone") || ua.contains("iPad") {
        Some("iOS")
    } else if ua.contains("Windows") {
        Some("Windows")
    } else if ua.contains("Mac OS X") || ua.contains("Macintosh") {
        Some("macOS")
    } else if ua.contains("Linux") || ua.contains("X11") {
        Some("Linux")
    } else {
        None
    };
    match (browser, os) {
        (Some(b), Some(o)) => format!("{b} on {o}"),
        (Some(b), None) => b.to_owned(),
        (None, Some(o)) => format!("Browser on {o}"),
        (None, None) => "Unknown device".to_owned(),
    }
}

fn set_cookie(value: &str) -> Result<(header::HeaderName, HeaderValue), ApiError> {
    HeaderValue::from_str(value)
        .map(|v| (header::SET_COOKIE, v))
        .map_err(ApiError::internal)
}

/// Create a session for `user` and build the response (token in the body and in a cookie).
pub(crate) async fn start_session(
    state: &AppState,
    user: &users::User,
    given_name: Option<&str>,
    headers: &HeaderMap,
    status: StatusCode,
) -> Result<Response, ApiError> {
    let token = token::generate();
    let name = device_name(given_name, headers);
    // A password reset made while this sign-in was verifying the old one wins.
    devices::create_if_password_unchanged(
        &state.db,
        user.id,
        &name,
        &token::hash(&token),
        &user.password_hash,
    )
    .await?
    .ok_or_else(ApiError::invalid_credentials)?;
    let cookie = set_cookie(&session_cookie(&token, is_https(headers)))?;
    let body = LoginResponse {
        token,
        user: UserInfo::from(user),
    };
    Ok((status, [cookie], Json(body)).into_response())
}

fn retry_secs(wait: std::time::Duration) -> u64 {
    wait.as_secs() + u64::from(wait.subsec_nanos() > 0)
}

pub(crate) fn too_many(denied: Denied) -> ApiError {
    ApiError::too_many_attempts(retry_secs(denied.retry_after))
}

/// Create the first admin. Works only while there are no users, and only with the setup code of
/// this server.
#[utoipa::path(
    post, path = "/api/v1/setup", tag = "auth",
    request_body = SetupRequest,
    responses(
        (status = 201, description = "The admin was created and is signed in", body = LoginResponse,
            headers(("Set-Cookie" = String, description = "The `moreader_session` cookie"))),
        (status = 400, description = "Invalid username or password", body = ErrorBody),
        (status = 403, description = "Wrong setup code (`wrong_setup_code`), or the server has none until it is restarted (`setup_unavailable`)", body = ErrorBody),
        (status = 409, description = "Setup is over: there already are users (`setup_complete`)", body = ErrorBody),
        (status = 429, description = "Too many wrong codes from this address (`too_many_attempts`); see `Retry-After`", body = ErrorBody),
        (status = 503, description = "All password hashing slots are busy (`server_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn setup(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(req): ApiJson<SetupRequest>,
) -> Result<Response, ApiError> {
    let setup_complete = || {
        ApiError::conflict(
            "setup_complete",
            "Setup is already done. Ask an admin to create your account.",
        )
    };
    if users::count(&state.db).await? > 0 {
        return Err(setup_complete());
    }
    let attempt = state.auth.limiter.begin_setup(&ip).map_err(too_many)?;
    match state.check_setup_code(&req.setup_code) {
        Some(true) => attempt.success(),
        Some(false) => {
            attempt.failure();
            tracing::warn!(address = %ip, "first-run setup refused: wrong setup code");
            return Err(ApiError::forbidden(
                "wrong_setup_code",
                "The setup code is wrong. It is in the server's log and in setup-code.txt in its \
                 config folder.",
            ));
        }
        None => {
            attempt.abandon();
            // Another setup may have finished (and retired the code) just now.
            if users::count(&state.db).await? > 0 {
                return Err(setup_complete());
            }
            return Err(ApiError::forbidden(
                "setup_unavailable",
                "This server has no setup code. Restart it to get one.",
            ));
        }
    }
    let username = validate_username(&req.username)?;
    password::check_new_password(&req.password)?;
    let hash = state.auth.hasher.hash(req.password).await?;
    let user = users::create_if_empty(&state.db, &username, &hash, UserRole::Admin)
        .await?
        .ok_or_else(setup_complete)?;
    state.retire_setup_code();
    tracing::info!(username = %user.username, "first admin created through /setup");
    start_session(
        &state,
        &user,
        req.device_name.as_deref(),
        &headers,
        StatusCode::CREATED,
    )
    .await
}

/// Sign in. Returns a token for `Authorization: Bearer` and sets the session cookie.
#[utoipa::path(
    post, path = "/api/v1/auth/login", tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in", body = LoginResponse,
            headers(("Set-Cookie" = String, description = "The `moreader_session` cookie"))),
        (status = 400, description = "Malformed request", body = ErrorBody),
        (status = 401, description = "Wrong username or password (`invalid_credentials`)", body = ErrorBody),
        (status = 429, description = "Too many failed attempts for this username and address, or from this address (`too_many_attempts`); see `Retry-After`", body = ErrorBody),
        (status = 503, description = "All password hashing slots are busy (`server_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(req): ApiJson<LoginRequest>,
) -> Result<Response, ApiError> {
    // Check and reserve in one step: only as many attempts as there are failures left can be
    // verifying at once. The guard counts a failure if this request is dropped midway.
    let attempt = state
        .auth
        .limiter
        .begin_login(&req.username, &ip)
        .map_err(too_many)?;
    let user = match find_user_with_password(&state, &req).await {
        Ok(user) => user,
        Err(e) => {
            attempt.abandon();
            return Err(e);
        }
    };
    let Some(user) = user else {
        attempt.failure();
        return Err(ApiError::invalid_credentials());
    };
    attempt.success();
    start_session(
        &state,
        &user,
        req.device_name.as_deref(),
        &headers,
        StatusCode::OK,
    )
    .await
}

/// The user named in `req` if the password is right (the work is done for unknown users too).
async fn find_user_with_password(
    state: &AppState,
    req: &LoginRequest,
) -> Result<Option<users::User>, ApiError> {
    let user = users::find_by_username(&state.db, req.username.trim()).await?;
    let password_ok = req.password.len() <= password::MAX_PASSWORD_BYTES
        && state
            .auth
            .hasher
            .verify_or_dummy(
                &req.password,
                user.as_ref().map(|u| u.password_hash.as_str()),
            )
            .await?;
    Ok(user.filter(|_| password_ok))
}

/// Sign out the session making this request.
#[utoipa::path(
    post, path = "/api/v1/auth/logout", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 204, description = "Signed out; the cookie is cleared"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Cookie request without X-Requested-With (`csrf`)", body = ErrorBody),
    )
)]
pub(crate) async fn logout(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    devices::delete_for_user(&state.db, user.device_id, user.id).await?;
    let cookie = set_cookie(&clear_cookie(is_https(&headers)))?;
    Ok((StatusCode::NO_CONTENT, [cookie]).into_response())
}

/// The signed-in user.
#[utoipa::path(
    get, path = "/api/v1/auth/me", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = UserInfo),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn me(user: AuthUser) -> Json<UserInfo> {
    Json(UserInfo {
        can_identify: user.access.may_identify(),
        id: user.id,
        username: user.username,
        role: user.role.into(),
    })
}

/// The signed-in devices (sessions) of the current user, most recently used first.
#[utoipa::path(
    get, path = "/api/v1/auth/devices", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<DeviceInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list_devices(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<DeviceInfo>>, ApiError> {
    let devices = devices::list_for_user(&state.db, user.id).await?;
    Ok(Json(
        devices
            .into_iter()
            .map(|d| DeviceInfo {
                current: d.id == user.device_id,
                id: d.id,
                name: d.name,
                created_at: d.created_at,
                last_seen: d.last_seen,
            })
            .collect(),
    ))
}

/// Sign out one of your own devices. Deleting the current one is the same as logging out.
#[utoipa::path(
    delete, path = "/api/v1/auth/devices/{id}", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Device id")),
    responses(
        (status = 204, description = "Signed out"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Cookie request without X-Requested-With (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such device among yours", body = ErrorBody),
    )
)]
pub(crate) async fn delete_device(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    ApiPath(id): ApiPath<i64>,
) -> Result<Response, ApiError> {
    if !devices::delete_for_user(&state.db, id, user.id).await? {
        return Err(ApiError::not_found("No such device."));
    }
    if id == user.device_id {
        let cookie = set_cookie(&clear_cookie(is_https(&headers)))?;
        return Ok((StatusCode::NO_CONTENT, [cookie]).into_response());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Sign out all your devices at once, or all but this one. App passwords are not sessions: they
/// stay until you revoke them.
#[utoipa::path(
    delete, path = "/api/v1/auth/devices", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    params(SignOutQuery),
    responses(
        (status = 204, description = "Signed out; the cookie is cleared unless `keep_current`"),
        (status = 400, description = "Malformed query", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Cookie request without X-Requested-With (`csrf`)", body = ErrorBody),
    )
)]
pub(crate) async fn sign_out_everywhere(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    ApiQuery(query): ApiQuery<SignOutQuery>,
) -> Result<Response, ApiError> {
    let sessions = if query.keep_current {
        devices::delete_others(&state.db, user.id, user.device_id).await?
    } else {
        devices::delete_all(&state.db, user.id).await?
    };
    tracing::info!(
        username = %user.username,
        sessions,
        keep_current = query.keep_current,
        "a user signed out their devices"
    );
    if query.keep_current {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let cookie = set_cookie(&clear_cookie(is_https(&headers)))?;
    Ok((StatusCode::NO_CONTENT, [cookie]).into_response())
}

/// Change your own password. Every other device is signed out; app passwords keep working.
#[utoipa::path(
    put, path = "/api/v1/auth/password", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    request_body = ChangePasswordRequest,
    responses(
        (status = 204, description = "Password changed; other sessions were signed out"),
        (status = 400, description = "The new password is too short or too long", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "The current password is wrong (`wrong_password`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 429, description = "Too many wrong attempts (`too_many_attempts`)", body = ErrorBody),
        (status = 503, description = "All password hashing slots are busy (`server_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    ClientIp(ip): ClientIp,
    ApiJson(req): ApiJson<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    // Own counters (`pw:`), apart from the login ones, so a stolen session guessing here cannot
    // lock the owner out of logging in.
    let attempt = state
        .auth
        .limiter
        .begin_password_change(&user.username, &ip)
        .map_err(too_many)?;
    let verified = match verify_current_password(&state, &user, req.current).await {
        Ok(verified) => verified,
        Err(e) => {
            attempt.abandon();
            return Err(e);
        }
    };
    let Some(old_hash) = verified else {
        attempt.failure();
        return Err(ApiError::forbidden(
            "wrong_password",
            "The current password is wrong.",
        ));
    };
    attempt.success();
    password::check_new_password(&req.new)?;
    let hash = state.auth.hasher.hash(req.new).await?;
    if !users::set_password_if_unchanged(&state.db, user.id, &old_hash, &hash).await? {
        // An admin reset it meanwhile, which signed this session out.
        return Err(ApiError::unauthorized());
    }
    devices::delete_others(&state.db, user.id, user.device_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The stored hash, if `current` is the password it was made from.
async fn verify_current_password(
    state: &AppState,
    user: &AuthUser,
    current: String,
) -> Result<Option<String>, ApiError> {
    let stored = users::find_by_id(&state.db, user.id)
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    if current.len() > password::MAX_PASSWORD_BYTES {
        return Ok(None);
    }
    let ok = state
        .auth
        .hasher
        .verify(current, stored.password_hash.clone())
        .await?;
    Ok(ok.then_some(stored.password_hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_never_contains_a_password_or_token() {
        let secret = "s3cr3t-value";
        let shown = [
            format!(
                "{:?}",
                LoginRequest {
                    username: "alice".into(),
                    password: secret.into(),
                    device_name: Some("Pixel".into()),
                }
            ),
            format!(
                "{:?}",
                SetupRequest {
                    setup_code: secret.into(),
                    username: "alice".into(),
                    password: secret.into(),
                    device_name: None,
                }
            ),
            format!(
                "{:?}",
                ChangePasswordRequest {
                    current: secret.into(),
                    new: format!("{secret}-new"),
                }
            ),
            format!(
                "{:?}",
                LoginResponse {
                    token: secret.into(),
                    user: UserInfo {
                        can_identify: false,
                        id: 1,
                        username: "alice".into(),
                        role: Role::User,
                    },
                }
            ),
            format!(
                "{:?}",
                crate::users::ResetPasswordRequest {
                    password: secret.into(),
                    revoke_app_passwords: false,
                }
            ),
            format!(
                "{:?}",
                crate::users::CreateUserRequest {
                    username: "alice".into(),
                    password: secret.into(),
                    role: None,
                }
            ),
        ];
        for text in &shown {
            assert!(!text.contains(secret), "{text}");
            assert!(text.contains("<redacted>"), "{text}");
            assert!(
                ["alice", "current", "revoke_app_passwords"]
                    .iter()
                    .any(|shown| text.contains(shown)),
                "{text}"
            );
        }
    }

    #[test]
    fn user_agents_become_readable_names() {
        let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:130.0) Gecko/20100101 Firefox/130.0";
        assert_eq!(device_name_from_user_agent(firefox), "Firefox on Linux");
        let chrome_win = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/129.0 Safari/537.36";
        assert_eq!(device_name_from_user_agent(chrome_win), "Chrome on Windows");
        let edge =
            "Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/129.0 Safari/537.36 Edg/129.0";
        assert_eq!(device_name_from_user_agent(edge), "Edge on Windows");
        let safari_ios = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
        assert_eq!(device_name_from_user_agent(safari_ios), "Safari on iOS");
        let android = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/129.0 Mobile Safari/537.36";
        assert_eq!(device_name_from_user_agent(android), "Chrome on Android");
        assert_eq!(
            device_name_from_user_agent("okhttp/4.12.0"),
            "Unknown device"
        );
        assert_eq!(device_name_from_user_agent(""), "Unknown device");
    }

    #[test]
    fn a_given_device_name_wins_and_is_trimmed_and_bounded() {
        let headers = HeaderMap::new();
        assert_eq!(device_name(Some("  Pixel 8 "), &headers), "Pixel 8");
        assert_eq!(
            device_name(Some(&"x".repeat(500)), &headers)
                .chars()
                .count(),
            100
        );
        assert_eq!(device_name(Some("   "), &headers), "Unknown device");
        assert_eq!(device_name(None, &headers), "Unknown device");
    }

    #[test]
    fn usernames_are_trimmed_and_restricted() {
        assert_eq!(validate_username("  alice.b-1@x ").unwrap(), "alice.b-1@x");
        for bad in ["", "   ", "a b", "a/b", "semi;colon", &"x".repeat(65)] {
            assert_eq!(
                validate_username(bad).unwrap_err().code(),
                "invalid_username",
                "{bad:?}"
            );
        }
    }
}
