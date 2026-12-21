//! Installing, rebuilding and removing dictionaries from the web (ADR 0020, amendment). kaikki.org
//! is a mock server on this machine; nothing goes to the internet.

mod common;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use api::{AppState, clean_up_dictionary_leftovers};
use axum::http::StatusCode;
use common::{App, Req, Res, test_config};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EN: &str = "/dictionary/English/kaikki.org-dictionary-English.jsonl";

fn fixture() -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/dictionary/en-sample.jsonl"),
    )
    .unwrap()
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

/// An app whose dictionaries come from `source`, and an admin's token.
async fn app(source: &str, max_download: Option<u64>) -> (App, String) {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::with_config(db, test_config())
        .with_config_dir(dir.path())
        .with_dictionary_source(&format!("{source}/dictionary/"));
    if let Some(bytes) = max_download {
        state = state.with_dictionary_download_limit(bytes);
    }
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    (app, admin)
}

async fn serves(body: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(EN))
        .respond_with(body)
        .mount(&server)
        .await;
    server
}

fn file(body: Vec<u8>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_bytes(body)
}

async fn get(app: &App, token: &str, uri: &str) -> Res {
    app.send(Req::get(uri).bearer(token)).await
}

async fn start(app: &App, token: &str, lang: &str, source: &str) -> Res {
    app.send(
        Req::post("/api/v1/dictionary-jobs")
            .bearer(token)
            .json(json!({"lang": lang, "targets": ["pt"], "source": source})),
    )
    .await
}

async fn job(app: &App, token: &str) -> Value {
    get(app, token, "/api/v1/dictionary-jobs").await.json["job"].clone()
}

/// The job once it is over.
async fn finished(app: &App, token: &str) -> Value {
    for _ in 0..600 {
        let job = job(app, token).await;
        if ["done", "failed", "cancelled"].contains(&job["state"].as_str().unwrap()) {
            return job;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the job did not finish: {:?}", job(app, token).await);
}

/// The files in the folder of the dictionaries (and in its download folder).
fn files(app: &App) -> Vec<String> {
    let dir = app.config.path().join(dictionary::DIR);
    let mut out = Vec::new();
    for folder in ["", ".download"] {
        let Ok(listing) = std::fs::read_dir(dir.join(folder)) else {
            continue;
        };
        for entry in listing.map(Result::unwrap) {
            if entry.path().is_file() {
                out.push(entry.file_name().into_string().unwrap());
            }
        }
    }
    out.sort();
    out
}

#[tokio::test]
async fn download_build_install_rebuild_and_remove() {
    // Like kaikki.org: a gzipped copy when asked for one.
    let compressed = gzip(&fixture());
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(EN))
        .and(header("accept-encoding", "gzip"))
        .and(header(
            "user-agent",
            concat!("moreader/", env!("CARGO_PKG_VERSION")),
        ))
        .respond_with(file(compressed.clone()).insert_header("content-encoding", "gzip"))
        .expect(2)
        .mount(&server)
        .await;
    let (app, admin) = app(&server.uri(), None).await;

    let r = get(&app, &admin, "/api/v1/dictionary-jobs").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["job"], Value::Null);
    let codes: Vec<&str> = r.json["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["en", "pt", "es", "fr", "de", "it"]);
    assert_eq!(
        r.json["languages"][0],
        json!({"code": "en", "name": "English", "downloadable": true, "server_file_bytes": null})
    );
    assert_eq!(
        r.json["targets"][0],
        json!({"code": "pt", "name": "Portuguese"})
    );

    let r = start(&app, &admin, "en", "download").await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.json);
    assert_eq!(
        (&r.json["lang"], &r.json["state"], &r.json["targets"]),
        (&json!("en"), &json!("downloading"), &json!(["pt"]))
    );
    let done = finished(&app, &admin).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["downloaded_bytes"], compressed.len() as u64);
    assert_eq!(done["total_bytes"], compressed.len() as u64);
    assert!(done["entries"].as_u64().unwrap() >= 30, "{done}");
    assert!(done["lines"].as_u64().unwrap() >= 30, "{done}");
    assert_eq!(done["error"], Value::Null);
    assert!(done["finished_at"].as_i64().unwrap() > 0);
    // The download is gone.
    assert_eq!(files(&app), ["en.sqlite"]);
    let r = get(&app, &admin, "/api/v1/dictionaries").await;
    assert_eq!(
        (&r.json[0]["lang"], &r.json[0]["targets"]),
        (&json!("en"), &json!(["pt"]))
    );
    let r = get(&app, &admin, "/api/v1/dictionaries/en/lookup?q=mice").await;
    assert_eq!(r.json["phrase"][0]["word"], "mouse");

    // Again, over the old one.
    assert_eq!(
        start(&app, &admin, "en", "download").await.status,
        StatusCode::ACCEPTED
    );
    assert_eq!(finished(&app, &admin).await["state"], "done");
    assert_eq!(files(&app), ["en.sqlite"]);

    // Remove it.
    let remove = || Req::delete("/api/v1/dictionaries/en").bearer(&admin);
    assert_eq!(app.send(remove()).await.status, StatusCode::NO_CONTENT);
    assert!(files(&app).is_empty());
    assert_eq!(
        get(&app, &admin, "/api/v1/dictionaries").await.json,
        json!([])
    );
    assert_eq!(app.send(remove()).await.status, StatusCode::NOT_FOUND);
    let r = app
        .send(Req::delete("/api/v1/dictionaries/..%2F..%2Fx").bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn one_job_at_a_time_and_cancel() {
    let server = serves(file(fixture()).set_delay(Duration::from_secs(30))).await;
    let (app, admin) = app(&server.uri(), None).await;
    // An installed one, from before.
    let import = app.config.path().join("dictionaries/import");
    std::fs::create_dir_all(&import).unwrap();
    std::fs::write(import.join("en.jsonl"), fixture()).unwrap();
    start(&app, &admin, "en", "server_file").await;
    assert_eq!(finished(&app, &admin).await["state"], "done");

    let cancel = || Req::delete("/api/v1/dictionary-jobs").bearer(&admin);
    let r = app.send(cancel()).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "nothing is running");

    let r = start(&app, &admin, "en", "download").await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    for (lang, source) in [
        ("en", "download"),
        ("pt", "download"),
        ("en", "server_file"),
    ] {
        let r = start(&app, &admin, lang, source).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::CONFLICT, "job_running"),
            "{lang} {source}"
        );
    }
    // The one being built cannot be removed under its feet.
    let r = app
        .send(Req::delete("/api/v1/dictionaries/en").bearer(&admin))
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "job_running")
    );
    assert_eq!(job(&app, &admin).await["state"], "downloading");

    let r = app.send(cancel()).await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(r.json["state"], "cancelling");
    // Well before the 30 seconds of the mock.
    let done = finished(&app, &admin).await;
    assert_eq!(done["state"], "cancelled", "{done}");
    assert_eq!(done["error"], Value::Null);
    assert_eq!(files(&app), ["en.sqlite"], "the old one stays");

    // And the next one may start.
    let r = start(&app, &admin, "en", "server_file").await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(finished(&app, &admin).await["state"], "done");
}

#[tokio::test]
async fn a_file_on_the_server_needs_no_network() {
    // Nobody listens there.
    let (app, admin) = app("http://127.0.0.1:9", None).await;
    let r = start(&app, &admin, "en", "server_file").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "no_server_file")
    );
    let import = app.config.path().join("dictionaries/import");
    std::fs::create_dir_all(&import).unwrap();
    let compressed = gzip(&fixture());
    std::fs::write(import.join("en.jsonl.gz"), &compressed).unwrap();
    // A language kaikki.org is not asked for can still be built from a file.
    std::fs::write(import.join("sv.jsonl"), "{}").unwrap();
    let r = get(&app, &admin, "/api/v1/dictionary-jobs").await;
    let languages = r.json["languages"].as_array().unwrap();
    assert_eq!(languages[0]["server_file_bytes"], compressed.len() as u64);
    assert_eq!(
        languages.last().unwrap(),
        &json!({"code": "sv", "name": "sv", "downloadable": false, "server_file_bytes": 2})
    );

    let r = start(&app, &admin, "en", "server_file").await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.json);
    assert_eq!(r.json["source"], "server_file");
    let done = finished(&app, &admin).await;
    assert_eq!(done["state"], "done", "{done}");
    // The admin's file stays.
    assert!(import.join("en.jsonl.gz").is_file());
    assert_eq!(files(&app), ["en.sqlite"]);

    // Wrong content: a clear message, nothing installed.
    let r = start(&app, &admin, "sv", "server_file").await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    let failed = finished(&app, &admin).await;
    assert_eq!(failed["state"], "failed");
    assert!(
        failed["error"].as_str().unwrap().contains("no entries"),
        "{failed}"
    );
    assert_eq!(files(&app), ["en.sqlite"]);
}

/// Answers one request with `head` and `body`, then hangs up.
fn broken_server(head: &'static str, body: &'static str) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 4096];
        assert!(stream.read(&mut request).unwrap() > 0);
        stream
            .write_all(format!("{head}\r\n\r\n{body}").as_bytes())
            .unwrap();
    });
    format!("http://{address}")
}

#[tokio::test]
async fn a_download_that_goes_wrong_says_why() {
    let other = serves(file(fixture())).await;
    let cases = [
        (ResponseTemplate::new(404), None, "HTTP 404"),
        // Another origin is not followed.
        (
            ResponseTemplate::new(302)
                .insert_header("location", format!("{}{EN}", other.uri()).as_str()),
            None,
            "HTTP 302",
        ),
        (
            file(fixture()),
            Some(100),
            "bigger than the 0 MB this server downloads",
        ),
        // Cut short.
        (file(gzip(&fixture())[..200].to_vec()), None, "cannot read"),
    ];
    for (answer, limit, message) in cases {
        let server = serves(answer).await;
        let (app, admin) = app(&server.uri(), limit).await;
        start(&app, &admin, "en", "download").await;
        let failed = finished(&app, &admin).await;
        assert_eq!(failed["state"], "failed", "{message}: {failed}");
        assert!(
            failed["error"].as_str().unwrap().contains(message),
            "{message}: {failed}"
        );
        assert!(files(&app).is_empty(), "{message}");
    }
    assert!(other.received_requests().await.unwrap().is_empty());

    // The connection closes early; nobody there at all.
    let short = broken_server("HTTP/1.1 200 OK\r\nContent-Length: 1000", "{}");
    for source in [short.as_str(), "http://127.0.0.1:9"] {
        let (app, admin) = app(source, None).await;
        start(&app, &admin, "en", "download").await;
        let failed = finished(&app, &admin).await;
        assert_eq!(failed["state"], "failed", "{source}: {failed}");
        assert!(files(&app).is_empty(), "{source}");
    }
}

#[tokio::test]
async fn bad_requests_and_who_may() {
    let (app, admin) = app("http://127.0.0.1:9", None).await;
    for (body, status, code) in [
        (
            json!({"lang": "../x", "source": "download"}),
            StatusCode::BAD_REQUEST,
            "invalid_request",
        ),
        (
            json!({"lang": "en", "targets": ["Portuguese"], "source": "download"}),
            StatusCode::BAD_REQUEST,
            "invalid_request",
        ),
        (
            json!({"lang": "sv", "source": "download"}),
            StatusCode::BAD_REQUEST,
            "unsupported_language",
        ),
        (
            json!({"lang": "en", "source": "http://evil.example"}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
        ),
    ] {
        let r = app
            .send(
                Req::post("/api/v1/dictionary-jobs")
                    .bearer(&admin)
                    .json(body.clone()),
            )
            .await;
        assert_eq!((r.status, r.error_code()), (status, code), "{body}");
    }
    assert_eq!(job(&app, &admin).await, Value::Null);

    app.create_user(&admin, "reader", "user").await;
    let user = app.token("reader", "test").await;
    let requests = || {
        [
            Req::get("/api/v1/dictionary-jobs"),
            Req::post("/api/v1/dictionary-jobs").json(json!({"lang": "en", "source": "download"})),
            Req::delete("/api/v1/dictionary-jobs"),
            Req::delete("/api/v1/dictionaries/en"),
        ]
    };
    for request in requests() {
        let r = app.send(request.bearer(&user)).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::NOT_FOUND, "not_found")
        );
    }
    for request in requests() {
        assert_eq!(app.send(request).await.status, StatusCode::UNAUTHORIZED);
    }
    // A cookie without the CSRF header.
    let r = app
        .send(Req::delete("/api/v1/dictionaries/en").cookie(&admin))
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
    assert_eq!(job(&app, &admin).await, Value::Null);
}

#[test]
fn leftovers_are_cleaned_up_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let dictionaries = dir.path().join("dictionaries");
    let gone = [".download/en.jsonl.part", ".en.sqlite.new"];
    let kept = ["en.sqlite", "import/en.jsonl"];
    for name in gone.iter().chain(&kept) {
        let file = dictionaries.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "x").unwrap();
    }
    clean_up_dictionary_leftovers(dir.path()).unwrap();
    for name in gone {
        assert!(!dictionaries.join(name).exists(), "{name}");
    }
    for name in kept {
        assert!(dictionaries.join(name).exists(), "{name}");
    }
    // Nothing there at all is fine.
    clean_up_dictionary_leftovers(&dir.path().join("none")).unwrap();
}
