//! Metadata matching state (migration 0004): where each work is in the matching process, the
//! candidates a person can choose from, and what the providers said (`metadata_sources`).
//!
//! A work without a `work_match` row has not been looked at yet, which is the same as
//! [`MatchState::Unmatched`] with no failures. The matching service (the `matcher` crate) decides;
//! this module only stores.

use std::fmt;
use std::str::FromStr;

use sqlx::FromRow;

use crate::{Db, Result};

/// Where a work is in the matching process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatchState {
    /// Not matched (yet). The background job picks these up, when `next_attempt_at` allows.
    Unmatched,
    /// A candidate scored high enough and was applied without asking.
    AutoMatched,
    /// No candidate was good enough: a person must choose (the Inbox).
    NeedsReview,
    /// A person picked a candidate.
    Confirmed,
    /// A person said there is nothing to match. The background job leaves it alone.
    NoMatch,
}

impl MatchState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unmatched => "unmatched",
            Self::AutoMatched => "auto_matched",
            Self::NeedsReview => "needs_review",
            Self::Confirmed => "confirmed",
            Self::NoMatch => "no_match",
        }
    }
}

impl fmt::Display for MatchState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug)]
pub struct ParseMatchStateError(pub String);

impl fmt::Display for ParseMatchStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown match state {:?}", self.0)
    }
}

impl std::error::Error for ParseMatchStateError {}

impl FromStr for MatchState {
    type Err = ParseMatchStateError;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(match s {
            "unmatched" => Self::Unmatched,
            "auto_matched" => Self::AutoMatched,
            "needs_review" => Self::NeedsReview,
            "confirmed" => Self::Confirmed,
            "no_match" => Self::NoMatch,
            other => return Err(ParseMatchStateError(other.to_owned())),
        })
    }
}

impl TryFrom<String> for MatchState {
    type Error = ParseMatchStateError;
    fn try_from(s: String) -> std::result::Result<Self, Self::Error> {
        s.parse()
    }
}

/// The matching state of one work.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct WorkMatch {
    pub work_id: i64,
    #[sqlx(try_from = "String")]
    pub state: MatchState,
    pub score: Option<f64>,
    /// Failed attempts since the last success.
    pub attempts: i64,
    pub last_error: Option<String>,
    /// When the background job may try again (unix seconds).
    pub next_attempt_at: Option<i64>,
    pub updated_at: i64,
}

/// The state of a work, or `None` if it was never looked at.
pub async fn get_match(db: &Db, work_id: i64) -> Result<Option<WorkMatch>> {
    let m = sqlx::query_as("SELECT * FROM work_match WHERE work_id = ?")
        .bind(work_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(m)
}

/// Record the outcome of matching: the new state and score. Resets the failure count and error.
/// A work that does not exist is an error ([`crate::Error::Sqlx`], foreign key).
pub async fn set_match(
    db: &Db,
    work_id: i64,
    state: MatchState,
    score: Option<f64>,
    now: i64,
) -> Result<()> {
    let mut conn = db.pool().acquire().await?;
    set_match_conn(&mut conn, work_id, state, score, now).await
}

pub(crate) async fn set_match_conn(
    conn: &mut sqlx::SqliteConnection,
    work_id: i64,
    state: MatchState,
    score: Option<f64>,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO work_match (work_id, state, score, attempts, last_error, next_attempt_at,
                                updated_at)
         VALUES (?, ?, ?, 0, NULL, NULL, ?)
         ON CONFLICT (work_id) DO UPDATE
         SET state = excluded.state, score = excluded.score, attempts = 0, last_error = NULL,
             next_attempt_at = NULL, updated_at = excluded.updated_at",
    )
    .bind(work_id)
    .bind(state.as_str())
    .bind(score)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// A matching attempt failed (network, rate limit...). The work stays (or becomes) `unmatched`
/// and the failure count goes up; the background job tries again at `next_attempt_at`.
/// Returns the new failure count.
pub async fn record_failure(
    db: &Db,
    work_id: i64,
    error: &str,
    next_attempt_at: i64,
    now: i64,
) -> Result<i64> {
    let (attempts,): (i64,) = sqlx::query_as(
        "INSERT INTO work_match (work_id, state, score, attempts, last_error, next_attempt_at,
                                updated_at)
         VALUES (?1, 'unmatched', NULL, 1, ?2, ?3, ?4)
         ON CONFLICT (work_id) DO UPDATE
         SET state = 'unmatched', attempts = work_match.attempts + 1, last_error = ?2,
             next_attempt_at = ?3, updated_at = ?4
         RETURNING attempts",
    )
    .bind(work_id)
    .bind(error)
    .bind(next_attempt_at)
    .bind(now)
    .fetch_all(db.pool())
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(attempts)
}

/// Like [`record_failure`] without counting a failed attempt: for a work whose providers were not
/// (all) asked, because one of them is cooling down. Returns the attempts counted so far.
pub async fn postpone(
    db: &Db,
    work_id: i64,
    error: &str,
    next_attempt_at: i64,
    now: i64,
) -> Result<i64> {
    let (attempts,): (i64,) = sqlx::query_as(
        "INSERT INTO work_match (work_id, state, score, attempts, last_error, next_attempt_at,
             updated_at)
         VALUES (?1, 'unmatched', NULL, 0, ?2, ?3, ?4)
         ON CONFLICT (work_id) DO UPDATE
         SET state = 'unmatched', last_error = ?2, next_attempt_at = ?3, updated_at = ?4
         RETURNING attempts",
    )
    .bind(work_id)
    .bind(error)
    .bind(next_attempt_at)
    .bind(now)
    .fetch_all(db.pool())
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(attempts)
}

/// SQL: the work `w` may be looked up at the providers, that is, not all of its items are in
/// libraries that opted out of lookups (migration 0011). A work without items may be.
pub(crate) const LOOKUPS_ALLOWED: &str =
    "(NOT EXISTS (SELECT 1 FROM items o WHERE o.work_id = w.id)
     OR EXISTS (SELECT 1 FROM items o JOIN libraries l ON l.id = o.library_id
                WHERE o.work_id = w.id AND l.metadata_lookups = 1))";

/// SQL: the background job has business with the work `w` at all.
const MATCHABLE: &str = "EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id
     AND i.missing_since IS NULL AND i.kind <> 'comic')";

/// Whether anything about this work may be sent to a metadata provider.
pub async fn lookups_allowed(db: &Db, work_id: i64) -> Result<bool> {
    let allowed: Option<bool> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {LOOKUPS_ALLOWED} FROM works w WHERE w.id = ?"
    )))
    .bind(work_id)
    .fetch_optional(db.pool())
    .await?;
    // No such work: there is nothing to send.
    Ok(allowed.unwrap_or(true))
}

/// Up to `limit` works the background job should look at: never looked at, or `unmatched` and
/// due (`next_attempt_at` is empty or not after `now`). Oldest first. Works whose files are all
/// missing are left out (nothing to identify), and so are comics: the providers know books, and
/// would rename a manga volume after the wrong novel (ADR 0012). A person can still match one
/// by hand. Works of libraries that opted out of lookups are left out too.
pub async fn pending_works(db: &Db, now: i64, limit: i64) -> Result<Vec<i64>> {
    let ids = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT w.id FROM works w LEFT JOIN work_match m ON m.work_id = w.id
         WHERE (m.work_id IS NULL OR (m.state = 'unmatched'
                AND (m.next_attempt_at IS NULL OR m.next_attempt_at <= ?1)))
           AND {MATCHABLE} AND {LOOKUPS_ALLOWED}
         ORDER BY w.id LIMIT ?2"
    )))
    .bind(now)
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(ids)
}

/// When the next failed work becomes due (unix seconds), if any is waiting. Only works that
/// [`pending_works`] would then list: the job would otherwise wake for nothing, again and again.
pub async fn next_retry_at(db: &Db) -> Result<Option<i64>> {
    let at = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT MIN(m.next_attempt_at) FROM work_match m JOIN works w ON w.id = m.work_id
         WHERE m.state = 'unmatched' AND m.next_attempt_at IS NOT NULL
           AND {MATCHABLE} AND {LOOKUPS_ALLOWED}"
    )))
    .fetch_one(db.pool())
    .await?;
    Ok(at)
}

/// One candidate to store with [`replace_candidates`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewCandidate {
    pub provider: String,
    pub external_id: String,
    pub score: f64,
    /// The whole `metadata::Candidate` as JSON.
    pub candidate_json: String,
}

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct StoredCandidate {
    pub work_id: i64,
    pub provider: String,
    pub external_id: String,
    pub score: f64,
    pub candidate_json: String,
}

/// Replace the stored candidates of a work with `candidates` (any older ones go).
pub async fn replace_candidates(db: &Db, work_id: i64, candidates: &[NewCandidate]) -> Result<()> {
    let mut tx = db.pool().begin().await?;
    sqlx::query("DELETE FROM match_candidates WHERE work_id = ?")
        .bind(work_id)
        .execute(&mut *tx)
        .await?;
    for c in candidates {
        sqlx::query(
            "INSERT INTO match_candidates (work_id, provider, external_id, score, candidate_json)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (work_id, provider, external_id) DO UPDATE
             SET score = MAX(score, excluded.score), candidate_json = excluded.candidate_json",
        )
        .bind(work_id)
        .bind(&c.provider)
        .bind(&c.external_id)
        .bind(c.score)
        .bind(&c.candidate_json)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The stored candidates of a work, best first.
pub async fn candidates(db: &Db, work_id: i64) -> Result<Vec<StoredCandidate>> {
    let rows = sqlx::query_as(
        "SELECT * FROM match_candidates WHERE work_id = ?
         ORDER BY score DESC, provider, external_id",
    )
    .bind(work_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// One stored candidate.
pub async fn candidate(
    db: &Db,
    work_id: i64,
    provider: &str,
    external_id: &str,
) -> Result<Option<StoredCandidate>> {
    let row = sqlx::query_as(
        "SELECT * FROM match_candidates WHERE work_id = ? AND provider = ? AND external_id = ?",
    )
    .bind(work_id)
    .bind(provider)
    .bind(external_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}

/// Forget the stored candidates of a work.
pub async fn clear_candidates(db: &Db, work_id: i64) -> Result<()> {
    let mut conn = db.pool().acquire().await?;
    clear_candidates_conn(&mut conn, work_id).await
}

pub(crate) async fn clear_candidates_conn(
    conn: &mut sqlx::SqliteConnection,
    work_id: i64,
) -> Result<()> {
    sqlx::query("DELETE FROM match_candidates WHERE work_id = ?")
        .bind(work_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// A provider's record about a work.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct MetadataSource {
    pub id: i64,
    pub work_id: i64,
    pub provider: String,
    pub external_id: String,
    pub raw_json: String,
    pub fetched_at: i64,
    pub applied_at: Option<i64>,
}

/// Store what a provider said about a work (replacing the record of the same provider and
/// external id). `applied` marks it as applied to the work at `now`; otherwise a previous
/// `applied_at` is kept.
pub async fn upsert_source(
    db: &Db,
    work_id: i64,
    provider: &str,
    external_id: &str,
    raw_json: &str,
    applied: bool,
    now: i64,
) -> Result<()> {
    let mut conn = db.pool().acquire().await?;
    upsert_source_conn(
        &mut conn,
        work_id,
        provider,
        external_id,
        raw_json,
        applied,
        now,
    )
    .await
}

pub(crate) async fn upsert_source_conn(
    conn: &mut sqlx::SqliteConnection,
    work_id: i64,
    provider: &str,
    external_id: &str,
    raw_json: &str,
    applied: bool,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO metadata_sources (work_id, provider, external_id, raw_json, fetched_at,
                                       applied_at)
         VALUES (?1, ?2, ?3, ?4, ?5, CASE WHEN ?6 THEN ?5 END)
         ON CONFLICT (work_id, provider, external_id) DO UPDATE
         SET raw_json = excluded.raw_json, fetched_at = excluded.fetched_at,
             applied_at = CASE WHEN ?6 THEN excluded.applied_at ELSE applied_at END",
    )
    .bind(work_id)
    .bind(provider)
    .bind(external_id)
    .bind(raw_json)
    .bind(now)
    .bind(applied)
    .execute(conn)
    .await?;
    Ok(())
}

/// The records stored for a work, newest first.
pub async fn sources(db: &Db, work_id: i64) -> Result<Vec<MetadataSource>> {
    let rows = sqlx::query_as(
        "SELECT * FROM metadata_sources WHERE work_id = ? ORDER BY fetched_at DESC, id DESC",
    )
    .bind(work_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// How many works wait for a person (state `needs_review`): the badge in the admin menu.
pub async fn needs_review_count(db: &Db) -> Result<i64> {
    let n = sqlx::query_scalar("SELECT COUNT(*) FROM work_match WHERE state = 'needs_review'")
        .fetch_one(db.pool())
        .await?;
    Ok(n)
}

/// The works that need a review, oldest first, with their match rows.
pub async fn needs_review(db: &Db, limit: i64, offset: i64) -> Result<Vec<WorkMatch>> {
    let rows = sqlx::query_as(
        "SELECT * FROM work_match WHERE state = 'needs_review'
         ORDER BY updated_at, work_id LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// Who last applied a candidate to a work, and when (ADR 0022).
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Identified {
    /// The username; `None` when that account was deleted since.
    pub by: Option<String>,
    /// Unix seconds.
    pub at: i64,
}

/// The last identification of a work, or `None` if nobody identified it (or there is no such
/// work).
pub async fn identified(db: &Db, work_id: i64) -> Result<Option<Identified>> {
    let row = sqlx::query_as(
        "SELECT u.username AS by, w.last_identified_at AS at
         FROM works w LEFT JOIN users u ON u.id = w.last_identified_by
         WHERE w.id = ? AND w.last_identified_at IS NOT NULL",
    )
    .bind(work_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row)
}
