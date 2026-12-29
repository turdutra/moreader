//! Signed-in devices: one row per browser or phone, holding a hash of its session token.

use sqlx::FromRow;

use crate::{Db, Result};

#[derive(Clone, PartialEq, Eq, FromRow)]
pub struct Device {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub token_hash: String,
    pub created_at: i64,
    pub last_seen: i64,
}

// Not derived: the token hash must not end up in logs or panic messages.
impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Device")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("name", &self.name)
            .field("token_hash", &"<redacted>")
            .field("created_at", &self.created_at)
            .field("last_seen", &self.last_seen)
            .finish()
    }
}

/// Register a device. `token_hash` must be unique (otherwise [`crate::Error::Conflict`]).
pub async fn create(db: &Db, user_id: i64, name: &str, token_hash: &str) -> Result<Device> {
    let device = sqlx::query_as(
        "INSERT INTO devices (user_id, name, token_hash) VALUES (?, ?, ?) RETURNING *",
    )
    .bind(user_id)
    .bind(name)
    .bind(token_hash)
    .fetch_all(db.pool())
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(device)
}

/// Like [`create`], but only while the user's password hash is still `password_hash`, in one
/// statement: a sign-in that verified the old password while the password was being reset gets no
/// session. `None` when the password (or the user) is gone.
pub async fn create_if_password_unchanged(
    db: &Db,
    user_id: i64,
    name: &str,
    token_hash: &str,
    password_hash: &str,
) -> Result<Option<Device>> {
    let device = sqlx::query_as(
        "INSERT INTO devices (user_id, name, token_hash)
         SELECT ?1, ?2, ?3 FROM users WHERE id = ?1 AND password_hash = ?4
         RETURNING *",
    )
    .bind(user_id)
    .bind(name)
    .bind(token_hash)
    .bind(password_hash)
    .fetch_all(db.pool())
    .await?
    .pop();
    Ok(device)
}

pub async fn find_by_token_hash(db: &Db, token_hash: &str) -> Result<Option<Device>> {
    let device = sqlx::query_as("SELECT * FROM devices WHERE token_hash = ?")
        .bind(token_hash)
        .fetch_optional(db.pool())
        .await?;
    Ok(device)
}

/// Record that the device was used at `now` (unix seconds). Returns false if it does not exist.
pub async fn touch(db: &Db, id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query("UPDATE devices SET last_seen = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Sign a device out. Returns false if it did not exist.
pub async fn delete(db: &Db, id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM devices WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// The devices of one user, most recently used first.
pub async fn list_for_user(db: &Db, user_id: i64) -> Result<Vec<Device>> {
    let devices =
        sqlx::query_as("SELECT * FROM devices WHERE user_id = ? ORDER BY last_seen DESC, id DESC")
            .bind(user_id)
            .fetch_all(db.pool())
            .await?;
    Ok(devices)
}

/// Sign out one device, but only if it belongs to `user_id`. Returns false if there is no such
/// device for that user.
pub async fn delete_for_user(db: &Db, id: i64, user_id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM devices WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Sign out every device of the user except `keep_id`. Returns how many were removed.
pub async fn delete_others(db: &Db, user_id: i64, keep_id: i64) -> Result<u64> {
    let done = sqlx::query("DELETE FROM devices WHERE user_id = ? AND id <> ?")
        .bind(user_id)
        .bind(keep_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected())
}

/// Sign out every device of the user. Returns how many were removed.
pub async fn delete_all(db: &Db, user_id: i64) -> Result<u64> {
    let done = sqlx::query("DELETE FROM devices WHERE user_id = ?")
        .bind(user_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected())
}

/// Delete the sessions (of every user) last used before `cutoff` (unix seconds). Returns how many
/// were removed.
pub async fn delete_idle(db: &Db, cutoff: i64) -> Result<u64> {
    let done = sqlx::query("DELETE FROM devices WHERE last_seen < ?")
        .bind(cutoff)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected())
}
