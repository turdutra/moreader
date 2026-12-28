//! `GET /api/v1/items/{id}`: one item with the facts about its work that a reader or player needs
//! (title, credits, cover), so a page that only has an item id can show itself.
//!
//! `GET /api/v1/items/by-fingerprint/{fingerprint}`: the item that holds a file with this content
//! fingerprint (ADR 0004), so that a client with its own copy of a book can link it (ADR 0024).

use axum::Json;
use axum::extract::State;
use db::{covers, items, works};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::session::AuthUser;
use crate::state::AppState;
use crate::works::{ContributorInfo, ItemKind};

/// An item (one format of a work) with its work's title, credits and cover.
#[derive(Debug, Serialize, ToSchema)]
pub struct ItemDetail {
    pub id: i64,
    pub work_id: i64,
    pub work_title: String,
    pub authors: Vec<ContributorInfo>,
    /// `/api/v1/works/{id}/cover` when the work has a cover.
    pub cover_url: Option<String>,
    pub library_id: i64,
    pub kind: ItemKind,
    /// Total length in seconds (audiobooks).
    pub duration_s: Option<f64>,
    /// Page count (PDF and EPUB, when known).
    pub pages: Option<i64>,
    pub files_count: i64,
    /// All of its files are gone from the disk.
    pub missing: bool,
}

/// One item with its work's title, credits and cover.
#[utoipa::path(
    get, path = "/api/v1/items/{id}", operation_id = "get_item", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    responses(
        (status = 200, body = ItemDetail),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
) -> Result<Json<ItemDetail>, ApiError> {
    let db = &state.db;
    crate::access::require_item(&state, &user.access, item_id).await?;
    detail(db, item_id).await.map(Json)
}

/// The detail of an item the caller has already been allowed to see.
async fn detail(db: &db::Db, item_id: i64) -> Result<ItemDetail, ApiError> {
    let item = items::get(db, item_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such item."))?;
    let found = works::get(db, item.work_id)
        .await?
        .ok_or_else(|| ApiError::internal("an item belongs to a work that does not exist"))?;
    let has_cover = covers::get(db, item.work_id).await?.is_some();
    Ok(ItemDetail {
        id: item.id,
        work_id: item.work_id,
        work_title: found.work.title,
        authors: found.authors.into_iter().map(Into::into).collect(),
        cover_url: has_cover.then(|| format!("/api/v1/works/{}/cover", item.work_id)),
        library_id: item.library_id,
        kind: item.kind.into(),
        duration_s: item.duration_s,
        pages: item.pages,
        files_count: items::file_count(db, item.id).await?,
        missing: item.missing_since.is_some(),
    })
}

/// A file of the library with the fingerprint that was asked for, and its item.
#[derive(Debug, Serialize, ToSchema)]
pub struct FingerprintMatch {
    pub file_id: i64,
    /// The size of the server's file in bytes (an MP3 with other tags has the same fingerprint and
    /// another size).
    pub file_size: i64,
    pub item: ItemDetail,
}

/// Longer than any fingerprint the scanner makes.
const MAX_FINGERPRINT: usize = 200;

/// The item that has a file with this content fingerprint, among those the user may see.
#[utoipa::path(
    get, path = "/api/v1/items/by-fingerprint/{fingerprint}",
    operation_id = "get_item_by_fingerprint", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("fingerprint" = String, Path, description = "Content fingerprint, `v2:...` (ADR 0004)")),
    responses(
        (status = 200, body = FingerprintMatch),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such file", body = ErrorBody),
    )
)]
pub(crate) async fn by_fingerprint(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(fingerprint): ApiPath<String>,
) -> Result<Json<FingerprintMatch>, ApiError> {
    let db = &state.db;
    let found = if fingerprint.len() <= MAX_FINGERPRINT {
        items::find_visible_by_fingerprint(db, &user.access, &fingerprint).await?
    } else {
        None
    };
    let (file_id, item_id, file_size) =
        found.ok_or_else(|| ApiError::not_found("No such file."))?;
    Ok(Json(FingerprintMatch {
        file_id,
        file_size,
        item: detail(db, item_id).await?,
    }))
}

/// The most ids one request may ask about.
const MAX_DELETED_IDS: usize = 500;

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeletedItemsRequest {
    /// Items the client has a copy of and the server answered 404 for; at most 500.
    pub item_ids: Vec<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeletedItems {
    /// Those of them that were deleted, ascending.
    pub item_ids: Vec<i64>,
}

/// Which of these items were deleted from the library?
///
/// For a client with a copy of a book that the server does not find any more. If the book was
/// deleted (ADR 0030; it is in the trash or gone for good), its reader may keep the copy. An id
/// that is not in the answer is of an item that is there, that never existed, or that you may not
/// see (any more): then the copy has to go.
#[utoipa::path(
    post, path = "/api/v1/items/deleted", operation_id = "find_deleted_items", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    request_body = DeletedItemsRequest,
    responses(
        (status = 200, body = DeletedItems),
        (status = 400, description = "More than 500 ids (`invalid_items`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
    )
)]
pub(crate) async fn deleted(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<DeletedItemsRequest>,
) -> Result<Json<DeletedItems>, ApiError> {
    if req.item_ids.len() > MAX_DELETED_IDS {
        return Err(ApiError::bad_request(
            "invalid_items",
            format!("Ask about at most {MAX_DELETED_IDS} items."),
        ));
    }
    Ok(Json(DeletedItems {
        item_ids: items::deleted_among(&state.db, &user.access, &req.item_ids).await?,
    }))
}
