//! Similar books and recommendations (ADR 0027).

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::access::Access;
use db::comics::Target;
use db::similar::{Book, Shelf};
use domain::link::{BookKey, fold, lookup_keys};
use domain::manga;
use domain::similar::{
    Limits, ReadUpTo, Seed, Shelved, TraitNames, is_next_volume, neighbours, recommend,
};
use metadata::providers::anilist::Recommendation;
use serde::Serialize;
use utoipa::ToSchema;

use crate::access;
use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::works::{WorkSummary, summaries_for};

/// Whether a list is still being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SimilarStatus {
    Ready,
    /// A list is being fetched: `items` holds what is known already. A client may ask again once
    /// after some seconds.
    Pending,
}

/// Where the similar books come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SimilarSource {
    Hardcover,
    Anilist,
    Library,
}

/// Who suggested a book that is not in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ExternalProvider {
    Hardcover,
    Anilist,
}

/// A book that is not in the library (as this user sees it).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExternalBook {
    /// The provider's id: unique only together with `provider`.
    pub id: i64,
    pub provider: ExternalProvider,
    pub title: String,
    pub authors: Vec<String>,
    pub published_year: Option<i64>,
    /// Plain text, at most 4,000 characters, or null.
    pub description: Option<String>,
    /// A path on this server, or null.
    pub cover_url: Option<String>,
    /// The book's page on hardcover.app or anilist.co, as `provider` says.
    pub url: String,
}

/// A liked book behind a recommendation.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Because {
    pub work_id: i64,
    pub title: String,
}

/// One suggestion: exactly one of `work` and `external` is set.
#[derive(Debug, Serialize, ToSchema)]
pub struct SimilarBook {
    pub work: Option<WorkSummary>,
    pub external: Option<ExternalBook>,
    /// At most 2, strongest first; empty in `/similar`.
    pub because: Vec<Because>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SimilarBooks {
    pub status: SimilarStatus,
    pub source: SimilarSource,
    /// In the order to show them.
    pub items: Vec<SimilarBook>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Recommendations {
    pub status: SimilarStatus,
    /// In the order to show them.
    pub items: Vec<SimilarBook>,
}

const MAX_ITEMS: usize = 20;
const MAX_LIBRARY: usize = 10;
/// How many liked books the recommendations start from.
const MAX_LIKED: i64 = 20;
/// How much the library's own guess counts beside a list of Hardcover.
const LIBRARY_TRUST: f64 = 0.6;

/// What a book of a list is to this user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Library(i64),
    /// They have it, but it is not to be offered (hidden, gone); or nothing is known of it.
    Leave,
    External,
}

/// Which of these Hardcover books the user has: by stored Hardcover id, else ISBN or ASIN, else
/// title and author. Only their own works count: another library's book is like any other book.
async fn classify(
    db: &db::Db,
    access: &Access,
    ids: &[i64],
    books: &HashMap<i64, Book>,
) -> db::Result<HashMap<i64, Found>> {
    let by_id = db::similar::works_by_hardcover_id(db, access, ids).await?;
    let mut keys = Vec::new();
    let (mut isbns, mut asins) = (Vec::new(), Vec::new());
    for book in books.values() {
        keys.extend(lookup_keys(&book.title, None));
        for isbn in &book.isbns {
            // Works keep either form.
            if let Some((ten, thirteen)) = metadata::isbn::both_forms(isbn) {
                isbns.extend(ten);
                isbns.push(thirteen);
            }
        }
        asins.extend(book.asins.iter().cloned());
    }
    let works = db::similar::works_matching(db, access, &keys, &isbns, &asins).await?;

    let mut by_isbn: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_asin: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
    let compared: Vec<BookKey> = works
        .iter()
        .map(|w| {
            BookKey::new(
                &w.title,
                w.subtitle.as_deref(),
                w.authors.iter().map(String::as_str),
            )
        })
        .collect();
    for (i, work) in works.iter().enumerate() {
        if let Some(isbn) = work.isbn.as_deref().and_then(metadata::isbn::to_isbn13) {
            by_isbn.entry(isbn).or_default().push(i);
        }
        if let Some(asin) = &work.asin {
            by_asin.entry(asin).or_default().push(i);
        }
        for key in lookup_keys(&work.title, work.subtitle.as_deref()) {
            by_title.entry(key).or_default().push(i);
        }
    }

    Ok(ids
        .iter()
        .map(|&id| {
            // (work, may be offered) for every work that is this book.
            let mut same: Vec<(i64, bool)> = by_id
                .iter()
                .filter(|(book, _, _)| *book == id)
                .map(|&(_, work, shown)| (work, shown))
                .collect();
            let book = books.get(&id);
            if let Some(book) = book.filter(|_| same.is_empty()) {
                let identified = book
                    .isbns
                    .iter()
                    .filter_map(|i| by_isbn.get(i.as_str()))
                    .chain(book.asins.iter().filter_map(|a| by_asin.get(a.as_str())))
                    .flatten();
                let key = BookKey::new(&book.title, None, book.authors.iter().map(String::as_str));
                let titled = lookup_keys(&book.title, None)
                    .iter()
                    .filter_map(|k| by_title.get(k))
                    .flatten()
                    .filter(|&&i| key.same_book(&compared[i]))
                    .copied()
                    .collect::<Vec<_>>();
                same.extend(
                    identified
                        .chain(titled.iter())
                        .map(|&i| (works[i].id, works[i].shown)),
                );
            }
            let found = match same.iter().filter(|(_, shown)| *shown).map(|s| s.0).min() {
                Some(work) => Found::Library(work),
                None if !same.is_empty() || book.is_none() => Found::Leave,
                None => Found::External,
            };
            (id, found)
        })
        .collect())
}

/// A recommendation of AniList as a suggestion; `work_id` is the comic whose list holds it.
fn external_comic(work_id: i64, r: &Recommendation) -> ExternalBook {
    let id = r.id;
    ExternalBook {
        id,
        provider: ExternalProvider::Anilist,
        title: r.title.clone(),
        authors: r.authors.clone(),
        published_year: r.year,
        description: r.description.clone(),
        cover_url: r
            .image_url
            .as_ref()
            .map(|_| format!("/api/v1/works/{work_id}/similar/{id}/cover")),
        url: r.url.clone(),
    }
}

/// The comics of the user's catalogue, to find the series AniList recommends among them.
struct Comics<'a> {
    ids: HashSet<i64>,
    /// The comic shelves by the folded name of their series (or title), in reading order.
    by_title: HashMap<String, Vec<&'a Shelf>>,
    /// The works they finished.
    finished: HashSet<i64>,
}

fn series_key(shelf: &Shelf) -> String {
    manga::key(shelf.series_name.as_deref().unwrap_or(&shelf.title))
}

async fn comics_of<'a>(
    db: &db::Db,
    user_id: i64,
    shelves: &'a [Shelf],
) -> Result<Comics<'a>, ApiError> {
    let ids = db::comics::comic_ids(db).await?;
    let comics: Vec<&Shelf> = shelves.iter().filter(|s| ids.contains(&s.id)).collect();
    let mut by_title: HashMap<String, Vec<&Shelf>> = HashMap::new();
    let mut keys: HashMap<i64, String> = HashMap::new();
    for shelf in &comics {
        // The volumes of a series have one key.
        let key = match shelf.series_id {
            Some(id) => keys.entry(id).or_insert_with(|| series_key(shelf)).clone(),
            None => series_key(shelf),
        };
        by_title.entry(key).or_default().push(shelf);
    }
    for volumes in by_title.values_mut() {
        volumes.sort_by(|a, b| {
            let at = |s: &Shelf| s.series_index.unwrap_or(f64::MAX);
            at(a).total_cmp(&at(b)).then(a.id.cmp(&b.id))
        });
    }
    let comic_ids: Vec<i64> = comics.iter().map(|s| s.id).collect();
    let finished = db::reads::marks(db, user_id, &comic_ids)
        .await?
        .into_iter()
        .filter(|(_, mark)| mark.read_status == Some(db::reads::ReadStatus::Finished))
        .map(|(id, _)| id)
        .collect();
    Ok(Comics {
        ids,
        by_title,
        finished,
    })
}

/// What each recommended series is to this user. An owned one is shown by its first volume that
/// is not read, else by its first.
async fn classify_comics(
    db: &db::Db,
    access: &Access,
    list: &[Recommendation],
    comics: &Comics<'_>,
) -> db::Result<HashMap<i64, Found>> {
    let ids: Vec<i64> = list.iter().map(|r| r.id).collect();
    let by_entry = db::comics::works_by_entry(db, access, &ids).await?;
    Ok(list
        .iter()
        .map(|r| {
            let matched: Vec<(i64, bool)> = by_entry
                .iter()
                .filter(|(entry, _, _)| *entry == r.id)
                .map(|&(_, work, shown)| (work, shown))
                .collect();
            // Volumes of the series: those of its match, else those named like it.
            let named = r
                .titles
                .iter()
                .find_map(|t| comics.by_title.get(&manga::key(t)));
            let mut volumes: Vec<&Shelf> = comics
                .by_title
                .values()
                .flatten()
                .filter(|s| matched.iter().any(|&(w, shown)| shown && w == s.id))
                .copied()
                .collect();
            if volumes.is_empty() {
                volumes = named.cloned().unwrap_or_default();
            }
            volumes.sort_by(|a, b| {
                let at = |s: &Shelf| s.series_index.unwrap_or(f64::MAX);
                at(a).total_cmp(&at(b)).then(a.id.cmp(&b.id))
            });
            let unread = volumes.iter().find(|s| !comics.finished.contains(&s.id));
            let found = match unread.or(volumes.first()) {
                Some(shelf) => Found::Library(shelf.id),
                None if !matched.is_empty() => Found::Leave,
                None => Found::External,
            };
            (r.id, found)
        })
        .collect())
}

/// [`similar`] for a comic: AniList's recommendations of its series, else the library's comics.
async fn similar_comics(
    state: &AppState,
    access: &Access,
    id: i64,
    target: Target,
    whole: Option<&Whole>,
) -> Result<SimilarBooks, ApiError> {
    let matcher = state.matcher().ok_or_else(access::no_such_work)?;
    let known = matcher.comic_similar(target, unix_now()).await?;
    let loaded;
    let shelves = match whole {
        Some(whole) => &whole.shelves,
        None => {
            loaded = db::similar::shelves(&state.db, access).await?;
            &loaded
        }
    };
    let comics = comics_of(&state.db, access.user_id, shelves).await?;
    let own = db::comics::works(&state.db, target).await?;
    let own_key = db::comics::title_of(&state.db, target)
        .await?
        .map(|t| manga::key(&t));
    let is_own = |work: i64| {
        work == id
            || whole.is_some_and(|w| w.works.contains(&work))
            || own.contains(&work)
            || shelves
                .iter()
                .any(|s| s.id == work && own_key.as_deref() == Some(series_key(s).as_str()))
    };

    if let Some(list) = &known.items {
        let found = classify_comics(&state.db, access, list, &comics).await?;
        let mut in_library = Vec::new();
        let mut others = Vec::new();
        for r in list.iter().filter(|r| Some(r.id) != known.entry) {
            match found.get(&r.id) {
                Some(&Found::Library(work))
                    if !is_own(work)
                        && in_library.len() < MAX_LIBRARY
                        && !in_library.contains(&work) =>
                {
                    in_library.push(work);
                }
                Some(Found::External) if !access.has_age_limit() => {
                    others.push(external_comic(id, r));
                }
                _ => {}
            }
        }
        // With an age limit a list that names nothing of the library says nothing.
        if !access.has_age_limit() || !in_library.is_empty() {
            let mut works = work_items(state, access, &in_library).await?;
            let mut items: Vec<SimilarBook> = in_library
                .iter()
                .filter_map(|id| works.remove(id))
                .map(of_library)
                .collect();
            let room = MAX_ITEMS.saturating_sub(items.len());
            items.extend(others.into_iter().take(room).map(|book| SimilarBook {
                work: None,
                external: Some(book),
                because: Vec::new(),
            }));
            return Ok(SimilarBooks {
                status: status(known.pending),
                source: SimilarSource::Anilist,
                items,
            });
        }
    }
    let comics = shelves.iter().filter(|s| comics.ids.contains(&s.id));
    let ids = library_guess(state, id, whole, comics).await?;
    let mut works = work_items(state, access, &ids).await?;
    Ok(SimilarBooks {
        status: status(known.pending),
        source: SimilarSource::Library,
        items: ids
            .iter()
            .filter_map(|id| works.remove(id))
            .map(of_library)
            .collect(),
    })
}

/// The library as the ranking compares it. Books that are compared need the same `names`.
fn shelved(names: &mut TraitNames, shelf: &Shelf) -> Shelved {
    let list = |json: &str| serde_json::from_str::<Vec<String>>(json).unwrap_or_default();
    Shelved {
        id: shelf.id,
        series: shelf.series_id,
        index: shelf.series_index,
        authors: shelf.authors.clone(),
        traits: names.traits(list(&shelf.genres).iter().chain(&list(&shelf.tags))),
    }
}

/// The summaries of these works, by id.
async fn work_items(
    state: &AppState,
    access: &Access,
    ids: &[i64],
) -> Result<HashMap<i64, WorkSummary>, ApiError> {
    let found = db::works::summaries_of(&state.db, access, ids).await?;
    Ok(summaries_for(&state.db, access.user_id, found)
        .await?
        .into_iter()
        .map(|w| (w.id, w))
        .collect())
}

/// `book` as a suggestion; `work_id` is the work whose list holds it (for the cover).
fn external(work_id: i64, book: &Book) -> ExternalBook {
    let id = book.hardcover_id;
    ExternalBook {
        id,
        provider: ExternalProvider::Hardcover,
        title: book.title.clone(),
        authors: book.authors.clone(),
        published_year: book.published_year,
        description: book.description.clone(),
        cover_url: book
            .image_url
            .as_ref()
            .map(|_| format!("/api/v1/works/{work_id}/similar/{id}/cover")),
        url: format!("https://hardcover.app/books/{}", book.slug),
    }
}

/// The list known for a work, asking for a fetch if one is due.
async fn known(
    state: &AppState,
    work_id: i64,
    priority: i64,
) -> Result<matcher::similar::Known, ApiError> {
    let Some(matcher) = state.matcher() else {
        return Ok(matcher::similar::Known::default());
    };
    let now = unix_now();
    let known = matcher.similar_known(work_id, now).await?;
    if known.pending {
        matcher.want_similar(work_id, priority, now).await?;
    }
    Ok(known)
}

fn status(pending: bool) -> SimilarStatus {
    if pending {
        SimilarStatus::Pending
    } else {
        SimilarStatus::Ready
    }
}

/// Books like this one: those of your library first, then others. At most 20, of which at most
/// 10 from the library.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/similar", operation_id = "get_similar_books", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, body = SimilarBooks),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn similar(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<SimilarBooks>, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    Ok(Json(similar_to(&state, &user.access, id, None).await?))
}

/// Books like a whole series: as for one of its books, without the series itself and with one
/// book of any other series.
#[utoipa::path(
    get, path = "/api/v1/series/{id}/similar", operation_id = "get_similar_to_series", tag = "series",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Series id")),
    responses(
        (status = 200, body = SimilarBooks),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such series", body = ErrorBody),
    )
)]
pub(crate) async fn similar_to_series(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<SimilarBooks>, ApiError> {
    let (db, access) = (&state.db, &user.access);
    let no_such = || ApiError::not_found("No such series.");
    // A series of which every book is hidden still has its page.
    let series = db::series::get(db, access, id, true)
        .await?
        .ok_or_else(no_such)?;
    let rows = db::series::works(db, access, id, true).await?;
    let first = rows.first().ok_or_else(no_such)?.work.id;
    let shelves = db::similar::shelves(db, access).await?;
    let whole = Whole {
        works: rows.iter().map(|w| w.work.id).collect(),
        id,
        name: fold(&series.name),
        series_of: shelves
            .iter()
            .filter_map(|s| Some((s.id, s.series_id?)))
            .collect(),
        shelves,
    };
    Ok(Json(similar_to(&state, access, first, Some(&whole)).await?))
}

/// The series whose suggestions are asked for, when it is not one book.
struct Whole {
    id: i64,
    works: HashSet<i64>,
    /// Folded.
    name: String,
    /// The books that may be offered.
    shelves: Vec<Shelf>,
    /// The series of each work that may be offered.
    series_of: HashMap<i64, i64>,
}

/// What the library itself (`shelves`, the ones to choose from) has like the work `id`, or like
/// the series.
async fn library_guess(
    state: &AppState,
    id: i64,
    whole: Option<&Whole>,
    shelves: impl IntoIterator<Item = &Shelf>,
) -> Result<Vec<i64>, ApiError> {
    let mut names = TraitNames::default();
    let catalog: Vec<Shelved> = shelves
        .into_iter()
        .map(|s| shelved(&mut names, s))
        .collect();
    let Some(whole) = whole else {
        // The book itself may be hidden, and so not among them.
        let this = match catalog.iter().find(|s| s.id == id) {
            Some(s) => s.clone(),
            None => shelved(&mut names, &own_shelf(&state.db, id).await?),
        };
        return Ok(neighbours(&this, &catalog, MAX_LIBRARY));
    };
    // What its volumes are about and by whom, together.
    let mut volumes: Vec<Shelved> = whole
        .shelves
        .iter()
        .filter(|s| s.series_id == Some(whole.id))
        .map(|s| shelved(&mut names, s))
        .collect();
    if volumes.is_empty() {
        volumes.push(shelved(&mut names, &own_shelf(&state.db, id).await?));
    }
    let mut this = Shelved::default();
    for volume in volumes {
        this.authors.extend(volume.authors);
        this.traits.extend(&volume.traits);
    }
    // Every other series is there by its first volume.
    let mut firsts: HashMap<i64, Shelved> = HashMap::new();
    let mut others = Vec::new();
    for book in catalog {
        match book.series {
            Some(series) if series == whole.id => {}
            Some(series) => {
                let at = |s: &Shelved| s.index.unwrap_or(f64::MAX);
                let sooner = firsts
                    .get(&series)
                    .is_none_or(|f| at(&book).total_cmp(&at(f)).then(book.id.cmp(&f.id)).is_lt());
                if sooner {
                    firsts.insert(series, book);
                }
            }
            None => others.push(book),
        }
    }
    others.extend(firsts.into_values());
    Ok(neighbours(&this, &others, MAX_LIBRARY))
}

/// Books like the work `id`; with `whole`, like the series it stands for.
async fn similar_to(
    state: &AppState,
    access: &Access,
    id: i64,
    whole: Option<&Whole>,
) -> Result<SimilarBooks, ApiError> {
    if let Some(matcher) = state.matcher()
        && let Some(target) = matcher.comic_target(id).await?
    {
        return similar_comics(state, access, id, target, whole).await;
    }
    let is_own = |work: i64| work == id || whole.is_some_and(|w| w.works.contains(&work));
    let known = known(state, id, 0).await?;

    let mut listed = None;
    if !known.ids.is_empty() {
        let books = db::similar::books(&state.db, &known.ids).await?;
        let found = classify(&state.db, access, &known.ids, &books).await?;
        // With an age limit a list that names nothing of the library says nothing.
        if !access.has_age_limit()
            || found
                .values()
                .any(|f| matches!(f, Found::Library(work) if !is_own(*work)))
        {
            listed = Some((books, found));
        }
    }
    let Some((books, found)) = listed else {
        let loaded;
        let shelves = match whole {
            Some(whole) => &whole.shelves,
            None => {
                loaded = db::similar::shelves(&state.db, access).await?;
                &loaded
            }
        };
        let ids = library_guess(state, id, whole, shelves).await?;
        let mut works = work_items(state, access, &ids).await?;
        return Ok(SimilarBooks {
            status: status(known.pending),
            source: SimilarSource::Library,
            items: ids
                .iter()
                .filter_map(|id| works.remove(id))
                .map(of_library)
                .collect(),
        });
    };

    let mut in_library = Vec::new();
    let mut others = Vec::new();
    // Another edition of a book already there.
    let mut titles = HashSet::new();
    // For a series, one book of any other.
    let mut taken = HashSet::new();
    for book_id in &known.ids {
        match found.get(book_id) {
            Some(&Found::Library(work))
                if !is_own(work)
                    && in_library.len() < MAX_LIBRARY
                    && !in_library.contains(&work) =>
            {
                let series = whole.and_then(|w| w.series_of.get(&work));
                if series.is_none_or(|s| taken.insert(*s)) {
                    in_library.push(work);
                }
            }
            Some(Found::External) if !access.has_age_limit() => {
                if let Some(book) = books.get(book_id)
                    // A volume of the series that the library lacks is not another book like it.
                    && !whole.is_some_and(|w| book.series.as_deref().map(fold).as_ref() == Some(&w.name))
                    && titles.insert((fold(&book.title), book.authors.first().map(|a| fold(a))))
                {
                    others.push(external(id, book));
                }
            }
            _ => {}
        }
    }
    let mut works = work_items(state, access, &in_library).await?;
    let mut items: Vec<SimilarBook> = in_library
        .iter()
        .filter_map(|id| works.remove(id))
        .map(of_library)
        .collect();
    let room = MAX_ITEMS.saturating_sub(items.len());
    items.extend(others.into_iter().take(room).map(|book| SimilarBook {
        work: None,
        external: Some(book),
        because: Vec::new(),
    }));
    Ok(SimilarBooks {
        status: status(known.pending),
        source: SimilarSource::Hardcover,
        items,
    })
}

fn of_library(work: WorkSummary) -> SimilarBook {
    SimilarBook {
        work: Some(work),
        external: None,
        because: Vec::new(),
    }
}

/// The comparison data of a work the user may open but that is not offered to them (hidden).
async fn own_shelf(db: &db::Db, id: i64) -> Result<Shelf, ApiError> {
    let found = db::works::get(db, id)
        .await?
        .ok_or_else(access::no_such_work)?;
    Ok(Shelf {
        id,
        title: String::new(),
        series_id: found.work.series_id,
        series_name: None,
        series_index: found.work.series_index,
        genres: found.work.genres,
        tags: found.work.tags,
        authors: found
            .authors
            .iter()
            .filter(|c| c.role == db::ContributorRole::Author)
            .map(|c| c.author_id)
            .collect(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Key {
    Work(i64),
    External(ExternalProvider, i64),
}

/// Suggestions from the books you rated 4 stars or more. At most 20, of which at most 10 from
/// the library.
#[utoipa::path(
    get, path = "/api/v1/me/recommendations", operation_id = "get_recommendations", tag = "me",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Recommendations),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn recommendations(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Recommendations>, ApiError> {
    let access = &user.access;
    let liked = db::similar::liked(&state.db, access, MAX_LIKED).await?;
    if liked.is_empty() {
        return Ok(Json(Recommendations {
            status: SimilarStatus::Ready,
            items: Vec::new(),
        }));
    }
    let shelves = db::similar::shelves(&state.db, access).await?;
    let mut names = TraitNames::default();
    let catalog: Vec<Shelved> = shelves.iter().map(|s| shelved(&mut names, s)).collect();
    let comics = comics_of(&state.db, user.id, &shelves).await?;
    let comic_catalog: Vec<Shelved> = catalog
        .iter()
        .filter(|s| comics.ids.contains(&s.id))
        .cloned()
        .collect();

    let mut pending = false;
    let mut lists = Vec::new();
    let mut ids = Vec::new();
    // What AniList says of each liked comic; a series counts once, by its best liked volume.
    let mut comic_lists: HashMap<i64, Vec<Recommendation>> = HashMap::new();
    let mut seen_targets = HashSet::new();
    let mut again = HashSet::new();
    for book in &liked {
        if let Some(matcher) = state.matcher()
            && let Some(target) = matcher.comic_target(book.work_id).await?
        {
            if !seen_targets.insert(target) {
                again.insert(book.work_id);
            }
            let known = matcher.comic_similar(target, unix_now()).await?;
            pending |= known.pending;
            let list = known.items.unwrap_or_default();
            comic_lists.insert(
                book.work_id,
                list.into_iter()
                    .filter(|r| Some(r.id) != known.entry)
                    .collect(),
            );
            lists.push(Vec::new());
            continue;
        }
        let known = known(&state, book.work_id, 1).await?;
        pending |= known.pending;
        ids.extend(known.ids.iter().copied());
        lists.push(known.ids);
    }
    let recommended: Vec<Recommendation> = comic_lists.values().flatten().cloned().collect();
    let comic_found = classify_comics(&state.db, access, &recommended, &comics).await?;
    ids.sort_unstable();
    ids.dedup();
    let books = db::similar::books(&state.db, &ids).await?;
    let found = classify(&state.db, access, &ids, &books).await?;
    // Two records of one book (editions Hardcover keeps apart) are one suggestion.
    let mut first_of: HashMap<(String, Option<String>), i64> = HashMap::new();
    let same: HashMap<i64, i64> = ids
        .iter()
        .filter_map(|id| {
            let book = books.get(id)?;
            let title = (fold(&book.title), book.authors.first().map(|a| fold(a)));
            Some((*id, *first_of.entry(title).or_insert(*id)))
        })
        .collect();

    // What was read (or liked), and how far in each series.
    let done = db::similar::done(&state.db, user.id).await?;
    let mut read = ReadUpTo::new();
    for d in &done {
        if let (Some(name), Some(index)) = (&d.series_name, d.series_index) {
            let at = read.entry(fold(name)).or_insert(index);
            *at = at.max(index);
        }
    }
    let done: HashSet<i64> = done.iter().map(|d| d.work_id).collect();
    // The next unread volume the library has, by series.
    let mut first_unread: HashMap<String, f64> = HashMap::new();
    let mut series_of: HashMap<Key, (String, Option<f64>)> = HashMap::new();
    let mut folded: HashMap<i64, String> = HashMap::new();
    for shelf in &shelves {
        let (Some(id), Some(name)) = (shelf.series_id, &shelf.series_name) else {
            continue;
        };
        let name = folded.entry(id).or_insert_with(|| fold(name)).clone();
        series_of.insert(Key::Work(shelf.id), (name.clone(), shelf.series_index));
        if let Some(index) = shelf.series_index
            && !done.contains(&shelf.id)
            && read.get(&name).is_none_or(|at| index > *at)
        {
            let first = first_unread.entry(name).or_insert(index);
            *first = first.min(index);
        }
    }
    for book in books.values() {
        if let Some(name) = &book.series {
            let name = fold(name);
            // A volume the library lacks may come before the first one it has.
            if found.get(&book.hardcover_id) == Some(&Found::External)
                && let Some(index) = book.series_index
                && let Some(first) = first_unread.get_mut(&name)
                && index < *first
                && read.get(&name).map_or(index >= 1.0, |at| index > *at)
            {
                *first = index;
            }
            series_of.insert(
                Key::External(ExternalProvider::Hardcover, book.hardcover_id),
                (name, book.series_index),
            );
        }
    }
    // A recommended comic is a series, so one that was started is left out.
    for r in &recommended {
        series_of.insert(
            Key::External(ExternalProvider::Anilist, r.id),
            (fold(&r.title), None),
        );
    }
    let allowed = |key: &Key| {
        let in_series = series_of.get(key).is_none_or(|(name, index)| {
            is_next_volume(&read, name, *index, first_unread.get(name).copied())
        });
        in_series && !matches!(key, Key::Work(id) if done.contains(id))
    };

    // By liked book and suggestion, the id its own list has: the cover is asked for with it.
    let mut listed: HashMap<(i64, i64), i64> = HashMap::new();
    let mut listed_comics: HashMap<(i64, i64), &Recommendation> = HashMap::new();
    let seeds: Vec<Seed<Key>> = liked
        .iter()
        .zip(lists)
        .filter(|(book, _)| !again.contains(&book.work_id))
        .map(|(book, list)| {
            // A liked comic gives comics: AniList's list, else the library's.
            if let Some(recs) = comic_lists.get(&book.work_id) {
                let mut from_anilist = Vec::new();
                for r in recs {
                    match comic_found.get(&r.id) {
                        Some(&Found::Library(work)) => from_anilist.push(Key::Work(work)),
                        Some(Found::External) if !access.has_age_limit() => {
                            listed_comics.insert((book.work_id, r.id), r);
                            from_anilist.push(Key::External(ExternalProvider::Anilist, r.id));
                        }
                        _ => {}
                    }
                }
                let (trust, list) = if from_anilist.is_empty() {
                    let like = comic_catalog
                        .iter()
                        .find(|s| s.id == book.work_id)
                        .map(|this| neighbours(this, &comic_catalog, MAX_ITEMS))
                        .unwrap_or_default();
                    (LIBRARY_TRUST, like.into_iter().map(Key::Work).collect())
                } else {
                    (1.0, from_anilist)
                };
                return Seed {
                    work_id: book.work_id,
                    rating: book.rating,
                    trust,
                    list: list.into_iter().filter(&allowed).collect(),
                };
            }
            let mut from_hardcover = Vec::new();
            for id in &list {
                match found.get(id) {
                    Some(&Found::Library(work)) => from_hardcover.push(Key::Work(work)),
                    Some(Found::External) if !access.has_age_limit() => {
                        let one = *same.get(id).unwrap_or(id);
                        listed.entry((book.work_id, one)).or_insert(*id);
                        from_hardcover.push(Key::External(ExternalProvider::Hardcover, one));
                    }
                    _ => {}
                }
            }
            // Without a list, or with an age limit and nothing of the library in it.
            let (trust, list) =
                if list.is_empty() || (access.has_age_limit() && from_hardcover.is_empty()) {
                    let like = catalog
                        .iter()
                        .find(|s| s.id == book.work_id)
                        .map(|this| neighbours(this, &catalog, MAX_ITEMS))
                        .unwrap_or_default();
                    (LIBRARY_TRUST, like.into_iter().map(Key::Work).collect())
                } else {
                    (1.0, from_hardcover)
                };
            Seed {
                work_id: book.work_id,
                rating: book.rating,
                trust,
                list: list.into_iter().filter(&allowed).collect(),
            }
        })
        .collect();
    let picks = recommend(
        &seeds,
        Limits {
            total: MAX_ITEMS,
            library: MAX_LIBRARY,
        },
        |k| matches!(k, Key::Work(_)),
        |k| series_of.get(k).map(|s| s.0.clone()),
    );

    let in_library: Vec<i64> = picks
        .iter()
        .filter_map(|p| match p.key {
            Key::Work(id) => Some(id),
            Key::External(..) => None,
        })
        .collect();
    let mut works = work_items(&state, access, &in_library).await?;
    let titles: HashMap<i64, &str> = liked
        .iter()
        .map(|l| (l.work_id, l.title.as_str()))
        .collect();
    let items = picks
        .into_iter()
        .filter_map(|pick| {
            let because: Vec<Because> = pick
                .because
                .iter()
                .filter_map(|&work_id| {
                    Some(Because {
                        work_id,
                        title: (*titles.get(&work_id)?).to_owned(),
                    })
                })
                .collect();
            let (work, external) = match pick.key {
                Key::Work(id) => (Some(works.remove(&id)?), None),
                // Only lists of one provider name it, so the first liked book has it in its own.
                Key::External(ExternalProvider::Anilist, id) => {
                    let work = *pick.because.first()?;
                    let r = listed_comics.get(&(work, id))?;
                    (None, Some(external_comic(work, r)))
                }
                Key::External(ExternalProvider::Hardcover, id) => {
                    let work = *pick.because.first()?;
                    let book = books.get(listed.get(&(work, id))?)?;
                    (None, Some(external(work, book)))
                }
            };
            Some(SimilarBook {
                work,
                external,
                because,
            })
        })
        .collect();
    Ok(Json(Recommendations {
        status: status(pending),
        items,
    }))
}

/// The cover of a suggested book that is not in the library, fetched and cached by the server.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/similar/{book_id}/cover", operation_id = "get_similar_cover", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(
        ("id" = i64, Path, description = "Work id"),
        ("book_id" = i64, Path, description = "The provider's id from the work's similar books"),
    ),
    responses(
        (status = 200, description = "The image", content_type = "image/*", body = crate::files::Binary),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work, or the book is not in its stored list, has no cover or it cannot be fetched (`no_cover`)", body = ErrorBody),
        (status = 429, description = "Too many covers fetched (`rate_limited`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn cover(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((id, book_id)): ApiPath<(i64, i64)>,
) -> Result<Response, ApiError> {
    access::require_work(&state, &user.access, id).await?;
    if user.access.has_age_limit() {
        return Err(no_cover());
    }
    let matcher = state.matcher().ok_or_else(no_cover)?;
    // The address comes from the stored record and from nowhere else.
    let url = match matcher.comic_target(id).await? {
        Some(target) => matcher
            .comic_similar(target, unix_now())
            .await?
            .items
            .and_then(|list| list.into_iter().find(|r| r.id == book_id))
            .and_then(|r| r.image_url),
        None => {
            if !matcher
                .similar_known(id, unix_now())
                .await?
                .ids
                .contains(&book_id)
            {
                return Err(no_cover());
            }
            db::similar::books(&state.db, &[book_id])
                .await?
                .remove(&book_id)
                .and_then(|b| b.image_url)
        }
    }
    .ok_or_else(no_cover)?;
    let image = matcher
        .similar_cover(id, book_id, &url, || state.cover_limiter.take(user.id))
        .await
        .map_err(|wait| {
            ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                format!("Too many covers were fetched for you. Try again in {wait} seconds."),
            )
            .with_retry_after(wait)
        })?
        .ok_or_else(no_cover)?;
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(image.mime));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok((headers, image.bytes).into_response())
}

fn no_cover() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "no_cover", "This book has no cover.")
}
