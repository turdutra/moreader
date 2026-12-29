//! One JSON error shape for the whole API: `{"error": "<code>", "message": "<text>"}`.
//! `error` is a stable snake_case code clients can match on; `message` is for humans.

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, Request};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use utoipa::ToSchema;

/// What a client is told to wait when the database did not answer in time.
const DATABASE_RETRY_SECS: u64 = 5;

/// The body of every error response.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    /// Stable machine-readable code, e.g. `invalid_credentials`.
    pub error: String,
    /// Human-readable explanation.
    pub message: String,
}

/// An error that turns into a JSON response. Handlers return `Result<_, ApiError>`.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
    retry_after: Option<u64>,
    www_authenticate: Option<&'static str>,
    content_range: Option<String>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            retry_after: None,
            www_authenticate: None,
            content_range: None,
        }
    }

    /// Add a `Retry-After` header (seconds).
    #[must_use]
    pub fn with_retry_after(mut self, secs: u64) -> Self {
        self.retry_after = Some(secs);
        self
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }

    pub fn code(&self) -> &'static str {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code, message)
    }

    /// Not signed in (or the session is no longer valid).
    pub fn unauthorized() -> Self {
        let mut e = Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Sign in to use this endpoint.",
        );
        e.www_authenticate = Some("Bearer");
        e
    }

    /// 401 for the protocols that use HTTP Basic (OPDS): the challenge makes apps ask for the
    /// username and app password.
    pub fn unauthorized_basic() -> Self {
        let mut e = Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Wrong or missing username or app password.",
        );
        e.www_authenticate = Some("Basic realm=\"moreader\", charset=\"UTF-8\"");
        e
    }

    pub fn invalid_credentials() -> Self {
        let mut e = Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "Wrong username or password.",
        );
        e.www_authenticate = Some("Bearer");
        e
    }

    /// 403 for what only an admin may do.
    pub fn admin_required() -> Self {
        Self::forbidden("admin_required", "Only an admin can do this.")
    }

    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, code, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", message)
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }

    /// 416 for a `Range` that starts past the end of a file of `len` bytes.
    pub fn range_not_satisfiable(len: u64) -> Self {
        let mut e = Self::new(
            StatusCode::RANGE_NOT_SATISFIABLE,
            "range_not_satisfiable",
            format!("The requested byte range does not fit the file ({len} bytes)."),
        );
        e.content_range = Some(format!("bytes */{len}"));
        e
    }

    pub fn too_many_attempts(retry_after_secs: u64) -> Self {
        let mut e = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_attempts",
            format!("Too many failed attempts. Try again in {retry_after_secs} seconds."),
        );
        e.retry_after = Some(retry_after_secs);
        e
    }

    /// The server is working at capacity (e.g. all password hashing slots are taken): try again.
    pub fn busy(retry_after_secs: u64) -> Self {
        let mut e = Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "server_busy",
            format!("The server is busy. Try again in {retry_after_secs} seconds."),
        );
        e.retry_after = Some(retry_after_secs);
        e
    }

    /// Log the cause and answer with a generic 500 (never leak internals to the client).
    pub fn internal(cause: impl std::fmt::Display) -> Self {
        tracing::error!(%cause, "internal error");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong on the server.",
        )
    }
}

impl From<db::Error> for ApiError {
    fn from(e: db::Error) -> Self {
        match e {
            db::Error::Conflict => Self::conflict("conflict", "That already exists."),
            db::Error::Invalid(message) => Self::bad_request("invalid_request", message),
            e if e.cannot_write() => {
                tracing::error!(
                    cause = %e,
                    "the database cannot be written: is the disk of the config folder full or read-only?"
                );
                Self::new(
                    StatusCode::INSUFFICIENT_STORAGE,
                    "storage_unavailable",
                    "The server cannot save anything now: its disk is full or read-only.",
                )
            }
            e if e.is_busy() => {
                tracing::warn!(cause = %e, "the database was busy for too long");
                Self::busy(DATABASE_RETRY_SECS)
            }
            other => Self::internal(other),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = ErrorBody {
            error: self.code.to_owned(),
            message: self.message,
        };
        let mut response = (self.status, Json(body)).into_response();
        let headers = response.headers_mut();
        if let Some(secs) = self.retry_after {
            headers.insert(header::RETRY_AFTER, HeaderValue::from(secs));
        }
        if let Some(range) = self.content_range
            && let Ok(value) = HeaderValue::from_str(&range)
        {
            headers.insert(header::CONTENT_RANGE, value);
        }
        if let Some(challenge) = self.www_authenticate {
            headers.insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static(challenge),
            );
        }
        response
    }
}

/// Answer with a 500 when a handler panics, instead of closing the connection without a word
/// (which a client takes for a server it cannot reach, and tries again). The panic itself is
/// written to the log by its hook.
pub(crate) async fn catch_panics(request: Request, next: axum::middleware::Next) -> Response {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::task::Poll;
    let (method, uri) = (request.method().clone(), request.uri().clone());
    let mut handler = std::pin::pin!(next.run(request));
    std::future::poll_fn(move |cx| {
        // What a handler shares outlives it either way: its locks are taken through poisoning.
        match catch_unwind(AssertUnwindSafe(|| handler.as_mut().poll(cx))) {
            Ok(poll) => poll,
            Err(_) => Poll::Ready({
                ApiError::internal(format!("{method} {} panicked", uri.path())).into_response()
            }),
        }
    })
    .await
}

/// `axum::Json` whose rejection (bad JSON, wrong content type) uses [`ApiError`], so even
/// malformed requests get the standard error body.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(rejection) => Err(json_rejection(rejection)),
        }
    }
}

fn json_rejection(rejection: JsonRejection) -> ApiError {
    ApiError::new(rejection.status(), "invalid_request", rejection.body_text())
}

/// `axum::extract::Path` whose rejection (e.g. a non-numeric id) uses [`ApiError`].
pub struct ApiPath<T>(pub T);

impl<S, T> axum::extract::FromRequestParts<S> for ApiPath<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        axum::extract::Path::<T>::from_request_parts(parts, state)
            .await
            .map(|axum::extract::Path(value)| Self(value))
            .map_err(|rejection| {
                ApiError::new(rejection.status(), "invalid_request", rejection.body_text())
            })
    }
}

/// `axum::extract::Query` whose rejection (e.g. `limit=abc`) uses [`ApiError`].
pub struct ApiQuery<T>(pub T);

impl<S, T> axum::extract::FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        axum::extract::Query::<T>::from_request_parts(parts, state)
            .await
            .map(|axum::extract::Query(value)| Self(value))
            .map_err(|rejection| {
                ApiError::new(rejection.status(), "invalid_request", rejection.body_text())
            })
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn a_handler_that_panics_answers_500_and_the_next_request_is_served() {
        async fn handler(uri: axum::http::Uri) -> &'static str {
            tokio::task::yield_now().await;
            assert_ne!(uri.path(), "/broken", "on purpose");
            "ok"
        }
        let app = Router::new()
            .fallback(handler)
            .layer(axum::middleware::from_fn(catch_panics));
        let ask = async |uri: &str| {
            let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
            app.clone().oneshot(request).await.unwrap()
        };
        let r = ask("/broken").await;
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = to_bytes(r.into_body(), 10_000).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"], "internal");
        assert!(!body.to_string().contains("on purpose"), "{body}");
        assert_eq!(ask("/fine").await.status(), StatusCode::OK);
    }
}
