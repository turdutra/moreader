//! `/api/v1/speech` (ADR 0039, slice 10): read aloud with the voices of a speech server of one's
//! own that has OpenAI's speech interface (Kokoro-FastAPI, for one). Off (404) unless
//! `MOREADER_TTS_URL` is set. The text goes to that one address and nowhere else; it is not logged,
//! stored or cached, and neither is the audio.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::{StreamExt, stream};
use matcher::ssrf::{ConfiguredEndpoint, EndpointError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ErrorBody};
use crate::mail::SendLimiter;
use crate::session::AuthUser;
use crate::state::AppState;

/// The longest text of one request, in characters.
const MAX_TEXT_CHARS: usize = 1000;
const MAX_REQUEST_BYTES: usize = 16 * 1024;
/// The most audio passed on for one request (1000 characters are about a minute, 1 MB of MP3).
const MAX_AUDIO_BYTES: usize = 8 * 1024 * 1024;
/// How long one sentence may take, from asking to its last byte (a small CPU).
const TIMEOUT: Duration = Duration::from_secs(60);
const VOICES_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_VOICES_BYTES: usize = 256 * 1024;
const MAX_VOICES: usize = 500;
/// How long the speech server's list of voices is kept.
const VOICES_KEPT: Duration = Duration::from_secs(3600);
/// Sentences one user may ask for in [`WINDOW`]. A sentence lasts a few seconds, 3 at double
/// speed (20 a minute); the room above that is for dialogue in short lines, skipping and retries.
const PER_WINDOW: usize = 120;
const WINDOW: Duration = Duration::from_secs(60);
/// Sentences being made at the same time, for everyone together.
const CONCURRENT: usize = 4;
const SLOT_WAIT: Duration = Duration::from_secs(10);

/// The configured speech server.
pub struct Speech {
    speak: ConfiguredEndpoint,
    list: ConfiguredEndpoint,
    model: String,
    /// `MOREADER_TTS_VOICES`, when set: the server is then not asked.
    configured: Option<Vec<SpeechVoice>>,
    listed: Mutex<Option<(Instant, Vec<SpeechVoice>)>>,
    limiter: SendLimiter,
    gate: Arc<Semaphore>,
    max_audio: usize,
}

impl Speech {
    /// `url` is the base address, with or without its `/v1`.
    pub fn new(
        url: &str,
        key: Option<String>,
        model: Option<String>,
        voices: Option<&str>,
    ) -> Result<Self, String> {
        let trimmed = url.trim().trim_end_matches('/');
        let base = if trimmed.ends_with("/v1") {
            trimmed.to_owned()
        } else {
            format!("{trimmed}/v1")
        };
        if trimmed.is_empty() {
            return Err("the URL is empty".to_owned());
        }
        Ok(Self {
            speak: ConfiguredEndpoint::new(&base, "audio/speech", TIMEOUT, MAX_AUDIO_BYTES)?
                .with_bearer(key.clone()),
            list: ConfiguredEndpoint::new(&base, "audio/voices", VOICES_TIMEOUT, MAX_VOICES_BYTES)?
                .with_bearer(key),
            model: model.unwrap_or_else(|| "kokoro".to_owned()),
            configured: voices.map(parse_voices).transpose()?,
            listed: Mutex::new(None),
            limiter: SendLimiter::new(PER_WINDOW, WINDOW),
            gate: Arc::new(Semaphore::new(CONCURRENT)),
            max_audio: MAX_AUDIO_BYTES,
        })
    }

    /// Change the per-user limit (tests).
    #[must_use]
    pub fn with_limit(mut self, requests: usize, window: Duration) -> Self {
        self.limiter = SendLimiter::new(requests, window);
        self
    }

    /// Change the cap on the audio of one request (tests).
    #[must_use]
    pub fn with_audio_limit(mut self, bytes: usize) -> Self {
        self.max_audio = bytes;
        self
    }

    async fn voices(&self) -> Result<Vec<SpeechVoice>, ApiError> {
        if let Some(voices) = &self.configured {
            return Ok(voices.clone());
        }
        let mut listed = self.listed.lock().await;
        if let Some((at, voices)) = listed.as_ref()
            && at.elapsed() < VOICES_KEPT
        {
            return Ok(voices.clone());
        }
        let (status, answer) = self.list.get().await.map_err(endpoint_error)?;
        if status != 200 {
            tracing::warn!(
                status,
                "the speech server did not list its voices (set MOREADER_TTS_VOICES if it cannot)"
            );
            return Err(refused());
        }
        let voices = listed_voices(&answer).ok_or_else(unusable)?;
        *listed = Some((Instant::now(), voices.clone()));
        Ok(voices)
    }
}

/// One voice of the speech server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SpeechVoice {
    /// What `POST /api/v1/speech` takes as `voice`.
    pub id: String,
    pub name: String,
    /// `en-US`, `pt-BR`; empty when it is not known (offer the voice for every book).
    pub language: String,
}

#[derive(Deserialize, ToSchema)]
pub struct SpeechRequest {
    /// 1 to 1000 characters.
    pub text: String,
    /// The `id` of a voice.
    pub voice: String,
    /// The language of the book (`en`, `pt-BR`); the voice decides how the text is read.
    #[serde(default)]
    pub language: String,
}

/// The language a voice of Kokoro speaks, from its name: `af_bella` is American English (`a`),
/// female (`f`).
fn kokoro_language(id: &str) -> Option<&'static str> {
    let mut chars = id.chars();
    let language = chars.next()?;
    if !matches!(chars.next()?, 'f' | 'm') || chars.next()? != '_' {
        return None;
    }
    Some(match language {
        'a' => "en-US",
        'b' => "en-GB",
        'e' => "es",
        'f' => "fr",
        'h' => "hi",
        'i' => "it",
        'j' => "ja",
        'p' => "pt-BR",
        'z' => "zh",
        _ => return None,
    })
}

/// `af_bella` is shown as `Bella`.
fn voice_name(id: &str) -> String {
    let name = match kokoro_language(id) {
        Some(_) => &id[3..],
        None => id,
    };
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => id.to_owned(),
    }
}

fn usable_id(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= 100 && !id.chars().any(char::is_control)
}

fn voice(id: &str, language: Option<&str>, name: Option<&str>) -> SpeechVoice {
    let given = |v: Option<&str>| {
        v.map(str::trim)
            .filter(|v| !v.is_empty() && v.chars().count() <= 100)
            .map(str::to_owned)
    };
    SpeechVoice {
        id: id.to_owned(),
        language: given(language)
            .or_else(|| kokoro_language(id).map(str::to_owned))
            .unwrap_or_default(),
        name: given(name).unwrap_or_else(|| voice_name(id)),
    }
}

/// `MOREADER_TTS_VOICES`: `id:language:name`, separated by commas; language and name may be left
/// out.
fn parse_voices(list: &str) -> Result<Vec<SpeechVoice>, String> {
    let voices: Vec<SpeechVoice> = list
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let mut parts = entry.splitn(3, ':');
            let id = parts.next().unwrap_or_default().trim();
            if !usable_id(id) {
                return Err(format!("not a voice: {entry}"));
            }
            Ok(voice(id, parts.next(), parts.next()))
        })
        .collect::<Result<_, _>>()?;
    if voices.is_empty() {
        return Err("MOREADER_TTS_VOICES names no voice".to_owned());
    }
    Ok(voices)
}

/// Kokoro-FastAPI's `{"voices": ["af_bella", ...]}`, or objects with `id` (or `name`).
fn listed_voices(answer: &[u8]) -> Option<Vec<SpeechVoice>> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let entries = answer.get("voices").unwrap_or(&answer).as_array()?;
    Some(
        entries
            .iter()
            .filter_map(|entry| {
                if let Some(id) = entry.as_str() {
                    return usable_id(id).then(|| voice(id, None, None));
                }
                let text = |key| entry.get(key).and_then(Value::as_str);
                let id = text("id").or_else(|| text("name"))?;
                usable_id(id).then(|| {
                    // Kokoro-FastAPI repeats the id as the name; ours reads better.
                    voice(id, text("language"), text("name").filter(|n| *n != id))
                })
            })
            .take(MAX_VOICES)
            .collect(),
    )
}

pub(crate) fn body_limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(MAX_REQUEST_BYTES)
}

fn disabled() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "speech_disabled",
        "This server has no speech server.",
    )
}

fn failed(code: &'static str, message: &str) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, code, message)
}

fn unusable() -> ApiError {
    failed(
        "speech_failed",
        "The speech server sent an unusable answer.",
    )
}

fn refused() -> ApiError {
    failed("speech_failed", "The speech server refused the request.")
}

fn endpoint_error(error: EndpointError) -> ApiError {
    // The error has no URL and no text of the user in it.
    tracing::warn!(%error, "speech server request failed");
    match error {
        EndpointError::TooLarge => unusable(),
        EndpointError::Timeout | EndpointError::Unreachable(_) => {
            failed("speech_unavailable", "The speech server cannot be reached.")
        }
    }
}

/// The voices of the speech server.
#[utoipa::path(
    get, path = "/api/v1/speech/voices", operation_id = "speech_voices", tag = "speech",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = [SpeechVoice]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No speech server is set up (`speech_disabled`; `GET /api/v1/info` says `features.speech: false`)", body = ErrorBody),
        (status = 502, description = "It cannot be reached (`speech_unavailable`) or did not answer properly (`speech_failed`)", body = ErrorBody),
    )
)]
pub(crate) async fn voices(
    State(state): State<AppState>,
    _user: AuthUser,
) -> Result<Json<Vec<SpeechVoice>>, ApiError> {
    let speech = state.speech().ok_or_else(disabled)?;
    Ok(Json(speech.voices().await?))
}

/// Speak a sentence: MP3 at normal speed (players change the speed themselves).
#[utoipa::path(
    post, path = "/api/v1/speech", operation_id = "speak", tag = "speech",
    security(("bearer" = []), ("cookie" = [])),
    request_body = SpeechRequest,
    responses(
        (status = 200, description = "The audio, `Cache-Control: no-store`", body = Vec<u8>, content_type = "audio/mpeg"),
        (status = 400, description = "Empty or too long text, or a bad voice (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No speech server is set up (`speech_disabled`)", body = ErrorBody),
        (status = 413, description = "The request body is too large (`invalid_request`)", body = ErrorBody),
        (status = 429, description = "More than 120 in a minute (`rate_limited`); see `Retry-After`", body = ErrorBody),
        (status = 502, description = "The speech server cannot be reached (`speech_unavailable`) or did not answer properly (`speech_failed`)", body = ErrorBody),
        (status = 503, description = "Busy (`server_busy`, `speech_busy`); see `Retry-After`", body = ErrorBody),
    )
)]
pub(crate) async fn speak(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<SpeechRequest>,
) -> Result<Response, ApiError> {
    let speech = state.speech().ok_or_else(disabled)?;
    let text = req.text.trim();
    if text.is_empty() || req.text.chars().count() > MAX_TEXT_CHARS {
        return Err(ApiError::bad_request(
            "invalid_request",
            "text must be 1 to 1000 characters.",
        ));
    }
    if !usable_id(&req.voice) || req.language.chars().count() > 35 {
        return Err(ApiError::bad_request(
            "invalid_request",
            "voice must be the id of a voice.",
        ));
    }
    speech.limiter.take(user.id).map_err(|secs| {
        ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            format!("Too many sentences at once. Try again in {secs} seconds."),
        )
        .with_retry_after(secs)
    })?;
    let slot = tokio::time::timeout(SLOT_WAIT, Arc::clone(&speech.gate).acquire_owned())
        .await
        .map_err(|_| ApiError::busy(5))?
        .map_err(ApiError::internal)?;

    let body = json!({
        "model": speech.model, "voice": req.voice, "input": text,
        "response_format": "mp3", "speed": 1.0,
    });
    let mut answer = speech
        .speak
        .post_json_stream(body.to_string())
        .await
        .map_err(endpoint_error)?;
    match answer.status().as_u16() {
        200 => {}
        429 | 503 => {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "speech_busy",
                "The speech server is busy.",
            )
            .with_retry_after(5));
        }
        status => {
            // Not the answer's text: it may repeat what was sent.
            tracing::warn!(
                status,
                "the speech server refused the request (check MOREADER_TTS_KEY and _MODEL)"
            );
            return Err(refused());
        }
    }
    let audio = answer
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            v.split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        })
        .is_some_and(|v| matches!(v.as_str(), "audio/mpeg" | "audio/mp3"));
    let cap = speech.max_audio;
    if !audio || answer.content_length().is_some_and(|n| n > cap as u64) {
        tracing::warn!("the speech server's answer is not an MP3 of a usable size");
        return Err(unusable());
    }
    // The first piece before the answer starts, so that a failure can still be said.
    let first = match answer.chunk().await {
        Ok(Some(chunk)) if !chunk.is_empty() && chunk.len() <= cap => chunk,
        _ => return Err(unusable()),
    };
    let sent = first.len();
    let rest = stream::unfold(
        Some((answer, sent, slot)),
        move |state: Option<(_, usize, OwnedSemaphorePermit)>| async move {
            let (mut answer, sent, slot): (reqwest::Response, _, _) = state?;
            match answer.chunk().await {
                Ok(None) => None,
                Ok(Some(chunk)) if sent + chunk.len() <= cap => {
                    let sent = sent + chunk.len();
                    Some((Ok(chunk), Some((answer, sent, slot))))
                }
                // Too long or broken off: the client gets a broken answer, never a cut sentence
                // that looks whole.
                _ => Some((Err(std::io::Error::other("the audio was cut off")), None)),
            }
        },
    );
    let body = stream::iter([Ok::<_, std::io::Error>(first)]).chain(rest);
    Ok((
        [
            (header::CONTENT_TYPE, "audio/mpeg"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(body),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kokoro_names_say_their_language() {
        for (id, language) in [
            ("af_bella", "en-US"),
            ("am_adam", "en-US"),
            ("bf_emma", "en-GB"),
            ("ef_dora", "es"),
            ("ff_siwis", "fr"),
            ("hm_omega", "hi"),
            ("if_sara", "it"),
            ("jf_alpha", "ja"),
            ("pf_dora", "pt-BR"),
            ("pm_alex", "pt-BR"),
            ("zf_xiaobei", "zh"),
        ] {
            assert_eq!(kokoro_language(id), Some(language), "{id}");
        }
        for id in ["alloy", "xf_a", "ax_a", "af", "a", "", "éf_a"] {
            assert_eq!(kokoro_language(id), None, "{id}");
        }
        assert_eq!(voice("pf_dora", None, None).name, "Dora");
        assert_eq!(voice("alloy", None, None).name, "Alloy");
    }

    #[test]
    fn configured_voices_are_read() {
        let voices = parse_voices("alloy:en:Alloy one, pm_alex ,x::Ana: a").unwrap();
        let seen: Vec<_> = voices
            .iter()
            .map(|v| (v.id.as_str(), v.language.as_str(), v.name.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("alloy", "en", "Alloy one"),
                ("pm_alex", "pt-BR", "Alex"),
                ("x", "", "Ana: a"),
            ]
        );
        assert!(parse_voices(" , ").is_err());
        assert!(parse_voices(":en:x").is_err());
    }
}
