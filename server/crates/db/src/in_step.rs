//! The maps that keep an ebook and its audiobook in step (ADR 0040), and which items of a book
//! can be paired.

use sqlx::FromRow;

use crate::access::Access;
use crate::{Db, ItemKind, Result};

/// An ebook or audiobook of a work, and when the user last used it.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Candidate {
    pub item_id: i64,
    /// `updated_at` of the user's position in it.
    pub used_at: Option<i64>,
}

/// The items of `kind` of a work that `access` may see and that are on disk: the one the user
/// used last first, then the others by their age in the library.
pub async fn candidates(
    db: &Db,
    access: &Access,
    work_id: i64,
    kind: ItemKind,
) -> Result<Vec<Candidate>> {
    let sql = format!(
        "SELECT i.id AS item_id, p.updated_at AS used_at FROM items i
         LEFT JOIN progress p ON p.item_id = i.id AND p.user_id = ?
         WHERE i.work_id = ? AND i.kind = ? AND i.missing_since IS NULL AND {}
         ORDER BY p.updated_at IS NULL, p.updated_at DESC, i.id",
        access.item_cond("i")
    );
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(access.user_id)
        .bind(work_id)
        .bind(kind.as_str())
        .fetch_all(db.pool())
        .await?;
    Ok(rows)
}

/// A stored map, or the note that there is none.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct StoredMap {
    pub ebook_fingerprint: String,
    pub audio_fingerprint: String,
    pub level: i64,
    pub map_json: Option<String>,
    pub made_at: i64,
}

impl StoredMap {
    /// Made from these files: otherwise it is made anew.
    pub fn is_of(&self, ebook_fingerprint: &str, audio_fingerprint: &str) -> bool {
        self.ebook_fingerprint == ebook_fingerprint && self.audio_fingerprint == audio_fingerprint
    }
}

/// What is stored of a pair. The caller has checked that the user may see both items.
pub async fn get(db: &Db, ebook_item_id: i64, audio_item_id: i64) -> Result<Option<StoredMap>> {
    let row = sqlx::query_as(
        "SELECT ebook_fingerprint, audio_fingerprint, level, map_json, made_at
         FROM in_step_maps WHERE ebook_item_id = ? AND audio_item_id = ?",
    )
    .bind(ebook_item_id)
    .bind(audio_item_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}

/// Keep a pair's map, in place of what was there. A map of a finer level made from the same
/// files stays.
pub async fn put(db: &Db, ebook_item_id: i64, audio_item_id: i64, map: &StoredMap) -> Result<()> {
    sqlx::query(
        "INSERT INTO in_step_maps (ebook_item_id, audio_item_id, ebook_fingerprint,
             audio_fingerprint, level, map_json, made_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (ebook_item_id, audio_item_id) DO UPDATE SET
             ebook_fingerprint = excluded.ebook_fingerprint,
             audio_fingerprint = excluded.audio_fingerprint,
             level = excluded.level, map_json = excluded.map_json, made_at = excluded.made_at
         WHERE excluded.level >= in_step_maps.level
             OR excluded.ebook_fingerprint <> in_step_maps.ebook_fingerprint
             OR excluded.audio_fingerprint <> in_step_maps.audio_fingerprint",
    )
    .bind(ebook_item_id)
    .bind(audio_item_id)
    .bind(&map.ebook_fingerprint)
    .bind(&map.audio_fingerprint)
    .bind(map.level)
    .bind(&map.map_json)
    .bind(map.made_at)
    .execute(db.pool())
    .await?;
    Ok(())
}
