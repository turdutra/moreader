//! The config folder: one server at a time, and what the last clean-up left in it.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Context;

/// Locked by the running server. The file stays: deleting it would let two servers lock two files.
const LOCK_FILE: &str = "moreader.lock";
/// How long a server waits for the one before it to stop.
const LOCK_WAIT: Duration = Duration::from_secs(15);

/// Lock the config folder until the returned file is dropped (or the process ends, however it does).
/// Two servers on one folder would scan side by side and write over each other's covers and caches.
pub async fn lock(config_dir: &Path) -> anyhow::Result<Option<File>> {
    lock_within(config_dir, LOCK_WAIT).await
}

async fn lock_within(config_dir: &Path, wait: Duration) -> anyhow::Result<Option<File>> {
    let path = config_dir.join(LOCK_FILE);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| {
            format!(
                "cannot write to the config folder {}: is its disk full or read-only, or has the \
                 server's user no permission?",
                config_dir.display()
            )
        })?;
    let until = Instant::now() + wait;
    let mut said = false;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if Instant::now() < until => {
                if !said {
                    tracing::warn!(
                        "another moreader uses the config folder: waiting for it to stop"
                    );
                    said = true;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(TryLockError::WouldBlock) => anyhow::bail!(
                "another moreader is running on the config folder {}: give each server a folder of \
                 its own",
                config_dir.display()
            ),
            Err(TryLockError::Error(error)) => {
                tracing::warn!(%error, "the config folder cannot be locked: going on without");
                return Ok(None);
            }
        }
    }
}

/// When the last daily clean-up ran (unix seconds), as text.
const CLEANED_FILE: &str = "last-clean-up";
/// Longer than this between two daily clean-ups: the server was off, or its clock is wrong.
const MOST_BETWEEN: i64 = 7 * 24 * 60 * 60;

/// Says whether the date can be trusted with deleting things for good. With a clock that is a month
/// ahead, everything in the trash is 30 days old at once; and such a clock is usually put right
/// within a day.
#[derive(Debug, Clone)]
pub struct CleanUpClock {
    file: PathBuf,
}

impl CleanUpClock {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            file: config_dir.join(CLEANED_FILE),
        }
    }

    /// Note that a clean-up is due at `now`. False when the last one was too long ago to tell a
    /// server that was off from a clock that is ahead: then this one is left out, and the next, a
    /// day later, is not.
    pub fn may_delete(&self, now: i64) -> bool {
        let last: Option<i64> = std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| text.trim().parse().ok());
        if let Err(e) = std::fs::write(&self.file, now.to_string()) {
            tracing::warn!(error = %e, "cannot note when the clean-up ran: nothing is deleted today");
            return false;
        }
        match last {
            Some(last) if now.saturating_sub(last) > MOST_BETWEEN => {
                tracing::warn!(
                    days = (now - last) / (24 * 60 * 60),
                    "the last clean-up was long ago by the server's clock. If the server was not off, \
                     check its date. Nothing is deleted for good before tomorrow"
                );
                false
            }
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_server_at_a_time_uses_a_config_folder() {
        let dir = tempfile::tempdir().unwrap();
        let short = Duration::from_millis(10);
        let first = lock_within(dir.path(), short).await.unwrap();
        assert!(first.is_some());
        let e = lock_within(dir.path(), short).await.unwrap_err();
        assert!(e.to_string().contains("another moreader"), "{e}");

        // One that is stopping while the next starts.
        let dropped = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            drop(first);
        });
        let next = lock_within(dir.path(), Duration::from_secs(10)).await;
        assert!(next.unwrap().is_some());
        dropped.await.unwrap();

        let e = lock_within(&dir.path().join("missing"), short).await;
        assert!(format!("{:#}", e.unwrap_err()).contains("cannot write to the config folder"));
    }

    #[test]
    fn a_jump_of_the_clock_deletes_nothing_on_the_first_day() {
        const DAY: i64 = 24 * 60 * 60;
        let dir = tempfile::tempdir().unwrap();
        let clock = CleanUpClock::new(dir.path());
        let start = 1_800_000_000;
        assert!(clock.may_delete(start), "nothing is known yet");
        assert!(clock.may_delete(start + DAY));
        assert!(clock.may_delete(start + 3 * DAY), "a weekend off");
        assert!(!clock.may_delete(start + 100 * DAY));
        // Put right: the past is no reason to wait.
        assert!(clock.may_delete(start + 4 * DAY));
        // Or it was really off for a long time.
        assert!(!clock.may_delete(start + 100 * DAY));
        assert!(clock.may_delete(start + 101 * DAY));
        // A server that cannot note it deletes nothing either.
        assert!(!CleanUpClock::new(&dir.path().join("missing")).may_delete(start));
    }
}
