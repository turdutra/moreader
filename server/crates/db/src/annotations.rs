//! Annotations (PLAN.md F11): bookmarks, highlights and notes, per user and item. Comics use
//! `kind = bookmark` with the comic locator (`{"type":"comic","page":n,"pages":count}`, page
//! 1-based like the progress locator); EPUB highlights will reuse the table.
//!
//! Deleting keeps a tombstone (`deleted_at`) for the changes feed. The ids are UUIDs chosen by
//! the client (so an offline device can create them), checked here only for length and shape.

use sqlx::FromRow;

use crate::access::Access;
use crate::{Db, Error, Result};

/// The most live bookmarks one user may keep in one item.
pub const MAX_BOOKMARKS_PER_ITEM: i64 = 1000;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Annotation {
    pub id: String,
    pub user_id: i64,
    pub item_id: i64,
    pub kind: String,
    pub locator_json: String,
    pub text_before: Option<String>,
    pub text: Option<String>,
    pub text_after: Option<String>,
    pub color: Option<String>,
    pub note: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// What [`add_bookmark`] needs.
#[derive(Debug, Clone)]
pub struct NewBookmark {
    pub id: String,
    pub locator_json: String,
    /// The page the locator names (the caller parsed it; used for "one bookmark per page").
    pub page: i64,
    pub color: Option<String>,
    pub note: Option<String>,
}

/// Is `id` shaped like something we accept as an id (8 to 64 characters of `[A-Za-z0-9-]`)?
pub fn valid_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The user's live bookmarks of an item, by page, then creation.
pub async fn bookmarks(db: &Db, user_id: i64, item_id: i64) -> Result<Vec<Annotation>> {
    let rows = sqlx::query_as(
        "SELECT * FROM annotations
         WHERE user_id = ? AND item_id = ? AND kind = 'bookmark' AND deleted_at IS NULL
         ORDER BY CAST(json_extract(locator_json, '$.page') AS INTEGER), created_at, id",
    )
    .bind(user_id)
    .bind(item_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// A live annotation of the user, by id.
pub async fn get(db: &Db, user_id: i64, id: &str) -> Result<Option<Annotation>> {
    let row = sqlx::query_as(
        "SELECT * FROM annotations WHERE id = ? AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}

/// What [`add_bookmark`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddOutcome {
    Created(Annotation),
    /// The user already had a bookmark on this page (or this id); it is returned (with the new
    /// note and colour when they were given).
    Existing(Annotation),
}

/// Add a bookmark of the user to an item. At most one live bookmark per page: a second one on
/// the same page returns the first ([`AddOutcome::Existing`]). An id already used by another
/// user's annotation (or another item's) is [`Error::Conflict`].
pub async fn add_bookmark(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewBookmark,
    now: i64,
) -> Result<AddOutcome> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let by_id: Option<Annotation> = sqlx::query_as("SELECT * FROM annotations WHERE id = ?")
        .bind(&new.id)
        .fetch_optional(&mut *tx)
        .await?;
    if let Some(found) = by_id {
        if found.user_id != user_id || found.item_id != item_id || found.kind != "bookmark" {
            return Err(Error::Conflict);
        }
        // The same bookmark again (a retry), or a deleted one coming back.
        let row = sqlx::query_as(
            "UPDATE annotations SET deleted_at = NULL, locator_json = ?, color = COALESCE(?, color),
                    note = COALESCE(?, note), updated_at = ?
             WHERE id = ? RETURNING *",
        )
        .bind(&new.locator_json)
        .bind(&new.color)
        .bind(&new.note)
        .bind(now)
        .bind(&new.id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(AddOutcome::Existing(row));
    }
    let same_page: Option<Annotation> = sqlx::query_as(
        "SELECT * FROM annotations
         WHERE user_id = ? AND item_id = ? AND kind = 'bookmark' AND deleted_at IS NULL
           AND CAST(json_extract(locator_json, '$.page') AS INTEGER) = ?",
    )
    .bind(user_id)
    .bind(item_id)
    .bind(new.page)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(found) = same_page {
        let row = sqlx::query_as(
            "UPDATE annotations SET color = COALESCE(?, color), note = COALESCE(?, note),
                    updated_at = ?
             WHERE id = ? RETURNING *",
        )
        .bind(&new.color)
        .bind(&new.note)
        .bind(now)
        .bind(&found.id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(AddOutcome::Existing(row));
    }
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM annotations
         WHERE user_id = ? AND item_id = ? AND kind = 'bookmark' AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(item_id)
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_BOOKMARKS_PER_ITEM {
        return Err(Error::Invalid(format!(
            "At most {MAX_BOOKMARKS_PER_ITEM} bookmarks per item."
        )));
    }
    let row = sqlx::query_as(
        "INSERT INTO annotations (id, user_id, item_id, kind, locator_json, color, note,
                                  created_at, updated_at)
         VALUES (?1, ?2, ?3, 'bookmark', ?4, ?5, ?6, ?7, ?7) RETURNING *",
    )
    .bind(&new.id)
    .bind(user_id)
    .bind(item_id)
    .bind(&new.locator_json)
    .bind(&new.color)
    .bind(&new.note)
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(AddOutcome::Created(row))
}

/// What to change on an annotation. `Some(None)` clears the field.
#[derive(Debug, Clone, Default)]
pub struct AnnotationPatch {
    pub note: Option<Option<String>>,
    pub color: Option<Option<String>>,
}

/// Change the note and colour of a live annotation of the user. `None`: there is no such one.
pub async fn update(
    db: &Db,
    user_id: i64,
    id: &str,
    patch: &AnnotationPatch,
    now: i64,
) -> Result<Option<Annotation>> {
    let Some(current) = get(db, user_id, id).await? else {
        return Ok(None);
    };
    let note = patch.note.clone().unwrap_or(current.note);
    let color = patch.color.clone().unwrap_or(current.color);
    let row = sqlx::query_as(
        "UPDATE annotations SET note = ?, color = ?, updated_at = ?
         WHERE id = ? AND user_id = ? AND deleted_at IS NULL RETURNING *",
    )
    .bind(note)
    .bind(color)
    .bind(now)
    .bind(id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}

/// Delete a live annotation of the user (a tombstone stays). `false`: there is no such one.
pub async fn delete(db: &Db, user_id: i64, id: &str, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE annotations SET deleted_at = ?1, updated_at = ?1
         WHERE id = ?2 AND user_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(id)
    .bind(user_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The viewer's annotations changed at or after `since`, tombstones included, of items they may
/// see. Oldest change first.
pub async fn changed_since(db: &Db, access: &Access, since: i64) -> Result<Vec<Annotation>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.* FROM annotations a JOIN items i ON i.id = a.item_id
         WHERE a.user_id = ? AND a.updated_at >= ? AND {}
         ORDER BY a.updated_at, a.id",
        access.item_cond("i")
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
