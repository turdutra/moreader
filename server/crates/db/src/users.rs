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
