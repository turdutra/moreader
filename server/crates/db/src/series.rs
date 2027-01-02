//! Series pages (ADR 0012): the list of series with their work counts and a cover, and the works
//! of one series in reading order. Series are made by the scanner (comics: ComicInfo `Series`,
//! the file name, the folder; EPUBs: the OPF) and by hand (`works::series_get_or_create`).
//!
//! Reading order inside a series: works with a volume or chapter number come first, by volume
//! then chapter; works with only a chapter number (a loose `Chapter 97`) follow the volumes;
//! works with neither (specials, one-shots, omake) come last, by their `series_index` and title.

use domain::completeness::Piece;
use sqlx::FromRow;

use crate::access::Access;
use crate::filter::Filter;
use crate::reads::finished_sql;
use crate::works::{BROWSE, Contributor, IdPage, MAX_IDS, Work, WorkMatch, push_match};
use crate::{Db, ItemKind, Result};

/// Which series [`list`] returns. Empty fields do not filter.
#[derive(Debug, Clone, Default)]
pub struct SeriesFilter {
    /// Words that must each appear (case-insensitive) in the name of the series.
    pub q: Option<String>,
    /// Only series with a work that has an item in this library.
    pub library_id: Option<i64>,
    /// Count the works the viewer hid too (ADR 0014). Off by default.
    pub include_hidden: bool,
    /// The chips of the works list: with one, only series with a matching work are listed, and
    /// [`SeriesRow::matching_count`] counts the matches (also for `library_id`).
    pub kind: Option<ItemKind>,
    pub expr: Option<Filter>,
    /// The order. By default by name.
    pub sort: SeriesSort,
}

/// What to order series by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SeriesKey {
    /// By name, ignoring case and accents. Ascending by default.
    #[default]
    Name,
    /// By when a book was last added to it. Newest first by default.
    Added,
    /// By when the viewer last read one of its books. Latest first by default; series they
    /// never opened last.
    LastRead,
}

/// A [`SeriesKey`] and its direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SeriesSort {
    pub key: SeriesKey,
    /// The opposite of the key's default direction.
    pub reverse: bool,
}

impl SeriesSort {
    /// `name`, `added` or `last_read`, with a `-` in front for the opposite direction.
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let (reverse, name) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let key = match name {
            "name" => SeriesKey::Name,
            "added" => SeriesKey::Added,
            "last_read" => SeriesKey::LastRead,
            _ => {
                return Err(format!(
                    "{text:?} is not a sort. Use name, added or last_read, optionally with a - \
                     in front to reverse it."
                ));
            }
        };
        Ok(Self { key, reverse })
    }

    fn order_by(self) -> String {
        let dir = |default_desc: bool| {
            if default_desc != self.reverse {
                " DESC"
            } else {
                ""
            }
        };
        const BY_NAME: &str = "s.sort_name, s.id";
        match self.key {
            SeriesKey::Name => format!("s.sort_name{0}, s.id{0}", dir(false)),
            SeriesKey::Added => format!("agg.added_at{}, {BY_NAME}", dir(true)),
            SeriesKey::LastRead => format!(
                "agg.last_read_at IS NULL, agg.last_read_at{}, {BY_NAME}",
                dir(true)
            ),
        }
    }
}

/// The condition for a work `w` of a series to count for this viewer: visible to them and, unless
/// they asked for hidden works, not hidden by them.
fn visible(access: &Access, include_hidden: bool, w: &str) -> String {
    if include_hidden {
        access.work_cond(w)
    } else {
        format!("{} AND {}", access.work_cond(w), access.shown_cond(w))
    }
}

/// A series with what a grid card needs.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct SeriesRow {
    pub id: i64,
    pub name: String,
    /// Works in the series.
    pub work_count: i64,
    /// Of those, the works that match the filter's kind, expression and library (all of them
    /// without any).
    pub matching_count: i64,
    /// The first work, in reading order, that has a cover: the one that stands for the series.
    pub cover_work_id: Option<i64>,
    /// How many of its works the user finished (their latest read of the work is `finished`).
    pub finished_count: i64,
    /// The formats of its works, each once.
    #[sqlx(skip)]
    pub kinds: Vec<ItemKind>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeriesPage {
    /// How many series match in all, not only on this page.
    pub total: i64,
    pub rows: Vec<SeriesRow>,
}

/// SQL: the reading order of the works `w` of one series (see the module docs).
pub(crate) const READING_ORDER: &str = "(w.volume_number IS NULL AND w.chapter_number IS NULL),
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

fn push_filters(qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>, access: &Access, filter: &SeriesFilter) {
    // That the series has a work the viewer may see is the join with `agg`.
    qb.push(" WHERE 1");
    if let Some(library_id) = filter.library_id {
        qb.push(format!(
            " AND s.id IN (SELECT lw.series_id FROM works lw INDEXED BY works_browse \
             CROSS JOIN items li ON li.work_id = lw.id \
             WHERE lw.series_id IS NOT NULL AND {} AND {} AND li.library_id = ",
            access.work_cond("lw"),
            access.item_of_visible_work_cond("li")
        ))
        .push_bind(library_id)
        .push(")");
    }
    for term in filter.q.as_deref().unwrap_or("").split_whitespace() {
        qb.push(" AND s.name_key LIKE ")
            .push_bind(like_contains(&domain::normalize_name(term)))
            .push(" ESCAPE '\\'");
    }
}

/// Which columns of `agg` ([`push_counts`]) are asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Counts {
    /// All of [`SeriesRow`] and what the orders go by.
    All,
    /// Only what says which series match: the others are 0.
    Matching,
}

/// `WITH agg AS (...)`: per series the viewer has a work of, the counts of [`SeriesRow`], from
/// one pass over the works.
fn push_counts(
    qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
    access: &Access,
    filter: &SeriesFilter,
    only: Option<&str>,
    counts: Counts,
) {
    qb.push(
        "WITH agg AS (SELECT w.series_id AS id, COUNT(*) AS work_count, COUNT(*) FILTER (WHERE ",
    );
    let chips = WorkMatch {
        library_id: filter.library_id,
        kind: filter.kind,
        expr: filter.expr.clone(),
    };
    push_match(qb, access, &chips);
    let all = counts == Counts::All;
    qb.push(format!(
        ") AS matching_count, COUNT(*) FILTER (WHERE {finished}) AS finished_count,
         MAX(w.created_at) AS added_at, MAX({last_read}) AS last_read_at
         FROM {source} WHERE w.series_id IS NOT NULL AND {vis}",
        source = if only.is_some() { "works w" } else { BROWSE },
        finished = if all {
            finished_sql(access.user_id, "w")
        } else {
            "0".to_owned()
        },
        last_read = if all && filter.sort.key == SeriesKey::LastRead {
            crate::works::last_read_sql(access, "w")
        } else {
            "NULL".to_owned()
        },
        vis = visible(access, filter.include_hidden, "w"),
    ));
    if let Some(ids) = only {
        qb.push(" AND w.series_id IN (SELECT value FROM json_each(")
            .push_bind(ids.to_owned())
            .push("))");
    }
    qb.push(" GROUP BY w.series_id) ");
}

/// `FROM` and `WHERE` for the series that match `filter`.
fn push_series(qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>, access: &Access, filter: &SeriesFilter) {
    qb.push(" FROM series s JOIN agg ON agg.id = s.id");
    if filter.kind.is_some() || filter.expr.is_some() {
        qb.push(" AND agg.matching_count > 0");
    }
    push_filters(qb, access, filter);
}

/// The columns of [`SeriesRow`], without the cover and the formats ([`add_covers`]).
const COLUMNS: &str = "SELECT s.id, s.name, agg.work_count, agg.matching_count, agg.finished_count,
    NULL AS cover_work_id";

/// How many series match.
async fn total(
    conn: &mut sqlx::SqliteConnection,
    access: &Access,
    filter: &SeriesFilter,
) -> Result<i64> {
    let mut qb = sqlx::QueryBuilder::new("");
    push_counts(&mut qb, access, filter, None, Counts::Matching);
    qb.push("SELECT COUNT(*)");
    push_series(&mut qb, access, filter);
    Ok(qb.build_query_scalar().fetch_one(conn).await?)
}

/// Fill in [`SeriesRow::cover_work_id`] and [`SeriesRow::kinds`] of the series that are shown.
async fn add_covers(
    conn: &mut sqlx::SqliteConnection,
    access: &Access,
    include_hidden: bool,
    rows: &mut [SeriesRow],
) -> Result<()> {
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let covers: Vec<(i64, Option<i64>, Option<String>)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT j.value, (SELECT w.id FROM works w JOIN covers c ON c.work_id = w.id
             WHERE w.series_id = j.value AND {vis} ORDER BY {READING_ORDER} LIMIT 1),
             (SELECT group_concat(kind) FROM (SELECT DISTINCT i.kind AS kind
                 FROM works w JOIN items i ON i.work_id = w.id
                 WHERE w.series_id = j.value AND {vis} AND {items} ORDER BY i.kind))
         FROM json_each(?) j ORDER BY j.key",
            vis = visible(access, include_hidden, "w"),
            items = access.item_of_visible_work_cond("i")
        )))
        .bind(serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_owned()))
        .fetch_all(conn)
        .await?;
    for (row, (id, cover, kinds)) in rows.iter_mut().zip(covers) {
        debug_assert_eq!(row.id, id);
        row.cover_work_id = cover;
        row.kinds = kinds
            .iter()
            .flat_map(|k| k.split(','))
            .filter_map(|k| k.parse().ok())
            .collect();
    }
    Ok(())
}

/// One page of the series that match `filter`, by name (ignoring case), with how many match in
/// all. Series without any work are left out. `finished_count` counts for `user_id`.
pub async fn list(
    db: &Db,
    access: &Access,
    filter: &SeriesFilter,
    limit: i64,
    offset: i64,
) -> Result<SeriesPage> {
    let mut tx = db.pool().begin().await?;
    let total = total(&mut tx, access, filter).await?;

    let mut page = sqlx::QueryBuilder::new("");
    push_counts(&mut page, access, filter, None, Counts::All);
    page.push(COLUMNS);
    push_series(&mut page, access, filter);
    page.push(format!(" ORDER BY {} LIMIT ", filter.sort.order_by()))
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);
    let mut rows: Vec<SeriesRow> = page.build_query_as().fetch_all(&mut *tx).await?;
    add_covers(&mut tx, access, filter.include_hidden, &mut rows).await?;
    tx.commit().await?;
    Ok(SeriesPage { total, rows })
}

/// The ids of all the series [`list`] would list, in the same order, at most [`MAX_IDS`].
pub async fn ids(db: &Db, access: &Access, filter: &SeriesFilter) -> Result<IdPage> {
    let mut tx = db.pool().begin().await?;
    let total = total(&mut tx, access, filter).await?;

    let mut page = sqlx::QueryBuilder::new("");
    push_counts(&mut page, access, filter, None, Counts::All);
    page.push("SELECT s.id");
    push_series(&mut page, access, filter);
    page.push(format!(" ORDER BY {} LIMIT ", filter.sort.order_by()))
        .push_bind(MAX_IDS);
    let ids: Vec<i64> = page.build_query_scalar().fetch_all(&mut *tx).await?;
    tx.commit().await?;
    Ok(IdPage { total, ids })
}

/// The works of these series that the viewer may see, series by series in the order given, each
/// in reading order. Hidden works are left out unless `include_hidden`. `None`: one of the series
/// does not exist or the viewer may see none of its works.
pub async fn work_ids(
    db: &Db,
    access: &Access,
    series_ids: &[i64],
    include_hidden: bool,
) -> Result<Option<Vec<i64>>> {
    let mut seen = std::collections::HashSet::new();
    let wanted: Vec<i64> = series_ids
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .collect();
    let json = serde_json::to_string(&wanted).unwrap_or_else(|_| "[]".to_owned());
    let mut tx = db.pool().begin().await?;
    let found: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(DISTINCT w.series_id) FROM works w
         WHERE w.series_id IN (SELECT value FROM json_each(?)) AND {}",
        access.work_cond("w")
    )))
    .bind(&json)
    .fetch_one(&mut *tx)
    .await?;
    if usize::try_from(found).ok() != Some(wanted.len()) {
        return Ok(None);
    }
    let ids = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT w.id FROM json_each(?) j JOIN works w ON w.series_id = j.value
         WHERE {} ORDER BY j.key, {READING_ORDER}",
        visible(access, include_hidden, "w")
    )))
    .bind(&json)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(ids))
}

/// The series of one page of the Library of books and series (ADR 0034), in the order given,
/// with the counts and the cover as [`list`] tells them. `matching_count` counts all visible
/// works: the caller knows how many of them its search matches.
pub(crate) async fn rows_of(
    conn: &mut sqlx::SqliteConnection,
    access: &Access,
    ids: &[i64],
    include_hidden: bool,
) -> Result<Vec<SeriesRow>> {
    let filter = SeriesFilter {
        include_hidden,
        ..SeriesFilter::default()
    };
    let json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());
    let mut qb = sqlx::QueryBuilder::new("");
    push_counts(&mut qb, access, &filter, Some(&json), Counts::All);
    qb.push(COLUMNS);
    qb.push(" FROM json_each(")
        .push_bind(json.clone())
        .push(") page CROSS JOIN series s ON s.id = page.value JOIN agg ON agg.id = s.id ORDER BY page.key");
    let mut rows: Vec<SeriesRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    add_covers(conn, access, include_hidden, &mut rows).await?;
    Ok(rows)
}

/// One series, or `None` if there is no such series or the viewer may see none of its works.
pub async fn get(
    db: &Db,
    access: &Access,
    id: i64,
    include_hidden: bool,
) -> Result<Option<SeriesRow>> {
    let filter = SeriesFilter {
        include_hidden,
        ..SeriesFilter::default()
    };
    let mut tx = db.pool().begin().await?;
    let mut qb = sqlx::QueryBuilder::new("");
    push_counts(
        &mut qb,
        access,
        &filter,
        Some(&format!("[{id}]")),
        Counts::All,
    );
    qb.push(COLUMNS);
    push_series(&mut qb, access, &filter);
    let mut row: Vec<SeriesRow> = qb.build_query_as().fetch_all(&mut *tx).await?;
    add_covers(&mut tx, access, include_hidden, &mut row).await?;
    tx.commit().await?;
    Ok(row.pop())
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
    /// The viewer hid it.
    pub hidden: bool,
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
    hidden: bool,
}

/// The works of a series in reading order (see the module docs) that the viewer may see, with
/// their progress. Hidden works are left out unless `include_hidden`.
pub async fn works(
    db: &Db,
    access: &Access,
    series_id: i64,
    include_hidden: bool,
) -> Result<Vec<SeriesWork>> {
    let mut qb = sqlx::QueryBuilder::new(format!(
        "SELECT w.*,
                EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id) AS has_cover,
                NOT EXISTS (SELECT 1 FROM items i
                            WHERE i.work_id = w.id AND i.missing_since IS NULL AND {item}) AS missing,
                (SELECT group_concat(kind) FROM
                    (SELECT DISTINCT kind FROM items i WHERE work_id = w.id AND {item}
                     ORDER BY kind)) AS kinds,
                (SELECT i.id FROM items i WHERE i.work_id = w.id AND {item}
                 ORDER BY i.missing_since IS NOT NULL, i.kind <> 'comic', i.id LIMIT 1) AS item_id,
                (SELECT MAX(p.percent) FROM items i CROSS JOIN progress p ON p.item_id = i.id
                 WHERE p.user_id = {user_id} AND i.work_id = w.id AND {item}) AS progress_percent,
                EXISTS (SELECT 1 FROM hidden_works hw WHERE hw.user_id = {user_id}
                        AND hw.work_id = w.id AND hw.deleted_at IS NULL) AS hidden
         FROM works w WHERE w.series_id = ",
        item = access.item_cond("i"),
        user_id = access.user_id,
    ));
    qb.push_bind(series_id)
        .push(format!(" AND {}", visible(access, include_hidden, "w")))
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
            hidden: row.hidden,
            work: row.work,
        })
        .collect())
}

/// What each work of a series says about its number, for [`domain::completeness`]: **only works the
/// viewer may see**, whether or not they hid them (what they hid themselves is not missing).
pub async fn pieces(db: &Db, access: &Access, series_id: i64) -> Result<Vec<Piece>> {
    type Row = (
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<i64>,
        bool,
    );
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.volume_number, w.volume_end, w.chapter_number, w.chapter_end, w.series_index,
                w.series_count,
                EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.kind = 'comic'
                        AND {item})
         FROM works w WHERE w.series_id = ? AND {work}",
        item = access.item_cond("i"),
        work = access.work_cond("w"),
    )))
    .bind(series_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(volume, volume_end, chapter, chapter_end, index, count, comic)| Piece {
                volume,
                volume_end,
                chapter,
                chapter_end,
                index,
                count,
                comic,
            },
        )
        .collect())
}

/// The people credited as authors of the works of a series (each once, in the order of the
/// works), at most `limit`.
pub async fn authors(
    db: &Db,
    access: &Access,
    series_id: i64,
    limit: i64,
) -> Result<Vec<Contributor>> {
    let rows = sqlx::query_as::<_, Contributor>(sqlx::AssertSqlSafe(format!(
        "SELECT a.id AS author_id, a.name, wa.role, MIN(wa.position) AS position
         FROM works w
         JOIN work_authors wa ON wa.work_id = w.id AND wa.role = 'author'
         JOIN authors a ON a.id = wa.author_id
         WHERE w.series_id = ? AND {}
         GROUP BY a.id
         ORDER BY MIN(wa.position), a.name COLLATE NOCASE, a.id
         LIMIT ?",
        access.work_cond("w")
    )))
    .bind(series_id)
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works::plan_tests::{assert_no_scans, browses, plan, viewers};

    #[tokio::test]
    async fn the_list_of_series_reads_the_index_of_the_works_only() {
        let db = Db::open_in_memory().await.unwrap();
        for access in viewers() {
            for sort in ["name", "added", "last_read"] {
                let filter = SeriesFilter {
                    q: Some("earth".into()),
                    library_id: Some(1),
                    kind: Some(ItemKind::Comic),
                    sort: SeriesSort::parse(sort).unwrap(),
                    ..SeriesFilter::default()
                };
                for counts in [Counts::All, Counts::Matching] {
                    let mut qb = sqlx::QueryBuilder::new("");
                    push_counts(&mut qb, &access, &filter, None, counts);
                    qb.push(COLUMNS);
                    push_series(&mut qb, &access, &filter);
                    qb.push(format!(" ORDER BY {}", filter.sort.order_by()));
                    let plan = plan(&db, qb.sql().as_str()).await;
                    assert_no_scans(&plan, sort);
                    assert!(browses(&plan), "{plan:#?}");
                }
            }
        }
    }
}
