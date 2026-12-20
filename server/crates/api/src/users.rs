//! Admin-only user management: list, create, delete.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::users::{self, DeleteOutcome};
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
}

impl From<users::User> for UserDetail {
    fn from(u: users::User) -> Self {
        Self {
            id: u.id,
            username: u.username,
            role: u.role.into(),
            created_at: u.created_at,
        }
    }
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
    Ok(Json(all.into_iter().map(UserDetail::from).collect()))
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
    Ok((StatusCode::CREATED, Json(user.into())))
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
        DeleteOutcome::Deleted => Ok(StatusCode::NO_CONTENT),
        DeleteOutcome::NotFound => Err(ApiError::not_found("No such user.")),
        DeleteOutcome::LastAdmin => Err(ApiError::conflict(
            "last_admin",
            "The last admin cannot be deleted.",
        )),
    }
}
