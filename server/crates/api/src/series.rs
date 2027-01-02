//! Series pages (ADR 0012): `GET /api/v1/series` and `GET /api/v1/series/{id}`. A series is made
//! by the scanner (ComicInfo `Series`, the file name, the folder, an EPUB's series) and holds
//! works; comics and manga are the main users, but any series shows up here.

use axum::Json;
use axum::extract::State;
use db::access::Access;
use db::comics::{ComicMatch, Target};
use db::series::{self, SeriesFilter, SeriesSort};
use db::{reads, works::Work};
use domain::completeness::{self, Totals};
use metadata::providers::anilist;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::reviews::ReadStatus;
use crate::session::AuthUser;
use crate::state::AppState;
use crate::works::{ContributorInfo, IdList, ItemKind, SourceInfo};

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;
const MAX_QUERY_CHARS: usize = 200;

/// A series as the grid shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct SeriesSummary {
    pub id: i64,
    pub name: String,
    /// How many works the series has.
    pub work_count: i64,
    /// How many of them match `kind`, `filter` and `library_id` (all of them without any):
    /// "3 of 7". Absent from older servers.
    #[schema(required = false)]
    pub matching_count: i64,
    /// The work whose cover stands for the series: the first one, in reading order, with a cover.
    pub cover_work_id: Option<i64>,
    /// `/api/v1/works/{id}/cover` of that work.
    pub cover_url: Option<String>,
    /// How many of its works you finished.
    pub finished_count: i64,
    /// The formats of its works, each once, whether or not they match. Absent from older servers.
    #[schema(required = false)]
    pub kinds: Vec<ItemKind>,
}

impl From<db::series::SeriesRow> for SeriesSummary {
    fn from(row: db::series::SeriesRow) -> Self {
        Self {
            cover_url: row
                .cover_work_id
                .map(|id| format!("/api/v1/works/{id}/cover")),
            id: row.id,
            name: row.name,
            work_count: row.work_count,
            matching_count: row.matching_count,
            cover_work_id: row.cover_work_id,
            finished_count: row.finished_count,
            kinds: row.kinds.into_iter().map(Into::into).collect(),
        }
    }
}

/// One page of the list of series.
#[derive(Debug, Serialize, ToSchema)]
pub struct SeriesPage {
    /// How many series match in all, not only on this page.
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<SeriesSummary>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListSeriesQuery {
    /// Page size, 1 to 200 (default 50).
    limit: Option<i64>,
    /// How many series to skip (default 0).
    offset: Option<i64>,
    /// Every word must appear in the name of the series, ignoring case.
    q: Option<String>,
    /// Only series with a work that has an item in this library.
    library_id: Option<i64>,
    /// Count the works you hid too (a series whose works are all hidden is listed only then).
    include_hidden: Option<bool>,
    /// As on `GET /api/v1/works`: only series with a work in this format are listed, and
    /// `matching_count` counts those works.
    kind: Option<ItemKind>,
    /// As on `GET /api/v1/works` (JSON text): only series with a matching work are listed.
    filter: Option<String>,
    /// `name` (default), `added` (a book added last first) or `last_read` (yours, latest first);
    /// a `-` in front reverses it.
    sort: Option<String>,
}

/// The series, by name or as `sort` says.
#[utoipa::path(
    get, path = "/api/v1/series", operation_id = "list_series", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(ListSeriesQuery),
    responses(
        (status = 200, body = SeriesPage),
        (status = 400, description = "Bad query parameter (`invalid_request`) or filter (`invalid_filter`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ListSeriesQuery>,
) -> Result<Json<SeriesPage>, ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "limit must be at least 1 and offset at least 0.",
        ));
    }
    let limit = limit.min(MAX_LIMIT);
    let filter = series_filter(
        &state,
        &user,
        SeriesIdsQuery {
            q: query.q,
            library_id: query.library_id,
            include_hidden: query.include_hidden,
            kind: query.kind,
            filter: query.filter,
            sort: query.sort,
        },
    )
    .await?;
    let page = series::list(&state.db, &user.access, &filter, limit, offset).await?;
    Ok(Json(SeriesPage {
        total: page.total,
        limit,
        offset,
        items: page.rows.into_iter().map(Into::into).collect(),
    }))
}

/// What `GET /api/v1/series/ids` takes: the parameters of the list, without paging.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SeriesIdsQuery {
    /// As on `GET /api/v1/series`.
    q: Option<String>,
    /// As on `GET /api/v1/series`.
    library_id: Option<i64>,
    /// As on `GET /api/v1/series`.
    include_hidden: Option<bool>,
    /// As on `GET /api/v1/series`.
    kind: Option<ItemKind>,
    /// As on `GET /api/v1/series`.
    filter: Option<String>,
    /// As on `GET /api/v1/series`.
    sort: Option<String>,
}

/// The filter of the list of series, from its parameters.
async fn series_filter(
    state: &AppState,
    user: &AuthUser,
    query: SeriesIdsQuery,
) -> Result<SeriesFilter, ApiError> {
    if query
        .q
        .as_deref()
        .is_some_and(|q| q.chars().count() > MAX_QUERY_CHARS)
    {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("q can have at most {MAX_QUERY_CHARS} characters."),
        ));
    }
    Ok(SeriesFilter {
        q: query.q,
        library_id: query.library_id,
        include_hidden: query.include_hidden.unwrap_or(false),
        kind: query.kind.map(Into::into),
        expr: crate::works::parse_expr(state, &user.access, query.filter.as_deref()).await?,
        sort: query
            .sort
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(SeriesSort::parse)
            .transpose()
            .map_err(|m| ApiError::bad_request("invalid_sort", m))?
            .unwrap_or_default(),
    })
}

/// The ids of all the series that match, in the order of the list (at most 10,000).
#[utoipa::path(
    get, path = "/api/v1/series/ids", operation_id = "list_series_ids", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(SeriesIdsQuery),
    responses(
        (status = 200, body = IdList),
        (status = 400, description = "Bad query parameter (`invalid_request`) or filter (`invalid_filter`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn ids(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<SeriesIdsQuery>,
) -> Result<Json<IdList>, ApiError> {
    let filter = series_filter(&state, &user, query).await?;
    Ok(Json(
        series::ids(&state.db, &user.access, &filter).await?.into(),
    ))
}

/// What `POST /api/v1/series/works` takes.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SeriesWorksRequest {
    /// The series, at most 500.
    pub series_ids: Vec<i64>,
    /// Also the works you hid. Default false.
    #[serde(default)]
    pub include_hidden: bool,
}

/// The answer of `POST /api/v1/series/works`.
#[derive(Debug, Serialize, ToSchema)]
pub struct SeriesWorkIds {
    /// Series by series in the order asked, each in reading order.
    pub ids: Vec<i64>,
}

const MAX_SERIES_PER_REQUEST: usize = 500;

/// The works of several series, to hide them or put them in a folder.
#[utoipa::path(
    post, path = "/api/v1/series/works", operation_id = "list_series_work_ids", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    request_body = SeriesWorksRequest,
    responses(
        (status = 200, body = SeriesWorkIds),
        (status = 400, description = "Too many series (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "A series does not exist or you cannot see it", body = ErrorBody),
    )
)]
pub(crate) async fn works(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<SeriesWorksRequest>,
) -> Result<Json<SeriesWorkIds>, ApiError> {
    if req.series_ids.len() > MAX_SERIES_PER_REQUEST {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("At most {MAX_SERIES_PER_REQUEST} series at a time."),
        ));
    }
    let ids = series::work_ids(&state.db, &user.access, &req.series_ids, req.include_hidden)
        .await?
        .ok_or_else(|| ApiError::not_found("No such series."))?;
    Ok(Json(SeriesWorkIds { ids }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SeriesQuery {
    /// Also list the works you hid (marked `hidden`). Default false.
    include_hidden: Option<bool>,
}

/// One work of a series.
#[derive(Debug, Serialize, ToSchema)]
pub struct SeriesWork {
    /// The work id.
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    /// Genre slugs (ADR 0026).
    #[schema(required = false)]
    pub genres: Vec<String>,
    /// Language code.
    pub language: Option<String>,
    pub volume_number: Option<f64>,
    pub chapter_number: Option<f64>,
    /// The last volume and chapter of a file that holds a range. Absent from older servers.
    #[schema(required = false)]
    pub volume_end: Option<f64>,
    #[schema(required = false)]
    pub chapter_end: Option<f64>,
    /// Position in the series (the volume, else the chapter), if known.
    pub series_index: Option<f64>,
    pub cover_url: Option<String>,
    pub kinds: Vec<ItemKind>,
    /// None of its files is on disk now.
    pub missing: bool,
    /// The item to open in the reader: a comic that is on disk, else any item.
    pub item_id: Option<i64>,
    /// The status of your latest read of it, if you have one.
    pub my_read_status: Option<ReadStatus>,
    /// How far you got in it, 0 to 100; null if you never opened it.
    pub progress_percent: Option<f64>,
    /// You hid it (only listed with `include_hidden=true`).
    pub hidden: bool,
}

/// A series with its works in reading order.
#[derive(Debug, Serialize, ToSchema)]
pub struct SeriesDetail {
    pub id: i64,
    pub name: String,
    pub work_count: i64,
    pub cover_work_id: Option<i64>,
    pub cover_url: Option<String>,
    pub finished_count: i64,
    /// What the series is about, plain text, or null (comics, ADR 0029).
    pub description: Option<String>,
    /// The year it started, or null.
    pub published_year: Option<i64>,
    /// Where `description` comes from, or null.
    pub source: Option<crate::works::SourceInfo>,
    /// The people credited as authors of its works (each once).
    pub authors: Vec<ContributorInfo>,
    /// The genres of its works, each once, in the order of the works.
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    /// The first age rating a work has.
    pub age_rating: Option<String>,
    /// The first reading direction a work sets (`ltr`, `rtl`, `webtoon`).
    pub reading_direction: Option<ReadingDirection>,
    /// By volume, then chapter, then title; works with neither (specials) last.
    pub works: Vec<SeriesWork>,
    /// What there is of the series and what is missing, from the works you may see; null when
    /// nothing certain can be said. Absent from older servers.
    #[schema(required = false)]
    pub completeness: Option<Completeness>,
}

/// How a series stands as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SeriesStatus {
    Ongoing,
    Finished,
    Hiatus,
    Cancelled,
}

/// What `missing`, `have` count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SeriesUnit {
    Volume,
    Chapter,
    Book,
}

/// What there is of a series and what is missing (ADR 0039).
#[derive(Debug, Serialize, ToSchema)]
pub struct Completeness {
    pub status: Option<SeriesStatus>,
    pub total_volumes: Option<i64>,
    pub total_chapters: Option<i64>,
    /// Numbers (`5`) and ranges (`7–9`) you do not have: between the first and the last one, and
    /// from 1 to the total of a finished series. Empty when that is not certain.
    pub missing: Vec<String>,
    /// What the numbers count; null when that is not certain.
    pub unit: Option<SeriesUnit>,
    /// How many different whole numbers you have; null when that is not certain.
    pub have: Option<i64>,
}

impl From<completeness::Completeness> for Completeness {
    fn from(c: completeness::Completeness) -> Self {
        Self {
            status: c.status.map(|s| match s {
                completeness::Status::Ongoing => SeriesStatus::Ongoing,
                completeness::Status::Finished => SeriesStatus::Finished,
                completeness::Status::Hiatus => SeriesStatus::Hiatus,
                completeness::Status::Cancelled => SeriesStatus::Cancelled,
            }),
            total_volumes: c.total_volumes,
            total_chapters: c.total_chapters,
            missing: c.missing,
            unit: c.unit.map(|u| match u {
                completeness::Unit::Volume => SeriesUnit::Volume,
                completeness::Unit::Chapter => SeriesUnit::Chapter,
                completeness::Unit::Book => SeriesUnit::Book,
            }),
            have: c.have,
        }
    }
}

/// The direction a comic is read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReadingDirection {
    /// Left to right.
    Ltr,
    /// Right to left (manga).
    Rtl,
    /// One long vertical scroll.
    Webtoon,
}

impl From<db::ReadingDirection> for ReadingDirection {
    fn from(d: db::ReadingDirection) -> Self {
        match d {
            db::ReadingDirection::Ltr => Self::Ltr,
            db::ReadingDirection::Rtl => Self::Rtl,
            db::ReadingDirection::Webtoon => Self::Webtoon,
        }
    }
}

impl From<ReadingDirection> for db::ReadingDirection {
    fn from(d: ReadingDirection) -> Self {
        match d {
            ReadingDirection::Ltr => Self::Ltr,
            ReadingDirection::Rtl => Self::Rtl,
            ReadingDirection::Webtoon => Self::Webtoon,
        }
    }
}

fn union(lists: impl Iterator<Item = Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in lists.flatten() {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&item)) {
            out.push(item);
        }
    }
    out
}

/// What AniList says about a series of comics (ADR 0029).
#[derive(Default)]
struct About {
    description: Option<String>,
    published_year: Option<i64>,
    source: Option<SourceInfo>,
    totals: Totals,
}

async fn about(state: &AppState, access: &Access, series_id: i64) -> Result<About, ApiError> {
    let found = db::comics::get(&state.db, Target::Series(series_id))
        .await?
        .filter(ComicMatch::is_matched);
    let candidate = found
        .as_ref()
        .and_then(|m| m.candidate_json.as_deref())
        .and_then(|json| serde_json::from_str::<matcher::Candidate>(json).ok());
    let Some((found, candidate)) = found.zip(candidate) else {
        return Ok(About::default());
    };
    // With an age limit nothing is said of an adult title, whatever its files' rating is.
    if access.has_age_limit() && anilist::is_adult(&candidate) {
        return Ok(About::default());
    }
    Ok(About {
        totals: anilist::totals(&candidate),
        source: candidate
            .description
            .as_ref()
            .and_then(|_| SourceInfo::of_comic(&found)),
        description: candidate.description,
        published_year: candidate.published_year.map(i64::from),
    })
}

/// A series and its works.
#[utoipa::path(
    get, path = "/api/v1/series/{id}", operation_id = "get_series", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Series id"), SeriesQuery),
    responses(
        (status = 200, body = SeriesDetail),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such series", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<SeriesQuery>,
) -> Result<Json<SeriesDetail>, ApiError> {
    let db = &state.db;
    let include_hidden = query.include_hidden.unwrap_or(false);
    let row = series::get(db, &user.access, id, include_hidden)
        .await?
        .ok_or_else(|| ApiError::not_found("No such series."))?;
    let rows = series::works(db, &user.access, id, include_hidden).await?;
    let ids: Vec<i64> = rows.iter().map(|w| w.work.id).collect();
    let marks = reads::marks(db, user.id, &ids).await?;
    let authors = series::authors(db, &user.access, id, 20).await?;

    let genres = union(rows.iter().map(|w| w.work.genre_list()));
    let tags = union(rows.iter().map(|w| w.work.tag_list()));
    let age_rating = rows.iter().find_map(|w| w.work.age_rating.clone());
    let reading_direction = rows.iter().find_map(|w| w.work.direction()).map(Into::into);

    let comic = rows
        .iter()
        .all(|w| w.kinds.iter().all(|k| *k == db::ItemKind::Comic));
    let about = if comic {
        about(&state, &user.access, id).await?
    } else {
        About::default()
    };

    let pieces = series::pieces(db, &user.access, id).await?;
    let completeness =
        completeness::completeness(&pieces, about.totals, domain::manga::is_edition(&row.name))
            .map(Into::into);

    let summary = SeriesSummary::from(row);
    let works = rows
        .into_iter()
        .map(|w| {
            let genres = w.work.genre_list();
            let Work {
                id,
                title,
                subtitle,
                series_index,
                volume_number,
                volume_end,
                chapter_number,
                chapter_end,
                language,
                ..
            } = w.work;
            SeriesWork {
                my_read_status: marks.get(&id).and_then(|m| m.read_status).map(Into::into),
                id,
                title,
                subtitle,
                genres,
                language,
                volume_number,
                volume_end,
                chapter_number,
                chapter_end,
                series_index,
                cover_url: w.has_cover.then(|| format!("/api/v1/works/{id}/cover")),
                kinds: w.kinds.into_iter().map(Into::into).collect(),
                missing: w.missing,
                item_id: w.item_id,
                progress_percent: w.progress_percent,
                hidden: w.hidden,
            }
        })
        .collect();
    Ok(Json(SeriesDetail {
        id: summary.id,
        name: summary.name,
        work_count: summary.work_count,
        cover_work_id: summary.cover_work_id,
        cover_url: summary.cover_url,
        finished_count: summary.finished_count,
        description: about.description,
        published_year: about.published_year,
        source: about.source,
        authors: authors.into_iter().map(Into::into).collect(),
        genres,
        tags,
        age_rating,
        reading_direction,
        works,
        completeness,
    }))
}
