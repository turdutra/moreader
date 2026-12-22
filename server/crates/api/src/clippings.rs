//! Clippings (ADR 0023): quotes, page regions, pages and audiobook moments, private to the user.
//! `POST /api/v1/items/{id}/clippings`, `GET /api/v1/works/{id}/clippings`,
//! `GET /api/v1/series/{id}/clippings`,
//! `GET /api/v1/me/clippings` and `GET/PATCH/DELETE /api/v1/clippings/{id}` (the `GET` is also
//! what a deep link resolves: it says where to open the reader).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::clippings::{self, Clipping, ClippingFilter, ClippingPatch, NewClipping, Rect};
use db::items::Item;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::{IntoParams, ToSchema};

use crate::annotations::{id_or_new, invalid};
use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::me::ReadWork;
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::works::ItemKind;

/// The biggest locator, as JSON text.
const MAX_LOCATOR_BYTES: usize = 16 * 1024;
/// The longest quote.
const MAX_QUOTE_BYTES: usize = 4 * 1024;
/// The longest note.
const MAX_NOTE_BYTES: usize = 10 * 1024;
/// The latest position in an audiobook (about three years).
const MAX_POSITION_S: f64 = 1e8;
/// The length of a moment when the client does not say.
const DEFAULT_SPAN_S: f64 = 30.0;
const MAX_SPAN_S: f64 = 3600.0;
const DEFAULT_LIMIT: i64 = 100;
const MAX_LIMIT: i64 = 500;
const NO_SUCH: &str = "No such clipping.";

/// What a clipping is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ClippingKind {
    /// Words of an ebook or a text PDF.
    Quote,
    /// A rectangle of a page.
    Region,
    /// A whole page of a comic or PDF.
    Page,
    /// A stretch of an audiobook.
    Moment,
}

impl ClippingKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Quote => "quote",
            Self::Region => "region",
            Self::Page => "page",
            Self::Moment => "moment",
        }
    }

    pub(crate) fn from_column(text: &str) -> Self {
        match text {
            "region" => Self::Region,
            "page" => Self::Page,
            "moment" => Self::Moment,
            _ => Self::Quote,
        }
    }
}

/// The order of a list of clippings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ClippingOrder {
    #[default]
    Newest,
    /// The order of the book: by file, then by place in it.
    Book,
}

/// A part of a page, as fractions (0 to 1) of its width and height, from the top left.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ClippingRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A clipping and where it is.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClippingInfo {
    /// A UUID (chosen by the client when it creates it offline). Its address in the clients.
    pub id: String,
    pub work_id: i64,
    /// The item its place is in; null once that file is gone (the text and note stay, but there
    /// is nowhere to open).
    pub item_id: Option<i64>,
    /// The format of that item; null with `item_id`.
    pub item_kind: Option<ItemKind>,
    pub kind: ClippingKind,
    /// The words of a quote (plain text), else null.
    pub quote: Option<String>,
    /// Where the reader opens: the Readium Locator of a quote (or of an image region in an
    /// ebook), `{"type":"comic","page":n,"pages":count}` for a comic page or region (`page`
    /// 1-based, as in progress and bookmarks), `{"type":"audio","position_s":s}` for a moment;
    /// null for a PDF page or region (use `page_index`).
    #[schema(value_type = Option<Object>)]
    pub locator: Option<Value>,
    /// The page of a page or region, 0 is the first (the number of
    /// `GET /api/v1/items/{id}/pages/{index}` for comics).
    pub page_index: Option<i64>,
    /// The rectangle of a region.
    pub rect: Option<ClippingRect>,
    /// Where a moment starts, in seconds from the start of the whole audiobook.
    pub position_s: Option<f64>,
    /// How long a moment is: it covers `position_s` to `position_s + span_s`.
    pub span_s: Option<f64>,
    pub note: Option<String>,
    /// The highlight it was made from ("Save as clipping"), which may no longer exist.
    pub source_highlight_id: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub updated_at: i64,
}

impl From<Clipping> for ClippingInfo {
    fn from(c: Clipping) -> Self {
        let kind = ClippingKind::from_column(&c.kind);
        let item_kind = c
            .item_kind
            .and_then(|k| db::ItemKind::try_from(k).ok())
            .filter(|_| c.item_id.is_some());
        let stored: Option<Value> = c
            .locator_json
            .as_deref()
            .and_then(|l| serde_json::from_str(l).ok());
        let locator = stored.or_else(|| match (kind, item_kind) {
            (ClippingKind::Moment, _) => c
                .position_s
                .map(|s| json!({"type": "audio", "position_s": s})),
            (_, Some(db::ItemKind::Comic)) => c.page_index.map(|i| {
                let mut at = json!({"type": "comic", "page": i + 1});
                if let Some(pages) = c.item_pages.filter(|p| *p > 0) {
                    at["pages"] = json!(pages);
                }
                at
            }),
            _ => None,
        });
        let rect = match (c.rect_x, c.rect_y, c.rect_w, c.rect_h) {
            (Some(x), Some(y), Some(w), Some(h)) => Some(ClippingRect { x, y, w, h }),
            _ => None,
        };
        Self {
            id: c.id,
            work_id: c.work_id,
            item_id: c.item_id,
            item_kind: item_kind.map(Into::into),
            kind,
            quote: c.quote,
            locator,
            page_index: c.page_index,
            rect,
            position_s: c.position_s,
            span_s: c.span_s,
            note: c.note,
            source_highlight_id: c.source_highlight_id,
            created_at: c.created_at,
            updated_at: c.updated_at,
        }
    }
}

/// A clipping and the book it is from.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClippingEntry {
    #[serde(flatten)]
    pub clipping: ClippingInfo,
    pub work: ReadWork,
}

/// One page of clippings.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClippingPage {
    /// How many match in all.
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    /// Newest first, or in the order of the book (`sort=book`).
    pub items: Vec<ClippingEntry>,
}

/// What `POST /api/v1/items/{id}/clippings` takes. Send the fields of the kind and no others.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateClippingRequest {
    /// A UUID (8 to 64 letters, digits and dashes). Without one the server makes it. Sending the
    /// same id again is harmless (a retry).
    pub id: Option<String>,
    pub kind: ClippingKind,
    /// `quote`: a Readium Locator with `href` and `text.highlight` (the words, at most 4 KiB), as
    /// highlights store it; may be left out with `source_highlight_id`. `region` in an EPUB, MOBI
    /// or FB2 (an image): a Locator with `href`. At most 16 KiB.
    #[schema(value_type = Option<Object>)]
    pub locator: Option<Value>,
    /// `page`, and `region` of a comic or PDF: the page, 0 is the first.
    pub page_index: Option<i64>,
    /// `region`: the part of the page.
    pub rect: Option<ClippingRect>,
    /// `moment`: where it starts, seconds from the start of the whole audiobook.
    pub position_s: Option<f64>,
    /// `moment`: how long it is, more than 0 and at most 3600. Default 30.
    pub span_s: Option<f64>,
    /// At most 10 KiB.
    pub note: Option<String>,
    /// `quote`: the highlight of this item being saved as a clipping. A second save of the same
    /// highlight returns the first clipping.
    pub source_highlight_id: Option<String>,
}

/// What `PATCH /api/v1/clippings/{id}` takes. A field that is absent stays.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateClippingRequest {
    /// `null` or empty clears it.
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<String>)]
    pub note: Option<Option<String>>,
    /// Only for a region.
    pub rect: Option<ClippingRect>,
    /// Only for a moment.
    pub position_s: Option<f64>,
    /// Only for a moment.
    pub span_s: Option<f64>,
}

/// A note, trimmed; empty is none.
fn clean_note(note: Option<String>) -> Result<Option<String>, ApiError> {
    match note.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
        Some(t) if t.len() > MAX_NOTE_BYTES => Err(invalid("The note can be at most 10 KiB long.")),
        other => Ok(other),
    }
}

fn check_rect(r: ClippingRect) -> Result<Rect, ApiError> {
    // Room for rounding in the client's arithmetic.
    const EDGE: f64 = 1.0 + 1e-6;
    let fits = |start: f64, size: f64| start >= 0.0 && size > 0.0 && start + size <= EDGE;
    if fits(r.x, r.w) && fits(r.y, r.h) {
        Ok(Rect {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        })
    } else {
        Err(invalid(
            "rect is x, y, w, h as fractions of the page: from 0 to 1, inside the page.",
        ))
    }
}

fn check_position(seconds: f64) -> Result<f64, ApiError> {
    if (0.0..=MAX_POSITION_S).contains(&seconds) {
        Ok(seconds)
    } else {
        Err(invalid("position_s must be a number of seconds."))
    }
}

fn check_span(seconds: f64) -> Result<f64, ApiError> {
    if seconds > 0.0 && seconds <= MAX_SPAN_S {
        Ok(seconds)
    } else {
        Err(invalid("span_s must be more than 0 and at most 3600."))
    }
}

/// A Readium Locator of at most 16 KiB.
fn check_locator(locator: &Value) -> Result<String, ApiError> {
    let kind = locator.get("type").and_then(Value::as_str);
    if !locator.get("href").is_some_and(Value::is_string) || matches!(kind, Some("comic" | "audio"))
    {
        return Err(invalid(
            "An ebook locator is a Readium Locator: it has a text `href`.",
        ));
    }
    let text = locator.to_string();
    if text.len() > MAX_LOCATOR_BYTES {
        return Err(invalid("locator is too large (at most 16 KiB)."));
    }
    Ok(text)
}

fn check_page(item: &Item, page_index: Option<i64>) -> Result<i64, ApiError> {
    let index = page_index.ok_or_else(|| invalid("page_index is needed."))?;
    let count = item.pages.filter(|p| *p > 0);
    // PDFs do not always have a known page count.
    if !(0..=1_000_000).contains(&index) || count.is_some_and(|n| index >= n) {
        return Err(invalid(
            "page_index is not a page of this book (0 is the first).",
        ));
    }
    Ok(index)
}

fn unsupported(message: &str) -> ApiError {
    ApiError::bad_request("unsupported_item", message)
}

/// Check the request against the item and turn it into what is stored.
async fn check(
    state: &AppState,
    user_id: i64,
    item: &Item,
    req: CreateClippingRequest,
) -> Result<NewClipping, ApiError> {
    use db::ItemKind as Item_;
    let kind = req.kind;
    let paged = matches!(item.kind, Item_::Comic | Item_::Pdf);
    let ebook = !matches!(item.kind, Item_::Comic | Item_::Audio);
    // Fields of other kinds are a client's mistake, not something to drop silently.
    let region = kind == ClippingKind::Region;
    let moment = kind == ClippingKind::Moment;
    let quote = kind == ClippingKind::Quote;
    let extra = [
        (
            req.locator.is_some() && !(quote || (region && !paged)),
            "locator",
        ),
        (
            req.page_index.is_some() && !(kind == ClippingKind::Page || (region && paged)),
            "page_index",
        ),
        (req.rect.is_some() && !region, "rect"),
        (req.position_s.is_some() && !moment, "position_s"),
        (req.span_s.is_some() && !moment, "span_s"),
        (
            req.source_highlight_id.is_some() && !quote,
            "source_highlight_id",
        ),
    ];
    if let Some((_, field)) = extra.iter().find(|(wrong, _)| *wrong) {
        return Err(invalid(format!(
            "{field} is not part of a {} of this book.",
            kind.as_str()
        )));
    }
    let mut new = NewClipping {
        id: id_or_new(req.id)?,
        kind: kind.as_str(),
        note: clean_note(req.note)?,
        ..NewClipping::default()
    };
    match kind {
        ClippingKind::Quote => {
            if !ebook {
                return Err(unsupported("Only ebooks have text to quote."));
            }
            let mut locator = req.locator;
            if let Some(id) = req.source_highlight_id {
                let highlight = db::annotations::get(&state.db, user_id, &id)
                    .await?
                    .filter(|a| a.item_id == item.id && a.kind == "highlight")
                    .ok_or_else(|| {
                        invalid("source_highlight_id is not a highlight of yours in this book.")
                    })?;
                if locator.is_none() {
                    locator = serde_json::from_str(&highlight.locator_json).ok();
                }
                new.source_highlight_id = Some(id);
            }
            let locator = locator.ok_or_else(|| invalid("A quote needs a locator."))?;
            new.locator_json = Some(check_locator(&locator)?);
            let words = locator
                .get("text")
                .and_then(|t| t.get("highlight"))
                .and_then(Value::as_str)
                .filter(|t| !t.trim().is_empty())
                .ok_or_else(|| invalid("A quote needs locator.text.highlight."))?;
            if words.len() > MAX_QUOTE_BYTES {
                return Err(invalid("A quote can be at most 4 KiB of text."));
            }
            new.quote = Some(words.to_owned());
        }
        ClippingKind::Region => {
            if item.kind == Item_::Audio {
                return Err(unsupported("An audiobook has no pages."));
            }
            let rect = req.rect.ok_or_else(|| invalid("A region needs a rect."))?;
            new.rect = Some(check_rect(rect)?);
            if paged {
                new.page_index = Some(check_page(item, req.page_index)?);
            } else {
                let locator = req
                    .locator
                    .ok_or_else(|| invalid("A region of an image in an ebook needs a locator."))?;
                new.locator_json = Some(check_locator(&locator)?);
            }
        }
        ClippingKind::Page => {
            if !paged {
                return Err(unsupported("Only comics and PDFs have fixed pages."));
            }
            new.page_index = Some(check_page(item, req.page_index)?);
        }
        ClippingKind::Moment => {
            if item.kind != Item_::Audio {
                return Err(unsupported("Moments are for audiobooks."));
            }
            let position = req
                .position_s
                .ok_or_else(|| invalid("A moment needs position_s."))?;
            new.position_s = Some(check_position(position)?);
            new.span_s = Some(check_span(req.span_s.unwrap_or(DEFAULT_SPAN_S))?);
        }
    }
    Ok(new)
}

/// The clippings with their books, in the order given.
async fn entries(
    state: &AppState,
    access: &db::access::Access,
    rows: Vec<Clipping>,
) -> Result<Vec<ClippingEntry>, ApiError> {
    let ids: Vec<i64> = rows.iter().map(|c| c.work_id).collect();
    let works = db::journal::works(&state.db, access, &ids).await?;
    Ok(rows
        .into_iter()
        .filter_map(|c| {
            let work = works.get(&c.work_id)?.clone();
            Some(ClippingEntry {
                work: work.into(),
                clipping: c.into(),
            })
        })
        .collect())
}

/// Keep a quote, a region, a page or a moment of a book.
#[utoipa::path(
    post, path = "/api/v1/items/{id}/clippings", operation_id = "create_clipping", tag = "clippings",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    request_body = CreateClippingRequest,
    responses(
        (status = 201, description = "Created", body = ClippingInfo),
        (status = 200, description = "You already had it (this id, or this highlight)", body = ClippingInfo),
        (status = 400, description = "A kind this format does not have (`unsupported_item`); missing, wrong or surplus fields (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
        (status = 409, description = "The id belongs to something else (`conflict`)", body = ErrorBody),
        (status = 422, description = "Unknown kind (`invalid_request`)", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
    ApiJson(req): ApiJson<CreateClippingRequest>,
) -> Result<(StatusCode, Json<ClippingInfo>), ApiError> {
    crate::access::require_item(&state, &user.access, item_id).await?;
    let item = db::items::get(&state.db, item_id)
        .await?
        .ok_or_else(crate::access::no_such_item)?;
    // A retry answers before the checks: the highlight it was made from may be gone by now.
    if let Some(id) = &req.id
        && let Some(found) = clippings::get(&state.db, &user.access, id).await?
        && found.item_id == Some(item_id)
        && found.kind == req.kind.as_str()
    {
        return Ok((StatusCode::OK, Json(found.into())));
    }
    let new = check(&state, user.id, &item, req).await?;
    Ok(
        match clippings::add(&state.db, user.id, item_id, &new, unix_now()).await? {
            clippings::AddOutcome::Created(c) => (StatusCode::CREATED, Json(c.into())),
            clippings::AddOutcome::Existing(c) => (StatusCode::OK, Json(c.into())),
        },
    )
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WorkClippingsQuery {
    /// Only this kind.
    kind: Option<ClippingKind>,
    /// Search the quotes and notes (case and accents do not matter).
    q: Option<String>,
    /// Page size, 1 to 500 (default 100).
    limit: Option<i64>,
    /// How many to skip (default 0).
    offset: Option<i64>,
    /// `newest` (default) or `book`.
    sort: Option<ClippingOrder>,
    /// A clipping id (from a link): answer with the page that has it (`offset` says where it
    /// starts). `offset` is then used only if the filters leave the clipping out.
    clipping: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MyClippingsQuery {
    /// Only this kind.
    kind: Option<ClippingKind>,
    /// Only this book.
    work_id: Option<i64>,
    /// Search the quotes and notes (case and accents do not matter).
    q: Option<String>,
    /// Page size, 1 to 500 (default 100).
    limit: Option<i64>,
    /// How many to skip (default 0).
    offset: Option<i64>,
    /// `newest` (default) or `book`.
    sort: Option<ClippingOrder>,
    /// A clipping id (from a link): answer with the page that has it (`offset` says where it
    /// starts). `offset` is then used only if the filters leave the clipping out.
    clipping: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SeriesClippingsQuery {
    /// Only this kind.
    kind: Option<ClippingKind>,
    /// Search the quotes and notes (case and accents do not matter).
    q: Option<String>,
    /// Page size, 1 to 500 (default 100).
    limit: Option<i64>,
    /// How many to skip (default 0).
    offset: Option<i64>,
    /// A clipping id (from a link): answer with the page that has it (`offset` says where it
    /// starts). `offset` is then used only if the filters leave the clipping out.
    clipping: Option<String>,
}

async fn list(
    state: &AppState,
    user: &AuthUser,
    query: MyClippingsQuery,
    series_id: Option<i64>,
) -> Result<Json<ClippingPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(invalid("limit must be at least 1 and offset at least 0."));
    }
    let limit = limit.min(MAX_LIMIT);
    let filter = ClippingFilter {
        kind: query.kind.map(ClippingKind::as_str),
        work_id: query.work_id,
        series_id,
        q: query.q.as_deref(),
        book_order: query.sort == Some(ClippingOrder::Book),
    };
    let (total, offset, rows) = clippings::page(
        &state.db,
        &user.access,
        &filter,
        limit,
        offset,
        query.clipping.as_deref(),
    )
    .await?;
    Ok(Json(ClippingPage {
        total,
        limit,
        offset,
        items: entries(state, &user.access, rows).await?,
    }))
}

/// Your clippings of a book, newest first or in the order of the book, by kind.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/clippings", operation_id = "list_work_clippings", tag = "clippings",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id"), WorkClippingsQuery),
    responses(
        (status = 200, body = ClippingPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn of_work(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<WorkClippingsQuery>,
) -> Result<Json<ClippingPage>, ApiError> {
    crate::access::require_own_work(&state, &user.access, work_id).await?;
    let query = MyClippingsQuery {
        kind: query.kind,
        work_id: Some(work_id),
        q: query.q,
        limit: query.limit,
        offset: query.offset,
        sort: query.sort,
        clipping: query.clipping,
    };
    list(&state, &user, query, None).await
}

/// Your clippings of every volume of a series: the volumes in reading order, in a volume in the
/// order of the book.
#[utoipa::path(
    get, path = "/api/v1/series/{id}/clippings", operation_id = "list_series_clippings", tag = "clippings",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Series id"), SeriesClippingsQuery),
    responses(
        (status = 200, body = ClippingPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such series", body = ErrorBody),
    )
)]
pub(crate) async fn of_series(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(series_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<SeriesClippingsQuery>,
) -> Result<Json<ClippingPage>, ApiError> {
    crate::access::require_own_series(&state, &user.access, series_id).await?;
    let query = MyClippingsQuery {
        kind: query.kind,
        work_id: None,
        q: query.q,
        limit: query.limit,
        offset: query.offset,
        sort: None,
        clipping: query.clipping,
    };
    list(&state, &user, query, Some(series_id)).await
}

/// All your clippings, newest first.
#[utoipa::path(
    get, path = "/api/v1/me/clippings", operation_id = "list_my_clippings", tag = "clippings",
    security(("bearer" = []), ("cookie" = [])),
    params(MyClippingsQuery),
    responses(
        (status = 200, body = ClippingPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn mine(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<MyClippingsQuery>,
) -> Result<Json<ClippingPage>, ApiError> {
    list(&state, &user, query, None).await
}

async fn own(state: &AppState, user: &AuthUser, id: &str) -> Result<Clipping, ApiError> {
    clippings::get(&state.db, &user.access, id)
        .await?
        .ok_or_else(|| ApiError::not_found(NO_SUCH))
}

/// One clipping with its book and the exact place: what a link to a clipping
/// (`/journal/clippings/<id>`) needs to show it and to open the reader there.
#[utoipa::path(
    get, path = "/api/v1/clippings/{id}", operation_id = "get_clipping", tag = "clippings",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Clipping id")),
    responses(
        (status = 200, body = ClippingEntry),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such clipping of yours", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<ClippingEntry>, ApiError> {
    let found = own(&state, &user, &id).await?;
    entries(&state, &user.access, vec![found])
        .await?
        .pop()
        .map(Json)
        .ok_or_else(|| ApiError::not_found(NO_SUCH))
}

/// Change the note, the rectangle of a region, or the start and length of a moment.
#[utoipa::path(
    patch, path = "/api/v1/clippings/{id}", operation_id = "update_clipping", tag = "clippings",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Clipping id")),
    request_body = UpdateClippingRequest,
    responses(
        (status = 200, body = ClippingInfo),
        (status = 400, description = "A field the kind does not have, or out of range (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such clipping of yours", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
    ApiJson(req): ApiJson<UpdateClippingRequest>,
) -> Result<Json<ClippingInfo>, ApiError> {
    let current = own(&state, &user, &id).await?;
    if req.rect.is_some() && current.kind != "region" {
        return Err(invalid("Only a region has a rect."));
    }
    if (req.position_s.is_some() || req.span_s.is_some()) && current.kind != "moment" {
        return Err(invalid("Only a moment has position_s and span_s."));
    }
    let patch = ClippingPatch {
        note: req.note.map(clean_note).transpose()?,
        rect: req.rect.map(check_rect).transpose()?,
        position_s: req.position_s.map(check_position).transpose()?,
        span_s: req.span_s.map(check_span).transpose()?,
    };
    clippings::update(&state.db, &user.access, &id, &patch, unix_now())
        .await?
        .map(|c| Json(c.into()))
        .ok_or_else(|| ApiError::not_found(NO_SUCH))
}

/// Delete a clipping.
#[utoipa::path(
    delete, path = "/api/v1/clippings/{id}", operation_id = "delete_clipping", tag = "clippings",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = String, Path, description = "Clipping id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such clipping of yours", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    own(&state, &user, &id).await?;
    if clippings::delete(&state.db, user.id, &id, unix_now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found(NO_SUCH))
    }
}
