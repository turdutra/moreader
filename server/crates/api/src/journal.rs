//! The Journal (ADR 0023): the timeline, the stats strip, "I read this before", the reading goal
//! and the Markdown export of the whole journal.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use db::clippings::{self, Clipping, Preview};
use db::dates::{self, date_of_unix};
use db::journal::{self, Clipped, Entry, JournalFilter, JournalWork};
use db::reads::{DatePrecision as DbPrecision, ReadStatus as DbStatus};
use db::reviews::{self, NewReview, Review};
use db::stats;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::{IntoParams, ToSchema};

use crate::annotations::invalid;
use crate::clippings::{ClippingKind, ClippingRect};
use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::export::{block, clock, line, markdown_attachment};
use crate::me::{ReadWork, check_year};
use crate::reviews::{ReadFormat, ReadInfo, ReadStatus, ReviewInfo};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::works::ItemKind;

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 500;

impl From<JournalWork> for ReadWork {
    fn from(w: JournalWork) -> Self {
        Self {
            cover_url: w.has_cover.then(|| format!("/api/v1/works/{}/cover", w.id)),
            id: w.id,
            title: w.title,
            gone: w.gone,
            genres: w.genres,
            language: w.language,
            authors: w.authors.into_iter().map(Into::into).collect(),
            series: w.series.map(Into::into),
            kinds: w.kinds.into_iter().map(Into::into).collect(),
        }
    }
}

/// Where you are in a book you are reading: its most recently read item.
#[derive(Debug, Serialize, ToSchema)]
pub struct JournalProgress {
    pub item_id: i64,
    pub item_kind: ItemKind,
    /// 0 to 100.
    pub percent: f64,
    /// Unix seconds.
    pub updated_at: i64,
}

/// The longest excerpt of a quote or a note, in characters.
const EXCERPT_CHARS: usize = 200;

/// A clipping in short, on a card of the Journal. Its clippings page is
/// `/journal/works/<work_id>/clippings`.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClippingPreview {
    pub id: String,
    pub kind: ClippingKind,
    /// The start of a quote; in `matched_clipping`, the words around the match.
    pub text: Option<String>,
    /// The same for the note.
    pub note: Option<String>,
    /// The file it is in; null once that file is gone.
    pub item_id: Option<i64>,
    pub item_kind: Option<ItemKind>,
    /// The page of a page or region, 0 is the first.
    pub page_index: Option<i64>,
    /// The part of the page (or image) of a region.
    pub rect: Option<ClippingRect>,
    /// Where a moment starts, in seconds.
    pub position_s: Option<f64>,
    /// Unix seconds.
    pub created_at: i64,
}

/// `text` as words cut to [`EXCERPT_CHARS`], starting at the beginning or, when `q` (folded) is
/// in it, a little before the first match.
fn excerpt(text: &str, q: Option<&str>) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut start = 0;
    if let Some(q) = q.filter(|q| !q.is_empty()) {
        // The folded text, and where each word begins in it.
        let mut folded = String::new();
        let mut begins = Vec::with_capacity(words.len());
        for word in &words {
            let word = domain::link::fold(word);
            if !folded.is_empty() && !word.is_empty() {
                folded.push(' ');
            }
            begins.push(folded.len());
            folded.push_str(&word);
        }
        if let Some(at) = folded.find(q) {
            let word = begins.partition_point(|b| *b <= at).saturating_sub(1);
            start = word.saturating_sub(5);
        }
    }
    let joined = words[start..].join(" ");
    let mut out: String = joined.chars().take(EXCERPT_CHARS).collect();
    if joined.chars().count() > EXCERPT_CHARS {
        out.push('…');
    }
    if start > 0 {
        out.insert(0, '…');
    }
    out
}

fn preview(p: Preview, q: Option<&str>) -> ClippingPreview {
    let rect = match (p.rect_x, p.rect_y, p.rect_w, p.rect_h) {
        (Some(x), Some(y), Some(w), Some(h)) => Some(ClippingRect { x, y, w, h }),
        _ => None,
    };
    ClippingPreview {
        kind: ClippingKind::from_column(&p.kind),
        text: p.quote.map(|t| excerpt(&t, q)),
        note: p.note.map(|t| excerpt(&t, q)),
        item_kind: p
            .item_kind
            .and_then(|k| db::ItemKind::try_from(k).ok())
            .map(Into::into),
        item_id: p.item_id,
        page_index: p.page_index,
        rect,
        position_s: p.position_s,
        created_at: p.created_at,
        id: p.id,
    }
}

fn previews(list: Vec<Preview>) -> Vec<ClippingPreview> {
    list.into_iter().map(|p| preview(p, None)).collect()
}

/// One read in your Journal. Its address in the clients is `read.id` (`/journal?read=<id>`).
#[derive(Debug, Serialize, ToSchema)]
pub struct JournalEntry {
    pub read: ReadInfo,
    /// The day it is filed under (`YYYY-MM-DD`): when it ended, else started, else was added.
    /// Null: unknown date, shown under "Earlier". With `read.date_precision` = `month`, only the
    /// month counts.
    pub date: Option<String>,
    pub work: ReadWork,
    /// Your rating and review of the book, on **one** entry only: the newest finished or
    /// abandoned read (the open read if there is none).
    pub review: Option<ReviewInfo>,
    /// The book has a review, on this entry or another: do not offer "Write a review".
    pub has_review: bool,
    /// How many clippings of the book you have.
    pub clippings: i64,
    /// Up to three of them, newest first.
    pub clipping_previews: Vec<ClippingPreview>,
    /// With `q`: the newest clipping whose quote or note matches.
    pub matched_clipping: Option<ClippingPreview>,
    /// The place of this entry among all matching entries (`items` and `clipped` together, 0 is
    /// the newest): sort the two lists by it. 0 in `reading_now`.
    pub position: i64,
    /// Only in `reading_now`, and only when a position was saved.
    pub progress: Option<JournalProgress>,
}

fn journal_entry(e: Entry, q: Option<&str>) -> JournalEntry {
    JournalEntry {
        read: e.read.into(),
        date: e.date,
        work: e.work.into(),
        review: e.review.map(Into::into),
        has_review: e.has_review,
        clippings: e.clippings,
        clipping_previews: previews(e.previews),
        matched_clipping: e.matched.map(|p| preview(p, q)),
        position: e.position,
        progress: e.progress.map(|p| JournalProgress {
            item_id: p.item_id,
            item_kind: p.item_kind.into(),
            percent: p.percent,
            updated_at: p.updated_at,
        }),
    }
}

/// A book you have clippings of and never marked as read: a card without a reading status.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClippedBook {
    pub work: ReadWork,
    /// The day of the newest clipping (`YYYY-MM-DD`, UTC): where it is filed.
    pub date: String,
    /// When the newest clipping was made, unix seconds.
    pub clipped_at: i64,
    pub review: Option<ReviewInfo>,
    pub has_review: bool,
    pub clippings: i64,
    /// Up to three, newest first.
    pub clipping_previews: Vec<ClippingPreview>,
    /// With `q`: the newest clipping whose quote or note matches.
    pub matched_clipping: Option<ClippingPreview>,
    /// As `JournalEntry.position`.
    pub position: i64,
}

fn clipped_book(c: Clipped, q: Option<&str>) -> ClippedBook {
    ClippedBook {
        work: c.work.into(),
        date: c.date,
        clipped_at: c.clipped_at,
        has_review: c.review.is_some(),
        review: c.review.map(Into::into),
        clippings: c.clippings,
        clipping_previews: previews(c.previews),
        matched_clipping: c.matched.map(|p| preview(p, q)),
        position: c.position,
    }
}

/// A review of a book that has no read to carry it (a rating given before the Journal, or from
/// the book page). Show it under "Earlier"; `POST /api/v1/works/{id}/journal-review` gives it a
/// read.
#[derive(Debug, Serialize, ToSchema)]
pub struct UnreadReview {
    pub work: ReadWork,
    pub review: ReviewInfo,
    pub clippings: i64,
    pub clipping_previews: Vec<ClippingPreview>,
    pub matched_clipping: Option<ClippingPreview>,
}

/// A page of your Journal.
#[derive(Debug, Serialize, ToSchema)]
pub struct JournalPage {
    /// How many reads match in all.
    pub total: i64,
    pub limit: i64,
    /// Where this page starts (with `read`, the page that read is on).
    pub offset: i64,
    /// Finished and abandoned reads, newest first; unknown dates last. A re-read is another entry.
    pub items: Vec<JournalEntry>,
    /// Only with `include_clipped=true`: the books on this page that have clippings and no
    /// read. They share `total`, `limit` and `offset` with `items`; order both by `position`.
    pub clipped: Vec<ClippedBook>,
    /// Books you are reading (open reads with status `reading`). The filters do not apply.
    pub reading_now: Vec<JournalEntry>,
    /// Not paged. Empty when `year` or `status` is given.
    pub reviews_without_read: Vec<UnreadReview>,
    /// The years that have entries, newest first (for the year filter).
    pub years: Vec<i32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct JournalQuery {
    /// Only reads of this year.
    year: Option<i32>,
    /// Only `finished` or only `abandoned`.
    status: Option<ReadStatus>,
    /// Only entries that carry a review with text.
    has_review: Option<bool>,
    /// Search titles, authors, reviews, quotes and notes (case and accents do not matter).
    q: Option<String>,
    /// Page size, 1 to 500 (default 50).
    limit: Option<i64>,
    /// How many to skip (default 0).
    offset: Option<i64>,
    /// Also put the books with clippings and no read in the timeline (`clipped`). They are
    /// then left out of `reviews_without_read`. Default false (older clients).
    include_clipped: Option<bool>,
    /// A read id (from a link): answer with the page that has it. `offset` is then used only if
    /// the filters leave the read out.
    read: Option<i64>,
}

/// Your Journal: the timeline of what you read, with your reviews, and what you are reading.
#[utoipa::path(
    get, path = "/api/v1/me/journal", operation_id = "get_my_journal", tag = "journal",
    security(("bearer" = []), ("cookie" = [])),
    params(JournalQuery),
    responses(
        (status = 200, body = JournalPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "`read` is not a read of yours", body = ErrorBody),
    )
)]
pub(crate) async fn timeline(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<JournalQuery>,
) -> Result<Json<JournalPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(invalid("limit must be at least 1 and offset at least 0."));
    }
    let limit = limit.min(MAX_LIMIT);
    let status = match query.status {
        None => None,
        Some(ReadStatus::Finished) => Some(DbStatus::Finished),
        Some(ReadStatus::Abandoned) => Some(DbStatus::Abandoned),
        Some(_) => return Err(invalid("status is `finished` or `abandoned`.")),
    };
    let filter = JournalFilter {
        year: query.year.map(check_year).transpose()?,
        status,
        has_review: query.has_review.unwrap_or(false),
        q: query.q.as_deref(),
        include_clipped: query.include_clipped.unwrap_or(false),
    };
    let q = filter
        .q
        .filter(|q| !q.trim().is_empty())
        .map(domain::link::fold);
    let q = q.as_deref();
    let found = journal::timeline(&state.db, &user.access, &filter, limit, offset, query.read)
        .await?
        .ok_or_else(|| ApiError::not_found("No such read."))?;
    Ok(Json(JournalPage {
        total: found.total,
        limit,
        offset: found.offset,
        items: found
            .entries
            .into_iter()
            .map(|e| journal_entry(e, q))
            .collect(),
        clipped: found
            .clipped
            .into_iter()
            .map(|c| clipped_book(c, q))
            .collect(),
        reading_now: found
            .reading_now
            .into_iter()
            .map(|e| journal_entry(e, q))
            .collect(),
        reviews_without_read: found
            .without_read
            .into_iter()
            .map(|u| UnreadReview {
                work: u.work.into(),
                review: u.review.into(),
                clippings: u.clippings,
                clipping_previews: previews(u.previews),
                matched_clipping: u.matched.map(|p| preview(p, q)),
            })
            .collect(),
        years: found.years,
    }))
}

/// The stats strip of a year. The full charts are `GET /api/v1/me/stats`.
#[derive(Debug, Serialize, ToSchema)]
pub struct JournalSummary {
    pub year: i32,
    /// Finished reads with a date in the year (a re-read counts again).
    pub books_finished: i64,
    pub distinct_works: i64,
    pub pages_read: i64,
    pub hours_listened: f64,
    /// Hours the readers timed (ADR 0039).
    pub hours_read: f64,
    /// Mean rating, in stars, of the books finished that year; null without ratings.
    pub average_rating: Option<f64>,
    pub rating_count: i64,
    /// Your reading goal for the year (books), if you set one.
    pub goal: Option<i64>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SummaryQuery {
    /// Default: the current year in your time zone.
    year: Option<i32>,
    /// Your time zone in minutes east of UTC, from -840 to 840 (default 0), as in
    /// `GET /api/v1/me/stats`.
    tz_offset_minutes: Option<i32>,
}

/// The numbers above the timeline.
#[utoipa::path(
    get, path = "/api/v1/me/journal/summary", operation_id = "get_my_journal_summary", tag = "journal",
    security(("bearer" = []), ("cookie" = [])),
    params(SummaryQuery),
    responses(
        (status = 200, body = JournalSummary),
        (status = 400, description = "Bad year or `tz_offset_minutes` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn summary(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<SummaryQuery>,
) -> Result<Json<JournalSummary>, ApiError> {
    let tz = query.tz_offset_minutes.unwrap_or(0);
    if !stats::TZ_OFFSET_RANGE_MINUTES.contains(&tz) {
        return Err(invalid("tz_offset_minutes must be between -840 and 840."));
    }
    let year = match query.year {
        Some(year) => check_year(year)?,
        None => dates::year_of_unix(unix_now() + i64::from(tz) * 60).clamp(1000, 9999),
    };
    let s = stats::year_with_offset(&state.db, &user.access, year, tz).await?;
    Ok(Json(JournalSummary {
        year,
        books_finished: s.books_finished,
        distinct_works: s.distinct_works,
        pages_read: s.pages_read,
        hours_listened: s.hours_listened,
        hours_read: s.hours_read,
        average_rating: s.average_rating,
        rating_count: s.rating_count,
        goal: journal::goal(&state.db, user.id, year).await?,
    }))
}

/// A review of a book read before the Journal, with when it was read.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PastReadRequest {
    /// 1 to 10 (half stars), or null. A review needs a rating or some text.
    pub rating_half_stars: Option<i64>,
    /// Plain text, at most 20000 characters. Default empty.
    #[serde(default)]
    pub body: String,
    /// When it was read: give `year` and `month`, or neither for "I don't remember".
    pub year: Option<i32>,
    /// 1 to 12.
    pub month: Option<u32>,
    pub format_hint: Option<ReadFormat>,
}

/// The read and the review that were written.
#[derive(Debug, Serialize, ToSchema)]
pub struct PastReadResponse {
    pub read: ReadInfo,
    pub review: ReviewInfo,
}

/// Write a review of a book that has no finished read: creates the read (of that month, or of
/// unknown date) and the review together. A review the book already has is replaced.
#[utoipa::path(
    post, path = "/api/v1/works/{id}/journal-review", operation_id = "create_past_read_review", tag = "journal",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    request_body = PastReadRequest,
    responses(
        (status = 201, body = PastReadResponse),
        (status = 400, description = "Bad rating, text or month, or a month without a year (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
        (status = 409, description = "The book already has a finished or abandoned read (`read_exists`): write the review with `PUT /api/v1/works/{id}/review`", body = ErrorBody),
    )
)]
pub(crate) async fn past_read(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiJson(req): ApiJson<PastReadRequest>,
) -> Result<(StatusCode, Json<PastReadResponse>), ApiError> {
    let review = NewReview {
        rating_half_stars: req.rating_half_stars,
        body: req.body,
    };
    reviews::normalize(&review)?;
    let when = match (req.year, req.month) {
        (None, None) => None,
        (Some(year), Some(month)) if (1..=12).contains(&month) => Some((check_year(year)?, month)),
        _ => {
            return Err(invalid(
                "Give year and month (1 to 12), or neither if you do not remember.",
            ));
        }
    };
    crate::access::require_own_work(&state, &user.access, work_id).await?;
    let (read, review) = journal::add_past_read(
        &state.db,
        user.id,
        work_id,
        when,
        req.format_hint.map(Into::into),
        &review,
        unix_now(),
    )
    .await
    .map_err(|e| match e {
        db::Error::Conflict => ApiError::conflict(
            "read_exists",
            "This book is already in your Journal: write the review there.",
        ),
        other => other.into(),
    })?;
    Ok((
        StatusCode::CREATED,
        Json(PastReadResponse {
            read: read.into(),
            review: review.into(),
        }),
    ))
}

/// How many books you want to finish in a year.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadingGoal {
    pub year: i32,
    /// Null: no goal.
    pub books: Option<i64>,
}

/// What `PUT /api/v1/me/reading-goals/{year}` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReadingGoalRequest {
    /// 1 to 10000, or null to remove the goal.
    pub books: Option<i64>,
}

/// Your reading goal for a year.
#[utoipa::path(
    get, path = "/api/v1/me/reading-goals/{year}", operation_id = "get_reading_goal", tag = "journal",
    security(("bearer" = []), ("cookie" = [])),
    params(("year" = i32, Path, description = "Year")),
    responses(
        (status = 200, body = ReadingGoal),
        (status = 400, description = "Bad year (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn get_goal(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(year): ApiPath<i32>,
) -> Result<Json<ReadingGoal>, ApiError> {
    let year = check_year(year)?;
    Ok(Json(ReadingGoal {
        year,
        books: journal::goal(&state.db, user.id, year).await?,
    }))
}

/// Set or remove your reading goal for a year.
#[utoipa::path(
    put, path = "/api/v1/me/reading-goals/{year}", operation_id = "put_reading_goal", tag = "journal",
    security(("bearer" = []), ("cookie" = [])),
    params(("year" = i32, Path, description = "Year")),
    request_body = ReadingGoalRequest,
    responses(
        (status = 200, body = ReadingGoal),
        (status = 400, description = "Bad year or number (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
    )
)]
pub(crate) async fn put_goal(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(year): ApiPath<i32>,
    ApiJson(req): ApiJson<ReadingGoalRequest>,
) -> Result<Json<ReadingGoal>, ApiError> {
    let year = check_year(year)?;
    journal::set_goal(&state.db, user.id, year, req.books, unix_now()).await?;
    Ok(Json(ReadingGoal {
        year,
        books: req.books,
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// Only the books with a read in this year. Default: everything.
    year: Option<i32>,
}

/// Your Journal as a Markdown file: per book its reads, your rating and review, and your
/// clippings (quotes with notes, moments as timestamps, pages and regions by page number).
#[utoipa::path(
    get, path = "/api/v1/me/journal/export.md", operation_id = "export_my_journal", tag = "journal",
    security(("bearer" = []), ("cookie" = [])),
    params(ExportQuery),
    responses(
        (status = 200, description = "A UTF-8 Markdown document, as an attachment", body = String, content_type = "text/markdown"),
        (status = 400, description = "Bad year (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn export(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ExportQuery>,
) -> Result<Response, ApiError> {
    let year = query.year.map(check_year).transpose()?;
    let filter = JournalFilter {
        year,
        ..JournalFilter::default()
    };
    let found = journal::timeline(&state.db, &user.access, &filter, i64::MAX, 0, None)
        .await?
        .ok_or_else(|| ApiError::internal("no journal without a read asked for"))?;
    let all = clippings::all(&state.db, &user.access).await?;
    let ids: Vec<i64> = all.iter().map(|c| c.work_id).collect();
    let others = journal::works(&state.db, &user.access, &ids).await?;
    let mut books = gather(found, all, others, year.is_some());
    // The review is carried by the newest read; when that one is outside the chosen year, the
    // book's export still has it.
    for book in &mut books {
        if book.review.is_none() && year.is_some() {
            book.review = reviews::get(&state.db, user.id, book.work.id).await?;
        }
    }
    let title = match year {
        Some(year) => format!("Journal {year}"),
        None => "Journal".to_owned(),
    };
    markdown_attachment(render(&title, &books), &format!("{title}.md"))
}

/// One book of the export.
struct Book {
    work: JournalWork,
    reads: Vec<db::reads::Read>,
    review: Option<Review>,
    clippings: Vec<Clipping>,
}

/// The books in the order of the Journal: by their newest read, then what is being read, then
/// reviews and clippings of books with no read (left out of the export of one year).
fn gather(
    found: journal::Timeline,
    clippings: Vec<Clipping>,
    mut others: HashMap<i64, JournalWork>,
    one_year: bool,
) -> Vec<Book> {
    let mut books: Vec<Book> = Vec::new();
    let mut at: HashMap<i64, usize> = HashMap::new();
    let mut book = |books: &mut Vec<Book>, work: JournalWork| -> usize {
        *at.entry(work.id).or_insert_with(|| {
            books.push(Book {
                work,
                reads: Vec::new(),
                review: None,
                clippings: Vec::new(),
            });
            books.len() - 1
        })
    };
    let reading = if one_year {
        Vec::new()
    } else {
        found.reading_now
    };
    for entry in found.entries.into_iter().chain(reading) {
        let i = book(&mut books, entry.work);
        books[i].reads.push(entry.read);
        if entry.review.is_some() {
            books[i].review = entry.review;
        }
    }
    for unread in found.without_read {
        let i = book(&mut books, unread.work);
        books[i].review = Some(unread.review);
    }
    let listed: HashSet<i64> = books.iter().map(|b| b.work.id).collect();
    for clipping in clippings {
        if one_year && !listed.contains(&clipping.work_id) {
            continue;
        }
        let work = match others.remove(&clipping.work_id) {
            Some(work) => work,
            // Already moved out for an earlier clipping of the same book, which listed it.
            None => match books.iter().find(|b| b.work.id == clipping.work_id) {
                Some(b) => b.work.clone(),
                None => continue,
            },
        };
        let i = book(&mut books, work);
        books[i].clippings.push(clipping);
    }
    books
}

fn render(title: &str, books: &[Book]) -> String {
    let mut out = format!("# {title}\n");
    if books.is_empty() {
        out.push_str("\nNothing here yet.\n");
        return out;
    }
    for book in books {
        let _ = write!(out, "\n## {}\n", line(&book.work.title));
        let authors: Vec<String> = book
            .work
            .authors
            .iter()
            .filter(|a| a.role == db::ContributorRole::Author)
            .map(|a| line(&a.name))
            .collect();
        if !authors.is_empty() {
            let _ = write!(out, "\n{}\n", authors.join(", "));
        }
        if !book.reads.is_empty() {
            out.push('\n');
            for read in &book.reads {
                let _ = writeln!(out, "- {}", read_line(read));
            }
        }
        if let Some(review) = &book.review {
            if let Some(half) = review.rating_half_stars {
                let _ = write!(out, "\n★ {} / 5\n", f64::from(half as i32) / 2.0);
            }
            let body = block(&review.body);
            if !body.is_empty() {
                let _ = write!(out, "\n{body}\n");
            }
        }
        if !book.clippings.is_empty() {
            out.push_str("\n### Clippings\n");
            for clipping in &book.clippings {
                render_clipping(&mut out, clipping);
            }
        }
    }
    out
}

fn read_line(read: &db::reads::Read) -> String {
    let verb = match read.status {
        DbStatus::Finished => "Finished",
        DbStatus::Abandoned => "Abandoned",
        DbStatus::Reading => "Reading",
        DbStatus::Want => "Want to read",
    };
    let end = read.finished_on.as_deref();
    match read.date_precision {
        DbPrecision::Unknown => format!("{verb} earlier (date unknown)"),
        DbPrecision::Month => {
            let month = end.and_then(|d| d.get(..7)).unwrap_or("");
            match read.started_on.as_deref() {
                Some(start) => format!("{verb} {month} (started {start})"),
                None => format!("{verb} {month}"),
            }
        }
        DbPrecision::Day => match (read.started_on.as_deref(), end) {
            (Some(start), Some(end)) => format!("{verb} {end} (started {start})"),
            (None, Some(end)) => format!("{verb} {end}"),
            (Some(start), None) if read.status == DbStatus::Reading => {
                format!("{verb} since {start}")
            }
            (Some(start), None) => format!("{verb} (started {start})"),
            (None, None) => verb.to_owned(),
        },
    }
}

fn render_clipping(out: &mut String, c: &Clipping) {
    let date = date_of_unix(c.created_at);
    let note = c.note.as_deref().map(block).filter(|n| !n.is_empty());
    let page = c.page_index.map(|i| i + 1);
    if c.kind == "quote" {
        out.push('\n');
        for quoted in block(c.quote.as_deref().unwrap_or_default()).lines() {
            if quoted.is_empty() {
                out.push_str(">\n");
            } else {
                let _ = writeln!(out, "> {quoted}");
            }
        }
        if let Some(note) = note {
            let _ = write!(out, "\n{note}\n");
        }
        let locator: Value = c
            .locator_json
            .as_deref()
            .and_then(|l| serde_json::from_str(l).ok())
            .unwrap_or(Value::Null);
        let chapter = locator
            .get("title")
            .and_then(Value::as_str)
            .map(line)
            .filter(|t| !t.is_empty());
        let meta: Vec<String> = chapter.into_iter().chain([date]).collect();
        let _ = write!(out, "\n*{}*\n", meta.join(" · "));
        return;
    }
    let place = match c.kind.as_str() {
        "moment" => format!(
            "**{}** ({:.0} s)",
            clock(c.position_s.unwrap_or_default()),
            c.span_s.unwrap_or_default()
        ),
        "page" => format!("**Page {}**", page.unwrap_or(1)),
        _ => match page {
            Some(page) => format!("**Page {page}, region**"),
            None => "**Image region**".to_owned(),
        },
    };
    let _ = write!(out, "\n{place} · {date}\n");
    if let Some(note) = note {
        let _ = write!(out, "\n{note}\n");
    }
}
