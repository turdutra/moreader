//! Accounts. Password hashing is not done here: callers pass the finished hash.

use sqlx::FromRow;

use crate::{Db, Error, Result, UserRole};

#[derive(Clone, PartialEq, Eq, FromRow)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
    #[sqlx(try_from = "String")]
    pub role: UserRole,
    pub created_at: i64,
    /// `all` or `some` (ADR 0014): `some` limits the user to the libraries of `user_libraries`.
    pub library_access: String,
    /// The highest age rating the user may see (a name of [`crate::access::AGE_SCALE`]), if any.
    pub max_age_rating: Option<String>,
    /// Works without a usable age rating stay visible under a limit.
    pub allow_unrated: bool,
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
            .field("library_access", &self.library_access)
            .field("max_age_rating", &self.max_age_rating)
            .field("allow_unrated", &self.allow_unrated)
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

/// What an admin may change about a user (ADR 0014). `None` leaves a field alone.
#[derive(Debug, Clone, Default)]
pub struct UserPatch {
    pub role: Option<UserRole>,
    /// `true` = `some` (only `library_ids`), `false` = `all`.
    pub limit_libraries: Option<bool>,
    /// Replaces the user's list of allowed libraries.
    pub library_ids: Option<Vec<i64>>,
    /// `Some(None)` removes the limit; `Some(Some(name))` sets it (a name of
    /// [`crate::access::AGE_SCALE`], any case).
    pub max_age_rating: Option<Option<String>>,
    pub allow_unrated: Option<bool>,
}

/// What [`update`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOutcome {
    Updated(Box<User>),
    NotFound,
    /// Refused: it would leave the server without an admin.
    LastAdmin,
}

/// Change a user's role and access in one transaction. A value that is not valid (an unknown age
/// rating, a library that does not exist) is [`Error::Invalid`] and nothing changes. Demoting the
/// last admin is refused ([`UpdateOutcome::LastAdmin`]).
pub async fn update(db: &Db, id: i64, patch: &UserPatch) -> Result<UpdateOutcome> {
    let max_age = match &patch.max_age_rating {
        None => None,
        Some(None) => Some(None),
        Some(Some(text)) => Some(Some(
            crate::access::canonical_age_rating(text)
                .ok_or_else(|| {
                    Error::Invalid(format!(
                        "{text:?} is not an age rating. Use one of: {}.",
                        crate::access::AGE_SCALE
                            .iter()
                            .map(|(n, _)| *n)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                })?
                .to_owned(),
        )),
    };
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = ?)")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Ok(UpdateOutcome::NotFound);
    }
    if let Some(role) = patch.role {
        let done = sqlx::query(
            "UPDATE users SET role = ?1 WHERE id = ?2
             AND (?1 = 'admin' OR role <> 'admin'
                  OR (SELECT COUNT(*) FROM users WHERE role = 'admin') > 1)",
        )
        .bind(role.as_str())
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(UpdateOutcome::LastAdmin);
        }
    }
    if let Some(limit) = patch.limit_libraries {
        sqlx::query("UPDATE users SET library_access = ? WHERE id = ?")
            .bind(if limit { "some" } else { "all" })
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(max_age) = max_age {
        sqlx::query("UPDATE users SET max_age_rating = ? WHERE id = ?")
            .bind(max_age)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(allow) = patch.allow_unrated {
        sqlx::query("UPDATE users SET allow_unrated = ? WHERE id = ?")
            .bind(allow)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(ids) = &patch.library_ids {
        sqlx::query("DELETE FROM user_libraries WHERE user_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for library_id in ids {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM libraries WHERE id = ?)")
                    .bind(library_id)
                    .fetch_one(&mut *tx)
                    .await?;
            if !exists {
                return Err(Error::Invalid(format!("There is no library {library_id}.")));
            }
            sqlx::query("INSERT OR IGNORE INTO user_libraries (user_id, library_id) VALUES (?, ?)")
                .bind(id)
                .bind(library_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    let user: User = sqlx::query_as("SELECT * FROM users WHERE id = ?")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(UpdateOutcome::Updated(Box::new(user)))
}
