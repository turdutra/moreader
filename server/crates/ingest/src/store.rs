//! The few queries the ingest step needs that the `db` repositories do not have (bulk reads of a
//! library, the covers table, identifiers on works). Raw runtime queries through `Db::pool`, like
//! the `db` crate itself (ADR 0008); they are covered by the tests of this crate. They could move
//! into `db` unchanged.

use db::items::NewItemFile;
use db::{Db, Result};
use sqlx::FromRow;

/// One row of `item_files` with what the ingest step needs to know about its item.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct FileRow {
    pub id: i64,
    pub item_id: i64,
    pub path: String,
    pub fingerprint: String,
    pub missing_since: Option<i64>,
    pub item_root_path: String,
    pub item_missing_since: Option<i64>,
}

/// Every file of a library, missing ones included, oldest first.
pub(crate) async fn library_files(db: &Db, library_id: i64) -> Result<Vec<FileRow>> {
    let rows = sqlx::query_as(
        "SELECT f.id, f.item_id, f.path, f.fingerprint, f.missing_since,
                i.root_path AS item_root_path, i.missing_since AS item_missing_since
         FROM item_files f JOIN items i ON i.id = f.item_id
         WHERE f.library_id = ? ORDER BY f.id",
    )
    .bind(library_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// Number of files of the item that are not missing.
pub(crate) async fn live_file_count(db: &Db, item_id: i64) -> Result<i64> {
    let (n,) = sqlx::query_as(
        "SELECT COUNT(*) FROM item_files WHERE item_id = ? AND missing_since IS NULL",
    )
    .bind(item_id)
    .fetch_one(db.pool())
    .await?;
    Ok(n)
}

/// Clear only the missing mark of the item itself (its files keep theirs: some may still be
/// missing). Does nothing, and does not touch `updated_at`, if the mark is not set.
pub(crate) async fn clear_item_missing_mark(db: &Db, item_id: i64, now: i64) -> Result<()> {
    sqlx::query(
        "UPDATE items SET missing_since = NULL, updated_at = ?
         WHERE id = ? AND missing_since IS NOT NULL",
    )
    .bind(now)
    .bind(item_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Add files to an existing item (a track that appeared in an audiobook folder).
pub(crate) async fn add_files(
    db: &Db,
    item_id: i64,
    library_id: i64,
    files: &[NewItemFile],
    now: i64,
) -> Result<()> {
    let mut tx = db.pool().begin().await?;
    for file in files {
        sqlx::query(
            "INSERT INTO item_files
                 (item_id, library_id, path, fingerprint, size, track_no, duration_s, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(item_id)
        .bind(library_id)
        .bind(&file.path)
        .bind(&file.fingerprint)
        .bind(file.size)
        .bind(file.track_no)
        .bind(file.duration_s)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE items SET updated_at = ? WHERE id = ?")
        .bind(now)
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// A file whose content changed in place (same path, new fingerprint): keep the row and so the
/// item, record the new content.
pub(crate) async fn update_file_content(
    db: &Db,
    file_id: i64,
    file: &NewItemFile,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE item_files
         SET fingerprint = ?, size = ?, track_no = ?, duration_s = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(&file.fingerprint)
    .bind(file.size)
    .bind(file.track_no)
    .bind(file.duration_s)
    .bind(now)
    .bind(file_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// A work found by ISBN or ASIN.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct WorkIds {
    pub id: i64,
}

/// The oldest work with this ISBN or this ASIN.
pub(crate) async fn find_work_by_identifiers(
    db: &Db,
    isbn: Option<&str>,
    asin: Option<&str>,
) -> Result<Option<WorkIds>> {
    let work = sqlx::query_as(
        "SELECT id FROM works
         WHERE (?1 IS NOT NULL AND isbn = ?1) OR (?2 IS NOT NULL AND asin = ?2)
         ORDER BY id LIMIT 1",
    )
    .bind(isbn)
    .bind(asin)
    .fetch_optional(db.pool())
    .await?;
    Ok(work)
}

/// Give a work the identifiers it lacks (the audiobook brings the ASIN the ebook did not have).
/// Never replaces an identifier. Does nothing, and leaves `updated_at` alone, when there is
/// nothing to add.
pub(crate) async fn fill_work_identifiers(
    db: &Db,
    work_id: i64,
    isbn: Option<&str>,
    asin: Option<&str>,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE works
         SET isbn = COALESCE(isbn, ?1), asin = COALESCE(asin, ?2), updated_at = ?3
         WHERE id = ?4 AND ((isbn IS NULL AND ?1 IS NOT NULL) OR (asin IS NULL AND ?2 IS NOT NULL))",
    )
    .bind(isbn)
    .bind(asin)
    .bind(now)
    .bind(work_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub(crate) async fn has_cover(db: &Db, work_id: i64) -> Result<bool> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM covers WHERE work_id = ?")
        .bind(work_id)
        .fetch_one(db.pool())
        .await?;
    Ok(n > 0)
}

/// Record a stored cover. An existing row for the work is kept.
pub(crate) async fn insert_cover(
    db: &Db,
    work_id: i64,
    path: &str,
    source: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO covers (work_id, path, source, width, height) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (work_id) DO NOTHING",
    )
    .bind(work_id)
    .bind(path)
    .bind(source)
    .bind(width.map(i64::from))
    .bind(height.map(i64::from))
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Audiobook chapters of a new item, in order.
pub(crate) async fn insert_chapters(
    db: &Db,
    item_id: i64,
    chapters: &[(String, f64)],
) -> Result<()> {
    if chapters.is_empty() {
        return Ok(());
    }
    let mut tx = db.pool().begin().await?;
    for (position, (title, start_s)) in (0_i64..).zip(chapters) {
        sqlx::query("INSERT INTO chapters (item_id, position, title, start_s) VALUES (?, ?, ?, ?)")
            .bind(item_id)
            .bind(position)
            .bind(title)
            .bind(start_s)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Delete the items that have been missing since before `cutoff` (and have no file that is not
/// missing), with their files and chapters, then the works that are left without items (their
/// credits and cover rows go with them). Returns `(items, works)` deleted.
pub(crate) async fn purge_missing_items(db: &Db, cutoff: i64) -> Result<(u64, u64)> {
    let mut tx = db.pool().begin().await?;
    let work_ids: Vec<(i64,)> = sqlx::query_as(
        "SELECT DISTINCT work_id FROM items
         WHERE missing_since IS NOT NULL AND missing_since < ?1
           AND NOT EXISTS (SELECT 1 FROM item_files f
                           WHERE f.item_id = items.id AND f.missing_since IS NULL)",
    )
    .bind(cutoff)
    .fetch_all(&mut *tx)
    .await?;
    let items = sqlx::query(
        "DELETE FROM items
         WHERE missing_since IS NOT NULL AND missing_since < ?1
           AND NOT EXISTS (SELECT 1 FROM item_files f
                           WHERE f.item_id = items.id AND f.missing_since IS NULL)",
    )
    .bind(cutoff)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let ids = format!(
        "[{}]",
        work_ids
            .iter()
            .map(|(id,)| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let works = sqlx::query(
        "DELETE FROM works
         WHERE id IN (SELECT value FROM json_each(?))
           AND NOT EXISTS (SELECT 1 FROM items WHERE items.work_id = works.id)",
    )
    .bind(ids)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok((items, works))
}
