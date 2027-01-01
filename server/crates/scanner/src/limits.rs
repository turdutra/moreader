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

/// Largest chapter of an EPUB read into memory to find a place in it (KOReader sync, ADR 0011), by
/// the bytes actually produced. The same as `domain::xpointer::MAX_CHAPTER_BYTES`.
pub const MAX_EPUB_CHAPTER_BYTES: u64 = 16 * 1024 * 1024;

/// Allocation limit applied to lofty (audio tags). It bounds every single tag item, such as an
/// embedded picture, that lofty will allocate. This is lofty's own default, set explicitly so the
/// bound does not change silently with a lofty upgrade.
pub const AUDIO_TAG_ALLOCATION_LIMIT: usize = 16 * 1024 * 1024;

/// A media file modified more recently than this is skipped (with an entry in
/// `ScanReport::errors` and `ScanReport::skipped`): it is probably still being copied into the
/// library, and a half-written file would get a fingerprint that is wrong a minute later.
pub const MIN_FILE_AGE: Duration = Duration::from_secs(60);

/// The largest PDF loaded into memory to read its title and page count (`MOREADER_PDF_MAX_MB`).
/// Above it only the end of the file is read.
pub const DEFAULT_PDF_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Folders nested deeper than this below a library root are not entered (with an error entry).
/// Real libraries are 2 to 5 levels deep; the limit is a guard against runaway structures.
pub const MAX_DEPTH: usize = 32;

// --- Comic archives, MOBI and FB2 (ADR 0012) -------------------------------------------------
// A comic archive can be a gigabyte of scans, and a hostile one can claim to be much more. Every
// number below bounds work or memory that would otherwise grow with the file.

/// Most entries (files, folders, junk) read from an archive's directory. A longer one is refused.
pub const MAX_ARCHIVE_ENTRIES: usize = 20_000;

/// Most image pages one comic may have.
pub const MAX_COMIC_PAGES: usize = 10_000;

/// Largest single page image that is read or extracted, judged by the bytes actually produced.
/// A page is served from memory, so this bounds what one request holds (ADR 0018, "Memory");
/// real scans are a few MB, and an archive declaring a bigger page is refused.
pub const MAX_PAGE_BYTES: u64 = 32 * 1024 * 1024;

/// Largest sum of the declared sizes of all entries of an archive. A 16 GiB comic is not a comic.
pub const MAX_ARCHIVE_UNCOMPRESSED_BYTES: u64 = 16 * 1024 * 1024 * 1024;

/// Zip-bomb check: an archive whose entries declare more than this many times the size of the
/// archive file itself is refused (images are already compressed: real comics are near 1:1).
/// Only checked when the declared total is above [`BOMB_RATIO_MIN_BYTES`], so tiny test archives
/// full of zeros are not mistaken for bombs.
pub const MAX_COMPRESSION_RATIO: u64 = 200;

/// The declared total below which the compression ratio is not checked.
pub const BOMB_RATIO_MIN_BYTES: u64 = 256 * 1024 * 1024;

/// Largest `ComicInfo.xml` that is read.
pub const MAX_COMIC_INFO_BYTES: u64 = 1024 * 1024;

/// Largest FB2 document read into memory (the XML, with its base64 cover).
pub const MAX_FB2_BYTES: u64 = 64 * 1024 * 1024;

/// Largest first MOBI record (MOBI + EXTH headers + title) the scanner hands to the MOBI parser.
/// Real ones are a few KB; the cap stops a header that declares gigabytes.
pub const MAX_MOBI_HEADER_BYTES: u64 = 1024 * 1024;

/// Folders of images: most entries listed in one folder.
pub const MAX_FOLDER_IMAGES: usize = 10_000;
