//! The SQLite database: connection setup, embedded migrations and the repository functions.
//!
//! Queries are checked at run time (`sqlx::query` + `FromRow`), not by the compile-time macros
//! (ADR 0008), so every query has a test in `tests/`. One module per area: [`users`], [`devices`],
//! [`libraries`], [`works`] (works, authors, series), [`items`] (items and their files),
//! [`covers`] (cover rows and the cover files under the config folder), [`matching`] (match
//! state, candidates, provider records), [`edit`] (editing, locking, merging, splitting),
//! [`trash`] (deleted items) and [`invites`] (one-time invite links). Each
//! function takes a [`Db`]; the ones that write several rows do it in one transaction.
//!
//! Timestamps are unix seconds. Functions whose result depends on the clock take `now` as an
//! argument (every function that changes a work, item or file stores it in `updated_at`, which
//! sync relies on); plain `created_at` columns default to `unixepoch()` in SQL.

use std::path::Path;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

pub mod access;
pub mod annotations;
pub mod app_passwords;
pub mod authors;
pub mod catalog;
pub mod clippings;
pub mod collections;
pub mod comics;
pub mod covers;
pub mod dates;
pub mod devices;
pub mod edit;
pub mod ereaders;
pub mod filter;
pub mod genres;
pub mod hidden;
pub mod hidden_libraries;
pub mod invites;
pub mod items;
pub mod journal;
pub mod kosync;
pub mod libraries;
pub mod link;
pub mod matching;
pub mod progress;
pub mod quarantine;
pub mod reads;
pub mod reviews;
pub mod series;
pub mod settings;
pub mod similar;
pub mod stats;
pub mod trash;
pub mod users;
pub mod works;

pub use domain::{ContributorRole, ItemKind, LibraryKind, MediaKind, ReadingDirection, UserRole};

/// What the repository functions return on failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A UNIQUE or PRIMARY KEY constraint failed (e.g. the username is taken).
    #[error("already exists")]
    Conflict,
    /// A value was refused before it reached the database (a bad date, a rating out of range,
    /// ...). The text says what is wrong, for the person who sent it.
    #[error("{0}")]
    Invalid(String),
    /// Any other database error, including a constraint (FOREIGN KEY, CHECK) that failed.
    #[error(transparent)]
    Sqlx(sqlx::Error),
    #[error("cannot apply migrations: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        match &e {
            sqlx::Error::Database(db) if db.is_unique_violation() => Self::Conflict,
            _ => Self::Sqlx(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The key that orders titles and names without regard to case and accents: `works.sort_title`,
/// `series.sort_name` (migration 0024). Whoever stores a title or a series name stores it too.
pub(crate) fn sort_key(text: &str) -> String {
    domain::link::fold(text)
}

/// The migrations in `migrations/`, embedded in the binary.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Fill in the comparison key of the rows `select` returns (those where it is still missing).
/// Cheap when there is nothing to do: one indexed lookup. Safe to repeat after a crash.
async fn backfill_keys(
    pool: &SqlitePool,
    select: &'static str,
    update: &'static str,
    key: fn(&str) -> String,
) -> Result<()> {
    let rows: Vec<(i64, String)> = sqlx::query_as(select).fetch_all(pool).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    for (id, name) in rows {
        sqlx::query(update)
            .bind(key(&name))
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Store every age rating that is not a name of the scale in canonical form (migration 0009: ratings
/// used to be stored as the files wrote them, `R18 +`, `18+`, `Mature (17+)`). `NULL` stays `NULL`,
/// an explicit "Unknown" becomes `NULL`, text that cannot be read is kept (spaces collapsed) and
/// counts as restricted for users with an age limit. Cheap when there is nothing to do; safe to
/// repeat after a crash.
async fn backfill_age_ratings(pool: &SqlitePool) -> Result<()> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, age_rating FROM works
         WHERE age_rating IS NOT NULL AND age_rating NOT IN (SELECT value FROM json_each(?))",
    )
    .bind(works::canonical_age_names_json())
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    for (id, raw) in rows {
        let (stored, _) = domain::age::for_storage(Some(&raw));
        if stored.as_deref() == Some(raw.as_str()) {
            continue; // unreadable text, already tidy
        }
        // `updated_at` moves so that clients that cache works refetch the new text.
        sqlx::query("UPDATE works SET age_rating = ?, updated_at = unixepoch() WHERE id = ?")
            .bind(stored)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The most connections of the pool. Each has a thread of its own; SQLite lets one write at a
/// time anyway.
const MAX_CONNECTIONS: u32 = 5;
/// The page cache of one connection, in KiB.
const CACHE_KIB: u32 = 2000;
/// How many pages (of 4 KiB) gather in the WAL before they are copied into the database.
const WAL_PAGES: u32 = 4000;
/// How many rows a connection's thread may read ahead of whoever asked. With sqlx's default of 50
/// the two threads wait for each other again and again over a long answer (a sync, a selection).
const ROW_BUFFER: usize = 1000;

/// Handle to the database. Cheap to clone (it wraps a connection pool).
#[derive(Debug, Clone)]
pub struct Db {
    pool: SqlitePool,
}

impl Db {
    /// Open (and create if missing) the database file at `path`, then apply pending migrations.
    /// Uses the WAL journal, enforces foreign keys and waits up to 5 s on a locked database.
    ///
    /// At most [`MAX_CONNECTIONS`] connections, each with [`CACHE_KIB`] of page cache: the
    /// database's share of the memory budget (ADR 0018) stays near 10 MB however big it gets.
    /// (The file is not memory mapped.)
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            // Negative: a size in KiB, not a number of pages. SQLite's default, said out loud.
            .pragma("cache_size", format!("-{CACHE_KIB}"))
            // Copied into the database less often than by default (1000 pages): a page that changes
            // again and again is copied once, and the disk is made to finish less often.
            .pragma("wal_autocheckpoint", WAL_PAGES.to_string())
            // The WAL file keeps the size of the biggest write (an upgrade, a first scan) otherwise.
            .pragma("journal_size_limit", (WAL_PAGES * 4096).to_string())
            .row_buffer_size(ROW_BUFFER)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(MAX_CONNECTIONS)
            .connect_with(options)
            .await?;
        Self::migrated(pool).await
    }

    /// A private in-memory database for tests. It uses a single connection that is never closed,
    /// because every new connection to `:memory:` would be a different, empty database.
    ///
    /// Because there is only one connection, a test that holds a transaction (or any other
    /// borrowed connection) and then calls a repository function waits forever for that
    /// connection: a deadlock, not an error. Finish or drop the transaction first.
    pub async fn open_in_memory() -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;
        Self::migrated(pool).await
    }

    async fn migrated(pool: SqlitePool) -> Result<Self> {
        MIGRATOR.run(&pool).await?;
        let db = Self { pool: pool.clone() };
        genres::convert_pending(&db).await?;
        authors::fill_sort_names(&db).await?;
        genres::recompute_if_rules_changed(&db).await?;
        // Rows from before migration 0002 have no name key yet (SQL cannot compute it).
        backfill_keys(
            &pool,
            "SELECT id, name FROM authors WHERE name_key = ''",
            "UPDATE authors SET name_key = ? WHERE id = ?",
            domain::normalize_name,
        )
        .await?;
        backfill_keys(
            &pool,
            "SELECT id, name FROM series WHERE name_key = ''",
            "UPDATE series SET name_key = ? WHERE id = ?",
            domain::normalize_name,
        )
        .await?;
        // Rows from before migration 0015.
        backfill_keys(
            &pool,
            "SELECT id, title FROM works WHERE title_key IS NULL",
            "UPDATE works SET title_key = ? WHERE id = ?",
            domain::link::title_key,
        )
        .await?;
        // Rows from before migration 0024.
        backfill_keys(
            &pool,
            "SELECT id, title FROM works WHERE sort_title IS NULL",
            "UPDATE works SET sort_title = ? WHERE id = ?",
            sort_key,
        )
        .await?;
        backfill_keys(
            &pool,
            "SELECT id, name FROM series WHERE sort_name IS NULL",
            "UPDATE series SET sort_name = ? WHERE id = ?",
            sort_key,
        )
        .await?;
        backfill_age_ratings(&pool).await?;
        Ok(Self { pool })
    }

    /// The underlying pool, for queries that do not have a repository function yet.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Close all connections (flushes the WAL). Mostly useful in tests and at shutdown.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}
