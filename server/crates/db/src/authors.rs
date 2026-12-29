//! Writing an author with the name they are filed under (`domain::author`, migration 0020).

use domain::author::author_sort;
use domain::link::fold;
use sqlx::SqliteConnection;

use crate::{Db, Result};

/// The longest sort name taken from a file, in characters.
const MAX_SORT_CHARS: usize = 300;

/// The sort name a file gives, if it says more than the name itself (many tools copy the name).
fn from_file<'a>(name: &str, file_sort: Option<&'a str>) -> Option<&'a str> {
    file_sort
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= MAX_SORT_CHARS && *s != name.trim())
}

/// A new author; returns the id.
pub(crate) async fn insert(
    conn: &mut SqliteConnection,
    name: &str,
    name_key: &str,
    file_sort: Option<&str>,
) -> Result<i64> {
    let file_sort = from_file(name, file_sort);
    let sort_name = file_sort.map_or_else(|| author_sort(name), str::to_owned);
    let id = sqlx::query_scalar(
        "INSERT INTO authors (name, name_key, sort_name, sort_key, sort_from_file)
         VALUES (?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(name)
    .bind(name_key)
    .bind(&sort_name)
    .bind(fold(&sort_name))
    .bind(file_sort.is_some())
    .fetch_all(conn)
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(id)
}

/// Another file of a known author says how they are filed: the first file to say it is kept.
pub(crate) async fn adopt_file_sort(
    conn: &mut SqliteConnection,
    id: i64,
    name: &str,
    file_sort: Option<&str>,
) -> Result<()> {
    if let Some(sort_name) = from_file(name, file_sort) {
        sqlx::query(
            "UPDATE authors SET sort_name = ?, sort_key = ?, sort_from_file = 1
             WHERE id = ? AND sort_from_file = 0",
        )
        .bind(sort_name)
        .bind(fold(sort_name))
        .bind(id)
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Give a sort name to the authors from before migration 0020. Cheap when there are none.
pub(crate) async fn fill_sort_names(db: &Db) -> Result<()> {
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM authors WHERE sort_key IS NULL")
            .fetch_all(db.pool())
            .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for (id, name) in rows {
        let sort_name = author_sort(&name);
        sqlx::query("UPDATE authors SET sort_name = ?, sort_key = ? WHERE id = ?")
            .bind(&sort_name)
            .bind(fold(&sort_name))
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
