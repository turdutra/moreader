//! Similar books and recommendations (ADR 0027).

use axum::Json;
use axum::extract::State;
use axum::response::Response;
use serde::Serialize;
use utoipa::ToSchema;

use crate::access;
use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::session::AuthUser;
use crate::state::AppState;
use crate::works::WorkSummary;

/// Whether a list is still being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SimilarStatus {
    Ready,
    /// A list is being fetched: `items` holds what is known already. A client may ask again once
    /// after some seconds.
    Pending,
}

/// Where the similar books come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SimilarSource {
    Hardcover,
    Library,
}

/// A book that is not in the library (as this user sees it).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExternalBook {
    /// Hardcover's book id.
    pub id: i64,
    pub title: String,
    pub authors: Vec<String>,
    pub published_year: Option<i64>,
    /// Plain text, at most 4,000 characters, or null.
    pub description: Option<String>,
    /// A path on this server, or null.
    pub cover_url: Option<String>,
    /// The book's page on hardcover.app.
    pub url: String,
}

/// A liked book behind a recommendation.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Because {
    pub work_id: i64,
    pub title: String,
}

/// One suggestion: exactly one of `work` and `external` is set.
#[derive(Debug, Serialize, ToSchema)]
pub struct SimilarBook {
    pub work: Option<WorkSummary>,
    pub external: Option<ExternalBook>,
    /// At most 2, strongest first; empty in `/similar`.
    pub because: Vec<Because>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SimilarBooks {
    pub status: SimilarStatus,
    pub source: SimilarSource,
    /// In the order to show them.
    pub items: Vec<SimilarBook>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Recommendations {
    pub status: SimilarStatus,
    /// In the order to show them.
    pub items: Vec<SimilarBook>,
}

/// Books like this one: those of your library first, then others. At most 20, of which at most
/// 10 from the library.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/similar", operation_id = "get_similar_books", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = SimilarBooks),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn similar(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<SimilarBooks>, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    Ok(Json(SimilarBooks {
        status: SimilarStatus::Ready,
        source: SimilarSource::Library,
        items: Vec::new(),
    }))
}

/// Suggestions from the books you rated 4 stars or more. At most 20, of which at most 10 from
/// the library.
#[utoipa::path(
    get, path = "/api/v1/me/recommendations", operation_id = "get_recommendations", tag = "me",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Recommendations),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn recommendations(
    State(_state): State<AppState>,
    _user: AuthUser,
) -> Result<Json<Recommendations>, ApiError> {
    Ok(Json(Recommendations {
        status: SimilarStatus::Ready,
        items: Vec::new(),
    }))
}

/// The cover of a suggested book that is not in the library, fetched and cached by the server.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/similar/{book_id}/cover", operation_id = "get_similar_cover", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(
        ("id" = i64, Path, description = "Work id"),
        ("book_id" = i64, Path, description = "Hardcover book id from the work's similar books"),
    ),
    responses(
        (status = 200, description = "The image", content_type = "image/*", body = crate::files::Binary),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work, or the book is not in its stored list, has no cover or it cannot be fetched (`no_cover`)", body = ErrorBody),
        (status = 429, description = "Too many covers fetched (`rate_limited`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn cover(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((id, _book_id)): ApiPath<(i64, i64)>,
) -> Result<Response, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    Err(no_cover())
}

fn no_cover() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::NOT_FOUND,
        "no_cover",
        "This book has no cover.",
    )
}
