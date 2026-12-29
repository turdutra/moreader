//! Annotations (PLAN.md F11, ADR 0014 and 0020): highlights and bookmarks, per user and item.
//! A highlight (ebooks) has a Readium Locator whose `text.highlight` is the marked text, a colour
//! and perhaps a note. A bookmark has an ebook locator, a comic locator
//! (`{"type":"comic","page":n,"pages":count}`, page 1-based like the progress locator) or an audio
//! locator (`{"type":"audio","position_s":s,"file_id":f}`). The locators are checked by the
//! caller; this module stores them.
//!
//! Deleting keeps a tombstone (`deleted_at`) for the changes feed. The ids are UUIDs chosen by
//! the client (so an offline device can create them), checked here only for length and shape.

use sqlx::FromRow;

use crate::access::Access;
use crate::{Db, Error, ItemKind, Result};

/// The most live annotations (of all kinds) one user may keep in one item.
pub const MAX_ANNOTATIONS_PER_ITEM: i64 = 5000;

/// Reading order inside one item: comic page, place in the book, or time in the audiobook.
/// Only one of the three exists in the locators of one item.
const BY_PLACE: &str = "COALESCE(json_extract(locator_json, '$.page'),
    json_extract(locator_json, '$.locations.totalProgression'),
    json_extract(locator_json, '$.locations.position'),
    json_extract(locator_json, '$.position_s')), created_at, id";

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

/// What [`add`] needs.
#[derive(Debug, Clone)]
pub struct NewAnnotation {
    pub id: String,
    /// `highlight` or `bookmark`.
    pub kind: &'static str,
    pub locator_json: String,
    /// The highlighted text and what surrounds it (highlights only).
    pub text_before: Option<String>,
    pub text: Option<String>,
    pub text_after: Option<String>,
    /// The page of a comic bookmark: there is at most one bookmark per page.
    pub comic_page: Option<i64>,
    pub color: Option<String>,
    pub note: Option<String>,
}

/// A comic page bookmark, what [`add_bookmark`] needs.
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

/// The user's live annotations of an item, in reading order; only those of `kind` if given.
pub async fn list(
    db: &Db,
    user_id: i64,
    item_id: i64,
    kind: Option<&str>,
) -> Result<Vec<Annotation>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM annotations
         WHERE user_id = ?1 AND item_id = ?2 AND deleted_at IS NULL AND (?3 IS NULL OR kind = ?3)
         ORDER BY {BY_PLACE}"
    )))
    .bind(user_id)
    .bind(item_id)
    .bind(kind)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// The user's live bookmarks of an item, in reading order (see [`list`]).
pub async fn bookmarks(db: &Db, user_id: i64, item_id: i64) -> Result<Vec<Annotation>> {
    list(db, user_id, item_id, Some("bookmark")).await
}

/// Bookmark a comic page: [`add`] with the page as the thing there is only one bookmark of.
pub async fn add_bookmark(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewBookmark,
    now: i64,
) -> Result<AddOutcome> {
    let new = NewAnnotation {
        id: new.id.clone(),
        kind: "bookmark",
        locator_json: new.locator_json.clone(),
        text_before: None,
        text: None,
        text_after: None,
        comic_page: Some(new.page),
        color: new.color.clone(),
        note: new.note.clone(),
    };
    add(db, user_id, item_id, &new, now).await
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

/// What [`add`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddOutcome {
    Created(Annotation),
    /// The user already had this annotation (the same id, or a bookmark on the same comic page);
    /// it is returned, with the new note and colour when they were given.
    Existing(Annotation),
}

/// Add an annotation of the user to an item. At most one live bookmark per comic page: a second
/// one on the same page returns the first ([`AddOutcome::Existing`]). The same id again (a retry,
/// or a deleted one coming back) updates that row. An id already used by another user's
/// annotation (or another item's, or another kind) is [`Error::Conflict`].
pub async fn add(
    db: &Db,
    user_id: i64,
    item_id: i64,
    new: &NewAnnotation,
    now: i64,
) -> Result<AddOutcome> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let by_id: Option<Annotation> = sqlx::query_as("SELECT * FROM annotations WHERE id = ?")
        .bind(&new.id)
        .fetch_optional(&mut *tx)
        .await?;
    let room = async |tx: &mut sqlx::SqliteConnection| -> Result<()> {
        let (count,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM annotations
             WHERE user_id = ? AND item_id = ? AND deleted_at IS NULL",
        )
        .bind(user_id)
        .bind(item_id)
        .fetch_one(tx)
        .await?;
        if count >= MAX_ANNOTATIONS_PER_ITEM {
            return Err(Error::Invalid(format!(
                "At most {MAX_ANNOTATIONS_PER_ITEM} annotations per item."
            )));
        }
        Ok(())
    };
    if let Some(found) = by_id {
        if found.user_id != user_id || found.item_id != item_id || found.kind != new.kind {
            return Err(Error::Conflict);
        }
        if found.deleted_at.is_some() {
            room(&mut tx).await?;
        }
        let row = sqlx::query_as(
            "UPDATE annotations SET deleted_at = NULL, locator_json = ?, text_before = ?,
                    text = ?, text_after = ?, color = COALESCE(?, color),
                    note = COALESCE(?, note), updated_at = ?
             WHERE id = ? RETURNING *",
        )
        .bind(&new.locator_json)
        .bind(&new.text_before)
        .bind(&new.text)
        .bind(&new.text_after)
        .bind(&new.color)
        .bind(&new.note)
        .bind(now)
        .bind(&new.id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(AddOutcome::Existing(row));
    }
    if let Some(page) = new.comic_page {
        let same_page: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM annotations
             WHERE user_id = ? AND item_id = ? AND kind = 'bookmark' AND deleted_at IS NULL
               AND CAST(json_extract(locator_json, '$.page') AS INTEGER) = ?",
        )
        .bind(user_id)
        .bind(item_id)
        .bind(page)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((found,)) = same_page {
            let row = sqlx::query_as(
                "UPDATE annotations SET color = COALESCE(?, color), note = COALESCE(?, note),
                        updated_at = ?
                 WHERE id = ? RETURNING *",
            )
            .bind(&new.color)
            .bind(&new.note)
            .bind(now)
            .bind(found)
            .fetch_one(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok(AddOutcome::Existing(row));
        }
    }
    room(&mut tx).await?;
    let row = sqlx::query_as(
        "INSERT INTO annotations (id, user_id, item_id, kind, locator_json, text_before, text,
                                  text_after, color, note, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11) RETURNING *",
    )
    .bind(&new.id)
    .bind(user_id)
    .bind(item_id)
    .bind(new.kind)
    .bind(&new.locator_json)
    .bind(&new.text_before)
    .bind(&new.text)
    .bind(&new.text_after)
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
    .fetch_all(db.pool())
    .await?
    .pop();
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
        access.kept_item_cond("i")
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// An annotation with the book it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct AnnotationWithWork {
    #[sqlx(flatten)]
    pub annotation: Annotation,
    pub work_id: i64,
    pub work_title: String,
    #[sqlx(try_from = "String")]
    pub item_kind: ItemKind,
}

/// One page of the viewer's live annotations of the items they may see, newest first, with how
/// many there are in all.
pub async fn page(
    db: &Db,
    access: &Access,
    limit: i64,
    offset: i64,
) -> Result<(i64, Vec<AnnotationWithWork>)> {
    let from = format!(
        "FROM annotations a JOIN items i ON i.id = a.item_id JOIN works w ON w.id = i.work_id
         WHERE a.user_id = ? AND a.deleted_at IS NULL AND {}",
        access.item_cond("i")
    );
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) {from}")))
        .bind(access.user_id)
        .fetch_one(db.pool())
        .await?;
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.*, w.id AS work_id, w.title AS work_title, i.kind AS item_kind {from}
         ORDER BY a.created_at DESC, a.id DESC LIMIT ? OFFSET ?"
    )))
    .bind(access.user_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(db.pool())
    .await?;
    Ok((total, rows))
}

/// The viewer's live annotations of one work, from the items they may see: item by item, each in
/// reading order.
pub async fn of_work(db: &Db, access: &Access, work_id: i64) -> Result<Vec<AnnotationWithWork>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.*, w.id AS work_id, w.title AS work_title, i.kind AS item_kind
         FROM annotations a JOIN items i ON i.id = a.item_id JOIN works w ON w.id = i.work_id
         WHERE a.user_id = ? AND i.work_id = ? AND a.deleted_at IS NULL AND {}
         ORDER BY a.item_id,
             COALESCE(json_extract(a.locator_json, '$.page'),
                      json_extract(a.locator_json, '$.locations.totalProgression'),
                      json_extract(a.locator_json, '$.locations.position'),
                      json_extract(a.locator_json, '$.position_s')),
             a.created_at, a.id",
        access.item_cond("i")
    )))
    .bind(access.user_id)
    .bind(work_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
