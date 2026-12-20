//! Password hashing with argon2id (library defaults: 19 MiB, 2 passes, 1 lane; the OWASP minimum).
//! The hash is a PHC string (`$argon2id$v=19$...`) that carries its own salt and parameters, so
//! the defaults can change later without breaking old hashes.
//!
//! Hashing is CPU and memory heavy, so the `*_async` functions run it on the blocking pool, and
//! a small semaphore keeps only a few running at once (each takes about 19 MiB).

use std::sync::LazyLock;

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;

use crate::error::ApiError;

/// Longest password accepted (bytes). Bounds the work an attacker can make us do.
pub const MAX_PASSWORD_BYTES: usize = 1024;
/// Shortest password accepted when setting one (characters).
pub const MIN_PASSWORD_CHARS: usize = 8;

static SLOTS: Semaphore = Semaphore::const_new(4);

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

pub async fn hash_async(password: String) -> Result<String, ApiError> {
    let _slot = SLOTS.acquire().await.map_err(ApiError::internal)?;
    tokio::task::spawn_blocking(move || hash(&password))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)
}

pub async fn verify_async(password: String, phc: String) -> Result<bool, ApiError> {
    let _slot = SLOTS.acquire().await.map_err(ApiError::internal)?;
    tokio::task::spawn_blocking(move || verify(&password, &phc))
        .await
        .map_err(ApiError::internal)
}

/// Verify against the user's hash, or against a dummy hash when there is no such user, so the
/// time taken does not reveal whether the username exists. Always false for the dummy.
pub async fn verify_or_dummy(password: &str, phc: Option<&str>) -> Result<bool, ApiError> {
    match phc {
        Some(phc) => verify_async(password.to_owned(), phc.to_owned()).await,
        None => {
            verify_async(password.to_owned(), DUMMY_HASH.clone()).await?;
            Ok(false)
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

    #[tokio::test]
    async fn unknown_users_verify_false_but_do_the_work() {
        assert!(!verify_or_dummy("anything", None).await.unwrap());
        let h = hash_async("secret-pass".into()).await.unwrap();
        assert!(verify_or_dummy("secret-pass", Some(&h)).await.unwrap());
        assert!(!verify_or_dummy("other-pass", Some(&h)).await.unwrap());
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
