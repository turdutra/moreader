//! The files of an item and their content: `GET /api/v1/items/{id}/files` and
//! `GET /api/v1/files/{id}/content` (streamed from the library folder, with `Range` support, so
//! audio can seek and downloads can resume).
//!
//! The database stores each file's path relative to its library root. The file is opened with
//! [`open_in_root`]: `..`, absolute paths and symlinks that leave the library folder are refused,
//! and the opened file is checked again, so a symlink swapped in meanwhile does not work either.

use std::path::Path;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use db::{items, libraries};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::serve::{ResolveError, ServeOptions, content_disposition, open_in_root, serve_file};
use crate::session::AuthUser;
use crate::state::AppState;

/// Placeholder schema for responses that are raw bytes.
#[derive(ToSchema)]
#[schema(value_type = String, format = Binary)]
pub struct Binary(#[allow(dead_code)] Vec<u8>);

/// One file of an item.
#[derive(Debug, Serialize, ToSchema)]
pub struct FileInfo {
    pub id: i64,
    /// Relative to the library folder, e.g. `Dune/01.mp3`.
    pub path: String,
    /// Bytes.
    pub size: i64,
    /// Position of the track in an audiobook that has several files.
    pub track_no: Option<i64>,
    /// Length in seconds (audio).
    pub duration_s: Option<f64>,
    /// The file is not on disk (moved or deleted); it may come back.
    pub missing: bool,
    /// The type `content_url` answers with, e.g. `audio/mpeg`.
    pub content_type: String,
    /// `/api/v1/files/{id}/content`
    pub content_url: String,
}

/// The `Content-Type` for a file name, from its extension.
///
/// An allow-list: only the book and audio formats get their own type; every other name,
/// including `.html`, `.xhtml`, `.svg`, `.js` and `.xml` (which a browser would show as a page
/// or run script from, on our origin), is `application/octet-stream`, which
/// [`disposition_for`] also forces to download.
pub(crate) fn content_type_for(path: &str) -> &'static str {
    if path.to_ascii_lowercase().ends_with(".fb2.zip") {
        return "application/fb2+zip";
    }
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("epub") => "application/epub+zip",
        Some("pdf") => "application/pdf",
        Some("mp3") => "audio/mpeg",
        Some("m4b" | "m4a") => "audio/mp4",
        Some("flac") => "audio/flac",
        Some("ogg" | "opus") => "audio/ogg",
        Some("cbz") => "application/vnd.comicbook+zip",
        Some("cbr") => "application/vnd.comicbook-rar",
        Some("cb7") => "application/x-cb7",
        Some("cbt") => "application/x-cbt",
        Some("zip") => "application/zip",
        Some("rar") => "application/vnd.rar",
        Some("7z") => "application/x-7z-compressed",
        Some("tar") => "application/x-tar",
        Some("mobi") => "application/x-mobipocket-ebook",
        Some("azw" | "azw3" | "kf8") => "application/vnd.amazon.ebook",
        Some("fb2") => "application/x-fictionbook+xml",
        _ => "application/octet-stream",
    }
}

/// The `Content-Disposition` of a file download: `attachment` when asked for, and always for a
/// type we do not know (`application/octet-stream`), so such a file is saved and never shown.
pub(crate) fn disposition_for(content_type: &str, download: bool, name: &str) -> String {
    content_disposition(download || content_type == "application/octet-stream", name)
}

/// The files of an item in play order.
#[utoipa::path(
    get, path = "/api/v1/items/{id}/files", operation_id = "list_item_files", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id (from `GET /api/v1/works/{id}`)")),
    responses(
        (status = 200, body = Vec<FileInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(item_id): ApiPath<i64>,
) -> Result<axum::Json<Vec<FileInfo>>, ApiError> {
    crate::access::require_item(&state, &user.access, item_id).await?;
    let files = items::files(&state.db, item_id).await?;
    Ok(axum::Json(
        files
            .into_iter()
            .map(|f| FileInfo {
                content_type: content_type_for(&f.path).to_owned(),
                content_url: format!("/api/v1/files/{}/content", f.id),
                id: f.id,
                missing: f.missing_since.is_some(),
                size: f.size,
                track_no: f.track_no,
                duration_s: f.duration_s,
                path: f.path,
            })
            .collect(),
    ))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContentQuery {
    /// `1` to ask for a download (`Content-Disposition: attachment`). Without it, audio and PDF
    /// are shown inline, and so is EPUB for the web reader.
    download: Option<String>,
}

/// The bytes of a file.
///
/// Supports `Range` (one range: `206` with `Content-Range`; `416` when it
/// does not fit), `If-Range`, `ETag` / `If-None-Match` and `Last-Modified` /
/// `If-Modified-Since`. Works as `<audio src>` with the session cookie.
#[utoipa::path(
    get, path = "/api/v1/files/{id}/content", operation_id = "get_file_content", tag = "items",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "File id (from `GET /api/v1/items/{id}/files`)"), ContentQuery),
    responses(
        (status = 200, description = "The whole file", content_type = "application/octet-stream", body = Binary),
        (status = 206, description = "The requested byte range", content_type = "application/octet-stream", body = Binary),
        (status = 304, description = "Unchanged since `If-None-Match` / `If-Modified-Since`"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "The stored path leads outside the library folder (`path_outside_library`)", body = ErrorBody),
        (status = 404, description = "No such file, or it is not on disk (`file_missing`)", body = ErrorBody),
        (status = 416, description = "The range does not fit the file (`range_not_satisfiable`); `Content-Range: bytes */size`", body = ErrorBody),
    )
)]
pub(crate) async fn content(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(file_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<ContentQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let download = matches!(query.download.as_deref(), Some("1" | "true"));
    serve_item_file(&state, &user.access, file_id, download, &headers).await
}

/// Stream a file of the library (`Range`, `ETag`, ...). Shared by the REST route and the OPDS
/// download route, which differ only in how the caller signs in.
pub(crate) async fn serve_item_file(
    state: &AppState,
    access: &db::access::Access,
    file_id: i64,
    download: bool,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    crate::access::require_file(state, access, file_id).await?;
    let file = items::get_file(&state.db, file_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such file."))?;
    let missing = || {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "file_missing",
            "The file is not on disk (moved or deleted). Run a scan.",
        )
    };
    if file.missing_since.is_some() {
        return Err(missing());
    }
    let library = libraries::get(&state.db, file.library_id)
        .await?
        .ok_or_else(|| ApiError::internal("a file belongs to a library that does not exist"))?;
    let opened = open_in_root(Path::new(&library.root), &file.path)
        .await
        .map_err(|e| match e {
            ResolveError::Missing => missing(),
            other => other.into(),
        })?;

    let content_type = content_type_for(&file.path);
    let name = Path::new(&file.path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    serve_file(
        opened,
        headers,
        &ServeOptions {
            content_type,
            disposition: Some(disposition_for(content_type, download, name)),
            cache_control: "private, no-cache",
        },
    )
    .await
}
