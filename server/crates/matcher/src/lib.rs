//! Metadata matching: find out which book a work is and fill in its metadata.
//!
//! [`Matcher`] holds the enabled providers and does the work:
//! - [`Matcher::match_work`]: look a work up (ISBN/ASIN first, then a title and author search
//!   across the providers), rank the candidates with `metadata::score`, apply the best one when
//!   it is good enough ([`MatcherConfig::threshold`] and a clear lead over the runner-up),
//!   otherwise keep the top candidates for a person to choose from (the Inbox).
//! - [`Matcher::search`]: a manual search with the words a person typed.
//! - [`Matcher::apply`]: apply the candidate a person chose.
//! - [`job`]: the background job that matches new works one at a time, after every library scan.
//!
//! One provider failing does not hold a work back: it is decided with what the others said, and
//! only deferred when nothing was learned about it. A provider that says "rate limited" is left
//! alone for a while, for all works ([`cooldown`]).
//!
//! Applying a candidate ([`plan::patch_for`]) fills empty fields and overwrites unlocked ones,
//! never a field a person locked, downloads the cover unless it is locked, and records the
//! provider's record in `metadata_sources`. Library files are never touched.
//!
//! Nothing here reads the environment; the server passes the providers (`metadata::providers_from_env`)
//! and the settings in.

pub mod chapters;
pub mod comics;
pub mod cooldown;
pub mod cover;
mod cover_cache;
pub mod fill;
pub mod job;
pub mod plan;
pub mod similar;
pub mod ssrf;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use db::Db;
use db::matching::{MatchState, NewCandidate};
use db::works::WorkWithAuthors;
use metadata::providers::anilist::AniList;
pub use metadata::{Candidate, MetadataProvider};
use metadata::{Kind, Query};

use cooldown::Cooldowns;
pub use cover::Downloaded;
use cover_cache::CoverCache;
pub use ssrf::CoverGuard;

/// Settings of the matcher.
#[derive(Debug, Clone)]
pub struct MatcherConfig {
    /// The score (0..=1) a candidate needs to be applied without asking.
    pub threshold: f32,
    /// How far the best candidate must be ahead of the best *different* book.
    pub margin: f32,
    /// How many candidates are kept for a work that needs review.
    pub max_candidates: usize,
    /// The biggest cover downloaded.
    pub max_cover_bytes: usize,
}

/// The default of `MOREADER_MATCH_THRESHOLD`.
pub const DEFAULT_THRESHOLD: f32 = 0.85;
/// Candidates scoring below this are not worth showing.
const MIN_CANDIDATE_SCORE: f32 = 0.2;

impl Default for MatcherConfig {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_THRESHOLD,
            margin: 0.05,
            max_candidates: 5,
            max_cover_bytes: cover::MAX_COVER_BYTES,
        }
    }
}

impl MatcherConfig {
    /// The default settings with the threshold from `MOREADER_MATCH_THRESHOLD` (`None` or empty:
    /// the default). It must be a number from 0 to 1.
    pub fn with_threshold(value: Option<&str>) -> std::result::Result<Self, String> {
        let mut config = Self::default();
        if let Some(text) = value.map(str::trim).filter(|v| !v.is_empty()) {
            let t: f32 = text
                .parse()
                .map_err(|_| format!("{text:?} is not a number between 0 and 1"))?;
            if !(0.0..=1.0).contains(&t) {
                return Err(format!("{text} is not between 0 and 1"));
            }
            config.threshold = t;
        }
        Ok(config)
    }
}

/// What can go wrong (provider failures are not errors: they are reported in the outcomes).
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no such work")]
    NoSuchWork,
    /// Every item of the work is in a library that opted out of lookups.
    #[error("online lookups are turned off for this library")]
    LookupsDisabled,
    /// The candidate is not stored and not in the recent searches: search again.
    #[error("candidate {provider}/{external_id} is not known (any more): search again")]
    CandidateGone {
        provider: String,
        external_id: String,
    },
    #[error(transparent)]
    Db(#[from] db::Error),
    #[error("cannot set up the HTTP client: {0}")]
    Http(#[from] reqwest::Error),
    /// The task that writes an applied candidate died (it panicked, or the server is stopping).
    #[error("the metadata could not be written: {0}")]
    Task(#[from] tokio::task::JoinError),
}

pub type Result<T> = std::result::Result<T, Error>;

/// A candidate with its score for the work.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoredCandidate {
    pub score: f32,
    pub candidate: Candidate,
}

/// The result of a manual search.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchResult {
    /// Best first.
    pub candidates: Vec<ScoredCandidate>,
    /// One line per provider that failed.
    pub errors: Vec<String>,
}

/// What [`Matcher::match_work`] did.
#[derive(Debug, Clone, PartialEq)]
pub enum MatchOutcome {
    /// A candidate was good enough and was applied (state `auto_matched`).
    Applied {
        provider: String,
        external_id: String,
        score: f32,
    },
    /// Nobody was sure: the best candidates are stored and the work is in the Inbox.
    NeedsReview {
        candidates: usize,
        best: Option<f32>,
    },
    /// No provider could answer; the job tries again at `retry_at` (unix seconds). `attempts`
    /// does not grow while a provider is cooling down and so was not asked.
    Deferred {
        error: String,
        retry_at: i64,
        attempts: i64,
    },
    /// A forced run got no answer from any provider; nothing was changed.
    Failed { error: String },
    /// The work is settled (confirmed, auto matched, in the Inbox or marked "no match") and the
    /// run was not forced.
    Skipped { state: MatchState },
    /// No provider is enabled.
    NoProviders,
    /// The work's libraries opted out of lookups: nothing was sent.
    LookupsDisabled,
    /// The work was deleted (merged into another) while the providers were asked; nothing was
    /// written for it.
    WorkGone,
}

/// The person who chose a candidate (ADR 0022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identifier {
    pub user_id: i64,
    pub username: String,
}

/// What [`Matcher::apply`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyReport {
    /// The fields that changed (lockable names).
    pub changed: Vec<&'static str>,
    pub cover_updated: bool,
}

/// A small insertion-ordered cache: the oldest entry goes when it is full.
struct Cache<V> {
    cap: usize,
    map: HashMap<(String, String), V>,
    order: VecDeque<(String, String)>,
}

impl<V: Clone> Cache<V> {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn put(&mut self, key: (String, String), value: V) {
        if self.map.insert(key.clone(), value).is_none() {
            self.order.push_back(key);
            while self.order.len() > self.cap {
                if let Some(old) = self.order.pop_front() {
                    self.map.remove(&old);
                }
            }
        }
    }

    fn get(&self, provider: &str, external_id: &str) -> Option<V> {
        self.map
            .get(&(provider.to_owned(), external_id.to_owned()))
            .cloned()
    }
}

/// What the providers answered for one query.
#[derive(Default)]
struct Gathered {
    /// Best first, no repeats.
    ranked: Vec<(f32, Candidate)>,
    /// One line per failed call, and per provider left out because it is cooling down.
    errors: Vec<String>,
    /// Searches that were answered (including "nothing found").
    searches_answered: usize,
    /// Searches that failed or were not sent because of a cooldown.
    searches_failed: usize,
    /// ISBN/ASIN lookups that were answered (including "unknown book").
    lookups_answered: usize,
    /// A call was made and failed.
    call_failed: bool,
    /// The longest wait asked for by a rate limit met now.
    retry_after: Option<Duration>,
    /// Providers that became rate limited during this query.
    limited: HashSet<&'static str>,
    /// When the first cooldown that was already running ends (unix seconds), if it made us
    /// leave a provider out.
    skipped_until: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operation {
    Lookup,
    Search,
}

impl Gathered {
    /// Is there too little to decide with, because of failures? A search that nobody answered
    /// leaves us knowing nothing, unless an ISBN/ASIN lookup found something. A lookup that
    /// only said "unknown" counts when no search could be made at all.
    fn should_retry(&self) -> bool {
        !self.errors.is_empty()
            && self.ranked.is_empty()
            && self.searches_answered == 0
            && (self.searches_failed > 0 || self.lookups_answered == 0)
    }
}

/// Finds and applies metadata for works.
pub struct Matcher {
    pub(crate) db: Db,
    config_dir: PathBuf,
    providers: Vec<Arc<dyn MetadataProvider>>,
    /// Rate-limited providers that are left alone for a while (not kept over a restart).
    cooldowns: Cooldowns,
    /// Providers the genre fill leaves alone (key refused, out of reach): until when, and how
    /// often in a row.
    blocks: Mutex<HashMap<&'static str, (i64, u32)>>,
    /// Pulled when a list of similar books is wanted.
    similar_wake: tokio::sync::Notify,
    /// AniList, for comics (ADR 0029).
    anilist: Option<Arc<AniList>>,
    /// Pulled when an old answer about a comic is wanted anew.
    comic_wake: Arc<tokio::sync::Notify>,
    http: reqwest::Client,
    guard: CoverGuard,
    config: MatcherConfig,
    /// Candidates seen in searches, so a person can apply one that was never stored.
    seen: Mutex<Cache<Candidate>>,
    /// Covers fetched for the Inbox, so reloading the page does not download them again.
    covers: CoverCache,
}

impl Matcher {
    /// `config_dir` is the server's writable state folder (covers go to `covers/` in it).
    pub fn new(
        db: Db,
        config_dir: impl Into<PathBuf>,
        providers: Vec<Arc<dyn MetadataProvider>>,
        config: MatcherConfig,
    ) -> Result<Self> {
        Self::with_cover_guard(db, config_dir, providers, config, CoverGuard::Strict)
    }

    /// Like [`Self::new`] with a weaker guard for cover downloads. **For tests**, which serve
    /// covers from a mock server on `127.0.0.1`; the server uses [`Self::new`].
    pub fn with_cover_guard(
        db: Db,
        config_dir: impl Into<PathBuf>,
        providers: Vec<Arc<dyn MetadataProvider>>,
        config: MatcherConfig,
        guard: CoverGuard,
    ) -> Result<Self> {
        Ok(Self {
            db,
            config_dir: config_dir.into(),
            providers,
            cooldowns: Cooldowns::default(),
            blocks: Mutex::default(),
            similar_wake: tokio::sync::Notify::new(),
            anilist: None,
            comic_wake: Arc::default(),
            http: cover::client(guard)?,
            guard,
            config,
            seen: Mutex::new(Cache::new(500)),
            covers: CoverCache::default(),
        })
    }

    pub fn config(&self) -> &MatcherConfig {
        &self.config
    }

    /// The names of the enabled providers.
    pub fn provider_names(&self) -> Vec<&'static str> {
        self.providers.iter().map(|p| p.name()).collect()
    }

    pub fn has_providers(&self) -> bool {
        !self.providers.is_empty()
    }

    fn remember(&self, candidates: &[ScoredCandidate]) {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        for c in candidates {
            seen.put(
                (
                    c.candidate.provider.clone(),
                    c.candidate.external_id.clone(),
                ),
                c.candidate.clone(),
            );
        }
    }

    /// Nothing about a work may leave the server if all its libraries opted out.
    async fn require_lookups(&self, work_id: i64) -> Result<()> {
        if db::matching::lookups_allowed(&self.db, work_id).await? {
            Ok(())
        } else {
            Err(Error::LookupsDisabled)
        }
    }

    /// What we know about the work, as a provider query.
    async fn query_for(&self, work: &WorkWithAuthors) -> Result<Query> {
        let items = db::items::for_work(&self.db, work.work.id).await?;
        let audio_only = !items.is_empty() && items.iter().all(|i| i.kind == db::ItemKind::Audio);
        let authors: Vec<&str> = work
            .authors
            .iter()
            .filter(|c| c.role == db::ContributorRole::Author)
            .map(|c| c.name.as_str())
            .collect();
        let mut query = Query::new(
            work.work.title.clone(),
            if audio_only {
                Kind::Audiobook
            } else {
                Kind::Ebook
            },
        );
        if !authors.is_empty() {
            query = query.author(authors.join("; "));
        }
        if let Some(isbn) = &work.work.isbn {
            query = query.isbn(isbn.clone());
        }
        if let Some(asin) = &work.work.asin {
            query = query.asin(asin.clone());
        }
        query.duration_secs = self.audio_length(work.work.id).await?;
        Ok(query)
    }

    /// The length of the audiobook of a work, when it has one length to speak of.
    async fn audio_length(&self, work_id: i64) -> Result<Option<u32>> {
        let lengths = db::chapters::audio_seconds(&self.db, work_id).await?;
        let mut known = lengths.iter().copied().flatten();
        let Some(first) = known.next() else {
            return Ok(None);
        };
        // Two editions of one book: no length stands for the work.
        if known.any(|other| (other - first).abs() > first * 0.01) {
            return Ok(None);
        }
        Ok(Some(first.round().clamp(0.0, f64::from(u32::MAX)) as u32))
    }

    /// May `provider` be asked now? If it is cooling down, note that it was left out.
    fn may_ask(
        &self,
        g: &mut Gathered,
        provider: &'static str,
        operation: Operation,
        now: i64,
    ) -> bool {
        let Some(until) = self.cooldowns.until(provider, now) else {
            return true;
        };
        if operation == Operation::Search {
            g.searches_failed += 1;
        }
        // One that became limited just now already has its line in `errors`.
        if !g.limited.contains(provider) {
            g.skipped_until = Some(g.skipped_until.map_or(until, |old| old.min(until)));
            let line = format!(
                "{provider}: rate limited, not asked again for {} s",
                until - now
            );
            if !g.errors.contains(&line) {
                tracing::debug!(
                    provider,
                    until,
                    "metadata provider is cooling down: skipped"
                );
                g.errors.push(line);
            }
        }
        false
    }

    /// Record what one call gave.
    fn note<T>(
        &self,
        g: &mut Gathered,
        (provider, operation): (&'static str, Operation),
        result: metadata::Result<T>,
        now: i64,
        into: impl FnOnce(T),
    ) {
        match result {
            // Not a failure: this provider cannot do it, or there was nothing to look up.
            Err(metadata::Error::Unsupported { .. } | metadata::Error::InvalidInput(_)) => {}
            Ok(_) | Err(metadata::Error::NotFound { .. }) => {
                self.cooldowns.answered(provider);
                match operation {
                    Operation::Lookup => g.lookups_answered += 1,
                    Operation::Search => g.searches_answered += 1,
                }
                if let Ok(value) = result {
                    into(value);
                }
            }
            Err(e) => {
                tracing::info!(provider, error = %e, "metadata provider failed");
                g.call_failed = true;
                if operation == Operation::Search {
                    g.searches_failed += 1;
                }
                if let metadata::Error::RateLimited { retry_after, .. } = &e {
                    let wait = self.cooldowns.rate_limited(provider, *retry_after, now);
                    g.retry_after = g.retry_after.max(Some(wait));
                    g.limited.insert(provider);
                }
                g.errors.push(e.to_string());
            }
        }
    }

    /// Ask the providers. With `lookup_ids`, an ISBN or ASIN in `query` is looked up first and the
    /// search is skipped when that already gives a candidate over the threshold.
    async fn gather(&self, query: &Query, lookup_ids: bool, now: i64) -> Gathered {
        let mut g = Gathered::default();
        let mut pool: Vec<Candidate> = Vec::new();
        let good = |c: &Candidate| {
            metadata::score(query, c) >= self.config.threshold
                && !metadata::score::held_back(query, c)
        };

        let mut settled = false;
        if lookup_ids {
            'ids: for provider in &self.providers {
                let call = (provider.name(), Operation::Lookup);
                if let Some(isbn) = &query.isbn
                    && self.may_ask(&mut g, call.0, call.1, now)
                {
                    let found = provider.lookup_isbn(isbn).await;
                    self.note(&mut g, call, found, now, |c| pool.extend(c));
                    if pool.iter().any(&good) {
                        settled = true;
                        break 'ids;
                    }
                }
                if let Some(asin) = &query.asin
                    && self.may_ask(&mut g, call.0, call.1, now)
                {
                    let found = provider.lookup_asin(asin).await;
                    self.note(&mut g, call, found, now, |c| pool.extend(c));
                    if pool.iter().any(&good) {
                        settled = true;
                        break 'ids;
                    }
                }
            }
        }
        if !settled && !query.title.trim().is_empty() {
            for provider in &self.providers {
                let call = (provider.name(), Operation::Search);
                if self.may_ask(&mut g, call.0, call.1, now) {
                    let found = provider.search(query).await;
                    self.note(&mut g, call, found, now, |list| pool.extend(list));
                }
            }
        }

        let mut seen = HashSet::new();
        pool.retain(|c| seen.insert((c.provider.clone(), c.external_id.clone())));
        g.ranked = metadata::rank(query, pool);
        g
    }

    /// Look a work up and apply the best candidate or send it to the Inbox. `force` also
    /// re-runs works that are already settled (a person asked); without it only works that are
    /// not matched yet are looked at.
    ///
    /// A provider failure is not an error. The work is decided with what the other providers
    /// said; only when there is nothing to go on does the outcome say so, and for a normal run
    /// the work is recorded as failed with a back-off ([`plan::backoff_secs`]) and tried again
    /// later.
    pub async fn match_work(&self, work_id: i64, force: bool, now: i64) -> Result<MatchOutcome> {
        let work = db::works::get(&self.db, work_id)
            .await?
            .ok_or(Error::NoSuchWork)?;
        if !force
            && let Some(m) = db::matching::get_match(&self.db, work_id).await?
            && m.state != MatchState::Unmatched
        {
            return Ok(MatchOutcome::Skipped { state: m.state });
        }
        if self.providers.is_empty() {
            return Ok(MatchOutcome::NoProviders);
        }
        if !db::matching::lookups_allowed(&self.db, work_id).await? {
            return Ok(MatchOutcome::LookupsDisabled);
        }

        let query = self.query_for(&work).await?;
        let g = self.gather(&query, true, now).await;

        let held_back = |c: &Candidate| metadata::score::held_back(&query, c);
        if let Some(i) = plan::decide(
            &g.ranked,
            self.config.threshold,
            self.config.margin,
            held_back,
        ) {
            let (score, candidate) = g.ranked[i].clone();
            match self
                .apply_candidate(
                    &work,
                    &candidate,
                    f64::from(score),
                    MatchState::AutoMatched,
                    None,
                    &g.ranked.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>(),
                    now,
                )
                .await
            {
                Ok(_) => {}
                // Merged into another work while we were talking to the providers.
                Err(Error::NoSuchWork) => return Ok(MatchOutcome::WorkGone),
                Err(e) => return Err(e),
            }
            return Ok(MatchOutcome::Applied {
                provider: candidate.provider,
                external_id: candidate.external_id,
                score,
            });
        }

        if g.should_retry() {
            let error = g.errors.join("; ");
            if force {
                return Ok(MatchOutcome::Failed { error });
            }
            let before = db::matching::get_match(&self.db, work_id)
                .await?
                .map_or(0, |m| m.attempts);
            // A provider that was cooling down has not had its say: wait for it without
            // counting an attempt, or works would reach the Inbox without ever being asked.
            if let Some(until) = g.skipped_until {
                let retry_at = if g.call_failed {
                    until.min(now + plan::backoff_secs(before + 1, None))
                } else {
                    until
                };
                let attempts =
                    db::matching::postpone(&self.db, work_id, &error, retry_at, now).await?;
                return Ok(MatchOutcome::Deferred {
                    error,
                    retry_at,
                    attempts,
                });
            }
            let wait = plan::backoff_secs(before + 1, g.retry_after);
            let attempts =
                db::matching::record_failure(&self.db, work_id, &error, now + wait, now).await?;
            if attempts < plan::MAX_ATTEMPTS {
                return Ok(MatchOutcome::Deferred {
                    error,
                    retry_at: now + wait,
                    attempts,
                });
            }
            tracing::warn!(
                work_id,
                attempts,
                "giving up on automatic matching: needs review"
            );
        }

        let kept: Vec<ScoredCandidate> = g
            .ranked
            .into_iter()
            .filter(|(s, _)| *s >= MIN_CANDIDATE_SCORE)
            .take(self.config.max_candidates)
            .map(|(score, candidate)| ScoredCandidate { score, candidate })
            .collect();
        self.remember(&kept);
        let stored: Vec<NewCandidate> = kept
            .iter()
            .map(|c| NewCandidate {
                provider: c.candidate.provider.clone(),
                external_id: c.candidate.external_id.clone(),
                score: f64::from(c.score),
                candidate_json: candidate_json(&c.candidate),
            })
            .collect();
        db::matching::replace_candidates(&self.db, work_id, &stored).await?;
        let best = kept.first().map(|c| c.score);
        db::matching::set_match(
            &self.db,
            work_id,
            MatchState::NeedsReview,
            best.map(f64::from),
            now,
        )
        .await?;
        Ok(MatchOutcome::NeedsReview {
            candidates: kept.len(),
            best,
        })
    }

    /// A manual search for a work: `title` and `author` default to the work's own. Nothing is
    /// stored (searching changes no state), but the results can be applied with [`Self::apply`]
    /// for a while.
    pub async fn search(
        &self,
        work_id: i64,
        title: Option<&str>,
        author: Option<&str>,
    ) -> Result<SearchResult> {
        self.search_with_isbn(work_id, title, author, None).await
    }

    /// Like [`Self::search`], with an ISBN a person typed (an ISBN-13): it is looked up first,
    /// and the title and author search runs when that finds nothing good enough.
    pub async fn search_with_isbn(
        &self,
        work_id: i64,
        title: Option<&str>,
        author: Option<&str>,
        isbn: Option<&str>,
    ) -> Result<SearchResult> {
        let work = db::works::get(&self.db, work_id)
            .await?
            .ok_or(Error::NoSuchWork)?;
        self.require_lookups(work_id).await?;
        let mut query = self.query_for(&work).await?;
        let typed = title.is_some() || author.is_some() || isbn.is_some();
        if let Some(t) = title.map(str::trim).filter(|t| !t.is_empty()) {
            query.title = t.to_owned();
        }
        if let Some(a) = author {
            query.author = Some(a.trim().to_owned()).filter(|a| !a.is_empty());
        }
        if typed {
            // The person is looking for something else than what the files say.
            query.isbn = None;
            query.asin = None;
        }
        if let Some(isbn) = isbn {
            query.isbn = Some(isbn.to_owned());
        }
        // The work's own identifiers are looked up when nothing was typed; a typed ISBN always is.
        let lookup_ids = !typed || isbn.is_some();
        let g = self.gather(&query, lookup_ids, job::unix_now()).await;
        let candidates: Vec<ScoredCandidate> = g
            .ranked
            .iter()
            .take(self.config.max_candidates * 4)
            .map(|(score, candidate)| ScoredCandidate {
                score: *score,
                candidate: candidate.clone(),
            })
            .collect();
        self.remember(&candidates);
        Ok(SearchResult {
            candidates,
            errors: g.errors,
        })
    }

    /// The candidate a person chose: take it from the stored candidates or the recent searches,
    /// refresh it from its provider when that can be done (an ASIN or ISBN lookup that returns
    /// the same record), apply it and mark the work `confirmed`.
    pub async fn apply(
        &self,
        work_id: i64,
        provider: &str,
        external_id: &str,
        now: i64,
    ) -> Result<ApplyReport> {
        self.apply_for(work_id, provider, external_id, None, now)
            .await
    }

    /// [`Self::apply`] with who chose: it is recorded on the work and logged, together with the
    /// change itself.
    pub async fn apply_for(
        &self,
        work_id: i64,
        provider: &str,
        external_id: &str,
        by: Option<Identifier>,
        now: i64,
    ) -> Result<ApplyReport> {
        let work = db::works::get(&self.db, work_id)
            .await?
            .ok_or(Error::NoSuchWork)?;
        self.require_lookups(work_id).await?;
        let stored = db::matching::candidate(&self.db, work_id, provider, external_id).await?;
        let candidate =
            match stored.and_then(|s| serde_json::from_str::<Candidate>(&s.candidate_json).ok()) {
                Some(c) => c,
                None => self.seen_candidate(provider, external_id)?,
            };
        let candidate = self.refreshed(candidate).await;
        // A person chose it: the state is "confirmed", the score says how well it fits.
        let query = self.query_for(&work).await?;
        let score = f64::from(metadata::score(&query, &candidate));
        // What other providers said about the same book: for the genres (ADR 0026).
        let others: Vec<Candidate> = db::matching::candidates(&self.db, work_id)
            .await?
            .into_iter()
            .filter_map(|s| serde_json::from_str(&s.candidate_json).ok())
            .collect();
        self.apply_candidate(
            &work,
            &candidate,
            score,
            MatchState::Confirmed,
            by,
            &others,
            now,
        )
        .await
    }

    fn seen_candidate(&self, provider: &str, external_id: &str) -> Result<Candidate> {
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(provider, external_id)
            .ok_or_else(|| Error::CandidateGone {
                provider: provider.to_owned(),
                external_id: external_id.to_owned(),
            })
    }

    /// Ask the candidate's provider for a fresh copy when it can be found again: by ASIN when the
    /// id is the ASIN (Audnexus), else by ISBN, accepting only the record with the same id.
    /// Anything else, or a failure, keeps the candidate as it is.
    async fn refreshed(&self, candidate: Candidate) -> Candidate {
        let Some(provider) = self
            .providers
            .iter()
            .find(|p| p.name() == candidate.provider)
        else {
            return candidate;
        };
        let now = job::unix_now();
        if self.cooldowns.until(provider.name(), now).is_some() {
            return candidate;
        }
        let lookup = match (&candidate.asin, &candidate.isbn13) {
            (Some(asin), _) if *asin == candidate.external_id => provider.lookup_asin(asin).await,
            (_, Some(isbn)) => provider.lookup_isbn(isbn).await,
            _ => return candidate,
        };
        match lookup {
            Ok(Some(fresh)) if fresh.external_id == candidate.external_id => {
                merge_fresh(candidate, fresh)
            }
            Ok(_) => candidate,
            Err(e) => {
                if let metadata::Error::RateLimited { retry_after, .. } = &e {
                    self.cooldowns
                        .rate_limited(provider.name(), *retry_after, now);
                }
                tracing::debug!(provider = %candidate.provider, error = %e, "cannot refresh the candidate");
                candidate
            }
        }
    }

    /// The cover image of a candidate (for the Inbox: the browser never contacts the providers).
    /// `None` when the candidate is unknown, has no cover or the cover cannot be downloaded.
    pub async fn candidate_cover(
        &self,
        work_id: i64,
        provider: &str,
        external_id: &str,
    ) -> Option<Downloaded> {
        self.candidate_cover_admitted(work_id, provider, external_id, || {
            Ok::<(), std::convert::Infallible>(())
        })
        .await
        .ok()
        .flatten()
    }

    /// [`Self::candidate_cover`] with a say before the picture is fetched from the provider:
    /// `admit` is asked only then (not for a cached one, nor when there is nothing to fetch),
    /// and its refusal is the answer.
    pub async fn candidate_cover_admitted<E>(
        &self,
        work_id: i64,
        provider: &str,
        external_id: &str,
        admit: impl FnOnce() -> std::result::Result<(), E>,
    ) -> std::result::Result<Option<Downloaded>, E> {
        // The cover's address is at the provider: asking for it says which book this is.
        if self.require_lookups(work_id).await.is_err() {
            return Ok(None);
        }
        if let Some(hit) = self.covers.get(provider, external_id) {
            return Ok(Some(hit));
        }
        let mut candidate =
            match db::matching::candidate(&self.db, work_id, provider, external_id).await {
                Ok(Some(s)) => serde_json::from_str::<Candidate>(&s.candidate_json).ok(),
                _ => None,
            }
            .or_else(|| self.seen_candidate(provider, external_id).ok());
        if candidate.is_none()
            && provider == metadata::providers::anilist::NAME
            && let Ok(Some(target)) = self.comic_target(work_id).await
        {
            candidate = self.comic_candidate(target, external_id).await.ok();
        }
        let Some(candidate) = candidate else {
            return Ok(None);
        };
        // With AniList off nothing is fetched from it either.
        if candidate.cover_urls.is_empty()
            || (provider == metadata::providers::anilist::NAME && self.anilist.is_none())
        {
            return Ok(None);
        }
        admit()?;
        for url in candidate.cover_urls.iter().take(2) {
            match cover::download(&self.http, self.guard, url, self.config.max_cover_bytes).await {
                Ok(image) => {
                    self.covers.put(provider, external_id, image.clone());
                    return Ok(Some(image));
                }
                Err(e) => tracing::debug!(provider, error = %e, "cannot fetch a candidate cover"),
            }
        }
        Ok(None)
    }

    /// Apply `candidate` to the work: the patch of unlocked fields, the provider's record, the new
    /// match state (the stored candidates are no longer needed) and who chose it, all at once;
    /// then the cover.
    #[allow(clippy::too_many_arguments)]
    async fn apply_candidate(
        &self,
        work: &WorkWithAuthors,
        candidate: &Candidate,
        score: f64,
        state: MatchState,
        by: Option<Identifier>,
        others: &[Candidate],
        now: i64,
    ) -> Result<ApplyReport> {
        let locked = work.work.locked();
        let series_name = match work.work.series_id {
            Some(id) => db::works::series_name(&self.db, id).await?,
            None => None,
        };
        // `work` is a snapshot from before the provider calls, which took seconds: a person may
        // have locked fields since (or merged the work away). The lock list is read again under
        // the write lock, and that one wins.
        let write = Write {
            db: self.db.clone(),
            config_dir: self.config_dir.clone(),
            http: self.http.clone(),
            guard: self.guard,
            max_cover_bytes: self.config.max_cover_bytes,
            work_id: work.work.id,
            patch: plan::patch_for(work, series_name.as_deref(), &locked, candidate),
            applied: db::edit::AppliedCandidate {
                provider: candidate.provider.clone(),
                external_id: candidate.external_id.clone(),
                raw_json: candidate_json(candidate),
                state,
                score,
                identified_by: by.as_ref().map(|b| b.user_id),
                terms: fill::by_provider(std::iter::once(candidate).chain(others.iter().filter(
                    |o| o.provider != candidate.provider && plan::same_book(o, candidate),
                ))),
            },
            cover_urls: if plan::cover_allowed(&locked) {
                candidate.cover_urls.iter().take(3).cloned().collect()
            } else {
                Vec::new()
            },
            by,
            now,
        };
        // In a task of its own: a caller that goes away (a dropped connection) cannot stop it
        // between the change and its log line, or before the cover.
        tokio::spawn(write.run()).await?
    }
}

/// Everything [`Matcher::apply_candidate`] writes, owned so that it can run in its own task.
struct Write {
    db: Db,
    config_dir: PathBuf,
    http: reqwest::Client,
    guard: CoverGuard,
    max_cover_bytes: usize,
    work_id: i64,
    patch: db::edit::WorkPatch,
    applied: db::edit::AppliedCandidate,
    /// Empty when the cover is locked.
    cover_urls: Vec<String>,
    by: Option<Identifier>,
    now: i64,
}

impl Write {
    async fn run(self) -> Result<ApplyReport> {
        let work_id = self.work_id;
        let changed = match db::edit::apply_candidate(
            &self.db,
            work_id,
            &self.patch,
            &self.applied,
            self.now,
        )
        .await?
        {
            db::edit::PatchOutcome::Written(fields) => fields, // what was not locked meanwhile
            db::edit::PatchOutcome::WorkGone => {
                tracing::info!(
                    work_id,
                    "work disappeared while it was matched: nothing written"
                );
                return Err(Error::NoSuchWork);
            }
        };
        if let Some(by) = &self.by {
            tracing::info!(
                work_id,
                user_id = by.user_id,
                username = %by.username,
                provider = %self.applied.provider,
                "a book was identified"
            );
        }

        let mut cover_updated = false;
        for url in &self.cover_urls {
            let image =
                match cover::download(&self.http, self.guard, url, self.max_cover_bytes).await {
                    Ok(image) => image,
                    Err(e) => {
                        tracing::debug!(work_id, error = %e, "cover not downloaded");
                        continue;
                    }
                };
            // The cover lock is checked again under the write lock, after the download.
            match db::covers::store_cover_unless_locked(
                &self.db,
                &self.config_dir,
                work_id,
                &image.bytes,
                image.mime,
                &self.applied.provider,
            )
            .await
            {
                Ok(Some(_)) => {
                    cover_updated = true;
                    break;
                }
                // Locked (or merged away) while the image was downloading.
                Ok(None) => break,
                Err(e) => tracing::warn!(work_id, error = %e, "cover not stored"),
            }
        }
        Ok(ApplyReport {
            changed,
            cover_updated,
        })
    }
}

/// The candidate as stored in `metadata_sources.raw_json` and `match_candidates`.
fn candidate_json(candidate: &Candidate) -> String {
    serde_json::to_string(candidate).expect("a candidate always serialises")
}

/// `fresh` with whatever it lacks taken from `old`.
fn merge_fresh(old: Candidate, fresh: Candidate) -> Candidate {
    Candidate {
        subtitle: fresh.subtitle.or(old.subtitle),
        authors: if fresh.authors.is_empty() {
            old.authors
        } else {
            fresh.authors
        },
        narrators: if fresh.narrators.is_empty() {
            old.narrators
        } else {
            fresh.narrators
        },
        series: fresh.series.or(old.series),
        series_index: fresh.series_index.or(old.series_index),
        description: fresh.description.or(old.description),
        language: fresh.language.or(old.language),
        published_year: fresh.published_year.or(old.published_year),
        isbn10: fresh.isbn10.or(old.isbn10),
        isbn13: fresh.isbn13.or(old.isbn13),
        asin: fresh.asin.or(old.asin),
        page_count: fresh.page_count.or(old.page_count),
        duration_secs: fresh.duration_secs.or(old.duration_secs),
        genres: if fresh.genres.is_empty() {
            old.genres
        } else {
            fresh.genres
        },
        tags: if fresh.tags.is_empty() {
            old.tags
        } else {
            fresh.tags
        },
        cover_urls: if fresh.cover_urls.is_empty() {
            old.cover_urls
        } else {
            fresh.cover_urls
        },
        ..fresh
    }
}
