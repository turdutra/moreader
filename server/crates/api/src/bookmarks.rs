//! Comic page bookmarks (ADR 0014): `GET/POST /api/v1/items/{id}/bookmarks` and
//! `PATCH/DELETE /api/v1/bookmarks/{id}`. They are rows of `annotations` with `kind = bookmark`
//! (PLAN.md F11), private to the user, and carry the comic locator
//! `{"type":"comic","page":n,"pages":count}` (page 1-based, like the progress locator), which the
//! server checks against the real page count of the comic.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::annotations::{self, Annotation, AnnotationPatch, NewBookmark};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

const MAX_NOTE_CHARS: usize = 2000;
const MAX_COLOR_CHARS: usize = 32;

/// A bookmark.
#[derive(Debug, Serialize, ToSchema)]
pub struct BookmarkInfo {
    /// A UUID (chosen by the client when it creates it offline).
    pub id: String,
    pub item_id: i64,
    /// `bookmark` (`highlight` and `note` are for EPUBs, later).
    pub kind: String,
    /// `{"type":"comic","page":n,"pages":count}`; `page` is 1-based.
    #[schema(value_type = Object)]
    pub locator: Value,
    /// The page of a comic bookmark (the same as `locator.page`).
    pub page: Option<i64>,
    pub color: Option<String>,
    pub note: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub updated_at: i64,
}

impl From<Annotation> for BookmarkInfo {
    fn from(a: Annotation) -> Self {
        let locator: Value = serde_json::from_str(&a.locator_json).unwrap_or(Value::Null);
        Self {
            page: locator.get("page").and_then(Value::as_i64),
            id: a.id,
            item_id: a.item_id,
            kind: a.kind,
            locator,
            color: a.color,
            note: a.note,
            created_at: a.created_at,
            updated_at: a.updated_at,
        }
    }
}

/// What `POST /api/v1/items/{id}/bookmarks` takes: the page, as `page` or as a comic `locator`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBookmarkRequest {
    /// A UUID (8 to 64 letters, digits and dashes). Without one the server makes it. Sending the
    /// same id again is harmless (a retry).
    pub id: Option<String>,
    /// The page, 1 to the number of pages. Give this or `locator`.
    pub page: Option<i64>,
    /// `{"type":"comic","page":n,"pages":count}`. The server stores its own `pages` (the real
    /// count of the comic) and refuses a `page` past the end.
    #[schema(value_type = Option<Object>)]
    pub locator: Option<Value>,
    /// Up to 2000 characters.
    pub note: Option<String>,
    /// Up to 32 characters, e.g. `yellow`.
    pub color: Option<String>,
}

/// What `PATCH /api/v1/bookmarks/{id}` takes. A field that is absent stays; `null` clears it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateBookmarkRequest {
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<String>)]
    pub color: Option<Option<String>>,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::bad_request("invalid_request", message)
}

fn clean_text(text: Option<String>, max: usize, what: &str) -> Result<Option<String>, ApiError> {
    match text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
        Some(t) if t.chars().count() > max => Err(invalid(format!(
            "The {what} can have at most {max} characters."
        ))),
        other => Ok(other),
    }
}

/// A random UUID (version 4).
fn new_id() -> String {
    let mut b = [0u8; 16];
    rand::fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// The bookmarks you made in an item, by page.
#[utoipa::path(
    get, path = "/api/v1/items/{id}/bookmarks", operation_id = "list_item_bookmarks", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    responses(
        (status = 200, body = Vec<BookmarkInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
) -> Result<Json<Vec<BookmarkInfo>>, ApiError> {
    crate::access::require_item(&state, &user.access, item_id).await?;
    let rows = annotations::bookmarks(&state.db, user.id, item_id).await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Bookmark a page of a comic. One bookmark per page: bookmarking a page again returns the
/// existing one (with the new note or colour) and status 200.
#[utoipa::path(
    post, path = "/api/v1/items/{id}/bookmarks", operation_id = "create_item_bookmark", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id of a comic")),
    request_body = CreateBookmarkRequest,
    responses(
        (status = 201, description = "Created", body = BookmarkInfo),
        (status = 200, description = "You already had one on that page (or this id)", body = BookmarkInfo),
        (status = 400, description = "The item is not a comic (`unsupported_item`), the page is outside 1..pages, the id or text is bad (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
        (status = 409, description = "The id belongs to something else (`conflict`)", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
    ApiJson(req): ApiJson<CreateBookmarkRequest>,
) -> Result<(StatusCode, Json<BookmarkInfo>), ApiError> {
    crate::access::require_item(&state, &user.access, item_id).await?;
    let item = db::items::get(&state.db, item_id)
        .await?
        .ok_or_else(crate::access::no_such_item)?;
    if item.kind != db::ItemKind::Comic {
        return Err(ApiError::bad_request(
            "unsupported_item",
            "Only comics can be bookmarked for now.",
        ));
    }
    let id = match req.id {
        Some(id) if annotations::valid_id(&id) => id,
        Some(_) => {
            return Err(invalid(
                "id must be 8 to 64 characters: letters, digits and dashes (a UUID).",
            ));
        }
        None => new_id(),
    };

    // The page, from `page` or from a comic locator.
    let (page, claimed_pages) = match (&req.page, &req.locator) {
        (Some(_), Some(_)) => return Err(invalid("Give page or locator, not both.")),
        (Some(page), None) => (*page, None),
        (None, Some(locator)) => {
            if locator.get("type").and_then(Value::as_str) != Some("comic") {
                return Err(invalid(
                    "A comic locator is {\"type\": \"comic\", \"page\": n, \"pages\": count}.",
                ));
            }
            let Some(page) = locator.get("page").and_then(Value::as_i64) else {
                return Err(invalid("locator.page must be a whole number."));
            };
            (page, locator.get("pages").and_then(Value::as_i64))
        }
        (None, None) => return Err(invalid("Give the page (page, or a comic locator).")),
    };
    let count = item
        .pages
        .filter(|p| *p > 0)
        .or(claimed_pages.filter(|p| *p > 0))
        .ok_or_else(|| invalid("The number of pages of this comic is not known yet."))?;
    if !(1..=count).contains(&page) {
        return Err(invalid(format!(
            "page {page} is outside the comic: it has {count} pages (the first is page 1)."
        )));
    }
    let new = NewBookmark {
        id,
        locator_json: json!({"type": "comic", "page": page, "pages": count}).to_string(),
        page,
        color: clean_text(req.color, MAX_COLOR_CHARS, "colour")?,
        note: clean_text(req.note, MAX_NOTE_CHARS, "note")?,
    };
    let outcome = annotations::add_bookmark(&state.db, user.id, item_id, &new, unix_now()).await?;
    Ok(match outcome {
        annotations::AddOutcome::Created(a) => (StatusCode::CREATED, Json(a.into())),
        annotations::AddOutcome::Existing(a) => (StatusCode::OK, Json(a.into())),
    })
}

/// A bookmark of yours whose item you may still see.
async fn own_bookmark(state: &AppState, user: &AuthUser, id: &str) -> Result<Annotation, ApiError> {
    let not_found = || ApiError::not_found("No such bookmark.");
    let found = annotations::get(&state.db, user.id, id)
        .await?
        .filter(|a| a.kind == "bookmark")
        .ok_or_else(not_found)?;
    if !user
        .access
        .can_access_item(&state.db, found.item_id)
        .await?
    {
        return Err(not_found());
    }
    Ok(found)
}

/// Change the note or the colour of a bookmark.
#[utoipa::path(
    patch, path = "/api/v1/bookmarks/{id}", operation_id = "update_bookmark", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Bookmark id")),
    request_body = UpdateBookmarkRequest,
    responses(
        (status = 200, body = BookmarkInfo),
        (status = 400, description = "Text too long (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such bookmark of yours", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
    ApiJson(req): ApiJson<UpdateBookmarkRequest>,
) -> Result<Json<BookmarkInfo>, ApiError> {
    own_bookmark(&state, &user, &id).await?;
    let clean = |value: Option<Option<String>>, max, what| match value {
        None => Ok(None),
        Some(inner) => clean_text(inner, max, what).map(Some),
    };
    let patch = AnnotationPatch {
        note: clean(req.note, MAX_NOTE_CHARS, "note")?,
        color: clean(req.color, MAX_COLOR_CHARS, "colour")?,
    };
    annotations::update(&state.db, user.id, &id, &patch, unix_now())
        .await?
        .map(|a| Json(a.into()))
        .ok_or_else(|| ApiError::not_found("No such bookmark."))
}

/// Delete a bookmark.
#[utoipa::path(
    delete, path = "/api/v1/bookmarks/{id}", operation_id = "delete_bookmark", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Bookmark id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such bookmark of yours", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    own_bookmark(&state, &user, &id).await?;
    if annotations::delete(&state.db, user.id, &id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("No such bookmark."))
    }
}
