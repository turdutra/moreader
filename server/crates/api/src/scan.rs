//! The hook between the API and the scanner.
//!
//! `POST /api/v1/libraries/{id}/scan` does not scan anything itself: it hands the library id to a
//! [`ScanTrigger`] and answers 202. The binary decides what the trigger is. **The scanner is not
//! connected yet**: until it is, [`AppState`](crate::AppState) uses [`LoggingScanTrigger`], which
//! only logs. To connect it, create a [`ChannelScanTrigger`], give the receiver to the scanner
//! task, and pass the trigger to `AppState::with_scan_trigger`.

use tokio::sync::mpsc;

/// Receives the request to scan one library. Must return quickly and never block: the work
/// happens elsewhere (a background task).
pub trait ScanTrigger: Send + Sync + 'static {
    /// A scan of the library `library_id` was requested by an admin. Requests for a library that
    /// is already being scanned may be merged by the implementation.
    fn request_scan(&self, library_id: i64);
}

/// The placeholder used until a scanner exists: logs the request and does nothing else.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoggingScanTrigger;

impl ScanTrigger for LoggingScanTrigger {
    fn request_scan(&self, library_id: i64) {
        tracing::info!(library_id, "scan requested (no scanner is connected yet)");
    }
}

/// Sends the library ids over an unbounded channel to whoever runs the scans.
#[derive(Debug, Clone)]
pub struct ChannelScanTrigger(mpsc::UnboundedSender<i64>);

impl ChannelScanTrigger {
    /// The trigger and the receiving end for the scanner task.
    pub fn new() -> (Self, mpsc::UnboundedReceiver<i64>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self(tx), rx)
    }
}

impl ScanTrigger for ChannelScanTrigger {
    fn request_scan(&self, library_id: i64) {
        if self.0.send(library_id).is_err() {
            tracing::warn!(library_id, "scan requested but the scanner has stopped");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_trigger_delivers_library_ids_in_order() {
        let (trigger, mut rx) = ChannelScanTrigger::new();
        trigger.request_scan(3);
        trigger.request_scan(1);
        assert_eq!(rx.try_recv(), Ok(3));
        assert_eq!(rx.try_recv(), Ok(1));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_stopped_scanner_does_not_break_the_request() {
        let (trigger, rx) = ChannelScanTrigger::new();
        drop(rx);
        trigger.request_scan(1); // logs a warning, does not panic
    }
}
