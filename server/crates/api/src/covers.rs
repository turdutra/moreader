//! Cover images: `GET /api/v1/works/{id}/cover`, the full image or a cached thumbnail.
//!
//! The image files are in `<config>/covers/` (see [`db::covers`]). The first request for a
//! thumbnail decodes the cover, scales it to [`THUMBNAIL_WIDTH`] pixels wide and saves it as a
//! JPEG next to the original (`<work_id>.thumb.jpg`); later requests just serve that file. It is
//! made again if the original is newer. If the image cannot be decoded, the original is served,
//! and a marker file remembers that (for this version of the original) so the broken image is not
//! decoded again on every request. Files are opened with [`open_in_root`], which refuses a symlink
//! that leads out of the config folder.

use std::path::Path;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use db::covers::{self, Cover, Flush};
use image::{ImageReader, Limits};
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

use crate::error::{ApiError, ApiPath, ApiQuery, ErrorBody};
use crate::resize;
use crate::serve::{ResolveError, ServeOptions, open_in_root, open_in_root_blocking, serve_file};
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

/// Decode the image in `original`, scale it down and encode it as a JPEG. Blocking.
fn encode_thumbnail(original: std::fs::File) -> Result<Vec<u8>, String> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_000);
    limits.max_image_height = Some(16_000);
    // A cover too big to decode within the budget is served as it is.
    limits.max_alloc = Some(resize::BUDGET_BYTES);
    let mut reader = ImageReader::new(std::io::BufReader::new(original))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    reader.limits(limits);
    let decoded = reader.decode().map_err(|e| e.to_string())?;
    let (w, h) = (decoded.width(), decoded.height());
    let (width, height) = if w > THUMBNAIL_WIDTH {
        (THUMBNAIL_WIDTH, resize::height_for(w, h, THUMBNAIL_WIDTH))
    } else {
        (w, h)
    };
    let scaled = resize::flatten_scaled(&decoded, width, height);
    drop(decoded);
    resize::encode(scaled, THUMBNAIL_QUALITY)
}

/// The size and modification time of an original: what a thumbnail job read, and what it must
/// still be when the job is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified_nanos: u128,
}

impl Stamp {
    fn of(meta: &std::fs::Metadata) -> Self {
        Self {
            len: meta.len(),
            modified_nanos: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos()),
        }
    }

    /// What the `.thumb.failed` marker holds.
    fn text(self) -> String {
        format!("{}-{}", self.len, self.modified_nanos)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Thumbnail {
    /// The thumbnail file is there and matches the original that was read.
    Ready,
    /// The image cannot be decoded (now, or a marker says it could not before).
    Failed,
    /// The original was replaced while the thumbnail was made; the thumbnail was deleted.
    Stale,
}

/// Make the thumbnail of `original` (an already opened, verified file; `original_path` is where
/// it lives, to see whether it is replaced meanwhile). Blocking.
///
/// - A thumbnail at least as new as the original is kept.
/// - If `failed` holds the stamp of this very original, decoding failed before: it is not tried
///   again until the original changes.
/// - After the thumbnail is written the original must still have the size and modification time
///   that were read at the start. If not (a new cover was stored meanwhile and may already have
///   cleared the old thumbnail), the thumbnail just written is stale and is deleted.
///
/// `after_write` runs between writing and that last check (tests replace the original there).
fn thumbnail_job(
    original: std::fs::File,
    original_path: &Path,
    dest: &Path,
    failed: &Path,
    after_write: impl FnOnce(),
) -> Thumbnail {
    let Ok(meta) = original.metadata() else {
        return Thumbnail::Failed;
    };
    let stamp = Stamp::of(&meta);
    let fresh = matches!(
        (mtime(dest), meta.modified()),
        (Some(thumb), Ok(orig)) if thumb >= orig
    );
    if fresh {
        return Thumbnail::Ready;
    }
    if std::fs::read_to_string(failed).is_ok_and(|text| text == stamp.text()) {
        return Thumbnail::Failed;
    }
    let jpeg = match encode_thumbnail(original) {
        Ok(jpeg) => jpeg,
        Err(e) => {
            tracing::warn!(path = %original_path.display(), error = %e, "cannot make a cover thumbnail");
            let _ = covers::write_atomic(failed, stamp.text().as_bytes(), Flush::Later);
            return Thumbnail::Failed;
        }
    };
    if let Err(e) = covers::write_atomic(dest, &jpeg, Flush::Later) {
        tracing::warn!(error = %e, "cannot write a cover thumbnail");
        return Thumbnail::Failed;
    }
    after_write();
    let unchanged = std::fs::metadata(original_path).is_ok_and(|now| Stamp::of(&now) == stamp);
    if !unchanged {
        let _ = std::fs::remove_file(dest);
        return Thumbnail::Stale;
    }
    // It works now (the original changed since a failure was noted): forget the old failure.
    let _ = std::fs::remove_file(failed);
    Thumbnail::Ready
}

/// When the file was written; `None` if it is not there or empty (cut short by a power cut).
fn mtime(path: &Path) -> Option<std::time::SystemTime> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.len() > 0)?;
    meta.modified().ok()
}

/// The thumbnail of `cover`, if there is one at least as new as the cover. Blocking. Almost every
/// request ends here: it does not wait behind the decodes of others, and takes one trip to the
/// blocking threads for the two files.
fn ready_thumbnail(
    config_dir: &Path,
    cover: &Cover,
) -> Result<Option<std::fs::File>, ResolveError> {
    // Empty: cut short by a power cut.
    let written = |file: &std::fs::File| {
        let meta = file.metadata().ok().filter(|m| m.len() > 0)?;
        meta.modified().ok()
    };
    let original = open_in_root_blocking(config_dir, &cover.path)?;
    let thumb = open_in_root_blocking(config_dir, &covers::thumbnail_relative(cover.work_id));
    Ok(thumb.ok().filter(
        |thumb| matches!((written(thumb), written(&original)), (Some(t), Some(o)) if t >= o),
    ))
}

/// Make sure the thumbnail of `cover` exists and is up to date. Returns false if it could not be
/// made (the caller serves the original).
async fn ensure_thumbnail(state: &AppState, cover: &Cover, original: tokio::fs::File) -> bool {
    let config_dir = state.config_dir();
    let dest = covers::thumbnail_path(config_dir, cover.work_id);
    let failed = covers::thumbnail_failed_path(config_dir, cover.work_id);
    let original_path = config_dir.join(&cover.path);
    let original = original.into_std().await;
    // At most a couple of decodes at once: a grid of covers asks for dozens together. The pages of a
    // comic that somebody opens meanwhile go first.
    let turn = state.decoding.turn(false).await;
    let job = state.decoding.job().await;
    // The freshness check is also inside the job, so requests that waited for another one's
    // result reuse it.
    let job = tokio::task::spawn_blocking(move || {
        // Held until the decoder is done, even if the client has gone meanwhile.
        let _held = (turn, job);
        thumbnail_job(original, &original_path, &dest, &failed, || {})
    });
    match job.await {
        Ok(outcome) => outcome == Thumbnail::Ready,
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
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<CoverQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    // Also a gone work the user keeps something on: its Journal entry shows the cover.
    let visible = user.access.can_access_own_work(&state.db, work_id).await?;
    serve_cover(
        &state,
        visible,
        work_id,
        query.size.unwrap_or_default(),
        &headers,
    )
    .await
}

/// The cover of a work (full or thumbnail). Shared by the REST route and the OPDS cover route,
/// which say whether the user may see the work.
pub(crate) async fn serve_cover(
    state: &AppState,
    visible: bool,
    work_id: i64,
    size: CoverSize,
    headers: &HeaderMap,
) -> Result<Response, ApiError> {
    let no_cover = || ApiError::new(StatusCode::NOT_FOUND, "no_cover", "This work has no cover.");
    // A work the user may not see answers exactly like a work without a cover (or none at all).
    if !visible {
        return Err(no_cover());
    }
    let cover = covers::get(&state.db, work_id)
        .await?
        .ok_or_else(no_cover)?;
    let config_dir = state.config_dir();
    let open = |relative: String| async move { open_in_root(config_dir, &relative).await };
    let original_error = |e: ResolveError| match e {
        ResolveError::Missing => no_cover(),
        other => other.into(),
    };
    let request_headers = headers;
    let serve = |file: tokio::fs::File, content_type: &'static str| async move {
        serve_file(
            file,
            request_headers,
            &ServeOptions {
                content_type,
                disposition: None,
                cache_control: CACHE_CONTROL,
            },
        )
        .await
    };

    if matches!(size, CoverSize::Thumb) {
        let (dir, wanted) = (config_dir.to_owned(), cover.clone());
        let ready = tokio::task::spawn_blocking(move || ready_thumbnail(&dir, &wanted))
            .await
            .map_err(ApiError::internal)?
            .map_err(original_error)?;
        if let Some(thumb) = ready {
            return serve(tokio::fs::File::from_std(thumb), "image/jpeg").await;
        }
        let original = open(cover.path.clone()).await.map_err(original_error)?;
        if ensure_thumbnail(state, &cover, original).await {
            match open(covers::thumbnail_relative(work_id)).await {
                Ok(thumb) => return serve(thumb, "image/jpeg").await,
                // Deleted meanwhile: the original will do.
                Err(ResolveError::Missing) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    let file = open(cover.path.clone()).await.map_err(original_error)?;
    serve(file, covers::mime_for_path(&cover.path)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        RgbaImage::from_pixel(w, h, [10, 20, 30, 255].into())
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    struct Paths {
        _dir: tempfile::TempDir,
        original: std::path::PathBuf,
        dest: std::path::PathBuf,
        failed: std::path::PathBuf,
    }

    fn paths(original_bytes: &[u8]) -> Paths {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("1.png");
        std::fs::write(&original, original_bytes).unwrap();
        Paths {
            dest: dir.path().join("1.thumb.jpg"),
            failed: dir.path().join("1.thumb.failed"),
            original,
            _dir: dir,
        }
    }

    fn run(p: &Paths, after_write: impl FnOnce()) -> Thumbnail {
        let file = std::fs::File::open(&p.original).unwrap();
        thumbnail_job(file, &p.original, &p.dest, &p.failed, after_write)
    }

    #[test]
    fn a_thumbnail_is_made_and_reused() {
        let p = paths(&png_bytes(900, 600));
        assert_eq!(run(&p, || {}), Thumbnail::Ready);
        let made = std::fs::metadata(&p.dest).unwrap().modified().unwrap();
        assert!(!p.failed.exists());
        assert_eq!(run(&p, || panic!("not made again")), Thumbnail::Ready);
        assert_eq!(
            std::fs::metadata(&p.dest).unwrap().modified().unwrap(),
            made
        );
    }

    #[test]
    fn an_empty_thumbnail_is_made_again() {
        let p = paths(&png_bytes(900, 600));
        std::fs::write(&p.dest, b"").unwrap(); // newer than the original
        assert_eq!(run(&p, || {}), Thumbnail::Ready);
        assert!(std::fs::metadata(&p.dest).unwrap().len() > 0);
    }

    #[test]
    fn a_thumbnail_made_from_an_original_that_was_replaced_meanwhile_is_deleted() {
        let p = paths(&png_bytes(900, 600));
        let outcome = run(&p, || {
            // A new cover is stored while the job is busy (different size, so a different stamp).
            std::fs::write(&p.original, png_bytes(800, 800)).unwrap();
        });
        assert_eq!(outcome, Thumbnail::Stale);
        assert!(!p.dest.exists(), "the stale thumbnail must not stay");
        // The next request makes a good one from the new original.
        assert_eq!(run(&p, || {}), Thumbnail::Ready);
        let thumb = image::open(&p.dest).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (300, 300));
    }

    #[test]
    fn a_replacement_with_the_same_size_but_a_new_mtime_is_also_noticed() {
        let bytes = png_bytes(900, 600);
        let p = paths(&bytes);
        let outcome = run(&p, || {
            let file = std::fs::File::options()
                .write(true)
                .open(&p.original)
                .unwrap();
            file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
                .unwrap();
        });
        assert_eq!(outcome, Thumbnail::Stale);
        assert!(!p.dest.exists());
    }

    #[test]
    fn a_broken_image_is_decoded_once_per_version_of_the_original() {
        let p = paths(&[b'x'; 4000]);
        assert_eq!(run(&p, || {}), Thumbnail::Failed);
        assert!(p.failed.exists(), "the failure is remembered");
        assert!(!p.dest.exists());

        // Prove the second request does not decode: put a good image in place that has the same
        // size and mtime as the broken one, and the marker still wins.
        let broken_meta = std::fs::metadata(&p.original).unwrap();
        let mut same_size = png_bytes(10, 10);
        assert!(same_size.len() < 4000);
        same_size.resize(broken_meta.len() as usize, 0);
        assert_eq!(same_size.len() as u64, broken_meta.len());
        std::fs::write(&p.original, &same_size).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&p.original)
            .unwrap()
            .set_modified(broken_meta.modified().unwrap())
            .unwrap();
        assert_eq!(run(&p, || {}), Thumbnail::Failed, "not decoded again");
        assert!(!p.dest.exists());

        // A new version of the original (another mtime) is tried again.
        std::fs::File::options()
            .write(true)
            .open(&p.original)
            .unwrap()
            .set_modified(broken_meta.modified().unwrap() + std::time::Duration::from_secs(3))
            .unwrap();
        assert_eq!(run(&p, || {}), Thumbnail::Ready);
        assert!(p.dest.exists());
        assert!(!p.failed.exists(), "the old failure is forgotten");
    }
}
