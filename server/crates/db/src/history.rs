//! Which times this database gave to the devices that sync (ADR 0038), to notice that it was restored
//! from an older copy.
//!
//! A device syncs from the `server_time` of its last answer. After a restore the devices come with
//! times that this database never gave: it was not running then, as far as it knows. So it keeps the
//! *gaps* between its runs: from the last time it can have given ([`AHEAD_SECS`]) to its next start.
//! An ordinary restart leaves a gap too, and nobody has a time from it.

use std::sync::{Mutex, PoisonError};

use sqlx::SqlitePool;

use crate::{Db, Result};

/// How far ahead of the times given out the stored end is moved, in seconds: how often a server that
/// is synced with writes it, and how much of a lost history is not noticed.
const AHEAD_SECS: i64 = 60;
/// The stored end can be ahead of the clock by [`AHEAD_SECS`]; much more means that the clock was wrong.
const WRONG_CLOCK_SECS: i64 = 3600;

/// SQL: the highest item and work id there ever was.
const KNOWN_IDS: &str = "SELECT MAX(COALESCE((SELECT MAX(id) FROM items), 0),
                                    COALESCE((SELECT MAX(item_id) FROM deleted_items), 0)),
                                COALESCE((SELECT MAX(id) FROM works), 0)";

/// What the database still knows for sure of a history that was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restored {
    /// Everything written up to this time is there (unix seconds); later rows may be.
    pub known_until: i64,
    /// Items and works up to these ids are the same books as before. A higher id may have been
    /// another book's.
    pub known_item: i64,
    pub known_work: i64,
}

#[derive(Debug, Clone, Copy, sqlx::FromRow)]
struct Gap {
    after_time: i64,
    before_time: i64,
    known_item: i64,
    known_work: i64,
}

impl Gap {
    fn holds(&self, time: i64) -> bool {
        self.after_time < time && time < self.before_time
    }

    async fn store(&self, tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> Result<()> {
        sqlx::query(
            "INSERT INTO sync_gaps (after_time, before_time, known_item, known_work)
             VALUES (?, ?, ?, ?)
             -- Started again before anybody synced. Books found by the run in between have ids
             -- that a lost history may have given to others.
             ON CONFLICT (after_time) DO UPDATE SET before_time = excluded.before_time",
        )
        .bind(self.after_time)
        .bind(self.before_time)
        .bind(self.known_item)
        .bind(self.known_work)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }
}

#[derive(Debug, Default)]
struct State {
    /// No later time was given out.
    until: i64,
    gaps: Vec<Gap>,
    /// The gap before this run, when it could not be stored at the start.
    unsaved: Option<Gap>,
}

/// The times given out, in memory (every request of the app asks) and in the database.
#[derive(Debug, Default)]
pub struct History {
    state: Mutex<State>,
}

impl History {
    /// The server starts, and the first time it gives out is `first` or later.
    ///
    /// It starts also when nothing can be written (a full disk): a restore is then noticed by this run
    /// as always, and the gap is stored as soon as something can be ([`give_out`]).
    pub(crate) async fn begin(pool: &SqlitePool, first: i64) -> Result<Self> {
        match Self::note_start(pool, first).await {
            Err(e) if e.cannot_write() || e.is_busy() => {
                tracing::warn!(error = %e, "cannot note that the server started");
                Self::as_stored(pool, first).await
            }
            done => done,
        }
    }

    /// What [`Self::note_start`] would store, kept in memory only.
    async fn as_stored(pool: &SqlitePool, first: i64) -> Result<Self> {
        let (until,): (i64,) = sqlx::query_as("SELECT synced_until FROM sync_history")
            .fetch_one(pool)
            .await?;
        let mut gaps: Vec<Gap> = sqlx::query_as("SELECT * FROM sync_gaps ORDER BY after_time")
            .fetch_all(pool)
            .await?;
        let mut unsaved = None;
        if first > until + 1 {
            let (known_item, known_work) = sqlx::query_as(KNOWN_IDS).fetch_one(pool).await?;
            let gap = Gap {
                after_time: until,
                before_time: first,
                known_item,
                known_work,
            };
            unsaved = Some(gap);
            match gaps.iter_mut().find(|g| g.after_time == until) {
                Some(known) => known.before_time = first,
                None => gaps.push(gap),
            }
        }
        Ok(Self {
            state: Mutex::new(State {
                until,
                gaps,
                unsaved,
            }),
        })
    }

    async fn note_start(pool: &SqlitePool, first: i64) -> Result<Self> {
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
        let (mut until,): (i64,) = sqlx::query_as("SELECT synced_until FROM sync_history")
            .fetch_one(&mut *tx)
            .await?;
        if until > first + WRONG_CLOCK_SECS {
            // The clock was ahead and has been put right. Left like this, nothing would be noticed
            // until that time comes.
            until = first;
            sqlx::query("UPDATE sync_history SET synced_until = ?")
                .bind(until)
                .execute(&mut *tx)
                .await?;
        } else if first > until + 1 {
            let (known_item, known_work) = sqlx::query_as(KNOWN_IDS).fetch_one(&mut *tx).await?;
            let gap = Gap {
                after_time: until,
                before_time: first,
                known_item,
                known_work,
            };
            gap.store(&mut tx).await?;
        }
        let gaps = sqlx::query_as("SELECT * FROM sync_gaps ORDER BY after_time")
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Self {
            state: Mutex::new(State {
                until,
                gaps,
                unsaved: None,
            }),
        })
    }

    /// Was `since` given out by a history this database does not have?
    pub fn lost(&self, since: i64) -> Option<Restored> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let gap = state.gaps.iter().find(|g| g.holds(since))?;
        Some(Restored {
            known_until: (gap.after_time - AHEAD_SECS).max(0),
            known_item: gap.known_item,
            known_work: gap.known_work,
        })
    }
}

/// Note that `time` is about to be given out as the `server_time` of a sync. An answer may go out
/// although this failed (a full disk): the device is then told of a restore that was none, and fetches
/// everything once more.
pub async fn give_out(db: &Db, time: i64) -> Result<()> {
    let history = db.history();
    let (ahead, gap) = {
        let state = history.state.lock().unwrap_or_else(PoisonError::into_inner);
        let ahead = time > state.until || state.until > time + WRONG_CLOCK_SECS;
        (ahead, state.gaps.iter().copied().find(|g| g.holds(time)))
    };
    // The clock was put back to before the start: from here on that time is one this database gave.
    if let Some(gap) = gap {
        if time > gap.after_time + 1 {
            sqlx::query(
                "UPDATE sync_gaps SET before_time = MIN(before_time, ?) WHERE after_time = ?",
            )
            .bind(time)
            .bind(gap.after_time)
            .execute(db.pool())
            .await?;
        } else {
            sqlx::query("DELETE FROM sync_gaps WHERE after_time = ?")
                .bind(gap.after_time)
                .execute(db.pool())
                .await?;
        }
        let mut state = history.state.lock().unwrap_or_else(PoisonError::into_inner);
        for g in &mut state.gaps {
            if g.after_time == gap.after_time {
                g.before_time = g.before_time.min(time);
            }
        }
    }
    if ahead {
        let until = time + AHEAD_SECS;
        let unsaved = {
            let state = history.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.unsaved
        };
        let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
        if let Some(gap) = unsaved {
            gap.store(&mut tx).await?;
        }
        sqlx::query("UPDATE sync_history SET synced_until = ?")
            .bind(until)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let mut state = history.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.until = until;
        state.unsaved = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// A database that gave out `until` last, and the ids it had reached.
    async fn database(until: i64) -> Db {
        let db = Db::open_in_memory().await.unwrap();
        sqlx::query("UPDATE sync_history SET synced_until = ?")
            .bind(until)
            .execute(db.pool())
            .await
            .unwrap();
        db
    }

    /// The same database, started anew: the first time it can give is `first`.
    async fn start(db: &Db, first: i64) -> Db {
        let history = History::begin(db.pool(), first).await.unwrap();
        Db {
            pool: db.pool().clone(),
            history: Arc::new(history),
        }
    }

    async fn add_work(db: &Db) -> i64 {
        crate::works::insert(
            db,
            &crate::works::NewWork {
                title: "A".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    fn lost(db: &Db, since: i64) -> bool {
        db.history().lost(since).is_some()
    }

    /// The server starts with a full disk, notices a restore, and the next start makes up for it.
    #[tokio::test]
    async fn a_start_that_cannot_be_written_is_a_start() {
        let db = database(10_000).await;
        add_work(&db).await;
        let writes = async |pragma: &'static str| {
            sqlx::query(pragma).execute(db.pool()).await.unwrap();
        };
        writes("PRAGMA query_only = 1").await;
        let run = start(&db, 50_000).await;
        let restored = run.history().lost(30_000).unwrap();
        assert_eq!((restored.known_until, restored.known_work), (9_940, 1));
        assert!(!lost(&run, 9_999) && !lost(&run, 50_000));
        assert!(give_out(&run, 50_100).await.is_err(), "still full");
        writes("PRAGMA query_only = 0").await;
        // There is room again: what the start should have noted is noted with the first sync.
        give_out(&run, 50_200).await.unwrap();
        let next = start(&db, 90_000).await;
        for (since, is_lost) in [
            (30_000, true),
            (50_200, false),
            (60_000, true),
            (90_000, false),
        ] {
            assert_eq!(lost(&next, since), is_lost, "{since}");
        }
    }

    #[tokio::test]
    async fn a_time_from_between_two_runs_is_lost_and_no_other() {
        let db = start(&database(10_000).await, 50_000).await;
        for known in [0, 1, 9_999, 10_000, 50_000, 50_001, 90_000] {
            assert!(!lost(&db, known), "{known}");
        }
        for since in [10_001, 30_000, 49_999] {
            assert!(lost(&db, since), "{since}");
        }
    }

    #[tokio::test]
    async fn it_says_what_is_still_known() {
        let db = database(10_000).await;
        let work = add_work(&db).await;
        let db = start(&db, 50_000).await;
        let known = db.history().lost(30_000).unwrap();
        assert_eq!(known.known_until, 10_000 - AHEAD_SECS);
        assert_eq!(known.known_work, work);
        assert_eq!(known.known_item, 0);
    }

    #[tokio::test]
    async fn a_phone_that_comes_back_after_more_restarts_is_still_noticed() {
        let db = start(&database(10_000).await, 50_000).await;
        give_out(&db, 50_100).await.unwrap();
        let db = start(&db, 70_000).await;
        give_out(&db, 70_100).await.unwrap();
        let db = start(&db, 90_000).await;
        assert!(lost(&db, 30_000), "from the restore, two starts ago");
        assert!(!lost(&db, 50_100), "given by the first run after it");
        assert!(!lost(&db, 70_100));
    }

    #[tokio::test]
    async fn books_found_before_the_second_start_are_not_taken_for_known_ones() {
        let db = database(10_000).await;
        let known = add_work(&db).await;
        let db = start(&db, 50_000).await;
        let found = add_work(&db).await;
        assert!(found > known);
        // Nobody synced in between.
        let db = start(&db, 60_000).await;
        assert_eq!(db.history().lost(30_000).unwrap().known_work, known);
        assert!(lost(&db, 55_000), "the gap goes on to the second start");
    }

    #[tokio::test]
    async fn a_restart_after_a_sync_makes_no_gap_near_the_times_given() {
        let db = start(&database(10_000).await, 50_000).await;
        for time in [50_000, 50_030, 50_059, 50_100] {
            give_out(&db, time).await.unwrap();
        }
        // At once, and after a while.
        for first in [50_101, 50_150, 58_000] {
            let again = start(&db, first).await;
            assert!(!lost(&again, 50_100), "started at {first}");
        }
    }

    #[tokio::test]
    async fn a_server_that_is_synced_with_writes_once_a_minute() {
        let db = start(&database(10_000).await, 50_000).await;
        let until = async || -> i64 {
            sqlx::query_scalar("SELECT synced_until FROM sync_history")
                .fetch_one(db.pool())
                .await
                .unwrap()
        };
        give_out(&db, 50_000).await.unwrap();
        assert_eq!(until().await, 50_060);
        give_out(&db, 50_060).await.unwrap();
        assert_eq!(until().await, 50_060, "still ahead");
        give_out(&db, 50_061).await.unwrap();
        assert_eq!(until().await, 50_121);
    }

    #[tokio::test]
    async fn a_time_given_after_the_clock_was_put_back_is_not_lost() {
        let db = start(&database(10_000).await, 50_000).await;
        give_out(&db, 49_000).await.unwrap();
        assert!(!lost(&db, 49_000));
        assert!(!lost(&db, 49_500));
        assert!(lost(&db, 48_999));
        let again = start(&db, 49_010).await;
        assert!(!lost(&again, 49_000), "also after a restart");
        assert!(lost(&again, 48_999));
        // Right after the last known time: nothing is left of the gap.
        give_out(&again, 10_001).await.unwrap();
        assert!(!lost(&again, 10_001));
        let again = start(&again, 10_050).await;
        assert!(!lost(&again, 10_001));
    }

    #[tokio::test]
    async fn a_clock_that_was_far_ahead_does_not_hide_a_later_restore() {
        // Its last run was "next year"; since then the clock is right.
        let db = start(&database(9_000_000).await, 50_000).await;
        assert!(!lost(&db, 40_000));
        give_out(&db, 50_100).await.unwrap();
        let db = start(&db, 90_000).await;
        assert!(lost(&db, 70_000));

        // Put right while it runs.
        let db = start(&database(9_000_000).await, 9_000_001).await;
        give_out(&db, 50_000).await.unwrap();
        let db = start(&db, 90_000).await;
        assert!(lost(&db, 70_000));
    }
}
