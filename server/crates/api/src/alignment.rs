//! "Follow the voice" of one book (ADR 0040, level 2): the admin's job that lays the text over
//! the audiobook.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::session::AdminUser;
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlignmentState {
    /// Nothing was made, or what was made is stale (`reason` is `stale`).
    None,
    Queued,
    Running,
    /// In use.
    Done,
    /// Too few sentences matched: not used until it is accepted.
    Doubtful,
    Failed,
}

/// Where "follow the voice" stands for one book.
#[derive(Debug, Serialize, ToSchema)]
pub struct AlignmentStatus {
    pub state: AlignmentState,
    /// 0 to 1 while running.
    #[schema(required = true)]
    pub progress: Option<f64>,
    /// The share of the sentences that were found in the audio, 0 to 1.
    #[schema(required = true)]
    pub matched: Option<f64>,
    /// The language of the book (`en`, `pt`).
    #[schema(required = true)]
    pub language: Option<String>,
    pub model_installed: bool,
    /// False: nothing can be done for this book, `reason` says why.
    pub possible: bool,
    /// `no_pair`, `language` (not possible), or `stale` (a file changed since it was made).
    #[schema(required = true)]
    pub reason: Option<String>,
    /// Why the last job failed.
    #[schema(required = true)]
    pub error: Option<String>,
    /// Unix seconds.
    #[schema(required = true)]
    pub made_at: Option<i64>,
}

/// Where the alignment of a book stands.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/alignment", operation_id = "alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = AlignmentStatus),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin, or no such work", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<Json<AlignmentStatus>, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    Ok(Json(AlignmentStatus {
        state: AlignmentState::None,
        progress: None,
        matched: None,
        language: None,
        model_installed: false,
        possible: false,
        reason: Some("no_pair".to_owned()),
        error: None,
        made_at: None,
    }))
}

/// Start the alignment of a book, or do it again.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/alignment", operation_id = "start_alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 202, description = "Queued"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin, or no such work", body = ErrorBody),
        (status = 409, description = "The voice model is not installed (`no_model`), or nothing can be done (`no_pair`, `language`)", body = ErrorBody),
    )
)]
pub(crate) async fn start(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    Err(ApiError::new(
        StatusCode::CONFLICT,
        "no_pair",
        "This book has no ebook and audiobook that can be aligned.",
    ))
}

/// Use a doubtful alignment all the same.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/alignment/accept", operation_id = "accept_alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "In use"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin, or no such work", body = ErrorBody),
        (status = 409, description = "There is no doubtful alignment (`not_doubtful`)", body = ErrorBody),
    )
)]
pub(crate) async fn accept(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    Err(ApiError::new(
        StatusCode::CONFLICT,
        "not_doubtful",
        "There is no doubtful alignment to accept.",
    ))
}

/// Stop the job, or remove its result: the chapters alone keep the two formats in step again.
#[utoipa::path(
    delete, path = "/api/v1/works/{id}/alignment", operation_id = "remove_alignment", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "Stopped or removed"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin, or no such work", body = ErrorBody),
    )
)]
pub(crate) async fn remove(
    State(state): State<AppState>,
    user: AdminUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
