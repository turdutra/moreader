//! The hook between the API and the scanner, and what the API knows about running scans.
//!
//! `POST /api/v1/libraries/{id}/scan` does not scan anything itself: it hands the library id to a
//! [`ScanTrigger`] and answers 202. The binary decides what the trigger is: a
//! [`ChannelScanTrigger`] whose receiver feeds the scanner task (`moreader/src/scanning.rs`);
//! without one, [`AppState`](crate::AppState) uses [`LoggingScanTrigger`], which only logs.
//!
//! The [`ScanBoard`] is the shared, in-memory record of each library's scan: queued, running,
//! when it last ran and what it found. The trigger writes "queued" to it (and merges duplicate
//! requests), the scanner task writes the rest, and `GET /api/v1/libraries/{id}/scan` reads it.
//! It is lost when the server restarts, which is fine: the server scans every library at startup.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use tokio::sync::mpsc;
use utoipa::ToSchema;

/// Receives the request to scan one library. Must return quickly and never block: the work
/// happens elsewhere (a background task).
pub trait ScanTrigger: Send + Sync + 'static {
    /// A scan of the library `library_id` was requested (by an admin, the rescan timer or the
    /// startup). Requests for a library that is already queued or being scanned may be merged by
    /// the implementation.
    fn request_scan(&self, library_id: i64);

    /// Like [`Self::request_scan`], but the scan reads every file again, also the unchanged
    /// ones (ADR 0016). A trigger that cannot say so asks for an ordinary scan.
    fn request_full_scan(&self, library_id: i64) {
        self.request_scan(library_id);
    }
}

/// The placeholder used until a scanner exists: logs the request and does nothing else.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoggingScanTrigger;

impl ScanTrigger for LoggingScanTrigger {
    fn request_scan(&self, library_id: i64) {
        tracing::info!(library_id, "scan requested (no scanner is connected)");
    }
}

/// Where a library's scan stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ScanState {
    /// No scan is waiting or running.
    Idle,
    /// A scan was requested and waits for its turn (scans run one at a time).
    Queued,
    Running,
}

/// What a finished scan found. Counts of files unless it says items.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct ScanCounts {
    /// Works created for new items.
    pub new_works: u64,
    /// New items that joined an existing work (same ISBN or ASIN, or title and author).
    pub attached_items: u64,
    pub new_items: u64,
    pub new_files: u64,
    /// Files found where and as they were.
    pub unchanged: u64,
    /// Files found under a new path (moved or renamed).
    pub relocated: u64,
    /// Files edited in place.
    pub changed: u64,
    /// Files that were not found and are now marked missing.
    pub missing: u64,
    /// Items whose files are all missing now.
    pub items_missing: u64,
    /// Files that were missing and are back.
    pub reappeared: u64,
    /// Items the scanner could not decide about (they will go to the Inbox).
    pub needs_review: u64,
    /// Scanned items left out (outside the library folder, or without files).
    pub skipped: u64,
    /// Files and folders deliberately not read this time (still being copied, symlinked folder,
    /// nested too deep). What was stored under them is left alone.
    pub not_read: u64,
    /// Problems with single files or folders; the scan carried on. Details are in the log.
    pub errors: u64,
}

/// Why a file is set aside (ADR 0017).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuarantineReason {
    /// The server died while reading it.
    CrashedScanner,
    /// Its parser did not finish in time.
    TimedOut,
}

/// A file that scans skip until an admin asks for another try.
#[derive(Debug, Serialize, ToSchema)]
pub struct QuarantinedFile {
    pub id: i64,
    pub library_id: i64,
    pub library: String,
    /// The file (or folder of images), relative to the library folder.
    pub path: String,
    pub reason: QuarantineReason,
    /// The reason in words, for the Inbox.
    pub message: String,
    /// Unix seconds.
    pub since: i64,
}

impl From<db::quarantine::Quarantined> for QuarantinedFile {
    fn from(q: db::quarantine::Quarantined) -> Self {
        let (reason, message) = match q.reason {
            db::quarantine::Reason::Crashed => {
                (QuarantineReason::CrashedScanner, "crashed the scanner")
            }
            db::quarantine::Reason::TimedOut => {
                (QuarantineReason::TimedOut, "took too long to read")
            }
        };
        Self {
            id: q.id,
            library_id: q.library_id,
            library: q.library_name,
            path: String::from_utf8_lossy(&q.path).into_owned(),
            reason,
            message: message.into(),
            since: q.created_at,
        }
    }
}

/// The scan status of one library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ScanStatus {
    pub state: ScanState,
    /// Unix seconds when the latest scan started (it may still be running).
    pub last_started: Option<i64>,
    /// Unix seconds when the latest scan ended, successfully or not. `null` until one has.
    pub last_finished: Option<i64>,
    /// What the latest scan that succeeded found. Kept when a later scan fails.
    pub last_summary: Option<ScanCounts>,
    /// Why the latest scan failed (for example the folder is not mounted). `null` when it
    /// succeeded, or when none has finished.
    pub last_error: Option<String>,
}

impl ScanStatus {
    const IDLE: Self = Self {
        state: ScanState::Idle,
        last_started: None,
        last_finished: None,
        last_summary: None,
        last_error: None,
    };
}

#[derive(Debug, Clone)]
struct Entry {
    status: ScanStatus,
    /// A scan was requested while this one ran: run once more when it ends.
    rerun: bool,
    /// The next scan that starts reads every file.
    full: bool,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            status: ScanStatus::IDLE,
            rerun: false,
            full: false,
        }
    }
}

/// The shared record of every library's scan. Cheap to share (`Arc`); the lock is held only for
/// a few field updates.
#[derive(Debug, Default)]
pub struct ScanBoard {
    libraries: Mutex<HashMap<i64, Entry>>,
}

impl ScanBoard {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<i64, Entry>> {
        // The updates are single assignments: a panic elsewhere cannot leave them half done.
        self.libraries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The status of a library (idle, never scanned, if the board has not seen it).
    pub fn status(&self, library_id: i64) -> ScanStatus {
        self.lock()
            .get(&library_id)
            .map_or(ScanStatus::IDLE, |e| e.status.clone())
    }

    /// Record a request to scan. Returns true if the caller must put the library on the scanner's
    /// queue; false if the request was merged: the library is already queued (it will be scanned
    /// anyway), or it is running (it is scanned once more when it ends, see [`Self::finish`], so
    /// that what changed after the scan began is not missed).
    pub fn request(&self, library_id: i64) -> bool {
        let mut libraries = self.lock();
        let entry = libraries.entry(library_id).or_default();
        match entry.status.state {
            ScanState::Idle => {
                entry.status.state = ScanState::Queued;
                true
            }
            ScanState::Queued => false,
            ScanState::Running => {
                entry.rerun = true;
                false
            }
        }
    }

    /// The next scan of the library to start reads every file (call before [`Self::request`]).
    pub fn want_full(&self, library_id: i64) {
        self.lock().entry(library_id).or_default().full = true;
    }

    /// Undo [`Self::request`] when the library could not be queued.
    pub fn cancel(&self, library_id: i64) {
        if let Some(entry) = self.lock().get_mut(&library_id)
            && entry.status.state == ScanState::Queued
        {
            entry.status.state = ScanState::Idle;
        }
    }

    /// The scanner starts on the library at `now` (unix seconds). True when this scan was asked
    /// to read every file.
    pub fn start(&self, library_id: i64, now: i64) -> bool {
        let mut libraries = self.lock();
        let entry = libraries.entry(library_id).or_default();
        entry.status.state = ScanState::Running;
        entry.status.last_started = Some(now);
        entry.rerun = false;
        std::mem::take(&mut entry.full)
    }

    /// The scan ended at `now`, with the counts or the reason it failed. Returns true if another
    /// scan was requested while it ran: the library is idle again and the caller should request
    /// one more (through the trigger, so it is queued like any other).
    pub fn finish(&self, library_id: i64, now: i64, outcome: Result<ScanCounts, String>) -> bool {
        let mut libraries = self.lock();
        let Some(entry) = libraries.get_mut(&library_id) else {
            return false;
        };
        entry.status.state = ScanState::Idle;
        entry.status.last_finished = Some(now);
        match outcome {
            Ok(counts) => {
                entry.status.last_summary = Some(counts);
                entry.status.last_error = None;
            }
            Err(message) => entry.status.last_error = Some(message),
        }
        std::mem::take(&mut entry.rerun)
    }

    /// Drop what is known about a library (it was deleted).
    pub fn forget(&self, library_id: i64) {
        self.lock().remove(&library_id);
    }
}

/// Sends the library ids over an unbounded channel to whoever runs the scans, and records them as
/// queued on the [`ScanBoard`]. A library that is already queued is not sent twice.
#[derive(Debug, Clone)]
pub struct ChannelScanTrigger {
    sender: mpsc::UnboundedSender<i64>,
    board: Arc<ScanBoard>,
}

impl ChannelScanTrigger {
    /// The trigger and the receiving end for the scanner task. `board` is the one the API reads
    /// ([`AppState::with_scan_board`](crate::AppState::with_scan_board)).
    pub fn new(board: Arc<ScanBoard>) -> (Self, mpsc::UnboundedReceiver<i64>) {
        let (sender, rx) = mpsc::unbounded_channel();
        (Self { sender, board }, rx)
    }
}

impl ScanTrigger for ChannelScanTrigger {
    fn request_scan(&self, library_id: i64) {
        if !self.board.request(library_id) {
            tracing::debug!(library_id, "scan requested: already queued or running");
            return;
        }
        if self.sender.send(library_id).is_err() {
            self.board.cancel(library_id);
            tracing::warn!(library_id, "scan requested but the scanner has stopped");
        }
    }

    fn request_full_scan(&self, library_id: i64) {
        self.board.want_full(library_id);
        self.request_scan(library_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger() -> (
        ChannelScanTrigger,
        mpsc::UnboundedReceiver<i64>,
        Arc<ScanBoard>,
    ) {
        let board = Arc::new(ScanBoard::new());
        let (trigger, rx) = ChannelScanTrigger::new(board.clone());
        (trigger, rx, board)
    }

    #[test]
    fn channel_trigger_delivers_library_ids_in_order() {
        let (trigger, mut rx, _) = trigger();
        trigger.request_scan(3);
        trigger.request_scan(1);
        assert_eq!(rx.try_recv(), Ok(3));
        assert_eq!(rx.try_recv(), Ok(1));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_stopped_scanner_does_not_break_the_request() {
        let (trigger, rx, board) = trigger();
        drop(rx);
        trigger.request_scan(1); // logs a warning, does not panic
        assert_eq!(
            board.status(1).state,
            ScanState::Idle,
            "not left queued forever"
        );
    }

    #[test]
    fn a_library_that_is_queued_is_not_queued_twice() {
        let (trigger, mut rx, board) = trigger();
        trigger.request_scan(1);
        trigger.request_scan(1);
        trigger.request_scan(2);
        trigger.request_scan(1);
        assert_eq!(rx.try_recv(), Ok(1));
        assert_eq!(rx.try_recv(), Ok(2));
        assert!(rx.try_recv().is_err());
        assert_eq!(board.status(1).state, ScanState::Queued);
    }

    #[test]
    fn a_request_during_a_scan_means_one_more_scan_after_it() {
        let (trigger, mut rx, board) = trigger();
        trigger.request_scan(1);
        assert_eq!(rx.try_recv(), Ok(1));
        board.start(1, 100);
        assert_eq!(board.status(1).state, ScanState::Running);
        trigger.request_scan(1);
        trigger.request_scan(1);
        assert!(rx.try_recv().is_err(), "not queued while it runs");

        let counts = ScanCounts {
            new_items: 2,
            ..Default::default()
        };
        assert!(board.finish(1, 130, Ok(counts)), "a rerun was asked for");
        let status = board.status(1);
        assert_eq!(status.state, ScanState::Idle);
        assert_eq!(
            (
                status.last_started,
                status.last_finished,
                status.last_summary
            ),
            (Some(100), Some(130), Some(counts))
        );
        // The caller asks again; it is the one extra scan, and only one.
        trigger.request_scan(1);
        assert_eq!(rx.try_recv(), Ok(1));
        board.start(1, 140);
        assert!(!board.finish(1, 150, Ok(counts)));
    }

    #[test]
    fn a_full_scan_is_asked_of_the_scan_that_starts_next() {
        let (trigger, mut rx, board) = trigger();
        trigger.request_scan(1);
        // Asked while one is queued: that one becomes a full scan.
        trigger.request_full_scan(1);
        assert_eq!(rx.try_recv(), Ok(1));
        assert!(board.start(1, 100));
        // Asked while it runs: the rerun is the full one.
        trigger.request_full_scan(1);
        assert!(board.finish(1, 101, Ok(ScanCounts::default())));
        trigger.request_scan(1);
        assert!(board.start(1, 102));
        assert!(!board.finish(1, 103, Ok(ScanCounts::default())));
        trigger.request_scan(1);
        assert!(!board.start(1, 104), "only once");
    }

    #[test]
    fn a_failed_scan_keeps_the_last_good_summary() {
        let board = ScanBoard::new();
        assert_eq!(board.status(9), ScanStatus::IDLE);
        let counts = ScanCounts {
            unchanged: 7,
            ..Default::default()
        };
        assert!(board.request(9));
        board.start(9, 10);
        board.finish(9, 11, Ok(counts));
        assert!(board.request(9));
        board.start(9, 20);
        board.finish(9, 21, Err("library folder /x cannot be scanned".into()));
        let status = board.status(9);
        assert_eq!(status.last_summary, Some(counts));
        assert_eq!(
            status.last_error.as_deref(),
            Some("library folder /x cannot be scanned")
        );
        assert_eq!(status.last_finished, Some(21));
        // The next success clears the error.
        board.start(9, 30);
        board.finish(9, 31, Ok(counts));
        assert_eq!(board.status(9).last_error, None);

        board.forget(9);
        assert_eq!(board.status(9), ScanStatus::IDLE);
    }
}
