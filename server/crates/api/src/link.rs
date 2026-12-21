//! The admin's "merge duplicates" action: the pass that links the formats of a book by title and
//! author (`db::link`), which also runs once by itself after the upgrade that added it.

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;

use crate::error::{ApiError, ErrorBody};
use crate::session::AdminUser;
use crate::state::{AppState, unix_now};

/// What merging the duplicates did.
#[derive(Debug, Serialize, ToSchema)]
pub struct LinkDuplicatesResponse {
    /// Works that were merged into another one.
    pub merged_works: u64,
    /// Groups of look-alike works that were left as they are (split by a person, edited by hand
    /// on both sides, reviewed differently, or matching only in part).
    pub kept_apart: u64,
}

/// Merge the works that are one book in two formats: same title (accents, case, punctuation and a
/// leading article aside) and an author in common, visible to the same users. Comics, different
/// volumes and subtitles, and what was split by hand are left alone. Ratings, reviews, reads and
/// folders move as in a merge by hand. Safe to repeat.
#[utoipa::path(
    post, path = "/api/v1/works/link-duplicates", operation_id = "link_duplicate_works",
    tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = LinkDuplicatesResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
    )
)]
pub(crate) async fn link_duplicates(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<LinkDuplicatesResponse>, ApiError> {
    let report = db::link::link_duplicates(&state.db, state.config_dir(), unix_now()).await?;
    Ok(Json(LinkDuplicatesResponse {
        merged_works: report.merged,
        kept_apart: report.kept_apart,
    }))
}
