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

pub mod audio;
pub mod clues;
pub mod companion;
pub mod epub;
pub mod fingerprint;
pub mod group;
pub mod isbn;
pub mod limits;
pub mod model;
pub mod pdf;
mod scan;
pub mod util;

pub use clues::{Clue, ClueSource};
pub use fingerprint::fingerprint;
pub use model::*;
pub use scan::{ScanOptions, scan, scan_with};

#[cfg(test)]
mod testutil;
