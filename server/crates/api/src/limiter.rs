//! Login rate limiting: a small in-memory map keyed by `username|ip`.
//!
//! After `max_failures` failed attempts the key is locked for `base_lockout`, doubling with every
//! further failure up to `max_lockout`. A success clears the key; a key with no failure for
//! `forget_after` is forgotten. While locked, even the right password is refused (otherwise the
//! lock would not slow a guesser down). The state is lost on restart, which is fine for this.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Never keep more keys than this; if pruning expired ones is not enough the map is cleared.
const MAX_KEYS: usize = 10_000;

#[derive(Debug, Clone)]
pub struct LimiterConfig {
    pub max_failures: u32,
    pub base_lockout: Duration,
    pub max_lockout: Duration,
    pub forget_after: Duration,
}

impl Default for LimiterConfig {
    fn default() -> Self {
        Self {
            max_failures: 5,
            base_lockout: Duration::from_secs(30),
            max_lockout: Duration::from_secs(15 * 60),
            forget_after: Duration::from_secs(15 * 60),
        }
    }
}

#[derive(Debug)]
struct Entry {
    failures: u32,
    last_failure: Instant,
    locked_until: Option<Instant>,
}

#[derive(Debug)]
pub struct LoginLimiter {
    config: LimiterConfig,
    entries: Mutex<HashMap<String, Entry>>,
}

impl LoginLimiter {
    pub fn new(config: LimiterConfig) -> Self {
        Self {
            config,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// The key for a login attempt: the username (trimmed, lowercase, cut at 128 characters)
    /// and the client address.
    pub fn key(username: &str, ip: &str) -> String {
        let name: String = username.trim().to_lowercase().chars().take(128).collect();
        format!("{name}|{ip}")
    }

    /// `Err(wait)` if the key is locked at `now`.
    pub fn check(&self, key: &str, now: Instant) -> Result<(), Duration> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        match entries.get(key).and_then(|e| e.locked_until) {
            Some(until) if until > now => Err(until - now),
            _ => Ok(()),
        }
    }

    /// Count a failed attempt at `now`, locking the key if it reached the limit.
    pub fn record_failure(&self, key: &str, now: Instant) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= MAX_KEYS && !entries.contains_key(key) {
            entries.retain(|_, e| now.duration_since(e.last_failure) < self.config.forget_after);
            if entries.len() >= MAX_KEYS {
                entries.clear();
            }
        }
        let entry = entries.entry(key.to_owned()).or_insert(Entry {
            failures: 0,
            last_failure: now,
            locked_until: None,
        });
        if now.duration_since(entry.last_failure) >= self.config.forget_after {
            entry.failures = 0;
        }
        entry.failures += 1;
        entry.last_failure = now;
        if entry.failures >= self.config.max_failures {
            let doublings = (entry.failures - self.config.max_failures).min(16);
            let lockout = self
                .config
                .base_lockout
                .saturating_mul(1u32 << doublings)
                .min(self.config.max_lockout);
            entry.locked_until = Some(now + lockout);
        }
    }

    /// Forget the key (a successful sign-in).
    pub fn record_success(&self, key: &str) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limiter() -> LoginLimiter {
        LoginLimiter::new(LimiterConfig {
            max_failures: 3,
            base_lockout: Duration::from_secs(10),
            max_lockout: Duration::from_secs(60),
            forget_after: Duration::from_secs(100),
        })
    }

    #[test]
    fn locks_after_max_failures_and_unlocks_with_time() {
        let l = limiter();
        let t0 = Instant::now();
        for _ in 0..2 {
            l.record_failure("a|1", t0);
            assert!(l.check("a|1", t0).is_ok());
        }
        l.record_failure("a|1", t0);
        let wait = l.check("a|1", t0).unwrap_err();
        assert_eq!(wait, Duration::from_secs(10));
        assert!(l.check("a|1", t0 + Duration::from_secs(5)).is_err());
        assert!(l.check("a|1", t0 + Duration::from_secs(10)).is_ok());
        assert!(l.check("b|1", t0).is_ok(), "other keys are not affected");
    }

    #[test]
    fn lockout_doubles_up_to_the_maximum() {
        let l = limiter();
        let mut t = Instant::now();
        let mut waits = Vec::new();
        for _ in 0..8 {
            l.record_failure("k", t);
            waits.push(l.check("k", t).err().map_or(0, |d| d.as_secs()));
            t += Duration::from_secs(1000 / 20); // within forget_after
        }
        // failures 1,2 -> no lock; 3 -> 10 s; 4 -> 20 s; 5 -> 40 s; then capped at 60 s.
        assert_eq!(waits, [0, 0, 10, 20, 40, 60, 60, 60]);
    }

    #[test]
    fn success_and_idle_time_reset_the_count() {
        let l = limiter();
        let t0 = Instant::now();
        for _ in 0..3 {
            l.record_failure("k", t0);
        }
        assert!(l.check("k", t0).is_err());
        l.record_success("k");
        assert!(l.check("k", t0).is_ok());

        l.record_failure("k", t0);
        l.record_failure("k", t0);
        // A long quiet period forgets the two earlier failures: this one is the first again.
        l.record_failure("k", t0 + Duration::from_secs(200));
        assert!(l.check("k", t0 + Duration::from_secs(200)).is_ok());
    }

    #[test]
    fn keys_ignore_case_and_surrounding_spaces() {
        assert_eq!(
            LoginLimiter::key("  Alice ", "1.2.3.4"),
            LoginLimiter::key("alice", "1.2.3.4")
        );
        assert_ne!(
            LoginLimiter::key("alice", "1.2.3.4"),
            LoginLimiter::key("alice", "1.2.3.5")
        );
    }
}
