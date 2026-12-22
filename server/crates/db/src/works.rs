//! Works (the abstract book, ADR 0006), their authors/narrators/translators, and series.
//!
//! People and series are matched by `name_key` ([`domain::normalize_name`]: Unicode-lowercased,
//! NFC, whitespace collapsed), computed in Rust. Author names are *not* unique: two people can
//! share a name. Until author disambiguation exists (phase 3), [`insert`] reuses an author when
//! exactly one author has the same key and creates a new one otherwise.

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
                            title_key)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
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
    let key = domain::normalize_name(name);
    // IMMEDIATE: two callers cannot both miss the same new series.
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let existing: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM series WHERE name_key = ? ORDER BY id LIMIT 1")
            .bind(&key)
            .fetch_optional(&mut *tx)
            .await?;
    let id = match existing {
        Some((id,)) => id,
        None => {
            let (id,): (i64,) =
                sqlx::query_as("INSERT INTO series (name, name_key) VALUES (?, ?) RETURNING id")
                    .bind(name)
                    .bind(&key)
                    .fetch_one(&mut *tx)
                    .await?;
            id
        }
    };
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
    format!(
        "(SELECT MAX(lp.updated_at) FROM progress lp JOIN items li ON li.id = lp.item_id \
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
}

/// ` AND (title/subtitle/credit contains each word of text)` for the words of `text`.
pub(crate) fn push_text_terms(qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>, text: &str) {
    for term in text.split_whitespace() {
        qb.push(" AND (w.title LIKE ")
            .push_bind(like_contains(term))
            .push(" ESCAPE '\\' OR w.subtitle LIKE ")
            .push_bind(like_contains(term))
            .push(
                " ESCAPE '\\' OR EXISTS (SELECT 1 FROM work_authors wa \
                 JOIN authors a ON a.id = wa.author_id \
                 WHERE wa.work_id = w.id AND a.name_key LIKE ",
            )
            .push_bind(like_contains(&domain::normalize_name(term)))
            .push(" ESCAPE '\\'))");
    }
}

fn push_filters(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    access: &Access,
    filter: &WorkFilter,
    extra: &Extra,
) {
    // The access condition comes first and is never optional (ADR 0014).
    qb.push(" WHERE ").push(access.work_cond("w"));
    if filter.hidden_only {
        qb.push(" AND NOT ").push(access.not_hidden_cond("w"));
    } else if !filter.include_hidden {
        qb.push(" AND ").push(access.shown_cond("w"));
    }
    if let Some(ids) = &extra.ids {
        qb.push(" AND w.id IN (SELECT value FROM json_each(")
            .push_bind(ids.clone())
            .push("))");
    }
    if let Some(author_id) = extra.author_id {
        qb.push(
            " AND EXISTS (SELECT 1 FROM work_authors x WHERE x.work_id = w.id AND x.author_id = ",
        )
        .push_bind(author_id)
        .push(")");
    }
    if let Some(series_id) = extra.series_id {
        qb.push(" AND w.series_id = ").push_bind(series_id);
    }
    if let Some(collection_id) = extra.collection_id {
        qb.push(" AND EXISTS (SELECT 1 FROM collection_works xcw WHERE xcw.collection_id = ")
            .push_bind(collection_id)
            .push(" AND xcw.work_id = w.id AND xcw.deleted_at IS NULL)");
    }
    if extra.only_present {
        qb.push(format!(
            " AND EXISTS (SELECT 1 FROM items p WHERE p.work_id = w.id \
             AND p.missing_since IS NULL AND {})",
            access.item_cond("p")
        ));
    }
    push_items_match(qb, access, filter.library_id, filter.kind);
    if let Some(q) = filter.q.as_deref() {
        push_text_terms(qb, q);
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
        access.item_cond("i")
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
}

/// The genres of the works that match `filter` and that the viewer may see, with counts.
pub async fn genre_counts(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
) -> Result<Vec<(String, i64)>> {
    let mut qb = sqlx::QueryBuilder::new(
        "SELECT g.value, COUNT(DISTINCT w.id) FROM works w JOIN json_each(w.genres) g",
    );
    push_filters(&mut qb, access, filter, &Extra::default());
    qb.push(" GROUP BY g.value ORDER BY 2 DESC, 1");
    let rows: Vec<(String, i64)> = qb.build_query_as().fetch_all(db.pool()).await?;
    Ok(rows
        .into_iter()
        .filter(|(slug, _)| domain::genre::is_genre(slug))
        .collect())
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

/// The genres, formats and languages of the works that match, under the same rules as
/// [`search`].
pub async fn facets(db: &Db, access: &Access, filter: &WorkFilter) -> Result<Facets> {
    let genres = genre_counts(db, access, filter).await?;

    let mut qb = sqlx::QueryBuilder::new(format!(
        "SELECT fi.kind, COUNT(DISTINCT w.id) FROM works w JOIN items fi ON fi.work_id = w.id AND {}",
        access.item_cond("fi")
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

    let mut qb = sqlx::QueryBuilder::new(
        "SELECT lower(substr(w.language, 1, instr(replace(w.language, '_', '-') || '-', '-') - 1)), \
         COUNT(*) FROM works w",
    );
    push_filters(&mut qb, access, filter, &Extra::default());
    qb.push(" AND w.language IS NOT NULL AND w.language <> '' GROUP BY 1 ORDER BY 2 DESC, 1");
    let languages: Vec<(String, i64)> = qb.build_query_as().fetch_all(db.pool()).await?;

    Ok(Facets {
        genres,
        formats: kinds
            .into_iter()
            .filter_map(|(k, n)| Some((k.parse().ok()?, n)))
            .collect(),
        languages: languages
            .into_iter()
            .filter(|(c, _)| !c.is_empty())
            .collect(),
    })
}

/// ` ORDER BY ...` for the page query and [`ids`] (`s` is the joined series).
fn push_order(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    access: &Access,
    extra: &Extra,
    sort: Sort,
) {
    let dir = |default_desc: bool| {
        if default_desc != sort.reverse {
            " DESC"
        } else {
            ""
        }
    };
    qb.push(" ORDER BY ");
    // Every order ends with the title and the id, so that pages do not overlap.
    const BY_TITLE: &str = "w.title COLLATE folded, w.id";
    match sort.key {
        SortKey::Title => {
            qb.push(format!(
                "w.title COLLATE folded{}, w.id{}",
                dir(false),
                dir(false)
            ));
        }
        SortKey::Author => {
            // The stored key of the surname-first name (migration 0020).
            qb.push(format!(
                "w.author_sort_key IS NULL, w.author_sort_key{}, {BY_TITLE}",
                dir(false)
            ));
        }
        SortKey::Published => {
            qb.push(format!(
                "w.published_year IS NULL, w.published_year{}, {BY_TITLE}",
                dir(true)
            ));
        }
        SortKey::Added => {
            qb.push(format!("w.created_at{}, {BY_TITLE}", dir(true)));
        }
        SortKey::Series => {
            let d = dir(false);
            qb.push(format!(
                "w.series_id IS NULL, s.name COLLATE folded{d}, w.series_id, \
                 (w.volume_number IS NULL AND w.chapter_number IS NULL), \
                 w.volume_number IS NULL, w.volume_number{d}, \
                 w.chapter_number IS NULL, w.chapter_number{d}, \
                 w.series_index IS NULL, w.series_index{d}, {BY_TITLE}"
            ));
        }
        SortKey::Rating => {
            let rating = format!(
                "(SELECT rv.rating_half_stars FROM reviews rv WHERE rv.user_id = {} \
                 AND rv.work_id = w.id AND rv.deleted_at IS NULL)",
                access.user_id
            );
            qb.push(format!(
                "{rating} IS NULL, {rating}{}, {BY_TITLE}",
                dir(true)
            ));
        }
        SortKey::LastRead => {
            let last = last_read_sql(access, "w");
            qb.push(format!("{last} IS NULL, {last}{}, {BY_TITLE}", dir(true)));
        }
        SortKey::Collection => {
            qb.push("(SELECT ocw.position FROM collection_works ocw WHERE ocw.collection_id = ")
                .push_bind(extra.collection_id.unwrap_or(0))
                .push(" AND ocw.work_id = w.id), w.title COLLATE folded, w.id");
        }
        SortKey::SeriesIndex => {
            qb.push("w.series_index IS NULL, w.series_index, w.title COLLATE folded, w.id");
        }
    }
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

    let mut count = sqlx::QueryBuilder::new("SELECT COUNT(*) FROM works w");
    push_filters(&mut count, access, filter, extra);
    let (total,): (i64,) = count.build_query_as().fetch_one(&mut *tx).await?;

    let mut page = sqlx::QueryBuilder::new(format!(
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
         FROM works w LEFT JOIN series s ON s.id = w.series_id",
        item_cond = access.item_cond("i"),
        user_id = access.user_id,
        may_identify = i64::from(access.may_identify()),
        last_read = last_read_sql(access, "w"),
    ));
    push_filters(&mut page, access, filter, extra);
    push_order(&mut page, access, extra, filter.sort.unwrap_or_default());
    page.push(" LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);
    let rows: Vec<SummaryRow> = page.build_query_as().fetch_all(&mut *tx).await?;

    let ids = format!(
        "[{}]",
        rows.iter()
            .map(|r| r.work.id.to_string())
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
    let works = rows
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
        .collect();
    Ok(WorkPage { total, works })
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
    let extra = Extra::default();
    let mut tx = db.pool().begin().await?;
    let mut count = sqlx::QueryBuilder::new("SELECT COUNT(*) FROM works w");
    push_filters(&mut count, access, filter, &extra);
    let (total,): (i64,) = count.build_query_as().fetch_one(&mut *tx).await?;

    let mut page = sqlx::QueryBuilder::new(
        "SELECT w.id FROM works w LEFT JOIN series s ON s.id = w.series_id",
    );
    push_filters(&mut page, access, filter, &extra);
    push_order(&mut page, access, &extra, filter.sort.unwrap_or_default());
    page.push(" LIMIT ").push_bind(MAX_IDS);
    let ids: Vec<i64> = page.build_query_scalar().fetch_all(&mut *tx).await?;
    tx.commit().await?;
    Ok(IdPage { total, ids })
}

/// The name of a series.
pub async fn series_name(db: &Db, id: i64) -> Result<Option<String>> {
    let name = sqlx::query_scalar("SELECT name FROM series WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(name)
}
