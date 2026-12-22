//! Hidden works (ADR 0014): a per-user "do not show me this" mark. It is a convenience, not a
//! security boundary (the user can unhide, and hiding says nothing about access), so it lives
//! apart from [`crate::access`]. A hidden work leaves the user's library grid, series pages,
//! Continue row, search, smart folders and OPDS feeds unless they ask for hidden works too.
//!
//! Unhiding keeps a tombstone (`deleted_at`) for the changes feed, like every synced row.

use sqlx::FromRow;

use crate::access::Access;
use crate::works::{WorkFilter, WorkPage};
use crate::{Db, Error, Result};

/// The most works one request may hide.
pub const MAX_PER_REQUEST: usize = 500;

/// Hide these works for the viewer. Every id must be a work they may see: otherwise nothing is
/// hidden and [`Error::Invalid`] says so (the API turns that into a 404, like any inaccessible
/// id). Hiding a work that is already hidden is fine. Returns the works that were newly hidden.
pub async fn hide(db: &Db, access: &Access, work_ids: &[i64], now: i64) -> Result<Vec<i64>> {
    if work_ids.len() > MAX_PER_REQUEST {
        return Err(Error::Invalid(format!(
            "At most {MAX_PER_REQUEST} works at a time."
        )));
    }
    let visible = access.visible_work_ids(db, work_ids).await?;
    if visible.len() != unique(work_ids).len() {
        return Err(Error::Invalid("No such work.".to_owned()));
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let mut added = Vec::new();
    for work_id in visible {
        // New row, or a tombstone coming back to life. An already hidden work is left alone.
        let done = sqlx::query(
            "INSERT INTO hidden_works (user_id, work_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT (user_id, work_id)
             DO UPDATE SET deleted_at = NULL, updated_at = excluded.updated_at
                WHERE hidden_works.deleted_at IS NOT NULL",
        )
        .bind(access.user_id)
        .bind(work_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() > 0 {
            added.push(work_id);
        }
    }
    tx.commit().await?;
    Ok(added)
}

fn unique(ids: &[i64]) -> std::collections::HashSet<i64> {
    ids.iter().copied().collect()
}

/// Unhide a work for the user. `false` if it was not hidden by them.
pub async fn unhide(db: &Db, user_id: i64, work_id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE hidden_works SET deleted_at = ?1, updated_at = ?1
         WHERE user_id = ?2 AND work_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(user_id)
    .bind(work_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Show these works again. Every id must be a work the viewer may see, as for [`hide`]; works
/// that are not hidden are ignored. Returns how many are shown again.
pub async fn unhide_many(db: &Db, access: &Access, work_ids: &[i64], now: i64) -> Result<u64> {
    if work_ids.len() > MAX_PER_REQUEST {
        return Err(Error::Invalid(format!(
            "At most {MAX_PER_REQUEST} works at a time."
        )));
    }
    let visible = access.visible_work_ids(db, work_ids).await?;
    if visible.len() != unique(work_ids).len() {
        return Err(Error::Invalid("No such work.".to_owned()));
    }
    let json = serde_json::to_string(&visible).unwrap_or_else(|_| "[]".to_owned());
    let done = sqlx::query(
        "UPDATE hidden_works SET deleted_at = ?1, updated_at = ?1
         WHERE user_id = ?2 AND work_id IN (SELECT value FROM json_each(?3))
           AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(access.user_id)
    .bind(json)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected())
}

/// Has the user hidden the work?
pub async fn is_hidden(db: &Db, user_id: i64, work_id: i64) -> Result<bool> {
    let found: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM hidden_works
                        WHERE user_id = ? AND work_id = ? AND deleted_at IS NULL)",
    )
    .bind(user_id)
    .bind(work_id)
    .fetch_one(db.pool())
    .await?;
    Ok(found)
}

/// The works the viewer hid (and may still see), by title.
pub async fn list(db: &Db, access: &Access, limit: i64, offset: i64) -> Result<WorkPage> {
    let filter = WorkFilter {
        hidden_only: true,
        include_hidden: true,
        ..WorkFilter::default()
    };
    crate::works::search(db, access, &filter, limit, offset).await
}

/// A hidden-works row in the changes feed.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct HiddenChange {
    pub work_id: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// The viewer's hidden-works rows changed at or after `since`, tombstones included, for works
/// they may see. Oldest change first.
pub async fn changed_since(db: &Db, access: &Access, since: i64) -> Result<Vec<HiddenChange>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT h.work_id, h.created_at, h.updated_at, h.deleted_at
         FROM hidden_works h JOIN works w ON w.id = h.work_id
         WHERE h.user_id = ? AND h.updated_at >= ? AND {}
         ORDER BY h.updated_at, h.work_id",
        access.work_cond("w")
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
