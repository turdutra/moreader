//! `POST /api/v1/translate` (ADR 0020): a proxy to the household's own LibreTranslate, for the
//! web reader's popup. Off (404) unless `MOREADER_LIBRETRANSLATE_URL` is set. The text goes to that
//! one address and nowhere else; it is not logged or stored.

use std::time::Duration;

use axum::Json;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use matcher::ssrf::{ConfiguredEndpoint, EndpointError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ErrorBody};
use crate::mail::SendLimiter;
use crate::session::AuthUser;
use crate::state::AppState;

/// The longest text, in characters.
const MAX_TEXT_CHARS: usize = 1000;
/// The biggest request body (1000 characters, however they are escaped, and two codes).
const MAX_REQUEST_BYTES: usize = 16 * 1024;
/// The biggest answer read from LibreTranslate.
const MAX_ANSWER_BYTES: usize = 64 * 1024;
/// How long LibreTranslate may take (a small NAS CPU translating a paragraph).
const TIMEOUT: Duration = Duration::from_secs(30);
/// Requests one user may make in [`WINDOW`].
const PER_WINDOW: usize = 60;
const WINDOW: Duration = Duration::from_secs(60);
/// Requests to LibreTranslate at the same time, for everyone together.
const CONCURRENT: usize = 4;
const SLOT_WAIT: Duration = Duration::from_secs(10);

/// The configured LibreTranslate.
pub struct Translator {
    endpoint: ConfiguredEndpoint,
    key: Option<String>,
    limiter: SendLimiter,
    gate: Semaphore,
}

impl Translator {
    /// `url` is the address of the server (`http://libretranslate:5000`), `key` its API key if it
    /// asks for one.
    pub fn new(url: &str, key: Option<String>) -> Result<Self, String> {
        Ok(Self {
            endpoint: ConfiguredEndpoint::new(url, "translate", TIMEOUT, MAX_ANSWER_BYTES)?,
            key,
            limiter: SendLimiter::new(PER_WINDOW, WINDOW),
            gate: Semaphore::new(CONCURRENT),
        })
    }

    /// Change the per-user limit (tests).
    #[must_use]
    pub fn with_limit(mut self, requests: usize, window: Duration) -> Self {
        self.limiter = SendLimiter::new(requests, window);
        self
    }
}

/// The size limit of the request body.
pub(crate) fn body_limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(MAX_REQUEST_BYTES)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TranslateRequest {
    /// 1 to 1000 characters.
    pub text: String,
    /// The language of the text (`en`), or `auto` to let LibreTranslate guess.
    pub source: String,
    /// The language to translate into (`pt`).
    pub target: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TranslateResponse {
    pub translation: String,
    pub source: String,
    pub target: String,
    /// What LibreTranslate took the language to be, when `source` was `auto`.
    pub detected_source: Option<String>,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::bad_request("invalid_request", message)
}

fn failed(code: &'static str, message: &str) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, code, message)
}

fn disabled() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "translate_disabled",
        "This server is not set up to translate.",
    )
}

/// Translate a selection with the server's LibreTranslate.
#[utoipa::path(
    post, path = "/api/v1/translate", operation_id = "translate_text", tag = "dictionaries",
    security(("bearer" = []), ("cookie" = [])),
    request_body = TranslateRequest,
    responses(
        (status = 200, body = TranslateResponse),
        (status = 400, description = "Empty or too long text or a bad language code (`invalid_request`), or a language the translator does not have (`unsupported_language`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "Translation is not set up (`translate_disabled`; `GET /api/v1/info` says `features.translate: false`)", body = ErrorBody),
        (status = 413, description = "The request body is too large (`invalid_request`)", body = ErrorBody),
        (status = 429, description = "More than 60 in a minute (`rate_limited`); see `Retry-After`", body = ErrorBody),
        (status = 502, description = "LibreTranslate cannot be reached (`translator_unavailable`) or did not answer properly (`translate_failed`)", body = ErrorBody),
        (status = 503, description = "Busy (`server_busy`, `translator_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn translate(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<TranslateRequest>,
) -> Result<Json<TranslateResponse>, ApiError> {
    let translator = state.translator().ok_or_else(disabled)?;
    let text = req.text.trim();
    if text.is_empty() || req.text.chars().count() > MAX_TEXT_CHARS {
        return Err(invalid("text must be 1 to 1000 characters."));
    }
    if !(req.source == "auto" || dictionary::valid_lang(&req.source)) {
        return Err(invalid(
            "source must be a language code (\"en\") or \"auto\".",
        ));
    }
    if !dictionary::valid_lang(&req.target) {
        return Err(invalid("target must be a language code (\"pt\")."));
    }
    translator.limiter.take(user.id).map_err(|secs| {
        ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            format!("Too many translations. Try again in {secs} seconds."),
        )
        .with_retry_after(secs)
    })?;
    let _slot = tokio::time::timeout(SLOT_WAIT, translator.gate.acquire())
        .await
        .map_err(|_| ApiError::busy(5))?
        .map_err(ApiError::internal)?;

    let mut body = json!({
        "q": text, "source": req.source, "target": req.target, "format": "text",
    });
    if let Some(key) = &translator.key {
        body["api_key"] = Value::String(key.clone());
    }
    let (status, answer) = translator
        .endpoint
        .post_json(body.to_string())
        .await
        .map_err(|error| {
            // The error has no URL and no text of the user in it.
            tracing::warn!(%error, "LibreTranslate request failed");
            match error {
                EndpointError::TooLarge => failed(
                    "translate_failed",
                    "The translation service sent an unusable answer.",
                ),
                EndpointError::Timeout | EndpointError::Unreachable(_) => failed(
                    "translator_unavailable",
                    "The translation service cannot be reached.",
                ),
            }
        })?;
    let answer: Value = serde_json::from_slice(&answer).unwrap_or(Value::Null);
    match status {
        200 => {}
        400 => {
            return Err(ApiError::bad_request(
                "unsupported_language",
                "The translation service cannot translate between these languages.",
            ));
        }
        429 => {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "translator_busy",
                "The translation service is busy. Try again shortly.",
            )
            .with_retry_after(10));
        }
        other => {
            tracing::warn!(
                status = other,
                "LibreTranslate refused the request (check MOREADER_LIBRETRANSLATE_KEY)"
            );
            return Err(failed(
                "translate_failed",
                "The translation service refused the request.",
            ));
        }
    }
    let Some(translation) = answer.get("translatedText").and_then(Value::as_str) else {
        return Err(failed(
            "translate_failed",
            "The translation service sent an unusable answer.",
        ));
    };
    Ok(Json(TranslateResponse {
        translation: translation.to_owned(),
        detected_source: answer
            .pointer("/detectedLanguage/language")
            .and_then(Value::as_str)
            .map(str::to_owned),
        source: req.source,
        target: req.target,
    }))
}
