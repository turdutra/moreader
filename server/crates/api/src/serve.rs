//! Serving files from disk: path safety, conditional requests (`ETag`, `Last-Modified`) and a
//! single `Range`, for book files, audio and covers.
//!
//! - [`resolve_in_root`] turns a relative path from the database into a real path that is
//!   guaranteed to be inside a root folder (no `..`, no absolute paths, no symlink out).
//! - [`serve_file`] answers 200, 206 (one range), 304 or 416 for an open file.
//!
//! Several ranges in one request are not supported: the whole file is sent with 200 (which HTTP
//! allows). Browsers and players ask for one range at a time.

use std::io::SeekFrom;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::error::ApiError;

/// Why [`resolve_in_root`] refused.
#[derive(Debug)]
pub(crate) enum ResolveError {
    /// The path (or a symlink in it) leads outside the root, or is not a plain relative path.
    Outside,
    /// There is no such regular file (or the root itself is gone).
    Missing,
    /// Another I/O problem (permissions, ...).
    Io(std::io::Error),
}

impl From<ResolveError> for ApiError {
    fn from(e: ResolveError) -> Self {
        match e {
            ResolveError::Outside => ApiError::forbidden(
                "path_outside_library",
                "This file's path leads outside its library folder, so it is not served.",
            ),
            ResolveError::Missing => ApiError::new(
                StatusCode::NOT_FOUND,
                "file_missing",
                "The file is not on disk (moved, deleted, or the library folder is not mounted). \
                 Run a scan.",
            ),
            ResolveError::Io(e) => ApiError::internal(e),
        }
    }
}

/// The real, canonical path of the regular file `relative` under `root`.
///
/// `relative` must be a plain relative path: only normal components, so no `..`, no leading `/`,
/// no `.` and no empty path. The result is canonicalised (symlinks resolved) and must still be
/// inside the canonical `root`; a symlink that points elsewhere gives [`ResolveError::Outside`].
pub(crate) async fn resolve_in_root(root: &Path, relative: &str) -> Result<PathBuf, ResolveError> {
    if relative.is_empty()
        || relative.contains('\0')
        || !Path::new(relative)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(ResolveError::Outside);
    }
    let root = tokio::fs::canonicalize(root).await.map_err(io_error)?;
    let full = tokio::fs::canonicalize(root.join(relative))
        .await
        .map_err(io_error)?;
    if !full.starts_with(&root) {
        return Err(ResolveError::Outside);
    }
    let meta = tokio::fs::metadata(&full).await.map_err(io_error)?;
    if !meta.is_file() {
        return Err(ResolveError::Missing);
    }
    Ok(full)
}

fn io_error(e: std::io::Error) -> ResolveError {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    // ELOOP (a symlink loop) has no stable ErrorKind: treat "too many links" as missing too.
    if matches!(e.kind(), NotFound | NotADirectory) || e.raw_os_error() == Some(40) {
        ResolveError::Missing
    } else {
        ResolveError::Io(e)
    }
}

/// What differs between the things we serve.
pub(crate) struct ServeOptions {
    pub content_type: &'static str,
    /// The `Content-Disposition` value, if any.
    pub disposition: Option<String>,
    pub cache_control: &'static str,
}

/// `Content-Disposition` for a download or an inline view of `filename`: a quoted ASCII fallback
/// plus the exact UTF-8 name (RFC 6266 / 8187).
pub(crate) fn content_disposition(attachment: bool, filename: &str) -> String {
    const ENCODE: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'.')
        .remove(b'-')
        .remove(b'_')
        .remove(b'~');
    let fallback: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() && c != '"' && c != '\\' && c != '%' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let kind = if attachment { "attachment" } else { "inline" };
    format!(
        "{kind}; filename=\"{fallback}\"; filename*=UTF-8''{}",
        utf8_percent_encode(filename, ENCODE)
    )
}

/// The `ETag` of a file: its size and modification time, which change whenever it is replaced.
fn etag_for(len: u64, modified: SystemTime) -> String {
    let nanos = modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("\"{len:x}-{nanos:x}\"")
}

/// True if an `If-None-Match` value matches `etag` (weak comparison; `*` matches anything).
fn none_match(value: &str, etag: &str) -> bool {
    value.split(',').map(str::trim).any(|candidate| {
        candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == etag
    })
}

fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What a `Range` header asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RangeRequest {
    /// Serve the whole file: no header, another unit, or several ranges.
    Whole,
    /// Bytes `start..=end` (both inside the file).
    Part { start: u64, end: u64 },
    /// Nothing in the file matches: 416.
    Unsatisfiable,
}

/// Interpret a `Range` header value for a file of `len` bytes.
pub(crate) fn parse_range(value: &str, len: u64) -> RangeRequest {
    let Some(spec) = value
        .trim()
        .split_once('=')
        .filter(|(unit, _)| unit.trim().eq_ignore_ascii_case("bytes"))
        .map(|(_, spec)| spec.trim())
    else {
        return RangeRequest::Whole;
    };
    if spec.contains(',') {
        return RangeRequest::Whole;
    }
    let Some((first, last)) = spec.split_once('-') else {
        return RangeRequest::Unsatisfiable;
    };
    let (first, last) = (first.trim(), last.trim());
    let number = |s: &str| s.parse::<u64>().ok();
    if first.is_empty() {
        // Suffix: the last `n` bytes.
        let Some(n) = number(last).filter(|n| *n > 0 && len > 0) else {
            return RangeRequest::Unsatisfiable;
        };
        return RangeRequest::Part {
            start: len.saturating_sub(n),
            end: len - 1,
        };
    }
    let Some(start) = number(first) else {
        return RangeRequest::Unsatisfiable;
    };
    let end = if last.is_empty() {
        u64::MAX
    } else {
        let Some(end) = number(last) else {
            return RangeRequest::Unsatisfiable;
        };
        end
    };
    if end < start || start >= len {
        return RangeRequest::Unsatisfiable;
    }
    RangeRequest::Part {
        start,
        end: end.min(len - 1),
    }
}

/// Answer a GET (HEAD is handled by the router, which drops the body) for an open file.
///
/// `If-None-Match`/`If-Modified-Since` give 304. A `Range` gives 206 with `Content-Range`, or 416
/// if it does not fit; `If-Range` makes the range apply only if the file is unchanged.
pub(crate) async fn serve_file(
    mut file: File,
    request: &HeaderMap,
    options: &ServeOptions,
) -> Result<Response, ApiError> {
    let meta = file.metadata().await.map_err(ApiError::internal)?;
    let len = meta.len();
    let modified = meta.modified().unwrap_or(UNIX_EPOCH);
    let etag = etag_for(len, modified);
    let last_modified = httpdate::fmt_http_date(modified);
    let header_str = |name| request.get(name).and_then(|v| v.to_str().ok());

    // 304?
    let not_modified = match header_str(header::IF_NONE_MATCH) {
        Some(value) => none_match(value, &etag),
        None => header_str(header::IF_MODIFIED_SINCE)
            .and_then(|v| httpdate::parse_http_date(v).ok())
            .is_some_and(|since| unix_secs(modified) <= unix_secs(since)),
    };

    let mut response = Response::builder()
        .header(header::ETAG, &etag)
        .header(header::LAST_MODIFIED, &last_modified)
        .header(header::CACHE_CONTROL, options.cache_control)
        .header(header::ACCEPT_RANGES, "bytes")
        .header("x-content-type-options", "nosniff");
    if not_modified {
        return response
            .status(StatusCode::NOT_MODIFIED)
            .body(Body::empty())
            .map_err(ApiError::internal);
    }

    // Which bytes?
    let if_range_ok = header_str(header::IF_RANGE).is_none_or(|v| {
        v.trim() == etag
            || httpdate::parse_http_date(v).is_ok_and(|date| unix_secs(date) == unix_secs(modified))
    });
    let range = match header_str(header::RANGE) {
        Some(value) if if_range_ok => parse_range(value, len),
        _ => RangeRequest::Whole,
    };
    let (status, start, count) = match range {
        RangeRequest::Whole => (StatusCode::OK, 0, len),
        RangeRequest::Part { start, end } => {
            response = response.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
            (StatusCode::PARTIAL_CONTENT, start, end - start + 1)
        }
        RangeRequest::Unsatisfiable => return Err(ApiError::range_not_satisfiable(len)),
    };

    response = response
        .status(status)
        .header(header::CONTENT_TYPE, options.content_type)
        .header(header::CONTENT_LENGTH, count);
    if let Some(disposition) = &options.disposition
        && let Ok(value) = HeaderValue::from_str(disposition)
    {
        response = response.header(header::CONTENT_DISPOSITION, value);
    }
    if start > 0 {
        file.seek(SeekFrom::Start(start))
            .await
            .map_err(ApiError::internal)?;
    }
    let body = Body::from_stream(ReaderStream::with_capacity(file.take(count), 64 * 1024));
    response.body(body).map_err(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(start: u64, end: u64) -> RangeRequest {
        RangeRequest::Part { start, end }
    }

    #[test]
    fn ranges_are_parsed_against_the_file_length() {
        let r = |v: &str| parse_range(v, 100);
        assert_eq!(r("bytes=0-9"), part(0, 9));
        assert_eq!(r("bytes=10-"), part(10, 99));
        assert_eq!(r("bytes=90-500"), part(90, 99), "the end is clamped");
        assert_eq!(r("bytes=-10"), part(90, 99), "suffix");
        assert_eq!(
            r("bytes=-500"),
            part(0, 99),
            "a longer suffix is the whole file"
        );
        assert_eq!(r("bytes=99-99"), part(99, 99));
        assert_eq!(r(" Bytes = 5-6 "), part(5, 6));
    }

    #[test]
    fn bad_ranges_are_unsatisfiable() {
        let r = |v: &str| parse_range(v, 100);
        assert_eq!(
            r("bytes=100-"),
            RangeRequest::Unsatisfiable,
            "starts at the end"
        );
        assert_eq!(r("bytes=500-600"), RangeRequest::Unsatisfiable);
        assert_eq!(r("bytes=9-3"), RangeRequest::Unsatisfiable, "backwards");
        assert_eq!(r("bytes=-0"), RangeRequest::Unsatisfiable);
        assert_eq!(r("bytes=-"), RangeRequest::Unsatisfiable);
        assert_eq!(r("bytes=abc-5"), RangeRequest::Unsatisfiable);
        assert_eq!(r("bytes=5-x"), RangeRequest::Unsatisfiable);
        assert_eq!(r("bytes=5"), RangeRequest::Unsatisfiable);
        assert_eq!(
            parse_range("bytes=0-0", 0),
            RangeRequest::Unsatisfiable,
            "empty file"
        );
        assert_eq!(
            parse_range("bytes=-5", 0),
            RangeRequest::Unsatisfiable,
            "empty file"
        );
    }

    #[test]
    fn other_units_and_multiple_ranges_serve_the_whole_file() {
        assert_eq!(parse_range("items=0-5", 100), RangeRequest::Whole);
        assert_eq!(parse_range("bytes=0-5, 10-20", 100), RangeRequest::Whole);
    }

    #[test]
    fn etags_match_weakly_and_by_list() {
        assert!(none_match("\"a\"", "\"a\""));
        assert!(none_match("W/\"a\"", "\"a\""));
        assert!(none_match("\"x\", \"a\"", "\"a\""));
        assert!(none_match("*", "\"a\""));
        assert!(!none_match("\"b\"", "\"a\""));
    }

    #[test]
    fn content_disposition_quotes_and_encodes_names() {
        assert_eq!(
            content_disposition(true, "Dune.epub"),
            "attachment; filename=\"Dune.epub\"; filename*=UTF-8''Dune.epub"
        );
        let d = content_disposition(false, "Zoé \"x\".pdf");
        assert_eq!(
            d,
            "inline; filename=\"Zo_ _x_.pdf\"; filename*=UTF-8''Zo%C3%A9%20%22x%22.pdf"
        );
        assert!(!content_disposition(true, "a\r\nb").contains('\n'));
    }
}
