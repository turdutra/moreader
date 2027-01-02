//! Admin-only user management: list, create, delete, what a user may see (ADR 0014), and reacting
//! to a forgotten password or a lost device (ADR 0019).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::users::{self, DeleteOutcome, UpdateOutcome, UserPatch};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::{Role, validate_username};
use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::password::{self, Redacted};
use crate::session::AdminUser;
use crate::state::AppState;

/// A user as admins see them.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserDetail {
    pub id: i64,
    pub username: String,
    pub role: Role,
    /// Unix seconds.
    pub created_at: i64,
    /// `all`: every library. `some`: only `library_ids`. Admins always see everything.
    pub library_access: LibraryAccess,
    /// The libraries a `some` user may use (kept when switching back to `all`).
    pub library_ids: Vec<i64>,
    /// The highest age rating the user may see (`Everyone`, `Teen`, `Mature 17+`, ... see
    /// `GET /api/v1/info`), or null for no limit.
    pub max_age_rating: Option<String>,
    /// Works with no (or an unknown) age rating stay visible while a limit is set.
    pub allow_unrated: bool,
    /// May identify books (ADR 0022): search the metadata providers and apply a result to a
    /// book they can see. On by default. Admins may whatever this says.
    pub can_identify: bool,
}

/// Which libraries a user may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LibraryAccess {
    All,
    Some,
}

impl UserDetail {
    pub(crate) fn new(u: users::User, library_ids: Vec<i64>) -> Self {
        Self {
            id: u.id,
            username: u.username,
            role: u.role.into(),
            created_at: u.created_at,
            library_access: if u.library_access == "some" {
                LibraryAccess::Some
            } else {
                LibraryAccess::All
            },
            library_ids,
            max_age_rating: u.max_age_rating,
            allow_unrated: u.allow_unrated,
            can_identify: u.can_identify,
        }
    }
}

/// What `PATCH /api/v1/users/{id}` takes: every field is optional and absent ones stay.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUserRequest {
    pub role: Option<Role>,
    /// `all` or `some`. Takes effect on the user's next request.
    pub library_access: Option<LibraryAccess>,
    /// Replaces the user's list of libraries (ids of existing libraries).
    pub library_ids: Option<Vec<i64>>,
    /// The age limit; `null` removes it. One of the ratings listed by `GET /api/v1/info`
    /// (`age_ratings`); case, spaces and common spellings (`18+`, `Mature (17+)`, `R18 +`) are
    /// accepted and stored as the name on the scale.
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<String>)]
    pub max_age_rating: Option<Option<String>>,
    /// Whether works with no age rating (none, or `Unknown` / `Rating Pending`) stay visible
    /// while a limit is set. Works whose rating text cannot be read are never visible under a
    /// limit. When this request sets a limit on a user who had none and `allow_unrated` is not
    /// given, it is turned **off**; a value that is given always wins, and changing a limit that
    /// exists keeps the current value.
    pub allow_unrated: Option<bool>,
    /// Whether the user may identify books (ADR 0022). Takes effect on their next request.
    pub can_identify: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateUserRequest {
    /// Letters, digits and `. _ - @ +`, 1 to 64 characters. Unique, ignoring case.
    pub username: String,
    /// At least 8 characters.
    pub password: String,
    /// Defaults to `user`.
    pub role: Option<Role>,
}

impl std::fmt::Debug for CreateUserRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateUserRequest")
            .field("username", &self.username)
            .field("password", &Redacted)
            .field("role", &self.role)
            .finish()
    }
}

/// What `POST /api/v1/users/{id}/password` takes.
#[derive(Deserialize, ToSchema)]
pub struct ResetPasswordRequest {
    /// The new password, at least 8 characters.
    pub password: String,
    /// Also revoke the user's app passwords (OPDS, KOReader). Default false.
    #[serde(default)]
    pub revoke_app_passwords: bool,
}

impl std::fmt::Debug for ResetPasswordRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResetPasswordRequest")
            .field("password", &Redacted)
            .field("revoke_app_passwords", &self.revoke_app_passwords)
            .finish()
    }
}

/// What `POST /api/v1/users/{id}/sign-out` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SignOutRequest {
    /// Also revoke the user's app passwords (OPDS, KOReader). Default false.
    #[serde(default)]
    pub revoke_app_passwords: bool,
}

/// What a password reset or a sign-out removed.
#[derive(Debug, Serialize, ToSchema)]
pub struct SignedOut {
    /// Sessions signed out.
    pub sessions: u64,
    /// App passwords revoked.
    pub app_passwords: u64,
}

impl From<users::Revoked> for SignedOut {
    fn from(r: users::Revoked) -> Self {
        Self {
            sessions: r.sessions,
            app_passwords: r.app_passwords,
        }
    }
}

/// All users.
#[utoipa::path(
    get, path = "/api/v1/users", tag = "users",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<UserDetail>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<UserDetail>>, ApiError> {
    let all = users::list(&state.db).await?;
    let mut libraries = db::access::all_user_library_ids(&state.db).await?;
    Ok(Json(
        all.into_iter()
            .map(|u| {
                let ids = libraries.remove(&u.id).unwrap_or_default();
                UserDetail::new(u, ids)
            })
            .collect(),
    ))
}

/// Create a user.
#[utoipa::path(
    post, path = "/api/v1/users", tag = "users",
    security(("bearer" = []), ("cookie" = [])),
    request_body = CreateUserRequest,
    responses(
        (status = 201, body = UserDetail),
        (status = 400, description = "Invalid username or password", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "The username is taken (`username_taken`)", body = ErrorBody),
        (status = 503, description = "All password hashing slots are busy (`server_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiJson(req): ApiJson<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserDetail>), ApiError> {
    let username = validate_username(&req.username)?;
    password::check_new_password(&req.password)?;
    let hash = state.auth.hasher.hash(req.password).await?;
    let role = req.role.unwrap_or(Role::User).into();
    let user = users::create(&state.db, &username, &hash, role)
        .await
        .map_err(|e| match e {
            db::Error::Conflict => ApiError::conflict(
                "username_taken",
                format!("The username {username:?} is already taken."),
            ),
            other => other.into(),
        })?;
    Ok((StatusCode::CREATED, Json(UserDetail::new(user, Vec::new()))))
}

/// Delete a user and sign out all their devices. You cannot delete yourself or the last admin.
#[utoipa::path(
    delete, path = "/api/v1/users/{id}", tag = "users",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "User id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such user", body = ErrorBody),
        (status = 409, description = "It is you (`cannot_delete_self`) or the last admin (`last_admin`)", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    if id == admin.id {
        return Err(ApiError::conflict(
            "cannot_delete_self",
            "You cannot delete your own account.",
        ));
    }
    match users::delete(&state.db, id).await? {
        DeleteOutcome::Deleted => {
            crate::fonts::remove_of_user(state.config_dir(), id).await;
            Ok(StatusCode::NO_CONTENT)
        }
        DeleteOutcome::NotFound => Err(ApiError::not_found("No such user.")),
        DeleteOutcome::LastAdmin => Err(ApiError::conflict(
            "last_admin",
            "The last admin cannot be deleted.",
        )),
    }
}

/// Change a user's role, what they may see (libraries and age rating, ADR 0014) and whether they
/// may identify books (ADR 0022). It applies from the user's next request. The last admin cannot be demoted.
#[utoipa::path(
    patch, path = "/api/v1/users/{id}", operation_id = "update_user", tag = "users",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "User id")),
    request_body = UpdateUserRequest,
    responses(
        (status = 200, body = UserDetail),
        (status = 400, description = "Unknown age rating, a library that does not exist or too many ids (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such user", body = ErrorBody),
        (status = 409, description = "It would leave no admin (`last_admin`)", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<UpdateUserRequest>,
) -> Result<Json<UserDetail>, ApiError> {
    if req.library_ids.as_ref().is_some_and(|ids| ids.len() > 1000) {
        return Err(ApiError::bad_request(
            "invalid_request",
            "At most 1000 libraries.",
        ));
    }
    let patch = UserPatch {
        role: req.role.map(Into::into),
        limit_libraries: req.library_access.map(|a| a == LibraryAccess::Some),
        library_ids: req.library_ids,
        max_age_rating: req.max_age_rating,
        allow_unrated: req.allow_unrated,
        can_identify: req.can_identify,
    };
    match users::update(&state.db, id, &patch).await? {
        UpdateOutcome::Updated(user) => {
            let ids = db::access::user_library_ids(&state.db, user.id).await?;
            Ok(Json(UserDetail::new(*user, ids)))
        }
        UpdateOutcome::NotFound => Err(ApiError::not_found("No such user.")),
        UpdateOutcome::LastAdmin => Err(ApiError::conflict(
            "last_admin",
            "The last admin cannot be demoted.",
        )),
    }
}

/// Set a new password for another user, for one who forgot theirs. All their sessions are signed
/// out; their app passwords only if asked. Your own password is changed with
/// `PUT /api/v1/auth/password`.
#[utoipa::path(
    post, path = "/api/v1/users/{id}/password", operation_id = "reset_user_password", tag = "users",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "User id")),
    request_body = ResetPasswordRequest,
    responses(
        (status = 200, description = "The password was set", body = SignedOut),
        (status = 400, description = "The password is too short or too long", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such user", body = ErrorBody),
        (status = 409, description = "It is you (`cannot_reset_self`)", body = ErrorBody),
        (status = 503, description = "All password hashing slots are busy (`server_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn reset_password(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<ResetPasswordRequest>,
) -> Result<Json<SignedOut>, ApiError> {
    if id == admin.id {
        return Err(ApiError::conflict(
            "cannot_reset_self",
            "Change your own password in Settings, with your current password.",
        ));
    }
    password::check_new_password(&req.password)?;
    let hash = state.auth.hasher.hash(req.password).await?;
    let revoked = users::reset_password(&state.db, id, &hash, req.revoke_app_passwords)
        .await?
        .ok_or_else(|| ApiError::not_found("No such user."))?;
    tracing::info!(
        admin = %admin.username,
        admin_id = admin.id,
        user_id = id,
        sessions = revoked.sessions,
        app_passwords = revoked.app_passwords,
        "an admin reset a user's password"
    );
    Ok(Json(revoked.into()))
}

/// Sign another user out on all their devices (a lost phone). Their app passwords are revoked too
/// if asked. For your own devices there is `DELETE /api/v1/auth/devices`.
#[utoipa::path(
    post, path = "/api/v1/users/{id}/sign-out", operation_id = "sign_out_user", tag = "users",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "User id")),
    request_body = SignOutRequest,
    responses(
        (status = 200, description = "Signed out", body = SignedOut),
        (status = 400, description = "Malformed request", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such user", body = ErrorBody),
        (status = 409, description = "It is you (`cannot_sign_out_self`)", body = ErrorBody),
    )
)]
pub(crate) async fn sign_out(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<SignOutRequest>,
) -> Result<Json<SignedOut>, ApiError> {
    if id == admin.id {
        return Err(ApiError::conflict(
            "cannot_sign_out_self",
            "Sign out your own devices in Settings.",
        ));
    }
    let revoked = users::sign_out(&state.db, id, req.revoke_app_passwords)
        .await?
        .ok_or_else(|| ApiError::not_found("No such user."))?;
    tracing::info!(
        admin = %admin.username,
        admin_id = admin.id,
        user_id = id,
        sessions = revoked.sessions,
        app_passwords = revoked.app_passwords,
        "an admin signed a user out"
    );
    Ok(Json(revoked.into()))
}
