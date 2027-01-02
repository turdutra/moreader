//! Fonts of one's own for the reader (ADR 0039 slice 7): `/api/v1/me/fonts`. Only your own. The
//! files are `<config>/fonts/<user>/<id>.<format>`; the name never comes from the client's path.

use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::fonts::{self, Font};
use domain::font::{self, FontFormat};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::serve::{none_match, open_in_root};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

/// The largest font.
const MAX_FONT_BYTES: usize = 5 * 1024 * 1024;

/// A font of yours.
#[derive(Debug, Serialize, ToSchema)]
pub struct FontInfo {
    pub id: i64,
    /// The family name from the font, or from the file's name; unique among your fonts.
    pub name: String,
    /// `ttf`, `otf` or `woff2`.
    pub format: String,
    /// Bytes.
    pub size: i64,
    pub created_at: i64,
}

impl From<Font> for FontInfo {
    fn from(f: Font) -> Self {
        Self {
            id: f.id,
            name: f.name,
            format: f.format,
            size: f.size,
            created_at: f.created_at,
        }
    }
}

/// What the multipart body looks like (documentation only).
#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct FontUpload {
    /// A TTF, OTF or WOFF2 file, at most 5 MiB.
    #[schema(format = Binary)]
    pub file: String,
}

fn user_dir(user_id: i64) -> String {
    format!("fonts/{user_id}")
}

fn font_path(user_id: i64, id: i64, format: &str) -> String {
    format!("{}/{id}.{format}", user_dir(user_id))
}

/// Delete the fonts of a user who is gone (the rows went with the user).
pub(crate) async fn remove_of_user(config_dir: &Path, user_id: i64) {
    let dir = config_dir.join(user_dir(user_id));
    match tokio::fs::remove_dir_all(&dir).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(%error, user_id, "could not remove the fonts of a deleted user")
        }
    }
}

fn too_large() -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "font_too_large",
        "A font can be at most 5 MB.",
    )
}

fn no_such_font() -> ApiError {
    ApiError::not_found("No such font.")
}

/// Your fonts.
#[utoipa::path(
    get, path = "/api/v1/me/fonts", operation_id = "list_my_fonts", tag = "fonts",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<FontInfo>),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<FontInfo>>, ApiError> {
    let rows = fonts::list(&state.db, user.id).await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// The `file` part of the upload: its bytes and its file name.
async fn read_upload(mut multipart: Multipart) -> Result<(Vec<u8>, String), ApiError> {
    let bad = |status| {
        if status == StatusCode::PAYLOAD_TOO_LARGE {
            too_large()
        } else {
            ApiError::bad_request(
                "invalid_request",
                "The upload is not valid multipart/form-data.",
            )
        }
    };
    while let Some(field) = multipart.next_field().await.map_err(|e| bad(e.status()))? {
        if field.name() == Some("file") {
            let name = field.file_name().unwrap_or_default().to_owned();
            let data = field.bytes().await.map_err(|e| bad(e.status()))?;
            if data.len() > MAX_FONT_BYTES {
                return Err(too_large());
            }
            return Ok((data.to_vec(), name));
        }
    }
    Err(ApiError::bad_request(
        "invalid_request",
        "Send the font in a multipart part named `file`.",
    ))
}

/// The name of a font whose file says none: the file's name without folders and ending.
fn name_from_file(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
    font::safe_name(stem).unwrap_or_else(|| "Font".to_owned())
}

/// Upload a font. At most 10 per account.
#[utoipa::path(
    post, path = "/api/v1/me/fonts", operation_id = "upload_my_font", tag = "fonts",
    security(("bearer" = []), ("cookie" = [])),
    request_body(content = FontUpload, content_type = "multipart/form-data"),
    responses(
        (status = 201, body = FontInfo),
        (status = 400, description = "No `file` part (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 409, description = "You have 10 fonts (`too_many_fonts`)", body = ErrorBody),
        (status = 413, description = "More than 5 MiB (`font_too_large`)", body = ErrorBody),
        (status = 415, description = "Not a TTF, OTF or WOFF2 font (`unsupported_font`)", body = ErrorBody),
    )
)]
pub(crate) async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    multipart: Multipart,
) -> Result<(StatusCode, Json<FontInfo>), ApiError> {
    let (bytes, file_name) = read_upload(multipart).await?;
    let found = font::inspect(&bytes).ok_or_else(|| {
        ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_font",
            "This is not a TTF, OTF or WOFF2 font that can be read.",
        )
    })?;
    let name = found.family.unwrap_or_else(|| name_from_file(&file_name));
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let size = i64::try_from(bytes.len()).map_err(ApiError::internal)?;
    let format = found.format.as_str();
    let row = fonts::insert(&state.db, user.id, &name, format, size, &digest, unix_now())
        .await?
        .ok_or_else(|| {
            ApiError::conflict("too_many_fonts", "You have 10 fonts. Delete one first.")
        })?;
    let dir: PathBuf = state.config_dir().join(user_dir(user.id));
    let path = state.config_dir().join(font_path(user.id, row.id, format));
    let written = async {
        tokio::fs::create_dir_all(&dir).await?;
        tokio::fs::write(&path, &bytes).await
    }
    .await;
    if let Err(error) = written {
        // As much of it as fitted on a full disk: nobody would delete it later.
        tokio::fs::remove_file(&path).await.ok();
        fonts::delete(&state.db, user.id, row.id).await?;
        return Err(ApiError::internal(error));
    }
    Ok((StatusCode::CREATED, Json(row.into())))
}

/// Delete a font of yours.
#[utoipa::path(
    delete, path = "/api/v1/me/fonts/{id}", operation_id = "delete_my_font", tag = "fonts",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Font id")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such font", body = ErrorBody),
    )
)]
pub(crate) async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
) -> Result<StatusCode, ApiError> {
    let row = fonts::get(&state.db, user.id, id)
        .await?
        .ok_or_else(no_such_font)?;
    fonts::delete(&state.db, user.id, id).await?;
    let path = state.config_dir().join(font_path(user.id, id, &row.format));
    if let Err(error) = tokio::fs::remove_file(path).await
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, id, "could not remove a deleted font");
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The bytes of a font of yours. It never changes, so it can be kept for a year.
#[utoipa::path(
    get, path = "/api/v1/me/fonts/{id}/file", operation_id = "get_my_font_file", tag = "fonts",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Font id")),
    responses(
        (status = 200, description = "The font (`font/ttf`, `font/otf` or `font/woff2`)", body = crate::files::Binary, content_type = "font/woff2"),
        (status = 304, description = "You have it (`If-None-Match`)"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such font", body = ErrorBody),
    )
)]
pub(crate) async fn file(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let row = fonts::get(&state.db, user.id, id)
        .await?
        .ok_or_else(no_such_font)?;
    let format = FontFormat::parse(&row.format).ok_or_else(no_such_font)?;
    let etag = format!("\"{}\"", row.sha256);
    let known = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| none_match(v, &etag));
    let mut response = if known {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let mut file = open_in_root(state.config_dir(), &font_path(user.id, id, &row.format))
            .await
            .map_err(|_| no_such_font())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .await
            .map_err(ApiError::internal)?;
        let mut response = bytes.into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(format.mime()),
        );
        response
    };
    let h = response.headers_mut();
    h.insert(
        header::ETAG,
        HeaderValue::from_str(&etag).map_err(ApiError::internal)?,
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

/// The `DefaultBodyLimit` layer of the upload (the font plus the multipart framing).
pub(crate) fn upload_limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(MAX_FONT_BYTES + 64 * 1024)
}
