//! Works (the abstract book, ADR 0006), their authors/narrators/translators, and series.
//!
//! People and series are matched by `name_key` ([`domain::normalize_name`]: Unicode-lowercased,
//! NFC, whitespace collapsed), computed in Rust. Author names are *not* unique: two people can
//! share a name. Until author disambiguation exists (phase 3), [`insert`] reuses an author when
//! exactly one author has the same key and creates a new one otherwise.

use std::collections::HashMap;

use sqlx::FromRow;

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
}

impl NewContributor {
    pub fn new(name: impl Into<String>, role: ContributorRole) -> Self {
        Self {
            name: name.into(),
            role,
        }
    }
}

/// Insert a work and its credits in one transaction; returns the work id.
/// Crediting the same person twice in the same role gives [`crate::Error::Conflict`].
pub async fn insert(db: &Db, new: &NewWork) -> Result<i64> {
    // IMMEDIATE takes the write lock up front, so two inserts cannot both miss the same new author.
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let (work_id,): (i64,) = sqlx::query_as(
        "INSERT INTO works (title, subtitle, description, series_id, series_index, language, isbn, asin,
                            volume_number, chapter_number, reading_direction, age_rating, genres, tags)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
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
    .bind(&new.age_rating)
    .bind(string_array_json(&new.genres))
    .bind(string_array_json(&new.tags))
    .fetch_one(&mut *tx)
    .await?;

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
        let author_id = match existing.as_slice() {
            [(id,)] => *id,
            _ => {
                let (id,): (i64,) = sqlx::query_as(
                    "INSERT INTO authors (name, name_key) VALUES (?, ?) RETURNING id",
                )
                .bind(&credit.name)
                .bind(&key)
                .fetch_one(&mut *tx)
                .await?;
                id
            }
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
    pub has_cover: bool,
    /// True if no item of the work is present: it has none, or all are missing.
    pub missing: bool,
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
    has_cover: bool,
    missing: bool,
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
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Extra {
    /// Only works credited to this person (any role).
    pub author_id: Option<i64>,
    /// Only works in this series.
    pub series_id: Option<i64>,
    /// Only works with at least one item that is present on disk.
    pub only_present: bool,
    pub order: Order,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Order {
    /// By title, ignoring ASCII case.
    #[default]
    Title,
    /// Most recently added first.
    Recent,
    /// By position in the series, then title.
    SeriesIndex,
}

fn push_filters(qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>, filter: &WorkFilter, extra: &Extra) {
    qb.push(" WHERE 1 = 1");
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
    if extra.only_present {
        qb.push(
            " AND EXISTS (SELECT 1 FROM items p WHERE p.work_id = w.id AND p.missing_since IS NULL)",
        );
    }
    if filter.library_id.is_some() || filter.kind.is_some() {
        qb.push(" AND EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id");
        if let Some(library_id) = filter.library_id {
            qb.push(" AND i.library_id = ").push_bind(library_id);
        }
        if let Some(kind) = filter.kind {
            qb.push(" AND i.kind = ").push_bind(kind.as_str());
        }
        qb.push(")");
    }
    for term in filter.q.as_deref().unwrap_or("").split_whitespace() {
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

/// One page of the works that match `filter`, ordered by title (ignoring ASCII case), then id,
/// with the total number of matches. The page and the total come from one snapshot.
pub async fn search(db: &Db, filter: &WorkFilter, limit: i64, offset: i64) -> Result<WorkPage> {
    search_ext(db, filter, &Extra::default(), limit, offset).await
}

/// [`search`] with the extra conditions and orders of [`Extra`].
pub(crate) async fn search_ext(
    db: &Db,
    filter: &WorkFilter,
    extra: &Extra,
    limit: i64,
    offset: i64,
) -> Result<WorkPage> {
    let mut tx = db.pool().begin().await?;

    let mut count = sqlx::QueryBuilder::new("SELECT COUNT(*) FROM works w");
    push_filters(&mut count, filter, extra);
    let (total,): (i64,) = count.build_query_as().fetch_one(&mut *tx).await?;

    let mut page = sqlx::QueryBuilder::new(
        "SELECT w.*, s.name AS series_name,
                EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id) AS has_cover,
                NOT EXISTS (SELECT 1 FROM items i
                            WHERE i.work_id = w.id AND i.missing_since IS NULL) AS missing,
                (SELECT group_concat(kind) FROM
                    (SELECT DISTINCT kind FROM items WHERE work_id = w.id ORDER BY kind)) AS kinds
         FROM works w LEFT JOIN series s ON s.id = w.series_id",
    );
    push_filters(&mut page, filter, extra);
    page.push(match extra.order {
        Order::Title => " ORDER BY w.title COLLATE NOCASE, w.id LIMIT ",
        Order::Recent => " ORDER BY w.created_at DESC, w.id DESC LIMIT ",
        Order::SeriesIndex => {
            " ORDER BY w.series_index IS NULL, w.series_index, w.title COLLATE NOCASE, w.id LIMIT "
        }
    })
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
            has_cover: row.has_cover,
            missing: row.missing,
            work: row.work,
        })
        .collect();
    Ok(WorkPage { total, works })
}

/// The name of a series.
pub async fn series_name(db: &Db, id: i64) -> Result<Option<String>> {
    let name = sqlx::query_scalar("SELECT name FROM series WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(name)
}
