//! Downloading a cover image from a provider's URL: only http(s) to public addresses (see
//! [`crate::ssrf`]), with timeouts, a size cap and a check that the bytes really are an image.

use std::time::Duration;

use reqwest::header;

use crate::ssrf::{self, CoverGuard};

/// The biggest cover we accept: 8 MiB.
pub const MAX_COVER_BYTES: usize = 8 * 1024 * 1024;
/// Smaller than this is a placeholder (Open Library answers a 1x1 GIF for unknown covers).
pub const MIN_COVER_BYTES: usize = 1_000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

/// A downloaded image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub bytes: Vec<u8>,
    /// `image/jpeg`, `image/png`, `image/webp` or `image/gif`, from the bytes (not the server).
    pub mime: &'static str,
}

/// The HTTP client used for covers: it refuses private and local addresses, also behind a
/// redirect or a DNS name, according to `guard`.
pub fn client(guard: CoverGuard) -> reqwest::Result<reqwest::Client> {
    ssrf::harden(
        reqwest::Client::builder()
            .user_agent(metadata::USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(TOTAL_TIMEOUT),
        guard,
    )
    .build()
}

/// The image type of `bytes`, from its first bytes.
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// An error without the URL (providers' URLs can carry keys) but with its cause: "error
/// following redirect: cover URL points at a private or local address".
fn describe(e: reqwest::Error) -> String {
    use std::error::Error as _;
    let e = e.without_url();
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// Download `url` with a client from [`client`] (`guard` must be the one it was built with).
/// The error says why not, in words fit for a log line.
pub async fn download(
    client: &reqwest::Client,
    guard: CoverGuard,
    url: &str,
    max_bytes: usize,
) -> Result<Downloaded, String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("bad cover URL: {e}"))?;
    ssrf::check_url(&parsed, guard)?;
    let mut response = client
        .get(parsed)
        .header(header::ACCEPT, "image/*")
        .send()
        .await
        .map_err(|e| format!("cover request failed: {}", describe(e)))?;
    if !response.status().is_success() {
        return Err(format!("cover request answered {}", response.status()));
    }
    if response
        .content_length()
        .is_some_and(|n| n > u64::try_from(max_bytes).unwrap_or(u64::MAX))
    {
        return Err(format!("cover is bigger than {max_bytes} bytes"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("cover download failed: {}", describe(e)))?
    {
        if bytes.len() + chunk.len() > max_bytes {
            return Err(format!("cover is bigger than {max_bytes} bytes"));
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.len() < MIN_COVER_BYTES {
        return Err(format!(
            "cover is only {} bytes: a placeholder",
            bytes.len()
        ));
    }
    let mime = sniff(&bytes).ok_or("the cover is not a JPEG, PNG, WebP or GIF image")?;
    Ok(Downloaded { bytes, mime })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_recognised_by_their_first_bytes() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0]), Some("image/jpeg"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(sniff(b"GIF89a...."), Some("image/gif"));
        assert_eq!(sniff(b"RIFF\x10\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"<html>"), None);
        assert_eq!(sniff(b""), None);
        assert_eq!(sniff(b"RIFF\x10\0\0\0WAVEfmt "), None);
    }
}
