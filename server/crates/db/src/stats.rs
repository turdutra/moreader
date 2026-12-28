//! Reading statistics of one user, computed from `reads`, `reviews` and the formats of the works.
//!
//! What counts: a **finished read** is a `reads` row with status `finished` and a `finished_on`
//! date; it belongs to the year and month of that date. Re-reads count again (each is a row), the
//! same work finished twice in a year counts twice in `books_finished` and once in
//! `distinct_works`. Abandoned and in-progress reads do not count.
//!
//! The **format** of a read is its `format_hint`; without one it is inferred from the work: only
//! audiobook items means `audiobook`, only ebook (EPUB/PDF) items means `ebook`, otherwise
//! `unknown`.
//!
//! **Pages read** add up, for finished `ebook` reads, the page count of the work's ebook item
//! (the largest if it has several; works with no known page count add nothing).
//!
//! **Ratings** of a year are those of the works finished in that year; the all-time scope covers
//! every rating the user gave, read or not.
//!
//! **Hours listened** come from `listening_sessions`, which does not exist yet:
//! see [`listening_seconds`].

use std::collections::BTreeMap;

use sqlx::SqliteConnection;

use crate::access::Access;
use crate::{Db, Result, dates};

/// How many authors [`Stats::top_authors`] lists.
pub const TOP_AUTHORS: i64 = 10;

/// Finished reads of a period, by format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FormatCounts {
    pub ebook: i64,
    pub audiobook: i64,
    pub unknown: i64,
}

impl FormatCounts {
    pub fn total(&self) -> i64 {
        self.ebook + self.audiobook + self.unknown
    }

    fn add(&mut self, format: Option<&str>, n: i64) {
        match format {
            Some("ebook") => self.ebook += n,
            Some("audiobook") => self.audiobook += n,
            _ => self.unknown += n,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuthorCount {
    pub author_id: i64,
    pub name: String,
    /// Finished reads of this author's works.
    pub books: i64,
}

/// The numbers of one scope (one year, or all time).
#[derive(Debug, Clone, PartialEq)]
pub struct ScopeStats {
    pub books_finished: i64,
    pub distinct_works: i64,
    pub pages_read: i64,
    pub hours_listened: f64,
    /// Mean rating in stars (0.5 to 5), `None` without ratings.
    pub average_rating: Option<f64>,
    pub rating_count: i64,
    /// Ratings given, indexed by half stars minus one: element 0 counts half stars, 9 five stars.
    pub rating_distribution: [i64; 10],
    /// The authors with the most finished reads, most first, at most [`TOP_AUTHORS`].
    pub top_authors: Vec<AuthorCount>,
    /// Finished reads per genre slug, most first (a book counts in each of its genres).
    pub genres: Vec<(String, i64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    pub year: i32,
    /// Years with at least one finished read, ascending.
    pub available_years: Vec<i32>,
    /// Finished reads per month of `year`, January first (always 12 entries).
    pub months: Vec<FormatCounts>,
    /// Finished reads per year, every year from the first to the last that has one.
    pub years: Vec<(i32, FormatCounts)>,
    pub selected: ScopeStats,
    pub all_time: ScopeStats,
}

/// Seconds the user listened between `from` (inclusive) and `to` (exclusive), unix seconds,
/// summed from `listening_sessions` (migration 0003). Callers pass `i64::MIN..i64::MAX` for all
/// time.
pub async fn listening_seconds(db: &Db, access: &Access, from: i64, to: i64) -> Result<f64> {
    let (seconds,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE(SUM(ls.seconds), 0) FROM listening_sessions ls
         JOIN items i ON i.id = ls.item_id
         WHERE ls.user_id = ? AND ls.started_at >= ? AND ls.started_at < ? AND {}",
        access.kept_item_cond("i")
    )))
    .bind(access.user_id)
    .bind(from)
    .bind(to)
    .fetch_one(db.pool())
    .await?;
    Ok(seconds as f64)
}

/// The format of a read, as SQL over `reads r`: its hint, else what the work has (only the items
/// the viewer may see count).
fn format_sql(access: &Access) -> String {
    let item = access.kept_item_cond("i");
    format!(
        "COALESCE(r.format_hint,
    CASE WHEN EXISTS (SELECT 1 FROM items i WHERE i.work_id = r.work_id AND i.kind = 'audio' AND {item})
              AND NOT EXISTS (SELECT 1 FROM items i WHERE i.work_id = r.work_id
                              AND i.kind IN ('epub', 'pdf') AND {item}) THEN 'audiobook'
         WHEN EXISTS (SELECT 1 FROM items i WHERE i.work_id = r.work_id
                      AND i.kind IN ('epub', 'pdf') AND {item})
              AND NOT EXISTS (SELECT 1 FROM items i WHERE i.work_id = r.work_id
                              AND i.kind = 'audio' AND {item}) THEN 'ebook'
    END)"
    )
}

/// The user's finished reads of works they may see, with their format, as a CTE named `finished`
/// (`?1` is the user).
fn finished_cte(access: &Access) -> String {
    format!(
        "WITH finished AS (
            SELECT r.work_id, r.finished_on, {} AS format
            FROM reads r JOIN works w ON w.id = r.work_id
            WHERE r.user_id = ?1 AND r.status = 'finished' AND r.deleted_at IS NULL
              AND r.finished_on IS NOT NULL AND {})",
        format_sql(access),
        access.own_work_cond("w")
    )
}

/// The offsets [`compute_with_offset`] accepts, in minutes east of UTC (UTC-14:00 to UTC+14:00).
pub const TZ_OFFSET_RANGE_MINUTES: std::ops::RangeInclusive<i32> = -840..=840;

/// All statistics of `user_id` for `year` (and all time), with the year taken as a UTC year.
/// See [`compute_with_offset`].
pub async fn compute(db: &Db, access: &Access, year: i32) -> Result<Stats> {
    compute_with_offset(db, access, year, 0).await
}

/// Like [`compute`] for a reader whose clock is `tz_offset_minutes` east of UTC (UTC+2 is 120,
/// UTC-3 is -180). `finished_on` is a calendar date the client chose, so it needs no shifting;
/// listening sessions are stored as unix seconds, so the year's bounds for the hours listened
/// are the reader's local midnights, not UTC ones. The one offset is applied to both bounds: in
/// a zone with daylight saving time the end of the year can be an hour off.
pub async fn compute_with_offset(
    db: &Db,
    access: &Access,
    year: i32,
    tz_offset_minutes: i32,
) -> Result<Stats> {
    let user_id = access.user_id;
    // One read transaction: every number comes from the same snapshot.
    let mut tx = db.pool().begin().await?;
    let (from, to) = dates::year_bounds(year);

    let month_rows: Vec<(i64, Option<String>, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} SELECT CAST(substr(finished_on, 6, 2) AS INTEGER), format, COUNT(*) FROM finished
         WHERE finished_on >= ?2 AND finished_on < ?3 GROUP BY 1, 2",
        finished_cte(access)
    )))
    .bind(user_id)
    .bind(&from)
    .bind(&to)
    .fetch_all(&mut *tx)
    .await?;
    let mut months = vec![FormatCounts::default(); 12];
    for (month, format, n) in month_rows {
        if let Some(slot) = usize::try_from(month - 1)
            .ok()
            .and_then(|m| months.get_mut(m))
        {
            slot.add(format.as_deref(), n);
        }
    }

    let year_rows: Vec<(i64, Option<String>, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} SELECT CAST(substr(finished_on, 1, 4) AS INTEGER), format, COUNT(*) FROM finished
         GROUP BY 1, 2",
        finished_cte(access)
    )))
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut by_year: BTreeMap<i32, FormatCounts> = BTreeMap::new();
    for (y, format, n) in year_rows {
        if let Ok(y) = i32::try_from(y) {
            by_year.entry(y).or_default().add(format.as_deref(), n);
        }
    }
    let available_years: Vec<i32> = by_year.keys().copied().collect();
    let years = match (available_years.first(), available_years.last()) {
        (Some(&first), Some(&last)) => (first..=last)
            .map(|y| (y, by_year.get(&y).copied().unwrap_or_default()))
            .collect(),
        _ => Vec::new(),
    };

    let mut selected = scope(&mut tx, access, Some((&from, &to))).await?;
    let mut all_time = scope(&mut tx, access, None).await?;
    tx.commit().await?;

    // After the commit: the in-memory test database has one connection, which the transaction
    // held until now.
    let shift = i64::from(tz_offset_minutes) * 60;
    selected.hours_listened = listening_seconds(
        db,
        access,
        unix_of_date(&from) - shift,
        unix_of_date(&to) - shift,
    )
    .await?
        / 3600.0;
    all_time.hours_listened = listening_seconds(db, access, i64::MIN, i64::MAX).await? / 3600.0;

    Ok(Stats {
        year,
        available_years,
        months,
        years,
        selected,
        all_time,
    })
}

/// The numbers of one scope: finished reads with `finished_on` in `[from, to)`, or all of them.
async fn scope(
    tx: &mut SqliteConnection,
    access: &Access,
    range: Option<(&str, &str)>,
) -> Result<ScopeStats> {
    let user_id = access.user_id;
    // `?2 IS NULL` means no range. Dates compare as text.
    let (from, to) = range.unzip();
    let in_range = "(?2 IS NULL OR (finished_on >= ?2 AND finished_on < ?3))";

    let (books_finished, distinct_works): (i64, i64) =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{} SELECT COUNT(*), COUNT(DISTINCT work_id) FROM finished WHERE {in_range}",
            finished_cte(access)
        )))
        .bind(user_id)
        .bind(from)
        .bind(to)
        .fetch_one(&mut *tx)
        .await?;

    let (pages_read,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} SELECT COALESCE(SUM((SELECT MAX(i.pages) FROM items i
                                 WHERE i.work_id = finished.work_id
                                   AND i.kind IN ('epub', 'pdf') AND {})), 0)
         FROM finished WHERE format = 'ebook' AND {in_range}",
        finished_cte(access),
        access.kept_item_cond("i")
    )))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_one(&mut *tx)
    .await?;

    // Ratings: of the works finished in range, or (all time) every rating given.
    let rated: Vec<(i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} SELECT rv.rating_half_stars, COUNT(*) FROM reviews rv
         JOIN works rw ON rw.id = rv.work_id
         WHERE {} AND rv.user_id = ?1 AND rv.deleted_at IS NULL AND rv.rating_half_stars IS NOT NULL
           AND (?2 IS NULL OR rv.work_id IN (SELECT work_id FROM finished WHERE {in_range}))
         GROUP BY 1",
        finished_cte(access),
        access.own_work_cond("rw")
    )))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    let mut rating_distribution = [0_i64; 10];
    let mut rating_count = 0;
    let mut half_star_sum = 0;
    for (half_stars, n) in rated {
        if let Some(slot) = usize::try_from(half_stars - 1)
            .ok()
            .and_then(|i| rating_distribution.get_mut(i))
        {
            *slot += n;
            rating_count += n;
            half_star_sum += half_stars * n;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let average_rating = (rating_count > 0)
        .then(|| (half_star_sum as f64 / rating_count as f64 / 2.0 * 100.0).round() / 100.0);

    let top: Vec<(i64, String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} SELECT a.id, a.name, COUNT(*) AS books
         FROM finished f
         JOIN work_authors wa ON wa.work_id = f.work_id AND wa.role = 'author'
         JOIN authors a ON a.id = wa.author_id
         WHERE (?2 IS NULL OR (f.finished_on >= ?2 AND f.finished_on < ?3))
         GROUP BY a.id ORDER BY books DESC, a.name COLLATE NOCASE, a.id LIMIT ?4",
        finished_cte(access)
    )))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .bind(TOP_AUTHORS)
    .fetch_all(&mut *tx)
    .await?;

    let genres: Vec<(String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{} SELECT g.value, COUNT(*) AS books
         FROM finished f JOIN works gw ON gw.id = f.work_id JOIN json_each(gw.genres) g
         WHERE (?2 IS NULL OR (f.finished_on >= ?2 AND f.finished_on < ?3))
         GROUP BY g.value ORDER BY books DESC, g.value",
        finished_cte(access)
    )))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;

    Ok(ScopeStats {
        genres,
        books_finished,
        distinct_works,
        pages_read,
        hours_listened: 0.0, // filled in by `compute`, after the transaction
        average_rating,
        rating_count,
        rating_distribution,
        top_authors: top
            .into_iter()
            .map(|(author_id, name, books)| AuthorCount {
                author_id,
                name,
                books,
            })
            .collect(),
    })
}

/// Unix seconds of 00:00 UTC on a valid `YYYY-MM-DD` date (0 for anything else).
pub(crate) fn unix_of_date(date: &str) -> i64 {
    let Some((y, m, d)) = dates::parse(date) else {
        return 0;
    };
    // days_from_civil (Howard Hinnant)
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * 86_400
}
