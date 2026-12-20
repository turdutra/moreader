//! Cover images: `GET /api/v1/works/{id}/cover`, the full image or a cached thumbnail.
//!
//! The image files are in `<config>/covers/` (see [`db::covers`]). The first request for a
//! thumbnail decodes the cover, scales it to [`THUMBNAIL_WIDTH`] pixels wide and saves it as a
//! JPEG next to the original (`<work_id>.thumb.jpg`); later requests just serve that file. It is
//! made again if the original is newer. If the image cannot be decoded, the original is served.

use std::path::Path;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use db::covers::{self, Cover};
use image::{DynamicImage, ImageReader, Limits, RgbaImage, imageops::FilterType};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::serve::{ResolveError, ServeOptions, resolve_in_root, serve_file};
use crate::session::AuthUser;
use crate::state::AppState;

/// Width of thumbnails in pixels (images that are narrower are not enlarged).
pub const THUMBNAIL_WIDTH: u32 = 300;
const THUMBNAIL_QUALITY: u8 = 82;
/// Covers are revalidated with their `ETag` after an hour.
const CACHE_CONTROL: &str = "private, max-age=3600";

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum CoverSize {
    /// A JPEG about 300 pixels wide.
    Thumb,
    /// The image as stored.
    #[default]
    Full,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CoverQuery {
    /// `thumb` (about 300 px wide, JPEG) or `full` (default).
    pub(crate) size: Option<CoverSize>,
}

/// Decode `original`, scale it down and write the JPEG thumbnail to `dest`. Blocking.
fn make_thumbnail(original: &Path, dest: &Path) -> Result<(), String> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_000);
    limits.max_image_height = Some(16_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    let mut reader = ImageReader::open(original)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    reader.limits(limits);
    let decoded = reader.decode().map_err(|e| e.to_string())?;
    let scaled = if decoded.width() > THUMBNAIL_WIDTH {
        decoded.resize(THUMBNAIL_WIDTH, u32::MAX, FilterType::Triangle)
    } else {
        decoded
    };
    // JPEG has no transparency: put the image on white instead of letting alpha turn black.
    let rgba = scaled.to_rgba8();
    let mut flat = RgbaImage::from_pixel(rgba.width(), rgba.height(), [255, 255, 255, 255].into());
    image::imageops::overlay(&mut flat, &rgba, 0, 0);
    let rgb = DynamicImage::ImageRgba8(flat).to_rgb8();

    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, THUMBNAIL_QUALITY);
    DynamicImage::ImageRgb8(rgb)
        .write_with_encoder(encoder)
        .map_err(|e| e.to_string())?;
    covers::write_atomic(dest, &jpeg).map_err(|e| e.to_string())
}

fn mtime(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Make sure the thumbnail of `cover` exists and is up to date. Returns false if it could not be
/// made (the caller serves the original).
async fn ensure_thumbnail(state: &AppState, cover: &Cover, original: &Path) -> bool {
    let dest = covers::thumbnail_path(state.config_dir(), cover.work_id);
    let (original, dest_for_job) = (original.to_owned(), dest.clone());
    // At most a couple of decodes at once: a grid of covers asks for dozens together.
    let Ok(_permit) = state.thumbnail_gate.acquire().await else {
        return false;
    };
    let job = tokio::task::spawn_blocking(move || {
        // Checked inside the gate, so requests that waited for another one's result reuse it.
        let fresh = matches!(
            (mtime(&dest_for_job), mtime(&original)),
            (Some(thumb), Some(orig)) if thumb >= orig
        );
        if fresh {
            return Ok(());
        }
        make_thumbnail(&original, &dest_for_job)
    });
    match job.await {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            tracing::warn!(work_id = cover.work_id, error = %e, "cannot make a cover thumbnail");
            false
        }
        Err(e) => {
            tracing::error!(error = %e, "thumbnail task failed");
            false
        }
    }
}

/// The cover of a work.
///
/// Cache validators (`ETag`, `Last-Modified`) are sent, so browsers
/// revalidate with `If-None-Match` and get 304. Works as `<img src>` with the session cookie.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/cover", operation_id = "get_cover", tag = "works",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id"), CoverQuery),
    responses(
        (status = 200, description = "The image (`image/jpeg`, `image/png`, `image/webp` or `image/gif`)",
            content_type = "image/*", body = crate::files::Binary),
        (status = 304, description = "Unchanged since `If-None-Match` / `If-Modified-Since`"),
        (status = 400, description = "Bad `size` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work, or it has no cover (`no_cover`)", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    _user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<CoverQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    serve_cover(&state, work_id, query.size.unwrap_or_default(), &headers).await
}

/// The cover of a work (full or thumbnail). Shared by the REST route and the OPDS cover route.
pub(crate) async fn serve_cover(
    state: &AppState,
    work_id: i64,
    size: CoverSize,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let no_cover = || ApiError::new(StatusCode::NOT_FOUND, "no_cover", "This work has no cover.");
    let cover = covers::get(&state.db, work_id)
        .await?
        .ok_or_else(no_cover)?;
    let original = match resolve_in_root(state.config_dir(), &cover.path).await {
        Ok(path) => path,
        Err(ResolveError::Missing) => return Err(no_cover()),
        Err(e) => return Err(e.into()),
    };

    let (path, content_type) = match size {
        CoverSize::Full => (original, covers::mime_for_path(&cover.path)),
        CoverSize::Thumb => {
            if ensure_thumbnail(state, &cover, &original).await {
                (
                    covers::thumbnail_path(state.config_dir(), work_id),
                    "image/jpeg",
                )
            } else {
                (original, covers::mime_for_path(&cover.path))
            }
        }
    };
    let file = tokio::fs::File::open(&path).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            no_cover()
        } else {
            ApiError::internal(e)
        }
    })?;
    serve_file(
        file,
        headers,
        &ServeOptions {
            content_type,
            disposition: None,
            cache_control: CACHE_CONTROL,
        },
    )
    .await
}
