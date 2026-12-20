//! EPUB metadata and cover, via `rbook` (EPUB 2 and 3).

use crate::limits::{MAX_COVER_BYTES, MAX_EPUB_OPF_BYTES};
use crate::model::{Cover, CoverSource, Metadata, Person, Series};
use crate::util::{CappedBuffer, catch_panic, classify_identifier, push_unique_identifier};
use rbook::Epub;
use rbook::epub::metadata::EpubMetadata;
use std::path::Path;

pub struct EpubInfo {
    pub metadata: Metadata,
    pub cover: Option<Cover>,
}

/// Reads an EPUB. A malformed file, or a panic inside the parser, is an `Err`.
pub fn read(path: &Path) -> Result<EpubInfo, String> {
    catch_panic("EPUB parser", || read_inner(path))
}

/// Refuses an EPUB whose package document or `container.xml` is declared larger than
/// [`MAX_EPUB_OPF_BYTES`] in the zip directory, before the EPUB parser loads it into memory.
/// A file that is not a readable zip passes: the EPUB parser reports that error itself.
fn check_package_sizes(path: &Path) -> Result<(), String> {
    let Ok(file) = std::fs::File::open(path) else {
        return Ok(());
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return Ok(());
    };
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index_raw(i) else {
            continue;
        };
        let Ok(name) = entry.name() else { continue };
        let lower = name.to_ascii_lowercase();
        if (lower.ends_with(".opf") || lower == "meta-inf/container.xml")
            && entry.size() > MAX_EPUB_OPF_BYTES
        {
            return Err(format!(
                "cannot read EPUB: {name} is too large ({} bytes)",
                entry.size()
            ));
        }
    }
    Ok(())
}

fn read_inner(path: &Path) -> Result<EpubInfo, String> {
    check_package_sizes(path)?;
    let epub = Epub::options()
        .skip_toc(true)
        .skip_spine(true)
        .open(path)
        .map_err(|e| format!("cannot read EPUB: {e}"))?;
    let md = epub.metadata();
    let mut m = Metadata::default();

    if let Some(title) = md.title() {
        m.title = non_empty(title.value());
    }
    m.subtitle = md
        .titles()
        .find(|t| t.kind().is_subtitle())
        .and_then(|t| non_empty(t.value()));

    for c in md.creators() {
        if let Some(name) = non_empty(c.value()) {
            m.authors.push(Person {
                name,
                role: c.main_role().map(|r| r.code().to_string()),
            });
        }
    }
    for c in md.contributors() {
        // Narrators are sometimes credited as contributors with the MARC role `nrt`.
        if c.roles().any(|r| r.code() == "nrt")
            && let Some(name) = non_empty(c.value())
        {
            m.narrators.push(name);
        }
    }

    m.language = md.languages().next().and_then(|l| non_empty(l.value()));
    m.description = md.description().and_then(|d| non_empty(d.value()));
    m.publisher = md.publishers().next().and_then(|p| non_empty(p.value()));
    m.published = md
        .by_property("dc:date")
        .find_map(|d| non_empty(d.value()))
        .or_else(|| md.published().map(|d| d.to_string()));

    for id in md.identifiers() {
        let scheme = id.scheme().map(|s| s.code().to_string());
        push_unique_identifier(
            &mut m.identifiers,
            classify_identifier(scheme.as_deref(), id.value()),
        );
    }
    m.series = series(&md);

    // The cover is copied through a capped buffer: the declared size of a zip entry can lie, so
    // the cap is enforced on the bytes actually produced. An oversized cover is skipped.
    let cover = epub.manifest().cover_image().and_then(|img| {
        let mut buffer = CappedBuffer::new(MAX_COVER_BYTES);
        img.copy_bytes(&mut buffer).ok()?;
        (!buffer.data.is_empty()).then(|| Cover {
            mime: img.media_type().to_string(),
            source: CoverSource::Bytes(buffer.data),
        })
    });

    Ok(EpubInfo { metadata: m, cover })
}

/// EPUB 3 `belongs-to-collection` (type `series`), then Calibre's `calibre:series`.
fn series(md: &EpubMetadata<'_>) -> Option<Series> {
    for entry in md.by_property("belongs-to-collection") {
        let refinements = entry.refinements();
        let kind = refinements
            .by_property("collection-type")
            .next()
            .map(|k| k.value().trim().to_ascii_lowercase());
        if kind.as_deref().is_some_and(|k| k != "series") {
            continue;
        }
        if let Some(name) = non_empty(entry.value()) {
            let index = refinements
                .by_property("group-position")
                .next()
                .and_then(|p| non_empty(p.value()));
            return Some(Series { name, index });
        }
    }
    let name = md
        .by_property("calibre:series")
        .find_map(|e| non_empty(e.value()))?;
    let index = md
        .by_property("calibre:series_index")
        .find_map(|e| non_empty(e.value()))
        .map(|i| i.trim_end_matches(".0").to_string());
    Some(Series { name, index })
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::IdentifierKind;
    use crate::testutil::{PNG, write_epub};

    #[test]
    fn epub3_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.epub");
        write_epub(
            &p,
            r##"<dc:identifier id="uid">urn:uuid:11111111-2222-3333-4444-555555555555</dc:identifier>
<dc:identifier>urn:isbn:978-0-306-40615-7</dc:identifier>
<dc:identifier opf:scheme="ASIN">B07ABCDEF1</dc:identifier>
<dc:identifier>0-306-40615-2</dc:identifier>
<dc:title id="t1">Equal Rites</dc:title>
<meta refines="#t1" property="title-type">main</meta>
<dc:title id="t2">A Discworld Novel</dc:title>
<meta refines="#t2" property="title-type">subtitle</meta>
<dc:creator id="a1">Terry Pratchett</dc:creator>
<meta refines="#a1" property="role" scheme="marc:relators">aut</meta>
<dc:creator id="a2">Josh Kirby</dc:creator>
<meta refines="#a2" property="role" scheme="marc:relators">ill</meta>
<dc:contributor id="n1">Nigel Planer</dc:contributor>
<meta refines="#n1" property="role" scheme="marc:relators">nrt</meta>
<dc:language>en-GB</dc:language>
<dc:publisher>Gollancz</dc:publisher>
<dc:date>1987-11-12</dc:date>
<dc:description>A girl wizard.</dc:description>
<meta property="belongs-to-collection" id="c1">Discworld</meta>
<meta refines="#c1" property="collection-type">series</meta>
<meta refines="#c1" property="group-position">3</meta>"##,
            true,
        );
        let i = read(&p).unwrap();
        let m = i.metadata;
        assert_eq!(m.title.as_deref(), Some("Equal Rites"));
        assert_eq!(m.subtitle.as_deref(), Some("A Discworld Novel"));
        assert_eq!(m.authors.len(), 2);
        assert_eq!(m.authors[0].name, "Terry Pratchett");
        assert_eq!(m.authors[0].role.as_deref(), Some("aut"));
        assert_eq!(m.authors[1].role.as_deref(), Some("ill"));
        assert_eq!(m.narrators, vec!["Nigel Planer"]);
        assert_eq!(m.language.as_deref(), Some("en-GB"));
        assert_eq!(m.publisher.as_deref(), Some("Gollancz"));
        assert_eq!(m.published.as_deref(), Some("1987-11-12"));
        assert_eq!(m.description.as_deref(), Some("A girl wizard."));
        assert_eq!(
            m.series,
            Some(Series {
                name: "Discworld".into(),
                index: Some("3".into())
            })
        );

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
            kinds.contains(&(&IdentifierKind::Asin, "B07ABCDEF1")),
            "{kinds:?}"
        );
        assert!(
            kinds.contains(&(&IdentifierKind::Isbn10, "0306406152")),
            "{kinds:?}"
        );
        assert!(
            kinds
                .iter()
                .any(|(k, _)| **k == IdentifierKind::Other("uuid".into())),
            "{kinds:?}"
        );

        let cover = i.cover.unwrap();
        assert_eq!(cover.mime, "image/png");
        assert_eq!(cover.source, CoverSource::Bytes(PNG.to_vec()));
    }

    #[test]
    fn calibre_series_in_epub2_style_meta() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.epub");
        write_epub(
            &p,
            r#"<dc:identifier id="uid">x</dc:identifier>
<dc:title>Mort</dc:title>
<dc:creator opf:role="aut">Terry Pratchett</dc:creator>
<meta name="calibre:series" content="Discworld"/>
<meta name="calibre:series_index" content="4.0"/>"#,
            false,
        );
        let i = read(&p).unwrap();
        assert_eq!(
            i.metadata.series,
            Some(Series {
                name: "Discworld".into(),
                index: Some("4".into())
            })
        );
        assert_eq!(i.metadata.authors[0].name, "Terry Pratchett");
        assert!(i.cover.is_none());
    }

    #[test]
    fn collection_that_is_not_a_series_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.epub");
        write_epub(
            &p,
            r##"<dc:identifier id="uid">x</dc:identifier><dc:title>T</dc:title>
<meta property="belongs-to-collection" id="c1">Some Set</meta>
<meta refines="#c1" property="collection-type">set</meta>"##,
            false,
        );
        assert_eq!(read(&p).unwrap().metadata.series, None);
    }

    #[test]
    fn an_oversized_cover_is_skipped_but_the_book_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.epub");
        crate::testutil::write_epub_with_cover_bytes(
            &p,
            r#"<dc:identifier id="uid">x</dc:identifier><dc:title>Big Cover</dc:title>"#,
            &vec![0u8; MAX_COVER_BYTES as usize + 1],
        );
        let i = read(&p).unwrap();
        assert_eq!(i.metadata.title.as_deref(), Some("Big Cover"));
        assert!(i.cover.is_none());

        let q = dir.path().join("ok.epub");
        crate::testutil::write_epub_with_cover_bytes(
            &q,
            r#"<dc:identifier id="uid">x</dc:identifier><dc:title>Fine</dc:title>"#,
            &vec![1u8; 4096],
        );
        let c = read(&q).unwrap().cover.unwrap();
        assert_eq!(c.source, CoverSource::Bytes(vec![1u8; 4096]));
    }

    #[test]
    fn an_oversized_opf_is_refused_before_parsing() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("huge-opf.epub");
        let padding = " ".repeat(MAX_EPUB_OPF_BYTES as usize + 1);
        crate::testutil::write_epub(
            &p,
            &format!(r#"<dc:identifier id="uid">x</dc:identifier><dc:title>T</dc:title>{padding}"#),
            false,
        );
        let e = read(&p).err().expect("must be refused");
        assert!(e.contains("too large"), "{e}");
    }

    #[test]
    fn a_zip_with_a_bogus_opf_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        for (name, opf) in [
            ("empty-opf", ""),
            ("binary-opf", "\u{0}\u{1}\u{2}<<<>>>"),
            ("unclosed", "<package><metadata><dc:title>x"),
            ("wrong-root", "<html/>"),
        ] {
            let p = dir.path().join(format!("{name}.epub"));
            crate::testutil::write_zip(
                &p,
                &[
                    ("mimetype", b"application/epub+zip".as_slice()),
                    (
                        "META-INF/container.xml",
                        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
                    ),
                    ("OEBPS/content.opf", opf.as_bytes()),
                ],
            );
            // Either an error or an empty result is fine; what matters is that it returns.
            let _ = read(&p);
        }
        // A container that points at a file that is not in the zip.
        let p = dir.path().join("missing-opf.epub");
        crate::testutil::write_zip(
            &p,
            &[
                ("mimetype", b"application/epub+zip".as_slice()),
                (
                    "META-INF/container.xml",
                    br#"<container><rootfiles><rootfile full-path="nope.opf"/></rootfiles></container>"#,
                ),
            ],
        );
        assert!(read(&p).is_err());
    }

    #[test]
    fn not_an_epub_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.epub");
        std::fs::write(&p, b"definitely not a zip").unwrap();
        assert!(read(&p).is_err());
    }
}
