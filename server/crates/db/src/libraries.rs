//! Libraries: the mounted folders the scanner reads. Item paths are stored relative to the
//! library root (`items::Item::root_path`, `items::ItemFile::path`), so when a mount point moves,
//! [`set_root`] changes one row and no path.

use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row};

use crate::{Db, LibraryKind, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    pub id: i64,
    pub name: String,
    /// Absolute path of the folder, as the server sees it (e.g. `/library/books`). Unique.
    /// Stored exactly as given: callers pass one canonical spelling (no trailing slash).
    pub root: String,
    /// What the folder mostly holds, if known. Only a hint for the scanner.
    pub kind_hint: Option<LibraryKind>,
    /// Whether the books found here may be looked up at the metadata providers.
    pub metadata_lookups: bool,
    /// Whether the server may move and delete files in this folder (ADR 0030).
    pub allow_delete: bool,
    pub created_at: i64,
}

impl FromRow<'_, SqliteRow> for Library {
    fn from_row(row: &SqliteRow) -> sqlx::Result<Self> {
        let kind_hint: Option<String> = row.try_get("kind_hint")?;
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            root: row.try_get("root")?,
            kind_hint: kind_hint
                .map(|text| text.parse())
                .transpose()
                .map_err(|e| sqlx::Error::ColumnDecode {
                    index: "kind_hint".into(),
                    source: Box::new(e),
                })?,
            metadata_lookups: row.try_get("metadata_lookups")?,
            allow_delete: row.try_get("allow_delete")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

/// Add a library and return it. A root that is already in use gives [`crate::Error::Conflict`].
pub async fn create(
    db: &Db,
    name: &str,
    root: &str,
    kind_hint: Option<LibraryKind>,
) -> Result<Library> {
    create_with(db, name, root, kind_hint, true).await
}

/// Like [`create`], also saying whether its books may be looked up online.
pub async fn create_with(
    db: &Db,
    name: &str,
    root: &str,
    kind_hint: Option<LibraryKind>,
    metadata_lookups: bool,
) -> Result<Library> {
    let library = sqlx::query_as(
        "INSERT INTO libraries (name, root, kind_hint, metadata_lookups) VALUES (?, ?, ?, ?)
         RETURNING *",
    )
    .bind(name)
    .bind(root)
    .bind(kind_hint.map(LibraryKind::as_str))
    .bind(metadata_lookups)
    .fetch_all(db.pool())
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(library)
}

/// All libraries, oldest first.
pub async fn list(db: &Db) -> Result<Vec<Library>> {
    let libraries = sqlx::query_as("SELECT * FROM libraries ORDER BY id")
        .fetch_all(db.pool())
        .await?;
    Ok(libraries)
}

pub async fn get(db: &Db, id: i64) -> Result<Option<Library>> {
    let library = sqlx::query_as("SELECT * FROM libraries WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(library)
}

/// Point the library at a new folder (the mount point moved). The stored item paths are relative
/// and stay as they are. Returns false if there is no such library; a root that another library
/// already uses gives [`crate::Error::Conflict`].
pub async fn set_root(db: &Db, id: i64, root: &str) -> Result<bool> {
    let done = sqlx::query("UPDATE libraries SET root = ? WHERE id = ?")
        .bind(root)
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// The library whose root is exactly `root`, if any.
pub async fn get_by_root(db: &Db, root: &str) -> Result<Option<Library>> {
    let library = sqlx::query_as("SELECT * FROM libraries WHERE root = ?")
        .bind(root)
        .fetch_optional(db.pool())
        .await?;
    Ok(library)
}

/// How many items (missing ones included) the library holds.
pub async fn item_count(db: &Db, id: i64) -> Result<i64> {
    let (n,) = sqlx::query_as("SELECT COUNT(*) FROM items WHERE library_id = ?")
        .bind(id)
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}

/// How many different works the viewer may see have an item in each library, by library id
/// (without those that have none).
pub async fn work_counts_visible(
    db: &Db,
    access: &crate::access::Access,
) -> Result<std::collections::HashMap<i64, i64>> {
    // CROSS JOIN keeps this order: works, then their items, each from an index that has all that
    // is asked for (`works_browse`, `items_browse`).
    let rows: Vec<(i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT i.library_id, COUNT(DISTINCT w.id)
         FROM {} CROSS JOIN items i ON i.work_id = w.id
         WHERE {} AND {} GROUP BY i.library_id",
        crate::works::BROWSE,
        access.item_of_visible_work_cond("i"),
        access.work_cond("w")
    )))
    .fetch_all(db.pool())
    .await?;
    Ok(rows.into_iter().collect())
}

/// How many different works have an item in the library (what `works::search` with this
/// `library_id` finds in total).
pub async fn work_count(db: &Db, id: i64) -> Result<i64> {
    let (n,) = sqlx::query_as("SELECT COUNT(DISTINCT work_id) FROM items WHERE library_id = ?")
        .bind(id)
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}

/// What [`update`] changes. A field that is `None` is left as it is.
#[derive(Debug, Clone, Default)]
pub struct LibraryUpdate {
    pub name: Option<String>,
    /// Stored exactly as given, like in [`create`].
    pub root: Option<String>,
    pub kind_hint: Option<LibraryKind>,
    pub metadata_lookups: Option<bool>,
    pub allow_delete: Option<bool>,
}

/// Change a library and return it, or `None` if there is no such library. A root that another
/// library uses gives [`crate::Error::Conflict`].
pub async fn update(db: &Db, id: i64, change: &LibraryUpdate) -> Result<Option<Library>> {
    let library = sqlx::query_as(
        "UPDATE libraries
         SET name = COALESCE(?1, name), root = COALESCE(?2, root), kind_hint = COALESCE(?3, kind_hint),
             metadata_lookups = COALESCE(?4, metadata_lookups),
             allow_delete = COALESCE(?5, allow_delete)
         WHERE id = ?6 RETURNING *",
    )
    .bind(change.name.as_deref())
    .bind(change.root.as_deref())
    .bind(change.kind_hint.map(LibraryKind::as_str))
    .bind(change.metadata_lookups)
    .bind(change.allow_delete)
    .bind(id)
    .fetch_all(db.pool())
    .await?
    .pop();
    Ok(library)
}

/// What [`delete`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteOutcome {
    Deleted,
    NotFound,
    /// The library still has items (missing ones count) or something in its trash, so it was kept.
    NotEmpty,
}

/// Delete a library that has no items and nothing in its trash. Items are never deleted with it (the database refuses:
/// `items.library_id` is `ON DELETE RESTRICT`).
///
/// Its id can be given to the next library, so what gone works and clippings without a file
/// remember of it (ADR 0023) is forgotten in the same transaction: a user granted the new library
/// must not see books and clippings of the old one. (0 is no library.)
pub async fn delete(db: &Db, id: i64) -> Result<DeleteOutcome> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let done = sqlx::query(
        "DELETE FROM libraries
         WHERE id = ? AND NOT EXISTS (SELECT 1 FROM items WHERE library_id = libraries.id)
           AND NOT EXISTS (SELECT 1 FROM trash_entries WHERE library_id = libraries.id)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() > 0 {
        sqlx::query("DELETE FROM gone_work_libraries WHERE library_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE clippings SET library_id = 0 WHERE library_id = ? AND item_id IS NULL")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        // Nor may an account's default filter point at the library that gets this id next.
        sqlx::query(
            "UPDATE user_settings SET library_filter = json_set(library_filter, '$.libraries',
                 json((SELECT json_group_array(value)
                       FROM json_each(library_filter, '$.libraries') WHERE value <> ?1)))
             WHERE json_type(library_filter, '$.libraries') = 'array'",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(DeleteOutcome::Deleted);
    }
    // Before `get`: the in-memory test database has one connection.
    drop(tx);
    Ok(if get(db, id).await?.is_some() {
        DeleteOutcome::NotEmpty
    } else {
        DeleteOutcome::NotFound
    })
}
