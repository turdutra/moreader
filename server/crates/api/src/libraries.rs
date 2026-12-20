//! Libraries: the folders the scanner reads. Admin-only configuration and the scan request.
//!
//! Libraries come from two places: `POST /api/v1/libraries` and the `MOREADER_LIBRARIES`
//! environment variable (see [`parse_library_specs`] and [`ensure_libraries`]). A root must be an
//! existing, readable directory, given as an absolute path; trailing slashes and `.` are removed
//! and `..` is refused. Two libraries cannot share a root or nest inside each other (the same
//! book would be found twice).

use std::path::Path;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use db::libraries::{self, DeleteOutcome, Library, LibraryUpdate};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::scan::ScanStatus;
use crate::session::AdminUser;
use crate::state::AppState;

/// What a library folder mostly holds. Only a hint for the scanner (ADR 0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LibraryKind {
    Ebooks,
    Audiobooks,
    Mixed,
}

impl From<db::LibraryKind> for LibraryKind {
    fn from(k: db::LibraryKind) -> Self {
        match k {
            db::LibraryKind::Ebooks => Self::Ebooks,
            db::LibraryKind::Audiobooks => Self::Audiobooks,
            db::LibraryKind::Mixed => Self::Mixed,
        }
    }
}

impl From<LibraryKind> for db::LibraryKind {
    fn from(k: LibraryKind) -> Self {
        match k {
            LibraryKind::Ebooks => Self::Ebooks,
            LibraryKind::Audiobooks => Self::Audiobooks,
            LibraryKind::Mixed => Self::Mixed,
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
    /// Items (books in one format) found in it, missing ones included. A library can be deleted
    /// only when this is 0.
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
            item_count,
            created_at: library.created_at,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateLibraryRequest {
    /// 1 to 100 characters.
    pub name: String,
    /// Absolute path of an existing directory, as the server sees it.
    pub root: String,
    pub kind_hint: Option<LibraryKind>,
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

/// Check a library root and return it in its canonical spelling: absolute, without `.`, empty
/// parts or a trailing slash. It must be an existing directory the server can list.
pub(crate) async fn normalize_root(raw: &str) -> Result<String, ApiError> {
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
    Ok(root)
}

/// Refuse a root that equals or nests with the root of another library (`except` is the library
/// being changed).
fn check_no_overlap(others: &[Library], root: &str, except: Option<i64>) -> Result<(), ApiError> {
    for other in others.iter().filter(|l| Some(l.id) != except) {
        if other.root == root {
            return Err(ApiError::conflict(
                "root_in_use",
                format!("The library {:?} already uses {root}.", other.name),
            ));
        }
        let (a, b) = (Path::new(root), Path::new(&other.root));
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
    let root = normalize_root(&req.root).await?;
    check_no_overlap(&libraries::list(&state.db).await?, &root, None)?;
    let library = libraries::create(&state.db, &name, &root, req.kind_hint.map(Into::into))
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
        (status = 409, description = "The folder is used by another library (`root_in_use`) or nests with one (`root_overlaps`)", body = ErrorBody),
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
        Some(raw) => Some(normalize_root(raw).await?),
        None => None,
    };
    if let Some(root) = &root {
        check_no_overlap(&libraries::list(&state.db).await?, root, Some(id))?;
    }
    let change = LibraryUpdate {
        name,
        root: root.clone(),
        kind_hint: req.kind_hint.map(Into::into),
    };
    let library = libraries::update(&state.db, id, &change)
        .await
        .map_err(|e| match &root {
            Some(root) => root_in_use(root)(e),
            None => e.into(),
        })?
        .ok_or_else(|| ApiError::not_found("No such library."))?;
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
            "This library still has books. Only an empty library can be deleted.",
        )),
    }
}

/// Ask for a scan of the library.
///
/// The scan runs in the background; this only records the request (202). Scans run one at a
/// time. A library that is already queued is not queued again, and a request made while it is
/// being scanned makes it scan once more afterwards. Follow it with `GET .../scan`.
#[utoipa::path(
    post, path = "/api/v1/libraries/{id}/scan", operation_id = "scan_library", tag = "libraries",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Library id")),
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
) -> Result<(StatusCode, Json<ScanAccepted>), ApiError> {
    if libraries::get(&state.db, id).await?.is_none() {
        return Err(ApiError::not_found("No such library."));
    }
    state.scan_trigger().request_scan(id);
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
                        "{entry:?}: unknown kind {:?} (use ebooks, audiobooks or mixed)",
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
/// Returns the libraries it created. A folder that is missing, not a directory or nested in
/// another library is an error that names the entry.
pub async fn ensure_libraries(
    db: &db::Db,
    specs: &[LibrarySpec],
) -> Result<Vec<Library>, ApiError> {
    let mut created = Vec::new();
    for spec in specs {
        let root = normalize_root(&spec.root).await.map_err(|e| {
            ApiError::new(
                e.status(),
                e.code(),
                format!("MOREADER_LIBRARIES entry {:?}: {}", spec.name, e.message()),
            )
        })?;
        if libraries::get_by_root(db, &root).await?.is_some() {
            continue;
        }
        let name = validate_name(&spec.name)?;
        check_no_overlap(&libraries::list(db).await?, &root, None)?;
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
        for bad in ["/books", "Books", "=/books", "Books=", "Books=/b|comics"] {
            let err = parse_library_specs(bad).unwrap_err();
            assert!(
                err.contains(bad.split('|').next().unwrap()) || err.contains("kind"),
                "{err}"
            );
        }
        assert!(parse_library_specs("A=/a,B").unwrap_err().contains("\"B\""));
        assert!(
            parse_library_specs("Books=/b|comics")
                .unwrap_err()
                .contains("unknown kind")
        );
    }

    #[tokio::test]
    async fn roots_are_normalised_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str().unwrap();
        assert_eq!(normalize_root(root).await.unwrap(), root);
        assert_eq!(normalize_root(&format!("{root}/")).await.unwrap(), root);
        assert_eq!(normalize_root(&format!("{root}//./")).await.unwrap(), root);

        let file = dir.path().join("f.txt");
        std::fs::write(&file, "x").unwrap();
        let code = |r: Result<String, ApiError>| r.unwrap_err().code();
        assert_eq!(code(normalize_root("books").await), "invalid_root");
        assert_eq!(code(normalize_root("").await), "invalid_root");
        assert_eq!(code(normalize_root("/").await), "invalid_root");
        assert_eq!(
            code(normalize_root(&format!("{root}/../x")).await),
            "invalid_root"
        );
        assert_eq!(
            code(normalize_root(&format!("{root}/nope")).await),
            "root_not_found"
        );
        assert_eq!(
            code(normalize_root(file.to_str().unwrap()).await),
            "root_not_a_directory"
        );
    }

    #[test]
    fn overlapping_roots_are_refused() {
        let lib = |id, root: &str| Library {
            id,
            name: format!("L{id}"),
            root: root.into(),
            kind_hint: None,
            created_at: 0,
        };
        let others = [lib(1, "/books"), lib(2, "/audio")];
        assert!(check_no_overlap(&others, "/other", None).is_ok());
        assert!(
            check_no_overlap(&others, "/books2", None).is_ok(),
            "a prefix of the name is fine"
        );
        assert_eq!(
            check_no_overlap(&others, "/books", None)
                .unwrap_err()
                .code(),
            "root_in_use"
        );
        assert_eq!(
            check_no_overlap(&others, "/books/sci-fi", None)
                .unwrap_err()
                .code(),
            "root_overlaps"
        );
        assert_eq!(
            check_no_overlap(&others, "/", None).unwrap_err().code(),
            "root_overlaps"
        );
        assert!(
            check_no_overlap(&others, "/books", Some(1)).is_ok(),
            "a library may keep its own root"
        );
    }

    #[tokio::test]
    async fn ensure_libraries_is_idempotent() {
        let db = db::Db::open_in_memory().await.unwrap();
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let specs = [
            spec(
                "A",
                a.path().to_str().unwrap(),
                Some(db::LibraryKind::Ebooks),
            ),
            spec("B", &format!("{}/", b.path().display()), None),
        ];
        let created = ensure_libraries(&db, &specs).await.unwrap();
        assert_eq!(created.len(), 2);
        assert_eq!(
            created[1].root,
            b.path().to_str().unwrap(),
            "stored normalised"
        );

        let again = ensure_libraries(&db, &specs).await.unwrap();
        assert!(again.is_empty());
        // Renamed in the environment: the existing library is not touched.
        let renamed = [spec("Other name", a.path().to_str().unwrap(), None)];
        assert!(ensure_libraries(&db, &renamed).await.unwrap().is_empty());
        let all = libraries::list(&db).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "A");
    }

    #[tokio::test]
    async fn ensure_libraries_names_the_bad_entry() {
        let db = db::Db::open_in_memory().await.unwrap();
        let err = ensure_libraries(&db, &[spec("Gone", "/definitely/not/here", None)])
            .await
            .unwrap_err();
        assert_eq!(err.code(), "root_not_found");
        assert!(err.message().contains("\"Gone\""), "{}", err.message());
        assert!(libraries::list(&db).await.unwrap().is_empty());
    }
}
