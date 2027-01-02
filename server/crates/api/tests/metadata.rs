//! Metadata matching, the Inbox and editing works, through the real router, with a fake
//! provider (no network) and a local mock server for cover downloads.

mod common;

use std::sync::{Arc, Mutex};

use api::AppState;
use axum::http::StatusCode;
use common::{App, Library, Req, test_config};
use db::ItemKind;
use matcher::{Candidate, Matcher, MatcherConfig, MetadataProvider};
use metadata::Query;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Fake {
    results: Mutex<Vec<Candidate>>,
    failing: Mutex<bool>,
    /// What an ISBN lookup finds, by ISBN-13.
    by_isbn: Mutex<Option<(String, Candidate)>>,
    /// The titles that were searched for.
    asked: Mutex<Vec<String>>,
}

impl Fake {
    fn new(results: Vec<Candidate>) -> Arc<Self> {
        Arc::new(Self {
            results: Mutex::new(results),
            failing: Mutex::new(false),
            by_isbn: Mutex::new(None),
            asked: Mutex::default(),
        })
    }
}

#[async_trait::async_trait]
impl MetadataProvider for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }
    async fn lookup_isbn(&self, isbn: &str) -> metadata::Result<Option<Candidate>> {
        let found = self.by_isbn.lock().unwrap().clone();
        Ok(found.filter(|(known, _)| known == isbn).map(|(_, c)| c))
    }
    async fn search(&self, query: &Query) -> metadata::Result<Vec<Candidate>> {
        self.asked.lock().unwrap().push(format!("{query:?}"));
        if *self.failing.lock().unwrap() {
            return Err(metadata::Error::Http {
                provider: "fake",
                status: Some(503),
                message: "down".into(),
            });
        }
        Ok(self.results.lock().unwrap().clone())
    }
}

fn candidate(id: &str, title: &str, author: &str) -> Candidate {
    Candidate {
        provider: "fake".into(),
        external_id: id.into(),
        title: title.into(),
        authors: vec![author.into()],
        description: Some("From the provider".into()),
        published_year: Some(1965),
        language: Some("en".into()),
        raw: json!({"id": id}),
        ..Default::default()
    }
}

fn png() -> Vec<u8> {
    vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0,
        0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44,
        0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xFF, 0xFF, 0x3F, 0, 5, 0xFE, 2, 0xFE, 0xDC, 0xCC,
        0x59, 0xE7, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ]
}

fn multipart(name: &str, filename: &str, body: &[u8]) -> (String, Vec<u8>) {
    let boundary = "----moreadertest";
    let mut out = Vec::new();
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(body);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), out)
}

/// An app with an admin, a plain user and a library, whose matcher uses `provider`.
async fn rig(provider: Arc<Fake>) -> Library {
    rig_with(provider, |state| state).await
}

async fn rig_with(provider: Arc<Fake>, settings: impl FnOnce(AppState) -> AppState) -> Library {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let matcher = Matcher::with_cover_guard(
        db.clone(),
        dir.path(),
        vec![provider],
        MatcherConfig::default(),
        matcher::CoverGuard::Disabled, // covers come from a mock server on 127.0.0.1
    )
    .unwrap();
    let state = AppState::with_config(db, test_config())
        .with_config_dir(dir.path())
        .with_matcher(Arc::new(matcher));
    let app = App::from_state(settings(state), dir);
    let admin = app.setup_admin().await;
    app.create_user(&admin, "reader", "user").await;
    let user = app.token("reader", "test").await;
    let files = tempfile::tempdir().unwrap();
    let library = db::libraries::create(app.db(), "Books", files.path().to_str().unwrap(), None)
        .await
        .unwrap();
    Library {
        app,
        admin,
        user,
        dir: files,
        library_id: library.id,
    }
}

async fn admin_post(lib: &Library, uri: &str, body: Value) -> common::Res {
    lib.app
        .send(Req::post(uri).bearer(&lib.admin).json(body))
        .await
}

async fn admin_patch(lib: &Library, uri: &str, body: Value) -> common::Res {
    lib.app
        .send(Req::patch(uri).bearer(&lib.admin).json(body))
        .await
}

async fn admin_get(lib: &Library, uri: &str) -> common::Res {
    lib.app.send(Req::get(uri).bearer(&lib.admin)).await
}

/// How many works need review, as the admin's filter of the works list counts them.
async fn needing_review(lib: &Library) -> i64 {
    let filter = "%7B%22match_state%22%3A%22needs_review%22%7D";
    let r = admin_get(lib, &format!("/api/v1/works?filter={filter}")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    r.json["total"].as_i64().unwrap()
}

/// Make a work that needs review: two candidates that are too close to call.
async fn inbox_work(lib: &Library, title: &str) -> i64 {
    let work = lib.work(title, "Frank Herbert").await;
    lib.item(
        work,
        ItemKind::Epub,
        &format!("{title}.epub"),
        &[(&format!("{title}.epub"), 10)],
    )
    .await;
    let r = admin_post(lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    work
}

fn two_close() -> Vec<Candidate> {
    vec![
        candidate("A", "Dune", "Frank Herbert"),
        candidate("B", "Dune", "Frank Herbert Jr"),
    ]
}

#[tokio::test]
async fn editing_and_rematching_need_an_admin() {
    let lib = rig(Fake::new(two_close())).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let (item, _) = lib
        .item(work, ItemKind::Epub, "a.epub", &[("a.epub", 1)])
        .await;
    lib.item(work, ItemKind::Pdf, "a.pdf", &[("a.pdf", 1)])
        .await;
    let (ct, body) = multipart("file", "c.png", &png());
    let calls: Vec<(&str, String, Value)> = vec![
        ("POST", format!("/api/v1/works/{work}/match"), json!({})),
        (
            "PATCH",
            format!("/api/v1/works/{work}"),
            json!({"title": "x"}),
        ),
        (
            "POST",
            "/api/v1/works/merge".into(),
            json!({"into": work, "from": [999]}),
        ),
        ("POST", format!("/api/v1/items/{item}/split"), json!({})),
        ("POST", "/api/v1/works/link-duplicates".into(), json!({})),
    ];
    for (verb, uri, body) in calls {
        let build = |token: Option<&str>| {
            let req = match verb {
                "GET" => Req::get(&uri),
                "PATCH" => Req::patch(&uri),
                _ => Req::post(&uri),
            };
            let req = if body.is_null() {
                req
            } else {
                req.json(body.clone())
            };
            match token {
                Some(t) => req.bearer(t),
                None => req,
            }
        };
        let anonymous = lib.app.send(build(None)).await;
        assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED, "{verb} {uri}");
        let user = lib.app.send(build(Some(&lib.user))).await;
        assert_eq!(
            user.status,
            StatusCode::FORBIDDEN,
            "{verb} {uri}: {:?}",
            user.json
        );
        assert_eq!(user.error_code(), "admin_required", "{verb} {uri}");
    }
    // The cover upload too.
    let r = lib
        .app
        .send(
            Req::post(&format!("/api/v1/works/{work}/cover"))
                .bearer(&lib.user)
                .bytes_body(&ct, body.clone()),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = lib
        .app
        .send(Req::post(&format!("/api/v1/works/{work}/cover")).bytes_body(&ct, body))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // Nothing above changed anything.
    assert_eq!(
        lib.get(&format!("/api/v1/works/{work}")).await.json["title"],
        "Dune"
    );
}

#[tokio::test]
async fn cookie_sessions_need_the_csrf_header_for_the_new_writes() {
    let lib = rig(Fake::new(vec![])).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let login = lib.app.login("admin", common::PASSWORD, "browser").await;
    let cookie = login.cookie_token();
    let r = lib
        .app
        .send(
            Req::patch(&format!("/api/v1/works/{work}"))
                .cookie(&cookie)
                .json(json!({"title": "Hacked"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.error_code(), "csrf");
    let r = lib
        .app
        .send(
            Req::patch(&format!("/api/v1/works/{work}"))
                .cookie(&cookie)
                .csrf()
                .json(json!({"title": "Fine"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn a_work_that_needs_review_has_its_candidates_and_files() {
    let lib = rig(Fake::new(two_close())).await;
    let a = inbox_work(&lib, "Dune").await;
    let settled = lib.work("Settled", "Someone").await;
    db::matching::set_match(
        lib.app.db(),
        settled,
        db::matching::MatchState::Confirmed,
        None,
        1,
    )
    .await
    .unwrap();

    assert_eq!(needing_review(&lib).await, 1);
    let r = admin_get(&lib, &format!("/api/v1/works/{a}/match")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["state"], "needs_review");
    assert_eq!(r.json["items"][0]["kind"], "epub");
    assert_eq!(r.json["items"][0]["library"], "Books");
    assert_eq!(r.json["items"][0]["path"], "Dune.epub");
    assert_eq!(r.json["items"][0]["files"][0], "Dune.epub");
    let candidates = r.json["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0]["provider"], "fake");
    assert!(candidates[0]["score"].as_f64().unwrap() >= candidates[1]["score"].as_f64().unwrap());
    assert_eq!(candidates[0]["description"], "From the provider");
    assert_eq!(candidates[0]["cover_url"], Value::Null, "no cover to show");
}

#[tokio::test]
async fn a_rerun_applies_a_clear_match_and_reports_a_failure() {
    let provider = Fake::new(vec![candidate("A", "Dune", "Frank Herbert")]);
    let lib = rig(provider.clone()).await;
    let work = lib.work("dune", "frank herbert").await;
    lib.item(work, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
        .await;

    let r = admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["result"], "applied");
    assert_eq!(r.json["work"]["title"], "Dune");
    assert_eq!(r.json["work"]["description"], "From the provider");
    assert_eq!(r.json["work"]["published_year"], 1965);
    assert_eq!(r.json["work"]["match_state"], "auto_matched");
    assert_eq!(r.json["work"]["locked_fields"], json!([]));

    *provider.failing.lock().unwrap() = true;
    let r = admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    assert_eq!(r.json["result"], "failed");
    assert!(r.json["message"].as_str().unwrap().contains("HTTP error"));
    assert_eq!(
        r.json["work"]["match_state"], "auto_matched",
        "a failed re-run changes nothing"
    );

    let r = admin_post(&lib, "/api/v1/works/9999/match", json!({})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn without_a_matcher_the_matching_routes_answer_503() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let work = db::works::insert(
        app.db(),
        &db::works::NewWork {
            title: "W".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for (req, what) in [
        (
            Req::post(&format!("/api/v1/works/{work}/match"))
                .bearer(&admin)
                .json(json!({})),
            "match",
        ),
        (
            Req::get(&format!("/api/v1/works/{work}/candidates")).bearer(&admin),
            "candidates",
        ),
        (
            Req::post(&format!("/api/v1/works/{work}/apply"))
                .bearer(&admin)
                .json(json!({"provider": "p", "external_id": "1"})),
            "apply",
        ),
    ] {
        let r = app.send(req).await;
        assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{what}");
        assert_eq!(r.error_code(), "metadata_unavailable");
    }
    // Editing and the matching state do not need providers.
    let r = app
        .send(Req::get(&format!("/api/v1/works/{work}/match")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn a_manual_search_and_applying_a_result() {
    let lib = rig(Fake::new(vec![
        candidate("A", "Dune", "Frank Herbert"),
        candidate("M", "Dune Messiah", "Frank Herbert"),
    ]))
    .await;
    let work = lib.work("scan_garbage_01", "").await;
    lib.item(work, ItemKind::Epub, "g.epub", &[("g.epub", 1)])
        .await;

    let r = admin_get(
        &lib,
        &format!("/api/v1/works/{work}/candidates?q=Dune&author=Frank%20Herbert"),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["candidates"][0]["external_id"], "A");
    assert_eq!(r.json["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(r.json["errors"], json!([]));

    // Searching stored nothing.
    let w = lib.get(&format!("/api/v1/works/{work}")).await;
    assert_eq!(w.json["match_state"], Value::Null);

    let r = admin_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake", "external_id": "A"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["title"], "Dune");
    assert_eq!(r.json["match_state"], "confirmed");
    assert_eq!(r.json["authors"][0]["name"], "Frank Herbert");

    let r = admin_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake", "external_id": "nope"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.error_code(), "candidate_gone");
    let r = admin_post(
        &lib,
        "/api/v1/works/9999/apply",
        json!({"provider": "fake", "external_id": "A"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = admin_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);

    let long = "x".repeat(201);
    let r = admin_get(&lib, &format!("/api/v1/works/{work}/candidates?q={long}")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_search_that_hits_an_outage_says_so() {
    let provider = Fake::new(vec![]);
    *provider.failing.lock().unwrap() = true;
    let lib = rig(provider).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let r = admin_get(&lib, &format!("/api/v1/works/{work}/candidates")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["candidates"], json!([]));
    assert!(r.json["errors"][0].as_str().unwrap().contains("fake"));
}

#[tokio::test]
async fn choosing_a_candidate_ends_the_review() {
    let lib = rig(Fake::new(two_close())).await;
    let work = inbox_work(&lib, "Dune").await;
    let r = admin_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake", "external_id": "B"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["authors"][0]["name"], "Frank Herbert Jr");
    assert_eq!(needing_review(&lib).await, 0);
}

#[tokio::test]
async fn no_match_ends_the_review_and_the_job_leaves_it_alone() {
    let lib = rig(Fake::new(two_close())).await;
    let work = inbox_work(&lib, "Dune").await;
    let r = admin_post(&lib, &format!("/api/v1/works/{work}/no-match"), json!({})).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(needing_review(&lib).await, 0);
    assert_eq!(
        lib.get(&format!("/api/v1/works/{work}")).await.json["match_state"],
        "no_match"
    );
    assert!(
        db::matching::candidates(lib.app.db(), work)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        db::matching::pending_works(lib.app.db(), i64::MAX, 10)
            .await
            .unwrap()
            .is_empty(),
        "the background job skips it"
    );
    let r = admin_post(&lib, "/api/v1/works/9999/no-match", json!({})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn editing_locks_the_fields_and_matching_leaves_them_alone() {
    let provider = Fake::new(vec![candidate("A", "Dune", "Frank Herbert")]);
    let lib = rig(provider).await;
    let work = lib.work("dune", "Frank Herbert").await;
    lib.item(work, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
        .await;

    let r = admin_patch(
        &lib,
        &format!("/api/v1/works/{work}"),
        json!({
            "description": "My own words",
            "subtitle": "Mine",
            "series": {"name": "Saga", "index": 2.5},
            "isbn": "0-306-40615-2",
            "narrators": ["Nora"],
            "published_year": 1999
        }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["description"], "My own words");
    assert_eq!(r.json["series"]["name"], "Saga");
    assert_eq!(r.json["series"]["index"], 2.5);
    assert_eq!(r.json["isbn"], "9780306406157");
    assert_eq!(r.json["published_year"], 1999);
    assert_eq!(
        r.json["locked_fields"],
        json!([
            "description",
            "isbn",
            "narrators",
            "published_year",
            "series",
            "subtitle"
        ])
    );
    let credits: Vec<_> = r.json["authors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["name"].as_str().unwrap().to_owned(),
                a["role"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(credits.contains(&("Nora".into(), "narrator".into())));

    // The match fills the title, but the locked description and year stay.
    let r = admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    assert_eq!(r.json["result"], "applied", "{:?}", r.json);
    assert_eq!(r.json["work"]["title"], "Dune");
    assert_eq!(r.json["work"]["description"], "My own words");
    assert_eq!(r.json["work"]["published_year"], 1999);

    // Unlock the description: the next match may overwrite it.
    let r = admin_patch(
        &lib,
        &format!("/api/v1/works/{work}"),
        json!({"unlock": ["description"]}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        !r.json["locked_fields"]
            .as_array()
            .unwrap()
            .contains(&json!("description"))
    );
    let r = admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    assert_eq!(r.json["work"]["description"], "From the provider");
    assert_eq!(r.json["work"]["published_year"], 1999, "still locked");

    // Clearing is an edit too.
    let r = admin_patch(
        &lib,
        &format!("/api/v1/works/{work}"),
        json!({"series": null, "subtitle": null}),
    )
    .await;
    assert_eq!(r.json["series"], Value::Null);
    assert_eq!(r.json["subtitle"], Value::Null);
}

#[tokio::test]
async fn bad_edits_are_refused_and_change_nothing() {
    let lib = rig(Fake::new(vec![])).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    for body in [
        json!({"title": ""}),
        json!({"isbn": "12345"}),
        json!({"asin": "x"}),
        json!({"published_year": 99999}),
        json!({"unlock": ["nonsense"]}),
        json!({"titel": "typo"}),
        json!({"title": 5}),
    ] {
        let r = admin_patch(&lib, &format!("/api/v1/works/{work}"), body.clone()).await;
        assert!(
            r.status == StatusCode::BAD_REQUEST || r.status == StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {} {:?}",
            r.status,
            r.json
        );
    }
    let w = lib.get(&format!("/api/v1/works/{work}")).await;
    assert_eq!(w.json["title"], "Dune");
    assert_eq!(w.json["locked_fields"], json!([]));
    let r = admin_patch(&lib, "/api/v1/works/9999", json!({"title": "x"})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_uploaded_cover_is_stored_locked_and_never_replaced_by_matching() {
    let server = MockServer::start().await;
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.resize(3000, 1);
    Mock::given(method("GET"))
        .and(path("/c.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg))
        .mount(&server)
        .await;
    let mut with_cover = candidate("A", "Dune", "Frank Herbert");
    with_cover.cover_urls = vec![format!("{}/c.jpg", server.uri())];
    let lib = rig(Fake::new(vec![with_cover])).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    lib.item(work, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
        .await;

    let (ct, body) = multipart("file", "mine.png", &png());
    let r = lib
        .app
        .send(
            Req::post(&format!("/api/v1/works/{work}/cover"))
                .bearer(&lib.admin)
                .bytes_body(&ct, body),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["cover_url"], format!("/api/v1/works/{work}/cover"));
    assert_eq!(r.json["locked_fields"], json!(["cover"]));
    let img = lib.get(&format!("/api/v1/works/{work}/cover")).await;
    assert_eq!(img.status, StatusCode::OK);
    assert_eq!(img.header("content-type"), "image/png");
    assert_eq!(img.body, png());

    // The provider has a cover, but this one is locked.
    let r = admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    assert_eq!(r.json["result"], "applied", "{:?}", r.json);
    assert_eq!(
        lib.get(&format!("/api/v1/works/{work}/cover")).await.body,
        png()
    );
    assert!(server.received_requests().await.unwrap().is_empty());

    // Unlocked, the next match takes the provider's cover.
    admin_patch(
        &lib,
        &format!("/api/v1/works/{work}"),
        json!({"unlock": ["cover"]}),
    )
    .await;
    admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    let img = lib.get(&format!("/api/v1/works/{work}/cover")).await;
    assert_eq!(img.header("content-type"), "image/jpeg");
}

#[tokio::test]
async fn a_bad_cover_upload_is_refused() {
    let lib = rig(Fake::new(vec![])).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let uri = format!("/api/v1/works/{work}/cover");
    let send = |ct: String, body: Vec<u8>, uri: String| {
        let lib = &lib;
        async move {
            lib.app
                .send(Req::post(&uri).bearer(&lib.admin).bytes_body(&ct, body))
                .await
        }
    };

    let (ct, body) = multipart("file", "x.png", b"<html>not an image</html>");
    let r = send(ct, body, uri.clone()).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_image")
    );

    let (ct, body) = multipart("other", "x.png", &png());
    let r = send(ct, body, uri.clone()).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );

    let r = lib
        .app
        .send(
            Req::post(&uri)
                .bearer(&lib.admin)
                .json(json!({"file": "x"})),
        )
        .await;
    assert!(r.status.is_client_error(), "{}", r.status);

    let mut big = png();
    big.resize(api_max_cover() + 1024, 0);
    let (ct, body) = multipart("file", "big.png", &big);
    let r = send(ct, body, uri.clone()).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{:?}", r.json);
    assert_eq!(r.error_code(), "cover_too_large");

    let (ct, body) = multipart("file", "x.png", &png());
    let r = send(ct, body, "/api/v1/works/9999/cover".into()).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // None of it left a cover or a lock behind.
    let w = lib.get(&format!("/api/v1/works/{work}")).await;
    assert_eq!(
        (w.json["cover_url"].clone(), w.json["locked_fields"].clone()),
        (Value::Null, json!([]))
    );
}

fn api_max_cover() -> usize {
    8 * 1024 * 1024
}

#[tokio::test]
async fn candidate_covers_are_fetched_by_the_server() {
    let server = MockServer::start().await;
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.resize(3000, 1);
    Mock::given(method("GET"))
        .and(path("/a.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg.clone()))
        .mount(&server)
        .await;
    let mut a = candidate("A", "Dune", "Frank Herbert");
    a.cover_urls = vec![format!("{}/a.jpg", server.uri())];
    let b = candidate("B", "Dune", "Frank Herbert Jr");
    let lib = rig(Fake::new(vec![a, b])).await;
    let work = inbox_work(&lib, "Dune").await;

    let found = admin_get(&lib, &format!("/api/v1/works/{work}/match")).await;
    let cands = found.json["candidates"].as_array().unwrap();
    let with = cands.iter().find(|c| c["external_id"] == "A").unwrap();
    let without = cands.iter().find(|c| c["external_id"] == "B").unwrap();
    assert_eq!(without["cover_url"], Value::Null);
    let url = with["cover_url"].as_str().unwrap();
    assert!(
        url.starts_with("/api/v1/candidates/cover?"),
        "{url}: the browser only talks to this server"
    );

    let r = admin_get(&lib, url).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header("content-type"), "image/jpeg");
    assert_eq!(r.body, jpeg);
    let r = admin_get(
        &lib,
        &format!("/api/v1/candidates/cover?work_id={work}&provider=fake&external_id=B"),
    )
    .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "no_cover")
    );
    let r = admin_get(&lib, "/api/v1/candidates/cover?work_id=1&provider=fake").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn merging_moves_every_item_and_deletes_the_other_works() {
    let lib = rig(Fake::new(vec![])).await;
    let keep = lib.work("Dune", "Frank Herbert").await;
    let dup = lib.work("Dune (copy)", "F. Herbert").await;
    let audio = lib.work("Dune (audio)", "Frank Herbert").await;
    let (keep_item, _) = lib
        .item(keep, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
        .await;
    let (dup_item, _) = lib.item(dup, ItemKind::Pdf, "d.pdf", &[("d.pdf", 1)]).await;
    let (audio_item, _) = lib
        .item(
            audio,
            ItemKind::Audio,
            "d",
            &[("d/1.mp3", 1), ("d/2.mp3", 1)],
        )
        .await;
    // The audiobook work has a cover; the target has none: it is taken over.
    db::covers::store_cover(
        lib.app.db(),
        lib.app.config.path(),
        audio,
        &png(),
        "image/png",
        "embedded",
        None,
    )
    .await
    .unwrap();

    let r = admin_post(
        &lib,
        "/api/v1/works/merge",
        json!({"into": keep, "from": [dup, audio]}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["id"], keep);
    assert_eq!(r.json["title"], "Dune", "the target keeps its metadata");
    let kinds: Vec<_> = r.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.len(), 3);
    for kind in ["epub", "pdf", "audio"] {
        assert!(kinds.contains(&kind), "{kinds:?}");
    }
    assert!(r.json["cover_url"].is_string(), "the cover moved over");
    for item in [keep_item, dup_item, audio_item] {
        let files = lib.get(&format!("/api/v1/items/{item}/files")).await;
        assert_eq!(
            files.status,
            StatusCode::OK,
            "the item and its files are still there"
        );
    }
    for gone in [dup, audio] {
        assert_eq!(
            lib.get(&format!("/api/v1/works/{gone}")).await.status,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(lib.get("/api/v1/works").await.json["total"], 1);
}

/// A book that another user imported is theirs alone (ADR 0014). Each route is judged by what it did
/// to the book, not by its answer: some said 404 after they had changed it.
#[tokio::test]
async fn an_admin_changes_nothing_of_a_book_another_user_imported() {
    let (content_type, cover) = multipart("file", "c.png", &png());
    let mut open = Vec::new();
    for route in [
        "edit",
        "direction",
        "cover",
        "match",
        "merge into",
        "merge from",
    ] {
        let provider = Fake::new(vec![candidate("A", "Only imported", "Ilse Nowhere")]);
        let lib = rig(provider.clone()).await;
        let book = lib.work("Dune", "Frank Herbert").await;
        lib.item(book, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
            .await;
        let csv = "Title,Author,Book Id,Exclusive Shelf,Date Read\n\
                   Only imported,Ilse Nowhere,1,read,2024/01/02\n";
        let r = lib
            .app
            .send(
                Req::post("/api/v1/me/imports")
                    .bearer(&lib.user)
                    .raw_body("text/csv", csv),
            )
            .await;
        assert_eq!(r.json["counts"]["new"], 1, "{:?}", r.json);
        let pool = lib.app.db().pool();
        let theirs: i64 = sqlx::query_scalar("SELECT id FROM works WHERE imported_by IS NOT NULL")
            .fetch_one(pool)
            .await
            .unwrap();
        // All there is of it; nothing when it was merged away.
        let state = async || -> Option<String> {
            sqlx::query_scalar(
                "SELECT json_object('title', title, 'description', description,
                     'direction', reading_direction, 'locked', locked_fields,
                     'importer', imported_by,
                     'reads', (SELECT COUNT(*) FROM reads r WHERE r.work_id = w.id),
                     'items', (SELECT COUNT(*) FROM items i WHERE i.work_id = w.id),
                     'covers', (SELECT COUNT(*) FROM covers c WHERE c.work_id = w.id),
                     'matches', (SELECT COUNT(*) FROM work_match m WHERE m.work_id = w.id))
                 FROM works w WHERE w.id = ?",
            )
            .bind(theirs)
            .fetch_optional(pool)
            .await
            .unwrap()
        };
        let before = state().await;

        let uri = format!("/api/v1/works/{theirs}");
        let merge = |into: i64, from: i64| {
            Req::post("/api/v1/works/merge").json(json!({"into": into, "from": [from]}))
        };
        let request = match route {
            "edit" => Req::patch(&uri).json(json!({"title": "Mine now"})),
            "direction" => Req::patch(&uri).json(json!({"reading_direction": "rtl"})),
            "cover" => Req::post(&format!("{uri}/cover")).bytes_body(&content_type, cover.clone()),
            "match" => Req::post(&format!("{uri}/match")),
            "merge into" => merge(theirs, book),
            _ => merge(book, theirs),
        };
        let r = lib.app.send(request.bearer(&lib.admin)).await;
        let after = state().await;
        let asked = provider.asked.lock().unwrap().clone();
        if r.status != StatusCode::NOT_FOUND || after != before || !asked.is_empty() {
            open.push(format!(
                "{route}: {}, now {after:?}, the provider was asked {asked:?}",
                r.status
            ));
        }
    }
    assert!(open.is_empty(), "{open:#?}");
}

#[tokio::test]
async fn bad_merges_are_refused_and_change_nothing() {
    let lib = rig(Fake::new(vec![])).await;
    let a = lib.work("A", "x").await;
    let b = lib.work("B", "y").await;
    let (item, _) = lib
        .item(b, ItemKind::Epub, "b.epub", &[("b.epub", 1)])
        .await;
    for (body, status) in [
        (json!({"into": a, "from": []}), StatusCode::BAD_REQUEST),
        (json!({"into": a, "from": [a]}), StatusCode::BAD_REQUEST),
        (json!({"into": a, "from": [b, a]}), StatusCode::BAD_REQUEST),
        (
            json!({"into": a, "from": (0..51).collect::<Vec<i64>>()}),
            StatusCode::BAD_REQUEST,
        ),
        (json!({"into": a, "from": [b, 9999]}), StatusCode::NOT_FOUND),
        (json!({"into": 9999, "from": [b]}), StatusCode::NOT_FOUND),
    ] {
        let r = admin_post(&lib, "/api/v1/works/merge", body.clone()).await;
        assert_eq!(r.status, status, "{body}: {:?}", r.json);
    }
    assert_eq!(
        lib.get(&format!("/api/v1/works/{b}")).await.status,
        StatusCode::OK
    );
    assert_eq!(
        lib.get(&format!("/api/v1/items/{item}/files")).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn splitting_an_item_gives_it_a_work_with_the_same_metadata() {
    let lib = rig(Fake::new(vec![])).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let (epub, _) = lib
        .item(work, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
        .await;
    let (audio, _) = lib
        .item(work, ItemKind::Audio, "da", &[("da/1.mp3", 1)])
        .await;
    db::covers::store_cover(
        lib.app.db(),
        lib.app.config.path(),
        work,
        &png(),
        "image/png",
        "embedded",
        None,
    )
    .await
    .unwrap();
    admin_patch(
        &lib,
        &format!("/api/v1/works/{work}"),
        json!({"description": "Mine"}),
    )
    .await;

    let r = admin_post(&lib, &format!("/api/v1/items/{audio}/split"), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["old_work_id"], work);
    let new = r.json["work_id"].as_i64().unwrap();
    assert_ne!(new, work);

    let old = lib.get(&format!("/api/v1/works/{work}")).await;
    let fresh = lib.get(&format!("/api/v1/works/{new}")).await;
    assert_eq!(old.json["items"].as_array().unwrap().len(), 1);
    assert_eq!(old.json["items"][0]["id"], epub);
    assert_eq!(fresh.json["items"].as_array().unwrap().len(), 1);
    assert_eq!(fresh.json["items"][0]["id"], audio);
    assert_eq!(fresh.json["title"], "Dune");
    assert_eq!(fresh.json["description"], "Mine");
    assert_eq!(fresh.json["locked_fields"], json!(["description"]));
    assert_eq!(fresh.json["authors"][0]["name"], "Frank Herbert");
    assert!(fresh.json["cover_url"].is_string(), "the cover was copied");

    // The new work is the only item of its work now.
    let r = admin_post(&lib, &format!("/api/v1/items/{audio}/split"), json!({})).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "only_item")
    );
    let r = admin_post(&lib, "/api/v1/items/9999/split", json!({})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_admin_merges_the_duplicates_and_a_split_stays_split() {
    let lib = rig(Fake::new(vec![])).await;
    let epub = lib.work("A Cancao de Aquiles", "Madeline Miller").await;
    lib.item(epub, ItemKind::Epub, "a.epub", &[("a.epub", 1)])
        .await;
    db::covers::store_cover(
        lib.app.db(),
        lib.app.config.path(),
        epub,
        &png(),
        "image/png",
        "embedded",
        None,
    )
    .await
    .unwrap();
    let mobi = lib.work("A canção de Aquiles", "Miller, Madeline").await;
    let (item, _) = lib
        .item(mobi, ItemKind::Mobi, "a.mobi", &[("a.mobi", 1)])
        .await;

    let r = admin_post(&lib, "/api/v1/works/link-duplicates", json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json, json!({"merged_works": 1, "kept_apart": 0}));
    let works = lib.get("/api/v1/works").await;
    assert_eq!(works.json["total"], 1);
    let kept = works.json["items"][0]["id"].as_i64().unwrap();
    let detail = lib.get(&format!("/api/v1/works/{kept}")).await;
    assert_eq!(detail.json["items"].as_array().unwrap().len(), 2);
    assert!(detail.json["cover_url"].is_string(), "{:?}", detail.json);

    // Split by hand, it is not merged again.
    let r = admin_post(&lib, &format!("/api/v1/items/{item}/split"), json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let r = admin_post(&lib, "/api/v1/works/link-duplicates", json!({})).await;
    assert_eq!(r.json, json!({"merged_works": 0, "kept_apart": 1}));
}

#[tokio::test]
async fn merging_the_duplicates_waits_for_no_scan_to_run() {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let scans = Arc::new(tokio::sync::Mutex::new(()));
    let state = AppState::with_config(db, test_config())
        .with_config_dir(dir.path())
        .with_scan_lock(scans.clone());
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    let merge = || app.send(Req::post("/api/v1/works/link-duplicates").bearer(&admin));

    let scanning = scans.lock().await;
    let r = merge().await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "scan_running")
    );
    drop(scanning);
    let r = merge().await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert!(scans.try_lock().is_ok(), "released");
}

#[tokio::test]
async fn an_admin_turns_lookups_off_for_a_library() {
    let lib = rig(Fake::new(two_close())).await;
    let work = inbox_work(&lib, "Dune").await;
    let uri = format!("/api/v1/libraries/{}", lib.library_id);

    let listed = admin_get(&lib, "/api/v1/libraries").await;
    assert_eq!(listed.json[0]["metadata_lookups"], true, "on by default");
    let r = admin_patch(&lib, &uri, json!({"metadata_lookups": false})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["metadata_lookups"], false);
    // A patch of something else leaves it.
    let r = admin_patch(&lib, &uri, json!({"name": "Private"})).await;
    assert_eq!(r.json["metadata_lookups"], false);

    for r in [
        admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await,
        admin_get(&lib, &format!("/api/v1/works/{work}/candidates?q=x")).await,
        admin_post(
            &lib,
            &format!("/api/v1/works/{work}/apply"),
            json!({"provider": "fake", "external_id": "A"}),
        )
        .await,
    ] {
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::CONFLICT, "lookups_disabled"),
            "{:?}",
            r.json
        );
    }

    let other = tempfile::tempdir().unwrap();
    let r = admin_post(
        &lib,
        "/api/v1/libraries",
        json!({"name": "Manga", "root": other.path(), "metadata_lookups": false}),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["metadata_lookups"], false);

    admin_patch(&lib, &uri, json!({"metadata_lookups": true})).await;
    let r = admin_get(&lib, &format!("/api/v1/works/{work}/candidates?q=x")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

// ---- ADR 0022: identify for everyone ---------------------------------------------------------

async fn user_id(lib: &Library, token: &str) -> i64 {
    lib.app
        .send(Req::get("/api/v1/auth/me").bearer(token))
        .await
        .json["id"]
        .as_i64()
        .unwrap()
}

async fn user_get(lib: &Library, uri: &str) -> common::Res {
    lib.app.send(Req::get(uri).bearer(&lib.user)).await
}

async fn user_post(lib: &Library, uri: &str, body: Value) -> common::Res {
    lib.app
        .send(Req::post(uri).bearer(&lib.user).json(body))
        .await
}

async fn set_permission(lib: &Library, id: i64, allowed: bool) {
    let r = admin_patch(
        lib,
        &format!("/api/v1/users/{id}"),
        json!({"can_identify": allowed}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["can_identify"], allowed);
}

/// Every identify route, for one work.
async fn identify_calls(lib: &Library, token: &str, work: i64) -> Vec<(&'static str, common::Res)> {
    let get = |uri: String| lib.app.send(Req::get(&uri).bearer(token));
    let post = |uri: String, body: Value| lib.app.send(Req::post(&uri).bearer(token).json(body));
    vec![
        ("match", get(format!("/api/v1/works/{work}/match")).await),
        (
            "candidates",
            get(format!("/api/v1/works/{work}/candidates?q=Dune")).await,
        ),
        (
            "cover",
            get(format!(
                "/api/v1/candidates/cover?work_id={work}&provider=fake&external_id=A"
            ))
            .await,
        ),
        (
            "apply",
            post(
                format!("/api/v1/works/{work}/apply"),
                json!({"provider": "fake", "external_id": "A"}),
            )
            .await,
        ),
        (
            "no-match",
            post(format!("/api/v1/works/{work}/no-match"), json!({})).await,
        ),
    ]
}

#[tokio::test]
async fn a_user_identifies_a_visible_book_and_it_is_recorded() {
    let lib = rig(Fake::new(two_close())).await;
    let work = inbox_work(&lib, "Dune").await;

    // New users may, and are told so; the book waits for a person and they are told that too.
    assert_eq!(
        user_get(&lib, "/api/v1/auth/me").await.json["can_identify"],
        true
    );
    let detail = user_get(&lib, &format!("/api/v1/works/{work}")).await;
    assert_eq!(detail.json["can_identify"], true);
    assert_eq!(detail.json["identified_by"], Value::Null);
    let list = user_get(&lib, "/api/v1/works").await;
    assert_eq!(list.json["items"][0]["needs_review"], true);

    let stored = user_get(&lib, &format!("/api/v1/works/{work}/match")).await;
    assert_eq!(stored.status, StatusCode::OK, "{:?}", stored.json);
    assert_eq!(stored.json["candidates"].as_array().unwrap().len(), 2);
    let found = user_get(
        &lib,
        &format!("/api/v1/works/{work}/candidates?q=Dune&author=Herbert"),
    )
    .await;
    assert_eq!(found.status, StatusCode::OK, "{:?}", found.json);
    assert_eq!(found.json["candidates"].as_array().unwrap().len(), 2);

    let before = detail.json["updated_at"].as_i64().unwrap();
    let r = user_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake", "external_id": "B"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["authors"][0]["name"], "Frank Herbert Jr");
    assert_eq!(r.json["match_state"], "confirmed");
    assert!(r.json["updated_at"].as_i64().unwrap() >= before);
    // Who and when are for the admin, not for other users.
    assert_eq!(r.json["identified_by"], Value::Null);
    assert_eq!(r.json["identified_at"], Value::Null);
    let seen = admin_get(&lib, &format!("/api/v1/works/{work}")).await;
    assert_eq!(seen.json["identified_by"], "reader");
    assert!(seen.json["identified_at"].as_i64().unwrap() > 1_700_000_000);

    // The last one to identify it is the one on record.
    admin_get(&lib, &format!("/api/v1/works/{work}/candidates?q=Dune")).await;
    let r = admin_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake", "external_id": "A"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["identified_by"], "admin");

    // Rejecting the candidates of a book that needs review ("no match").
    let other = inbox_work(&lib, "Emma").await;
    let r = user_post(&lib, &format!("/api/v1/works/{other}/no-match"), json!({})).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        user_get(&lib, &format!("/api/v1/works/{other}")).await.json["match_state"],
        "no_match"
    );
}

#[tokio::test]
async fn a_deleted_account_leaves_the_time_of_its_identification() {
    let lib = rig(Fake::new(two_close())).await;
    let work = inbox_work(&lib, "Dune").await;
    let id = user_id(&lib, &lib.user).await;
    let r = user_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake", "external_id": "A"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let r = lib
        .app
        .send(Req::delete(&format!("/api/v1/users/{id}")).bearer(&lib.admin))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let seen = admin_get(&lib, &format!("/api/v1/works/{work}")).await;
    assert_eq!(seen.json["identified_by"], Value::Null);
    assert!(seen.json["identified_at"].as_i64().is_some());
}

#[tokio::test]
async fn identify_is_404_for_a_book_the_user_cannot_see() {
    let lib = rig(Fake::new(two_close())).await;
    let work = inbox_work(&lib, "Dune").await;
    let elsewhere = tempfile::tempdir().unwrap();
    let other_library = db::libraries::create(
        lib.app.db(),
        "Elsewhere",
        elsewhere.path().to_str().unwrap(),
        None,
    )
    .await
    .unwrap()
    .id;
    let id = user_id(&lib, &lib.user).await;
    let r = admin_patch(
        &lib,
        &format!("/api/v1/users/{id}"),
        json!({"library_access": "some", "library_ids": [other_library]}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["can_identify"], true, "another patch leaves it");

    let before = admin_get(&lib, &format!("/api/v1/works/{work}")).await.json;
    for (what, r) in identify_calls(&lib, &lib.user, work).await {
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{what}: {:?}", r.json);
        assert_eq!(r.json["message"], "No such work.", "{what}");
    }
    assert_eq!(
        admin_get(&lib, &format!("/api/v1/works/{work}")).await.json,
        before,
        "nothing changed"
    );
    assert_eq!(needing_review(&lib).await, 1);
}

#[tokio::test]
async fn without_the_permission_identify_is_404_and_only_an_admin_gives_it_back() {
    let lib = rig(Fake::new(two_close())).await;
    let work = inbox_work(&lib, "Dune").await;
    let id = user_id(&lib, &lib.user).await;
    let listed = admin_get(&lib, "/api/v1/users").await;
    assert!(
        listed
            .json
            .as_array()
            .unwrap()
            .iter()
            .all(|u| u["can_identify"] == true),
        "on by default: {:?}",
        listed.json
    );
    set_permission(&lib, id, false).await;

    // From the next request on, without signing in again.
    assert_eq!(
        user_get(&lib, "/api/v1/auth/me").await.json["can_identify"],
        false
    );
    let detail = user_get(&lib, &format!("/api/v1/works/{work}")).await;
    assert_eq!(detail.json["can_identify"], false);
    let list = user_get(&lib, "/api/v1/works").await;
    assert_eq!(list.json["items"][0]["needs_review"], false);
    for (what, r) in identify_calls(&lib, &lib.user, work).await {
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{what}: {:?}", r.json);
        assert_eq!(r.json["message"], "No such work.", "{what}");
    }
    assert_eq!(needing_review(&lib).await, 1, "nothing changed");
    let r = user_patch_self(&lib, id).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    set_permission(&lib, id, true).await;
    let r = user_get(&lib, &format!("/api/v1/works/{work}/match")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    // An admin may whatever the flag says.
    let admin = user_id(&lib, &lib.admin).await;
    set_permission(&lib, admin, false).await;
    assert_eq!(
        admin_get(&lib, "/api/v1/auth/me").await.json["can_identify"],
        true
    );
    let r = admin_get(&lib, &format!("/api/v1/works/{work}/match")).await;
    assert_eq!(r.status, StatusCode::OK);
}

async fn user_patch_self(lib: &Library, id: i64) -> common::Res {
    lib.app
        .send(
            Req::patch(&format!("/api/v1/users/{id}"))
                .bearer(&lib.user)
                .json(json!({"can_identify": true})),
        )
        .await
}

#[tokio::test]
async fn a_user_sees_file_names_but_not_folders_in_the_match() {
    let lib = rig(Fake::new(two_close())).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    lib.item(
        work,
        ItemKind::Audio,
        "Herbert/Dune",
        &[("Herbert/Dune/01.mp3", 10)],
    )
    .await;
    let r = user_get(&lib, &format!("/api/v1/works/{work}/match")).await;
    assert_eq!(r.json["items"][0]["path"], "Dune", "{:?}", r.json);
    assert_eq!(r.json["items"][0]["files"], json!(["01.mp3"]));
    let r = admin_get(&lib, &format!("/api/v1/works/{work}/match")).await;
    assert_eq!(r.json["items"][0]["path"], "Herbert/Dune");
}

#[tokio::test]
async fn candidate_searches_are_limited_per_user() {
    let lib = rig_with(Fake::new(two_close()), |state| {
        state.with_search_limit(2, std::time::Duration::from_secs(600))
    })
    .await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let uri = format!("/api/v1/works/{work}/candidates?q=Dune");
    // What is refused for another reason is not counted.
    let r = user_get(&lib, "/api/v1/works/9999/candidates").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = user_get(&lib, &format!("{uri}&isbn=12")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_isbn")
    );
    for _ in 0..2 {
        assert_eq!(user_get(&lib, &uri).await.status, StatusCode::OK);
    }
    let r = user_get(&lib, &uri).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    let wait: u64 = r.headers["retry-after"].to_str().unwrap().parse().unwrap();
    assert!((1..=600).contains(&wait), "{wait}");
    // Each user has their own budget, and other routes are not affected.
    assert_eq!(admin_get(&lib, &uri).await.status, StatusCode::OK);
    let r = user_get(&lib, &format!("/api/v1/works/{work}/match")).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn a_typed_isbn_is_looked_up() {
    let provider = Fake::new(two_close());
    let mut exact = candidate("I", "Dune (the edition in hand)", "Frank Herbert");
    exact.isbn13 = Some("9780306406157".into());
    *provider.by_isbn.lock().unwrap() = Some(("9780306406157".into(), exact));
    let lib = rig(provider).await;
    let work = lib.work("scan_garbage_01", "").await;

    // An ISBN-10 with hyphens is the same number.
    let r = user_get(
        &lib,
        &format!("/api/v1/works/{work}/candidates?isbn=0-306-40615-2"),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["candidates"][0]["external_id"], "I");
    assert_eq!(r.json["candidates"][0]["score"], 1.0);
    assert_eq!(r.json["candidates"].as_array().unwrap().len(), 1);

    // One nobody knows falls back to the title and author.
    let r = user_get(
        &lib,
        &format!("/api/v1/works/{work}/candidates?q=Dune&isbn=9781402894626"),
    )
    .await;
    assert_eq!(r.json["candidates"].as_array().unwrap().len(), 2);
}

const JPEG_HEAD: [u8; 4] = [0xFF, 0xD8, 0xFF, 0xE0];

/// A mock provider picture at `route`, answering after `delay`.
async fn serve_picture(server: &MockServer, route: &str, delay: std::time::Duration, times: u64) {
    let mut jpeg = JPEG_HEAD.to_vec();
    jpeg.resize(3000, 1);
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(jpeg)
                .set_delay(delay),
        )
        .expect(times)
        .mount(server)
        .await;
}

fn with_cover(mut c: Candidate, server: &MockServer, route: &str) -> Candidate {
    c.cover_urls = vec![format!("{}{route}", server.uri())];
    c
}

#[tokio::test]
async fn a_dropped_connection_leaves_no_unrecorded_change() {
    let server = MockServer::start().await;
    serve_picture(&server, "/slow.jpg", std::time::Duration::from_secs(2), 1).await;
    let a = with_cover(
        candidate("A", "Dune", "Frank Herbert"),
        &server,
        "/slow.jpg",
    );
    let lib = rig(Fake::new(vec![a])).await;
    let work = lib.work("scan_garbage_01", "").await;
    let r = user_get(&lib, &format!("/api/v1/works/{work}/candidates?q=Dune")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    let db = lib.app.db();
    let recorded = async {
        while db::matching::identified(db, work).await.unwrap().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    // The client goes away while the cover is still downloading: the request is dropped.
    let uri = format!("/api/v1/works/{work}/apply");
    tokio::select! {
        r = user_post(&lib, &uri, json!({"provider": "fake", "external_id": "A"})) => {
            panic!("the answer came before the record could be seen: {:?}", r.json)
        }
        () = recorded => {}
    }

    // The change and who made it are there together.
    let by = db::matching::identified(db, work).await.unwrap().unwrap();
    assert_eq!(by.by.as_deref(), Some("reader"));
    let state = db::matching::get_match(db, work).await.unwrap().unwrap();
    assert_eq!(state.state, db::matching::MatchState::Confirmed);
    let before = db::works::get(db, work).await.unwrap().unwrap().work;
    assert_eq!(before.title, "Dune");
    assert!(db::covers::get(db, work).await.unwrap().is_none());

    // And the cover still arrives, moving `updated_at` so that clients fetch it.
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while db::covers::get(db, work).await.unwrap().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the cover is stored although nobody waits for it");
    let after = db::works::get(db, work).await.unwrap().unwrap().work;
    assert!(after.updated_at > before.updated_at);
}

#[tokio::test]
async fn match_again_records_nobody() {
    let lib = rig(Fake::new(vec![candidate("A", "Dune", "Frank Herbert")])).await;
    let work = lib.work("dune", "frank herbert").await;
    lib.item(work, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
        .await;
    let r = admin_post(&lib, &format!("/api/v1/works/{work}/match"), json!({})).await;
    assert_eq!(r.json["result"], "applied", "{:?}", r.json);
    assert_eq!(r.json["work"]["identified_by"], Value::Null);
    assert_eq!(r.json["work"]["identified_at"], Value::Null);
}

#[tokio::test]
async fn a_user_who_applies_cannot_change_locked_fields_or_a_locked_cover() {
    let server = MockServer::start().await;
    // A locked cover is not even fetched.
    serve_picture(&server, "/a.jpg", std::time::Duration::ZERO, 0).await;
    let a = with_cover(candidate("A", "Dune", "Frank Herbert"), &server, "/a.jpg");
    let lib = rig(Fake::new(vec![a])).await;
    let work = lib.work("My own title", "Frank Herbert").await;
    let r = admin_patch(
        &lib,
        &format!("/api/v1/works/{work}"),
        json!({"title": "My own title"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let (ct, body) = multipart("file", "c.png", &png());
    let r = lib
        .app
        .send(
            Req::post(&format!("/api/v1/works/{work}/cover"))
                .bearer(&lib.admin)
                .bytes_body(&ct, body),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let cover = db::covers::get(lib.app.db(), work).await.unwrap().unwrap();

    user_get(&lib, &format!("/api/v1/works/{work}/candidates?q=Dune")).await;
    let r = user_post(
        &lib,
        &format!("/api/v1/works/{work}/apply"),
        json!({"provider": "fake", "external_id": "A"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["title"], "My own title");
    assert_eq!(r.json["description"], "From the provider", "not locked");
    assert_eq!(r.json["locked_fields"], json!(["cover", "title"]));
    let kept = db::covers::get(lib.app.db(), work).await.unwrap().unwrap();
    assert_eq!(kept, cover);
    assert_eq!(kept.source, "upload");
}

#[tokio::test]
async fn the_match_of_a_work_in_two_libraries_lists_only_what_the_user_may_use() {
    let lib = rig(Fake::new(vec![])).await;
    let elsewhere = tempfile::tempdir().unwrap();
    let hidden = db::libraries::create(
        lib.app.db(),
        "Secret shelf",
        elsewhere.path().to_str().unwrap(),
        None,
    )
    .await
    .unwrap()
    .id;
    let work = lib.work("Dune", "Frank Herbert").await;
    lib.item(work, ItemKind::Epub, "open.epub", &[("open.epub", 1)])
        .await;
    db::items::insert(
        lib.app.db(),
        &db::items::NewItem {
            library_id: hidden,
            work_id: work,
            kind: ItemKind::Pdf,
            root_path: "private/sealed.pdf".into(),
            duration_s: None,
            pages: None,
            files: vec![db::items::NewItemFile {
                path: "private/sealed.pdf".into(),
                fingerprint: "sealed".into(),
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap();
    let id = user_id(&lib, &lib.user).await;
    let r = admin_patch(
        &lib,
        &format!("/api/v1/users/{id}"),
        json!({"library_access": "some", "library_ids": [lib.library_id]}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    let uri = format!("/api/v1/works/{work}/match");
    let r = user_get(&lib, &uri).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["items"].as_array().unwrap().len(), 1, "{:?}", r.json);
    assert_eq!(r.json["items"][0]["path"], "open.epub");
    let text = r.json.to_string();
    assert!(
        !text.contains("Secret shelf") && !text.contains("sealed"),
        "{text}"
    );
    let r = admin_get(&lib, &uri).await;
    assert_eq!(r.json["items"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn applying_is_limited_per_user_apart_from_searching() {
    let lib = rig_with(Fake::new(two_close()), |state| {
        state.with_apply_limit(2, std::time::Duration::from_secs(600))
    })
    .await;
    let work = inbox_work(&lib, "Dune").await;
    user_get(&lib, &format!("/api/v1/works/{work}/candidates?q=Dune")).await;
    let apply = |id: &str| json!({"provider": "fake", "external_id": id});
    let uri = format!("/api/v1/works/{work}/apply");
    // A work that is not there is not counted.
    let r = user_post(&lib, "/api/v1/works/9999/apply", apply("A")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    for id in ["A", "B"] {
        let r = user_post(&lib, &uri, apply(id)).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    }
    let r = user_post(&lib, &uri, apply("A")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.headers.contains_key("retry-after"));
    let now = user_get(&lib, &format!("/api/v1/works/{work}")).await;
    assert_eq!(
        now.json["authors"][0]["name"], "Frank Herbert Jr",
        "B stays"
    );
    // Its own budget: searching still works, and so does applying for somebody else.
    let r = user_get(&lib, &format!("/api/v1/works/{work}/candidates?q=Dune")).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = admin_post(&lib, &uri, apply("A")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn fetching_uncached_candidate_covers_is_limited_per_user() {
    let server = MockServer::start().await;
    serve_picture(&server, "/a.jpg", std::time::Duration::ZERO, 1).await;
    // A picture that cannot be fetched: asked once, then the limit holds it back.
    Mock::given(method("GET"))
        .and(path("/broken.jpg"))
        .respond_with(ResponseTemplate::new(500))
        .expect(1)
        .mount(&server)
        .await;
    let a = with_cover(candidate("A", "Dune", "Frank Herbert"), &server, "/a.jpg");
    let none = candidate("N", "Dune", "Frank Herbert");
    let broken = with_cover(
        candidate("X", "Dune", "Frank Herbert"),
        &server,
        "/broken.jpg",
    );
    let lib = rig_with(Fake::new(vec![a, none, broken]), |state| {
        state.with_cover_fetch_limit(2, std::time::Duration::from_secs(600))
    })
    .await;
    let work = lib.work("Dune", "Frank Herbert").await;
    user_get(&lib, &format!("/api/v1/works/{work}/candidates?q=Dune")).await;
    let cover = |id: &str| {
        format!("/api/v1/candidates/cover?work_id={work}&provider=fake&external_id={id}")
    };

    // Nothing to fetch costs nothing.
    for id in ["N", "nope", "N", "nope"] {
        assert_eq!(
            user_get(&lib, &cover(id)).await.status,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(user_get(&lib, &cover("A")).await.status, StatusCode::OK);
    assert_eq!(user_get(&lib, &cover("A")).await.status, StatusCode::OK);
    assert_eq!(
        user_get(&lib, &cover("X")).await.status,
        StatusCode::NOT_FOUND
    );
    let r = user_get(&lib, &cover("X")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.headers.contains_key("retry-after"));
    assert_eq!(
        user_get(&lib, &cover("A")).await.status,
        StatusCode::OK,
        "cached"
    );
}

#[tokio::test]
async fn only_an_admin_sees_what_a_provider_answered() {
    let provider = Fake::new(vec![]);
    *provider.failing.lock().unwrap() = true;
    let lib = rig(provider).await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let uri = format!("/api/v1/works/{work}/candidates?q=Dune");
    let r = user_get(&lib, &uri).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["errors"], json!(["fake: unavailable"]));
    let r = admin_get(&lib, &uri).await;
    let detail = r.json["errors"][0].as_str().unwrap();
    assert!(
        detail.contains("503") && detail.contains("down"),
        "{detail}"
    );
}
