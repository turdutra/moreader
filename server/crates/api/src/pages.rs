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
//!   one extraction.
//! - a **folder of images** is just listed and read, file by file.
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
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::items::ItemFile;
use db::{ItemKind, items, libraries};
use image::{DynamicImage, ImageReader, Limits, RgbaImage, imageops::FilterType};
use scanner::archive::{ComicArchive, image_mime};
use scanner::comic::list_folder_images;
use scanner::limits::MAX_PAGE_BYTES;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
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
/// How often the size of the cache is checked.
const EVICT_EVERY_SECS: i64 = 30;
/// Default size limit of the page cache: 2 GiB.
pub const DEFAULT_CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The bounded cache of extracted and resized pages, and the locks that make a solid archive
/// extract once.
pub(crate) struct PageCache {
    limit: AtomicU64,
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    last_evict: AtomicI64,
}

impl PageCache {
    pub(crate) fn new() -> Self {
        Self {
            limit: AtomicU64::new(DEFAULT_CACHE_BYTES),
            locks: Mutex::new(HashMap::new()),
            last_evict: AtomicI64::new(0),
        }
    }

    pub(crate) fn set_limit(&self, bytes: u64) {
        self.limit.store(bytes, Ordering::Relaxed);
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

fn touch(dir: &Path) {
    let _ = std::fs::write(dir.join(".used"), b"");
}

/// Delete the least recently used cache folders until the cache fits its limit (with some room).
fn evict(root: &Path, limit: u64) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut dirs: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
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
        dirs.push((path, size, used));
    }
    let mut total: u64 = dirs.iter().map(|d| d.1).sum();
    if total <= limit {
        return;
    }
    dirs.sort_by_key(|d| d.2);
    let target = limit / 10 * 8;
    let now = std::time::SystemTime::now();
    for (path, size, used) in dirs {
        if total <= target {
            break;
        }
        if now.duration_since(used).is_ok_and(|age| age < EVICT_GRACE) {
            continue;
        }
        if std::fs::remove_dir_all(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// Check the cache size now and then (not on every request).
fn maybe_evict(state: &AppState) {
    let now = unix_now();
    let last = state.page_cache.last_evict.load(Ordering::Relaxed);
    if now - last < EVICT_EVERY_SECS
        || state
            .page_cache
            .last_evict
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    let root = cache_root(state);
    let limit = state.page_cache.limit.load(Ordering::Relaxed);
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
    /// or when the page is not wider, the original image is sent.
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
        (status = 422, description = "The archive cannot be read (`not_a_comic`)", body = ErrorBody),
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
    if let Some(w) = width {
        let cached = dir.join(format!("w{w}-{index:05}.jpg"));
        if let Ok(bytes) = tokio::fs::read(&cached).await {
            touch_later(dir.clone());
            return Ok(image_response(bytes, "image/jpeg", &etag));
        }
    }

    let (name, original) = original_page(state, file, &key, &dir, index).await?;
    let mime = image_mime(&name).unwrap_or("application/octet-stream");

    if let Some(w) = width
        && mime != "image/gif"
        && mime != "image/avif"
    {
        // At most a couple of decodes at once, like cover thumbnails.
        let _permit = state
            .thumbnail_gate
            .acquire()
            .await
            .map_err(ApiError::internal)?;
        let bytes = original.clone();
        let resized = tokio::task::spawn_blocking(move || {
            scanner::util::catch_panic("image decoder", || resize(&bytes, w))
        })
        .await
        .map_err(ApiError::internal)?;
        match resized {
            Ok(Some(jpeg)) => {
                let target = dir.join(format!("w{w}-{index:05}.jpg"));
                let to_write = jpeg.clone();
                let dir2 = dir.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    if std::fs::create_dir_all(&dir2).is_ok() {
                        let _ = db::covers::write_atomic(&target, &to_write);
                        touch(&dir2);
                    }
                })
                .await;
                maybe_evict(state);
                return Ok(image_response(jpeg, "image/jpeg", &etag));
            }
            // Not wider than asked, or not an image the decoder knows: the original will do.
            Ok(None) => {}
            Err(e) => {
                tracing::debug!(file_id = file.id, page = index, error = %e, "cannot resize a page");
            }
        }
    }
    Ok(image_response(original, mime, &etag))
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

fn image_response(bytes: Vec<u8>, mime: &str, etag: &str) -> Response {
    let mut response = (StatusCode::OK, bytes).into_response();
    let headers = response.headers_mut();
    if let Ok(v) = HeaderValue::from_str(mime) {
        headers.insert(header::CONTENT_TYPE, v);
    }
    set_cache_headers(headers, etag);
    response
}

/// The original bytes of page `index` and its name.
async fn original_page(
    state: &AppState,
    file: &ItemFile,
    key: &str,
    dir: &Path,
    index: u32,
) -> Result<(String, Vec<u8>), ApiError> {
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
            let bytes = blocking(move || {
                let mut out = Vec::new();
                opened
                    .take(MAX_PAGE_BYTES + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| e.to_string())?;
                if out.len() as u64 > MAX_PAGE_BYTES {
                    return Err("the image is too large".into());
                }
                Ok(out)
            })
            .await?;
            Ok((image.name.clone(), bytes))
        }
        Source::Archive { root, relative } => {
            // Cached pages of an archive that was extracted before.
            let done = dir.join("done");
            if tokio::fs::metadata(&done).await.is_ok()
                && let Some(page) = read_cached(dir, i).await
            {
                touch_later(dir.to_path_buf());
                return Ok(page);
            }
            let opened = open_archive(&root, &relative).await?;
            let outcome = blocking(move || {
                let mut archive =
                    ComicArchive::open(opened)?.ok_or("not a zip, tar, 7z or RAR file")?;
                let Some(page) = archive.pages().get(i) else {
                    return Ok(Outcome::NoSuchPage);
                };
                let name = page.name.clone();
                if archive.format().random_access() {
                    let bytes = archive.read_page(i)?;
                    Ok(Outcome::Page(name, bytes))
                } else {
                    Ok(Outcome::NeedsExtraction)
                }
            })
            .await?;
            match outcome {
                Outcome::Page(name, bytes) => Ok((name, bytes)),
                Outcome::NoSuchPage => Err(no_such_page(index)),
                Outcome::NeedsExtraction => {
                    extract_solid(state, &root, &relative, key, dir).await?;
                    read_cached(dir, i).await.ok_or_else(|| no_such_page(index))
                }
            }
        }
    }
}

enum Outcome {
    Page(String, Vec<u8>),
    NoSuchPage,
    NeedsExtraction,
}

/// Page `i` from the extraction in `dir`: the names are in `names`, the pages in `p00000`...
async fn read_cached(dir: &Path, i: usize) -> Option<(String, Vec<u8>)> {
    let names = tokio::fs::read_to_string(dir.join("names")).await.ok()?;
    let name = names.lines().nth(i)?.to_owned();
    let bytes = tokio::fs::read(dir.join(format!("p{i:05}"))).await.ok()?;
    Some((name, bytes))
}

/// Decode a solid archive once into the cache folder. The folder is complete when `done` exists.
async fn extract_solid(
    state: &AppState,
    root: &Path,
    relative: &str,
    key: &str,
    dir: &Path,
) -> Result<(), ApiError> {
    let _guard = state.page_cache.lock(key).await;
    // Another request may have done it while this one waited.
    if tokio::fs::metadata(dir.join("done")).await.is_ok() {
        return Ok(());
    }
    let opened = open_archive(root, relative).await?;
    let dir = dir.to_path_buf();
    blocking(move || {
        let mut archive = ComicArchive::open(opened)?.ok_or("not a zip, tar, 7z or RAR file")?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot make the page cache: {e}"))?;
        // A previous extraction that was cut short left some pages: start from clean.
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let names: String = archive
            .pages()
            .iter()
            .map(|p| format!("{}\n", p.name.replace(['\n', '\r'], " ")))
            .collect();
        archive.extract_pages(&|i| dir.join(format!("p{i:05}")))?;
        db::covers::write_atomic(&dir.join("names"), names.as_bytes())
            .map_err(|e| format!("cannot write the page cache: {e}"))?;
        db::covers::write_atomic(&dir.join("done"), b"")
            .map_err(|e| format!("cannot write the page cache: {e}"))?;
        touch(&dir);
        Ok(())
    })
    .await?;
    maybe_evict(state);
    Ok(())
}

/// Scale `bytes` (an image) to `width` pixels and encode it as a JPEG. `None` when the image is
/// not wider than that (the original is sent) or is not a format the decoder knows.
fn image_reader(bytes: &[u8]) -> Result<ImageReader<std::io::Cursor<&[u8]>>, String> {
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_000);
    limits.max_image_height = Some(32_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader)
}

fn resize(bytes: &[u8], width: u32) -> Result<Option<Vec<u8>>, String> {
    let (w, _) = image_reader(bytes)?
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if w <= width {
        return Ok(None);
    }
    let decoded = image_reader(bytes)?.decode().map_err(|e| e.to_string())?;
    let scaled = decoded.resize(width, u32::MAX, FilterType::Triangle);
    // JPEG has no transparency: put the image on white.
    let rgba = scaled.to_rgba8();
    let mut flat = RgbaImage::from_pixel(rgba.width(), rgba.height(), [255, 255, 255, 255].into());
    image::imageops::overlay(&mut flat, &rgba, 0, 0);
    let rgb = DynamicImage::ImageRgba8(flat).to_rgb8();
    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, RESIZE_QUALITY);
    DynamicImage::ImageRgb8(rgb)
        .write_with_encoder(encoder)
        .map_err(|e| e.to_string())?;
    Ok(Some(jpeg))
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

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        RgbaImage::from_pixel(w, h, [10, 20, 30, 255].into())
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn pages_are_scaled_down_never_up_and_junk_is_an_error() {
        let big = png(1200, 800);
        let jpeg = resize(&big, 300).unwrap().unwrap();
        let scaled = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((scaled.width(), scaled.height()), (300, 200));
        assert_eq!(
            resize(&big, 1200).unwrap(),
            None,
            "not wider than asked: unchanged"
        );
        assert_eq!(resize(&big, 4000).unwrap(), None, "never enlarged");
        assert!(resize(b"not an image", 100).is_err());
    }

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

    #[test]
    fn etags_match_weakly() {
        assert!(none_match("\"a\", \"b\"", "\"b\""));
        assert!(none_match("W/\"a\"", "\"a\""));
        assert!(none_match("*", "\"a\""));
        assert!(!none_match("\"a\"", "\"b\""));
    }
}
