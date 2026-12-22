//! The checks every route that takes an id runs before it touches the id: the id must exist **and**
//! be visible to the caller (ADR 0014, [`db::access`]). A failure is a 404 with the same message
//! as for an id that does not exist, so an id the user may not see does not even confirm that it
//! exists.

use db::access::Access;

use crate::error::ApiError;
use crate::state::AppState;

pub(crate) fn no_such_work() -> ApiError {
    ApiError::not_found("No such work.")
}

pub(crate) fn no_such_item() -> ApiError {
    ApiError::not_found("No such item.")
}

pub(crate) fn no_such_file() -> ApiError {
    ApiError::not_found("No such file.")
}

pub(crate) async fn require_work(
    state: &AppState,
    access: &Access,
    work_id: i64,
) -> Result<(), ApiError> {
    if access.can_access_work(&state.db, work_id).await? {
        Ok(())
    } else {
        Err(no_such_work())
    }
}

/// [`require_work`] for the routes about the user's own reads, review and clippings: a gone work
/// they keep something on counts (ADR 0023).
pub(crate) async fn require_own_work(
    state: &AppState,
    access: &Access,
    work_id: i64,
) -> Result<(), ApiError> {
    if access.can_access_own_work(&state.db, work_id).await? {
        Ok(())
    } else {
        Err(no_such_work())
    }
}

pub(crate) async fn require_item(
    state: &AppState,
    access: &Access,
    item_id: i64,
) -> Result<(), ApiError> {
    if access.can_access_item(&state.db, item_id).await? {
        Ok(())
    } else {
        Err(no_such_item())
    }
}

pub(crate) async fn require_file(
    state: &AppState,
    access: &Access,
    file_id: i64,
) -> Result<(), ApiError> {
    if access.can_access_file(&state.db, file_id).await? {
        Ok(())
    } else {
        Err(no_such_file())
    }
}

/// A series for the user's own data: see [`Access::can_access_own_series`].
pub(crate) async fn require_own_series(
    state: &AppState,
    access: &Access,
    series_id: i64,
) -> Result<(), ApiError> {
    if access.can_access_own_series(&state.db, series_id).await? {
        Ok(())
    } else {
        Err(ApiError::not_found("No such series."))
    }
}

pub(crate) async fn require_series(
    state: &AppState,
    access: &Access,
    series_id: i64,
) -> Result<(), ApiError> {
    if access.can_access_series(&state.db, series_id).await? {
        Ok(())
    } else {
        Err(ApiError::not_found("No such series."))
    }
}
