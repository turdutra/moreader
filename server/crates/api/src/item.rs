//! `GET /api/v1/items/{id}`: one item with the facts about its work that a reader or player needs
//! (title, credits, cover), so a page that only has an item id can show itself.

use axum::Json;
use axum::extract::State;
use db::{covers, items, works};
use serde::Serialize;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiPath, ErrorBody};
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
    let item = items::get(db, item_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such item."))?;
    let found = works::get(db, item.work_id)
        .await?
        .ok_or_else(|| ApiError::internal("an item belongs to a work that does not exist"))?;
    let has_cover = covers::get(db, item.work_id).await?.is_some();
    Ok(Json(ItemDetail {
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
    }))
}
