//! What a user chose not to see: hidden works (ADR 0014: `GET/POST /api/v1/me/hidden`,
//! `DELETE /api/v1/me/hidden/{work_id}`) and unticked libraries (`GET/PUT /api/v1/me/libraries`).
//! A convenience per user, not a security boundary: see [`db::hidden`] and
//! [`db::hidden_libraries`].

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::{hidden, hidden_libraries};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::works::{WorkPage, summaries};

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListHiddenQuery {
    /// Page size, 1 to 200 (default 50).
    limit: Option<i64>,
    /// How many works to skip (default 0).
    offset: Option<i64>,
}

/// The works you hid, by title (with `hidden: true`).
#[utoipa::path(
    get, path = "/api/v1/me/hidden", operation_id = "list_hidden_works", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(ListHiddenQuery),
    responses(
        (status = 200, body = WorkPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ListHiddenQuery>,
) -> Result<Json<WorkPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "limit must be at least 1 and offset at least 0.",
        ));
    }
    let limit = limit.min(MAX_LIMIT);
    let page = hidden::list(&state.db, &user.access, limit, offset).await?;
    let items = summaries(&state, &user, page.works).await?;
    Ok(Json(WorkPage {
        total: page.total,
        limit,
        offset,
        items,
    }))
}

/// What `POST /api/v1/me/hidden` and `POST /api/v1/me/hidden/remove` take.
#[derive(Debug, Deserialize, ToSchema)]
pub struct HideRequest {
    /// The works to hide, at most 500.
    pub work_ids: Vec<i64>,
}

/// The answer of `POST /api/v1/me/hidden`.
#[derive(Debug, Serialize, ToSchema)]
pub struct HideResponse {
    /// How many were newly hidden (works you had already hidden do not count).
    pub hidden: u64,
    /// The newly hidden ones: what undoing this request would show again.
    pub work_ids: Vec<i64>,
}

/// The answer of `POST /api/v1/me/hidden/remove`.
#[derive(Debug, Serialize, ToSchema)]
pub struct ShowResponse {
    /// How many are shown again (works that were not hidden do not count).
    pub shown: u64,
}

/// Hide works for you. Every id must be a work you can see, or nothing is hidden (404).
#[utoipa::path(
    post, path = "/api/v1/me/hidden", operation_id = "hide_works", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    request_body = HideRequest,
    responses(
        (status = 200, body = HideResponse),
        (status = 400, description = "Too many works (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "A work does not exist or you cannot see it", body = ErrorBody),
    )
)]
pub(crate) async fn hide(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<HideRequest>,
) -> Result<Json<HideResponse>, ApiError> {
    if req.work_ids.len() > hidden::MAX_PER_REQUEST {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("At most {} works at a time.", hidden::MAX_PER_REQUEST),
        ));
    }
    // `db::hidden::hide` checks that every id is a visible work; the text distinguishes that
    // from a plain bad request.
    match hidden::hide(&state.db, &user.access, &req.work_ids, unix_now()).await {
        Ok(added) => Ok(Json(HideResponse {
            hidden: added.len() as u64,
            work_ids: added,
        })),
        Err(db::Error::Invalid(_)) => Err(crate::access::no_such_work()),
        Err(e) => Err(e.into()),
    }
}

/// Show works again. Every id must be a work you can see, or nothing changes (404); works that
/// are not hidden are ignored.
#[utoipa::path(
    post, path = "/api/v1/me/hidden/remove", operation_id = "unhide_works", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    request_body = HideRequest,
    responses(
        (status = 200, body = ShowResponse),
        (status = 400, description = "Too many works (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "A work does not exist or you cannot see it", body = ErrorBody),
    )
)]
pub(crate) async fn unhide_many(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<HideRequest>,
) -> Result<Json<ShowResponse>, ApiError> {
    if req.work_ids.len() > hidden::MAX_PER_REQUEST {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("At most {} works at a time.", hidden::MAX_PER_REQUEST),
        ));
    }
    match hidden::unhide_many(&state.db, &user.access, &req.work_ids, unix_now()).await {
        Ok(shown) => Ok(Json(ShowResponse { shown })),
        Err(db::Error::Invalid(_)) => Err(crate::access::no_such_work()),
        Err(e) => Err(e.into()),
    }
}

/// Show a work again.
#[utoipa::path(
    delete, path = "/api/v1/me/hidden/{work_id}", operation_id = "unhide_work", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(("work_id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "It is shown again"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "You had not hidden it", body = ErrorBody),
    )
)]
pub(crate) async fn unhide(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    if hidden::unhide(&state.db, user.id, work_id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("You have not hidden this work."))
    }
}

/// The libraries you chose not to see. (What you may see is the admin's choice: these are only
/// the ones you unticked among them.)
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MyLibraries {
    pub hidden_library_ids: Vec<i64>,
}

/// The libraries you left out of your view.
#[utoipa::path(
    get, path = "/api/v1/me/libraries", operation_id = "get_my_libraries", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = MyLibraries),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn my_libraries(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<MyLibraries>, ApiError> {
    Ok(Json(MyLibraries {
        hidden_library_ids: hidden_libraries::list(&state.db, &user.access).await?,
    }))
}

/// Choose the libraries you do not want to see (the whole list; empty shows everything). Their
/// books leave your library, series, Continue row, search, smart folders and OPDS feeds, as
/// hidden works do. This is not access control: the books still open.
#[utoipa::path(
    put, path = "/api/v1/me/libraries", operation_id = "set_my_libraries", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    request_body = MyLibraries,
    responses(
        (status = 200, body = MyLibraries),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "A library does not exist or you may not use it", body = ErrorBody),
    )
)]
pub(crate) async fn set_my_libraries(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<MyLibraries>,
) -> Result<Json<MyLibraries>, ApiError> {
    match hidden_libraries::set(&state.db, &user.access, &req.hidden_library_ids).await {
        Ok(()) => my_libraries(State(state), user).await,
        Err(db::Error::Invalid(_)) => Err(ApiError::not_found("No such library.")),
        Err(e) => Err(e.into()),
    }
}
