//! Cover images: one per work (`covers` table). The image file lives under the config folder
//! (`<config>/covers/<work_id>.<ext>`); the row stores its path *relative to the config folder*,
//! so moving the folder breaks nothing.
//!
//! The scanner and (later) the metadata providers call [`store_cover`]. The API serves the file
//! and caches a thumbnail next to it (`<work_id>.thumb.jpg`, see [`thumbnail_path`]; or a
//! `<work_id>.thumb.failed` marker, see [`thumbnail_failed_path`]).

use std::path::{Path, PathBuf};

use sqlx::FromRow;

use crate::{Db, Result};

/// The folder inside the config folder that holds covers.
pub const COVERS_DIR: &str = "covers";

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Cover {
    pub work_id: i64,
    /// Relative to the config folder, e.g. `covers/7.jpg`.
    pub path: String,
    /// Where the image came from, e.g. `epub`, `audio-tag`, `folder`, `openlibrary`.
    pub source: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// The `source` of a cover that a person uploaded.
pub const UPLOADED: &str = "upload";

/// What can go wrong in [`store_cover`].
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("unsupported image type {0:?} (use image/jpeg, image/png, image/webp or image/gif)")]
    UnsupportedMime(String),
    #[error("cannot write the cover file: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Db(#[from] crate::Error),
}

/// The file extension for an image MIME type (parameters such as `; charset` are ignored).
pub fn extension_for_mime(mime: &str) -> Option<&'static str> {
    match mime.split(';').next()?.trim().to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        _ => None,
    }
}

/// The MIME type of a stored cover, from its extension.
pub fn mime_for_path(path: &str) -> &'static str {
    match Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/jpeg",
    }
}

/// Where the cached thumbnail of a work's cover goes (a JPEG next to the original).
pub fn thumbnail_path(config_dir: &Path, work_id: i64) -> PathBuf {
    config_dir
        .join(COVERS_DIR)
        .join(format!("{work_id}.thumb.jpg"))
}

/// The thumbnail's path relative to the config folder (what `serve` opens).
pub fn thumbnail_relative(work_id: i64) -> String {
    format!("{COVERS_DIR}/{work_id}.thumb.jpg")
}

/// Where the "this cover cannot be decoded" marker of a work goes (next to the thumbnail). The
/// API writes it when it cannot make a thumbnail, so the same broken image is not decoded again
/// on every request; it holds the size and modification time of the image it is about.
pub fn thumbnail_failed_path(config_dir: &Path, work_id: i64) -> PathBuf {
    config_dir
        .join(COVERS_DIR)
        .join(format!("{work_id}.thumb.failed"))
}

/// Whether [`write_atomic`] waits for the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flush {
    /// The bytes are on the disk when it returns: for what a person gave us.
    Wait,
    /// The system writes them within seconds, as it does with the database's rows (its commits do
    /// not wait either). For what can be made again: waiting for a disk that turns, once per
    /// book, took longer than the rest of a first scan. A power cut in those seconds may leave an
    /// empty file on some file systems (not on ZFS).
    Later,
}

/// Write `bytes` to `dest` atomically: a temp file in the same folder, then a rename. A reader
/// sees either the old file or the new one, never half of it. Creates the folder if needed.
pub fn write_atomic(dest: &Path, bytes: &[u8], flush: Flush) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = dest.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("cover");
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.{}.{n}.tmp", std::process::id()));
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        if flush == Flush::Wait {
            file.sync_all()?;
        }
        std::fs::rename(&tmp, dest)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Store the cover of a work: write the image to `<config_dir>/covers/<work_id>.<ext>`
/// (atomically), replace any older cover of the work (other extensions, the cached thumbnail) and
/// upsert the `covers` row. `mime` is the image type (`image/jpeg`, `image/png`, `image/webp`,
/// `image/gif`); the bytes are not decoded here. `source` says where the image came from.
/// `dimensions` is `(width, height)` if the caller already knows them.
///
/// A work that does not exist is an error ([`crate::Error::Sqlx`], foreign key), checked before
/// anything is written.
pub async fn store_cover(
    db: &Db,
    config_dir: &Path,
    work_id: i64,
    bytes: &[u8],
    mime: &str,
    source: &str,
    dimensions: Option<(u32, u32)>,
) -> std::result::Result<Cover, StoreError> {
    let ext = extension_for_mime(mime).ok_or_else(|| StoreError::UnsupportedMime(mime.into()))?;
    let (exists,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM works WHERE id = ?)")
        .bind(work_id)
        .fetch_one(db.pool())
        .await
        .map_err(crate::Error::from)?;
    if !exists {
        return Err(crate::Error::Sqlx(sqlx::Error::RowNotFound).into());
    }

    let relative = write_cover_files(config_dir, work_id, ext, bytes, source).await?;
    let cover = set(
        db,
        &Cover {
            work_id,
            path: relative,
            source: source.to_owned(),
            width: dimensions.map(|d| i64::from(d.0)),
            height: dimensions.map(|d| i64::from(d.1)),
        },
    )
    .await?;
    Ok(cover)
}

/// [`store_cover`] for a cover that came from a metadata provider: stores it only if the work
/// exists and its `cover` field is not locked, deciding under the database write lock (so a
/// person who uploads and locks a cover while the download was running is not overwritten).
/// Returns `None`, and writes nothing, when the work is gone or the cover is locked.
pub async fn store_cover_unless_locked(
    db: &Db,
    config_dir: &Path,
    work_id: i64,
    bytes: &[u8],
    mime: &str,
    source: &str,
) -> std::result::Result<Option<Cover>, StoreError> {
    let ext = extension_for_mime(mime).ok_or_else(|| StoreError::UnsupportedMime(mime.into()))?;
    let mut tx = db
        .pool()
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(crate::Error::from)?;
    let locked: Option<String> = sqlx::query_scalar("SELECT locked_fields FROM works WHERE id = ?")
        .bind(work_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(crate::Error::from)?;
    let Some(locked) = locked else {
        return Ok(None);
    };
    if crate::edit::parse_locked(&locked)
        .iter()
        .any(|f| f == "cover")
    {
        return Ok(None);
    }
    let relative = write_cover_files(config_dir, work_id, ext, bytes, source).await?;
    let cover = set_conn(
        &mut tx,
        &Cover {
            work_id,
            path: relative,
            source: source.to_owned(),
            width: None,
            height: None,
        },
    )
    .await?;
    // Clients cache covers by the work's `updated_at`: a new picture must move it.
    sqlx::query("UPDATE works SET updated_at = updated_at + 1 WHERE id = ?")
        .bind(work_id)
        .execute(&mut *tx)
        .await
        .map_err(crate::Error::from)?;
    tx.commit().await.map_err(crate::Error::from)?;
    Ok(Some(cover))
}

/// Write the image file of a cover (atomically), remove the stale ones (other formats, the
/// thumbnail) and return the path relative to the config folder.
async fn write_cover_files(
    config_dir: &Path,
    work_id: i64,
    ext: &'static str,
    bytes: &[u8],
    source: &str,
) -> std::io::Result<String> {
    // One from a book or a provider can be fetched again.
    let flush = if source == UPLOADED {
        Flush::Wait
    } else {
        Flush::Later
    };
    let relative = format!("{COVERS_DIR}/{work_id}.{ext}");
    let dest = config_dir.join(&relative);
    let config_dir = config_dir.to_owned();
    let bytes = bytes.to_owned();
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        write_atomic(&dest, &bytes, flush)?;
        // Other formats of an older cover, and the thumbnail made from it, are now stale.
        for other in ["jpg", "png", "webp", "gif"] {
            if other != ext {
                let _ = std::fs::remove_file(
                    config_dir.join(format!("{COVERS_DIR}/{work_id}.{other}")),
                );
            }
        }
        let _ = std::fs::remove_file(thumbnail_path(&config_dir, work_id));
        let _ = std::fs::remove_file(thumbnail_failed_path(&config_dir, work_id));
        Ok(())
    })
    .await
    .map_err(|e| std::io::Error::other(e.to_string()))??;
    Ok(relative)
}

/// Give work `to`, which has no cover, the cover of work `from` (image and where it came from),
/// inside the caller's transaction: a merge that is given up leaves no cover behind. Best
/// effort: without a cover, or with a file that cannot be read or written, nothing happens.
pub(crate) async fn copy_cover_tx(
    conn: &mut sqlx::SqliteConnection,
    config_dir: &Path,
    from: i64,
    to: i64,
) -> Result<()> {
    let has: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM covers WHERE work_id = ?)")
        .bind(to)
        .fetch_one(&mut *conn)
        .await?;
    let donor: Option<Cover> = sqlx::query_as("SELECT * FROM covers WHERE work_id = ?")
        .bind(from)
        .fetch_optional(&mut *conn)
        .await?;
    let Some(donor) = donor.filter(|_| !has) else {
        return Ok(());
    };
    let path = config_dir.join(&donor.path);
    let Ok(Ok(bytes)) = tokio::task::spawn_blocking(move || std::fs::read(path)).await else {
        return Ok(());
    };
    let Some(ext) = extension_for_mime(mime_for_path(&donor.path)) else {
        return Ok(());
    };
    let Ok(path) = write_cover_files(config_dir, to, ext, &bytes, &donor.source).await else {
        return Ok(());
    };
    let cover = Cover {
        work_id: to,
        path,
        ..donor
    };
    set_conn(conn, &cover).await?;
    Ok(())
}

/// Delete the cover files (image, thumbnail) of a work that is gone.
pub async fn remove_cover_files(config_dir: &Path, work_id: i64) {
    let dir = config_dir.join(COVERS_DIR);
    let _ = tokio::task::spawn_blocking(move || {
        for ext in ["jpg", "png", "webp", "gif", "thumb.jpg", "thumb.failed"] {
            let _ = std::fs::remove_file(dir.join(format!("{work_id}.{ext}")));
        }
    })
    .await;
}

/// Insert or replace the `covers` row of a work (no file is touched). [`store_cover`] is what
/// callers normally want.
pub async fn set(db: &Db, cover: &Cover) -> Result<Cover> {
    let mut conn = db.pool().acquire().await?;
    set_conn(&mut conn, cover).await
}

async fn set_conn(conn: &mut sqlx::SqliteConnection, cover: &Cover) -> Result<Cover> {
    let cover = sqlx::query_as(
        "INSERT INTO covers (work_id, path, source, width, height) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (work_id) DO UPDATE
         SET path = excluded.path, source = excluded.source,
             width = excluded.width, height = excluded.height
         RETURNING *",
    )
    .bind(cover.work_id)
    .bind(&cover.path)
    .bind(&cover.source)
    .bind(cover.width)
    .bind(cover.height)
    .fetch_all(conn)
    .await?
    .pop()
    .ok_or(sqlx::Error::RowNotFound)?;
    Ok(cover)
}

/// The cover row of a work, if it has one.
pub async fn get(db: &Db, work_id: i64) -> Result<Option<Cover>> {
    let cover = sqlx::query_as("SELECT * FROM covers WHERE work_id = ?")
        .bind(work_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(cover)
}

/// Forget the cover row of a work. The files stay (the caller owns the folder). Returns false if
/// the work had no cover.
pub async fn delete(db: &Db, work_id: i64) -> Result<bool> {
    let done = sqlx::query("DELETE FROM covers WHERE work_id = ?")
        .bind(work_id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}
