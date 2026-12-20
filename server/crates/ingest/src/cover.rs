//! Where covers go. The ingest step hands the image bytes to a [`CoverSink`]; the sink decides
//! where they are stored and returns what to record in the `covers` table. Kept small and
//! separate on purpose: the HTTP API has its own helper for covers that can replace
//! [`FsCoverSink`] later.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// An image to store for a work.
#[derive(Debug, Clone)]
pub struct CoverData {
    /// As the scanner saw it (`image/jpeg`). The sink trusts the bytes over this when they differ.
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// What a sink stored. `path` goes into `covers.path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCover {
    pub path: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    #[error("not a supported image ({0})")]
    Unsupported(String),
    #[error("cannot write the cover: {0}")]
    Io(#[from] std::io::Error),
}

/// Stores covers. Called from async code but synchronous: a cover is one small file write.
pub trait CoverSink: Send + Sync {
    /// Store `cover` as the cover of `work_id`, replacing an earlier one of the same work.
    fn store(&self, work_id: i64, cover: CoverData) -> Result<StoredCover, CoverError>;
}

/// Writes `<config dir>/covers/<work id>.<ext>`, atomically (a temporary file in the same folder,
/// then a rename), so a reader never sees half an image. `StoredCover::path` is relative to the
/// config dir (`covers/12.jpg`), so moving the config dir moves the covers with it.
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
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
const EXTENSIONS: [&str; 4] = ["jpg", "png", "gif", "webp"];

impl CoverSink for FsCoverSink {
    fn store(&self, work_id: i64, cover: CoverData) -> Result<StoredCover, CoverError> {
        let info = image_info(&cover.bytes, &cover.mime)
            .ok_or_else(|| CoverError::Unsupported(format!("mime {:?}", cover.mime)))?;
        let dir = self.config_dir.join("covers");
        fs::create_dir_all(&dir)?;
        let name = format!("{work_id}.{}", info.ext);
        let temp = dir.join(format!(
            ".{name}.{}-{}.tmp",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let written = (|| {
            let mut file = fs::File::create(&temp)?;
            file.write_all(&cover.bytes)?;
            file.sync_all()?;
            fs::rename(&temp, dir.join(&name))
        })();
        if let Err(e) = written {
            let _ = fs::remove_file(&temp);
            return Err(e.into());
        }
        // A cover of another type from an earlier run would be left behind otherwise.
        for other in EXTENSIONS.iter().filter(|e| **e != info.ext) {
            let _ = fs::remove_file(dir.join(format!("{work_id}.{other}")));
        }
        Ok(StoredCover {
            path: format!("covers/{name}"),
            width: info.width,
            height: info.height,
        })
    }
}

/// What the bytes of an image say about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageInfo {
    pub ext: &'static str,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Recognise PNG, JPEG, GIF and WebP by their first bytes and read the size from the header.
/// Falls back to the mime type (no size) when the bytes are not recognised.
pub(crate) fn image_info(bytes: &[u8], mime: &str) -> Option<ImageInfo> {
    sniff(bytes).or_else(|| {
        let ext = match mime.to_ascii_lowercase().as_str() {
            "image/jpeg" | "image/jpg" => "jpg",
            "image/png" => "png",
            "image/gif" => "gif",
            "image/webp" => "webp",
            _ => return None,
        };
        // Only trust the mime type for a file that is not empty.
        (!bytes.is_empty()).then_some(ImageInfo {
            ext,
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
    let info = |ext, size: Option<(u32, u32)>| ImageInfo {
        ext,
        width: size.map(|s| s.0),
        height: size.map(|s| s.1),
    };
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some(info("png", be32(b, 16).zip(be32(b, 20))));
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some(info("gif", le16(b, 6).zip(le16(b, 8))));
    }
    if b.starts_with(&[0xff, 0xd8]) {
        return Some(info("jpg", jpeg_size(b)));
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
        return Some(info("webp", size));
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
            (info.ext, info.width, info.height),
            ("png", Some(2), Some(3))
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
            (info.ext, info.width, info.height),
            ("jpg", Some(200), Some(300))
        );
    }

    #[test]
    fn gif_and_webp_sizes() {
        let mut gif = b"GIF89a".to_vec();
        gif.extend([5, 0, 7, 0]);
        let info = image_info(&gif, "").unwrap();
        assert_eq!(
            (info.ext, info.width, info.height),
            ("gif", Some(5), Some(7))
        );

        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend([9, 0, 0, 19, 0, 0]); // width 10, height 20
        let info = image_info(&webp, "").unwrap();
        assert_eq!(
            (info.ext, info.width, info.height),
            ("webp", Some(10), Some(20))
        );
    }

    #[test]
    fn the_bytes_win_over_the_mime_type_and_garbage_is_refused() {
        assert_eq!(image_info(PNG_2X3, "image/jpeg").unwrap().ext, "png");
        assert_eq!(
            image_info(b"unknown", "image/jpeg").map(|i| (i.ext, i.width)),
            Some(("jpg", None))
        );
        assert!(image_info(b"unknown", "text/plain").is_none());
        assert!(image_info(b"", "image/png").is_none());
        // A truncated header gives an image of unknown size, not a panic.
        let info = image_info(&PNG_2X3[..12], "").unwrap();
        assert_eq!((info.width, info.height), (None, None));
    }

    #[test]
    fn the_fs_sink_writes_atomically_and_replaces_other_types() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let sink = FsCoverSink::new(&dir);
        let stored = sink
            .store(
                7,
                CoverData {
                    mime: "image/png".into(),
                    bytes: PNG_2X3.to_vec(),
                },
            )
            .unwrap();
        assert_eq!(stored.path, "covers/7.png");
        assert_eq!((stored.width, stored.height), (Some(2), Some(3)));
        assert_eq!(fs::read(dir.join("covers/7.png")).unwrap(), PNG_2X3);

        let mut gif = b"GIF89a".to_vec();
        gif.extend([1, 0, 1, 0]);
        let stored = sink
            .store(
                7,
                CoverData {
                    mime: "image/gif".into(),
                    bytes: gif,
                },
            )
            .unwrap();
        assert_eq!(stored.path, "covers/7.gif");
        assert!(
            !dir.join("covers/7.png").exists(),
            "the old type is removed"
        );
        let names: Vec<_> = fs::read_dir(dir.join("covers"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["7.gif"], "no temporary files are left");

        let err = sink
            .store(
                8,
                CoverData {
                    mime: "text/plain".into(),
                    bytes: b"x".to_vec(),
                },
            )
            .unwrap_err();
        assert!(matches!(err, CoverError::Unsupported(_)));
    }
}
