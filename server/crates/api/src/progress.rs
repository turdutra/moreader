//! Reading and listening progress: `GET`/`PUT /api/v1/items/{id}/progress`,
//! `GET /api/v1/progress?since=`, `POST /api/v1/items/{id}/listening` and `.../reading`,
//! `GET /api/v1/continue` and `GET /api/v1/items/{id}/chapters`.
//!
//! Every route works on the signed-in user's own rows only: there is no way to name another user.
//!
//! # Conflicts (offline clients)
//! `PUT` is last-write-wins by the client's `updated_at` (unix seconds): a write older than the
//! stored one is refused with `409 stale_progress` and the body carries the stored row, so a
//! client that was offline can adopt it. An equal `updated_at` is accepted. An `updated_at` in
//! the future is stored as the server's current time, so one wrong clock cannot freeze a book's
//! position.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use db::progress::{self, NewListening, NewProgress, NewReading, PutOutcome};
use db::{items, progress::Progress};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, sync_since, sync_time, unix_now};
use crate::works::{ContributorInfo, ItemKind};

/// The biggest locator the server stores, as JSON text.
const MAX_LOCATOR_BYTES: usize = 16 * 1024;
const MAX_LISTENING_SECONDS: i64 = 3600;
const MAX_CLIENT_ID_CHARS: usize = 64;
const MAX_READING_WORDS: i64 = 100_000;
const DEFAULT_CONTINUE: i64 = 12;
const MAX_CONTINUE: i64 = 50;

/// Where a user is in one item.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProgressInfo {
    pub item_id: i64,
    /// A Readium Locator: `href`, `type`, `title`, `locations` (`progression` in the chapter,
    /// `totalProgression`, `position`, `fragments`, and `cfi`, an EPUB CFI) and `text`. For a PDF
    /// `locations.position` is the 1-based page. For audio: `{"file_id", "position_s" (whole
    /// book), "offset_s" (in that file), "total_s"}`. For a comic: `{"type": "comic", "page"
    /// (1-based, 0 = not started), "pages" (the page count)}`; `percent` is `page / pages`.
    #[schema(value_type = HashMap<String, serde_json::Value>)]
    pub locator: serde_json::Value,
    /// 0 to 100 over the whole item.
    pub percent: f64,
    /// Audio only: seconds from the start of the whole audiobook.
    pub position_s: Option<f64>,
    /// The client's time of this position (unix seconds): the newer one wins.
    pub updated_at: i64,
    /// When the server stored it (unix seconds). `GET /api/v1/progress?since=` filters on this.
    pub changed_at: i64,
    /// The session (device) that wrote it, if it still exists.
    pub device_id: Option<i64>,
}

impl From<Progress> for ProgressInfo {
    fn from(p: Progress) -> Self {
        Self {
            item_id: p.item_id,
            // The database only accepts valid JSON in this column.
            locator: serde_json::from_str(&p.locator_json).unwrap_or(serde_json::Value::Null),
            percent: p.percent,
            position_s: p.position_s,
            updated_at: p.updated_at,
            changed_at: p.changed_at,
            device_id: p.device_id,
        }
    }
}

/// A position to store.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PutProgressRequest {
    /// A JSON object, at most 16 KiB (see [`ProgressInfo::locator`]).
    #[schema(value_type = HashMap<String, serde_json::Value>)]
    pub locator: serde_json::Value,
    /// 0 to 100 over the whole item. Send 100 when the end is reached.
    pub percent: f64,
    /// Audio items only (required there): seconds from the start of the whole audiobook.
    pub position_s: Option<f64>,
    /// When the reader was at this position, unix seconds.
    pub updated_at: i64,
}

/// The `409` body of `PUT /api/v1/items/{id}/progress`: the stored position is newer.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProgressConflict {
    /// Always `stale_progress`.
    pub error: String,
    pub message: String,
    /// The row the server keeps.
    pub current: ProgressInfo,
}

/// What `PUT .../progress` can answer.
pub(crate) enum PutError {
    Api(ApiError),
    Stale(Box<ProgressInfo>),
}

impl From<ApiError> for PutError {
    fn from(e: ApiError) -> Self {
        Self::Api(e)
    }
}

impl From<db::Error> for PutError {
    fn from(e: db::Error) -> Self {
        Self::Api(e.into())
    }
}

impl IntoResponse for PutError {
    fn into_response(self) -> Response {
        match self {
            Self::Api(e) => e.into_response(),
            Self::Stale(current) => (
                StatusCode::CONFLICT,
                Json(ProgressConflict {
                    error: "stale_progress".into(),
                    message: "The server has a newer position for this item.".into(),
                    current: *current,
                }),
            )
                .into_response(),
        }
    }
}

/// The kind of an item the user may see (404 for any other id).
async fn item_kind(
    state: &AppState,
    access: &db::access::Access,
    item_id: i64,
) -> Result<db::ItemKind, ApiError> {
    crate::access::require_item(state, access, item_id).await?;
    items::get(&state.db, item_id)
        .await?
        .map(|i| i.kind)
        .ok_or_else(|| ApiError::not_found("No such item."))
}

/// The signed-in user's position in an item, or `null` if they have not started it.
#[utoipa::path(
    get, path = "/api/v1/items/{id}/progress", operation_id = "get_progress", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    responses(
        (status = 200, description = "The position, or null", body = Option<ProgressInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
) -> Result<Json<Option<ProgressInfo>>, ApiError> {
    item_kind(&state, &user.access, item_id).await?;
    let row = progress::get(&state.db, user.id, item_id).await?;
    Ok(Json(row.map(Into::into)))
}

/// Save the signed-in user's position in an item. Last write wins by `updated_at`.
#[utoipa::path(
    put, path = "/api/v1/items/{id}/progress", operation_id = "put_progress", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    request_body = PutProgressRequest,
    responses(
        (status = 200, description = "Stored; the row as saved", body = ProgressInfo),
        (status = 400, description = "Invalid locator, percent or position (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
        (status = 409, description = "The stored position is newer (`stale_progress`); `current` is the stored row", body = ProgressConflict),
    )
)]
pub(crate) async fn put(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
    ApiJson(body): ApiJson<PutProgressRequest>,
) -> Result<Json<ProgressInfo>, PutError> {
    let kind = item_kind(&state, &user.access, item_id).await?;
    let invalid = |message: &str| PutError::Api(ApiError::bad_request("invalid_request", message));

    if !body.percent.is_finite() || !(0.0..=100.0).contains(&body.percent) {
        return Err(invalid("percent must be between 0 and 100."));
    }
    if !body.locator.is_object() {
        return Err(invalid("locator must be a JSON object."));
    }
    let locator_json = body.locator.to_string();
    if locator_json.len() > MAX_LOCATOR_BYTES {
        return Err(invalid("locator is too large (at most 16 KiB)."));
    }
    if body.updated_at < 0 {
        return Err(invalid("updated_at must be unix seconds."));
    }
    match (kind, body.position_s) {
        (db::ItemKind::Audio, None) => return Err(invalid("position_s is required for audio.")),
        (db::ItemKind::Audio, Some(s)) if !s.is_finite() || s < 0.0 => {
            return Err(invalid("position_s must be 0 or more."));
        }
        (db::ItemKind::Audio, Some(_)) => {}
        (_, Some(_)) => return Err(invalid("position_s is only for audio items.")),
        (_, None) => {}
    }

    if kind == db::ItemKind::Comic {
        check_comic_locator(&state, item_id, &body.locator)
            .await
            .map_err(PutError::Api)?;
    }

    let now = unix_now();
    let new = NewProgress {
        locator_json,
        percent: body.percent,
        position_s: body.position_s,
        updated_at: body.updated_at.min(now),
        device_id: Some(user.device_id),
    };
    match progress::put(&state.db, user.id, item_id, &new, now).await? {
        PutOutcome::Stored(row) => Ok(Json(row.into())),
        PutOutcome::Stale(current) => Err(PutError::Stale(Box::new(current.into()))),
    }
}

/// A comic's locator is `{"type": "comic", "page": n, "pages": count}`: `page` counts from 1
/// (0 means not started) and cannot pass the number of pages the comic has.
async fn check_comic_locator(
    state: &AppState,
    item_id: i64,
    locator: &serde_json::Value,
) -> Result<(), ApiError> {
    let invalid = |message: String| ApiError::bad_request("invalid_request", message);
    if locator.get("type").and_then(|t| t.as_str()) != Some("comic") {
        return Err(invalid(
            "a comic locator is {\"type\": \"comic\", \"page\": n, \"pages\": count}.".into(),
        ));
    }
    let number = |field: &str| locator.get(field).and_then(serde_json::Value::as_i64);
    let Some(page) = number("page").filter(|p| *p >= 0) else {
        return Err(invalid("page must be a whole number, 0 or more.".into()));
    };
    let known = items::get(&state.db, item_id)
        .await?
        .and_then(|i| i.pages)
        .filter(|p| *p > 0);
    // The count the comic has now; a client with an older count is not refused for it.
    let Some(count) = known.or_else(|| number("pages")).filter(|c| *c > 0) else {
        return Err(invalid("pages (the number of pages) is required.".into()));
    };
    if page > count {
        return Err(invalid(format!(
            "page {page} is past the end: the comic has {count} pages."
        )));
    }
    Ok(())
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SinceQuery {
    /// Only rows the server stored at or after this time (unix seconds; default 0 = all). Use the
    /// `server_time` of the previous answer. Rows stored in the last few seconds before it are
    /// sent again: merge by `updated_at`.
    since: Option<i64>,
}

/// The positions the server stored since a time: how a device syncs.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProgressSync {
    /// The server's clock when it answered, 5 seconds back (unix seconds): pass it as `since`
    /// next time. The margin covers a write that was waiting for the database while this answer
    /// was made, so no row is ever missed; rows from the margin come again, and that is harmless.
    pub server_time: i64,
    /// True when an admin changed what you may see at or after the `since` you sent: the answer is
    /// then complete (as for `since=0`) and the client must drop all the progress it holds first,
    /// because progress of books that became forbidden is not sent as a deletion.
    pub resync: bool,
    pub progress: Vec<ProgressInfo>,
}

/// All of the signed-in user's progress rows stored at or after `since`.
#[utoipa::path(
    get, path = "/api/v1/progress", operation_id = "list_progress", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(SinceQuery),
    responses(
        (status = 200, body = ProgressSync),
        (status = 400, description = "Bad `since` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<SinceQuery>,
) -> Result<Json<ProgressSync>, ApiError> {
    let since = query.since.unwrap_or(0);
    if since < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "since must be unix seconds (0 or more).",
        ));
    }
    let server_time = sync_time(&state.db).await;
    let resync = user.access.resync_needed(since);
    let restored = state.db.history().lost(since).is_some();
    let since = sync_since(since, resync || restored);
    let rows = progress::changed_since(&state.db, &user.access, since).await?;
    Ok(Json(ProgressSync {
        server_time,
        resync,
        progress: rows.into_iter().map(Into::into).collect(),
    }))
}

/// A chunk of listening time.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ListeningRequest {
    /// How long the chunk lasted, 1 to 3600 seconds.
    pub seconds: i64,
    /// When the chunk started, unix seconds (default: `seconds` before now). A time in the
    /// future is stored as now.
    pub started_at: Option<i64>,
    /// Chosen by the client, at most 64 characters. Sending the same chunk again (a retry after
    /// a timeout) with the same `client_id` does not count it twice.
    pub client_id: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ListeningInfo {
    pub id: i64,
    pub item_id: i64,
    pub started_at: i64,
    pub seconds: i64,
}

/// The checks a chunk of listening or reading time shares, and the start it is stored with.
fn check_chunk(
    seconds: i64,
    started_at: Option<i64>,
    client_id: Option<&str>,
    now: i64,
) -> Result<i64, ApiError> {
    let invalid = |message: &str| ApiError::bad_request("invalid_request", message);
    if !(1..=MAX_LISTENING_SECONDS).contains(&seconds) {
        return Err(invalid("seconds must be between 1 and 3600."));
    }
    if client_id.is_some_and(|id| id.is_empty() || id.chars().count() > MAX_CLIENT_ID_CHARS) {
        return Err(invalid("client_id must have 1 to 64 characters."));
    }
    let started_at = started_at.unwrap_or(now - seconds);
    if started_at < 0 {
        return Err(invalid("started_at must be unix seconds."));
    }
    Ok(started_at.min(now))
}

/// Add a chunk of listening time (for the hours-listened stats).
#[utoipa::path(
    post, path = "/api/v1/items/{id}/listening", operation_id = "add_listening", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    request_body = ListeningRequest,
    responses(
        (status = 201, description = "Stored", body = ListeningInfo),
        (status = 200, description = "Already stored (same `client_id`)", body = ListeningInfo),
        (status = 400, description = "`seconds` outside 1..3600 or a bad `client_id` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn add_listening(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
    ApiJson(body): ApiJson<ListeningRequest>,
) -> Result<(StatusCode, Json<ListeningInfo>), ApiError> {
    item_kind(&state, &user.access, item_id).await?;
    let now = unix_now();
    let started_at = check_chunk(
        body.seconds,
        body.started_at,
        body.client_id.as_deref(),
        now,
    )?;
    let new = NewListening {
        started_at,
        seconds: body.seconds,
        device_id: Some(user.device_id),
        client_id: body.client_id,
    };
    let (row, created) = progress::add_listening(&state.db, user.id, item_id, &new).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(ListeningInfo {
            id: row.id,
            item_id: row.item_id,
            started_at: row.started_at,
            seconds: row.seconds,
        }),
    ))
}

/// A chunk of reading time.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReadingRequest {
    /// How long the chunk lasted, 1 to 3600 seconds.
    pub seconds: i64,
    /// When the chunk started, unix seconds (default: `seconds` before now). A time in the
    /// future is stored as now.
    pub started_at: Option<i64>,
    /// How many words the pages read in it had, 0 to 100,000; null where the text is not known
    /// (comics).
    pub words: Option<i64>,
    /// Chosen by the client, at most 64 characters, as for listening.
    pub client_id: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReadingInfo {
    pub id: i64,
    pub item_id: i64,
    pub started_at: i64,
    pub seconds: i64,
    pub words: Option<i64>,
}

/// Add a chunk of reading time (for the hours-read stats and the calendar).
#[utoipa::path(
    post, path = "/api/v1/items/{id}/reading", operation_id = "add_reading", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    request_body = ReadingRequest,
    responses(
        (status = 201, description = "Stored", body = ReadingInfo),
        (status = 200, description = "Already stored (same `client_id`)", body = ReadingInfo),
        (status = 400, description = "`seconds`, `words`, `started_at` or `client_id` out of bounds (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn add_reading(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
    ApiJson(body): ApiJson<ReadingRequest>,
) -> Result<(StatusCode, Json<ReadingInfo>), ApiError> {
    item_kind(&state, &user.access, item_id).await?;
    let now = unix_now();
    let started_at = check_chunk(
        body.seconds,
        body.started_at,
        body.client_id.as_deref(),
        now,
    )?;
    if body
        .words
        .is_some_and(|w| !(0..=MAX_READING_WORDS).contains(&w))
    {
        return Err(ApiError::bad_request(
            "invalid_request",
            "words must be between 0 and 100000.",
        ));
    }
    let new = NewReading {
        started_at,
        seconds: body.seconds,
        words: body.words,
        device_id: Some(user.device_id),
        client_id: body.client_id,
    };
    let (row, created) = progress::add_reading(&state.db, user.id, item_id, &new).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(ReadingInfo {
            id: row.id,
            item_id: row.item_id,
            started_at: row.started_at,
            seconds: row.seconds,
            words: row.words,
        }),
    ))
}

/// One entry of the Continue row.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContinueEntry {
    pub item_id: i64,
    pub work_id: i64,
    pub kind: ItemKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub authors: Vec<ContributorInfo>,
    /// `/api/v1/works/{id}/cover` when the work has a cover.
    pub cover_url: Option<String>,
    /// 0 to 100.
    pub percent: f64,
    /// Audio: seconds from the start.
    pub position_s: Option<f64>,
    /// Audio: total length in seconds.
    pub duration_s: Option<f64>,
    /// When the position was last updated (unix seconds).
    pub updated_at: i64,
    /// You hid the work (only listed with `include_hidden=true`).
    pub hidden: bool,
    /// The volume before this one was finished, and this one is to be opened at its beginning, also
    /// when there is a place in it of an earlier reading. `percent` is 0, and `updated_at` is when
    /// the volume before it was read.
    pub next: bool,
    /// The other format of the book, when you used it in the last 14 days too.
    pub other: Option<ContinueOther>,
}

/// The ebook of a book you listen to, or the audiobook of one you read.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContinueOther {
    pub item_id: i64,
    pub kind: ItemKind,
    /// 0 to 100.
    pub percent: f64,
    /// Audio: seconds from the start.
    pub position_s: Option<f64>,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContinueQuery {
    /// How many entries, 1 to 50 (default 12).
    limit: Option<i64>,
    /// Also list the works you hid (marked `hidden`). Default false.
    include_hidden: Option<bool>,
}

/// What the signed-in user goes on with, most recently read first: one entry for each series and for
/// each book of none, of the last 14 days, and always the 3 latest. Of a series it is the volume read
/// last; when that one is finished, the volume after it (`next`).
#[utoipa::path(
    get, path = "/api/v1/continue", operation_id = "list_continue", tag = "progress",
    security(("bearer" = []), ("cookie" = [])),
    params(ContinueQuery),
    responses(
        (status = 200, body = Vec<ContinueEntry>),
        (status = 400, description = "Bad `limit` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn continue_list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ContinueQuery>,
) -> Result<Json<Vec<ContinueEntry>>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_CONTINUE);
    if limit < 1 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "limit must be at least 1.",
        ));
    }
    let rows = progress::continue_list(
        &state.db,
        &user.access,
        query.include_hidden.unwrap_or(false),
        limit.min(MAX_CONTINUE),
        unix_now(),
    )
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|e| ContinueEntry {
                item_id: e.item_id,
                work_id: e.work_id,
                kind: e.kind.into(),
                title: e.title,
                subtitle: e.subtitle,
                authors: e.authors.into_iter().map(Into::into).collect(),
                cover_url: e
                    .has_cover
                    .then(|| format!("/api/v1/works/{}/cover", e.work_id)),
                percent: e.percent,
                position_s: e.position_s,
                duration_s: e.item_duration_s,
                updated_at: e.updated_at,
                hidden: e.hidden,
                next: e.next,
                other: e.other.map(|o| ContinueOther {
                    item_id: o.item_id,
                    kind: o.kind.into(),
                    percent: o.percent,
                    position_s: o.position_s,
                    updated_at: o.updated_at,
                }),
            })
            .collect(),
    ))
}

/// A chapter of an audiobook, or a table of contents entry of an EPUB.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChapterInfo {
    pub position: i64,
    pub title: String,
    /// Audiobooks: seconds from the start of the whole audiobook (the first file).
    pub start_s: Option<f64>,
    /// EPUB: the target inside the book.
    pub href: Option<String>,
}

/// The chapters of an item, in order (empty when the file has none).
#[utoipa::path(
    get, path = "/api/v1/items/{id}/chapters", operation_id = "list_item_chapters", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    responses(
        (status = 200, body = Vec<ChapterInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn chapters(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
) -> Result<Json<Vec<ChapterInfo>>, ApiError> {
    item_kind(&state, &user.access, item_id).await?;
    let rows = items::chapters(&state.db, item_id).await?;
    Ok(Json(
        rows.into_iter()
            .map(|c| ChapterInfo {
                position: c.position,
                title: c.title,
                start_s: c.start_s,
                href: c.href,
            })
            .collect(),
    ))
}
