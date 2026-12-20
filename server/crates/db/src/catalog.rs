//! Queries for the OPDS catalogue: works by recency, author or series, and the lists of authors
//! and series. Works whose items are all missing from disk are left out everywhere.

use sqlx::FromRow;

use crate::works::{self, Extra, Order, WorkFilter, WorkPage};
use crate::{Db, Result};

/// All works, by title.
pub async fn all(db: &Db, limit: i64, offset: i64) -> Result<WorkPage> {
    let extra = Extra {
        only_present: true,
        ..Extra::default()
    };
    works::search_ext(db, &WorkFilter::default(), &extra, limit, offset).await
}

/// The most recently added works first.
pub async fn recent(db: &Db, limit: i64, offset: i64) -> Result<WorkPage> {
    let extra = Extra {
        only_present: true,
        order: Order::Recent,
        ..Extra::default()
    };
    works::search_ext(db, &WorkFilter::default(), &extra, limit, offset).await
}

/// Works matching the words of `q` (see [`WorkFilter::q`]), by title.
pub async fn search(db: &Db, q: &str, limit: i64, offset: i64) -> Result<WorkPage> {
    let filter = WorkFilter {
        q: Some(q.to_owned()),
        ..WorkFilter::default()
    };
    let extra = Extra {
        only_present: true,
        ..Extra::default()
    };
    works::search_ext(db, &filter, &extra, limit, offset).await
}

/// Works credited to the author `author_id`, by title.
pub async fn by_author(db: &Db, author_id: i64, limit: i64, offset: i64) -> Result<WorkPage> {
    let extra = Extra {
        author_id: Some(author_id),
        only_present: true,
        ..Extra::default()
    };
    works::search_ext(db, &WorkFilter::default(), &extra, limit, offset).await
}

/// The works of a series in reading order.
pub async fn by_series(db: &Db, series_id: i64, limit: i64, offset: i64) -> Result<WorkPage> {
    let extra = Extra {
        series_id: Some(series_id),
        only_present: true,
        order: Order::SeriesIndex,
        ..Extra::default()
    };
    works::search_ext(db, &WorkFilter::default(), &extra, limit, offset).await
}

/// An author or series with the number of works it has.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Counted {
    pub id: i64,
    pub name: String,
    pub works: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CountedPage {
    /// How many there are in total.
    pub total: i64,
    pub rows: Vec<Counted>,
}

/// The people credited as authors (not narrators or translators) of at least one present work,
/// by name, with their number of works.
pub async fn authors(db: &Db, limit: i64, offset: i64) -> Result<CountedPage> {
    macro_rules! from {
        () => {
            "FROM authors a
         JOIN work_authors wa ON wa.author_id = a.id AND wa.role = 'author'
         WHERE EXISTS (SELECT 1 FROM items i WHERE i.work_id = wa.work_id AND i.missing_since IS NULL)
         GROUP BY a.id"
        };
    }
    let mut tx = db.pool().begin().await?;
    let (total,): (i64,) =
        sqlx::query_as(concat!("SELECT COUNT(*) FROM (SELECT a.id ", from!(), ")"))
            .fetch_one(&mut *tx)
            .await?;
    let rows = sqlx::query_as(concat!(
        "SELECT a.id, a.name, COUNT(DISTINCT wa.work_id) AS works ",
        from!(),
        " ORDER BY a.name_key, a.id LIMIT ? OFFSET ?"
    ))
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(CountedPage { total, rows })
}

/// The series that have at least one present work, by name, with their number of works.
pub async fn series(db: &Db, limit: i64, offset: i64) -> Result<CountedPage> {
    macro_rules! from {
        () => {
            "FROM series s JOIN works w ON w.series_id = s.id
         WHERE EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.missing_since IS NULL)
         GROUP BY s.id"
        };
    }
    let mut tx = db.pool().begin().await?;
    let (total,): (i64,) =
        sqlx::query_as(concat!("SELECT COUNT(*) FROM (SELECT s.id ", from!(), ")"))
            .fetch_one(&mut *tx)
            .await?;
    let rows = sqlx::query_as(concat!(
        "SELECT s.id, s.name, COUNT(w.id) AS works ",
        from!(),
        " ORDER BY s.name_key, s.id LIMIT ? OFFSET ?"
    ))
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(CountedPage { total, rows })
}

/// The name of an author.
pub async fn author_name(db: &Db, id: i64) -> Result<Option<String>> {
    let name = sqlx::query_scalar("SELECT name FROM authors WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(name)
}

/// The file formats of the present items of a work with their present files, for acquisition
/// links: `(item kind, file)` in play order.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct WorkFile {
    pub work_id: i64,
    pub file_id: i64,
    pub path: String,
    pub size: i64,
    pub kind: String,
    pub track_no: Option<i64>,
    /// The page count of the item (comics, PDFs), when known.
    pub pages: Option<i64>,
}

/// The present files of the given works (all formats), ordered by work, item and track.
pub async fn files_of_works(db: &Db, work_ids: &[i64]) -> Result<Vec<WorkFile>> {
    let ids = format!(
        "[{}]",
        work_ids
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    let rows = sqlx::query_as(
        "SELECT i.work_id, f.id AS file_id, f.path, f.size, i.kind, f.track_no, i.pages
         FROM items i JOIN item_files f ON f.item_id = i.id
         WHERE i.work_id IN (SELECT value FROM json_each(?))
           AND i.missing_since IS NULL AND f.missing_since IS NULL
         ORDER BY i.work_id, i.kind, i.id, f.track_no, f.path",
    )
    .bind(ids)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
