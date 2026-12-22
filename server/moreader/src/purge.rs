//! Deleting credentials nobody uses any more (ADR 0019): sessions idle beyond the idle timeout
//! (they are dead already, only their rows are left) and, only if the admin asked for it, app
//! passwords not used for a long time. And invites (ADR 0021) long after they were used or
//! expired. Once at startup, then once a day.

use std::time::Duration;

use db::{Db, app_passwords, devices, invites};
use tokio::task::JoinHandle;

const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const DAY_SECS: u64 = 24 * 60 * 60;
/// How long a used or expired invite stays in the admin's list.
const INVITE_KEPT: Duration = Duration::from_secs(30 * DAY_SECS);

/// How long a list of similar books that no work leads to is kept.
const SIMILAR_KEPT: Duration = Duration::from_secs(90 * DAY_SECS);

#[derive(Debug, Clone, Copy)]
pub struct Rules {
    /// The same timeout the server applies to each request.
    pub session_idle: Duration,
    /// `None` (the default): app passwords never expire.
    pub app_password_max_idle: Option<Duration>,
}

/// `MOREADER_APP_PASSWORD_MAX_IDLE_DAYS`: unset, empty or `0` means app passwords never expire.
pub fn parse_max_idle_days(value: Option<&str>) -> Result<Option<Duration>, String> {
    let Some(text) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let days = text
        .parse::<u64>()
        .map_err(|_| format!("{text:?} is not a number of days (0 turns expiry off)"))?;
    Ok((days > 0).then(|| Duration::from_secs(days.saturating_mul(DAY_SECS))))
}

/// The time before which a last use is too old.
fn cutoff(now: i64, max_idle: Duration) -> i64 {
    now.saturating_sub(i64::try_from(max_idle.as_secs()).unwrap_or(i64::MAX))
}

/// Delete what is stale at `now` (unix seconds). Returns `(sessions, app passwords, invites)`.
pub async fn run_once(db: &Db, rules: &Rules, now: i64) -> db::Result<(u64, u64, u64)> {
    let sessions = devices::delete_idle(db, cutoff(now, rules.session_idle)).await?;
    let apps = match rules.app_password_max_idle {
        Some(max_idle) => app_passwords::delete_idle(db, cutoff(now, max_idle)).await?,
        None => 0,
    };
    let invites = invites::purge(db, cutoff(now, INVITE_KEPT)).await?;
    // Similar books nothing refers to any more (ADR 0027).
    db::similar::purge(db, cutoff(now, SIMILAR_KEPT)).await?;
    Ok((sessions, apps, invites))
}

pub fn spawn(db: Db, rules: Rules) -> JoinHandle<()> {
    tokio::spawn(run(db, rules, EVERY, crate::scanning::unix_now))
}

/// Purge now and then every `every`, reading the time from `clock`.
async fn run(db: Db, rules: Rules, every: Duration, clock: impl Fn() -> i64 + Send) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await; // the first one is immediate: the purge at startup
        match run_once(&db, &rules, clock()).await {
            Ok((0, 0, 0)) => {}
            Ok((sessions, app_passwords, invites)) => {
                tracing::info!(
                    sessions,
                    app_passwords,
                    invites,
                    "deleted idle credentials and old invites"
                );
            }
            Err(e) => tracing::warn!(error = %e, "cannot delete idle credentials"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    use db::app_passwords::Purpose;
    use db::{UserRole, users};

    use super::*;

    const DAY: i64 = 24 * 60 * 60;
    const START: i64 = 1_000_000_000;

    /// A user with one session and one app password, both last used at `at`.
    async fn world(at: i64) -> (Db, i64) {
        let db = Db::open_in_memory().await.unwrap();
        let user = users::create(&db, "a", "hash", UserRole::User)
            .await
            .unwrap()
            .id;
        let device = devices::create(&db, user, "phone", "t").await.unwrap();
        devices::touch(&db, device.id, at).await.unwrap();
        let app = app_passwords::create(&db, user, "kobo", Purpose::Any, "s", "k")
            .await
            .unwrap();
        app_passwords::touch(&db, app.id, at).await.unwrap();
        (db, user)
    }

    async fn left(db: &Db, user: i64) -> (usize, usize) {
        (
            devices::list_for_user(db, user).await.unwrap().len(),
            app_passwords::list_for_user(db, user).await.unwrap().len(),
        )
    }

    fn rules(app_days: Option<&str>) -> Rules {
        Rules {
            session_idle: Duration::from_secs(90 * DAY_SECS),
            app_password_max_idle: parse_max_idle_days(app_days).unwrap(),
        }
    }

    #[test]
    fn the_app_password_limit_is_off_unless_set() {
        for off in [None, Some(""), Some("  "), Some("0")] {
            assert_eq!(parse_max_idle_days(off).unwrap(), None, "{off:?}");
        }
        assert_eq!(
            parse_max_idle_days(Some(" 30 ")).unwrap(),
            Some(Duration::from_secs(30 * DAY_SECS))
        );
        assert!(parse_max_idle_days(Some("-1")).is_err());
        assert!(parse_max_idle_days(Some("month")).is_err());
    }

    #[tokio::test]
    async fn sessions_go_after_the_idle_timeout_and_app_passwords_stay_by_default() {
        let (db, user) = world(START).await;
        // Exactly at the limit a request is still accepted, so the row stays.
        let kept = run_once(&db, &rules(None), START + 90 * DAY).await.unwrap();
        assert_eq!(kept, (0, 0, 0));
        let gone = run_once(&db, &rules(None), START + 90 * DAY + 1)
            .await
            .unwrap();
        assert_eq!(gone, (1, 0, 0));
        let later = run_once(&db, &rules(None), START + 10_000 * DAY)
            .await
            .unwrap();
        assert_eq!(later, (0, 0, 0));
        assert_eq!(left(&db, user).await, (0, 1));
    }

    #[tokio::test]
    async fn app_passwords_expire_only_when_a_limit_is_set() {
        let (db, user) = world(START).await;
        let rules = rules(Some("30"));
        assert_eq!(
            run_once(&db, &rules, START + 30 * DAY).await.unwrap(),
            (0, 0, 0)
        );
        assert_eq!(
            run_once(&db, &rules, START + 30 * DAY + 1).await.unwrap(),
            (0, 1, 0)
        );
        assert_eq!(left(&db, user).await, (1, 0));
    }

    #[tokio::test]
    async fn invites_go_thirty_days_after_they_were_used_or_expired() {
        let db = Db::open_in_memory().await.unwrap();
        let admin = users::create(&db, "a", "hash", UserRole::Admin)
            .await
            .unwrap()
            .id;
        let access = invites::InviteAccess::default();
        for (hash, expires_at) in [
            ("1", START + DAY),
            ("2", START + DAY),
            ("3", START + 90 * DAY),
        ] {
            let hash = hash.repeat(64);
            invites::create(&db, &hash, admin, &access, START, expires_at)
                .await
                .unwrap();
        }
        let used = invites::redeem(&db, &"2".repeat(64), "b", "hash", START + 2)
            .await
            .unwrap();
        assert!(matches!(used, invites::RedeemOutcome::Redeemed(_)));
        let rules = rules(None);
        // The used one (at START + 2) goes first, then the expired one (at START + DAY).
        let gone = |now| run_once(&db, &rules, now);
        assert_eq!(gone(START + 2 + 30 * DAY).await.unwrap().2, 0);
        assert_eq!(gone(START + 3 + 30 * DAY).await.unwrap().2, 1);
        assert_eq!(gone(START + 31 * DAY + 1).await.unwrap().2, 1);
        assert_eq!(invites::list(&db).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn the_task_purges_at_startup_and_again_as_time_passes() {
        let (db, user) = world(START).await;
        let fresh = devices::create(&db, user, "laptop", "t2").await.unwrap();
        devices::touch(&db, fresh.id, START + 50 * DAY)
            .await
            .unwrap();
        let now = Arc::new(AtomicI64::new(START + 100 * DAY));
        let clock = {
            let now = now.clone();
            move || now.load(Ordering::SeqCst)
        };
        let task = tokio::spawn(run(
            db.clone(),
            rules(None),
            Duration::from_millis(10),
            clock,
        ));
        wait_for_sessions(&db, user, 1).await; // the one from START, at startup
        now.store(START + 200 * DAY, Ordering::SeqCst);
        wait_for_sessions(&db, user, 0).await;
        task.abort();
    }

    async fn wait_for_sessions(db: &Db, user: i64, n: usize) {
        for _ in 0..500 {
            if left(db, user).await.0 == n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never got down to {n} sessions");
    }
}
