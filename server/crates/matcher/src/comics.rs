//! Manga metadata (ADR 0029): one AniList match per comic series, or per comic without one.
//!
//! The background job looks up the series that are due, one request each (the provider paces
//! them), and then fills every volume from the stored answer: new volumes need no new request.
//! Where things stand is in the database, so a restart carries on. A person's choice
//! ([`Matcher::apply_comic`], [`Matcher::no_match_comic`]) is for the whole series.

use std::sync::Arc;
use std::time::Duration;

use db::comics::{self, ComicMatch, Decision, Fill, Target};
use db::matching::MatchState;
use domain::manga::{self, Local};
use metadata::Candidate;
use metadata::providers::anilist::{self, AniList, Recommendation};
use tokio::task::JoinHandle;

use crate::job::{MatchTrigger, unix_now};
use crate::{
    Error, Identifier, Matcher, Result, ScoredCandidate, SearchResult, candidate_json, plan,
};

/// The longest the job sleeps without being asked.
const IDLE: Duration = Duration::from_secs(5 * 60);

/// How long the job leaves AniList alone after it could not be reached or failed as a whole.
const OUTAGE_PAUSE: Duration = Duration::from_secs(60);
/// How long the series that met it waits.
const OUTAGE_RETRY_SECS: i64 = 15 * 60;

/// What one lookup did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookedUp {
    /// An entry was sure enough and was applied to the works.
    Matched(String),
    /// Nothing was sure: the candidates are kept for Identify.
    Unsure,
    /// AniList could not answer: the series is tried again later. With `wait`, nothing else
    /// should be asked before.
    Failed {
        error: String,
        wait: Option<Duration>,
    },
    /// Nothing to do: the target is gone, or AniList is off or not to be asked.
    Skipped,
}

/// The recommendations of a comic's series.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComicSimilar {
    /// AniList's, closest first; `None` when the series has no match.
    pub items: Option<Vec<Recommendation>>,
    /// The id of the series' own entry.
    pub entry: Option<i64>,
    /// The answer is old and is asked for again.
    pub pending: bool,
}

fn fill_of(found: &ComicMatch) -> Fill {
    let candidate = found
        .candidate_json
        .as_deref()
        .filter(|_| found.is_matched())
        .and_then(|json| serde_json::from_str::<Candidate>(json).ok());
    match candidate {
        Some(c) => Fill {
            adult: anilist::is_adult(&c),
            country: anilist::country(&c),
            description: c.description,
            authors: c.authors,
            terms: c.genres.into_iter().chain(c.tags).collect(),
        },
        None => Fill::default(),
    }
}

fn scored(local: &Local, found: Vec<Candidate>) -> Vec<ScoredCandidate> {
    let mut out: Vec<ScoredCandidate> = found
        .into_iter()
        .map(|candidate| ScoredCandidate {
            score: manga::score(local, &anilist::rules_entry(&candidate)) as f32,
            candidate,
        })
        .collect();
    // Stable: AniList's order stays among equals.
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

impl Matcher {
    /// Use AniList for comics.
    #[must_use]
    pub fn with_anilist(mut self, anilist: Option<AniList>) -> Self {
        self.anilist = anilist.map(Arc::new);
        self
    }

    pub fn has_anilist(&self) -> bool {
        self.anilist.is_some()
    }

    /// The match a work belongs to, if it is a comic. Also with AniList off: what was stored is
    /// still filled in and can be decided about; only asking needs it.
    pub async fn comic_target(&self, work_id: i64) -> db::Result<Option<Target>> {
        comics::target_of(&self.db, work_id).await
    }

    async fn local(&self, target: Target, title: &str) -> db::Result<Local> {
        let files = comics::files(&self.db, target).await?;
        Ok(Local {
            title: title.to_owned(),
            authors: files.authors,
            max_volume: files.max_volume,
            max_chapter: files.max_chapter,
            series: matches!(target, Target::Series(_)),
        })
    }

    /// Fill every comic that is behind the match of its series. No network. Returns how many.
    pub async fn fill_comics(&self, now: i64) -> db::Result<usize> {
        let stale = comics::stale(&self.db).await?;
        for &work_id in &stale {
            let found = match comics::target_of(&self.db, work_id).await? {
                Some(target) => comics::get(&self.db, target).await?,
                None => None,
            };
            let fill = found.as_ref().map(fill_of).unwrap_or_default();
            comics::apply(&self.db, work_id, found.as_ref(), &fill, None, now).await?;
        }
        Ok(stale.len())
    }

    /// Fill the works of one target after a person decided, the work they chose it on included.
    async fn fill_target(
        &self,
        target: Target,
        work_id: i64,
        by: Option<i64>,
        now: i64,
    ) -> db::Result<()> {
        let found = comics::get(&self.db, target).await?;
        let fill = found.as_ref().map(fill_of).unwrap_or_default();
        let mut works = comics::works(&self.db, target).await?;
        if !works.contains(&work_id) {
            works.push(work_id);
        }
        for work in works {
            comics::apply(&self.db, work, found.as_ref(), &fill, by, now).await?;
        }
        Ok(())
    }

    /// Ask AniList about one series and decide. `force`: a person asked, and an earlier choice of
    /// a person may be replaced.
    pub async fn look_up_comic(&self, target: Target, force: bool, now: i64) -> Result<LookedUp> {
        let Some(provider) = &self.anilist else {
            return Ok(LookedUp::Skipped);
        };
        let Some(title) = comics::title_of(&self.db, target).await? else {
            return Ok(LookedUp::Skipped);
        };
        if !comics::lookups_allowed(&self.db, target).await? {
            return Ok(LookedUp::Skipped);
        }
        let found = match provider.search(&manga::search_title(&title)).await {
            Ok(found) => found,
            Err(metadata::Error::InvalidInput(_)) => Vec::new(),
            Err(e) => {
                // AniList being told to wait for, or out of reach, is not the series' fault:
                // no attempt is counted.
                let told = matches!(e, metadata::Error::RateLimited { .. });
                let outage = !told && e.is_retryable();
                let wait = match &e {
                    metadata::Error::RateLimited { retry_after, .. } => {
                        Some(retry_after.unwrap_or(OUTAGE_PAUSE))
                    }
                    _ => outage.then_some(OUTAGE_PAUSE),
                };
                if force {
                    return Ok(LookedUp::Failed {
                        error: e.to_string(),
                        wait,
                    });
                }
                let before = comics::get(&self.db, target)
                    .await?
                    .map_or(0, |m| m.attempts);
                let secs = match wait {
                    _ if outage => OUTAGE_RETRY_SECS,
                    Some(wait) => i64::try_from(wait.as_secs()).unwrap_or(3600).max(1),
                    None => plan::backoff_secs(before + 1, None),
                };
                let attempts =
                    comics::postpone(&self.db, target, &title, now + secs, wait.is_none()).await?;
                if attempts >= plan::MAX_ATTEMPTS {
                    self.decide_unsure(target, title, &[], now).await?;
                }
                return Ok(LookedUp::Failed {
                    error: e.to_string(),
                    wait,
                });
            }
        };
        // A person may have chosen while AniList was being asked.
        if !force
            && comics::get(&self.db, target)
                .await?
                .is_some_and(|m| matches!(m.state, MatchState::Confirmed | MatchState::NoMatch))
        {
            return Ok(LookedUp::Skipped);
        }
        let local = self.local(target, &title).await?;
        let entries: Vec<_> = found.iter().map(anilist::rules_entry).collect();
        let sure = manga::judge(&local, &entries).map(|i| found[i].clone());
        let kept = scored(&local, found);
        match sure {
            Some(candidate) => {
                let decision = Decision {
                    state: MatchState::AutoMatched,
                    external_id: Some(candidate.external_id.clone()),
                    score: Some(1.0),
                    candidate_json: Some(candidate_json(&candidate)),
                    title,
                };
                comics::decide(&self.db, target, &decision, &self.stored(&kept), now).await?;
                self.fill_comics(now).await?;
                Ok(LookedUp::Matched(candidate.external_id))
            }
            None => {
                // "Match again" that is not sure leaves an earlier decision as it was.
                let decided = comics::get(&self.db, target)
                    .await?
                    .is_some_and(|m| m.is_matched() || m.state == MatchState::NoMatch);
                if force && decided {
                    comics::replace_candidates(&self.db, target, &self.stored(&kept)).await?;
                } else {
                    self.decide_unsure(target, title, &kept, now).await?;
                }
                Ok(LookedUp::Unsure)
            }
        }
    }

    fn stored(&self, ranked: &[ScoredCandidate]) -> Vec<comics::Candidate> {
        ranked
            .iter()
            .filter(|c| c.score >= crate::MIN_CANDIDATE_SCORE)
            .take(self.config.max_candidates)
            .map(|c| comics::Candidate {
                provider: c.candidate.provider.clone(),
                external_id: c.candidate.external_id.clone(),
                score: f64::from(c.score),
                candidate_json: candidate_json(&c.candidate),
            })
            .collect()
    }

    async fn decide_unsure(
        &self,
        target: Target,
        title: String,
        ranked: &[ScoredCandidate],
        now: i64,
    ) -> db::Result<()> {
        let decision = Decision {
            state: MatchState::NeedsReview,
            external_id: None,
            score: ranked.first().map(|c| f64::from(c.score)),
            candidate_json: None,
            title,
        };
        comics::decide(&self.db, target, &decision, &self.stored(ranked), now).await?;
        // A match of an older title goes.
        self.fill_comics(now).await?;
        Ok(())
    }

    /// A search by hand for a comic: `title` and `author` default to the series' own.
    pub async fn search_comic(
        &self,
        work_id: i64,
        target: Target,
        title: Option<&str>,
        author: Option<&str>,
    ) -> Result<SearchResult> {
        self.require_lookups(work_id).await?;
        let Some(provider) = &self.anilist else {
            return Ok(SearchResult {
                candidates: Vec::new(),
                errors: vec![format!(
                    "{}: turned off ({})",
                    anilist::NAME,
                    anilist::SWITCH_ENV
                )],
            });
        };
        let own = comics::title_of(&self.db, target)
            .await?
            .ok_or(Error::NoSuchWork)?;
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map_or(own, str::to_owned);
        let mut local = self.local(target, &title).await?;
        if let Some(author) = author {
            local.authors = vec![author.trim().to_owned()];
        }
        let found = match provider.search(&manga::search_title(&title)).await {
            Ok(found) => found,
            Err(e) => {
                return Ok(SearchResult {
                    candidates: Vec::new(),
                    errors: vec![e.to_string()],
                });
            }
        };
        let candidates = scored(&local, found);
        self.remember(&candidates);
        Ok(SearchResult {
            candidates,
            errors: Vec::new(),
        })
    }

    /// The entry a person chose, for the whole series of `work_id`.
    pub async fn apply_comic(
        &self,
        work_id: i64,
        target: Target,
        external_id: &str,
        by: Option<Identifier>,
        now: i64,
    ) -> Result<()> {
        self.require_lookups(work_id).await?;
        let candidate = self.comic_candidate(target, external_id).await?;
        let title = comics::title_of(&self.db, target)
            .await?
            .ok_or(Error::NoSuchWork)?;
        let local = self.local(target, &title).await?;
        let decision = Decision {
            state: MatchState::Confirmed,
            external_id: Some(candidate.external_id.clone()),
            score: Some(manga::score(&local, &anilist::rules_entry(&candidate))),
            candidate_json: Some(candidate_json(&candidate)),
            title,
        };
        comics::decide(&self.db, target, &decision, &[], now).await?;
        self.fill_target(target, work_id, by.as_ref().map(|b| b.user_id), now)
            .await?;
        if let Some(by) = by {
            tracing::info!(
                work_id,
                user_id = by.user_id,
                username = %by.username,
                provider = anilist::NAME,
                "a comic series was identified"
            );
        }
        Ok(())
    }

    /// A person says the series of `work_id` has no match: what an earlier one filled goes.
    pub async fn no_match_comic(&self, work_id: i64, target: Target, now: i64) -> Result<()> {
        let title = comics::title_of(&self.db, target)
            .await?
            .ok_or(Error::NoSuchWork)?;
        let decision = Decision {
            state: MatchState::NoMatch,
            external_id: None,
            score: None,
            candidate_json: None,
            title,
        };
        comics::decide(&self.db, target, &decision, &[], now).await?;
        self.fill_target(target, work_id, None, now).await?;
        Ok(())
    }

    /// A candidate of this target: a stored one, or one of a recent search.
    pub(crate) async fn comic_candidate(
        &self,
        target: Target,
        external_id: &str,
    ) -> Result<Candidate> {
        let stored = comics::candidates(&self.db, target)
            .await?
            .into_iter()
            .find(|c| c.external_id == external_id)
            .and_then(|c| serde_json::from_str::<Candidate>(&c.candidate_json).ok());
        let current = match stored {
            Some(c) => Some(c),
            None => comics::get(&self.db, target)
                .await?
                .filter(|m| m.external_id.as_deref() == Some(external_id))
                .and_then(|m| m.candidate_json)
                .and_then(|json| serde_json::from_str(&json).ok()),
        };
        match current {
            Some(c) => Ok(c),
            None => self.seen_candidate(anilist::NAME, external_id),
        }
    }

    /// Is this candidate of the target an adult title? An unknown one is an error.
    pub async fn comic_is_adult(&self, target: Target, external_id: &str) -> Result<bool> {
        Ok(anilist::is_adult(
            &self.comic_candidate(target, external_id).await?,
        ))
    }

    /// What AniList recommends for the series of a comic. No network.
    pub async fn comic_similar(&self, target: Target, now: i64) -> db::Result<ComicSimilar> {
        let Some(found) = comics::get(&self.db, target)
            .await?
            .filter(ComicMatch::is_matched)
        else {
            return Ok(ComicSimilar::default());
        };
        let candidate = found
            .candidate_json
            .as_deref()
            .and_then(|json| serde_json::from_str::<Candidate>(json).ok());
        let pending = self.anilist.is_some()
            && found
                .fetched_at
                .is_none_or(|at| now >= at + comics::KEEP_SECS)
            && comics::lookups_allowed(&self.db, target).await?;
        if pending {
            comics::want_refresh(&self.db, found.id).await?;
            self.comic_wake.notify_one();
        }
        Ok(ComicSimilar {
            items: candidate.as_ref().map(anilist::recommendations),
            entry: found.external_id.as_deref().and_then(|id| id.parse().ok()),
            pending,
        })
    }

    /// Ask again for one answer somebody waits for. `Ok(None)`: nobody waits.
    pub async fn refresh_next_comic(&self, now: i64) -> Result<Option<LookedUp>> {
        let Some(provider) = &self.anilist else {
            return Ok(None);
        };
        let Some(found) = comics::next_refresh(&self.db).await? else {
            return Ok(None);
        };
        let Some(id) = found.external_id.as_deref().and_then(|id| id.parse().ok()) else {
            comics::refreshed(&self.db, found.id, None, now, false).await?;
            return Ok(Some(LookedUp::Skipped));
        };
        match provider.entry(id).await {
            Ok(fresh) => {
                // Adult now, or no longer: the ratings that were filled follow.
                let was = found
                    .candidate_json
                    .as_deref()
                    .and_then(|json| serde_json::from_str::<Candidate>(json).ok())
                    .is_some_and(|c| anilist::is_adult(&c));
                let refill = fresh.as_ref().is_some_and(|c| anilist::is_adult(c) != was);
                let json = fresh.as_ref().map(candidate_json);
                comics::refreshed(&self.db, found.id, json.as_deref(), now, refill).await?;
                if refill {
                    self.fill_comics(now).await?;
                }
                Ok(Some(LookedUp::Matched(id.to_string())))
            }
            Err(e @ metadata::Error::RateLimited { retry_after, .. }) => {
                Ok(Some(LookedUp::Failed {
                    wait: Some(retry_after.unwrap_or(Duration::from_secs(60))),
                    error: e.to_string(),
                }))
            }
            Err(e) => {
                // Try again in an hour, if somebody still looks.
                let at = now - comics::KEEP_SECS + 3600;
                comics::refreshed(&self.db, found.id, None, at, false).await?;
                Ok(Some(LookedUp::Failed {
                    error: e.to_string(),
                    wait: None,
                }))
            }
        }
    }
}

/// One round: fill what is behind, then look up (with `auto`) every series that is due, each at
/// most once. Returns how long AniList asked to be left alone, if it did.
pub async fn run_pending(matcher: &Matcher, auto: bool) -> db::Result<Option<Duration>> {
    matcher.fill_comics(unix_now()).await?;
    if !matcher.has_anilist() {
        return Ok(None);
    }
    let mut done = std::collections::HashSet::new();
    loop {
        // A page somebody looks at goes first.
        match matcher.refresh_next_comic(unix_now()).await {
            Ok(Some(LookedUp::Failed {
                wait: Some(wait), ..
            })) => return Ok(Some(wait)),
            Ok(Some(_)) => continue,
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "cannot refresh a comic's answer"),
        }
        if !auto {
            return Ok(None);
        }
        let now = unix_now();
        let next = comics::due(&matcher.db, now, 20)
            .await?
            .into_iter()
            .find(|t| !done.contains(t));
        let Some(target) = next else {
            return Ok(None);
        };
        done.insert(target);
        match matcher.look_up_comic(target, false, now).await {
            Ok(LookedUp::Failed {
                error,
                wait: Some(wait),
            }) => {
                tracing::info!(%error, "AniList is left alone for a while");
                return Ok(Some(wait));
            }
            Ok(outcome) => tracing::debug!(?target, ?outcome, "comic looked up"),
            Err(e) => {
                tracing::warn!(?target, error = %e, "comic matching failed");
                // Out of the way for a while; it may be gone.
                let title = comics::title_of(&matcher.db, target).await?;
                if let Some(title) = title {
                    let at = now + plan::backoff_secs(1, None);
                    if let Err(e) = comics::postpone(&matcher.db, target, &title, at, true).await {
                        tracing::debug!(error = %e, "cannot record the failure");
                    }
                }
            }
        }
    }
}

/// Start the job for comics. Without `auto` (`MOREADER_AUTO_MATCH=0`) it looks up nothing by
/// itself, but new volumes of series a person identified are still filled.
pub fn spawn(matcher: Arc<Matcher>, trigger: &MatchTrigger, auto: bool) -> JoinHandle<()> {
    let notify = trigger.comics();
    tokio::spawn(async move {
        loop {
            let held = run_pending(&matcher, auto).await.unwrap_or_else(|e| {
                tracing::warn!(error = %e, "cannot match comics");
                None
            });
            // Nothing is asked while AniList wants quiet; new volumes are still filled.
            if let Some(wait) = held {
                let quiet = tokio::time::sleep(wait.min(Duration::from_secs(3600)));
                tokio::pin!(quiet);
                loop {
                    tokio::select! {
                        () = &mut quiet => break,
                        () = notify.notified() => {
                            if let Err(e) = matcher.fill_comics(unix_now()).await {
                                tracing::warn!(error = %e, "cannot fill comics");
                            }
                        }
                    }
                }
                continue;
            }
            let wait = match comics::next_retry_at(&matcher.db).await {
                Ok(Some(at)) if auto => {
                    Duration::from_secs(u64::try_from((at - unix_now()).max(1)).unwrap_or(1))
                        .min(IDLE)
                }
                _ => IDLE,
            };
            tokio::select! {
                () = notify.notified() => {}
                () = matcher.comic_wake.notified() => {}
                () = tokio::time::sleep(wait) => {}
            }
        }
    })
}
