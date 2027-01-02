//! Repeated pages in comics (ADR 0039 slice 13, migration 0033): the noted checksums and what was
//! decided to hide. What makes a group is in `domain::repeated`.

use std::collections::{BTreeSet, HashSet};

use domain::repeated::{Content, Seen};

use crate::access::Access;
use crate::{Db, Result};

fn content(crc32: i64, size: i64) -> Option<Content> {
    Some(Content {
        crc32: u32::try_from(crc32).ok()?,
        size: u64::try_from(size).ok()?,
    })
}

fn signed(size: u64) -> i64 {
    i64::try_from(size).unwrap_or(i64::MAX)
}

/// A list of ids as `json_each` takes it.
fn json_ids(ids: &[i64]) -> String {
    let list: Vec<String> = ids.iter().map(i64::to_string).collect();
    format!("[{}]", list.join(","))
}

// --- the noted pages -----------------------------------------------------------------------------

/// The live comic items after `after` whose marks are not those of their file, with that file. Not
/// the files that scans leave closed because they stopped the server or never ended (ADR 0017).
pub async fn unread(db: &Db, after: i64, limit: i64) -> Result<Vec<(i64, i64)>> {
    Ok(sqlx::query_as(
        "SELECT i.id, f.id FROM items i
         JOIN item_files f ON f.item_id = i.id AND f.missing_since IS NULL
         LEFT JOIN page_mark_reads r ON r.item_id = i.id
         WHERE i.id > ? AND i.kind = 'comic' AND i.trashed_at IS NULL
           AND r.fingerprint IS NOT f.fingerprint
           AND NOT EXISTS (SELECT 1 FROM scan_quarantine q WHERE q.library_id = f.library_id
                           AND q.path = CAST(f.path AS BLOB))
         GROUP BY i.id ORDER BY i.id LIMIT ?",
    )
    .bind(after)
    .bind(limit)
    .fetch_all(db.pool())
    .await?)
}

/// Whether the marks of `item_id` were made from the file with `fingerprint`.
pub async fn is_read(db: &Db, item_id: i64, fingerprint: &str) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM page_mark_reads WHERE item_id = ? AND fingerprint = ?)",
    )
    .bind(item_id)
    .bind(fingerprint)
    .fetch_one(db.pool())
    .await?)
}

/// Replace the marks of `item_id`, made from the file with `fingerprint`.
pub async fn store(
    db: &Db,
    item_id: i64,
    fingerprint: &str,
    marks: &[(u32, Content)],
) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    // The item may have been deleted since it was asked for.
    let kept = sqlx::query(
        "INSERT INTO page_mark_reads (item_id, fingerprint)
         SELECT id, ?2 FROM items WHERE id = ?1
         ON CONFLICT (item_id) DO UPDATE SET fingerprint = excluded.fingerprint",
    )
    .bind(item_id)
    .bind(fingerprint)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query("DELETE FROM page_marks WHERE item_id = ?")
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    if kept > 0 {
        for (index, content) in marks {
            sqlx::query(
                "INSERT INTO page_marks (item_id, page_index, crc32, size) VALUES (?, ?, ?, ?)",
            )
            .bind(item_id)
            .bind(index)
            .bind(content.crc32)
            .bind(signed(content.size))
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

// --- what is hidden ------------------------------------------------------------------------------

/// What is hidden in one comic.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hidden {
    pub contents: HashSet<Content>,
    /// Pages of this very file that have no checksum.
    pub pages: HashSet<u32>,
}

impl Hidden {
    /// Whether page `index` with `content` is skipped. A cover never is.
    pub fn is(&self, index: u32, content: Option<Content>) -> bool {
        index != 0
            && (self.pages.contains(&index) || content.is_some_and(|c| self.contents.contains(&c)))
    }
}

/// What applies to the comic `item_id`, whose file has `fingerprint`.
pub async fn hidden_in(db: &Db, item_id: i64, fingerprint: &str) -> Result<Hidden> {
    let rows: Vec<(Option<i64>, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT h.crc32, h.size, NULL FROM hidden_pages h
           JOIN items i ON i.id = ?1 JOIN works w ON w.id = i.work_id
           WHERE h.series_id = w.series_id
         UNION ALL
         SELECT h.crc32, h.size, NULL FROM hidden_pages h
           JOIN items i ON i.id = ?1 WHERE h.work_id = i.work_id
         UNION ALL
         SELECT NULL, NULL, only_index FROM hidden_pages
           WHERE only_item_id = ?1 AND only_fingerprint = ?2",
    )
    .bind(item_id)
    .bind(fingerprint)
    .fetch_all(db.pool())
    .await?;
    let mut hidden = Hidden::default();
    for (crc32, size, index) in rows {
        if let Some(index) = index {
            hidden.pages.extend(u32::try_from(index).ok());
        } else if let (Some(crc32), Some(size)) = (crc32, size) {
            hidden.contents.extend(content(crc32, size));
        }
    }
    Ok(hidden)
}

pub async fn revision(db: &Db) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT revision FROM hidden_pages_revision WHERE id = 1")
            .fetch_one(db.pool())
            .await?,
    )
}

/// The series of the book of an item (else the book itself): where a picture is hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub series_id: Option<i64>,
    pub work_id: i64,
}

pub async fn scope_of(db: &Db, item_id: i64) -> Result<Option<Scope>> {
    let row: Option<(Option<i64>, i64)> = sqlx::query_as(
        "SELECT w.series_id, w.id FROM items i JOIN works w ON w.id = i.work_id WHERE i.id = ?",
    )
    .bind(item_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row.map(|(series_id, work_id)| Scope { series_id, work_id }))
}

/// A page to hide or show.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub item_id: i64,
    pub index: u32,
    /// `None`: the archive has no checksum for it; only this page of this file is meant.
    pub content: Option<Content>,
    pub fingerprint: &'a str,
}

/// Hide `target`. Doing it again changes nothing.
pub async fn hide(db: &Db, target: Target<'_>, scope: Scope, user_id: i64, now: i64) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let done = match target.content {
        Some(content) => {
            let (series_id, work_id) = match scope.series_id {
                Some(series) => (Some(series), None),
                None => (None, Some(scope.work_id)),
            };
            sqlx::query(
                "INSERT OR IGNORE INTO hidden_pages
                     (series_id, work_id, crc32, size, sample_item_id, sample_index, hidden_by,
                      hidden_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(series_id)
            .bind(work_id)
            .bind(content.crc32)
            .bind(signed(content.size))
            .bind(target.item_id)
            .bind(target.index)
            .bind(user_id)
            .bind(now)
            .execute(&mut *tx)
            .await?
        }
        None => {
            sqlx::query(
                "INSERT OR REPLACE INTO hidden_pages
                     (only_item_id, only_index, only_fingerprint, sample_item_id, sample_index,
                      hidden_by, hidden_at)
                 VALUES (?1, ?2, ?3, ?1, ?2, ?4, ?5)",
            )
            .bind(target.item_id)
            .bind(target.index)
            .bind(target.fingerprint)
            .bind(user_id)
            .bind(now)
            .execute(&mut *tx)
            .await?
        }
    };
    if done.rows_affected() > 0 {
        bump(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Show `target` again: whatever hid it in its book.
pub async fn show(db: &Db, target: Target<'_>, scope: Scope) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let done = sqlx::query(
        "DELETE FROM hidden_pages WHERE (only_item_id = ?1 AND only_index = ?2)
            OR (crc32 = ?3 AND size = ?4 AND (series_id = ?5 OR work_id = ?6))",
    )
    .bind(target.item_id)
    .bind(target.index)
    .bind(target.content.map(|c| c.crc32))
    .bind(target.content.map(|c| signed(c.size)))
    .bind(scope.series_id)
    .bind(scope.work_id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() > 0 {
        bump(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Another number than any before. Not only one more: a database that was restored from an older copy
/// (ADR 0038) would count up to a number that phones know already, and they compare it with theirs.
pub(crate) async fn bump(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> Result<()> {
    sqlx::query(
        "UPDATE hidden_pages_revision SET revision = MAX(revision + 1, unixepoch()) WHERE id = 1",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

// --- a series ------------------------------------------------------------------------------------

/// A comic of a series that the viewer may see.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Comic {
    pub item_id: i64,
    pub work_id: i64,
    /// The title of its book.
    pub label: String,
}

/// The comics the viewer may see, of a series or of one book, in reading order.
pub async fn comics(db: &Db, access: &Access, scope: Scope) -> Result<Vec<Comic>> {
    let (column, id) = match scope.series_id {
        Some(series) => ("w.series_id", series),
        None => ("w.id", scope.work_id),
    };
    let sql = format!(
        "SELECT i.id AS item_id, w.id AS work_id, w.title AS label FROM works w
         JOIN items i ON i.work_id = w.id
         WHERE {column} = ? AND i.kind = 'comic' AND {} AND {}
         ORDER BY w.volume_number IS NULL, w.volume_number, w.chapter_number, w.title, i.id",
        access.work_cond("w"),
        access.item_cond("i"),
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(db.pool())
        .await?)
}

/// The noted pages of `items`.
pub async fn seen(db: &Db, items: &[i64]) -> Result<Vec<Seen>> {
    let rows: Vec<(i64, u32, i64, i64)> = sqlx::query_as(
        "SELECT item_id, page_index, crc32, size FROM page_marks
         WHERE item_id IN (SELECT value FROM json_each(?))",
    )
    .bind(json_ids(items))
    .fetch_all(db.pool())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(item_id, index, crc32, size)| {
            Some(Seen {
                item_id,
                index,
                content: content(crc32, size)?,
            })
        })
        .collect())
}

/// One decision of a series (or a book without one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub content: Option<Content>,
    /// It is for the whole series, not one book or page of it.
    pub series_wide: bool,
    pub sample_item_id: Option<i64>,
    pub sample_index: u32,
}

/// `crc32`, `size`, whether it is series-wide, and the sample.
type DecisionRow = (Option<i64>, Option<i64>, bool, Option<i64>, u32);

/// The decisions that apply to the comics of `scope`: the picture ones of the series or book, and
/// the single pages among `items`.
pub async fn decisions(db: &Db, scope: Scope, items: &[i64]) -> Result<Vec<Decision>> {
    let rows: Vec<DecisionRow> = sqlx::query_as(
        "SELECT crc32, size, series_id IS NOT NULL OR (?1 IS NULL AND work_id IS ?2),
             sample_item_id, sample_index FROM hidden_pages
         WHERE series_id = ?1
            OR work_id IN (SELECT work_id FROM items
                           WHERE id IN (SELECT value FROM json_each(?3))
                              OR (?1 IS NULL AND work_id = ?2))
            OR only_item_id IN (SELECT value FROM json_each(?3))
         ORDER BY hidden_at, id",
    )
    .bind(scope.series_id)
    .bind(scope.work_id)
    .bind(json_ids(items))
    .fetch_all(db.pool())
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(crc32, size, series_wide, sample_item_id, sample_index)| Decision {
                content: crc32.zip(size).and_then(|(c, s)| content(c, s)),
                series_wide,
                sample_item_id,
                sample_index,
            },
        )
        .collect())
}

/// The pictures among `contents` that are hidden in some other series or book than `scope`.
pub async fn hidden_elsewhere(db: &Db, scope: Scope, seen: &[Seen]) -> Result<BTreeSet<Content>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT DISTINCT crc32, size FROM hidden_pages
         WHERE crc32 IS NOT NULL AND series_id IS NOT ?1",
    )
    .bind(scope.series_id)
    .fetch_all(db.pool())
    .await?;
    let here: HashSet<Content> = seen.iter().map(|s| s.content).collect();
    Ok(rows
        .into_iter()
        .filter_map(|(crc32, size)| content(crc32, size))
        .filter(|c| here.contains(c))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What clients compare or keep by a number is never given an old one, also not by a database that
    /// was restored from before the number (ADR 0038).
    #[tokio::test]
    async fn numbers_that_clients_keep_are_not_given_again_after_a_restore() {
        let db = Db::open_in_memory().await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'a', 'x', 'user')",
        )
        .execute(db.pool())
        .await
        .unwrap();
        let font = async |now| {
            let added = crate::fonts::insert(&db, 1, "A", "ttf", 1, "", now).await;
            added.unwrap().unwrap().id
        };
        let (first, second) = (font(1000).await, font(1000).await);
        assert_eq!((first, second), (1000, 1001));
        let revise = async || {
            let mut tx = db.pool().begin().await.unwrap();
            bump(&mut tx).await.unwrap();
            tx.commit().await.unwrap();
            revision(&db).await.unwrap()
        };
        let before = revise().await;
        assert!(revise().await > before);

        for sql in [
            "DELETE FROM user_fonts",
            "UPDATE sqlite_sequence SET seq = 3 WHERE name = 'user_fonts'",
            "UPDATE hidden_pages_revision SET revision = 3",
        ] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        assert!(font(1002).await > second);
        assert!(revise().await >= before);
    }
}
