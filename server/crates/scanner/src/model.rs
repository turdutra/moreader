//! Plain data returned by the scanner. No database types: the caller maps it to rows.

use crate::clues::Clue;
use domain::MediaKind;
use domain::repeated::Content;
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
    /// Media files that have the size, modification time and inode of
    /// [`crate::ScanOptions::known`]: they are there, and they were not opened.
    pub unchanged: Vec<UnchangedFile>,
    /// How many files (or folders of images) were handed to a parser.
    pub files_parsed: usize,
}

/// A file that was found as it was when it was last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnchangedFile {
    pub path: PathBuf,
    /// As it was passed in [`KnownFile::fingerprint`].
    pub fingerprint: String,
}

/// What the file system says about a file without opening it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileStat {
    /// For a folder of images: the sum of the sizes of the images.
    pub size: u64,
    /// Modification time, in nanoseconds since 1970. For a folder of images: the newest of the
    /// folder, its images and its `ComicInfo.xml`.
    pub mtime_ns: i64,
    /// Catches a file replaced by one of the same size with a preserved time (rsync, `cp -p`),
    /// and two files that swapped names.
    pub inode: u64,
}

impl FileStat {
    /// From the file system's metadata of one file.
    pub fn of(meta: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            size: meta.len(),
            mtime_ns: meta
                .mtime()
                .saturating_mul(1_000_000_000)
                .saturating_add(meta.mtime_nsec()),
            inode: meta.ino(),
        }
    }
}

/// A file as the caller last saw it, see [`crate::ScanOptions::known`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFile {
    pub stat: FileStat,
    pub fingerprint: String,
    /// Which book the caller files it under (any number): the scanner counts the books of a
    /// folder to decide whether a `cover.jpg` next to them can only mean one.
    pub group: i64,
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
    /// A comic that was read: the checksums of its first and last pages, as far as it has any
    /// (`domain::repeated`).
    pub page_marks: Option<Vec<(u32, Content)>>,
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
    /// A PDF above the size limit whose end could not be followed either: only file-name clues
    /// are available, and there is no page count.
    TooLargeToInspect,
}

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub path: PathBuf,
    pub size: u64,
    /// See [`FileStat`].
    pub mtime_ns: i64,
    pub inode: u64,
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
    /// The last volume and chapter of a file that holds a range.
    pub volume_end: Option<f64>,
    pub chapter_end: Option<f64>,
    /// How many numbers the series has (`ComicInfo` `Count`).
    pub count: Option<u32>,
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
    /// How the file says the name is filed (EPUB `file-as`).
    pub sort_name: Option<String>,
}

impl Person {
    pub fn author(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            role: None,
            sort_name: None,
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

/// Where a cover is. Never the image itself: a report holds every item of a library, and the
/// images together would not fit in memory. [`crate::read_cover`] reads one when it is needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverSource {
    /// Inside this file (the book itself, or the first file of an audiobook), of this kind.
    Embedded { path: PathBuf, kind: MediaKind },
    /// An image file: a `cover.jpg` next to the book, or a page of a folder of images.
    Path(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub mime: String,
    pub source: CoverSource,
}

/// The bytes of a cover, as a parser hands them out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverImage {
    pub mime: String,
    pub bytes: Vec<u8>,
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

impl ScanReport {
    /// Roughly how much memory the report holds on the heap. It grows with the number of items
    /// and the length of their texts, never with the size of files or covers (a test holds it to
    /// that). The destructuring is exhaustive on purpose: a new field must be counted here.
    pub fn retained_bytes(&self) -> usize {
        let Self {
            items,
            errors,
            skipped,
            unchanged,
            files_parsed: _,
        } = self;
        items.iter().map(item_bytes).sum::<usize>()
            + errors
                .iter()
                .map(|(p, m)| path_bytes(p) + m.len())
                .sum::<usize>()
            + skipped.iter().map(|p| path_bytes(p)).sum::<usize>()
            + unchanged
                .iter()
                .map(|u| path_bytes(&u.path) + u.fingerprint.len())
                .sum::<usize>()
    }
}

fn path_bytes(path: &std::path::Path) -> usize {
    path.as_os_str().len()
}

fn text_bytes(text: &Option<String>) -> usize {
    text.as_ref().map_or(0, String::len)
}

fn item_bytes(item: &ScannedItem) -> usize {
    let ScannedItem {
        kind: _,
        root_path,
        path,
        files,
        metadata,
        clues,
        cover,
        page_marks,
        companion,
        needs_review: _,
        review_reasons,
    } = item;
    std::mem::size_of::<ScannedItem>()
        + path_bytes(root_path)
        + path_bytes(path)
        + files
            .iter()
            .map(|f| std::mem::size_of::<ScannedFile>() + path_bytes(&f.path) + f.fingerprint.len())
            .sum::<usize>()
        + metadata_bytes(metadata)
        + clues
            .iter()
            .map(|c| {
                std::mem::size_of::<Clue>()
                    + text_bytes(&c.title)
                    + text_bytes(&c.series)
                    + text_bytes(&c.series_index)
                    + c.authors.iter().map(String::len).sum::<usize>()
            })
            .sum::<usize>()
        + cover.as_ref().map_or(0, |Cover { mime, source }| {
            mime.len()
                + match source {
                    CoverSource::Embedded { path, kind: _ } | CoverSource::Path(path) => {
                        path_bytes(path)
                    }
                }
        })
        + page_marks
            .as_ref()
            .map_or(0, |marks| std::mem::size_of_val(marks.as_slice()))
        + companion.opf_metadata.as_ref().map_or(0, metadata_bytes)
        + text_bytes(&companion.description)
        + review_reasons.len()
}

fn metadata_bytes(m: &Metadata) -> usize {
    let texts = [
        &m.title,
        &m.subtitle,
        &m.language,
        &m.description,
        &m.publisher,
        &m.published,
        &m.age_rating,
    ];
    texts.into_iter().map(text_bytes).sum::<usize>()
        + m.authors
            .iter()
            .map(|p| p.name.len() + text_bytes(&p.role) + text_bytes(&p.sort_name))
            .sum::<usize>()
        + m.narrators
            .iter()
            .chain(&m.genres)
            .chain(&m.tags)
            .map(String::len)
            .sum::<usize>()
        + m.identifiers.iter().map(|i| i.value.len()).sum::<usize>()
        + m.chapters.iter().map(|c| c.title.len()).sum::<usize>()
}
