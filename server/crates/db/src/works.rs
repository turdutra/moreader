//! Works (the abstract book, ADR 0006), their authors/narrators/translators, and series.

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
    /// Credits in order. Authors are created when new, matched ignoring case when they exist.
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
    let mut tx = db.pool().begin().await?;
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
        // The no-op update makes RETURNING give the id of the existing row.
        let (author_id,): (i64,) = sqlx::query_as(
            "INSERT INTO authors (name) VALUES (?)
             ON CONFLICT (name) DO UPDATE SET name = name RETURNING id",
        )
        .bind(&credit.name)
        .fetch_one(&mut *tx)
        .await?;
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

    #[derive(FromRow)]
    struct Credit {
        work_id: i64,
        #[sqlx(flatten)]
        contributor: Contributor,
    }
    let credits = sqlx::query_as::<_, Credit>(
        "SELECT wa.work_id, a.id AS author_id, a.name, wa.role, wa.position
         FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.work_id IN
               (SELECT id FROM works ORDER BY title COLLATE NOCASE, id LIMIT ? OFFSET ?)
         ORDER BY wa.work_id, wa.position",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut result: Vec<WorkWithAuthors> = works
        .into_iter()
        .map(|work| WorkWithAuthors {
            work,
            authors: Vec::new(),
        })
        .collect();
    for credit in credits {
        if let Some(entry) = result.iter_mut().find(|w| w.work.id == credit.work_id) {
            entry.authors.push(credit.contributor);
        }
    }
    Ok(result)
}

/// Total number of works (for paging).
pub async fn count(db: &Db) -> Result<i64> {
    let (n,) = sqlx::query_as("SELECT COUNT(*) FROM works")
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}

/// The id of the series called `name` (ignoring case), creating it if needed.
pub async fn series_get_or_create(db: &Db, name: &str) -> Result<i64> {
    let (id,) = sqlx::query_as(
        "INSERT INTO series (name) VALUES (?)
         ON CONFLICT (name) DO UPDATE SET name = name RETURNING id",
    )
    .bind(name)
    .fetch_one(db.pool())
    .await?;
    Ok(id)
}
