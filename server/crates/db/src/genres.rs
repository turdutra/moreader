//! Genres and tags (ADR 0026): what each source said (`work_genre_sources`), the lists computed
//! from it (`works.genres`, `works.tags`) and the one-off fill of older works (`genre_backfill`).

use domain::genre::{Source, classify, merge};
use sqlx::SqliteConnection;

use crate::works::string_array_json;
use crate::{Db, Result};

/// Compute `genres` and `tags` of a work from its sources. A locked list stays; `updated_at`
/// moves only when something changes.
pub(crate) async fn recompute(conn: &mut SqliteConnection, work_id: i64, now: i64) -> Result<()> {
    let Some(locked): Option<String> =
        sqlx::query_scalar("SELECT locked_fields FROM works WHERE id = ?")
            .bind(work_id)
            .fetch_optional(&mut *conn)
            .await?
    else {
        return Ok(());
    };
    let locked = crate::edit::parse_locked(&locked);
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT source, terms FROM work_genre_sources WHERE work_id = ?")
            .bind(work_id)
            .fetch_all(&mut *conn)
            .await?;
    let sources: Vec<_> = rows
        .iter()
        .filter_map(|(source, terms)| {
            let terms: Vec<String> = serde_json::from_str(terms).unwrap_or_default();
            Some((Source::parse(source)?, classify(&terms)))
        })
        .collect();
    let found = merge(&sources);
    let genres: Vec<String> = found.genres.iter().map(|g| (*g).to_owned()).collect();
    let genres = (!locked.iter().any(|l| l == "genres")).then(|| string_array_json(&genres));
    let tags = (!locked.iter().any(|l| l == "tags")).then(|| string_array_json(&found.tags));
    sqlx::query(
        "UPDATE works SET genres = COALESCE(?1, genres), tags = COALESCE(?2, tags), updated_at = ?3
         WHERE id = ?4 AND (genres <> COALESCE(?1, genres) OR tags <> COALESCE(?2, tags))",
    )
    .bind(genres)
    .bind(tags)
    .bind(now)
    .bind(work_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Record what `source` says about a work (no terms: it says nothing).
pub(crate) async fn set_source(
    conn: &mut SqliteConnection,
    work_id: i64,
    source: Source,
    terms: &[String],
) -> Result<()> {
    if terms.is_empty() {
        sqlx::query("DELETE FROM work_genre_sources WHERE work_id = ? AND source = ?")
            .bind(work_id)
            .bind(source.as_str())
            .execute(conn)
            .await?;
    } else {
        sqlx::query(
            "INSERT INTO work_genre_sources (work_id, source, terms) VALUES (?, ?, ?)
             ON CONFLICT (work_id, source) DO UPDATE SET terms = excluded.terms",
        )
        .bind(work_id)
        .bind(source.as_str())
        .bind(string_array_json(terms))
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Record the file's words unless the work has some already (a second format of the book).
pub(crate) async fn add_file_terms(
    conn: &mut SqliteConnection,
    work_id: i64,
    terms: &[String],
) -> Result<()> {
    let terms: Vec<String> = terms
        .iter()
        .filter(|t| !t.trim().is_empty())
        .cloned()
        .collect();
    if !terms.is_empty() {
        sqlx::query(
            "INSERT OR IGNORE INTO work_genre_sources (work_id, source, terms) VALUES (?, 'file', ?)",
        )
        .bind(work_id)
        .bind(string_array_json(&terms))
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Forget what the providers said (another book was picked).
pub(crate) async fn clear_providers(conn: &mut SqliteConnection, work_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM work_genre_sources WHERE work_id = ? AND source <> 'file'")
        .bind(work_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Give `into` the sources of `from` it does not have itself.
pub(crate) async fn move_sources(conn: &mut SqliteConnection, from: i64, into: i64) -> Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO work_genre_sources (work_id, source, terms)
         SELECT ?, source, terms FROM work_genre_sources WHERE work_id = ?",
    )
    .bind(into)
    .bind(from)
    .execute(conn)
    .await?;
    Ok(())
}

/// Take the work off the fill list.
pub(crate) async fn filled(conn: &mut SqliteConnection, work_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM genre_backfill WHERE work_id = ?")
        .bind(work_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Turn the free text of works from before migration 0019 into slugs and clean tags. Run at
/// every start: cheap once the fill is done, and harmless to repeat.
pub(crate) async fn convert_pending(db: &Db) -> Result<()> {
    let ids = pending_local(db).await?;
    if ids.is_empty() {
        return Ok(());
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for id in ids {
        recompute(&mut tx, id, unix_now()).await?;
    }
    tx.commit().await?;
    Ok(())
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The works whose stored records have not been looked at yet.
pub async fn pending_local(db: &Db) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT work_id FROM genre_backfill WHERE stage = 'local' ORDER BY work_id",
    )
    .fetch_all(db.pool())
    .await?)
}

/// Finish the local step of a work with what its stored records have. `stored`: a source and its
/// terms. Without any, and with a record to start from, the work moves on to the `ask` step.
/// One transaction: an interrupted fill has each work either done or not.
pub async fn finish_local(
    db: &Db,
    work_id: i64,
    stored: &[(Source, Vec<String>)],
    now: i64,
) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for (source, terms) in stored.iter().filter(|(_, t)| !t.is_empty()) {
        set_source(&mut tx, work_id, *source, terms).await?;
    }
    recompute(&mut tx, work_id, now).await?;
    let ask: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM work_genre_sources WHERE work_id = ?1 AND source <> 'file')
            AND EXISTS (SELECT 1 FROM metadata_sources WHERE work_id = ?1
                        AND applied_at IS NOT NULL)",
    )
    .bind(work_id)
    .fetch_one(&mut *tx)
    .await?;
    if ask {
        sqlx::query("UPDATE genre_backfill SET stage = 'ask' WHERE work_id = ?")
            .bind(work_id)
            .execute(&mut *tx)
            .await?;
    } else {
        filled(&mut tx, work_id).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The next work to ask the providers about, if one is due: never one whose libraries all opted
/// out of lookups.
pub async fn next_to_ask(db: &Db, now: i64) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT b.work_id FROM genre_backfill b JOIN works w ON w.id = b.work_id
         WHERE b.stage = 'ask' AND (b.next_attempt_at IS NULL OR b.next_attempt_at <= ?)
           AND {}
         ORDER BY b.attempts, b.work_id LIMIT 1",
        crate::matching::LOOKUPS_ALLOWED
    )))
    .bind(now)
    .fetch_optional(db.pool())
    .await?)
}

/// The answer of the `ask` step: record what was found (possibly nothing) and finish the work.
pub async fn finish_ask(
    db: &Db,
    work_id: i64,
    found: &[(Source, Vec<String>)],
    now: i64,
) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for (source, terms) in found.iter().filter(|(_, t)| !t.is_empty()) {
        set_source(&mut tx, work_id, *source, terms).await?;
    }
    recompute(&mut tx, work_id, now).await?;
    filled(&mut tx, work_id).await?;
    tx.commit().await?;
    Ok(())
}

/// The providers could not be asked: try again at `retry_at`. After `max` failures the work is
/// left as it is.
pub async fn postpone_ask(db: &Db, work_id: i64, retry_at: i64, max: i64) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(
        "UPDATE genre_backfill SET attempts = attempts + 1, next_attempt_at = ?
         WHERE work_id = ?",
    )
    .bind(retry_at)
    .bind(work_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM genre_backfill WHERE work_id = ? AND attempts >= ?")
        .bind(work_id)
        .bind(max)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
