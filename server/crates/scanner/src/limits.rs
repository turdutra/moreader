//! Resource limits of the scanner. A library can contain hostile or corrupt files and the server
//! runs on a small NAS, so every read that could grow with the input has a cap here.

use std::time::Duration;

/// Largest cover image the scanner will keep in memory (embedded EPUB cover or audio picture).
/// A bigger one is ignored: the book is still scanned, just without that cover.
pub const MAX_COVER_BYTES: u64 = 10 * 1024 * 1024;

/// Largest companion text file (`metadata.opf`, `desc.txt`) that is read.
pub const MAX_COMPANION_TEXT_BYTES: u64 = 2 * 1024 * 1024;

/// Largest package document (`*.opf`) or `META-INF/container.xml` inside an EPUB, judged by the
/// size declared in the zip directory before the EPUB parser sees it. Big omnibus editions have
/// OPFs of a few MB; 8 MB leaves room for them.
pub const MAX_EPUB_OPF_BYTES: u64 = 8 * 1024 * 1024;

/// Allocation limit applied to lofty (audio tags). It bounds every single tag item, such as an
/// embedded picture, that lofty will allocate. This is lofty's own default, set explicitly so the
/// bound does not change silently with a lofty upgrade.
pub const AUDIO_TAG_ALLOCATION_LIMIT: usize = 16 * 1024 * 1024;

/// A media file modified more recently than this is skipped (with an entry in
/// `ScanReport::errors` and `ScanReport::skipped`): it is probably still being copied into the
/// library, and a half-written file would get a fingerprint that is wrong a minute later.
pub const MIN_FILE_AGE: Duration = Duration::from_secs(60);

/// Folders nested deeper than this below a library root are not entered (with an error entry).
/// Real libraries are 2 to 5 levels deep; the limit is a guard against runaway structures.
pub const MAX_DEPTH: usize = 32;
