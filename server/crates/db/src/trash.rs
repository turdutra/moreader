//! The trash (ADR 0030): deleted items whose files wait in `.moreader-trash` of their library.
//!
//! Only the rows. Moving the files is `ingest::trash`, which calls these functions in the order
//! that survives a crash: the rows say "in the trash" before the files move there, and an entry
//! goes away only after its files have.

use sqlx::FromRow;

use crate::items::Purged;
use crate::{Db, Result};

/// A deleted item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i64,
    pub library_id: i64,
    pub library_name: String,
    /// `libraries.allow_delete`.
    pub library_allows: bool,
    /// `None` when the item has been deleted since.
    pub item_id: Option<i64>,
    pub work_id: Option<i64>,
    /// The item is still in the trash. False when a scan found its file again somewhere: then
    /// the entry is only a copy.
    pub item_trashed: bool,
    pub title: String,
    pub kind: String,
    /// The folder under `.moreader-trash` that holds the files.
    pub dir: String,
    pub trashed_at: i64,
    /// The name of the admin who deleted it, while that account exists.
    pub trashed_by: Option<String>,
    pub files: Vec<TrashedFile>,
}

/// One file of an [`Entry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashedFile {
    /// Where it was, relative to the library root.
    pub path: String,
    pub size: i64,
    /// Its row in `item_files`, while there is one.
    pub file_id: Option<i64>,
    /// That row is still missing at that path: as far as the database knows, the file in the trash
    /// is the only one.
    pub only_copy: bool,
}

/// A file of an item with how it looked when a scan read it.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct FileToTrash {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub mtime_ns: Option<i64>,
}

/// The files of the item that are on disk.
pub async fn files_to_trash(db: &Db, item_id: i64) -> Result<Vec<FileToTrash>> {
    let files = sqlx::query_as(
        "SELECT id, path, size, mtime_ns FROM item_files
         WHERE item_id = ? AND missing_since IS NULL ORDER BY path",
    )
    .bind(item_id)
    .fetch_all(db.pool())
    .await?;
    Ok(files)
}

/// Put an item in the trash: an entry with these files (they are marked missing: they leave their
/// place), and the item out of every catalogue. An item without files on disk may have none.
/// Returns the id of the entry, or `None` if there is no such item or it is in the trash already.
pub async fn add(
    db: &Db,
    item_id: i64,
    dir: &str,
    files: &[FileToTrash],
    user_id: i64,
    now: i64,
) -> Result<Option<i64>> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let marked = sqlx::query(
        "UPDATE items SET trashed_at = ?1, updated_at = ?1,
             missing_since = COALESCE(missing_since, ?1)
         WHERE id = ?2 AND trashed_at IS NULL",
    )
    .bind(now)
    .bind(item_id)
    .execute(&mut *tx)
    .await?;
    if marked.rows_affected() == 0 {
        return Ok(None);
    }
    let entry_id: i64 = sqlx::query_scalar(
        "INSERT INTO trash_entries (library_id, item_id, title, kind, root_path, dir, trashed_at,
                                    trashed_by)
         SELECT i.library_id, i.id, w.title, i.kind, i.root_path, ?1, ?2, ?3
         FROM items i JOIN works w ON w.id = i.work_id WHERE i.id = ?4
         RETURNING id",
    )
    .bind(dir)
    .bind(now)
    .bind(user_id)
    .bind(item_id)
    .fetch_one(&mut *tx)
    .await?;
    for file in files {
        sqlx::query("INSERT INTO trash_files (entry_id, path, size, file_id) VALUES (?, ?, ?, ?)")
            .bind(entry_id)
            .bind(&file.path)
            .bind(file.size)
            .bind(file.id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE item_files SET missing_since = ?1, updated_at = ?1 WHERE id = ?2")
            .bind(now)
            .bind(file.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Some(entry_id))
}

/// The files at `back` (paths of the entry's files) are where they were: they are not missing any
/// more, their item is out of the trash, and the entry is gone. An entry without files (its item
/// was missing already) leaves the item missing, as it was.
///
/// If another file has taken one of the paths, this gives [`crate::Error::Conflict`] and nothing
/// changes.
pub async fn restore(db: &Db, entry_id: i64, back: &[String], now: i64) -> Result<()> {
    let back = serde_json::to_string(back).unwrap_or_else(|_| "[]".to_owned());
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    // Only rows that are still missing at that very path: a scan may have found the file (a
    // copy of it) elsewhere meanwhile.
    let files = sqlx::query(
        "UPDATE item_files SET missing_since = NULL, updated_at = ?1
         WHERE missing_since IS NOT NULL AND id IN
             (SELECT t.file_id FROM trash_files t
              WHERE t.entry_id = ?2 AND t.path = item_files.path
                AND t.path IN (SELECT value FROM json_each(?3)))",
    )
    .bind(now)
    .bind(entry_id)
    .bind(back)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query(
        "UPDATE items SET trashed_at = NULL, updated_at = ?1,
             missing_since = CASE WHEN ?2 THEN NULL ELSE missing_since END
         WHERE id = (SELECT item_id FROM trash_entries WHERE id = ?3)",
    )
    .bind(now)
    .bind(files > 0)
    .bind(entry_id)
    .execute(&mut *tx)
    .await?;
    // A scan that found only a part of an audiobook took that for the whole. Not when a file of
    // the item is somewhere else now.
    sqlx::query(
        "UPDATE items SET root_path = t.root_path FROM trash_entries t
         WHERE t.id = ?1 AND items.id = t.item_id AND NOT EXISTS
             (SELECT 1 FROM item_files f WHERE f.item_id = items.id AND f.missing_since IS NULL
              AND f.path NOT IN (SELECT path FROM trash_files WHERE entry_id = ?1))",
    )
    .bind(entry_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM trash_entries WHERE id = ?")
        .bind(entry_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// The files of the entry are deleted: forget it, and purge its item (if that is still in the
/// trash) the way [`crate::items::purge_missing`] does. A work somebody keeps something on stays
/// for them, as a gone work.
pub async fn purge(db: &Db, entry_id: i64) -> Result<Purged> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let item: Option<i64> = sqlx::query_scalar(
        "SELECT i.id FROM trash_entries t JOIN items i ON i.id = t.item_id
         WHERE t.id = ? AND i.trashed_at IS NOT NULL",
    )
    .bind(entry_id)
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM trash_entries WHERE id = ?")
        .bind(entry_id)
        .execute(&mut *tx)
        .await?;
    let purged = match item {
        Some(id) => crate::items::purge_items(&mut tx, |i| format!("{i}.id = {id}")).await?,
        None => Purged::default(),
    };
    tx.commit().await?;
    Ok(purged)
}

#[derive(FromRow)]
struct Row {
    id: i64,
    library_id: i64,
    library_name: String,
    library_allows: bool,
    item_id: Option<i64>,
    work_id: Option<i64>,
    item_trashed: bool,
    title: String,
    kind: String,
    dir: String,
    trashed_at: i64,
    trashed_by: Option<String>,
}

/// Everything in the trash, the last deleted first; with `only`, that entry.
async fn select(db: &Db, only: Option<i64>) -> Result<Vec<Entry>> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT t.id, t.library_id, l.name AS library_name, l.allow_delete AS library_allows,
                t.item_id, i.work_id,
                COALESCE(i.trashed_at IS NOT NULL, 0) AS item_trashed, t.title, t.kind, t.dir,
                t.trashed_at, u.username AS trashed_by
         FROM trash_entries t JOIN libraries l ON l.id = t.library_id
         LEFT JOIN items i ON i.id = t.item_id
         LEFT JOIN users u ON u.id = t.trashed_by
         WHERE ?1 IS NULL OR t.id = ?1
         ORDER BY t.trashed_at DESC, t.id DESC",
    )
    .bind(only)
    .fetch_all(db.pool())
    .await?;
    let files: Vec<(i64, String, i64, Option<i64>, bool)> = sqlx::query_as(
        "SELECT t.entry_id, t.path, t.size, t.file_id,
                COALESCE(f.missing_since IS NOT NULL AND f.path = t.path, 0)
         FROM trash_files t LEFT JOIN item_files f ON f.id = t.file_id
         WHERE ?1 IS NULL OR t.entry_id = ?1 ORDER BY t.entry_id, t.path",
    )
    .bind(only)
    .fetch_all(db.pool())
    .await?;
    let mut by_entry: std::collections::HashMap<i64, Vec<TrashedFile>> = Default::default();
    for (entry, path, size, file_id, only_copy) in files {
        by_entry.entry(entry).or_default().push(TrashedFile {
            path,
            size,
            file_id,
            only_copy,
        });
    }
    Ok(rows
        .into_iter()
        .map(|r| Entry {
            files: by_entry.remove(&r.id).unwrap_or_default(),
            id: r.id,
            library_id: r.library_id,
            library_name: r.library_name,
            library_allows: r.library_allows,
            item_id: r.item_id,
            work_id: r.work_id,
            item_trashed: r.item_trashed,
            title: r.title,
            kind: r.kind,
            dir: r.dir,
            trashed_at: r.trashed_at,
            trashed_by: r.trashed_by,
        })
        .collect())
}

/// Everything in the trash, the last deleted first.
pub async fn list(db: &Db) -> Result<Vec<Entry>> {
    select(db, None).await
}

pub async fn get(db: &Db, entry_id: i64) -> Result<Option<Entry>> {
    Ok(select(db, Some(entry_id)).await?.pop())
}
