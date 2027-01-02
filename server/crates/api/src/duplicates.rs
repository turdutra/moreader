//! Finding duplicates (ADR 0039, 12): admins only, and like the invite routes there is nothing
//! here for anybody else. The page merges with `POST /api/v1/works/merge` and deletes with the
//! trash; these routes change no book and no file.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::access::Access;
use db::duplicates;
use domain::duplicate::Reason;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiQuery, ErrorBody};
use crate::session::HiddenAdminUser;
use crate::state::AppState;
use crate::works::{ItemKind, SeriesRef};

const DEFAULT_LIMIT: i64 = 20;
const MAX_LIMIT: i64 = 100;
/// The most copies one "these are different" takes.
const MAX_APART: usize = 100;

/// The groups, worked out for one request at a time. An author with thousands of books takes seconds
/// of one of the few threads that answer requests, and some 50 MB: a page that is loaded again and
/// again must not take them all.
async fn found(state: &AppState, access: &Access) -> Result<duplicates::Duplicates, ApiError> {
    let _turn = state.duplicates.lock().await;
    Ok(duplicates::find(&state.db, access).await?)
}

/// Why the works of a group may be one book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateReason {
    /// Two items have the same files.
    SameFile,
    /// One ISBN or ASIN.
    SameId,
    /// Nearly the same title and an author in common.
    Similar,
}

impl From<Reason> for DuplicateReason {
    fn from(r: Reason) -> Self {
        match r {
            Reason::SameFile => Self::SameFile,
            Reason::SameId => Self::SameId,
            Reason::Similar => Self::Similar,
        }
    }
}

/// One format of a copy.
#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateItem {
    pub id: i64,
    pub library_id: i64,
    pub library: String,
    pub kind: ItemKind,
    /// The file or folder, relative to the library folder.
    pub path: String,
    /// Bytes, all files together.
    pub size: i64,
    pub duration_s: Option<f64>,
    pub pages: Option<i64>,
    /// The language of the book it belongs to.
    pub language: Option<String>,
    /// Its files are gone from the disk.
    pub missing: bool,
    /// It can be deleted with `POST /api/v1/trash`.
    pub deletable: bool,
    /// Set when another item has the very same files: equal for all of those.
    pub same_file: Option<i64>,
}

/// One of the works of a group.
#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateWork {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub authors: Vec<String>,
    pub series: Option<SeriesRef>,
    /// Comics: the volume and chapter.
    pub volume_number: Option<f64>,
    pub chapter_number: Option<f64>,
    /// The last number of a file that holds several.
    pub volume_end: Option<f64>,
    pub chapter_end: Option<f64>,
    pub published_year: Option<i64>,
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    pub cover_url: Option<String>,
    pub items: Vec<DuplicateItem>,
}

/// Works that may be one book. A single work: two of its items are the same file.
#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicateGroup {
    pub reason: DuplicateReason,
    /// One has only an ebook and another only an audiobook.
    pub formats_differ: bool,
    pub works: Vec<DuplicateWork>,
}

/// One page of groups, the surest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct DuplicatePage {
    /// How many groups there are in all.
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub groups: Vec<DuplicateGroup>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DuplicateQuery {
    /// Groups per page (default 20, at most 100).
    limit: Option<i64>,
    offset: Option<i64>,
}

/// Give works, or items that are the same file, as not one book: exactly one of the two lists,
/// with 2 to 100 ids.
#[derive(Debug, Deserialize, ToSchema)]
pub struct DifferentRequest {
    #[serde(default)]
    #[schema(required = false)]
    pub work_ids: Vec<i64>,
    #[serde(default)]
    #[schema(required = false)]
    pub item_ids: Vec<i64>,
}

/// Books that may be in the library twice.
///
/// Grouped by the same files, the same ISBN or ASIN, or nearly the same title and an author in
/// common. Worked out from the database when asked; no file is read. Works you hid, gone and
/// trashed ones are left out.
#[utoipa::path(
    get, path = "/api/v1/works/duplicates", operation_id = "list_duplicate_works",
    tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(DuplicateQuery),
    responses(
        (status = 200, body = DuplicatePage),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    admin: HiddenAdminUser,
    ApiQuery(query): ApiQuery<DuplicateQuery>,
) -> Result<Json<DuplicatePage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let offset = query.offset.unwrap_or(0).max(0);
    let found = found(&state, &admin.0.access).await?;
    let total = found.groups.len();
    let page: Vec<&duplicates::Group> = found
        .groups
        .iter()
        .skip(usize::try_from(offset).unwrap_or(usize::MAX))
        .take(usize::try_from(limit).unwrap_or(0))
        .collect();
    let ids: Vec<i64> = page.iter().flat_map(|g| g.works.iter().copied()).collect();
    let (works, authors, copies) = duplicates::details(&state.db, &ids).await?;
    let groups =
        page.iter()
            .map(|group| DuplicateGroup {
                reason: group.reason.into(),
                formats_differ: group.formats_differ,
                works: group
                    .works
                    .iter()
                    .filter_map(|id| works.iter().find(|w| w.id == *id))
                    .map(|w| DuplicateWork {
                        id: w.id,
                        title: w.title.clone(),
                        subtitle: w.subtitle.clone(),
                        authors: authors.get(&w.id).cloned().unwrap_or_default(),
                        series: w.series_id.zip(w.series_name.clone()).map(|(id, name)| {
                            SeriesRef {
                                id,
                                name,
                                index: w.series_index,
                            }
                        }),
                        volume_number: w.volume_number,
                        chapter_number: w.chapter_number,
                        volume_end: w.volume_end,
                        chapter_end: w.chapter_end,
                        published_year: w.published_year,
                        language: w.language.clone(),
                        isbn: w.isbn.clone(),
                        asin: w.asin.clone(),
                        cover_url: w.has_cover.then(|| format!("/api/v1/works/{}/cover", w.id)),
                        items: copies
                            .iter()
                            .filter(|c| c.work_id == w.id)
                            .filter_map(|c| {
                                let kind: db::ItemKind = c.kind.parse().ok()?;
                                Some(DuplicateItem {
                                    id: c.id,
                                    library_id: c.library_id,
                                    library: c.library_name.clone(),
                                    kind: kind.into(),
                                    path: c.root_path.clone(),
                                    size: c.size,
                                    duration_s: c.duration_s,
                                    pages: c.pages,
                                    language: w.language.clone(),
                                    missing: c.missing,
                                    deletable: c.allow_delete
                                        && !crate::works::is_image_folder(kind, &c.root_path),
                                    same_file: found.same_file.get(&c.id).copied(),
                                })
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect();
    Ok(Json(DuplicatePage {
        total: i64::try_from(total).unwrap_or(i64::MAX),
        limit,
        offset,
        groups,
    }))
}

/// These are not one book.
///
/// Every pair of the works (or of the items) is remembered: "Find duplicates" does not show them
/// together again, and neither "Merge duplicate books" nor a scan joins them. A merge by hand
/// still does.
#[utoipa::path(
    post, path = "/api/v1/works/duplicates/different", operation_id = "set_works_different",
    tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    request_body = DifferentRequest,
    responses(
        (status = 204, description = "Remembered"),
        (status = 400, description = "Not one list of 2 to 100 ids (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "Not an admin, or no such work or item", body = ErrorBody),
    )
)]
pub(crate) async fn different(
    State(state): State<AppState>,
    admin: HiddenAdminUser,
    ApiJson(req): ApiJson<DifferentRequest>,
) -> Result<StatusCode, ApiError> {
    let distinct = |ids: Vec<i64>| -> Vec<i64> {
        ids.into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    let (works, items) = (distinct(req.work_ids), distinct(req.item_ids));
    let count = works.len().max(items.len());
    if (!works.is_empty() && !items.is_empty()) || !(2..=MAX_APART).contains(&count) {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("Give either `work_ids` or `item_ids`, with 2 to {MAX_APART} ids."),
        ));
    }
    for &work in &works {
        crate::access::require_work(&state, &admin.0.access, work).await?;
    }
    for &item in &items {
        crate::access::require_item(&state, &admin.0.access, item).await?;
    }
    if works.is_empty() {
        duplicates::set_items_apart(&state.db, &items).await?;
    } else {
        duplicates::set_works_apart(&state.db, &works).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_request_at_a_time() {
        let state = AppState::new(db::Db::open_in_memory().await.unwrap());
        let access = Access::unrestricted(1);
        let running = state.duplicates.lock().await;
        let wait = std::time::Duration::from_millis(50);
        assert!(
            tokio::time::timeout(wait, found(&state, &access))
                .await
                .is_err(),
            "waits for its turn"
        );
        drop(running);
        assert!(found(&state, &access).await.unwrap().groups.is_empty());
    }
}
