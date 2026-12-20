//! Items (a work in one format) and their files. Files are recognised by fingerprint, not by
//! path (ADR 0004), and a file that disappears is marked missing instead of being deleted.
//!
//! Paths are relative to the root of the item's [`crate::libraries::Library`] (no leading `/`;
//! the database rejects one). A path is unique among the files of a library that are *not*
//! missing: a missing file keeps its row, and its old path may be taken by a new file.
//!
//! Every function that changes an item or a file stores `now` in its `updated_at`.

use sqlx::FromRow;

use crate::{Db, ItemKind, Result};

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Item {
    pub id: i64,
    pub library_id: i64,
    pub work_id: i64,
    #[sqlx(try_from = "String")]
    pub kind: ItemKind,
    /// The file, or the folder of an audiobook, where the item was found. Relative to the
    /// library root.
    pub root_path: String,
    pub duration_s: Option<f64>,
    pub pages: Option<i64>,
    pub added_at: i64,
    pub missing_since: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct ItemFile {
    pub id: i64,
    pub item_id: i64,
    /// Always the library of the item.
    pub library_id: i64,
    /// Relative to the library root.
    pub path: String,
    pub fingerprint: String,
    pub size: i64,
    pub track_no: Option<i64>,
    pub duration_s: Option<f64>,
    pub missing_since: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct NewItem {
    pub library_id: i64,
    pub work_id: i64,
    pub kind: ItemKind,
    /// Relative to the library root.
    pub root_path: String,
    pub duration_s: Option<f64>,
    pub pages: Option<i64>,
    pub files: Vec<NewItemFile>,
}

#[derive(Debug, Clone)]
pub struct NewItemFile {
    /// Relative to the library root of the item.
    pub path: String,
    pub fingerprint: String,
    pub size: i64,
    pub track_no: Option<i64>,
    pub duration_s: Option<f64>,
}

/// One entry of [`relocate_files`]: the file `file_id` is now at `path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMove {
    pub file_id: i64,
    /// Relative to the library root.
    pub path: String,
}

/// Insert an item and its files in one transaction; returns the item id.
/// A path that a file of the same library that is not missing already has gives
/// [`crate::Error::Conflict`] and nothing is inserted. The paths of missing files are free.
pub async fn insert(db: &Db, new: &NewItem) -> Result<i64> {
    let mut tx = db.pool().begin().await?;
    let (item_id,): (i64,) = sqlx::query_as(
        "INSERT INTO items (library_id, work_id, kind, root_path, duration_s, pages)
         VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(new.library_id)
    .bind(new.work_id)
    .bind(new.kind.as_str())
    .bind(&new.root_path)
    .bind(new.duration_s)
    .bind(new.pages)
    .fetch_one(&mut *tx)
    .await?;
    for file in &new.files {
        sqlx::query(
            "INSERT INTO item_files (item_id, library_id, path, fingerprint, size, track_no, duration_s)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(item_id)
        .bind(new.library_id)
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

/// The file that is at this path of the library now: a file that is not missing. (Missing files
/// keep their old path, but it no longer identifies them; look them up with
/// [`find_files_by_fingerprint`].)
pub async fn find_file_by_path(db: &Db, library_id: i64, path: &str) -> Result<Option<ItemFile>> {
    let file = sqlx::query_as(
        "SELECT * FROM item_files WHERE library_id = ? AND path = ? AND missing_since IS NULL",
    )
    .bind(library_id)
    .bind(path)
    .fetch_optional(db.pool())
    .await?;
    Ok(file)
}

/// All files with this fingerprint, in any library (missing files included): how the scanner
/// finds a moved or renamed file, or a duplicate.
pub async fn find_files_by_fingerprint(db: &Db, fingerprint: &str) -> Result<Vec<ItemFile>> {
    let files = sqlx::query_as("SELECT * FROM item_files WHERE fingerprint = ? ORDER BY id")
        .bind(fingerprint)
        .fetch_all(db.pool())
        .await?;
    Ok(files)
}

/// Mark one file missing since `now`. Keeps the earlier time if it was already missing (and then
/// changes nothing). Returns false if there is no such file.
pub async fn mark_file_missing(db: &Db, file_id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE item_files
         SET updated_at = CASE WHEN missing_since IS NULL THEN ?1 ELSE updated_at END,
             missing_since = COALESCE(missing_since, ?1)
         WHERE id = ?2",
    )
    .bind(now)
    .bind(file_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The file is back (found again): clear its missing mark. Returns false if there is no such
/// file. If a file that is not missing has taken its path meanwhile, this gives
/// [`crate::Error::Conflict`]: use [`relocate_file`] to give it a new path instead.
pub async fn clear_file_missing(db: &Db, file_id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE item_files
         SET updated_at = CASE WHEN missing_since IS NULL THEN updated_at ELSE ?1 END,
             missing_since = NULL
         WHERE id = ?2",
    )
    .bind(now)
    .bind(file_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Give files new paths and clear their missing marks, all in one transaction: this is what the
/// scanner does when it finds moved or renamed files (recognised by fingerprint). Moves may
/// reuse each other's paths, so two files can swap names. Returns how many files were updated
/// (ids that do not exist are skipped).
///
/// If a new path is taken by a file that is not part of this call and is not missing, the result
/// is [`crate::Error::Conflict`] and nothing changes. The files stay in their library and item;
/// when a whole folder moved, also call [`set_root_path`].
pub async fn relocate_files(db: &Db, moves: &[FileMove], now: i64) -> Result<u64> {
    let mut tx = db.pool().begin().await?;
    // The unique index only covers files that are not missing. So: take every moving file out of
    // it (the sentinel 0), set all the new paths (nothing can collide while they are out), then
    // put them back one by one, which is where a real clash is detected.
    for m in moves {
        sqlx::query(
            "UPDATE item_files SET missing_since = COALESCE(missing_since, 0) WHERE id = ?",
        )
        .bind(m.file_id)
        .execute(&mut *tx)
        .await?;
    }
    let mut updated = 0;
    for m in moves {
        let done = sqlx::query("UPDATE item_files SET path = ?, updated_at = ? WHERE id = ?")
            .bind(&m.path)
            .bind(now)
            .bind(m.file_id)
            .execute(&mut *tx)
            .await?;
        updated += done.rows_affected();
    }
    for m in moves {
        sqlx::query("UPDATE item_files SET missing_since = NULL WHERE id = ?")
            .bind(m.file_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(updated)
}

/// [`relocate_files`] for one file. Returns false if there is no such file.
pub async fn relocate_file(db: &Db, file_id: i64, path: &str, now: i64) -> Result<bool> {
    let moves = [FileMove {
        file_id,
        path: path.to_owned(),
    }];
    Ok(relocate_files(db, &moves, now).await? > 0)
}

/// Change where the item was found (its file or folder, relative to the library root).
/// Returns false if there is no such item.
pub async fn set_root_path(db: &Db, item_id: i64, root_path: &str, now: i64) -> Result<bool> {
    let done = sqlx::query("UPDATE items SET root_path = ?, updated_at = ? WHERE id = ?")
        .bind(root_path)
        .bind(now)
        .bind(item_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Mark an item and all its files missing since `now` (earlier marks are kept).
/// Returns false if there is no such item.
pub async fn mark_item_missing(db: &Db, item_id: i64, now: i64) -> Result<bool> {
    let mut tx = db.pool().begin().await?;
    let done = sqlx::query(
        "UPDATE items
         SET updated_at = CASE WHEN missing_since IS NULL THEN ?1 ELSE updated_at END,
             missing_since = COALESCE(missing_since, ?1)
         WHERE id = ?2",
    )
    .bind(now)
    .bind(item_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE item_files
         SET updated_at = CASE WHEN missing_since IS NULL THEN ?1 ELSE updated_at END,
             missing_since = COALESCE(missing_since, ?1)
         WHERE item_id = ?2",
    )
    .bind(now)
    .bind(item_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done.rows_affected() > 0)
}

/// Clear the missing mark of an item and all its files. Returns false if there is no such item.
/// Like [`clear_file_missing`], this gives [`crate::Error::Conflict`] if a file that is not
/// missing has taken the path of one of the files.
pub async fn clear_item_missing(db: &Db, item_id: i64, now: i64) -> Result<bool> {
    let mut tx = db.pool().begin().await?;
    let done = sqlx::query(
        "UPDATE items
         SET updated_at = CASE WHEN missing_since IS NULL THEN updated_at ELSE ?1 END,
             missing_since = NULL
         WHERE id = ?2",
    )
    .bind(now)
    .bind(item_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE item_files
         SET updated_at = CASE WHEN missing_since IS NULL THEN updated_at ELSE ?1 END,
             missing_since = NULL
         WHERE item_id = ?2",
    )
    .bind(now)
    .bind(item_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done.rows_affected() > 0)
}

/// Move one item to another work (splitting a work, or accepting a match in the Inbox). Both
/// works get `updated_at = now`. Returns false if there is no such item; a work that does not
/// exist is an error ([`crate::Error::Sqlx`], foreign key).
pub async fn move_to_work(db: &Db, item_id: i64, work_id: i64, now: i64) -> Result<bool> {
    let mut tx = db.pool().begin().await?;
    let Some((from,)): Option<(i64,)> = sqlx::query_as("SELECT work_id FROM items WHERE id = ?")
        .bind(item_id)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(false);
    };
    sqlx::query("UPDATE items SET work_id = ?, updated_at = ? WHERE id = ?")
        .bind(work_id)
        .bind(now)
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE works SET updated_at = ? WHERE id IN (?, ?)")
        .bind(now)
        .bind(from)
        .bind(work_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// Move every item of work `from` to work `to` (merging two works; delete `from` afterwards with
/// `works::delete`). Both works get `updated_at = now` when something moved. Returns how many
/// items moved; a `to` that does not exist is an error when there was something to move.
pub async fn move_all_to_work(db: &Db, from: i64, to: i64, now: i64) -> Result<u64> {
    if from == to {
        return Ok(0);
    }
    let mut tx = db.pool().begin().await?;
    let done = sqlx::query("UPDATE items SET work_id = ?, updated_at = ? WHERE work_id = ?")
        .bind(to)
        .bind(now)
        .bind(from)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() > 0 {
        sqlx::query("UPDATE works SET updated_at = ? WHERE id IN (?, ?)")
            .bind(now)
            .bind(from)
            .bind(to)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(done.rows_affected())
}

/// One file by id, or `None`.
pub async fn get_file(db: &Db, id: i64) -> Result<Option<ItemFile>> {
    let file = sqlx::query_as("SELECT * FROM item_files WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(file)
}

/// How many files an item has (missing ones included).
pub async fn file_count(db: &Db, item_id: i64) -> Result<i64> {
    let (n,) = sqlx::query_as("SELECT COUNT(*) FROM item_files WHERE item_id = ?")
        .bind(item_id)
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}
