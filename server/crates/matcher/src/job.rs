//! The background job: after a library scan, match the works that are not matched yet, one at a
//! time. It never blocks a scan (its own task, its own queue) and is resumable: what is left to
//! do is in the database (`work_match`), so a restart picks up where it stopped, and a work whose
//! providers all failed waits for its back-off time.

use std::collections::{HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::task::Poll;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::{MatchOutcome, Matcher};

/// How the job paces itself.
#[derive(Debug, Clone)]
pub struct JobSettings {
    /// Pause after each work. The providers have their own rate limiters; this keeps the job
    /// from running flat out when they are fast.
    pub pause: Duration,
    /// The pause between two books whose genres are asked for again (ADR 0026).
    pub fill_pause: Duration,
    /// The longest the job sleeps without being asked (it also wakes up for the next retry).
    pub idle: Duration,
}

impl Default for JobSettings {
    fn default() -> Self {
        Self {
            pause: Duration::from_millis(250),
            fill_pause: Duration::from_secs(20),
            idle: Duration::from_secs(15 * 60),
        }
    }
}

/// Wakes the job. Cheap to clone; asking twice before it wakes up is the same as asking once.
#[derive(Debug, Clone, Default)]
pub struct MatchTrigger {
    books: Arc<Notify>,
    /// The job for comics waits on its own.
    comics: Arc<Notify>,
}

impl MatchTrigger {
    pub fn new() -> Self {
        Self::default()
    }

    /// "There may be new works": look for something to match.
    pub fn trigger(&self) {
        self.books.notify_one();
        self.comics.notify_one();
    }

    pub(crate) fn comics(&self) -> Arc<Notify> {
        self.comics.clone()
    }
}

pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Match every work that is due, one by one, and return how many were looked at. A work is
/// looked at once per call, whatever happens to it.
pub async fn run_pending(matcher: &Matcher, pause: Duration) -> usize {
    if !matcher.has_providers() {
        return 0;
    }
    let mut done = HashSet::new();
    // Asked for a few at a time: finding them means looking through all the works that are done.
    // One that is settled, merged or deleted meanwhile is left alone by `match_work`.
    let mut due = VecDeque::new();
    loop {
        let now = unix_now();
        if due.is_empty() {
            match db::matching::pending_works(&matcher.db, now, 20).await {
                Ok(ids) => due.extend(ids.into_iter().filter(|id| !done.contains(id))),
                Err(e) => {
                    tracing::warn!(error = %e, "cannot list the works to match");
                    return done.len();
                }
            }
        }
        let Some(work_id) = due.pop_front() else {
            return done.len();
        };
        done.insert(work_id);
        let Ok(outcome) = caught(matcher.match_work(work_id, false, now)).await else {
            // Not at every start of the job: the others would never have their turn.
            tracing::error!(work_id, "matching a book stopped unexpectedly");
            record_error(matcher, work_id, "stopped unexpectedly", now).await;
            continue;
        };
        match outcome {
            Ok(MatchOutcome::Applied {
                provider,
                external_id,
                score,
            }) => tracing::info!(work_id, %provider, %external_id, score, "matched"),
            Ok(MatchOutcome::NeedsReview { candidates, best }) => {
                tracing::info!(work_id, candidates, ?best, "needs review");
            }
            Ok(MatchOutcome::Deferred {
                error,
                retry_at,
                attempts,
            }) => tracing::info!(work_id, attempts, retry_at, %error, "matching deferred"),
            Ok(other) => tracing::debug!(work_id, ?other, "nothing to do"),
            // Merged or deleted since it was listed.
            Err(crate::Error::NoSuchWork) => tracing::debug!(work_id, "gone meanwhile"),
            Err(e) => {
                tracing::warn!(work_id, error = %e, "matching failed");
                record_error(matcher, work_id, &e.to_string(), now).await;
            }
        }
        tokio::time::sleep(pause).await;
    }
}

/// Wait for `work`; `Err` when it panics.
async fn caught<T>(work: impl Future<Output = T>) -> std::thread::Result<T> {
    let mut work = std::pin::pin!(work);
    std::future::poll_fn(move |cx| {
        match catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(cx))) {
            Ok(poll) => poll.map(Ok),
            Err(panic) => Poll::Ready(Err(panic)),
        }
    })
    .await
}

/// A work that could not be matched at all waits like one whose providers failed, so that it
/// is neither tried at every round nor in the way of the genre fill.
async fn record_error(matcher: &Matcher, work_id: i64, error: &str, now: i64) {
    let before = match db::matching::get_match(&matcher.db, work_id).await {
        Ok(found) => found.map_or(0, |m| m.attempts),
        Err(_) => 0,
    };
    let next = now + crate::plan::backoff_secs(before + 1, None);
    if let Err(e) = db::matching::record_failure(&matcher.db, work_id, error, next, now).await {
        // Gone meanwhile, or the database is in trouble.
        tracing::debug!(work_id, error = %e, "cannot record the failure");
    }
}

/// Start the job. It runs once at the start (resuming what was left), whenever `trigger` is
/// pulled, and when a failed work becomes due again.
pub fn spawn(
    matcher: Arc<Matcher>,
    trigger: &MatchTrigger,
    settings: JobSettings,
) -> JoinHandle<()> {
    let notify = trigger.books.clone();
    tokio::spawn(async move {
        loop {
            let n = run_pending(&matcher, settings.pause).await;
            if n > 0 {
                tracing::info!(works = n, "matching round finished");
            }
            // Chapters of audiobooks whose files have none (ADR 0039).
            let more_chapters = matcher.fetch_chapters(unix_now(), settings.pause).await;
            // Genres of older books (ADR 0026): one per round, so that new books go first.
            if let Err(e) = crate::fill::from_records(&matcher.db, unix_now()).await {
                tracing::warn!(error = %e, "cannot fill genres from the stored records");
            }
            let pace = i64::try_from(settings.fill_pause.as_secs()).unwrap_or(i64::MAX);
            let filling = match matcher.ask_next_genres(unix_now(), pace).await {
                // Only while there is something it may soon do; else the usual wake-ups.
                Ok(asked) => !matches!(asked, crate::fill::Asked::Idle | crate::fill::Asked::Busy),
                Err(e) => {
                    tracing::warn!(error = %e, "cannot ask for genres");
                    false
                }
            };
            let retries = [
                db::matching::next_retry_at(&matcher.db).await,
                db::chapters::next_retry_at(&matcher.db).await,
            ];
            let wait = match retries.into_iter().filter_map(|at| at.ok().flatten()).min() {
                Some(at) => {
                    Duration::from_secs(u64::try_from((at - unix_now()).max(1)).unwrap_or(1))
                        .min(settings.idle)
                }
                _ => settings.idle,
            };
            let wait = if more_chapters {
                settings.pause
            } else if filling {
                wait.min(settings.fill_pause)
            } else {
                wait
            };
            tokio::select! {
                () = notify.notified() => {}
                () = tokio::time::sleep(wait) => {}
            }
        }
    })
}
