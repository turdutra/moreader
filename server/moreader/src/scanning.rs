//! Scanning, as the server runs it: one worker task that scans a library at a time, the startup
//! scan, the periodic rescan, and the daily purge of items that have been missing for long.
//!
//! The API only asks (`api::ScanTrigger`); [`api::ChannelScanTrigger`] queues the library id
//! (merging duplicates, see `api::ScanBoard`) and the worker takes ids from the queue one by one,
//! so two scans never run at once. A scan that fails, even one that panics, is recorded on the
//! board and logged; the worker carries on with the next.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use api::{ChannelScanTrigger, ScanBoard, ScanCounts, ScanTrigger};
use db::Db;
use ingest::{FsCoverSink, IngestSummary, ScanOptions};
use tokio::sync::{Mutex, OwnedMutexGuard, mpsc};
use tokio::task::JoinHandle;

use crate::config_dir::CleanUpClock;

/// `MOREADER_RESCAN_MINUTES` when it is not set: every 6 hours.
pub const DEFAULT_RESCAN_MINUTES: u64 = 360;
/// How often missing items are purged.
const PURGE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// The first purge waits this long, so the startup scans come first.
const FIRST_PURGE_AFTER: Duration = Duration::from_secs(10 * 60);

/// The rescan interval from `MOREADER_RESCAN_MINUTES`: unset or empty is the default (6 hours),
/// `0` turns the periodic rescan off, anything else must be a whole number of minutes.
pub fn parse_rescan_minutes(value: Option<&str>) -> Result<Option<Duration>, String> {
    let minutes = match value.map(str::trim).filter(|v| !v.is_empty()) {
        None => DEFAULT_RESCAN_MINUTES,
        Some(text) => text
            .parse::<u64>()
            .map_err(|_| format!("{text:?} is not a number of minutes (0 turns rescans off)"))?,
    };
    Ok((minutes > 0).then(|| Duration::from_secs(minutes.saturating_mul(60))))
}

pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The counts the API reports for a finished scan.
fn counts(s: &IngestSummary) -> ScanCounts {
    ScanCounts {
        new_works: count(s.new_works),
        attached_items: count(s.attached_items),
        new_items: count(s.new_items),
        new_files: count(s.new_files),
        unchanged: count(s.unchanged),
        relocated: count(s.relocated),
        changed: count(s.changed),
        missing: count(s.missing),
        items_missing: count(s.items_missing),
        reappeared: count(s.reappeared),
        needs_review: count(s.needs_review),
        skipped: count(s.skipped),
        not_read: count(s.not_read),
        errors: count(s.errors.len()),
    }
}

/// The most problems with single files that one scan writes to the log.
const LOGGED_PROBLEMS: usize = 20;
/// So many books gone at once are more likely a folder that is not there than so many deletions.
const MANY_MISSING: usize = 20;

/// Say what a scan could not do, so that the counts in the log have names.
fn report_problems(library: &str, summary: &IngestSummary) {
    for error in summary.errors.iter().take(LOGGED_PROBLEMS) {
        tracing::info!(library, path = ?error.path, "scan problem: {}", error.message);
    }
    if let Some(more) = summary.errors.len().checked_sub(LOGGED_PROBLEMS)
        && more > 0
    {
        tracing::info!(library, more, "more scan problems are not shown");
    }
    if summary.items_missing >= MANY_MISSING {
        tracing::warn!(
            library,
            books = summary.items_missing,
            "many books are not in the library folder any more. Is a folder in it not mounted? They \
             are forgotten in 30 days if they do not come back"
        );
    }
}

/// A scan that left files alone because they were just written is repeated after this long (the
/// scanner waits a minute), so a book that was copied in appears without the next regular scan. So is
/// one that could not store what it found (a database in use, a full disk).
pub const UNFINISHED_AFTER: Duration = Duration::from_secs(65);
/// How often in a row, at most: a file that is written for hours is left to the regular scan.
const UNFINISHED_TRIES: u32 = 30;

/// Runs the scans that the queue asks for.
pub struct ScanWorker {
    pub db: Db,
    pub covers: FsCoverSink,
    pub board: Arc<ScanBoard>,
    /// Used to ask for one more scan of a library that was requested again while it ran.
    pub trigger: ChannelScanTrigger,
    pub options: ScanOptions,
    /// Held while a scan or a purge runs: they never overlap.
    pub busy: Arc<Mutex<()>>,
    /// Pulled after every scan that succeeds, so the metadata matcher looks at the new works.
    /// The matcher runs in its own task: a scan never waits for it.
    pub after_scan: Option<matcher::job::MatchTrigger>,
    /// `Some`: scan again after this long when files were still being written, or not stored.
    pub unfinished_after: Option<Duration>,
}

impl ScanWorker {
    /// Start the worker. It ends when every sender of `queue` is gone.
    pub fn spawn(self, mut queue: mpsc::UnboundedReceiver<i64>) -> JoinHandle<()> {
        tokio::spawn(async move {
            // Libraries waiting to be scanned again, and how often they were already.
            let mut again: HashMap<i64, (Option<Instant>, u32)> = HashMap::new();
            loop {
                let next = again.values().filter_map(|(at, _)| *at).min();
                let library_id = tokio::select! {
                    asked = queue.recv() => match asked {
                        Some(id) => id,
                        None => break,
                    },
                    () = sleep_until(next) => {
                        let now = Instant::now();
                        for (id, (at, _)) in &mut again {
                            if at.is_some_and(|at| at <= now) {
                                *at = None;
                                self.trigger.request_scan(*id);
                            }
                        }
                        continue;
                    }
                };
                let _busy = self.busy.lock().await;
                let unfinished = self.scan(library_id).await;
                let Some(after) = self.unfinished_after.filter(|_| unfinished) else {
                    again.remove(&library_id);
                    continue;
                };
                let entry = again.entry(library_id).or_default();
                if entry.1 < UNFINISHED_TRIES {
                    *entry = (Some(Instant::now() + after), entry.1 + 1);
                }
            }
        })
    }

    /// Scan one library and record how it went. Never fails. True when it left files alone that
    /// were still being written, or could not store what it found.
    async fn scan(&self, library_id: i64) -> bool {
        let library = match db::libraries::get(&self.db, library_id).await {
            Ok(Some(library)) => library,
            Ok(None) => {
                tracing::info!(library_id, "scan skipped: the library was deleted");
                self.board.forget(library_id);
                return false;
            }
            Err(e) => {
                tracing::error!(library_id, error = %e, "scan failed: cannot read the library");
                self.board.start(library_id, unix_now());
                self.finish(library_id, Err(e.to_string()));
                return false;
            }
        };
        let full = self.board.start(library_id, unix_now());
        tracing::info!(library = %library.name, root = %library.root, full, "scan started");
        let started = Instant::now();

        // In its own task: a panic is a failed scan, not the end of the scanner.
        let job = {
            let (db, covers, mut options, library) = (
                self.db.clone(),
                self.covers.clone(),
                self.options.clone(),
                library.clone(),
            );
            options.full = full;
            tokio::spawn(
                async move { ingest::scan_library(&db, &library, &covers, &options).await },
            )
        };
        let mut unfinished = false;
        let outcome = match job.await {
            Ok(Ok(summary)) => {
                unfinished = summary.still_writing > 0 || summary.not_stored > 0;
                tracing::info!(
                    library = %library.name,
                    seconds = started.elapsed().as_secs_f32(),
                    "scan finished: {summary}"
                );
                report_problems(&library.name, &summary);
                Ok(counts(&summary))
            }
            Ok(Err(e)) => {
                unfinished = e.is_passing();
                tracing::warn!(library = %library.name, error = %e, "scan failed");
                Err(e.to_string())
            }
            Err(e) => {
                tracing::error!(library = %library.name, error = %e, "scan task failed");
                Err(format!("the scan task failed: {e}"))
            }
        };
        // Books that arrived may be ones somebody had imported (ADR 0039).
        if outcome.is_ok() {
            match db::imports::join_arrived(&self.db, unix_now()).await {
                Ok(0) => {}
                Ok(books) => tracing::info!(books, "imported books joined with the library's"),
                Err(e) => tracing::warn!(error = %e, "cannot join imported books"),
            }
        }
        let scanned = outcome.is_ok();
        self.finish(library_id, outcome);
        if scanned {
            // The checksums of the comics' first and last pages (ADR 0039 slice 13), beside
            // whatever is scanned next: only directories are read.
            let db = self.db.clone();
            tokio::spawn(async move {
                if let Err(e) = api::fill_page_marks(&db).await {
                    tracing::warn!(error = %e, "cannot note the pages of the comics");
                }
            });
        }
        unfinished
    }

    fn finish(&self, library_id: i64, outcome: Result<ScanCounts, String>) {
        if outcome.is_ok()
            && let Some(trigger) = &self.after_scan
        {
            trigger.trigger();
        }
        if self.board.finish(library_id, unix_now(), outcome) {
            // Asked for again while it ran: once more, queued like any other request.
            self.trigger.request_scan(library_id);
        }
    }
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

/// Ask for a scan of every library; with `full`, one that reads every file again.
pub async fn request_all(db: &Db, trigger: &dyn ScanTrigger, full: bool) {
    match db::libraries::list(db).await {
        Ok(libraries) => {
            for library in libraries {
                if full {
                    trigger.request_full_scan(library.id);
                } else {
                    trigger.request_scan(library.id);
                }
            }
        }
        Err(e) => tracing::error!(error = %e, "cannot list the libraries to scan"),
    }
}

/// Scan every library now (the startup scan), then every `rescan` if it is set. Scans read only
/// new and changed files, except the startup one when `full_at_start` is set.
pub fn spawn_schedule(
    db: Db,
    trigger: Arc<dyn ScanTrigger>,
    rescan: Option<Duration>,
    full_at_start: bool,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        request_all(&db, &*trigger, full_at_start).await;
        let Some(period) = rescan else { return };
        let mut ticker = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            request_all(&db, &*trigger, false).await;
        }
    })
}

/// Delete for good what has been in the trash for more than 30 days (ADR 0030), and purge the items
/// missing for more than 30 days, waiting for a scan in progress to end. Logs and
/// swallows a failure. The caller has asked whether `now` can be trusted
/// ([`CleanUpClock::may_delete`]).
pub async fn purge_once(db: &Db, busy: &Mutex<()>, now: i64) {
    let _busy = busy.lock().await;
    match ingest::trash::clean_up(db, now).await {
        Ok(0) => {}
        Ok(entries) => tracing::info!(entries, "deleted what was in the trash for 30 days"),
        Err(e) => tracing::warn!(error = %e, "cannot empty the trash"),
    }
    if let Err(e) = ingest::purge_missing(db, ingest::purge_cutoff(now)).await {
        tracing::warn!(error = %e, "cannot purge the items that have been missing for long");
    }
}

/// Merge the works that are one book (`db::link`), once, after the upgrade that brought linking
/// by title. `busy` is held from before the first scan starts, so the two do not overlap. A
/// failure is logged and tried again at the next start.
pub fn spawn_link_pass(db: Db, config_dir: PathBuf, busy: OwnedMutexGuard<()>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let _busy = busy;
        match db::link::run_pending_pass(&db, &config_dir, unix_now()).await {
            Ok(Some(report)) => tracing::info!(
                merged = report.merged,
                kept_apart = report.kept_apart,
                "linked the formats of books by title and author"
            ),
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "cannot link the formats of books by title"),
        }
    })
}

/// Purge once a day (the first time a few minutes after the start).
pub fn spawn_purge(db: Db, busy: Arc<Mutex<()>>, clock: CleanUpClock) -> JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(FIRST_PURGE_AFTER).await;
        loop {
            let now = unix_now();
            if clock.may_delete(now) {
                purge_once(&db, &busy, now).await;
            }
            tokio::time::sleep(PURGE_EVERY).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use api::{ScanState, ScanStatus};

    use super::*;

    #[test]
    fn the_rescan_interval_comes_from_the_environment() {
        let minutes = |m: u64| Ok(Some(Duration::from_secs(m * 60)));
        assert_eq!(parse_rescan_minutes(None), minutes(360));
        assert_eq!(parse_rescan_minutes(Some("")), minutes(360));
        assert_eq!(parse_rescan_minutes(Some(" 15 ")), minutes(15));
        assert_eq!(parse_rescan_minutes(Some("0")), Ok(None));
        assert!(parse_rescan_minutes(Some("often")).is_err());
        assert!(parse_rescan_minutes(Some("-5")).is_err());
        assert!(parse_rescan_minutes(Some("1.5")).is_err());
    }

    fn fixtures_library() -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/library");
        assert!(
            dir.is_dir(),
            "fixtures/library/ is missing: run `just fixtures` first"
        );
        dir.canonicalize().unwrap()
    }

    struct Rig {
        db: Db,
        board: Arc<ScanBoard>,
        trigger: ChannelScanTrigger,
        config: tempfile::TempDir,
        busy: Arc<Mutex<()>>,
    }

    impl Rig {
        async fn new() -> (Self, ScanWorker, mpsc::UnboundedReceiver<i64>) {
            let db = Db::open_in_memory().await.unwrap();
            let board = Arc::new(ScanBoard::new());
            let (trigger, queue) = ChannelScanTrigger::new(board.clone());
            let config = tempfile::tempdir().unwrap();
            let busy = Arc::new(Mutex::new(()));
            let worker = ScanWorker {
                db: db.clone(),
                covers: FsCoverSink::new(config.path()),
                board: board.clone(),
                trigger: trigger.clone(),
                // The fixtures may have just been downloaded.
                options: ScanOptions {
                    min_file_age: Duration::ZERO,
                    ..ScanOptions::default()
                },
                busy: busy.clone(),
                after_scan: None,
                unfinished_after: None,
            };
            let rig = Self {
                db,
                board,
                trigger,
                config,
                busy,
            };
            (rig, worker, queue)
        }

        /// Wait until the library is idle and has finished a scan.
        async fn finished(&self, library_id: i64) -> ScanStatus {
            for _ in 0..400 {
                let status = self.board.status(library_id);
                if status.state == ScanState::Idle && status.last_finished.is_some() {
                    return status;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!(
                "the scan did not finish: {:?}",
                self.board.status(library_id)
            );
        }
    }

    #[tokio::test]
    async fn a_requested_scan_runs_once_and_fills_the_database() {
        let (rig, worker, queue) = Rig::new().await;
        let root = fixtures_library();
        let id = db::libraries::create(&rig.db, "Fixtures", root.to_str().unwrap(), None)
            .await
            .unwrap()
            .id;

        // Requests that arrive before the worker is looking are merged into one.
        rig.trigger.request_scan(id);
        rig.trigger.request_scan(id);
        assert_eq!(rig.board.status(id).state, ScanState::Queued);
        let handle = worker.spawn(queue);

        let status = rig.finished(id).await;
        assert_eq!(status.last_error, None);
        let summary = status.last_summary.unwrap();
        assert_eq!(
            (summary.new_works, summary.new_items, summary.new_files),
            (5, 5, 6)
        );
        assert_eq!(db::works::count(&rig.db).await.unwrap(), 5);
        assert!(
            rig.config.path().join("covers").is_dir(),
            "covers were stored"
        );

        // The worker is still there, and the first request was the only scan: the next finds
        // everything unchanged.
        rig.trigger.request_scan(id);
        let second = rig.finished(id).await;
        let summary = second.last_summary.unwrap();
        assert_eq!((summary.unchanged, summary.new_works), (6, 0));
        handle.abort();
    }

    #[tokio::test]
    async fn a_failing_scan_is_recorded_and_the_worker_carries_on() {
        let (rig, worker, queue) = Rig::new().await;
        let gone = db::libraries::create(&rig.db, "Gone", "/definitely/not/mounted", None)
            .await
            .unwrap()
            .id;
        let good = db::libraries::create(
            &rig.db,
            "Fixtures",
            fixtures_library().to_str().unwrap(),
            None,
        )
        .await
        .unwrap()
        .id;
        rig.trigger.request_scan(gone);
        rig.trigger.request_scan(9999); // deleted in the meantime
        rig.trigger.request_scan(good);
        let handle = worker.spawn(queue);

        let status = rig.finished(gone).await;
        assert!(
            status
                .last_error
                .as_deref()
                .is_some_and(|e| e.contains("cannot be scanned")),
            "{status:?}"
        );
        assert_eq!(status.last_summary, None);
        let ok = rig.finished(good).await;
        assert_eq!(ok.last_summary.unwrap().new_works, 5);
        assert_eq!(
            rig.board.status(9999).state,
            ScanState::Idle,
            "nothing is left queued for a library that does not exist"
        );
        assert!(!handle.is_finished());
        handle.abort();
    }

    /// A book somebody had imported is joined with the library's after a scan (ADR 0039).
    #[tokio::test]
    async fn a_scan_joins_imported_books_with_those_that_arrived() {
        let (rig, worker, queue) = Rig::new().await;
        let user = db::users::create(&rig.db, "u", "h", db::UserRole::User)
            .await
            .unwrap();
        let access = db::access::for_user(&rig.db, &user).await.unwrap();
        let file = b"Title,Author,Book Id,Exclusive Shelf,Date Read\nDune,Frank Herbert,1,read,2024/01/02\n";
        let (source, rows) = domain::import::parse(file).unwrap();
        let books: Vec<_> = rows
            .into_iter()
            .filter_map(|row| match row {
                domain::import::Row::Book(book) => Some(*book),
                domain::import::Row::Unreadable { .. } => None,
            })
            .collect();
        db::imports::run(&rig.db, &access, source, &books, Default::default(), 1)
            .await
            .unwrap();
        // The book arrives, and a scan ends.
        let folder = tempfile::tempdir().unwrap();
        let library = db::libraries::create(&rig.db, "L", folder.path().to_str().unwrap(), None)
            .await
            .unwrap();
        let work = db::works::insert(
            &rig.db,
            &db::works::NewWork {
                title: "Dune".into(),
                authors: vec![db::works::NewContributor::new(
                    "Frank Herbert",
                    db::ContributorRole::Author,
                )],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        db::items::insert(
            &rig.db,
            &db::items::NewItem {
                library_id: library.id,
                work_id: work,
                kind: db::ItemKind::Epub,
                root_path: "dune.epub".into(),
                duration_s: None,
                pages: None,
                files: Vec::new(),
            },
        )
        .await
        .unwrap();
        rig.trigger.request_scan(library.id);
        let handle = worker.spawn(queue);
        assert_eq!(rig.finished(library.id).await.last_error, None);
        let reads = db::reads::for_work(&rig.db, user.id, work).await.unwrap();
        assert_eq!(reads.len(), 1);
        handle.abort();
    }

    #[tokio::test]
    async fn the_startup_scan_requests_every_library() {
        let (rig, worker, queue) = Rig::new().await;
        let mut ids = Vec::new();
        for (name, root) in [("A", "/a"), ("B", "/b")] {
            ids.push(
                db::libraries::create(&rig.db, name, root, None)
                    .await
                    .unwrap()
                    .id,
            );
        }
        let handle = spawn_schedule(rig.db.clone(), Arc::new(rig.trigger.clone()), None, false);
        handle.await.unwrap(); // with no interval it ends after the first round
        for id in &ids {
            assert_eq!(rig.board.status(*id).state, ScanState::Queued);
        }
        let worker = worker.spawn(queue);
        for id in ids {
            assert!(
                rig.finished(id).await.last_error.is_some(),
                "folders do not exist"
            );
        }
        worker.abort();
    }

    #[tokio::test]
    async fn purge_removes_items_missing_for_more_than_thirty_days_and_waits_for_a_scan() {
        let (rig, _worker, _queue) = Rig::new().await;
        let library = db::libraries::create(&rig.db, "L", "/l", None)
            .await
            .unwrap();
        let work = db::works::insert(
            &rig.db,
            &db::works::NewWork {
                title: "Gone".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let item = db::items::insert(
            &rig.db,
            &db::items::NewItem {
                library_id: library.id,
                work_id: work,
                kind: db::ItemKind::Epub,
                root_path: "a.epub".into(),
                duration_s: None,
                pages: None,
                files: vec![db::items::NewItemFile {
                    path: "a.epub".into(),
                    fingerprint: "fp".into(),
                    size: 1,
                    track_no: None,
                    duration_s: None,
                }],
            },
        )
        .await
        .unwrap();
        let now = 100 * 24 * 3600;
        db::items::mark_item_missing(&rig.db, item, now - 29 * 24 * 3600)
            .await
            .unwrap();
        purge_once(&rig.db, &rig.busy, now).await;
        assert!(
            db::items::get(&rig.db, item).await.unwrap().is_some(),
            "29 days is not enough"
        );

        // A scan holds the lock: the purge waits for it.
        let guard = rig.busy.lock().await;
        let (db2, busy2) = (rig.db.clone(), rig.busy.clone());
        let purge =
            tokio::spawn(async move { purge_once(&db2, &busy2, now + 2 * 24 * 3600).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!purge.is_finished(), "waits while a scan runs");
        drop(guard);
        purge.await.unwrap();
        assert!(db::items::get(&rig.db, item).await.unwrap().is_none());
        assert!(db::works::get(&rig.db, work).await.unwrap().is_none());
    }

    /// A book is not put off to the next regular scan because the disk was full for a minute.
    #[tokio::test]
    async fn a_scan_that_cannot_store_what_it_found_is_repeated() {
        let (rig, mut worker, queue) = Rig::new().await;
        worker.unfinished_after = Some(Duration::from_millis(200));
        let root = fixtures_library();
        let library = db::libraries::create(&rig.db, "F", root.to_str().unwrap(), None)
            .await
            .unwrap();
        let writes = async |pragma: &'static str| {
            sqlx::query(pragma).execute(rig.db.pool()).await.unwrap();
        };
        writes("PRAGMA query_only = 1").await;
        let job = worker.spawn(queue);
        rig.trigger.request_scan(library.id);
        rig.finished(library.id).await;
        writes("PRAGMA query_only = 0").await;
        let found = async {
            while db::works::count(&rig.db).await.unwrap() < 5 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(15), found)
            .await
            .expect("the books are stored without another request");
        job.abort();
    }

    #[tokio::test]
    async fn a_file_that_was_still_being_written_is_scanned_again_by_itself() {
        let (rig, mut worker, queue) = Rig::new().await;
        worker.options.min_file_age = Duration::from_millis(1500);
        worker.unfinished_after = Some(Duration::from_millis(300));
        let books = tempfile::tempdir().unwrap();
        std::fs::copy(
            fixtures_library().join("Mary Shelley/Frankenstein.epub"),
            books.path().join("new.epub"),
        )
        .unwrap();
        // A copy keeps the time of its source on some file systems: make it a fresh file.
        std::fs::File::options()
            .write(true)
            .open(books.path().join("new.epub"))
            .unwrap()
            .set_modified(SystemTime::now())
            .unwrap();
        let library = db::libraries::create(&rig.db, "New", books.path().to_str().unwrap(), None)
            .await
            .unwrap();
        let job = worker.spawn(queue);
        rig.trigger.request_scan(library.id);
        let found = async {
            while db::items::library_files(&rig.db, library.id)
                .await
                .unwrap()
                .is_empty()
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), found)
            .await
            .expect("the book is found without another request");
        job.abort();
    }
}
