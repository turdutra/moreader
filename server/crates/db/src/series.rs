//! Series pages (ADR 0012): the list of series with their work counts and a cover, and the works
//! of one series in reading order. Series are made by the scanner (comics: ComicInfo `Series`,
//! the file name, the folder; EPUBs: the OPF) and by hand (`works::series_get_or_create`).
//!
//! Reading order inside a series: works with a volume or chapter number come first, by volume
//! then chapter; works with only a chapter number (a loose `Chapter 97`) follow the volumes;
//! works with neither (specials, one-shots, omake) come last, by their `series_index` and title.

use sqlx::FromRow;

use crate::reads::SORT_DATE;
use crate::works::{Contributor, Work};
use crate::{Db, ItemKind, Result};

/// Which series [`list`] returns. Empty fields do not filter.
#[derive(Debug, Clone, Default)]
pub struct SeriesFilter {
    /// Words that must each appear (case-insensitive) in the name of the series.
    pub q: Option<String>,
    /// Only series with a work that has an item in this library.
    pub library_id: Option<i64>,
}

/// A series with what a grid card needs.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct SeriesRow {
    pub id: i64,
    pub name: String,
    /// Works in the series.
    pub work_count: i64,
    /// The first work, in reading order, that has a cover: the one that stands for the series.
    pub cover_work_id: Option<i64>,
    /// How many of its works the user finished (their latest read of the work is `finished`).
    pub finished_count: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeriesPage {
    /// How many series match in all, not only on this page.
    pub total: i64,
    pub rows: Vec<SeriesRow>,
}

/// SQL: the reading order of the works `w` of one series (see the module docs).
const READING_ORDER: &str = "(w.volume_number IS NULL AND w.chapter_number IS NULL),
     w.volume_number IS NULL, w.volume_number,
     w.chapter_number IS NULL, w.chapter_number,
     w.series_index IS NULL, w.series_index, w.title COLLATE NOCASE, w.id";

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

fn push_filters(qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>, filter: &SeriesFilter) {
    qb.push(" WHERE 1 = 1");
    if let Some(library_id) = filter.library_id {
        qb.push(
            " AND EXISTS (SELECT 1 FROM works lw JOIN items li ON li.work_id = lw.id \
             WHERE lw.series_id = s.id AND li.library_id = ",
        )
        .push_bind(library_id)
        .push(")");
    }
    for term in filter.q.as_deref().unwrap_or("").split_whitespace() {
        qb.push(" AND s.name_key LIKE ")
            .push_bind(like_contains(&domain::normalize_name(term)))
            .push(" ESCAPE '\\'");
    }
}

/// The columns of [`SeriesRow`] for the series `s`, for `user_id`.
fn select_series(qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>, user_id: i64) {
    qb.push(
        "SELECT s.id, s.name,
                (SELECT COUNT(*) FROM works w WHERE w.series_id = s.id) AS work_count,
                (SELECT w.id FROM works w JOIN covers c ON c.work_id = w.id
                 WHERE w.series_id = s.id ORDER BY ",
    )
    .push(READING_ORDER)
    .push(
        " LIMIT 1) AS cover_work_id,
                (SELECT COUNT(*) FROM works w WHERE w.series_id = s.id AND EXISTS (
                    SELECT 1 FROM reads r
                    WHERE r.user_id = ",
    )
    .push_bind(user_id)
    .push(
        " AND r.work_id = w.id AND r.deleted_at IS NULL AND r.status = 'finished'
                      AND r.id = (SELECT id FROM reads
                                  WHERE user_id = r.user_id AND work_id = r.work_id
                                    AND deleted_at IS NULL
                                  ORDER BY ",
    )
    .push(SORT_DATE)
    .push(
        " DESC, id DESC LIMIT 1))) AS finished_count
         FROM series s",
    );
}

/// One page of the series that match `filter`, by name (ignoring case), with how many match in
/// all. Series without any work are left out. `finished_count` counts for `user_id`.
pub async fn list(
    db: &Db,
    user_id: i64,
    filter: &SeriesFilter,
    limit: i64,
    offset: i64,
) -> Result<SeriesPage> {
    let mut tx = db.pool().begin().await?;
    let mut count = sqlx::QueryBuilder::new("SELECT COUNT(*) FROM series s");
    push_filters(&mut count, filter);
    count.push(" AND EXISTS (SELECT 1 FROM works w WHERE w.series_id = s.id)");
    let (total,): (i64,) = count.build_query_as().fetch_one(&mut *tx).await?;

    let mut page = sqlx::QueryBuilder::new("");
    select_series(&mut page, user_id);
    push_filters(&mut page, filter);
    page.push(
        " AND EXISTS (SELECT 1 FROM works w WHERE w.series_id = s.id)
          ORDER BY s.name COLLATE NOCASE, s.id LIMIT ",
    )
    .push_bind(limit)
    .push(" OFFSET ")
    .push_bind(offset);
    let rows: Vec<SeriesRow> = page.build_query_as().fetch_all(&mut *tx).await?;
    tx.commit().await?;
    Ok(SeriesPage { total, rows })
}

/// One series, or `None` if there is no such series.
pub async fn get(db: &Db, user_id: i64, id: i64) -> Result<Option<SeriesRow>> {
    let mut qb = sqlx::QueryBuilder::new("");
    select_series(&mut qb, user_id);
    qb.push(" WHERE s.id = ").push_bind(id);
    Ok(qb.build_query_as().fetch_optional(db.pool()).await?)
}

/// A work of a series.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesWork {
    pub work: Work,
    /// The formats the work has, without repeats.
    pub kinds: Vec<ItemKind>,
    pub has_cover: bool,
    /// None of its items is on disk now.
    pub missing: bool,
    /// The item to open: a comic that is present, else any present item, else any item.
    pub item_id: Option<i64>,
    /// The furthest the user got in any item of the work, 0 to 100; `None` if never opened.
    pub progress_percent: Option<f64>,
}

#[derive(FromRow)]
struct WorkRow {
    #[sqlx(flatten)]
    work: Work,
    kinds: Option<String>,
    has_cover: bool,
    missing: bool,
    item_id: Option<i64>,
    progress_percent: Option<f64>,
}

/// The works of a series in reading order (see the module docs), with the progress of `user_id`.
pub async fn works(db: &Db, user_id: i64, series_id: i64) -> Result<Vec<SeriesWork>> {
    let mut qb = sqlx::QueryBuilder::new(
        "SELECT w.*,
                EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id) AS has_cover,
                NOT EXISTS (SELECT 1 FROM items i
                            WHERE i.work_id = w.id AND i.missing_since IS NULL) AS missing,
                (SELECT group_concat(kind) FROM
                    (SELECT DISTINCT kind FROM items WHERE work_id = w.id ORDER BY kind)) AS kinds,
                (SELECT i.id FROM items i WHERE i.work_id = w.id
                 ORDER BY i.missing_since IS NOT NULL, i.kind <> 'comic', i.id LIMIT 1) AS item_id,
                (SELECT MAX(p.percent) FROM progress p JOIN items i ON i.id = p.item_id
                 WHERE p.user_id = ",
    );
    qb.push_bind(user_id)
        .push(" AND i.work_id = w.id) AS progress_percent FROM works w WHERE w.series_id = ")
        .push_bind(series_id)
        .push(" ORDER BY ")
        .push(READING_ORDER);
    let rows: Vec<WorkRow> = qb.build_query_as().fetch_all(db.pool()).await?;
    Ok(rows
        .into_iter()
        .map(|row| SeriesWork {
            kinds: row
                .kinds
                .as_deref()
                .unwrap_or("")
                .split(',')
                .filter_map(|k| k.parse().ok())
                .collect(),
            has_cover: row.has_cover,
            missing: row.missing,
            item_id: row.item_id,
            progress_percent: row.progress_percent,
            work: row.work,
        })
        .collect())
}

/// The people credited as authors of the works of a series (each once, in the order of the
/// works), at most `limit`.
pub async fn authors(db: &Db, series_id: i64, limit: i64) -> Result<Vec<Contributor>> {
    let rows = sqlx::query_as::<_, Contributor>(
        "SELECT a.id AS author_id, a.name, wa.role, MIN(wa.position) AS position
         FROM works w
         JOIN work_authors wa ON wa.work_id = w.id AND wa.role = 'author'
         JOIN authors a ON a.id = wa.author_id
         WHERE w.series_id = ?
         GROUP BY a.id
         ORDER BY MIN(wa.position), a.name COLLATE NOCASE, a.id
         LIMIT ?",
    )
    .bind(series_id)
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
