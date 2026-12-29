//! App passwords: how third-party apps sign in.
//!
//! OPDS readers and KOReader cannot do the token login, so each user creates **app passwords**
//! (`Settings > Apps and devices`): a random secret per app, shown once, revocable one by one.
//!
//! - **OPDS** uses HTTP Basic: the username and an app password whose purpose is `opds` or `any`.
//!   The account password is never accepted here (a leaked app password must not be a leaked
//!   account), and an app password does not work for the REST API.
//! - **KOReader sync** sends the username in `x-auth-user` and, in `x-auth-key`, the lowercase
//!   hex MD5 of the "password" the user typed into KOReader. So for each app password the server
//!   also stores SHA-256 of MD5(secret); a request proves itself by the SHA-256 of its key.
//!   Purpose `kosync` or `any`.
//!
//! The secret has 20 characters from a 31-letter alphabet (about 99 bits), short enough to type
//! on an e-ink reader and random enough that an unsalted SHA-256 is a safe thing to store (as for
//! session tokens, see [`crate::token`]): there is nothing to guess or to look up in a table.
//! Hashes are compared in constant time. Every check goes through the sign-in rate limiter
//! ([`crate::limiter::LoginLimiter::begin_app`]), with keys apart from the web login's.

use axum::Json;
use axum::extract::{FromRef, FromRequestParts, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use db::app_passwords::{self, Purpose};
use db::users;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use utoipa::ToSchema;

use crate::auth::too_many;
use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::password::Redacted;
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::token;

/// Without look-alikes: no `i`, `l`, `o`, `0` or `1`.
const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
const SECRET_LEN: usize = 20;
const MAX_NAME_CHARS: usize = 100;
/// Most app passwords one user may have.
const MAX_PER_USER: usize = 25;
/// Longest username or secret that is looked at (the rest is certainly wrong).
const MAX_CREDENTIAL_BYTES: usize = 256;

/// What an app password may be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AppPurpose {
    /// OPDS catalogue apps (HTTP Basic).
    Opds,
    /// KOReader progress sync.
    Kosync,
    /// Both.
    Any,
}

impl From<AppPurpose> for Purpose {
    fn from(p: AppPurpose) -> Self {
        match p {
            AppPurpose::Opds => Self::Opds,
            AppPurpose::Kosync => Self::Kosync,
            AppPurpose::Any => Self::Any,
        }
    }
}

impl From<Purpose> for AppPurpose {
    fn from(p: Purpose) -> Self {
        match p {
            Purpose::Opds => Self::Opds,
            Purpose::Kosync => Self::Kosync,
            Purpose::Any => Self::Any,
        }
    }
}

/// An app password as listed (the secret itself is never shown again).
#[derive(Debug, Serialize, ToSchema)]
pub struct AppPasswordInfo {
    pub id: i64,
    /// What the user called it, e.g. "Kobo".
    pub name: String,
    pub purpose: AppPurpose,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds; updated at most once a minute. `null` if never used.
    pub last_used: Option<i64>,
}

impl From<app_passwords::AppPassword> for AppPasswordInfo {
    fn from(p: app_passwords::AppPassword) -> Self {
        Self {
            id: p.id,
            name: p.name,
            purpose: p.purpose.into(),
            created_at: p.created_at,
            last_used: p.last_used,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct CreateAppPasswordRequest {
    /// 1 to 100 characters, e.g. "Kobo" or "Moon+ Reader".
    pub name: String,
    pub purpose: AppPurpose,
}

/// A new app password.
#[derive(Serialize, ToSchema)]
pub struct CreatedAppPassword {
    #[serde(flatten)]
    pub info: AppPasswordInfo,
    /// The username to enter in the app (the same as the account's).
    pub username: String,
    /// The password to enter in the app. Shown only once: the server keeps a hash.
    pub secret: String,
}

impl std::fmt::Debug for CreatedAppPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedAppPassword")
            .field("info", &self.info)
            .field("username", &self.username)
            .field("secret", &Redacted)
            .finish()
    }
}

/// A fresh random secret.
pub(crate) fn generate_secret() -> String {
    (0..SECRET_LEN)
        .map(|_| char::from(ALPHABET[rand::random_range(0..ALPHABET.len())]))
        .collect()
}

/// What is stored to check `secret` over HTTP Basic: hex SHA-256.
pub(crate) fn secret_hash(secret: &str) -> String {
    token::hash(secret)
}

/// What is stored to check `secret` for KOReader sync: hex SHA-256 of the hex MD5 of the secret.
pub(crate) fn kosync_key_hash(secret: &str) -> String {
    token::hash(&md5_hex(secret.as_bytes()))
}

/// Lowercase hex MD5, as KOReader computes it.
pub(crate) fn md5_hex(bytes: &[u8]) -> String {
    hex(&Md5::digest(bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// What a request presents as proof.
pub(crate) enum Proof<'a> {
    /// The app password itself (HTTP Basic).
    Secret(&'a str),
    /// The MD5 hex of it (`x-auth-key`).
    KosyncKey(&'a str),
}

/// A user that signed in with an app password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AppUser {
    pub id: i64,
    pub username: String,
    /// What the user may see (ADR 0014): OPDS and KOReader honour it like the REST API.
    pub access: db::access::Access,
}

/// Check `username` and `proof` against the user's app passwords that allow `wanted`, through
/// the rate limiter. Wrong credentials count as a failure (429 after a few).
pub(crate) async fn authenticate(
    state: &AppState,
    ip: &str,
    username: &str,
    proof: Proof<'_>,
    wanted: Purpose,
) -> Result<AppUser, ApiError> {
    let attempt = state
        .auth
        .limiter
        .begin_app(username, ip)
        .map_err(too_many)?;
    match find_match(state, username, &proof, wanted).await {
        Err(e) => {
            attempt.abandon();
            Err(e)
        }
        Ok(None) => {
            attempt.failure();
            Err(ApiError::unauthorized_basic())
        }
        Ok(Some((user, password))) => {
            attempt.success();
            let now = unix_now();
            let touch =
                i64::try_from(state.auth_config().touch_interval.as_secs()).unwrap_or(i64::MAX);
            if password
                .last_used
                .is_none_or(|used| now.saturating_sub(used) >= touch)
                // Only a note, as for a session.
                && let Err(e) = app_passwords::touch(&state.db, password.id, now).await
            {
                tracing::warn!(error = %e, "cannot note when an app password was last used");
            }
            let access = db::access::for_user(&state.db, &user).await?;
            Ok(AppUser {
                id: user.id,
                username: user.username,
                access,
            })
        }
    }
}

async fn find_match(
    state: &AppState,
    username: &str,
    proof: &Proof<'_>,
    wanted: Purpose,
) -> Result<Option<(users::User, app_passwords::AppPassword)>, ApiError> {
    let presented = match proof {
        Proof::Secret(s) => (s.len() <= MAX_CREDENTIAL_BYTES).then(|| token::hash(s)),
        Proof::KosyncKey(k) => {
            (k.len() <= MAX_CREDENTIAL_BYTES).then(|| token::hash(&k.trim().to_ascii_lowercase()))
        }
    };
    let username = username.trim();
    let user = if username.len() <= MAX_CREDENTIAL_BYTES {
        users::find_by_username(&state.db, username).await?
    } else {
        None
    };
    let passwords = match &user {
        Some(u) => app_passwords::list_for_user(&state.db, u.id).await?,
        None => Vec::new(),
    };
    let presented = presented.unwrap_or_default();
    // Look at every password, whichever matches first, so the time does not tell which one did.
    let mut found = None;
    for password in passwords {
        let stored = match proof {
            Proof::Secret(_) => &password.secret_hash,
            Proof::KosyncKey(_) => &password.kosync_key_hash,
        };
        let equal: bool = stored.as_bytes().ct_eq(presented.as_bytes()).into();
        if equal && password.purpose.allows(wanted) && found.is_none() {
            found = Some(password);
        }
    }
    Ok(user.zip(found))
}

/// A user signed in with HTTP Basic and an app password allowed for OPDS. Add it as a handler
/// argument to require that. Without credentials the answer is 401 with a `WWW-Authenticate:
/// Basic` challenge, so apps ask for them.
#[derive(Debug, Clone)]
pub(crate) struct OpdsUser {
    pub user: AppUser,
}

impl<S> FromRequestParts<S> for OpdsUser
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let state = AppState::from_ref(state);
        let (username, secret) =
            basic_credentials(&parts.headers).ok_or_else(ApiError::unauthorized_basic)?;
        let ip = crate::session::client_ip(parts, state.auth_config().trust_proxy);
        authenticate(
            &state,
            &ip,
            &username,
            Proof::Secret(&secret),
            Purpose::Opds,
        )
        .await
        .map(|user| Self { user })
    }
}

/// `(username, password)` from `Authorization: Basic ...`.
pub(crate) fn basic_credentials(headers: &HeaderMap) -> Option<(String, String)> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, encoded) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let decoded = STANDARD.decode(encoded.trim()).ok()?;
    let text = String::from_utf8(decoded).ok()?;
    let (user, pass) = text.split_once(':')?;
    Some((user.to_owned(), pass.to_owned()))
}

fn validate_name(raw: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(ApiError::bad_request(
            "invalid_name",
            "A name has 1 to 100 characters, for example the name of the device.",
        ));
    }
    Ok(name.to_owned())
}

/// The signed-in user's app passwords, newest first.
#[utoipa::path(
    get, path = "/api/v1/auth/app-passwords", operation_id = "list_app_passwords", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<AppPasswordInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<AppPasswordInfo>>, ApiError> {
    let rows = app_passwords::list_for_user(&state.db, user.id).await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Create an app password for OPDS or KOReader sync. The secret is in the answer and nowhere else:
/// it cannot be shown again.
#[utoipa::path(
    post, path = "/api/v1/auth/app-passwords", operation_id = "create_app_password", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    request_body = CreateAppPasswordRequest,
    responses(
        (status = 201, body = CreatedAppPassword),
        (status = 400, description = "Bad name (`invalid_name`) or too many app passwords (`too_many_app_passwords`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Cookie request without X-Requested-With (`csrf`)", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<CreateAppPasswordRequest>,
) -> Result<(StatusCode, Json<CreatedAppPassword>), ApiError> {
    let name = validate_name(&req.name)?;
    if app_passwords::list_for_user(&state.db, user.id)
        .await?
        .len()
        >= MAX_PER_USER
    {
        return Err(ApiError::bad_request(
            "too_many_app_passwords",
            format!(
                "You can have at most {MAX_PER_USER} app passwords. Revoke one you no longer use."
            ),
        ));
    }
    let secret = generate_secret();
    let row = app_passwords::create(
        &state.db,
        user.id,
        &name,
        req.purpose.into(),
        &secret_hash(&secret),
        &kosync_key_hash(&secret),
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedAppPassword {
            info: row.into(),
            username: user.username,
            secret,
        }),
    ))
}

/// Revoke an app password: the app that used it is signed out at its next request.
#[utoipa::path(
    delete, path = "/api/v1/auth/app-passwords/{id}", operation_id = "delete_app_password", tag = "auth",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "App password id")),
    responses(
        (status = 204, description = "Revoked"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Cookie request without X-Requested-With (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such app password among yours", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    if !app_passwords::delete_for_user(&state.db, id, user.id).await? {
        return Err(ApiError::not_found("No such app password."));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_20_typeable_characters_and_unique() {
        let a = generate_secret();
        let b = generate_secret();
        assert_ne!(a, b);
        assert_eq!(a.len(), 20);
        assert!(a.bytes().all(|c| ALPHABET.contains(&c)), "{a}");
    }

    #[test]
    fn the_kosync_key_is_sha256_of_the_md5_hex() {
        // MD5("abc") is a standard test vector (RFC 1321).
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            kosync_key_hash("abc"),
            token::hash("900150983cd24fb0d6963f7d28e17f72")
        );
        assert_ne!(kosync_key_hash("abc"), secret_hash("abc"));
    }

    #[test]
    fn basic_header_is_parsed() {
        let mut h = HeaderMap::new();
        // alice:pa:ss (the password may contain colons)
        h.insert(AUTHORIZATION, "Basic YWxpY2U6cGE6c3M=".parse().unwrap());
        assert_eq!(
            basic_credentials(&h),
            Some(("alice".to_owned(), "pa:ss".to_owned()))
        );
        h.insert(AUTHORIZATION, "Bearer abc".parse().unwrap());
        assert_eq!(basic_credentials(&h), None);
        h.insert(AUTHORIZATION, "Basic !!!".parse().unwrap());
        assert_eq!(basic_credentials(&h), None);
        assert_eq!(basic_credentials(&HeaderMap::new()), None);
    }

    #[test]
    fn debug_never_shows_the_secret() {
        let shown = format!(
            "{:?}",
            CreatedAppPassword {
                info: AppPasswordInfo {
                    id: 1,
                    name: "Kobo".into(),
                    purpose: AppPurpose::Any,
                    created_at: 0,
                    last_used: None,
                },
                username: "alice".into(),
                secret: "s3cr3t-value".into(),
            }
        );
        assert!(!shown.contains("s3cr3t-value"), "{shown}");
    }
}
