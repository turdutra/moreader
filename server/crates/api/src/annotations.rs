//! Annotations (PLAN.md F11, ADR 0020): highlights in ebooks and bookmarks in ebooks, comics and
//! audiobooks, private to the user. `GET/POST /api/v1/items/{id}/annotations`,
//! `PATCH/DELETE /api/v1/annotations/{id}` and `GET /api/v1/me/annotations`; the Markdown export is
//! in [`crate::export`]. The comic routes of ADR 0014 ([`crate::bookmarks`]) are built on the same
//! code.
//!
//! The server checks the locator against the kind of the item:
//! - ebook (EPUB, PDF, MOBI, FB2): a Readium Locator (`href` and whatever else the reader needs).
//!   A highlight also has `text.highlight`, the marked text (`text.before`/`after` around it);
//! - comic: `{"type":"comic","page":n,"pages":count}`, `page` 1-based (bookmarks only);
//! - audiobook: `{"type":"audio","position_s":seconds,"file_id":f?}`, `position_s` counted from
//!   the start of the whole book (bookmarks only).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::annotations::{self, Annotation, AnnotationPatch, AnnotationWithWork, NewAnnotation};
use db::items::Item;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::works::ItemKind;

/// The biggest locator, as JSON text.
const MAX_LOCATOR_BYTES: usize = 16 * 1024;
/// The longest highlighted text.
const MAX_HIGHLIGHT_BYTES: usize = 4 * 1024;
/// The longest note.
const MAX_NOTE_BYTES: usize = 10 * 1024;
/// The latest position in an audiobook (about three years).
const MAX_POSITION_S: f64 = 1e8;
const DEFAULT_LIMIT: i64 = 100;
const MAX_LIMIT: i64 = 500;

/// What an annotation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AnnotationKind {
    Highlight,
    Bookmark,
}

impl AnnotationKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Highlight => "highlight",
            Self::Bookmark => "bookmark",
        }
    }
}

/// The colours of highlights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AnnotationColor {
    Yellow,
    Green,
    Blue,
    Pink,
    Purple,
}

impl AnnotationColor {
    fn as_str(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Pink => "pink",
            Self::Purple => "purple",
        }
    }
}

/// A highlight or a bookmark.
#[derive(Debug, Serialize, ToSchema)]
pub struct AnnotationInfo {
    /// A UUID (chosen by the client when it creates it offline).
    pub id: String,
    pub item_id: i64,
    /// `highlight` or `bookmark`.
    pub kind: String,
    /// The Readium Locator (ebooks; a highlight's has `text.highlight`),
    /// `{"type":"comic","page":n,"pages":count}` or `{"type":"audio","position_s":s,"file_id":f}`.
    #[schema(value_type = Object)]
    pub locator: Value,
    /// The page of a comic bookmark (the same as `locator.page`), else null.
    pub page: Option<i64>,
    /// `yellow`, `green`, `blue`, `pink` or `purple`; always set on a highlight. (Comic bookmarks
    /// made through `/bookmarks` can have any short text.)
    pub color: Option<String>,
    pub note: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub updated_at: i64,
}

impl From<Annotation> for AnnotationInfo {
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

/// An annotation and the book it is in.
#[derive(Debug, Serialize, ToSchema)]
pub struct AnnotationEntry {
    #[serde(flatten)]
    pub annotation: AnnotationInfo,
    pub work_id: i64,
    pub work_title: String,
    /// The format it was made in.
    pub item_kind: ItemKind,
}

/// One page of your annotations.
#[derive(Debug, Serialize, ToSchema)]
pub struct AnnotationPage {
    /// How many there are in all.
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<AnnotationEntry>,
}

/// What `POST /api/v1/items/{id}/annotations` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAnnotationRequest {
    /// A UUID (8 to 64 letters, digits and dashes). Without one the server makes it. Sending the
    /// same id again is harmless (a retry).
    pub id: Option<String>,
    pub kind: AnnotationKind,
    /// Where it is, at most 16 KiB; its shape depends on the item (see [`AnnotationInfo`]).
    /// A highlight needs `text.highlight`, at most 4 KiB.
    #[schema(value_type = Object)]
    pub locator: Value,
    /// A highlight without one is yellow.
    pub color: Option<AnnotationColor>,
    /// At most 10 KiB.
    pub note: Option<String>,
}

/// What `PATCH /api/v1/annotations/{id}` takes. A field that is absent stays; `null` clears it
/// (a highlight always has a colour).
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateAnnotationRequest {
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<AnnotationColor>)]
    pub color: Option<Option<AnnotationColor>>,
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
}

pub(crate) fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::bad_request("invalid_request", message)
}

/// The id the client chose, checked, or a new one.
pub(crate) fn id_or_new(id: Option<String>) -> Result<String, ApiError> {
    match id {
        Some(id) if annotations::valid_id(&id) => Ok(id),
        Some(_) => Err(invalid(
            "id must be 8 to 64 characters: letters, digits and dashes (a UUID).",
        )),
        None => Ok(new_id()),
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

/// A note, trimmed; empty is none.
fn clean_note(note: Option<String>) -> Result<Option<String>, ApiError> {
    match note.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
        Some(t) if t.len() > MAX_NOTE_BYTES => Err(invalid("The note can be at most 10 KiB long.")),
        other => Ok(other),
    }
}

/// The comic locator for `page` of the comic `item`, with the real page count. `claimed_pages` is
/// what the client said, used only when the server does not know the count yet.
pub(crate) fn comic_locator(
    item: &Item,
    page: i64,
    claimed_pages: Option<i64>,
) -> Result<String, ApiError> {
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
    Ok(json!({"type": "comic", "page": page, "pages": count}).to_string())
}

/// The page and claimed page count of a comic locator.
pub(crate) fn comic_page(locator: &Value) -> Result<(i64, Option<i64>), ApiError> {
    if locator.get("type").and_then(Value::as_str) != Some("comic") {
        return Err(invalid(
            "A comic locator is {\"type\": \"comic\", \"page\": n, \"pages\": count}.",
        ));
    }
    let Some(page) = locator.get("page").and_then(Value::as_i64) else {
        return Err(invalid("locator.page must be a whole number."));
    };
    Ok((page, locator.get("pages").and_then(Value::as_i64)))
}

fn highlights_are_for_ebooks() -> ApiError {
    ApiError::bad_request(
        "unsupported_item",
        "Only ebooks can be highlighted; comics and audiobooks take bookmarks.",
    )
}

/// Check the locator against the item and turn the request into what is stored.
async fn check(
    state: &AppState,
    item: &Item,
    req: CreateAnnotationRequest,
) -> Result<NewAnnotation, ApiError> {
    let highlight = req.kind == AnnotationKind::Highlight;
    let locator = &req.locator;
    if !locator.is_object() {
        return Err(invalid("locator must be a JSON object."));
    }
    let too_large = || invalid("locator is too large (at most 16 KiB).");
    let as_sent = locator.to_string();
    if as_sent.len() > MAX_LOCATOR_BYTES {
        return Err(too_large());
    }
    let (mut text_before, mut text, mut text_after, mut page) = (None, None, None, None);
    let locator_json = match item.kind {
        db::ItemKind::Comic => {
            if highlight {
                return Err(highlights_are_for_ebooks());
            }
            let (number, claimed) = comic_page(locator)?;
            page = Some(number);
            comic_locator(item, number, claimed)?
        }
        db::ItemKind::Audio => {
            if highlight {
                return Err(highlights_are_for_ebooks());
            }
            if locator.get("type").and_then(Value::as_str) != Some("audio") {
                return Err(invalid(
                    "An audio locator is {\"type\": \"audio\", \"position_s\": seconds, \"file_id\": id}.",
                ));
            }
            locator
                .get("position_s")
                .and_then(Value::as_f64)
                .filter(|s| (0.0..=MAX_POSITION_S).contains(s))
                .ok_or_else(|| invalid("locator.position_s must be a number of seconds."))?;
            if let Some(file_id) = locator.get("file_id").filter(|v| !v.is_null()) {
                let files = db::items::files(&state.db, item.id).await?;
                if !file_id
                    .as_i64()
                    .is_some_and(|id| files.iter().any(|f| f.id == id))
                {
                    return Err(invalid("locator.file_id is not a file of this audiobook."));
                }
            }
            as_sent
        }
        _ => {
            let kind = locator.get("type").and_then(Value::as_str);
            if !locator.get("href").is_some_and(Value::is_string)
                || matches!(kind, Some("comic" | "audio"))
            {
                return Err(invalid(
                    "An ebook locator is a Readium Locator: it has a text `href`.",
                ));
            }
            if highlight {
                let part = |name: &str| {
                    locator
                        .get("text")
                        .and_then(|t| t.get(name))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                };
                let marked = part("highlight")
                    .filter(|t| !t.trim().is_empty())
                    .ok_or_else(|| invalid("A highlight needs locator.text.highlight."))?;
                if marked.len() > MAX_HIGHLIGHT_BYTES {
                    return Err(invalid("A highlight can be at most 4 KiB of text."));
                }
                (text_before, text, text_after) = (part("before"), Some(marked), part("after"));
            }
            as_sent
        }
    };
    let color = req
        .color
        .or(highlight.then_some(AnnotationColor::Yellow))
        .map(|c| c.as_str().to_owned());
    Ok(NewAnnotation {
        id: id_or_new(req.id)?,
        kind: req.kind.as_str(),
        locator_json,
        text_before,
        text,
        text_after,
        comic_page: page,
        color,
        note: clean_note(req.note)?,
    })
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    /// Only this kind.
    kind: Option<AnnotationKind>,
}

/// Your highlights and bookmarks of an item, in reading order.
#[utoipa::path(
    get, path = "/api/v1/items/{id}/annotations", operation_id = "list_item_annotations", tag = "annotations",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id"), ListQuery),
    responses(
        (status = 200, body = Vec<AnnotationInfo>),
        (status = 400, description = "Unknown kind (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<Vec<AnnotationInfo>>, ApiError> {
    crate::access::require_item(&state, &user.access, item_id).await?;
    let kind = query.kind.map(AnnotationKind::as_str);
    let rows = annotations::list(&state.db, user.id, item_id, kind).await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Highlight a passage of an ebook, or bookmark a place in an ebook, comic or audiobook.
#[utoipa::path(
    post, path = "/api/v1/items/{id}/annotations", operation_id = "create_item_annotation", tag = "annotations",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    request_body = CreateAnnotationRequest,
    responses(
        (status = 201, description = "Created", body = AnnotationInfo),
        (status = 200, description = "You already had this id (or a bookmark on that comic page)", body = AnnotationInfo),
        (status = 400, description = "A highlight of a comic or audiobook (`unsupported_item`); a bad locator, id or text, or 5000 annotations in this item already (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
        (status = 409, description = "The id belongs to something else (`conflict`)", body = ErrorBody),
        (status = 422, description = "Unknown kind or colour (`invalid_request`)", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
    ApiJson(req): ApiJson<CreateAnnotationRequest>,
) -> Result<(StatusCode, Json<AnnotationInfo>), ApiError> {
    crate::access::require_item(&state, &user.access, item_id).await?;
    let item = db::items::get(&state.db, item_id)
        .await?
        .ok_or_else(crate::access::no_such_item)?;
    let new = check(&state, &item, req).await?;
    let outcome = annotations::add(&state.db, user.id, item_id, &new, unix_now()).await?;
    Ok(match outcome {
        annotations::AddOutcome::Created(a) => (StatusCode::CREATED, Json(a.into())),
        annotations::AddOutcome::Existing(a) => (StatusCode::OK, Json(a.into())),
    })
}

/// A live annotation of yours whose item you may still see.
pub(crate) async fn own(
    state: &AppState,
    user: &AuthUser,
    id: &str,
    not_found: &str,
) -> Result<Annotation, ApiError> {
    let not_found = || ApiError::not_found(not_found);
    let found = annotations::get(&state.db, user.id, id)
        .await?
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

const NO_SUCH: &str = "No such annotation.";

/// Change the colour or the note.
#[utoipa::path(
    patch, path = "/api/v1/annotations/{id}", operation_id = "update_annotation", tag = "annotations",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Annotation id")),
    request_body = UpdateAnnotationRequest,
    responses(
        (status = 200, body = AnnotationInfo),
        (status = 400, description = "Note too long, or a highlight without a colour (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such annotation of yours", body = ErrorBody),
        (status = 422, description = "Unknown colour (`invalid_request`)", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
    ApiJson(req): ApiJson<UpdateAnnotationRequest>,
) -> Result<Json<AnnotationInfo>, ApiError> {
    let current = own(&state, &user, &id, NO_SUCH).await?;
    if current.kind == "highlight" && req.color == Some(None) {
        return Err(invalid("A highlight needs a colour."));
    }
    let patch = AnnotationPatch {
        color: req.color.map(|c| c.map(|c| c.as_str().to_owned())),
        note: req.note.map(clean_note).transpose()?,
    };
    annotations::update(&state.db, user.id, &id, &patch, unix_now())
        .await?
        .map(|a| Json(a.into()))
        .ok_or_else(|| ApiError::not_found(NO_SUCH))
}

/// Delete a highlight or bookmark.
#[utoipa::path(
    delete, path = "/api/v1/annotations/{id}", operation_id = "delete_annotation", tag = "annotations",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Annotation id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such annotation of yours", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    own(&state, &user, &id, NO_SUCH).await?;
    if annotations::delete(&state.db, user.id, &id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found(NO_SUCH))
    }
}

impl From<AnnotationWithWork> for AnnotationEntry {
    fn from(a: AnnotationWithWork) -> Self {
        Self {
            work_id: a.work_id,
            work_title: a.work_title,
            item_kind: a.item_kind.into(),
            annotation: a.annotation.into(),
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MineQuery {
    /// Page size, 1 to 500 (default 100).
    limit: Option<i64>,
    /// How many to skip (default 0).
    offset: Option<i64>,
}

/// All your highlights and bookmarks, newest first.
#[utoipa::path(
    get, path = "/api/v1/me/annotations", operation_id = "list_my_annotations", tag = "annotations",
    security(("bearer" = []), ("cookie" = [])),
    params(MineQuery),
    responses(
        (status = 200, body = AnnotationPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn mine(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<MineQuery>,
) -> Result<Json<AnnotationPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(invalid("limit must be at least 1 and offset at least 0."));
    }
    let limit = limit.min(MAX_LIMIT);
    let (total, rows) = annotations::page(&state.db, &user.access, limit, offset).await?;
    Ok(Json(AnnotationPage {
        total,
        limit,
        offset,
        items: rows.into_iter().map(Into::into).collect(),
    }))
}
