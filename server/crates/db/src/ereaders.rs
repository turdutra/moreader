//! The e-reader addresses of a user, for "send to e-reader" (ADR 0014). The server only ever
//! mails a book to an address in this table, so it cannot be used to send mail to anyone else.

use sqlx::FromRow;

use crate::{Db, Error, Result};

/// The most addresses one user may keep.
pub const MAX_PER_USER: i64 = 10;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Ereader {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub email: String,
    pub created_at: i64,
}

/// The user's e-readers, oldest first.
pub async fn list(db: &Db, user_id: i64) -> Result<Vec<Ereader>> {
    let rows = sqlx::query_as("SELECT * FROM user_ereaders WHERE user_id = ? ORDER BY id")
        .bind(user_id)
        .fetch_all(db.pool())
        .await?;
    Ok(rows)
}

/// One of the user's e-readers.
pub async fn get(db: &Db, user_id: i64, id: i64) -> Result<Option<Ereader>> {
    let row = sqlx::query_as("SELECT * FROM user_ereaders WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(row)
}

/// Save an address. The caller has validated `email`. The same address twice (ignoring case) is
/// [`Error::Conflict`]; an eleventh address is [`Error::Invalid`].
pub async fn add(db: &Db, user_id: i64, name: &str, email: &str) -> Result<Ereader> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM user_ereaders WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_PER_USER {
        return Err(Error::Invalid(format!(
            "You can save at most {MAX_PER_USER} e-readers."
        )));
    }
    let row = sqlx::query_as(
        "INSERT INTO user_ereaders (user_id, name, email) VALUES (?, ?, ?) RETURNING *",
    )
    .bind(user_id)
    .bind(name)
    .bind(email)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row)
}

/// Remove an address. `false` if the user has no such e-reader.
pub async fn delete(db: &Db, user_id: i64, id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM user_ereaders WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}
