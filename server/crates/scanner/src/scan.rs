//! Walking the library folders and building the candidate items.

use crate::audio::{self, AudioInfo};
use crate::clues::{self, Clue};
use crate::comic;
use crate::companion;
use crate::epub;
use crate::fb2;
use crate::fingerprint::fingerprint_sized;
use crate::group::{AudioCandidate, group_audio, playing_order};
use crate::isolate::{DEFAULT_PARSE_TIMEOUT, Failure, Isolation, Marker, ParseHook};
use crate::limits::{DEFAULT_PDF_MAX_BYTES, MAX_DEPTH, MIN_FILE_AGE};
use crate::mobi;
use crate::model::*;
use crate::pdf;
use crate::util::{catch_panic, natural_cmp, push_unique_identifier};
use domain::MediaKind;
use domain::repeated::Content;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Knobs of a scan. The defaults are what the server uses; tests and tools may change them.
#[derive(Clone)]
pub struct ScanOptions {
    /// Media files modified less than this long ago are skipped as "still being written".
    /// Default [`MIN_FILE_AGE`] (60 s). `Duration::ZERO` reads everything.
    pub min_file_age: Duration,
    /// Folders nested deeper than this below a library root are not entered. Default
    /// [`MAX_DEPTH`] (32).
    pub max_depth: usize,
    /// Read every file again, even those [`Self::known`] says are unchanged.
    pub full: bool,
    /// What the caller knows, by path (ADR 0016). A file whose size, modification time and
    /// inode are as known is not opened: it goes to [`ScanReport::unchanged`]. The audio files of
    /// one book folder are skipped together or not at all, because grouping them needs all their
    /// tags.
    pub known: Arc<HashMap<PathBuf, KnownFile>>,
    /// Files (or folders of images) that must not be read: they crashed or hung a parser before
    /// (ADR 0017). Each one is reported in `errors` and `skipped`.
    pub quarantine: Arc<HashSet<PathBuf>>,
    /// Where to note which file is being read, so that a crash can be blamed on it.
    pub marker: Option<Marker>,
    /// How long one parser may take before the file is given up. Default 60 s.
    pub parse_timeout: Duration,
    /// A PDF bigger than this is not loaded into memory: only its end is read (ADR 0017).
    pub pdf_max_bytes: u64,
    /// Called on the parser thread before each parse (for tests).
    pub before_parse: Option<ParseHook>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            min_file_age: MIN_FILE_AGE,
            max_depth: MAX_DEPTH,
            full: false,
            known: Arc::default(),
            quarantine: Arc::default(),
            marker: None,
            parse_timeout: DEFAULT_PARSE_TIMEOUT,
            pdf_max_bytes: DEFAULT_PDF_MAX_BYTES,
            before_parse: None,
        }
    }
}

impl std::fmt::Debug for ScanOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScanOptions")
            .field("min_file_age", &self.min_file_age)
            .field("max_depth", &self.max_depth)
            .field("full", &self.full)
            .field("known", &self.known.len())
            .field("quarantine", &self.quarantine.len())
            .field("parse_timeout", &self.parse_timeout)
            .field("pdf_max_bytes", &self.pdf_max_bytes)
            .finish_non_exhaustive()
    }
}

impl ScanOptions {
    /// How to run a parser under these options.
    pub fn isolation(&self) -> Isolation<'_> {
        Isolation {
            marker: self.marker.as_ref(),
            timeout: self.parse_timeout,
            hook: self.before_parse.as_ref(),
        }
    }
}

/// Scans the library roots with the default [`ScanOptions`] and returns the candidate items.
///
/// Synchronous and blocking: call it from `spawn_blocking`. It only reads (the library is
/// mounted read-only) and never panics on a broken file: the problem goes to
/// [`ScanReport::errors`] and the scan continues.
///
/// * Symlinks to files are followed. **Symlinks to folders are not** (they could loop, or lead
///   outside the library): each one is reported in `errors` and `skipped` as "symlinked folder
///   skipped". A library root may itself be a symlink.
/// * Files modified in the last minute are skipped, see [`ScanOptions::min_file_age`].
/// * File and folder names need not be UTF-8: paths are kept as they are and only the
///   hints derived from names use a lossy conversion.
pub fn scan(roots: &[PathBuf]) -> ScanReport {
    scan_with(roots, &ScanOptions::default())
}

/// [`scan`] with explicit options.
pub fn scan_with(roots: &[PathBuf], options: &ScanOptions) -> ScanReport {
    let mut known_audio: HashMap<PathBuf, usize> = HashMap::new();
    if !options.full {
        for path in options.known.keys() {
            if media_kind(path) == Some(MediaKind::Audio)
                && !options.quarantine.contains(path)
                && let Some(parent) = path.parent()
            {
                *known_audio.entry(parent.to_path_buf()).or_default() += 1;
            }
        }
    }
    let mut scanner = Scanner {
        options,
        report: ScanReport::default(),
        known_audio,
    };
    for root in roots {
        match fs::metadata(root) {
            Ok(m) if m.is_dir() => scanner.scan_dir(root, root, 0),
            Ok(_) => scanner
                .report
                .errors
                .push((root.clone(), "library root is not a folder".into())),
            Err(e) => scanner
                .report
                .errors
                .push((root.clone(), format!("cannot open library root: {e}"))),
        }
    }
    scanner.report
}

/// Read the cover inside a file, as a [`CoverSource::Embedded`] names it. `Ok(None)` when there
/// is none. It runs the parser of the format on a file from the library, so call it behind
/// [`ScanOptions::isolation`].
pub fn read_cover(kind: MediaKind, path: &Path) -> Result<Option<CoverImage>, String> {
    match kind {
        MediaKind::Epub => epub::read(path).map(|i| i.cover),
        MediaKind::Mobi => mobi::read(path).map(|i| i.cover),
        MediaKind::Fb2 => fb2::read(path).map(|i| i.cover),
        MediaKind::Comic => catch_panic("comic parser", || comic::read_archive_cover(path)),
        MediaKind::Audio => audio::read_cover(path),
        MediaKind::Pdf => Ok(None),
    }
}

/// Keep where a cover of this MIME type is.
fn reference(mime: Option<String>, path: &Path, kind: MediaKind) -> Option<Cover> {
    mime.map(|mime| Cover {
        mime,
        source: CoverSource::Embedded {
            path: path.to_path_buf(),
            kind,
        },
    })
}

/// Names the scanner never enters: hidden entries and NAS housekeeping folders.
fn is_ignored_name(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "@eaDir" | "#recycle" | "$RECYCLE.BIN" | "System Volume Information" | "lost+found"
        )
}

/// `CD1`, `Disc 2`, `disk_03`, `Part 1`, `Vol. 2`, `Volume 1`, `Disc 1 of 2`.
static DISC_FOLDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:cd|dis[ck]|part|vol(?:ume)?)[\s._-]*(\d+)(?:\s*of\s*\d+)?$").unwrap()
});

/// The disc number written in a folder name, when the name is a disc folder.
fn disc_number(name: &str) -> Option<u32> {
    DISC_FOLDER_RE.captures(name.trim())?[1].parse().ok()
}

struct Listing {
    files: Vec<PathBuf>,
    subdirs: Vec<PathBuf>,
}

fn media_kind(path: &Path) -> Option<MediaKind> {
    // Names need not be UTF-8: the extension is ASCII, so a lossy conversion decides the same.
    path.file_name()
        .and_then(|n| MediaKind::from_file_name(&n.to_string_lossy()))
}

/// A `.cbz`, `.cbr`, `.cb7` or `.cbt`: the extension says it is a comic. A plain `.zip`, `.rar`,
/// `.7z` or `.tar` might be anything (a backup, a game), so one that does not hold images is not
/// reported as a broken comic.
fn says_comic(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.to_ascii_lowercase().starts_with("cb"))
}

fn name_lossy(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn by_name(a: &Path, b: &Path) -> std::cmp::Ordering {
    natural_cmp(&name_lossy(a), &name_lossy(b))
}

/// A media file the scan looks at.
struct Look {
    path: PathBuf,
    stat: FileStat,
    /// Set when the file is as the caller knows it.
    known: Option<KnownFile>,
}

/// What a parser made of one book file.
struct Extracted {
    /// The metadata, and the MIME type of the cover if there is one. Its bytes are not kept.
    read: Result<(Metadata, Option<String>), String>,
    /// [`ScannedItem::page_marks`]
    page_marks: Option<Vec<(u32, Content)>>,
    drm: bool,
    too_large: bool,
    /// A comic's `ComicInfo.xml` could not be read.
    info_error: Option<String>,
    /// A plain zip, rar, 7z or tar that is not a comic.
    not_comic: bool,
}

/// Run the parser of an ebook or comic file (on the parser thread).
fn parse_book(
    kind: MediaKind,
    path: &Path,
    comic_name: Option<&comic::NameContext>,
    pdf_max_bytes: u64,
) -> Extracted {
    let mut out = Extracted {
        read: Ok((Metadata::default(), None)),
        page_marks: None,
        drm: false,
        too_large: false,
        info_error: None,
        not_comic: false,
    };
    let mime = |cover: Option<CoverImage>| cover.map(|c| c.mime);
    out.read = match kind {
        MediaKind::Epub => epub::read(path).map(|i| (i.metadata, mime(i.cover))),
        MediaKind::Pdf => match pdf::read_with(path, pdf_max_bytes) {
            Ok(metadata) => Ok((metadata, None)),
            Err(e) => {
                out.too_large = matches!(e, pdf::Error::TooLarge(_));
                Err(e.to_string())
            }
        },
        MediaKind::Mobi => mobi::read(path).map(|i| {
            out.drm = i.drm;
            (i.metadata, mime(i.cover))
        }),
        MediaKind::Fb2 => fb2::read(path).map(|i| (i.metadata, mime(i.cover))),
        MediaKind::Comic => catch_panic("comic parser", || comic::read_archive(path))
            .map(|read| {
                out.info_error = read.info_error;
                out.page_marks = Some(read.marks);
                let metadata = comic_name.map_or_else(Metadata::default, |ctx| {
                    comic::metadata(read.info.as_ref(), ctx, Some(read.page_count))
                });
                (metadata, read.cover)
            })
            .inspect_err(|_| out.not_comic = !says_comic(path)),
        MediaKind::Audio => unreachable!("audio is handled by audiobook_items"),
    };
    out
}

struct Scanner<'a> {
    options: &'a ScanOptions,
    report: ScanReport,
    /// How many audio files the caller knows in each folder, to notice that one is gone.
    known_audio: HashMap<PathBuf, usize>,
}

impl Scanner<'_> {
    fn skip(&mut self, path: &Path, why: &str) {
        self.report
            .errors
            .push((path.to_path_buf(), why.to_string()));
        self.report.skipped.push(path.to_path_buf());
    }

    /// True (and reported) when the file must not be read.
    fn quarantined(&mut self, path: &Path) -> bool {
        let quarantined = self.options.quarantine.contains(path);
        if quarantined {
            self.skip(
                path,
                "not read: it crashed the scanner or took too long before (see the Inbox)",
            );
        }
        quarantined
    }

    /// What the caller knows of the file, when it is still as it was.
    fn known(&self, path: &Path, stat: FileStat) -> Option<KnownFile> {
        if self.options.full {
            return None;
        }
        self.options
            .known
            .get(path)
            .filter(|k| k.stat == stat)
            .cloned()
    }

    fn unchanged(&mut self, path: &Path, known: KnownFile) {
        self.report.unchanged.push(UnchangedFile {
            path: path.to_path_buf(),
            fingerprint: known.fingerprint,
        });
    }

    /// Stat a media file. `None` (with an entry in the report) when it must not be read, cannot
    /// be, or is still being written.
    fn look(&mut self, path: &Path) -> Option<Look> {
        if self.quarantined(path) {
            return None;
        }
        let meta = match fs::metadata(path) {
            Ok(m) => m,
            Err(e) => {
                self.report
                    .errors
                    .push((path.to_path_buf(), format!("cannot read file: {e}")));
                return None;
            }
        };
        let stat = FileStat::of(&meta);
        let known = self.known(path, stat);
        if known.is_none()
            && let Ok(modified) = meta.modified()
            && is_too_recent(modified, self.options.min_file_age)
        {
            self.skip(path, "file is still being written");
            return None;
        }
        Some(Look {
            path: path.to_path_buf(),
            stat,
            known,
        })
    }

    /// The file with its fingerprint. The one the caller knows is taken as it is; otherwise the
    /// file is read (64 KB at each end), with the size [`Self::look`] found.
    fn scanned_file(&mut self, look: &Look) -> Option<ScannedFile> {
        let fingerprint = match &look.known {
            Some(known) => Ok(known.fingerprint.clone()),
            None => fingerprint_sized(&look.path, look.stat.size),
        };
        match fingerprint {
            Ok(fingerprint) => Some(ScannedFile {
                path: look.path.clone(),
                size: look.stat.size,
                mtime_ns: look.stat.mtime_ns,
                inode: look.stat.inode,
                fingerprint,
                track: None,
                disc: None,
                duration: None,
            }),
            Err(e) => {
                self.report
                    .errors
                    .push((look.path.clone(), format!("cannot fingerprint file: {e}")));
                None
            }
        }
    }

    /// Run a parser on `path` behind the marker and with the deadline. `None` when it did not
    /// answer in time: the file is reported and left alone.
    fn parse<T: Send + 'static>(
        &mut self,
        path: &Path,
        parser: impl FnOnce() -> T + Send + 'static,
    ) -> Option<Result<T, String>> {
        match self.options.isolation().run(path, parser) {
            Ok(value) => Some(Ok(value)),
            Err(Failure::Failed(message)) => Some(Err(message)),
            Err(Failure::TimedOut) => {
                let why = format!(
                    "the parser did not finish in {} seconds: set aside until an admin retries it",
                    self.options.parse_timeout.as_secs()
                );
                self.skip(path, &why);
                None
            }
        }
    }

    fn list_dir(&mut self, dir: &Path) -> Option<Listing> {
        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => {
                self.report
                    .errors
                    .push((dir.to_path_buf(), format!("cannot read folder: {e}")));
                return None;
            }
        };
        let mut files: Vec<PathBuf> = Vec::new();
        let mut subdirs: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    self.report
                        .errors
                        .push((dir.to_path_buf(), format!("cannot read folder entry: {e}")));
                    continue;
                }
            };
            // Names are not required to be UTF-8; only this ignore check looks at the text.
            if is_ignored_name(&entry.file_name().to_string_lossy()) {
                continue;
            }
            let path = entry.path();
            let ft = match entry.file_type() {
                Ok(ft) => ft,
                Err(e) => {
                    // Reported, so that what is known of it is not taken for gone.
                    self.skip(&path, &format!("cannot see what it is: {e}"));
                    continue;
                }
            };
            if ft.is_dir() {
                subdirs.push(path);
            } else if ft.is_file() {
                files.push(path);
            } else if ft.is_symlink() {
                // Follow symlinks to files, but not to folders (loops, leaving the library).
                match fs::metadata(&path) {
                    Ok(m) if m.is_file() => files.push(path),
                    Ok(m) if m.is_dir() => self.skip(&path, "symlinked folder skipped"),
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        self.skip(&path, &format!("cannot follow the link: {e}"));
                    }
                    _ => {}
                }
            }
        }
        files.sort_by(|a, b| by_name(a, b));
        subdirs.sort_by(|a, b| by_name(a, b));
        Some(Listing { files, subdirs })
    }

    fn scan_dir(&mut self, root: &Path, dir: &Path, depth: usize) {
        let Some(listing) = self.list_dir(dir) else {
            return;
        };

        if dir != root
            && depth < self.options.max_depth
            && let Some(discs) = disc_layout(&listing)
            && self.scan_multi_disc(root, dir, &listing, &discs, depth)
        {
            return;
        }

        // A folder that holds nothing but images is one comic (ADR 0012).
        if dir != root && is_image_folder(&listing) {
            if let Some(item) = self.image_folder_item(root, dir) {
                self.report.items.push(item);
            }
            return;
        }

        let (mut items, unchanged) = self.items_in_folder(root, dir, &listing.files);
        self.attach_companion_if_alone(&mut items, unchanged.len(), &listing.files);
        self.report.items.extend(items);

        for sub in &listing.subdirs {
            self.descend(root, sub, depth + 1);
        }
    }

    /// Enters `sub` (at `depth`), unless it is deeper than the limit.
    fn descend(&mut self, root: &Path, sub: &Path, depth: usize) {
        if depth > self.options.max_depth {
            let why = format!(
                "folder nested deeper than {} levels skipped",
                self.options.max_depth
            );
            self.skip(sub, &why);
        } else {
            self.scan_dir(root, sub, depth);
        }
    }

    /// Companion files only mean something when the folder holds a single book. In a folder
    /// full of loose books a `cover.jpg` could belong to any of them. `unchanged` is how many
    /// more books the folder holds that were not read this time.
    fn attach_companion_if_alone(
        &mut self,
        items: &mut [ScannedItem],
        unchanged: usize,
        files: &[PathBuf],
    ) {
        if let [item] = items
            && unchanged == 0
        {
            let (companion, errors) = companion::find(files);
            self.report.errors.extend(errors);
            attach_companion(item, companion);
        }
    }

    /// A folder whose subfolders are all discs (`CD1`, `CD2`...) and which has no audio of its
    /// own is one audiobook. Returns false (nothing scanned) when the discs hold no audio, so the
    /// caller scans the folder the ordinary way.
    fn scan_multi_disc(
        &mut self,
        root: &Path,
        dir: &Path,
        listing: &Listing,
        discs: &[(u32, PathBuf)],
        depth: usize,
    ) -> bool {
        let mut disc_listings = Vec::new();
        for (number, path) in discs {
            if let Some(l) = self.list_dir(path) {
                disc_listings.push((*number, path, l));
            }
        }
        let audio_count: usize = disc_listings
            .iter()
            .map(|(_, _, l)| {
                l.files
                    .iter()
                    .filter(|f| media_kind(f) == Some(MediaKind::Audio))
                    .count()
            })
            .sum();
        if audio_count == 0 {
            // Nothing to join. The disc listings are read again by the ordinary scan.
            return false;
        }

        // Ebooks beside the discs (or inside them) are ordinary items.
        let (mut items, mut unchanged) = self.items_in_folder(root, dir, &listing.files);
        let mut audio: Vec<(Look, u32)> = Vec::new();
        for (number, path, l) in &disc_listings {
            for f in &l.files {
                match media_kind(f) {
                    Some(MediaKind::Audio) => {
                        if let Some(look) = self.look(f) {
                            audio.push((look, *number));
                        }
                    }
                    Some(kind) => {
                        if let Some(item) =
                            self.ebook_item(root, path, f, kind, &mut HashSet::new())
                        {
                            self.report.items.push(item);
                        }
                    }
                    None => {}
                }
            }
        }
        let mut folders: Vec<&Path> = disc_listings.iter().map(|(_, p, _)| p.as_path()).collect();
        folders.push(dir);
        if self.book_is_unchanged(&folders, audio.iter().map(|(look, _)| look)) {
            for (look, _) in audio {
                if let Some(known) = look.known {
                    unchanged.insert(known.group);
                    self.unchanged(&look.path, known);
                }
            }
        } else if let Some(book) = self.disc_audiobook(root, dir, &audio) {
            items.push(book);
        }
        self.attach_companion_if_alone(&mut items, unchanged.len(), &listing.files);
        self.report.items.extend(items);

        // Folders inside a disc folder are not part of the book: scan them as usual.
        for (_, _, l) in &disc_listings {
            for sub in &l.subdirs {
                self.descend(root, sub, depth + 2);
            }
        }
        true
    }

    /// Everything one folder contributes: one item per EPUB/PDF, one per audiobook group. With
    /// it, the books (the caller's [`KnownFile::group`]) that were left unread because unchanged.
    fn items_in_folder(
        &mut self,
        root: &Path,
        dir: &Path,
        files: &[PathBuf],
    ) -> (Vec<ScannedItem>, HashSet<i64>) {
        let mut items = Vec::new();
        let mut unchanged = HashSet::new();
        let mut audio_files = Vec::new();
        for path in files {
            match media_kind(path) {
                Some(MediaKind::Audio) => audio_files.push(path.clone()),
                Some(kind) => {
                    if let Some(item) = self.ebook_item(root, dir, path, kind, &mut unchanged) {
                        items.push(item);
                    }
                }
                None => {}
            }
        }
        items.extend(self.audiobook_items(root, dir, &audio_files, &mut unchanged));
        (items, unchanged)
    }

    fn ebook_item(
        &mut self,
        root: &Path,
        dir: &Path,
        path: &Path,
        kind: MediaKind,
        unchanged: &mut HashSet<i64>,
    ) -> Option<ScannedItem> {
        let mut look = self.look(path)?;
        if let Some(known) = look.known.take() {
            unchanged.insert(known.group);
            self.unchanged(path, known);
            return None;
        }
        let file = self.scanned_file(&look)?;
        let mut clues = vec![clues::clue_from_file_name(&file_stem(path))];
        clues.extend(folder_clues(root, dir, false));
        sort_clues(&mut clues);

        let comic_name = (kind == MediaKind::Comic)
            .then(|| comic::name_context(&file_stem(path), &comic_folder_names(root, dir)));
        let (parse_path, name, pdf_max) = (
            path.to_path_buf(),
            comic_name.clone(),
            self.options.pdf_max_bytes,
        );
        self.report.files_parsed += 1;
        let parsed = self.parse(path, move || {
            let mut out = parse_book(kind, &parse_path, name.as_ref(), pdf_max);
            let cover = match &mut out.read {
                Ok((_, mime)) => reference(mime.take(), &parse_path, kind),
                Err(_) => None,
            };
            (out, cover)
        })?;

        let mut item = ScannedItem {
            kind,
            root_path: root.to_path_buf(),
            path: path.to_path_buf(),
            files: vec![file],
            metadata: Metadata::default(),
            clues,
            cover: None,
            page_marks: None,
            companion: Companion::default(),
            needs_review: false,
            review_reasons: Vec::new(),
        };
        let (extracted, cover) = match parsed {
            Ok(done) => done,
            Err(message) => (
                Extracted {
                    read: Err(message),
                    page_marks: None,
                    drm: false,
                    too_large: false,
                    info_error: None,
                    not_comic: false,
                },
                None,
            ),
        };
        if let Some(e) = extracted.info_error {
            self.report
                .errors
                .push((path.to_path_buf(), format!("ComicInfo.xml ignored: {e}")));
        }
        let flag = |item: &mut ScannedItem, reason| {
            item.needs_review = true;
            if !item.review_reasons.contains(&reason) {
                item.review_reasons.push(reason);
            }
        };
        if extracted.drm {
            flag(&mut item, ReviewReason::DrmProtected);
        }
        match extracted.read {
            Ok((metadata, _)) => {
                item.metadata = metadata;
                item.cover = cover;
                item.page_marks = extracted.page_marks;
            }
            Err(e) if extracted.not_comic => {
                // A zip, rar, 7z or tar that is not a comic: leave it alone.
                self.report
                    .errors
                    .push((path.to_path_buf(), format!("not a comic, ignored: {e}")));
                return None;
            }
            Err(e) => {
                // A comic that cannot be read still gets an item, grouped by its name.
                if let Some(ctx) = &comic_name {
                    item.metadata = comic::metadata(None, ctx, None);
                }
                self.report.errors.push((path.to_path_buf(), e));
                flag(
                    &mut item,
                    if extracted.too_large {
                        ReviewReason::TooLargeToInspect
                    } else {
                        ReviewReason::UnreadableMetadata
                    },
                );
            }
        }
        if extracted.drm {
            self.report.errors.push((
                path.to_path_buf(),
                "DRM-protected: this file cannot be opened by any reader here".into(),
            ));
        }
        Some(item)
    }

    /// A folder of images as one comic (ADR 0012). Its single "file" is the folder itself: the
    /// fingerprint comes from the names and sizes of the pages ([`comic::folder_fingerprint`]),
    /// so renaming or moving the folder keeps the comic.
    fn image_folder_item(&mut self, root: &Path, dir: &Path) -> Option<ScannedItem> {
        if self.quarantined(dir) {
            return None;
        }
        let images = match comic::list_folder_images(dir) {
            Ok(images) => images,
            Err(e) => {
                self.report
                    .errors
                    .push((dir.to_path_buf(), format!("cannot read the images: {e}")));
                return None;
            }
        };
        if images.len() < 2 {
            return None;
        }
        let info_path = ["ComicInfo.xml", "comicinfo.xml"]
            .iter()
            .map(|name| dir.join(name))
            .find(|p| p.is_file());
        let folder = match fs::metadata(dir) {
            Ok(m) => FileStat::of(&m),
            Err(e) => {
                // Reported, so that the comic is not taken for gone.
                self.report
                    .errors
                    .push((dir.to_path_buf(), format!("cannot read folder: {e}")));
                return None;
            }
        };
        let newest_image = images.iter().map(|i| i.mtime_ns).max().unwrap_or(0);
        let info_mtime = info_path
            .as_ref()
            .and_then(|p| fs::metadata(p).ok())
            .map_or(0, |m| FileStat::of(&m).mtime_ns);
        let stat = FileStat {
            size: images.iter().map(|i| i.size).sum(),
            // The folder's own time changes when a page is added, removed or renamed.
            mtime_ns: folder.mtime_ns.max(newest_image).max(info_mtime),
            inode: folder.inode,
        };
        if let Some(known) = self.known(dir, stat) {
            self.unchanged(dir, known);
            return None;
        }
        // Still being copied? The newest page decides.
        let newest = UNIX_EPOCH + Duration::from_nanos(u64::try_from(newest_image).unwrap_or(0));
        if is_too_recent(newest, self.options.min_file_age) {
            self.skip(dir, "folder of images is still being written");
            return None;
        }
        let folder_path = dir.to_path_buf();
        self.report.files_parsed += 1;
        let parsed = self.parse(dir, move || {
            let fingerprint = comic::folder_fingerprint(&folder_path, &images);
            let (info, info_error) = match info_path.map(fs::File::open) {
                Some(Ok(file)) => {
                    use std::io::Read;
                    let mut bytes = Vec::new();
                    match file
                        .take(crate::limits::MAX_COMIC_INFO_BYTES + 1)
                        .read_to_end(&mut bytes)
                    {
                        Ok(_) => match crate::comicinfo::parse(&bytes) {
                            Ok(info) => (Some(info), None),
                            Err(e) => (None, Some(e)),
                        },
                        Err(e) => (None, Some(e.to_string())),
                    }
                }
                _ => (None, None),
            };
            let cover = comic::folder_cover(&folder_path, &images);
            (fingerprint, info, info_error, cover, images.len())
        })?;
        let (fingerprint, info, info_error, cover, pages) = match parsed {
            Ok(done) => done,
            Err(message) => {
                self.report.errors.push((dir.to_path_buf(), message));
                return None;
            }
        };
        let fingerprint = match fingerprint {
            Ok(fp) => fp,
            Err(e) => {
                self.report.errors.push((
                    dir.to_path_buf(),
                    format!("cannot fingerprint the images: {e}"),
                ));
                return None;
            }
        };
        if let Some(e) = info_error {
            self.report
                .errors
                .push((dir.to_path_buf(), format!("ComicInfo.xml ignored: {e}")));
        }
        let folders = comic_folder_names(root, dir.parent().unwrap_or(root));
        let ctx = comic::name_context(&name_lossy(dir), &folders);
        let page_count = u32::try_from(pages).ok();
        let mut clues = folder_clues(root, dir, true);
        sort_clues(&mut clues);
        Some(ScannedItem {
            kind: MediaKind::Comic,
            root_path: root.to_path_buf(),
            path: dir.to_path_buf(),
            files: vec![ScannedFile {
                path: dir.to_path_buf(),
                size: stat.size,
                mtime_ns: stat.mtime_ns,
                inode: stat.inode,
                fingerprint,
                track: None,
                disc: None,
                duration: None,
            }],
            metadata: comic::metadata(info.as_ref(), &ctx, page_count),
            clues,
            cover,
            // Loose images have no checksums.
            page_marks: Some(Vec::new()),
            companion: Companion::default(),
            needs_review: false,
            review_reasons: Vec::new(),
        })
    }

    /// True when every audio file of the book folders is as the caller knows it, and none of
    /// the known ones is gone.
    fn book_is_unchanged<'l>(
        &self,
        folders: &[&Path],
        looks: impl Iterator<Item = &'l Look>,
    ) -> bool {
        let mut count = 0;
        for look in looks {
            if look.known.is_none() {
                return false;
            }
            count += 1;
        }
        let known: usize = folders
            .iter()
            .filter_map(|f| self.known_audio.get(*f))
            .sum();
        count > 0 && count == known
    }

    /// Reads the tags of one file. A picture is only looked for with `with_cover`, and only
    /// where it is is kept.
    fn read_audio(&mut self, look: &Look, with_cover: bool) -> Option<ReadAudio> {
        let file = self.scanned_file(look)?;
        let path = look.path.clone();
        self.report.files_parsed += 1;
        let parsed = self.parse(&look.path, move || {
            audio::read_with(&path, with_cover).map(|mut info| {
                let cover = info.cover.take().map(|c| c.mime);
                let cover = reference(cover, &path, MediaKind::Audio);
                (info, cover)
            })
        })?;
        let (info, cover) = match parsed.and_then(|r| r) {
            Ok((info, cover)) => (Some(info), cover),
            Err(e) => {
                self.report.errors.push((look.path.clone(), e));
                (None, None)
            }
        };
        Some(ReadAudio {
            path: look.path.clone(),
            file,
            info,
            cover,
            cover_read: with_cover,
        })
    }

    fn audiobook_items(
        &mut self,
        root: &Path,
        dir: &Path,
        audio_paths: &[PathBuf],
        unchanged: &mut HashSet<i64>,
    ) -> Vec<ScannedItem> {
        let looks: Vec<Look> = audio_paths.iter().filter_map(|p| self.look(p)).collect();
        if self.book_is_unchanged(&[dir], looks.iter()) {
            for look in looks {
                if let Some(known) = look.known {
                    unchanged.insert(known.group);
                    self.unchanged(&look.path, known);
                }
            }
            return Vec::new();
        }
        // A folder with a single file is read once, cover included.
        let with_cover = looks.len() == 1;
        let read: Vec<ReadAudio> = looks
            .iter()
            .filter_map(|look| self.read_audio(look, with_cover))
            .collect();
        let candidates: Vec<AudioCandidate> = read.iter().map(ReadAudio::candidate).collect();
        group_audio(&candidates)
            .into_iter()
            .map(|g| {
                self.build_audiobook(
                    root,
                    dir,
                    &read,
                    &g.members,
                    BuildFlags {
                        needs_review: g.needs_review,
                        untagged_attached: g.untagged_attached,
                        folder_item: false,
                    },
                )
            })
            .collect()
    }

    /// One audiobook from the files of several disc folders: ordered by the disc number in the
    /// folder name, then by track. The item is the parent folder.
    fn disc_audiobook(
        &mut self,
        root: &Path,
        dir: &Path,
        audio: &[(Look, u32)],
    ) -> Option<ScannedItem> {
        let mut read = Vec::new();
        let mut folder_discs = Vec::new();
        // Read file by file so a file that cannot be read drops out together with its disc number.
        for (look, number) in audio {
            if let Some(r) = self.read_audio(look, audio.len() == 1) {
                read.push(r);
                folder_discs.push(Some(*number));
            }
        }
        if read.is_empty() {
            return None;
        }
        let candidates: Vec<AudioCandidate> = read.iter().map(ReadAudio::candidate).collect();
        let members = playing_order(&candidates, &folder_discs);
        Some(self.build_audiobook(
            root,
            dir,
            &read,
            &members,
            BuildFlags {
                needs_review: false,
                untagged_attached: false,
                folder_item: true,
            },
        ))
    }

    fn build_audiobook(
        &mut self,
        root: &Path,
        dir: &Path,
        read: &[ReadAudio],
        members: &[usize],
        flags: BuildFlags,
    ) -> ScannedItem {
        let multi = members.len() > 1;
        let mut files = Vec::new();
        let mut metadata = Metadata::default();
        let mut total = Duration::ZERO;
        let mut have_duration = false;
        let mut any_unreadable = false;

        for &i in members {
            let r = &read[i];
            let mut file = r.file.clone();
            match &r.info {
                Some(info) => {
                    file.track = info.track;
                    file.disc = info.disc;
                    file.duration = info.duration;
                    if let Some(d) = info.duration {
                        total += d;
                        have_duration = true;
                    }
                    merge_audio_metadata(&mut metadata, info, multi);
                }
                None => any_unreadable = true,
            }
            files.push(file);
        }
        if have_duration {
            metadata.duration = Some(total);
        }
        if multi {
            // Chapters of a multi-file book are the files; embedded chapter lists would be partial.
            metadata.chapters.clear();
        }

        // The cover comes from the first file of the book only.
        let first = &read[members[0]];
        let cover = match &first.info {
            Some(_) if first.cover_read => first.cover.clone(),
            Some(_) => {
                let path = first.path.clone();
                let looked = self.parse(&first.path, move || {
                    audio::read_cover(&path)
                        .map(|image| reference(image.map(|i| i.mime), &path, MediaKind::Audio))
                });
                match looked.map(|l| l.and_then(|r| r)) {
                    Some(Ok(cover)) => cover,
                    Some(Err(e)) => {
                        self.report.errors.push((first.path.clone(), e));
                        None
                    }
                    None => None,
                }
            }
            None => None,
        };

        let (path, mut clues) = if multi || flags.folder_item {
            (dir.to_path_buf(), folder_clues(root, dir, true))
        } else {
            let mut c = vec![clues::clue_from_file_name(&file_stem(&first.path))];
            c.extend(folder_clues(root, dir, false));
            (first.path.clone(), c)
        };
        sort_clues(&mut clues);

        let mut review_reasons = Vec::new();
        if flags.needs_review {
            review_reasons.push(ReviewReason::AmbiguousAudio);
        }
        if flags.untagged_attached {
            review_reasons.push(ReviewReason::UntaggedFilesAttached);
        }
        if any_unreadable {
            review_reasons.push(ReviewReason::UnreadableMetadata);
        }
        ScannedItem {
            kind: MediaKind::Audio,
            root_path: root.to_path_buf(),
            path,
            files,
            metadata,
            clues,
            cover,
            page_marks: None,
            companion: Companion::default(),
            needs_review: !review_reasons.is_empty(),
            review_reasons,
        }
    }
}

/// True when a file modified at `modified` is younger than `min_age`. A modification time
/// slightly in the future (clock offset between the NAS and this server) counts as young; one
/// further ahead than `min_age` is a wrong clock on the file, not a download in progress.
fn is_too_recent(modified: SystemTime, min_age: Duration) -> bool {
    match SystemTime::now().duration_since(modified) {
        Ok(age) => age < min_age,
        Err(ahead) => ahead.duration() < min_age,
    }
}

/// The disc folders of a folder that is a multi-disc audiobook, ordered by disc number: every
/// subfolder is a disc folder and the folder has no audio file of its own.
fn disc_layout(listing: &Listing) -> Option<Vec<(u32, PathBuf)>> {
    if listing.subdirs.is_empty()
        || listing
            .files
            .iter()
            .any(|f| media_kind(f) == Some(MediaKind::Audio))
    {
        return None;
    }
    let mut discs = Vec::new();
    for sub in &listing.subdirs {
        discs.push((disc_number(&name_lossy(sub))?, sub.clone()));
    }
    discs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| by_name(&a.1, &b.1)));
    Some(discs)
}

/// A folder with no subfolders, at least two images and nothing else but housekeeping files
/// (`ComicInfo.xml`, `Thumbs.db`): one comic made of loose pages. Not when all of them are covers:
/// that is what is left of a book whose file was deleted.
fn is_image_folder(listing: &Listing) -> bool {
    if !listing.subdirs.is_empty() {
        return false;
    }
    let (mut images, mut pages) = (0, 0);
    for file in &listing.files {
        let name = name_lossy(file);
        if crate::archive::is_page_name(&name) {
            let stem = name.rsplit_once('.').map_or(&*name, |(stem, _)| stem);
            let is_cover = ["cover", "folder", "front", "back"]
                .iter()
                .any(|c| stem.eq_ignore_ascii_case(c));
            images += 1;
            pages += usize::from(!is_cover);
        } else if !comic::is_folder_junk(&name) {
            return false;
        }
    }
    images >= 2 && pages > 0
}

/// The names of the folders from `dir` up to (not including) the library root, nearest first.
fn comic_folder_names(root: &Path, dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut cur = dir;
    while cur != root && cur.starts_with(root) && names.len() < 6 {
        let name = dir_name(cur);
        if !name.is_empty() {
            names.push(name);
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => break,
        }
    }
    names
}

fn attach_companion(item: &mut ScannedItem, companion: Companion) {
    if let Some(path) = &companion.cover {
        // A cover placed next to the book wins over the embedded one: somebody chose it.
        item.cover = Some(Cover {
            mime: companion::cover_mime(path).to_string(),
            source: CoverSource::Path(path.clone()),
        });
    }
    if item.metadata.description.is_none() {
        item.metadata.description = companion.description.clone();
    }
    item.companion = companion;
}

struct ReadAudio {
    path: PathBuf,
    file: ScannedFile,
    /// Without its picture: see `cover`.
    info: Option<AudioInfo>,
    cover: Option<Cover>,
    /// True when the picture was looked for while reading. Otherwise it is looked for later,
    /// in the first file of the book only.
    cover_read: bool,
}

impl ReadAudio {
    fn candidate(&self) -> AudioCandidate {
        AudioCandidate {
            path: self.path.clone(),
            album: self.info.as_ref().and_then(|i| i.album.clone()),
            track: self.info.as_ref().and_then(|i| i.track),
            disc: self.info.as_ref().and_then(|i| i.disc),
            is_m4b: self
                .path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("m4b")),
        }
    }
}

struct BuildFlags {
    needs_review: bool,
    untagged_attached: bool,
    /// The item is the folder even when it has a single file (multi-disc layout).
    folder_item: bool,
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn dir_name(path: &Path) -> String {
    name_lossy(path)
}

/// Folder clues for the folders between `dir` and the library root (the root is skipped).
/// `first_is_item_name` is true when `dir` is itself an audiobook folder.
fn folder_clues(root: &Path, dir: &Path, first_is_item_name: bool) -> Vec<Clue> {
    let mut out = Vec::new();
    let mut cur = dir;
    let mut depth = 0u8;
    while cur != root && cur.starts_with(root) && depth < 3 {
        let name = dir_name(cur);
        if !name.is_empty() {
            out.push(clues::clue_from_folder(
                &name,
                depth,
                first_is_item_name && depth == 0,
            ));
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => break,
        }
        depth += 1;
    }
    out
}

fn sort_clues(clues: &mut [Clue]) {
    clues.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
}

/// Folds one file's tags into the book's metadata. The first file that has a value wins.
fn merge_audio_metadata(into: &mut Metadata, info: &AudioInfo, multi: bool) {
    let m = &info.metadata;
    // For a multi-file book the book title is the album, never one track's title.
    if into.title.is_none() {
        into.title = if multi {
            info.album.clone()
        } else {
            m.title.clone()
        };
    }
    if into.authors.is_empty() {
        into.authors = m.authors.clone();
    }
    if into.narrators.is_empty() {
        into.narrators = m.narrators.clone();
    }
    macro_rules! first {
        ($f:ident) => {
            if into.$f.is_none() {
                into.$f = m.$f.clone();
            }
        };
    }
    first!(language);
    first!(publisher);
    first!(published);
    first!(series);
    // The description of a track is not the description of the book unless it is the only file.
    if !multi {
        first!(description);
    } else if into.description.is_none() {
        into.description = m.description.clone();
    }
    for id in &m.identifiers {
        push_unique_identifier(&mut into.identifiers, id.clone());
    }
    if into.chapters.is_empty() {
        into.chapters = m.chapters.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clues::ClueSource;
    use crate::testutil::{
        cover_bytes, make_pdf, write_epub, write_mp3, write_mp3_with_picture, write_zip,
    };

    /// The scan the tests use: files written a moment ago are read (the real default skips
    /// anything younger than a minute).
    fn scan(roots: &[PathBuf]) -> ScanReport {
        scan_with(roots, &no_age_limit())
    }

    fn no_age_limit() -> ScanOptions {
        ScanOptions {
            min_file_age: Duration::ZERO,
            ..ScanOptions::default()
        }
    }

    fn epub(path: &Path, title: &str, author: &str) {
        write_epub(
            path,
            &format!(
                r#"<dc:identifier id="uid">urn:uuid:1</dc:identifier><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator>"#
            ),
            false,
        );
    }

    fn find<'a>(report: &'a ScanReport, name_part: &str) -> &'a ScannedItem {
        report
            .items
            .iter()
            .find(|i| i.path.to_string_lossy().contains(name_part))
            .unwrap_or_else(|| panic!("no item with {name_part:?} in {:#?}", report.items))
    }

    #[test]
    fn a_messy_library_is_scanned_into_items() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        epub(&root.join("pg11.epub"), "Alice", "Lewis Carroll");
        epub(
            &root.join("Mary Shelley/Frankenstein.epub"),
            "Frankenstein",
            "Mary Shelley",
        );
        make_pdf(
            &root.join("Some Author - Some Book (2019).pdf"),
            4,
            None,
            None,
        );
        fs::write(root.join("notes.txt"), "ignored").unwrap();
        fs::write(root.join(".hidden.epub"), "ignored").unwrap();
        fs::create_dir_all(root.join(".trash")).unwrap();
        epub(&root.join(".trash/deleted.epub"), "Deleted", "Nobody");

        // A tagged, split audiobook inside Author/Title/ with a cover and a description.
        let ab = root.join("Edgar Allan Poe/The Raven");
        write_mp3(
            &ab.join("part10.mp3"),
            Some("The Raven"),
            Some(10),
            Some("Ten"),
            Some("Poe"),
        );
        write_mp3(
            &ab.join("part2.mp3"),
            Some("The Raven"),
            Some(2),
            Some("Two"),
            Some("Poe"),
        );
        write_mp3(
            &ab.join("part1.mp3"),
            Some("The Raven"),
            Some(1),
            Some("One"),
            Some("Poe"),
        );
        fs::write(ab.join("cover.jpg"), b"jpegbytes").unwrap();
        fs::write(ab.join("desc.txt"), "A poem.\n").unwrap();

        let report = scan(&[root.to_path_buf()]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.items.len(), 4, "{:#?}", report.items);

        let alice = find(&report, "pg11.epub");
        assert_eq!(alice.kind, MediaKind::Epub);
        assert_eq!(alice.display_title().as_deref(), Some("Alice"));
        assert_eq!(alice.display_authors(), vec!["Lewis Carroll"]);
        assert_eq!(alice.root_path, root);
        assert!(!alice.needs_review);
        assert!(
            alice.files[0]
                .fingerprint
                .starts_with(&format!("v2:{}-", alice.files[0].size))
        );
        // Loose book at the root: no folder clues, a file-name clue only.
        assert_eq!(alice.clues.len(), 1);
        assert_eq!(alice.companion, Companion::default());

        let shelley = find(&report, "Frankenstein.epub");
        assert!(
            shelley
                .clues
                .iter()
                .any(|c| c.source == ClueSource::Folder { depth: 0 }
                    && c.authors == vec!["Mary Shelley"]),
            "{:#?}",
            shelley.clues
        );

        let pdf = find(&report, ".pdf");
        assert_eq!(pdf.kind, MediaKind::Pdf);
        assert_eq!(pdf.metadata.page_count, Some(4));
        assert_eq!(pdf.metadata.title, None);
        // No title in the PDF itself: the file name clue gives the best guess.
        assert_eq!(pdf.display_title().as_deref(), Some("Some Book"));
        assert_eq!(pdf.display_authors(), vec!["Some Author"]);
        assert_eq!(pdf.clues[0].year, Some(2019));

        let book = report
            .items
            .iter()
            .find(|i| i.kind == MediaKind::Audio)
            .unwrap();
        assert_eq!(book.path, ab);
        let names: Vec<_> = book
            .files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["part1.mp3", "part2.mp3", "part10.mp3"]);
        assert_eq!(
            book.files.iter().map(|f| f.track).collect::<Vec<_>>(),
            [Some(1), Some(2), Some(10)]
        );
        assert_eq!(book.display_title().as_deref(), Some("The Raven"));
        assert_eq!(book.display_authors(), vec!["Poe"]);
        assert!(book.metadata.duration.unwrap() > Duration::from_millis(100));
        assert!(!book.needs_review);
        // The folder holds exactly one book, so its companion files apply.
        assert_eq!(
            book.cover.as_ref().unwrap().source,
            CoverSource::Path(ab.join("cover.jpg"))
        );
        assert_eq!(book.cover.as_ref().unwrap().mime, "image/jpeg");
        assert_eq!(book.metadata.description.as_deref(), Some("A poem."));
        // Folder clues: the book folder as item name, then the author folder.
        assert!(
            book.clues
                .iter()
                .any(|c| c.title.as_deref() == Some("The Raven"))
        );
        assert!(
            book.clues
                .iter()
                .any(|c| c.authors == vec!["Edgar Allan Poe"])
        );
    }

    #[test]
    fn a_pdf_above_the_limit_is_read_from_its_end_or_flagged() {
        let dir = tempfile::tempdir().unwrap();
        make_pdf(&dir.path().join("fine.pdf"), 3, Some("Fine"), None);
        fs::write(dir.path().join("Some Author - Odd.pdf"), vec![b'x'; 4096]).unwrap();
        let options = ScanOptions {
            pdf_max_bytes: 16,
            ..no_age_limit()
        };
        let report = scan_with(&[dir.path().to_path_buf()], &options);

        let fine = find(&report, "fine.pdf");
        assert_eq!(fine.metadata.title.as_deref(), Some("Fine"));
        assert_eq!(fine.metadata.page_count, Some(3));
        assert!(!fine.needs_review);

        let odd = find(&report, "Odd.pdf");
        assert_eq!(odd.review_reasons, [ReviewReason::TooLargeToInspect]);
        assert_eq!(odd.display_title().as_deref(), Some("Odd"));
        assert!(
            report
                .errors
                .iter()
                .any(|(_, m)| m.contains("too large to inspect")),
            "{:?}",
            report.errors
        );
    }

    #[test]
    fn companions_are_not_applied_in_a_folder_with_several_books() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        epub(&root.join("a.epub"), "A", "X");
        epub(&root.join("b.epub"), "B", "Y");
        fs::write(root.join("cover.jpg"), b"x").unwrap();
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        assert!(
            report
                .items
                .iter()
                .all(|i| i.cover.is_none() && i.companion.cover.is_none())
        );
    }

    #[test]
    fn loose_untagged_audio_is_flagged_for_review() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_mp3(&root.join("alpha.mp3"), None, None, None, None);
        write_mp3(&root.join("beta.mp3"), None, None, None, None);
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        for item in &report.items {
            assert!(item.needs_review);
            assert_eq!(item.review_reasons, vec![ReviewReason::AmbiguousAudio]);
            assert_eq!(item.files.len(), 1);
        }
    }

    #[test]
    fn a_lone_audio_file_is_an_item_without_review() {
        let dir = tempfile::tempdir().unwrap();
        write_mp3(
            &dir.path().join("book.mp3"),
            Some("Title"),
            None,
            None,
            Some("Writer"),
        );
        let report = scan(&[dir.path().to_path_buf()]);
        assert_eq!(report.items.len(), 1);
        assert!(!report.items[0].needs_review);
        assert_eq!(report.items[0].display_title().as_deref(), Some("Title"));
    }

    #[test]
    fn two_albums_in_one_folder_become_two_audiobooks() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        write_mp3(&r.join("a1.mp3"), Some("A"), Some(1), None, None);
        write_mp3(&r.join("b1.mp3"), Some("B"), Some(1), None, None);
        write_mp3(&r.join("a2.mp3"), Some("A"), Some(2), None, None);
        write_mp3(&r.join("b2.mp3"), Some("B"), Some(2), None, None);
        let report = scan(&[r.to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        assert!(
            report
                .items
                .iter()
                .all(|i| i.files.len() == 2 && !i.needs_review)
        );
    }

    #[test]
    fn broken_files_become_errors_not_panics() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("Bad Author - Bad Book.epub"), b"not a zip").unwrap();
        fs::write(root.join("broken.pdf"), b"not a pdf").unwrap();
        fs::write(root.join("broken.mp3"), b"not audio").unwrap();
        epub(&root.join("good.epub"), "Good", "Fine");
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.errors.len(), 3, "{:?}", report.errors);
        assert_eq!(report.items.len(), 4);
        let bad = find(&report, "Bad Book.epub");
        assert!(bad.needs_review);
        assert_eq!(bad.review_reasons, vec![ReviewReason::UnreadableMetadata]);
        // The file name still gives a best guess, and the file can be tracked by fingerprint.
        assert_eq!(bad.display_title().as_deref(), Some("Bad Book"));
        assert!(!bad.files[0].fingerprint.is_empty());
        let good = find(&report, "good.epub");
        assert!(!good.needs_review);
    }

    #[test]
    fn missing_and_invalid_roots_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file.txt");
        fs::write(&file, "x").unwrap();
        let report = scan(&[dir.path().join("nope"), file.clone()]);
        assert!(report.items.is_empty());
        assert_eq!(report.errors.len(), 2);
    }

    #[test]
    fn several_roots_and_moves_keep_fingerprints() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        epub(&a.path().join("one.epub"), "One", "A");
        epub(&b.path().join("two.epub"), "Two", "B");
        let report = scan(&[a.path().to_path_buf(), b.path().to_path_buf()]);
        assert_eq!(report.items.len(), 2);
        assert_eq!(report.items[0].root_path, a.path());
        assert_eq!(report.items[1].root_path, b.path());
        let before = report.items[0].files[0].fingerprint.clone();

        fs::create_dir_all(a.path().join("Sorted/Author")).unwrap();
        fs::rename(
            a.path().join("one.epub"),
            a.path().join("Sorted/Author/Renamed.epub"),
        )
        .unwrap();
        let after = scan(&[a.path().to_path_buf()]);
        assert_eq!(after.items.len(), 1);
        assert_eq!(after.items[0].files[0].fingerprint, before);
    }

    #[test]
    fn calibre_opf_next_to_a_single_book_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("Pratchett/Equal Rites");
        epub(
            &book.join("Equal Rites.epub"),
            "Equal Rites",
            "Terry Pratchett",
        );
        fs::write(
            book.join("metadata.opf"),
            r#"<package><metadata><dc:title>OPF Title</dc:title><meta name="calibre:series" content="Discworld"/></metadata></package>"#,
        )
        .unwrap();
        let report = scan(&[dir.path().to_path_buf()]);
        let item = &report.items[0];
        assert_eq!(item.metadata.title.as_deref(), Some("Equal Rites"));
        let opf = item.companion.opf_metadata.as_ref().unwrap();
        assert_eq!(opf.title.as_deref(), Some("OPF Title"));
        assert_eq!(opf.series.as_ref().unwrap().name, "Discworld");
    }

    fn names(item: &ScannedItem) -> Vec<String> {
        item.files.iter().map(|f| name_lossy(&f.path)).collect()
    }

    fn disc_book(root: &Path, book: &str, disc_dirs: &[&str]) {
        // Every disc has tracks 1 and 2 of the same album; the track numbers restart per disc.
        for dir in disc_dirs {
            for t in [2u32, 1] {
                write_mp3(
                    &root.join(book).join(dir).join(format!("{t:02}.mp3")),
                    Some("Great Book"),
                    Some(t),
                    None,
                    Some("Some Author"),
                );
            }
        }
    }

    #[test]
    fn cd_folders_make_one_audiobook_in_disc_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // CD10 sorts before CD2 as text, but not as a number.
        disc_book(root, "Some Author/Great Book", &["CD2", "CD10", "CD1"]);
        let report = scan(&[root.to_path_buf()]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.items.len(), 1, "{:#?}", report.items);
        let item = &report.items[0];
        assert_eq!(item.path, root.join("Some Author/Great Book"));
        assert_eq!(item.files.len(), 6);
        let order: Vec<String> = item
            .files
            .iter()
            .map(|f| {
                let p = &f.path;
                format!("{}/{}", name_lossy(p.parent().unwrap()), name_lossy(p))
            })
            .collect();
        assert_eq!(
            order,
            [
                "CD1/01.mp3",
                "CD1/02.mp3",
                "CD2/01.mp3",
                "CD2/02.mp3",
                "CD10/01.mp3",
                "CD10/02.mp3"
            ]
        );
        assert!(!item.needs_review);
        assert_eq!(item.display_title().as_deref(), Some("Great Book"));
        // The folder clue is the book folder, not "CD1".
        assert!(
            item.clues
                .iter()
                .any(|c| c.title.as_deref() == Some("Great Book")),
            "{:#?}",
            item.clues
        );
        assert!(item.clues.iter().all(|c| c.raw != "CD1" && c.raw != "CD2"));
    }

    #[test]
    fn disc_n_of_m_folders_and_untagged_files_make_one_audiobook() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let book = root.join("Untagged Book");
        // No tags at all: file names carry the numbers.
        for (d, t) in [
            ("Disc 2 of 2", "01"),
            ("Disc 1 of 2", "02"),
            ("Disc 1 of 2", "01"),
        ] {
            write_mp3(
                &book.join(d).join(format!("{t} - x.mp3")),
                None,
                None,
                None,
                None,
            );
        }
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 1, "{:#?}", report.items);
        let item = &report.items[0];
        assert_eq!(item.path, book);
        assert_eq!(item.files.len(), 3);
        let discs: Vec<String> = item
            .files
            .iter()
            .map(|f| name_lossy(f.path.parent().unwrap()))
            .collect();
        assert_eq!(discs, ["Disc 1 of 2", "Disc 1 of 2", "Disc 2 of 2"]);
        assert_eq!(name_lossy(&item.files[0].path), "01 - x.mp3");
        assert!(!item.needs_review);

        // "Disc 1" / "Disc 2" with the book at the library root level of a second root.
        let other = tempfile::tempdir().unwrap();
        disc_book(other.path(), "Book", &["Disc 1", "Disc 2"]);
        let report = scan(&[other.path().to_path_buf()]);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].path, other.path().join("Book"));
        assert_eq!(report.items[0].files.len(), 4);
    }

    #[test]
    fn folders_that_are_not_all_discs_are_not_merged() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        disc_book(root, "Mixed", &["CD1", "CD2"]);
        // A non-disc subfolder: the layout is not a disc layout, folders are scanned on their own.
        write_mp3(&root.join("Mixed/Bonus/b.mp3"), None, None, None, None);
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 3, "{:#?}", report.items);

        // Audio in the parent folder itself: the discs are not merged into it.
        let dir2 = tempfile::tempdir().unwrap();
        disc_book(dir2.path(), "Own Audio", &["CD1", "CD2"]);
        write_mp3(
            &dir2.path().join("Own Audio/intro.mp3"),
            None,
            None,
            None,
            None,
        );
        let report = scan(&[dir2.path().to_path_buf()]);
        assert_eq!(report.items.len(), 3, "{:#?}", report.items);

        // A library root that directly holds CD1/CD2 is not turned into one book.
        let dir3 = tempfile::tempdir().unwrap();
        disc_book(dir3.path(), "", &["CD1", "CD2"]);
        let report = scan(&[dir3.path().to_path_buf()]);
        assert_eq!(report.items.len(), 2, "{:#?}", report.items);

        // Disc folders without any audio change nothing.
        let dir4 = tempfile::tempdir().unwrap();
        epub(&dir4.path().join("B/CD1/book.epub"), "T", "A");
        let report = scan(&[dir4.path().to_path_buf()]);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].kind, MediaKind::Epub);
    }

    #[test]
    fn a_disc_book_takes_the_companion_files_of_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        disc_book(dir.path(), "Book", &["CD1", "CD2"]);
        fs::write(dir.path().join("Book/cover.jpg"), b"x").unwrap();
        fs::write(dir.path().join("Book/desc.txt"), "About it.").unwrap();
        let report = scan(&[dir.path().to_path_buf()]);
        assert_eq!(report.items.len(), 1);
        let item = &report.items[0];
        assert_eq!(
            item.cover.as_ref().unwrap().source,
            CoverSource::Path(dir.path().join("Book/cover.jpg"))
        );
        assert_eq!(item.metadata.description.as_deref(), Some("About it."));
    }

    #[test]
    fn broken_files_of_every_kind_are_errors_and_the_scan_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // Garbage with the right extension, and real files cut short at several places.
        fs::write(root.join("a garbage.epub"), vec![0xffu8; 4096]).unwrap();
        fs::write(root.join("b garbage.mp3"), vec![0xffu8; 4096]).unwrap();
        fs::write(root.join("c garbage.pdf"), b"%PDF-1.4\n1 0 obj\n<<").unwrap();
        fs::write(
            root.join("d garbage.m4b"),
            b"\0\0\0\x18ftypM4B \0\0\0\0M4B mp42isom\0\0\0\x08moov\xff\xff\xff\xffmeta",
        )
        .unwrap();
        // A zip that is an EPUB on the outside and has a bogus OPF inside.
        write_zip(
            &root.join("e bogus opf.epub"),
            &[
                ("mimetype", b"application/epub+zip".as_slice()),
                (
                    "META-INF/container.xml",
                    br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="x.opf"/></rootfiles></container>"#,
                ),
                ("x.opf", b"\xff\xfe<<<>>>not xml"),
            ],
        );
        // Truncated copies of valid files.
        let good = root.join("good");
        write_epub(&good.join("g.epub"), r#"<dc:title>T</dc:title>"#, true);
        write_mp3(
            &good.join("g.mp3"),
            Some("A"),
            Some(1),
            Some("t"),
            Some("x"),
        );
        make_pdf(&good.join("g.pdf"), 2, Some("T"), Some("A"));
        for (i, name) in ["g.epub", "g.mp3", "g.pdf"].iter().enumerate() {
            let bytes = fs::read(good.join(name)).unwrap();
            let ext = Path::new(name).extension().unwrap().to_str().unwrap();
            for (j, cut) in [3, bytes.len() / 3, bytes.len() / 2, bytes.len() - 5]
                .into_iter()
                .enumerate()
            {
                fs::write(root.join(format!("cut{i}{j}.{ext}")), &bytes[..cut]).unwrap();
            }
        }

        let report = scan(&[root.to_path_buf()]);
        for name in [
            "a garbage.epub",
            "b garbage.mp3",
            "c garbage.pdf",
            "d garbage.m4b",
            "e bogus opf.epub",
        ] {
            assert!(
                report.errors.iter().any(|(p, _)| name_lossy(p) == name),
                "no error for {name}: {:?}",
                report.errors
            );
            let item = find(&report, name);
            assert!(item.needs_review, "{name}");
            assert!(
                item.review_reasons
                    .contains(&ReviewReason::UnreadableMetadata),
                "{name}"
            );
        }
        // Every file is still part of some item: nothing was dropped and nothing panicked.
        let in_items: Vec<&PathBuf> = report
            .items
            .iter()
            .flat_map(|i| i.files.iter().map(|f| &f.path))
            .collect();
        let mut all = Vec::new();
        for d in [root.to_path_buf(), good] {
            for e in fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_file() {
                    all.push(p);
                }
            }
        }
        assert_eq!(all.len(), 5 + 12 + 3);
        for p in &all {
            assert!(in_items.contains(&p), "{p:?} is in no item");
        }
    }

    #[test]
    fn audio_covers_come_from_the_first_file_and_not_from_oversized_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let book = root.join("Book");
        for (n, pic) in [
            (1u32, &b"first-cover"[..]),
            (2, b"second-cover"),
            (3, b"third-cover"),
        ] {
            write_mp3_with_picture(
                &book.join(format!("{n}.mp3")),
                Some("Album"),
                Some(n),
                None,
                None,
                Some(pic),
            );
        }
        let report = scan(&[root.to_path_buf()]);
        let cover = report.items[0].cover.as_ref().unwrap();
        assert_eq!(cover_bytes(cover), b"first-cover");
        assert_eq!(cover.mime, "image/png");

        // A single file is read once with its cover.
        let single = tempfile::tempdir().unwrap();
        write_mp3_with_picture(
            &single.path().join("one.mp3"),
            Some("Solo"),
            None,
            None,
            None,
            Some(b"solo-cover"),
        );
        let report = scan(&[single.path().to_path_buf()]);
        assert_eq!(
            cover_bytes(report.items[0].cover.as_ref().unwrap()),
            b"solo-cover"
        );

        // A picture over the cap is ignored; the book is still scanned.
        let big = tempfile::tempdir().unwrap();
        let huge = vec![7u8; crate::limits::MAX_COVER_BYTES as usize + 1];
        write_mp3_with_picture(
            &big.path().join("big.mp3"),
            Some("Heavy"),
            None,
            None,
            None,
            Some(&huge),
        );
        let report = scan(&[big.path().to_path_buf()]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].display_title().as_deref(), Some("Heavy"));
        assert!(report.items[0].cover.is_none());
    }

    #[test]
    fn retagging_an_mp3_keeps_the_scanned_fingerprint() {
        use lofty::config::WriteOptions;
        use lofty::tag::{Accessor, Tag, TagExt, TagType};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.mp3");
        write_mp3(
            &path,
            Some("Old Album"),
            Some(1),
            Some("Old"),
            Some("Old Artist"),
        );
        let before = scan(&[dir.path().to_path_buf()]).items[0].files[0].clone();

        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_album("A much longer new album title for a longer tag".into());
        tag.set_title("New".into());
        tag.set_comment("x".repeat(3000));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        let after = scan(&[dir.path().to_path_buf()]).items[0].files[0].clone();
        assert_ne!(before.size, after.size);
        assert_eq!(before.fingerprint, after.fingerprint);
        assert!(after.fingerprint.starts_with("v2:mp3:"));
    }

    #[test]
    fn scanned_size_and_fingerprint_agree() {
        let dir = tempfile::tempdir().unwrap();
        epub(&dir.path().join("a.epub"), "A", "B");
        let report = scan(&[dir.path().to_path_buf()]);
        let f = &report.items[0].files[0];
        assert_eq!(
            f.size,
            fs::metadata(dir.path().join("a.epub")).unwrap().len()
        );
        assert!(f.fingerprint.starts_with(&format!("v2:{}-", f.size)));
    }

    #[test]
    fn files_modified_a_moment_ago_are_skipped_as_still_being_written() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        epub(&root.join("new.epub"), "New", "A");
        epub(&root.join("old.epub"), "Old", "A");
        write_mp3(&root.join("fresh.mp3"), Some("X"), None, None, None);
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(root.join("old.epub"))
            .unwrap()
            .set_modified(old)
            .unwrap();

        let report = super::scan(&[root.to_path_buf()]); // the real default: 60 s
        assert_eq!(report.items.len(), 1, "{:#?}", report.items);
        assert_eq!(name_lossy(&report.items[0].path), "old.epub");
        for name in ["new.epub", "fresh.mp3"] {
            assert!(
                report
                    .errors
                    .iter()
                    .any(|(p, e)| name_lossy(p) == name && e == "file is still being written"),
                "{name}: {:?}",
                report.errors
            );
            assert!(report.skipped.iter().any(|p| name_lossy(p) == name));
        }

        // Once they have rested, they are picked up.
        for name in ["new.epub", "fresh.mp3"] {
            fs::File::options()
                .write(true)
                .open(root.join(name))
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        let report = super::scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 3);
        assert!(report.skipped.is_empty());

        // A modification time far in the future is a wrong clock, not a download in progress.
        let future = SystemTime::now() + Duration::from_secs(86_400);
        assert!(!is_too_recent(future, MIN_FILE_AGE));
        assert!(is_too_recent(SystemTime::now(), MIN_FILE_AGE));
        assert!(is_too_recent(
            SystemTime::now() + Duration::from_secs(5),
            MIN_FILE_AGE
        ));
    }

    #[test]
    fn middle_numbers_in_names_do_not_join_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_mp3(
            &root.join("Harry Potter 2 - Chamber.mp3"),
            None,
            None,
            None,
            None,
        );
        write_mp3(&root.join("Dune 3 - Children.mp3"), None, None, None, None);
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 2, "{:#?}", report.items);
        assert!(
            report
                .items
                .iter()
                .all(|i| i.files.len() == 1 && i.needs_review)
        );
    }

    #[test]
    fn an_untagged_file_attached_to_an_album_needs_review() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_mp3(&root.join("a.mp3"), Some("Album"), Some(1), None, None);
        write_mp3(&root.join("b.mp3"), Some("Album"), Some(2), None, None);
        write_mp3(&root.join("03 - stray.mp3"), None, None, None, None);
        let report = scan(&[root.to_path_buf()]);
        assert_eq!(report.items.len(), 1);
        let item = &report.items[0];
        assert_eq!(item.files.len(), 3);
        assert!(item.needs_review);
        assert_eq!(
            item.review_reasons,
            vec![ReviewReason::UntaggedFilesAttached]
        );
        assert_eq!(names(item), ["a.mp3", "b.mp3", "03 - stray.mp3"]);
    }

    #[cfg(unix)]
    #[test]
    fn names_that_are_not_utf8_are_scanned_with_lossy_clues() {
        use std::ffi::OsString;
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let epub_name = OsString::from_vec(b"Caf\xe9 Author - Le Livre.epub".to_vec());
        let epub_path = root.join(&epub_name);
        let folder = root.join(OsString::from_vec(b"L\xe9on Audio".to_vec()));
        // Some file systems (ZFS with utf8only) refuse such names: nothing to test there.
        if fs::File::create(&epub_path).is_err() {
            eprintln!("skipped: this file system rejects non-UTF-8 names");
            return;
        }
        write_epub(&epub_path, r#"<dc:title>Le Livre</dc:title>"#, false);
        write_mp3(&folder.join("1.mp3"), Some("Album"), Some(1), None, None);
        write_mp3(&folder.join("2.mp3"), Some("Album"), Some(2), None, None);
        write_mp3(
            &folder.join("sub").join("3.mp3"),
            Some("Other"),
            None,
            None,
            None,
        );

        let report = scan(&[root.to_path_buf()]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.items.len(), 3, "{:#?}", report.items);
        let book = report
            .items
            .iter()
            .find(|i| i.kind == MediaKind::Epub)
            .unwrap();
        assert_eq!(
            book.path.as_os_str().as_bytes(),
            epub_path.as_os_str().as_bytes()
        );
        assert_eq!(book.display_title().as_deref(), Some("Le Livre"));
        let clue = book.clues.iter().find(|c| c.raw.contains("Livre")).unwrap();
        assert!(clue.raw.contains('\u{fffd}'), "lossy clue: {:?}", clue.raw);
        let audio = report
            .items
            .iter()
            .find(|i| i.files.len() == 2)
            .expect("the two tracks form one audiobook");
        assert_eq!(
            audio.path.as_os_str().as_bytes(),
            folder.as_os_str().as_bytes()
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_folders_are_reported_not_followed_but_file_links_work() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root = dir.path();
        epub(&outside.path().join("elsewhere.epub"), "Elsewhere", "X");
        epub(&root.join("real.epub"), "Real", "Y");
        symlink(outside.path(), root.join("linked folder")).unwrap();
        // A loop back to the root.
        symlink(root, root.join("loop")).unwrap();
        // A link to a file is followed.
        symlink(
            outside.path().join("elsewhere.epub"),
            root.join("link.epub"),
        )
        .unwrap();

        let report = scan(&[root.to_path_buf()]);
        let mut found: Vec<String> = report.items.iter().map(|i| name_lossy(&i.path)).collect();
        found.sort();
        assert_eq!(found, ["link.epub", "real.epub"]);
        for name in ["linked folder", "loop"] {
            assert!(
                report
                    .errors
                    .iter()
                    .any(|(p, e)| name_lossy(p) == name && e == "symlinked folder skipped"),
                "{name}: {:?}",
                report.errors
            );
            assert!(report.skipped.iter().any(|p| name_lossy(p) == name));
        }
    }

    #[test]
    fn folders_nested_too_deep_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut deep = root.to_path_buf();
        for i in 1..=6 {
            deep = deep.join(format!("d{i}"));
            epub(&deep.join(format!("b{i}.epub")), "T", "A");
        }
        let options = ScanOptions {
            max_depth: 3,
            ..no_age_limit()
        };
        let report = scan_with(&[root.to_path_buf()], &options);
        // Root is depth 0; d1..d3 are entered, d4 is not.
        let mut found: Vec<String> = report.items.iter().map(|i| name_lossy(&i.path)).collect();
        found.sort();
        assert_eq!(found, ["b1.epub", "b2.epub", "b3.epub"]);
        let skipped: Vec<_> = report.skipped.iter().map(|p| name_lossy(p)).collect();
        assert_eq!(skipped, ["d4"]);
        assert!(
            report
                .errors
                .iter()
                .any(|(_, e)| e == "folder nested deeper than 3 levels skipped")
        );

        // The default limit is generous: 20 levels are fine.
        let dir2 = tempfile::tempdir().unwrap();
        let mut p = dir2.path().to_path_buf();
        for i in 0..20 {
            p = p.join(format!("l{i}"));
        }
        epub(&p.join("x.epub"), "T", "A");
        let report = scan(&[dir2.path().to_path_buf()]);
        assert_eq!(report.items.len(), 1);
        assert!(report.skipped.is_empty());
    }

    #[test]
    fn covers_alone_are_not_a_comic_but_a_cover_and_a_page_are() {
        let dir = tempfile::tempdir().unwrap();
        let is_comic = |names: &[&str]| {
            is_image_folder(&Listing {
                files: names.iter().map(|n| dir.path().join(n)).collect(),
                subdirs: Vec::new(),
            })
        };
        assert!(!is_comic(&["cover.jpg", "Folder.jpg"]), "left of a book");
        assert!(!is_comic(&["001.jpg"]));
        assert!(is_comic(&["cover.jpg", "001.jpg"]));
        assert!(is_comic(&[
            "front.jpg",
            "back.jpg",
            "p1.png",
            "ComicInfo.xml"
        ]));
        assert!(!is_comic(&["001.jpg", "002.jpg", "book.epub"]));
    }
}
