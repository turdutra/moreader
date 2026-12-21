//! The ADR 0020 dictionary and translation routes over HTTP. The dictionary is built from the
//! fixture; LibreTranslate is a mock server.

mod common;

use std::path::Path;
use std::time::Duration;

use api::{AppState, Translator};
use axum::http::StatusCode;
use common::{App, Req, Res, test_config};
use serde_json::{Value, json};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// An app with a signed-in user; with a translator at `translate` if given.
async fn app(translate: Option<Translator>) -> (App, String) {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::with_config(db, test_config()).with_config_dir(dir.path());
    if let Some(translator) = translate {
        state = state.with_translator(translator);
    }
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    app.create_user(&admin, "reader", "user").await;
    let user = app.token("reader", "test").await;
    (app, user)
}

async fn build(app: &App) {
    let options = dictionary::BuildOptions {
        lang: "en".into(),
        targets: vec!["pt".into()],
        input: Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/dictionary/en-sample.jsonl"),
        dir: app.config.path().join(dictionary::DIR),
        built_at: 1_750_000_000,
        max_input_bytes: dictionary::MAX_INPUT_BYTES,
    };
    dictionary::build(&options, &mut |_| {}).await.unwrap();
}

async fn get(app: &App, token: &str, uri: &str) -> Res {
    app.send(Req::get(uri).bearer(token)).await
}

#[tokio::test]
async fn list_download_and_look_up() {
    let (app, user) = app(None).await;
    // None yet.
    let r = get(&app, &user, "/api/v1/dictionaries").await;
    assert_eq!((r.status, &r.json), (StatusCode::OK, &json!([])));
    for uri in [
        "/api/v1/dictionaries/en/file",
        "/api/v1/dictionaries/en/lookup?q=kick",
    ] {
        assert_eq!(
            get(&app, &user, uri).await.status,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }

    build(&app).await;
    let r = get(&app, &user, "/api/v1/dictionaries").await;
    let one = &r.json[0];
    assert_eq!(r.json.as_array().unwrap().len(), 1);
    assert_eq!(
        (&one["lang"], &one["targets"]),
        (&json!("en"), &json!(["pt"]))
    );
    assert!(one["entries"].as_u64().unwrap() >= 30);
    assert_eq!(one["built_at"], 1_750_000_000);
    assert!(one["attribution"].as_str().unwrap().contains("Wiktionary"));
    assert!(one["license"].as_str().unwrap().contains("CC BY-SA"));

    // The whole file, with an ETag.
    let r = get(&app, &user, "/api/v1/dictionaries/en/file").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header("content-type"), "application/vnd.sqlite3");
    assert_eq!(r.body.len() as u64, one["size"].as_u64().unwrap());
    assert!(r.body.starts_with(b"SQLite format 3\0"));
    let etag = r.header("etag").to_owned();
    let again = app
        .send(
            Req::get("/api/v1/dictionaries/en/file")
                .bearer(&user)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    assert!(again.body.is_empty());

    // The expression first, then its words.
    let r = get(
        &app,
        &user,
        "/api/v1/dictionaries/en/lookup?q=%E2%80%9CKicked%20the%20bucket!%E2%80%9D&target=pt",
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let j = &r.json;
    assert_eq!(
        (&j["lang"], &j["query"], &j["target"]),
        (&json!("en"), &json!("Kicked the bucket"), &json!("pt"))
    );
    assert_eq!(j["phrase"][0]["word"], "kick the bucket");
    assert_eq!(j["phrase"][0]["translations"], json!(["bater as botas"]));
    assert_eq!(
        j["phrase"][0]["senses"][0]["glosses"],
        json!(["(idiom) To die."])
    );
    assert_eq!(
        j["phrase"][0]["senses"][0]["examples"],
        json!(["The old parrot kicked the bucket."])
    );
    let words: Vec<&str> = j["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["word"].as_str().unwrap())
        .collect();
    assert_eq!(words, ["Kicked", "the", "bucket"]);
    assert_eq!(j["words"][0]["entries"][0]["word"], "kick");
    assert!(j["attribution"].as_str().unwrap().contains("Wiktionary"));

    // One word, no target: no translations and no per-word part.
    let r = get(&app, &user, "/api/v1/dictionaries/en/lookup?q=mice").await;
    assert_eq!(r.json["phrase"][0]["word"], "mouse");
    assert_eq!(r.json["phrase"][0]["translations"], json!([]));
    assert_eq!(
        (&r.json["words"], &r.json["target"]),
        (&json!([]), &Value::Null)
    );

    // Bad input.
    for query in [
        "q=".to_owned(),
        "q=...".to_owned(),
        format!("q={}", "a".repeat(201)),
        format!("q={}", "a+".repeat(13)),
        "q=kick&target=..%2Fx".to_owned(),
        String::new(),
    ] {
        let r = get(
            &app,
            &user,
            &format!("/api/v1/dictionaries/en/lookup?{query}"),
        )
        .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{query}");
    }
    let ok = format!("/api/v1/dictionaries/en/lookup?q={}", "a+".repeat(12));
    assert_eq!(get(&app, &user, &ok).await.status, StatusCode::OK);
    // A language that is not installed, and names that are not languages.
    for lang in ["fr", "..%2F..%2Fmoreader", "EN", "en.sqlite"] {
        for what in ["file", "lookup?q=a"] {
            let r = get(&app, &user, &format!("/api/v1/dictionaries/{lang}/{what}")).await;
            assert_eq!(r.status, StatusCode::NOT_FOUND, "{lang} {what}");
        }
    }
    // Signed out.
    for uri in [
        "/api/v1/dictionaries",
        "/api/v1/dictionaries/en/file",
        "/api/v1/dictionaries/en/lookup?q=kick",
    ] {
        assert_eq!(
            app.send(Req::get(uri)).await.status,
            StatusCode::UNAUTHORIZED,
            "{uri}"
        );
    }
}

async fn translate(app: &App, token: &str, body: Value) -> Res {
    app.send(Req::post("/api/v1/translate").bearer(token).json(body))
        .await
}

fn say(text: &str) -> Value {
    json!({"text": text, "source": "en", "target": "pt"})
}

#[tokio::test]
async fn translation_is_off_without_a_server_for_it() {
    let (app, user) = app(None).await;
    let r = app.send(Req::get("/api/v1/info")).await;
    assert_eq!(r.json["features"]["translate"], false);
    let r = translate(&app, &user, say("hello")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "translate_disabled")
    );
}

#[tokio::test]
async fn translation_goes_to_the_configured_server() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/lt/translate"))
        .and(body_json(json!({
            "q": "kick the bucket", "source": "en", "target": "pt",
            "format": "text", "api_key": "secret-key",
        })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"translatedText": "bater as botas"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/lt/translate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "translatedText": "olá", "detectedLanguage": {"language": "en", "confidence": 90}
        })))
        .mount(&server)
        .await;
    // A private address (the mock is on 127.0.0.1) and a path prefix are fine: the admin chose it.
    let translator =
        Translator::new(&format!("{}/lt/", server.uri()), Some("secret-key".into())).unwrap();
    let (app, user) = app(Some(translator)).await;
    let r = app.send(Req::get("/api/v1/info")).await;
    assert_eq!(r.json["features"]["translate"], true);

    let r = translate(&app, &user, say("  kick the bucket \n")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        r.json,
        json!({"translation": "bater as botas", "source": "en", "target": "pt", "detected_source": null})
    );
    let r = translate(
        &app,
        &user,
        json!({"text": "hello", "source": "auto", "target": "pt"}),
    )
    .await;
    assert_eq!(
        (&r.json["translation"], &r.json["detected_source"]),
        (&json!("olá"), &json!("en"))
    );

    // Refused before anything is sent.
    let sent = server.received_requests().await.unwrap().len();
    for body in [
        say(""),
        say("   "),
        say(&"a".repeat(1001)),
        json!({"text": "x", "source": "english!", "target": "pt"}),
        json!({"text": "x", "source": "en", "target": "auto!"}),
    ] {
        let r = translate(&app, &user, body.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}");
    }
    let r = translate(&app, &user, json!({"text": "x"})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = translate(&app, &user, say(&"a".repeat(20_000))).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    let r = app
        .send(Req::post("/api/v1/translate").json(say("x")))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = app
        .send(Req::post("/api/v1/translate").cookie(&user).json(say("x")))
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
    assert_eq!(server.received_requests().await.unwrap().len(), sent);
    // 1000 characters is fine, however many bytes.
    let r = translate(&app, &user, say(&"\u{e9}".repeat(1000))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn what_libretranslate_answers_becomes_a_clean_error() {
    let cases: Vec<(ResponseTemplate, StatusCode, &str)> = vec![
        (
            ResponseTemplate::new(400).set_body_json(json!({"error": "xx is not supported"})),
            StatusCode::BAD_REQUEST,
            "unsupported_language",
        ),
        (
            ResponseTemplate::new(403).set_body_json(json!({"error": "Invalid API key k-123"})),
            StatusCode::BAD_GATEWAY,
            "translate_failed",
        ),
        (
            ResponseTemplate::new(429),
            StatusCode::SERVICE_UNAVAILABLE,
            "translator_busy",
        ),
        (
            ResponseTemplate::new(500).set_body_string("boom at /srv/x"),
            StatusCode::BAD_GATEWAY,
            "translate_failed",
        ),
        (
            ResponseTemplate::new(200).set_body_string("<html>"),
            StatusCode::BAD_GATEWAY,
            "translate_failed",
        ),
        (
            ResponseTemplate::new(200).set_body_string("x".repeat(100_000)),
            StatusCode::BAD_GATEWAY,
            "translate_failed",
        ),
    ];
    for (answer, status, code) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(answer)
            .mount(&server)
            .await;
        let (app, user) = app(Some(
            Translator::new(&server.uri(), Some("k-123".into())).unwrap(),
        ))
        .await;
        let r = translate(&app, &user, say("hello")).await;
        assert_eq!((r.status, r.error_code()), (status, code), "{:?}", r.json);
        let body = r.json.to_string();
        assert!(!body.contains("k-123") && !body.contains("boom"), "{body}");
    }

    // A redirect is not followed: nothing reaches the other server.
    let other = MockServer::start().await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(307).insert_header("location", other.uri().as_str()))
        .mount(&server)
        .await;
    let (app1, user) = app(Some(Translator::new(&server.uri(), None).unwrap())).await;
    let r = translate(&app1, &user, say("hello")).await;
    assert_eq!(r.error_code(), "translate_failed");
    assert!(other.received_requests().await.unwrap().is_empty());

    // Nobody there.
    let (app2, user) = app(Some(Translator::new("http://127.0.0.1:9", None).unwrap())).await;
    let r = translate(&app2, &user, say("hello")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_GATEWAY, "translator_unavailable")
    );
}

#[tokio::test]
async fn translations_are_limited_per_user() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"translatedText": "x"})))
        .mount(&server)
        .await;
    let translator = Translator::new(&server.uri(), None)
        .unwrap()
        .with_limit(2, Duration::from_secs(60));
    let (app, user) = app(Some(translator)).await;
    for _ in 0..2 {
        assert_eq!(
            translate(&app, &user, say("a")).await.status,
            StatusCode::OK
        );
    }
    let r = translate(&app, &user, say("a")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.header("retry-after").parse::<u64>().unwrap() > 0);
    // Another user has their own count.
    let admin = app.token("admin", "other").await;
    assert_eq!(
        translate(&app, &admin, say("a")).await.status,
        StatusCode::OK
    );
}

#[test]
fn only_plain_http_addresses_are_accepted() {
    for url in [
        "http://libretranslate:5000",
        "https://nas.local/lt/",
        "http://10.0.0.2:5000",
    ] {
        assert!(Translator::new(url, None).is_ok(), "{url}");
    }
    for url in [
        "libretranslate:5000",
        "file:///etc/passwd",
        "http://user:pass@host",
        "http://host/?a=b",
        "",
    ] {
        assert!(Translator::new(url, None).is_err(), "{url}");
    }
}
