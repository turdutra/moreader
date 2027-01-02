//! The fonts a user uploaded (ADR 0039 slice 7): the rows. The files are the caller's, under
//! `<config>/fonts/<user>/`. Every function takes the `user_id` and only touches that user's rows.

use sqlx::FromRow;

use crate::{Db, Result};

/// The most fonts one user keeps.
pub const MAX_FONTS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Font {
    pub id: i64,
    pub name: String,
    pub format: String,
    pub size: i64,
    pub sha256: String,
    pub created_at: i64,
}

const SELECT: &str = "SELECT id, name, format, size, sha256, created_at FROM user_fonts";

pub async fn list(db: &Db, user_id: i64) -> Result<Vec<Font>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE user_id = ? ORDER BY name COLLATE NOCASE, id"
    )))
    .bind(user_id)
    .fetch_all(db.pool())
    .await?)
}

pub async fn get(db: &Db, user_id: i64, id: i64) -> Result<Option<Font>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE user_id = ? AND id = ?"
    )))
    .bind(user_id)
    .bind(id)
    .fetch_optional(db.pool())
    .await?)
}

/// Add a font, named by `base` (numbered when the user has that name). `None`: the user has
/// [`MAX_FONTS`].
pub async fn insert(
    db: &Db,
    user_id: i64,
    base: &str,
    format: &str,
    size: i64,
    sha256: &str,
    now: i64,
) -> Result<Option<Font>> {
    // IMMEDIATE: two uploads at once must not pass the limit or take one name.
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM user_fonts WHERE user_id = ?")
        .bind(user_id)
        .fetch_all(&mut *tx)
        .await?;
    if names.len() >= MAX_FONTS {
        return Ok(None);
    }
    let name = domain::font::numbered_name(base, &names);
    // Clients keep a font for a year by its id. The ids of a database that was restored from an older copy
    // (ADR 0038) start again from there; the time does not.
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO user_fonts (id, user_id, name, format, size, sha256, created_at)
         VALUES (MAX(?1, 1 + COALESCE((SELECT seq FROM sqlite_sequence
                                       WHERE name = 'user_fonts'), 0)),
                 ?2, ?3, ?4, ?5, ?6, ?1) RETURNING id",
    )
    .bind(now)
    .bind(user_id)
    .bind(&name)
    .bind(format)
    .bind(size)
    .bind(sha256)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(Font {
        id,
        name,
        format: format.to_owned(),
        size,
        sha256: sha256.to_owned(),
        created_at: now,
    }))
}

pub async fn delete(db: &Db, user_id: i64, id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM user_fonts WHERE user_id = ? AND id = ?")
        .bind(user_id)
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}
