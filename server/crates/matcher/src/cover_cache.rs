//! Covers fetched from the providers for the Inbox and for suggested books, kept for a short
//! while so that reloading a page does not download them again.
//!
//! A cover may be 8 MiB ([`crate::cover::MAX_COVER_BYTES`]), so the cache is bounded by its size
//! and not by a number of covers, and nothing outlives [`KEEP`]: a server nobody uses holds no
//! images (ADR 0018, "Memory").

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::time::Instant;

use crate::Downloaded;

/// The most bytes of images kept.
const MAX_BYTES: usize = 16 * 1024 * 1024;
/// How long a cover is kept after it was fetched.
const KEEP: Duration = Duration::from_secs(10 * 60);

struct Entry {
    space: String,
    id: String,
    image: Downloaded,
    until: Instant,
}

/// Oldest first, which is also the order in which they expire.
#[derive(Default)]
struct Entries {
    list: VecDeque<Entry>,
    bytes: usize,
    /// A task is waiting to drop what expires.
    sweeping: bool,
}

impl Entries {
    fn drop_oldest(&mut self) {
        if let Some(old) = self.list.pop_front() {
            self.bytes -= old.image.bytes.len();
        }
    }

    fn drop_expired(&mut self, now: Instant) {
        while self.list.front().is_some_and(|e| e.until <= now) {
            self.drop_oldest();
        }
        if self.list.is_empty() {
            // The room for the entries themselves.
            self.list = VecDeque::new();
        }
    }
}

/// The covers, by a name space (the provider) and the id in it. Cheap to clone.
#[derive(Clone, Default)]
pub(crate) struct CoverCache(Arc<Mutex<Entries>>);

impl CoverCache {
    fn lock(&self) -> MutexGuard<'_, Entries> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn get(&self, space: &str, id: &str) -> Option<Downloaded> {
        let now = Instant::now();
        self.lock()
            .list
            .iter()
            .find(|e| e.space == space && e.id == id && e.until > now)
            .map(|e| e.image.clone())
    }

    /// Keep a cover (in place of an older copy); the oldest ones go when there is no room. Call
    /// it inside a tokio runtime: a task drops what expires.
    pub(crate) fn put(&self, space: &str, id: &str, image: Downloaded) {
        let mut entries = self.lock();
        if let Some(at) = entries
            .list
            .iter()
            .position(|e| e.space == space && e.id == id)
            && let Some(old) = entries.list.remove(at)
        {
            entries.bytes -= old.image.bytes.len();
        }
        entries.bytes += image.bytes.len();
        entries.list.push_back(Entry {
            space: space.to_owned(),
            id: id.to_owned(),
            image,
            until: Instant::now() + KEEP,
        });
        while entries.bytes > MAX_BYTES {
            entries.drop_oldest();
        }
        if !entries.sweeping && !entries.list.is_empty() {
            entries.sweeping = true;
            tokio::spawn(self.clone().sweep());
        }
    }

    /// Drop the covers as they expire; ends when none is left.
    async fn sweep(self) {
        loop {
            let next = {
                let mut entries = self.lock();
                entries.drop_expired(Instant::now());
                match entries.list.front() {
                    Some(oldest) => oldest.until,
                    None => {
                        entries.sweeping = false;
                        return;
                    }
                }
            };
            tokio::time::sleep_until(next).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(len: usize) -> Downloaded {
        Downloaded {
            bytes: vec![7; len],
            mime: "image/jpeg",
        }
    }

    /// Let the sweeper run: time is paused, so this returns at once.
    async fn pass(time: Duration) {
        tokio::time::sleep(time).await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_cover_is_kept_for_a_while_and_then_freed() {
        let cache = CoverCache::default();
        cache.put("openlibrary", "1", image(100));
        pass(KEEP / 2).await;
        cache.put("openlibrary", "2", image(50));
        assert_eq!(cache.get("openlibrary", "1"), Some(image(100)));
        assert_eq!(cache.get("hardcover", "1"), None, "another provider's id");

        pass(KEEP / 2 + Duration::from_secs(1)).await;
        assert_eq!(cache.get("openlibrary", "1"), None);
        assert_eq!(cache.get("openlibrary", "2"), Some(image(50)));
        assert_eq!(cache.lock().bytes, 50, "freed without anybody asking");

        pass(KEEP).await;
        let entries = cache.lock();
        assert_eq!((entries.list.len(), entries.bytes), (0, 0));
        assert!(!entries.sweeping, "the task ended with the last cover");
    }

    #[tokio::test(start_paused = true)]
    async fn covers_fetched_after_a_quiet_time_expire_too() {
        let cache = CoverCache::default();
        cache.put("openlibrary", "1", image(100));
        pass(KEEP * 2).await;
        cache.put("openlibrary", "2", image(100));
        assert!(cache.lock().sweeping);
        pass(KEEP * 2).await;
        assert_eq!(cache.lock().bytes, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn the_oldest_covers_make_room() {
        let cache = CoverCache::default();
        for id in ["1", "2", "3"] {
            cache.put("openlibrary", id, image(MAX_BYTES / 2));
        }
        assert_eq!(cache.get("openlibrary", "1"), None);
        assert!(cache.get("openlibrary", "2").is_some());
        assert!(cache.get("openlibrary", "3").is_some());
        assert_eq!(cache.lock().bytes, MAX_BYTES);
    }

    #[tokio::test(start_paused = true)]
    async fn a_newer_copy_replaces_the_older_one() {
        let cache = CoverCache::default();
        cache.put("openlibrary", "1", image(100));
        cache.put("openlibrary", "1", image(30));
        assert_eq!(cache.get("openlibrary", "1"), Some(image(30)));
        assert_eq!(cache.lock().bytes, 30);
    }
}
