//! Ratings, reviews and reads of the signed-in user (ADR 0006: they belong to the work, so the
//! ebook and the audiobook share them).
//!
//! A user only ever reads and writes their own rows: reviews are private. Deleting keeps a
//! tombstone for sync.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::reads::{self, NewRead, ReadPatch};
use db::reviews::{self, NewReview};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

/// Where a user is with a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReadStatus {
    /// On the want-to-read list (no dates).
    Want,
    /// In progress (`started_on` may be set, there is no end date).
    Reading,
    /// Finished on `finished_on` (set unless the date is unknown).
    Finished,
    /// Dropped; `finished_on` is the day it was dropped, if known.
    Abandoned,
}

impl From<reads::ReadStatus> for ReadStatus {
    fn from(s: reads::ReadStatus) -> Self {
        match s {
            reads::ReadStatus::Want => Self::Want,
            reads::ReadStatus::Reading => Self::Reading,
            reads::ReadStatus::Finished => Self::Finished,
            reads::ReadStatus::Abandoned => Self::Abandoned,
        }
    }
}

impl From<ReadStatus> for reads::ReadStatus {
    fn from(s: ReadStatus) -> Self {
        match s {
            ReadStatus::Want => Self::Want,
            ReadStatus::Reading => Self::Reading,
            ReadStatus::Finished => Self::Finished,
            ReadStatus::Abandoned => Self::Abandoned,
        }
    }
}

/// How much of a read's date is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DatePrecision {
    /// The dates are the ones given.
    Day,
    /// Only the month: `finished_on` is its first day.
    Month,
    /// Finished, no date at all (both dates are null).
    Unknown,
}

impl From<reads::DatePrecision> for DatePrecision {
    fn from(p: reads::DatePrecision) -> Self {
        match p {
            reads::DatePrecision::Day => Self::Day,
            reads::DatePrecision::Month => Self::Month,
            reads::DatePrecision::Unknown => Self::Unknown,
        }
    }
}

impl From<DatePrecision> for reads::DatePrecision {
    fn from(p: DatePrecision) -> Self {
        match p {
            DatePrecision::Day => Self::Day,
            DatePrecision::Month => Self::Month,
            DatePrecision::Unknown => Self::Unknown,
        }
    }
}

/// What a read was done with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReadFormat {
    Ebook,
    Audiobook,
}

impl From<reads::ReadFormat> for ReadFormat {
    fn from(f: reads::ReadFormat) -> Self {
        match f {
            reads::ReadFormat::Ebook => Self::Ebook,
            reads::ReadFormat::Audiobook => Self::Audiobook,
        }
    }
}

impl From<ReadFormat> for reads::ReadFormat {
    fn from(f: ReadFormat) -> Self {
        match f {
            ReadFormat::Ebook => Self::Ebook,
            ReadFormat::Audiobook => Self::Audiobook,
        }
    }
}

/// The signed-in user's review of a work.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewInfo {
    pub work_id: i64,
    /// 1 to 10 (half stars: 7 is 3.5 stars), or null for a review that is only text.
    pub rating_half_stars: Option<i64>,
    /// Plain text (show it as text, never as HTML). May be empty.
    pub body: String,
    /// Always true: reviews are private. Kept so that older clients can read the answer.
    pub private: bool,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub updated_at: i64,
}

impl From<reviews::Review> for ReviewInfo {
    fn from(r: reviews::Review) -> Self {
        Self {
            work_id: r.work_id,
            rating_half_stars: r.rating_half_stars,
            body: r.body,
            private: true,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

/// The new content of a review. It replaces the whole review: send everything you want to keep.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewRequest {
    /// 1 to 10 (half stars), or null. A review needs a rating or some text.
    pub rating_half_stars: Option<i64>,
    /// Plain text, at most 20000 characters. Default empty.
    #[serde(default)]
    pub body: String,
    /// Ignored (reviews are always private). Accepted so that older clients can still send it.
    #[serde(default)]
    #[allow(dead_code)]
    pub private: bool,
}

/// One time the signed-in user read, wants to read or dropped a work.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadInfo {
    pub id: i64,
    pub work_id: i64,
    pub status: ReadStatus,
    /// `YYYY-MM-DD`.
    pub started_on: Option<String>,
    /// `YYYY-MM-DD`. Set when `status` is `finished`, unless `date_precision` is `unknown`.
    pub finished_on: Option<String>,
    /// Always sent; absent from older servers (means `day`).
    #[schema(required = false)]
    pub date_precision: DatePrecision,
    /// What it was read or listened to with. Null: not said.
    pub format_hint: Option<ReadFormat>,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub updated_at: i64,
}

impl From<reads::Read> for ReadInfo {
    fn from(r: reads::Read) -> Self {
        Self {
            id: r.id,
            work_id: r.work_id,
            status: r.status.into(),
            started_on: r.started_on,
            finished_on: r.finished_on,
            date_precision: r.date_precision.into(),
            format_hint: r.format_hint.map(Into::into),
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

/// A new read.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateReadRequest {
    pub status: ReadStatus,
    /// `YYYY-MM-DD`, a real day. Not for `want`.
    pub started_on: Option<String>,
    /// `YYYY-MM-DD`, not before `started_on`. Not for `want` or `reading`. For `finished`, left
    /// out means today (UTC): send your own date.
    pub finished_on: Option<String>,
    pub format_hint: Option<ReadFormat>,
}

/// A change to a read. Fields left out stay as they are; null clears a date or the hint.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateReadRequest {
    pub status: Option<ReadStatus>,
    /// Changing the status to `want` or `reading` drops the dates that status cannot have,
    /// and `finished` without a `finished_on` sets today (UTC).
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>)]
    pub started_on: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>)]
    pub finished_on: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<ReadFormat>)]
    pub format_hint: Option<Option<ReadFormat>>,
    /// Left out: stays, unless the status or `finished_on` changes (then `day`). `month` keeps
    /// only the month of `finished_on` (stored as its first day); `day` makes a month read an
    /// exact one, also when the day sent is the stored one; `unknown` drops both dates of a
    /// finished read.
    pub date_precision: Option<DatePrecision>,
}

/// Tells "field absent" (`None`) from "field is null" (`Some(None)`).
pub(crate) fn double_option<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// The work must exist and be visible to the user (ADR 0014), or be a gone one they keep
/// something on (ADR 0023); otherwise 404.
async fn require_work(
    state: &AppState,
    access: &db::access::Access,
    id: i64,
) -> Result<(), ApiError> {
    crate::access::require_own_work(state, access, id).await
}

/// One of the user's reads, whose work must still be visible to them (or gone).
async fn require_read(
    state: &AppState,
    access: &db::access::Access,
    id: i64,
) -> Result<(), ApiError> {
    let read = reads::get(&state.db, access.user_id, id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such read."))?;
    if access.can_access_own_work(&state.db, read.work_id).await? {
        Ok(())
    } else {
        Err(ApiError::not_found("No such read."))
    }
}

/// Your review of a work, or `null` if you have not reviewed it. (Not a 404: every work page
/// asks, and a 404 would show up as an error in the browser console.)
#[utoipa::path(
    get, path = "/api/v1/works/{id}/review", operation_id = "get_my_review", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, description = "Your review, or null if you have none", body = Option<ReviewInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn get_review(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<Json<Option<ReviewInfo>>, ApiError> {
    require_work(&state, &user.access, work_id).await?;
    Ok(Json(
        reviews::get(&state.db, user.id, work_id)
            .await?
            .map(Into::into),
    ))
}

/// Write your review of a work (creates it or replaces it).
#[utoipa::path(
    put, path = "/api/v1/works/{id}/review", operation_id = "put_my_review", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    request_body = ReviewRequest,
    responses(
        (status = 200, body = ReviewInfo),
        (status = 400, description = "Rating out of range, text too long, or neither a rating nor text", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn put_review(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiJson(req): ApiJson<ReviewRequest>,
) -> Result<Json<ReviewInfo>, ApiError> {
    let new = NewReview {
        rating_half_stars: req.rating_half_stars,
        body: req.body,
    };
    reviews::normalize(&new)?; // a bad review is a 400 even for a work that does not exist
    require_work(&state, &user.access, work_id).await?;
    let review = reviews::upsert(&state.db, user.id, work_id, &new, unix_now()).await?;
    Ok(Json(review.into()))
}

/// Delete your review of a work.
#[utoipa::path(
    delete, path = "/api/v1/works/{id}/review", operation_id = "delete_my_review", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "You have no review of it", body = ErrorBody),
    )
)]
pub(crate) async fn delete_review(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    require_work(&state, &user.access, work_id).await?;
    if reviews::delete(&state.db, user.id, work_id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "no_review",
            "You have not reviewed this book.",
        ))
    }
}

/// Your reads of a work, newest first.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/reads", operation_id = "list_work_reads", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = Vec<ReadInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn list_reads(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<Json<Vec<ReadInfo>>, ApiError> {
    require_work(&state, &user.access, work_id).await?;
    let list = reads::for_work(&state.db, user.id, work_id).await?;
    Ok(Json(list.into_iter().map(Into::into).collect()))
}

/// Start, finish or plan a read of a work. A re-read is a new read; you can have only one
/// `want` or `reading` read per work at a time.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/reads", operation_id = "create_read", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    request_body = CreateReadRequest,
    responses(
        (status = 201, body = ReadInfo),
        (status = 400, description = "A date that is not `YYYY-MM-DD`, an end before the start, or dates the status cannot have", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
        (status = 409, description = "You already have an open read of it (`open_read_exists`)", body = ErrorBody),
    )
)]
pub(crate) async fn create_read(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiJson(req): ApiJson<CreateReadRequest>,
) -> Result<(StatusCode, Json<ReadInfo>), ApiError> {
    let new = NewRead {
        status: req.status.into(),
        started_on: req.started_on,
        finished_on: req.finished_on,
        format_hint: req.format_hint.map(Into::into),
    };
    require_work(&state, &user.access, work_id).await?;
    let read = reads::insert(&state.db, user.id, work_id, &new, unix_now())
        .await
        .map_err(open_read_conflict)?;
    Ok((StatusCode::CREATED, Json(read.into())))
}

fn open_read_conflict(e: db::Error) -> ApiError {
    match e {
        db::Error::Conflict => ApiError::conflict(
            "open_read_exists",
            "You already have this book on your list or in progress. Finish or remove that first.",
        ),
        other => other.into(),
    }
}

/// Change one of your reads.
#[utoipa::path(
    patch, path = "/api/v1/reads/{id}", operation_id = "update_read", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Read id")),
    request_body = UpdateReadRequest,
    responses(
        (status = 200, body = ReadInfo),
        (status = 400, description = "Invalid dates or status", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such read of yours", body = ErrorBody),
        (status = 409, description = "It would be a second open read of the work (`open_read_exists`)", body = ErrorBody),
    )
)]
pub(crate) async fn update_read(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<UpdateReadRequest>,
) -> Result<Json<ReadInfo>, ApiError> {
    require_read(&state, &user.access, id).await?;
    let patch = ReadPatch {
        status: req.status.map(Into::into),
        started_on: req.started_on,
        finished_on: req.finished_on,
        format_hint: req.format_hint.map(|h| h.map(Into::into)),
        date_precision: req.date_precision.map(Into::into),
    };
    reads::update(&state.db, user.id, id, &patch, unix_now())
        .await
        .map_err(open_read_conflict)?
        .map(|r| Json(r.into()))
        .ok_or_else(|| ApiError::not_found("No such read."))
}

/// Delete one of your reads.
#[utoipa::path(
    delete, path = "/api/v1/reads/{id}", operation_id = "delete_read", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Read id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such read of yours", body = ErrorBody),
    )
)]
pub(crate) async fn delete_read(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    require_read(&state, &user.access, id).await?;
    if reads::delete(&state.db, user.id, id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("No such read."))
    }
}
