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
//!    providers, that is phase 3), unless a work with the same ISBN or ASIN exists: then the item
//!    joins that work (ADR 0006). Linking by title is phase 3.
//!
//! Files in the database that this scan did not see become missing; an item whose files are all
//! missing is missing too. What the scan did not *look at* is exempt: folders and files that could
//! not be read, and everything in [`scanner::ScanReport::skipped`] (a file still being copied, a
//! symlinked folder, a folder nested too deep) keep their rows exactly as they are, and are
//! never taken for the origin of a moved file. Nothing is deleted: [`purge_missing`] does that,
//! 30 days later, when the caller schedules it.
//!
//! Running it twice on the same report changes nothing the second time. It does one database
//! transaction per item (a work with its item, or a batch of moves), never one for the whole scan,
//! and it needs the caller not to run two ingests of the same library at the same time.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use db::Db;
use db::items::{FileMove, LibraryFile, NewItem, NewItemFile};
use db::libraries::Library;
use scanner::{CoverSource, ScanReport};

pub mod cover;
mod plan;
mod work;

pub use cover::{CoverData, CoverError, FsCoverSink};
pub use scanner::ScanOptions;

use plan::{Entry, Outcome};

/// How long an item stays missing before it may be purged (ADR 0004).
pub const PURGE_AFTER_SECS: i64 = 30 * 24 * 60 * 60;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] db::Error),
    #[error("the scan task failed: {0}")]
    Scan(#[from] tokio::task::JoinError),
    /// The library folder cannot be read (not mounted, permissions). Nothing was changed: an
    /// unmounted library must not make every book missing.
    #[error("library folder {path} cannot be scanned: {message}")]
    RootUnavailable { path: String, message: String },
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
    /// New items that joined an existing work with the same ISBN or ASIN instead.
    pub attached_items: usize,
    pub new_items: usize,
    /// Files added, to new items and to existing ones (a new track in an audiobook folder).
    pub new_files: usize,
    /// Files found where and as they were.
    pub unchanged: usize,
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
            "{} new works ({} items joined a work, {} new items, {} new files), {} unchanged, \
             {} relocated, {} changed, {} missing ({} items), {} reappeared, {} need review, \
             {} skipped, {} not read, {} errors",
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
/// Fails with [`Error::RootUnavailable`], changing nothing, if the folder itself cannot be read.
/// The server passes `ScanOptions::default()`; tests that copy files and scan at once pass a
/// `min_file_age` of zero.
pub async fn scan_library(
    db: &Db,
    library: &Library,
    covers: &FsCoverSink,
    options: &ScanOptions,
) -> Result<IngestSummary> {
    let root = PathBuf::from(&library.root);
    let (scan_root, options) = (root.clone(), options.clone());
    let report =
        tokio::task::spawn_blocking(move || scanner::scan_with(&[scan_root], &options)).await?;
    if let Some((path, message)) = report.errors.iter().find(|(path, _)| *path == root) {
        return Err(Error::RootUnavailable {
            path: path.to_string_lossy().into_owned(),
            message: message.clone(),
        });
    }
    ingest(db, library, report, covers, unix_now()).await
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
/// Problems with single items (a database error, a cover that cannot be stored) go to
/// [`IngestSummary::errors`] and the rest carries on; an `Err` means the bookkeeping itself
/// failed.
pub async fn ingest(
    db: &Db,
    library: &Library,
    report: ScanReport,
    covers: &FsCoverSink,
    now: i64,
) -> Result<IngestSummary> {
    let root = Path::new(&library.root);
    let mut s = IngestSummary::default();

    // Paths relative to the library root of what the scan could not read or chose not to read.
    // The database rows under them stay as they are: they may well still be there.
    let mut unreadable = Vec::new();
    for (path, message) in report.errors {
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
    for p in &planned {
        let range = p.first..p.first + p.item.files.len();
        let result = apply_item(
            db,
            library,
            p,
            &entries[range.clone()],
            &classified.outcomes[range],
            &rows,
            covers,
            now,
            &mut s,
        )
        .await;
        if let Err(e) = result {
            s.error(p.rel_path.clone(), e.to_string());
        }
    }

    Ok(s)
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

/// One scanned item: bring its item up to date, or create it. `entries` and `outcomes` are the
/// ones of its files.
#[allow(clippy::too_many_arguments)]
async fn apply_item(
    db: &Db,
    library: &Library,
    p: &Planned,
    entries: &[Entry],
    outcomes: &[Outcome],
    rows: &[LibraryFile],
    covers: &FsCoverSink,
    now: i64,
    s: &mut IngestSummary,
) -> db::Result<()> {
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
        return create_item(db, library, p, entries, covers, now, s).await;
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
    Ok(())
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

/// A new item (all its files are new): attach it to the work with the same ISBN or ASIN, or make
/// a work for it.
async fn create_item(
    db: &Db,
    library: &Library,
    p: &Planned,
    entries: &[Entry],
    covers: &FsCoverSink,
    now: i64,
    s: &mut IngestSummary,
) -> db::Result<()> {
    let item = &p.item;
    let described = work::describe(item);
    let (isbn, asin) = (described.work.isbn.clone(), described.work.asin.clone());

    let existing = if isbn.is_some() || asin.is_some() {
        db::works::find_by_identifiers(db, isbn.as_deref(), asin.as_deref()).await?
    } else {
        None
    };
    let (work_id, created) = match existing {
        Some(found) => {
            db::works::fill_identifiers(db, found, isbn.as_deref(), asin.as_deref(), now).await?;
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

    let chapters: Vec<(String, f64)> = item
        .metadata
        .chapters
        .iter()
        .map(|c| (c.title.clone(), c.start.as_secs_f64()))
        .collect();
    db::items::insert_chapters(db, item_id, &chapters).await?;

    if let Some(cover) = &item.cover
        && (created || db::covers::get(db, work_id).await?.is_none())
        && let Err(message) = save_cover(db, covers, work_id, cover).await
    {
        s.error(p.rel_path.clone(), format!("cover not stored: {message}"));
    }
    Ok(())
}

async fn save_cover(
    db: &Db,
    covers: &FsCoverSink,
    work_id: i64,
    cover: &scanner::Cover,
) -> std::result::Result<(), String> {
    let (bytes, source) = match &cover.source {
        CoverSource::Bytes(bytes) => (bytes.clone(), "embedded"),
        CoverSource::Path(path) => (
            tokio::fs::read(path)
                .await
                .map_err(|e| format!("{}: {e}", path.display()))?,
            "companion",
        ),
    };
    let data = CoverData {
        mime: cover.mime.clone(),
        bytes,
    };
    covers
        .store(db, work_id, data, source)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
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
/// reused). Not scheduled by anything here: the caller decides when.
pub async fn purge_missing(db: &Db, older_than: i64) -> Result<PurgeSummary> {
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
