//! Accounts. Password hashing is not done here: callers pass the finished hash.

use sqlx::FromRow;

use crate::{Db, Result, UserRole};

#[derive(Clone, PartialEq, Eq, FromRow)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
    #[sqlx(try_from = "String")]
    pub role: UserRole,
    pub created_at: i64,
}

// Not derived: the password hash must not end up in logs or panic messages.
impl std::fmt::Debug for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("User")
            .field("id", &self.id)
            .field("username", &self.username)
            .field("password_hash", &"<redacted>")
            .field("role", &self.role)
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// Create a user and return it. Usernames are unique ignoring case: a second `Alice` after
/// `alice` gives [`crate::Error::Conflict`].
pub async fn create(db: &Db, username: &str, password_hash: &str, role: UserRole) -> Result<User> {
    let user = sqlx::query_as(
        "INSERT INTO users (username, password_hash, role) VALUES (?, ?, ?) RETURNING *",
    )
    .bind(username)
    .bind(password_hash)
    .bind(role.as_str())
    .fetch_one(db.pool())
    .await?;
    Ok(user)
}

/// Look a user up by name, ignoring case.
pub async fn find_by_username(db: &Db, username: &str) -> Result<Option<User>> {
    let user = sqlx::query_as("SELECT * FROM users WHERE username = ?")
        .bind(username)
        .fetch_optional(db.pool())
        .await?;
    Ok(user)
}

/// Number of users (zero means the first-run setup should create an admin).
pub async fn count(db: &Db) -> Result<i64> {
    let (n,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}

/// Look a user up by id.
pub async fn find_by_id(db: &Db, id: i64) -> Result<Option<User>> {
    let user = sqlx::query_as("SELECT * FROM users WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(user)
}

/// All users, oldest first.
pub async fn list(db: &Db) -> Result<Vec<User>> {
    let users = sqlx::query_as("SELECT * FROM users ORDER BY id")
        .fetch_all(db.pool())
        .await?;
    Ok(users)
}

/// Number of users with the admin role.
pub async fn count_admins(db: &Db) -> Result<i64> {
    let (n,) = sqlx::query_as("SELECT COUNT(*) FROM users WHERE role = 'admin'")
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}

/// Create a user only if the table is empty, in one statement (so two concurrent first-run
/// requests cannot both succeed). Returns `None` when there already is a user.
pub async fn create_if_empty(
    db: &Db,
    username: &str,
    password_hash: &str,
    role: UserRole,
) -> Result<Option<User>> {
    let user = sqlx::query_as(
        "INSERT INTO users (username, password_hash, role)
         SELECT ?, ?, ? WHERE NOT EXISTS (SELECT 1 FROM users)
         RETURNING *",
    )
    .bind(username)
    .bind(password_hash)
    .bind(role.as_str())
    .fetch_optional(db.pool())
    .await?;
    Ok(user)
}

/// Replace a user's password hash. Returns false if the user does not exist.
pub async fn set_password(db: &Db, id: i64, password_hash: &str) -> Result<bool> {
    let done = sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(password_hash)
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// What [`delete`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteOutcome {
    Deleted,
    NotFound,
    /// Refused: the user is the only admin left.
    LastAdmin,
}

/// Delete a user (their devices go with them), unless they are the last admin. The check and the
/// delete are one statement, so two admins deleting each other cannot leave the server without one.
pub async fn delete(db: &Db, id: i64) -> Result<DeleteOutcome> {
    let done = sqlx::query(
        "DELETE FROM users WHERE id = ?1
         AND (role <> 'admin' OR (SELECT COUNT(*) FROM users WHERE role = 'admin') > 1)",
    )
    .bind(id)
    .execute(db.pool())
    .await?;
    if done.rows_affected() > 0 {
        return Ok(DeleteOutcome::Deleted);
    }
    Ok(if find_by_id(db, id).await?.is_some() {
        DeleteOutcome::LastAdmin
    } else {
        DeleteOutcome::NotFound
    })
}
