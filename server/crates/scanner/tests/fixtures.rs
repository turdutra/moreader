//! Scans the public-domain library in `fixtures/library/` (downloaded by `just fixtures`).

use domain::MediaKind;
use lopdf::{Document, Object, Stream, dictionary};
use scanner::{CoverSource, ScanOptions, ScanReport, ScannedItem, scan_with};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn library() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/library");
    assert!(
        dir.is_dir(),
        "fixtures/library/ is missing: run `just fixtures` first (CI does this before `just test`)"
    );
    dir
}

/// The real default skips files modified in the last minute, and CI scans the fixtures right
/// after downloading them, so the tests read everything.
fn options() -> ScanOptions {
    ScanOptions {
        min_file_age: Duration::ZERO,
        ..ScanOptions::default()
    }
}

fn scan_library() -> ScanReport {
    scan_with(&[library()], &options())
}

fn item<'a>(report: &'a ScanReport, path_part: &str) -> &'a ScannedItem {
    report
        .items
        .iter()
        .find(|i| i.path.to_string_lossy().contains(path_part))
        .unwrap_or_else(|| panic!("no item for {path_part:?}; items: {:#?}", report.items))
}

fn has_cover(item: &ScannedItem) -> bool {
    match item.cover.as_ref().map(|c| &c.source) {
        Some(CoverSource::Embedded { path, kind }) => {
            scanner::read_cover(*kind, path).is_ok_and(|c| c.is_some_and(|c| !c.bytes.is_empty()))
        }
        Some(CoverSource::Path(p)) => p.is_file(),
        None => false,
    }
}

#[test]
fn the_fixture_library_scans_without_errors() {
    let report = scan_library();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.items.len(), 5, "{:#?}", report.items);
    let epubs = report
        .items
        .iter()
        .filter(|i| i.kind == MediaKind::Epub)
        .count();
    let audio = report
        .items
        .iter()
        .filter(|i| i.kind == MediaKind::Audio)
        .count();
    assert_eq!((epubs, audio), (3, 2));
    assert!(report.items.iter().all(|i| !i.needs_review));
}

#[test]
fn the_three_epubs_have_the_right_titles_and_authors() {
    let report = scan_library();

    let alice = item(&report, "pg11.epub");
    assert_eq!(alice.kind, MediaKind::Epub);
    assert!(
        alice.display_title().unwrap().contains("Alice"),
        "{:?}",
        alice.display_title()
    );
    assert!(alice.display_authors().iter().any(|a| a == "Lewis Carroll"));
    assert_eq!(alice.metadata.language.as_deref(), Some("en"));
    assert!(has_cover(alice));
    assert_eq!(alice.cover.as_ref().unwrap().mime, "image/jpeg");

    let shelley = item(&report, "Frankenstein.epub");
    assert!(shelley.display_title().unwrap().contains("Frankenstein"));
    assert!(
        shelley
            .display_authors()
            .iter()
            .any(|a| a.contains("Shelley"))
    );
    assert!(has_cover(shelley));

    let poe = item(&report, "Poe - The Raven.epub");
    assert_eq!(poe.display_title().as_deref(), Some("The Raven"));
    assert!(poe.display_authors().iter().any(|a| a.contains("Poe")));
    assert!(has_cover(poe));
}

#[test]
fn the_name_clues_agree_with_the_metadata_where_the_names_are_meaningful() {
    let report = scan_library();
    let poe = item(&report, "Poe - The Raven.epub");
    let clue = poe
        .clues
        .iter()
        .find(|c| c.title.is_some() && !c.authors.is_empty())
        .unwrap();
    assert_eq!(clue.title.as_deref(), Some("The Raven"));
    assert_eq!(clue.authors, vec!["Poe"]);

    // `pg11.epub` says nothing useful; the folder clue for the author folder is weak.
    let shelley = item(&report, "Frankenstein.epub");
    assert!(
        shelley
            .clues
            .iter()
            .any(|c| c.authors == vec!["Mary Shelley"])
    );
    let alice = item(&report, "pg11.epub");
    assert!(alice.clues.iter().all(|c| c.confidence <= 0.4));
}

#[test]
fn the_split_mp3_audiobook_is_one_item_with_two_tracks() {
    let report = scan_library();
    let book = item(&report, "The Raven and The Philosophy of Composition");
    assert_eq!(book.kind, MediaKind::Audio);
    assert_eq!(book.files.len(), 2);
    assert!(book.files[0].path.to_string_lossy().contains("_00_"));
    assert!(book.files[1].path.to_string_lossy().contains("_02_"));
    assert!(book.files[0].track < book.files[1].track);
    assert!(
        book.files
            .iter()
            .all(|f| f.duration.is_some_and(|d| d > Duration::from_secs(60)))
    );
    let total: Duration = book.files.iter().filter_map(|f| f.duration).sum();
    assert_eq!(book.metadata.duration, Some(total));
    assert_eq!(
        book.display_title().as_deref(),
        Some("The Raven and The Philosophy Of Composition")
    );
    assert!(
        book.display_authors()
            .iter()
            .any(|a| a == "Edgar Allan Poe")
    );
    assert!(!book.needs_review);
    // The folder name is the title hint of the audiobook.
    assert!(
        book.clues
            .iter()
            .any(|c| c.title.as_deref() == Some("The Raven and The Philosophy of Composition"))
    );
    // The two files have different fingerprints.
    assert_ne!(book.files[0].fingerprint, book.files[1].fingerprint);
}

#[test]
fn the_m4b_is_its_own_item_with_cover_and_chapters() {
    let report = scan_library();
    let m4b = item(&report, "the_raven_librivox.m4b");
    assert_eq!(m4b.kind, MediaKind::Audio);
    assert_eq!(m4b.files.len(), 1);
    assert!(
        m4b.files[0]
            .duration
            .is_some_and(|d| d > Duration::from_secs(300))
    );
    assert!(has_cover(m4b));
    assert_eq!(m4b.metadata.chapters.len(), 1);
    assert!(!m4b.needs_review);
    // The tags of this file are poor ("the_raven" by "poe_ea"): the scanner reports them as
    // found, and the clues from the name are separate.
    assert!(m4b.display_title().is_some());
}

#[test]
fn scanning_twice_gives_the_same_fingerprints() {
    let a = scan_library();
    let b = scan_library();
    let fp = |r: &ScanReport| {
        let mut v: Vec<String> = r
            .items
            .iter()
            .flat_map(|i| i.files.iter().map(|f| f.fingerprint.clone()))
            .collect();
        v.sort();
        v
    };
    assert_eq!(fp(&a), fp(&b));
    assert_eq!(fp(&a).len(), 6);
}

/// Writes a tiny PDF with an Info dictionary (see fixtures/README.md: generated, not downloaded).
fn write_pdf(path: &Path, pages: u32, title: &str, author: &str) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for _ in 0..pages {
        let content = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
            "Contents" => content,
        });
        kids.push(Object::Reference(page));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => pages }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let info = doc.add_object(dictionary! {
        "Title" => Object::string_literal(title),
        "Author" => Object::string_literal(author),
    });
    doc.trailer.set("Info", info);
    doc.save(path).unwrap();
}

#[test]
fn a_generated_pdf_in_a_second_root_is_scanned_next_to_the_library() {
    let extra = tempfile::tempdir().unwrap();
    write_pdf(
        &extra.path().join("scan0001.pdf"),
        7,
        "A Study in Scarlet",
        "Arthur Conan Doyle",
    );
    let report = scan_with(&[library(), extra.path().to_path_buf()], &options());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.items.len(), 6);
    let pdf = item(&report, "scan0001.pdf");
    assert_eq!(pdf.kind, MediaKind::Pdf);
    assert_eq!(pdf.root_path, extra.path());
    assert_eq!(pdf.metadata.page_count, Some(7));
    assert_eq!(pdf.display_title().as_deref(), Some("A Study in Scarlet"));
    assert_eq!(pdf.display_authors(), vec!["Arthur Conan Doyle"]);
}

/// The extra formats of ADR 0012 live next to the library, not in it, so the counts of the
/// library tests stay as they are.
fn formats() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/formats");
    assert!(
        dir.is_dir(),
        "fixtures/formats/ is missing: run `just fixtures` first (CI does this before `just test`)"
    );
    dir
}

#[test]
fn a_real_gutenberg_mobi_is_read() {
    let report = scan_with(&[formats()], &options());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let book = item(&report, "pg17192.mobi");
    assert_eq!(book.kind, MediaKind::Mobi);
    assert!(!book.needs_review, "{:?}", book.review_reasons);
    let title = book.display_title().unwrap();
    assert!(title.contains("Raven"), "title: {title}");
    assert!(
        book.display_authors().iter().any(|a| a.contains("Poe")),
        "authors: {:?}",
        book.display_authors()
    );
    assert!(book.metadata.language.is_some(), "{:?}", book.metadata);
    assert!(has_cover(book), "the Gutenberg MOBI has a cover image");
}
