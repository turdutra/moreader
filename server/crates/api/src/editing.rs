//! Editing works by hand (admin): fields, the cover, merging two works into one and splitting an
//! item off into its own work.
//!
//! A field that is edited here becomes *locked*: metadata from the providers never changes it
//! (see [`db::edit`]). `unlock` lists fields to hand back to the matcher.

use std::io::Cursor;

use axum::Json;
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::StatusCode;
use db::edit::{self, SeriesPatch, WorkPatch};
use image::{ImageFormat, ImageReader};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::serve::open_in_root;
use crate::session::{AdminUser, AuthUser};
use crate::state::{AppState, unix_now};
use crate::works::{WorkDetail, load_detail};

const MAX_TITLE_CHARS: usize = 500;
const MAX_DESCRIPTION_CHARS: usize = 20_000;
const MAX_NAME_CHARS: usize = 300;
const MAX_PEOPLE: usize = 50;
/// The biggest cover that can be uploaded: 8 MiB.
pub const MAX_COVER_UPLOAD: usize = 8 * 1024 * 1024;
const MAX_COVER_PIXELS: u32 = 16_000;
const MAX_MERGE: usize = 50;

/// A field that may be absent (leave it), `null` (clear it) or a value (set it).
fn nullable<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// A series and the position in it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SeriesEdit {
    pub name: String,
    /// Position in the series (can be fractional, e.g. 2.5).
    pub index: Option<f64>,
}

/// What to change on a work. A field that is left out stays as it is; `null` clears the fields
/// that can be empty. Every field that is set becomes locked.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkEdit {
    /// 1 to 500 characters.
    pub title: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub subtitle: Option<Option<String>>,
    /// Plain text.
    #[serde(default, deserialize_with = "nullable")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(value_type = Option<SeriesEdit>, nullable = true)]
    pub series: Option<Option<SeriesEdit>>,
    /// Language code such as `en` or `pt-br`.
    #[serde(default, deserialize_with = "nullable")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub language: Option<Option<String>>,
    /// ISBN-10 or ISBN-13 (hyphens allowed); stored as ISBN-13.
    #[serde(default, deserialize_with = "nullable")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub isbn: Option<Option<String>>,
    /// Audible/Amazon ASIN (10 letters and digits).
    #[serde(default, deserialize_with = "nullable")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub asin: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[schema(value_type = Option<i64>, nullable = true)]
    pub published_year: Option<Option<i64>>,
    /// All the authors, in order. Replaces the list; an empty list removes them.
    pub authors: Option<Vec<String>>,
    /// All the narrators, in order.
    pub narrators: Option<Vec<String>>,
    /// Comics: how the reader turns pages (`ltr`, `rtl`, or `webtoon` for one long scroll).
    /// Locked when set: neither a rescan nor a match replaces it.
    pub reading_direction: Option<crate::series::ReadingDirection>,
    /// The genres, as slugs, at most 5. Replaces the list.
    pub genres: Option<Vec<String>>,
    /// The tags, at most 15 of 60 characters. Replaces the list.
    pub tags: Option<Vec<String>>,
    /// Fields to unlock (hand back to metadata matching), from `title`, `subtitle`,
    /// `description`, `series`, `language`, `isbn`, `asin`, `published_year`, `authors`,
    /// `narrators`, `cover`, `genres`, `tags`,
    /// `reading_direction` (which also drops the chosen value: the match and the file say it again). Wins over a lock caused by editing the same field in this request.
    pub unlock: Option<Vec<String>>,
}

impl WorkEdit {
    /// Does the edit name genres or tags (to set or to unlock) and nothing else? Only that is for
    /// who may identify books (ADR 0036).
    fn only_genres_and_tags(&self) -> bool {
        // Spelled out: a new field has to be decided here.
        let Self {
            title,
            subtitle,
            description,
            series,
            language,
            isbn,
            asin,
            published_year,
            authors,
            narrators,
            reading_direction,
            genres,
            tags,
            unlock,
        } = self;
        let others = title.is_some()
            || subtitle.is_some()
            || description.is_some()
            || series.is_some()
            || language.is_some()
            || isbn.is_some()
            || asin.is_some()
            || published_year.is_some()
            || authors.is_some()
            || narrators.is_some()
            || reading_direction.is_some();
        !others
            && (genres.is_some() || tags.is_some() || unlock.is_some())
            && unlock
                .iter()
                .flatten()
                .all(|f| matches!(f.as_str(), "genres" | "tags"))
    }
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::bad_request("invalid_request", message)
}

/// A text of 1..=max characters, trimmed.
fn required(name: &str, text: &str, max: usize) -> Result<String, ApiError> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > max {
        return Err(invalid(format!("{name} must have 1 to {max} characters.")));
    }
    Ok(text.to_owned())
}

/// A text of at most `max` characters, trimmed; empty means "clear it".
fn optional(name: &str, text: Option<String>, max: usize) -> Result<Option<String>, ApiError> {
    let Some(text) = text else { return Ok(None) };
    let text = text.trim().to_owned();
    if text.chars().count() > max {
        return Err(invalid(format!(
            "{name} can have at most {max} characters."
        )));
    }
    Ok((!text.is_empty()).then_some(text))
}

fn names(name: &str, list: Vec<String>) -> Result<Vec<String>, ApiError> {
    if list.len() > MAX_PEOPLE {
        return Err(invalid(format!(
            "{name} can have at most {MAX_PEOPLE} names."
        )));
    }
    list.into_iter()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .map(|n| {
            if n.chars().count() > MAX_NAME_CHARS {
                Err(invalid(format!(
                    "A name in {name} is longer than {MAX_NAME_CHARS} characters."
                )))
            } else {
                Ok(n)
            }
        })
        .collect()
}

/// Check an edit and turn it into what [`db::edit::apply`] takes: the patch and the fields to
/// unlock. Pure, so every rule has a unit test.
pub(crate) fn build_patch(req: WorkEdit) -> Result<(WorkPatch, Vec<String>), ApiError> {
    let mut patch = WorkPatch::default();
    if let Some(title) = req.title {
        patch.title = Some(required("title", &title, MAX_TITLE_CHARS)?);
    }
    if let Some(v) = req.subtitle {
        patch.subtitle = Some(optional("subtitle", v, MAX_TITLE_CHARS)?);
    }
    if let Some(v) = req.description {
        patch.description = Some(optional("description", v, MAX_DESCRIPTION_CHARS)?);
    }
    if let Some(v) = req.series {
        patch.series = Some(match v {
            None => None,
            Some(s) => {
                let name = required("series name", &s.name, MAX_NAME_CHARS)?;
                if s.index
                    .is_some_and(|i| !i.is_finite() || !(0.0..=100_000.0).contains(&i))
                {
                    return Err(invalid(
                        "The series position must be a number from 0 to 100000.",
                    ));
                }
                Some(SeriesPatch {
                    name,
                    index: s.index,
                })
            }
        });
    }
    if let Some(v) = req.language {
        let language = optional("language", v, 16)?.map(|l| l.to_ascii_lowercase());
        if language
            .as_deref()
            .is_some_and(|l| !l.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        {
            return Err(invalid("The language is a code such as `en` or `pt-br`."));
        }
        patch.language = Some(language);
    }
    if let Some(v) = req.isbn {
        patch.isbn = Some(match optional("isbn", v, 40)? {
            None => None,
            Some(text) => Some(metadata::isbn::to_isbn13(&text).ok_or_else(|| {
                ApiError::bad_request("invalid_isbn", "That is not a valid ISBN-10 or ISBN-13.")
            })?),
        });
    }
    if let Some(v) = req.asin {
        let asin = optional("asin", v, 10)?.map(|a| a.to_ascii_uppercase());
        if asin
            .as_deref()
            .is_some_and(|a| a.len() != 10 || !a.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            return Err(ApiError::bad_request(
                "invalid_asin",
                "An ASIN has 10 letters and digits.",
            ));
        }
        patch.asin = Some(asin);
    }
    if let Some(v) = req.published_year {
        if v.is_some_and(|y| !(1..=2200).contains(&y)) {
            return Err(invalid("The year must be between 1 and 2200."));
        }
        patch.published_year = Some(v);
    }
    if let Some(list) = req.authors {
        patch.authors = Some(names("authors", list)?);
    }
    if let Some(list) = req.narrators {
        patch.narrators = Some(names("narrators", list)?);
    }
    if let Some(mut list) = req.genres {
        if list.iter().any(|g| !domain::genre::is_genre(g)) {
            return Err(invalid("genres are slugs such as `fantasy`."));
        }
        let mut seen = Vec::new();
        list.retain(|g| {
            let new = !seen.contains(g);
            if new {
                seen.push(g.clone());
            }
            new
        });
        if list.len() > domain::genre::MAX_GENRES {
            return Err(invalid("A book has at most 5 genres."));
        }
        patch.genres = Some(list);
    }
    if let Some(list) = req.tags {
        let mut tags: Vec<String> = Vec::new();
        for tag in list.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
            if tag.chars().count() > 60 {
                return Err(invalid("A tag can have at most 60 characters."));
            }
            if !tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                // Stop at once: the list is compared with every further tag.
                if tags.len() == domain::genre::MAX_TAGS {
                    return Err(invalid("A book has at most 15 tags."));
                }
                tags.push(tag.to_owned());
            }
        }
        patch.tags = Some(tags);
    }
    let unlock = req.unlock.unwrap_or_default();
    if let Some(bad) = unlock.iter().find(|f| !edit::is_lockable(f)) {
        return Err(invalid(format!(
            "Cannot unlock {bad:?}: the fields are {}.",
            edit::LOCKABLE_FIELDS.join(", ")
        )));
    }
    Ok((patch, unlock))
}

/// Edit a work by hand. Every field that is set becomes locked, so metadata matching leaves it
/// alone from now on (`unlock` hands fields back). Answers with the work as it is now.
///
/// Admins only, except that who may identify books (ADR 0022) may send `genres`, `tags` and
/// `unlock` of those two, with nothing else, for a book they can see.
#[utoipa::path(
    patch, path = "/api/v1/works/{id}", operation_id = "edit_work", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    request_body = WorkEdit,
    responses(
        (status = 200, body = WorkDetail),
        (status = 400, description = "A value is not valid (`invalid_request`, `invalid_isbn`, `invalid_asin`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work, or one you cannot see", body = ErrorBody),
    )
)]
pub(crate) async fn edit_work(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<WorkEdit>,
) -> Result<Json<WorkDetail>, ApiError> {
    // First: a book they cannot see answers like one that is not there, whatever is asked. To an admin
    // that is a gone one, or one that another user imported (ADR 0014).
    crate::access::require_work(&state, &user.access, id).await?;
    if !user.is_admin() && !(user.access.may_identify() && req.only_genres_and_tags()) {
        return Err(ApiError::admin_required());
    }
    let direction = req.reading_direction;
    let (patch, unlock) = build_patch(req)?;
    if let Some(direction) = direction
        && !edit::set_reading_direction(&state.db, id, Some(direction.into()), unix_now()).await?
    {
        return Err(ApiError::not_found("No such work."));
    }
    let lock = patch.fields();
    let unlock: Vec<&str> = unlock.iter().map(String::as_str).collect();
    if !edit::apply(&state.db, id, &patch, &lock, &unlock, unix_now()).await? {
        return Err(ApiError::not_found("No such work."));
    }
    if user.is_admin() {
        // A comic moved to another series is filled from that one's match.
        state.trigger_matching();
    } else {
        tracing::info!(user = user.id, work = id, "genres or tags corrected");
    }
    Ok(Json(load_detail(&state.db, &user.access, id).await?))
}

fn image_mime(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Jpeg => Some("image/jpeg"),
        ImageFormat::Png => Some("image/png"),
        ImageFormat::WebP => Some("image/webp"),
        ImageFormat::Gif => Some("image/gif"),
        _ => None,
    }
}

/// Check that `bytes` is a JPEG, PNG, WebP or GIF image of a sane size. Returns its MIME type
/// and dimensions. Only the header is read.
fn inspect_image(bytes: &[u8]) -> Result<(&'static str, (u32, u32)), ApiError> {
    let unsupported = || {
        ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_image",
            "The cover must be a JPEG, PNG, WebP or GIF image.",
        )
    };
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| unsupported())?;
    let mime = reader
        .format()
        .and_then(image_mime)
        .ok_or_else(unsupported)?;
    let too_big = || {
        invalid(format!(
            "The cover must be at most {MAX_COVER_PIXELS} pixels wide and high."
        ))
    };
    let (w, h) = reader.into_dimensions().map_err(|e| match e {
        image::ImageError::Limits(_) => too_big(),
        _ => unsupported(),
    })?;
    if w == 0 || h == 0 || w > MAX_COVER_PIXELS || h > MAX_COVER_PIXELS {
        return Err(too_big());
    }
    Ok((mime, (w, h)))
}

/// What the multipart body for the cover looks like (documentation only).
#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct CoverUpload {
    /// The image: JPEG, PNG, WebP or GIF, at most 8 MiB.
    #[schema(format = Binary)]
    pub file: String,
}

/// Upload a cover image for a work. It replaces the current cover and is locked: metadata
/// matching never replaces it (unlock `cover` to allow that).
#[utoipa::path(
    post, path = "/api/v1/works/{id}/cover", operation_id = "upload_cover", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    request_body(content = CoverUpload, content_type = "multipart/form-data"),
    responses(
        (status = 200, body = WorkDetail),
        (status = 400, description = "No `file` part, or the image is too large in pixels (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
        (status = 413, description = "More than 8 MiB (`cover_too_large`)", body = ErrorBody),
        (status = 415, description = "Not a JPEG, PNG, WebP or GIF image (`unsupported_image`)", body = ErrorBody),
    )
)]
pub(crate) async fn upload_cover(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(id): ApiPath<i64>,
    mut multipart: Multipart,
) -> Result<Json<WorkDetail>, ApiError> {
    crate::access::require_work(&state, &admin.access, id).await?;
    let too_large = || {
        ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "cover_too_large",
            "The cover can be at most 8 MiB.",
        )
    };
    let mut bytes = None;
    while let Some(field) = multipart.next_field().await.map_err(|e| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            too_large()
        } else {
            invalid("The upload is not valid multipart/form-data.")
        }
    })? {
        if field.name() == Some("file") {
            let data = field.bytes().await.map_err(|e| {
                if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                    too_large()
                } else {
                    invalid("The upload is not valid multipart/form-data.")
                }
            })?;
            bytes = Some(data);
            break;
        }
    }
    let bytes = bytes.ok_or_else(|| invalid("Send the image in a multipart part named `file`."))?;
    if bytes.len() > MAX_COVER_UPLOAD {
        return Err(too_large());
    }
    let (mime, dimensions) = inspect_image(&bytes)?;
    // Lock first, then store: the background matcher stores provider covers only while the
    // cover is unlocked, deciding under the write lock (`store_cover_unless_locked`). Locking
    // first means a match that is still downloading can no longer replace the upload; one that
    // finished before the lock is simply overwritten below.
    if !edit::apply(
        &state.db,
        id,
        &WorkPatch::default(),
        &["cover"],
        &[],
        unix_now(),
    )
    .await?
    {
        return Err(ApiError::not_found("No such work."));
    }
    db::covers::store_cover(
        &state.db,
        state.config_dir(),
        id,
        &bytes,
        mime,
        db::covers::UPLOADED,
        Some(dimensions),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(load_detail(&state.db, &admin.access, id).await?))
}

/// The `DefaultBodyLimit` layer of the cover upload (the image plus the multipart framing).
pub(crate) fn cover_upload_limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(MAX_COVER_UPLOAD + 64 * 1024)
}

/// Copy the cover of one work to another (best effort: a work without a cover, or a file that
/// cannot be read, is not an error).
async fn copy_cover(state: &AppState, from: i64, to: i64) {
    let Ok(Some(cover)) = db::covers::get(&state.db, from).await else {
        return;
    };
    let Ok(mut file) = open_in_root(state.config_dir(), &cover.path).await else {
        return;
    };
    let mut bytes = Vec::new();
    if tokio::io::AsyncReadExt::read_to_end(&mut file, &mut bytes)
        .await
        .is_err()
    {
        return;
    }
    let dimensions = cover
        .width
        .zip(cover.height)
        .and_then(|(w, h)| Some((u32::try_from(w).ok()?, u32::try_from(h).ok()?)));
    if let Err(e) = db::covers::store_cover(
        &state.db,
        state.config_dir(),
        to,
        &bytes,
        db::covers::mime_for_path(&cover.path),
        &cover.source,
        dimensions,
    )
    .await
    {
        tracing::warn!(from, to, error = %e, "cannot copy the cover");
    }
}

/// Forget the cover files of a deleted work (the rows went with the work).
async fn remove_cover_files(state: &AppState, work_id: i64) {
    let dir = state.config_dir().join(db::covers::COVERS_DIR);
    for ext in ["jpg", "png", "webp", "gif", "thumb.jpg"] {
        let _ = tokio::fs::remove_file(dir.join(format!("{work_id}.{ext}"))).await;
    }
}

/// Which works to merge.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MergeRequest {
    /// The work that stays; it keeps its own metadata.
    pub into: i64,
    /// The works that go: their items move to `into` and they are deleted. At most 50.
    pub from: Vec<i64>,
}

/// Merge works: the items of the works in `from` move to `into`, and the emptied works are
/// deleted. `into` keeps its metadata (and takes the cover of a merged work if it has none).
/// Every user's rating/review and reads of the merged works move to `into` in the same transaction
/// (ADR 0006); when a user has a review of both, the newer one wins, and of two open reads
/// (`want`/`reading`) the stronger one stays. Finished and abandoned reads are all kept. Reading
/// progress belongs to the items, which move.
#[utoipa::path(
    post, path = "/api/v1/works/merge", operation_id = "merge_works", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    request_body = MergeRequest,
    responses(
        (status = 200, description = "The merged work", body = WorkDetail),
        (status = 400, description = "`from` is empty, too long or contains `into` (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "A work does not exist", body = ErrorBody),
    )
)]
pub(crate) async fn merge(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiJson(req): ApiJson<MergeRequest>,
) -> Result<Json<WorkDetail>, ApiError> {
    if req.from.is_empty() || req.from.len() > MAX_MERGE {
        return Err(invalid(format!("`from` needs 1 to {MAX_MERGE} works.")));
    }
    if req.from.contains(&req.into) {
        return Err(invalid("A work cannot be merged into itself."));
    }
    let db = &state.db;
    for id in std::iter::once(&req.into).chain(&req.from) {
        // Not a book that another user imported: it would become everybody's (ADR 0014).
        if !admin.access.can_access_work(db, *id).await? {
            return Err(ApiError::not_found(format!("No such work: {id}.")));
        }
    }
    // Keep a cover for the merged work: the first merged work that has one, if it has none.
    let mut donor = None;
    if db::covers::get(db, req.into).await?.is_none() {
        for id in &req.from {
            if db::covers::get(db, *id).await?.is_some() {
                donor = Some(*id);
                break;
            }
        }
    }
    if let Some(donor) = donor {
        copy_cover(&state, donor, req.into).await;
    }
    let outcome = edit::merge_works(db, req.into, &req.from, unix_now()).await?;
    for id in &outcome.deleted {
        remove_cover_files(&state, *id).await;
    }
    Ok(Json(load_detail(db, &admin.access, req.into).await?))
}

/// The answer of `POST /api/v1/items/{id}/split`.
#[derive(Debug, Serialize, ToSchema)]
pub struct SplitResponse {
    /// The new work that now owns the item.
    pub work_id: i64,
    /// The work the item came from.
    pub old_work_id: i64,
}

/// Move an item (one format of a book) to a new work that starts as a copy of its metadata. For
/// when a scan put two different books together. The old work keeps its other items, and its
/// ratings, reviews and reads (they cannot be told apart per book); reading progress moves with
/// the item.
#[utoipa::path(
    post, path = "/api/v1/items/{id}/split", operation_id = "split_item", tag = "metadata",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Item id")),
    responses(
        (status = 200, body = SplitResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`) or CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 404, description = "No such item", body = ErrorBody),
        (status = 409, description = "It is the only item of its work (`only_item`)", body = ErrorBody),
    )
)]
pub(crate) async fn split(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(item_id): ApiPath<i64>,
) -> Result<Json<SplitResponse>, ApiError> {
    let db = &state.db;
    // Not one in the trash.
    crate::access::require_item(&state, &admin.access, item_id).await?;
    let item = db::items::get(db, item_id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such item."))?;
    let formats = db::items::for_work_visible(db, &admin.access, item.work_id).await?;
    if formats.len() < 2 {
        return Err(ApiError::conflict(
            "only_item",
            "This is the only item of its work: there is nothing to split off.",
        ));
    }
    let done = edit::split_item(db, item_id, unix_now())
        .await?
        .ok_or_else(|| ApiError::not_found("No such item."))?;
    copy_cover(&state, done.old_work_id, done.new_work_id).await;
    state.trigger_matching();
    Ok(Json(SplitResponse {
        work_id: done.new_work_id,
        old_work_id: done.old_work_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(json: serde_json::Value) -> WorkEdit {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn absent_null_and_values_are_told_apart() {
        let e = edit(serde_json::json!({"subtitle": null, "description": "d"}));
        assert_eq!(e.subtitle, Some(None));
        assert_eq!(e.description, Some(Some("d".to_owned())));
        assert_eq!(e.language, None);
        assert!(serde_json::from_value::<WorkEdit>(serde_json::json!({"titel": "x"})).is_err());
    }

    #[test]
    fn a_valid_edit_becomes_a_patch() {
        let (patch, unlock) = build_patch(edit(serde_json::json!({
            "title": "  New  ",
            "subtitle": "   ",
            "language": "PT-BR",
            "isbn": "0-306-40615-2",
            "asin": "b07abcdef1",
            "published_year": 1999,
            "series": {"name": " Saga ", "index": 2.5},
            "authors": [" Ann ", "", "Bob"],
            "unlock": ["cover"]
        })))
        .unwrap();
        assert_eq!(patch.title.as_deref(), Some("New"));
        assert_eq!(patch.subtitle, Some(None), "blank clears");
        assert_eq!(patch.language, Some(Some("pt-br".into())));
        assert_eq!(
            patch.isbn,
            Some(Some("9780306406157".into())),
            "stored as ISBN-13"
        );
        assert_eq!(patch.asin, Some(Some("B07ABCDEF1".into())));
        assert_eq!(patch.published_year, Some(Some(1999)));
        assert_eq!(
            patch.series,
            Some(Some(SeriesPatch {
                name: "Saga".into(),
                index: Some(2.5)
            }))
        );
        assert_eq!(
            patch.authors,
            Some(vec!["Ann".to_owned(), "Bob".to_owned()])
        );
        assert_eq!(unlock, ["cover"]);
        assert_eq!(patch.narrators, None);
    }

    #[test]
    fn bad_values_are_refused() {
        let bad = |json: serde_json::Value| build_patch(edit(json)).unwrap_err().code();
        assert_eq!(bad(serde_json::json!({"title": "  "})), "invalid_request");
        assert_eq!(
            bad(serde_json::json!({"title": "x".repeat(501)})),
            "invalid_request"
        );
        assert_eq!(bad(serde_json::json!({"isbn": "123"})), "invalid_isbn");
        assert_eq!(bad(serde_json::json!({"asin": "short"})), "invalid_asin");
        assert_eq!(
            bad(serde_json::json!({"language": "en us"})),
            "invalid_request"
        );
        assert_eq!(
            bad(serde_json::json!({"published_year": 0})),
            "invalid_request"
        );
        assert_eq!(
            bad(serde_json::json!({"series": {"name": "S", "index": -1.0}})),
            "invalid_request"
        );
        assert_eq!(
            bad(serde_json::json!({"unlock": ["colour"]})),
            "invalid_request"
        );
        assert_eq!(
            bad(serde_json::json!({"authors": vec!["a"; 51]})),
            "invalid_request"
        );
    }

    #[test]
    fn clearing_works_for_the_optional_fields() {
        let (patch, _) = build_patch(edit(serde_json::json!({
            "series": null, "isbn": null, "asin": null, "published_year": null, "language": ""
        })))
        .unwrap();
        assert_eq!(patch.series, Some(None));
        assert_eq!(patch.isbn, Some(None));
        assert_eq!(patch.asin, Some(None));
        assert_eq!(patch.published_year, Some(None));
        assert_eq!(patch.language, Some(None));
        assert_eq!(
            patch.title, None,
            "title cannot be cleared, only left alone"
        );
    }

    /// CRC-32 (the PNG chunk checksum), bit by bit: only for building a test image.
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0_u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    #[test]
    fn only_real_images_of_a_sane_size_pass() {
        // A 1x1 PNG.
        let png: Vec<u8> = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52,
            0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49,
            0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xFF, 0xFF, 0x3F, 0, 5, 0xFE, 2, 0xFE, 0xDC,
            0xCC, 0x59, 0xE7, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        assert_eq!(inspect_image(&png).unwrap(), ("image/png", (1, 1)));
        assert_eq!(
            inspect_image(b"<html>not an image</html>")
                .unwrap_err()
                .code(),
            "unsupported_image"
        );
        assert_eq!(inspect_image(b"").unwrap_err().code(), "unsupported_image");
        // The same PNG claiming 20000 x 20000 pixels (the chunk checksum is made again).
        let mut huge = png.clone();
        huge[16..20].copy_from_slice(&20_000_u32.to_be_bytes());
        huge[20..24].copy_from_slice(&20_000_u32.to_be_bytes());
        let crc = crc32(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(inspect_image(&huge).unwrap_err().code(), "invalid_request");
    }
}
