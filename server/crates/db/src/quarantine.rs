//! Files the scanner must not read, because they crashed or hung it (ADR 0017). Only admins see
//! them: they name files of any library.

use sqlx::FromRow;

use crate::{Db, Result};

/// Why a file is set aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The process died while the file was being read.
    Crashed,
    /// The parser did not finish in time.
    TimedOut,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crashed => "crashed",
            Self::TimedOut => "timed_out",
        }
    }
}

impl TryFrom<String> for Reason {
    type Error = String;
    fn try_from(s: String) -> std::result::Result<Self, String> {
        match s.as_str() {
            "crashed" => Ok(Self::Crashed),
            "timed_out" => Ok(Self::TimedOut),
            other => Err(format!("unknown quarantine reason {other:?}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Quarantined {
    pub id: i64,
    pub library_id: i64,
    pub library_name: String,
    /// Relative to the library root, as the file system has it (not necessarily UTF-8).
    pub path: Vec<u8>,
    #[sqlx(try_from = "String")]
    pub reason: Reason,
    pub created_at: i64,
}

const SELECT: &str = "SELECT q.id, q.library_id, l.name AS library_name, q.path, q.reason,
                             q.created_at
                      FROM scan_quarantine q JOIN libraries l ON l.id = q.library_id";

/// Set a file aside. One already set aside keeps its id and takes the new reason. A library that
/// does not exist is ignored.
pub async fn add(db: &Db, library_id: i64, path: &[u8], reason: Reason, now: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO scan_quarantine (library_id, path, reason, created_at)
         SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM libraries WHERE id = ?1)
         ON CONFLICT (library_id, path) DO UPDATE
         SET reason = excluded.reason, created_at = excluded.created_at",
    )
    .bind(library_id)
    .bind(path)
    .bind(reason.as_str())
    .bind(now)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// The process died while reading the file with this content: count it. Returns how many times it
/// has now. A library that does not exist is ignored (0).
pub async fn count_crash(db: &Db, library_id: i64, fingerprint: &str) -> Result<i64> {
    let crashes: Option<i64> = sqlx::query_scalar(
        "INSERT INTO scan_crashes (library_id, fingerprint, crashes)
         SELECT ?1, ?2, 1 WHERE EXISTS (SELECT 1 FROM libraries WHERE id = ?1)
         ON CONFLICT (library_id, fingerprint) DO UPDATE
         SET crashes = scan_crashes.crashes + 1, updated_at = unixepoch()
         RETURNING crashes",
    )
    .bind(library_id)
    .bind(fingerprint)
    .fetch_all(db.pool())
    .await?
    .pop();
    Ok(crashes.unwrap_or(0))
}

/// Forget the crash counted for one file (it was set aside, or read since).
pub async fn forget_crash(db: &Db, library_id: i64, fingerprint: &str) -> Result<()> {
    sqlx::query("DELETE FROM scan_crashes WHERE library_id = ? AND fingerprint = ?")
        .bind(library_id)
        .bind(fingerprint)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// A scan of the library got through: whatever stopped the server before was not these files,
/// or was not them by themselves.
pub async fn forget_crashes(db: &Db, library_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM scan_crashes WHERE library_id = ?")
        .bind(library_id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// Up to `limit` entries, newest first.
pub async fn list(db: &Db, limit: i64) -> Result<Vec<Quarantined>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} ORDER BY q.created_at DESC, q.id DESC LIMIT ?"
    )))
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// The entries of one library.
pub async fn for_library(db: &Db, library_id: i64) -> Result<Vec<Quarantined>> {
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE q.library_id = ? ORDER BY q.id"
    )))
    .bind(library_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

pub async fn get(db: &Db, id: i64) -> Result<Option<Quarantined>> {
    let row = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE q.id = ?")))
        .bind(id)
        .fetch_optional(db.pool())
        .await?;
    Ok(row)
}

/// Forget an entry, so that the next scan reads the file. False if there is none.
pub async fn remove(db: &Db, id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM scan_quarantine WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}
