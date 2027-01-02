//! The ingest step: turns what the scanner found into database rows (ADR 0004).
//!
//! [`scan_library`] scans a library folder and ingests the result; [`ingest`] takes a
//! [`scanner::ScanReport`] you already have. Files are recognised by fingerprint, not by path:
//!
//! 1. A file at a path where the database has a file (not missing) with the same fingerprint is
//!    **unchanged**.
//! 2. Otherwise, a stored file with the same fingerprint that is missing, or that is no longer at
//!    its path in this scan, was **moved or renamed** (or came back): the row gets the new path
//!    and keeps its item and work, so ratings and progress that hang off them stay. All moves of
//!    one scan are applied together, so two files can swap names.
//! 3. Otherwise, a stored file at that path with a different fingerprint was **edited in place**:
//!    the row keeps its item and gets the new fingerprint.
//! 4. Otherwise the file is **new**. A new audiobook or ebook gets a work made from the best
//!    metadata available (file tags, `metadata.opf`, then the file and folder names; no network
//!    providers at this point), unless the book is already there: a work with the same ISBN or
//!    ASIN, or else the one work with the same title and author (`db::link`, ADR 0006). Then the
//!    item joins that work. What a person split apart is not joined again.
//!
//! Files in the database that this scan did not see become missing; an item whose files are all
//! missing is missing too. What the scan did not *look at* is exempt: folders and files that could
//! not be read, and everything in [`scanner::ScanReport::skipped`] (a file still being copied, a
//! symlinked folder, a folder nested too deep) keep their rows exactly as they are, and are
//! never taken for the origin of a moved file. A library folder with nothing at all in it, where
//! there were books, is taken for one that is not mounted, and nothing is changed. Nothing is
//! deleted: [`purge_missing`] does that, 30 days later, when the caller schedules it. An item that
//! was put in the trash ([`trash`], ADR 0030) is out of it again when a scan finds one of its files
//! in the library.
//!
//! A scan does not open the files that are as they were when last read (ADR 0016): the database
//! stores their size, modification time and inode. It also does not open the files that crashed
//! or hung a parser before (ADR 0017); [`record_suspects`] is how those are learnt.
//!
//! Running it twice on the same report changes nothing the second time. It does one database
//! transaction per item (a work with its item, or a batch of moves), never one for the whole scan,
//! and it needs the caller not to run two ingests of the same library at the same time.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::fmt;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use db::Db;
use db::items::{FileMove, FileStats, LibraryFile, NewItem, NewItemFile};
use db::libraries::Library;
use db::quarantine;
use domain::MediaKind;
use scanner::limits::MAX_COVER_BYTES;
use scanner::{CoverSource, FileStat, KnownFile, ScanReport, SuspectReason};

pub mod cover;
mod plan;
pub mod trash;
mod work;

pub use cover::{CoverData, CoverError, FsCoverSink};
pub use scanner::{MarkerDir, ScanOptions};

use plan::{Entry, Outcome};

/// How long an item stays missing before it may be purged (ADR 0004).
pub const PURGE_AFTER_SECS: i64 = 30 * 24 * 60 * 60;
/// How old a work without files must be to be taken for one that a scan did not finish.
const UNFINISHED_AFTER_SECS: i64 = 60 * 60;
/// The most chapters kept of one item, and the longest title of one in characters.
const MAX_CHAPTERS: usize = 10_000;
const MAX_CHAPTER_CHARS: usize = 500;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] db::Error),
    #[error("the scan task failed: {0}")]
    Scan(#[from] tokio::task::JoinError),
    /// The library folder cannot be read (not mounted, permissions), or is empty although there were
    /// books in it. Nothing was changed: an unmounted library must not make every book missing.
    #[error("library folder {path} cannot be scanned: {message}")]
    RootUnavailable { path: String, message: String },
}

impl Error {
    /// The database was in use for too long, or nothing can be written: another try later may do.
    pub fn is_passing(&self) -> bool {
        matches!(self, Self::Db(e) if e.is_busy() || e.cannot_write())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// A path that could not be ingested, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestError {
    pub path: String,
    pub message: String,
}

/// What one ingest did. The counts of files (`unchanged` to `reappeared`) and of items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IngestSummary {
    /// Works created for new items.
    pub new_works: usize,
    /// New items that joined an existing work (same ISBN or ASIN, or title and author) instead.
    pub attached_items: usize,
    pub new_items: usize,
    /// Files added, to new items and to existing ones (a new track in an audiobook folder).
    pub new_files: usize,
    /// Files found where and as they were.
    pub unchanged: usize,
    /// Files (and folders of images) that a parser opened: the others were left closed.
    pub read: usize,
    /// Files found under a new path (moved or renamed).
    pub relocated: usize,
    /// Files edited in place (same path, new content).
    pub changed: usize,
    /// Files that were not in the scan and are now marked missing.
    pub missing: usize,
    /// Items whose files are all missing now.
    pub items_missing: usize,
    /// Files that were missing and are back at their old path.
    pub reappeared: usize,
    /// Scanned items the scanner flagged `needs_review`, new or not. They are ingested like any
    /// other; the Inbox (phase 3) will list them.
    pub needs_review: usize,
    /// Scanned items left out: outside the library folder, or without files.
    pub skipped: usize,
    /// Files and folders the scan deliberately did not look at (`ScanReport::skipped`: still
    /// being written, symlinked folder, nested too deep). What the database has under them was
    /// left as it was.
    pub not_read: usize,
    /// Of those, the files and folders left because they changed a moment ago.
    pub still_writing: usize,
    /// Items that were read and could not be stored now: the database was in use for too long, or
    /// its disk is full. The next scan reads them again.
    pub not_stored: usize,
    pub errors: Vec<IngestError>,
}

impl IngestSummary {
    /// True if the ingest wrote nothing: every file was found unchanged.
    pub fn is_noop(&self) -> bool {
        self.new_works == 0
            && self.attached_items == 0
            && self.new_items == 0
            && self.new_files == 0
            && self.relocated == 0
            && self.changed == 0
            && self.missing == 0
            && self.items_missing == 0
            && self.reappeared == 0
    }

    fn error(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.errors.push(IngestError {
            path: path.into(),
            message: message.into(),
        });
    }
}

impl fmt::Display for IngestSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} read, {} new works ({} items joined a work, {} new items, {} new files), \
             {} unchanged, {} relocated, {} changed, {} missing ({} items), {} reappeared, {} need review, \
             {} skipped, {} not read, {} errors",
            self.read,
            self.new_works,
            self.attached_items,
            self.new_items,
            self.new_files,
            self.unchanged,
            self.relocated,
            self.changed,
            self.missing,
            self.items_missing,
            self.reappeared,
            self.needs_review,
            self.skipped,
            self.not_read,
            self.errors.len()
        )
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Scan the library folder (on a blocking thread, with `options`) and ingest what it found.
///
/// `options.known` and `options.quarantine` are filled from the database here, and the marker is
/// bound to this library; set `options.full` to read every file again.
///
/// Fails with [`Error::RootUnavailable`], changing nothing, if the folder itself cannot be read, or
/// if it is empty and the database has books in it.
/// The server passes `ScanOptions::default()` with its marker and limits; tests that copy files
/// and scan at once pass a `min_file_age` of zero.
pub async fn scan_library(
    db: &Db,
    library: &Library,
    covers: &FsCoverSink,
    options: &ScanOptions,
) -> Result<IngestSummary> {
    let root = PathBuf::from(&library.root);
    let mut options = options.clone();
    options.marker = options.marker.map(|m| m.with_library(library.id));

    let rows = db::items::library_files(db, library.id).await?;
    options.known = Arc::new(known_files(&root, &rows));
    let set_aside = quarantine::for_library(db, library.id).await?;
    options.quarantine = Arc::new(
        set_aside
            .iter()
            .map(|q| root.join(OsStr::from_bytes(&q.path)))
            .collect::<HashSet<_>>(),
    );
    let had_files = rows.iter().any(|r| r.missing_since.is_none());
    drop(rows);

    let (scan_root, scan_options) = (root.clone(), options.clone());
    let report =
        tokio::task::spawn_blocking(move || scanner::scan_with(&[scan_root], &scan_options))
            .await?;
    // Parsers that were given up on: remember them before anything else can go wrong.
    record_timeouts(db, &options).await?;
    if let Some((path, message)) = report.errors.iter().find(|(path, _)| *path == root) {
        return Err(Error::RootUnavailable {
            path: path.to_string_lossy().into_owned(),
            message: message.clone(),
        });
    }
    // An entry about a file that is gone is of no use. Not when the scan found nothing at all:
    // that may be an empty mount point, and the files are still to come back.
    let found_something = !report.items.is_empty() || !report.unchanged.is_empty();
    if had_files && !found_something && is_empty(&root).await? {
        return Err(Error::RootUnavailable {
            path: root.to_string_lossy().into_owned(),
            message: "it is empty, and there were books in it. Is it mounted?".to_owned(),
        });
    }
    if found_something {
        for entry in &set_aside {
            if root
                .join(OsStr::from_bytes(&entry.path))
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                quarantine::remove(db, entry.id).await?;
            }
        }
    }
    let summary = ingest(db, library, report, covers, &options, unix_now()).await;
    record_timeouts(db, &options).await?;
    // Got through the whole library: the crashes counted before are not held against anything.
    if summary.is_ok() && found_something {
        quarantine::forget_crashes(db, library.id).await?;
    }
    summary
}

/// Is there nothing in this folder? That is what a mount point looks like without its mount. A folder
/// that cannot be read any more does not count as empty.
async fn is_empty(folder: &Path) -> Result<bool> {
    let folder = folder.to_path_buf();
    Ok(tokio::task::spawn_blocking(move || {
        std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none())
    })
    .await?)
}

/// The files a scan may leave unopened: those that are not missing and were read with the
/// current fingerprint scheme.
fn known_files(root: &Path, rows: &[LibraryFile]) -> HashMap<PathBuf, KnownFile> {
    let current = format!("{}:", scanner::fingerprint::VERSION);
    rows.iter()
        .filter(|r| r.missing_since.is_none() && r.fingerprint.starts_with(&current))
        .filter_map(|r| {
            let stat = FileStat {
                size: u64::try_from(r.size).ok()?,
                mtime_ns: r.mtime_ns?,
                inode: r.inode?.cast_unsigned(),
            };
            let known = KnownFile {
                stat,
                fingerprint: r.fingerprint.clone(),
                group: r.item_id,
            };
            Some((root.join(&r.path), known))
        })
        .collect()
}

async fn record_timeouts(db: &Db, options: &ScanOptions) -> Result<()> {
    if let Some(marker) = &options.marker {
        record_suspects(db, marker.dir(), false).await?;
    }
    Ok(())
}

/// How many times the process has to die on a file before it is set aside: once may be the
/// machine's fault (out of memory for another reason, `docker kill`), twice on the same content
/// is not.
const CRASHES_TO_SET_ASIDE: i64 = 2;

/// Move what the scan markers name into the quarantine table. Call it with `crashed_too` at
/// startup, before any scan: a current marker then means the process died while reading that
/// file. A parser that timed out is set aside at once, a file the process died on the second
/// time. Returns how many files were set aside.
pub async fn record_suspects(db: &Db, markers: &MarkerDir, crashed_too: bool) -> Result<usize> {
    let mut recorded = 0;
    for suspect in markers.suspects(crashed_too) {
        let library = db::libraries::get(db, suspect.library_id).await?;
        let relative = library
            .as_ref()
            .and_then(|l| suspect.path.strip_prefix(&l.root).ok());
        match relative {
            Some(relative) => {
                let relative = relative.as_os_str().as_bytes();
                let reason = match suspect.reason {
                    SuspectReason::TimedOut => Some(quarantine::Reason::TimedOut),
                    SuspectReason::Crashed => crashed_again(db, suspect.library_id, &suspect.path)
                        .await?
                        .then_some(quarantine::Reason::Crashed),
                };
                if let Some(reason) = reason {
                    quarantine::add(db, suspect.library_id, relative, reason, unix_now()).await?;
                    recorded += 1;
                    tracing::warn!(
                        path = %suspect.path.display(),
                        reason = reason.as_str(),
                        "a file is set aside: scans skip it until an admin retries it"
                    );
                }
            }
            None => tracing::warn!(
                path = %suspect.path.display(),
                "a scan marker names a file of no library: ignored"
            ),
        }
        if let Err(e) = suspect.clear() {
            tracing::warn!(error = %e, "cannot remove a scan marker");
        }
    }
    Ok(recorded)
}

/// Count that the process died while reading `path`; true when it has done so often enough.
async fn crashed_again(db: &Db, library_id: i64, path: &Path) -> Result<bool> {
    let owned = path.to_path_buf();
    let Some(fingerprint) =
        tokio::task::spawn_blocking(move || content_fingerprint(&owned)).await?
    else {
        tracing::warn!(
            path = %path.display(),
            "the server stopped while reading this file, which cannot be read now: ignored"
        );
        return Ok(false);
    };
    let crashes = quarantine::count_crash(db, library_id, &fingerprint).await?;
    if crashes >= CRASHES_TO_SET_ASIDE {
        quarantine::forget_crash(db, library_id, &fingerprint).await?;
        return Ok(true);
    }
    tracing::warn!(
        path = %path.display(),
        "the server stopped while reading this file: it is tried once more"
    );
    Ok(false)
}

/// What identifies the content at `path`, a file or a folder of images, without parsing it.
fn content_fingerprint(path: &Path) -> Option<String> {
    if path.is_dir() {
        let images = scanner::comic::list_folder_images(path).ok()?;
        scanner::comic::folder_fingerprint(path, &images).ok()
    } else {
        scanner::fingerprint(path).ok()
    }
}

/// A scanned item with its paths made relative to the library root.
struct Planned {
    item: scanner::ScannedItem,
    rel_path: String,
    /// The entries (scanned files) of this item: `entries[first..first + item.files.len()]`.
    first: usize,
}

/// Write the scan `report` of `library` to the database. `now` (unix seconds) is stored where a
/// change is recorded (`updated_at`, `missing_since`). See the crate docs for the rules.
///
/// `options` says how covers are read from the files (deadline, marker).
///
/// Problems with single items (a database error, a cover that cannot be stored) go to
/// [`IngestSummary::errors`] and the rest carries on; an `Err` means the bookkeeping itself
/// failed.
pub async fn ingest(
    db: &Db,
    library: &Library,
    report: ScanReport,
    covers: &FsCoverSink,
    options: &ScanOptions,
    now: i64,
) -> Result<IngestSummary> {
    let root = Path::new(&library.root);
    let mut s = IngestSummary {
        read: report.files_parsed,
        ..IngestSummary::default()
    };

    // Paths relative to the library root of what the scan could not read or chose not to read.
    // The database rows under them stay as they are: they may well still be there.
    let mut unreadable = Vec::new();
    for (path, message) in report.errors {
        if message.ends_with("is still being written") {
            s.still_writing += 1;
        }
        if let Some((rel, _)) = plan::relative_path(root, &path) {
            unreadable.push(rel);
        }
        s.error(path.to_string_lossy(), message);
    }
    for path in &report.skipped {
        s.not_read += 1;
        if let Some((rel, _)) = plan::relative_path(root, path) {
            unreadable.push(rel);
        }
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut planned: Vec<Planned> = Vec::new();
    for item in report.items {
        if item.needs_review {
            s.needs_review += 1;
        }
        let shown = item.path.to_string_lossy().into_owned();
        let mut lossy = false;
        let rel = |path: &Path, lossy: &mut bool| {
            plan::relative_path(root, path).map(|(p, l)| {
                *lossy |= l;
                p
            })
        };
        let rel_path = rel(&item.path, &mut lossy);
        let files: Option<Vec<String>> = item
            .files
            .iter()
            .map(|f| rel(&f.path, &mut lossy))
            .collect();
        let (Some(rel_path), Some(files)) = (rel_path, files) else {
            s.skipped += 1;
            s.error(shown, "outside the library folder: skipped");
            continue;
        };
        if files.is_empty() {
            s.skipped += 1;
            s.error(shown, "the item has no files: skipped");
            continue;
        }
        if lossy {
            s.error(
                shown,
                "a file name is not valid UTF-8: stored with replacement characters",
            );
        }
        let first = entries.len();
        entries.extend(files.into_iter().zip(&item.files).map(|(path, f)| Entry {
            path,
            fingerprint: f.fingerprint.clone(),
        }));
        planned.push(Planned {
            item,
            rel_path,
            first,
        });
    }

    // Files left unopened are still there: they take part in the bookkeeping like the others.
    for file in report.unchanged {
        if let Some((path, _)) = plan::relative_path(root, &file.path) {
            entries.push(Entry {
                path,
                fingerprint: file.fingerprint,
            });
        }
    }

    let rows = db::items::library_files(db, library.id).await?;
    let classified = plan::classify(&entries, &rows, &unreadable);

    for outcome in &classified.outcomes {
        match outcome {
            Outcome::Unchanged(_) => s.unchanged += 1,
            Outcome::Reappeared(_) => s.reappeared += 1,
            Outcome::Relocated(_) => s.relocated += 1,
            Outcome::Changed(_) => s.changed += 1,
            Outcome::New => {}
        }
    }

    // 1. Files that were not seen become missing. First, so that a new file may take their path.
    let mut newly_missing_items = BTreeSet::new();
    for &r in &classified.unseen {
        if db::items::mark_file_missing(db, rows[r].id, now).await? {
            s.missing += 1;
        }
        if rows[r].item_missing_since.is_none() {
            newly_missing_items.insert(rows[r].item_id);
        }
    }

    // 2. Moved, renamed and returned files, all in one go (they may swap paths).
    let moves: Vec<FileMove> = entries
        .iter()
        .zip(&classified.outcomes)
        .filter_map(|(entry, outcome)| match outcome {
            Outcome::Relocated(r) | Outcome::Reappeared(r) => Some(FileMove {
                file_id: rows[*r].id,
                path: entry.path.clone(),
            }),
            _ => None,
        })
        .collect();
    if !moves.is_empty() {
        db::items::relocate_files(db, &moves, now).await?;
    }

    // 3. Items: back from missing when a file is found, missing when none is left.
    let back: BTreeSet<i64> = classified
        .outcomes
        .iter()
        .filter_map(|o| o.row())
        .filter(|&r| rows[r].item_missing_since.is_some())
        .map(|r| rows[r].item_id)
        .collect();
    for item_id in back {
        db::items::clear_item_missing_mark(db, item_id, now).await?;
    }
    for item_id in newly_missing_items {
        if db::items::live_file_count(db, item_id).await? == 0
            && db::items::mark_item_missing(db, item_id, now).await?
        {
            s.items_missing += 1;
        }
    }

    // 4. The items of the scan: update known ones, create new ones.
    // Comics whose file is to say again what its numbers are (migration 0026).
    let reread = db::comics::to_reread(db, library.id).await?;
    let mut stats = Vec::new();
    for p in &planned {
        let range = p.first..p.first + p.item.files.len();
        let result = apply_item(
            db,
            library,
            p,
            &entries[range.clone()],
            &classified.outcomes[range.clone()],
            &rows,
            &reread,
            covers,
            options,
            now,
            &mut s,
        )
        .await;
        match result {
            Ok(item_id) => {
                if let Some(marks) = &p.item.page_marks
                    && let Err(e) =
                        note_pages(db, item_id, &entries[p.first].fingerprint, marks).await
                {
                    s.error(p.rel_path.clone(), e.to_string());
                }
                // Only what is stored may be skipped next time.
                stats.extend(new_stats(
                    p,
                    &entries[range.clone()],
                    &classified.outcomes[range],
                    &rows,
                ));
            }
            Err(e) => {
                s.not_stored += usize::from(e.is_busy() || e.cannot_write());
                s.error(p.rel_path.clone(), e.to_string());
            }
        }
    }
    db::items::record_stats(db, library.id, &stats, now).await?;

    Ok(s)
}

/// Note the checksums of a comic's first and last pages (ADR 0039 slice 13) while they are at hand:
/// for what is not noted here, the archive has to be opened once more in the background.
async fn note_pages(
    db: &Db,
    item_id: i64,
    fingerprint: &str,
    marks: &[(u32, domain::repeated::Content)],
) -> db::Result<()> {
    if db::repeated::is_read(db, item_id, fingerprint).await? {
        return Ok(());
    }
    db::repeated::store(db, item_id, fingerprint, marks).await
}

fn new_file(p: &Planned, entry: &Entry, index: usize) -> NewItemFile {
    let f = &p.item.files[index];
    NewItemFile {
        path: entry.path.clone(),
        fingerprint: entry.fingerprint.clone(),
        size: i64::try_from(f.size).unwrap_or(i64::MAX),
        track_no: f.track.map(i64::from),
        duration_s: f.duration.map(|d| d.as_secs_f64()),
    }
}

/// The size, time and inode to remember for the files of an item that differ from the stored ones.
fn new_stats(
    p: &Planned,
    entries: &[Entry],
    outcomes: &[Outcome],
    rows: &[LibraryFile],
) -> Vec<FileStats> {
    p.item
        .files
        .iter()
        .zip(entries)
        .zip(outcomes)
        .filter_map(|((file, entry), outcome)| {
            let stats = FileStats {
                path: entry.path.clone(),
                size: i64::try_from(file.size).unwrap_or(i64::MAX),
                mtime_ns: file.mtime_ns,
                inode: file.inode.cast_signed(),
            };
            let as_stored = outcome.row().is_some_and(|r| {
                (rows[r].size, rows[r].mtime_ns, rows[r].inode)
                    == (stats.size, Some(stats.mtime_ns), Some(stats.inode))
            });
            (!as_stored).then_some(stats)
        })
        .collect()
}

/// One scanned item: bring its item up to date, or create it. `entries` and `outcomes` are the
/// ones of its files. Returns the item's id.
#[allow(clippy::too_many_arguments)]
async fn apply_item(
    db: &Db,
    library: &Library,
    p: &Planned,
    entries: &[Entry],
    outcomes: &[Outcome],
    rows: &[LibraryFile],
    reread: &HashSet<i64>,
    covers: &FsCoverSink,
    options: &ScanOptions,
    now: i64,
    s: &mut IngestSummary,
) -> db::Result<i64> {
    // The stored item this one is: the one most of its known files belong to (the oldest on a tie).
    let mut votes: std::collections::BTreeMap<i64, usize> = Default::default();
    for r in outcomes.iter().filter_map(|o| o.row()) {
        *votes.entry(rows[r].item_id).or_default() += 1;
    }
    let primary = votes
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
        .map(|(id, _)| *id);

    let Some(item_id) = primary else {
        return create_item(db, library, p, entries, covers, options, now, s).await;
    };

    let stored_root = outcomes
        .iter()
        .filter_map(|o| o.row())
        .find(|&r| rows[r].item_id == item_id)
        .map(|r| rows[r].item_root_path.as_str());
    if stored_root.is_some_and(|stored| stored != p.rel_path) {
        db::items::set_root_path(db, item_id, &p.rel_path, now).await?;
    }
    let mut added = Vec::new();
    for (i, (entry, outcome)) in entries.iter().zip(outcomes).enumerate() {
        match outcome {
            Outcome::Changed(r) => {
                db::items::update_file_content(db, rows[*r].id, &new_file(p, entry, i), now)
                    .await?;
            }
            Outcome::New => added.push(new_file(p, entry, i)),
            _ => {}
        }
    }
    if !added.is_empty() {
        db::items::add_files(db, item_id, library.id, &added, now).await?;
        s.new_files += added.len();
    }
    // A comic that gained or lost pages (or a PDF that was edited): the count follows the file.
    if let Some(pages) = p.item.metadata.page_count
        && outcomes.iter().any(|o| matches!(o, Outcome::Changed(_)))
    {
        db::items::set_pages(db, item_id, i64::from(pages), now).await?;
    }
    // So does the length of an audiobook, also when a file was taken out of its folder: the files of a
    // book are read together.
    if p.item.kind == MediaKind::Audio
        && let Some(duration) = p.item.metadata.duration
    {
        db::items::set_duration(db, item_id, duration.as_secs_f64(), now).await?;
    }
    // Chapters follow the files that were read (ADR 0039). That a file has none any more is
    // believed only when one of them changed.
    if p.item.kind == MediaKind::Audio {
        let chapters = scanned_chapters(&p.item);
        let edited = outcomes
            .iter()
            .any(|o| matches!(o, Outcome::Changed(_) | Outcome::New));
        if !chapters.is_empty() || edited {
            let files: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
            let titles = chapters.iter().map(|(title, _)| title.as_str());
            let title = p.item.metadata.title.as_deref().unwrap_or_default();
            let named = !domain::chapters::unnamed(titles, &files, title);
            db::chapters::set_file_chapters(db, item_id, &chapters, named, now).await?;
        }
    }
    if reread.contains(&item_id) && p.item.metadata.comic.is_some() {
        let said = work::describe(&p.item);
        db::comics::reread(db, item_id, &said.work, said.series.as_deref(), now).await?;
    }
    // A cover for a work that has none; a new one when the file it came from was edited. A
    // cover somebody chose or a provider gave is left alone, and so is a locked one.
    if let Some(cover) = &p.item.cover
        && let Some(item) = db::items::get(db, item_id).await?
    {
        let edited = outcomes.iter().any(|o| matches!(o, Outcome::Changed(_)));
        let wanted = match db::covers::get(db, item.work_id).await? {
            None => true,
            Some(old) => edited && matches!(old.source.as_str(), "embedded" | "companion"),
        };
        if wanted
            && !db::edit::locked_fields(db, item.work_id)
                .await?
                .is_some_and(|fields| fields.iter().any(|f| f == "cover"))
            && let Err(message) = save_cover(db, covers, item.work_id, cover, options).await
        {
            s.error(p.rel_path.clone(), format!("cover not stored: {message}"));
        }
    }
    Ok(item_id)
}

/// Log, once per distinct text and run, an age rating that the normaliser cannot read (see
/// `domain::age`). Such a work is stored with the text as it is and is *restricted* for users with
/// an age limit, so the admin should know which spelling to expect. A name to map it to can be
/// added to `domain::age`.
fn warn_unreadable_age_rating(raw: Option<&str>, path: &std::path::Path) {
    static SEEN: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());
    let (stored, unreadable) = domain::age::for_storage(raw);
    if !unreadable {
        return;
    }
    let Some(text) = stored else { return };
    let first = SEEN
        .lock()
        .map(|mut seen| seen.insert(text.clone()))
        .unwrap_or(true);
    if first {
        tracing::warn!(
            age_rating = %text,
            path = %path.display(),
            "unknown age rating: the work is hidden from users with an age limit until it is mapped"
        );
    }
}

/// A new item (all its files are new): attach it to the work of the same book (ISBN or ASIN,
/// else title and author), or make a work for it.
#[allow(clippy::too_many_arguments)]
async fn create_item(
    db: &Db,
    library: &Library,
    p: &Planned,
    entries: &[Entry],
    covers: &FsCoverSink,
    options: &ScanOptions,
    now: i64,
    s: &mut IngestSummary,
) -> db::Result<i64> {
    let item = &p.item;
    let described = work::describe(item);
    let (isbn, asin) = (described.work.isbn.clone(), described.work.asin.clone());

    let fingerprints: Vec<String> = entries.iter().map(|e| e.fingerprint.clone()).collect();
    let mut existing = if isbn.is_some() || asin.is_some() {
        db::link::find_by_identifiers(db, isbn.as_deref(), asin.as_deref(), &fingerprints).await?
    } else {
        None
    };
    // Comics have their own series and volumes: they are never linked by title.
    if existing.is_none() && item.kind != MediaKind::Comic {
        existing =
            db::link::find_same_book(db, library.id, item.kind, &described.work, &fingerprints)
                .await?;
    }
    let (work_id, created) = match existing {
        Some(found) => {
            // What this format knows and the work does not: identifiers, narrators, a stricter
            // age rating... (only the first and last across libraries seen by different users).
            warn_unreadable_age_rating(described.work.age_rating.as_deref(), &item.path);
            let donor = db::link::Donor {
                work: &described.work,
                series_name: described.series.as_deref(),
                published_year: None,
            };
            db::link::absorb(db, found, library.id, &donor, now).await?;
            (found, false)
        }
        None => {
            let mut new_work = described.work;
            warn_unreadable_age_rating(new_work.age_rating.as_deref(), &item.path);
            if let Some(name) = &described.series {
                new_work.series_id = Some(db::works::series_get_or_create(db, name).await?);
            }
            (db::works::insert(db, &new_work).await?, true)
        }
    };

    let files = entries
        .iter()
        .enumerate()
        .map(|(i, entry)| new_file(p, entry, i))
        .collect::<Vec<_>>();
    let new_item = NewItem {
        library_id: library.id,
        work_id,
        kind: item.kind,
        root_path: p.rel_path.clone(),
        duration_s: item.metadata.duration.map(|d| d.as_secs_f64()),
        pages: item.metadata.page_count.map(i64::from),
        files,
    };
    let item_id = match db::items::insert(db, &new_item).await {
        Ok(id) => id,
        Err(e) => {
            if created {
                // Do not leave a work without items behind.
                let _ = db::works::delete(db, work_id).await;
            }
            return Err(e);
        }
    };
    if created {
        s.new_works += 1;
    } else {
        s.attached_items += 1;
    }
    s.new_items += 1;
    s.new_files += entries.len();

    db::items::insert_chapters(db, item_id, &scanned_chapters(item)).await?;

    if let Some(cover) = &item.cover
        && (created || db::covers::get(db, work_id).await?.is_none())
        && let Err(message) = save_cover(db, covers, work_id, cover, options).await
    {
        s.error(p.rel_path.clone(), format!("cover not stored: {message}"));
    }
    Ok(item_id)
}

/// The chapters the files have, bounded.
fn scanned_chapters(item: &scanner::ScannedItem) -> Vec<(String, f64)> {
    item.metadata
        .chapters
        .iter()
        .take(MAX_CHAPTERS)
        .map(|c| {
            let title = work::clip(c.title.clone(), MAX_CHAPTER_CHARS);
            (title, c.start.as_secs_f64())
        })
        .collect()
}

/// Read one cover and store it. The image lives only here: the scan report names where it is,
/// so a library's covers are never in memory together.
async fn save_cover(
    db: &Db,
    covers: &FsCoverSink,
    work_id: i64,
    cover: &scanner::Cover,
    options: &ScanOptions,
) -> std::result::Result<(), String> {
    let source = match &cover.source {
        CoverSource::Embedded { .. } => "embedded",
        CoverSource::Path(_) => "companion",
    };
    let (from, mime, options) = (cover.source.clone(), cover.mime.clone(), options.clone());
    let data = tokio::task::spawn_blocking(move || load_cover(from, mime, &options))
        .await
        .map_err(|e| e.to_string())??;
    let Some(data) = data else { return Ok(()) };
    covers
        .store(db, work_id, data, source)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Blocking. `None` when the file turns out to hold no cover.
fn load_cover(
    from: CoverSource,
    mime: String,
    options: &ScanOptions,
) -> std::result::Result<Option<CoverData>, String> {
    match from {
        CoverSource::Embedded { path, kind } => {
            let parsed = path.clone();
            let image = options
                .isolation()
                .run(&path, move || scanner::read_cover(kind, &parsed))
                .map_err(|e| format!("{}: {e}", path.display()))??;
            Ok(image.map(|i| CoverData {
                mime: i.mime,
                bytes: i.bytes,
            }))
        }
        CoverSource::Path(path) => {
            let read = || -> std::io::Result<Vec<u8>> {
                let mut bytes = Vec::new();
                std::fs::File::open(&path)?
                    .take(MAX_COVER_BYTES + 1)
                    .read_to_end(&mut bytes)?;
                Ok(bytes)
            };
            let bytes = read().map_err(|e| format!("{}: {e}", path.display()))?;
            if bytes.len() as u64 > MAX_COVER_BYTES {
                return Err(format!("{}: the image is too large", path.display()));
            }
            Ok(Some(CoverData { mime, bytes }))
        }
    }
}

/// What [`purge_missing`] deleted.
pub type PurgeSummary = db::items::Purged;

/// The `older_than` to pass to [`purge_missing`] so that items missing for more than
/// [`PURGE_AFTER_SECS`] (30 days) are purged.
pub fn purge_cutoff(now: i64) -> i64 {
    now - PURGE_AFTER_SECS
}

/// Delete the items that have been missing since before `older_than` (unix seconds; see
/// [`purge_cutoff`]), with their files and chapters, and the works left without any item (with
/// their credits and cover rows; the cover files stay on disk and are overwritten if the id is
/// reused). A work somebody has a read, review or clipping of stays, as a gone work (ADR 0023).
/// Not scheduled by anything here: the caller decides when.
///
/// Also deletes the works that a scan made and never gave a file, because the server was stopped
/// between the two. Not beside a scan.
pub async fn purge_missing(db: &Db, older_than: i64) -> Result<PurgeSummary> {
    let unfinished =
        db::works::delete_without_items(db, unix_now() - UNFINISHED_AFTER_SECS).await?;
    if unfinished > 0 {
        tracing::info!(
            works = unfinished,
            "deleted books without files, left by a scan that was stopped"
        );
    }
    let purged = db::items::purge_missing(db, older_than).await?;
    if purged.items > 0 {
        tracing::info!(
            items = purged.items,
            works = purged.works,
            "purged items missing for a long time"
        );
    }
    Ok(purged)
}
