//! The jobs that lay an ebook over its audiobook sentence by sentence, and what they found
//! (ADR 0040, level 2). The callers check that the user may see both items.

use sqlx::FromRow;

use crate::{Db, Result};

/// A job is given up when it was started this often and never ended.
pub const MAX_ATTEMPTS: i64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Queued,
    Running,
    Done,
    Doubtful,
    Failed,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Done => "done",
            Self::Doubtful => "doubtful",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "done" => Some(Self::Done),
            "doubtful" => Some(Self::Doubtful),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// A job, without its result.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Alignment {
    pub ebook_item_id: i64,
    pub audio_item_id: i64,
    pub state: String,
    pub language: String,
    pub run: i64,
    pub queued_at: i64,
    pub ebook_fingerprint: Option<String>,
    pub audio_fingerprint: Option<String>,
    pub matched: Option<f64>,
    pub error: Option<String>,
    pub made_at: Option<i64>,
}

const COLUMNS: &str = "ebook_item_id, audio_item_id, state, language, run, queued_at, \
     ebook_fingerprint, audio_fingerprint, matched, error, made_at";

pub async fn get(db: &Db, ebook_item_id: i64, audio_item_id: i64) -> Result<Option<Alignment>> {
    let sql =
        format!("SELECT {COLUMNS} FROM alignments WHERE ebook_item_id = ? AND audio_item_id = ?");
    let row = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(ebook_item_id)
        .bind(audio_item_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(row)
}

/// The result of a finished job.
pub async fn map(db: &Db, ebook_item_id: i64, audio_item_id: i64) -> Result<Option<String>> {
    let row: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT map_json FROM alignments WHERE ebook_item_id = ? AND audio_item_id = ?",
    )
    .bind(ebook_item_id)
    .bind(audio_item_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row.and_then(|r| r.0))
}

/// Queue a pair, in place of what was there. One that is queued or running stays as it is.
pub async fn enqueue(
    db: &Db,
    ebook_item_id: i64,
    audio_item_id: i64,
    language: &str,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO alignments (ebook_item_id, audio_item_id, state, language, run, queued_at)
         VALUES (?, ?, 'queued', ?, abs(random() % 1000000000000), ?)
         ON CONFLICT (ebook_item_id, audio_item_id) DO UPDATE SET
             state = 'queued', language = excluded.language, run = excluded.run, attempts = 0,
             queued_at = excluded.queued_at, ebook_fingerprint = NULL, audio_fingerprint = NULL,
             matched = NULL, error = NULL, map_json = NULL, made_at = NULL
         WHERE alignments.state NOT IN ('queued', 'running')",
    )
    .bind(ebook_item_id)
    .bind(audio_item_id)
    .bind(language)
    .bind(now)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Take the oldest queued job and mark it running.
pub async fn next(db: &Db) -> Result<Option<Alignment>> {
    let sql = format!(
        "UPDATE alignments SET state = 'running', attempts = attempts + 1
         WHERE (ebook_item_id, audio_item_id) = (
             SELECT ebook_item_id, audio_item_id FROM alignments WHERE state = 'queued'
             ORDER BY queued_at, run LIMIT 1)
         RETURNING {COLUMNS}"
    );
    let rows: Vec<Alignment> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .fetch_all(db.pool())
        .await?;
    Ok(rows.into_iter().next())
}

/// Note which files the running job reads.
pub async fn set_files(db: &Db, run: i64, ebook: &str, audio: &str) -> Result<()> {
    sqlx::query(
        "UPDATE alignments SET ebook_fingerprint = ?, audio_fingerprint = ?
         WHERE run = ? AND state = 'running'",
    )
    .bind(ebook)
    .bind(audio)
    .bind(run)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// `doubtful`: too few sentences were found.
    Made {
        doubtful: bool,
        matched: f64,
        map_json: String,
    },
    Failed(String),
}

/// Store the end of a running job; nothing if it was stopped or started anew meanwhile.
pub async fn finish(db: &Db, run: i64, outcome: &Outcome, now: i64) -> Result<()> {
    let (state, matched, map, error) = match outcome {
        Outcome::Made {
            doubtful,
            matched,
            map_json,
        } => {
            let state = if *doubtful {
                State::Doubtful
            } else {
                State::Done
            };
            (state, Some(*matched), Some(map_json.as_str()), None)
        }
        Outcome::Failed(error) => (State::Failed, None, None, Some(error.as_str())),
    };
    sqlx::query(
        "UPDATE alignments SET state = ?, matched = ?, map_json = ?, error = ?, made_at = ?
         WHERE run = ? AND state = 'running'",
    )
    .bind(state.as_str())
    .bind(matched)
    .bind(map)
    .bind(error)
    .bind(now)
    .bind(run)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Put a running job back in the queue, as if it had not been started: the server is stopping.
pub async fn put_back(db: &Db, run: i64) -> Result<()> {
    sqlx::query(
        "UPDATE alignments SET state = 'queued', attempts = 0 WHERE run = ? AND state = 'running'",
    )
    .bind(run)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// At startup: what the last process left running goes back in the queue, unless it was started
/// [`MAX_ATTEMPTS`] times and never ended.
pub async fn requeue_interrupted(db: &Db, error: &str, now: i64) -> Result<()> {
    sqlx::query(
        "UPDATE alignments SET state = 'failed', error = ?, made_at = ?
         WHERE state = 'running' AND attempts >= ?",
    )
    .bind(error)
    .bind(now)
    .bind(MAX_ATTEMPTS)
    .execute(db.pool())
    .await?;
    sqlx::query("UPDATE alignments SET state = 'queued' WHERE state = 'running'")
        .execute(db.pool())
        .await?;
    Ok(())
}

/// Use a doubtful result. `false` when the pair has none.
pub async fn accept(db: &Db, ebook_item_id: i64, audio_item_id: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE alignments SET state = 'done'
         WHERE ebook_item_id = ? AND audio_item_id = ? AND state = 'doubtful'",
    )
    .bind(ebook_item_id)
    .bind(audio_item_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn delete(db: &Db, ebook_item_id: i64, audio_item_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM alignments WHERE ebook_item_id = ? AND audio_item_id = ?")
        .bind(ebook_item_id)
        .bind(audio_item_id)
        .execute(db.pool())
        .await?;
    Ok(())
}
