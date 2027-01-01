//! Library scanner: walks library folders and returns what it found. No database, no network.
//!
//! See ADR 0004: a book is identified by what is inside the file, folders are only hints.
//! `scan` is synchronous; call it from `spawn_blocking`.
//!
//! ```no_run
//! let report = scanner::scan(&["/books".into()]);
//! for item in &report.items {
//!     println!("{:?} {:?} by {:?}", item.kind, item.display_title(), item.display_authors());
//! }
//! ```

pub mod archive;
pub mod audio;
pub mod clues;
pub mod comic;
pub mod comicinfo;
pub mod comicname;
pub mod companion;
pub mod epub;
pub mod epubchapter;
pub mod fb2;
pub mod fingerprint;
pub mod group;
pub mod isbn;
pub mod isolate;
pub mod limits;
pub mod mobi;
pub mod model;
pub mod pdf;
mod pdf_tail;
mod scan;
pub mod util;

pub use clues::{Clue, ClueSource};
pub use fingerprint::fingerprint;
pub use isolate::{
    DEFAULT_PARSE_TIMEOUT, Failure, Isolation, Marker, MarkerDir, ParseHook, Suspect, SuspectReason,
};
pub use model::*;
pub use scan::{ScanOptions, read_cover, scan, scan_with};

/// Builders for tiny test files (comic archives of every format, MOBI, EPUB, MP3, PDF). Only with
/// the `testing` feature, for the tests of other crates.
#[cfg(any(test, feature = "testing"))]
pub mod testutil;

#[cfg(test)]
mod comics_scan_tests;
