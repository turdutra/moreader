//! Session tokens: 32 random bytes, base64url without padding (43 characters). The server keeps
//! only the SHA-256 of the token (`devices.token_hash`), so a copy of the database does not let
//! anyone sign in. SHA-256 (no salt, no stretching) is right here because the token is already
//! 256 bits of randomness, unlike a password.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

/// A fresh random token to give to the client.
pub fn generate() -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// What is stored in the database for `token`: lowercase hex SHA-256.
pub fn hash(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_43_url_safe_characters_and_unique() {
        let a = generate();
        let b = generate();
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "{a}"
        );
    }

    #[test]
    fn hash_is_sha256_hex() {
        // Known test vector: SHA-256("abc").
        assert_eq!(
            hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hash_differs_from_the_token_and_is_stable() {
        let t = generate();
        assert_ne!(hash(&t), t);
        assert_eq!(hash(&t), hash(&t));
        assert_eq!(hash(&t).len(), 64);
    }
}
