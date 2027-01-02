//! Items (a work in one format) and their files. Files are recognised by fingerprint, not by
//! path (ADR 0004), and a file that disappears is marked missing instead of being deleted.
//!
//! Paths are relative to the root of the item's [`crate::libraries::Library`] (no leading `/`;
//! the database rejects one). A path is unique among the files of a library that are *not*
//! missing: a missing file keeps its row, and its old path may be taken by a new file.
//!
//! Every function that changes an item or a file stores `now` in its `updated_at`.

use sqlx::FromRow;

use crate::access::Access;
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
    /// When it was put in the trash (ADR 0030); `missing_since` is set too then.
    pub trashed_at: Option<i64>,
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
        // Never the id of an item that was deleted: phones may still have a copy of that one.
        "INSERT INTO items (id, library_id, work_id, kind, root_path, duration_s, pages)
         VALUES (1 + MAX(COALESCE((SELECT MAX(id) FROM items), 0),
                         COALESCE((SELECT MAX(item_id) FROM deleted_items), 0)),
                 ?, ?, ?, ?, ?, ?) RETURNING id",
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
    // Only now is it known whether the work is a comic (ADR 0026).
    if new.kind != crate::ItemKind::Comic {
        crate::genres::recompute_if_comics(&mut tx, new.work_id).await?;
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

/// The items of a work the viewer may see (`Access::item_cond`), oldest first.
pub async fn for_work_visible(
    db: &Db,
    access: &crate::access::Access,
    work_id: i64,
) -> Result<Vec<Item>> {
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT i.* FROM items i WHERE i.work_id = ? AND {} ORDER BY i.id",
        access.item_cond("i")
    )))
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

/// The first file with this fingerprint that is on disk and that `access` may see, as
/// `(file id, item id, file size)`: how a client that has the same file (ADR 0024) finds it.
pub async fn find_visible_by_fingerprint(
    db: &Db,
    access: &Access,
    fingerprint: &str,
) -> Result<Option<(i64, i64, i64)>> {
    let sql = format!(
        "SELECT f.id, f.item_id, f.size FROM item_files f JOIN items i ON i.id = f.item_id
         WHERE f.fingerprint = ? AND f.missing_since IS NULL AND {}
         ORDER BY f.item_id, f.id LIMIT 1",
        access.item_cond("i")
    );
    let found = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(fingerprint)
        .fetch_optional(db.pool())
        .await?;
    Ok(found)
}

/// Of these items, the ones that were deleted (they are in the trash, ADR 0030, or gone for good)
/// and that `access` would see otherwise. An item the viewer may not see is left out, like one
/// that never existed.
pub async fn deleted_among(db: &Db, access: &Access, ids: &[i64]) -> Result<Vec<i64>> {
    let json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());
    let sql = format!(
        "SELECT i.id FROM items i WHERE i.id IN (SELECT value FROM json_each(?1))
           AND i.trashed_at IS NOT NULL AND {}
         UNION
         SELECT d.item_id FROM deleted_items d WHERE d.item_id IN (SELECT value FROM json_each(?1))
           AND {} AND {}
         ORDER BY 1",
        access.kept_item_cond("i"),
        access.library_cond("d.library_id"),
        access
            .age_cond("d.age_rating")
            .unwrap_or_else(|| "1".to_owned()),
    );
    let found = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(json)
        .fetch_all(db.pool())
        .await?;
    Ok(found)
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
             missing_since = NULL, trashed_at = NULL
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

/// One row of `item_files` with what the ingest step needs to know about its item.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct LibraryFile {
    pub id: i64,
    pub item_id: i64,
    /// Relative to the library root.
    pub path: String,
    pub fingerprint: String,
    pub missing_since: Option<i64>,
    pub size: i64,
    /// What the file system said when the file was last read, see [`record_stats`].
    pub mtime_ns: Option<i64>,
    pub inode: Option<i64>,
    pub item_root_path: String,
    pub item_missing_since: Option<i64>,
    pub item_trashed_at: Option<i64>,
}

/// Every file of a library, missing ones included, oldest first (by id), each with the root path
/// and missing mark of its item.
pub async fn library_files(db: &Db, library_id: i64) -> Result<Vec<LibraryFile>> {
    let rows = sqlx::query_as(
        "SELECT f.id, f.item_id, f.path, f.fingerprint, f.missing_since, f.size, f.mtime_ns,
                f.inode, i.root_path AS item_root_path, i.missing_since AS item_missing_since,
                i.trashed_at AS item_trashed_at
         FROM item_files f JOIN items i ON i.id = f.item_id
         WHERE f.library_id = ? ORDER BY f.id",
    )
    .bind(library_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// Number of files of the item that are not missing.
pub async fn live_file_count(db: &Db, item_id: i64) -> Result<i64> {
    let (n,) = sqlx::query_as(
        "SELECT COUNT(*) FROM item_files WHERE item_id = ? AND missing_since IS NULL",
    )
    .bind(item_id)
    .fetch_one(db.pool())
    .await?;
    Ok(n)
}

/// Clear only the missing mark of the item itself (its files keep theirs: some may still be
/// missing, unlike [`clear_item_missing`]). Does nothing, and does not touch `updated_at`, if the
/// mark is not set. A file of it is on disk, so it is not in the trash any more either.
pub async fn clear_item_missing_mark(db: &Db, item_id: i64, now: i64) -> Result<()> {
    sqlx::query(
        "UPDATE items SET missing_since = NULL, trashed_at = NULL, updated_at = ?
         WHERE id = ? AND missing_since IS NOT NULL",
    )
    .bind(now)
    .bind(item_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Add files to an existing item (a track that appeared in an audiobook folder) and bump the
/// item's `updated_at`, in one transaction. The files belong to `library_id`, which must be the
/// library of the item. A path that a file of the library that is not missing already has gives
/// [`crate::Error::Conflict`] and nothing is added.
pub async fn add_files(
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

/// A file whose content changed in place (same path, new fingerprint): keep the row, and so the
/// item, and record the new fingerprint, size, track number and duration. The path is not
/// changed.
pub async fn update_file_content(
    db: &Db,
    file_id: i64,
    file: &NewItemFile,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE item_files
         SET fingerprint = ?, size = ?, track_no = ?, duration_s = ?, updated_at = ?,
             koreader_md5 = NULL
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

/// What the file system says about the file at `path`.
#[derive(Debug, Clone)]
pub struct FileStats {
    /// Relative to the library root.
    pub path: String,
    pub size: i64,
    pub mtime_ns: i64,
    pub inode: i64,
}

/// Remember how files looked when they were read, so that a later scan can leave them unopened
/// (ADR 0016). Applies to the files at these paths that are not missing, in one transaction.
/// A change of size bumps `updated_at`; any change drops the cached KOReader hash (an MP3 that
/// was tagged again keeps its fingerprint but not its bytes).
pub async fn record_stats(db: &Db, library_id: i64, files: &[FileStats], now: i64) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let mut tx = db.pool().begin().await?;
    for file in files {
        sqlx::query(
            "UPDATE item_files
             SET koreader_md5 = CASE
                     WHEN size <> ?1 OR (mtime_ns IS NOT NULL AND mtime_ns <> ?2) THEN NULL
                     ELSE koreader_md5 END,
                 updated_at = CASE WHEN size <> ?1 THEN ?4 ELSE updated_at END,
                 size = ?1, mtime_ns = ?2, inode = ?3
             WHERE library_id = ?5 AND path = ?6 AND missing_since IS NULL",
        )
        .bind(file.size)
        .bind(file.mtime_ns)
        .bind(file.inode)
        .bind(now)
        .bind(library_id)
        .bind(&file.path)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Forget how the files at `path` (or under it, for a folder) looked: the next scan reads them.
pub async fn forget_stats(db: &Db, library_id: i64, path: &str) -> Result<()> {
    sqlx::query(
        "UPDATE item_files SET mtime_ns = NULL
         WHERE library_id = ?1 AND (path = ?2 OR substr(path, 1, length(?2) + 1) = ?2 || '/')",
    )
    .bind(library_id)
    .bind(path)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// SQL: no file of library `?1` has one of the paths `?2` (a JSON list) or is under `?3` (a folder
/// went). `0` is the character after `/`. Asked for up to 200 paths in a row, so from the index.
const NOTHING_AT: &str = "SELECT NOT EXISTS (SELECT 1 FROM item_files
         WHERE library_id = ?1 AND missing_since IS NULL
           AND path IN (SELECT value FROM json_each(?2)))
     AND NOT EXISTS (SELECT 1 FROM item_files
         WHERE library_id = ?1 AND missing_since IS NULL
           AND path > ?3 || '/' AND path < ?3 || '0')";

/// Does the database agree with what is at `path` (relative to the library root) already, so that
/// a scan would find nothing new there? With `stat` (`size, mtime_ns, inode` of a file that is
/// there): a file stored like that. Without (nothing is there): no file at or under it.
pub async fn agrees_with_disk(
    db: &Db,
    library_id: i64,
    path: &str,
    stat: Option<(i64, i64, i64)>,
) -> Result<bool> {
    let agrees = match stat {
        Some((size, mtime_ns, inode)) => {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM item_files WHERE library_id = ? AND path = ?
                     AND missing_since IS NULL AND size = ? AND mtime_ns = ? AND inode = ?)",
            )
            .bind(library_id)
            .bind(path)
            .bind(size)
            .bind(mtime_ns)
            .bind(inode)
            .fetch_one(db.pool())
            .await?
        }
        None => {
            // It, and the folders above it (a picture left a folder of images).
            let above = path.match_indices('/').map(|(at, _)| &path[..at]);
            let named: Vec<&str> = above.chain([path]).collect();
            sqlx::query_scalar(NOTHING_AT)
                .bind(library_id)
                .bind(serde_json::to_string(&named).unwrap_or_else(|_| "[]".to_owned()))
                .bind(path)
                .fetch_one(db.pool())
                .await?
        }
    };
    Ok(agrees)
}

/// Record the page count of an item that was read again (a comic that gained a page). Does
/// nothing, and leaves `updated_at` alone, when the count is the same.
pub async fn set_pages(db: &Db, item_id: i64, pages: i64, now: i64) -> Result<()> {
    sqlx::query("UPDATE items SET pages = ?1, updated_at = ?2 WHERE id = ?3 AND pages IS NOT ?1")
        .bind(pages)
        .bind(now)
        .bind(item_id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// The length of an audiobook, when its files changed it.
pub async fn set_duration(db: &Db, item_id: i64, seconds: f64, now: i64) -> Result<()> {
    sqlx::query(
        "UPDATE items SET duration_s = ?1, updated_at = ?2
         WHERE id = ?3 AND (duration_s IS NULL OR abs(duration_s - ?1) > 0.01)",
    )
    .bind(seconds)
    .bind(now)
    .bind(item_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Audiobook chapters of an item as `(title, start in seconds)`, in order (their position is
/// their index). One transaction; nothing to do for an empty list.
pub async fn insert_chapters(db: &Db, item_id: i64, chapters: &[(String, f64)]) -> Result<()> {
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

/// One chapter of an audiobook (start time) or one table of contents entry of an EPUB (href).
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Chapter {
    pub position: i64,
    pub title: String,
    /// Audiobooks: seconds from the start of the first file.
    pub start_s: Option<f64>,
    pub href: Option<String>,
}

/// The chapters of an item in order: those fetched for it (ADR 0039) when there are any, else
/// those of its files.
pub async fn chapters(db: &Db, item_id: i64) -> Result<Vec<Chapter>> {
    let rows = sqlx::query_as(
        "SELECT position, title, start_s, href FROM chapters
         WHERE item_id = ?1 AND (source = 'audnexus' OR NOT EXISTS
             (SELECT 1 FROM chapters f WHERE f.item_id = ?1 AND f.source = 'audnexus'))
         ORDER BY position",
    )
    .bind(item_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// What [`purge_missing`] deleted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Purged {
    pub items: u64,
    pub works: u64,
}

/// Delete the items that have been missing since before `cutoff` (unix seconds) and have no file
/// that is not missing, with their files and chapters, then the works that are left without
/// items (their credits and cover rows go with them). Cover files on disk are not touched.
///
/// A work that any user has a read, a review or a clipping of (deleted ones included, so that
/// offline clients still hear of the deletion) is **not** deleted: it stays as a "gone" work
/// (`works.gone_at`, ADR 0023), in no catalogue, visible to those users from their Journal.
///
/// Items in the trash (ADR 0030) are left to [`crate::trash::purge`], which goes with their files.
pub async fn purge_missing(db: &Db, cutoff: i64) -> Result<Purged> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let purged = purge_items(&mut tx, |i| {
        format!(
            "({i}.missing_since IS NOT NULL AND {i}.missing_since < {cutoff}
              AND {i}.trashed_at IS NULL
              AND NOT EXISTS (SELECT 1 FROM item_files f
                              WHERE f.item_id = {i}.id AND f.missing_since IS NULL))"
        )
    })
    .await?;
    tx.commit().await?;
    Ok(purged)
}

/// Delete the items that `purgeable` selects (SQL over the alias it is given), and the works left
/// without items, unless somebody keeps something on them: see [`purge_missing`].
pub(crate) async fn purge_items(
    tx: &mut sqlx::SqliteConnection,
    purgeable: impl Fn(&str) -> String,
) -> Result<Purged> {
    let work_ids: Vec<(i64,)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT i.work_id FROM items i WHERE {}",
        purgeable("i")
    )))
    .fetch_all(&mut *tx)
    .await?;
    let ids = format!(
        "[{}]",
        work_ids
            .iter()
            .map(|(id,)| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    // Kinds that an earlier time of being gone left behind: the work came back since, which
    // removed its libraries. (With libraries they are of formats purged a moment ago, below.)
    sqlx::query(
        "DELETE FROM gone_work_kinds WHERE work_id IN (SELECT value FROM json_each(?))
           AND work_id NOT IN (SELECT work_id FROM gone_work_libraries)",
    )
    .bind(&ids)
    .execute(&mut *tx)
    .await?;
    // Before the items go: the libraries and kinds of the works that are about to become gone
    // ones (their last items, kept by somebody). Items that stay in the trash do not make a book:
    // when they are purged too, all of them must have been recorded.
    let becoming_gone = format!(
        "FROM items i
         WHERE {}
           AND NOT EXISTS (SELECT 1 FROM items k WHERE k.work_id = i.work_id
                           AND k.trashed_at IS NULL AND NOT {})
           AND (EXISTS (SELECT 1 FROM reads r WHERE r.work_id = i.work_id)
                OR EXISTS (SELECT 1 FROM reviews v WHERE v.work_id = i.work_id)
                OR EXISTS (SELECT 1 FROM clippings c WHERE c.work_id = i.work_id))",
        purgeable("i"),
        purgeable("k")
    );
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT OR IGNORE INTO gone_work_libraries (work_id, library_id)
         SELECT i.work_id, i.library_id {becoming_gone}"
    )))
    .execute(&mut *tx)
    .await?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT OR IGNORE INTO gone_work_kinds (work_id, kind)
         SELECT i.work_id, i.kind {becoming_gone}"
    )))
    .execute(&mut *tx)
    .await?;
    let items = sqlx::query(sqlx::AssertSqlSafe(format!(
        "DELETE FROM items WHERE {}",
        purgeable("items")
    )))
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query(
        "UPDATE works SET gone_at = unixepoch(), updated_at = unixepoch()
         WHERE id IN (SELECT value FROM json_each(?))
           AND id IN (SELECT work_id FROM gone_work_libraries)
           AND NOT EXISTS (SELECT 1 FROM items WHERE items.work_id = works.id)",
    )
    .bind(&ids)
    .execute(&mut *tx)
    .await?;
    let works = sqlx::query(
        "DELETE FROM works
         WHERE id IN (SELECT value FROM json_each(?)) AND gone_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM items WHERE items.work_id = works.id)",
    )
    .bind(&ids)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    Ok(Purged { items, works })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works::plan_tests::plan;

    /// The watcher asks this for each of up to 200 paths that are gone: going through the files of
    /// the library for each took seconds.
    #[tokio::test]
    async fn what_is_at_a_path_that_is_gone_is_looked_up_in_the_index() {
        let db = Db::open_in_memory().await.unwrap();
        let steps = plan(&db, NOTHING_AT).await;
        let files: Vec<&str> = steps
            .iter()
            .map(|s| s.what.as_str())
            .filter(|s| s.contains("item_files"))
            .collect();
        assert_eq!(files.len(), 2, "{steps:#?}");
        assert!(
            files.iter().all(|s| s.contains("library_id=? AND path")),
            "{steps:#?}"
        );

        for sql in [
            "INSERT INTO libraries (id, name, root) VALUES (1, 'a', '/a'), (2, 'b', '/b')",
            "INSERT INTO works (id, title, title_key, sort_title) VALUES (1, 'a', 'a', 'a')",
            "INSERT INTO items (id, library_id, work_id, kind, root_path) VALUES (1, 1, 1, 'epub', 'x')",
            "INSERT INTO item_files (item_id, library_id, path, fingerprint, size, missing_since)
             VALUES (1, 1, 'Author/Book/1.mp3', 'a', 1, NULL), (1, 1, 'Comic', 'b', 1, NULL),
                    (1, 1, 'Gone/1.mp3', 'c', 1, 5)",
        ] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        let agrees =
            async |library, path| agrees_with_disk(&db, library, path, None).await.unwrap();
        for news in [
            "Author/Book/1.mp3",
            "Author/Book",
            "Author",
            // A picture of a folder that is a comic.
            "Comic/3.png",
            "Comic",
        ] {
            assert!(!agrees(1, news).await, "{news}");
            assert!(agrees(2, news).await, "another library: {news}");
        }
        for known in [
            "Author/Book/1.mp3.part",
            "Author/Boo",
            "Author/Book 2",
            "Comic 2/3.png",
            "Gone/1.mp3",
            "Gone",
            "%",
        ] {
            assert!(agrees(1, known).await, "{known}");
        }
    }
}
