use std::time::Duration;

/// Everything a provider call can fail with.
///
/// "No match" is **not** an error: `lookup_*` returns `Ok(None)` and `search` returns an empty
/// list. [`Error::NotFound`] is what the HTTP layer reports for a 404, and the providers turn it
/// into `Ok(None)` where a 404 simply means "this book is unknown".
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The provider said "slow down" (HTTP 429, or a quota error). Retry later.
    #[error("{provider}: rate limited (retry after {retry_after:?})")]
    RateLimited {
        provider: &'static str,
        retry_after: Option<Duration>,
    },
    /// HTTP 404: the resource does not exist at the provider.
    #[error("{provider}: not found: {what}")]
    NotFound {
        provider: &'static str,
        what: String,
    },
    /// Transport failure (DNS, TLS, timeout, connection reset) or an unexpected HTTP status.
    #[error("{provider}: HTTP error{}: {message}", status.map(|s| format!(" {s}")).unwrap_or_default())]
    Http {
        provider: &'static str,
        status: Option<u16>,
        message: String,
    },
    /// 401/403: the key or token is missing, wrong or expired.
    #[error("{provider}: not authorised ({message})")]
    Auth {
        provider: &'static str,
        message: String,
    },
    /// The response was received but is not what we expect (bad JSON, missing fields).
    #[error("{provider}: cannot parse response: {message}")]
    Parse {
        provider: &'static str,
        message: String,
    },
    /// The provider answered 200 but reported an error in the body (GraphQL `errors`).
    #[error("{provider}: API error: {message}")]
    Api {
        provider: &'static str,
        message: String,
    },
    /// This provider cannot do the requested operation (e.g. ASIN lookup on Open Library).
    #[error("{provider}: {operation} is not supported")]
    Unsupported {
        provider: &'static str,
        operation: &'static str,
    },
    /// The caller passed something that cannot be looked up (bad ISBN checksum, empty title).
    #[error("invalid input: {0}")]
    InvalidInput(String),
}

impl Error {
    /// True when trying the same call again later may work (rate limit, network, 5xx).
    pub fn is_retryable(&self) -> bool {
        match self {
            Error::RateLimited { .. } => true,
            Error::Http { status, .. } => status.is_none_or(|s| s >= 500 || s == 408),
            _ => false,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
