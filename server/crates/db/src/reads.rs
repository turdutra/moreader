//! Reads: one row each time a user read (or wants to read, or dropped) a work (ADR 0006: they
//! belong to the work, so the ebook and the audiobook share them). A re-read is another row.
//!
//! Deleting a read keeps a tombstone (`deleted_at`) for the changes feed; every function here
//! except [`changed_since`] ignores tombstones. Dates are `YYYY-MM-DD` text ([`crate::dates`]).
//! The rules of the status and the dates are in [`normalize`] and in the CHECK constraints of
//! migration 0005, which back them up.

use std::collections::HashMap;

use sqlx::FromRow;
use sqlx::sqlite::SqliteRow;

pub use domain::{ReadFormat, ReadStatus};

use crate::access::Access;
use crate::journal::{InSeries, shelves};
use crate::works::Contributor;
use crate::{Db, Error, ItemKind, Result, dates};

/// SQL: the date a read sorts by (and is filed under in a year): the day it ended, else the day
/// it started, else the day the row was made. A read of unknown date sorts before every date
/// (`''`) and belongs to no year.
pub(crate) const SORT_DATE: &str = "CASE WHEN date_precision = 'unknown' THEN ''
          ELSE COALESCE(finished_on, started_on, date(created_at, 'unixepoch')) END";

/// [`SORT_DATE`] for the columns of the table (or alias) `table`, e.g. `r`.
pub(crate) fn sort_date_of(table: &str) -> String {
    format!(
        "CASE WHEN {t}.date_precision = 'unknown' THEN ''
              ELSE COALESCE({t}.finished_on, {t}.started_on, date({t}.created_at, 'unixepoch')) END",
        t = table
    )
}

/// SQL: the user's latest read of the work `w` is `finished` (what "read it" means on series and
/// folder cards).
pub(crate) fn finished_sql(user_id: i64, w: &str) -> String {
    format!(
        "(SELECT fr.status FROM reads fr WHERE fr.user_id = {user_id} AND fr.work_id = {w}.id
          AND fr.deleted_at IS NULL ORDER BY {} DESC, fr.id DESC LIMIT 1) IS 'finished'",
        sort_date_of("fr")
    )
}

/// How much of a read's date is known (ADR 0023).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DatePrecision {
    /// The dates are the ones the user gave.
    #[default]
    Day,
    /// Only the month: `finished_on` is its first day.
    Month,
    /// Finished, no date at all.
    Unknown,
}

impl DatePrecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Month => "month",
            Self::Unknown => "unknown",
        }
    }

    fn from_column(text: &str) -> Self {
        match text {
            "month" => Self::Month,
            "unknown" => Self::Unknown,
            _ => Self::Day,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub id: i64,
    pub user_id: i64,
    pub work_id: i64,
    pub status: ReadStatus,
    pub started_on: Option<String>,
    pub finished_on: Option<String>,
    pub date_precision: DatePrecision,
    pub format_hint: Option<ReadFormat>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Set on a tombstone (only [`changed_since`] returns those).
    pub deleted_at: Option<i64>,
}

fn decode<E: std::error::Error + Send + Sync + 'static>(e: E) -> sqlx::Error {
    sqlx::Error::Decode(Box::new(e))
}

impl FromRow<'_, SqliteRow> for Read {
    fn from_row(row: &SqliteRow) -> sqlx::Result<Self> {
        use sqlx::Row;
        let status: String = row.try_get("status")?;
        let format_hint: Option<String> = row.try_get("format_hint")?;
        Ok(Self {
            id: row.try_get("id")?,
            user_id: row.try_get("user_id")?,
            work_id: row.try_get("work_id")?,
            status: status.parse().map_err(decode)?,
            started_on: row.try_get("started_on")?,
            finished_on: row.try_get("finished_on")?,
            date_precision: DatePrecision::from_column(
                &row.try_get::<String, _>("date_precision")?,
            ),
            format_hint: format_hint.map(|f| f.parse().map_err(decode)).transpose()?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            deleted_at: row.try_get("deleted_at")?,
        })
    }
}

/// What [`insert`] takes. Dates are `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRead {
    pub status: ReadStatus,
    pub started_on: Option<String>,
    /// For `Finished`: left out means today (UTC, from the `now` given to [`insert`]).
    pub finished_on: Option<String>,
    pub format_hint: Option<ReadFormat>,
}

impl NewRead {
    pub fn new(status: ReadStatus) -> Self {
        Self {
            status,
            started_on: None,
            finished_on: None,
            format_hint: None,
        }
    }
}

/// A partial change for [`update`]. `None` leaves the field alone; for the nullable fields
/// `Some(None)` clears it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadPatch {
    pub status: Option<ReadStatus>,
    pub started_on: Option<Option<String>>,
    pub finished_on: Option<Option<String>>,
    pub format_hint: Option<Option<ReadFormat>>,
    /// How much of the date is known. `None`: as it was, unless the patch changes the status or
    /// the end date (then exact days).
    pub date_precision: Option<DatePrecision>,
}

fn invalid(text: &str) -> Error {
    Error::Invalid(text.to_owned())
}

/// Check a status with its dates and fill in what follows from them. `today` is `YYYY-MM-DD`.
/// Returns `(started_on, finished_on)` to store.
///
/// - every date must be a real `YYYY-MM-DD` day, and `finished_on` not before `started_on`;
/// - `want` has no dates, `reading` has no end date;
/// - `finished` always has `finished_on`: when it is missing it becomes `today`;
/// - `abandoned` may have the day it was dropped as `finished_on`.
pub fn normalize(
    status: ReadStatus,
    started_on: Option<&str>,
    finished_on: Option<&str>,
    today: &str,
) -> Result<(Option<String>, Option<String>)> {
    normalize_to(status, started_on, finished_on, today, DatePrecision::Day)
}

/// [`normalize`] for a read whose end is known to the day or only to the month
/// ([`DatePrecision::Month`]: the end becomes the first of its month, and only the months are
/// compared with the start).
fn normalize_to(
    status: ReadStatus,
    started_on: Option<&str>,
    finished_on: Option<&str>,
    today: &str,
    precision: DatePrecision,
) -> Result<(Option<String>, Option<String>)> {
    for (name, value) in [("started_on", started_on), ("finished_on", finished_on)] {
        if let Some(v) = value
            && !dates::is_valid_date(v)
        {
            return Err(Error::Invalid(format!(
                "{name} must be a real date written YYYY-MM-DD."
            )));
        }
    }
    let finished_on = match status {
        ReadStatus::Want if started_on.is_some() || finished_on.is_some() => {
            return Err(invalid("A book on the want-to-read list has no dates."));
        }
        ReadStatus::Reading if finished_on.is_some() => {
            return Err(invalid("A book you are still reading has no finish date."));
        }
        ReadStatus::Finished => Some(finished_on.unwrap_or(today)),
        _ => finished_on,
    };
    let month = precision == DatePrecision::Month;
    if let (Some(start), Some(end)) = (started_on, finished_on)
        && if month {
            end[..7] < start[..7]
        } else {
            end < start
        }
    {
        return Err(invalid("finished_on cannot be before started_on."));
    }
    let finished_on = match finished_on {
        Some(end) if month => Some(format!("{}-01", &end[..7])),
        other => other.map(str::to_owned),
    };
    Ok((started_on.map(str::to_owned), finished_on))
}

/// Does this work exist? (Reads and reviews of a missing work would fail on the foreign key.)
pub async fn work_exists(db: &Db, work_id: i64) -> Result<bool> {
    let found: Option<(i64,)> = sqlx::query_as("SELECT id FROM works WHERE id = ?")
        .bind(work_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(found.is_some())
}

/// Add a read for a user. A user has at most one open (`want` or `reading`) read per work: a
/// second one gives [`Error::Conflict`]. A bad date or status/date combination gives
/// [`Error::Invalid`]; an unknown work is a foreign key failure ([`Error::Sqlx`]), so check
/// [`work_exists`] first.
pub async fn insert(db: &Db, user_id: i64, work_id: i64, new: &NewRead, now: i64) -> Result<Read> {
    let (started_on, finished_on) = normalize(
        new.status,
        new.started_on.as_deref(),
        new.finished_on.as_deref(),
        &dates::date_of_unix(now),
    )?;
    let read = sqlx::query_as(
        "INSERT INTO reads (user_id, work_id, status, started_on, finished_on, format_hint,
                            created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING *",
    )
    .bind(user_id)
    .bind(work_id)
    .bind(new.status.as_str())
    .bind(started_on)
    .bind(finished_on)
    .bind(new.format_hint.map(ReadFormat::as_str))
    .bind(now)
    .bind(now)
    .fetch_all(db.pool())
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(read)
}

/// One of the user's own reads (`None` if it does not exist, is deleted, or is somebody else's).
pub async fn get(db: &Db, user_id: i64, id: i64) -> Result<Option<Read>> {
    let read =
        sqlx::query_as("SELECT * FROM reads WHERE id = ? AND user_id = ? AND deleted_at IS NULL")
            .bind(id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;
    Ok(read)
}

/// Change one of the user's own reads; `None` if there is no such read. The result must be a
/// valid read ([`normalize`]); beyond what the patch says:
/// - a status of `want` or `reading` drops the end date (and `want` the start date) unless the
///   patch sets it, which is then an error;
/// - a `finished` read with no end date gets today's;
/// - a read of month or unknown date stays so until its status or end date changes (then the
///   dates are exact ones again), unless the patch says the precision itself. A read of a month
///   takes a start on any day up to the end of that month. A read of unknown date gets dates
///   only with an end date;
/// - a precision of `month` needs an end date (it is stored as the first of its month), one of
///   `unknown` a `finished` read and no dates in the patch.
///
/// Reopening a finished read while another one is open gives [`Error::Conflict`].
pub async fn update(
    db: &Db,
    user_id: i64,
    id: i64,
    patch: &ReadPatch,
    now: i64,
) -> Result<Option<Read>> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let Some(current) = sqlx::query_as::<_, Read>(
        "SELECT * FROM reads WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(None);
    };
    let status = patch.status.unwrap_or(current.status);
    let dated_anew = status != current.status
        || patch
            .finished_on
            .as_ref()
            .is_some_and(|f| *f != current.finished_on);
    let precision = patch.date_precision.unwrap_or(if dated_anew {
        DatePrecision::Day
    } else {
        current.date_precision
    });
    let start_given = matches!(patch.started_on, Some(Some(_)));
    let end_given = matches!(patch.finished_on, Some(Some(_)));
    if precision == DatePrecision::Unknown {
        if status != ReadStatus::Finished {
            return Err(invalid("Only a finished read can have an unknown date."));
        }
        if start_given || end_given {
            return Err(invalid(
                "A read of unknown date has no dates: give finished_on to date it.",
            ));
        }
    }
    // Leaving "unknown" needs a date: today would be made up.
    if current.date_precision == DatePrecision::Unknown
        && precision != DatePrecision::Unknown
        && status == ReadStatus::Finished
        && !end_given
        && (start_given || patch.date_precision.is_some())
    {
        return Err(invalid("This read has no date: give finished_on."));
    }
    let mut started_on = patch.started_on.clone().unwrap_or(current.started_on);
    let mut finished_on = patch.finished_on.clone().unwrap_or(current.finished_on);
    if patch.status.is_some() {
        if patch.started_on.is_none() && status == ReadStatus::Want {
            started_on = None;
        }
        if patch.finished_on.is_none() && matches!(status, ReadStatus::Want | ReadStatus::Reading) {
            finished_on = None;
        }
    }
    let (started_on, finished_on) = if precision == DatePrecision::Unknown {
        (None, None)
    } else {
        if precision == DatePrecision::Month && finished_on.is_none() {
            return Err(invalid("A read known to the month needs finished_on."));
        }
        normalize_to(
            status,
            started_on.as_deref(),
            finished_on.as_deref(),
            &dates::date_of_unix(now),
            precision,
        )?
    };
    let format_hint = patch.format_hint.unwrap_or(current.format_hint);
    let read = sqlx::query_as(
        "UPDATE reads
         SET status = ?, started_on = ?, finished_on = ?, format_hint = ?, updated_at = ?,
             date_precision = ?
         WHERE id = ? RETURNING *",
    )
    .bind(status.as_str())
    .bind(started_on)
    .bind(finished_on)
    .bind(format_hint.map(ReadFormat::as_str))
    .bind(now)
    .bind(precision.as_str())
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(read))
}

/// Delete one of the user's own reads (it stays as a tombstone for sync). False if there is no
/// such read.
pub async fn delete(db: &Db, user_id: i64, id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE reads SET deleted_at = ?1, updated_at = ?1
         WHERE id = ?2 AND user_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(id)
    .bind(user_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The user's reads of a work, newest first (by [`SORT_DATE`], then id).
pub async fn for_work(db: &Db, user_id: i64, work_id: i64) -> Result<Vec<Read>> {
    let reads = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM reads WHERE user_id = ? AND work_id = ? AND deleted_at IS NULL
         ORDER BY {SORT_DATE} DESC, id DESC"
    )))
    .bind(user_id)
    .bind(work_id)
    .fetch_all(db.pool())
    .await?;
    Ok(reads)
}

/// Every read of the user that changed at or after `since` (unix seconds), tombstones included
/// (`deleted_at` set), oldest change first. For the sync feed.
pub async fn changed_since(db: &Db, access: &Access, since: i64) -> Result<Vec<Read>> {
    let reads = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.* FROM reads r
         WHERE r.user_id = ? AND r.updated_at >= ? AND {}
         ORDER BY r.updated_at, r.id",
        access.kept_row_cond("r")
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(reads)
}

/// Which reads [`list`] returns. Empty fields do not filter.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReadFilter {
    pub status: Option<ReadStatus>,
    /// The year of [`SORT_DATE`]: the year it ended, else started, else was added.
    pub year: Option<i32>,
}

/// A read with the work it is about.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadWithWork {
    pub read: Read,
    pub title: String,
    pub has_cover: bool,
    /// Its files were purged (ADR 0023).
    pub gone: bool,
    /// Genre slugs and language of the book (ADR 0026).
    pub genres: Vec<String>,
    pub language: Option<String>,
    /// All credits, in credit order.
    pub authors: Vec<Contributor>,
    pub series: Option<InSeries>,
    /// The formats of the book, those of its purged files for a gone one.
    pub kinds: Vec<ItemKind>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadPage {
    /// How many reads match in all, not only on this page.
    pub total: i64,
    pub reads: Vec<ReadWithWork>,
}

#[derive(FromRow)]
struct ReadRow {
    #[sqlx(flatten)]
    read: Read,
    title: String,
    has_cover: bool,
    gone: bool,
    genres: String,
    language: Option<String>,
}

/// One page of the user's reads, newest first ([`SORT_DATE`], then id), with their works.
pub async fn list(
    db: &Db,
    access: &Access,
    filter: &ReadFilter,
    limit: i64,
    offset: i64,
) -> Result<ReadPage> {
    let user_id = access.user_id;
    let status = filter.status.map(ReadStatus::as_str);
    let year = filter.year.map(|y| format!("{y:04}"));
    let mut tx = db.pool().begin().await?;
    let sort_date = sort_date_of("r");
    let where_clause = format!(
        "r.user_id = ?1 AND r.deleted_at IS NULL
         AND (?2 IS NULL OR r.status = ?2)
         AND (?3 IS NULL OR substr({sort_date}, 1, 4) = ?3)
         AND {}",
        access.kept_row_cond("r")
    );
    let (total,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM reads r WHERE {where_clause}"
    )))
    .bind(user_id)
    .bind(status)
    .bind(&year)
    .fetch_one(&mut *tx)
    .await?;
    let rows: Vec<ReadRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.*, w.title, {gone} AS gone, w.genres, w.language,
                EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id) AS has_cover
         FROM (SELECT r.* FROM reads r WHERE {where_clause}
               ORDER BY {sort_date} DESC, r.id DESC LIMIT ?4 OFFSET ?5) r
         JOIN works w ON w.id = r.work_id
         ORDER BY {sort_date} DESC, r.id DESC",
        gone = crate::access::gone_sql("w")
    )))
    .bind(user_id)
    .bind(status)
    .bind(&year)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;

    let ids = format!(
        "[{}]",
        rows.iter()
            .map(|r| r.read.work_id.to_string())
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
    let work_ids: Vec<i64> = rows.iter().map(|r| r.read.work_id).collect();
    let shelves = shelves(db, access, &work_ids).await?;
    let reads = rows
        .into_iter()
        .map(|row| ReadWithWork {
            series: shelves
                .get(&row.read.work_id)
                .and_then(|s| s.series.clone()),
            kinds: shelves
                .get(&row.read.work_id)
                .map(|s| s.kinds.clone())
                .unwrap_or_default(),
            authors: by_work.get(&row.read.work_id).cloned().unwrap_or_default(),
            title: row.title,
            has_cover: row.has_cover,
            gone: row.gone,
            genres: crate::works::parse_string_array(&row.genres),
            language: row.language,
            read: row.read,
        })
        .collect();
    Ok(ReadPage { total, reads })
}

/// What a user has said about a work, in the short form the book lists show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks {
    /// The user's own rating in half stars (1 to 10).
    pub rating_half_stars: Option<i64>,
    /// The status of the user's latest read (by [`SORT_DATE`], then id).
    pub read_status: Option<ReadStatus>,
}

/// [`Marks`] of the user for these works. Works the user has not rated or read are left out.
pub async fn marks(db: &Db, user_id: i64, work_ids: &[i64]) -> Result<HashMap<i64, Marks>> {
    let mut found: HashMap<i64, Marks> = HashMap::new();
    if work_ids.is_empty() {
        return Ok(found);
    }
    let ids = format!(
        "[{}]",
        work_ids
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    let ratings: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT work_id, rating_half_stars FROM reviews
         WHERE user_id = ? AND deleted_at IS NULL AND rating_half_stars IS NOT NULL
           AND work_id IN (SELECT value FROM json_each(?))",
    )
    .bind(user_id)
    .bind(&ids)
    .fetch_all(db.pool())
    .await?;
    for (work_id, rating) in ratings {
        found.entry(work_id).or_default().rating_half_stars = Some(rating);
    }
    let statuses: Vec<(i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.work_id, r.status FROM reads r
         WHERE r.user_id = ?1 AND r.deleted_at IS NULL
           AND r.work_id IN (SELECT value FROM json_each(?2))
           AND r.id = (SELECT id FROM reads
                       WHERE user_id = r.user_id AND work_id = r.work_id AND deleted_at IS NULL
                       ORDER BY {SORT_DATE} DESC, id DESC LIMIT 1)"
    )))
    .bind(user_id)
    .bind(&ids)
    .fetch_all(db.pool())
    .await?;
    for (work_id, status) in statuses {
        found.entry(work_id).or_default().read_status =
            Some(status.parse().map_err(|e| Error::Sqlx(decode(e)))?);
    }
    Ok(found)
}
