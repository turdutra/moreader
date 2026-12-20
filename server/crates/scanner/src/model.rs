//! Plain data returned by the scanner. No database types: the caller maps it to rows.

use crate::clues::Clue;
use domain::MediaKind;
use std::path::PathBuf;
use std::time::Duration;

/// Everything one scan found.
#[derive(Debug, Default)]
pub struct ScanReport {
    pub items: Vec<ScannedItem>,
    /// Files or folders that could not be read, with the reason. A scan never aborts because
    /// of one broken file.
    pub errors: Vec<(PathBuf, String)>,
    /// Files and folders that exist but were deliberately not read this time: a file modified in
    /// the last [`crate::limits::MIN_FILE_AGE`] (still being copied), a symlinked folder, a folder
    /// nested deeper than [`crate::limits::MAX_DEPTH`]. Each also has an entry in `errors` saying
    /// why. Do not treat what was under them as missing: it was not looked at.
    pub skipped: Vec<PathBuf>,
}

/// One candidate library item: an EPUB, a PDF, or an audiobook (one or several audio files).
#[derive(Debug, Clone)]
pub struct ScannedItem {
    pub kind: MediaKind,
    /// The library root this item was found under.
    pub root_path: PathBuf,
    /// The file (EPUB, PDF, single audio file) or the folder (multi-file audiobook) that
    /// identifies the item.
    pub path: PathBuf,
    /// Files in playing order for audiobooks.
    pub files: Vec<ScannedFile>,
    /// What the file itself says (tags, OPF, PDF info). Empty fields when it says nothing.
    pub metadata: Metadata,
    /// Hints from file and folder names, strongest first. Not merged: scoring is phase 3.
    pub clues: Vec<Clue>,
    pub cover: Option<Cover>,
    /// `cover.jpg`, `metadata.opf`, `desc.txt` found next to the item.
    pub companion: Companion,
    /// The scanner could not decide by itself: the item belongs in the Inbox.
    pub needs_review: bool,
    pub review_reasons: Vec<ReviewReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewReason {
    /// Loose audio file: no album tag, no track number, other audio files beside it.
    AmbiguousAudio,
    /// The file could not be parsed; only file-name clues are available (see `errors`).
    UnreadableMetadata,
    /// Audio files without an album tag were attached to a tagged audiobook because of their
    /// track numbers. Probably right, but worth a look.
    UntaggedFilesAttached,
    /// A MOBI/AZW file is DRM-protected: it cannot be read by any reader here (ADR 0012 does no
    /// DRM removal).
    DrmProtected,
}

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub path: PathBuf,
    pub size: u64,
    pub fingerprint: String,
    /// Track and disc number from the tags (audio only).
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub duration: Option<Duration>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub authors: Vec<Person>,
    /// Audiobook narrators.
    pub narrators: Vec<String>,
    /// BCP 47 / ISO code as written in the file (`en`, `eng`, `en-GB`).
    pub language: Option<String>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    /// As written in the file: `2019`, `2019-05-01`, ...
    pub published: Option<String>,
    pub identifiers: Vec<Identifier>,
    pub series: Option<Series>,
    /// PDF only.
    pub page_count: Option<u32>,
    /// Audio: total duration of all files.
    pub duration: Option<Duration>,
    /// Audio (M4B): chapters of the first file, when the file has them.
    pub chapters: Vec<Chapter>,
    /// ComicInfo `Genre`, FB2 `genre`: names as the file writes them.
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    /// ComicInfo `AgeRating`: free text.
    pub age_rating: Option<String>,
    /// Comics only (ADR 0012): what the file name, the folders and `ComicInfo.xml` say.
    pub comic: Option<ComicMeta>,
}

/// What only comics have.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComicMeta {
    pub volume: Option<f64>,
    pub chapter: Option<f64>,
    /// `Some(Rtl)` when `ComicInfo.xml` says `YesAndRightToLeft`; `None` leaves it to the reader.
    pub reading_direction: Option<domain::ReadingDirection>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub name: String,
    /// MARC relator code or free text (`aut`, `ill`, `trl`, `nrt`) when the file says it.
    pub role: Option<String>,
}

impl Person {
    pub fn author(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            role: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentifierKind {
    Isbn10,
    Isbn13,
    Asin,
    /// Anything else (`uuid`, `doi`, `goodreads`...), with the scheme as written.
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identifier {
    pub kind: IdentifierKind,
    /// Normalised: no hyphens or prefixes, ISBN `X` and ASIN upper case.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub name: String,
    /// Kept as text: `3`, `1.5`.
    pub index: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub start: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverSource {
    Bytes(Vec<u8>),
    /// A `cover.jpg`-style file next to the book. Not read into memory.
    Path(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub mime: String,
    pub source: CoverSource,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Companion {
    pub cover: Option<PathBuf>,
    pub opf: Option<PathBuf>,
    pub description_file: Option<PathBuf>,
    /// Parsed `metadata.opf`.
    pub opf_metadata: Option<Metadata>,
    /// Contents of `desc.txt`.
    pub description: Option<String>,
}

impl ScannedItem {
    /// Best title to show: file metadata, then `metadata.opf`, then the strongest name clue.
    pub fn display_title(&self) -> Option<String> {
        self.metadata
            .title
            .clone()
            .or_else(|| {
                self.companion
                    .opf_metadata
                    .as_ref()
                    .and_then(|m| m.title.clone())
            })
            .or_else(|| {
                self.best_clue(|c| c.title.is_some())
                    .and_then(|c| c.title.clone())
            })
    }

    /// Best authors to show, same order of trust as [`Self::display_title`].
    pub fn display_authors(&self) -> Vec<String> {
        if !self.metadata.authors.is_empty() {
            return self
                .metadata
                .authors
                .iter()
                .map(|p| p.name.clone())
                .collect();
        }
        if let Some(m) = &self.companion.opf_metadata
            && !m.authors.is_empty()
        {
            return m.authors.iter().map(|p| p.name.clone()).collect();
        }
        self.best_clue(|c| !c.authors.is_empty())
            .map(|c| c.authors.clone())
            .unwrap_or_default()
    }

    fn best_clue(&self, pred: impl Fn(&Clue) -> bool) -> Option<&Clue> {
        self.clues
            .iter()
            .filter(|c| pred(c))
            .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
    }
}
