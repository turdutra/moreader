//! Comic archives made by real tools (WinRAR, 7-Zip, Calibre, ...), which the tests cannot make
//! themselves: the RAR files of the other tests are written by the crate that reads them.
//!
//! Ignored by default. Point it at a folder of `.cbz`/`.cbr`/`.cb7`/`.cbt` files:
//!
//! ```text
//! MOREADER_TEST_COMICS=/path/to/comics cargo test -p scanner --test real_comics -- --ignored --nocapture
//! ```
//!
//! Every comic must scan to an item with pages and a cover, and its pages must read.

use domain::MediaKind;
use scanner::archive::ComicArchive;
use scanner::{ScanOptions, scan_with};
use std::path::PathBuf;
use std::time::Duration;

#[test]
#[ignore = "needs MOREADER_TEST_COMICS=<folder with real comics>"]
fn real_comics_scan_and_their_pages_read() {
    let dir = PathBuf::from(
        std::env::var("MOREADER_TEST_COMICS").expect("set MOREADER_TEST_COMICS to a folder"),
    );
    let report = scan_with(
        &[dir],
        &ScanOptions {
            min_file_age: Duration::ZERO,
            ..ScanOptions::default()
        },
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(!report.items.is_empty(), "no comics found there");
    for item in report.items.iter().filter(|i| i.kind == MediaKind::Comic) {
        assert!(
            !item.needs_review,
            "{:?}: {:?}",
            item.path, item.review_reasons
        );
        let pages = item.metadata.page_count.expect("a page count");
        assert!(pages > 0);
        assert!(item.cover.is_some(), "{:?} has no cover", item.path);
        if item.path.is_file() {
            let mut archive = ComicArchive::open(std::fs::File::open(&item.path).unwrap())
                .unwrap()
                .unwrap();
            let last = archive.pages().len() - 1;
            assert!(!archive.read_page(last).unwrap().is_empty());
        }
        println!(
            "{:?}: {} pages, series {:?}, volume/chapter {:?}",
            item.path,
            pages,
            item.metadata.series,
            item.metadata.comic.as_ref().map(|c| (c.volume, c.chapter)),
        );
    }
}
