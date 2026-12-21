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
//! Applying a candidate ([`plan::patch_for`]) fills empty fields and overwrites unlocked ones,
//! never a field a person locked, downloads the cover unless it is locked, and records the
//! provider's record in `metadata_sources`. Library files are never touched.
//!
//! Nothing here reads the environment; the server passes the providers (`metadata::providers_from_env`)
//! and the settings in.

pub mod cover;
pub mod job;
pub mod plan;
pub mod ssrf;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use db::Db;
use db::matching::{MatchState, NewCandidate};
use db::works::WorkWithAuthors;
pub use metadata::{Candidate, MetadataProvider};
use metadata::{Kind, Query};

pub use cover::Downloaded;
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
    /// A provider failed; the job tries again at `retry_at` (unix seconds).
    Deferred {
        error: String,
        retry_at: i64,
        attempts: i64,
    },
    /// A forced run could not reach the providers; nothing was changed.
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
    /// Failures that may go away (rate limit, network).
    retryable: Vec<String>,
    /// Failures that will not (bad key, unreadable answer).
    permanent: Vec<String>,
    /// Calls that were answered (including "unknown book").
    answered: usize,
    retry_after: Option<Duration>,
}

impl Gathered {
    fn note<T>(&mut self, provider: &str, result: metadata::Result<T>, into: impl FnOnce(T)) {
        match result {
            Ok(value) => {
                self.answered += 1;
                into(value);
            }
            Err(metadata::Error::NotFound { .. }) => self.answered += 1,
            // Not a failure: this provider cannot do it, or there was nothing to look up.
            Err(metadata::Error::Unsupported { .. } | metadata::Error::InvalidInput(_)) => {}
            Err(e) => {
                tracing::warn!(provider, error = %e, "metadata provider failed");
                if let metadata::Error::RateLimited {
                    retry_after: Some(d),
                    ..
                } = &e
                {
                    self.retry_after = Some(self.retry_after.map_or(*d, |old| old.max(*d)));
                }
                if e.is_retryable() {
                    self.retryable.push(e.to_string());
                } else {
                    self.permanent.push(e.to_string());
                }
            }
        }
    }

    fn errors(&self) -> Vec<String> {
        self.retryable
            .iter()
            .chain(&self.permanent)
            .cloned()
            .collect()
    }

    /// Should the job try again later instead of asking a person?
    fn should_retry(&self) -> bool {
        !self.retryable.is_empty() || (self.answered == 0 && !self.permanent.is_empty())
    }
}

/// Finds and applies metadata for works.
pub struct Matcher {
    pub(crate) db: Db,
    config_dir: PathBuf,
    providers: Vec<Arc<dyn MetadataProvider>>,
    http: reqwest::Client,
    guard: CoverGuard,
    config: MatcherConfig,
    /// Candidates seen in searches, so a person can apply one that was never stored.
    seen: Mutex<Cache<Candidate>>,
    /// Covers fetched for the Inbox, so reloading the page does not download them again.
    covers: Mutex<Cache<Downloaded>>,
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
            http: cover::client(guard)?,
            guard,
            config,
            seen: Mutex::new(Cache::new(500)),
            covers: Mutex::new(Cache::new(48)),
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
        Ok(query)
    }

    /// Ask the providers. With `lookup_ids`, an ISBN or ASIN in `query` is looked up first and the
    /// search is skipped when that already gives a candidate over the threshold.
    async fn gather(&self, query: &Query, lookup_ids: bool) -> Gathered {
        let mut g = Gathered::default();
        let mut pool: Vec<Candidate> = Vec::new();
        let good = |c: &Candidate| metadata::score(query, c) >= self.config.threshold;

        let mut settled = false;
        if lookup_ids {
            'ids: for provider in &self.providers {
                if let Some(isbn) = &query.isbn {
                    let found = provider.lookup_isbn(isbn).await;
                    g.note(provider.name(), found, |c| pool.extend(c));
                    if pool.iter().any(&good) {
                        settled = true;
                        break 'ids;
                    }
                }
                if let Some(asin) = &query.asin {
                    let found = provider.lookup_asin(asin).await;
                    g.note(provider.name(), found, |c| pool.extend(c));
                    if pool.iter().any(&good) {
                        settled = true;
                        break 'ids;
                    }
                }
            }
        }
        if !settled && !query.title.trim().is_empty() {
            for provider in &self.providers {
                let found = provider.search(query).await;
                g.note(provider.name(), found, |list| pool.extend(list));
            }
        }

        let mut seen = std::collections::HashSet::new();
        pool.retain(|c| seen.insert((c.provider.clone(), c.external_id.clone())));
        g.ranked = metadata::rank(query, pool);
        g
    }

    /// Look a work up and apply the best candidate or send it to the Inbox. `force` also
    /// re-runs works that are already settled (a person asked); without it only works that are
    /// not matched yet are looked at.
    ///
    /// A provider failure is not an error: the outcome says so, and for a normal run the work
    /// is recorded as failed with a back-off ([`plan::backoff_secs`]) and tried again later.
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
        let g = self.gather(&query, true).await;

        if let Some(i) = plan::decide(&g.ranked, self.config.threshold, self.config.margin) {
            let (score, candidate) = g.ranked[i].clone();
            match self
                .apply_candidate(
                    &work,
                    &candidate,
                    f64::from(score),
                    MatchState::AutoMatched,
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
            let error = g.errors().join("; ");
            if force {
                return Ok(MatchOutcome::Failed { error });
            }
            let before = db::matching::get_match(&self.db, work_id)
                .await?
                .map_or(0, |m| m.attempts);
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
        let work = db::works::get(&self.db, work_id)
            .await?
            .ok_or(Error::NoSuchWork)?;
        self.require_lookups(work_id).await?;
        let mut query = self.query_for(&work).await?;
        let typed = title.is_some() || author.is_some();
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
        let g = self.gather(&query, !typed).await;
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
            errors: g.errors(),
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
        self.apply_candidate(&work, &candidate, score, MatchState::Confirmed, now)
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
        // The cover's address is at the provider: asking for it says which book this is.
        self.require_lookups(work_id).await.ok()?;
        if let Some(hit) = self
            .covers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(provider, external_id)
        {
            return Some(hit);
        }
        let candidate =
            match db::matching::candidate(&self.db, work_id, provider, external_id).await {
                Ok(Some(s)) => serde_json::from_str::<Candidate>(&s.candidate_json).ok(),
                _ => None,
            }
            .or_else(|| self.seen_candidate(provider, external_id).ok())?;
        for url in candidate.cover_urls.iter().take(2) {
            match cover::download(&self.http, self.guard, url, self.config.max_cover_bytes).await {
                Ok(image) => {
                    self.covers
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .put((provider.to_owned(), external_id.to_owned()), image.clone());
                    return Some(image);
                }
                Err(e) => tracing::debug!(provider, error = %e, "cannot fetch a candidate cover"),
            }
        }
        None
    }

    /// Apply `candidate` to the work: the patch of unlocked fields, the cover, the provider's
    /// record and the new match state (the stored candidates are no longer needed).
    async fn apply_candidate(
        &self,
        work: &WorkWithAuthors,
        candidate: &Candidate,
        score: f64,
        state: MatchState,
        now: i64,
    ) -> Result<ApplyReport> {
        let work_id = work.work.id;
        let locked = work.work.locked();
        let series_name = match work.work.series_id {
            Some(id) => db::works::series_name(&self.db, id).await?,
            None => None,
        };
        // `work` is a snapshot from before the provider calls, which took seconds: a person may
        // have locked fields since (or merged the work away). The lock list is read again under
        // the write lock, and that one wins.
        let patch = plan::patch_for(work, series_name.as_deref(), &locked, candidate);
        let changed = match db::edit::apply_unlocked(&self.db, work_id, &patch, now).await? {
            db::edit::PatchOutcome::Written(fields) => fields, // what was not locked meanwhile
            db::edit::PatchOutcome::WorkGone => {
                tracing::info!(
                    work_id,
                    "work disappeared while it was matched: nothing written"
                );
                return Err(Error::NoSuchWork);
            }
        };

        let mut cover_updated = false;
        if plan::cover_allowed(&locked) {
            for url in candidate.cover_urls.iter().take(3) {
                let image =
                    match cover::download(&self.http, self.guard, url, self.config.max_cover_bytes)
                        .await
                    {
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
                    &candidate.provider,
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
        }

        // The cover download can take a while too: do not write match state for a work that was
        // merged away meanwhile.
        if !db::works::exists(&self.db, work_id).await? {
            return Err(Error::NoSuchWork);
        }
        db::matching::upsert_source(
            &self.db,
            work_id,
            &candidate.provider,
            &candidate.external_id,
            &candidate_json(candidate),
            true,
            now,
        )
        .await?;
        db::matching::clear_candidates(&self.db, work_id).await?;
        db::matching::set_match(&self.db, work_id, state, Some(score), now).await?;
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
        cover_urls: if fresh.cover_urls.is_empty() {
            old.cover_urls
        } else {
            fresh.cover_urls
        },
        ..fresh
    }
}
