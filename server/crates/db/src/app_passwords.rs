//! App passwords: secrets a user creates for third-party apps (OPDS readers, KOReader). Only
//! hashes are stored; the callers (the `api` crate) generate the secret and compute the hashes.

use sqlx::FromRow;

use crate::{Db, Result};

/// What an app password may be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// HTTP Basic on `/opds`.
    Opds,
    /// KOReader sync on `/koreader`.
    Kosync,
    /// Both.
    Any,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Opds => "opds",
            Self::Kosync => "kosync",
            Self::Any => "any",
        }
    }
}

impl std::str::FromStr for Purpose {
    type Err = ();
    fn from_str(s: &str) -> std::result::Result<Self, ()> {
        match s {
            "opds" => Ok(Self::Opds),
            "kosync" => Ok(Self::Kosync),
            "any" => Ok(Self::Any),
            _ => Err(()),
        }
    }
}

impl TryFrom<String> for Purpose {
    type Error = String;
    fn try_from(s: String) -> std::result::Result<Self, String> {
        s.parse().map_err(|()| format!("unknown purpose {s:?}"))
    }
}

impl Purpose {
    /// Whether a password with this purpose may be used for `wanted` (`Opds` or `Kosync`).
    pub fn allows(self, wanted: Purpose) -> bool {
        self == Self::Any || self == wanted
    }
}

#[derive(Clone, PartialEq, Eq, FromRow)]
pub struct AppPassword {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    #[sqlx(try_from = "String")]
    pub purpose: Purpose,
    pub secret_hash: String,
    pub kosync_key_hash: String,
    pub created_at: i64,
    pub last_used: Option<i64>,
}

// Not derived: the hashes must not end up in logs.
impl std::fmt::Debug for AppPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppPassword")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("name", &self.name)
            .field("purpose", &self.purpose)
            .field("hashes", &"<redacted>")
            .field("created_at", &self.created_at)
            .field("last_used", &self.last_used)
            .finish()
    }
}

/// Store a new app password. `secret_hash` must be unique ([`crate::Error::Conflict`] otherwise).
pub async fn create(
    db: &Db,
    user_id: i64,
    name: &str,
    purpose: Purpose,
    secret_hash: &str,
    kosync_key_hash: &str,
) -> Result<AppPassword> {
    let row = sqlx::query_as(
        "INSERT INTO app_passwords (user_id, name, purpose, secret_hash, kosync_key_hash)
         VALUES (?, ?, ?, ?, ?) RETURNING *",
    )
    .bind(user_id)
    .bind(name)
    .bind(purpose.as_str())
    .bind(secret_hash)
    .bind(kosync_key_hash)
    .fetch_all(db.pool())
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(row)
}

/// The app passwords of a user, newest first.
pub async fn list_for_user(db: &Db, user_id: i64) -> Result<Vec<AppPassword>> {
    let rows = sqlx::query_as("SELECT * FROM app_passwords WHERE user_id = ? ORDER BY id DESC")
        .bind(user_id)
        .fetch_all(db.pool())
        .await?;
    Ok(rows)
}

/// Revoke one, but only if it belongs to `user_id`. Returns false if there is no such password.
pub async fn delete_for_user(db: &Db, id: i64, user_id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM app_passwords WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Record a use at `now` (unix seconds).
pub async fn touch(db: &Db, id: i64, now: i64) -> Result<()> {
    sqlx::query("UPDATE app_passwords SET last_used = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// Revoke the app passwords (of every user) not used since `cutoff` (unix seconds); one that was
/// never used counts from when it was made. Returns how many were removed.
pub async fn delete_idle(db: &Db, cutoff: i64) -> Result<u64> {
    let done = sqlx::query("DELETE FROM app_passwords WHERE COALESCE(last_used, created_at) < ?")
        .bind(cutoff)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected())
}
