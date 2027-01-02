//! Shared state handed to the router: [`AppState`].

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use db::Db;
use matcher::Matcher;
use matcher::job::MatchTrigger;
use tokio::sync::{Semaphore, SemaphorePermit};

use crate::alignment::Alignments;
use crate::dictionary_jobs::{DictionaryJobs, DiskSpace};
use crate::error::ApiError;
use crate::limiter::{LimiterConfig, LoginLimiter};
use crate::mail::{Mail, SendLimiter};
use crate::password::HashPool;
use crate::scan::{LoggingScanTrigger, ScanBoard, ScanTrigger};
use crate::setup::SetupCode;
use crate::translate::Translator;
use crate::voice_models::{VoiceModels, VoiceSpec, voice_catalogue};

/// Settings for sign-in and sessions. `Default` is what production uses.
#[derive(Debug, Clone)]
pub struct AuthConfig {
    /// Believe `X-Forwarded-For` for the client address (set it when a reverse proxy such as
    /// `tailscale serve` sits in front; never when clients connect directly, since they could
    /// then pick their own address and dodge the login rate limit).
    pub trust_proxy: bool,
    /// A session unused for this long is signed out.
    pub session_idle: Duration,
    /// How often `last_seen` is rewritten (so streaming does not write to the DB per request).
    pub touch_interval: Duration,
    pub limiter: LimiterConfig,
    /// Password hashes that may run at the same time (each takes about 19 MiB). 0 refuses all
    /// hashing, which only tests want.
    pub hash_slots: usize,
    /// How long a request waits for a hashing slot before it gets 503 `server_busy`.
    pub hash_wait: Duration,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            trust_proxy: false,
            session_idle: Duration::from_secs(90 * 24 * 3600),
            touch_interval: Duration::from_secs(60),
            limiter: LimiterConfig::default(),
            hash_slots: 4,
            hash_wait: Duration::from_secs(3),
        }
    }
}

pub(crate) struct AuthShared {
    pub config: AuthConfig,
    pub limiter: LoginLimiter,
    pub hasher: HashPool,
}

/// Everything the handlers share. Cheap to clone. Later slices add their own fields here
/// (and read them with `State<AppState>`).
#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub(crate) auth: Arc<AuthShared>,
    /// The code `POST /api/v1/setup` asks for. `None` (the default): setup is refused.
    setup_code: Arc<Mutex<Option<SetupCode>>>,
    config_dir: Arc<PathBuf>,
    scan: Arc<dyn ScanTrigger>,
    scan_board: Arc<ScanBoard>,
    scan_lock: Arc<tokio::sync::Mutex<()>>,
    /// Limits how many images are decoded at once (it is memory-hungry), and in what order.
    pub(crate) decoding: Arc<crate::decoding::Decoding>,
    /// Extracted and resized comic pages (ADR 0012), bounded.
    pub(crate) page_cache: Arc<crate::pages::PageCache>,
    /// Metadata matching (providers). `None`: the routes that need it answer 503.
    matcher: Option<Arc<Matcher>>,
    match_trigger: MatchTrigger,
    /// Send to e-reader (ADR 0014). `None`: SMTP is not set up, the route answers 404.
    mail: Option<Arc<Mail>>,
    /// The LibreTranslate proxy (ADR 0020). `None`: not set up, the route answers 404.
    translator: Option<Arc<Translator>>,
    /// Held while the files of the library are hashed for KOReader: one job at a time.
    pub(crate) koreader_hashing: Arc<Semaphore>,
    /// Finding KOReader's places in EPUBs (ADR 0011): a few books at a time, and their spines.
    pub(crate) places: Arc<crate::places::Places>,
    /// Whose turn it is to look for duplicates: it compares a whole library, without a pause.
    pub(crate) duplicates: Arc<tokio::sync::Mutex<()>>,
    /// Limits how many dictionary lookups have a database open at once.
    dictionary_gate: Arc<Semaphore>,
    /// What one user may make the server ask the providers, which have quotas shared by
    /// everyone (ADR 0022): candidate searches, applied candidates (each may look the candidate
    /// up and downloads its cover) and candidate covers that are not cached.
    pub(crate) search_limiter: Arc<SendLimiter>,
    pub(crate) apply_limiter: Arc<SendLimiter>,
    pub(crate) cover_limiter: Arc<SendLimiter>,
    /// Imports a user may start or preview (ADR 0039): each reads a whole file and the library.
    pub(crate) import_limiter: Arc<SendLimiter>,
    /// The users an import is running for: one at a time.
    importing: Arc<Mutex<HashSet<i64>>>,
    /// Installing a dictionary (one at a time).
    dictionary_jobs: DictionaryJobs,
    /// "Follow the voice" (ADR 0040, level 2): its voice models and the jobs that align books.
    voice_models: VoiceModels,
    pub(crate) alignments: Alignments,
}

/// How many dictionary lookups may run at the same time, and how long one waits for its turn.
const DICTIONARY_LOOKUPS: usize = 4;
const DICTIONARY_WAIT: Duration = Duration::from_secs(5);
/// Candidate searches one user may make in [`SEARCH_WINDOW`].
pub const SEARCHES_PER_WINDOW: usize = 30;
pub const SEARCH_WINDOW: Duration = Duration::from_secs(5 * 60);
/// Candidates one user may apply in [`SEARCH_WINDOW`].
pub const APPLIES_PER_WINDOW: usize = 20;
/// Candidate covers one user may have fetched from the providers in [`SEARCH_WINDOW`]: a search
/// shows up to 20.
pub const COVER_FETCHES_PER_WINDOW: usize = 300;
/// Previews and imports one user may make in [`SEARCH_WINDOW`].
pub const IMPORTS_PER_WINDOW: usize = 30;

/// A user's turn to import, given back when dropped.
pub(crate) struct ImportTurn {
    running: Arc<Mutex<HashSet<i64>>>,
    user: i64,
}

impl Drop for ImportTurn {
    fn drop(&mut self) {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.user);
    }
}

impl AppState {
    /// `None` while an import of this user is running.
    pub(crate) fn import_turn(&self, user: i64) -> Option<ImportTurn> {
        let mut running = self
            .importing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        running.insert(user).then(|| ImportTurn {
            running: Arc::clone(&self.importing),
            user,
        })
    }

    pub fn new(db: Db) -> Self {
        Self::with_config(db, AuthConfig::default())
    }

    pub fn with_config(db: Db, config: AuthConfig) -> Self {
        let limiter = LoginLimiter::new(config.limiter.clone());
        let hasher = HashPool::new(config.hash_slots, config.hash_wait);
        Self {
            db,
            auth: Arc::new(AuthShared {
                config,
                limiter,
                hasher,
            }),
            setup_code: Arc::new(Mutex::new(None)),
            config_dir: Arc::new(PathBuf::from("/config")),
            scan: Arc::new(LoggingScanTrigger),
            scan_board: Arc::new(ScanBoard::new()),
            scan_lock: Arc::default(),
            decoding: Arc::new(crate::decoding::Decoding::new()),
            page_cache: Arc::new(crate::pages::PageCache::new()),
            matcher: None,
            match_trigger: MatchTrigger::new(),
            mail: None,
            translator: None,
            koreader_hashing: Arc::new(Semaphore::new(1)),
            places: Arc::new(crate::places::Places::new()),
            duplicates: Arc::default(),
            dictionary_gate: Arc::new(Semaphore::new(DICTIONARY_LOOKUPS)),
            search_limiter: Arc::new(SendLimiter::new(SEARCHES_PER_WINDOW, SEARCH_WINDOW)),
            apply_limiter: Arc::new(SendLimiter::new(APPLIES_PER_WINDOW, SEARCH_WINDOW)),
            cover_limiter: Arc::new(SendLimiter::new(COVER_FETCHES_PER_WINDOW, SEARCH_WINDOW)),
            import_limiter: Arc::new(SendLimiter::new(IMPORTS_PER_WINDOW, SEARCH_WINDOW)),
            importing: Arc::default(),
            dictionary_jobs: DictionaryJobs::new(),
            voice_models: VoiceModels::new(voice_catalogue()),
            alignments: Alignments::default(),
        }
    }

    /// Change how often one user may search the providers (tests).
    #[must_use]
    pub fn with_search_limit(mut self, searches: usize, window: Duration) -> Self {
        self.search_limiter = Arc::new(SendLimiter::new(searches, window));
        self
    }

    /// Change how often one user may apply a candidate (tests).
    #[must_use]
    pub fn with_apply_limit(mut self, applies: usize, window: Duration) -> Self {
        self.apply_limiter = Arc::new(SendLimiter::new(applies, window));
        self
    }

    /// Change how many candidate covers one user may have fetched (tests).
    #[must_use]
    pub fn with_cover_fetch_limit(mut self, fetches: usize, window: Duration) -> Self {
        self.cover_limiter = Arc::new(SendLimiter::new(fetches, window));
        self
    }

    /// The one-time code that the first-run setup asks for (see
    /// [`prepare_setup_code`](crate::prepare_setup_code)). Without one, setup is refused.
    #[must_use]
    pub fn with_setup_code(mut self, code: SetupCode) -> Self {
        self.setup_code = Arc::new(Mutex::new(Some(code)));
        self
    }

    /// Whether `given` is the setup code; `None` if there is no code.
    pub(crate) fn check_setup_code(&self, given: &str) -> Option<bool> {
        self.setup_code
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|code| code.matches(given))
    }

    /// Setup is done: forget the code and delete its file.
    pub(crate) fn retire_setup_code(&self) {
        let code = self
            .setup_code
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(code) = code {
            code.delete_file();
        }
    }

    /// Turn on "send to e-reader" with this mail setup (ADR 0014).
    #[must_use]
    pub fn with_mail(mut self, mail: Mail) -> Self {
        self.mail = Some(Arc::new(mail));
        self
    }

    pub(crate) fn mail(&self) -> Option<&Mail> {
        self.mail.as_deref()
    }

    /// Turn on `POST /api/v1/translate` with this LibreTranslate (ADR 0020).
    #[must_use]
    pub fn with_translator(mut self, translator: Translator) -> Self {
        self.translator = Some(Arc::new(translator));
        self
    }

    pub(crate) fn translator(&self) -> Option<&Translator> {
        self.translator.as_deref()
    }

    /// Download dictionaries from here instead of kaikki.org (tests): the address above the
    /// folder of each language.
    #[must_use]
    pub fn with_dictionary_source(mut self, base: &str) -> Self {
        self.dictionary_jobs = self.dictionary_jobs.with_source(base);
        self
    }

    /// The biggest dictionary file that is downloaded (default 8 GiB).
    #[must_use]
    pub fn with_dictionary_download_limit(mut self, bytes: u64) -> Self {
        self.dictionary_jobs = self.dictionary_jobs.with_max_download(bytes);
        self
    }

    /// Ask `probe` for the room of the config folder instead of the filesystem, and again every
    /// `every` downloaded bytes (tests).
    #[must_use]
    pub fn with_dictionary_space_probe(
        mut self,
        probe: impl Fn(&Path) -> Option<DiskSpace> + Send + Sync + 'static,
        every: u64,
    ) -> Self {
        self.dictionary_jobs = self
            .dictionary_jobs
            .with_space_probe(Arc::new(probe), every);
        self
    }

    /// Another catalogue of voice models (tests: small files of their own, from a local server).
    #[must_use]
    pub fn with_voice_catalogue(mut self, catalogue: Vec<VoiceSpec>) -> Self {
        self.voice_models = VoiceModels::new(catalogue);
        self
    }

    pub(crate) fn voice_models(&self) -> &VoiceModels {
        &self.voice_models
    }

    /// The free bytes of the filesystem a folder is on, if that can be known.
    pub(crate) fn free_space(&self, dir: &Path) -> Option<u64> {
        crate::dictionary_jobs::disk_space(dir).map(|s| s.free)
    }

    pub(crate) fn dictionary_jobs(&self) -> &DictionaryJobs {
        &self.dictionary_jobs
    }

    /// Stop a running dictionary job (at shutdown, so that the runtime does not wait for it).
    pub fn cancel_dictionary_job(&self) {
        self.dictionary_jobs.cancel();
    }

    /// A turn to look something up in a dictionary.
    pub(crate) async fn dictionary_slot(&self) -> Result<SemaphorePermit<'_>, ApiError> {
        tokio::time::timeout(DICTIONARY_WAIT, self.dictionary_gate.acquire())
            .await
            .map_err(|_| ApiError::busy(2))?
            .map_err(ApiError::internal)
    }

    /// The writable state folder (holds the database and `covers/`). Defaults to `/config`.
    #[must_use]
    pub fn with_config_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.config_dir = Arc::new(dir.into());
        self
    }

    /// The most disk the cache of comic pages (`<config>/cache/pages`) may use before the least
    /// recently used folders are deleted. Default 2 GiB.
    #[must_use]
    pub fn with_page_cache_limit(self, bytes: u64) -> Self {
        self.page_cache.set_limit(bytes);
        self
    }

    /// Where `POST /api/v1/libraries/{id}/scan` sends its requests. The default only logs.
    #[must_use]
    pub fn with_scan_trigger(mut self, trigger: Arc<dyn ScanTrigger>) -> Self {
        self.scan = trigger;
        self
    }

    /// The record of the scans that `GET /api/v1/libraries/{id}/scan` reports. Give the scanner
    /// task (and the [`ChannelScanTrigger`](crate::ChannelScanTrigger)) the same board.
    #[must_use]
    pub fn with_scan_lock(mut self, lock: Arc<tokio::sync::Mutex<()>>) -> Self {
        self.scan_lock = lock;
        self
    }

    /// Held by whoever runs the scans while one runs (and by the other jobs that must not run
    /// beside one).
    pub(crate) fn scan_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        self.scan_lock.clone()
    }

    pub fn with_scan_board(mut self, board: Arc<ScanBoard>) -> Self {
        self.scan_board = board;
        self
    }

    /// The metadata matcher (providers) the matching routes use. Without one, they answer 503
    /// `metadata_unavailable`.
    #[must_use]
    pub fn with_matcher(mut self, matcher: Arc<Matcher>) -> Self {
        self.matcher = Some(matcher);
        self
    }

    /// The trigger of the background matching job: the API pulls it when works change in a way
    /// that may need matching (the scan worker pulls it after each scan). Give the job the same
    /// trigger.
    #[must_use]
    pub fn with_match_trigger(mut self, trigger: MatchTrigger) -> Self {
        self.match_trigger = trigger;
        self
    }

    /// Ask the background matching job to look for works to match.
    pub(crate) fn trigger_matching(&self) {
        self.match_trigger.trigger();
    }

    pub(crate) fn matcher(&self) -> Option<&Matcher> {
        self.matcher.as_deref()
    }

    /// The matcher for a task that outlives the request.
    pub(crate) fn matcher_handle(&self) -> Option<std::sync::Arc<Matcher>> {
        self.matcher.clone()
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub(crate) fn scan_trigger(&self) -> &dyn ScanTrigger {
        &*self.scan
    }

    pub(crate) fn scan_board(&self) -> &ScanBoard {
        &self.scan_board
    }

    pub fn auth_config(&self) -> &AuthConfig {
        &self.auth.config
    }
}

/// Say that something a request only notes in passing could not be stored. Once a minute at most:
/// with a full disk that is every request.
pub(crate) fn not_noted(error: &db::Error) {
    use std::sync::atomic::{AtomicI64, Ordering};
    static SAID: AtomicI64 = AtomicI64::new(0);
    let now = unix_now();
    if (now - SAID.load(Ordering::Relaxed)).abs() >= 60 {
        SAID.store(now, Ordering::Relaxed);
        tracing::warn!(%error, "cannot note when a session or app password was last used, when a device synced, or what was worked out about a book");
    }
}

/// Seconds since the unix epoch.
pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The `since` of a sync, or 0 (everything) when a part cannot be told from it: `complete` (after a
/// change of access, or a restore of the database), and when it is more than an hour in the future. The
/// latter comes from an answer given while the server's clock was ahead; what changed since it was put
/// right would never reach the client.
pub(crate) fn sync_since(since: i64, complete: bool) -> i64 {
    if complete || since > unix_now() + 3600 {
        0
    } else {
        since
    }
}

/// The `server_time` to hand out in a sync answer: [`db::SYNC_MARGIN_SECS`] behind the clock, never
/// below 0. The database notes it first ([`db::history`]).
pub(crate) async fn sync_time(db: &Db) -> i64 {
    let time = db::sync_time();
    if let Err(e) = db::history::give_out(db, time).await {
        not_noted(&e);
    }
    time
}
