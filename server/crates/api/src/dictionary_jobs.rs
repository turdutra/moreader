//! The background job that installs a dictionary from the web UI (ADR 0020, amendment): download
//! the per-language file of kaikki.org into the config folder (or take the one an admin put there),
//! build it with the `dictionary` crate, delete the download. One job at a time, its state kept in
//! memory; what a restart leaves half done is deleted at startup ([`clean_up_dictionary_leftovers`]).
//!
//! The download is streamed to a file and the builder reads that file line by line, so neither is
//! ever held in memory.

use std::cell::RefCell;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use dictionary::{BuildOptions, BuildStats};
use reqwest::{StatusCode, header, redirect};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::state::unix_now;

/// Where the per-language files are (tests point this at a local server).
pub const DEFAULT_DICTIONARY_SOURCE: &str = "https://kaikki.org/dictionary";

/// The languages whose per-language file can be downloaded: code and the name kaikki.org uses in
/// the address. **The one list of them**; the web page gets it from the server.
pub(crate) const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("pt", "Portuguese"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
];

/// The translation languages offered. Wiktionary has translation tables on its English words.
pub(crate) const TARGETS: &[(&str, &str)] = &[
    ("pt", "Portuguese"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("ru", "Russian"),
    ("ja", "Japanese"),
];

/// The folder, in the folder of the dictionaries, for the file being downloaded.
const DOWNLOAD_DIR: &str = ".download";
/// The folder, in the folder of the dictionaries, where an admin may put files to build from.
const IMPORT_DIR: &str = "import";
/// The most that is downloaded (the biggest file, English, is about 3.5 GB uncompressed).
const MAX_DOWNLOAD_BYTES: u64 = 8 << 30;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest wait for the answer, and then for each piece of it. There is no total timeout.
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_REDIRECTS: usize = 3;
/// Always left free in the config folder, which also holds the database: this much, or
/// [`RESERVE_PERCENT`] of the filesystem if that is more.
const RESERVE_BYTES: u64 = 1 << 30;
const RESERVE_PERCENT: u64 = 5;
/// How often (in downloaded bytes) the free space is looked at again.
const SPACE_CHECK_BYTES: u64 = 64 << 20;
/// The most the estimate of a build asks for, however big the input is: the dictionaries are a few
/// hundred MB, and the space is watched while building.
const MAX_BUILD_SPACE: u64 = 2 << 30;

/// The room of the filesystem of a folder, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    pub free: u64,
    pub total: u64,
}

/// How a job asks for the room of a folder; `None` if it cannot be known.
type SpaceProbe = Arc<dyn Fn(&Path) -> Option<DiskSpace> + Send + Sync>;

pub(crate) fn disk_space(dir: &Path) -> Option<DiskSpace> {
    let fs = rustix::fs::statvfs(dir).ok()?;
    Some(DiskSpace {
        free: fs.f_bavail.saturating_mul(fs.f_frsize),
        total: fs.f_blocks.saturating_mul(fs.f_frsize),
    })
}

/// What a job builds from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DictionaryJobSource {
    /// Download from kaikki.org.
    Download,
    /// The file an admin put in `<config>/dictionaries/import/`.
    ServerFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DictionaryJobState {
    Downloading,
    Building,
    /// The file is read; the last steps of the build are running.
    Finishing,
    /// Asked to stop, not stopped yet.
    Cancelling,
    Done,
    Failed,
    Cancelled,
}

impl DictionaryJobState {
    fn is_active(self) -> bool {
        matches!(
            self,
            Self::Downloading | Self::Building | Self::Finishing | Self::Cancelling
        )
    }
}

/// The running job, or how the last one ended.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DictionaryJob {
    pub lang: String,
    pub targets: Vec<String>,
    pub source: DictionaryJobSource,
    pub state: DictionaryJobState,
    pub downloaded_bytes: u64,
    /// The size of the download, when the server of the file said it.
    pub total_bytes: Option<u64>,
    /// Lines of the file read by the build.
    pub lines: u64,
    /// Entries stored so far.
    pub entries: u64,
    /// Why it failed.
    pub error: Option<String>,
    /// Unix seconds.
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

/// A file an admin put on the server.
#[derive(Debug, Clone)]
pub(crate) struct ImportFile {
    pub path: PathBuf,
    pub size: u64,
}

/// The file for `lang` in the import folder: `<lang>.jsonl.gz`, else `<lang>.jsonl`.
pub(crate) async fn import_file(config_dir: &Path, lang: &str) -> Option<ImportFile> {
    if !dictionary::valid_lang(lang) {
        return None;
    }
    let dir = config_dir.join(dictionary::DIR).join(IMPORT_DIR);
    for name in [format!("{lang}.jsonl.gz"), format!("{lang}.jsonl")] {
        let path = dir.join(name);
        if let Ok(m) = tokio::fs::metadata(&path).await
            && m.is_file()
        {
            return Some(ImportFile {
                path,
                size: m.len(),
            });
        }
    }
    None
}

/// The languages that have a file in the import folder.
pub(crate) async fn import_languages(config_dir: &Path) -> Vec<String> {
    let dir = config_dir.join(dictionary::DIR).join(IMPORT_DIR);
    let Ok(mut listing) = tokio::fs::read_dir(dir).await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Ok(Some(entry)) = listing.next_entry().await {
        let name = entry.file_name();
        let lang = name.to_str().and_then(|n| {
            n.strip_suffix(".jsonl.gz")
                .or_else(|| n.strip_suffix(".jsonl"))
        });
        if let Some(lang) = lang
            && dictionary::valid_lang(lang)
        {
            out.push(lang.to_owned());
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Delete the half downloaded and half built files of a job that a restart (or a crash) stopped.
/// Call it at startup, before any job can run. The import folder is not touched.
pub fn clean_up_dictionary_leftovers(config_dir: &Path) -> std::io::Result<()> {
    let dir = config_dir.join(dictionary::DIR);
    match std::fs::remove_dir_all(dir.join(DOWNLOAD_DIR)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    dictionary::remove_leftovers(&dir)
}

/// Where a job takes its file from.
pub(crate) enum Input {
    /// The kaikki.org name of the language.
    Download(&'static str),
    ServerFile(ImportFile),
}

pub(crate) struct Spec {
    pub config_dir: PathBuf,
    pub lang: String,
    pub targets: Vec<String>,
    pub input: Input,
}

/// Why a job did not finish.
#[derive(Debug)]
enum Stop {
    Cancelled,
    Failed(String),
}

impl Stop {
    fn io(what: &str, e: &std::io::Error) -> Self {
        Self::Failed(format!("{what}: {e}"))
    }
}

struct Current {
    info: DictionaryJob,
    cancel: CancellationToken,
}

/// The one job. Cheap to clone.
#[derive(Clone)]
pub(crate) struct DictionaryJobs {
    source: Arc<str>,
    max_download: u64,
    space: SpaceProbe,
    space_every: u64,
    current: Arc<Mutex<Option<Current>>>,
}

impl DictionaryJobs {
    pub fn new() -> Self {
        Self {
            source: DEFAULT_DICTIONARY_SOURCE.into(),
            max_download: MAX_DOWNLOAD_BYTES,
            space: Arc::new(disk_space),
            space_every: SPACE_CHECK_BYTES,
            current: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_source(mut self, base: &str) -> Self {
        self.source = base.trim_end_matches('/').into();
        self
    }

    pub fn with_max_download(mut self, bytes: u64) -> Self {
        self.max_download = bytes;
        self
    }

    pub fn with_space_probe(mut self, probe: SpaceProbe, every: u64) -> Self {
        self.space = probe;
        self.space_every = every;
        self
    }

    /// There must be `needed` bytes free on top of the reserve.
    fn check_space(&self, dir: &Path, needed: u64) -> Result<(), Stop> {
        // Unknown (an unusual filesystem): go on, a full disk fails the job with its own message.
        match (self.space)(dir) {
            Some(space) => enough(space, needed),
            None => Ok(()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Current>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, change: impl FnOnce(&mut DictionaryJob)) {
        if let Some(current) = self.lock().as_mut() {
            change(&mut current.info);
        }
    }

    /// The running job or the last one.
    pub fn status(&self) -> Option<DictionaryJob> {
        self.lock().as_ref().map(|c| c.info.clone())
    }

    /// The language of the job that is running.
    pub fn running_lang(&self) -> Option<String> {
        self.lock()
            .as_ref()
            .filter(|c| c.info.state.is_active())
            .map(|c| c.info.lang.clone())
    }

    /// Ask the running job to stop; `None` if none is running.
    pub fn cancel(&self) -> Option<DictionaryJob> {
        let mut current = self.lock();
        let current = current.as_mut().filter(|c| c.info.state.is_active())?;
        current.info.state = DictionaryJobState::Cancelling;
        current.cancel.cancel();
        Some(current.info.clone())
    }

    /// Start a job; `None` if one is running.
    pub fn start(&self, spec: Spec) -> Option<DictionaryJob> {
        let mut current = self.lock();
        if current.as_ref().is_some_and(|c| c.info.state.is_active()) {
            return None;
        }
        let (source, state) = match spec.input {
            Input::Download(_) => (
                DictionaryJobSource::Download,
                DictionaryJobState::Downloading,
            ),
            Input::ServerFile(_) => (
                DictionaryJobSource::ServerFile,
                DictionaryJobState::Building,
            ),
        };
        let info = DictionaryJob {
            lang: spec.lang.clone(),
            targets: spec.targets.clone(),
            source,
            state,
            downloaded_bytes: 0,
            total_bytes: None,
            lines: 0,
            entries: 0,
            error: None,
            started_at: unix_now(),
            finished_at: None,
        };
        let cancel = CancellationToken::new();
        *current = Some(Current {
            info: info.clone(),
            cancel: cancel.clone(),
        });
        drop(current);

        let jobs = self.clone();
        tokio::spawn(async move {
            let config_dir = spec.config_dir.clone();
            let lang = spec.lang.clone();
            // A task of its own, so that a panic ends the job instead of leaving it "running".
            let work = tokio::spawn(jobs.clone().run(spec, cancel));
            let result = work.await.unwrap_or_else(|e| {
                Err(Stop::Failed(format!("the job stopped unexpectedly: {e}")))
            });
            let download = download_path(&config_dir, &lang);
            tokio::fs::remove_file(download).await.ok();
            jobs.update(|job| {
                job.finished_at = Some(unix_now());
                match result {
                    Ok(()) => job.state = DictionaryJobState::Done,
                    Err(Stop::Cancelled) => job.state = DictionaryJobState::Cancelled,
                    Err(Stop::Failed(message)) => {
                        tracing::warn!(lang, %message, "building a dictionary failed");
                        job.state = DictionaryJobState::Failed;
                        job.error = Some(message);
                    }
                }
            });
        });
        Some(info)
    }

    async fn run(self, spec: Spec, cancel: CancellationToken) -> Result<(), Stop> {
        let dir = spec.config_dir.join(dictionary::DIR);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| Stop::io("cannot create the folder of the dictionaries", &e))?;
        let input = match spec.input {
            Input::Download(name) => {
                let target = download_path(&spec.config_dir, &spec.lang);
                self.download(name, &dir, &target, &cancel).await?;
                target
            }
            Input::ServerFile(file) => {
                let gzipped = starts_gzipped(&file.path)
                    .map_err(|e| Stop::io("cannot read the file on the server", &e))?;
                self.check_space(&dir, build_space(file.size, gzipped))?;
                file.path
            }
        };
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        self.update(|job| {
            if job.state == DictionaryJobState::Downloading {
                job.state = DictionaryJobState::Building;
            }
        });
        let options = BuildOptions {
            lang: spec.lang,
            targets: spec.targets,
            input,
            dir,
            built_at: unix_now(),
            max_input_bytes: dictionary::MAX_INPUT_BYTES,
        };
        self.build(options, cancel).await
    }

    /// Build on a thread of its own: the builder reads its input with blocking calls.
    async fn build(self, options: BuildOptions, cancel: CancellationToken) -> Result<(), Stop> {
        let runtime = tokio::runtime::Handle::current();
        let (built, full) = tokio::task::spawn_blocking(move || {
            // Set when the disk runs low: the build is then given up like a cancelled one.
            let full = RefCell::new(None);
            let mut progress = |s: &BuildStats| {
                if let Err(stop) = self.check_space(&options.dir, 0) {
                    full.replace(Some(stop));
                }
                self.update(|job| {
                    job.lines = s.lines;
                    job.entries = s.entries;
                    if s.finishing && job.state == DictionaryJobState::Building {
                        job.state = DictionaryJobState::Finishing;
                    }
                });
            };
            let cancelled = || cancel.is_cancelled() || full.borrow().is_some();
            let built = runtime
                .block_on(dictionary::build_cancellable(
                    &options,
                    &mut progress,
                    &cancelled,
                ))
                .map(|stats| {
                    self.update(|job| {
                        job.lines = stats.lines;
                        job.entries = stats.entries;
                    });
                });
            (built, full.into_inner())
        })
        .await
        .map_err(|e| Stop::Failed(format!("the build stopped unexpectedly: {e}")))?;
        if let (Err(dictionary::Error::Cancelled), Some(full)) = (&built, full) {
            return Err(full);
        }
        built.map_err(|e| match e {
            dictionary::Error::Cancelled => Stop::Cancelled,
            e => Stop::Failed(e.to_string()),
        })
    }

    async fn download(
        &self,
        name: &str,
        dir: &Path,
        target: &Path,
        cancel: &CancellationToken,
    ) -> Result<(), Stop> {
        let url = format!("{}/{name}/kaikki.org-dictionary-{name}.jsonl", self.source);
        let client = reqwest::Client::builder()
            .user_agent(metadata::USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(STALL_TIMEOUT)
            .redirect(same_origin_redirects())
            .build()
            .map_err(|e| failed_request(&e))?;
        // kaikki.org keeps a compressed copy of each file, a tenth of the size. It is stored as it
        // comes (the client has no decompression) and the builder reads gzip.
        let request = client.get(&url).header(header::ACCEPT_ENCODING, "gzip");
        let response = cancel
            .run_until_cancelled(tokio::time::timeout(STALL_TIMEOUT, request.send()))
            .await
            .ok_or(Stop::Cancelled)?
            .map_err(|_| Stop::Failed("the download did not start in time".to_owned()))?
            .map_err(|e| failed_request(&e))?;
        let status = response.status();
        if status != StatusCode::OK {
            return Err(Stop::Failed(format!(
                "the download was refused (HTTP {}): {url}",
                status.as_u16()
            )));
        }
        let total = response.content_length();
        self.update(|job| job.total_bytes = total);
        if let Some(total) = total {
            self.check_size(total)?;
        }
        self.receive(response, dir, target, total, cancel).await
    }

    async fn receive(
        &self,
        mut response: reqwest::Response,
        dir: &Path,
        target: &Path,
        total: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<(), Stop> {
        let write_failed = |e: std::io::Error| Stop::io("cannot write the download", &e);
        if let Some(parent) = target.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(write_failed)?;
        }
        let mut file = tokio::fs::File::create(target)
            .await
            .map_err(write_failed)?;
        let mut received: u64 = 0;
        // The first bytes say whether it is compressed, and so how much the build will need.
        let mut start = Vec::with_capacity(2);
        let mut estimated = false;
        let mut next_check = 0;
        loop {
            let chunk = cancel
                .run_until_cancelled(response.chunk())
                .await
                .ok_or(Stop::Cancelled)?
                .map_err(|e| failed_request(&e))?;
            let Some(chunk) = chunk else { break };
            if start.len() < 2 {
                start.extend(chunk.iter().take(2 - start.len()));
            }
            if !estimated && start.len() == 2 {
                estimated = true;
                if let Some(total) = total {
                    let build = build_space(total, dictionary::is_gzip(&start));
                    self.check_space(dir, total.saturating_sub(received).saturating_add(build))?;
                }
            }
            received += chunk.len() as u64;
            self.check_size(received)?;
            if received >= next_check {
                next_check = received.saturating_add(self.space_every);
                self.check_space(dir, chunk.len() as u64)?;
            }
            file.write_all(&chunk).await.map_err(write_failed)?;
            self.update(|job| job.downloaded_bytes = received);
        }
        file.flush().await.map_err(write_failed)?;
        if total.is_some_and(|t| t != received) {
            return Err(Stop::Failed("the download ended early".to_owned()));
        }
        Ok(())
    }

    fn check_size(&self, bytes: u64) -> Result<(), Stop> {
        if bytes > self.max_download {
            return Err(Stop::Failed(format!(
                "the file is bigger than the {} this server downloads",
                size(self.max_download)
            )));
        }
        Ok(())
    }
}

fn download_path(config_dir: &Path, lang: &str) -> PathBuf {
    config_dir
        .join(dictionary::DIR)
        .join(DOWNLOAD_DIR)
        .join(format!("{lang}.jsonl.part"))
}

/// Redirects only within the server that was asked, so an answer cannot send us into the LAN.
fn same_origin_redirects() -> redirect::Policy {
    redirect::Policy::custom(|attempt| {
        let previous = attempt.previous();
        let same = previous
            .first()
            .is_some_and(|first| first.origin() == attempt.url().origin());
        if same && previous.len() <= MAX_REDIRECTS {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}

fn failed_request(e: &reqwest::Error) -> Stop {
    let what = if e.is_timeout() {
        "the download stalled"
    } else if e.is_connect() {
        "cannot reach the download server"
    } else {
        "the download failed"
    };
    // The innermost cause says the most ("connection reset", "incomplete body").
    let mut cause: &dyn std::error::Error = e;
    while let Some(source) = cause.source() {
        cause = source;
    }
    Stop::Failed(format!("{what}: {cause}"))
}

/// Does the file start like a gzip one? (The builder decides the same way.)
fn starts_gzipped(path: &Path) -> std::io::Result<bool> {
    let mut start = [0; 2];
    let mut file = std::fs::File::open(path)?;
    match file.read_exact(&mut start) {
        Ok(()) => Ok(dictionary::is_gzip(&start)),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

/// About how much space a build needs: the dictionary is at most a tenth of the uncompressed input
/// (English: 3.4 GB to 200 MB), and building needs two and a half times its size. A gzipped input
/// is six (English) to ten (Italian) times smaller than the uncompressed one; 9 errs on the safe
/// side. Never more than [`MAX_BUILD_SPACE`].
fn build_space(input: u64, gzipped: bool) -> u64 {
    let uncompressed = if gzipped {
        input.saturating_mul(9)
    } else {
        input
    };
    (uncompressed / 4).min(MAX_BUILD_SPACE)
}

fn enough(space: DiskSpace, needed: u64) -> Result<(), Stop> {
    let reserve = RESERVE_BYTES.max(space.total / 100 * RESERVE_PERCENT);
    if space.free < needed.saturating_add(reserve) {
        return Err(Stop::Failed(format!(
            "not enough free space in the config folder: {} is free, about {} is needed and {} \
             must stay free for the server",
            size(space.free),
            size(needed),
            size(reserve)
        )));
    }
    Ok(())
}

fn size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else {
        format!("{:.0} MB", bytes as f64 / 1e6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space() {
        let disk = |free, total| DiskSpace { free, total };
        // 1 GiB stays free on a small disk, 5% on a big one.
        assert!(enough(disk(5_100_000_000, 10_000_000_000), 4_000_000_000).is_ok());
        assert!(enough(disk(5_000_000_000, 10_000_000_000), 4_000_000_000).is_err());
        assert!(enough(disk(54_000_000_000, 1_000_000_000_000), 4_000_000_000).is_ok());
        assert!(enough(disk(53_000_000_000, 1_000_000_000_000), 4_000_000_000).is_err());
        let Err(Stop::Failed(message)) = enough(disk(1_000_000_000, 8_000_000_000), 4_000_000_000)
        else {
            panic!("1 GB is not enough for 4 GB");
        };
        for part in [
            "1.0 GB is free",
            "4.0 GB is needed",
            "1.1 GB must stay free",
        ] {
            assert!(message.contains(part), "{message}");
        }
        // The English file, compressed: about a gigabyte on top of the download.
        assert_eq!(build_space(450_000_000, true), 1_012_500_000);
        assert_eq!(build_space(400, false), 100);
        assert_eq!(build_space(u64::MAX, true), MAX_BUILD_SPACE);
        assert!(disk_space(Path::new("/nonexistent")).is_none());
        let here = disk_space(Path::new(".")).unwrap();
        assert!(here.free <= here.total && here.total > 0);
    }

    #[test]
    fn the_lists() {
        for (code, name) in LANGUAGES.iter().chain(TARGETS) {
            assert!(dictionary::valid_lang(code), "{code}");
            assert!(!name.contains(' ') && !name.contains('/'), "{name}");
        }
    }
}
