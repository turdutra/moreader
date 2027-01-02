//! The pages of a comic (ADR 0012): `GET /api/v1/items/{id}/pages` lists them and
//! `GET /api/v1/items/{id}/pages/{index}[?width=]` sends one image, so the browser fetches one
//! page at a time and never the whole archive. The OPDS Page Streaming links
//! (`/opds/files/{id}/pages/{n}`, see [`crate::opds`]) use the same code.
//!
//! Where the pages come from, by the kind of file the comic is:
//!
//! - an **archive** is opened once. What its directory says (the pages, and where each one is) is
//!   kept in `<config>/cache/pages/<file id>-<fingerprint>/index`, and is true for as long as the
//!   file has the size, time and inode it had ([`Index`], ADR 0037).
//! - **zip and tar** archives are random access: the one entry is read straight out of the file,
//!   from the place the index gives.
//! - **7z and RAR** archives are usually solid (one compressed stream), so reading page 40 means
//!   decoding pages 0 to 39. The first request decodes the whole archive once into the same folder,
//!   each page written under a temporary name and renamed, and every later request reads the cached
//!   file. Concurrent first requests share one extraction, and each is answered as soon as *its*
//!   page is written. Only one archive at a time is extracted on the whole server (others wait,
//!   then get 503), and never more bytes than the cache may hold.
//! - a **folder of images** is just listed and read, file by file.
//!
//! Memory (ADR 0018): a page that is on disk is streamed; one that has to be in memory (out of a
//! zip or tar, or to be scaled) is at most 32 MiB, only a few are held at once, scaling decodes
//! straight from those bytes within [`crate::resize::BUDGET_BYTES`], and nothing is copied. Who
//! waits for whom is decided in [`crate::decoding`]: pages to read before thumbnails.
//!
//! Every file is opened with [`open_in_root`]/[`resolve_dir_in_root`], so a path or symlink that
//! leaves the library folder is refused. Pages made for a `width` (JPEG, at most that many pixels
//! wide, never enlarged; also a page that is not wider, if that makes it much smaller) are cached
//! next to the extracted pages. The cache is bounded: when it grows past its limit the folders used
//! least recently are deleted (the files are re-made on demand). `width` and `maxWidth` (the
//! OPDS-PSE name) mean the same.
//!
//! A page is `private`, revalidated by its `ETag`, which is made of the file's fingerprint, so a
//! replaced archive never serves a stale page.

use std::collections::{HashMap, HashSet};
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
use domain::repeated::{Content, is_noted};
use scanner::archive::{ArchiveFormat, ComicArchive, ExtractError, Page, image_mime, read_place};
use scanner::comic::folder_page_names;
use scanner::limits::MAX_PAGE_BYTES;
use scanner::model::FileStat;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use utoipa::{IntoParams, ToSchema};

use crate::decoding::Turn;
use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::resize::{self, Fitted};
use crate::serve::{ResolveError, open_in_root, resolve_dir_in_root, whole_file};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

/// The widest a resized page can be asked for (4K).
const MAX_WIDTH: u32 = 4096;
/// Up to this many pixels wide a page is a thumbnail: pages to read are made first.
const THUMBNAIL_WIDTH: u32 = 400;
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
    /// One lock for each thing that is being made (an index, a page of some width), so that two
    /// requests for the same one do not both make it.
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// For each solid archive that is being extracted, by cache folder: the pages written so far.
    extractions: Mutex<HashMap<String, watch::Receiver<Written>>>,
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
            extractions: Mutex::new(HashMap::new()),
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

    /// Take the extraction of the archive with cache folder `key`, or follow the one that runs.
    fn extraction_of(&self, key: &str) -> Extracting {
        let mut running = self.extractions.lock().unwrap_or_else(|e| e.into_inner());
        // Those that ended (whoever wrote the pages is gone) are forgotten.
        running.retain(|_, written| written.has_changed().is_ok());
        if let Some(written) = running.get(key) {
            return Extracting::Theirs(written.clone());
        }
        let (tell, written) = watch::channel(Written::new());
        running.insert(key.to_owned(), written);
        Extracting::Mine(tell)
    }

    /// Wait for the lock of one thing to make.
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

/// The pages of an extraction that are written.
type Written = HashSet<usize>;

/// Who extracts an archive.
enum Extracting {
    /// This request: it tells the others which pages are there. Dropped, the extraction is over.
    Mine(watch::Sender<Written>),
    Theirs(watch::Receiver<Written>),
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
    /// The readers skip this page: a person hid it (ADR 0039 slice 13). It keeps its number and
    /// can still be fetched. Absent (also from older servers): false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    pub hidden: bool,
}

/// The pages of a comic in reading order.
#[derive(Debug, Serialize, ToSchema)]
pub struct PagesResponse {
    pub count: u32,
    pub pages: Vec<PageInfo>,
    /// `hidden_pages_revision` of `GET /api/v1/me/changes` when this list was made: a client that
    /// keeps the list asks again when that number is another. Absent from older servers, which
    /// cannot hide pages.
    #[schema(required = false)]
    pub hidden_revision: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// Send the page scaled down to at most this many pixels wide (JPEG, 1 to 4096). A page that is
    /// not wider is sent as the original image, unless that has more than 1 MB and a JPEG of the
    /// same size is much smaller. Without `width`, or when the page is too large to scale within
    /// the server's memory budget (about 24 megapixels), it is always the original.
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
pub(crate) async fn comic_file(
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

/// The file or folder of a comic, open for one request.
enum Source {
    Archive(std::fs::File),
    Folder {
        root: PathBuf,
        relative: String,
        dir: PathBuf,
    },
}

async fn source_of(state: &AppState, file: &ItemFile) -> Result<Source, ApiError> {
    let library = libraries::get(&state.db, file.library_id)
        .await?
        .ok_or_else(|| ApiError::internal("a file belongs to a library that does not exist"))?;
    let root = PathBuf::from(&library.root);
    match open_in_root(&root, &file.path).await {
        Ok(archive) => Ok(Source::Archive(archive.into_std().await)),
        Err(ResolveError::Missing) => match resolve_dir_in_root(&root, &file.path).await {
            Ok(dir) => Ok(Source::Folder {
                root,
                relative: file.path.clone(),
                dir,
            }),
            Err(ResolveError::Missing) => Err(file_missing()),
            Err(e) => Err(e.into()),
        },
        Err(e) => Err(e.into()),
    }
}

/// What is kept of an archive between requests: its pages and where they are, so that neither the
/// list nor a page needs its directory again (in a tar or RAR that is a header in front of every
/// page, all over the file).
///
/// It is made when the comic is opened for the first time and lies in the folder of the file's
/// fingerprint. It holds for the very file it was made from: one that was replaced since, also
/// before a scan noticed, has another [`FileStat`] and gets a new index.
#[derive(Debug, Serialize, Deserialize)]
struct Index {
    /// [`INDEX_VERSION`] of the server that wrote it.
    version: u32,
    stat: FileStat,
    format: ArchiveFormat,
    pages: Vec<Page>,
}

/// Raised when the index, or what is found in an archive, changes.
const INDEX_VERSION: u32 = 2;
const INDEX: &str = "index";

impl Index {
    /// The index in `dir`, if there is one for this very file. One that cannot be read (cut short
    /// by a power cut) is not there.
    fn read(dir: &Path, stat: FileStat) -> Option<Self> {
        let index: Self = serde_json::from_slice(&std::fs::read(dir.join(INDEX)).ok()?).ok()?;
        // Version 2 added the checksums; a tar has none, so its old index still says all.
        let current = index.version == INDEX_VERSION
            || index.version == 1 && index.format == ArchiveFormat::Tar;
        (current && index.stat == stat).then_some(index)
    }

    /// Open the archive and keep what it says in `dir`. A cache that cannot be written (a full
    /// disk) only means that it is opened again next time.
    fn make(archive: &ComicArchive, stat: FileStat, dir: &Path) -> Self {
        let index = Self {
            version: INDEX_VERSION,
            stat,
            format: archive.format(),
            pages: archive.pages().to_vec(),
        };
        if dir.join(INDEX).exists() {
            // Of the file that was here before, like the pages that were made from it.
            let _ = std::fs::remove_dir_all(dir);
        }
        let kept = serde_json::to_vec(&index)
            .map_err(std::io::Error::other)
            .and_then(|json| db::covers::write_atomic(&dir.join(INDEX), &json, Flush::Later));
        match kept {
            Ok(()) => touch(dir),
            Err(error) => tracing::debug!(%error, "cannot keep the index of a comic"),
        }
        index
    }
}

fn open_comic(archive: std::fs::File) -> Result<ComicArchive, String> {
    Ok(ComicArchive::open(archive)?.ok_or("not a zip, tar, 7z or RAR file")?)
}

fn stat_of(archive: &std::fs::File) -> Result<FileStat, String> {
    let meta = archive.metadata().map_err(|e| e.to_string())?;
    Ok(FileStat::of(&meta))
}

/// The index of `archive`: the kept one, or made now. The archive comes back, to read a page of.
async fn index_of(
    state: &AppState,
    archive: std::fs::File,
    key: &str,
) -> Result<(std::fs::File, Index), ApiError> {
    let dir = cache_root(state).join(key);
    let folder = dir.clone();
    let (archive, stat, kept) = blocking(move || {
        let stat = stat_of(&archive)?;
        Ok((archive, stat, Index::read(&folder, stat)))
    })
    .await?;
    if let Some(index) = kept {
        return Ok((archive, index));
    }
    let made = state.page_cache.lock(&format!("{key}/{INDEX}")).await;
    blocking(move || {
        let _made = made;
        // Somebody else may have made it meanwhile.
        if let Some(index) = Index::read(&dir, stat) {
            return Ok((archive, index));
        }
        let opened = open_comic(archive.try_clone().map_err(|e| e.to_string())?)?;
        Ok((archive, Index::make(&opened, stat, &dir)))
    })
    .await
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

/// The name and the content (if the archive has a checksum for it) of every page.
async fn named_pages(
    state: &AppState,
    file: &ItemFile,
) -> Result<Vec<(String, Option<Content>)>, ApiError> {
    Ok(match source_of(state, file).await? {
        Source::Archive(archive) => {
            let (_, index) = index_of(state, archive, &cache_key(file)).await?;
            index
                .pages
                .into_iter()
                .map(|page| {
                    let content = content_of(&page);
                    (page.name, content)
                })
                .collect()
        }
        Source::Folder { dir, .. } => folder_pages(dir)
            .await?
            .into_iter()
            .map(|name| (name, None))
            .collect(),
    })
}

fn content_of(page: &Page) -> Option<Content> {
    page.crc32.map(|crc32| Content {
        crc32,
        size: page.size,
    })
}

/// The content of every page of the comic in `file`, in order.
pub(crate) async fn page_contents(
    state: &AppState,
    file: &ItemFile,
) -> Result<Vec<Option<Content>>, ApiError> {
    let pages = named_pages(state, file).await?;
    Ok(pages.into_iter().map(|(_, content)| content).collect())
}

/// The pages of `contents` that are noted for suggestions.
pub(crate) fn noted(
    contents: impl ExactSizeIterator<Item = Option<Content>>,
) -> Vec<(u32, Content)> {
    let count = u32::try_from(contents.len()).unwrap_or(u32::MAX);
    contents
        .zip(0u32..)
        .filter(|&(_, index)| is_noted(index, count))
        .filter_map(|(content, index)| Some((index, content?)))
        .collect()
}

async fn list_pages(state: &AppState, file: &ItemFile) -> Result<PagesResponse, ApiError> {
    let pages = named_pages(state, file).await?;
    // Noted here as well as by the background pass, which has not reached every comic yet.
    if !db::repeated::is_read(&state.db, file.item_id, &file.fingerprint).await? {
        let marks = noted(pages.iter().map(|(_, content)| *content));
        db::repeated::store(&state.db, file.item_id, &file.fingerprint, &marks).await?;
    }
    // Before what is hidden: a change in between is then asked for once more, never missed.
    let hidden_revision = db::repeated::revision(&state.db).await?;
    let hidden = db::repeated::hidden_in(&state.db, file.item_id, &file.fingerprint).await?;
    let count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    let mut pages: Vec<PageInfo> = pages
        .into_iter()
        .zip(0u32..)
        .map(|((name, content), index)| PageInfo {
            index,
            name,
            width: None,
            height: None,
            hidden: hidden.is(index, content),
        })
        .collect();
    // Never everything.
    if pages.iter().all(|p| p.hidden) {
        pages.iter_mut().for_each(|p| p.hidden = false);
    }
    Ok(PagesResponse {
        count,
        pages,
        hidden_revision,
    })
}

async fn folder_pages(dir: PathBuf) -> Result<Vec<String>, ApiError> {
    blocking(move || folder_page_names(&dir).map_err(|e| e.to_string())).await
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
        (status = 200, description = "The image: the original (`image/jpeg`, `image/png`, `image/webp`, `image/avif` or `image/gif`), or a JPEG made for `width`",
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

pub(crate) fn no_such_page(index: u32) -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "no_such_page",
        format!("This comic has no page {index}."),
    )
}

/// The `ETag` of a page: the file's identity, the page, the width, and whether it is the original
/// or a JPEG made for that width: for one URL that can change, with the version of the server.
fn etag(file: &ItemFile, index: u32, width: Option<u32>, made: bool) -> String {
    let hash = sha256_hex(file.fingerprint.as_bytes());
    let made = if made { "-made" } else { "" };
    format!("\"{}-{index}-{}{made}\"", &hash[..16], width.unwrap_or(0))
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
    let known = |tag: &str| {
        headers
            .get(header::IF_NONE_MATCH)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| none_match(v, tag))
    };
    let original_tag = etag(file, index, width, false);
    let made_tag = etag(file, index, width, true);
    // Whichever of the two the client has, it is this page.
    if width.is_some() && known(&made_tag) {
        return Ok(not_modified(&made_tag));
    }
    if known(&original_tag) {
        return Ok(not_modified(&original_tag));
    }

    let key = cache_key(file);
    let dir = cache_root(state).join(&key);
    let Some(w) = width else {
        let mut turn = Some(state.decoding.turn(true).await);
        let original = original_page(state, file, &key, &dir, index, &mut turn).await?;
        return original.response(&original_tag).await;
    };
    // The copy made earlier.
    let name = format!("w{w}-{index:05}.jpg");
    let copy = dir.join(&name);
    let cached = async || {
        let (cached, length) = open_cached(&copy).await?;
        touch_later(dir.clone());
        Some(file_response(cached, length, "image/jpeg", &made_tag).await)
    };
    if let Some(response) = cached().await {
        return response;
    }

    // Two requests for the same copy (a reader that preloads the page it then shows): one makes it.
    // This comes before the turn: whoever makes the copy may give its turn back and ask for it again
    // ([`original_page`]), which must not depend on those that wait for the copy.
    let making = state.page_cache.lock(&format!("{key}/{name}")).await;
    if let Some(response) = cached().await {
        return response;
    }
    // Somebody waits for a page to read; a thumbnail lets those go first, before it takes room for
    // a page in memory.
    let is_page = w > THUMBNAIL_WIDTH;
    let mut turn = Some(state.decoding.turn(is_page).await);

    let original = original_page(state, file, &key, &dir, index, &mut turn).await?;
    let mime = original.mime();
    // Tried before: a JPEG was not much smaller.
    let not_worth = dir.join(format!("w{w}-{index:05}.original"));
    if mime == "image/gif"
        || mime == "image/avif"
        || tokio::fs::try_exists(&not_worth).await.unwrap_or(false)
    {
        return original.response(&original_tag).await;
    }
    let turn = match turn {
        Some(turn) => turn,
        None => state.decoding.turn(is_page).await,
    };
    // Scaling needs the bytes in memory.
    let (bytes, slot) = match original.data {
        PageData::Memory(bytes, permit) => (bytes, permit),
        PageData::Disk(file, length) => {
            let permit = state.page_cache.read_slot().await?;
            (read_page_file(file, length).await?, permit)
        }
    };
    let job = state.decoding.job().await;
    let page = bytes.clone(); // a handle to the same bytes, not a copy
    let made = tokio::task::spawn_blocking(move || {
        // Held until the decoder is done, even if the client has gone meanwhile.
        let _held = (slot, job, turn, making);
        let made = scanner::util::catch_panic("image decoder", || resize::fit(&page, w))?;
        // The copy, or the note that there is none, is there before anybody else looks for it.
        let kept = match &made {
            Fitted::Jpeg(jpeg) => db::covers::write_atomic(&copy, jpeg, Flush::Later),
            Fitted::NotSmaller => {
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&not_worth, b""))
            }
            Fitted::NotWider | Fitted::TooLarge => return Ok(made),
        };
        match kept {
            Ok(()) => touch(&dir),
            Err(error) => tracing::debug!(%error, "cannot keep a page that was made"),
        }
        Ok::<_, String>(made)
    })
    .await
    .map_err(ApiError::internal)?;
    match made {
        Ok(Fitted::Jpeg(jpeg)) => {
            maybe_evict(state);
            return Ok(bytes_response(jpeg.into(), "image/jpeg", &made_tag));
        }
        // The original will do.
        Ok(Fitted::NotWider | Fitted::NotSmaller) => {}
        Ok(Fitted::TooLarge) => {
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
    Ok(bytes_response(bytes, mime, &original_tag))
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

/// A page that is a file: streamed, so it costs no memory (but for a thumbnail, which is read and
/// sent in one piece).
async fn file_response(
    file: tokio::fs::File,
    length: u64,
    mime: &str,
    etag: &str,
) -> Result<Response, ApiError> {
    let body = whole_file(file, length).await.map_err(ApiError::internal)?;
    Ok(image_response(body, length, mime, etag))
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

impl Original {
    fn mime(&self) -> &'static str {
        image_mime(&self.name).unwrap_or("application/octet-stream")
    }

    async fn response(self, etag: &str) -> Result<Response, ApiError> {
        let mime = self.mime();
        match self.data {
            PageData::Memory(bytes, _slot) => Ok(bytes_response(bytes, mime, etag)),
            PageData::Disk(file, length) => file_response(file, length, mime, etag).await,
        }
    }
}

/// Page `index` of the comic in `file`, and its name. If the whole archive has to be extracted first
/// the `turn` is given back: that takes long, and it does not decode images.
async fn original_page(
    state: &AppState,
    file: &ItemFile,
    key: &str,
    dir: &Path,
    index: u32,
    turn: &mut Option<Turn>,
) -> Result<Original, ApiError> {
    let i = index as usize;
    let archive = match source_of(state, file).await? {
        Source::Archive(archive) => archive,
        Source::Folder {
            root,
            relative,
            dir,
        } => {
            let mut names = folder_pages(dir).await?;
            if i >= names.len() {
                return Err(no_such_page(index));
            }
            let name = names.swap_remove(i);
            let opened = open_in_root(&root, &format!("{relative}/{name}")).await?;
            let length = opened.metadata().await.map_err(ApiError::internal)?.len();
            if length > MAX_PAGE_BYTES {
                return Err(page_too_large());
            }
            return Ok(Original {
                name,
                data: PageData::Disk(opened, length),
            });
        }
    };
    let (archive, mut known) = index_of(state, archive, key).await?;
    if i >= known.pages.len() {
        return Err(no_such_page(index));
    }
    let page = known.pages.swap_remove(i);
    if !known.format.random_access() {
        *turn = None;
        return extracted_page(state, archive, key, dir, i, page.name).await;
    }
    let slot = state.page_cache.read_slot().await?;
    blocking(move || {
        let bytes = match &page.place {
            Some(place) => read_place(&archive, place)?,
            // A zip entry compressed in some rare way.
            None => open_comic(archive)?.read_page(i)?,
        };
        Ok(Original {
            name: page.name,
            data: PageData::Memory(bytes.into(), slot),
        })
    })
    .await
}

/// The file of page `i` in the cache folder of an extracted archive.
fn extracted_path(dir: &Path, i: usize) -> PathBuf {
    dir.join(format!("p{i:05}"))
}

/// Page `i` from a complete extraction in `dir` (it has `done`).
async fn read_cached(dir: &Path, i: usize) -> Option<PageData> {
    tokio::fs::metadata(dir.join("done")).await.ok()?;
    let (file, length) = open_cached(&extracted_path(dir, i)).await?;
    touch_later(dir.to_path_buf());
    Some(PageData::Disk(file, length))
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

/// Page `i`, named `name`, of an archive that is decoded as a whole into the cache folder `dir`,
/// once. The page is there as soon as it is written: whoever opens a comic does not wait for the
/// last page to see the first.
///
/// One archive at a time on the whole server: a decoder holds up to 256 MiB of dictionary. It
/// writes no more than the cache may hold, after making room for it.
async fn extracted_page(
    state: &AppState,
    archive: std::fs::File,
    key: &str,
    dir: &Path,
    i: usize,
    name: String,
) -> Result<Original, ApiError> {
    let limit = state.page_cache.limit();
    let mut again = false;
    loop {
        if let Some(data) = read_cached(dir, i).await {
            return Ok(Original { name, data });
        }
        // Found to be too large before (it lied about its size): do not decode it all again.
        if let Ok(text) = tokio::fs::read_to_string(dir.join("refused")).await
            && text
                .parse::<u64>()
                .is_ok_and(|refused_at| limit <= refused_at)
        {
            return Err(comic_too_large(limit));
        }
        let (mut written, job) = match state.page_cache.extraction_of(key) {
            Extracting::Theirs(written) => (written, None),
            Extracting::Mine(tell) => {
                let slot = tokio::time::timeout(
                    state.page_cache.extract_wait,
                    Arc::clone(&state.page_cache.extraction).acquire_owned(),
                )
                .await
                .map_err(|_| ApiError::busy(EXTRACT_RETRY_AFTER))?
                .map_err(ApiError::internal)?;
                // Another extraction may have ended between the look into the cache and this turn.
                // To make it again would take the pages away from those that are about to read them.
                if let Some(data) = read_cached(dir, i).await {
                    return Ok(Original { name, data });
                }
                let written = tell.subscribe();
                let (archive, dir) = (archive.try_clone(), dir.to_path_buf());
                let state = state.clone();
                // On its own: it goes on when this request has its page, or is dropped.
                let job = tokio::spawn(async move {
                    let extraction = blocking(move || {
                        let _held = slot;
                        extract_into(archive.map_err(|e| e.to_string())?, &dir, limit, &tell)
                    })
                    .await;
                    maybe_evict(&state);
                    extraction
                });
                (written, Some(job))
            }
        };
        // An error: the extraction is over, and the page was not among those it wrote.
        let there = written.wait_for(|pages| pages.contains(&i)).await.is_ok();
        if there && let Some((file, length)) = open_cached(&extracted_path(dir, i)).await {
            let data = PageData::Disk(file, length);
            return Ok(Original { name, data });
        }
        let Some(job) = job else {
            // When it has ended, well or not, look again, and if need be do it here.
            let _ = written.wait_for(|_| false).await;
            continue;
        };
        return match job.await.map_err(ApiError::internal)?? {
            Extraction::Done => match read_cached(dir, i).await {
                Some(data) => Ok(Original { name, data }),
                // Gone already, to make room for another comic: once more.
                None if !std::mem::replace(&mut again, true) => continue,
                None => Err(no_such_page(u32::try_from(i).unwrap_or(u32::MAX))),
            },
            Extraction::TooLarge => Err(comic_too_large(limit)),
        };
    }
}

/// Remove what an extraction leaves in the cache folder; the index and the pages made for a width
/// stay.
fn clear_extraction(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('p') || ["done", "names", "refused"].contains(&name.as_ref()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The blocking part of [`extracted_page`]: tells `tell` each page it has written. Leaves a complete
/// extraction in the folder, or no pages.
fn extract_into(
    file: std::fs::File,
    dir: &Path,
    limit: u64,
    tell: &watch::Sender<Written>,
) -> Result<Extraction, String> {
    let mut archive = open_comic(file)?;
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
    clear_extraction(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make the page cache: {e}"))?;
    let written = archive
        .extract_pages(limit, &|i| extracted_path(dir, i), &|i| {
            tell.send_modify(|pages| {
                pages.insert(i);
            });
        })
        .and_then(|()| {
            db::covers::write_atomic(&dir.join("done"), b"", Flush::Later)
                .map_err(|e| ExtractError::Failed(format!("cannot write the page cache: {e}")))
        });
    match written {
        Ok(()) => {
            touch(dir);
            Ok(Extraction::Done)
        }
        Err(error) => {
            clear_extraction(dir);
            match error {
                ExtractError::TooLarge => {
                    let _ = std::fs::write(dir.join("refused"), limit.to_string());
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

    async fn state_with_config(config: &Path) -> AppState {
        AppState::new(db::Db::open_in_memory().await.unwrap()).with_config_dir(config)
    }

    /// A 7z of three pages of 1000 bytes, and what [`extracted_page`] needs to serve them.
    fn solid(config: &Path) -> (PathBuf, PathBuf) {
        let path = config.join("x.cb7");
        let pages = [1u8, 2, 3].map(|n| vec![n; 1000]);
        scanner::testutil::write_7z(
            &path,
            &[
                ("1.png", &pages[0]),
                ("2.png", &pages[1]),
                ("3.png", &pages[2]),
            ],
        );
        (path, config.join("cache/pages/1-abc"))
    }

    async fn extracted(state: &AppState, path: &Path, i: usize) -> Result<Vec<u8>, ApiError> {
        let file = std::fs::File::open(path).unwrap();
        let dir = cache_root(state).join("1-abc");
        let page = extracted_page(state, file, "1-abc", &dir, i, "x.png".into()).await?;
        let PageData::Disk(file, length) = page.data else {
            panic!("not a file")
        };
        Ok(read_page_file(file, length).await?.to_vec())
    }

    #[tokio::test]
    async fn a_second_extraction_waits_for_the_first_and_then_gets_503() {
        let config = tempfile::tempdir().unwrap();
        let mut state = state_with_config(config.path()).await;
        Arc::get_mut(&mut state.page_cache).unwrap().extract_wait = Duration::from_millis(50);
        let busy = Arc::clone(&state.page_cache.extraction)
            .try_acquire_owned()
            .unwrap();
        let (path, dir) = solid(config.path());
        let error = extracted(&state, &path, 0).await.unwrap_err();
        assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(error.code(), "server_busy");
        assert_eq!(error.into_response().headers()[header::RETRY_AFTER], "10");
        // Once the other one is done, it goes ahead.
        drop(busy);
        assert_eq!(extracted(&state, &path, 2).await.unwrap(), [3; 1000]);
        // The rest is written also when nobody waits for it.
        while !dir.join("done").exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(extracted(&state, &path, 0).await.unwrap(), [1; 1000]);
    }

    #[tokio::test]
    async fn a_page_is_served_while_the_archive_is_still_being_extracted() {
        let config = tempfile::tempdir().unwrap();
        let state = state_with_config(config.path()).await;
        let (path, dir) = solid(config.path());
        // An extraction that has written one page, by hand.
        let Extracting::Mine(tell) = state.page_cache.extraction_of("1-abc") else {
            panic!("nobody else extracts it")
        };
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(extracted_path(&dir, 0), [9; 5]).unwrap();
        tell.send_modify(|pages| {
            pages.insert(0);
        });
        assert_eq!(extracted(&state, &path, 0).await.unwrap(), [9; 5]);
        // The next one is not there yet...
        let waiting = tokio::time::timeout(Duration::from_millis(50), extracted(&state, &path, 1));
        assert!(waiting.await.is_err());
        // ...and when that extraction breaks off, whoever still waits does it anew, from clean.
        let (page, ()) = tokio::join!(extracted(&state, &path, 1), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            drop(tell);
        });
        assert_eq!(page.unwrap(), [2; 1000]);
        assert_eq!(extracted(&state, &path, 0).await.unwrap(), [1; 1000]);
    }

    #[tokio::test]
    async fn what_was_extracted_while_waiting_for_the_turn_is_not_extracted_again() {
        let config = tempfile::tempdir().unwrap();
        let state = state_with_config(config.path()).await;
        let (path, dir) = solid(config.path());
        let busy = Arc::clone(&state.page_cache.extraction)
            .try_acquire_owned()
            .unwrap();
        // It found nothing in the cache and waits for its turn; then the pages are there.
        let (page, ()) = tokio::join!(extracted(&state, &path, 1), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            std::fs::create_dir_all(&dir).unwrap();
            for i in 0..3 {
                std::fs::write(extracted_path(&dir, i), [9; 5]).unwrap();
            }
            std::fs::write(dir.join("done"), b"").unwrap();
            drop(busy);
        });
        assert_eq!(page.unwrap(), [9; 5]);
        assert_eq!(std::fs::read(extracted_path(&dir, 0)).unwrap(), [9; 5]);
    }

    /// While somebody waits for an archive to be extracted, for pages and for thumbnails, the rest
    /// of the server makes its pictures.
    #[tokio::test]
    async fn waiting_for_an_extraction_holds_nobody_else_up() {
        let config = tempfile::tempdir().unwrap();
        let state = state_with_config(config.path()).await;
        let library = config.path().join("library");
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(900, 90)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        scanner::testutil::write_7z(&library.join("solid.cb7"), &[("1.png", &png)]);
        scanner::testutil::write_zip(&library.join("quick.cbz"), &[("1.png", &png)]);
        let library = libraries::create(&state.db, "L", library.to_str().unwrap(), None)
            .await
            .unwrap();
        let file = |id: i64, path: &str| ItemFile {
            id,
            item_id: id,
            library_id: library.id,
            path: path.to_owned(),
            fingerprint: path.to_owned(),
            size: 0,
            track_no: None,
            duration_s: None,
            missing_since: None,
            updated_at: 0,
        };
        let busy = Arc::clone(&state.page_cache.extraction)
            .try_acquire_owned()
            .unwrap();
        let waiting: Vec<_> = [100, 101, 102, 800, 801]
            .into_iter()
            .map(|width| {
                let (state, file) = (state.clone(), file(1, "solid.cb7"));
                tokio::spawn(async move {
                    serve_page(&state, &file, 0, Some(width), &HeaderMap::new()).await
                })
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(300)).await;
        // Each would wait two seconds for a page that is awaited, and for ever for its turn.
        let started = std::time::Instant::now();
        for width in [100, 101] {
            let quick = file(2, "quick.cbz");
            let r = serve_page(&state, &quick, 0, Some(width), &HeaderMap::new()).await;
            assert_eq!(r.unwrap().status(), StatusCode::OK);
        }
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(waiting.iter().all(|request| !request.is_finished()));
        drop(busy);
        for request in waiting {
            assert_eq!(request.await.unwrap().unwrap().status(), StatusCode::OK);
        }
    }

    #[test]
    fn an_index_holds_for_the_file_it_was_made_from() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.cbz");
        scanner::testutil::write_zip(&path, &[("1.png", b"one"), ("2.png", b"two")]);
        let file = std::fs::File::open(&path).unwrap();
        let stat = stat_of(&file).unwrap();
        let cache = dir.path().join("cache");
        assert!(Index::read(&cache, stat).is_none());
        let made = Index::make(&open_comic(file).unwrap(), stat, &cache);
        let read = Index::read(&cache, stat).unwrap();
        assert_eq!(
            (read.format, read.pages.len()),
            (ArchiveFormat::Zip, made.pages.len())
        );
        let file = std::fs::File::open(&path).unwrap();
        for (i, bytes) in [b"one", b"two"].into_iter().enumerate() {
            let place = read.pages[i].place.as_ref().unwrap();
            assert_eq!(read_place(&file, place).unwrap(), bytes);
        }
        // Another file: any of the three says so.
        for other in [
            FileStat {
                size: stat.size + 1,
                ..stat
            },
            FileStat {
                mtime_ns: stat.mtime_ns + 1,
                ..stat
            },
            FileStat {
                inode: stat.inode + 1,
                ..stat
            },
        ] {
            assert!(Index::read(&cache, other).is_none());
        }
        // Cut short, empty, or of another version.
        let text = std::fs::read_to_string(cache.join(INDEX)).unwrap();
        let version = format!("\"version\":{INDEX_VERSION}");
        for bad in [
            &text[..text.len() / 2],
            "",
            &text.replace(&version, "\"version\":0"),
        ] {
            std::fs::write(cache.join(INDEX), bad).unwrap();
            assert!(Index::read(&cache, stat).is_none());
        }
    }

    #[test]
    fn what_an_extraction_leaves_is_cleared_and_the_rest_stays() {
        let dir = tempfile::tempdir().unwrap();
        let names = [
            "p00000",
            "p00001.tmp",
            "done",
            "names",
            "refused",
            "index",
            ".used",
            "w200-00000.jpg",
        ];
        for name in names {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        clear_extraction(dir.path());
        let mut left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, [".used", "index", "w200-00000.jpg"]);
        clear_extraction(&dir.path().join("not there"));
    }

    #[test]
    fn etags_match_weakly() {
        assert!(none_match("\"a\", \"b\"", "\"b\""));
        assert!(none_match("W/\"a\"", "\"a\""));
        assert!(none_match("*", "\"a\""));
        assert!(!none_match("\"a\"", "\"b\""));
    }
}
