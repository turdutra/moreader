//! Sign-in rate limiting: a small in-memory map of counters.
//!
//! Seven kinds of key share one map (the prefix keeps them apart, so a stolen session guessing
//! at the password change cannot lock the owner out of logging in):
//! - `login:<username>|<ip>`: failed logins for one account from one address,
//! - `pw:<username>|<ip>`: wrong current passwords in the password change,
//! - `ip:<ip>`: failed logins from one address across all usernames (a separate, higher limit),
//!   so spraying many usernames from one address is limited too,
//! - `app:<username>|<ip>` and `appip:<ip>`: the same two for app passwords (OPDS, KOReader sync),
//!   apart from the login ones,
//! - `setup:<ip>`: wrong first-run setup codes from one address. There is no key shared by all
//!   addresses, so nobody else can lock the owner out of the setup.
//! - `invite:<ip>`: invite codes that cannot be used, and names already taken at a redeem, from
//!   one address (ADR 0021). A success does not clear it, or whoever holds one good code could
//!   keep resetting it.
//!
//! After `max_failures` failures a key is locked for `base_lockout`, doubling with every further
//! failure up to `max_lockout`. A success clears an account key (never an `ip:` key, or an
//! attacker with an account of their own could reset it); a key with no failure for
//! `forget_after` is forgotten. While locked, even the right password is refused (otherwise the
//! lock would not slow a guesser down). The state is lost on restart, which is fine for this.
//!
//! The check and the reservation are one step ([`LoginLimiter::begin_login`]): an attempt that
//! has started but not finished counts as *in flight*, and a key admits at most
//! `max_failures - failures` (at least 1) attempts at a time. So a burst of parallel requests
//! cannot all get past a check that only sees failures recorded later: no more than
//! `max_failures` guesses are ever verified before the lock. The returned [`Attempt`] releases
//! its reservation when dropped; dropping without saying how it ended counts as a failure
//! (the request was cancelled or panicked, and the verification may still be running).
//!
//! The map holds at most `max_keys` keys. Entries that are locked or in flight are never
//! evicted; when it is full the oldest unlocked entries go first, and if everything is locked
//! a new key is refused rather than dropping somebody's lock.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct LimiterConfig {
    /// Failures per account key (`login:` / `pw:`) before it locks.
    pub max_failures: u32,
    /// Failures per client address, across all usernames, before the address locks for logins.
    pub ip_max_failures: u32,
    /// Logins from one address that may be verifying at the same time.
    pub max_in_flight_per_ip: u32,
    pub base_lockout: Duration,
    pub max_lockout: Duration,
    pub forget_after: Duration,
    /// Most keys kept in memory.
    pub max_keys: usize,
}

impl Default for LimiterConfig {
    fn default() -> Self {
        Self {
            max_failures: 5,
            ip_max_failures: 20,
            max_in_flight_per_ip: 4,
            base_lockout: Duration::from_secs(30),
            max_lockout: Duration::from_secs(15 * 60),
            forget_after: Duration::from_secs(15 * 60),
            max_keys: 10_000,
        }
    }
}

/// An attempt was refused; `retry_after` is how long to wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Denied {
    pub retry_after: Duration,
}

/// Attempts with an app password that may be in flight at once per key.
pub const APP_PARALLEL: u32 = 32;

/// What a refused attempt is told when only parallel attempts are in the way, not a lock.
const BUSY_RETRY: Duration = Duration::from_secs(1);

#[derive(Debug)]
struct Entry {
    failures: u32,
    last_failure: Instant,
    locked_until: Option<Instant>,
    /// Attempts that reserved this key and have not finished.
    in_flight: u32,
}

impl Entry {
    fn new(now: Instant) -> Self {
        Self {
            failures: 0,
            last_failure: now,
            locked_until: None,
            in_flight: 0,
        }
    }

    fn locked(&self, now: Instant) -> bool {
        self.locked_until.is_some_and(|until| until > now)
    }

    /// Forget old failures (and the lock they caused) after a quiet period.
    fn forget_if_stale(&mut self, now: Instant, forget_after: Duration) {
        if self.failures > 0 && now.duration_since(self.last_failure) >= forget_after {
            self.failures = 0;
            self.locked_until = None;
        }
    }

    /// May not be evicted: someone is using it or it is doing its job.
    fn pinned(&self, now: Instant) -> bool {
        self.in_flight > 0 || self.locked(now)
    }
}

/// Limits of one key.
#[derive(Debug, Clone, Copy)]
struct Limits {
    max_failures: u32,
    max_in_flight: u32,
    /// A success clears the failures (account keys) or leaves them (`ip:` keys).
    success_clears: bool,
    /// Attempts that may be in flight at once even when no failure is left in the budget (at
    /// least 1). Logins verify an argon2 hash and so stay at 1; app passwords are checked with a
    /// hash lookup, and apps fetch many covers in parallel.
    parallel_floor: u32,
}

#[derive(Debug)]
pub struct LoginLimiter {
    config: LimiterConfig,
    entries: Mutex<HashMap<String, Entry>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Success,
    Failure,
    /// The attempt never reached the password check (an internal error, a busy server): no penalty.
    Abandoned,
}

/// A reservation made by [`LoginLimiter::begin_login`] or [`LoginLimiter::begin_password_change`].
/// Finish it with [`success`](Self::success), [`failure`](Self::failure) or
/// [`abandon`](Self::abandon); dropping it unfinished counts as a failure.
#[derive(Debug)]
#[must_use = "an attempt that is dropped counts as a failure"]
pub struct Attempt<'a> {
    limiter: &'a LoginLimiter,
    keys: Vec<(String, Limits)>,
    finished: bool,
}

impl Attempt<'_> {
    /// The password was right.
    pub fn success(mut self) {
        self.finish(Outcome::Success, Instant::now());
    }

    /// The credentials were wrong.
    pub fn failure(mut self) {
        self.finish(Outcome::Failure, Instant::now());
    }

    /// Release the reservation without counting anything.
    pub fn abandon(mut self) {
        self.finish(Outcome::Abandoned, Instant::now());
    }

    #[cfg(test)]
    fn failure_at(mut self, now: Instant) {
        self.finish(Outcome::Failure, now);
    }

    fn finish(&mut self, outcome: Outcome, now: Instant) {
        if std::mem::replace(&mut self.finished, true) {
            return;
        }
        self.limiter.release(&self.keys, outcome, now);
    }
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        // Cancelled or panicked: the hash may still be running, so count it.
        self.finish(Outcome::Failure, Instant::now());
    }
}

impl LoginLimiter {
    pub fn new(config: LimiterConfig) -> Self {
        Self {
            config,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// `prefix:<username>|<ip>`, the username trimmed, lowercase and cut at 128 characters.
    fn account_key(prefix: &str, username: &str, ip: &str) -> String {
        let name: String = username.trim().to_lowercase().chars().take(128).collect();
        format!("{prefix}:{name}|{}", Self::ip_part(ip))
    }

    fn ip_part(ip: &str) -> String {
        ip.chars().take(64).collect()
    }

    fn account_limits(&self) -> Limits {
        Limits {
            max_failures: self.config.max_failures,
            max_in_flight: u32::MAX,
            success_clears: true,
            parallel_floor: 1,
        }
    }

    /// Reserve a login attempt: refused if the account key or the address is locked or already
    /// has as many attempts running as it has failures left.
    pub fn begin_login(&self, username: &str, ip: &str) -> Result<Attempt<'_>, Denied> {
        self.begin_login_at(username, ip, Instant::now())
    }

    fn begin_login_at(
        &self,
        username: &str,
        ip: &str,
        now: Instant,
    ) -> Result<Attempt<'_>, Denied> {
        let ip_limits = Limits {
            max_failures: self.config.ip_max_failures,
            max_in_flight: self.config.max_in_flight_per_ip,
            success_clears: false,
            parallel_floor: 1,
        };
        self.begin(
            vec![
                (format!("ip:{}", Self::ip_part(ip)), ip_limits),
                (
                    Self::account_key("login", username, ip),
                    self.account_limits(),
                ),
            ],
            now,
        )
    }

    /// Reserve a password change attempt (its own counters, apart from logins).
    pub fn begin_password_change(&self, username: &str, ip: &str) -> Result<Attempt<'_>, Denied> {
        self.begin(
            vec![(Self::account_key("pw", username, ip), self.account_limits())],
            Instant::now(),
        )
    }

    /// Reserve an attempt at the first-run setup code.
    pub fn begin_setup(&self, ip: &str) -> Result<Attempt<'_>, Denied> {
        self.begin(
            vec![(
                format!("setup:{}", Self::ip_part(ip)),
                self.account_limits(),
            )],
            Instant::now(),
        )
    }

    /// Reserve a check or redeem of an invite code, counted by address like logins (the same
    /// limit as the `ip:` key).
    pub fn begin_invite(&self, ip: &str) -> Result<Attempt<'_>, Denied> {
        let limits = Limits {
            max_failures: self.config.ip_max_failures,
            max_in_flight: self.config.max_in_flight_per_ip,
            success_clears: false,
            parallel_floor: 1,
        };
        self.begin(
            vec![(format!("invite:{}", Self::ip_part(ip)), limits)],
            Instant::now(),
        )
    }

    /// Reserve an attempt to sign in with an app password (OPDS, KOReader sync): `app:` keys per
    /// account and address and `appip:` per address, apart from the login ones, so a misbehaving
    /// app cannot lock anyone out of the web login. Failures count and lock like logins. Checking
    /// is cheap, so up to [`APP_PARALLEL`] attempts per key may be in flight at once.
    pub fn begin_app(&self, username: &str, ip: &str) -> Result<Attempt<'_>, Denied> {
        self.begin_app_at(username, ip, Instant::now())
    }

    fn begin_app_at(&self, username: &str, ip: &str, now: Instant) -> Result<Attempt<'_>, Denied> {
        let ip_limits = Limits {
            max_failures: self.config.ip_max_failures,
            max_in_flight: u32::MAX,
            success_clears: false,
            parallel_floor: APP_PARALLEL,
        };
        let account_limits = Limits {
            max_failures: self.config.max_failures,
            max_in_flight: u32::MAX,
            success_clears: true,
            parallel_floor: APP_PARALLEL,
        };
        self.begin(
            vec![
                (format!("appip:{}", Self::ip_part(ip)), ip_limits),
                (Self::account_key("app", username, ip), account_limits),
            ],
            now,
        )
    }

    /// All keys or none: check every key, make room for the new ones, then reserve them.
    fn begin(&self, keys: Vec<(String, Limits)>, now: Instant) -> Result<Attempt<'_>, Denied> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let forget_after = self.config.forget_after;

        for (key, limits) in &keys {
            let Some(entry) = entries.get(key) else {
                continue;
            };
            if let Some(until) = entry.locked_until.filter(|u| *u > now) {
                return Err(Denied {
                    retry_after: until - now,
                });
            }
            let failures = if now.duration_since(entry.last_failure) >= forget_after {
                0
            } else {
                entry.failures
            };
            let allowed = limits
                .max_failures
                .saturating_sub(failures)
                .max(limits.parallel_floor)
                .min(limits.max_in_flight);
            if entry.in_flight >= allowed {
                return Err(Denied {
                    retry_after: BUSY_RETRY,
                });
            }
        }

        let new_keys = keys
            .iter()
            .filter(|(k, _)| !entries.contains_key(k))
            .count();
        if new_keys > 0 {
            self.make_room(&mut entries, new_keys, now)?;
        }
        for (key, _) in &keys {
            let entry = entries
                .entry(key.clone())
                .or_insert_with(|| Entry::new(now));
            entry.forget_if_stale(now, forget_after);
            entry.in_flight += 1;
        }
        Ok(Attempt {
            limiter: self,
            keys,
            finished: false,
        })
    }

    /// Make space for `needed` new keys: drop forgotten entries, then the oldest unlocked ones.
    /// Locked and in-flight entries stay; if that leaves no room the new keys are refused.
    fn make_room(
        &self,
        entries: &mut HashMap<String, Entry>,
        needed: usize,
        now: Instant,
    ) -> Result<(), Denied> {
        let max_keys = self.config.max_keys;
        if entries.len() + needed <= max_keys {
            return Ok(());
        }
        entries.retain(|_, e| {
            e.pinned(now) || now.duration_since(e.last_failure) < self.config.forget_after
        });
        while entries.len() + needed > max_keys {
            let oldest = entries
                .iter()
                .filter(|(_, e)| !e.pinned(now))
                .min_by_key(|(_, e)| e.last_failure)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(key) => {
                    entries.remove(&key);
                }
                None => {
                    // Everything is locked or in use: say when the first lock ends.
                    let soonest = entries
                        .values()
                        .filter_map(|e| e.locked_until)
                        .filter(|u| *u > now)
                        .min()
                        .map_or(BUSY_RETRY, |u| u - now);
                    return Err(Denied {
                        retry_after: soonest.max(BUSY_RETRY),
                    });
                }
            }
        }
        Ok(())
    }

    fn release(&self, keys: &[(String, Limits)], outcome: Outcome, now: Instant) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (key, limits) in keys {
            // Reserved entries are never evicted, so this is always found.
            let Some(entry) = entries.get_mut(key) else {
                continue;
            };
            entry.in_flight = entry.in_flight.saturating_sub(1);
            match outcome {
                Outcome::Failure => self.count_failure(entry, limits, now),
                Outcome::Success if limits.success_clears => {
                    entry.failures = 0;
                    entry.locked_until = None;
                }
                Outcome::Success | Outcome::Abandoned => {}
            }
            if entry.failures == 0 && entry.in_flight == 0 {
                entries.remove(key);
            }
        }
    }

    fn count_failure(&self, entry: &mut Entry, limits: &Limits, now: Instant) {
        entry.forget_if_stale(now, self.config.forget_after);
        entry.failures += 1;
        entry.last_failure = now;
        if entry.failures >= limits.max_failures {
            let doublings = (entry.failures - limits.max_failures).min(16);
            let lockout = self
                .config
                .base_lockout
                .saturating_mul(1u32 << doublings)
                .min(self.config.max_lockout);
            entry.locked_until = Some(now + lockout);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> LimiterConfig {
        LimiterConfig {
            max_failures: 3,
            ip_max_failures: 100,
            max_in_flight_per_ip: 4,
            base_lockout: Duration::from_secs(10),
            max_lockout: Duration::from_secs(60),
            forget_after: Duration::from_secs(100),
            max_keys: 100,
        }
    }

    fn limiter() -> LoginLimiter {
        LoginLimiter::new(config())
    }

    /// Six failures lock an address, three lock an account.
    fn ip_limiter() -> LoginLimiter {
        LoginLimiter::new(LimiterConfig {
            ip_max_failures: 6,
            ..config()
        })
    }

    /// One failed login of `name` from `ip` at `now` (no overlap with other attempts).
    fn fail(l: &LoginLimiter, name: &str, ip: &str, now: Instant) {
        l.begin_login_at(name, ip, now).unwrap().failure_at(now);
    }

    /// How long a login would have to wait at `now`; `None` if it would be admitted (the probe
    /// attempt is given back without a penalty).
    fn wait(l: &LoginLimiter, name: &str, ip: &str, now: Instant) -> Option<Duration> {
        match l.begin_login_at(name, ip, now) {
            Ok(attempt) => {
                attempt.abandon();
                None
            }
            Err(denied) => Some(denied.retry_after),
        }
    }

    #[test]
    fn locks_after_max_failures_and_unlocks_with_time() {
        let l = limiter();
        let t0 = Instant::now();
        for _ in 0..2 {
            fail(&l, "a", "1", t0);
            assert_eq!(wait(&l, "a", "1", t0), None);
        }
        fail(&l, "a", "1", t0);
        assert_eq!(wait(&l, "a", "1", t0), Some(Duration::from_secs(10)));
        assert!(wait(&l, "a", "1", t0 + Duration::from_secs(5)).is_some());
        assert_eq!(wait(&l, "a", "1", t0 + Duration::from_secs(10)), None);
        assert_eq!(
            wait(&l, "b", "1", t0),
            None,
            "other usernames are not affected"
        );
        assert_eq!(
            wait(&l, "a", "2", t0),
            None,
            "other addresses are not affected"
        );
    }

    #[test]
    fn lockout_doubles_up_to_the_maximum() {
        let l = limiter();
        let mut t = Instant::now();
        let mut waits = Vec::new();
        for _ in 0..8 {
            // Each attempt comes after the previous lock ended, as a patient guesser's would.
            fail(&l, "k", "1", t);
            let w = wait(&l, "k", "1", t);
            waits.push(w.map_or(0, |d| d.as_secs()));
            t += w.unwrap_or_default().max(Duration::from_secs(5));
        }
        // failures 1,2 -> no lock; 3 -> 10 s; 4 -> 20 s; 5 -> 40 s; then capped at 60 s.
        assert_eq!(waits, [0, 0, 10, 20, 40, 60, 60, 60]);
    }

    #[test]
    fn success_and_idle_time_reset_the_count() {
        let l = limiter();
        let t0 = Instant::now();
        for _ in 0..3 {
            fail(&l, "k", "1", t0);
        }
        assert!(wait(&l, "k", "1", t0).is_some());
        let later = t0 + Duration::from_secs(11);
        l.begin_login_at("k", "1", later).unwrap().success();
        assert_eq!(wait(&l, "k", "1", later), None);

        fail(&l, "k", "1", later);
        fail(&l, "k", "1", later);
        // A long quiet period forgets the two earlier failures: this one is the first again.
        fail(&l, "k", "1", later + Duration::from_secs(200));
        assert_eq!(wait(&l, "k", "1", later + Duration::from_secs(200)), None);
    }

    #[test]
    fn parallel_attempts_cannot_outnumber_the_failures_left() {
        let l = limiter(); // max_failures 3
        let t0 = Instant::now();
        let a = l.begin_login_at("k", "1", t0).unwrap();
        let b = l.begin_login_at("k", "1", t0).unwrap();
        let c = l.begin_login_at("k", "1", t0).unwrap();
        assert!(
            wait(&l, "k", "1", t0).is_some(),
            "a fourth would be a guess beyond the limit"
        );
        // One failure leaves two failures and two attempts in flight: still full.
        a.failure_at(t0);
        assert!(wait(&l, "k", "1", t0).is_some());
        // An attempt that never verified anything gives its place back without a penalty.
        b.abandon();
        let d = l.begin_login_at("k", "1", t0).unwrap();
        d.success();
        c.failure_at(t0);
        // d's success cleared a's failure, then c failed: one failure, nothing in flight.
        assert_eq!(wait(&l, "k", "1", t0), None);
    }

    #[test]
    fn a_dropped_attempt_counts_as_a_failure_and_frees_its_place() {
        let l = limiter();
        for _ in 0..3 {
            drop(l.begin_login("k", "1").unwrap());
        }
        assert!(l.begin_login("k", "1").is_err(), "three drops lock the key");
        // Nothing stays reserved forever: an abandoned attempt leaves no entry behind.
        let l = limiter();
        l.begin_login("k", "1").unwrap().abandon();
        assert_eq!(l.len(), 0);
    }

    #[test]
    fn a_locked_key_admits_one_attempt_at_a_time_once_it_expires() {
        let l = limiter();
        let t0 = Instant::now();
        for _ in 0..3 {
            fail(&l, "k", "1", t0);
        }
        let t1 = t0 + Duration::from_secs(10);
        let first = l.begin_login_at("k", "1", t1).unwrap();
        assert!(wait(&l, "k", "1", t1).is_some());
        first.failure_at(t1);
        assert_eq!(wait(&l, "k", "1", t1), Some(Duration::from_secs(20)));
    }

    #[test]
    fn account_keys_for_login_and_password_change_are_separate() {
        let l = limiter();
        let t0 = Instant::now();
        for _ in 0..3 {
            l.begin_password_change("admin", "1")
                .unwrap()
                .failure_at(t0);
        }
        assert!(l.begin_password_change("admin", "1").is_err());
        assert_eq!(
            wait(&l, "admin", "1", t0),
            None,
            "a stolen session cannot lock the owner's login"
        );
        for _ in 0..3 {
            fail(&l, "root", "1", t0);
        }
        l.begin_password_change("root", "1").unwrap().abandon();
    }

    #[test]
    fn many_usernames_from_one_address_lock_the_address() {
        let l = ip_limiter();
        let t0 = Instant::now();
        for i in 0..6 {
            assert_eq!(wait(&l, &format!("user{i}"), "9.9.9.9", t0), None, "{i}");
            fail(&l, &format!("user{i}"), "9.9.9.9", t0);
        }
        // A seventh, never-seen username is refused: the address is locked, with the backoff.
        assert_eq!(
            wait(&l, "fresh", "9.9.9.9", t0),
            Some(Duration::from_secs(10))
        );
        assert_eq!(
            wait(&l, "fresh", "9.9.9.8", t0),
            None,
            "other addresses are not affected"
        );
        assert_eq!(
            wait(&l, "fresh", "9.9.9.9", t0 + Duration::from_secs(10)),
            None
        );
    }

    #[test]
    fn a_success_does_not_clear_the_address_failures() {
        let l = ip_limiter();
        let t0 = Instant::now();
        for i in 0..5 {
            fail(&l, &format!("u{i}"), "9.9.9.9", t0);
        }
        l.begin_login_at("mine", "9.9.9.9", t0).unwrap().success();
        fail(&l, "u9", "9.9.9.9", t0);
        assert!(
            wait(&l, "u10", "9.9.9.9", t0).is_some(),
            "6 failures, a success in between did not reset them"
        );
    }

    #[test]
    fn logins_from_one_address_in_flight_are_capped() {
        let l = limiter(); // max_in_flight_per_ip 4
        let t0 = Instant::now();
        let held: Vec<_> = (0..4)
            .map(|i| l.begin_login_at(&format!("u{i}"), "9.9.9.9", t0).unwrap())
            .collect();
        assert!(wait(&l, "u5", "9.9.9.9", t0).is_some());
        assert!(wait(&l, "u5", "9.9.9.8", t0).is_none(), "another address");
        for a in held {
            a.abandon();
        }
        assert_eq!(wait(&l, "u5", "9.9.9.9", t0), None);
    }

    #[test]
    fn a_full_map_keeps_locked_and_in_flight_entries_and_evicts_the_oldest_others() {
        let l = LoginLimiter::new(LimiterConfig {
            max_failures: 2,
            ip_max_failures: 1000,
            max_keys: 8, // each login uses two keys: `ip:` and `login:`
            ..config()
        });
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        // Locked (2 failures), from address 1 ...
        fail(&l, "locked", "1", at(1));
        fail(&l, "locked", "1", at(2));
        // ... a failure each from other addresses, older first, and one attempt still running.
        fail(&l, "old", "2", at(3));
        fail(&l, "newer", "3", at(4));
        let running = l.begin_login_at("running", "4", at(5)).unwrap();
        assert_eq!(l.len(), 8);
        assert!(wait(&l, "locked", "1", at(6)).is_some());

        // A new address needs two slots: the oldest unlocked entries go, nothing locked.
        let fresh = l.begin_login_at("fresh", "5", at(6)).unwrap();
        assert!(l.len() <= 8);
        assert!(
            wait(&l, "locked", "1", at(7)).is_some(),
            "the lock survived"
        );
        assert!(
            l.entries.lock().unwrap().contains_key("login:running|4"),
            "the running attempt survived"
        );
        running.abandon();
        fresh.abandon();
    }

    #[test]
    fn when_everything_is_locked_new_keys_are_refused_and_no_lock_is_dropped() {
        let l = LoginLimiter::new(LimiterConfig {
            max_failures: 1,
            ip_max_failures: 1,
            max_keys: 4,
            ..config()
        });
        let t0 = Instant::now();
        fail(&l, "a", "1", t0); // locks ip:1 and login:a|1
        fail(&l, "b", "2", t0); // locks ip:2 and login:b|2
        assert_eq!(l.len(), 4);
        let denied = wait(&l, "c", "3", t0).expect("no room for new keys");
        assert!(denied >= Duration::from_secs(1) && denied <= Duration::from_secs(10));
        assert!(wait(&l, "a", "1", t0).is_some(), "a is still locked");
        assert!(wait(&l, "b", "2", t0).is_some(), "b is still locked");
        assert_eq!(l.len(), 4);
        // Once the locks end and the entries are forgotten there is room again.
        let later = t0 + Duration::from_secs(101);
        assert_eq!(wait(&l, "c", "3", later), None);
    }

    #[test]
    fn keys_ignore_case_and_surrounding_spaces() {
        assert_eq!(
            LoginLimiter::account_key("login", "  Alice ", "1.2.3.4"),
            LoginLimiter::account_key("login", "alice", "1.2.3.4")
        );
        assert_ne!(
            LoginLimiter::account_key("login", "alice", "1.2.3.4"),
            LoginLimiter::account_key("login", "alice", "1.2.3.5")
        );
        assert_ne!(
            LoginLimiter::account_key("login", "alice", "1.2.3.4"),
            LoginLimiter::account_key("pw", "alice", "1.2.3.4")
        );
    }

    #[test]
    fn app_password_failures_lock_apart_from_logins_and_checks_may_overlap() {
        let l = limiter();
        let now = Instant::now();
        for _ in 0..3 {
            l.begin_app_at("alice", "1.1.1.1", now)
                .unwrap()
                .failure_at(now);
        }
        let denied = l.begin_app_at("alice", "1.1.1.1", now).unwrap_err();
        assert_eq!(denied.retry_after, Duration::from_secs(10));
        // The web login of the same account and address is not affected, nor another address.
        assert_eq!(wait(&l, "alice", "1.1.1.1", now), None);
        l.begin_app_at("alice", "2.2.2.2", now).unwrap().abandon();
        // And a password failure does not count against app passwords.
        fail(&l, "bob", "1.1.1.1", now);
        l.begin_app_at("bob", "1.1.1.1", now).unwrap().abandon();

        // Checking an app password is cheap and apps fetch many covers at once: up to
        // APP_PARALLEL attempts may overlap, even with failures on the account.
        let l = limiter();
        l.begin_app_at("carol", "3.3.3.3", now)
            .unwrap()
            .failure_at(now);
        let held: Vec<_> = (0..APP_PARALLEL)
            .map(|_| l.begin_app_at("carol", "3.3.3.3", now).unwrap())
            .collect();
        assert!(l.begin_app_at("carol", "3.3.3.3", now).is_err());
        for attempt in held {
            attempt.abandon();
        }
        l.begin_app_at("carol", "3.3.3.3", now).unwrap().abandon();
    }

    #[test]
    fn an_app_password_success_clears_the_account_but_not_the_address() {
        let l = LoginLimiter::new(LimiterConfig {
            ip_max_failures: 4,
            ..config()
        });
        let now = Instant::now();
        for _ in 0..2 {
            l.begin_app_at("dave", "4.4.4.4", now)
                .unwrap()
                .failure_at(now);
        }
        l.begin_app_at("dave", "4.4.4.4", now).unwrap().success();
        // The account is clear again (it would lock at 3), but the address kept its 2 failures:
        // two more from anywhere on it lock it for every user name.
        for name in ["x", "y"] {
            l.begin_app_at(name, "4.4.4.4", now)
                .unwrap()
                .failure_at(now);
        }
        assert!(l.begin_app_at("dave", "4.4.4.4", now).is_err());
    }
}
