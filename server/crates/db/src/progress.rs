//! Reading and listening progress (one row per user and item) and listening sessions.
//!
//! Progress belongs to the item, not the work (ADR 0006). The position is the client's: the row
//! with the newer `updated_at` wins ([`put`]), so a device that was offline can upload later
//! without overwriting a newer position from another device. `changed_at` is the server's time
//! of the write and is what sync filters on ([`changed_since`]).
//!
//! Every function takes the `user_id` and only touches that user's rows.

use std::collections::HashMap;

use sqlx::FromRow;

use crate::access::Access;
use crate::series::READING_ORDER;
use crate::works::Contributor;
use crate::{Db, ItemKind, Result};

/// A book counts as "in progress" (the Continue row) from 0% up to, not including, this percent.
/// Clients save 100 when they reach the end.
pub const FINISHED_PERCENT: f64 = 99.0;

/// The Continue row is about what somebody reads now: what was read in the last two weeks (seconds)...
pub const CONTINUE_RECENT_SECS: i64 = 14 * 24 * 60 * 60;
/// ...and at least this many of the latest, so that it is not empty after a holiday.
pub const CONTINUE_ALWAYS: usize = 3;
/// Two formats of a book whose places were saved within this many seconds were used as one.
const TOGETHER_SECS: i64 = 60;

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Progress {
    pub user_id: i64,
    pub item_id: i64,
    /// A JSON document (Readium Locator for books, `{file_id, position_s, total_s}` for audio).
    pub locator_json: String,
    /// 0 to 100 over the whole item.
    pub percent: f64,
    /// Audio only: seconds from the start of the whole audiobook.
    pub position_s: Option<f64>,
    /// The client's time of this position (unix seconds).
    pub updated_at: i64,
    /// When the server stored it (unix seconds).
    pub changed_at: i64,
    pub device_id: Option<i64>,
}

/// What a client sends for [`put`].
#[derive(Debug, Clone)]
pub struct NewProgress {
    pub locator_json: String,
    pub percent: f64,
    pub position_s: Option<f64>,
    pub updated_at: i64,
    pub device_id: Option<i64>,
}

/// The outcome of [`put`].
#[derive(Debug, Clone, PartialEq)]
pub enum PutOutcome {
    /// The position was stored (it was new, or at least as new as the stored one).
    Stored(Progress),
    /// The stored position is newer, or KOReader's is behind it: nothing changed. Holds the stored
    /// row.
    Stale(Progress),
}

/// The progress of `user_id` on `item_id`.
pub async fn get(db: &Db, user_id: i64, item_id: i64) -> Result<Option<Progress>> {
    let row = sqlx::query_as("SELECT * FROM progress WHERE user_id = ? AND item_id = ?")
        .bind(user_id)
        .bind(item_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(row)
}

/// Store a position unless the stored one is newer (`updated_at` strictly greater): then the
/// stored row comes back as [`PutOutcome::Stale`]. An equal `updated_at` is accepted, so a client
/// can save twice within one second. The check and the write are one statement.
///
/// A stored time in the future is of a time when the server's clock was wrong (no caller stores a
/// later time than its own): it does not hold anything back, or the book would stay where it is
/// until that day.
/// `now` is stored in `changed_at`. Fails with a foreign key error if the item does not exist.
pub async fn put(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewProgress,
    now: i64,
) -> Result<PutOutcome> {
    write(db, user_id, item_id, new, None, now).await
}

/// A push of KOReader, for [`put_from_koreader`].
#[derive(Debug, Clone, Copy)]
pub struct KoreaderPush<'a> {
    /// The device's name, as in the `koreader.device` of the locator it writes.
    pub device: &'a str,
    /// The book is somewhere else in KOReader than at its previous push (or this is the first).
    pub moved: bool,
    /// Both places are known in the book: which is further on is told by them, not by the percent.
    pub compared: Option<Compared<'a>>,
}

/// A stored position that was compared, by its place in the book, with the one being pushed.
#[derive(Debug, Clone, Copy)]
pub struct Compared<'a> {
    /// The stored locator the comparison was made with. When the row holds another by the time of
    /// the write, the percent decides.
    pub locator_json: &'a str,
    /// The pushed place is before the stored one.
    pub behind: bool,
}

/// [`put`] for a position KOReader pushed (ADR 0011, amendment "never backwards"). KOReader cannot
/// ask its reader, and it pushes whenever a book is closed: a place that is further on, and that
/// another device or client wrote, stays ([`PutOutcome::Stale`]). A finished book can be read
/// again: there the push counts once the reader has moved in KOReader.
pub async fn put_from_koreader(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewProgress,
    push: KoreaderPush<'_>,
    now: i64,
) -> Result<PutOutcome> {
    write(db, user_id, item_id, new, Some(push), now).await
}

/// The check and the write in one statement, so that no other write comes between them.
async fn write(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewProgress,
    koreader: Option<KoreaderPush<'_>>,
    now: i64,
) -> Result<PutOutcome> {
    let stored: Option<Progress> = sqlx::query_as(
        "INSERT INTO progress
             (user_id, item_id, locator_json, percent, position_s, updated_at, changed_at, device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (user_id, item_id) DO UPDATE SET
             locator_json = excluded.locator_json,
             percent      = excluded.percent,
             position_s   = excluded.position_s,
             updated_at   = excluded.updated_at,
             changed_at   = excluded.changed_at,
             device_id    = excluded.device_id
         WHERE (excluded.updated_at >= progress.updated_at OR progress.updated_at > ?7 + 60)
           AND (?9 IS NULL
                OR CASE WHEN progress.locator_json IS ?12 THEN NOT ?13
                        ELSE progress.percent <= excluded.percent END
                OR json_extract(progress.locator_json, '$.koreader.device') IS ?9
                OR (progress.percent >= ?11 AND ?10))
         RETURNING *",
    )
    .bind(user_id)
    .bind(item_id)
    .bind(&new.locator_json)
    .bind(new.percent)
    .bind(new.position_s)
    .bind(new.updated_at)
    .bind(now)
    .bind(new.device_id)
    .bind(koreader.map(|k| k.device))
    .bind(koreader.is_some_and(|k| k.moved))
    .bind(FINISHED_PERCENT)
    .bind(koreader.and_then(|k| k.compared).map(|c| c.locator_json))
    .bind(koreader.and_then(|k| k.compared).is_some_and(|c| c.behind))
    .fetch_all(db.pool())
    .await?
    .pop();
    if let Some(row) = stored {
        return Ok(PutOutcome::Stored(row));
    }
    // The WHERE clause rejected the update, so the row exists.
    match get(db, user_id, item_id).await? {
        Some(current) => Ok(PutOutcome::Stale(current)),
        // Deleted between the two statements (the item or user went away): treat it as stored
        // nowhere. A retry by the client will hit the foreign key error if the item is gone.
        None => Err(crate::Error::Sqlx(sqlx::Error::RowNotFound)),
    }
}

/// The rows of `user_id` that the server stored at or after `since` (unix seconds, inclusive: a
/// row written in the same second as the client's last sync is sent again, and clients merge by
/// `updated_at`), oldest change first.
pub async fn changed_since(db: &Db, access: &Access, since: i64) -> Result<Vec<Progress>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT p.* FROM progress p JOIN items i ON i.id = p.item_id
         WHERE p.user_id = ? AND p.changed_at >= ? AND {}
         ORDER BY p.changed_at, p.item_id",
        access.kept_item_cond("i")
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// One entry of the Continue row.
#[derive(Debug, Clone, PartialEq)]
pub struct ContinueEntry {
    pub item_id: i64,
    /// 0 for a [`Self::next`] volume.
    pub percent: f64,
    pub position_s: Option<f64>,
    /// When this book was read; for a [`Self::next`] volume, when the one before it was.
    pub updated_at: i64,
    pub work_id: i64,
    pub kind: ItemKind,
    pub item_duration_s: Option<f64>,
    pub title: String,
    pub subtitle: Option<String>,
    pub has_cover: bool,
    /// Everyone credited on the work, in credit order.
    pub authors: Vec<Contributor>,
    /// The user hid the work.
    pub hidden: bool,
    /// The volume before it was finished, and this one is to be begun (also when it was read before).
    pub next: bool,
    /// The other format of the book, when it was used lately too.
    pub other: Option<ContinueOther>,
}

/// The ebook of a book that is listened to, or the audiobook of one that is read.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct ContinueOther {
    pub item_id: i64,
    #[sqlx(try_from = "String")]
    pub kind: ItemKind,
    pub percent: f64,
    pub position_s: Option<f64>,
    pub updated_at: i64,
}

#[derive(FromRow)]
struct ContinueRow {
    item_id: i64,
    percent: f64,
    position_s: Option<f64>,
    updated_at: i64,
    work_id: i64,
    series_id: Option<i64>,
    #[sqlx(try_from = "String")]
    kind: ItemKind,
    item_duration_s: Option<f64>,
    title: String,
    subtitle: Option<String>,
    has_cover: bool,
    hidden: bool,
    /// `finished` or `abandoned`, when that was said of the book after it was last read.
    ended: Option<String>,
    /// Of the volume to go on with: others of the series were read after the place in it.
    passed: bool,
}

/// SQL: what a [`ContinueRow`] needs of the work `w` and its item `i`, without the place.
fn continue_columns(access: &Access) -> String {
    format!(
        "i.id AS item_id, i.work_id, i.kind, i.duration_s AS item_duration_s, w.series_id, w.title, w.subtitle,
         EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id) AS has_cover,
         NOT ({}) AS hidden",
        access.not_hidden_cond("w")
    )
}

/// What `user_id` goes on with, most recently read first: one entry for each series and for each book
/// of none. Of a series it is the volume read last, so that reading it again from the start is
/// followed too; when that one is finished, the volume after it, from its beginning unless they had
/// begun it just before. What was read in the last two weeks
/// before `now` is listed, and always the [`CONTINUE_ALWAYS`] latest.
///
/// Finished is from [`FINISHED_PERCENT`] on, or said so after it was last read; a book that was given
/// up leaves the row. Items whose files are all missing are left out.
pub async fn continue_list(
    db: &Db,
    access: &Access,
    include_hidden: bool,
    limit: i64,
    now: i64,
) -> Result<Vec<ContinueEntry>> {
    let limit = usize::try_from(limit).unwrap_or(0);
    let mut tx = db.pool().begin().await?;
    let hidden = if include_hidden {
        "1".to_owned()
    } else {
        access.shown_cond("w")
    };
    let columns = continue_columns(access);
    let (item, work) = (access.item_cond("i"), access.work_cond("w"));
    let latest: Vec<ContinueRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM (
            SELECT {columns}, p.percent, p.position_s, p.updated_at,
                   (SELECT r.status FROM reads r
                    WHERE r.user_id = ?1 AND r.work_id = w.id AND r.deleted_at IS NULL
                      AND r.status IN ('finished', 'abandoned') AND r.updated_at >= p.updated_at
                      -- The day is the reader's own, an import or a corrected date is of long ago.
                      AND COALESCE(r.finished_on, date(r.updated_at, 'unixepoch'))
                          >= date(p.updated_at, 'unixepoch', '-1 day')
                    ORDER BY r.updated_at DESC LIMIT 1) AS ended, 0 AS passed,
                   ROW_NUMBER() OVER (
                       PARTITION BY w.series_id IS NULL, COALESCE(w.series_id, w.id)
                       ORDER BY p.updated_at DESC, p.item_id) AS nth
            FROM progress p
            JOIN items i ON i.id = p.item_id
            JOIN works w ON w.id = i.work_id
            WHERE p.user_id = ?1 AND p.percent > 0 AND i.missing_since IS NULL
              AND {item} AND {work} AND {hidden})
         WHERE nth = 1 ORDER BY updated_at DESC, item_id",
    )))
    .bind(access.user_id)
    .fetch_all(&mut *tx)
    .await?;

    let since = now - CONTINUE_RECENT_SECS;
    let mut rows: Vec<(ContinueRow, bool, Option<ContinueOther>)> = Vec::new();
    for mut row in latest {
        // The latest come first: from the first one that is too old on, all are.
        if rows.len() >= limit || (row.updated_at < since && rows.len() >= CONTINUE_ALWAYS) {
            break;
        }
        if row.ended.as_deref() == Some("abandoned") {
            continue;
        }
        if row.percent < FINISHED_PERCENT && row.ended.is_none() {
            // The other format: the latest item of the book that is to be read where this one is to
            // be listened to, or the other way round.
            let other: Option<ContinueOther> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT i.id AS item_id, i.kind, p.percent, p.position_s, p.updated_at
                 FROM items i JOIN progress p ON p.item_id = i.id AND p.user_id = ?1
                 WHERE i.work_id = ?2 AND (i.kind = 'audio') <> (?3 = 'audio') AND i.missing_since IS NULL
                   AND p.percent > 0 AND p.percent < ?4 AND p.updated_at >= ?5 AND {item}
                 ORDER BY p.updated_at DESC, i.id LIMIT 1",
            )))
            .bind(access.user_id)
            .bind(row.work_id)
            .bind(row.kind.as_str())
            .bind(FINISHED_PERCENT)
            .bind(since)
            .fetch_optional(&mut *tx)
            .await?;
            rows.push(with_the_page(row, other));
            continue;
        }
        let Some(series) = row.series_id else {
            continue;
        };
        // The volume after it: the same format if it has that.
        let after: Option<(i64,)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT next FROM (
                SELECT w.id, LEAD(w.id) OVER (ORDER BY {READING_ORDER}) AS next
                FROM works w
                WHERE w.series_id = ?1 AND {work}
                  AND (w.id = ?2 OR ({hidden} AND EXISTS (
                       SELECT 1 FROM items i WHERE i.work_id = w.id AND i.missing_since IS NULL AND {item}))))
             WHERE id = ?2 AND next IS NOT NULL",
        )))
        .bind(series)
        .bind(row.work_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((after,)) = after else {
            continue;
        };
        let begun: ContinueRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {columns}, COALESCE(p.percent, 0.0) AS percent, p.position_s, NULL AS ended,
                    EXISTS (SELECT 1 FROM progress q JOIN items j ON j.id = q.item_id
                            JOIN works v ON v.id = j.work_id
                            WHERE q.user_id = ?1 AND v.series_id = ?5 AND v.id NOT IN (?2, ?6)
                              AND q.percent > 0 AND q.updated_at > p.updated_at) AS passed,
                    ?3 AS updated_at
             FROM works w JOIN items i ON i.work_id = w.id
             LEFT JOIN progress p ON p.item_id = i.id AND p.user_id = ?1
             WHERE w.id = ?2 AND i.missing_since IS NULL AND {item}
             ORDER BY i.kind <> ?4, (i.kind = 'audio') <> (?4 = 'audio'), i.id LIMIT 1",
        )))
        .bind(access.user_id)
        .bind(after)
        .bind(row.updated_at)
        .bind(row.kind.as_str())
        .bind(series)
        .bind(row.work_id)
        .fetch_one(&mut *tx)
        .await?;
        row = begun;
        // A place from before the others is of an earlier reading, often at the credits.
        let next = row.percent <= 0.0 || row.percent >= FINISHED_PERCENT || row.passed;
        if next {
            (row.percent, row.position_s) = (0.0, None);
        }
        rows.push((row, next, None));
    }

    let ids = format!(
        "[{}]",
        rows.iter()
            .map(|(r, ..)| r.work_id.to_string())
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
    Ok(rows
        .into_iter()
        .map(|(row, next, other)| ContinueEntry {
            authors: by_work.get(&row.work_id).cloned().unwrap_or_default(),
            item_id: row.item_id,
            percent: row.percent,
            position_s: row.position_s,
            updated_at: row.updated_at,
            work_id: row.work_id,
            kind: row.kind,
            item_duration_s: row.item_duration_s,
            title: row.title,
            subtitle: row.subtitle,
            has_cover: row.has_cover,
            hidden: row.hidden,
            next,
            other,
        })
        .collect())
}

/// "Listen" on an ebook's page saves the place in both formats as it goes, now the one last and now
/// the other: the card is then the page's, which is where it was listened to.
fn with_the_page(
    mut row: ContinueRow,
    other: Option<ContinueOther>,
) -> (ContinueRow, bool, Option<ContinueOther>) {
    let Some(mut other) = other else {
        return (row, false, None);
    };
    if row.kind == ItemKind::Audio && row.updated_at - other.updated_at <= TOGETHER_SECS {
        std::mem::swap(&mut row.item_id, &mut other.item_id);
        std::mem::swap(&mut row.kind, &mut other.kind);
        std::mem::swap(&mut row.percent, &mut other.percent);
        std::mem::swap(&mut row.position_s, &mut other.position_s);
        std::mem::swap(&mut row.updated_at, &mut other.updated_at);
        row.item_duration_s = None;
    }
    (row, false, Some(other))
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct ListeningSession {
    pub id: i64,
    pub user_id: i64,
    pub item_id: i64,
    pub started_at: i64,
    pub seconds: i64,
    pub device_id: Option<i64>,
    pub client_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewListening {
    pub started_at: i64,
    /// 1 to 3600 (the database rejects other values).
    pub seconds: i64,
    pub device_id: Option<i64>,
    /// Chosen by the client for an idempotent retry: a second chunk of the same user with the
    /// same `client_id` is not stored again.
    pub client_id: Option<String>,
}

/// Append a chunk of listening time. Returns the stored row and whether it is new (`false`: the
/// same `client_id` was stored before, and that row is returned).
pub async fn add_listening(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewListening,
) -> Result<(ListeningSession, bool)> {
    let inserted: Option<ListeningSession> = sqlx::query_as(
        "INSERT INTO listening_sessions (user_id, item_id, started_at, seconds, device_id, client_id)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT DO NOTHING
         RETURNING *",
    )
    .bind(user_id)
    .bind(item_id)
    .bind(new.started_at)
    .bind(new.seconds)
    .bind(new.device_id)
    .bind(&new.client_id)
    .fetch_all(db.pool())
    .await?
    .pop();
    if let Some(row) = inserted {
        return Ok((row, true));
    }
    let existing: ListeningSession =
        sqlx::query_as("SELECT * FROM listening_sessions WHERE user_id = ? AND client_id = ?")
            .bind(user_id)
            .bind(&new.client_id)
            .fetch_one(db.pool())
            .await?;
    Ok((existing, false))
}

/// The listening chunks of a user on an item, oldest first.
pub async fn listening_for_item(
    db: &Db,
    user_id: i64,
    item_id: i64,
) -> Result<Vec<ListeningSession>> {
    let rows = sqlx::query_as(
        "SELECT * FROM listening_sessions WHERE user_id = ? AND item_id = ?
         ORDER BY started_at, id",
    )
    .bind(user_id)
    .bind(item_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct ReadingSession {
    pub id: i64,
    pub user_id: i64,
    pub item_id: i64,
    pub started_at: i64,
    pub seconds: i64,
    pub words: Option<i64>,
    pub device_id: Option<i64>,
    pub client_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewReading {
    pub started_at: i64,
    /// 1 to 3600 (the database rejects other values).
    pub seconds: i64,
    /// 0 to 100,000, or not known.
    pub words: Option<i64>,
    pub device_id: Option<i64>,
    /// As [`NewListening::client_id`].
    pub client_id: Option<String>,
}

/// Append a chunk of reading time. Returns the stored row and whether it is new, as
/// [`add_listening`].
pub async fn add_reading(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewReading,
) -> Result<(ReadingSession, bool)> {
    let inserted: Option<ReadingSession> = sqlx::query_as(
        "INSERT INTO reading_sessions
             (user_id, item_id, started_at, seconds, words, device_id, client_id)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT DO NOTHING
         RETURNING *",
    )
    .bind(user_id)
    .bind(item_id)
    .bind(new.started_at)
    .bind(new.seconds)
    .bind(new.words)
    .bind(new.device_id)
    .bind(&new.client_id)
    .fetch_all(db.pool())
    .await?
    .pop();
    if let Some(row) = inserted {
        return Ok((row, true));
    }
    let existing: ReadingSession =
        sqlx::query_as("SELECT * FROM reading_sessions WHERE user_id = ? AND client_id = ?")
            .bind(user_id)
            .bind(&new.client_id)
            .fetch_one(db.pool())
            .await?;
    Ok((existing, false))
}

/// The reading chunks of a user on an item, oldest first.
pub async fn reading_for_item(db: &Db, user_id: i64, item_id: i64) -> Result<Vec<ReadingSession>> {
    let rows = sqlx::query_as(
        "SELECT * FROM reading_sessions WHERE user_id = ? AND item_id = ?
         ORDER BY started_at, id",
    )
    .bind(user_id)
    .bind(item_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
