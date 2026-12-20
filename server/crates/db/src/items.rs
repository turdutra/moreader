//! Items (a work in one format) and their files. Files are recognised by fingerprint, not by
//! path (ADR 0004), and a file that disappears is marked missing instead of being deleted.

use sqlx::FromRow;

use crate::{Db, ItemKind, Result};

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Item {
    pub id: i64,
    pub work_id: i64,
    #[sqlx(try_from = "String")]
    pub kind: ItemKind,
    /// The file, or the folder of an audiobook, where the item was found.
    pub root_path: String,
    pub duration_s: Option<f64>,
    pub pages: Option<i64>,
    pub added_at: i64,
    pub missing_since: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct ItemFile {
    pub id: i64,
    pub item_id: i64,
    pub path: String,
    pub fingerprint: String,
    pub size: i64,
    pub track_no: Option<i64>,
    pub duration_s: Option<f64>,
    pub missing_since: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewItem {
    pub work_id: i64,
    pub kind: ItemKind,
    pub root_path: String,
    pub duration_s: Option<f64>,
    pub pages: Option<i64>,
    pub files: Vec<NewItemFile>,
}

#[derive(Debug, Clone)]
pub struct NewItemFile {
    pub path: String,
    pub fingerprint: String,
    pub size: i64,
    pub track_no: Option<i64>,
    pub duration_s: Option<f64>,
}

/// Insert an item and its files in one transaction; returns the item id.
/// A file path that is already stored gives [`crate::Error::Conflict`] and nothing is inserted.
pub async fn insert(db: &Db, new: &NewItem) -> Result<i64> {
    let mut tx = db.pool().begin().await?;
    let (item_id,): (i64,) = sqlx::query_as(
        "INSERT INTO items (work_id, kind, root_path, duration_s, pages)
         VALUES (?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(new.work_id)
    .bind(new.kind.as_str())
    .bind(&new.root_path)
    .bind(new.duration_s)
    .bind(new.pages)
    .fetch_one(&mut *tx)
    .await?;
    for file in &new.files {
        sqlx::query(
            "INSERT INTO item_files (item_id, path, fingerprint, size, track_no, duration_s)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(item_id)
        .bind(&file.path)
        .bind(&file.fingerprint)
        .bind(file.size)
        .bind(file.track_no)
        .bind(file.duration_s)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(item_id)
}

pub async fn get(db: &Db, id: i64) -> Result<Option<Item>> {
    let item = sqlx::query_as("SELECT * FROM items WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(item)
}

/// The items of a work, oldest first.
pub async fn for_work(db: &Db, work_id: i64) -> Result<Vec<Item>> {
    let items = sqlx::query_as("SELECT * FROM items WHERE work_id = ? ORDER BY id")
        .bind(work_id)
        .fetch_all(db.pool())
        .await?;
    Ok(items)
}

/// The files of an item in play order (track number, then path).
pub async fn files(db: &Db, item_id: i64) -> Result<Vec<ItemFile>> {
    let files = sqlx::query_as(
        "SELECT * FROM item_files WHERE item_id = ? ORDER BY track_no IS NULL, track_no, path",
    )
    .bind(item_id)
    .fetch_all(db.pool())
    .await?;
    Ok(files)
}

/// The file stored at exactly this path (missing files included).
pub async fn find_file_by_path(db: &Db, path: &str) -> Result<Option<ItemFile>> {
    let file = sqlx::query_as("SELECT * FROM item_files WHERE path = ?")
        .bind(path)
        .fetch_optional(db.pool())
        .await?;
    Ok(file)
}

/// All files with this fingerprint (missing files included): how the scanner finds a moved or
/// renamed file, or a duplicate.
pub async fn find_files_by_fingerprint(db: &Db, fingerprint: &str) -> Result<Vec<ItemFile>> {
    let files = sqlx::query_as("SELECT * FROM item_files WHERE fingerprint = ? ORDER BY id")
        .bind(fingerprint)
        .fetch_all(db.pool())
        .await?;
    Ok(files)
}

/// Mark one file missing since `now`. Keeps the earlier time if it was already missing.
/// Returns false if there is no such file.
pub async fn mark_file_missing(db: &Db, file_id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE item_files SET missing_since = COALESCE(missing_since, ?) WHERE id = ?",
    )
    .bind(now)
    .bind(file_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The file is back (found again, possibly at a new path): clear its missing mark.
/// Returns false if there is no such file.
pub async fn clear_file_missing(db: &Db, file_id: i64) -> Result<bool> {
    let done = sqlx::query("UPDATE item_files SET missing_since = NULL WHERE id = ?")
        .bind(file_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Mark an item and all its files missing since `now` (earlier marks are kept).
/// Returns false if there is no such item.
pub async fn mark_item_missing(db: &Db, item_id: i64, now: i64) -> Result<bool> {
    let mut tx = db.pool().begin().await?;
    let done =
        sqlx::query("UPDATE items SET missing_since = COALESCE(missing_since, ?) WHERE id = ?")
            .bind(now)
            .bind(item_id)
            .execute(&mut *tx)
            .await?;
    sqlx::query(
        "UPDATE item_files SET missing_since = COALESCE(missing_since, ?) WHERE item_id = ?",
    )
    .bind(now)
    .bind(item_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done.rows_affected() > 0)
}

/// Clear the missing mark of an item and all its files. Returns false if there is no such item.
pub async fn clear_item_missing(db: &Db, item_id: i64) -> Result<bool> {
    let mut tx = db.pool().begin().await?;
    let done = sqlx::query("UPDATE items SET missing_since = NULL WHERE id = ?")
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE item_files SET missing_since = NULL WHERE item_id = ?")
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done.rows_affected() > 0)
}
