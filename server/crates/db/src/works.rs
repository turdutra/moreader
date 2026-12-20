//! Works (the abstract book, ADR 0006), their authors/narrators/translators, and series.
//!
//! People and series are matched by `name_key` ([`domain::normalize_name`]: Unicode-lowercased,
//! NFC, whitespace collapsed), computed in Rust. Author names are *not* unique: two people can
//! share a name. Until author disambiguation exists (phase 3), [`insert`] reuses an author when
//! exactly one author has the same key and creates a new one otherwise.

use std::collections::HashMap;

use sqlx::FromRow;

use crate::{ContributorRole, Db, Result};

#[derive(Debug, Clone, PartialEq, FromRow)]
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
        "INSERT INTO works (title, subtitle, description, series_id, series_index, language, isbn, asin)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(&new.title)
    .bind(&new.subtitle)
    .bind(&new.description)
    .bind(new.series_id)
    .bind(new.series_index)
    .bind(&new.language)
    .bind(&new.isbn)
    .bind(&new.asin)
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
