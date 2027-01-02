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
            "with-meta-csp.html",
            (
                "text/html",
                "<meta http-equiv=\"content-security-policy\" content=\"default-src 'self'\">",
            ),
        ),
        (
            "_app/immutable/entry/app.abc123.js",
            ("text/javascript", "console.log(1)"),
        ),
        // What `precompress` leaves next to a file (not real Brotli: nobody decodes it here).
        (
            "_app/immutable/entry/app.abc123.js.br",
            ("application/octet-stream", "packed-br"),
        ),
        (
            "_app/immutable/entry/app.abc123.js.gz",
            ("application/gzip", "packed-gz!"),
        ),
        ("with-meta-csp.html.gz", ("application/gzip", "page")),
    ]);
    webui::with_security_headers(api_router().await.merge(webui::router_with(Fake(files))))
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
async fn a_browser_gets_the_compressed_copy_it_accepts() {
    const JS: &str = "/_app/immutable/entry/app.abc123.js";
    let app = fake_app().await;
    let ask = async |uri: &str, accept: &str, etag: &str| {
        let request = Request::get(uri)
            .header(header::ACCEPT_ENCODING, accept)
            .header(header::IF_NONE_MATCH, etag)
            .body(Body::empty())
            .unwrap();
        let (parts, body) = app.clone().oneshot(request).await.unwrap().into_parts();
        let bytes = body.collect().await.unwrap().to_bytes().to_vec();
        (Response::from_parts(parts, Body::empty()), bytes)
    };

    for (accept, coding, body) in [
        ("gzip, deflate, br, zstd", Some("br"), "packed-br"),
        ("br;q=1.0, gzip;q=0.8", Some("br"), "packed-br"),
        ("gzip, deflate", Some("gzip"), "packed-gz!"),
        ("br;q=0, GZIP", Some("gzip"), "packed-gz!"),
        ("identity", None, "console.log(1)"),
        ("*", None, "console.log(1)"),
        ("", None, "console.log(1)"),
    ] {
        let (r, bytes) = ask(JS, accept, "").await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(bytes, body.as_bytes(), "{accept}");
        let got = r.headers().get(header::CONTENT_ENCODING);
        assert_eq!(got.map(|v| v.to_str().unwrap()), coding, "{accept}");
        // The type of the file itself, and caches must tell the copies apart.
        assert_eq!(header_of(&r, header::CONTENT_TYPE), "text/javascript");
        assert_eq!(header_of(&r, header::VARY), "accept-encoding");
        assert_eq!(
            header_of(&r, header::CACHE_CONTROL),
            "public, max-age=31536000, immutable"
        );
        // Each copy has its own tag.
        let etag = header_of(&r, header::ETAG).to_owned();
        assert_eq!(
            ask(JS, accept, &etag).await.0.status(),
            StatusCode::NOT_MODIFIED
        );
        let other = if coding.is_none() { "br" } else { "identity" };
        assert_eq!(ask(JS, other, &etag).await.0.status(), StatusCode::OK);
    }

    // A file without copies, and a page whose CSP is inside the compressed bytes.
    let (r, _) = ask("/favicon.svg", "br, gzip", "").await;
    assert!(!r.headers().contains_key(header::CONTENT_ENCODING));
    let (r, _) = ask("/with-meta-csp.html", "br, gzip", "").await;
    assert_eq!(header_of(&r, header::CONTENT_ENCODING), "gzip");
    assert_eq!(
        header_of(&r, header::CONTENT_SECURITY_POLICY),
        "frame-ancestors 'self'"
    );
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
    for uri in [
        "/api",
        "/api/v1/nope",
        "/api/v2/info",
        "/opds/nope",
        "/koreader/syncs/nope",
    ] {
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
    let router = webui::with_security_headers(api_router().await.merge(webui::router()));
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

async fn get_with(uri: &str, name: header::HeaderName, value: &str) -> StatusCode {
    let request = Request::get(uri)
        .header(name, value)
        .body(Body::empty())
        .unwrap();
    fake_app().await.oneshot(request).await.unwrap().status()
}

#[tokio::test]
async fn if_none_match_star_weak_and_lists_give_304() {
    let etag = header_of(&get("/favicon.svg").await.0, header::ETAG).to_string();
    for value in [
        "*".to_string(),
        format!("W/{etag}"),
        format!("\"other\", {etag}"),
        format!("\"other\" , W/{etag}, \"more\""),
    ] {
        assert_eq!(
            get_with("/favicon.svg", header::IF_NONE_MATCH, &value).await,
            StatusCode::NOT_MODIFIED,
            "{value}"
        );
    }
    for value in ["\"other\"", "W/\"other\", \"x\""] {
        assert_eq!(
            get_with("/favicon.svg", header::IF_NONE_MATCH, value).await,
            StatusCode::OK,
            "{value}"
        );
    }
}

#[tokio::test]
async fn percent_encoded_paths_are_decoded_before_the_lookup() {
    let (response, body) = get("/%66avicon.svg").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body, b"<svg/>");

    let (response, _) = get("/_app%2Fimmutable%2Fentry%2Fapp.abc123.js").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, header::CACHE_CONTROL),
        "public, max-age=31536000, immutable"
    );

    // An encoded /api is still the API: JSON 404, never the SPA page.
    let (response, body) = get("/%61pi/v1/nope").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["error"],
        "not_found"
    );

    // Unknown decoded paths still reach the SPA.
    let (response, body) = get("/my%20books/caf%C3%A9").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body, b"<html>app</html>");
}

#[tokio::test]
async fn traversal_nul_and_invalid_utf8_paths_are_rejected() {
    for uri in [
        "/%2e%2e/etc/passwd",
        "/a/%2E%2e/b",
        "/_app/immutable/..%2f..%2fsecret",
        "/a%00b",
        "/%ff",
    ] {
        let (response, _) = get(uri).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
        assert!(response.headers().contains_key("x-content-type-options"));
    }
}

fn assert_base_security_headers(response: &Response<Body>, what: &str) {
    assert_eq!(
        header_of(response, header::X_CONTENT_TYPE_OPTIONS),
        "nosniff",
        "{what}"
    );
    assert_eq!(
        header_of(response, header::REFERRER_POLICY),
        "same-origin",
        "{what}"
    );
    assert_eq!(
        header_of(response, header::X_FRAME_OPTIONS),
        "SAMEORIGIN",
        "{what}"
    );
}

#[tokio::test]
async fn every_response_has_the_security_headers() {
    for (uri, status) in [
        ("/", StatusCode::OK),
        ("/login", StatusCode::OK),
        ("/favicon.svg", StatusCode::OK),
        ("/_app/immutable/entry/app.abc123.js", StatusCode::OK),
        ("/_app/immutable/entry/gone.js", StatusCode::NOT_FOUND),
        ("/api/v1/info", StatusCode::OK),
        ("/api/v1/nope", StatusCode::NOT_FOUND),
        ("/healthz", StatusCode::OK),
    ] {
        let (response, _) = get(uri).await;
        assert_eq!(response.status(), status, "{uri}");
        assert_base_security_headers(&response, uri);
    }
    let (response, _) = send(fake_app().await, Method::POST, "/login").await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_base_security_headers(&response, "405");
}

#[tokio::test]
async fn html_gets_a_csp_and_other_responses_do_not() {
    for uri in ["/", "/login"] {
        let (response, _) = get(uri).await;
        let csp = header_of(&response, header::CONTENT_SECURITY_POLICY);
        assert_eq!(csp, webui::DEFAULT_CSP, "{uri}");
        for directive in [
            "default-src 'self'",
            "img-src 'self' data: blob:",
            "media-src 'self' blob:",
            "frame-src blob:",
            "font-src 'self' data: blob:",
            "style-src 'self' 'unsafe-inline' blob:",
            "script-src 'self'",
            "object-src 'none'",
            "base-uri 'self'",
            "frame-ancestors 'self'",
        ] {
            assert!(csp.contains(directive), "{directive} missing in {csp}");
        }
        assert!(!csp.contains("script-src 'self' 'unsafe-inline'"));
        // Scripts: only our own files. Never blob: (a book's chapters are blob: documents).
        assert!(!csp.contains("script-src 'self' blob:"), "{csp}");
    }
    for uri in ["/favicon.svg", "/api/v1/info", "/api/v1/nope"] {
        let (response, _) = get(uri).await;
        assert!(
            !response
                .headers()
                .contains_key(header::CONTENT_SECURITY_POLICY),
            "{uri}"
        );
    }
}

#[tokio::test]
async fn a_page_with_its_own_meta_csp_is_not_overridden() {
    let (response, _) = get("/with-meta-csp.html").await;
    // Only what a <meta> tag cannot express: several policies apply together, so the page's
    // script hashes stay in force.
    assert_eq!(
        header_of(&response, header::CONTENT_SECURITY_POLICY),
        "frame-ancestors 'self'"
    );
}

/// The real embedded build (`just web-build`, or the placeholder without Node): if the page has
/// an inline script (SvelteKit's bootstrap), it must bring its own CSP, otherwise the default
/// CSP would block it and the UI would stay blank.
#[tokio::test]
async fn embedded_page_csp_allows_its_own_inline_script() {
    let app = webui::with_security_headers(api_router().await.merge(webui::router()));
    let (response, body) = send(app, Method::GET, "/").await;
    let html = String::from_utf8_lossy(&body).to_lowercase();
    let csp = header_of(&response, header::CONTENT_SECURITY_POLICY);
    assert_base_security_headers(&response, "embedded /");
    if html.contains("<script>") {
        assert!(
            html.contains("http-equiv=\"content-security-policy\""),
            "inline script without a <meta> CSP: set kit.csp in web/vite.config.ts"
        );
        assert!(html.contains("script-src 'self' 'sha256-"), "{html}");
        assert!(!html.contains("script-src 'self' 'unsafe-inline'"));
        assert_eq!(csp, "frame-ancestors 'self'");
    } else {
        assert_eq!(csp, webui::DEFAULT_CSP);
    }
}

/// What a compressed answer holds.
fn unpacked(bytes: &[u8]) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_end(&mut out)
        .unwrap();
    out
}

#[tokio::test]
async fn long_json_and_feeds_are_compressed_for_who_takes_it() {
    use axum::routing::get;
    use axum::{Json, response::IntoResponse};
    let long = "the same words again and again. ".repeat(20_000);
    let files = webui::with_compression(
        Router::new()
            .route("/long", {
                let long = long.clone();
                get(async move || Json(long))
            })
            .route("/list", get(async || Json(vec!["a title"; 500])))
            .route("/short", get(async || Json("short")))
            .route(
                "/feed",
                get(async || {
                    let feed = "<entry/>".repeat(1000);
                    (
                        [(header::CONTENT_TYPE, "application/atom+xml;charset=utf-8")],
                        feed,
                    )
                }),
            )
            .route(
                "/book",
                get(async || {
                    (
                        [(header::CONTENT_TYPE, "application/epub+zip")],
                        vec![0_u8; 9000],
                    )
                }),
            )
            // As `api::in_step` answers: made from the database, with a tag that is weak.
            .route(
                "/made",
                get(async || ([(header::ETAG, "W/\"x\"")], Json(vec!["a place"; 500]))),
            )
            // As `api::serve` answers: a text file with its ranges and tag.
            .route(
                "/text-file",
                get(async || {
                    let headers = [
                        (header::CONTENT_TYPE, "text/plain"),
                        (header::ACCEPT_RANGES, "bytes"),
                        (header::ETAG, "\"x\""),
                    ];
                    (headers, "a book as text ".repeat(1000))
                }),
            )
            .route(
                "/tagged-file",
                get(async || {
                    let headers = [(header::CONTENT_TYPE, "text/css"), (header::ETAG, "\"x\"")];
                    (headers, "a file ".repeat(1000))
                }),
            )
            .route(
                "/failed",
                get(async || (StatusCode::NOT_FOUND, Json("no".repeat(2000))).into_response()),
            ),
    );
    let ask = async |uri: &str, accept: &str| {
        let request = Request::get(uri)
            .header(header::ACCEPT_ENCODING, accept)
            .body(Body::empty())
            .unwrap();
        let (parts, body) = files.clone().oneshot(request).await.unwrap().into_parts();
        let bytes = body.collect().await.unwrap().to_bytes().to_vec();
        (Response::from_parts(parts, Body::empty()), bytes)
    };

    for uri in ["/long", "/list", "/feed", "/made"] {
        let (plain, whole) = ask(uri, "identity").await;
        assert!(!plain.headers().contains_key(header::CONTENT_ENCODING));
        assert_eq!(header_of(&plain, header::VARY), "accept-encoding");
        let (packed, bytes) = ask(uri, "gzip").await;
        assert_eq!(header_of(&packed, header::CONTENT_ENCODING), "gzip");
        assert_eq!(header_of(&packed, header::VARY), "accept-encoding");
        assert_eq!(
            packed.headers()[header::CONTENT_TYPE],
            plain.headers()[header::CONTENT_TYPE]
        );
        if let Some(length) = packed.headers().get(header::CONTENT_LENGTH) {
            assert_eq!(length.to_str().unwrap(), bytes.len().to_string());
        }
        assert!(bytes.len() * 5 < whole.len(), "{uri}");
        assert!(unpacked(&bytes) == whole, "{uri}");
    }
    for uri in ["/short", "/book", "/text-file", "/tagged-file", "/failed"] {
        let (r, _) = ask(uri, "gzip, br").await;
        assert!(
            !r.headers().contains_key(header::CONTENT_ENCODING),
            "{uri} must be sent as it is"
        );
    }
}
