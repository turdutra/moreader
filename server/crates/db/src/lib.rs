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
//! A statement with `RETURNING` outside of a transaction is fetched with `fetch_all`, never with
//! `fetch_one` or `fetch_optional`: those stop at the first row, and sqlx does not say when the commit
//! after it fails, so a write that a full disk refused would look done (`tests/commits.rs`).
//!
//! Timestamps are unix seconds. Functions whose result depends on the clock take `now` as an
//! argument (every function that changes a work, item or file stores it in `updated_at`, which
//! sync relies on); plain `created_at` columns default to `unixepoch()` in SQL.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

pub mod access;
pub mod alignments;
pub mod annotations;
pub mod app_passwords;
pub mod authors;
pub mod catalog;
pub mod chapters;
pub mod clippings;
pub mod collections;
pub mod comics;
pub mod covers;
pub mod dates;
pub mod devices;
pub mod duplicates;
pub mod edit;
pub mod ereaders;
pub mod filter;
pub mod fonts;
pub mod genres;
pub mod hidden;
pub mod hidden_libraries;
pub mod history;
pub mod imports;
pub mod in_step;
pub mod invites;
pub mod items;
pub mod journal;
pub mod kosync;
pub mod libraries;
pub mod library;
pub mod link;
pub mod matching;
pub mod progress;
pub mod quarantine;
pub mod reads;
pub mod repeated;
pub mod reviews;
pub mod series;
pub mod settings;
pub mod similar;
pub mod stats;
pub mod trash;
pub mod users;
pub mod words;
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

/// SQLite's result codes for a write that the disk refused (the extended ones by their low byte).
const SQLITE_READONLY: i64 = 8;
const SQLITE_FULL: i64 = 13;
const SQLITE_BUSY: i64 = 5;
const SQLITE_IOERR_WRITE: i64 = 778;

impl Error {
    /// The result code SQLite gave, if the error is one of SQLite's.
    fn sqlite_code(&self) -> Option<i64> {
        match self {
            Self::Sqlx(sqlx::Error::Database(e)) => e.code()?.parse().ok(),
            _ => None,
        }
    }

    /// Nothing can be written now: the disk (or its quota) is full, or read-only. Reading still
    /// works, so whatever only notes something in passing should go on without it.
    pub fn cannot_write(&self) -> bool {
        self.sqlite_code().is_some_and(|code| {
            matches!(code & 0xff, SQLITE_READONLY | SQLITE_FULL) || code == SQLITE_IOERR_WRITE
        })
    }

    /// The database was in use for longer than a request waits: trying again may do.
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Sqlx(sqlx::Error::PoolTimedOut))
            || self
                .sqlite_code()
                .is_some_and(|code| code & 0xff == SQLITE_BUSY)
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

/// How far behind the clock the `server_time` of a sync answer is, in seconds.
///
/// A write takes its `changed_at` from the clock *before* it may wait for SQLite's write lock
/// (up to the 5 s busy timeout), so it can commit after a sync answered with a `server_time`
/// that is already later than its `changed_at`; a device that then syncs from that `server_time`
/// would never see the row. Answering with `now - SYNC_MARGIN_SECS` makes sure every write that
/// is still waiting, or has just committed, has `changed_at >= server_time`. Clients that sync
/// from it get some rows twice, which is harmless (they merge by `updated_at`).
pub const SYNC_MARGIN_SECS: i64 = 5;

/// The time to give out in a sync answer now: [`SYNC_MARGIN_SECS`] behind the clock, never below 0.
pub fn sync_time() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    (now - SYNC_MARGIN_SECS).max(0)
}

/// Make the database file, if there is none, with mode 0600.
fn create_private(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(e),
        _ => Ok(()),
    }
}

/// Handle to the database. Cheap to clone (it wraps a connection pool).
#[derive(Debug, Clone)]
pub struct Db {
    pool: SqlitePool,
    history: Arc<history::History>,
}

impl Db {
    /// Open (and create if missing) the database file at `path`, then apply pending migrations.
    /// Uses the WAL journal, enforces foreign keys and waits up to 5 s on a locked database.
    ///
    /// At most [`MAX_CONNECTIONS`] connections, each with [`CACHE_KIB`] of page cache: the
    /// database's share of the memory budget (ADR 0018) stays near 10 MB however big it gets.
    /// (The file is not memory mapped.)
    ///
    /// A new file can be read by the server's user only: it holds password hashes and what people
    /// read. (SQLite gives the files next to it the same mode.) That of an existing one is kept.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Err(e) = create_private(path) {
            return Err(Error::Sqlx(sqlx::Error::Io(e)));
        }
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
        let db = Self {
            history: Arc::new(history::History::begin(&pool, sync_time()).await?),
            pool: pool.clone(),
        };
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
        Ok(db)
    }

    /// Wait until everything committed so far is on the disk. A commit does not wait for that
    /// (`synchronous = NORMAL`), which is fine for a database that agrees with itself after a power
    /// cut; this is for a row that something outside of the database is about to rely on.
    pub async fn sync_to_disk(&self) -> Result<()> {
        for _ in 0..20 {
            // It syncs the WAL, copies it into the database and syncs that. Whoever reads an older
            // state, or does the same just now, keeps it from doing all: then again.
            let (busy, frames, copied): (i64, i64, i64) =
                sqlx::query_as("PRAGMA wal_checkpoint(PASSIVE)")
                    .fetch_one(&self.pool)
                    .await?;
            if busy == 0 && frames == copied {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tracing::warn!("the database is in use: cannot make sure that it is all on the disk");
        Ok(())
    }

    /// Which times this database gave to the devices that sync (ADR 0038).
    pub fn history(&self) -> &history::History {
        &self.history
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
