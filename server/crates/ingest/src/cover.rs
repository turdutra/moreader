//! Covers found by the scanner. [`FsCoverSink`] looks at the bytes (the type and the size) and
//! hands them to [`db::covers::store_cover`], the one place that writes cover files under the
//! config folder: it writes atomically, removes the cover of another format and the cached
//! thumbnail, and records the `covers` row.

use std::path::PathBuf;

use db::Db;
use db::covers::{self, Cover, StoreError};

/// An image to store for a work.
#[derive(Debug, Clone)]
pub struct CoverData {
    /// As the scanner saw it (`image/jpeg`). The bytes win over this when they say otherwise.
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    #[error("not a supported image ({0})")]
    Unsupported(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Stores covers in `<config dir>/covers/<work id>.<ext>` and records them in the database, by
/// way of [`db::covers::store_cover`]. A cover that is already stored for the work is replaced.
#[derive(Debug, Clone)]
pub struct FsCoverSink {
    config_dir: PathBuf,
}

impl FsCoverSink {
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
        }
    }

    /// Store `cover` as the cover of `work_id`; `source` (`embedded`, `companion`) is recorded in
    /// the `covers` table. The work must exist.
    pub async fn store(
        &self,
        db: &Db,
        work_id: i64,
        cover: CoverData,
        source: &str,
    ) -> Result<Cover, CoverError> {
        let info = image_info(&cover.bytes, &cover.mime)
            .ok_or_else(|| CoverError::Unsupported(format!("mime {:?}", cover.mime)))?;
        let dimensions = info.width.zip(info.height);
        Ok(covers::store_cover(
            db,
            &self.config_dir,
            work_id,
            &cover.bytes,
            info.mime,
            source,
            dimensions,
        )
        .await?)
    }
}

/// What the bytes of an image say about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageInfo {
    pub mime: &'static str,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Recognise PNG, JPEG, GIF and WebP by their first bytes and read the size from the header.
/// Falls back to the mime type (no size) when the bytes are not recognised.
pub(crate) fn image_info(bytes: &[u8], mime: &str) -> Option<ImageInfo> {
    sniff(bytes).or_else(|| {
        let mime = match covers::extension_for_mime(mime)? {
            "jpg" => "image/jpeg",
            "png" => "image/png",
            "gif" => "image/gif",
            _ => "image/webp",
        };
        // Only trust the mime type for a file that is not empty.
        (!bytes.is_empty()).then_some(ImageInfo {
            mime,
            width: None,
            height: None,
        })
    })
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?])))
}
fn le16(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?])))
}
fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn le24(b: &[u8], i: usize) -> Option<u32> {
    let s = b.get(i..i + 3)?;
    Some(u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}

fn sniff(b: &[u8]) -> Option<ImageInfo> {
    let info = |mime, size: Option<(u32, u32)>| ImageInfo {
        mime,
        width: size.map(|s| s.0),
        height: size.map(|s| s.1),
    };
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some(info("image/png", be32(b, 16).zip(be32(b, 20))));
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some(info("image/gif", le16(b, 6).zip(le16(b, 8))));
    }
    if b.starts_with(&[0xff, 0xd8]) {
        return Some(info("image/jpeg", jpeg_size(b)));
    }
    if b.len() >= 16 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        let size = match &b[12..16] {
            b"VP8 " => le16(b, 26)
                .zip(le16(b, 28))
                .map(|(w, h)| (w & 0x3fff, h & 0x3fff)),
            b"VP8L" => b.get(21..25).map(|s| {
                let v = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                ((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1)
            }),
            b"VP8X" => le24(b, 24).zip(le24(b, 27)).map(|(w, h)| (w + 1, h + 1)),
            _ => None,
        };
        return Some(info("image/webp", size));
    }
    None
}

/// Walk the JPEG markers to the first start-of-frame segment.
fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    loop {
        while *b.get(i)? != 0xff {
            i += 1;
        }
        while *b.get(i)? == 0xff {
            i += 1;
        }
        let marker = *b.get(i)?;
        i += 1;
        // Markers without a length: padding, TEM, RSTn, SOI/EOI.
        if marker == 0x00 || marker == 0x01 || (0xd0..=0xd9).contains(&marker) {
            continue;
        }
        let len = be16(b, i)? as usize;
        let is_sof = (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc);
        if is_sof {
            return be16(b, i + 5).zip(be16(b, i + 3));
        }
        i += len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_2X3: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0,
        0, 2, 0, 0, 0, 3, 8, 6, 0, 0, 0,
    ];

    #[test]
    fn png_size_is_read_from_the_header() {
        let info = image_info(PNG_2X3, "application/octet-stream").unwrap();
        assert_eq!(
            (info.mime, info.width, info.height),
            ("image/png", Some(2), Some(3))
        );
    }

    #[test]
    fn jpeg_size_is_read_from_the_frame_header() {
        // SOI, an APP0 segment of 4 bytes, then SOF0: 8 bits, height 300, width 200.
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x01,
            0x2c, 0x00, 0xc8, 0x01, 0x01, 0x11, 0x00,
        ];
        let info = image_info(&jpeg, "image/jpeg").unwrap();
        assert_eq!(
            (info.mime, info.width, info.height),
            ("image/jpeg", Some(200), Some(300))
        );
    }

    #[test]
    fn gif_and_webp_sizes() {
        let mut gif = b"GIF89a".to_vec();
        gif.extend([5, 0, 7, 0]);
        let info = image_info(&gif, "").unwrap();
        assert_eq!(
            (info.mime, info.width, info.height),
            ("image/gif", Some(5), Some(7))
        );

        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend([9, 0, 0, 19, 0, 0]); // width 10, height 20
        let info = image_info(&webp, "").unwrap();
        assert_eq!(
            (info.mime, info.width, info.height),
            ("image/webp", Some(10), Some(20))
        );
    }

    #[test]
    fn the_bytes_win_over_the_mime_type_and_garbage_is_refused() {
        assert_eq!(image_info(PNG_2X3, "image/jpeg").unwrap().mime, "image/png");
        assert_eq!(
            image_info(b"unknown", "image/jpeg").map(|i| (i.mime, i.width)),
            Some(("image/jpeg", None))
        );
        assert!(image_info(b"unknown", "text/plain").is_none());
        assert!(image_info(b"", "image/png").is_none());
        // A truncated header gives an image of unknown size, not a panic.
        let info = image_info(&PNG_2X3[..12], "").unwrap();
        assert_eq!((info.width, info.height), (None, None));
    }
}
