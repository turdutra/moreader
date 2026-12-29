//! The Library of books and series in one list (ADR 0034). A card stands for the works that match
//! (visible to the viewer, not hidden unless asked, and matching search, format and filter),
//! grouped by series: one matching work of a series, or a work without a series, is an entry of
//! its own; two or more of one series are one series entry.
//!
//! The works that match are those of [`crate::works::search`], from the same conditions; only a
//! search word may also be in the name of the series.

use std::collections::HashMap;

use sqlx::{FromRow, QueryBuilder, Sqlite};

use crate::access::Access;
use crate::filter::Filter;
use crate::series::SeriesRow;
use crate::works::{
    BROWSE, Extra, IdPage, MAX_IDS, Sort, SortKey, WorkFilter, WorkSummary, details, page_of_ids,
    push_filters, push_order_join, search_ext,
};
use crate::{Db, Result};

/// One card of the Library.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Work(Box<WorkSummary>),
    /// `matching_count` is how many of its works match: at least two.
    Series(SeriesRow),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntryPage {
    /// How many entries there are in all.
    pub total: i64,
    /// How many works match in all.
    pub work_total: i64,
    pub entries: Vec<Entry>,
}

/// What an entry is, before anything a card shows is read.
#[derive(FromRow)]
struct Key {
    /// Of the series if `works > 1`, else of the work.
    id: i64,
    /// How many works match.
    works: i64,
    total: i64,
    work_total: i64,
}

fn extra() -> Extra {
    Extra {
        series_names: true,
        ..Extra::default()
    }
}

/// Goes after `FROM works w`: the title of the works of series that have no number at all, the
/// only ones whose place [`READING_KEY`] takes from the title. The key of the join is NULL for the
/// others, so that `works` is not read for them (SQLite seeks before it looks at other terms of
/// `ON`, which took three times as long).
const UNNUMBERED: &str = " LEFT JOIN works rt ON rt.id = CASE WHEN w.series_id IS NOT NULL \
    AND w.volume_number IS NULL AND w.chapter_number IS NULL AND w.series_index IS NULL \
    THEN w.id END";

/// The reading order of the works of a series ([`crate::series::READING_ORDER`]) as one text,
/// from the index of the list and [`UNNUMBERED`]. Works with the same numbers are by their folded
/// title.
const READING_KEY: &str = "printf('%d%020.6f%020.6f%020.6f%s' || char(1) || '%020d', \
    w.volume_number IS NULL AND w.chapter_number IS NULL, \
    ifnull(w.volume_number, 1e12) + 1e9, ifnull(w.chapter_number, 1e12) + 1e9, \
    ifnull(w.series_index, 1e12) + 1e9, ifnull(lower(rt.title), w.sort_title), w.id)";

/// What a work is compared by, besides its title.
fn value(key: SortKey) -> &'static str {
    match key {
        SortKey::Added => "w.created_at",
        SortKey::Published => "w.published_year",
        SortKey::Rating => "rv.rating_half_stars",
        SortKey::LastRead => "lr.read_at",
        SortKey::Author => "w.author_sort_key",
        SortKey::Title | SortKey::Series | SortKey::Collection | SortKey::SeriesIndex => "NULL",
    }
}

/// `(SELECT ...)`: one row per entry. `id` and `works` as in [`Key`], `series_id`, the folded
/// `title` of the work (of one of them for a series) and the value `v` of the order.
fn push_entries(qb: &mut QueryBuilder<Sqlite>, access: &Access, filter: &WorkFilter) {
    let sort = filter.sort.unwrap_or_default();
    let author = sort.key == SortKey::Author;
    // The author is that of the first work in reading order: with one `MIN` in the query, SQLite
    // takes the other columns from the row that has it. Elsewhere a series has its newest or best
    // value.
    let (id, title, v) = if author {
        ("id", "title", "v, MIN(k) AS k")
    } else {
        ("MIN(id)", "MIN(title)", "MAX(v) AS v")
    };
    qb.push(format!(
        "(SELECT CASE WHEN COUNT(*) > 1 THEN series_id ELSE {id} END AS id, \
         COUNT(*) AS works, series_id, {title} AS title, {v} \
         FROM (SELECT w.id, w.series_id, w.sort_title AS title, {value} AS v",
        value = value(sort.key),
    ));
    if author {
        qb.push(format!(", {READING_KEY} AS k"));
    }
    qb.push(format!(" FROM {BROWSE}"));
    // The series of an entry is joined outside.
    if sort.key != SortKey::Series {
        push_order_join(qb, access, &extra(), sort);
    }
    if author {
        qb.push(UNNUMBERED);
    }
    push_filters(qb, access, filter, &extra());
    // Work ids and series ids are positive.
    qb.push(") GROUP BY COALESCE(series_id, -id))");
}

/// ` ORDER BY ...` over the entries `e` and their series `s`. Every order ends with the name, the
/// kind (works before series) and the id, so that pages do not overlap.
fn order_by(sort: Sort) -> String {
    let dir = |default_desc: bool| {
        if default_desc != sort.reverse {
            " DESC"
        } else {
            ""
        }
    };
    const NAME: &str = "CASE WHEN e.works > 1 THEN s.sort_name ELSE e.title END";
    let tie = format!("{NAME}, e.works > 1, e.id");
    let value = |default_desc: bool| format!("e.v IS NULL, e.v{}, {tie}", dir(default_desc));
    let order = match sort.key {
        SortKey::Title | SortKey::Collection | SortKey::SeriesIndex => {
            let d = dir(false);
            format!("{NAME}{d}, e.works > 1{d}, e.id{d}")
        }
        SortKey::Author => value(false),
        SortKey::Added | SortKey::Published | SortKey::Rating | SortKey::LastRead => value(true),
        // Series first, by name; then the books, by title.
        SortKey::Series => format!(
            "e.works = 1, CASE WHEN e.works > 1 THEN s.sort_name END{}, {tie}",
            dir(false)
        ),
    };
    format!(" ORDER BY {order}")
}

/// The keys of a page, with both totals on every row.
fn keys_query(
    access: &Access,
    filter: &WorkFilter,
    limit: i64,
    offset: i64,
) -> QueryBuilder<Sqlite> {
    let mut qb = QueryBuilder::new(
        "SELECT e.id, e.works, COUNT(*) OVER () AS total, SUM(e.works) OVER () AS work_total FROM ",
    );
    push_entries(&mut qb, access, filter);
    qb.push(" e LEFT JOIN series s ON s.id = e.series_id");
    qb.push(order_by(filter.sort.unwrap_or_default()))
        .push(" LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);
    qb
}

/// In the order of a shelf ([`SortKey::Collection`]) there are no series entries: the books are
/// listed one by one, as [`crate::works::search`] does. `None` for every other order.
fn shelf_order(filter: &WorkFilter) -> Option<Extra> {
    if filter.sort?.key != SortKey::Collection {
        return None;
    }
    Some(Extra {
        // The caller checks that there is one; with none, nothing is listed.
        collection_id: Some(
            filter
                .expr
                .as_ref()
                .and_then(Filter::top_shelf)
                .unwrap_or(0),
        ),
        ..extra()
    })
}

/// One page of the entries that match `filter`, with both totals, from one snapshot.
pub async fn search(
    db: &Db,
    access: &Access,
    filter: &WorkFilter,
    limit: i64,
    offset: i64,
) -> Result<EntryPage> {
    if let Some(extra) = shelf_order(filter) {
        let page = search_ext(db, access, filter, &extra, limit, offset).await?;
        return Ok(EntryPage {
            total: page.total,
            work_total: page.total,
            entries: page
                .works
                .into_iter()
                .map(|w| Entry::Work(Box::new(w)))
                .collect(),
        });
    }
    let mut tx = db.pool().begin().await?;
    let keys: Vec<Key> = keys_query(access, filter, limit, offset)
        .build_query_as()
        .fetch_all(&mut *tx)
        .await?;
    let (total, work_total) = match keys.first() {
        Some(key) => (key.total, key.work_total),
        // A page past the end has no row to say how many there are.
        None if offset > 0 => {
            let mut qb = QueryBuilder::new("SELECT COUNT(*), COALESCE(SUM(e.works), 0) FROM ");
            push_entries(&mut qb, access, filter);
            qb.push(" e");
            qb.build_query_as().fetch_one(&mut *tx).await?
        }
        None => (0, 0),
    };

    let ids_of = |series: bool| -> Vec<i64> {
        keys.iter()
            .filter(|k| (k.works > 1) == series)
            .map(|k| k.id)
            .collect()
    };
    let mut works: HashMap<i64, WorkSummary> = details(&mut tx, access, &ids_of(false))
        .await?
        .into_iter()
        .map(|w| (w.work.id, w))
        .collect();
    let mut series: HashMap<i64, SeriesRow> =
        crate::series::rows_of(&mut tx, access, &ids_of(true), filter.include_hidden)
            .await?
            .into_iter()
            .map(|s| (s.id, s))
            .collect();
    tx.commit().await?;

    let entries = keys
        .iter()
        .filter_map(|key| {
            if key.works > 1 {
                series.remove(&key.id).map(|row| {
                    Entry::Series(SeriesRow {
                        matching_count: key.works,
                        ..row
                    })
                })
            } else {
                works.remove(&key.id).map(|w| Entry::Work(Box::new(w)))
            }
        })
        .collect();
    Ok(EntryPage {
        total,
        work_total,
        entries,
    })
}

/// The works of these series that match, each series' in reading order.
fn series_works_query(
    access: &Access,
    filter: &WorkFilter,
    series: String,
) -> QueryBuilder<Sqlite> {
    let mut qb = QueryBuilder::new(format!(
        "SELECT w.series_id, w.id FROM {BROWSE}{UNNUMBERED}"
    ));
    push_filters(&mut qb, access, filter, &extra());
    qb.push(" AND w.series_id IN (SELECT value FROM json_each(")
        .push_bind(series)
        .push(format!(")) ORDER BY w.series_id, {READING_KEY}"));
    qb
}

/// The ids of the works of all entries, in the order of [`search`], the works of a series together
/// in reading order; at most [`MAX_IDS`]. `total` counts all works that match.
pub async fn ids(db: &Db, access: &Access, filter: &WorkFilter) -> Result<IdPage> {
    if let Some(extra) = shelf_order(filter) {
        let mut tx = db.pool().begin().await?;
        let page = page_of_ids(&mut tx, access, filter, &extra, MAX_IDS, 0).await?;
        tx.commit().await?;
        return Ok(page);
    }
    let mut tx = db.pool().begin().await?;
    // Every entry has a work: no more entries than that are needed.
    let keys: Vec<Key> = keys_query(access, filter, MAX_IDS, 0)
        .build_query_as()
        .fetch_all(&mut *tx)
        .await?;
    let total = keys.first().map_or(0, |k| k.work_total);
    let series: Vec<i64> = keys.iter().filter(|k| k.works > 1).map(|k| k.id).collect();
    let series = serde_json::to_string(&series).unwrap_or_else(|_| "[]".to_owned());
    let rows: Vec<(i64, i64)> = series_works_query(access, filter, series)
        .build_query_as()
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;

    let mut of_series: HashMap<i64, Vec<i64>> = HashMap::new();
    for (series, work) in rows {
        of_series.entry(series).or_default().push(work);
    }
    let cap = usize::try_from(MAX_IDS).unwrap_or(usize::MAX);
    let mut ids = Vec::new();
    for key in keys {
        if key.works > 1 {
            ids.append(&mut of_series.remove(&key.id).unwrap_or_default());
        } else {
            ids.push(key.id);
        }
        if ids.len() >= cap {
            break;
        }
    }
    ids.truncate(cap);
    Ok(IdPage { total, ids })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ItemKind;
    use crate::works::plan_tests::{assert_no_scans, browses, plan, viewers};

    #[tokio::test]
    async fn the_library_of_entries_reads_the_index_of_the_works_only() {
        let db = Db::open_in_memory().await.unwrap();
        for access in viewers() {
            for sort in [
                "title",
                "author",
                "added",
                "published",
                "series",
                "rating",
                "last_read",
            ] {
                let filter = WorkFilter {
                    q: Some("left hand".into()),
                    library_id: Some(1),
                    kind: Some(ItemKind::Epub),
                    sort: Some(Sort::parse(sort).unwrap()),
                    ..WorkFilter::default()
                };
                for filter in [filter.clone(), WorkFilter { q: None, ..filter }] {
                    let query = keys_query(&access, &filter, 60, 0);
                    let steps = plan(&db, query.sql().as_str()).await;
                    assert_no_scans(&steps, sort);
                    assert!(browses(&steps), "{sort}: {steps:#?}");
                    let query = series_works_query(&access, &filter, "[1]".into());
                    let steps = plan(&db, query.sql().as_str()).await;
                    assert!(browses(&steps), "{sort}: {steps:#?}");
                    assert_no_scans(&steps, sort);
                }
            }
        }
    }
}
