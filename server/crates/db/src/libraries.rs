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
    let library = sqlx::query_as(
        "INSERT INTO libraries (name, root, kind_hint) VALUES (?, ?, ?) RETURNING *",
    )
    .bind(name)
    .bind(root)
    .bind(kind_hint.map(LibraryKind::as_str))
    .fetch_one(db.pool())
    .await?;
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
