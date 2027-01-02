//! Chapters fetched for audiobooks whose files have none (ADR 0039): which items are due, and
//! writing the answer. Those of the files stay beside them (`chapters.source`).

use crate::{Db, Result};

/// An audio item to ask about.
#[derive(Debug, Clone)]
pub struct Due {
    pub item_id: i64,
    pub asin: String,
    /// The whole item: the sum of its files.
    pub duration_s: f64,
    /// How many failed attempts were counted for this ASIN and length.
    pub attempts: i64,
    pub title: String,
    /// Paths of the files that are there.
    pub files: Vec<String>,
    /// Titles of the chapters that came from the files.
    pub file_chapters: Vec<String>,
}

/// The sum of an item's files, or NULL when the length of one of them is unknown. `i` is the item.
const ITEM_SECONDS: &str =
    "(SELECT CASE WHEN COUNT(*) = COUNT(f.duration_s) THEN SUM(f.duration_s) END
     FROM item_files f WHERE f.item_id = i.id AND f.missing_since IS NULL)";

/// SQL over `i` (item), `w` (work), `l` (library) and `m` (match): the item may be asked about, if
/// its length is known.
const MAY_ASK: &str = "i.kind = 'audio' AND i.missing_since IS NULL AND l.metadata_lookups = 1
     AND length(w.asin) = 10 AND w.asin NOT GLOB '*[^0-9A-Za-z]*'
     AND ifnull(m.state, '') <> 'no_match'";

/// The items that were not asked about (for this ASIN and length), or whose retry is due at `?1`.
/// The job asks every few minutes, so it is done without going over the files of an item more
/// than once.
fn due_query() -> String {
    format!(
        "WITH asked AS MATERIALIZED (
             SELECT i.id, w.asin, w.title, {ITEM_SECONDS} AS seconds, c.item_id AS looked_up,
                    c.asin AS looked_up_asin, c.duration_s AS looked_up_seconds, c.attempts,
                    c.next_attempt_at
             FROM items i INDEXED BY items_browse
             JOIN works w ON w.id = i.work_id
             JOIN libraries l ON l.id = i.library_id
             LEFT JOIN work_match m ON m.work_id = w.id
             LEFT JOIN chapter_lookups c ON c.item_id = i.id
             WHERE {MAY_ASK})
         SELECT id, asin, seconds,
             CASE WHEN looked_up_asin = asin THEN attempts ELSE 0 END, title
         FROM asked
         WHERE seconds > 0
           AND (looked_up IS NULL OR looked_up_asin <> asin OR abs(looked_up_seconds - seconds) > 1
                OR next_attempt_at <= ?1)
         ORDER BY id LIMIT ?2"
    )
}

/// The retry that comes next. Few lookups wait for one: it starts from those.
fn next_retry_query() -> String {
    format!(
        "SELECT MIN(c.next_attempt_at) FROM chapter_lookups c
         CROSS JOIN items i ON i.id = c.item_id
         JOIN works w ON w.id = i.work_id
         JOIN libraries l ON l.id = i.library_id
         LEFT JOIN work_match m ON m.work_id = w.id
         WHERE c.next_attempt_at IS NOT NULL AND {MAY_ASK} AND {ITEM_SECONDS} > 0"
    )
}

/// Up to `limit` items that were not asked about (for this ASIN and length), or whose retry is due.
pub async fn due(db: &Db, now: i64, limit: i64) -> Result<Vec<Due>> {
    let rows: Vec<(i64, String, f64, i64, String)> =
        sqlx::query_as(sqlx::AssertSqlSafe(due_query()))
            .bind(now)
            .bind(limit)
            .fetch_all(db.pool())
            .await?;
    let mut due = Vec::with_capacity(rows.len());
    for (item_id, asin, duration_s, attempts, title) in rows {
        let files = sqlx::query_scalar(
            "SELECT path FROM item_files WHERE item_id = ? AND missing_since IS NULL",
        )
        .bind(item_id)
        .fetch_all(db.pool())
        .await?;
        let file_chapters = sqlx::query_scalar(
            "SELECT title FROM chapters WHERE item_id = ? AND source = 'file' ORDER BY position",
        )
        .bind(item_id)
        .fetch_all(db.pool())
        .await?;
        due.push(Due {
            item_id,
            asin,
            duration_s,
            attempts,
            title,
            files,
            file_chapters,
        });
    }
    Ok(due)
}

/// When the next failed request becomes due (unix seconds), if one is waiting.
pub async fn next_retry_at(db: &Db) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(next_retry_query()))
        .fetch_one(db.pool())
        .await?)
}

/// What became of one request.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// `(title, start in seconds)`: they replace what was fetched before.
    Chapters(Vec<(String, f64)>),
    /// Nothing to take (unknown ASIN, another length, or the files have names of their own):
    /// what was fetched before goes, and the item is not asked about again.
    Nothing,
    /// The request failed: try again at `retry_at`; what is there stays.
    Failed { retry_at: i64, attempts: i64 },
}

/// Write the answer about `due`, in one transaction. False, writing nothing, when the book has
/// another ASIN by now or the item is gone.
pub async fn record(db: &Db, due: &Due, answer: &Answer, now: i64) -> Result<bool> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let still: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM items i JOIN works w ON w.id = i.work_id
         LEFT JOIN work_match m ON m.work_id = w.id
         WHERE i.id = ? AND w.asin = ? AND ifnull(m.state, '') <> 'no_match'",
    )
    .bind(due.item_id)
    .bind(&due.asin)
    .fetch_optional(&mut *tx)
    .await?;
    if still.is_none() {
        return Ok(false);
    }
    let (attempts, next_attempt_at) = match answer {
        Answer::Failed { retry_at, attempts } => (*attempts, Some(*retry_at)),
        Answer::Chapters(_) | Answer::Nothing => (0, None),
    };
    sqlx::query(
        "INSERT INTO chapter_lookups (item_id, asin, duration_s, attempts, next_attempt_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (item_id) DO UPDATE
         SET asin = ?2, duration_s = ?3, attempts = ?4, next_attempt_at = ?5",
    )
    .bind(due.item_id)
    .bind(&due.asin)
    .bind(due.duration_s)
    .bind(attempts)
    .bind(next_attempt_at)
    .execute(&mut *tx)
    .await?;
    if !matches!(answer, Answer::Failed { .. }) {
        let removed = sqlx::query("DELETE FROM chapters WHERE item_id = ? AND source = 'audnexus'")
            .bind(due.item_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        let chapters: &[(String, f64)] = match answer {
            Answer::Chapters(chapters) => chapters,
            _ => &[],
        };
        for (position, (title, start_s)) in (0_i64..).zip(chapters) {
            sqlx::query(
                "INSERT INTO chapters (item_id, position, title, start_s, source)
                 VALUES (?, ?, ?, ?, 'audnexus')",
            )
            .bind(due.item_id)
            .bind(position)
            .bind(title)
            .bind(start_s)
            .execute(&mut *tx)
            .await?;
        }
        if removed > 0 || !chapters.is_empty() {
            sqlx::query("UPDATE items SET updated_at = ? WHERE id = ?")
                .bind(now)
                .bind(due.item_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(true)
}

/// Bring the chapters that came from the files of an audio item up to date. With `named` (they
/// have names of their own) the fetched ones go; in either case a change lets the item be asked
/// about again. Nothing happens when they are as stored.
pub async fn set_file_chapters(
    db: &Db,
    item_id: i64,
    chapters: &[(String, f64)],
    named: bool,
    now: i64,
) -> Result<()> {
    let stored: Vec<(String, f64)> = sqlx::query_as(
        "SELECT title, start_s FROM chapters
         WHERE item_id = ? AND source = 'file' AND start_s IS NOT NULL ORDER BY position",
    )
    .bind(item_id)
    .fetch_all(db.pool())
    .await?;
    if stored == chapters {
        // Nothing changed; chapters with names still win over fetched ones.
        if named {
            sqlx::query("DELETE FROM chapters WHERE item_id = ? AND source = 'audnexus'")
                .bind(item_id)
                .execute(db.pool())
                .await?;
        }
        return Ok(());
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("DELETE FROM chapters WHERE item_id = ? AND source = 'file'")
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    for (position, (title, start_s)) in (0_i64..).zip(chapters) {
        sqlx::query("INSERT INTO chapters (item_id, position, title, start_s) VALUES (?, ?, ?, ?)")
            .bind(item_id)
            .bind(position)
            .bind(title)
            .bind(start_s)
            .execute(&mut *tx)
            .await?;
    }
    if named {
        sqlx::query("DELETE FROM chapters WHERE item_id = ? AND source = 'audnexus'")
            .bind(item_id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("DELETE FROM chapter_lookups WHERE item_id = ?")
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE items SET updated_at = ? WHERE id = ?")
        .bind(now)
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// The length of each audio item of a work that is there, as the sum of its files; `None` for
/// one with a file of unknown length.
pub async fn audio_seconds(db: &Db, work_id: i64) -> Result<Vec<Option<f64>>> {
    let rows = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {ITEM_SECONDS} FROM items i
         WHERE i.work_id = ? AND i.kind = 'audio' AND i.missing_since IS NULL"
    )))
    .bind(work_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works::plan_tests::{assert_no_scans, plan};

    /// Both are asked every few minutes for as long as the server runs, mostly for nothing.
    #[tokio::test]
    async fn the_job_reads_the_files_of_an_item_once_and_starts_from_what_waits() {
        let db = Db::open_in_memory().await.unwrap();
        let due = plan(&db, &due_query()).await;
        let files = due
            .iter()
            .filter(|s| s.what.contains("item_files") || s.what.starts_with("SEARCH f "))
            .count();
        assert_eq!(files, 1, "{due:?}");
        assert!(
            due.iter()
                .any(|s| s.what.contains("i USING COVERING INDEX items_browse")),
            "{due:?}"
        );
        let retry = plan(&db, &next_retry_query()).await;
        assert_eq!(retry[0].what.split(' ').nth(1), Some("c"), "{retry:?}");
        assert_no_scans(&retry[1..], "the next retry");
    }
}
