//! One-time invite links (ADR 0021). Only the hash of a code is stored; every function here takes
//! the hash, never the code. An invite makes at most one account, always with the `user` role.

use std::collections::HashMap;

use sqlx::FromRow;

use crate::users::User;
use crate::{Db, Error, Result};

/// What an account made from an invite may see (ADR 0014), in the shape of the admin's user patch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InviteAccess {
    /// `true` = only `library_ids`, `false` = all libraries.
    pub limit_libraries: bool,
    /// Only with `limit_libraries`.
    pub library_ids: Vec<i64>,
    /// A name of [`crate::access::AGE_SCALE`] (any case), if the account has a limit.
    pub max_age_rating: Option<String>,
    /// Works without an age rating stay visible under the limit. `None`: no with a limit (like
    /// setting a user's first limit), and irrelevant without one.
    pub allow_unrated: Option<bool>,
}

/// An invite as the admin's list shows it. The code is not in it: it cannot be shown again.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Invite {
    pub id: i64,
    pub created_at: i64,
    pub expires_at: i64,
    pub used_at: Option<i64>,
    /// The admin who made it.
    pub created_by_name: String,
    /// The account made with it; `None` if unused or that account is gone.
    pub used_by_name: Option<String>,
    /// `all` or `some`.
    pub library_access: String,
    pub max_age_rating: Option<String>,
    pub allow_unrated: bool,
    #[sqlx(skip)]
    pub library_ids: Vec<i64>,
}

/// What [`create`] stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub id: i64,
    /// The access as it was stored: the age rating by its name on the scale, `allow_unrated`
    /// decided, the libraries sorted and without repeats.
    pub access: InviteAccess,
}

/// Store an invite that expires at `expires_at`. An unknown age rating, a library that does not
/// exist, or libraries without `limit_libraries` (which would silently grant all of them) is
/// [`Error::Invalid`].
pub async fn create(
    db: &Db,
    token_hash: &str,
    created_by: i64,
    access: &InviteAccess,
    now: i64,
    expires_at: i64,
) -> Result<Created> {
    let max_age_rating = match &access.max_age_rating {
        None => None,
        Some(text) => Some(
            crate::access::canonical_age_rating(text)
                .ok_or_else(|| Error::Invalid(format!("{text:?} is not an age rating.")))?
                .to_owned(),
        ),
    };
    let allow_unrated = access.allow_unrated.unwrap_or(max_age_rating.is_none());
    if !access.limit_libraries && !access.library_ids.is_empty() {
        return Err(Error::Invalid(
            "A list of libraries needs library_access \"some\".".to_owned(),
        ));
    }
    let mut library_ids = access.library_ids.clone();
    library_ids.sort_unstable();
    library_ids.dedup();

    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO invites (token_hash, created_by, created_at, expires_at, library_access,
                              max_age_rating, allow_unrated)
         VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(token_hash)
    .bind(created_by)
    .bind(now)
    .bind(expires_at)
    .bind(if access.limit_libraries {
        "some"
    } else {
        "all"
    })
    .bind(&max_age_rating)
    .bind(allow_unrated)
    .fetch_one(&mut *tx)
    .await?;
    for library_id in &library_ids {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM libraries WHERE id = ?)")
                .bind(library_id)
                .fetch_one(&mut *tx)
                .await?;
        if !exists {
            return Err(Error::Invalid(format!("There is no library {library_id}.")));
        }
        sqlx::query("INSERT INTO invite_libraries (invite_id, library_id) VALUES (?, ?)")
            .bind(id)
            .bind(library_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Created {
        id,
        access: InviteAccess {
            limit_libraries: access.limit_libraries,
            library_ids,
            max_age_rating,
            allow_unrated: Some(allow_unrated),
        },
    })
}

/// Every invite that is still stored, newest first.
pub async fn list(db: &Db) -> Result<Vec<Invite>> {
    let mut invites: Vec<Invite> = sqlx::query_as(
        "SELECT i.id, i.created_at, i.expires_at, i.used_at, c.username AS created_by_name,
                u.username AS used_by_name, i.library_access, i.max_age_rating, i.allow_unrated
         FROM invites i
         JOIN users c ON c.id = i.created_by
         LEFT JOIN users u ON u.id = i.used_by
         ORDER BY i.created_at DESC, i.id DESC",
    )
    .fetch_all(db.pool())
    .await?;
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT invite_id, library_id FROM invite_libraries ORDER BY invite_id, library_id",
    )
    .fetch_all(db.pool())
    .await?;
    let mut libraries: HashMap<i64, Vec<i64>> = HashMap::new();
    for (invite, library) in rows {
        libraries.entry(invite).or_default().push(library);
    }
    for invite in &mut invites {
        invite.library_ids = libraries.remove(&invite.id).unwrap_or_default();
    }
    Ok(invites)
}

/// What [`revoke`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeOutcome {
    Revoked,
    NotFound,
    /// Refused: somebody already made an account with it.
    Used,
}

/// Delete an invite that has not been used (open or expired).
pub async fn revoke(db: &Db, id: i64) -> Result<RevokeOutcome> {
    let done = sqlx::query("DELETE FROM invites WHERE id = ? AND used_at IS NULL")
        .bind(id)
        .execute(db.pool())
        .await?;
    if done.rows_affected() > 0 {
        return Ok(RevokeOutcome::Revoked);
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM invites WHERE id = ?)")
        .bind(id)
        .fetch_one(db.pool())
        .await?;
    Ok(if exists {
        RevokeOutcome::Used
    } else {
        RevokeOutcome::NotFound
    })
}

/// When the invite with this hash stops working, if it can be used at `now`. Unknown, used,
/// expired and revoked are all `None`.
pub async fn usable_until(db: &Db, token_hash: &str, now: i64) -> Result<Option<i64>> {
    let expires = sqlx::query_scalar(
        "SELECT expires_at FROM invites
         WHERE token_hash = ? AND used_at IS NULL AND expires_at > ?",
    )
    .bind(token_hash)
    .bind(now)
    .fetch_optional(db.pool())
    .await?;
    Ok(expires)
}

/// What [`redeem`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedeemOutcome {
    Redeemed(Box<User>),
    /// Unknown, used, expired or revoked.
    Unusable,
    /// Nothing changed: the invite is still unused.
    UsernameTaken,
}

/// Use the invite to create a `user` with its access, in one transaction. The invite is claimed by
/// a single `UPDATE ... WHERE used_at IS NULL`, so of two redeems at the same time exactly one
/// wins; if the account cannot be made (the name is taken) the claim is rolled back.
pub async fn redeem(
    db: &Db,
    token_hash: &str,
    username: &str,
    password_hash: &str,
    now: i64,
) -> Result<RedeemOutcome> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let claimed: Option<(i64, String, Option<String>, bool)> = sqlx::query_as(
        "UPDATE invites SET used_at = ?1
         WHERE token_hash = ?2 AND used_at IS NULL AND expires_at > ?1
         RETURNING id, library_access, max_age_rating, allow_unrated",
    )
    .bind(now)
    .bind(token_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((invite_id, library_access, max_age_rating, allow_unrated)) = claimed else {
        return Ok(RedeemOutcome::Unusable);
    };
    let inserted: std::result::Result<User, sqlx::Error> = sqlx::query_as(
        "INSERT INTO users (username, password_hash, role, library_access, max_age_rating,
                            allow_unrated)
         VALUES (?, ?, 'user', ?, ?, ?) RETURNING *",
    )
    .bind(username)
    .bind(password_hash)
    .bind(library_access)
    .bind(max_age_rating)
    .bind(allow_unrated)
    .fetch_one(&mut *tx)
    .await;
    let user = match inserted.map_err(Error::from) {
        Ok(user) => user,
        // Dropping the transaction gives the invite back.
        Err(Error::Conflict) => return Ok(RedeemOutcome::UsernameTaken),
        Err(e) => return Err(e),
    };
    sqlx::query(
        "INSERT INTO user_libraries (user_id, library_id)
         SELECT ?, library_id FROM invite_libraries WHERE invite_id = ?",
    )
    .bind(user.id)
    .bind(invite_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE invites SET used_by = ? WHERE id = ?")
        .bind(user.id)
        .bind(invite_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(RedeemOutcome::Redeemed(Box::new(user)))
}

/// Delete the invites that were used, or expired unused, before `cutoff`. Returns how many.
pub async fn purge(db: &Db, cutoff: i64) -> Result<u64> {
    let done = sqlx::query(
        "DELETE FROM invites
         WHERE (used_at IS NOT NULL AND used_at < ?1) OR (used_at IS NULL AND expires_at < ?1)",
    )
    .bind(cutoff)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected())
}
