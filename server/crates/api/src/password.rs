//! Password hashing with argon2id (library defaults: 19 MiB, 2 passes, 1 lane; the OWASP minimum).
//! The hash is a PHC string (`$argon2id$v=19$...`) that carries its own salt and parameters, so
//! the defaults can change later without breaking old hashes.
//!
//! Hashing is CPU and memory heavy, so a [`HashPool`] runs it on the blocking pool with a small
//! number of slots (each hash takes about 19 MiB). Waiting for a slot is bounded: when the pool
//! stays full for longer than `max_wait` the call fails with 503 and `Retry-After` instead of
//! queueing without limit. A slot is held until the hash has really finished, even if the
//! request that wanted it was cancelled meanwhile.

use std::fmt;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;

use crate::error::ApiError;

/// Longest password accepted (bytes). Bounds the work an attacker can make us do.
pub const MAX_PASSWORD_BYTES: usize = 1024;
/// Shortest password accepted when setting one (characters).
pub const MIN_PASSWORD_CHARS: usize = 8;

/// Stands in for a secret in `Debug` output: prints `<redacted>`.
pub(crate) struct Redacted;

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// What a client is told to wait when the hashing pool is full.
const BUSY_RETRY_SECS: u64 = 2;

/// A bounded set of hashing slots.
#[derive(Debug, Clone)]
pub struct HashPool {
    slots: Arc<Semaphore>,
    max_wait: Duration,
}

/// A valid hash of a random password nobody knows, verified against when the user does not exist,
/// so that an unknown username costs as much time as a wrong password.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    let mut secret = [0u8; 16];
    rand::fill(&mut secret);
    hash(&format!("{secret:?}")).expect("argon2 can hash")
});

/// Hash a password (blocking, about 20-50 ms).
pub fn hash(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

/// Check a password against a PHC string (blocking). A malformed hash counts as a mismatch.
pub fn verify(password: &str, phc: &str) -> bool {
    Argon2::default()
        .verify_password(password.as_bytes(), phc)
        .is_ok()
}

impl HashPool {
    /// `slots` hashes at a time; a caller waits at most `max_wait` for one.
    pub fn new(slots: usize, max_wait: Duration) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(slots)),
            max_wait,
        }
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, ApiError> {
        let permit =
            match tokio::time::timeout(self.max_wait, self.slots.clone().acquire_owned()).await {
                Ok(Ok(permit)) => permit,
                Ok(Err(e)) => return Err(ApiError::internal(e)),
                Err(_) => return Err(ApiError::busy(BUSY_RETRY_SECS)),
            };
        // The permit moves into the job: it is freed when the hash is done, not when the caller
        // gives up.
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(ApiError::internal)
    }

    pub async fn hash(&self, password: String) -> Result<String, ApiError> {
        self.run(move || hash(&password))
            .await?
            .map_err(ApiError::internal)
    }

    pub async fn verify(&self, password: String, phc: String) -> Result<bool, ApiError> {
        self.run(move || verify(&password, &phc)).await
    }

    /// Verify against the user's hash, or against a dummy hash when there is no such user, so the
    /// time taken does not reveal whether the username exists. Always false for the dummy.
    pub async fn verify_or_dummy(
        &self,
        password: &str,
        phc: Option<&str>,
    ) -> Result<bool, ApiError> {
        match phc {
            Some(phc) => self.verify(password.to_owned(), phc.to_owned()).await,
            None => {
                self.verify(password.to_owned(), DUMMY_HASH.clone()).await?;
                Ok(false)
            }
        }
    }
}

/// Rules for a new password.
pub fn check_new_password(password: &str) -> Result<(), ApiError> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::bad_request(
            "password_too_long",
            format!("The password can be at most {MAX_PASSWORD_BYTES} bytes."),
        ));
    }
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(ApiError::bad_request(
            "password_too_short",
            format!("The password needs at least {MIN_PASSWORD_CHARS} characters."),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_verify_and_are_salted() {
        let a = hash("correct horse").unwrap();
        let b = hash("correct horse").unwrap();
        assert!(a.starts_with("$argon2id$"), "{a}");
        assert_ne!(a, b, "a fresh salt each time");
        assert!(verify("correct horse", &a));
        assert!(verify("correct horse", &b));
        assert!(!verify("wrong horse", &a));
    }

    #[test]
    fn a_malformed_hash_never_verifies() {
        assert!(!verify("x", "not a hash"));
        assert!(!verify("x", ""));
    }

    fn pool() -> HashPool {
        HashPool::new(4, Duration::from_secs(5))
    }

    #[tokio::test]
    async fn unknown_users_verify_false_but_do_the_work() {
        let pool = pool();
        assert!(!pool.verify_or_dummy("anything", None).await.unwrap());
        let h = pool.hash("secret-pass".into()).await.unwrap();
        assert!(pool.verify_or_dummy("secret-pass", Some(&h)).await.unwrap());
        assert!(!pool.verify_or_dummy("other-pass", Some(&h)).await.unwrap());
    }

    #[tokio::test]
    async fn a_full_pool_answers_503_with_retry_after_instead_of_queueing() {
        let pool = HashPool::new(1, Duration::from_millis(50));
        let held = pool.slots.clone().acquire_owned().await.unwrap();
        let started = std::time::Instant::now();
        let err = pool.hash("password".into()).await.unwrap_err();
        assert_eq!(err.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(err.code(), "server_busy");
        assert!(started.elapsed() < Duration::from_secs(2), "bounded wait");
        let err = pool.verify("a".into(), "b".into()).await.unwrap_err();
        assert_eq!(err.code(), "server_busy");
        drop(held);
        assert!(pool.hash("password".into()).await.is_ok(), "free again");
    }

    #[tokio::test]
    async fn a_zero_slot_pool_never_hashes() {
        let pool = HashPool::new(0, Duration::from_millis(10));
        assert_eq!(
            pool.hash("x".into()).await.unwrap_err().code(),
            "server_busy"
        );
    }

    #[test]
    fn redacted_hides_the_value() {
        assert_eq!(format!("{:?}", Redacted), "<redacted>");
    }

    #[test]
    fn new_password_rules() {
        assert!(check_new_password("12345678").is_ok());
        assert_eq!(
            check_new_password("short").unwrap_err().code(),
            "password_too_short"
        );
        assert_eq!(
            check_new_password(&"a".repeat(MAX_PASSWORD_BYTES + 1))
                .unwrap_err()
                .code(),
            "password_too_long"
        );
    }
}
