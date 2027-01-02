//! The signed-in user's own data across books: reading history, statistics and the changes feed.

use axum::Json;
use axum::extract::State;
use db::reads::{ReadFilter, ReadWithWork};
use db::stats::{self, FormatCounts, ScopeStats};
use db::{
    annotations, clippings, collections, dates, hidden, hidden_libraries, reads, reviews, settings,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiQuery, ErrorBody};
use crate::reviews::{ReadInfo, ReadStatus, ReviewInfo};
use crate::session::AuthUser;
use crate::settings::AccountSettings;
use crate::state::{AppState, sync_since, sync_time, unix_now};
use crate::works::ContributorInfo;
use crate::works::{ItemKind, SeriesRef};

const DEFAULT_LIMIT: i64 = 200;
const MAX_LIMIT: i64 = 1000;

/// The work a read is about, as the history shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadWork {
    pub id: i64,
    pub title: String,
    /// `/api/v1/works/{id}/cover` when the work has a cover, else null.
    pub cover_url: Option<String>,
    /// The book's files are gone: it is in no catalogue and has no page (`GET /works/{id}` is
    /// 404). What you wrote about it stays. Absent from older servers (means false).
    #[schema(required = false)]
    pub gone: bool,
    /// Genre slugs (ADR 0026), and the language code.
    #[schema(required = false)]
    pub genres: Vec<String>,
    pub language: Option<String>,
    /// Everyone credited (authors, narrators, translators), in credit order.
    pub authors: Vec<ContributorInfo>,
    /// The series the book is in, as in the book list. Also for a gone book.
    pub series: Option<SeriesRef>,
    /// The formats of the book, as in the book list (`comic` among them: comics and manga); for
    /// a gone book those its files were, if recorded.
    #[schema(required = false)]
    pub kinds: Vec<ItemKind>,
}

/// A read and its work.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadEntry {
    pub read: ReadInfo,
    pub work: ReadWork,
}

impl From<ReadWithWork> for ReadEntry {
    fn from(r: ReadWithWork) -> Self {
        Self {
            work: ReadWork {
                id: r.read.work_id,
                title: r.title,
                cover_url: r
                    .has_cover
                    .then(|| format!("/api/v1/works/{}/cover", r.read.work_id)),
                gone: r.gone,
                genres: r.genres,
                language: r.language,
                authors: r.authors.into_iter().map(Into::into).collect(),
                series: r.series.map(Into::into),
                kinds: r.kinds.into_iter().map(Into::into).collect(),
            },
            read: r.read.into(),
        }
    }
}

/// One page of the reading history.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadPage {
    /// How many reads match in all, not only on this page.
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<ReadEntry>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HistoryQuery {
    /// Only reads with this status.
    status: Option<ReadStatus>,
    /// Only reads of this year: the year they ended, else started, else were added.
    year: Option<i32>,
    /// Page size, 1 to 1000 (default 200).
    limit: Option<i64>,
    /// How many reads to skip (default 0).
    offset: Option<i64>,
}

pub(crate) fn check_year(year: i32) -> Result<i32, ApiError> {
    if (1000..=9999).contains(&year) {
        Ok(year)
    } else {
        Err(ApiError::bad_request(
            "invalid_request",
            "year must be from 1000 to 9999.",
        ))
    }
}

/// Your reads, newest first (by the day they ended, else started, else were added).
#[utoipa::path(
    get, path = "/api/v1/me/reads", operation_id = "list_my_reads", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(HistoryQuery),
    responses(
        (status = 200, body = ReadPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn history(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<HistoryQuery>,
) -> Result<Json<ReadPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "limit must be at least 1 and offset at least 0.",
        ));
    }
    let limit = limit.min(MAX_LIMIT);
    let filter = ReadFilter {
        status: query.status.map(Into::into),
        year: query.year.map(check_year).transpose()?,
    };
    let page = reads::list(&state.db, &user.access, &filter, limit, offset).await?;
    Ok(Json(ReadPage {
        total: page.total,
        limit,
        offset,
        items: page.reads.into_iter().map(Into::into).collect(),
    }))
}

/// Finished reads in a period, by format. A read's format is its `format_hint`, else what the
/// book has (only audio: audiobook, only EPUB/PDF: ebook), else `unknown`.
#[derive(Debug, Serialize, ToSchema)]
pub struct MonthCount {
    /// 1 (January) to 12.
    pub month: u8,
    pub ebook: i64,
    pub audiobook: i64,
    pub unknown: i64,
}

/// Finished reads in a year, by format.
#[derive(Debug, Serialize, ToSchema)]
pub struct YearCount {
    pub year: i32,
    pub ebook: i64,
    pub audiobook: i64,
    pub unknown: i64,
}

/// An author and how many of their books you finished.
#[derive(Debug, Serialize, ToSchema)]
pub struct TopAuthor {
    pub id: i64,
    pub name: String,
    /// Finished reads of their books (a re-read counts again).
    pub books: i64,
}

/// A genre and how many books of it you finished.
#[derive(Debug, Serialize, ToSchema)]
pub struct GenreBooks {
    pub slug: String,
    /// Finished reads of books with this genre (a book counts in each of its genres).
    pub books: i64,
}

/// A book with your rating of it.
#[derive(Debug, Serialize, ToSchema)]
pub struct RatedBook {
    pub work_id: i64,
    pub title: String,
    pub rating_half_stars: i64,
}

/// The numbers of one scope (the chosen year, or all time).
#[derive(Debug, Serialize, ToSchema)]
pub struct ScopeInfo {
    /// Finished reads (a re-read counts again).
    pub books_finished: i64,
    /// Different books among them.
    pub distinct_works: i64,
    /// Pages of the ebooks finished (the page count of the book's EPUB/PDF, where known).
    pub pages_read: i64,
    /// Hours listened.
    pub hours_listened: f64,
    /// Hours the readers timed (ADR 0039).
    pub hours_read: f64,
    /// Your highest rated books of the scope, best first, at most 3.
    pub best_rated: Vec<RatedBook>,
    /// Mean of your ratings in stars (0.5 to 5), null without ratings. For a year: the ratings
    /// of the books you finished that year. For all time: every rating you gave.
    pub average_rating: Option<f64>,
    /// How many ratings the average and the distribution cover.
    pub rating_count: i64,
    /// Ratings by half star: 10 numbers, the first counts half stars, the last five stars.
    pub rating_distribution: Vec<i64>,
    /// Up to 10 authors, most finished reads first.
    pub top_authors: Vec<TopAuthor>,
    /// Books finished per genre, most first.
    pub genres: Vec<GenreBooks>,
}

impl From<ScopeStats> for ScopeInfo {
    fn from(s: ScopeStats) -> Self {
        Self {
            books_finished: s.books_finished,
            distinct_works: s.distinct_works,
            pages_read: s.pages_read,
            hours_listened: s.hours_listened,
            hours_read: s.hours_read,
            best_rated: s
                .best_rated
                .into_iter()
                .map(|w| RatedBook {
                    work_id: w.work_id,
                    title: w.title,
                    rating_half_stars: w.rating_half_stars,
                })
                .collect(),
            average_rating: s.average_rating,
            rating_count: s.rating_count,
            rating_distribution: s.rating_distribution.to_vec(),
            genres: s
                .genres
                .into_iter()
                .map(|(slug, books)| GenreBooks { slug, books })
                .collect(),
            top_authors: s
                .top_authors
                .into_iter()
                .map(|a| TopAuthor {
                    id: a.author_id,
                    name: a.name,
                    books: a.books,
                })
                .collect(),
        }
    }
}

/// Your reading statistics. Only `finished` reads count, in the year of their `finished_on`.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatsInfo {
    /// The year `months` and `selected` are about.
    pub year: i32,
    /// Years in which you finished something, ascending.
    pub available_years: Vec<i32>,
    /// The 12 months of `year`.
    pub months: Vec<MonthCount>,
    /// Every year from your first to your last finished read, also those with none.
    pub years: Vec<YearCount>,
    /// The numbers for `year`.
    pub selected: ScopeInfo,
    pub all_time: ScopeInfo,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StatsQuery {
    /// The year for the monthly numbers (default: the current year in your time zone).
    year: Option<i32>,
    /// Your time zone, in minutes east of UTC (UTC+2 is `120`, UTC-3 is `-180`; the browser's
    /// `-new Date().getTimezoneOffset()`), from -840 to 840. Hours listened in a year are counted
    /// from your local midnights instead of UTC ones. Default 0 (UTC).
    tz_offset_minutes: Option<i32>,
}

fn counts(c: FormatCounts) -> (i64, i64, i64) {
    (c.ebook, c.audiobook, c.unknown)
}

/// One day with something read or listened.
#[derive(Debug, Serialize, ToSchema)]
pub struct ActivityDay {
    /// `YYYY-MM-DD` in your time zone.
    pub date: String,
    /// Seconds read.
    pub read_s: i64,
    /// Seconds listened.
    pub listened_s: i64,
}

/// The days of a year, and your streaks. A day counts for a streak from one minute read and
/// listened together.
#[derive(Debug, Serialize, ToSchema)]
pub struct ActivityInfo {
    pub year: i32,
    /// The days of the year with any time, oldest first.
    pub days: Vec<ActivityDay>,
    /// Days in a row up to today (today does not break it before it is over). Not about `year`.
    pub current_streak: i64,
    /// The longest streak with a day in `year`, counted whole: it may begin the year before.
    pub longest_streak: i64,
}

/// The days you read or listened in a year.
#[utoipa::path(
    get, path = "/api/v1/me/activity", operation_id = "get_my_activity", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(StatsQuery),
    responses(
        (status = 200, body = ActivityInfo),
        (status = 400, description = "Bad year or `tz_offset_minutes` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn my_activity(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<StatsQuery>,
) -> Result<Json<ActivityInfo>, ApiError> {
    let (year, tz) = year_and_zone(&query)?;
    let a = stats::activity(&state.db, &user.access, year, tz, unix_now()).await?;
    Ok(Json(ActivityInfo {
        year,
        days: a
            .days
            .into_iter()
            .map(|d| ActivityDay {
                date: d.date,
                read_s: d.read_s,
                listened_s: d.listened_s,
            })
            .collect(),
        current_streak: a.current_streak,
        longest_streak: a.longest_streak,
    }))
}

/// The year and time zone a query asks for, checked.
fn year_and_zone(query: &StatsQuery) -> Result<(i32, i32), ApiError> {
    let tz = query.tz_offset_minutes.unwrap_or(0);
    if !stats::TZ_OFFSET_RANGE_MINUTES.contains(&tz) {
        return Err(ApiError::bad_request(
            "invalid_request",
            "tz_offset_minutes must be between -840 and 840.",
        ));
    }
    let year = match query.year {
        Some(year) => check_year(year)?,
        None => dates::year_of_unix(unix_now() + i64::from(tz) * 60).clamp(1000, 9999),
    };
    Ok((year, tz))
}

/// Your reading statistics for a year and for all time.
#[utoipa::path(
    get, path = "/api/v1/me/stats", operation_id = "get_my_stats", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(StatsQuery),
    responses(
        (status = 200, body = StatsInfo),
        (status = 400, description = "Bad year or `tz_offset_minutes` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn my_stats(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<StatsQuery>,
) -> Result<Json<StatsInfo>, ApiError> {
    let (year, tz_offset_minutes) = year_and_zone(&query)?;
    let s = stats::compute_with_offset(&state.db, &user.access, year, tz_offset_minutes).await?;
    Ok(Json(StatsInfo {
        year: s.year,
        available_years: s.available_years,
        months: (1_u8..)
            .zip(s.months)
            .map(|(month, c)| {
                let (ebook, audiobook, unknown) = counts(c);
                MonthCount {
                    month,
                    ebook,
                    audiobook,
                    unknown,
                }
            })
            .collect(),
        years: s
            .years
            .into_iter()
            .map(|(year, c)| {
                let (ebook, audiobook, unknown) = counts(c);
                YearCount {
                    year,
                    ebook,
                    audiobook,
                    unknown,
                }
            })
            .collect(),
        selected: s.selected.into(),
        all_time: s.all_time.into(),
    }))
}

/// A review in the changes feed.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewChange {
    #[serde(flatten)]
    pub review: ReviewInfo,
    /// True: it was deleted. The other fields are then empty.
    pub deleted: bool,
}

/// A read in the changes feed.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadChange {
    #[serde(flatten)]
    pub read: ReadInfo,
    /// True: it was deleted.
    pub deleted: bool,
}

/// A folder in the changes feed (yours only; folders you follow are read through the API).
#[derive(Debug, Serialize, ToSchema)]
pub struct CollectionChange {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub description: Option<String>,
    /// `folder` or `smart`.
    pub kind: String,
    pub ordered: bool,
    /// The saved filter of a smart folder, as JSON.
    #[schema(value_type = Option<Object>)]
    pub filter: Option<serde_json::Value>,
    /// `private` or `shared`.
    pub visibility: String,
    pub cover_work_id: Option<i64>,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// True: it was deleted (with everything under it).
    pub deleted: bool,
}

/// A work added to or removed from one of your folders.
#[derive(Debug, Serialize, ToSchema)]
pub struct CollectionWorkChange {
    pub collection_id: i64,
    pub work_id: i64,
    /// Its place in a reading list.
    pub position: i64,
    pub added_at: i64,
    pub updated_at: i64,
    /// True: it was removed from the folder.
    pub deleted: bool,
}

/// A work you hid or unhid.
#[derive(Debug, Serialize, ToSchema)]
pub struct HiddenChange {
    pub work_id: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// True: you unhid it.
    pub deleted: bool,
}

/// A highlight or bookmark in the changes feed.
#[derive(Debug, Serialize, ToSchema)]
pub struct AnnotationChange {
    #[serde(flatten)]
    pub annotation: crate::annotations::AnnotationInfo,
    /// True: it was deleted. The other fields are then still the last known values.
    pub deleted: bool,
}

/// Your reviews, reads, folders, hidden works, annotations and clippings that changed, and your
/// settings, for syncing a device.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChangesInfo {
    /// The server's clock 5 seconds back, unix seconds (the margin covers writes that were still
    /// waiting for the database). Use it as `since` of the next call (see the endpoint).
    pub server_time: i64,
    /// True when an admin changed what you may see at or after the `since` you sent (libraries,
    /// age limit, role). Entries that became forbidden are not sent as deletions, so a client must
    /// **drop everything it holds from this feed** (reviews, reads, folders, folder entries, hidden
    /// works, annotations, clippings; and its cached works, items, covers and downloads of books it can no
    /// longer fetch) and take this answer instead: it is complete, as if `since` were 0. Then keep
    /// `server_time` as usual. Always false for `since=0`.
    pub resync: bool,
    /// Set when the server's database was restored from an older copy (ADR 0038) and the `since` you
    /// sent is from the time that was lost. The answer is complete, as if `since` were 0, but what
    /// you hold may be the only copy of what was written after `known_until`: look for that before
    /// you replace it, and send it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restored: Option<RestoredInfo>,
    pub reviews: Vec<ReviewChange>,
    pub reads: Vec<ReadChange>,
    pub collections: Vec<CollectionChange>,
    pub collection_works: Vec<CollectionWorkChange>,
    pub hidden_works: Vec<HiddenChange>,
    pub annotations: Vec<AnnotationChange>,
    /// Your clippings (ADR 0023). Always sent; optional in the schema because older servers do
    /// not have it.
    #[schema(required = false)]
    pub clippings: Vec<ClippingChange>,
    /// The libraries you chose not to see (`GET /api/v1/me/libraries`): the whole current list
    /// every time, not only changes. Books only in these are left out of lists.
    pub hidden_libraries: Vec<i64>,
    /// Counts up whenever a comic page is hidden or shown (ADR 0039 slice 13). A client that keeps
    /// page lists (`GET /api/v1/items/{id}/pages`, whose `hidden_revision` it was) asks for them
    /// again when this is another number. Absent from older servers.
    #[schema(required = false)]
    pub hidden_pages_revision: i64,
    /// Your account's settings (`GET /api/v1/me/settings`): the current ones every time.
    pub settings: AccountSettings,
}

/// What the server still knows for sure after its database was restored from an older copy.
///
/// Until the client has taken over an answer with this, its writes may name books by ids that are
/// others' now. A client that sends the `server_time` it synced from last as the header
/// `moreader-synced` with every write is refused then: `412`, `restored`.
#[derive(Debug, Serialize, ToSchema)]
pub struct RestoredInfo {
    /// Everything stored up to this time is there (unix seconds). What changed later may be lost.
    pub known_until: i64,
    /// Items up to this id are the same books as before. A higher id you hold may be another book's now.
    pub known_item: i64,
    /// The same for works.
    pub known_work: i64,
}

impl From<db::history::Restored> for RestoredInfo {
    fn from(r: db::history::Restored) -> Self {
        Self {
            known_until: r.known_until,
            known_item: r.known_item,
            known_work: r.known_work,
        }
    }
}

/// A clipping in the changes feed.
#[derive(Debug, Serialize, ToSchema)]
pub struct ClippingChange {
    #[serde(flatten)]
    pub clipping: crate::clippings::ClippingInfo,
    /// True: it was deleted. The other fields are then still the last known values.
    pub deleted: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ChangesQuery {
    /// Unix seconds; changes at or after it are returned (default 0: everything).
    since: Option<i64>,
}

/// Your reviews and reads changed at or after `since` (unix seconds), deleted ones included as
/// tombstones, oldest change first.
///
/// To sync, remember `server_time` of an answer and send it as `since` the next time. It is
/// already 5 seconds behind the server's clock, so a write that was still in flight is not
/// missed; `since` is inclusive and a row that comes again is harmless (apply it by `work_id` for
/// reviews and by `id` for reads; the newest `updated_at` wins).
///
/// **Access changes**: this feed only carries what you may see *now*. When an admin changes your
/// access (libraries, age limit, role), what became forbidden cannot be told as a deletion, so the
/// answer has `resync: true` and is complete (as for `since=0`): drop what you hold from this feed
/// and replace it. See `resync`.
///
/// **A restored database** (ADR 0038): when `since` is from a time that this database does not know,
/// the answer has `restored` and is complete too. See there.
#[utoipa::path(
    get, path = "/api/v1/me/changes", operation_id = "get_my_changes", tag = "reviews",
    security(("bearer" = []), ("cookie" = [])),
    params(ChangesQuery),
    responses(
        (status = 200, body = ChangesInfo),
        (status = 400, description = "Bad `since` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn changes(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ChangesQuery>,
) -> Result<Json<ChangesInfo>, ApiError> {
    let since = query.since.unwrap_or(0);
    if since < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "since must be 0 or more.",
        ));
    }
    // Asked before the new time is given out: that can take a time back from a gap.
    let restored = state.db.history().lost(since).map(RestoredInfo::from);
    let server_time = sync_time(&state.db).await;
    let access = &user.access;
    // A change of access since the client's last read, or a database that is not the one it was read
    // from: answer as for `since=0` and say so.
    let resync = access.resync_needed(since);
    let since = sync_since(since, resync || restored.is_some());
    let review_rows = reviews::changed_since(&state.db, access, since).await?;
    let read_rows = reads::changed_since(&state.db, access, since).await?;
    let collection_rows = collections::changed_since(&state.db, user.id, since).await?;
    let member_rows = collections::members_changed_since(&state.db, access, since).await?;
    let hidden_rows = hidden::changed_since(&state.db, access, since).await?;
    let annotation_rows = annotations::changed_since(&state.db, access, since).await?;
    let clipping_rows = clippings::changed_since(&state.db, access, since).await?;
    let hidden_libraries = hidden_libraries::list(&state.db, access).await?;
    let stored = settings::get(&state.db, user.id).await?;
    let settings = AccountSettings::of(&state.db, stored, &user.access).await?;
    Ok(Json(ChangesInfo {
        server_time,
        resync,
        restored,
        hidden_libraries,
        hidden_pages_revision: db::repeated::revision(&state.db).await?,
        settings,
        collections: collection_rows
            .into_iter()
            .map(|c| CollectionChange {
                filter: c
                    .filter_json
                    .as_deref()
                    .and_then(|f| serde_json::from_str(f).ok()),
                deleted: c.deleted_at.is_some(),
                id: c.id,
                parent_id: c.parent_id,
                name: c.name,
                description: c.description,
                kind: c.kind,
                ordered: c.ordered,
                visibility: c.visibility,
                cover_work_id: c.cover_work_id,
                position: c.position,
                created_at: c.created_at,
                updated_at: c.updated_at,
            })
            .collect(),
        collection_works: member_rows
            .into_iter()
            .map(|m| CollectionWorkChange {
                deleted: m.deleted_at.is_some(),
                collection_id: m.collection_id,
                work_id: m.work_id,
                position: m.position,
                added_at: m.added_at,
                updated_at: m.updated_at,
            })
            .collect(),
        hidden_works: hidden_rows
            .into_iter()
            .map(|h| HiddenChange {
                deleted: h.deleted_at.is_some(),
                work_id: h.work_id,
                created_at: h.created_at,
                updated_at: h.updated_at,
            })
            .collect(),
        clippings: clipping_rows
            .into_iter()
            .map(|c| ClippingChange {
                deleted: c.deleted_at.is_some(),
                clipping: c.into(),
            })
            .collect(),
        annotations: annotation_rows
            .into_iter()
            .map(|a| AnnotationChange {
                deleted: a.deleted_at.is_some(),
                annotation: a.into(),
            })
            .collect(),
        reviews: review_rows
            .into_iter()
            .map(|r| {
                let deleted = r.deleted_at.is_some();
                ReviewChange {
                    review: r.into(),
                    deleted,
                }
            })
            .collect(),
        reads: read_rows
            .into_iter()
            .map(|r| {
                let deleted = r.deleted_at.is_some();
                ReadChange {
                    read: r.into(),
                    deleted,
                }
            })
            .collect(),
    }))
}
