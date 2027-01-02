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
//! **Hours listened** come from `listening_sessions` and **hours read** from `reading_sessions`:
//! see [`listening_seconds`] and [`reading_seconds`].
//!
//! The days of [`activity`] are the days of both together.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::{FromRow, SqliteConnection};

use crate::access::Access;
use crate::{Db, Result, dates};

/// How many authors [`Stats::top_authors`] lists.
pub const TOP_AUTHORS: i64 = 10;
/// How many books [`ScopeStats::best_rated`] lists.
pub const BEST_RATED: i64 = 3;
/// A day counts for a streak from this many seconds read and listened together.
pub const STREAK_DAY_SECS: i64 = 60;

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
    pub hours_read: f64,
    /// The books rated highest, best first, at most [`BEST_RATED`].
    pub best_rated: Vec<RatedWork>,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatedWork {
    pub work_id: i64,
    pub title: String,
    pub rating_half_stars: i64,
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
    session_seconds(db, access, "listening_sessions", from, to).await
}

/// Like [`listening_seconds`], for reading (`reading_sessions`, migration 0027).
pub async fn reading_seconds(db: &Db, access: &Access, from: i64, to: i64) -> Result<f64> {
    session_seconds(db, access, "reading_sessions", from, to).await
}

/// The seconds of a user between two times. Every chunk they ever read is gone through, so only in
/// the index (migration 0035).
fn seconds_sql(access: &Access, table: &str) -> String {
    format!(
        "SELECT COALESCE(SUM(s.seconds), 0) FROM {table} s
         JOIN items i ON i.id = s.item_id
         WHERE s.user_id = ? AND s.started_at >= ? AND s.started_at < ? AND {}",
        access.kept_item_cond("i")
    )
}

/// The seconds of a user by day, the clock moved by the first parameter.
fn days_sql(access: &Access, table: &str) -> String {
    format!(
        "SELECT (s.started_at + ?) / 86400, SUM(s.seconds) FROM {table} s
         JOIN items i ON i.id = s.item_id
         WHERE s.user_id = ? AND {} GROUP BY 1",
        access.kept_item_cond("i")
    )
}

async fn session_seconds(db: &Db, access: &Access, table: &str, from: i64, to: i64) -> Result<f64> {
    let (seconds,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(seconds_sql(access, table)))
        .bind(access.user_id)
        .bind(from)
        .bind(to)
        .fetch_one(db.pool())
        .await?;
    Ok(seconds as f64)
}

/// One day with something read or listened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// `YYYY-MM-DD` on the reader's clock.
    pub date: String,
    pub read_s: i64,
    pub listened_s: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    /// The days of the year that have any time, oldest first.
    pub days: Vec<Day>,
    /// Days in a row up to today; a day that is not over yet does not break it.
    pub current_streak: i64,
    /// The longest run with a day in the year, counted whole (it may begin the year before).
    pub longest_streak: i64,
}

/// The days of `year` for a reader `tz_offset_minutes` east of UTC, and the streaks at `now`.
/// A chunk belongs to the day on which it started.
pub async fn activity(
    db: &Db,
    access: &Access,
    year: i32,
    tz_offset_minutes: i32,
    now: i64,
) -> Result<Activity> {
    let shift = i64::from(tz_offset_minutes) * 60;
    // Days since 1970 => (read, listened).
    let mut all: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
    for (table, read) in [("reading_sessions", true), ("listening_sessions", false)] {
        let rows: Vec<(i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(days_sql(access, table)))
            .bind(shift)
            .bind(access.user_id)
            .fetch_all(db.pool())
            .await?;
        for (day, seconds) in rows {
            let entry = all.entry(day).or_default();
            if read {
                entry.0 += seconds;
            } else {
                entry.1 += seconds;
            }
        }
    }
    let (from, to) = dates::year_bounds(year);
    let (first, end) = (unix_of_date(&from) / 86_400, unix_of_date(&to) / 86_400);
    let days = all
        .range(first..end)
        .map(|(&day, &(read_s, listened_s))| Day {
            date: dates::date_of_unix(day * 86_400),
            read_s,
            listened_s,
        })
        .collect();

    let today = (now + shift).div_euclid(86_400);
    let (mut longest, mut current, mut run, mut start, mut last) = (0, 0, 0, 0, None);
    for (&day, &(read_s, listened_s)) in &all {
        if read_s + listened_s < STREAK_DAY_SECS {
            continue;
        }
        if last == Some(day - 1) {
            run += 1;
        } else {
            (run, start) = (1, day);
        }
        last = Some(day);
        if start < end && day >= first {
            longest = longest.max(run);
        }
        // A clock that is ahead does not end a streak.
        if day >= today - 1 {
            current = run;
        }
    }
    Ok(Activity {
        days,
        current_streak: current,
        longest_streak: longest,
    })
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

/// A finished read of a work the user may see.
#[derive(FromRow)]
struct Finished {
    work_id: i64,
    finished_on: String,
    /// `ebook`, `audiobook` or `None`: not known.
    format: Option<String>,
}

/// The user's finished reads of works they may see. Read once: every number starts from them.
async fn finished(conn: &mut SqliteConnection, access: &Access) -> Result<Vec<Finished>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.work_id, r.finished_on, {} AS format
         FROM reads r
         WHERE r.user_id = ? AND r.status = 'finished' AND r.deleted_at IS NULL
           AND r.finished_on IS NOT NULL AND {}",
        format_sql(access),
        access.kept_row_cond("r")
    )))
    .bind(access.user_id)
    .fetch_all(conn)
    .await?)
}

/// `[[work_id, how many of these reads], ...]`, for `json_each`.
fn times_read<'a>(reads: impl Iterator<Item = &'a Finished>) -> String {
    let mut times: BTreeMap<i64, i64> = BTreeMap::new();
    for read in reads {
        *times.entry(read.work_id).or_default() += 1;
    }
    serde_json::to_string(&times.into_iter().collect::<Vec<_>>())
        .unwrap_or_else(|_| "[]".to_owned())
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
    // One read transaction: every number comes from the same snapshot.
    let mut tx = db.pool().begin().await?;
    let (from, to) = dates::year_bounds(year);
    let reads = finished(&mut tx, access).await?;
    let of_year = |read: &&Finished| (&from..&to).contains(&&read.finished_on);

    let mut months = vec![FormatCounts::default(); 12];
    for read in reads.iter().filter(of_year) {
        let month = read.finished_on.get(5..7).and_then(|m| m.parse().ok());
        if let Some(slot) = month.and_then(|m: usize| months.get_mut(m.checked_sub(1)?)) {
            slot.add(read.format.as_deref(), 1);
        }
    }
    let mut by_year: BTreeMap<i32, FormatCounts> = BTreeMap::new();
    for read in &reads {
        if let Some(y) = read.finished_on.get(..4).and_then(|y| y.parse().ok()) {
            by_year.entry(y).or_default().add(read.format.as_deref(), 1);
        }
    }
    let available_years: Vec<i32> = by_year.keys().copied().collect();
    let years = match (available_years.first(), available_years.last()) {
        (Some(&first), Some(&last)) => (first..=last)
            .map(|y| (y, by_year.get(&y).copied().unwrap_or_default()))
            .collect(),
        _ => Vec::new(),
    };

    let mut selected = scope(&mut tx, access, reads.iter().filter(of_year), true).await?;
    let mut all_time = scope(&mut tx, access, reads.iter(), false).await?;
    tx.commit().await?;

    // After the commit: the in-memory test database has one connection, which the transaction
    // held until now.
    hours_of_year(db, access, &mut selected, year, tz_offset_minutes).await?;
    all_time.hours_listened = listening_seconds(db, access, i64::MIN, i64::MAX).await? / 3600.0;
    all_time.hours_read = reading_seconds(db, access, i64::MIN, i64::MAX).await? / 3600.0;

    Ok(Stats {
        year,
        available_years,
        months,
        years,
        selected,
        all_time,
    })
}

/// Only [`Stats::selected`] of [`compute_with_offset`].
pub async fn year_with_offset(
    db: &Db,
    access: &Access,
    year: i32,
    tz_offset_minutes: i32,
) -> Result<ScopeStats> {
    let mut tx = db.pool().begin().await?;
    let (from, to) = dates::year_bounds(year);
    let reads = finished(&mut tx, access).await?;
    let of_year = reads
        .iter()
        .filter(|read| (&from..&to).contains(&&read.finished_on));
    let mut stats = scope(&mut tx, access, of_year, true).await?;
    tx.commit().await?;
    hours_of_year(db, access, &mut stats, year, tz_offset_minutes).await?;
    Ok(stats)
}

/// Fill in the hours listened and read between the midnights of a reader `tz_offset_minutes` east
/// of UTC.
async fn hours_of_year(
    db: &Db,
    access: &Access,
    stats: &mut ScopeStats,
    year: i32,
    tz_offset_minutes: i32,
) -> Result<()> {
    let (from, to) = dates::year_bounds(year);
    let shift = i64::from(tz_offset_minutes) * 60;
    let (from, to) = (unix_of_date(&from) - shift, unix_of_date(&to) - shift);
    stats.hours_listened = listening_seconds(db, access, from, to).await? / 3600.0;
    stats.hours_read = reading_seconds(db, access, from, to).await? / 3600.0;
    Ok(())
}

/// The numbers of one scope: of these finished reads. Ratings: of the works among them
/// (`only_read`), or every rating given.
async fn scope<'a>(
    tx: &mut SqliteConnection,
    access: &Access,
    reads: impl Iterator<Item = &'a Finished> + Clone,
    only_read: bool,
) -> Result<ScopeStats> {
    let books_finished = i64::try_from(reads.clone().count()).unwrap_or(i64::MAX);
    let works: BTreeSet<i64> = reads.clone().map(|r| r.work_id).collect();
    let distinct_works = i64::try_from(works.len()).unwrap_or(i64::MAX);
    let times = times_read(reads.clone());

    let ebooks = times_read(reads.filter(|r| r.format.as_deref() == Some("ebook")));
    let (pages_read,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE(SUM((f.value ->> 1) *
                             (SELECT MAX(i.pages) FROM items i
                              WHERE i.work_id = (f.value ->> 0)
                                AND i.kind IN ('epub', 'pdf') AND {})), 0)
         FROM json_each(?) f",
        access.kept_item_cond("i")
    )))
    .bind(ebooks)
    .fetch_one(&mut *tx)
    .await?;

    let scoped =
        only_read.then(|| serde_json::to_string(&works).unwrap_or_else(|_| "[]".to_owned()));
    let best: Vec<(i64, String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.id, w.title, rv.rating_half_stars FROM reviews rv
         JOIN works w ON w.id = rv.work_id
         WHERE {} AND rv.user_id = ?1 AND rv.deleted_at IS NULL AND rv.rating_half_stars IS NOT NULL
           AND (?2 IS NULL OR rv.work_id IN (SELECT value FROM json_each(?2)))
         ORDER BY rv.rating_half_stars DESC, rv.updated_at DESC, w.id LIMIT ?3",
        access.kept_row_cond("rv")
    )))
    .bind(access.user_id)
    .bind(&scoped)
    .bind(BEST_RATED)
    .fetch_all(&mut *tx)
    .await?;

    let rated: Vec<(i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT rv.rating_half_stars, COUNT(*) FROM reviews rv
         WHERE {} AND rv.user_id = ?1 AND rv.deleted_at IS NULL AND rv.rating_half_stars IS NOT NULL
           AND (?2 IS NULL OR rv.work_id IN (SELECT value FROM json_each(?2)))
         GROUP BY 1",
        access.kept_row_cond("rv")
    )))
    .bind(access.user_id)
    .bind(&scoped)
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

    let top: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT a.id, a.name, SUM(f.value ->> 1) AS books
         FROM json_each(?) f
         JOIN work_authors wa ON wa.work_id = (f.value ->> 0) AND wa.role = 'author'
         JOIN authors a ON a.id = wa.author_id
         GROUP BY a.id ORDER BY books DESC, a.name COLLATE NOCASE, a.id LIMIT ?",
    )
    .bind(&times)
    .bind(TOP_AUTHORS)
    .fetch_all(&mut *tx)
    .await?;

    let genres: Vec<(String, i64)> = sqlx::query_as(
        "SELECT g.value, SUM(f.value ->> 1) AS books
         FROM json_each(?) f JOIN works gw ON gw.id = (f.value ->> 0) JOIN json_each(gw.genres) g
         GROUP BY g.value ORDER BY books DESC, g.value",
    )
    .bind(&times)
    .fetch_all(&mut *tx)
    .await?;

    Ok(ScopeStats {
        genres,
        books_finished,
        distinct_works,
        pages_read,
        hours_listened: 0.0, // filled in by `compute`, after the transaction
        hours_read: 0.0,
        best_rated: best
            .into_iter()
            .map(|(work_id, title, rating_half_stars)| RatedWork {
                work_id,
                title,
                rating_half_stars,
            })
            .collect(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works::plan_tests::{plan, viewers};

    /// A chunk a minute for years: the statistics read them from an index that has all they need.
    #[tokio::test]
    async fn the_time_spent_is_added_up_in_an_index() {
        let db = Db::open_in_memory().await.unwrap();
        for access in viewers() {
            for (table, index) in [
                ("reading_sessions", "reading_times"),
                ("listening_sessions", "listening_times"),
            ] {
                for sql in [seconds_sql(&access, table), days_sql(&access, table)] {
                    let steps = plan(&db, &sql).await;
                    let wanted = format!("SEARCH s USING COVERING INDEX {index} (user_id=?");
                    assert!(steps[0].what.starts_with(&wanted), "{steps:#?}\n{sql}");
                }
            }
        }
    }
}
