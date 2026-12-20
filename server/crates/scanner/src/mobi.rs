//! MOBI, AZW, AZW3 and KF8 metadata (ADR 0012), with the `mobi` crate. Only the headers are read:
//! the book itself is never decompressed here (foliate-js in the browser does that).
//!
//! DRM-protected files are recognised (the PalmDOC header says the text is encrypted) and
//! reported as such: nothing here, or in the web reader, can open them.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use ::mobi::MobiMetadata;
use ::mobi::headers::{Encryption, ExthRecord};
use regex::Regex;

use crate::limits::MAX_COVER_BYTES;
use crate::model::{Cover, CoverSource, Metadata, Person};
use crate::util::{catch_panic, classify_identifier, push_unique_identifier};

/// What was read from a MOBI file.
#[derive(Debug)]
pub struct MobiInfo {
    pub metadata: Metadata,
    pub cover: Option<Cover>,
    /// The text is encrypted (Amazon or Mobipocket DRM).
    pub drm: bool,
}

static TAGS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").expect("valid regex"));

/// Read a MOBI file. A malformed file, or a panic inside the parser, is an `Err`.
pub fn read(path: &Path) -> Result<MobiInfo, String> {
    catch_panic("MOBI parser", || read_inner(path))
}

fn clean(text: &str) -> Option<String> {
    let text = text.replace('\0', "");
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

fn strings(meta: &MobiMetadata, record: ExthRecord) -> Vec<String> {
    meta.exth_record(record)
        .map(|values| {
            values
                .iter()
                .filter_map(|v| clean(&String::from_utf8_lossy(v)))
                .collect()
        })
        .unwrap_or_default()
}

fn first(meta: &MobiMetadata, record: ExthRecord) -> Option<String> {
    strings(meta, record).into_iter().next()
}

fn be_u32(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?))
}

/// The MIME type of an image from its first bytes.
fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn read_inner(path: &Path) -> Result<MobiInfo, String> {
    let meta = MobiMetadata::from_path(path).map_err(|e| format!("cannot read MOBI: {e}"))?;
    let drm = meta.palmdoc.encryption != Encryption::No;

    let mut m = Metadata {
        title: clean(&meta.title()),
        ..Metadata::default()
    };
    for author in strings(&meta, ExthRecord::Author) {
        m.authors.push(Person::author(author));
    }
    m.publisher = first(&meta, ExthRecord::Publisher);
    m.description = first(&meta, ExthRecord::Description)
        .map(|d| TAGS_RE.replace_all(&d, " ").into_owned())
        .and_then(|d| clean(&d.split_whitespace().collect::<Vec<_>>().join(" ")));
    m.published = first(&meta, ExthRecord::PublishDate);
    m.language = first(&meta, ExthRecord::Language).or_else(|| {
        let name = format!("{:?}", meta.language());
        (name != "Neutral" && !name.is_empty()).then_some(name)
    });
    if let Some(isbn) = first(&meta, ExthRecord::Isbn) {
        push_unique_identifier(&mut m.identifiers, classify_identifier(Some("isbn"), &isbn));
    }
    // 113 (ASIN) is the usual place, 504 the one newer Kindle files use.
    for asin in strings(&meta, ExthRecord::Asin)
        .into_iter()
        .chain(strings(&meta, ExthRecord::Other(504)))
    {
        push_unique_identifier(&mut m.identifiers, classify_identifier(Some("asin"), &asin));
    }
    for subject in strings(&meta, ExthRecord::Subject) {
        for part in subject.split([';', ',']) {
            if let Some(g) = clean(part)
                && !m.genres.iter().any(|x| x.eq_ignore_ascii_case(&g))
                && m.genres.len() < 20
            {
                m.genres.push(g);
            }
        }
    }

    let cover = if drm { None } else { cover(path, &meta) };
    Ok(MobiInfo {
        metadata: m,
        cover,
        drm,
    })
}

/// The cover image record: `first_image_index + EXTH 201` (the offset of the cover among the
/// images), read straight from the file.
fn cover(path: &Path, meta: &MobiMetadata) -> Option<Cover> {
    let offset = be_u32(meta.exth_record(ExthRecord::CoverOffset)?.first()?)?;
    let first_image = meta.mobi.first_image_index;
    if first_image == u32::MAX {
        return None;
    }
    let index = usize::try_from(first_image.checked_add(offset)?).ok()?;
    let records = &meta.records.records;
    let start = u64::from(records.get(index)?.offset);
    let mut file = File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    let end = records
        .get(index + 1)
        .map_or(file_len, |r| u64::from(r.offset))
        .min(file_len);
    if end <= start || end - start > MAX_COVER_BYTES {
        return None;
    }
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(end - start).read_to_end(&mut bytes).ok()?;
    let mime = sniff_image(&bytes)?;
    Some(Cover {
        mime: mime.to_owned(),
        source: CoverSource::Bytes(bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::IdentifierKind;
    use crate::testutil::{MobiSpec, PNG, write_mobi};

    #[test]
    fn metadata_and_cover_are_read_from_the_headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.mobi");
        write_mobi(
            &path,
            &MobiSpec {
                title: "The Raven",
                authors: &["Edgar Allan Poe"],
                publisher: Some("Gutenberg"),
                description: Some("<p>A <b>poem</b></p>"),
                isbn: Some("9780306406157"),
                asin: Some("B000FC0PBC"),
                subject: Some("Poetry; Gothic"),
                language: Some("en"),
                cover: Some(PNG),
                encrypted: false,
            },
        );
        let info = read(&path).unwrap();
        assert!(!info.drm);
        let m = info.metadata;
        assert_eq!(m.title.as_deref(), Some("The Raven"));
        assert_eq!(m.authors, [Person::author("Edgar Allan Poe")]);
        assert_eq!(m.publisher.as_deref(), Some("Gutenberg"));
        assert_eq!(m.description.as_deref(), Some("A poem"));
        assert_eq!(m.language.as_deref(), Some("en"));
        assert_eq!(m.genres, ["Poetry", "Gothic"]);
        let kinds: Vec<_> = m
            .identifiers
            .iter()
            .map(|i| (&i.kind, i.value.as_str()))
            .collect();
        assert!(
            kinds.contains(&(&IdentifierKind::Isbn13, "9780306406157")),
            "{kinds:?}"
        );
        assert!(
            kinds.contains(&(&IdentifierKind::Asin, "B000FC0PBC")),
            "{kinds:?}"
        );
        let cover = info.cover.unwrap();
        assert_eq!(cover.mime, "image/png");
        assert_eq!(cover.source, CoverSource::Bytes(PNG.to_vec()));
    }

    #[test]
    fn an_encrypted_file_is_drm_and_gets_no_cover() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drm.azw");
        write_mobi(
            &path,
            &MobiSpec {
                title: "Locked",
                authors: &["A"],
                cover: Some(PNG),
                encrypted: true,
                ..MobiSpec::default()
            },
        );
        let info = read(&path).unwrap();
        assert!(info.drm);
        assert_eq!(info.metadata.title.as_deref(), Some("Locked"));
        assert!(info.cover.is_none());
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [
            ("empty.mobi", Vec::new()),
            ("junk.mobi", vec![0x42; 5000]),
            ("short.mobi", vec![0; 80]),
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            assert!(read(&path).is_err(), "{name}");
        }
        // A real file cut in the middle of its headers.
        let good = dir.path().join("good.mobi");
        write_mobi(
            &good,
            &MobiSpec {
                title: "T",
                authors: &["A"],
                ..MobiSpec::default()
            },
        );
        let bytes = std::fs::read(&good).unwrap();
        for cut in [100, 200, 300] {
            let path = dir.path().join(format!("cut{cut}.mobi"));
            std::fs::write(&path, &bytes[..cut.min(bytes.len())]).unwrap();
            assert!(read(&path).is_err(), "cut at {cut}");
        }
    }
}
