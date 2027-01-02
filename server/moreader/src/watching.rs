//! Watching the library folders (ADR 0039): a library whose files were quiet for 30 s is scanned,
//! after 10 minutes of steady changes anyway. The scan goes through the queue every other scan
//! goes through, and reads only what is new (ADR 0016).
//!
//! One inotify watch a library ([`tree`]). Nothing here is needed for the server to work: whatever goes
//! wrong (no watches left, a folder that is gone) is said once in the log, the regular rescan goes
//! on, and watching is tried again.
//!
//! A change is only worth a scan when the database does not know it already: what the server did
//! itself (deleting to the trash, restoring), a `chmod`, or a temporary file that is gone again
//! ask for none. Hidden files and folders, which scans skip, and the config folder are not looked
//! at at all.

use std::collections::{HashMap, HashSet};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

mod tree;

use api::ScanTrigger;
use db::Db;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use tree::{Report, Said};

/// So many changed paths are not looked at one by one: the library is scanned.
const MAX_PATHS: usize = 200;

#[derive(Debug, Clone, Copy)]
pub struct WatchSettings {
    /// How long a library must be quiet before it is scanned.
    pub quiet: Duration,
    /// The longest a scan waits for that.
    pub longest: Duration,
    /// How often the libraries and their folders are looked at (added, removed, mounted).
    pub check: Duration,
    /// How long after a failure watching is tried again.
    pub retry: Duration,
}

impl Default for WatchSettings {
    fn default() -> Self {
        Self {
            quiet: Duration::from_secs(30),
            longest: Duration::from_secs(10 * 60),
            check: Duration::from_secs(30),
            retry: Duration::from_secs(10 * 60),
        }
    }
}

/// What changed in one library since its last scan was asked for.
#[derive(Debug, Default)]
struct Dirty {
    /// The first and the latest change.
    since: Option<(Instant, Instant)>,
    paths: HashSet<PathBuf>,
    /// Too many paths, or some were lost: scan without looking.
    all: bool,
    /// The system has no watch left.
    no_watches: bool,
    /// Another problem the watcher reported, once.
    problem: Option<String>,
}

impl Dirty {
    /// Record a change at `now`. True when it is the first since the last scan.
    fn change(&mut self, path: Option<PathBuf>, now: Instant) -> bool {
        let first = self.since.is_none();
        self.since = Some((self.since.map_or(now, |(first, _)| first), now));
        match path {
            Some(path) if !self.all => {
                self.paths.insert(path);
                if self.paths.len() > MAX_PATHS {
                    self.all = true;
                    self.paths = HashSet::new();
                }
            }
            _ => {
                self.all = true;
                self.paths = HashSet::new();
            }
        }
        first
    }

    /// When the scan should be asked for.
    fn due(&self, settings: &WatchSettings) -> Option<Instant> {
        self.since
            .map(|(first, last)| (last + settings.quiet).min(first + settings.longest))
    }

    /// The changes, if it is time: `Some(None)` is "many".
    fn take(&mut self, settings: &WatchSettings, now: Instant) -> Option<Option<Vec<PathBuf>>> {
        if self.due(settings)? > now {
            return None;
        }
        self.since = None;
        let paths = std::mem::take(&mut self.paths);
        let all = std::mem::take(&mut self.all);
        Some((!all).then(|| paths.into_iter().collect()))
    }
}

fn lock(dirty: &Mutex<Dirty>) -> MutexGuard<'_, Dirty> {
    dirty.lock().unwrap_or_else(|e| e.into_inner())
}

/// Is a change at `path` of any concern to a scan of the library at `root`?
fn concerns(root: &Path, config_dir: &Path, path: &Path) -> bool {
    if path.starts_with(config_dir) {
        return false;
    }
    // What scans skip: hidden names, the trash among them.
    path.strip_prefix(root).is_ok_and(|inside| {
        inside.components().next().is_some()
            && inside.components().all(|c| match c {
                Component::Normal(name) => !name.as_encoded_bytes().starts_with(b"."),
                _ => true,
            })
    })
}

/// Takes what the watch of one library says.
struct Handler {
    root: PathBuf,
    config_dir: PathBuf,
    dirty: Arc<Mutex<Dirty>>,
    wake: Arc<Notify>,
}

impl Handler {
    fn handle(&mut self, said: Said) {
        let mut dirty = lock(&self.dirty);
        let now = Instant::now();
        // Woken only for news: later changes move the deadline, which is read when it passes.
        let news = match said {
            Said::Changed(path) => {
                concerns(&self.root, &self.config_dir, &path) && dirty.change(Some(path), now)
            }
            Said::Lost => dirty.change(None, now),
            Said::NoWatches => !std::mem::replace(&mut dirty.no_watches, true),
            Said::Problem(problem) => {
                tracing::debug!(%problem, "watching");
                let news = dirty.problem.is_none();
                dirty.problem.get_or_insert(problem);
                news
            }
        };
        drop(dirty);
        if news {
            self.wake.notify_one();
        }
    }
}

/// Keeps a watch alive; dropping it ends it.
type Watch = Box<dyn Send>;
/// Sets up a recursive watch of a folder (`root`, config folder). Blocking.
type Start = Arc<dyn Fn(&Path, &Path, Report) -> std::io::Result<Watch> + Send + Sync>;

fn inotify() -> Start {
    Arc::new(tree::watch)
}

/// One mounted file system.
#[derive(Debug, PartialEq, Eq)]
struct Mount {
    id: u64,
    at: PathBuf,
    kind: String,
}

/// Parse `/proc/self/mountinfo`.
fn mounts(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let (before, after) = line.split_once(" - ")?;
            let mut fields = before.split(' ');
            let id = fields.next()?.parse().ok()?;
            let at = fields.nth(3)?;
            Some(Mount {
                id,
                at: unescape(at),
                kind: after.split(' ').next()?.to_owned(),
            })
        })
        .collect()
}

/// `\040` and the like.
fn unescape(field: &str) -> PathBuf {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal = (bytes[i] == b'\\')
            .then(|| bytes.get(i + 1..i + 4))
            .flatten()
            .and_then(|d| std::str::from_utf8(d).ok())
            .and_then(|d| u8::from_str_radix(d, 8).ok());
        match octal {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    std::ffi::OsString::from_vec(out).into()
}

/// What says that a library folder is still the one being watched: it was not replaced, and
/// nothing was mounted or unmounted at or under it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Identity {
    device: u64,
    inode: u64,
    mounts: Vec<u64>,
    /// The file system it is on does not report what other machines change.
    network: bool,
}

/// Blocking. `None`: the folder is not there.
fn identity(root: &Path) -> Option<Identity> {
    let meta = std::fs::metadata(root)
        .ok()
        .filter(std::fs::Metadata::is_dir)?;
    let table = mounts(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default());
    let real = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut under: Vec<u64> = table
        .iter()
        .filter(|m| m.at.starts_with(&real))
        .map(|m| m.id)
        .collect();
    under.sort_unstable();
    let network = table
        .iter()
        .filter(|m| real.starts_with(&m.at))
        .max_by_key(|m| m.at.as_os_str().len())
        .is_some_and(|m| {
            [
                "nfs",
                "nfs4",
                "cifs",
                "smb3",
                "smbfs",
                "fuse.sshfs",
                "fuse.rclone",
                "9p",
            ]
            .contains(&m.kind.as_str())
        });
    Some(Identity {
        device: meta.dev(),
        inode: meta.ino(),
        mounts: under,
        network,
    })
}

/// Why a library is not watched (the last thing said in the log about it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Off {
    NotThere,
    NoWatches,
    Failed,
}

struct Library {
    name: String,
    root: PathBuf,
    dirty: Arc<Mutex<Dirty>>,
    /// The watch and the folder it was set up on.
    watch: Option<(Watch, Identity)>,
    off: Option<Off>,
    /// Not before then.
    retry_at: Option<Instant>,
    said_problem: bool,
}

pub struct Watching {
    db: Db,
    trigger: Arc<dyn ScanTrigger>,
    config_dir: PathBuf,
    settings: WatchSettings,
    start: Start,
    wake: Arc<Notify>,
    libraries: HashMap<i64, Library>,
    /// False until the libraries were looked at once: the startup scan covers those.
    running: bool,
}

impl Watching {
    pub fn new(db: Db, trigger: Arc<dyn ScanTrigger>, config_dir: &Path) -> Self {
        Self {
            db,
            trigger,
            config_dir: std::path::absolute(config_dir)
                .unwrap_or_else(|_| config_dir.to_path_buf()),
            settings: WatchSettings::default(),
            start: inotify(),
            wake: Arc::default(),
            libraries: HashMap::new(),
            running: false,
        }
    }

    #[cfg(test)]
    fn with_settings(mut self, settings: WatchSettings) -> Self {
        self.settings = settings;
        self
    }

    /// Watch, in a task of its own: the start of the server does not wait.
    pub fn spawn(mut self) -> JoinHandle<()> {
        tokio::spawn(async move {
            let mut check_at = Instant::now();
            loop {
                if Instant::now() >= check_at {
                    self.check().await;
                    check_at = Instant::now() + self.settings.check;
                }
                self.act().await;
                let next = self
                    .libraries
                    .values()
                    .filter_map(|l| lock(&l.dirty).due(&self.settings))
                    .fold(check_at, Instant::min);
                tokio::select! {
                    () = self.wake.notified() => {}
                    () = tokio::time::sleep_until(next) => {}
                }
            }
        })
    }

    /// Bring the watches in line with the libraries there are and the folders they name.
    async fn check(&mut self) {
        let rows = match db::libraries::list(&self.db).await {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!(error = %e, "cannot list the libraries to watch");
                return;
            }
        };
        self.libraries.retain(|id, library| {
            let stays = rows.iter().any(|r| r.id == *id);
            if !stays {
                tracing::info!(library = %library.name, "the library is gone: not watched any more");
            }
            stays
        });
        for row in rows {
            let root = PathBuf::from(&row.root);
            let library = self.libraries.entry(row.id).or_insert_with(|| Library {
                name: row.name.clone(),
                root: root.clone(),
                dirty: Arc::default(),
                watch: None,
                off: None,
                retry_at: None,
                said_problem: false,
            });
            if library.name != row.name {
                tracing::info!(library = %row.name, was = %library.name, "the watched library was renamed");
                library.name = row.name;
            }
            if library.root != root {
                tracing::info!(library = %library.name, root = %root.display(), "the library has another folder: watching that");
                library.root = root.clone();
                library.watch = None;
                library.off = None;
                library.retry_at = None;
            }
            let found = {
                let root = root.clone();
                tokio::task::spawn_blocking(move || identity(&root))
                    .await
                    .ok()
                    .flatten()
            };
            let Some(found) = found else {
                if library.off != Some(Off::NotThere) {
                    tracing::warn!(library = %library.name, root = %root.display(), "the library folder is not there: not watched until it is");
                }
                library.off = Some(Off::NotThere);
                library.watch = None;
                library.retry_at = None;
                continue;
            };
            if let Some((_, watched)) = &library.watch {
                if *watched == found {
                    continue;
                }
                tracing::info!(library = %library.name, "the library folder changed (mounted, unmounted or replaced): watching it again");
                library.watch = None;
                library.retry_at = None;
                lock(&library.dirty).change(None, Instant::now());
            }
            if library.retry_at.is_some_and(|at| at > Instant::now()) {
                continue;
            }
            let handler = Handler {
                root: root.clone(),
                config_dir: self.config_dir.clone(),
                dirty: library.dirty.clone(),
                wake: self.wake.clone(),
            };
            let (start, folder) = (self.start.clone(), root.clone());
            let config_dir = self.config_dir.clone();
            let started = tokio::task::spawn_blocking(move || {
                let mut handler = handler;
                start(
                    &folder,
                    &config_dir,
                    Box::new(move |said| handler.handle(said)),
                )
            })
            .await;
            match started {
                Ok(Ok(watch)) => {
                    // What happened while nobody watched is found by a scan. Not at the start of
                    // the server, which scans everything anyway.
                    if self.running {
                        lock(&library.dirty).change(None, Instant::now());
                    }
                    if library.off.take().is_some() {
                        tracing::info!(library = %library.name, "watching the library folder again");
                    } else {
                        tracing::info!(library = %library.name, root = %root.display(), "watching the library folder");
                    }
                    if found.network {
                        tracing::info!(library = %library.name, "the folder is on a network share: what other machines change there is only found by the regular scan");
                    }
                    library.watch = Some((watch, found));
                    library.retry_at = None;
                }
                Ok(Err(e)) => {
                    let off = if e.kind() == std::io::ErrorKind::StorageFull {
                        Off::NoWatches
                    } else {
                        Off::Failed
                    };
                    library.failed(off, &e.to_string(), self.settings.retry);
                }
                Err(e) => library.failed(Off::Failed, &e.to_string(), self.settings.retry),
            }
        }
        self.running = true;
    }

    /// Ask for the scans that are due, and handle what the watchers reported.
    async fn act(&mut self) {
        for (&id, library) in &mut self.libraries {
            let (no_watches, problem, changes) = {
                let mut dirty = lock(&library.dirty);
                (
                    std::mem::take(&mut dirty.no_watches),
                    dirty.problem.take(),
                    dirty.take(&self.settings, Instant::now()),
                )
            };
            // A new folder could not be watched: give the watches back and try later.
            if no_watches {
                library.watch = None;
                library.failed(Off::NoWatches, "", self.settings.retry);
                lock(&library.dirty).change(None, Instant::now());
            }
            if let Some(problem) = problem
                && !library.said_problem
            {
                library.said_problem = true;
                tracing::warn!(library = %library.name, error = %problem, "a part of the library folder cannot be watched: the regular scan finds what changes there");
            }
            let Some(paths) = changes else { continue };
            let wanted = match paths {
                None => true,
                Some(paths) => news(&self.db, id, &library.root, paths).await,
            };
            if wanted {
                tracing::info!(library = %library.name, "files changed: scanning");
                self.trigger.request_scan(id);
            }
        }
    }
}

impl Library {
    /// Say once why the library is not watched, and when to try again.
    fn failed(&mut self, off: Off, error: &str, retry: Duration) {
        if self.off != Some(off) {
            let seconds = retry.as_secs();
            if off == Off::NoWatches {
                tracing::warn!(library = %self.name, again_in_seconds = seconds, "no inotify watches left (raise fs.inotify.max_user_watches on the host): the folder is not watched, the regular scan goes on");
            } else {
                tracing::warn!(library = %self.name, error, again_in_seconds = seconds, "cannot watch the library folder: the regular scan goes on");
            }
        }
        self.off = Some(off);
        self.retry_at = Some(Instant::now() + retry);
    }
}

/// Is any of the changed paths something the database does not know yet?
async fn news(db: &Db, library_id: i64, root: &Path, paths: Vec<PathBuf>) -> bool {
    let root = root.to_path_buf();
    let Ok(found) = tokio::task::spawn_blocking(move || {
        paths
            .into_iter()
            .filter_map(|path| {
                let relative = path
                    .strip_prefix(&root)
                    .ok()?
                    .to_string_lossy()
                    .into_owned();
                let stat = match std::fs::symlink_metadata(&path) {
                    // A new folder: what is in it may not have been reported.
                    Ok(meta) if meta.is_dir() => return Some((relative, None, true)),
                    Ok(meta) => Some((
                        i64::try_from(meta.len()).unwrap_or(i64::MAX),
                        meta.mtime()
                            .saturating_mul(1_000_000_000)
                            .saturating_add(meta.mtime_nsec()),
                        meta.ino().cast_signed(),
                    )),
                    Err(_) => None,
                };
                Some((relative, stat, false))
            })
            .collect::<Vec<_>>()
    })
    .await
    else {
        return true;
    };
    for (path, stat, folder) in found {
        if folder
            || !db::items::agrees_with_disk(db, library_id, &path, stat)
                .await
                .unwrap_or(false)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::mpsc;

    use super::*;

    const QUIET: Duration = Duration::from_millis(150);
    /// Long enough to be sure that nothing is coming.
    const NOTHING: Duration = Duration::from_millis(600);
    const SOON: Duration = Duration::from_secs(10);

    fn settings() -> WatchSettings {
        WatchSettings {
            quiet: QUIET,
            longest: Duration::from_secs(1),
            check: Duration::from_millis(50),
            retry: Duration::from_millis(100),
        }
    }

    #[test]
    fn a_scan_is_due_after_30_quiet_seconds_and_at_the_latest_after_10_minutes() {
        let settings = WatchSettings::default();
        let mut dirty = Dirty::default();
        let start = Instant::now();
        let at = |secs| start + Duration::from_secs(secs);
        assert_eq!(dirty.due(&settings), None);
        assert!(dirty.change(Some("a".into()), start));
        assert!(!dirty.change(Some("a".into()), at(20)));
        assert_eq!(dirty.due(&settings), Some(at(50)));
        assert_eq!(dirty.take(&settings, at(49)), None);
        assert_eq!(dirty.take(&settings, at(50)), Some(Some(vec!["a".into()])));
        assert_eq!(dirty.take(&settings, at(900)), None, "taken");
        // Steady changes do not put it off for ever.
        for second in (1000..1700).step_by(10) {
            dirty.change(Some("b".into()), at(second));
        }
        assert_eq!(dirty.due(&settings), Some(at(1600)));
    }

    #[test]
    fn many_changed_paths_are_not_kept() {
        let mut dirty = Dirty::default();
        let now = Instant::now();
        for i in 0..=MAX_PATHS {
            dirty.change(Some(format!("{i}").into()), now);
        }
        assert!(dirty.all && dirty.paths.is_empty());
        assert_eq!(dirty.take(&settings(), now + SOON), Some(None));
    }

    #[test]
    fn hidden_files_the_trash_and_the_config_folder_are_no_concern() {
        let root = Path::new("/books");
        let config = Path::new("/books/moreader");
        let concerns = |path: &str| concerns(root, config, Path::new(path));
        assert!(concerns("/books/a/b.epub"));
        assert!(!concerns("/books"));
        assert!(!concerns("/books/.moreader-trash/1/a.epub"));
        assert!(!concerns("/books/a/.b.epub.x1y2"));
        assert!(!concerns("/books/moreader/moreader.db"));
        assert!(!concerns("/elsewhere/a.epub"));
    }

    #[test]
    fn the_mount_table_is_read() {
        let table = "29 1 0:26 / / rw,relatime shared:1 - zfs pool/root rw\n\
                     81 29 0:52 / /mnt/My\\040Books rw shared:2 - nfs4 nas:/books rw,vers=4.2\n";
        let found = mounts(table);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].at, Path::new("/mnt/My Books"));
        assert_eq!((found[1].id, found[1].kind.as_str()), (81, "nfs4"));
    }

    struct Recorder(mpsc::UnboundedSender<i64>);

    impl ScanTrigger for Recorder {
        fn request_scan(&self, library_id: i64) {
            let _ = self.0.send(library_id);
        }
    }

    struct Rig {
        db: Db,
        dir: tempfile::TempDir,
        asked: mpsc::UnboundedReceiver<i64>,
        library: i64,
        job: JoinHandle<()>,
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            self.job.abort();
        }
    }

    impl Rig {
        async fn new(start: Start) -> Self {
            let db = Db::open_in_memory().await.unwrap();
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("books");
            std::fs::create_dir_all(root.join("config")).unwrap();
            let library = db::libraries::create(&db, "Books", root.to_str().unwrap(), None)
                .await
                .unwrap()
                .id;
            let (sender, asked) = mpsc::unbounded_channel();
            let mut watching =
                Watching::new(db.clone(), Arc::new(Recorder(sender)), &root.join("config"))
                    .with_settings(settings());
            watching.start = start;
            let job = watching.spawn();
            Self {
                db,
                dir,
                asked,
                library,
                job,
            }
        }

        fn root(&self) -> PathBuf {
            self.dir.path().join("books")
        }

        /// The next request; the watch may still be starting, so `change` is repeated.
        async fn asked_after(&mut self, mut change: impl FnMut(u32)) -> i64 {
            let end = Instant::now() + SOON;
            let mut round = 0;
            loop {
                change(round);
                round += 1;
                if let Ok(id) = tokio::time::timeout(QUIET * 4, self.asked.recv()).await {
                    return id.unwrap();
                }
                assert!(Instant::now() < end, "no scan was asked for");
            }
        }

        async fn asked(&mut self) -> i64 {
            tokio::time::timeout(SOON, self.asked.recv())
                .await
                .expect("a scan")
                .unwrap()
        }

        async fn nothing_asked(&mut self) {
            let got = tokio::time::timeout(NOTHING, self.asked.recv()).await;
            assert!(got.is_err(), "a scan was asked for: {got:?}");
        }

        /// Wait until the watch is up, and forget the requests that took.
        async fn watching(&mut self) {
            let probe = self.root().join("probe.txt");
            self.asked_after(|n| std::fs::write(&probe, format!("{n}")).unwrap())
                .await;
            std::fs::remove_file(&probe).unwrap();
            while tokio::time::timeout(NOTHING, self.asked.recv())
                .await
                .is_ok()
            {}
        }
    }

    #[tokio::test]
    async fn a_copied_book_asks_for_one_scan_and_reading_or_hidden_files_for_none() {
        let mut rig = Rig::new(inotify()).await;
        rig.watching().await;
        let root = rig.root();

        std::fs::create_dir(root.join("Austen")).unwrap();
        std::fs::write(root.join("Austen/emma.epub"), b"book").unwrap();
        assert_eq!(rig.asked().await, rig.library);
        rig.nothing_asked().await;
        // The new folder is watched too.
        std::fs::write(root.join("Austen/persuasion.epub"), b"book").unwrap();
        assert_eq!(rig.asked().await, rig.library);

        std::fs::read(root.join("Austen/emma.epub")).unwrap();
        std::fs::read_dir(root.join("Austen")).unwrap().count();
        std::fs::create_dir_all(root.join(".moreader-trash/1")).unwrap();
        std::fs::write(root.join(".moreader-trash/1/old.epub"), b"x").unwrap();
        std::fs::write(root.join("config/moreader.db"), b"x").unwrap();
        std::fs::write(root.join("Austen/.part"), b"x").unwrap();
        // Gone again before anyone looked, and never a book.
        std::fs::write(root.join("tmp123"), b"x").unwrap();
        std::fs::remove_file(root.join("tmp123")).unwrap();
        rig.nothing_asked().await;
    }

    #[tokio::test]
    async fn folders_that_are_moved_are_followed() {
        let mut rig = Rig::new(inotify()).await;
        rig.watching().await;
        let (root, away) = (rig.root(), rig.dir.path().join("away"));
        std::fs::create_dir_all(away.join("Austen/Emma")).unwrap();
        std::fs::rename(away.join("Austen"), root.join("Austen")).unwrap();
        assert_eq!(rig.asked().await, rig.library);
        // What is below a folder that was moved in is watched.
        std::fs::write(root.join("Austen/Emma/a.epub"), b"x").unwrap();
        assert_eq!(rig.asked().await, rig.library);
        // And not any more once it is moved out again.
        std::fs::rename(root.join("Austen"), away.join("Austen")).unwrap();
        rig.nothing_asked().await;
        std::fs::write(away.join("Austen/Emma/b.epub"), b"x").unwrap();
        rig.nothing_asked().await;
    }

    #[tokio::test]
    async fn steady_changes_are_scanned_before_they_end() {
        let mut rig = Rig::new(inotify()).await;
        rig.watching().await;
        let path = rig.root().join("growing.m4b");
        let started = Instant::now();
        let mut size = 0;
        loop {
            size += 1;
            std::fs::write(&path, vec![0; size]).unwrap();
            // Never quiet for long enough.
            if tokio::time::timeout(QUIET / 5, rig.asked.recv())
                .await
                .is_ok()
            {
                break;
            }
            assert!(started.elapsed() < SOON, "no scan while the file grew");
        }
        assert!(started.elapsed() >= Duration::from_millis(900));
    }

    #[tokio::test]
    async fn libraries_come_and_go_and_a_lost_folder_is_watched_again() {
        let mut rig = Rig::new(inotify()).await;
        rig.watching().await;

        let second = rig.dir.path().join("second");
        std::fs::create_dir(&second).unwrap();
        let id = db::libraries::create(&rig.db, "Second", second.to_str().unwrap(), None)
            .await
            .unwrap()
            .id;
        assert_eq!(rig.asked().await, id, "a scan of what is there already");
        let got = rig
            .asked_after(|n| std::fs::write(second.join("a.epub"), format!("{n}")).unwrap())
            .await;
        assert_eq!(got, id);

        db::libraries::delete(&rig.db, id).await.unwrap();
        tokio::time::sleep(NOTHING).await;
        while rig.asked.try_recv().is_ok() {}
        std::fs::write(second.join("b.epub"), b"x").unwrap();
        rig.nothing_asked().await;

        // The folder goes and comes back, as a dataset that is mounted again does.
        let root = rig.root();
        std::fs::rename(&root, rig.dir.path().join("away")).unwrap();
        tokio::time::sleep(NOTHING).await;
        while rig.asked.try_recv().is_ok() {}
        std::fs::create_dir(&root).unwrap();
        assert_eq!(rig.asked().await, rig.library);
        let got = rig
            .asked_after(|n| std::fs::write(root.join("c.epub"), format!("{n}")).unwrap())
            .await;
        assert_eq!(got, rig.library);
    }

    #[tokio::test]
    async fn without_watches_left_it_tries_again_later() {
        let tries = Arc::new(AtomicUsize::new(0));
        let counted = tries.clone();
        let real = inotify();
        let mut rig = Rig::new(Arc::new(move |root, config_dir, report| {
            if counted.fetch_add(1, Ordering::SeqCst) < 2 {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            real(root, config_dir, report)
        }))
        .await;
        assert_eq!(rig.asked().await, rig.library, "a scan once it is watched");
        assert!(tries.load(Ordering::SeqCst) >= 3);
        rig.watching().await;
    }

    #[tokio::test]
    async fn what_the_server_deletes_to_the_trash_asks_for_no_scan() {
        let mut rig = Rig::new(inotify()).await;
        let root = rig.root();
        std::fs::create_dir(root.join("Austen")).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/library");
        let book = fixtures.join("Mary Shelley/Frankenstein.epub");
        std::fs::copy(book, root.join("Austen/book.epub")).unwrap();
        let library = db::libraries::get(&rig.db, rig.library)
            .await
            .unwrap()
            .unwrap();
        let config = tempfile::tempdir().unwrap();
        let options = ingest::ScanOptions {
            min_file_age: Duration::ZERO,
            ..ingest::ScanOptions::default()
        };
        let covers = ingest::FsCoverSink::new(config.path());
        let summary = ingest::scan_library(&rig.db, &library, &covers, &options)
            .await
            .unwrap();
        assert_eq!(summary.new_items, 1);
        rig.watching().await;

        db::libraries::update(
            &rig.db,
            rig.library,
            &db::libraries::LibraryUpdate {
                allow_delete: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let item = db::items::library_files(&rig.db, rig.library)
            .await
            .unwrap()[0]
            .item_id;
        let user = db::users::create(&rig.db, "a", "x", db::UserRole::Admin)
            .await
            .unwrap();
        ingest::trash::delete_items(&rig.db, &[item], user.id, 1_800_000_000)
            .await
            .unwrap();
        assert!(!root.join("Austen/book.epub").exists());
        rig.nothing_asked().await;
        // A `chmod` of a book the database knows, as a backup tool might: nothing new either.
        ingest::trash::restore(&rig.db, 1, 1_800_000_000)
            .await
            .unwrap();
        ingest::scan_library(&rig.db, &library, &covers, &options)
            .await
            .unwrap();
        while tokio::time::timeout(NOTHING, rig.asked.recv())
            .await
            .is_ok()
        {}
        let book = root.join("Austen/book.epub");
        std::fs::set_permissions(&book, std::fs::Permissions::from_mode(0o600)).unwrap();
        rig.nothing_asked().await;
    }
}
