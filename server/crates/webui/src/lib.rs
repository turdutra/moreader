//! The web client, served from files embedded in the binary.
//!
//! `web/build` (SvelteKit static build, ADR 0001) is embedded at compile time by `rust-embed`;
//! `build.rs` falls back to a placeholder page when it was not built, so the server compiles
//! without Node. [`router`] is the fallback of the whole server: it handles every path the API
//! routes did not match.
//!
//! - `/api/...`, `/opds/...` and `/koreader/...` that are not routes: `404` with a JSON body (never the HTML page).
//! - a file that exists: served with its content type. Hashed files under `_app/immutable/`
//!   are cached for a year; everything else (including `index.html`) must be revalidated.
//! - `/_app/...` that does not exist: plain `404` (a stale client must not receive HTML as JS).
//! - any other path: `index.html`, so client-side routes like `/login` survive a reload.
//!
//! The web build puts a Brotli and a gzip copy next to the files that shrink (`app.js.br`, see
//! `precompress` in `web/vite.config.ts`): a browser that accepts one gets it instead.
//!
//! The request path is percent-decoded before the lookup; a decoded path with a `..` segment or a
//! NUL byte is `400`. Dotfiles and `*.map` source maps are not embedded.
//!
//! [`with_security_headers`] adds the security headers to every response of the whole server
//! (API and web); see ADR 0009. [`with_compression`] compresses what the API answers (ADR 0031).

use std::borrow::Cow;
use std::sync::Arc;

use axum::{
    Router,
    body::{self, Body, Bytes, HttpBody},
    extract::{Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use percent_encoding::percent_decode_str;
use rust_embed::RustEmbed;

/// Declares a struct that embeds `$folder`, without dotfiles and source maps: nothing in the app
/// needs them and they would only leak build details. A macro, so the unit test can embed a
/// fixture folder with exactly the same rules.
macro_rules! embed_without_dotfiles_and_maps {
    ($name:ident, $folder:tt) => {
        #[derive(RustEmbed)]
        #[folder = $folder]
        #[exclude = ".*"]
        #[exclude = "**/.*"]
        #[exclude = "*.map"]
        #[exclude = "**/*.map"]
        struct $name;
    };
}

// The folder is chosen by `build.rs`.
embed_without_dotfiles_and_maps!(Embedded, "$MOREADER_WEB_DIR");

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
    let Some(path) = decode_path(uri.path()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    // /opds and /koreader are protocol routes of the api crate: what they do not match is an error,
    // not the web page.
    if ["/api", "/opds", "/koreader"].iter().any(|p| {
        path == *p
            || path
                .strip_prefix(p)
                .is_some_and(|rest| rest.starts_with('/'))
    }) {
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
        return respond(&*assets, wanted, asset, cache_control(wanted), &headers);
    }
    if wanted.starts_with("_app/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    // A client-side route (/login, /books/42, ...): the SPA decides what to show.
    match assets.get("index.html") {
        Some(index) => respond(&*assets, "index.html", index, "no-cache", &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Percent-decodes a request path. `None` for bytes that are not UTF-8 after decoding, and for
/// paths with a `..` segment or a NUL byte (they never name an embedded file).
fn decode_path(path: &str) -> Option<String> {
    let decoded = percent_decode_str(path).decode_utf8().ok()?;
    if decoded.contains('\0') || decoded.split('/').any(|segment| segment == "..") {
        return None;
    }
    Some(decoded.into_owned())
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

/// The compressed copies a file may have: the suffix of its name and the `Content-Encoding`. The
/// smallest first.
const PACKED: [(&str, &str); 2] = [("br", "br"), ("gz", "gzip")];

/// Does an `Accept-Encoding` value accept `coding`? Only when it names it: `*` is not enough, and
/// `;q=0` refuses it.
fn accepts(value: &str, coding: &str) -> bool {
    value.split(',').any(|part| {
        let mut words = part.split(';').map(str::trim);
        words
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(coding))
            && !words.any(|w| {
                w.strip_prefix("q=")
                    .is_some_and(|q| q.parse::<f32>().is_ok_and(|q| q <= 0.0))
            })
    })
}

/// Answer with the file `asset` found at `path`, compressed if there is such a copy and the
/// browser takes it.
fn respond(
    assets: &impl Assets,
    path: &str,
    mut asset: Asset,
    cache: &'static str,
    request_headers: &HeaderMap,
) -> Response {
    let provides_csp = is_html(&asset.content_type) && has_meta_csp(&asset.data);
    let accepted = request_headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let mut encoding = None;
    for (suffix, coding) in PACKED {
        if accepts(accepted, coding)
            && let Some(packed) = assets.get(&format!("{path}.{suffix}"))
        {
            // Its own content, so its own `ETag`; the type is that of the file.
            asset.data = packed.data;
            asset.etag = packed.etag;
            encoding = Some(coding);
            break;
        }
    }
    let etag = format!("\"{}\"", asset.etag);
    let mut response = if request_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| if_none_match_matches(v, &etag))
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        // The embedded files are part of the program: they are sent from there, not copied.
        let body = match asset.data {
            Cow::Borrowed(data) => Bytes::from_static(data),
            Cow::Owned(data) => Bytes::from(data),
        };
        let mut response = body.into_response();
        if let Some(coding) = encoding {
            response
                .headers_mut()
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static(coding));
        }
        response
    };
    let h = response.headers_mut();
    h.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    if let Ok(v) = HeaderValue::from_str(&asset.content_type) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    if provides_csp {
        response.extensions_mut().insert(PageProvidesCsp);
    }
    response
}

/// Does an `If-None-Match` value match `etag` (a quoted strong validator)? `*` matches any
/// existing file, and the weak comparison of RFC 9110 applies: a `W/` prefix is ignored.
/// The value is a comma-separated list.
fn if_none_match_matches(value: &str, etag: &str) -> bool {
    value.split(',').map(str::trim).any(|candidate| {
        candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == etag
    })
}

fn is_html(content_type: &str) -> bool {
    content_type
        .trim_start()
        .get(..9)
        .is_some_and(|p| p.eq_ignore_ascii_case("text/html"))
}

/// Does this HTML page carry its own `<meta http-equiv="content-security-policy">`? SvelteKit
/// writes one (with the hash of its inline bootstrap script) when `kit.csp` is configured.
fn has_meta_csp(html: &[u8]) -> bool {
    String::from_utf8_lossy(html)
        .to_ascii_lowercase()
        .contains("http-equiv=\"content-security-policy\"")
}

/// Marks a response whose HTML page already has its own CSP in a `<meta>` tag.
#[derive(Clone, Copy)]
struct PageProvidesCsp;

/// The CSP for HTML pages that do not bring their own. Keep in sync with `kit.csp` in
/// `web/vite.config.ts` (ADR 0009).
pub const DEFAULT_CSP: &str = "default-src 'self'; img-src 'self' data: blob:; \
     media-src 'self' blob:; frame-src blob:; font-src 'self' data: blob:; \
     style-src 'self' 'unsafe-inline' blob:; script-src 'self'; \
     object-src 'none'; base-uri 'self'; frame-ancestors 'self'";

/// Sent with a page that has its own `<meta>` CSP: browsers ignore `frame-ancestors` in a
/// `<meta>` tag, and several policies are enforced together.
const FRAME_ANCESTORS_CSP: &str = "frame-ancestors 'self'";

/// Adds the security headers to every response of `app` (API and web client):
/// `X-Content-Type-Options`, `Referrer-Policy`, `X-Frame-Options` and, on HTML pages, a
/// `Content-Security-Policy`. A header a handler already set is left alone. Apply it once, around
/// the merged router.
pub fn with_security_headers(app: Router) -> Router {
    app.layer(middleware::from_fn(security_headers))
}

async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let provides_csp = response.extensions().get::<PageProvidesCsp>().is_some();
    let html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(is_html);
    let h = response.headers_mut();
    let mut set = |name: HeaderName, value: &'static str| {
        if !h.contains_key(&name) {
            h.insert(name, HeaderValue::from_static(value));
        }
    };
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(header::REFERRER_POLICY, "same-origin");
    set(header::X_FRAME_OPTIONS, "SAMEORIGIN");
    if html {
        set(
            header::CONTENT_SECURITY_POLICY,
            if provides_csp {
                FRAME_ANCESTORS_CSP
            } else {
                DEFAULT_CSP
            },
        );
    }
    response
}

/// Answers smaller than this are sent as they are: they fit in a packet or two anyway.
const MIN_COMPRESSED: u64 = 1400;
/// Bigger answers (a first sync, a long selection) are compressed on a blocking thread.
const MAX_INLINE: usize = 128 * 1024;
/// Lists shrink to a fifth or less at any level; the higher ones cost more than they save.
const LEVEL: u32 = 4;

/// Compresses the JSON, feeds and text of `app` with gzip for clients that take it (browsers and
/// the Android app do). Never a book, a page or a cover: they are compressed already, and a
/// download needs its `Content-Length` and ranges. Files are told by their strong `ETag`, which
/// names these very bytes, and streams by not having a known size; both pass untouched. An answer
/// that is made and has an `ETag` all the same gives a weak one (`W/"..."`), which is true of it
/// compressed or not.
pub fn with_compression(app: Router) -> Router {
    app.layer(middleware::from_fn(compress))
}

/// Is this an answer that shrinks and is whole in memory?
fn is_compressible(response: &Response) -> bool {
    let h = response.headers();
    let text = h
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| {
            let kind = t.split(';').next().unwrap_or("").trim();
            kind.starts_with("text/") || kind.ends_with("json") || kind.ends_with("xml")
        });
    let file = h
        .get(header::ETAG)
        .is_some_and(|etag| !etag.as_bytes().starts_with(b"W/"));
    text && !file
        && response.status() == StatusCode::OK
        && !h.contains_key(header::ACCEPT_RANGES)
        && !h.contains_key(header::CONTENT_ENCODING)
        && response
            .body()
            .size_hint()
            .exact()
            .is_some_and(|size| size >= MIN_COMPRESSED)
}

fn gzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    use std::io::Write;
    let out = Vec::with_capacity(bytes.len() / 4);
    let mut encoder = flate2::write::GzEncoder::new(out, flate2::Compression::new(LEVEL));
    encoder.write_all(bytes)?;
    encoder.finish()
}

async fn compress(request: Request, next: Next) -> Response {
    let accepted = request
        .headers()
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| accepts(v, "gzip"));
    let mut response = next.run(request).await;
    if !is_compressible(&response) {
        return response;
    }
    // Whether it is compressed or not depends on the request.
    response
        .headers_mut()
        .append(header::VARY, HeaderValue::from_static("accept-encoding"));
    if !accepted {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    // One piece, already in memory: nothing is copied here.
    let bytes = match body::to_bytes(body, usize::MAX).await {
        Ok(bytes) => bytes,
        Err(e) => {
            tracing::error!(error = %e, "cannot read an answer to compress it");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let packed = if bytes.len() > MAX_INLINE {
        let whole = bytes.clone(); // a handle to the same bytes
        tokio::task::spawn_blocking(move || gzip(&whole))
            .await
            .unwrap_or_else(|e| Err(std::io::Error::other(e)))
    } else {
        gzip(&bytes)
    };
    match packed {
        Ok(packed) => {
            parts.headers.remove(header::CONTENT_LENGTH);
            parts
                .headers
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
            Response::from_parts(parts, Body::from(packed))
        }
        Err(e) => {
            tracing::warn!(error = %e, "cannot compress an answer");
            Response::from_parts(parts, Body::from(bytes))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    embed_without_dotfiles_and_maps!(Fixture, "$CARGO_MANIFEST_DIR/tests/embed-fixture");

    fn names<E: RustEmbed>() -> Vec<String> {
        let mut names: Vec<String> = E::iter().map(|n| n.to_string()).collect();
        names.sort();
        names
    }

    #[test]
    fn dotfiles_and_source_maps_are_not_embedded() {
        assert_eq!(names::<Fixture>(), ["ok.js", "sub/ok.css"]);
        assert!(Fixture::get(".hidden").is_none());
        assert!(Fixture::get("sub/.secret").is_none());
        assert!(Fixture::get("ok.js.map").is_none());
        assert!(Fixture::get("sub/ok.css.map").is_none());
    }

    #[test]
    fn the_real_embed_has_no_dotfiles_or_source_maps() {
        for name in names::<Embedded>() {
            assert!(
                !name.split('/').any(|part| part.starts_with('.')) && !name.ends_with(".map"),
                "{name} must not be embedded"
            );
        }
    }

    #[test]
    fn if_none_match_handles_star_weak_validators_and_lists() {
        let etag = "\"abc\"";
        assert!(if_none_match_matches("\"abc\"", etag));
        assert!(if_none_match_matches("*", etag));
        assert!(if_none_match_matches("W/\"abc\"", etag));
        assert!(if_none_match_matches("\"x\", W/\"abc\" , \"y\"", etag));
        assert!(!if_none_match_matches("\"abd\"", etag));
        assert!(!if_none_match_matches("W/\"abd\", \"x\"", etag));
        assert!(!if_none_match_matches("", etag));
    }

    #[test]
    fn decode_path_decodes_and_rejects_traversal() {
        assert_eq!(decode_path("/a%20b/c").as_deref(), Some("/a b/c"));
        assert_eq!(decode_path("/%61pi/x").as_deref(), Some("/api/x"));
        assert_eq!(decode_path("/a..b").as_deref(), Some("/a..b"));
        assert_eq!(decode_path("/a/../b"), None);
        assert_eq!(decode_path("/a/%2e%2E/b"), None);
        assert_eq!(decode_path("/a%00b"), None);
        assert_eq!(decode_path("/%ff"), None);
    }

    #[test]
    fn meta_csp_is_detected() {
        let page = br#"<head><META http-equiv="Content-Security-Policy" content="x"></head>"#;
        assert!(has_meta_csp(page));
        assert!(!has_meta_csp(b"<html><head></head></html>"));
    }
}
