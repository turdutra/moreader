//! Works (the abstract book, ADR 0006), their authors/narrators/translators, and series.
//!
//! People and series are matched by `name_key` ([`domain::normalize_name`]: Unicode-lowercased,
//! NFC, whitespace collapsed), computed in Rust. Author names are *not* unique: two people can
//! share a name. Until author disambiguation exists (phase 3), [`insert`] reuses an author when
//! exactly one author has the same key and creates a new one otherwise.

use std::borrow::Cow;
use std::collections::HashMap;

use sqlx::FromRow;

use crate::access::Access;
use crate::filter::Filter;
use crate::{ContributorRole, Db, ItemKind, Result};

#[derive(Debug, Clone, Default, PartialEq, FromRow)]
pub struct Work {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub series_id: Option<i64>,
    pub series_index: Option<f64>,
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    /// The year it was published, from a metadata provider or a person.
    pub published_year: Option<i64>,
    /// JSON array of the fields a person set by hand; matching leaves them alone. Use
    /// [`Work::locked`].
    pub locked_fields: String,
    /// Comics: the volume this file is (`v03` is 3.0), when it is one.
    pub volume_number: Option<f64>,
    /// Comics: the chapter this file is (`c044.5` is 44.5), when it is one.
    pub chapter_number: Option<f64>,
    /// `ltr`, `rtl` or `webtoon`; `None` means left to right. Use [`Work::direction`].
    pub reading_direction: Option<String>,
    /// The last volume and chapter of a file that holds a range.
    pub volume_end: Option<f64>,
    pub chapter_end: Option<f64>,
    /// `ComicInfo` `Count`.
    pub series_count: Option<i64>,
    /// Free text from ComicInfo (`Teen`, `Mature 17+`).
    pub age_rating: Option<String>,
    /// JSON array of strings. Use [`Work::genre_list`].
    pub genres: String,
    /// JSON array of strings. Use [`Work::tag_list`].
    pub tags: String,
}

impl Work {
    /// The names of the locked fields, sorted (see [`crate::edit::LOCKABLE_FIELDS`]).
    pub fn locked(&self) -> Vec<String> {
        crate::edit::parse_locked(&self.locked_fields)
    }

    /// The reading direction, if one is set (and valid).
    pub fn direction(&self) -> Option<domain::ReadingDirection> {
        self.reading_direction
            .as_deref()
            .and_then(|d| d.parse().ok())
    }

    pub fn genre_list(&self) -> Vec<String> {
        parse_string_array(&self.genres)
    }

    pub fn tag_list(&self) -> Vec<String> {
        parse_string_array(&self.tags)
    }
}

/// The strings of a JSON array column (anything else gives an empty list).
pub(crate) fn parse_string_array(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

/// A list of names as the JSON array stored in `genres` and `tags`: trimmed, without empty
/// strings or case-insensitive repeats.
pub fn string_array_json(values: &[String]) -> String {
    let mut seen = std::collections::HashSet::new();
    let list: Vec<&str> = values
        .iter()
        .map(|v| v.trim())
        .filter(|v| !v.is_empty() && seen.insert(v.to_lowercase()))
        .collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned())
}

/// A person credited on a work.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Contributor {
    pub author_id: i64,
    pub name: String,
    #[sqlx(try_from = "String")]
    pub role: ContributorRole,
    pub position: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkWithAuthors {
    pub work: Work,
    /// In credit order (the order they were given to [`insert`]).
    pub authors: Vec<Contributor>,
}

/// What [`insert`] needs. `..Default::default()` leaves the optional fields empty.
#[derive(Debug, Clone, Default)]
pub struct NewWork {
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub series_id: Option<i64>,
    pub series_index: Option<f64>,
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    /// Comics (ADR 0012).
    pub volume_number: Option<f64>,
    pub chapter_number: Option<f64>,
    pub reading_direction: Option<domain::ReadingDirection>,
    pub volume_end: Option<f64>,
    pub chapter_end: Option<f64>,
    pub series_count: Option<i64>,
    pub age_rating: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    /// Credits in order. A name that matches exactly one existing author by `name_key` reuses it;
    /// otherwise (no match, or several people already share the name) a new author is created.
    pub authors: Vec<NewContributor>,
}

#[derive(Debug, Clone)]
pub struct NewContributor {
    pub name: String,
    pub role: ContributorRole,
    /// The file's own sort name (EPUB `file-as`), if it has one.
    pub sort_name: Option<String>,
}

impl NewContributor {
    pub fn new(name: impl Into<String>, role: ContributorRole) -> Self {
        Self {
            name: name.into(),
            role,
            sort_name: None,
        }
    }
}

/// The age ratings stored in works that are neither `NULL` nor a name of the scale, with the
/// number of works that have each: the texts the normaliser could not read, which count as
/// restricted for users with an age limit (the admin may want to look at them).
pub async fn unreadable_age_ratings(db: &Db) -> Result<Vec<(String, i64)>> {
    let rows = sqlx::query_as(
        "SELECT age_rating, COUNT(*) FROM works
         WHERE age_rating IS NOT NULL
           AND age_rating NOT IN (SELECT value FROM json_each(?))
         GROUP BY age_rating ORDER BY 2 DESC, 1",
    )
    .bind(canonical_age_names_json())
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// The names of the scale as a JSON array, for `json_each`.
pub(crate) fn canonical_age_names_json() -> String {
    serde_json::to_string(
        &domain::age::AGE_SCALE
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".to_owned())
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Insert a work and its credits in one transaction; returns the work id.
/// Crediting the same person twice in the same role gives [`crate::Error::Conflict`].
pub async fn insert(db: &Db, new: &NewWork) -> Result<i64> {
    // IMMEDIATE takes the write lock up front, so two inserts cannot both miss the same new author.
    // Whatever the metadata wrote ("R18 +", "Mature (17+)") is stored as a name of the scale, so
    // that access control compares names, never spellings (`domain::age`). Text that cannot be
    // read is kept as it is and counts as restricted for users with an age limit.
    let (age_rating, _) = domain::age::for_storage(new.age_rating.as_deref());
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let (work_id,): (i64,) = sqlx::query_as(
        "INSERT INTO works (title, subtitle, description, series_id, series_index, language, isbn, asin,
                            volume_number, chapter_number, reading_direction, age_rating, genres, tags,
                            title_key, sort_title, volume_end, chapter_end, series_count)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(&new.title)
    .bind(&new.subtitle)
    .bind(&new.description)
    .bind(new.series_id)
    .bind(new.series_index)
    .bind(&new.language)
    .bind(&new.isbn)
    .bind(&new.asin)
    .bind(new.volume_number)
    .bind(new.chapter_number)
    .bind(new.reading_direction.map(domain::ReadingDirection::as_str))
    .bind(&age_rating)
    .bind("[]")
    .bind("[]")
    .bind(domain::link::title_key(&new.title))
    .bind(crate::sort_key(&new.title))
    .bind(new.volume_end)
    .bind(new.chapter_end)
    .bind(new.series_count)
    .fetch_one(&mut *tx)
    .await?;

    let terms: Vec<String> = new.genres.iter().chain(&new.tags).cloned().collect();
    if !terms.is_empty() {
        crate::genres::add_file_terms(&mut tx, work_id, &terms).await?;
        crate::genres::recompute(&mut tx, work_id, unix_now()).await?;
    }

    for (position, credit) in (0_i64..).zip(&new.authors) {
        let key = domain::normalize_name(&credit.name);
        let existing: Vec<(i64,)> = if key.is_empty() {
            Vec::new()
        } else {
            sqlx::query_as("SELECT id FROM authors WHERE name_key = ? LIMIT 2")
                .bind(&key)
                .fetch_all(&mut *tx)
                .await?
        };
        let sort = credit.sort_name.as_deref();
        let author_id = match existing.as_slice() {
            [(id,)] => {
                crate::authors::adopt_file_sort(&mut tx, *id, &credit.name, sort).await?;
                *id
            }
            _ => crate::authors::insert(&mut tx, &credit.name, &key, sort).await?,
        };
        sqlx::query(
            "INSERT INTO work_authors (work_id, author_id, role, position) VALUES (?, ?, ?, ?)",
        )
        .bind(work_id)
        .bind(author_id)
        .bind(credit.role.as_str())
        .bind(position)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(work_id)
}

/// Delete a work, its credits and its cover. Items never go with it: a work that still has items
/// cannot be deleted ([`crate::Error::Sqlx`], a foreign key failure). Move them away first with
/// `items::move_all_to_work`. Returns false if there is no such work.
pub async fn delete(db: &Db, id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM works WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Delete the works made before `before` (unix seconds) that never got an item: the server was
/// stopped between the two, and the next scan made another work for the book. One that somebody
/// keeps something on stays, and so does a gone work. Returns how many went.
pub async fn delete_without_items(db: &Db, before: i64) -> Result<u64> {
    let done = sqlx::query(
        "DELETE FROM works
         WHERE gone_at IS NULL AND created_at < ?
           AND NOT EXISTS (SELECT 1 FROM items i WHERE i.work_id = works.id)
           AND NOT EXISTS (SELECT 1 FROM reads r WHERE r.work_id = works.id)
           AND NOT EXISTS (SELECT 1 FROM reviews v WHERE v.work_id = works.id)
           AND NOT EXISTS (SELECT 1 FROM clippings c WHERE c.work_id = works.id)",
    )
    .bind(before)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected())
}

/// Does the work exist?
pub async fn exists(db: &Db, id: i64) -> Result<bool> {
    let found: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM works WHERE id = ?)")
        .bind(id)
        .fetch_one(db.pool())
        .await?;
    Ok(found)
}

/// A work with its credits, or `None` if there is no such work.
pub async fn get(db: &Db, id: i64) -> Result<Option<WorkWithAuthors>> {
    let Some(work) = sqlx::query_as::<_, Work>("SELECT * FROM works WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?
    else {
        return Ok(None);
    };
    let authors = sqlx::query_as::<_, Contributor>(
        "SELECT a.id AS author_id, a.name, wa.role, wa.position
         FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.work_id = ? ORDER BY wa.position",
    )
    .bind(id)
    .fetch_all(db.pool())
    .await?;
    Ok(Some(WorkWithAuthors { work, authors }))
}

/// One page of works ordered by title (ignoring ASCII case), then id, each with its credits.
pub async fn list(db: &Db, limit: i64, offset: i64) -> Result<Vec<WorkWithAuthors>> {
    // One read transaction so the works and their credits come from the same snapshot.
    let mut tx = db.pool().begin().await?;
    let works = sqlx::query_as::<_, Work>(
        "SELECT * FROM works ORDER BY title COLLATE NOCASE, id LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;

    // The credits of exactly the works of this page: the ids go in as a JSON array, so the page
    // query is not run a second time.
    let ids = format!(
        "[{}]",
        works
            .iter()
            .map(|w| w.id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    #[derive(FromRow)]
    struct Credit {
        work_id: i64,
        #[sqlx(flatten)]
        contributor: Contributor,
    }
    let credits = sqlx::query_as::<_, Credit>(
        "SELECT wa.work_id, a.id AS author_id, a.name, wa.role, wa.position
         FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.work_id IN (SELECT value FROM json_each(?))
         ORDER BY wa.work_id, wa.position",
    )
    .bind(ids)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut by_work: HashMap<i64, Vec<Contributor>> = HashMap::new();
    for credit in credits {
        by_work
            .entry(credit.work_id)
            .or_default()
            .push(credit.contributor);
    }
    Ok(works
        .into_iter()
        .map(|work| WorkWithAuthors {
            authors: by_work.remove(&work.id).unwrap_or_default(),
            work,
        })
        .collect())
}

/// Total number of works (for paging).
pub async fn count(db: &Db) -> Result<i64> {
    let (n,) = sqlx::query_as("SELECT COUNT(*) FROM works")
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}

/// The id of the series called `name`, creating it if needed. Names are matched by
/// [`domain::normalize_name`] (case, Unicode form and spacing are ignored); the first spelling is
/// kept. If several series already share the key, the oldest is returned.
pub async fn series_get_or_create(db: &Db, name: &str) -> Result<i64> {
    // IMMEDIATE: two callers cannot both miss the same new series.
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let id = crate::edit::series_get_or_create_tx(&mut tx, name).await?;
    tx.commit().await?;
    Ok(id)
}

/// The oldest work with this ISBN or this ASIN (either may be `None`, which matches nothing).
/// Returns its id.
pub async fn find_by_identifiers(
    db: &Db,
    isbn: Option<&str>,
    asin: Option<&str>,
) -> Result<Option<i64>> {
    let id = sqlx::query_scalar(
        "SELECT id FROM works
         WHERE (?1 IS NOT NULL AND isbn = ?1) OR (?2 IS NOT NULL AND asin = ?2)
         ORDER BY id LIMIT 1",
    )
    .bind(isbn)
    .bind(asin)
    .fetch_optional(db.pool())
    .await?;
    Ok(id)
}

/// Give a work the identifiers it lacks (the audiobook brings the ASIN the ebook did not have).
/// Never replaces an identifier. Does nothing, and leaves `updated_at` alone, when there is
/// nothing to add.
pub async fn fill_identifiers(
    db: &Db,
    work_id: i64,
    isbn: Option<&str>,
    asin: Option<&str>,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE works
         SET isbn = COALESCE(isbn, ?1), asin = COALESCE(asin, ?2), updated_at = ?3
         WHERE id = ?4 AND ((isbn IS NULL AND ?1 IS NOT NULL) OR (asin IS NULL AND ?2 IS NOT NULL))",
    )
    .bind(isbn)
    .bind(asin)
    .bind(now)
    .bind(work_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Which works [`search`] returns. Empty fields do not filter.
#[derive(Debug, Clone, Default)]
pub struct WorkFilter {
    /// Words that must each appear (case-insensitive substring) in the title, the subtitle or the
    /// name of a credited person. Case is folded for ASCII letters in titles, and for all
    /// Unicode letters in names ([`domain::normalize_name`]).
    pub q: Option<String>,
    /// Only works that have an item in this library.
    pub library_id: Option<i64>,
    /// Only works that have an item of this kind. Together with `library_id`, the same item must
    /// match both.
    pub kind: Option<ItemKind>,
    /// A checked filter of the filter language ([`crate::filter`]), evaluated for the viewer.
    pub expr: Option<Filter>,
    /// Show the works the viewer hid too (ADR 0014). Off by default.
    pub include_hidden: bool,
    /// Only the works the viewer hid (implies `include_hidden`).
    pub hidden_only: bool,
    /// The order. `None`: by title.
    pub sort: Option<Sort>,
}

/// The format and filter chips of the works list, for counting matches elsewhere (series,
/// folders): the same conditions, from the same code.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkMatch {
    /// As [`WorkFilter::library_id`].
    pub library_id: Option<i64>,
    /// As [`WorkFilter::kind`].
    pub kind: Option<ItemKind>,
    /// As [`WorkFilter::expr`].
    pub expr: Option<Filter>,
}

/// What to order a list of works by (ADR 0014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    /// By title, ignoring ASCII case. Ascending by default.
    Title,
    /// By the day it was added. Newest first by default.
    Added,
    /// By series name, then the reading order inside the series; works without a series last.
    Series,
    /// By the viewer's rating. Best first by default; unrated works last.
    Rating,
    /// By when the viewer last read or listened to it. Most recent first by default; works they
    /// never opened last.
    LastRead,
    /// By the first author, surname first. Ascending by default; works without an author last.
    Author,
    /// By the year of publication. Newest first by default; works without a year last.
    Published,
    /// By position in a series, then title (the OPDS series feed).
    SeriesIndex,
    /// The order of a reading list (`Extra::collection_id`), then title. Not parseable: the
    /// folder code asks for it.
    Collection,
}

/// A [`SortKey`] and its direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    /// The opposite of the key's default direction.
    pub reverse: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            key: SortKey::Title,
            reverse: false,
        }
    }
}

impl Sort {
    /// `title`, `author`, `added`, `published`, `series`, `rating` or `last_read`, with a `-` in front for the opposite
    /// direction (`-title` is Z to A, `-added` oldest first). Anything else is an error that says
    /// what is accepted.
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let (reverse, name) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let key = match name {
            "title" => SortKey::Title,
            "added" => SortKey::Added,
            "series" => SortKey::Series,
            "rating" => SortKey::Rating,
            "last_read" => SortKey::LastRead,
            "author" => SortKey::Author,
            "published" => SortKey::Published,
            _ => {
                return Err(format!(
                    "{text:?} is not a sort. Use title, author, added, published, series, rating \
                     or last_read, optionally with a - in front to reverse it."
                ));
            }
        };
        Ok(Self { key, reverse })
    }
}

/// A work as the list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkSummary {
    pub work: Work,
    pub series_name: Option<String>,
    /// All credits, in credit order.
    pub authors: Vec<Contributor>,
    /// The formats the work has, without repeats (`audio`, `epub`, `pdf` order).
    pub kinds: Vec<ItemKind>,
    /// The libraries holding an item of the work that the viewer may access, ascending.
    pub library_ids: Vec<i64>,
    pub has_cover: bool,
    /// True if no item of the work is present: it has none, or all are missing.
    pub missing: bool,
    /// The viewer hid it (only listed when they ask for hidden works too).
    pub hidden: bool,
    /// It waits for a person to pick its metadata. Always false for a viewer who may not identify
    /// books ([`Access::may_identify`]).
    pub needs_review: bool,
    /// When the viewer last read or listened to it (unix seconds).
    pub last_read_at: Option<i64>,
    /// The first author's name, surname first: what the `author` sort goes by.
    pub author_sort: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkPage {
    /// How many works match the filter in total (not only on this page).
    pub total: i64,
    pub works: Vec<WorkSummary>,
}

#[derive(FromRow)]
struct SummaryRow {
    #[sqlx(flatten)]
    work: Work,
    series_name: Option<String>,
    kinds: Option<String>,
    /// A JSON array.
    library_ids: String,
    has_cover: bool,
    missing: bool,
    hidden: bool,
    needs_review: bool,
    last_read_at: Option<i64>,
    author_sort: Option<String>,
}

/// SQL: when the viewer last read or listened to the work `w` (unix seconds), or NULL.
pub(crate) fn last_read_sql(access: &Access, w: &str) -> String {
    // CROSS JOIN keeps this order: the items of the work, then the position in each. The other way
    // round every position of the viewer is looked at for every work.
    format!(
        "(SELECT MAX(lp.updated_at) FROM items li CROSS JOIN progress lp ON lp.item_id = li.id \
         WHERE lp.user_id = {} AND li.work_id = {w}.id)",
        access.user_id
    )
}

/// `%text%` for a `LIKE ... ESCAPE '\'`, with the wildcards in `text` made literal.
fn like_contains(text: &str) -> String {
    let mut pattern = String::from("%");
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

/// Extra conditions and an order for [`search_ext`] (the OPDS catalogue uses them).
#[derive(Debug, Clone, Default)]
pub(crate) struct Extra {
    /// Only these works (a JSON array of ids).
    pub ids: Option<String>,
    /// Only works credited to this person (any role).
    pub author_id: Option<i64>,
    /// Only works in this series.
    pub series_id: Option<i64>,
    /// Only works with at least one item that is present on disk.
    pub only_present: bool,
    /// Only works in this folder (a normal one; the caller checked the viewer may read it).
    pub collection_id: Option<i64>,
    /// A search word may also be in the name of the work's series (the Library of books and
    /// series, ADR 0034; `series.name_key`, as the list of series compares).
    pub series_names: bool,
}

/// The most words of one search that are looked for. A pasted title has fewer that count.
pub(crate) const MAX_SEARCH_WORDS: usize = 16;

/// The words a search has to find. Each costs a look through every title and name, so one that is
/// a part of another is left out (what has "cathedral" has "the"), and of more than
/// [`MAX_SEARCH_WORDS`] the longest are taken.
pub(crate) fn search_words(text: &str) -> Vec<&str> {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    // As titles and as names are compared.
    let mut kept: Vec<(&str, String, String)> = Vec::new();
    for word in words {
        if kept.len() == MAX_SEARCH_WORDS {
            break;
        }
        let (title, name) = (word.to_ascii_lowercase(), domain::normalize_name(word));
        if !kept
            .iter()
            .any(|(_, t, n)| t.contains(&title) && n.contains(&name))
        {
            kept.push((word, title, name));
        }
    }
    kept.into_iter().map(|(word, ..)| word).collect()
}

/// ` AND (title/subtitle/credit contains each word of text)` for the words of `text`.
pub(crate) fn push_text_terms(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    text: &str,
    series_names: bool,
) {
    for term in search_words(text) {
        // The ids that match, found once (titles in `works_search`, names in `authors_name_key`).
        qb.push(" AND (w.id IN (SELECT tw.id FROM works tw WHERE tw.title LIKE ")
            .push_bind(like_contains(term))
            .push(" ESCAPE '\\' OR tw.subtitle LIKE ")
            .push_bind(like_contains(term))
            .push(
                " ESCAPE '\\') OR w.id IN (SELECT wa.work_id FROM authors a \
                 CROSS JOIN work_authors wa ON wa.author_id = a.id WHERE a.name_key LIKE ",
            )
            .push_bind(like_contains(&domain::normalize_name(term)))
            .push(" ESCAPE '\\')");
        if series_names {
            qb.push(" OR w.series_id IN (SELECT qs.id FROM series qs WHERE qs.name_key LIKE ")
                .push_bind(like_contains(&domain::normalize_name(term)))
                .push(" ESCAPE '\\')");
        }
        qb.push(")");
    }
}

pub(crate) fn push_filters(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    access: &Access,
    filter: &WorkFilter,
    extra: &Extra,
) {
    // The access condition comes first and is never optional (ADR 0014).
    qb.push(" WHERE ").push(access.work_cond("w"));
    if filter.hidden_only {
        qb.push(" AND ").push(access.hidden_cond("w"));
    } else if !filter.include_hidden {
        qb.push(" AND ").push(access.shown_cond("w"));
    }
    if let Some(ids) = &extra.ids {
        qb.push(" AND w.id IN (SELECT value FROM json_each(")
            .push_bind(ids.clone())
            .push("))");
    }
    if let Some(author_id) = extra.author_id {
        qb.push(" AND w.id IN (SELECT x.work_id FROM work_authors x WHERE x.author_id = ")
            .push_bind(author_id)
            .push(")");
    }
    if let Some(series_id) = extra.series_id {
        qb.push(" AND w.series_id = ").push_bind(series_id);
    }
    if let Some(collection_id) = extra.collection_id {
        qb.push(
            " AND w.id IN (SELECT xcw.work_id FROM collection_works xcw \
             WHERE xcw.deleted_at IS NULL AND xcw.collection_id = ",
        )
        .push_bind(collection_id)
        .push(")");
    }
    if extra.only_present {
        qb.push(format!(
            " AND EXISTS (SELECT 1 FROM items p WHERE p.work_id = w.id \
             AND p.missing_since IS NULL AND {})",
            access.item_of_visible_work_cond("p")
        ));
    }
    push_items_match(qb, access, filter.library_id, filter.kind);
    if let Some(q) = filter.q.as_deref() {
        push_text_terms(qb, q, extra.series_names);
    }
    if let Some(expr) = &filter.expr {
        qb.push(" AND ");
        expr.push_sql(qb, access);
    }
}

/// ` AND (an item the viewer may see is in the library and of the kind)` for those given.
fn push_items_match(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    access: &Access,
    library_id: Option<i64>,
    kind: Option<ItemKind>,
) {
    if library_id.is_none() && kind.is_none() {
        return;
    }
    qb.push(format!(
        " AND EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND {}",
        access.item_of_visible_work_cond("i")
    ));
    if let Some(library_id) = library_id {
        qb.push(" AND i.library_id = ").push_bind(library_id);
    }
    if let Some(kind) = kind {
        qb.push(" AND i.kind = ").push_bind(kind.as_str());
    }
    qb.push(")");
}

/// A boolean SQL expression: the work `w` matches the chips (`1` without any). The caller has
/// already limited `w` to what the viewer may see.
pub(crate) fn push_match(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    access: &Access,
    chips: &WorkMatch,
) {
    qb.push("(1");
    push_items_match(qb, access, chips.library_id, chips.kind);
    if let Some(expr) = &chips.expr {
        qb.push(" AND ");
        expr.push_sql(qb, access);
    }
    qb.push(")");
}

/// How many of the works that match have each genre, format and language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facets {
    /// Genre slug and works, most works first.
    pub genres: Vec<(String, i64)>,
    /// Item kind and works.
    pub formats: Vec<(ItemKind, i64)>,
    /// Primary language code (`en` for `en-GB`) and works.
    pub languages: Vec<(String, i64)>,
    /// Tag and works, most works first, at most [`MAX_FACET_TAGS`].
    pub tags: Vec<(String, i64)>,
    /// The viewer's own normal folders, by name, also those with no matching work.
    pub shelves: Vec<ShelfCount>,
}

/// A normal folder and how many of the works that match are in it.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct ShelfCount {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    #[sqlx(default)]
    pub count: i64,
}

/// The most tags [`facets`] names.
pub const MAX_FACET_TAGS: usize = 50;

/// Counts by value, most works first.
fn ranked(counts: HashMap<String, i64>) -> Vec<(String, i64)> {
    let mut list: Vec<(String, i64)> = counts.into_iter().collect();
    list.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list
}

/// The genres and the languages of the works that match `filter` and that the viewer may see,
/// with counts. One pass over the works.
async fn genres_and_languages(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
) -> Result<(Vec<(String, i64)>, Vec<(String, i64)>)> {
    // Few different values, so few rows, however many works there are.
    let mut qb = sqlx::QueryBuilder::new(format!(
        "SELECT w.genres, w.language, COUNT(*) FROM {BROWSE}"
    ));
    push_filters(&mut qb, access, filter, &Extra::default());
    qb.push(" GROUP BY w.genres, w.language");
    let rows: Vec<(String, Option<String>, i64)> = qb.build_query_as().fetch_all(db.pool()).await?;
    let mut genres: HashMap<String, i64> = HashMap::new();
    let mut languages: HashMap<String, i64> = HashMap::new();
    for (list, language, works) in rows {
        // A set: a genre named twice is one work.
        for slug in parse_string_array(&list)
            .into_iter()
            .collect::<std::collections::HashSet<_>>()
        {
            if domain::genre::is_genre(&slug) {
                *genres.entry(slug).or_default() += works;
            }
        }
        // `en` for `en-GB`.
        let code = language.as_deref().and_then(|l| l.split(['-', '_']).next());
        if let Some(code) = code.filter(|c| !c.is_empty()) {
            *languages.entry(code.to_ascii_lowercase()).or_default() += works;
        }
    }
    Ok((ranked(genres), ranked(languages)))
}

/// The genres of the works that match `filter` and that the viewer may see, with counts.
pub async fn genre_counts(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
) -> Result<Vec<(String, i64)>> {
    Ok(genres_and_languages(db, access, filter).await?.0)
}

/// The libraries the filter narrows to: its `library_id`, or a `library_id` condition that must
/// hold (on its own or in the outermost `all`).
fn chosen_libraries(filter: &WorkFilter) -> Vec<i64> {
    let of = |f: &Filter| match f {
        Filter::Cond(crate::filter::Cond::LibraryId(ids)) => ids.clone(),
        _ => Vec::new(),
    };
    let mut out: Vec<i64> = filter.library_id.into_iter().collect();
    match &filter.expr {
        Some(Filter::All(list)) => out.extend(list.iter().flat_map(of)),
        Some(single) => out.extend(of(single)),
        None => {}
    }
    out
}

/// The tag lists of the works that match. The tags are in `works_shelf`, not in the index of the
/// lists: the ids come from that one, the tags of each from this one.
fn tags_query(access: &Access, filter: &WorkFilter) -> sqlx::QueryBuilder<sqlx::Sqlite> {
    let mut qb = sqlx::QueryBuilder::new(format!(
        "SELECT tw.tags FROM works tw INDEXED BY works_shelf \
         WHERE tw.tags <> '[]' AND tw.id IN (SELECT w.id FROM {BROWSE}"
    ));
    push_filters(&mut qb, access, filter, &Extra::default());
    qb.push(")");
    qb
}

/// How many of these tag lists have each tag, the [`MAX_FACET_TAGS`] most used first. Tags are the
/// same as the `tag` condition takes them (ASCII case ignored), under their most used spelling.
/// With `tag_q`, only those that contain it (case, accents and punctuation ignored).
fn count_tags(lists: &[String], tag_q: Option<&str>) -> Vec<(String, i64)> {
    // By spelling first: there are far fewer of those than tags to count.
    let mut spellings: HashMap<Cow<'_, str>, i64> = HashMap::new();
    for list in lists {
        // As they stand in the list, copied only when JSON escaped something in one.
        let tags: Vec<Cow<'_, str>> = match serde_json::from_str::<Vec<&str>>(list) {
            Ok(tags) => tags.into_iter().map(Cow::Borrowed).collect(),
            Err(_) => parse_string_array(list)
                .into_iter()
                .map(Cow::Owned)
                .collect(),
        };
        for (i, tag) in tags.iter().enumerate() {
            if tags[..i].iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                continue;
            }
            match spellings.get_mut(tag.as_ref()) {
                Some(works) => *works += 1,
                None => {
                    spellings.insert(tag.clone(), 1);
                }
            }
        }
    }
    // Total, and the count and text of the most used spelling.
    let mut merged: HashMap<String, (i64, i64, String)> = HashMap::new();
    for (tag, works) in spellings {
        let tag = tag.into_owned();
        let entry = merged.entry(tag.to_ascii_lowercase()).or_default();
        entry.0 += works;
        if works > entry.1 || (works == entry.1 && tag < entry.2) {
            entry.1 = works;
            entry.2 = tag;
        }
    }
    let wanted = tag_q.map(domain::link::fold);
    let counts = merged
        .into_values()
        .filter(|(_, _, tag)| {
            wanted
                .as_deref()
                .is_none_or(|w| domain::link::fold(tag).contains(w))
        })
        .map(|(works, _, tag)| (tag, works))
        .collect();
    let mut list = ranked(counts);
    list.truncate(MAX_FACET_TAGS);
    list
}

/// How many works of each of these folders match.
fn shelf_counts_query(
    access: &Access,
    filter: &WorkFilter,
    shelves: String,
) -> sqlx::QueryBuilder<sqlx::Sqlite> {
    // Each book of a folder is looked up by its id: the folders hold fewer books than the library.
    let mut qb = sqlx::QueryBuilder::new(
        "SELECT cw.collection_id, COUNT(*) FROM collection_works cw \
         CROSS JOIN works w ON w.id = cw.work_id AND cw.deleted_at IS NULL \
         AND cw.collection_id IN (SELECT value FROM json_each(",
    );
    qb.push_bind(shelves).push("))");
    push_filters(&mut qb, access, filter, &Extra::default());
    qb.push(" GROUP BY cw.collection_id");
    qb
}

/// The viewer's own normal folders with how many of the works that match each holds.
async fn shelf_counts(db: &Db, access: &Access, filter: &WorkFilter) -> Result<Vec<ShelfCount>> {
    let mut shelves: Vec<ShelfCount> = sqlx::query_as(
        "SELECT id, name, parent_id FROM collections
         WHERE user_id = ? AND deleted_at IS NULL AND kind = 'folder'
         ORDER BY name COLLATE NOCASE, id",
    )
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    if shelves.is_empty() {
        return Ok(shelves);
    }
    let ids: Vec<i64> = shelves.iter().map(|s| s.id).collect();
    let ids = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_owned());
    let counts: Vec<(i64, i64)> = shelf_counts_query(access, filter, ids)
        .build_query_as()
        .fetch_all(db.pool())
        .await?;
    let counts: HashMap<i64, i64> = counts.into_iter().collect();
    for shelf in &mut shelves {
        shelf.count = counts.get(&shelf.id).copied().unwrap_or(0);
    }
    Ok(shelves)
}

/// The genres, formats, languages and tags of the works that match, and how many of them are in
/// each of the viewer's folders, under the same rules as [`search`].
pub async fn facets(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
    tag_q: Option<&str>,
) -> Result<Facets> {
    // Each reads all that matches: side by side, they take as long as the slowest.
    let ((genres, languages), formats, tags, shelves) = tokio::try_join!(
        genres_and_languages(db, access, filter),
        format_counts(db, access, filter),
        tag_counts(db, access, filter, tag_q),
        shelf_counts(db, access, filter),
    )?;
    Ok(Facets {
        genres,
        formats,
        languages,
        tags,
        shelves,
    })
}

async fn tag_counts(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
    tag_q: Option<&str>,
) -> Result<Vec<(String, i64)>> {
    let lists: Vec<String> = tags_query(access, filter)
        .build_query_scalar()
        .fetch_all(db.pool())
        .await?;
    Ok(count_tags(&lists, tag_q))
}

/// The formats of the works that match, with counts.
async fn format_counts(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
) -> Result<Vec<(ItemKind, i64)>> {
    let mut qb = sqlx::QueryBuilder::new(format!(
        "SELECT fi.kind, COUNT(DISTINCT w.id) FROM {BROWSE} CROSS JOIN items fi ON fi.work_id = w.id AND {}",
        access.item_of_visible_work_cond("fi")
    ));
    // With libraries chosen, only their items say which formats there are.
    let libraries = chosen_libraries(filter);
    if !libraries.is_empty() {
        let list = libraries
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        qb.push(format!(" AND fi.library_id IN ({list})"));
    }
    push_filters(&mut qb, access, filter, &Extra::default());
    qb.push(" GROUP BY fi.kind ORDER BY fi.kind");
    let kinds: Vec<(String, i64)> = qb.build_query_as().fetch_all(db.pool()).await?;

    Ok(kinds
        .into_iter()
        .filter_map(|(k, n)| Some((k.parse().ok()?, n)))
        .collect())
}

/// What the order of [`push_order`] looks at besides the work `w`: goes after `FROM works w`.
/// Joins at most one row to each work.
pub(crate) fn push_order_join(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    access: &Access,
    extra: &Extra,
    sort: Sort,
) {
    let user = access.user_id;
    match sort.key {
        SortKey::Series => {
            qb.push(" LEFT JOIN series s ON s.id = w.series_id");
        }
        SortKey::Rating => {
            qb.push(format!(
                " LEFT JOIN reviews rv ON rv.user_id = {user} AND rv.work_id = w.id \
                 AND rv.deleted_at IS NULL"
            ));
        }
        SortKey::LastRead => {
            // As `last_read_sql`, for all works at once.
            qb.push(format!(
                " LEFT JOIN (SELECT li.work_id AS work_id, MAX(lp.updated_at) AS read_at \
                 FROM progress lp JOIN items li ON li.id = lp.item_id \
                 WHERE lp.user_id = {user} GROUP BY li.work_id) lr ON lr.work_id = w.id"
            ));
        }
        SortKey::Collection => {
            qb.push(
                " LEFT JOIN collection_works ocw ON ocw.work_id = w.id AND ocw.collection_id = ",
            )
            .push_bind(extra.collection_id.unwrap_or(0));
        }
        SortKey::Title
        | SortKey::Added
        | SortKey::Author
        | SortKey::Published
        | SortKey::SeriesIndex => {}
    }
}

/// ` ORDER BY ...`, over the works `w` and what [`push_order_join`] joined to them.
fn push_order(qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>, sort: Sort) {
    let dir = |default_desc: bool| {
        if default_desc != sort.reverse {
            " DESC"
        } else {
            ""
        }
    };
    qb.push(" ORDER BY ");
    // Every order ends with the title and the id, so that pages do not overlap.
    const BY_TITLE: &str = "w.sort_title, w.id";
    match sort.key {
        // The order of the index `works_browse`: nothing is sorted.
        SortKey::Title => qb.push(format!("w.sort_title{0}, w.id{0}", dir(false))),
        // The stored key of the surname-first name (migration 0020).
        SortKey::Author => qb.push(format!(
            "w.author_sort_key IS NULL, w.author_sort_key{}, {BY_TITLE}",
            dir(false)
        )),
        SortKey::Published => qb.push(format!(
            "w.published_year IS NULL, w.published_year{}, {BY_TITLE}",
            dir(true)
        )),
        SortKey::Added => qb.push(format!("w.created_at{}, {BY_TITLE}", dir(true))),
        SortKey::Series => {
            let d = dir(false);
            qb.push(format!(
                "w.series_id IS NULL, s.sort_name{d}, w.series_id, \
                 (w.volume_number IS NULL AND w.chapter_number IS NULL), \
                 w.volume_number IS NULL, w.volume_number{d}, \
                 w.chapter_number IS NULL, w.chapter_number{d}, \
                 w.series_index IS NULL, w.series_index{d}, {BY_TITLE}"
            ))
        }
        SortKey::Rating => qb.push(format!(
            "rv.rating_half_stars IS NULL, rv.rating_half_stars{}, {BY_TITLE}",
            dir(true)
        )),
        SortKey::LastRead => qb.push(format!(
            "lr.read_at IS NULL, lr.read_at{}, {BY_TITLE}",
            dir(true)
        )),
        SortKey::Collection => {
            let d = dir(false);
            qb.push(format!("ocw.position{d}, w.sort_title{d}, w.id{d}"))
        }
        SortKey::SeriesIndex => qb.push(format!(
            "w.series_index IS NULL, w.series_index, {BY_TITLE}"
        )),
    };
}

/// The works for a list, read from the index that has all that lists filter, sort and count by
/// (migration 0024). Said out loud: left to itself, SQLite may take another one and then has to
/// read `works` for every row, which takes ten times as long. A query with this may only name the
/// columns of that index; the tests check it.
pub(crate) const BROWSE: &str = "works w INDEXED BY works_browse";

/// What the works of a list are read from: [`BROWSE`], or by id when only a few are asked for.
fn source(filter: &WorkFilter, extra: &Extra) -> &'static str {
    let few = filter.hidden_only
        || extra.ids.is_some()
        || extra.author_id.is_some()
        || extra.series_id.is_some()
        || extra.collection_id.is_some();
    if few { "works w" } else { BROWSE }
}

/// How many works match.
fn count_query(
    access: &Access,
    filter: &WorkFilter,
    extra: &Extra,
) -> sqlx::QueryBuilder<sqlx::Sqlite> {
    let mut qb = sqlx::QueryBuilder::new(format!("SELECT COUNT(*) FROM {}", source(filter, extra)));
    push_filters(&mut qb, access, filter, extra);
    qb
}

/// The ids of the works that match, in order. Whole works are only read for the few that are shown.
fn ids_query(
    access: &Access,
    filter: &WorkFilter,
    extra: &Extra,
    limit: i64,
    offset: i64,
) -> sqlx::QueryBuilder<sqlx::Sqlite> {
    let sort = filter.sort.unwrap_or_default();
    let mut qb = sqlx::QueryBuilder::new(format!("SELECT w.id FROM {}", source(filter, extra)));
    push_order_join(&mut qb, access, extra, sort);
    push_filters(&mut qb, access, filter, extra);
    push_order(&mut qb, sort);
    qb.push(" LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);
    qb
}

/// The ids of one page of the works that match, and how many match in all.
pub(crate) async fn page_of_ids(
    conn: &mut sqlx::SqliteConnection,
    access: &Access,
    filter: &WorkFilter,
    extra: &Extra,
    limit: i64,
    offset: i64,
) -> Result<IdPage> {
    let ids: Vec<i64> = ids_query(access, filter, extra, limit, offset)
        .build_query_scalar()
        .fetch_all(&mut *conn)
        .await?;
    let found = i64::try_from(ids.len()).unwrap_or(i64::MAX);
    // A page that is not full is the last one: it says how many there are.
    let total = if found < limit && (found > 0 || offset == 0) {
        offset.max(0) + found
    } else {
        count_query(access, filter, extra)
            .build_query_scalar()
            .fetch_one(&mut *conn)
            .await?
    };
    Ok(IdPage { total, ids })
}

/// One page of the works that match `filter`, ordered by title (ignoring ASCII case), then id,
/// with the total number of matches. The page and the total come from one snapshot.
pub async fn search(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
    limit: i64,
    offset: i64,
) -> Result<WorkPage> {
    search_ext(db, access, filter, &Extra::default(), limit, offset).await
}

/// [`search`] with the extra conditions and orders of [`Extra`].
pub(crate) async fn search_ext(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
    extra: &Extra,
    limit: i64,
    offset: i64,
) -> Result<WorkPage> {
    let mut tx = db.pool().begin().await?;
    let IdPage { total, ids } = page_of_ids(&mut tx, access, filter, extra, limit, offset).await?;
    let works = details(&mut tx, access, &ids).await?;
    tx.commit().await?;
    Ok(WorkPage { total, works })
}

/// What a card shows of these works (the ids of a page, which the caller held to what the viewer
/// may see), in the order given.
pub(crate) async fn details(
    tx: &mut sqlx::SqliteConnection,
    access: &Access,
    ids: &[i64],
) -> Result<Vec<WorkSummary>> {
    let ids = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());

    let rows: Vec<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.*, s.name AS series_name,
                EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id) AS has_cover,
                NOT EXISTS (SELECT 1 FROM items i
                            WHERE i.work_id = w.id AND i.missing_since IS NULL AND {item_cond}) AS missing,
                (SELECT group_concat(kind) FROM
                    (SELECT DISTINCT kind FROM items i WHERE work_id = w.id AND {item_cond}
                     ORDER BY kind)) AS kinds,
                (SELECT json_group_array(library_id) FROM
                    (SELECT DISTINCT library_id FROM items i WHERE work_id = w.id AND {item_cond}
                     ORDER BY library_id)) AS library_ids,
                EXISTS (SELECT 1 FROM hidden_works hw WHERE hw.user_id = {user_id}
                        AND hw.work_id = w.id AND hw.deleted_at IS NULL) AS hidden,
                ({may_identify} AND EXISTS (SELECT 1 FROM work_match wm WHERE wm.work_id = w.id
                        AND wm.state = 'needs_review')) AS needs_review,
                {last_read} AS last_read_at,
                (SELECT au.sort_name FROM work_authors aw JOIN authors au ON au.id = aw.author_id
                 WHERE aw.work_id = w.id AND aw.role = 'author'
                 ORDER BY aw.position LIMIT 1) AS author_sort
         FROM json_each(?) page CROSS JOIN works w ON w.id = page.value
         LEFT JOIN series s ON s.id = w.series_id
         ORDER BY page.key",
        item_cond = access.item_of_visible_work_cond("i"),
        user_id = access.user_id,
        may_identify = i64::from(access.may_identify()),
        last_read = last_read_sql(access, "w"),
    )))
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await?;

    #[derive(FromRow)]
    struct Credit {
        work_id: i64,
        #[sqlx(flatten)]
        contributor: Contributor,
    }
    let credits = sqlx::query_as::<_, Credit>(
        "SELECT wa.work_id, a.id AS author_id, a.name, wa.role, wa.position
         FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.work_id IN (SELECT value FROM json_each(?))
         ORDER BY wa.work_id, wa.position",
    )
    .bind(ids)
    .fetch_all(&mut *tx)
    .await?;

    let mut by_work: HashMap<i64, Vec<Contributor>> = HashMap::new();
    for credit in credits {
        by_work
            .entry(credit.work_id)
            .or_default()
            .push(credit.contributor);
    }
    Ok(rows
        .into_iter()
        .map(|row| WorkSummary {
            authors: by_work.remove(&row.work.id).unwrap_or_default(),
            kinds: row
                .kinds
                .as_deref()
                .unwrap_or("")
                .split(',')
                .filter_map(|k| k.parse().ok())
                .collect(),
            series_name: row.series_name,
            library_ids: serde_json::from_str(&row.library_ids).unwrap_or_default(),
            has_cover: row.has_cover,
            missing: row.missing,
            hidden: row.hidden,
            needs_review: row.needs_review,
            last_read_at: row.last_read_at,
            author_sort: row.author_sort,
            work: row.work,
        })
        .collect())
}

/// The summaries of these works, those the viewer may see and has not hidden, in no
/// particular order.
pub async fn summaries_of(db: &Db, access: &Access, ids: &[i64]) -> Result<Vec<WorkSummary>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let extra = Extra {
        ids: Some(serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned())),
        ..Extra::default()
    };
    let limit = i64::try_from(ids.len()).unwrap_or(i64::MAX);
    let page = search_ext(db, access, &WorkFilter::default(), &extra, limit, 0).await?;
    Ok(page.works)
}

/// The most ids [`ids`] and [`crate::series::ids`] return: the size of a selection (ADR 0028).
pub const MAX_IDS: i64 = 10_000;

/// The ids of what matches a list, in its order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdPage {
    /// How many match in all, also beyond [`MAX_IDS`].
    pub total: i64,
    pub ids: Vec<i64>,
}

/// The ids of all the works [`search`] would list, in the same order, at most [`MAX_IDS`]. The
/// conditions and the order are the ones of [`search`].
pub async fn ids(db: &Db, access: &Access, filter: &WorkFilter) -> Result<IdPage> {
    let mut tx = db.pool().begin().await?;
    let page = page_of_ids(&mut tx, access, filter, &Extra::default(), MAX_IDS, 0).await?;
    tx.commit().await?;
    Ok(page)
}

/// The name of a series.
pub async fn series_name(db: &Db, id: i64) -> Result<Option<String>> {
    let name = sqlx::query_scalar("SELECT name FROM series WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(name)
}

/// The query plans of the lists, which decide how long they take on a large library: on 20,000
/// works a list that reads `works` instead of its index, or all positions of the reader for every
/// work, took 0.4 to 17 seconds. SQLite plans without statistics here (nothing runs `ANALYZE`), so
/// an empty database gives the plans of a full one.
#[cfg(test)]
pub(crate) mod plan_tests {
    use super::*;

    /// A line of `EXPLAIN QUERY PLAN`.
    #[derive(Debug)]
    pub(crate) struct Step {
        /// Of a part of the query, not of the query itself.
        inner: bool,
        /// Done for every work (or series), not once for the whole query.
        repeated: bool,
        pub(crate) what: String,
    }

    pub(crate) async fn plan(db: &Db, sql: &str) -> Vec<Step> {
        let rows: Vec<(i64, i64, i64, String)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
                .fetch_all(db.pool())
                .await
                .unwrap_or_else(|e| panic!("{e}: {sql}"));
        let parts: HashMap<i64, (i64, &str)> =
            rows.iter().map(|r| (r.0, (r.1, r.3.as_str()))).collect();
        let once = |mut parent: i64| {
            while let Some((above, what)) = parts.get(&parent) {
                if [
                    "LIST SUBQUERY",
                    "SCALAR SUBQUERY",
                    "MATERIALIZE",
                    "CO-ROUTINE",
                ]
                .iter()
                .any(|made_once| what.starts_with(made_once))
                {
                    return true;
                }
                parent = *above;
            }
            false
        };
        rows.iter()
            .map(|(_, parent, _, what)| Step {
                inner: *parent != 0,
                repeated: !once(*parent),
                what: what.clone(),
            })
            .collect()
    }

    /// Is the list read from its index?
    pub(crate) fn browses(plan: &[Step]) -> bool {
        plan.iter()
            .any(|s| s.what == "SCAN w USING COVERING INDEX works_browse")
    }

    /// Nothing is read from end to end but the index of the list, and small or indexed sets that
    /// are made once.
    pub(crate) fn assert_no_scans(plan: &[Step], what: &str) {
        for line in plan.iter().map(|s| s.what.as_str()) {
            if !line.starts_with("SCAN") {
                continue;
            }
            let fine = line == "SCAN w USING COVERING INDEX works_browse"
                || line == "SCAN ti USING INDEX items_trashed" // only trashed items are in it
                || line == "SCAN lw USING COVERING INDEX works_browse"
                || line == "SCAN tw USING COVERING INDEX works_search"
                || line == "SCAN tw USING COVERING INDEX works_shelf"
                || line == "SCAN a USING COVERING INDEX authors_name_key"
                || line.contains("VIRTUAL TABLE") // json_each of a parameter or a column
                || line.starts_with("SCAN (")
                || line == "SCAN agg"
                || line == "SCAN e" // the entries of the Library, made once (ADR 0034)
                // The names of the series, for a search: as few as there are series.
                || line == "SCAN qs USING COVERING INDEX series_name_key";
            assert!(fine, "{what}: {line}\n{plan:#?}");
        }
        // What is asked for every work is asked about that work. "All reads of this user between
        // two dates", for each of 8,000 works, took half a second.
        let asked = |s: &&Step| s.repeated && !s.what.starts_with("SEARCH w ");
        for step in plan.iter().filter(asked) {
            // `(id=?`: an index SQLite makes for one query.
            let keys = ["work_id=?", "rowid=?", "item_id=?", "library_id=?", "(id=?"];
            let by_key = keys.iter().any(|key| step.what.contains(key));
            assert!(
                by_key || !step.what.starts_with("SEARCH"),
                "{what}: {}\n{plan:#?}",
                step.what
            );
        }
    }

    /// An ordinary user and one with every limit.
    pub(crate) fn viewers() -> [Access; 2] {
        [
            Access::unrestricted(1),
            Access {
                libraries: Some(vec![1, 2]),
                max_age_rank: Some(4),
                ..Access::unrestricted(2)
            },
        ]
    }

    #[tokio::test]
    async fn every_list_of_works_reads_its_index_only() {
        let db = Db::open_in_memory().await.unwrap();
        let mut filters = vec![WorkFilter::default()];
        for sort in [
            "title",
            "added",
            "series",
            "rating",
            "last_read",
            "author",
            "published",
        ] {
            for name in [sort.to_owned(), format!("-{sort}")] {
                filters.push(WorkFilter {
                    sort: Some(Sort::parse(&name).unwrap()),
                    ..WorkFilter::default()
                });
            }
        }
        for expr in [
            r#"{"kind": ["epub", "pdf"]}"#,
            r#"{"library_id": 1}"#,
            r#"{"author": "Le Guin"}"#,
            r#"{"narrator": 3}"#,
            r#"{"series": "Earthsea"}"#,
            r#"{"genre": ["fantasy", "a word"]}"#,
            r#"{"tag": "wizards"}"#,
            r#"{"tag": ["wizards", "dragons"]}"#,
            r#"{"language": "en"}"#,
            r#"{"age_rating": {"max": "Teen"}}"#,
            r#"{"age_rating": "unrated"}"#,
            r#"{"read_status": "unread"}"#,
            r#"{"rating": {"min": 8}}"#,
            r#"{"rating": "none"}"#,
            r#"{"finished_on": {"from": "2026-01-01"}}"#,
            r#"{"added_at": {"from": "2026-01-01"}}"#,
            r#"{"has_progress": true}"#,
            r#"{"has_progress": false}"#,
            r#"{"in_collection": 3}"#,
            r#"{"in_collection": [3, 4]}"#,
            r#"{"text": "left hand"}"#,
            r#"{"match_state": "needs_review"}"#,
            r#"{"any": [{"tag": "a"}, {"text": "b"}, {"has_progress": true}]}"#,
        ] {
            filters.push(WorkFilter {
                expr: Some(Filter::parse(expr).unwrap()),
                ..WorkFilter::default()
            });
        }
        filters.push(WorkFilter {
            q: Some("left hand".into()),
            library_id: Some(1),
            kind: Some(ItemKind::Epub),
            ..WorkFilter::default()
        });
        for only in [true, false] {
            filters.push(WorkFilter {
                hidden_only: only,
                include_hidden: true,
                ..WorkFilter::default()
            });
        }
        let extra = Extra::default();
        for access in viewers() {
            for filter in &filters {
                let what = format!("{filter:?}");
                let page = ids_query(&access, filter, &extra, 60, 0);
                let page = plan(&db, page.sql().as_str()).await;
                let count = plan(&db, count_query(&access, filter, &extra).sql().as_str()).await;
                for plan in [&page, &count] {
                    assert_no_scans(plan, &what);
                    // What the user hid is found by id.
                    assert!(filter.hidden_only || browses(plan), "{what}: {plan:#?}");
                }
                // The default order is that of the index: a page stops where it is full.
                if filter.sort.is_none_or(|s| s.key == SortKey::Title) && !filter.hidden_only {
                    assert!(
                        !page
                            .iter()
                            .any(|s| !s.inner && s.what == "USE TEMP B-TREE FOR ORDER BY"),
                        "{what}: {page:#?}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn the_tags_and_shelves_of_the_facets_read_indexes_only() {
        let db = Db::open_in_memory().await.unwrap();
        for access in viewers() {
            let filter = WorkFilter::default();
            let query = tags_query(&access, &filter);
            let steps = plan(&db, query.sql().as_str()).await;
            assert!(browses(&steps), "{steps:#?}");
            assert_no_scans(&steps, "tags");
            let query = shelf_counts_query(&access, &filter, "[1]".into());
            let steps = plan(&db, query.sql().as_str()).await;
            // From the folders to their books by id: nothing is read from end to end.
            for start in [
                "SEARCH cw USING PRIMARY KEY (collection_id=?",
                "SEARCH w USING INTEGER PRIMARY KEY",
            ] {
                assert!(
                    steps.iter().any(|s| s.what.starts_with(start)),
                    "{steps:#?}"
                );
            }
            assert!(
                !steps
                    .iter()
                    .any(|s| s.what.starts_with("SCAN w") || s.what.starts_with("SCAN cw")),
                "{steps:#?}"
            );
        }
    }

    #[tokio::test]
    async fn a_few_works_are_found_by_id() {
        let db = Db::open_in_memory().await.unwrap();
        for extra in [
            Extra {
                ids: Some("[1,2]".into()),
                ..Extra::default()
            },
            Extra {
                author_id: Some(1),
                only_present: true,
                ..Extra::default()
            },
            Extra {
                series_id: Some(1),
                ..Extra::default()
            },
            Extra {
                collection_id: Some(1),
                ..Extra::default()
            },
        ] {
            for access in viewers() {
                let filter = WorkFilter::default();
                let page = ids_query(&access, &filter, &extra, 60, 0);
                let plan = plan(&db, page.sql().as_str()).await;
                assert!(
                    plan.iter().any(|s| s.what.starts_with("SEARCH w USING")),
                    "{extra:?}: {plan:#?}"
                );
                assert_no_scans(&plan, &format!("{extra:?}"));
            }
        }
    }
}

#[cfg(test)]
mod search_tests {
    use super::{MAX_SEARCH_WORDS, search_words};

    #[test]
    fn a_word_that_is_part_of_another_is_not_looked_for() {
        assert_eq!(search_words("the Cathedral  cathedral the"), ["Cathedral"]);
        assert_eq!(search_words("  "), Vec::<&str>::new());
        // As titles and as names are compared: 'é' is not a kind of 'e' in either.
        assert_eq!(search_words("caf\u{e9} e"), ["caf\u{e9}", "e"]);
    }

    #[test]
    fn a_long_title_is_looked_for_whole_and_a_list_of_letters_is_not() {
        let title = "The Strange Case of Dr Jekyll and Mr Hyde and Other Tales of Terror";
        let words = search_words(title);
        assert!(words.len() >= 11, "{words:?}");
        for word in title.split(' ') {
            assert!(
                words
                    .iter()
                    .any(|w| w.to_lowercase().contains(&word.to_lowercase())),
                "{word} is looked for"
            );
        }
        let letters: String = ('a'..='z')
            .chain('0'..='9')
            .flat_map(|c| [c, ' '])
            .collect();
        assert_eq!(search_words(&letters).len(), MAX_SEARCH_WORDS);
    }
}
