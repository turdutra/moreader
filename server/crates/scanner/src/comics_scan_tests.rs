//! Scanning comics, MOBI and FB2 (ADR 0012): what a library with all of them makes of the scan.

use crate::model::*;
use crate::testutil::{
    MobiSpec, PNG, cover_bytes, page_bytes, write_7z, write_mobi, write_rar, write_tar, write_zip,
};
use crate::{ScanOptions, scan_with};
use domain::{MediaKind, ReadingDirection};
use std::fs;
use std::path::Path;
use std::time::Duration;

fn scan(root: &Path) -> ScanReport {
    scan_with(
        &[root.to_path_buf()],
        &ScanOptions {
            min_file_age: Duration::ZERO,
            ..ScanOptions::default()
        },
    )
}

fn pages(n: u32) -> Vec<(String, Vec<u8>)> {
    (1..=n)
        .map(|i| (format!("{i:03}.png"), page_bytes(i)))
        .collect()
}

fn write_cbz(path: &Path, extra: &[(&str, &[u8])], n: u32) {
    let pages = pages(n);
    let mut entries: Vec<(&str, &[u8])> = pages
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    entries.extend_from_slice(extra);
    write_zip(path, &entries);
}

fn find<'a>(report: &'a ScanReport, name_part: &str) -> &'a ScannedItem {
    report
        .items
        .iter()
        .find(|i| i.path.to_string_lossy().contains(name_part))
        .unwrap_or_else(|| panic!("no item for {name_part}: {:#?}", report.items))
}

fn comic(item: &ScannedItem) -> (Option<f64>, Option<f64>) {
    let c = item.metadata.comic.as_ref().expect("comic metadata");
    (c.volume, c.chapter)
}

#[test]
fn every_archive_format_becomes_a_comic_with_pages_and_a_cover() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let p = pages(3);
    let entries: Vec<(&str, &[u8])> = p.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
    write_zip(&root.join("One Piece v01 c001.cbz"), &entries);
    write_rar(&root.join("One Piece v02.cbr"), &entries, false);
    write_7z(&root.join("One Piece v03.cb7"), &entries);
    write_tar(&root.join("One Piece v04.cbt"), &entries);
    write_zip(&root.join("One Piece v05.zip"), &entries);
    let report = scan(root);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.items.len(), 5);
    for (name, volume, chapter) in [
        ("v01 c001.cbz", Some(1.0), Some(1.0)),
        ("v02.cbr", Some(2.0), None),
        ("v03.cb7", Some(3.0), None),
        ("v04.cbt", Some(4.0), None),
        ("v05.zip", Some(5.0), None),
    ] {
        let item = find(&report, name);
        assert_eq!(item.kind, MediaKind::Comic, "{name}");
        assert!(!item.needs_review, "{name}");
        assert_eq!(item.metadata.page_count, Some(3), "{name}");
        assert_eq!(comic(item), (volume, chapter), "{name}");
        assert_eq!(item.metadata.series.as_ref().unwrap().name, "One Piece");
        assert_eq!(item.files.len(), 1);
        assert!(item.files[0].fingerprint.starts_with("v2:"), "{name}");
        let cover = item.cover.as_ref().unwrap();
        assert_eq!(cover.mime, "image/png");
        assert_eq!(cover_bytes(cover), page_bytes(1), "{name}");
    }
    let first = find(&report, "v01 c001.cbz");
    assert_eq!(
        first.metadata.title.as_deref(),
        Some("One Piece - Vol. 1 Ch. 1")
    );
}

#[test]
fn comic_info_drives_the_metadata_and_the_cover_page() {
    let dir = tempfile::tempdir().unwrap();
    let info = br#"<ComicInfo><Series>Berserk</Series><Title>The Black Swordsman</Title><Number>1</Number>
<Volume>1</Volume><Writer>Kentaro Miura</Writer><Summary>Guts.</Summary><Manga>YesAndRightToLeft</Manga>
<Genre>Dark Fantasy</Genre><AgeRating>Mature 17+</AgeRating><LanguageISO>ja</LanguageISO>
<Pages><Page Image="0"/><Page Image="2" Type="FrontCover"/></Pages></ComicInfo>"#;
    write_cbz(&dir.path().join("x.cbz"), &[("ComicInfo.xml", info)], 3);
    let report = scan(dir.path());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let item = &report.items[0];
    let m = &item.metadata;
    assert_eq!(m.series.as_ref().unwrap().name, "Berserk");
    assert_eq!(m.title.as_deref(), Some("Berserk - Vol. 1 Ch. 1"));
    assert_eq!(m.subtitle.as_deref(), Some("The Black Swordsman"));
    assert_eq!(m.authors, [Person::author("Kentaro Miura")]);
    assert_eq!(m.description.as_deref(), Some("Guts."));
    assert_eq!(m.genres, ["Dark Fantasy"]);
    assert_eq!(m.age_rating.as_deref(), Some("Mature 17+"));
    assert_eq!(m.language.as_deref(), Some("ja"));
    assert_eq!(
        m.comic.as_ref().unwrap().reading_direction,
        Some(ReadingDirection::Rtl)
    );
    assert_eq!(
        cover_bytes(item.cover.as_ref().unwrap()),
        page_bytes(3),
        "the page ComicInfo calls the front cover"
    );
}

#[test]
fn series_come_from_the_name_first_and_the_folder_only_for_nameless_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // Two series sharing a folder stay two series.
    write_cbz(&root.join("Manga/Berserk v01.cbz"), &[], 2);
    write_cbz(&root.join("Manga/Vagabond v01.cbz"), &[], 2);
    // Files with only a chapter in the name take the series from the folders.
    write_cbz(&root.join("Series X/Vol 2/Chapter 3.cbz"), &[], 2);
    write_cbz(&root.join("Series X/Vol 2/Chapter 4.cbz"), &[], 2);
    // A standalone title is not made a member of its folder's series.
    write_cbz(&root.join("Manga/Akira.cbz"), &[], 2);
    // A special belongs to the series folder it is in.
    write_cbz(&root.join("Series X/Omake.cbz"), &[], 2);
    let report = scan(root);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let series = |name: &str| {
        find(&report, name)
            .metadata
            .series
            .as_ref()
            .map(|s| s.name.clone())
    };
    assert_eq!(series("Berserk v01"), Some("Berserk".into()));
    assert_eq!(series("Vagabond v01"), Some("Vagabond".into()));
    assert_eq!(series("Chapter 3"), Some("Series X".into()));
    assert_eq!(series("Chapter 4"), Some("Series X".into()));
    assert_eq!(comic(find(&report, "Chapter 3")), (Some(2.0), Some(3.0)));
    assert_eq!(series("Akira.cbz"), None);
    assert_eq!(series("Omake"), Some("Series X".into()));
    assert_eq!(comic(find(&report, "Omake")), (None, None));
}

#[test]
fn folders_of_images_are_comics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for chapter in ["Chapter 1", "Chapter 2"] {
        for page in ["1.jpg", "2.jpg", "10.jpg"] {
            let p = root.join("My Webtoon").join(chapter).join(page);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, page_bytes(page.len() as u32)).unwrap();
        }
    }
    // Housekeeping files do not make a folder something else.
    fs::write(root.join("My Webtoon/Chapter 1/Thumbs.db"), b"x").unwrap();
    // One image is not a comic; images next to a book are its pictures.
    fs::create_dir_all(root.join("single")).unwrap();
    fs::write(root.join("single/cover.jpg"), PNG).unwrap();
    fs::create_dir_all(root.join("book")).unwrap();
    fs::write(root.join("book/cover.jpg"), PNG).unwrap();
    fs::write(root.join("book/back.jpg"), PNG).unwrap();
    crate::testutil::write_epub(&root.join("book/b.epub"), "<dc:title>B</dc:title>", false);
    // Images in the library root are not a comic.
    fs::write(root.join("a.jpg"), PNG).unwrap();
    fs::write(root.join("b.jpg"), PNG).unwrap();

    let report = scan(root);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let comics: Vec<_> = report
        .items
        .iter()
        .filter(|i| i.kind == MediaKind::Comic)
        .collect();
    assert_eq!(comics.len(), 2, "{comics:#?}");
    assert_eq!(report.items.len(), 3, "the epub is the third item");
    let c1 = find(&report, "Chapter 1");
    assert_eq!(c1.path, root.join("My Webtoon/Chapter 1"));
    assert_eq!(c1.files.len(), 1);
    assert_eq!(c1.files[0].path, root.join("My Webtoon/Chapter 1"));
    assert!(c1.files[0].fingerprint.starts_with("v2:dir:3-"));
    assert_eq!(c1.metadata.page_count, Some(3));
    assert_eq!(c1.metadata.series.as_ref().unwrap().name, "My Webtoon");
    assert_eq!(comic(c1), (None, Some(1.0)));
    let cover = c1.cover.as_ref().unwrap();
    assert_eq!(
        cover.source,
        CoverSource::Path(root.join("My Webtoon/Chapter 1/1.jpg"))
    );

    // Renaming the folder keeps the fingerprint (and so the progress and the ratings).
    let before = c1.files[0].fingerprint.clone();
    fs::rename(
        root.join("My Webtoon/Chapter 1"),
        root.join("My Webtoon/Ch 1 renamed"),
    )
    .unwrap();
    let after = scan(root);
    assert_eq!(find(&after, "Ch 1 renamed").files[0].fingerprint, before);
}

#[test]
fn a_zip_that_is_not_a_comic_is_not_an_item_and_a_broken_cbz_is_for_review() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_zip(
        &root.join("backup.zip"),
        &[("a.txt", b"a"), ("b.epub", b"b")],
    );
    fs::write(root.join("garbage.rar"), b"definitely not a rar").unwrap();
    fs::write(root.join("Berserk v07.cbz"), b"definitely not a zip").unwrap();
    let report = scan(root);
    assert_eq!(report.items.len(), 1, "{:#?}", report.items);
    let item = &report.items[0];
    assert_eq!(item.kind, MediaKind::Comic);
    assert!(item.needs_review);
    assert_eq!(item.review_reasons, [ReviewReason::UnreadableMetadata]);
    // Still grouped by its name.
    assert_eq!(item.metadata.series.as_ref().unwrap().name, "Berserk");
    assert_eq!(comic(item), (Some(7.0), None));
    assert!(item.cover.is_none());
    let reasons: Vec<String> = report.errors.iter().map(|e| e.1.clone()).collect();
    assert!(
        reasons.iter().any(|r| r.contains("not a comic, ignored")),
        "{reasons:?}"
    );
    assert_eq!(report.errors.len(), 3, "{:?}", report.errors);
}

#[test]
fn a_bad_comic_info_is_reported_and_the_comic_still_scans() {
    let dir = tempfile::tempdir().unwrap();
    write_cbz(
        &dir.path().join("Series v01.cbz"),
        &[("ComicInfo.xml", b"<ComicInfo><Series>unclosed")],
        2,
    );
    let report = scan(dir.path());
    let item = &report.items[0];
    assert!(!item.needs_review);
    assert_eq!(item.metadata.series.as_ref().unwrap().name, "Series");
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.1.contains("ComicInfo.xml ignored"))
    );
}

#[test]
fn mobi_and_fb2_books_are_items_with_metadata_and_drm_is_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_mobi(
        &root.join("Raven.mobi"),
        &MobiSpec {
            title: "The Raven",
            authors: &["Edgar Allan Poe"],
            cover: Some(PNG),
            ..MobiSpec::default()
        },
    );
    write_mobi(
        &root.join("Kindle.azw3"),
        &MobiSpec {
            title: "Kindle Book",
            authors: &["K"],
            asin: Some("B000FC0PBC"),
            ..MobiSpec::default()
        },
    );
    write_mobi(
        &root.join("Locked.azw"),
        &MobiSpec {
            title: "Locked",
            authors: &["L"],
            encrypted: true,
            ..MobiSpec::default()
        },
    );
    fs::write(root.join("broken.mobi"), vec![1u8; 4000]).unwrap();
    let fb2 = r#"<?xml version="1.0" encoding="utf-8"?><FictionBook><description><title-info>
<author><first-name>Leo</first-name><last-name>Tolstoy</last-name></author><book-title>Anna Karenina</book-title>
<lang>ru</lang></title-info></description><body/></FictionBook>"#;
    fs::write(root.join("Anna.fb2"), fb2).unwrap();
    write_zip(
        &root.join("Anna Zipped.fb2.zip"),
        &[("anna.fb2", fb2.as_bytes())],
    );

    let report = scan(root);
    assert_eq!(report.items.len(), 6, "{:#?}", report.items);
    let raven = find(&report, "Raven.mobi");
    assert_eq!(raven.kind, MediaKind::Mobi);
    assert_eq!(raven.display_title().as_deref(), Some("The Raven"));
    assert_eq!(raven.display_authors(), ["Edgar Allan Poe"]);
    assert_eq!(raven.cover.as_ref().unwrap().mime, "image/png");
    assert!(!raven.needs_review);
    let kindle = find(&report, "Kindle.azw3");
    assert_eq!(kindle.kind, MediaKind::Mobi);
    assert!(
        kindle
            .metadata
            .identifiers
            .iter()
            .any(|i| i.kind == IdentifierKind::Asin && i.value == "B000FC0PBC")
    );

    let locked = find(&report, "Locked.azw");
    assert!(locked.needs_review);
    assert_eq!(locked.review_reasons, [ReviewReason::DrmProtected]);
    assert_eq!(locked.display_title().as_deref(), Some("Locked"));
    assert!(report.errors.iter().any(|e| e.1.contains("DRM-protected")));

    let broken = find(&report, "broken.mobi");
    assert!(broken.needs_review);
    assert_eq!(broken.review_reasons, [ReviewReason::UnreadableMetadata]);

    for name in ["Anna.fb2", "Anna Zipped.fb2.zip"] {
        let item = find(&report, name);
        assert_eq!(item.kind, MediaKind::Fb2, "{name}");
        assert_eq!(item.display_title().as_deref(), Some("Anna Karenina"));
        assert_eq!(item.display_authors(), ["Leo Tolstoy"]);
        assert_eq!(item.metadata.language.as_deref(), Some("ru"));
    }
}

#[test]
fn archives_keep_their_fingerprint_when_moved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_cbz(&root.join("a/X v01.cbz"), &[], 3);
    let before = scan(root).items[0].files[0].fingerprint.clone();
    fs::create_dir_all(root.join("b")).unwrap();
    fs::rename(root.join("a/X v01.cbz"), root.join("b/Renamed.cbz")).unwrap();
    let after = scan(root);
    assert_eq!(after.items[0].files[0].fingerprint, before);
}

#[test]
fn a_comic_next_to_audio_in_a_disc_folder_is_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::testutil::write_mp3(
        &root.join("Book/CD1/01.mp3"),
        Some("Album"),
        Some(1),
        None,
        None,
    );
    crate::testutil::write_mp3(
        &root.join("Book/CD2/01.mp3"),
        Some("Album"),
        Some(1),
        None,
        None,
    );
    write_cbz(&root.join("Book/CD1/extras.cbz"), &[], 2);
    let report = scan(root);
    assert!(
        report.items.iter().any(|i| i.kind == MediaKind::Comic),
        "{:#?}",
        report.items
    );
    assert!(report.items.iter().any(|i| i.kind == MediaKind::Audio));
}

/// The scan says which page is the cover and reads none: the picture is read when it is stored.
#[test]
fn the_cover_of_a_comic_is_named_and_not_read() {
    use crate::comic::{read_archive, read_archive_cover};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Saga v01.cbz");
    write_cbz(&path, &[], 3);
    // The first page is damaged, which only who reads it can know.
    let mut bytes = fs::read(&path).unwrap();
    let at = bytes.windows(6).position(|w| w == b"page-1").unwrap();
    bytes[at] = b'X';
    fs::write(&path, bytes).unwrap();

    let read = read_archive(&path).unwrap();
    assert_eq!(read.cover.as_deref(), Some("image/png"));
    assert_eq!(read.page_count, 3);
    assert!(read_archive_cover(&path).unwrap().is_none());

    // The page that ComicInfo names is damaged: the first one is the cover.
    let info = b"<ComicInfo><Pages><Page Image=\"1\" Type=\"FrontCover\"/></Pages></ComicInfo>";
    write_cbz(&path, &[("ComicInfo.xml", info)], 3);
    let whole = read_archive_cover(&path).unwrap().unwrap();
    assert_eq!(whole.bytes, page_bytes(2));
    let mut bytes = fs::read(&path).unwrap();
    let at = bytes.windows(6).position(|w| w == b"page-2").unwrap();
    bytes[at] = b'X';
    fs::write(&path, bytes).unwrap();
    let first = read_archive_cover(&path).unwrap().unwrap();
    assert_eq!(first.bytes, page_bytes(1));
}
