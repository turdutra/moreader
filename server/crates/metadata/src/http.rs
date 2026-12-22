//! The HTTP plumbing every provider shares: one client with a generic User-Agent and timeouts,
//! a rate limiter, and the mapping from HTTP status to [`Error`].

use std::num::NonZeroU32;
use std::time::Duration;

use governor::{DefaultDirectRateLimiter, Quota, RateLimiter};
use reqwest::{RequestBuilder, StatusCode, header, redirect};
use serde_json::Value;

use crate::error::{Error, Result};

/// Sent to every provider. Generic on purpose: the program and its version, nothing about the
/// user or the machine.
pub const USER_AGENT: &str = concat!("moreader/", env!("CARGO_PKG_VERSION"));

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// The most of an answer that is read. The real ones are tens of KB.
pub const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
/// Redirects followed within one origin, where they are followed at all.
const MAX_SAME_ORIGIN_REDIRECTS: usize = 2;

/// Which redirects an API client follows. None of them by default: an answer could point anywhere,
/// the local network included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Redirects {
    None,
    /// Only to the same scheme, host and port as the request (Open Library answers an ISBN with
    /// the address of the edition).
    SameOrigin,
}

impl Redirects {
    fn policy(self) -> redirect::Policy {
        match self {
            Self::None => redirect::Policy::none(),
            Self::SameOrigin => redirect::Policy::custom(|attempt| {
                let previous = attempt.previous();
                let same = previous
                    .first()
                    .is_some_and(|first| first.origin() == attempt.url().origin());
                if same && previous.len() <= MAX_SAME_ORIGIN_REDIRECTS {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }),
        }
    }
}

pub(crate) struct Http {
    provider: &'static str,
    client: reqwest::Client,
    limiter: DefaultDirectRateLimiter,
}

impl Http {
    pub(crate) fn new(provider: &'static str, quota: Quota, redirects: Redirects) -> Result<Self> {
        let client = reqwest::Client::builder()
            .redirect(redirects.policy())
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| transport(provider, e))?;
        Ok(Self {
            provider,
            client,
            limiter: RateLimiter::direct(quota),
        })
    }

    pub(crate) fn set_quota(&mut self, quota: Quota) {
        self.limiter = RateLimiter::direct(quota);
    }

    pub(crate) fn get(&self, url: &str) -> RequestBuilder {
        self.client.get(url)
    }

    pub(crate) fn post(&self, url: &str) -> RequestBuilder {
        self.client.post(url)
    }

    /// Wait for the rate limiter, send, map errors, parse the body as JSON.
    pub(crate) async fn json(&self, request: RequestBuilder, what: &str) -> Result<Value> {
        self.exchange(request, what).await.1
    }

    /// Like [`Self::json`], with the headers of the answer (`None`: there was none).
    pub(crate) async fn exchange(
        &self,
        request: RequestBuilder,
        what: &str,
    ) -> (Option<(StatusCode, header::HeaderMap)>, Result<Value>) {
        self.limiter.until_ready().await;
        let response = match request
            .header(header::ACCEPT, "application/json")
            .send()
            .await
        {
            Ok(response) => response,
            Err(e) => return (None, Err(transport(self.provider, e))),
        };
        let status = response.status();
        let headers = response.headers().clone();
        let parsed = self.parse(status, &headers, response, what).await;
        (Some((status, headers)), parsed)
    }

    async fn parse(
        &self,
        status: StatusCode,
        headers: &header::HeaderMap,
        response: reqwest::Response,
        what: &str,
    ) -> Result<Value> {
        let retry_after = headers
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        let (bytes, complete) = self.body(response).await?;
        let body = String::from_utf8_lossy(&bytes);
        if !status.is_success() {
            return Err(self.status_error(status, retry_after, &body, what));
        }
        if !complete {
            return Err(Error::Parse {
                provider: self.provider,
                message: format!("{what}: the answer is over {MAX_BODY_BYTES} bytes"),
            });
        }
        serde_json::from_str(&body).map_err(|e| Error::Parse {
            provider: self.provider,
            message: format!("{what}: {e}; body starts: {}", snippet(&body)),
        })
    }

    /// The answer, up to [`MAX_BODY_BYTES`]; `false` if there was more, which is not read.
    async fn body(&self, mut response: reqwest::Response) -> Result<(Vec<u8>, bool)> {
        let mut out = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| transport(self.provider, e))?
        {
            let room = MAX_BODY_BYTES - out.len();
            if chunk.len() > room {
                out.extend_from_slice(&chunk[..room]);
                return Ok((out, false));
            }
            out.extend_from_slice(&chunk);
        }
        Ok((out, true))
    }

    fn status_error(
        &self,
        status: StatusCode,
        retry_after: Option<Duration>,
        body: &str,
        what: &str,
    ) -> Error {
        let provider = self.provider;
        match status {
            StatusCode::NOT_FOUND => Error::NotFound {
                provider,
                what: what.to_string(),
            },
            StatusCode::TOO_MANY_REQUESTS => Error::RateLimited {
                provider,
                retry_after,
            },
            // Google reports an exhausted quota as 403 + reason rateLimitExceeded
            StatusCode::FORBIDDEN
                if body.contains("rateLimitExceeded") || body.contains("dailyLimitExceeded") =>
            {
                Error::RateLimited {
                    provider,
                    retry_after,
                }
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Error::Auth {
                provider,
                message: format!("HTTP {}: {}", status.as_u16(), snippet(body)),
            },
            _ => Error::Http {
                provider,
                status: Some(status.as_u16()),
                message: format!("{what}: {}", snippet(body)),
            },
        }
    }
}

/// Map a reqwest error without the URL: URLs can carry an API key (`?key=...`).
fn transport(provider: &'static str, e: reqwest::Error) -> Error {
    let e = e.without_url();
    let kind = if e.is_timeout() {
        "timeout"
    } else if e.is_connect() {
        "connection failed"
    } else {
        "request failed"
    };
    Error::Http {
        provider,
        status: e.status().map(|s| s.as_u16()),
        message: format!("{kind}: {e}"),
    }
}

fn snippet(body: &str) -> String {
    let flat: String = body.chars().take(200).collect();
    flat.replace(['\n', '\r'], " ")
}

/// A quota of `n` requests per second.
pub(crate) fn per_second(n: u32) -> Quota {
    Quota::per_second(NonZeroU32::new(n.max(1)).expect("non-zero"))
}

/// `n` requests per minute with room for `burst` back-to-back.
pub(crate) fn per_minute(n: u32, burst: u32) -> Quota {
    Quota::per_minute(NonZeroU32::new(n.max(1)).expect("non-zero"))
        .allow_burst(NonZeroU32::new(burst.max(1)).expect("non-zero"))
}

// --- small JSON helpers shared by the providers ---

pub(crate) fn str_of(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A year from "2003", "2003-12-30", "December 2003", "c1999", "1818-01-01T00:00:00.000Z".
pub(crate) fn year_of(s: &str) -> Option<i32> {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(3)).find_map(|i| {
        let w = &b[i..i + 4];
        let before_ok = i == 0 || !b[i - 1].is_ascii_digit();
        let after_ok = i + 4 >= b.len() || !b[i + 4].is_ascii_digit();
        (before_ok
            && after_ok
            && w.iter().all(u8::is_ascii_digit)
            && (w[0] == b'1' || w[0] == b'2'))
            .then(|| s[i..i + 4].parse().ok())
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_is_generic() {
        assert!(USER_AGENT.starts_with("moreader/"));
        assert!(!USER_AGENT.contains('@'));
    }

    #[test]
    fn years() {
        assert_eq!(year_of("2003"), Some(2003));
        assert_eq!(year_of("2003-12-30"), Some(2003));
        assert_eq!(year_of("December 5, 1999"), Some(1999));
        assert_eq!(year_of("c1999"), Some(1999));
        assert_eq!(year_of("1818-01-01T00:00:00.000Z"), Some(1818));
        assert_eq!(year_of("12345"), None);
        assert_eq!(year_of("n.d."), None);
        assert_eq!(year_of(""), None);
    }
}
