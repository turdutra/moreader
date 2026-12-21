//! The report of a scan must not grow with the size of the covers (review M1).

use std::time::Duration;

use scanner::testutil::write_epub_with_cover_bytes;
use scanner::{CoverSource, ScanOptions, scan_with};

#[test]
fn covers_are_not_kept_in_the_report() {
    const BOOKS: usize = 300;
    const BIG: usize = 512 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let options = ScanOptions {
        min_file_age: Duration::ZERO,
        ..ScanOptions::default()
    };
    let retained = |cover_bytes: usize| {
        for i in 0..BOOKS {
            write_epub_with_cover_bytes(
                &dir.path().join(format!("book {i:04}.epub")),
                &format!(
                    r#"<dc:identifier id="uid">urn:uuid:{i}</dc:identifier><dc:title>Book {i}</dc:title><dc:creator>Author</dc:creator>"#
                ),
                &vec![7u8; cover_bytes],
            );
        }
        let report = scan_with(&[dir.path().to_path_buf()], &options);
        assert_eq!(report.items.len(), BOOKS);
        assert!(report.items.iter().all(|i| matches!(
            i.cover.as_ref().map(|c| &c.source),
            Some(CoverSource::Embedded { .. })
        )));
        report.retained_bytes()
    };
    let small = retained(16);
    let big = retained(BIG);
    println!("report of {BOOKS} books: {small} bytes with tiny covers, {big} with big ones");
    // The digits of the file size in the fingerprints differ.
    assert!(big.abs_diff(small) < BOOKS * 16, "{small} {big}");
    assert!(big < BOOKS * 4096, "{big} bytes for {BOOKS} books");
}
