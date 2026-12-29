//! The pages of a comic (ADR 0012): `GET /api/v1/items/{id}/pages` lists them and
//! `GET /api/v1/items/{id}/pages/{index}[?width=]` sends one image, so the browser fetches one
//! page at a time and never the whole archive. The OPDS Page Streaming links
//! (`/opds/files/{id}/pages/{n}`, see [`crate::opds`]) use the same code.
//!
//! Where the pages come from, by the kind of file the comic is:
//!
//! - **zip and tar** archives are random access: the one entry is read straight out of the file.
//! - **7z and RAR** archives are usually solid (one compressed stream), so reading page 40 means
//!   decoding pages 0 to 39. The first request decodes the whole archive once into
//!   `<config>/cache/pages/<file id>-<fingerprint>/`, each page written under a temporary name and
//!   renamed, and every later request reads the cached file. Concurrent first requests wait for
//!   one extraction. Only one archive at a time is extracted on the whole server (others wait,
//!   then get 503), and never more bytes than the cache may hold.
//! - a **folder of images** is just listed and read, file by file.
//!
//! Memory (ADR 0018): a page that is on disk is streamed; one that has to be in memory (out of a
//! zip or tar, or to be scaled) is at most 32 MiB, only a few are held at once, scaling decodes
//! straight from those bytes within [`crate::resize::BUDGET_BYTES`], and nothing is copied.
//!
//! Every file is opened with [`open_in_root`]/[`resolve_dir_in_root`], so a path or symlink that
//! leaves the library folder is refused. Resized pages (`width=`, JPEG, at most that many pixels
//! wide, never enlarged) are cached next to the extracted pages. The cache is bounded: when it
//! grows past its limit the folders used least recently are deleted (the files are re-made on
//! demand). `width` and `maxWidth` (the OPDS-PSE name) mean the same.
//!
//! A page is `private`, revalidated by its `ETag`, which is made of the file's fingerprint, so a
//! replaced archive never serves a stale page.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::covers::Flush;
use db::items::ItemFile;
use db::{ItemKind, items, libraries};
use scanner::archive::{ComicArchive, ExtractError, image_mime};
use scanner::comic::list_folder_images;
use scanner::limits::MAX_PAGE_BYTES;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::io::ReaderStream;
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::resize::{self, Scaled};
use crate::serve::{ResolveError, open_in_root, resolve_dir_in_root};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

/// The widest a resized page can be asked for (4K).
const MAX_WIDTH: u32 = 4096;
const RESIZE_QUALITY: u8 = 85;
/// A page changes only when its file does, which changes the `ETag`: one day is a safe `max-age`.
const CACHE_CONTROL: &str = "private, max-age=86400";
/// A cache folder used in the last minute is never evicted (it may be in the middle of a read).
const EVICT_GRACE: Duration = Duration::from_secs(60);
/// How often the use of a cache folder is noted again. Well below [`EVICT_GRACE`].
const TOUCH_EVERY: Duration = Duration::from_secs(20);
/// How often the size of the cache is checked.
const EVICT_EVERY_SECS: i64 = 30;
/// Default size limit of the page cache: 2 GiB.
pub const DEFAULT_CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Pages held in memory at the same time (read out of an archive, or about to be scaled).
const PAGE_SLOTS: usize = 4;
/// How long a request waits for the extraction of another archive before it gets 503.
const EXTRACT_WAIT: Duration = Duration::from_secs(30);
/// The `Retry-After` of that 503, in seconds.
const EXTRACT_RETRY_AFTER: u64 = 10;

/// The bounded cache of extracted and resized pages, and what bounds the memory and work that
/// pages cost.
pub(crate) struct PageCache {
    limit: AtomicU64,
    /// One lock for each cache folder, so a solid archive is extracted once.
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    last_evict: AtomicI64,
    /// Pages held in memory at once.
    reads: Arc<Semaphore>,
    /// Solid archives extracted at once, on the whole server: one.
    extraction: Arc<Semaphore>,
    extract_wait: Duration,
}

impl PageCache {
    pub(crate) fn new() -> Self {
        Self {
            limit: AtomicU64::new(DEFAULT_CACHE_BYTES),
            locks: Mutex::new(HashMap::new()),
            last_evict: AtomicI64::new(0),
            reads: Arc::new(Semaphore::new(PAGE_SLOTS)),
            extraction: Arc::new(Semaphore::new(1)),
            extract_wait: EXTRACT_WAIT,
        }
    }

    pub(crate) fn set_limit(&self, bytes: u64) {
        self.limit.store(bytes, Ordering::Relaxed);
    }

    fn limit(&self) -> u64 {
        self.limit.load(Ordering::Relaxed)
    }

    /// Wait for the lock of one cache folder.
    async fn lock(&self, key: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let mutex = {
            let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
            // Locks nobody holds or waits for are forgotten.
            locks.retain(|_, m| Arc::strong_count(m) > 1);
            Arc::clone(locks.entry(key.to_owned()).or_default())
        };
        mutex.lock_owned().await
    }

    /// Wait for room to hold one more page in memory. Move the permit into whatever holds the
    /// page, also into blocking tasks: a request that is dropped does not stop those.
    async fn read_slot(&self) -> Result<OwnedSemaphorePermit, ApiError> {
        Arc::clone(&self.reads)
            .acquire_owned()
            .await
            .map_err(ApiError::internal)
    }
}

fn cache_root(state: &AppState) -> PathBuf {
    state.config_dir().join("cache").join("pages")
}

/// The name of the cache folder of a file: its id and a hash of its fingerprint (a replaced
/// archive gets a fresh folder; the old one is evicted in time).
fn cache_key(file: &ItemFile) -> String {
    let hash = sha256_hex(file.fingerprint.as_bytes());
    format!("{}-{}", file.id, &hash[..16])
}

/// A short stable hash for cache names and ETags (not a security measure).
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// Note that a cache folder is used. Not again within [`TOUCH_EVERY`]: somebody who reads turns a
/// page every few seconds, and each note is a write to a disk that could sleep.
fn touch(dir: &Path) {
    let note = dir.join(".used");
    let noted = std::fs::metadata(&note)
        .and_then(|m| m.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < TOUCH_EVERY));
    if !noted {
        let _ = std::fs::write(note, b"");
    }
}

/// One folder of the cache: its bytes and when it was last used.
struct Folder {
    path: PathBuf,
    size: u64,
    used: std::time::SystemTime,
}

/// The folders of the cache, least recently used first.
fn folders(root: &Path) -> Vec<Folder> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let size = std::fs::read_dir(&path)
            .map(|files| {
                files
                    .flatten()
                    .filter_map(|f| f.metadata().ok())
                    .map(|m| m.len())
                    .sum()
            })
            .unwrap_or(0);
        let used = std::fs::metadata(path.join(".used"))
            .and_then(|m| m.modified())
            .or_else(|_| std::fs::metadata(&path).and_then(|m| m.modified()))
            .unwrap_or(std::time::UNIX_EPOCH);
        dirs.push(Folder { path, size, used });
    }
    dirs.sort_by_key(|d| d.used);
    dirs
}

/// Delete the least recently used cache folders until the cache fits its limit (with some room).
fn evict(root: &Path, limit: u64) {
    let dirs = folders(root);
    let mut total: u64 = dirs.iter().map(|d| d.size).sum();
    if total <= limit {
        return;
    }
    let target = limit / 10 * 8;
    let now = std::time::SystemTime::now();
    for dir in dirs {
        if total <= target {
            break;
        }
        if now
            .duration_since(dir.used)
            .is_ok_and(|age| age < EVICT_GRACE)
        {
            continue;
        }
        if std::fs::remove_dir_all(&dir.path).is_ok() {
            total = total.saturating_sub(dir.size);
        }
    }
}

/// Before an extraction: delete the least recently used folders (also recent ones: the limit
/// matters more than extracting one of them again) until the others hold at most `max` bytes.
/// `keep` is the folder about to be filled.
fn make_room(root: &Path, max: u64, keep: &Path) {
    let dirs: Vec<Folder> = folders(root)
        .into_iter()
        .filter(|d| d.path != keep)
        .collect();
    let mut total: u64 = dirs.iter().map(|d| d.size).sum();
    for dir in dirs {
        if total <= max {
            break;
        }
        if std::fs::remove_dir_all(&dir.path).is_ok() {
            total = total.saturating_sub(dir.size);
        }
    }
}

/// Check the cache size now and then (not on every request).
fn maybe_evict(state: &AppState) {
    let now = unix_now();
    let last = state.page_cache.last_evict.load(Ordering::Relaxed);
    // The clock may have been set back since.
    if (now - last).abs() < EVICT_EVERY_SECS
        || state
            .page_cache
            .last_evict
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    let root = cache_root(state);
    let limit = state.page_cache.limit();
    tokio::task::spawn_blocking(move || evict(&root, limit));
}

/// One page of a comic.
#[derive(Debug, Serialize, ToSchema)]
pub struct PageInfo {
    /// The number to put in the page URL (0 is the first page).
    pub index: u32,
    /// The name of the image inside the archive or folder.
    pub name: String,
    /// Pixels; null: not known without decoding the image.
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// The pages of a comic in reading order.
#[derive(Debug, Serialize, ToSchema)]
pub struct PagesResponse {
    pub count: u32,
    pub pages: Vec<PageInfo>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// Send the page scaled down to at most this many pixels wide (JPEG, 1 to 4096). Without it,
    /// when the page is not wider, or when it is too large to scale within the server's memory
    /// budget (about 24 megapixels), the original image is sent.
    width: Option<u32>,
    /// What OPDS-PSE clients call `width`.
    #[serde(rename = "maxWidth")]
    #[param(rename = "maxWidth")]
    max_width: Option<u32>,
}

impl PageQuery {
    pub(crate) fn width(&self) -> Result<Option<u32>, ApiError> {
        match self.width.or(self.max_width) {
            None | Some(0) => Ok(None),
            Some(w) if w <= MAX_WIDTH => Ok(Some(w)),
            Some(_) => Err(ApiError::bad_request(
                "invalid_request",
                format!("width must be between 1 and {MAX_WIDTH}."),
            )),
        }
    }
}

fn file_missing() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "file_missing",
        "The comic is not on disk (moved or deleted). Run a scan.",
    )
}

fn not_a_comic(why: &str) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "not_a_comic",
        format!("The pages cannot be read: {why}"),
    )
}

/// The file of a comic item that is on disk (a comic has one: the archive, or the folder).
async fn comic_file(
    state: &AppState,
    access: &db::access::Access,
    item_id: i64,
) -> Result<ItemFile, ApiError> {
    crate::access::require_item(state, access, item_id).await?;
    let item = items::get(&state.db, item_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such item."))?;
    if item.kind != ItemKind::Comic {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_a_comic",
            "This item is not a comic: it has no pages.",
        ));
    }
    items::files(&state.db, item_id)
        .await?
        .into_iter()
        .find(|f| f.missing_since.is_none())
        .ok_or_else(file_missing)
}

/// Where a comic's pages are.
enum Source {
    Archive { root: PathBuf, relative: String },
    Folder { root: PathBuf, relative: String },
}

async fn source_of(state: &AppState, file: &ItemFile) -> Result<Source, ApiError> {
    let library = libraries::get(&state.db, file.library_id)
        .await?
        .ok_or_else(|| ApiError::internal("a file belongs to a library that does not exist"))?;
    let root = PathBuf::from(&library.root);
    match open_in_root(&root, &file.path).await {
        Ok(_) => Ok(Source::Archive {
            root,
            relative: file.path.clone(),
        }),
        Err(ResolveError::Missing) => match resolve_dir_in_root(&root, &file.path).await {
            Ok(_) => Ok(Source::Folder {
                root,
                relative: file.path.clone(),
            }),
            Err(ResolveError::Missing) => Err(file_missing()),
            Err(e) => Err(e.into()),
        },
        Err(e) => Err(e.into()),
    }
}

/// Run blocking archive work. A panic inside a parser is an error, not a crash.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, ApiError> {
    match tokio::task::spawn_blocking(move || scanner::util::catch_panic("comic archive", work))
        .await
    {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(why)) => Err(not_a_comic(&why)),
        Err(e) => Err(ApiError::internal(e)),
    }
}

async fn open_archive(root: &Path, relative: &str) -> Result<std::fs::File, ApiError> {
    match open_in_root(root, relative).await {
        Ok(file) => Ok(file.into_std().await),
        Err(ResolveError::Missing) => Err(file_missing()),
        Err(e) => Err(e.into()),
    }
}

/// The pages of the comic in an item.
#[utoipa::path(
    get, path = "/api/v1/items/{id}/pages", operation_id = "list_item_pages", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id of a comic")),
    responses(
        (status = 200, body = PagesResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item, it is not a comic (`not_a_comic`), or its file is not on disk (`file_missing`)", body = ErrorBody),
        (status = 422, description = "The archive cannot be read (`not_a_comic`)", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
) -> Result<Json<PagesResponse>, ApiError> {
    let file = comic_file(&state, &user.access, item_id).await?;
    Ok(Json(list_pages(&state, &file).await?))
}

async fn list_pages(state: &AppState, file: &ItemFile) -> Result<PagesResponse, ApiError> {
    let names: Vec<String> = match source_of(state, file).await? {
        Source::Archive { root, relative } => {
            let opened = open_archive(&root, &relative).await?;
            blocking(move || {
                let archive =
                    ComicArchive::open(opened)?.ok_or("not a zip, tar, 7z or RAR file")?;
                Ok(archive.pages().iter().map(|p| p.name.clone()).collect())
            })
            .await?
        }
        Source::Folder { root, relative } => {
            let dir = resolve_dir_in_root(&root, &relative)
                .await
                .map_err(|e| match e {
                    ResolveError::Missing => file_missing(),
                    other => other.into(),
                })?;
            blocking(move || {
                list_folder_images(&dir)
                    .map(|images| images.into_iter().map(|i| i.name).collect())
                    .map_err(|e| e.to_string())
            })
            .await?
        }
    };
    let count = u32::try_from(names.len()).unwrap_or(u32::MAX);
    Ok(PagesResponse {
        count,
        pages: names
            .into_iter()
            .zip(0u32..)
            .map(|(name, index)| PageInfo {
                index,
                name,
                width: None,
                height: None,
            })
            .collect(),
    })
}

/// One page of a comic: the image.
#[utoipa::path(
    get, path = "/api/v1/items/{id}/pages/{index}", operation_id = "get_item_page", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(
        ("id" = i64, Path, description = "Item id of a comic"),
        ("index" = u32, Path, description = "Page number from `GET /api/v1/items/{id}/pages`, 0 is the first"),
        PageQuery,
    ),
    responses(
        (status = 200, description = "The image: the original (`image/jpeg`, `image/png`, `image/webp`, `image/avif` or `image/gif`), or a JPEG scaled to `width`",
            content_type = "image/*", body = crate::files::Binary),
        (status = 304, description = "Unchanged since `If-None-Match`"),
        (status = 400, description = "Bad `width` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item or page (`no_such_page`), not a comic (`not_a_comic`), or the file is not on disk (`file_missing`)", body = ErrorBody),
        (status = 422, description = "The archive cannot be read, or the page is over 32 MiB (`not_a_comic`), or a 7z or RAR comic unpacks to more than the page cache may hold (`comic_too_large`)", body = ErrorBody),
        (status = 503, description = "Another 7z or RAR comic is being unpacked (`server_busy`): try again after `Retry-After` seconds", body = ErrorBody),
    )
)]
pub(crate) async fn page(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((item_id, index)): ApiPath<(i64, u32)>,
    ApiQuery(query): ApiQuery<PageQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let width = query.width()?;
    let file = comic_file(&state, &user.access, item_id).await?;
    serve_page(&state, &file, index, width, &headers).await
}

fn no_such_page(index: u32) -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "no_such_page",
        format!("This comic has no page {index}."),
    )
}

/// The `ETag` of a page: the file's identity, the page and the width.
fn etag(file: &ItemFile, index: u32, width: Option<u32>) -> String {
    let hash = sha256_hex(file.fingerprint.as_bytes());
    format!("\"{}-{index}-{}\"", &hash[..16], width.unwrap_or(0))
}

/// True if an `If-None-Match` value matches `etag` (weak comparison; `*` matches anything).
fn none_match(value: &str, etag: &str) -> bool {
    value.split(',').map(str::trim).any(|candidate| {
        candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == etag
    })
}

/// Send page `index` of the comic in `file`, scaled to `width` if asked. Shared by the REST route
/// and the OPDS-PSE route.
pub(crate) async fn serve_page(
    state: &AppState,
    file: &ItemFile,
    index: u32,
    width: Option<u32>,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let etag = etag(file, index, width);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| none_match(v, &etag))
    {
        return Ok(not_modified(&etag));
    }

    let key = cache_key(file);
    let dir = cache_root(state).join(&key);
    // A resized copy made earlier.
    if let Some(w) = width
        && let Some((cached, length)) = open_cached(&dir.join(format!("w{w}-{index:05}.jpg"))).await
    {
        touch_later(dir.clone());
        return Ok(file_response(cached, length, "image/jpeg", &etag));
    }

    let original = original_page(state, file, &key, &dir, index).await?;
    let mime = image_mime(&original.name).unwrap_or("application/octet-stream");

    let Some(w) = width.filter(|_| mime != "image/gif" && mime != "image/avif") else {
        return Ok(match original.data {
            PageData::Memory(bytes, _permit) => bytes_response(bytes, mime, &etag),
            PageData::Disk(file, length) => file_response(file, length, mime, &etag),
        });
    };
    // Scaling needs the bytes in memory.
    let (bytes, slot) = match original.data {
        PageData::Memory(bytes, permit) => (bytes, permit),
        PageData::Disk(file, length) => {
            let permit = state.page_cache.read_slot().await?;
            (read_page_file(file, length).await?, permit)
        }
    };
    // At most a couple of decodes at once, like cover thumbnails.
    let gate = Arc::clone(&state.thumbnail_gate)
        .acquire_owned()
        .await
        .map_err(ApiError::internal)?;
    let page = bytes.clone(); // a handle to the same bytes, not a copy
    let resized = tokio::task::spawn_blocking(move || {
        // Held until the decoder is done, even if the client has gone meanwhile.
        let _held = (slot, gate);
        scanner::util::catch_panic("image decoder", || {
            resize::scale_down(&page, w, RESIZE_QUALITY)
        })
    })
    .await
    .map_err(ApiError::internal)?;
    match resized {
        Ok(Scaled::Jpeg(jpeg)) => {
            let jpeg = Bytes::from(jpeg);
            let target = dir.join(format!("w{w}-{index:05}.jpg"));
            let to_write = jpeg.clone();
            let dir2 = dir.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if std::fs::create_dir_all(&dir2).is_ok() {
                    let _ = db::covers::write_atomic(&target, &to_write, Flush::Later);
                    touch(&dir2);
                }
            })
            .await;
            maybe_evict(state);
            return Ok(bytes_response(jpeg, "image/jpeg", &etag));
        }
        // Not wider than asked: the original will do.
        Ok(Scaled::NotWider) => {}
        Ok(Scaled::TooLarge) => {
            tracing::debug!(
                file_id = file.id,
                page = index,
                "a page is too large to scale within the memory budget: sending it as it is"
            );
        }
        Err(e) => {
            tracing::debug!(file_id = file.id, page = index, error = %e, "cannot resize a page");
        }
    }
    Ok(bytes_response(bytes, mime, &etag))
}

fn touch_later(dir: PathBuf) {
    tokio::task::spawn_blocking(move || touch(&dir));
}

fn not_modified(etag: &str) -> Response {
    let mut response = StatusCode::NOT_MODIFIED.into_response();
    set_cache_headers(response.headers_mut(), etag);
    response
}

fn set_cache_headers(headers: &mut HeaderMap, etag: &str) {
    if let Ok(v) = HeaderValue::from_str(etag) {
        headers.insert(header::ETAG, v);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(CACHE_CONTROL),
    );
}

fn image_response(body: Body, length: u64, mime: &str, etag: &str) -> Response {
    let mut response = (StatusCode::OK, body).into_response();
    let headers = response.headers_mut();
    if let Ok(v) = HeaderValue::from_str(mime) {
        headers.insert(header::CONTENT_TYPE, v);
    }
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    set_cache_headers(headers, etag);
    response
}

fn bytes_response(bytes: Bytes, mime: &str, etag: &str) -> Response {
    let length = bytes.len() as u64;
    image_response(Body::from(bytes), length, mime, etag)
}

/// A page that is a file: streamed, so it costs no memory.
fn file_response(file: tokio::fs::File, length: u64, mime: &str, etag: &str) -> Response {
    let stream = ReaderStream::with_capacity(file.take(length), 64 * 1024);
    image_response(Body::from_stream(stream), length, mime, etag)
}

/// A file of the cache and its size; `None` if it is not there (or empty: cut short by a crash).
/// Open, it stays readable even if the cache is cleared meanwhile.
async fn open_cached(path: &Path) -> Option<(tokio::fs::File, u64)> {
    let file = tokio::fs::File::open(path).await.ok()?;
    let length = file.metadata().await.ok()?.len();
    (length > 0).then_some((file, length))
}

fn page_too_large() -> ApiError {
    not_a_comic(&format!(
        "the page is larger than {} MiB",
        MAX_PAGE_BYTES >> 20
    ))
}

/// Read a page file whole. The caller holds a read slot.
async fn read_page_file(file: tokio::fs::File, length: u64) -> Result<Bytes, ApiError> {
    let mut out = Vec::with_capacity(usize::try_from(length).map_err(ApiError::internal)?);
    file.take(length)
        .read_to_end(&mut out)
        .await
        .map_err(ApiError::internal)?;
    Ok(out.into())
}

/// The original bytes of a page: already in memory (with the slot that accounts for them), or a
/// file of at most [`MAX_PAGE_BYTES`].
enum PageData {
    Memory(Bytes, OwnedSemaphorePermit),
    Disk(tokio::fs::File, u64),
}

struct Original {
    name: String,
    data: PageData,
}

/// Page `index` of the comic in `file`, and its name.
async fn original_page(
    state: &AppState,
    file: &ItemFile,
    key: &str,
    dir: &Path,
    index: u32,
) -> Result<Original, ApiError> {
    let i = index as usize;
    match source_of(state, file).await? {
        Source::Folder { root, relative } => {
            let dir_path = resolve_dir_in_root(&root, &relative)
                .await
                .map_err(|e| match e {
                    ResolveError::Missing => file_missing(),
                    other => other.into(),
                })?;
            let images =
                blocking(move || list_folder_images(&dir_path).map_err(|e| e.to_string())).await?;
            let image = images.get(i).ok_or_else(|| no_such_page(index))?;
            let opened = open_archive(&root, &format!("{relative}/{}", image.name)).await?;
            let length = opened.metadata().map_err(ApiError::internal)?.len();
            if length > MAX_PAGE_BYTES {
                return Err(page_too_large());
            }
            Ok(Original {
                name: image.name.clone(),
                data: PageData::Disk(tokio::fs::File::from_std(opened), length),
            })
        }
        Source::Archive { root, relative } => {
            // Cached pages of an archive that was extracted before.
            if let Some(original) = read_cached(dir, i).await {
                touch_later(dir.to_path_buf());
                return Ok(original);
            }
            let opened = open_archive(&root, &relative).await?;
            let slot = state.page_cache.read_slot().await?;
            let outcome = blocking(move || {
                let mut archive =
                    ComicArchive::open(opened)?.ok_or("not a zip, tar, 7z or RAR file")?;
                let Some(page) = archive.pages().get(i) else {
                    return Ok(Outcome::NoSuchPage);
                };
                let name = page.name.clone();
                if archive.format().random_access() {
                    let bytes = archive.read_page(i)?;
                    Ok(Outcome::Page(name, bytes.into(), slot))
                } else {
                    Ok(Outcome::NeedsExtraction)
                }
            })
            .await?;
            match outcome {
                Outcome::Page(name, bytes, slot) => Ok(Original {
                    name,
                    data: PageData::Memory(bytes, slot),
                }),
                Outcome::NoSuchPage => Err(no_such_page(index)),
                Outcome::NeedsExtraction => {
                    extract_solid(state, &root, &relative, key, dir, i).await?;
                    read_cached(dir, i).await.ok_or_else(|| no_such_page(index))
                }
            }
        }
    }
}

enum Outcome {
    Page(String, Bytes, OwnedSemaphorePermit),
    NoSuchPage,
    NeedsExtraction,
}

/// Page `i` from a complete extraction in `dir` (it has `done`): the names are in `names`, the
/// pages in `p00000`...
async fn read_cached(dir: &Path, i: usize) -> Option<Original> {
    tokio::fs::metadata(dir.join("done")).await.ok()?;
    let names = tokio::fs::read_to_string(dir.join("names")).await.ok()?;
    let name = names.lines().nth(i)?.to_owned();
    let (file, length) = open_cached(&dir.join(format!("p{i:05}"))).await?;
    Some(Original {
        name,
        data: PageData::Disk(file, length),
    })
}

/// A solid archive that unpacks to more than the cache may hold.
fn comic_too_large(limit: u64) -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "comic_too_large",
        format!(
            "Unpacked, this comic is bigger than the page cache may be ({} MB, \
             MOREADER_PAGE_CACHE_MB). Repack it as CBZ, or raise the limit.",
            limit >> 20
        ),
    )
}

/// What an extraction did (errors of the archive are the `Err` of [`blocking`]).
enum Extraction {
    Done,
    TooLarge,
}

/// Decode a solid archive once into the cache folder, so that page `wanted` can be read. The
/// folder is complete when `done` exists.
///
/// One archive at a time on the whole server: a decoder holds up to 256 MiB of dictionary. It
/// writes no more than the cache may hold, after making room for it.
async fn extract_solid(
    state: &AppState,
    root: &Path,
    relative: &str,
    key: &str,
    dir: &Path,
    wanted: usize,
) -> Result<(), ApiError> {
    let lock = state.page_cache.lock(key).await;
    // Another request may have done it while this one waited.
    if read_cached(dir, wanted).await.is_some() {
        return Ok(());
    }
    let limit = state.page_cache.limit();
    // Found to be too large before (it lied about its size): do not decode it all again.
    if let Ok(text) = tokio::fs::read_to_string(dir.join("refused")).await
        && text
            .parse::<u64>()
            .is_ok_and(|refused_at| limit <= refused_at)
    {
        return Err(comic_too_large(limit));
    }
    let slot = tokio::time::timeout(
        state.page_cache.extract_wait,
        Arc::clone(&state.page_cache.extraction).acquire_owned(),
    )
    .await
    .map_err(|_| ApiError::busy(EXTRACT_RETRY_AFTER))?
    .map_err(ApiError::internal)?;
    let opened = open_archive(root, relative).await?;
    let dir = dir.to_path_buf();
    let extraction = blocking(move || {
        // Held until the decoder is done, even if the client has gone meanwhile.
        let _held = (lock, slot);
        extract_into(opened, &dir, limit)
    })
    .await?;
    match extraction {
        Extraction::Done => {
            maybe_evict(state);
            Ok(())
        }
        Extraction::TooLarge => Err(comic_too_large(limit)),
    }
}

/// The blocking part of [`extract_solid`]. Leaves a complete folder, or no pages.
fn extract_into(file: std::fs::File, dir: &Path, limit: u64) -> Result<Extraction, String> {
    let mut archive = ComicArchive::open(file)?.ok_or("not a zip, tar, 7z or RAR file")?;
    let declared = archive
        .pages()
        .iter()
        .fold(0u64, |sum, p| sum.saturating_add(p.size));
    if declared > limit {
        return Ok(Extraction::TooLarge);
    }
    if let Some(root) = dir.parent() {
        make_room(root, limit - declared, dir);
    }
    // A previous extraction that was cut short may have left pages: start from clean.
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make the page cache: {e}"))?;
    let names: String = archive
        .pages()
        .iter()
        .map(|p| format!("{}\n", p.name.replace(['\n', '\r'], " ")))
        .collect();
    let written = archive
        .extract_pages(limit, &|i| dir.join(format!("p{i:05}")))
        .and_then(|()| {
            db::covers::write_atomic(&dir.join("names"), names.as_bytes(), Flush::Later)
                .and_then(|()| db::covers::write_atomic(&dir.join("done"), b"", Flush::Later))
                .map_err(|e| ExtractError::Failed(format!("cannot write the page cache: {e}")))
        });
    match written {
        Ok(()) => {
            touch(dir);
            Ok(Extraction::Done)
        }
        Err(error) => {
            let _ = std::fs::remove_dir_all(dir);
            match error {
                ExtractError::TooLarge => {
                    if std::fs::create_dir_all(dir).is_ok() {
                        let _ = std::fs::write(dir.join("refused"), limit.to_string());
                    }
                    Ok(Extraction::TooLarge)
                }
                ExtractError::Failed(why) => Err(why),
            }
        }
    }
}

/// The OPDS-PSE entry point: the pages by *file* id (what the catalogue links to).
pub(crate) async fn serve_file_page(
    state: &AppState,
    access: &db::access::Access,
    file_id: i64,
    index: u32,
    query: &PageQuery,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let width = query.width()?;
    crate::access::require_file(state, access, file_id).await?;
    let file = items::get_file(&state.db, file_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such file."))?;
    if file.missing_since.is_some() {
        return Err(file_missing());
    }
    let item = items::get(&state.db, file.item_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such item."))?;
    if item.kind != ItemKind::Comic {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_a_comic",
            "This file is not a comic: it has no pages.",
        ));
    }
    serve_page(state, &file, index, width, headers).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_are_validated() {
        let q = |width, max_width| PageQuery { width, max_width };
        assert_eq!(q(None, None).width().unwrap(), None);
        assert_eq!(q(Some(0), None).width().unwrap(), None);
        assert_eq!(q(Some(300), None).width().unwrap(), Some(300));
        assert_eq!(q(None, Some(500)).width().unwrap(), Some(500));
        assert_eq!(q(Some(300), Some(500)).width().unwrap(), Some(300));
        assert!(q(Some(5000), None).width().is_err());
    }

    #[test]
    fn the_cache_evicts_the_least_recently_used_folders_but_not_fresh_ones() {
        let root = tempfile::tempdir().unwrap();
        let make = |name: &str, bytes: usize, age_secs: u64| {
            let dir = root.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("p00000"), vec![0u8; bytes]).unwrap();
            std::fs::write(dir.join(".used"), b"").unwrap();
            let used = std::fs::File::options()
                .write(true)
                .open(dir.join(".used"))
                .unwrap();
            used.set_modified(std::time::SystemTime::now() - Duration::from_secs(age_secs))
                .unwrap();
        };
        make("old", 400, 10_000);
        make("older", 400, 20_000);
        make("recent", 400, 3_000);
        make("fresh", 400, 1);
        evict(root.path(), 10_000);
        assert_eq!(
            std::fs::read_dir(root.path()).unwrap().count(),
            4,
            "under the limit"
        );
        evict(root.path(), 1_000);
        let left: std::collections::BTreeSet<String> = std::fs::read_dir(root.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        // Down to 800 bytes: the two oldest go, the fresh one is never touched.
        assert_eq!(
            left,
            ["fresh", "recent"].into_iter().map(String::from).collect()
        );
    }

    fn fill(root: &Path, name: &str, bytes: usize, age_secs: u64) -> PathBuf {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("p00000"), vec![0u8; bytes]).unwrap();
        std::fs::write(dir.join(".used"), b"").unwrap();
        std::fs::File::options()
            .write(true)
            .open(dir.join(".used"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(age_secs))
            .unwrap();
        dir
    }

    #[test]
    fn the_use_of_a_folder_is_noted_now_and_then() {
        let root = tempfile::tempdir().unwrap();
        let noted = |dir: &Path| {
            std::fs::metadata(dir.join(".used"))
                .unwrap()
                .modified()
                .unwrap()
        };
        let recent = fill(root.path(), "recent", 10, 5);
        let before = noted(&recent);
        touch(&recent);
        assert_eq!(noted(&recent), before, "5 seconds ago is good enough");

        let earlier = fill(root.path(), "earlier", 10, 30);
        let before = noted(&earlier);
        touch(&earlier);
        assert!(noted(&earlier) > before);

        let new = root.path().join("new");
        std::fs::create_dir(&new).unwrap();
        touch(&new);
        noted(&new);
        assert!(
            TOUCH_EVERY * 2 < EVICT_GRACE,
            "a folder in use is never evicted"
        );
    }

    #[test]
    fn room_is_made_oldest_first_even_among_recent_folders() {
        let root = tempfile::tempdir().unwrap();
        let old = fill(root.path(), "old", 400, 10_000);
        let recent = fill(root.path(), "recent", 400, 5);
        let fresh = fill(root.path(), "fresh", 400, 1);
        let target = fill(root.path(), "target", 4000, 20_000);
        make_room(root.path(), 800, &target);
        assert!(!old.exists() && recent.exists() && fresh.exists() && target.exists());
        make_room(root.path(), 100, &target);
        assert!(!recent.exists() && !fresh.exists() && target.exists());
    }

    #[tokio::test]
    async fn a_second_extraction_waits_for_the_first_and_then_gets_503() {
        let config = tempfile::tempdir().unwrap();
        let mut state =
            AppState::new(db::Db::open_in_memory().await.unwrap()).with_config_dir(config.path());
        Arc::get_mut(&mut state.page_cache).unwrap().extract_wait = Duration::from_millis(50);
        let busy = Arc::clone(&state.page_cache.extraction)
            .try_acquire_owned()
            .unwrap();
        let dir = cache_root(&state).join("1-abc");
        let error = extract_solid(&state, config.path(), "x.cbr", "1-abc", &dir, 0)
            .await
            .unwrap_err();
        assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(error.code(), "server_busy");
        assert_eq!(error.into_response().headers()[header::RETRY_AFTER], "10");
        // Once the other one is done, it goes ahead (here: to a file that is not there).
        drop(busy);
        let error = extract_solid(&state, config.path(), "x.cbr", "1-abc", &dir, 0)
            .await
            .unwrap_err();
        assert_eq!(error.code(), "file_missing");
    }

    #[test]
    fn etags_match_weakly() {
        assert!(none_match("\"a\", \"b\"", "\"b\""));
        assert!(none_match("W/\"a\"", "\"a\""));
        assert!(none_match("*", "\"a\""));
        assert!(!none_match("\"a\"", "\"b\""));
    }
}
