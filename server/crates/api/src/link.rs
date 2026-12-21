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
    /// on both sides, rated or reviewed differently, matching only in part, or a failed merge).
    pub kept_apart: u64,
}

/// Merge the works that are one book in two formats: same title (accents, case, punctuation and a
/// leading article aside) and an author in common, visible to the same users. Comics, different
/// volumes and subtitles, two editions of one format with different ISBNs, what was split by hand
/// and what a user rated or reviewed differently are left alone. Reads and folders move as in a merge by hand. Safe to repeat.
/// Not while a scan runs.
#[utoipa::path(
    post, path = "/api/v1/works/link-duplicates", operation_id = "link_duplicate_works",
    tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = LinkDuplicatesResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "A scan or another merge of duplicates is running (`scan_running`)", body = ErrorBody),
    )
)]
pub(crate) async fn link_duplicates(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<LinkDuplicatesResponse>, ApiError> {
    // A scan could put a new item into a work that is being merged away.
    let Ok(no_scan) = state.scan_lock().try_lock_owned() else {
        return Err(ApiError::conflict(
            "scan_running",
            "A scan is running. Try again when it has finished.",
        ));
    };
    // In a task of its own: a client that goes away does not cut the pass (or the lock) short.
    let report = tokio::spawn(async move {
        let _no_scan = no_scan;
        db::link::link_duplicates(&state.db, state.config_dir(), unix_now()).await
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(LinkDuplicatesResponse {
        merged_works: report.merged,
        kept_apart: report.kept_apart,
    }))
}
