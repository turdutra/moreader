//! Read aloud through a speech server of one's own (ADR 0039, slice 10). The speech server is a
//! mock.

mod common;

use std::time::Duration;

use api::{AppState, Speech};
use axum::http::StatusCode;
use common::{App, Req, Res, test_config};
use serde_json::{Value, json};
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn app(speech: Option<Speech>) -> (App, String) {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::with_config(db, test_config()).with_config_dir(dir.path());
    if let Some(speech) = speech {
        state = state.with_speech(speech);
    }
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    app.create_user(&admin, "reader", "user").await;
    let user = app.token("reader", "test").await;
    (app, user)
}

fn speech(url: &str) -> Speech {
    Speech::new(url, None, None, None).unwrap()
}

fn say(text: &str) -> Value {
    json!({"text": text, "voice": "af_bella", "language": "en"})
}

async fn speak(app: &App, token: &str, body: Value) -> Res {
    app.send(Req::post("/api/v1/speech").bearer(token).json(body))
        .await
}

async fn voices(app: &App, token: &str) -> Res {
    app.send(Req::get("/api/v1/speech/voices").bearer(token))
        .await
}

fn mp3(bytes: &[u8]) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(bytes.to_vec(), "audio/mpeg")
}

#[tokio::test]
async fn off_without_a_speech_server() {
    let (app, user) = app(None).await;
    let r = app.send(Req::get("/api/v1/info")).await;
    assert_eq!(r.json["features"]["speech"], false);
    for r in [
        speak(&app, &user, say("a")).await,
        voices(&app, &user).await,
    ] {
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::NOT_FOUND, "speech_disabled")
        );
    }
}

#[tokio::test]
async fn a_sentence_is_passed_on_and_the_audio_comes_back() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/speech"))
        .and(header("authorization", "Bearer k-123"))
        .and(body_json(json!({
            "model": "tts-1", "voice": "af_bella", "input": "Call me Ishmael.",
            "response_format": "mp3", "speed": 1.0,
        })))
        .respond_with(mp3(b"ID3 sound"))
        .expect(2)
        .mount(&server)
        .await;
    // With and without the `/v1`.
    for url in [server.uri(), format!("{}/v1/", server.uri())] {
        let speech = Speech::new(&url, Some("k-123".into()), Some("tts-1".into()), None).unwrap();
        let (app, user) = app(Some(speech)).await;
        let r = app.send(Req::get("/api/v1/info")).await;
        assert_eq!(r.json["features"]["speech"], true);
        let r = speak(&app, &user, say("  Call me Ishmael. \n")).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        assert_eq!(r.body, b"ID3 sound");
        assert_eq!(r.header("content-type"), "audio/mpeg");
        assert_eq!(r.header("cache-control"), "no-store");
    }
}

#[tokio::test]
async fn nothing_is_sent_for_a_refused_request() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(mp3(b"x"))
        .mount(&server)
        .await;
    let (app, user) = app(Some(speech(&server.uri()))).await;
    for body in [
        say(""),
        say("  "),
        say(&"a".repeat(1001)),
        json!({"text": "x", "voice": ""}),
        json!({"text": "x", "voice": "a\nb"}),
    ] {
        let r = speak(&app, &user, body.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}");
    }
    let r = speak(&app, &user, say(&"a".repeat(20_000))).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    let r = app.send(Req::post("/api/v1/speech").json(say("x"))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = app
        .send(Req::post("/api/v1/speech").cookie(&user).json(say("x")))
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
    assert!(server.received_requests().await.unwrap().is_empty());
    // 1000 characters is fine, however many bytes.
    let r = speak(&app, &user, say(&"\u{e9}".repeat(1000))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn what_the_speech_server_answers_becomes_a_clean_error() {
    let cases: Vec<(ResponseTemplate, StatusCode, &str)> = vec![
        (
            ResponseTemplate::new(401).set_body_string("bad key k-123"),
            StatusCode::BAD_GATEWAY,
            "speech_failed",
        ),
        (
            ResponseTemplate::new(500).set_body_string("boom: Call me Ishmael."),
            StatusCode::BAD_GATEWAY,
            "speech_failed",
        ),
        (
            ResponseTemplate::new(503),
            StatusCode::SERVICE_UNAVAILABLE,
            "speech_busy",
        ),
        // The wrong type, and nothing at all.
        (
            ResponseTemplate::new(200).set_body_raw(b"<html>".to_vec(), "text/html"),
            StatusCode::BAD_GATEWAY,
            "speech_failed",
        ),
        (mp3(b""), StatusCode::BAD_GATEWAY, "speech_failed"),
        // Too large.
        (mp3(&[0; 101]), StatusCode::BAD_GATEWAY, "speech_failed"),
    ];
    for (answer, status, code) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(answer)
            .mount(&server)
            .await;
        let speech = speech(&server.uri()).with_audio_limit(100);
        let (app, user) = app(Some(speech)).await;
        let r = speak(&app, &user, say("Call me Ishmael.")).await;
        assert_eq!((r.status, r.error_code()), (status, code), "{:?}", r.json);
        let body = r.json.to_string();
        assert!(
            !body.contains("k-123") && !body.contains("Ishmael"),
            "{body}"
        );
    }

    // A redirect is not followed: nothing reaches the other server.
    let other = MockServer::start().await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", other.uri().as_str()))
        .mount(&server)
        .await;
    let (app1, user) = app(Some(speech(&server.uri()))).await;
    let r = speak(&app1, &user, say("hello")).await;
    assert_eq!(r.error_code(), "speech_failed");
    assert!(other.received_requests().await.unwrap().is_empty());

    // Nobody there.
    let (app2, user) = app(Some(speech("http://127.0.0.1:9"))).await;
    let r = speak(&app2, &user, say("hello")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_GATEWAY, "speech_unavailable")
    );
}

/// A speech server that takes longer than the server waits is "away", not a hang.
#[tokio::test]
async fn a_slow_speech_server_is_given_up() {
    // A listener that accepts and never answers.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let endpoint = matcher::ssrf::ConfiguredEndpoint::new(
        &url,
        "v1/audio/speech",
        Duration::from_millis(200),
        100,
    )
    .unwrap();
    let error = endpoint.post_json_stream("{}".into()).await.unwrap_err();
    assert!(
        matches!(error, matcher::ssrf::EndpointError::Timeout),
        "{error}"
    );
}

#[tokio::test]
async fn sentences_are_limited_per_user() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(mp3(b"x"))
        .mount(&server)
        .await;
    let speech = speech(&server.uri()).with_limit(2, Duration::from_secs(60));
    let (app, user) = app(Some(speech)).await;
    for _ in 0..2 {
        assert_eq!(speak(&app, &user, say("a")).await.status, StatusCode::OK);
    }
    let r = speak(&app, &user, say("a")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.header("retry-after").parse::<u64>().unwrap() > 0);
    let admin = app.token("admin", "other").await;
    assert_eq!(speak(&app, &admin, say("a")).await.status, StatusCode::OK);
}

#[tokio::test]
async fn voices_are_asked_for_once_and_named() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/audio/voices"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "voices": ["af_bella", {"id": "pm_alex", "name": "pm_alex"}, {"id": "alloy"}]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let (app, user) = app(Some(speech(&server.uri()))).await;
    let wanted = json!([
        {"id": "af_bella", "name": "Bella", "language": "en-US"},
        {"id": "pm_alex", "name": "Alex", "language": "pt-BR"},
        {"id": "alloy", "name": "Alloy", "language": ""},
    ]);
    for _ in 0..2 {
        let r = voices(&app, &user).await;
        assert_eq!((r.status, &r.json), (StatusCode::OK, &wanted));
    }
    let r = app.send(Req::get("/api/v1/speech/voices")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_speech_server_without_a_list_needs_the_configured_voices() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let (app1, user) = app(Some(speech(&server.uri()))).await;
    let r = voices(&app1, &user).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_GATEWAY, "speech_failed")
    );

    let configured = Speech::new(&server.uri(), None, None, Some("nova:en:Nova")).unwrap();
    let (app2, user) = app(Some(configured)).await;
    let sent = server.received_requests().await.unwrap().len();
    let r = voices(&app2, &user).await;
    assert_eq!(
        r.json,
        json!([{"id": "nova", "name": "Nova", "language": "en"}])
    );
    assert_eq!(server.received_requests().await.unwrap().len(), sent);
}
