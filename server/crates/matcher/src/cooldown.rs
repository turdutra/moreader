//! Providers that said "rate limited" are left alone for a while, for all works, so we do not
//! hammer them. Kept in memory only: a restart forgets it.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// The wait after the first rate limit without a `Retry-After`; it doubles each time the
/// provider still refuses, up to [`MAX_WAIT`].
pub const FIRST_WAIT: Duration = Duration::from_secs(15 * 60);
/// The longest wait we choose ourselves.
pub const MAX_WAIT: Duration = Duration::from_secs(6 * 60 * 60);
/// The longest `Retry-After` we honour.
pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
struct State {
    /// Unix seconds.
    until: i64,
    /// Rate limits in a row.
    strikes: u32,
}

/// The cooldown of every provider, by name. Times are unix seconds.
#[derive(Default)]
pub struct Cooldowns(Mutex<HashMap<&'static str, State>>);

impl Cooldowns {
    fn states(&self) -> MutexGuard<'_, HashMap<&'static str, State>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// When the running cooldown of `provider` ends, if it has one.
    pub fn until(&self, provider: &str, now: i64) -> Option<i64> {
        self.states()
            .get(provider)
            .map(|s| s.until)
            .filter(|until| *until > now)
    }

    /// `provider` refused us at `now`: start a cooldown of `retry_after` when it said so, else of
    /// our own growing wait. Returns how long that is.
    pub fn rate_limited(
        &self,
        provider: &'static str,
        retry_after: Option<Duration>,
        now: i64,
    ) -> Duration {
        let mut states = self.states();
        let state = states.entry(provider).or_default();
        // Two requests that were under way together count as one refusal.
        if state.until <= now {
            state.strikes = state.strikes.saturating_add(1);
        }
        let ours = || {
            let doublings = state.strikes.saturating_sub(1).min(16);
            FIRST_WAIT.saturating_mul(1 << doublings).min(MAX_WAIT)
        };
        let wait = retry_after.map_or_else(ours, |d| d.min(MAX_RETRY_AFTER));
        let seconds = i64::try_from(wait.as_secs()).unwrap_or(i64::MAX);
        state.until = state.until.max(now.saturating_add(seconds));
        tracing::info!(
            provider,
            seconds,
            "metadata provider is rate limited: not asking it for a while"
        );
        wait
    }

    /// `provider` answered: the next rate limit starts from [`FIRST_WAIT`] again.
    pub fn answered(&self, provider: &str) {
        self.states().remove(provider);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_up_to_six_hours_and_an_answer_resets_it() {
        let c = Cooldowns::default();
        let mut now = 1_000;
        for minutes in [15, 30, 60, 120, 240, 360, 360] {
            let wait = c.rate_limited("p", None, now);
            assert_eq!(wait, Duration::from_secs(minutes * 60));
            let until = now + i64::try_from(wait.as_secs()).unwrap();
            assert_eq!(c.until("p", until - 1), Some(until));
            assert_eq!(c.until("p", until), None);
            now = until;
        }
        assert_eq!(c.until("other", 0), None);
        c.answered("p");
        assert_eq!(c.rate_limited("p", None, now), FIRST_WAIT);
    }

    #[test]
    fn retry_after_is_honoured_within_a_day() {
        let c = Cooldowns::default();
        let asked = Duration::from_secs(42);
        assert_eq!(c.rate_limited("p", Some(asked), 0), asked);
        assert_eq!(c.until("p", 0), Some(42));
        let week = Duration::from_secs(7 * 86_400);
        assert_eq!(c.rate_limited("q", Some(week), 0), MAX_RETRY_AFTER);
    }

    #[test]
    fn refusals_of_requests_under_way_together_count_once() {
        let c = Cooldowns::default();
        c.rate_limited("p", None, 0);
        assert_eq!(c.rate_limited("p", None, 1), FIRST_WAIT);
    }
}
