//! Surviving a hostile file (ADR 0017).
//!
//! A parser can fail in ways `catch_panic` cannot help with: it can take all the memory until
//! the process is killed, overflow the stack, or never return. So every parse runs on a thread of
//! its own with a deadline, behind a marker on disk:
//!
//! - before the parse, `<config>/scan-guard/current` names the file; it is removed after;
//! - if the process dies, the marker is still there at the next start, and names the file that
//!   was being read ([`MarkerDir::suspects`]);
//! - if the deadline passes, the marker is turned into a `timeout-*` record at once, so it is
//!   not lost if the abandoned parser takes the process down later.
//!
//! The caller moves those records into its database and stops the scanner from reading the files
//! again ([`crate::ScanOptions::quarantine`]) until a person asks.

use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Called on the parse thread before the parser, with the path. For tests (count the parses,
/// simulate a parser that hangs or panics).
pub type ParseHook = Arc<dyn Fn(&Path) + Send + Sync>;

/// How long one parser may take before it is abandoned.
pub const DEFAULT_PARSE_TIMEOUT: Duration = Duration::from_secs(60);

/// The folder of markers inside the config folder.
const DIR: &str = "scan-guard";
/// The marker of the parse that is running now.
const CURRENT: &str = "current";
const TIMEOUT_PREFIX: &str = "timeout-";

/// The markers of one server: `<config>/scan-guard/`. One scan runs at a time, so there is one
/// current marker.
#[derive(Debug)]
pub struct MarkerDir {
    dir: PathBuf,
    /// Set on shutdown: no more markers, so a file is not blamed for a `docker stop`.
    closed: Mutex<bool>,
    /// The last marker could not be written, which was said: not again for each file of a library.
    failing: AtomicBool,
}

/// Why a file is suspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuspectReason {
    /// The process died while the file was being read.
    Crashed,
    /// The parser did not finish in time.
    TimedOut,
}

/// A file a marker names.
#[derive(Debug)]
pub struct Suspect {
    pub library_id: i64,
    pub path: PathBuf,
    pub reason: SuspectReason,
    record: PathBuf,
}

impl Suspect {
    /// Forget the marker, once the file is recorded elsewhere.
    pub fn clear(&self) -> io::Result<()> {
        remove_if_there(&self.record)
    }
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

impl MarkerDir {
    pub fn new(config_dir: &Path) -> Arc<Self> {
        Arc::new(Self {
            dir: config_dir.join(DIR),
            closed: Mutex::new(false),
            failing: AtomicBool::new(false),
        })
    }

    /// The marker writer for the scan of one library.
    pub fn for_library(self: &Arc<Self>, library_id: i64) -> Marker {
        Marker {
            dir: self.clone(),
            library_id,
        }
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.closed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The server is stopping on request: remove the current marker and write no more. Without
    /// this, a restart in the middle of a scan would blame the file that happened to be read.
    pub fn close(&self) {
        let mut closed = self.lock();
        *closed = true;
        if let Err(e) = remove_if_there(&self.dir.join(CURRENT)) {
            tracing::warn!(error = %e, "cannot remove the scan marker");
        }
    }

    fn record(&self, name: &str) -> Option<(PathBuf, i64, PathBuf)> {
        let record = self.dir.join(name);
        let bytes = std::fs::read(&record).ok()?;
        let newline = bytes.iter().position(|&b| b == b'\n')?;
        let library_id = std::str::from_utf8(&bytes[..newline]).ok()?.parse().ok()?;
        let path = PathBuf::from(OsString::from_vec(bytes[newline + 1..].to_vec()));
        Some((record, library_id, path))
    }

    /// The files the markers name. A `current` marker means the process died while reading it,
    /// so ask for those with `include_current` only at startup, when no scan can be running.
    pub fn suspects(&self, include_current: bool) -> Vec<Suspect> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let reason = if include_current && name == CURRENT {
                SuspectReason::Crashed
            } else if name.starts_with(TIMEOUT_PREFIX) {
                SuspectReason::TimedOut
            } else {
                continue;
            };
            match self.record(&name) {
                Some((record, library_id, path)) => out.push(Suspect {
                    library_id,
                    path,
                    reason,
                    record,
                }),
                // Half written (the disk filled up, say): nothing can be learnt from it.
                None => {
                    let _ = remove_if_there(&entry.path());
                }
            }
        }
        out
    }
}

/// Writes the markers of one library's scan.
#[derive(Debug, Clone)]
pub struct Marker {
    dir: Arc<MarkerDir>,
    library_id: i64,
}

/// Removes the current marker when the parse is over.
struct MarkerGuard<'a>(&'a Marker);

impl Drop for MarkerGuard<'_> {
    fn drop(&mut self) {
        let _ = remove_if_there(&self.0.dir.dir.join(CURRENT));
    }
}

impl Marker {
    /// The same marker folder, for the scan of another library.
    pub fn with_library(&self, library_id: i64) -> Marker {
        self.dir.for_library(library_id)
    }

    pub fn dir(&self) -> &Arc<MarkerDir> {
        &self.dir
    }

    fn content(&self, path: &Path) -> Vec<u8> {
        let mut content = format!("{}\n", self.library_id).into_bytes();
        content.extend_from_slice(path.as_os_str().as_bytes());
        content
    }

    /// Not synced to disk: it has to survive the death of the process, not of the machine.
    fn write(&self, name: &str, path: &Path) {
        let closed = self.dir.lock();
        if *closed {
            return;
        }
        let dir = &self.dir.dir;
        let written = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(dir.join(name), self.content(path)));
        let failed_before = self.dir.failing.swap(written.is_err(), Ordering::Relaxed);
        if let Err(e) = written
            && !failed_before
        {
            tracing::warn!(
                error = %e,
                "cannot write the scan marker (a full or read-only disk?): reading the files anyway"
            );
        }
    }

    fn begin(&self, path: &Path) -> MarkerGuard<'_> {
        self.write(CURRENT, path);
        MarkerGuard(self)
    }

    fn timed_out(&self, path: &Path) {
        let name = format!(
            "{TIMEOUT_PREFIX}{}",
            blake3::hash(&self.content(path)).to_hex()
        );
        self.write(&name, path);
    }
}

/// Why a parse gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    TimedOut,
    /// The parser panicked, or its thread could not be started.
    Failed(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TimedOut => f.write_str("the parser did not finish in time"),
            Self::Failed(message) => f.write_str(message),
        }
    }
}

/// How parsers are run.
#[derive(Clone, Copy)]
pub struct Isolation<'a> {
    pub marker: Option<&'a Marker>,
    pub timeout: Duration,
    pub hook: Option<&'a ParseHook>,
}

impl Isolation<'_> {
    /// Run `parse` on a thread of its own, behind the marker for `path`. When the deadline
    /// passes the thread is abandoned: it cannot be stopped, so it keeps its memory and CPU
    /// until it ends or the process does.
    pub fn run<T: Send + 'static>(
        &self,
        path: &Path,
        parse: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        let _guard = self.marker.map(|m| m.begin(path));
        let (sender, receiver) = sync_channel(1);
        let hook = self.hook.cloned();
        let hooked = path.to_path_buf();
        std::thread::Builder::new()
            .name("scan-parse".into())
            .spawn(move || {
                if let Some(hook) = hook {
                    hook(&hooked);
                }
                // Nobody listens any more after a timeout.
                let _ = sender.send(parse());
            })
            .map_err(|e| Failure::Failed(format!("cannot start a parser thread: {e}")))?;
        match receiver.recv_timeout(self.timeout) {
            Ok(value) => Ok(value),
            Err(RecvTimeoutError::Timeout) => {
                if let Some(marker) = self.marker {
                    marker.timed_out(path);
                }
                Err(Failure::TimedOut)
            }
            Err(RecvTimeoutError::Disconnected) => {
                Err(Failure::Failed("the parser panicked on this file".into()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isolation<'a>(marker: &'a Marker, timeout: Duration) -> Isolation<'a> {
        Isolation {
            marker: Some(marker),
            timeout,
            hook: None,
        }
    }

    #[test]
    fn the_marker_names_the_file_only_while_it_is_read() {
        let config = tempfile::tempdir().unwrap();
        let dir = MarkerDir::new(config.path());
        let marker = dir.for_library(7);
        let current = config.path().join("scan-guard/current");
        let seen = current.clone();
        let inside = isolation(&marker, DEFAULT_PARSE_TIMEOUT)
            .run(Path::new("/books/a.pdf"), move || {
                std::fs::read_to_string(seen).unwrap()
            })
            .unwrap();
        assert_eq!(inside, "7\n/books/a.pdf");
        assert!(!current.exists(), "removed after the parse");
        assert!(dir.suspects(true).is_empty());
    }

    #[test]
    fn a_marker_left_by_a_dead_process_is_a_crash() {
        let config = tempfile::tempdir().unwrap();
        let dir = MarkerDir::new(config.path());
        // What a process that was killed in the parser leaves behind.
        std::mem::forget(dir.for_library(3).begin(Path::new("/books/bomb.pdf")));
        assert!(dir.suspects(false).is_empty(), "a scan may be running");
        let suspects = dir.suspects(true);
        let [s] = suspects.as_slice() else {
            panic!("{suspects:?}")
        };
        assert_eq!((s.library_id, s.reason), (3, SuspectReason::Crashed));
        assert_eq!(s.path, Path::new("/books/bomb.pdf"));
        s.clear().unwrap();
        assert!(dir.suspects(true).is_empty());
    }

    #[test]
    fn a_parser_that_hangs_is_abandoned_and_recorded() {
        let config = tempfile::tempdir().unwrap();
        let dir = MarkerDir::new(config.path());
        let marker = dir.for_library(1);
        let result = isolation(&marker, Duration::from_millis(100)).run(
            Path::new("/books/loop.cbr"),
            || {
                std::thread::sleep(Duration::from_secs(600));
            },
        );
        assert_eq!(result, Err(Failure::TimedOut));
        let suspects = dir.suspects(false);
        assert_eq!(suspects.len(), 1);
        assert_eq!(suspects[0].reason, SuspectReason::TimedOut);
        // The current marker is gone: only the record remains.
        assert_eq!(dir.suspects(true).len(), 1);
    }

    #[test]
    fn a_panic_is_a_failure_not_a_suspect() {
        let config = tempfile::tempdir().unwrap();
        let dir = MarkerDir::new(config.path());
        let marker = dir.for_library(1);
        let result: Result<(), _> = isolation(&marker, DEFAULT_PARSE_TIMEOUT)
            .run(Path::new("/books/x.epub"), || panic!("boom"));
        assert!(matches!(result, Err(Failure::Failed(_))), "{result:?}");
        assert!(dir.suspects(true).is_empty());
    }

    #[test]
    fn nothing_is_marked_once_the_server_is_stopping() {
        let config = tempfile::tempdir().unwrap();
        let dir = MarkerDir::new(config.path());
        let marker = dir.for_library(1);
        std::mem::forget(marker.begin(Path::new("/books/a.epub")));
        dir.close();
        assert!(dir.suspects(true).is_empty(), "removed by the shutdown");
        std::mem::forget(marker.begin(Path::new("/books/b.epub")));
        assert!(dir.suspects(true).is_empty(), "and no new one");
    }
}
