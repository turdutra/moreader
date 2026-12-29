//! Deleting books and the trash (ADR 0030): admins only, and only in libraries that allow it
//! (`allow_delete`). The work is done by `ingest::trash`; this holds the scan lock around it.

use std::future::Future;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ingest::trash::{self, Asked};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::session::AdminUser;
use crate::state::{AppState, unix_now};
use crate::works::ItemKind;

/// The most items one request may delete (the formats of a book).
const MAX_ITEMS: usize = 100;
/// How long a request waits for a scan to end before it is refused. Most scans find nothing new
/// and are over by then.
const SCAN_WAIT: Duration = Duration::from_secs(5);

/// A file in the trash.
#[derive(Debug, Serialize, ToSchema)]
pub struct TrashedFile {
    /// Where it was, relative to the library folder, and where it goes back to.
    pub path: String,
    /// Bytes.
    pub size: i64,
}

/// One format of a book in the trash.
#[derive(Debug, Serialize, ToSchema)]
pub struct TrashEntry {
    pub id: i64,
    /// The title of the book when it was deleted.
    pub title: String,
    pub kind: Option<ItemKind>,
    pub library_id: i64,
    pub library: String,
    /// The library allows it (`allow_delete`): it can be restored or deleted for good. While this
    /// is false the entry stays, also past `expires_at`.
    pub can_change: bool,
    /// Empty when the files were missing already.
    pub files: Vec<TrashedFile>,
    /// Bytes, all files together.
    pub size: i64,
    /// Unix seconds.
    pub deleted_at: i64,
    /// The name of the admin who deleted it; null when that account is gone.
    pub deleted_by: Option<String>,
    /// Unix seconds. After this it is deleted for good (once a day).
    pub expires_at: i64,
}

/// What is in the trash, the last deleted first.
#[derive(Debug, Serialize, ToSchema)]
pub struct TrashList {
    pub entries: Vec<TrashEntry>,
    /// Bytes, all entries together.
    pub total_size: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeleteItemsRequest {
    /// The items to delete: 1 to 100, all of them or none.
    pub item_ids: Vec<i64>,
}

/// The book an entry was restored to.
#[derive(Debug, Serialize, ToSchema)]
pub struct RestoredEntry {
    /// Null when the item is not known any more: the scan that follows finds the files again.
    pub work_id: Option<i64>,
    pub item_id: Option<i64>,
}

/// What emptying the trash did.
#[derive(Debug, Serialize, ToSchema)]
pub struct EmptiedTrash {
    pub deleted: u64,
    /// Entries that could not be deleted (their library does not allow it or cannot be written, or
    /// their files cannot be found).
    pub kept: u64,
}

impl From<trash::Error> for ApiError {
    fn from(e: trash::Error) -> Self {
        use trash::Error as E;
        match e {
            E::Db(e) => e.into(),
            E::Task(e) => ApiError::internal(e),
            E::Io { .. } => ApiError::internal(e),
            E::NotFound => ApiError::not_found("No such item in the library or the trash."),
            E::NotAllowed(library) => ApiError::conflict(
                "delete_not_allowed",
                format!("The library {library:?} does not allow deleting files."),
            ),
            E::NotWritable(why) => ApiError::conflict(
                "library_not_writable",
                format!(
                    "The server may not write to the library folder (mounted read-only, or its \
                     user has no permission): {why}"
                ),
            ),
            E::Unavailable(root) => ApiError::conflict(
                "library_unavailable",
                format!("The library folder {root} is not there or empty. Is it mounted?"),
            ),
            E::Unsafe(path) => ApiError::conflict(
                "unsafe_path",
                format!("{path} leads through a link or out of the library folder: left alone."),
            ),
            E::FileMissing(path) => ApiError::conflict(
                "file_missing",
                format!("{path} is not on disk any more. Scan the library first."),
            ),
            E::FileChanged(path) => ApiError::conflict(
                "file_changed",
                format!("{path} has changed since the last scan. Scan the library first."),
            ),
            E::IsFolder(path) => ApiError::conflict(
                "is_a_folder",
                format!("{path} is a folder of images. Folders are only deleted by hand."),
            ),
            E::PathTaken(path) => ApiError::conflict(
                "path_taken",
                format!("There is another file at {path} now. Move it away first."),
            ),
            E::OtherFilesystem(path) => ApiError::conflict(
                "other_filesystem",
                format!(
                    "{path} is on another file system (dataset) than the library folder, so it \
                     cannot be moved to the trash."
                ),
            ),
            E::InLibrary(title) => ApiError::conflict(
                "partly_in_library",
                format!(
                    "A part of {title:?} is still in the library. Restore it, then delete it again."
                ),
            ),
            E::FilesGone => ApiError::conflict(
                "trash_files_gone",
                "The files are not in the trash folder any more.",
            ),
        }
    }
}

impl From<db::trash::Entry> for TrashEntry {
    fn from(e: db::trash::Entry) -> Self {
        Self {
            id: e.id,
            title: e.title,
            kind: e.kind.parse::<db::ItemKind>().ok().map(Into::into),
            library_id: e.library_id,
            library: e.library_name,
            can_change: e.library_allows,
            size: e.files.iter().map(|f| f.size).sum(),
            files: e
                .files
                .into_iter()
                .map(|f| TrashedFile {
                    path: f.path,
                    size: f.size,
                })
                .collect(),
            deleted_at: e.trashed_at,
            deleted_by: e.trashed_by,
            expires_at: e.trashed_at + trash::KEEP_SECS,
        }
    }
}

/// Run `job` while no scan (nor anything else that holds the scan lock) runs, in a task of its
/// own: a client that goes away does not stop it half way.
async fn alone<T, F>(
    state: &AppState,
    job: impl FnOnce(AppState) -> F + Send + 'static,
) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: Future<Output = Result<T, ApiError>> + Send + 'static,
{
    let Ok(no_scan) = tokio::time::timeout(SCAN_WAIT, state.scan_lock().lock_owned()).await else {
        return Err(ApiError::conflict(
            "scan_running",
            "A scan is running. Try again when it has finished.",
        ));
    };
    let state = state.clone();
    tokio::spawn(async move {
        let _no_scan = no_scan;
        job(state).await
    })
    .await
    .map_err(ApiError::internal)?
}

async fn listing(state: &AppState) -> Result<TrashList, ApiError> {
    let entries: Vec<TrashEntry> = db::trash::list(&state.db)
        .await?
        .into_iter()
        .map(Into::into)
        .collect();
    Ok(TrashList {
        total_size: entries.iter().map(|e| e.size).sum(),
        entries,
    })
}

/// What is in the trash.
#[utoipa::path(
    get, path = "/api/v1/trash", operation_id = "list_trash", tag = "trash",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = TrashList),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<TrashList>, ApiError> {
    Ok(Json(listing(&state).await?))
}

/// Delete items (books in one format).
///
/// Their files move to the trash of their library, where they
/// stay for 30 days. The items disappear for every user at once; what people wrote about the book
/// stays in their Journal. All items are deleted or none. Not while a scan runs.
#[utoipa::path(
    post, path = "/api/v1/trash", operation_id = "delete_items", tag = "trash",
    security(("bearer" = []), ("cookie" = [])),
    request_body = DeleteItemsRequest,
    responses(
        (status = 200, description = "The new entries of the trash", body = TrashList),
        (status = 400, description = "No items, or more than 100 (`invalid_items`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
        (status = 409, description = "Nothing was deleted: the library does not allow it (`delete_not_allowed`) or cannot be written (`library_not_writable`, `library_unavailable`, `other_filesystem`, `unsafe_path`), a file is not what the last scan saw (`file_missing`, `file_changed`), it is a comic made of a folder of images (`is_a_folder`), or a scan is running (`scan_running`)", body = ErrorBody),
    )
)]
pub(crate) async fn delete_items(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiJson(req): ApiJson<DeleteItemsRequest>,
) -> Result<Json<TrashList>, ApiError> {
    let mut items = req.item_ids;
    items.sort_unstable();
    items.dedup();
    if items.is_empty() || items.len() > MAX_ITEMS {
        return Err(ApiError::bad_request(
            "invalid_items",
            format!("Give 1 to {MAX_ITEMS} items."),
        ));
    }
    let user_id = admin.0.id;
    for &item in &items {
        crate::access::require_item(&state, &admin.0.access, item).await?;
    }
    let new = alone(&state, move |state| async move {
        Ok(trash::delete_items(&state.db, &items, user_id, unix_now()).await?)
    })
    .await?;
    let mut list = listing(&state).await?;
    list.entries.retain(|e| new.contains(&e.id));
    list.total_size = list.entries.iter().map(|e| e.size).sum();
    Ok(Json(list))
}

/// Put an entry of the trash back: its files where they were, and the book in the library with
/// everything everybody had on it.
#[utoipa::path(
    post, path = "/api/v1/trash/{id}/restore", operation_id = "restore_trash_entry", tag = "trash",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Id of the entry")),
    responses(
        (status = 200, body = RestoredEntry),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such entry", body = ErrorBody),
        (status = 409, description = "Nothing was changed: another file is in its place (`path_taken`), its files are not in the trash any more (`trash_files_gone`), or see `POST /api/v1/trash`", body = ErrorBody),
    )
)]
pub(crate) async fn restore(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<RestoredEntry>, ApiError> {
    let entry = alone(&state, move |state| async move {
        Ok(trash::restore(&state.db, id, unix_now()).await?)
    })
    .await?;
    // It sorts out what changed in the folder meanwhile.
    state.scan_trigger().request_scan(entry.library_id);
    Ok(Json(RestoredEntry {
        work_id: entry.work_id,
        item_id: entry.item_id,
    }))
}

/// Delete an entry of the trash for good, now.
#[utoipa::path(
    delete, path = "/api/v1/trash/{id}", operation_id = "delete_trash_entry", tag = "trash",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Id of the entry")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such entry", body = ErrorBody),
        (status = 409, description = "It could not be deleted: a part of the book is still in the library after a deletion that stopped half way (`partly_in_library`: restore it), or see `POST /api/v1/trash`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_forever(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    alone(&state, move |state| async move {
        Ok(trash::delete_forever(&state.db, id, Asked::ForThisOne).await?)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete everything in the trash for good, now.
#[utoipa::path(
    delete, path = "/api/v1/trash", operation_id = "empty_trash", tag = "trash",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = EmptiedTrash),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "A scan is running (`scan_running`)", body = ErrorBody),
    )
)]
pub(crate) async fn empty(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<EmptiedTrash>, ApiError> {
    let done = alone(&state, |state| async move {
        let mut done = EmptiedTrash {
            deleted: 0,
            kept: 0,
        };
        for entry in db::trash::list(&state.db).await? {
            match trash::delete_forever(&state.db, entry.id, Asked::ForAll).await {
                Ok(_) => done.deleted += 1,
                Err(e) => {
                    tracing::warn!(title = %entry.title, error = %e, "cannot empty the trash");
                    done.kept += 1;
                }
            }
        }
        Ok(done)
    })
    .await?;
    Ok(Json(done))
}
