//! Keeps the background jobs running. A job that panics would otherwise be gone until the next
//! restart, and nothing would say so.

use std::time::Duration;

use tokio::task::JoinHandle;

/// How long a job rests after a panic, so that one that always fails does not fill the log.
const PAUSE: Duration = Duration::from_secs(5 * 60);

/// Aborts the job when the task that watches it is aborted.
struct Watched(JoinHandle<()>);

impl Drop for Watched {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Run the job that `start` starts, and start it again after a while when it panics. Ends when the
/// job ends by itself.
pub fn keep_running(
    name: &'static str,
    start: impl Fn() -> JoinHandle<()> + Send + 'static,
) -> JoinHandle<()> {
    keep_running_with(name, start, PAUSE)
}

fn keep_running_with(
    name: &'static str,
    start: impl Fn() -> JoinHandle<()> + Send + 'static,
    pause: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let mut job = Watched(start());
            match (&mut job.0).await {
                Err(e) if e.is_panic() => {
                    tracing::error!(
                        job = name,
                        error = %e,
                        again_in_seconds = pause.as_secs(),
                        "a background job stopped unexpectedly"
                    );
                    tokio::time::sleep(pause).await;
                }
                _ => return,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn a_job_that_panics_starts_again_and_one_that_ends_does_not() {
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = runs.clone();
        let start = move || {
            let run = counted.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move { assert!(run >= 2, "on purpose") })
        };
        keep_running_with("test", start, Duration::from_millis(1))
            .await
            .unwrap();
        assert_eq!(runs.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn stopping_the_watcher_stops_the_job() {
        let alive = Arc::new(());
        let held = alive.clone();
        let job = keep_running("test", move || {
            let held = held.clone();
            tokio::spawn(async move {
                let _held = held;
                std::future::pending::<()>().await;
            })
        });
        tokio::task::yield_now().await;
        job.abort();
        let _ = job.await;
        for _ in 0..100 {
            if Arc::strong_count(&alive) == 1 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the job still runs");
    }
}
