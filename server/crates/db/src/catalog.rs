//! Queries for the OPDS catalogue: works by recency, author or series, and the lists of authors
//! and series. Works whose items are all missing from disk are left out everywhere.

use sqlx::FromRow;

use crate::access::Access;
use crate::works::{self, BROWSE, Extra, Sort, SortKey, WorkFilter, WorkPage};
use crate::{Db, Result};

/// A filter with no conditions that orders by `key`.
fn ordered(key: SortKey) -> WorkFilter {
    WorkFilter {
        sort: Some(Sort {
            key,
            reverse: false,
        }),
        ..WorkFilter::default()
    }
}

fn present() -> Extra {
    Extra {
        only_present: true,
        ..Extra::default()
    }
}

/// All works the viewer may see (and has not hidden), by title.
pub async fn all(db: &Db, access: &Access, limit: i64, offset: i64) -> Result<WorkPage> {
    works::search_ext(
        db,
        access,
        &WorkFilter::default(),
        &present(),
        limit,
        offset,
    )
    .await
}

/// The most recently added works first.
pub async fn recent(db: &Db, access: &Access, limit: i64, offset: i64) -> Result<WorkPage> {
    works::search_ext(
        db,
        access,
        &ordered(SortKey::Added),
        &present(),
        limit,
        offset,
    )
    .await
}

/// Works matching the words of `q` (see [`WorkFilter::q`]), by title.
pub async fn search(
    db: &Db,
    access: &Access,
    q: &str,
    limit: i64,
    offset: i64,
) -> Result<WorkPage> {
    let filter = WorkFilter {
        q: Some(q.to_owned()),
        ..WorkFilter::default()
    };
    works::search_ext(db, access, &filter, &present(), limit, offset).await
}

/// Works credited to the author `author_id`, by title.
pub async fn by_author(
    db: &Db,
    access: &Access,
    author_id: i64,
    limit: i64,
    offset: i64,
) -> Result<WorkPage> {
    let extra = Extra {
        author_id: Some(author_id),
        ..present()
    };
    works::search_ext(db, access, &WorkFilter::default(), &extra, limit, offset).await
}

/// The works of a series in reading order.
pub async fn by_series(
    db: &Db,
    access: &Access,
    series_id: i64,
    limit: i64,
    offset: i64,
) -> Result<WorkPage> {
    let extra = Extra {
        series_id: Some(series_id),
        ..present()
    };
    works::search_ext(
        db,
        access,
        &ordered(SortKey::SeriesIndex),
        &extra,
        limit,
        offset,
    )
    .await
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

/// One page of the authors or series `agg` counted (`WITH agg (id, works) AS ...`), by name.
async fn counted(db: &Db, agg: &str, table: &str, limit: i64, offset: i64) -> Result<CountedPage> {
    let mut tx = db.pool().begin().await?;
    let total = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "{agg} SELECT COUNT(*) FROM agg"
    )))
    .fetch_one(&mut *tx)
    .await?;
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{agg} SELECT t.id, t.name, agg.works FROM agg JOIN {table} t ON t.id = agg.id
         ORDER BY t.name_key, t.id LIMIT ? OFFSET ?"
    )))
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(CountedPage { total, rows })
}

/// ` WHERE ...`: the works `w` that the viewer is shown and that have an item on disk.
fn shown_and_present(access: &Access) -> String {
    format!(
        "WHERE {work} AND {shown}
           AND EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id
                       AND i.missing_since IS NULL AND {item})",
        item = access.item_of_visible_work_cond("i"),
        work = access.work_cond("w"),
        shown = access.shown_cond("w"),
    )
}

/// The people credited as authors (not narrators or translators) of at least one present work,
/// by name, with their number of works.
pub async fn authors(db: &Db, access: &Access, limit: i64, offset: i64) -> Result<CountedPage> {
    // CROSS JOIN: from the works (in `works_browse`) to their credits, not the other way round.
    let agg = format!(
        "WITH agg AS (SELECT wa.author_id AS id, COUNT(*) AS works
             FROM {BROWSE} CROSS JOIN work_authors wa ON wa.work_id = w.id AND wa.role = 'author'
             {} GROUP BY wa.author_id)",
        shown_and_present(access)
    );
    counted(db, &agg, "authors", limit, offset).await
}

/// The series that have at least one present work, by name, with their number of works.
pub async fn series(db: &Db, access: &Access, limit: i64, offset: i64) -> Result<CountedPage> {
    let agg = format!(
        "WITH agg AS (SELECT w.series_id AS id, COUNT(*) AS works FROM {BROWSE}
             {} AND w.series_id IS NOT NULL GROUP BY w.series_id)",
        shown_and_present(access)
    );
    counted(db, &agg, "series", limit, offset).await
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
pub async fn files_of_works(db: &Db, access: &Access, work_ids: &[i64]) -> Result<Vec<WorkFile>> {
    let ids = format!(
        "[{}]",
        work_ids
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT i.work_id, f.id AS file_id, f.path, f.size, i.kind, f.track_no, i.pages
         FROM items i JOIN item_files f ON f.item_id = i.id
         WHERE i.work_id IN (SELECT value FROM json_each(?))
           AND i.missing_since IS NULL AND f.missing_since IS NULL AND {}
         ORDER BY i.work_id, i.kind, i.id, f.track_no, f.path",
        access.item_cond("i")
    )))
    .bind(ids)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
