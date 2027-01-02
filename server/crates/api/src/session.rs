//! Who is calling: the [`AuthUser`], [`AdminUser`] and [`IdentifyUser`] extractors, plus the
//! cookie and CSRF rules.
//!
//! A request is authenticated by **either**
//! - `Authorization: Bearer <token>` (the Android app), or
//! - the `moreader_session` cookie (the web client; HttpOnly, SameSite=Lax, `Secure` over HTTPS).
//!
//! If a bearer header is present it is used and the cookie ignored. Cookies are sent by browsers
//! on their own, so a cookie-authenticated request that is not GET/HEAD/OPTIONS must also carry
//! an `X-Requested-With` header (any non-empty value; the web client sends `moreader`). A page on
//! another site cannot add that header without a CORS preflight, and this server answers none, so
//! cross-site forgeries fail even where SameSite does not help. Bearer requests need no such
//! header: nothing sends an `Authorization` header by itself. **GET routes must never change
//! state**, because this check does not cover them.

use axum::extract::{FromRef, FromRequestParts};
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode};
use db::{UserRole, devices, users};

use crate::error::ApiError;
use crate::state::{AppState, not_noted, unix_now};
use crate::token;

/// Name of the session cookie.
pub const COOKIE_NAME: &str = "moreader_session";
/// Header a cookie-authenticated, state-changing request must carry.
pub const CSRF_HEADER: &str = "x-requested-with";
/// The cookie outlives the longest idle timeout; the server decides when a session ends.
const COOKIE_MAX_AGE_SECS: u64 = 400 * 24 * 3600;

/// The signed-in user. Add it as a handler argument to require sign-in (401 otherwise).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthUser {
    pub id: i64,
    pub username: String,
    pub role: UserRole,
    /// The session (`devices` row) this request came in on.
    pub device_id: i64,
    /// What this user may see (ADR 0014), loaded for this request: an admin's change of the
    /// libraries or the age limit applies from the next request on.
    pub access: db::access::Access,
}

impl AuthUser {
    pub fn is_admin(&self) -> bool {
        self.role == UserRole::Admin
    }
}

/// A signed-in admin. Add it as a handler argument to require the admin role (403 otherwise).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminUser(pub AuthUser);

impl std::ops::Deref for AdminUser {
    type Target = AuthUser;
    fn deref(&self) -> &AuthUser {
        &self.0
    }
}

/// A signed-in user who may identify books (ADR 0022): an admin, or a user with the permission.
/// Everyone else gets 404, as for a book that does not exist. It says nothing about *which* book:
/// the handler still checks that with `access::require_work`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentifyUser(pub AuthUser);

impl std::ops::Deref for IdentifyUser {
    type Target = AuthUser;
    fn deref(&self) -> &AuthUser {
        &self.0
    }
}

/// How the request proved who it is.
enum Credential {
    Bearer(String),
    Cookie(String),
}

fn credential(headers: &HeaderMap) -> Result<Option<Credential>, ApiError> {
    if let Some(value) = headers.get(AUTHORIZATION) {
        let text = value.to_str().map_err(|_| ApiError::unauthorized())?;
        let (scheme, token) = text.split_once(' ').ok_or_else(ApiError::unauthorized)?;
        if !scheme.eq_ignore_ascii_case("bearer") || token.trim().is_empty() {
            return Err(ApiError::unauthorized());
        }
        return Ok(Some(Credential::Bearer(token.trim().to_owned())));
    }
    Ok(cookie_value(headers, COOKIE_NAME).map(Credential::Cookie))
}

/// The value of cookie `name`, if the request has it.
pub(crate) fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(n, v)| *n == name && !v.is_empty())
        .map(|(_, v)| v.to_owned())
}

fn is_safe_method(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn check_csrf(parts: &Parts) -> Result<(), ApiError> {
    let has_header = parts
        .headers
        .get(CSRF_HEADER)
        .is_some_and(|v| !v.as_bytes().is_empty());
    if is_safe_method(&parts.method) || has_header {
        Ok(())
    } else {
        Err(ApiError::forbidden(
            "csrf",
            "Requests authenticated by cookie must send an X-Requested-With header.",
        ))
    }
}

/// Like [`AdminUser`], but anyone else gets 404, as for an address that does not exist (ADR
/// 0021: the invite routes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenAdminUser(pub AuthUser);

impl<S> FromRequestParts<S> for HiddenAdminUser
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.is_admin() {
            Ok(Self(user))
        } else {
            Err(ApiError::not_found("Not found."))
        }
    }
}

/// The `server_time` the client synced from last, when it says so ([`crate::me::RestoredInfo`]).
fn synced_from(headers: &HeaderMap) -> Option<i64> {
    headers.get("moreader-synced")?.to_str().ok()?.parse().ok()
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        if let Some(user) = parts.extensions.get::<AuthUser>() {
            return Ok(user.clone());
        }
        let state = AppState::from_ref(state);
        let token = match credential(&parts.headers)? {
            None => return Err(ApiError::unauthorized()),
            Some(Credential::Bearer(token)) => token,
            Some(Credential::Cookie(token)) => {
                check_csrf(parts)?;
                token
            }
        };

        let db = &state.db;
        let config = state.auth_config();
        let device = devices::find_by_token_hash(db, &token::hash(&token))
            .await?
            .ok_or_else(ApiError::unauthorized)?;
        let now = unix_now();
        let idle = i64::try_from(config.session_idle.as_secs()).unwrap_or(i64::MAX);
        if now.saturating_sub(device.last_seen) > idle {
            // Its row goes now, or with the daily clean-up.
            let _ = devices::delete(db, device.id).await;
            return Err(ApiError::unauthorized());
        }
        let user = users::find_by_id(db, device.user_id)
            .await?
            .ok_or_else(ApiError::unauthorized)?;
        let touch = i64::try_from(config.touch_interval.as_secs()).unwrap_or(i64::MAX);
        // Only a note: a server that cannot write now (a full disk) still lets people read.
        if now.saturating_sub(device.last_seen) >= touch
            && let Err(e) = devices::touch(db, device.id, now).await
        {
            not_noted(&e);
        }

        if !parts.method.is_safe()
            && synced_from(&parts.headers).is_some_and(|t| db.history().lost(t).is_some())
        {
            return Err(ApiError::new(
                StatusCode::PRECONDITION_FAILED,
                "restored",
                "The server was restored from an older copy: sync first.",
            ));
        }

        let access = db::access::for_user(db, &user).await?;
        let user = AuthUser {
            id: user.id,
            username: user.username,
            role: user.role,
            device_id: device.id,
            access,
        };
        parts.extensions.insert(user.clone());
        Ok(user)
    }
}

impl<S> FromRequestParts<S> for AdminUser
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.is_admin() {
            Ok(Self(user))
        } else {
            Err(ApiError::admin_required())
        }
    }
}

impl<S> FromRequestParts<S> for IdentifyUser
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.access.may_identify() {
            Ok(Self(user))
        } else {
            Err(crate::access::no_such_work())
        }
    }
}

/// Whether the client talked to us over HTTPS (we sit behind a proxy that says so).
pub(crate) fn is_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"))
}

/// The `Set-Cookie` value that stores the session token in the browser.
pub(crate) fn session_cookie(token: &str, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!(
        "{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={COOKIE_MAX_AGE_SECS}{secure}"
    )
}

/// The `Set-Cookie` value that removes the session cookie.
pub(crate) fn clear_cookie(secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{secure}")
}

/// The client address used as part of the rate-limit key. The peer address of the connection
/// (needs `into_make_service_with_connect_info`), or with `trust_proxy` the last entry of
/// `X-Forwarded-For` (the one the proxy itself added; earlier ones are client-controlled).
pub(crate) fn client_ip(parts: &Parts, trust_proxy: bool) -> String {
    if trust_proxy
        && let Some(ip) = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .next_back()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        return ip.to_owned();
    }
    parts
        .extensions
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map_or_else(|| "unknown".to_owned(), |c| c.0.ip().to_string())
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn finds_the_session_cookie_among_others() {
        let mut h = HeaderMap::new();
        h.append(
            COOKIE,
            HeaderValue::from_static("a=1; moreader_session=tok; b=2"),
        );
        assert_eq!(cookie_value(&h, COOKIE_NAME).as_deref(), Some("tok"));
        assert_eq!(cookie_value(&h, "b").as_deref(), Some("2"));
        assert_eq!(cookie_value(&h, "missing"), None);
        let mut empty = HeaderMap::new();
        empty.append(COOKIE, HeaderValue::from_static("moreader_session="));
        assert_eq!(cookie_value(&empty, COOKIE_NAME), None);
    }

    #[test]
    fn bearer_header_wins_over_the_cookie() {
        let mut h = HeaderMap::new();
        h.insert(AUTHORIZATION, HeaderValue::from_static("Bearer abc"));
        h.insert(COOKIE, HeaderValue::from_static("moreader_session=zzz"));
        assert!(matches!(credential(&h), Ok(Some(Credential::Bearer(t))) if t == "abc"));
        h.insert(AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert!(credential(&h).is_err());
        h.remove(AUTHORIZATION);
        assert!(matches!(credential(&h), Ok(Some(Credential::Cookie(t))) if t == "zzz"));
    }

    #[test]
    fn cookies_are_http_only_and_secure_only_over_https() {
        let c = session_cookie("tok", false);
        assert!(c.starts_with("moreader_session=tok;"));
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Lax") && c.contains("Path=/"));
        assert!(!c.contains("Secure"));
        assert!(session_cookie("tok", true).contains("; Secure"));
        assert!(clear_cookie(false).contains("Max-Age=0"));
    }

    #[test]
    fn https_comes_from_x_forwarded_proto() {
        let mut h = HeaderMap::new();
        assert!(!is_https(&h));
        h.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert!(is_https(&h));
        h.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        assert!(!is_https(&h));
    }
}
