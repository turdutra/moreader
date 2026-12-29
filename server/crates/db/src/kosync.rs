//! KOReader sync: reading positions per user and KOReader document hash, and the link from a
//! KOReader document hash to the files of the library.
//!
//! KOReader names a book by a hash of the file (by default the partial MD5, see
//! `api::koreader`). `item_files.koreader_md5` holds that hash for our files, filled in lazily
//! by the `api` crate with [`files_to_hash`] and [`set_file_md5s`].

use sqlx::FromRow;

use crate::{Db, ItemKind, Result};

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Progress {
    pub user_id: i64,
    pub document: String,
    pub progress: String,
    pub percentage: f64,
    pub device: String,
    pub device_id: String,
    pub updated_at: i64,
}

/// Save the position of `document` for a user (replaces the previous one).
pub async fn put_progress(db: &Db, p: &Progress) -> Result<()> {
    sqlx::query(
        "INSERT INTO kosync_progress
             (user_id, document, progress, percentage, device, device_id, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id, document) DO UPDATE SET
             progress = excluded.progress, percentage = excluded.percentage,
             device = excluded.device, device_id = excluded.device_id,
             updated_at = excluded.updated_at",
    )
    .bind(p.user_id)
    .bind(&p.document)
    .bind(&p.progress)
    .bind(p.percentage)
    .bind(&p.device)
    .bind(&p.device_id)
    .bind(p.updated_at)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn get_progress(db: &Db, user_id: i64, document: &str) -> Result<Option<Progress>> {
    let row = sqlx::query_as("SELECT * FROM kosync_progress WHERE user_id = ? AND document = ?")
        .bind(user_id)
        .bind(document)
        .fetch_optional(db.pool())
        .await?;
    Ok(row)
}

/// A KOReader position together with the library file it belongs to, if we know it.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct MappedProgress {
    #[sqlx(flatten)]
    pub progress: Progress,
    pub file_id: Option<i64>,
    pub item_id: Option<i64>,
    pub work_id: Option<i64>,
}

/// All KOReader positions of a user, most recent first, each with the file that has the same
/// KOReader hash (the first one if several files are identical).
pub async fn list_progress(db: &Db, access: &crate::access::Access) -> Result<Vec<MappedProgress>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT k.*, f.id AS file_id, f.item_id AS item_id, i.work_id AS work_id
         FROM kosync_progress k
         LEFT JOIN item_files f ON f.id = (SELECT MIN(f2.id) FROM item_files f2
                                           WHERE f2.koreader_md5 = k.document
                                             AND f2.missing_since IS NULL)
         LEFT JOIN items i ON i.id = f.item_id
         WHERE k.user_id = ? AND (i.id IS NULL OR {})
         ORDER BY k.updated_at DESC, k.document",
        access.item_cond("i")
    )))
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// A file whose KOReader hash is still to be computed.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct FileToHash {
    pub id: i64,
    pub library_id: i64,
    pub path: String,
}

/// Up to `limit` present EPUB and PDF files that have no KOReader hash yet, by id, from the one after
/// `after`. (`''` was stored by older versions for a file that was not there at that moment.)
pub async fn files_to_hash(db: &Db, after: i64, limit: i64) -> Result<Vec<FileToHash>> {
    let rows = sqlx::query_as(
        "SELECT f.id, f.library_id, f.path
         FROM item_files f JOIN items i ON i.id = f.item_id
         WHERE f.id > ? AND (f.koreader_md5 IS NULL OR f.koreader_md5 = '')
           AND f.missing_since IS NULL
           AND i.missing_since IS NULL AND i.kind IN ('epub', 'pdf')
         ORDER BY f.id LIMIT ?",
    )
    .bind(after)
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// Record the KOReader hashes of these files, in one transaction.
pub async fn set_file_md5s(db: &Db, hashes: &[(i64, String)]) -> Result<()> {
    if hashes.is_empty() {
        return Ok(());
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for (file_id, md5) in hashes {
        sqlx::query("UPDATE item_files SET koreader_md5 = ? WHERE id = ?")
            .bind(md5)
            .bind(file_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Record the KOReader hash of one file.
pub async fn set_file_md5(db: &Db, file_id: i64, md5: &str) -> Result<()> {
    set_file_md5s(db, &[(file_id, md5.to_owned())]).await
}

/// The KOReader hash of a file, `None` if not computed (or not a file).
pub async fn file_md5(db: &Db, file_id: i64) -> Result<Option<String>> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT koreader_md5 FROM item_files WHERE id = ?")
            .bind(file_id)
            .fetch_optional(db.pool())
            .await?;
    Ok(row.and_then(|r| r.0))
}

/// The library item a KOReader document hash belongs to.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct DocumentItem {
    pub file_id: i64,
    pub item_id: i64,
    #[sqlx(try_from = "String")]
    pub kind: ItemKind,
}

/// The present file (and its item) whose KOReader hash is `document`; the first one if several
/// files are identical. `None` if no file has this hash (or its hash is not computed yet).
///
/// Only a file the viewer may see counts: a document that belongs to a forbidden item is treated
/// as unknown.
pub async fn item_for_document(
    db: &Db,
    access: &crate::access::Access,
    document: &str,
) -> Result<Option<DocumentItem>> {
    let row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.id AS file_id, f.item_id AS item_id, i.kind AS kind
         FROM item_files f JOIN items i ON i.id = f.item_id
         WHERE f.koreader_md5 = ? AND f.missing_since IS NULL AND i.missing_since IS NULL AND {}
         ORDER BY f.id LIMIT 1",
        access.item_cond("i")
    )))
    .bind(document)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}
