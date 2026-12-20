use std::collections::HashMap;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, Response, StatusCode, header};
use http_body_util::BodyExt;
use tower::ServiceExt;
use webui::{Asset, Assets};

/// A tiny fake web build, so the tests do not depend on Node having run.
struct Fake(HashMap<&'static str, (&'static str, &'static str)>);

impl Assets for Fake {
    fn get(&self, path: &str) -> Option<Asset> {
        let (content_type, body) = self.0.get(path)?;
        Some(Asset {
            data: body.as_bytes().into(),
            content_type: (*content_type).into(),
            etag: format!("etag-{}", body.len()),
        })
    }
}

/// The API router with an empty in-memory database (the web routes do not need data).
async fn api_router() -> Router {
    let db = db::Db::open_in_memory().await.expect("in-memory db");
    api::router(api::AppState::new(db))
}

async fn fake_app() -> Router {
    let files = HashMap::from([
        ("index.html", ("text/html", "<html>app</html>")),
        ("favicon.svg", ("image/svg+xml", "<svg/>")),
        (
            "_app/immutable/entry/app.abc123.js",
            ("text/javascript", "console.log(1)"),
        ),
    ]);
    api_router().await.merge(webui::router_with(Fake(files)))
}

async fn send(app: Router, method: Method, uri: &str) -> (Response<Body>, Vec<u8>) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes().to_vec();
    (Response::from_parts(parts, Body::empty()), bytes)
}

async fn get(uri: &str) -> (Response<Body>, Vec<u8>) {
    send(fake_app().await, Method::GET, uri).await
}

fn header_of(response: &Response<Body>, name: header::HeaderName) -> &str {
    response.headers()[name].to_str().unwrap()
}

#[tokio::test]
async fn index_is_served_at_root_and_never_cached_hard() {
    let (response, body) = get("/").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, header::CONTENT_TYPE), "text/html");
    assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-cache");
    assert_eq!(body, b"<html>app</html>");
}

#[tokio::test]
async fn hashed_asset_has_its_content_type_and_a_long_cache() {
    let (response, body) = get("/_app/immutable/entry/app.abc123.js").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        "text/javascript"
    );
    assert_eq!(
        header_of(&response, header::CACHE_CONTROL),
        "public, max-age=31536000, immutable"
    );
    assert_eq!(body, b"console.log(1)");
}

#[tokio::test]
async fn other_files_must_be_revalidated() {
    let (response, _) = get("/favicon.svg").await;
    assert_eq!(header_of(&response, header::CONTENT_TYPE), "image/svg+xml");
    assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-cache");
}

#[tokio::test]
async fn matching_etag_gives_304() {
    let etag = header_of(&get("/favicon.svg").await.0, header::ETAG).to_string();
    let request = Request::get("/favicon.svg")
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    let response = fake_app().await.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn unknown_paths_fall_back_to_index_for_the_spa() {
    for uri in ["/login", "/books/42/read"] {
        let (response, body) = get(uri).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        assert_eq!(header_of(&response, header::CONTENT_TYPE), "text/html");
        assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-cache");
        assert_eq!(body, b"<html>app</html>", "{uri}");
    }
}

#[tokio::test]
async fn unknown_api_path_is_a_json_404_not_the_spa() {
    for uri in ["/api", "/api/v1/nope", "/api/v2/info"] {
        let (response, body) = get(uri).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(
            header_of(&response, header::CONTENT_TYPE),
            "application/json",
            "{uri}"
        );
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"], "not_found");
    }
}

#[tokio::test]
async fn missing_hashed_asset_is_404_not_html() {
    let (response, _) = get("/_app/immutable/entry/gone.js").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn api_routes_keep_working_next_to_the_web_ui() {
    let (response, body) = get("/api/v1/info").await;
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["name"], "moreader");

    let (response, body) = get("/healthz").await;
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
}

#[tokio::test]
async fn posting_to_a_page_is_405() {
    let (response, _) = send(fake_app().await, Method::POST, "/login").await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

/// The real embedded files: with or without `just web-build`, `/` is an HTML page and an
/// unknown route gives the same page.
#[tokio::test]
async fn embedded_build_serves_html_at_root_and_for_spa_routes() {
    let router = api_router().await.merge(webui::router());
    let app = || router.clone();
    let (root, root_body) = send(app(), Method::GET, "/").await;
    assert_eq!(root.status(), StatusCode::OK);
    assert!(header_of(&root, header::CONTENT_TYPE).starts_with("text/html"));
    assert_eq!(header_of(&root, header::CACHE_CONTROL), "no-cache");
    assert!(String::from_utf8_lossy(&root_body).contains("<html"));

    let (spa, spa_body) = send(app(), Method::GET, "/some/spa/path").await;
    assert_eq!(spa.status(), StatusCode::OK);
    assert_eq!(spa_body, root_body);
}
