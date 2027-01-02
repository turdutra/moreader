//! Serving files from disk: path safety, conditional requests (`ETag`, `Last-Modified`) and a
//! single `Range`, for book files, audio and covers.
//!
//! - [`open_in_root`] opens a file given by a relative path from the database and guarantees that
//!   it is inside a root folder: no `..`, no absolute paths, no symlink out, checked before the
//!   open and again on the opened file, so a symlink swapped in meanwhile is refused.
//! - [`serve_file`] answers 200, 206 (one range), 304 or 416 for an open file.
//!
//! Several ranges in one request are not supported: the whole file is sent with 200 (which HTTP
//! allows). Browsers and players ask for one range at a time.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tokio_util::io::ReaderStream;

use crate::error::ApiError;

/// Why [`open_in_root`] refused.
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

/// Is `relative` a plain relative path: only normal components, so no `..`, no leading `/`, no `.`
/// and not empty?
fn is_plain(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.contains('\0')
        && Path::new(relative)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// The canonical path of `relative` (see [`is_plain`]) under `canonical_root`: symlinks are
/// resolved and the result must still be inside; a symlink that points elsewhere gives
/// [`ResolveError::Outside`].
///
/// This is a check *before* opening: the path can change between this call and the `open`, which
/// is why [`open_in_root`] is the only way in: it checks again on the opened file.
fn resolve(canonical_root: &Path, relative: &str) -> Result<PathBuf, ResolveError> {
    if !is_plain(relative) {
        return Err(ResolveError::Outside);
    }
    let full = std::fs::canonicalize(canonical_root.join(relative)).map_err(io_error)?;
    if !full.starts_with(canonical_root) {
        return Err(ResolveError::Outside);
    }
    Ok(full)
}

/// [`open_in_root`], for code that may block.
pub(crate) fn open_in_root_blocking(
    root: &Path,
    relative: &str,
) -> Result<std::fs::File, ResolveError> {
    let root = std::fs::canonicalize(root).map_err(io_error)?;
    let full = resolve(&root, relative)?;
    // Not opened when it is something else: opening a FIFO would wait for a writer.
    if !std::fs::metadata(&full).map_err(io_error)?.is_file() {
        return Err(ResolveError::Missing);
    }
    let file = std::fs::File::open(&full).map_err(io_error)?;
    verify_opened(&file, &root)?;
    Ok(file)
}

/// Open the regular file `relative` under `root` for serving, safely against symlink swaps.
///
/// The path is resolved first (the cheap pre-check: only plain relative paths, symlinks resolved,
/// result inside the root). Between that check and the
/// `open`, someone who can write in the folder could replace a folder or the file by a symlink
/// that leads elsewhere (time of check / time of use). So after opening, the *opened* file is
/// asked where it really is (`/proc/self/fd/<fd>` on Linux) and it must be inside the canonical
/// `root`, and a regular file; otherwise [`ResolveError::Outside`]. If `/proc` cannot be read the
/// file is refused rather than served unchecked. On systems without `/proc` only the pre-check
/// applies.
pub(crate) async fn open_in_root(root: &Path, relative: &str) -> Result<File, ResolveError> {
    let (root, relative) = (root.to_owned(), relative.to_owned());
    // One trip to the blocking threads for all the steps.
    let file = blocking(move || open_in_root_blocking(&root, &relative)).await?;
    Ok(File::from_std(file))
}

/// The canonical path of the folder `relative` under `root` (a comic made of loose images), with
/// the same rules as [`open_in_root`]: a plain relative path, symlinks resolved, the result inside
/// the root. The images in it are then opened one by one with [`open_in_root`], which checks
/// each again.
pub(crate) async fn resolve_dir_in_root(
    root: &Path,
    relative: &str,
) -> Result<PathBuf, ResolveError> {
    let (root, relative) = (root.to_owned(), relative.to_owned());
    blocking(move || {
        let root = std::fs::canonicalize(root).map_err(io_error)?;
        let full = resolve(&root, &relative)?;
        if !std::fs::metadata(&full).map_err(io_error)?.is_dir() {
            return Err(ResolveError::Missing);
        }
        Ok(full)
    })
    .await
}

/// Run file system work on a blocking thread.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ResolveError> + Send + 'static,
) -> Result<T, ResolveError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(ResolveError::Io(std::io::Error::other(e))))
}

/// The check on an opened file that [`open_in_root`] makes (separate so tests can call it on a
/// file that was opened "too late").
fn verify_opened(file: &std::fs::File, canonical_root: &Path) -> Result<(), ResolveError> {
    let meta = file.metadata().map_err(io_error)?;
    if !meta.is_file() {
        return Err(ResolveError::Missing);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let real = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
            .map_err(ResolveError::Io)?;
        if !real.starts_with(canonical_root) {
            return Err(ResolveError::Outside);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = canonical_root;
    Ok(())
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
pub(crate) fn none_match(value: &str, etag: &str) -> bool {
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

/// A body of at most this many bytes is read before the answer begins, and leaves together with its
/// headers. As much as a longer one has in memory at any time.
const SMALL_BODY: u64 = 64 * 1024;

/// The next bytes of a file, to be sent.
enum Content {
    /// All of them.
    Read(Bytes),
    /// More than [`SMALL_BODY`]: read while they are sent.
    Stream(std::fs::File),
}

impl Content {
    /// The `count` bytes from where `file` is. Blocks; an error when the file has fewer.
    fn of(mut file: std::fs::File, count: u64) -> std::io::Result<Self> {
        if count > SMALL_BODY {
            return Ok(Self::Stream(file));
        }
        let mut bytes = vec![0; usize::try_from(count).unwrap_or(0)];
        file.read_exact(&mut bytes)?;
        Ok(Self::Read(bytes.into()))
    }

    fn body(self, count: u64) -> Body {
        match self {
            Self::Read(bytes) => bytes.into(),
            Self::Stream(file) => {
                let file = File::from_std(file).take(count);
                Body::from_stream(ReaderStream::with_capacity(file, 64 * 1024))
            }
        }
    }
}

/// The first `length` bytes of an open file as the body of an answer.
pub(crate) async fn whole_file(file: File, length: u64) -> std::io::Result<Body> {
    let file = file.into_std().await;
    let read = move || Content::of(file, length);
    let content = tokio::task::spawn_blocking(read).await??;
    Ok(content.body(length))
}

/// What to answer to a request for an open file, and the bytes that go with it.
enum Answer {
    NotModified,
    Unsatisfiable,
    Send {
        content: Content,
        count: u64,
        /// `Content-Range`, for a part of the file.
        range: Option<String>,
    },
}

/// Decide about `request` and read what is small. Blocks.
fn answer(
    mut file: std::fs::File,
    request: &HeaderMap,
    len: u64,
    modified: SystemTime,
    etag: &str,
) -> std::io::Result<Answer> {
    let header_str = |name| request.get(name).and_then(|v| v.to_str().ok());
    let not_modified = match header_str(header::IF_NONE_MATCH) {
        Some(value) => none_match(value, etag),
        None => header_str(header::IF_MODIFIED_SINCE)
            .and_then(|v| httpdate::parse_http_date(v).ok())
            .is_some_and(|since| unix_secs(modified) <= unix_secs(since)),
    };
    if not_modified {
        return Ok(Answer::NotModified);
    }
    let if_range_ok = header_str(header::IF_RANGE).is_none_or(|v| {
        v.trim() == etag
            || httpdate::parse_http_date(v).is_ok_and(|date| unix_secs(date) == unix_secs(modified))
    });
    let range = match header_str(header::RANGE) {
        Some(value) if if_range_ok => parse_range(value, len),
        _ => RangeRequest::Whole,
    };
    let (count, range) = match range {
        RangeRequest::Whole => (len, None),
        RangeRequest::Part { start, end } => {
            file.seek(SeekFrom::Start(start))?;
            let range = format!("bytes {start}-{end}/{len}");
            (end - start + 1, Some(range))
        }
        RangeRequest::Unsatisfiable => return Ok(Answer::Unsatisfiable),
    };
    Ok(Answer::Send {
        content: Content::of(file, count)?,
        count,
        range,
    })
}

/// Answer a GET (HEAD is handled by the router, which drops the body) for an open file.
///
/// `If-None-Match`/`If-Modified-Since` give 304. A `Range` gives 206 with `Content-Range`, or 416
/// if it does not fit; `If-Range` makes the range apply only if the file is unchanged.
pub(crate) async fn serve_file(
    file: File,
    request: &HeaderMap,
    options: &ServeOptions,
) -> Result<Response, ApiError> {
    let file = file.into_std().await;
    let request = request.clone();
    // One trip to the blocking threads: many requests are for a small piece of a book.
    let (len, modified, etag, answer) = tokio::task::spawn_blocking(move || {
        let meta = file.metadata()?;
        let (len, modified) = (meta.len(), meta.modified().unwrap_or(UNIX_EPOCH));
        let etag = etag_for(len, modified);
        let answer = answer(file, &request, len, modified, &etag)?;
        Ok::<_, std::io::Error>((len, modified, etag, answer))
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(ApiError::internal)?;

    let mut response = Response::builder()
        .header(header::ETAG, &etag)
        .header(header::LAST_MODIFIED, httpdate::fmt_http_date(modified))
        .header(header::CACHE_CONTROL, options.cache_control)
        .header(header::ACCEPT_RANGES, "bytes")
        .header("x-content-type-options", "nosniff");
    let (content, count, range) = match answer {
        Answer::NotModified => {
            return response
                .status(StatusCode::NOT_MODIFIED)
                .body(Body::empty())
                .map_err(ApiError::internal);
        }
        Answer::Unsatisfiable => return Err(ApiError::range_not_satisfiable(len)),
        Answer::Send {
            content,
            count,
            range,
        } => (content, count, range),
    };
    response = match range {
        Some(range) => response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, range),
        None => response.status(StatusCode::OK),
    };
    response = response
        .header(header::CONTENT_TYPE, options.content_type)
        .header(header::CONTENT_LENGTH, count);
    if let Some(disposition) = &options.disposition
        && let Ok(value) = HeaderValue::from_str(disposition)
    {
        response = response.header(header::CONTENT_DISPOSITION, value);
    }
    response
        .body(content.body(count))
        .map_err(ApiError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_normal_file_is_opened_and_a_symlink_out_of_the_root_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("ok.txt"), "fine").unwrap();
        std::fs::create_dir(root.path().join("sub")).unwrap();
        std::fs::write(root.path().join("sub/inner.txt"), "inner").unwrap();
        std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret.txt"),
            root.path().join("link.txt"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("linkdir")).unwrap();
        // A symlink that stays inside the root is fine.
        std::os::unix::fs::symlink(root.path().join("ok.txt"), root.path().join("same.txt"))
            .unwrap();

        for good in ["ok.txt", "sub/inner.txt", "same.txt"] {
            let mut file = open_in_root(root.path(), good).await.unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).await.unwrap();
            assert!(!text.is_empty(), "{good}");
        }
        for bad in ["link.txt", "linkdir/secret.txt", "../x", "/etc/passwd", ""] {
            assert!(
                matches!(
                    open_in_root(root.path(), bad).await,
                    Err(ResolveError::Outside)
                ),
                "{bad}"
            );
        }
        assert!(matches!(
            open_in_root(root.path(), "nope.txt").await,
            Err(ResolveError::Missing)
        ));
        assert!(matches!(
            open_in_root(root.path(), "sub").await,
            Err(ResolveError::Missing)
        ));
    }

    /// The race itself: the pre-check passed, then the path was swapped for a symlink before the
    /// `open`. The check on the opened file catches it.
    #[tokio::test]
    async fn a_file_that_was_swapped_for_an_outside_one_after_the_precheck_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let canonical_root = std::fs::canonicalize(root.path()).unwrap();
        std::fs::write(root.path().join("book.txt"), "mine").unwrap();
        std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();

        // 1. The pre-check passes.
        let full = resolve(&canonical_root, "book.txt").unwrap();
        // 2. Swap: the path now leads outside.
        std::fs::remove_file(&full).unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.txt"), &full).unwrap();
        // 3. The open follows the symlink; the check on the opened file refuses it.
        let file = std::fs::File::open(&full).unwrap();
        assert!(matches!(
            verify_opened(&file, &canonical_root),
            Err(ResolveError::Outside)
        ));
        // And a file that really is inside passes.
        std::fs::remove_file(&full).unwrap();
        std::fs::write(&full, "again").unwrap();
        let file = std::fs::File::open(&full).unwrap();
        verify_opened(&file, &canonical_root).unwrap();
    }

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
