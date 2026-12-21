//! One-time invite links (ADR 0021). An admin makes one, whoever has its link creates exactly one
//! account with the limits the admin chose.
//!
//! The code is 256 random bits (like a session token) and only its SHA-256 is stored, so it is
//! shown once, when it is made. The two public routes take it in the **body**, never in the URL,
//! so it does not end up in the logs of the server or of a proxy. An unknown, used, expired or
//! revoked code gets the same 404, and failures are rate-limited by address like logins.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use db::invites::{self, InviteAccess, RedeemOutcome, RevokeOutcome};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::{ClientIp, LoginResponse, start_session, too_many, validate_username};
use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::password::{self, Redacted};
use crate::session::HiddenAdminUser;
use crate::state::{AppState, unix_now};
use crate::token;
use crate::users::LibraryAccess;

/// The lifetimes an invite can have, in days.
const EXPIRY_DAYS: [u32; 3] = [1, 7, 30];
const DAY_SECS: i64 = 24 * 60 * 60;
/// Longer than any code the server makes: not even worth hashing.
const MAX_CODE_BYTES: usize = 128;

/// What `POST /api/v1/invites` takes. The limits are those of `PATCH /api/v1/users/{id}`; the new
/// account is always a `user`.
#[derive(Debug, Deserialize, ToSchema)]
// A misspelled limit must not silently make an unrestricted invite.
#[serde(deny_unknown_fields)]
pub struct CreateInviteRequest {
    /// 1, 7 or 30.
    pub expires_in_days: u32,
    /// Defaults to `all`.
    pub library_access: Option<LibraryAccess>,
    /// The libraries of a `some` account (ids of existing libraries). Refused without
    /// `library_access: "some"`.
    pub library_ids: Option<Vec<i64>>,
    /// The age limit, one of the ratings of `GET /api/v1/info`. Absent or null: none.
    pub max_age_rating: Option<String>,
    /// Works without an age rating stay visible under the limit. Default false with a limit.
    pub allow_unrated: Option<bool>,
}

/// A new invite. This is the only time its code is shown.
#[derive(Serialize, ToSchema)]
pub struct CreatedInvite {
    pub id: i64,
    pub code: String,
    /// `/invite/<code>`: put the server's address in front to get the link.
    pub path: String,
    /// Unix seconds.
    pub expires_at: i64,
    pub library_access: LibraryAccess,
    pub library_ids: Vec<i64>,
    pub max_age_rating: Option<String>,
    pub allow_unrated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum InviteStatus {
    Open,
    Used,
    Expired,
}

/// An invite as the admin's list shows it, without its code.
#[derive(Debug, Serialize, ToSchema)]
pub struct InviteInfo {
    pub id: i64,
    pub status: InviteStatus,
    /// The admin who made it.
    pub created_by: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub expires_at: i64,
    /// Unix seconds.
    pub used_at: Option<i64>,
    /// The account made with it, unless it was deleted.
    pub used_by: Option<String>,
    pub library_access: LibraryAccess,
    pub library_ids: Vec<i64>,
    pub max_age_rating: Option<String>,
    pub allow_unrated: bool,
}

/// What `POST /api/v1/invite/check` takes.
#[derive(Deserialize, ToSchema)]
pub struct InviteCodeRequest {
    pub code: String,
}

/// The code can be used.
#[derive(Debug, Serialize, ToSchema)]
pub struct InviteCheckResponse {
    /// Unix seconds.
    pub expires_at: i64,
}

/// What `POST /api/v1/invite/redeem` takes.
#[derive(Deserialize, ToSchema)]
// `role`, limits and the like are the invite's, never the visitor's: anything extra is refused.
#[serde(deny_unknown_fields)]
pub struct RedeemInviteRequest {
    pub code: String,
    /// Letters, digits and `. _ - @ +`, 1 to 64 characters. Unique, ignoring case.
    pub username: String,
    /// At least 8 characters.
    pub password: String,
    /// Shown in the list of sessions. Web clients may leave it out.
    pub device_name: Option<String>,
}

// Codes and passwords never appear in `Debug` output (logs, panics, `dbg!`).
impl std::fmt::Debug for CreatedInvite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedInvite")
            .field("id", &self.id)
            .field("code", &Redacted)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for InviteCodeRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InviteCodeRequest")
            .field("code", &Redacted)
            .finish()
    }
}

impl std::fmt::Debug for RedeemInviteRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedeemInviteRequest")
            .field("code", &Redacted)
            .field("username", &self.username)
            .field("password", &Redacted)
            .field("device_name", &self.device_name)
            .finish()
    }
}

fn library_access(limited: bool) -> LibraryAccess {
    if limited {
        LibraryAccess::Some
    } else {
        LibraryAccess::All
    }
}

/// The one answer for every code that cannot be used.
fn unusable() -> ApiError {
    ApiError::not_found("This invite link is not valid any more.")
}

/// The stored hash of `code`, if it could be a code at all.
fn code_hash(code: &str) -> Result<String, ApiError> {
    if code.is_empty() || code.len() > MAX_CODE_BYTES {
        return Err(unusable());
    }
    Ok(token::hash(code))
}

/// Create an invite link. The code is in this answer only: the server keeps a hash.
#[utoipa::path(
    post, path = "/api/v1/invites", operation_id = "create_invite", tag = "invites",
    security(("bearer" = []), ("cookie" = [])),
    request_body = CreateInviteRequest,
    responses(
        (status = 201, body = CreatedInvite),
        (status = 400, description = "Not 1, 7 or 30 days, an unknown age rating or library, or libraries without `some` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "Not an admin", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    admin: HiddenAdminUser,
    ApiJson(req): ApiJson<CreateInviteRequest>,
) -> Result<(StatusCode, Json<CreatedInvite>), ApiError> {
    if !EXPIRY_DAYS.contains(&req.expires_in_days) {
        return Err(ApiError::bad_request(
            "invalid_request",
            "An invite lasts 1, 7 or 30 days.",
        ));
    }
    if req.library_ids.as_ref().is_some_and(|ids| ids.len() > 1000) {
        return Err(ApiError::bad_request(
            "invalid_request",
            "At most 1000 libraries.",
        ));
    }
    let access = InviteAccess {
        limit_libraries: req.library_access == Some(LibraryAccess::Some),
        library_ids: req.library_ids.unwrap_or_default(),
        max_age_rating: req.max_age_rating,
        allow_unrated: req.allow_unrated,
    };
    let code = token::generate();
    let now = unix_now();
    let expires_at = now + i64::from(req.expires_in_days) * DAY_SECS;
    let made = invites::create(
        &state.db,
        &token::hash(&code),
        admin.0.id,
        &access,
        now,
        expires_at,
    )
    .await?;
    tracing::info!(admin = %admin.0.username, invite_id = made.id, expires_at, "an admin created an invite");
    Ok((
        StatusCode::CREATED,
        Json(CreatedInvite {
            id: made.id,
            path: format!("/invite/{code}"),
            code,
            expires_at,
            library_access: library_access(made.access.limit_libraries),
            library_ids: made.access.library_ids,
            max_age_rating: made.access.max_age_rating,
            allow_unrated: made.access.allow_unrated.unwrap_or(true),
        }),
    ))
}

/// Open, used and expired invites, newest first. Used and expired ones are deleted after 30 days.
#[utoipa::path(
    get, path = "/api/v1/invites", operation_id = "list_invites", tag = "invites",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<InviteInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    _admin: HiddenAdminUser,
) -> Result<Json<Vec<InviteInfo>>, ApiError> {
    let now = unix_now();
    let all = invites::list(&state.db).await?;
    Ok(Json(
        all.into_iter()
            .map(|i| InviteInfo {
                status: if i.used_at.is_some() {
                    InviteStatus::Used
                } else if i.expires_at <= now {
                    InviteStatus::Expired
                } else {
                    InviteStatus::Open
                },
                id: i.id,
                created_by: i.created_by_name,
                created_at: i.created_at,
                expires_at: i.expires_at,
                used_at: i.used_at,
                used_by: i.used_by_name,
                library_access: library_access(i.library_access == "some"),
                library_ids: i.library_ids,
                max_age_rating: i.max_age_rating,
                allow_unrated: i.allow_unrated,
            })
            .collect(),
    ))
}

/// Revoke an invite that has not been used.
#[utoipa::path(
    delete, path = "/api/v1/invites/{id}", operation_id = "revoke_invite", tag = "invites",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Invite id")),
    responses(
        (status = 204, description = "Revoked"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such invite, or not an admin", body = ErrorBody),
        (status = 409, description = "An account was already made with it (`invite_used`)", body = ErrorBody),
    )
)]
pub(crate) async fn revoke(
    State(state): State<AppState>,
    admin: HiddenAdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    match invites::revoke(&state.db, id).await? {
        RevokeOutcome::Revoked => {
            tracing::info!(admin = %admin.0.username, invite_id = id, "an admin revoked an invite");
            Ok(StatusCode::NO_CONTENT)
        }
        RevokeOutcome::NotFound => Err(ApiError::not_found("No such invite.")),
        RevokeOutcome::Used => Err(ApiError::conflict(
            "invite_used",
            "This invite was already used: the account exists. Delete the user if it should not.",
        )),
    }
}

/// Whether an invite code can still be used. No sign-in.
#[utoipa::path(
    post, path = "/api/v1/invite/check", operation_id = "check_invite", tag = "invites",
    request_body = InviteCodeRequest,
    responses(
        (status = 200, body = InviteCheckResponse),
        (status = 400, description = "Malformed request", body = ErrorBody),
        (status = 404, description = "Unknown, used, expired or revoked", body = ErrorBody),
        (status = 429, description = "Too many failed attempts from this address (`too_many_attempts`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn check(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(req): ApiJson<InviteCodeRequest>,
) -> Result<Json<InviteCheckResponse>, ApiError> {
    let attempt = state.auth.limiter.begin_invite(&ip).map_err(too_many)?;
    let found = match code_hash(&req.code) {
        Ok(hash) => match invites::usable_until(&state.db, &hash, unix_now()).await {
            Ok(found) => found,
            Err(e) => {
                attempt.abandon();
                return Err(e.into());
            }
        },
        Err(_) => None,
    };
    let Some(expires_at) = found else {
        attempt.failure();
        return Err(unusable());
    };
    attempt.success();
    Ok(Json(InviteCheckResponse { expires_at }))
}

/// Create an account with an invite, and sign it in as `POST /api/v1/auth/login` does. The invite
/// is used up; a refused name or password leaves it as it was. No sign-in.
#[utoipa::path(
    post, path = "/api/v1/invite/redeem", operation_id = "redeem_invite", tag = "invites",
    request_body = RedeemInviteRequest,
    responses(
        (status = 201, description = "The account was created and is signed in", body = LoginResponse,
            headers(("Set-Cookie" = String, description = "The `moreader_session` cookie"))),
        (status = 400, description = "Invalid username or password", body = ErrorBody),
        (status = 404, description = "Unknown, used, expired or revoked", body = ErrorBody),
        (status = 409, description = "The username is taken (`username_taken`)", body = ErrorBody),
        (status = 429, description = "Too many failed attempts from this address (`too_many_attempts`); see `Retry-After`", body = ErrorBody),
        (status = 503, description = "All password hashing slots are busy (`server_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn redeem(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(req): ApiJson<RedeemInviteRequest>,
) -> Result<Response, ApiError> {
    let device_name = req.device_name.clone();
    let attempt = state.auth.limiter.begin_invite(&ip).map_err(too_many)?;
    let user = match create_account(&state, req).await {
        Ok(user) => user,
        Err(e) => {
            // A bad code or a taken name counts; a typo in the form or a busy server does not.
            match e.status() {
                StatusCode::NOT_FOUND | StatusCode::CONFLICT => attempt.failure(),
                _ => attempt.abandon(),
            }
            return Err(e);
        }
    };
    attempt.success();
    tracing::info!(username = %user.username, "an account was created with an invite");
    start_session(
        &state,
        &user,
        device_name.as_deref(),
        &headers,
        StatusCode::CREATED,
    )
    .await
}

async fn create_account(
    state: &AppState,
    req: RedeemInviteRequest,
) -> Result<db::users::User, ApiError> {
    let hash = code_hash(&req.code)?;
    // Look at the code first: whatever else is wrong with the request, a dead code is a 404, and
    // no password is hashed for it.
    if invites::usable_until(&state.db, &hash, unix_now())
        .await?
        .is_none()
    {
        return Err(unusable());
    }
    let username = validate_username(&req.username)?;
    password::check_new_password(&req.password)?;
    let password_hash = state.auth.hasher.hash(req.password).await?;
    // Claims the invite and makes the account in one transaction: the check above is not trusted.
    match invites::redeem(&state.db, &hash, &username, &password_hash, unix_now()).await? {
        RedeemOutcome::Redeemed(user) => Ok(*user),
        RedeemOutcome::Unusable => Err(unusable()),
        RedeemOutcome::UsernameTaken => Err(ApiError::conflict(
            "username_taken",
            format!("The username {username:?} is already taken."),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_never_contains_a_code_or_password() {
        let secret = "s3cr3t-value";
        let shown = [
            format!(
                "{:?}",
                InviteCodeRequest {
                    code: secret.into()
                }
            ),
            format!(
                "{:?}",
                RedeemInviteRequest {
                    code: secret.into(),
                    username: "alice".into(),
                    password: secret.into(),
                    device_name: None,
                }
            ),
            format!(
                "{:?}",
                CreatedInvite {
                    id: 1,
                    code: secret.into(),
                    path: format!("/invite/{secret}"),
                    expires_at: 1,
                    library_access: LibraryAccess::All,
                    library_ids: Vec::new(),
                    max_age_rating: None,
                    allow_unrated: true,
                }
            ),
        ];
        for text in &shown {
            assert!(!text.contains(secret), "{text}");
            assert!(text.contains("<redacted>"), "{text}");
        }
    }
}
