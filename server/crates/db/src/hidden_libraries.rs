//! The libraries a user chose to leave out of their own view (Settings, "Libraries"). Like a
//! hidden work ([`crate::hidden`]) this is a convenience, not a security boundary: what a user
//! may see is decided by [`crate::access`] alone, and the books of an unticked library still
//! open by id. Lists apply it through [`crate::access::Access::shown_cond`].

use std::collections::BTreeSet;

use crate::access::Access;
use crate::{Db, Error, Result};

/// The libraries the user left out, of those they may use now.
pub async fn list(db: &Db, access: &Access) -> Result<Vec<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT library_id FROM user_hidden_libraries WHERE user_id = ? ORDER BY library_id",
    )
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    Ok(ids
        .into_iter()
        .filter(|id| access.can_use_library(*id))
        .collect())
}

/// Replace the choice with `library_ids`. Each must be a library that exists and that the user
/// may use, otherwise nothing changes and [`Error::Invalid`] says so. Choices about libraries the
/// user cannot use now are kept, so that they come back with the access.
pub async fn set(db: &Db, access: &Access, library_ids: &[i64]) -> Result<()> {
    let wanted: BTreeSet<i64> = library_ids.iter().copied().collect();
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let existing: Vec<i64> = sqlx::query_scalar("SELECT id FROM libraries")
        .fetch_all(&mut *tx)
        .await?;
    let usable: BTreeSet<i64> = existing
        .into_iter()
        .filter(|id| access.can_use_library(*id))
        .collect();
    if !wanted.is_subset(&usable) {
        return Err(Error::Invalid("No such library.".to_owned()));
    }
    for id in &usable {
        let sql = if wanted.contains(id) {
            "INSERT OR IGNORE INTO user_hidden_libraries (user_id, library_id) VALUES (?, ?)"
        } else {
            "DELETE FROM user_hidden_libraries WHERE user_id = ? AND library_id = ?"
        };
        sqlx::query(sql)
            .bind(access.user_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
