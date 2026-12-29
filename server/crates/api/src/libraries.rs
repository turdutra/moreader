//! Libraries: the folders the scanner reads. Admin-only configuration and the scan request
//! (plus `GET /api/v1/libraries/summary`, the folder-less list any user may read).
//!
//! Libraries come from two places: `POST /api/v1/libraries` and the `MOREADER_LIBRARIES`
//! environment variable (see [`parse_library_specs`] and [`ensure_libraries`]). A root must be an
//! existing, readable directory, given as an absolute path; `.` is removed and `..` is refused.
//! It is stored *canonical* (symlinks resolved), so `/books2 -> /books` is the same library root
//! as `/books`. Two libraries cannot share a root or nest inside each other (the same book would
//! be found twice), and a root cannot be, contain or lie inside the config folder (it holds the
//! database, the session tokens and the covers).

use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::libraries::{self, DeleteOutcome, Library, LibraryUpdate};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
use crate::scan::ScanStatus;
use crate::session::{AdminUser, AuthUser};
use crate::state::AppState;

/// What a library folder mostly holds. Only a hint for the scanner (ADR 0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LibraryKind {
    Ebooks,
    Audiobooks,
    Mixed,
    Comics,
}

impl From<db::LibraryKind> for LibraryKind {
    fn from(k: db::LibraryKind) -> Self {
        match k {
            db::LibraryKind::Ebooks => Self::Ebooks,
            db::LibraryKind::Audiobooks => Self::Audiobooks,
            db::LibraryKind::Mixed => Self::Mixed,
            db::LibraryKind::Comics => Self::Comics,
        }
    }
}

impl From<LibraryKind> for db::LibraryKind {
    fn from(k: LibraryKind) -> Self {
        match k {
            LibraryKind::Ebooks => Self::Ebooks,
            LibraryKind::Audiobooks => Self::Audiobooks,
            LibraryKind::Mixed => Self::Mixed,
            LibraryKind::Comics => Self::Comics,
        }
    }
}

/// A library folder.
#[derive(Debug, Serialize, ToSchema)]
pub struct LibraryInfo {
    pub id: i64,
    pub name: String,
    /// Absolute path of the folder inside the server's container, e.g. `/books`.
    pub root: String,
    pub kind_hint: Option<LibraryKind>,
    /// Whether its books are looked up at the online metadata providers.
    pub metadata_lookups: bool,
    /// Whether admins may delete books here (ADR 0030): the server then moves and deletes files
    /// in the folder. False from older servers.
    #[schema(required = false)]
    pub allow_delete: bool,
    /// Items (books in one format) found in it, missing ones and those in the trash included. A
    /// library can be deleted only when this is 0.
    pub item_count: i64,
    /// Unix seconds.
    pub created_at: i64,
}

impl LibraryInfo {
    fn new(library: Library, item_count: i64) -> Self {
        Self {
            id: library.id,
            name: library.name,
            root: library.root,
            kind_hint: library.kind_hint.map(Into::into),
            metadata_lookups: library.metadata_lookups,
            allow_delete: library.allow_delete,
            item_count,
            created_at: library.created_at,
        }
    }
}

/// A library as any signed-in user may see it: no folder path (that is the admin's business).
#[derive(Debug, Serialize, ToSchema)]
pub struct LibrarySummary {
    pub id: i64,
    pub name: String,
    pub kind_hint: Option<LibraryKind>,
    /// Works that have an item in this library: the `total` of `GET /api/v1/works?library_id=...`.
    pub work_count: i64,
    /// You chose not to see this library (`PUT /api/v1/me/libraries`).
    pub hidden: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateLibraryRequest {
    /// 1 to 100 characters.
    pub name: String,
    /// Absolute path of an existing directory, as the server sees it.
    pub root: String,
    pub kind_hint: Option<LibraryKind>,
    /// Look its books up at the online metadata providers (default true). With false, their
    /// titles, authors and ISBNs are never sent anywhere.
    pub metadata_lookups: Option<bool>,
}

/// Fields that are left out stay as they are.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateLibraryRequest {
    pub name: Option<String>,
    /// The mount point moved: the books keep their (relative) paths and are found under the new
    /// folder. Same rules as when creating.
    pub root: Option<String>,
    /// The hint can be changed but not removed (use `mixed`).
    pub kind_hint: Option<LibraryKind>,
    /// Turn online metadata lookups for this library on or off.
    pub metadata_lookups: Option<bool>,
    /// Allow admins to delete books here. Turning it on is refused when the server cannot write
    /// to the folder. While it is off nothing in the folder is changed, its trash included.
    pub allow_delete: Option<bool>,
}

/// The answer to a scan request.
#[derive(Debug, Serialize, ToSchema)]
pub struct ScanAccepted {
    pub library_id: i64,
    /// Always `requested`: the scan runs in the background and this call does not wait for it.
    pub status: String,
}

const MAX_NAME_CHARS: usize = 100;

fn validate_name(raw: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(ApiError::bad_request(
            "invalid_name",
            format!(
                "A library name has 1 to {MAX_NAME_CHARS} characters and no control characters."
            ),
        ));
    }
    Ok(name.to_owned())
}

/// Check a library root and return it canonical: absolute, symlinks resolved, without `.`, empty
/// parts or a trailing slash. It must be an existing directory the server can list, and must not
/// be, contain or lie inside `config_dir`.
pub(crate) async fn normalize_root(raw: &str, config_dir: &Path) -> Result<String, ApiError> {
    use std::path::Component;
    let path = Path::new(raw.trim());
    let bad = |message: String| ApiError::bad_request("invalid_root", message);
    if !path.is_absolute() || raw.contains('\0') {
        return Err(bad(format!(
            "The library folder {raw:?} must be an absolute path, such as /books."
        )));
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) => {
                return Err(bad(format!(
                    "The library folder {raw:?} must not contain `..`."
                )));
            }
        }
    }
    if parts.is_empty() {
        return Err(bad(
            "Choose a folder, not the root of the file system.".into()
        ));
    }
    let root = format!("/{}", parts.join("/"));
    match tokio::fs::metadata(&root).await {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            return Err(ApiError::bad_request(
                "root_not_a_directory",
                format!("{root} is a file, not a folder."),
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ApiError::bad_request(
                "root_not_found",
                format!("The folder {root} does not exist (is it mounted into the container?)."),
            ));
        }
        Err(e) => {
            return Err(ApiError::bad_request(
                "root_not_readable",
                format!("Cannot open the folder {root}: {e}."),
            ));
        }
    }
    if let Err(e) = tokio::fs::read_dir(&root).await {
        return Err(ApiError::bad_request(
            "root_not_readable",
            format!("Cannot read the folder {root}: {e}."),
        ));
    }
    // Resolve symlinks: the overlap checks and the "inside the library" checks of file serving
    // must see the real folder, whatever the spelling.
    let canonical = tokio::fs::canonicalize(&root).await.map_err(|e| {
        ApiError::bad_request(
            "root_not_readable",
            format!("Cannot resolve the folder {root}: {e}."),
        )
    })?;
    let Some(canonical) = canonical.to_str().map(str::to_owned) else {
        return Err(bad(format!(
            "The folder {root} does not have a name that can be stored (not valid UTF-8)."
        )));
    };
    let config = canonical_or_same(config_dir).await;
    if config.starts_with(&canonical) || Path::new(&canonical).starts_with(&config) {
        return Err(bad(format!(
            "The library folder {canonical} cannot be, contain or be inside the config folder {} \
             (it holds the database, the sessions and the covers).",
            config.display()
        )));
    }
    Ok(canonical)
}

/// `path` with symlinks resolved, or `path` as it is if that fails (it does not exist).
async fn canonical_or_same(path: &Path) -> PathBuf {
    tokio::fs::canonicalize(path)
        .await
        .unwrap_or_else(|_| path.to_owned())
}

/// Refuse a root that equals or nests with the root of another library (`except` is the library
/// being changed). `root` is canonical; the stored roots are resolved here too, since a library
/// created by an older version may have been stored as a symlink.
async fn check_no_overlap(
    others: &[Library],
    root: &str,
    except: Option<i64>,
) -> Result<(), ApiError> {
    for other in others.iter().filter(|l| Some(l.id) != except) {
        let other_root = canonical_or_same(Path::new(&other.root)).await;
        let other_root = other_root.to_str().unwrap_or(&other.root);
        if other_root == root {
            return Err(ApiError::conflict(
                "root_in_use",
                format!("The library {:?} already uses {root}.", other.name),
            ));
        }
        let (a, b) = (Path::new(root), Path::new(other_root));
        if a.starts_with(b) || b.starts_with(a) {
            return Err(ApiError::conflict(
                "root_overlaps",
                format!(
                    "{root} overlaps the library {:?} ({}): the same books would be found twice.",
                    other.name, other.root
                ),
            ));
        }
    }
    Ok(())
}

fn root_in_use(root: &str) -> impl FnOnce(db::Error) -> ApiError + '_ {
    move |e| match e {
        db::Error::Conflict => ApiError::conflict(
            "root_in_use",
            format!("Another library already uses {root}."),
        ),
        other => other.into(),
    }
}

/// All libraries.
#[utoipa::path(
    get, path = "/api/v1/libraries", operation_id = "list_libraries", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<LibraryInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<LibraryInfo>>, ApiError> {
    let mut out = Vec::new();
    for library in libraries::list(&state.db).await? {
        let count = libraries::item_count(&state.db, library.id).await?;
        out.push(LibraryInfo::new(library, count));
    }
    Ok(Json(out))
}

/// The libraries without their folders, for any signed-in user (a library filter in the clients).
#[utoipa::path(
    get, path = "/api/v1/libraries/summary", operation_id = "list_library_summaries", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<LibrarySummary>),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn summary(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<LibrarySummary>>, ApiError> {
    let mut out = Vec::new();
    let hidden = db::hidden_libraries::list(&state.db, &user.access).await?;
    let counts = libraries::work_counts_visible(&state.db, &user.access).await?;
    // Only the libraries the user may use, with the works they may see in them (ADR 0014).
    for library in libraries::list(&state.db).await? {
        if !user.access.can_use_library(library.id) {
            continue;
        }
        out.push(LibrarySummary {
            hidden: hidden.contains(&library.id),
            work_count: counts.get(&library.id).copied().unwrap_or(0),
            id: library.id,
            name: library.name,
            kind_hint: library.kind_hint.map(Into::into),
        });
    }
    Ok(Json(out))
}

/// The files no scan reads any more (they crashed or hung it), newest first (at most 200).
#[utoipa::path(
    get, path = "/api/v1/quarantine", operation_id = "list_quarantined", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<crate::scan::QuarantinedFile>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
    )
)]
pub(crate) async fn list_quarantined(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<crate::scan::QuarantinedFile>>, ApiError> {
    let list = db::quarantine::list(&state.db, crate::matching::QUARANTINE_LIMIT).await?;
    Ok(Json(list.into_iter().map(Into::into).collect()))
}

/// Add a library folder. The folder must exist and be readable.
#[utoipa::path(
    post, path = "/api/v1/libraries", operation_id = "create_library", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    request_body = CreateLibraryRequest,
    responses(
        (status = 201, body = LibraryInfo),
        (status = 400, description = "Bad name (`invalid_name`) or folder (`invalid_root`, `root_not_found`, `root_not_a_directory`, `root_not_readable`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "The folder is used by another library (`root_in_use`) or nests with one (`root_overlaps`)", body = ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiJson(req): ApiJson<CreateLibraryRequest>,
) -> Result<(StatusCode, Json<LibraryInfo>), ApiError> {
    let name = validate_name(&req.name)?;
    let root = normalize_root(&req.root, state.config_dir()).await?;
    check_no_overlap(&libraries::list(&state.db).await?, &root, None).await?;
    let library = libraries::create_with(
        &state.db,
        &name,
        &root,
        req.kind_hint.map(Into::into),
        req.metadata_lookups.unwrap_or(true),
    )
    .await
    .map_err(root_in_use(&root))?;
    Ok((StatusCode::CREATED, Json(LibraryInfo::new(library, 0))))
}

/// Rename a library, change its folder or its kind hint.
#[utoipa::path(
    patch, path = "/api/v1/libraries/{id}", operation_id = "update_library", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Library id")),
    request_body = UpdateLibraryRequest,
    responses(
        (status = 200, body = LibraryInfo),
        (status = 400, description = "Bad name or folder (see `POST /api/v1/libraries`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such library", body = ErrorBody),
        (status = 409, description = "The folder is used by another library (`root_in_use`) or nests with one (`root_overlaps`), or deleting cannot be allowed because the folder cannot be written to (`library_not_writable`, `library_unavailable`)", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<UpdateLibraryRequest>,
) -> Result<Json<LibraryInfo>, ApiError> {
    let name = req.name.as_deref().map(validate_name).transpose()?;
    let root = match req.root.as_deref() {
        Some(raw) => Some(normalize_root(raw, state.config_dir()).await?),
        None => None,
    };
    if let Some(root) = &root {
        check_no_overlap(&libraries::list(&state.db).await?, root, Some(id)).await?;
    }
    if req.allow_delete == Some(true) {
        let stored = libraries::get(&state.db, id)
            .await?
            .ok_or_else(|| ApiError::not_found("No such library."))?;
        ingest::trash::check_writable(root.as_deref().unwrap_or(&stored.root)).await?;
    }
    let change = LibraryUpdate {
        name,
        root: root.clone(),
        kind_hint: req.kind_hint.map(Into::into),
        metadata_lookups: req.metadata_lookups,
        allow_delete: req.allow_delete,
    };
    let library = libraries::update(&state.db, id, &change)
        .await
        .map_err(|e| match &root {
            Some(root) => root_in_use(root)(e),
            None => e.into(),
        })?
        .ok_or_else(|| ApiError::not_found("No such library."))?;
    if req.metadata_lookups == Some(true) {
        // Its works have been waiting.
        state.trigger_matching();
    }
    let count = libraries::item_count(&state.db, id).await?;
    Ok(Json(LibraryInfo::new(library, count)))
}

/// Delete a library that has no items.
///
/// A library with books is never deleted (its books, their
/// progress and reviews would go with it): change its folder instead, or remove it from the
/// database by hand.
#[utoipa::path(
    delete, path = "/api/v1/libraries/{id}", operation_id = "delete_library", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Library id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such library", body = ErrorBody),
        (status = 409, description = "The library still has items (`library_not_empty`)", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    match libraries::delete(&state.db, id).await? {
        DeleteOutcome::Deleted => Ok(StatusCode::NO_CONTENT),
        DeleteOutcome::NotFound => Err(ApiError::not_found("No such library.")),
        DeleteOutcome::NotEmpty => Err(ApiError::conflict(
            "library_not_empty",
            "This library still has books (or something in its trash). Only an empty library \
             can be deleted.",
        )),
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ScanQuery {
    /// Read every file again, not only the new and changed ones.
    #[serde(default)]
    full: bool,
}

/// Ask for a scan of the library.
///
/// The scan runs in the background; this only records the request (202). Scans run one at a
/// time. A library that is already queued is not queued again, and a request made while it is
/// being scanned makes it scan once more afterwards. Follow it with `GET .../scan`.
///
/// A scan reads only the files that are new or whose size or time changed; `full=true` reads
/// every file (after a new version of the server, or a file changed without its time).
#[utoipa::path(
    post, path = "/api/v1/libraries/{id}/scan", operation_id = "scan_library", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Library id"), ScanQuery),
    responses(
        (status = 202, body = ScanAccepted),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such library", body = ErrorBody),
    )
)]
pub(crate) async fn scan(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<ScanQuery>,
) -> Result<(StatusCode, Json<ScanAccepted>), ApiError> {
    if libraries::get(&state.db, id).await?.is_none() {
        return Err(ApiError::not_found("No such library."));
    }
    if query.full {
        state.scan_trigger().request_full_scan(id);
    } else {
        state.scan_trigger().request_scan(id);
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(ScanAccepted {
            library_id: id,
            status: "requested".into(),
        }),
    ))
}

/// Where the scan of a library stands: queued, running or idle, and what the last one found.
///
/// Kept in memory: after a restart it is empty until the startup scan has run.
#[utoipa::path(
    get, path = "/api/v1/libraries/{id}/scan", operation_id = "get_scan_status", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Library id")),
    responses(
        (status = 200, body = ScanStatus),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such library", body = ErrorBody),
    )
)]
pub(crate) async fn scan_status(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<ScanStatus>, ApiError> {
    if libraries::get(&state.db, id).await?.is_none() {
        return Err(ApiError::not_found("No such library."));
    }
    Ok(Json(state.scan_board().status(id)))
}

/// Try a file that was set aside again.
///
/// Removes it from the list and asks for a scan of its library, which reads it.
#[utoipa::path(
    post, path = "/api/v1/quarantine/{id}/retry", operation_id = "retry_quarantined_file",
    tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Id of the entry, from the Inbox")),
    responses(
        (status = 202, body = ScanAccepted),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such entry", body = ErrorBody),
    )
)]
pub(crate) async fn retry_quarantined(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<(StatusCode, Json<ScanAccepted>), ApiError> {
    let Some(entry) = db::quarantine::get(&state.db, id).await? else {
        return Err(ApiError::not_found("No such entry."));
    };
    // A file already in the library is read again, not taken as unchanged.
    let path = String::from_utf8_lossy(&entry.path);
    db::items::forget_stats(&state.db, entry.library_id, &path).await?;
    db::quarantine::remove(&state.db, id).await?;
    state.scan_trigger().request_scan(entry.library_id);
    Ok((
        StatusCode::ACCEPTED,
        Json(ScanAccepted {
            library_id: entry.library_id,
            status: "requested".into(),
        }),
    ))
}

/// A library from `MOREADER_LIBRARIES`, before its folder is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySpec {
    pub name: String,
    pub root: String,
    pub kind_hint: Option<db::LibraryKind>,
}

/// Parse `MOREADER_LIBRARIES`: comma-separated `Name=/path` entries, each optionally followed by
/// `|kind` (`ebooks`, `audiobooks` or `mixed`), e.g. `Books=/books|ebooks,Audiobooks=/audiobooks`.
/// Empty entries (a trailing comma) are skipped. Names and paths cannot contain commas, and the
/// name cannot contain `=`.
pub fn parse_library_specs(text: &str) -> Result<Vec<LibrarySpec>, String> {
    let mut specs = Vec::new();
    for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let (name, rest) = entry
            .split_once('=')
            .ok_or_else(|| format!("{entry:?}: expected Name=/path"))?;
        let (root, kind_hint) = match rest.rsplit_once('|') {
            Some((root, kind)) => {
                let kind = kind.trim().parse().map_err(|_| {
                    format!(
                        "{entry:?}: unknown kind {:?} (use ebooks, audiobooks, comics or mixed)",
                        kind.trim()
                    )
                })?;
                (root, Some(kind))
            }
            None => (rest, None),
        };
        let (name, root) = (name.trim(), root.trim());
        if name.is_empty() || root.is_empty() {
            return Err(format!(
                "{entry:?}: the name and the path must not be empty"
            ));
        }
        specs.push(LibrarySpec {
            name: name.to_owned(),
            root: root.to_owned(),
            kind_hint,
        });
    }
    Ok(specs)
}

/// Create the libraries in `specs` that do not exist yet; one whose folder is already a library
/// is left alone (its name and hint are not changed), so this is safe to run at every start.
/// Returns the libraries it created. A folder that is missing, not a directory, nested in
/// another library or tied to `config_dir` is an error that names the entry; but not when it is a
/// library already: its folder may not be mounted now, which must not stop the others.
pub async fn ensure_libraries(
    db: &db::Db,
    config_dir: &Path,
    specs: &[LibrarySpec],
) -> Result<Vec<Library>, ApiError> {
    let mut created = Vec::new();
    for spec in specs {
        let existing = libraries::list(db).await?;
        let root = match normalize_root(&spec.root, config_dir).await {
            Ok(root) => root,
            Err(e)
                if existing.iter().any(|l| {
                    Path::new(&l.root)
                        .components()
                        .eq(Path::new(&spec.root).components())
                }) =>
            {
                tracing::warn!(
                    library = %spec.name,
                    "the folder of a library cannot be used now: {}",
                    e.message()
                );
                continue;
            }
            Err(e) => {
                return Err(ApiError::new(
                    e.status(),
                    e.code(),
                    format!("MOREADER_LIBRARIES entry {:?}: {}", spec.name, e.message()),
                ));
            }
        };
        // Same folder under another spelling (a library stored by an older version as a
        // symlink) counts as the same library.
        let mut known = false;
        for library in &existing {
            known |= canonical_or_same(Path::new(&library.root)).await == Path::new(&root);
        }
        if known {
            continue;
        }
        let name = validate_name(&spec.name)?;
        check_no_overlap(&existing, &root, None).await?;
        created.push(libraries::create(db, &name, &root, spec.kind_hint).await?);
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str, root: &str, kind: Option<db::LibraryKind>) -> LibrarySpec {
        LibrarySpec {
            name: name.into(),
            root: root.into(),
            kind_hint: kind,
        }
    }

    #[test]
    fn parses_names_paths_and_hints() {
        assert_eq!(
            parse_library_specs("Books=/books,Audiobooks=/audiobooks").unwrap(),
            [
                spec("Books", "/books", None),
                spec("Audiobooks", "/audiobooks", None)
            ]
        );
        assert_eq!(
            parse_library_specs(" My Books = /mnt/my books | ebooks ,\nAudio=/a|audiobooks,")
                .unwrap(),
            [
                spec("My Books", "/mnt/my books", Some(db::LibraryKind::Ebooks)),
                spec("Audio", "/a", Some(db::LibraryKind::Audiobooks)),
            ]
        );
        assert_eq!(parse_library_specs("").unwrap(), []);
        assert_eq!(parse_library_specs(" , ,").unwrap(), []);
        // Only the last `|` starts the hint; a path may contain `=` after the first one.
        assert_eq!(
            parse_library_specs("A=/x=y|z|mixed").unwrap(),
            [spec("A", "/x=y|z", Some(db::LibraryKind::Mixed))]
        );
    }

    #[test]
    fn rejects_malformed_entries_with_a_message_that_names_them() {
        for bad in ["/books", "Books", "=/books", "Books=", "Books=/b|videos"] {
            let err = parse_library_specs(bad).unwrap_err();
            assert!(
                err.contains(bad.split('|').next().unwrap()) || err.contains("kind"),
                "{err}"
            );
        }
        assert!(parse_library_specs("A=/a,B").unwrap_err().contains("\"B\""));
        assert!(
            parse_library_specs("Books=/b|videos")
                .unwrap_err()
                .contains("unknown kind")
        );
    }

    /// The canonical spelling of a temp dir (`/tmp` may be a symlink on some systems).
    fn canon(dir: &tempfile::TempDir) -> String {
        std::fs::canonicalize(dir.path())
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    }

    fn config() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[tokio::test]
    async fn roots_are_normalised_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = config();
        let cfg = cfg.path();
        let want = canon(&dir);
        let root = dir.path().to_str().unwrap();
        assert_eq!(normalize_root(root, cfg).await.unwrap(), want);
        assert_eq!(
            normalize_root(&format!("{root}/"), cfg).await.unwrap(),
            want
        );
        assert_eq!(
            normalize_root(&format!("{root}//./"), cfg).await.unwrap(),
            want
        );

        let file = dir.path().join("f.txt");
        std::fs::write(&file, "x").unwrap();
        let code = |r: Result<String, ApiError>| r.unwrap_err().code();
        assert_eq!(code(normalize_root("books", cfg).await), "invalid_root");
        assert_eq!(code(normalize_root("", cfg).await), "invalid_root");
        assert_eq!(code(normalize_root("/", cfg).await), "invalid_root");
        assert_eq!(
            code(normalize_root(&format!("{root}/../x"), cfg).await),
            "invalid_root"
        );
        assert_eq!(
            code(normalize_root(&format!("{root}/nope"), cfg).await),
            "root_not_found"
        );
        assert_eq!(
            code(normalize_root(file.to_str().unwrap(), cfg).await),
            "root_not_a_directory"
        );
    }

    #[tokio::test]
    async fn a_symlinked_root_is_stored_as_the_real_folder() {
        let (real, cfg) = (tempfile::tempdir().unwrap(), config());
        let links = tempfile::tempdir().unwrap();
        let link = links.path().join("books2");
        std::os::unix::fs::symlink(real.path(), &link).unwrap();
        assert_eq!(
            normalize_root(link.to_str().unwrap(), cfg.path())
                .await
                .unwrap(),
            canon(&real)
        );
    }

    #[tokio::test]
    async fn the_config_folder_cannot_be_a_library_root() {
        let outer = tempfile::tempdir().unwrap();
        let cfg = outer.path().join("config");
        let inside = cfg.join("covers");
        let sibling = outer.path().join("books");
        for d in [&cfg, &inside, &sibling] {
            std::fs::create_dir_all(d).unwrap();
        }
        let link = outer.path().join("cfg-link");
        std::os::unix::fs::symlink(&cfg, &link).unwrap();
        let try_root = |p: &Path| {
            let (p, cfg) = (p.to_str().unwrap().to_owned(), cfg.clone());
            async move { normalize_root(&p, &cfg).await }
        };
        // The same folder, a folder inside it, the same through a symlink, and a parent of it.
        for bad in [&cfg, &inside, &link, outer.path()] {
            let err = try_root(bad).await.unwrap_err();
            assert_eq!(err.code(), "invalid_root", "{}", bad.display());
            assert!(err.message().contains("config"), "{}", err.message());
        }
        assert_eq!(try_root(&sibling).await.unwrap(), {
            std::fs::canonicalize(&sibling)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        });
        // A config folder that does not exist yet still protects its path.
        let missing_cfg = outer.path().join("not-yet");
        assert!(
            normalize_root(sibling.to_str().unwrap(), &missing_cfg)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn overlapping_roots_are_refused() {
        let lib = |id, root: &str| Library {
            id,
            name: format!("L{id}"),
            root: root.into(),
            kind_hint: None,
            metadata_lookups: true,
            allow_delete: false,
            created_at: 0,
        };
        let others = [lib(1, "/books"), lib(2, "/audio")];
        assert!(check_no_overlap(&others, "/other", None).await.is_ok());
        assert!(
            check_no_overlap(&others, "/books2", None).await.is_ok(),
            "a prefix of the name is fine"
        );
        assert_eq!(
            check_no_overlap(&others, "/books", None)
                .await
                .unwrap_err()
                .code(),
            "root_in_use"
        );
        assert_eq!(
            check_no_overlap(&others, "/books/sci-fi", None)
                .await
                .unwrap_err()
                .code(),
            "root_overlaps"
        );
        assert_eq!(
            check_no_overlap(&others, "/", None)
                .await
                .unwrap_err()
                .code(),
            "root_overlaps"
        );
        assert!(
            check_no_overlap(&others, "/books", Some(1)).await.is_ok(),
            "a library may keep its own root"
        );
    }

    #[tokio::test]
    async fn a_library_stored_as_a_symlink_still_overlaps_its_real_folder() {
        // Libraries stored before roots were canonicalised may hold a symlink.
        let (real, links) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let link = links.path().join("books2");
        std::os::unix::fs::symlink(real.path(), &link).unwrap();
        let stored = Library {
            id: 1,
            name: "Old".into(),
            root: link.to_str().unwrap().into(),
            kind_hint: None,
            metadata_lookups: true,
            allow_delete: false,
            created_at: 0,
        };
        assert_eq!(
            check_no_overlap(&[stored], &canon(&real), None)
                .await
                .unwrap_err()
                .code(),
            "root_in_use"
        );
    }

    #[tokio::test]
    async fn ensure_libraries_is_idempotent() {
        let db = db::Db::open_in_memory().await.unwrap();
        let (a, b, cfg) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            config(),
        );
        let specs = [
            spec(
                "A",
                a.path().to_str().unwrap(),
                Some(db::LibraryKind::Ebooks),
            ),
            spec("B", &format!("{}/", b.path().display()), None),
        ];
        let created = ensure_libraries(&db, cfg.path(), &specs).await.unwrap();
        assert_eq!(created.len(), 2);
        assert_eq!(created[1].root, canon(&b), "stored canonical");

        let again = ensure_libraries(&db, cfg.path(), &specs).await.unwrap();
        assert!(again.is_empty());
        // Renamed in the environment: the existing library is not touched.
        let renamed = [spec("Other name", a.path().to_str().unwrap(), None)];
        assert!(
            ensure_libraries(&db, cfg.path(), &renamed)
                .await
                .unwrap()
                .is_empty()
        );
        let all = libraries::list(&db).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "A");
    }

    #[tokio::test]
    async fn ensure_libraries_knows_a_library_stored_under_a_symlink_spelling() {
        let db = db::Db::open_in_memory().await.unwrap();
        let (real, links, cfg) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            config(),
        );
        let link = links.path().join("books2");
        std::os::unix::fs::symlink(real.path(), &link).unwrap();
        libraries::create(&db, "Old", link.to_str().unwrap(), None)
            .await
            .unwrap();
        let specs = [spec("Old", real.path().to_str().unwrap(), None)];
        assert!(
            ensure_libraries(&db, cfg.path(), &specs)
                .await
                .unwrap()
                .is_empty(),
            "the same folder: no second library, no startup error"
        );
        assert_eq!(libraries::list(&db).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn ensure_libraries_names_the_bad_entry() {
        let db = db::Db::open_in_memory().await.unwrap();
        let cfg = config();
        let err = ensure_libraries(
            &db,
            cfg.path(),
            &[spec("Gone", "/definitely/not/here", None)],
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "root_not_found");
        assert!(err.message().contains("\"Gone\""), "{}", err.message());
        assert!(libraries::list(&db).await.unwrap().is_empty());

        let err = ensure_libraries(
            &db,
            cfg.path(),
            &[spec("Cfg", cfg.path().to_str().unwrap(), None)],
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "invalid_root");
        assert!(err.message().contains("\"Cfg\""), "{}", err.message());
    }
}
