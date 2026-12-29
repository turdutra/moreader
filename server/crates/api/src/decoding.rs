//! Whose image is decoded next (ADR 0037). Decoding takes memory and a processor for some tenths
//! of a second, so only [`JOBS`] run at once on the whole server; and a client that opens a comic
//! asks for the page to read, its neighbours and a strip of thumbnails in one go, while a grid of
//! covers may still be waiting for its own thumbnails. The pages go first:
//!
//! - whoever wants to make a picture first asks for its [`Decoding::turn`], before it reads
//!   anything for it. A page to read has it at once, a small picture (a thumbnail of a page or of
//!   a cover) when nobody waits for a page, and at most [`JOBS`] of them at a time, so that they
//!   cannot take all the room for pages in memory either;
//! - then, with the image in memory, it waits for [`Decoding::job`].
//!
//! A page therefore waits for other pages and for at most [`JOBS`] small pictures that had
//! already begun. Who has to wait for something slow (an archive that is being extracted) gives
//! its turn back meanwhile.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

/// How many images are decoded at the same time.
const JOBS: usize = 2;
/// The longest a small picture lets pages go first: they must not wait for ever for somebody who
/// turns pages without a pause.
const PATIENCE: Duration = Duration::from_secs(2);

pub(crate) struct Decoding {
    jobs: Arc<Semaphore>,
    /// Small pictures that may be made at once.
    small: Arc<Semaphore>,
    /// How many pages somebody waits for.
    pages: watch::Sender<usize>,
}

/// The turn to make one picture, until it is dropped.
pub(crate) enum Turn {
    /// A page that somebody waits for: small pictures do not begin.
    Page(#[expect(dead_code, reason = "held, not read")] Awaited),
    Small(#[expect(dead_code, reason = "held, not read")] OwnedSemaphorePermit),
}

/// Counts as a page that somebody waits for, until it is dropped.
pub(crate) struct Awaited(watch::Sender<usize>);

impl Drop for Awaited {
    fn drop(&mut self) {
        self.0.send_modify(|pages| *pages -= 1);
    }
}

impl Decoding {
    pub(crate) fn new() -> Self {
        Self {
            jobs: Arc::new(Semaphore::new(JOBS)),
            small: Arc::new(Semaphore::new(JOBS)),
            pages: watch::Sender::new(0),
        }
    }

    /// The turn to make a page to read (at once), or a small picture. Hold it until it is made.
    pub(crate) async fn turn(&self, is_page: bool) -> Turn {
        if is_page {
            self.pages.send_modify(|pages| *pages += 1);
            return Turn::Page(Awaited(self.pages.clone()));
        }
        let permit = acquire(&self.small).await;
        let mut pages = self.pages.subscribe();
        // The sender lives as long as `self`.
        let _ = tokio::time::timeout(PATIENCE, pages.wait_for(|pages| *pages == 0)).await;
        Turn::Small(permit)
    }

    /// Wait for the turn to decode one image. Move the answer into the blocking task: a request
    /// that is dropped does not stop it.
    pub(crate) async fn job(&self) -> OwnedSemaphorePermit {
        acquire(&self.jobs).await
    }
}

async fn acquire(semaphore: &Arc<Semaphore>) -> OwnedSemaphorePermit {
    Arc::clone(semaphore)
        .acquire_owned()
        .await
        .expect("these semaphores are never closed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Who began to decode, in order.
    async fn order(decoding: &Arc<Decoding>, asked: &[&'static str]) -> Vec<&'static str> {
        let began = Arc::new(Mutex::new(Vec::new()));
        let mut tasks = tokio::task::JoinSet::new();
        for &name in asked {
            let (decoding, began) = (Arc::clone(decoding), Arc::clone(&began));
            tasks.spawn(async move {
                let _turn = decoding.turn(name.starts_with("page")).await;
                let _job = decoding.job().await;
                began.lock().unwrap().push(name);
                tokio::time::sleep(Duration::from_millis(100)).await;
            });
            // In the order of `asked`.
            tokio::task::yield_now().await;
        }
        tasks.join_all().await;
        Arc::into_inner(began).unwrap().into_inner().unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn pages_go_before_small_pictures_that_came_first() {
        let decoding = Arc::new(Decoding::new());
        let began = order(
            &decoding,
            &[
                "small 1", "small 2", "small 3", "small 4", "page 1", "small 5", "page 2",
                "page 3", "page 4", "small 6",
            ],
        )
        .await;
        // Two had begun; the rest waits for every page, and then begins in any order.
        let (first, mut rest) = (&began[..6], began[6..].to_vec());
        rest.sort_unstable();
        assert_eq!(
            first,
            ["small 1", "small 2", "page 1", "page 2", "page 3", "page 4"]
        );
        assert_eq!(rest, ["small 3", "small 4", "small 5", "small 6"]);
    }

    #[tokio::test(start_paused = true)]
    async fn small_pictures_do_not_wait_for_ever() {
        let decoding = Decoding::new();
        let started = tokio::time::Instant::now();
        let page = decoding.turn(true).await;
        let first = decoding.turn(false).await;
        assert_eq!(started.elapsed(), PATIENCE);
        drop((first, page));
        drop(decoding.turn(false).await);
        assert_eq!(
            started.elapsed(),
            PATIENCE,
            "nobody waits for a page any more"
        );
    }
}
