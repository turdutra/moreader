//! The web client, served from files embedded in the binary.
//!
//! `web/build` (SvelteKit static build, ADR 0001) is embedded at compile time by `rust-embed`;
//! `build.rs` falls back to a placeholder page when it was not built, so the server compiles
//! without Node. [`router`] is the fallback of the whole server: it handles every path the API
//! routes did not match.
//!
//! - `/api/...` that is not a route: `404` with a JSON body (never the HTML page).
//! - a file that exists: served with its content type. Hashed files under `_app/immutable/`
//!   are cached for a year; everything else (including `index.html`) must be revalidated.
//! - `/_app/...` that does not exist: plain `404` (a stale client must not receive HTML as JS).
//! - any other path: `index.html`, so client-side routes like `/login` survive a reload.

use std::borrow::Cow;
use std::sync::Arc;

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

/// The embedded files. The folder is chosen by `build.rs`.
#[derive(RustEmbed)]
#[folder = "$MOREADER_WEB_DIR"]
struct Embedded;

/// Changes when the embedded files change. Reading it here makes cargo recompile this crate
/// after a new web build (`build.rs` sets it through `rustc-env`).
pub const WEB_STAMP: &str = env!("MOREADER_WEB_STAMP");

/// One file of the web client.
pub struct Asset {
    pub data: Cow<'static, [u8]>,
    pub content_type: String,
    /// Content hash, used as the `ETag`.
    pub etag: String,
}

/// Where the files come from. The real one is the embedded folder; tests use a small fake.
pub trait Assets: Send + Sync + 'static {
    /// `path` has no leading slash, e.g. `index.html` or `_app/immutable/entry/app.abc.js`.
    fn get(&self, path: &str) -> Option<Asset>;
}

/// The files embedded in this binary.
#[derive(Clone, Copy, Default)]
pub struct EmbeddedAssets;

impl Assets for EmbeddedAssets {
    fn get(&self, path: &str) -> Option<Asset> {
        let file = Embedded::get(path)?;
        Some(Asset {
            content_type: file.metadata.mimetype().to_string(),
            etag: file
                .metadata
                .sha256_hash()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            data: file.data,
        })
    }
}

/// The web client as a router: serves the embedded files and is the fallback for unknown paths.
/// Merge it into the API router: `api::router().merge(webui::router())`.
pub fn router() -> Router {
    router_with(EmbeddedAssets)
}

/// Like [`router`] but with another file source (used by the tests).
pub fn router_with<A: Assets>(assets: A) -> Router {
    Router::new()
        .fallback(handle::<A>)
        .with_state(Arc::new(assets))
}

async fn handle<A: Assets>(
    State(assets): State<Arc<A>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            [(header::CACHE_CONTROL, "no-store")],
            axum::Json(serde_json::json!({ "error": "not_found" })),
        )
            .into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET, HEAD")],
        )
            .into_response();
    }

    let wanted = match path.trim_start_matches('/') {
        "" => "index.html",
        other => other,
    };
    if let Some(asset) = assets.get(wanted) {
        return respond(asset, cache_control(wanted), &headers);
    }
    if wanted.starts_with("_app/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    // A client-side route (/login, /books/42, ...): the SPA decides what to show.
    match assets.get("index.html") {
        Some(index) => respond(index, "no-cache", &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn cache_control(path: &str) -> &'static str {
    if path.starts_with("_app/immutable/") {
        // File names contain a content hash, so they never change.
        "public, max-age=31536000, immutable"
    } else {
        // index.html and friends: always ask, the ETag makes that cheap.
        "no-cache"
    }
}

fn respond(asset: Asset, cache: &'static str, request_headers: &HeaderMap) -> Response {
    let etag = format!("\"{}\"", asset.etag);
    let mut response = if request_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag))
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let body: Vec<u8> = asset.data.into_owned();
        body.into_response()
    };
    let h = response.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&asset.content_type) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    response
}
