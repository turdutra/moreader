//! Browsing the library: the list of works (paged, searchable) and one work in detail.

use axum::Json;
use axum::extract::State;
use db::filter::{self, Filter};
use db::works::{self, Contributor, Sort, WorkFilter};
use db::{covers, items, reads};
use metadata::providers::anilist;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::reviews::ReadStatus;
use crate::session::AuthUser;
use crate::state::AppState;

/// What a person did on a work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ContributorRole {
    Author,
    Narrator,
    Translator,
}

impl From<db::ContributorRole> for ContributorRole {
    fn from(r: db::ContributorRole) -> Self {
        match r {
            db::ContributorRole::Author => Self::Author,
            db::ContributorRole::Narrator => Self::Narrator,
            db::ContributorRole::Translator => Self::Translator,
        }
    }
}

/// The format of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Epub,
    Pdf,
    Audio,
    /// A comic or manga (a `.cbz`/`.cbr`/`.cb7`/`.cbt` archive or a folder of images): read with
    /// `GET /api/v1/items/{id}/pages`.
    Comic,
    /// `.mobi`, `.azw`, `.azw3`, `.kf8` (DRM-free).
    Mobi,
    /// `.fb2`, `.fb2.zip`.
    Fb2,
}

impl From<db::ItemKind> for ItemKind {
    fn from(k: db::ItemKind) -> Self {
        match k {
            db::ItemKind::Epub => Self::Epub,
            db::ItemKind::Pdf => Self::Pdf,
            db::ItemKind::Audio => Self::Audio,
            db::ItemKind::Comic => Self::Comic,
            db::ItemKind::Mobi => Self::Mobi,
            db::ItemKind::Fb2 => Self::Fb2,
        }
    }
}

impl From<ItemKind> for db::ItemKind {
    fn from(k: ItemKind) -> Self {
        match k {
            ItemKind::Epub => Self::Epub,
            ItemKind::Pdf => Self::Pdf,
            ItemKind::Audio => Self::Audio,
            ItemKind::Comic => Self::Comic,
            ItemKind::Mobi => Self::Mobi,
            ItemKind::Fb2 => Self::Fb2,
        }
    }
}

/// A person credited on a work.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContributorInfo {
    pub id: i64,
    pub name: String,
    pub role: ContributorRole,
}

impl From<Contributor> for ContributorInfo {
    fn from(c: Contributor) -> Self {
        Self {
            id: c.author_id,
            name: c.name,
            role: c.role.into(),
        }
    }
}

/// The series a work belongs to.
#[derive(Debug, Serialize, ToSchema)]
pub struct SeriesRef {
    pub id: i64,
    pub name: String,
    /// Position in the series (can be fractional, e.g. 2.5), if known.
    pub index: Option<f64>,
}

impl From<db::journal::InSeries> for SeriesRef {
    fn from(s: db::journal::InSeries) -> Self {
        Self {
            id: s.id,
            name: s.name,
            index: s.index,
        }
    }
}

/// A work as the list shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkSummary {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    /// Everyone credited (authors, narrators, translators), in credit order.
    pub authors: Vec<ContributorInfo>,
    pub series: Option<SeriesRef>,
    /// Genre slugs (ADR 0026), as `genre` filters them.
    #[schema(required = false)]
    pub genres: Vec<String>,
    /// Language code, e.g. `en` or `pt-br`.
    pub language: Option<String>,
    /// Comics: the volume this work is, if it is one.
    pub volume_number: Option<f64>,
    /// When it was added to the library, unix seconds (the `added` sort).
    #[schema(required = false)]
    pub added_at: i64,
    /// The year it was published (the `published` sort).
    pub published_year: Option<i64>,
    /// When you last read or listened to it, unix seconds (the `last_read` sort); null: never.
    pub last_read_at: Option<i64>,
    /// The first author's name as the `author` sort files it ("Miller, Madeline"); null without
    /// an author.
    pub author_sort: Option<String>,
    /// Comics: the chapter this work is, if it is one.
    pub chapter_number: Option<f64>,
    /// The last volume and chapter of a file that holds a range (`v01-03`). Absent from older
    /// servers.
    #[schema(required = false)]
    pub volume_end: Option<f64>,
    #[schema(required = false)]
    pub chapter_end: Option<f64>,
    /// The formats this work is available in, without repeats.
    pub kinds: Vec<ItemKind>,
    /// The libraries holding at least one item of this work that you may access, ascending. Never
    /// lists a library you cannot use.
    pub library_ids: Vec<i64>,
    /// `/api/v1/works/{id}/cover` when the work has a cover, else null.
    pub cover_url: Option<String>,
    /// True if none of its files is on disk now (they went missing or were never found).
    pub missing: bool,
    /// Your rating in half stars (1 to 10), if you gave one.
    pub my_rating_half_stars: Option<i64>,
    /// The status of your latest read of it, if you have one.
    pub my_read_status: Option<ReadStatus>,
    /// You hid it (ADR 0014). Hidden works are only listed with `include_hidden=true`.
    pub hidden: bool,
    /// Its metadata waits for a person (`match_state` `needs_review`). Only those who may
    /// identify books are told (ADR 0022): always false for other users.
    pub needs_review: bool,
}

/// A folder of yours, as a work lists the ones it is in.
#[derive(Debug, Serialize, ToSchema)]
pub struct CollectionRef {
    pub id: i64,
    pub name: String,
}

/// One page of the list of works.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkPage {
    /// How many works match in all, not only on this page.
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<WorkSummary>,
}

/// One format of a work.
#[derive(Debug, Serialize, ToSchema)]
pub struct ItemInfo {
    pub id: i64,
    pub library_id: i64,
    pub kind: ItemKind,
    /// Total length in seconds (audiobooks).
    pub duration_s: Option<f64>,
    /// Page count (PDF and EPUB, when known).
    pub pages: Option<i64>,
    /// How many files it has (`GET /api/v1/items/{id}/files`).
    pub files_count: i64,
    /// The item's files are gone from the disk (they may come back, or be removed after 30 days).
    pub missing: bool,
    /// May you delete it (`POST /api/v1/trash`, ADR 0030): you are an admin, its library allows
    /// it, and it is not a comic made of a folder of images. Absent from older servers (means
    /// false).
    #[schema(required = false)]
    pub deletable: bool,
    /// Unix seconds.
    pub added_at: i64,
}

/// Where the metadata of a work or series comes from, to be credited (ADR 0029).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SourceInfo {
    /// `anilist`.
    pub provider: String,
    /// The name to show: `AniList`.
    pub name: String,
    /// The https page of the entry there.
    pub url: String,
}

impl SourceInfo {
    /// The credit for a comic match, when the answer names a page on anilist.co.
    pub(crate) fn of_comic(found: &db::comics::ComicMatch) -> Option<Self> {
        let json = found.candidate_json.as_deref()?;
        let candidate: matcher::Candidate = serde_json::from_str(json).ok()?;
        Some(Self {
            provider: anilist::NAME.to_owned(),
            name: "AniList".to_owned(),
            url: anilist::page_url(&candidate.raw)?,
        })
    }
}

/// A work with everything the detail page needs.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkDetail {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    /// Where the description comes from, or null: show "From {name}" linking to `url`.
    pub source: Option<SourceInfo>,
    pub series: Option<SeriesRef>,
    /// Language code, e.g. `en`.
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    /// The year it was published, when known.
    pub published_year: Option<i64>,
    /// Comics: the volume this work is (`v03` is 3), if it is one.
    pub volume_number: Option<f64>,
    /// Comics: the chapter this work is (`c044.5` is 44.5), if it is one.
    pub chapter_number: Option<f64>,
    /// The last volume and chapter of a file that holds a range (`v01-03`). Absent from older
    /// servers.
    #[schema(required = false)]
    pub volume_end: Option<f64>,
    #[schema(required = false)]
    pub chapter_end: Option<f64>,
    /// Comics: how it is read; null means left to right (`ltr`).
    pub reading_direction: Option<crate::series::ReadingDirection>,
    /// Free text from ComicInfo, e.g. `Teen`.
    pub age_rating: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub authors: Vec<ContributorInfo>,
    pub items: Vec<ItemInfo>,
    /// The libraries holding the items above (only ones you may access), ascending.
    pub library_ids: Vec<i64>,
    pub cover_url: Option<String>,
    /// Your rating in half stars (1 to 10), if you gave one.
    pub my_rating_half_stars: Option<i64>,
    /// The status of your latest read of it, if you have one.
    pub my_read_status: Option<ReadStatus>,
    /// You hid it (ADR 0014).
    pub hidden: bool,
    /// Your folders that contain it (`GET /api/v1/collections/{id}`), by name.
    pub collections: Vec<CollectionRef>,
    /// The fields a person edited by hand (`title`, `subtitle`, `description`, `series`,
    /// `language`, `isbn`, `asin`, `published_year`, `authors`, `narrators`, `cover`). Matching
    /// metadata from the providers never changes them.
    pub locked_fields: Vec<String>,
    /// Where the work is in metadata matching; null if it was never looked at.
    pub match_state: Option<crate::matching::MatchState>,
    /// May you identify this book (ADR 0022): search the providers, apply a candidate, mark it
    /// as having no match? Use it to offer "Identify".
    pub can_identify: bool,
    /// Who last applied a candidate to the work. Only admins are told; null for others, when
    /// nobody did, and when that account was deleted since (`identified_at` is still set then).
    pub identified_by: Option<String>,
    /// When that was (unix seconds). Only admins are told.
    pub identified_at: Option<i64>,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub updated_at: i64,
}

fn cover_url(work_id: i64, has_cover: bool) -> Option<String> {
    has_cover.then(|| format!("/api/v1/works/{work_id}/cover"))
}

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;
const MAX_QUERY_CHARS: usize = 200;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListWorksQuery {
    /// Page size, 1 to 200 (default 50; larger values are lowered to 200).
    limit: Option<i64>,
    /// How many works to skip (default 0).
    offset: Option<i64>,
    /// Search: every word must appear in the title, subtitle or a credited person's name,
    /// ignoring case (letters beyond ASCII are case-folded in names only). Of more than 16
    /// different words the longest count.
    q: Option<String>,
    /// Only works that have an item in this library.
    library_id: Option<i64>,
    /// Only works that have an item in this format.
    kind: Option<ItemKind>,
    /// A filter, as JSON text (URL-encoded): `{"all": [{"kind": "epub"}, {"author": "Le Guin"}]}`.
    /// See `POST /api/v1/filters/validate` for the fields; a bad filter is a 400
    /// (`invalid_filter`) that says where it is wrong.
    filter: Option<String>,
    /// `title` (default), `author` (first author), `added` (newest first), `published` (newest
    /// year first), `series`, `rating` (yours, best first) or `last_read` (yours, latest first);
    /// a `-` in front reverses it (`-title`). Works without the value come last either way, ties
    /// are by title; case and accents do not matter. `GET /api/v1/library` also takes `shelf`
    /// (`-shelf`): the order of the one folder in the filter.
    sort: Option<String>,
    /// Also list the works you hid (marked `hidden`). Default false.
    include_hidden: Option<bool>,
}

/// Takes `shelf` or `-shelf`, which only the Library knows, out of a `sort` parameter; true for
/// the reversed one.
fn take_shelf(sort: &mut Option<String>) -> Option<bool> {
    let reverse = match sort.as_deref() {
        Some("shelf") => false,
        Some("-shelf") => true,
        _ => return None,
    };
    *sort = None;
    Some(reverse)
}

impl ListWorksQuery {
    pub(crate) fn take_shelf_sort(&mut self) -> Option<bool> {
        take_shelf(&mut self.sort)
    }
}

impl WorkIdsQuery {
    pub(crate) fn take_shelf_sort(&mut self) -> Option<bool> {
        take_shelf(&mut self.sort)
    }
}

/// What `GET /api/v1/works/ids` takes: the parameters of the list, without paging.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WorkIdsQuery {
    /// As on `GET /api/v1/works`.
    q: Option<String>,
    /// As on `GET /api/v1/works`.
    library_id: Option<i64>,
    /// As on `GET /api/v1/works`.
    kind: Option<ItemKind>,
    /// As on `GET /api/v1/works`.
    filter: Option<String>,
    /// As on `GET /api/v1/works`.
    sort: Option<String>,
    /// As on `GET /api/v1/works`.
    include_hidden: Option<bool>,
}

/// The ids of everything a list matches, in its order (for selecting all, ADR 0028).
#[derive(Debug, Serialize, ToSchema)]
pub struct IdList {
    /// How many match in all.
    pub total: i64,
    /// At most 10,000 of them.
    pub ids: Vec<i64>,
}

impl From<works::IdPage> for IdList {
    fn from(page: works::IdPage) -> Self {
        Self {
            total: page.total,
            ids: page.ids,
        }
    }
}

/// The filter of a list of works, from its parameters.
pub(crate) async fn work_filter(
    state: &AppState,
    user: &AuthUser,
    query: WorkIdsQuery,
) -> Result<WorkFilter, ApiError> {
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
    Ok(WorkFilter {
        q: query.q,
        library_id: query.library_id,
        kind: query.kind.map(Into::into),
        expr: parse_expr(state, &user.access, query.filter.as_deref()).await?,
        include_hidden: query.include_hidden.unwrap_or(false),
        sort: parse_sort(query.sort.as_deref())?,
        ..WorkFilter::default()
    })
}

/// The ids of all the works that match, in the order of the list (at most 10,000).
#[utoipa::path(
    get, path = "/api/v1/works/ids", operation_id = "list_work_ids", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(WorkIdsQuery),
    responses(
        (status = 200, body = IdList),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn ids(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<WorkIdsQuery>,
) -> Result<Json<IdList>, ApiError> {
    let filter = work_filter(&state, &user, query).await?;
    Ok(Json(
        works::ids(&state.db, &user.access, &filter).await?.into(),
    ))
}

/// Parse the `filter` and `sort` parameters; a problem is a 400 that says what.
pub(crate) async fn parse_expr(
    state: &AppState,
    access: &db::access::Access,
    filter: Option<&str>,
) -> Result<Option<Filter>, ApiError> {
    let Some(text) = filter.filter(|f| !f.trim().is_empty()) else {
        return Ok(None);
    };
    let parsed = Filter::parse(text).map_err(invalid_filter)?;
    filter::check_references(&state.db, access, &parsed)
        .await?
        .map_err(invalid_filter)?;
    Ok(Some(parsed))
}

pub(crate) fn invalid_filter(e: filter::FilterError) -> ApiError {
    ApiError::bad_request("invalid_filter", e.to_string())
}

pub(crate) fn parse_sort(sort: Option<&str>) -> Result<Option<Sort>, ApiError> {
    sort.filter(|s| !s.is_empty())
        .map(|s| Sort::parse(s).map_err(|m| ApiError::bad_request("invalid_sort", m)))
        .transpose()
}

/// The filter of one page of a list, and its `limit` and `offset`, from its parameters.
pub(crate) async fn page_filter(
    state: &AppState,
    user: &AuthUser,
    query: ListWorksQuery,
) -> Result<(WorkFilter, i64, i64), ApiError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = query.offset.unwrap_or(0);
    if limit < 1 || offset < 0 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "limit must be at least 1 and offset at least 0.",
        ));
    }
    let filter = work_filter(
        state,
        user,
        WorkIdsQuery {
            q: query.q,
            library_id: query.library_id,
            kind: query.kind,
            filter: query.filter,
            sort: query.sort,
            include_hidden: query.include_hidden,
        },
    )
    .await?;
    Ok((filter, limit.min(MAX_LIMIT), offset))
}

/// The works, ordered by title.
#[utoipa::path(
    get, path = "/api/v1/works", operation_id = "list_works", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(ListWorksQuery),
    responses(
        (status = 200, body = WorkPage),
        (status = 400, description = "Bad query parameter (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(query): ApiQuery<ListWorksQuery>,
) -> Result<Json<WorkPage>, ApiError> {
    let (filter, limit, offset) = page_filter(&state, &user, query).await?;
    let page = works::search(&state.db, &user.access, &filter, limit, offset).await?;
    let items = summaries(&state, &user, page.works).await?;
    Ok(Json(WorkPage {
        total: page.total,
        limit,
        offset,
        items,
    }))
}

/// The list items of the works of a page, with the viewer's rating and read status.
pub(crate) async fn summaries(
    state: &AppState,
    user: &AuthUser,
    list: Vec<works::WorkSummary>,
) -> Result<Vec<WorkSummary>, ApiError> {
    summaries_for(&state.db, user.id, list).await
}

pub(crate) async fn summaries_for(
    db: &db::Db,
    user_id: i64,
    list: Vec<works::WorkSummary>,
) -> Result<Vec<WorkSummary>, ApiError> {
    let ids: Vec<i64> = list.iter().map(|s| s.work.id).collect();
    let marks = reads::marks(db, user_id, &ids).await?;
    Ok(list
        .into_iter()
        .map(|s| WorkSummary {
            added_at: s.work.created_at,
            published_year: s.work.published_year,
            last_read_at: s.last_read_at,
            author_sort: s.author_sort,
            genres: s.work.genre_list(),
            language: s.work.language.clone(),
            my_rating_half_stars: marks.get(&s.work.id).and_then(|m| m.rating_half_stars),
            my_read_status: marks
                .get(&s.work.id)
                .and_then(|m| m.read_status)
                .map(Into::into),
            series: s
                .work
                .series_id
                .zip(s.series_name)
                .map(|(id, name)| SeriesRef {
                    id,
                    name,
                    index: s.work.series_index,
                }),
            id: s.work.id,
            title: s.work.title,
            subtitle: s.work.subtitle,
            volume_number: s.work.volume_number,
            chapter_number: s.work.chapter_number,
            volume_end: s.work.volume_end,
            chapter_end: s.work.chapter_end,
            authors: s.authors.into_iter().map(Into::into).collect(),
            kinds: s.kinds.into_iter().map(Into::into).collect(),
            library_ids: s.library_ids,
            cover_url: cover_url(s.work.id, s.has_cover),
            missing: s.missing,
            hidden: s.hidden,
            needs_review: s.needs_review,
        })
        .collect())
}

/// One work with its authors and items.
#[utoipa::path(
    get, path = "/api/v1/works/{id}", operation_id = "get_work", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = WorkDetail),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<WorkDetail>, ApiError> {
    Ok(Json(load_detail(&state.db, &user.access, id).await?))
}

/// A comic made of a folder of loose images (its path has no archive's extension).
pub(crate) fn is_image_folder(kind: db::ItemKind, root_path: &str) -> bool {
    kind == db::ItemKind::Comic
        && crate::files::content_type_for(root_path) == "application/octet-stream"
}

/// The detail of one work as `user_id` sees it (also what the editing routes answer with).
pub(crate) async fn load_detail(
    db: &db::Db,
    access: &db::access::Access,
    id: i64,
) -> Result<WorkDetail, ApiError> {
    let user_id = access.user_id;
    if !access.can_access_work(db, id).await? {
        return Err(crate::access::no_such_work());
    }
    let found = works::get(db, id)
        .await?
        .ok_or_else(crate::access::no_such_work)?;
    let work = found.work;
    let locked_fields = work.locked();
    let reading_direction = work.direction().map(Into::into);
    let (genres, tags) = (work.genre_list(), work.tag_list());
    let series = match work.series_id {
        Some(series_id) => works::series_name(db, series_id)
            .await?
            .map(|name| SeriesRef {
                id: series_id,
                name,
                index: work.series_index,
            }),
        None => None,
    };
    let delete_allowed: Vec<i64> = if access.admin {
        db::libraries::list(db)
            .await?
            .into_iter()
            .filter(|l| l.allow_delete)
            .map(|l| l.id)
            .collect()
    } else {
        Vec::new()
    };
    let mut item_infos = Vec::new();
    for item in items::for_work_visible(db, access, id).await? {
        item_infos.push(ItemInfo {
            files_count: items::file_count(db, item.id).await?,
            id: item.id,
            library_id: item.library_id,
            kind: item.kind.into(),
            duration_s: item.duration_s,
            pages: item.pages,
            missing: item.missing_since.is_some(),
            deletable: delete_allowed.contains(&item.library_id)
                && !is_image_folder(item.kind, &item.root_path),
            added_at: item.added_at,
        });
    }
    // `item_infos` holds only the items the viewer may access.
    let library_ids: Vec<i64> = item_infos
        .iter()
        .map(|i| i.library_id)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let has_cover = covers::get(db, id).await?.is_some();
    let match_state = db::matching::get_match(db, id)
        .await?
        .map(|m| m.state.into());
    let identified = if access.admin {
        db::matching::identified(db, id).await?
    } else {
        None
    };
    let mark = reads::marks(db, user_id, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    let hidden: bool = sqlx_hidden(db, user_id, id).await?;
    let collections = db::collections::of_work(db, user_id, id)
        .await?
        .into_iter()
        .map(|(id, name)| CollectionRef { id, name })
        .collect();
    // With an age limit nothing of an adult entry is told, whatever the files' rating is.
    let adult = access.has_age_limit() && db::comics::adult_descriptions(db).await?.contains(&id);
    let source = db::comics::description_source(db, id).await?;
    Ok(WorkDetail {
        hidden,
        collections,
        my_rating_half_stars: mark.rating_half_stars,
        my_read_status: mark.read_status.map(Into::into),
        id: work.id,
        title: work.title,
        subtitle: work.subtitle,
        description: work.description.filter(|_| !adult),
        source: source
            .as_ref()
            .filter(|_| !adult)
            .and_then(SourceInfo::of_comic),
        series,
        language: work.language,
        isbn: work.isbn,
        asin: work.asin,
        published_year: work.published_year,
        volume_number: work.volume_number,
        chapter_number: work.chapter_number,
        volume_end: work.volume_end,
        chapter_end: work.chapter_end,
        reading_direction,
        age_rating: work.age_rating,
        genres,
        tags,
        locked_fields,
        match_state,
        can_identify: access.may_identify(),
        identified_at: identified.as_ref().map(|i| i.at),
        identified_by: identified.and_then(|i| i.by),
        authors: found.authors.into_iter().map(Into::into).collect(),
        items: item_infos,
        library_ids,
        cover_url: cover_url(id, has_cover),
        created_at: work.created_at,
        updated_at: work.updated_at,
    })
}

async fn sqlx_hidden(db: &db::Db, user_id: i64, work_id: i64) -> Result<bool, ApiError> {
    Ok(db::hidden::is_hidden(db, user_id, work_id).await?)
}

/// What `POST /api/v1/filters/validate` takes: a filter as a JSON value (not text).
#[derive(Debug, Deserialize, ToSchema)]
pub struct ValidateFilterRequest {
    /// The filter, e.g. `{"all": [{"kind": "epub"}, {"author": "Le Guin"}]}`.
    #[schema(value_type = Object)]
    pub filter: serde_json::Value,
}

/// The answer of `POST /api/v1/filters/validate`.
#[derive(Debug, Serialize, ToSchema)]
pub struct ValidateFilterResponse {
    /// Is the filter good (and its references, such as folders, usable)?
    pub valid: bool,
    /// Where the first problem is, e.g. `all[2].kind` (empty for the top level or when valid).
    pub path: Option<String>,
    /// What is wrong, for a person. Null when valid.
    pub message: Option<String>,
    /// How many works match it right now, for you (only when valid).
    pub matches: Option<i64>,
}

/// Check a filter without saving it, and count what it matches for you.
///
/// Fields: `kind` (`epub pdf audio comic mobi fb2`), `library_id`, `author`, `narrator`,
/// `series` (a name or an id), `genre`, `tag` (these two and `language` also take a list: any of
/// them), `language`, `age_rating` (`"Teen"`,
/// `{"max": "Teen"}` or `"unrated"`), `read_status` (`unread want reading finished abandoned`),
/// `rating` (`{"min": 1..10, "max": 1..10}` in half stars, or `"none"`), `finished_on` and
/// `added_at` (`{"from": "2026-01-01", "to": "2026-12-31"}`), `has_progress`, `in_collection`
/// (a folder id or a list) and `text`. Combine them with `{"all": [...]}` and `{"any": [...]}`. A bad
/// filter is answered with `valid: false`, not an HTTP error.
#[utoipa::path(
    post, path = "/api/v1/filters/validate", operation_id = "validate_filter", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    request_body = ValidateFilterRequest,
    responses(
        (status = 200, body = ValidateFilterResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn validate_filter(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<ValidateFilterRequest>,
) -> Result<Json<ValidateFilterResponse>, ApiError> {
    let bad = |e: filter::FilterError| ValidateFilterResponse {
        valid: false,
        path: Some(e.path),
        message: Some(e.message),
        matches: None,
    };
    let parsed = match Filter::from_value(&req.filter) {
        Ok(f) => f,
        Err(e) => return Ok(Json(bad(e))),
    };
    if let Err(e) = filter::check_references(&state.db, &user.access, &parsed).await? {
        return Ok(Json(bad(e)));
    }
    let probe = WorkFilter {
        expr: Some(parsed),
        include_hidden: true,
        ..WorkFilter::default()
    };
    let page = works::search(&state.db, &user.access, &probe, 1, 0).await?;
    Ok(Json(ValidateFilterResponse {
        valid: true,
        path: None,
        message: None,
        matches: Some(page.total),
    }))
}
