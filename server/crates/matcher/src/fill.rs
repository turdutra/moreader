//! The one-off fill of genres and tags for books that were already there (ADR 0026): first from
//! the stored provider records, then, where those had nothing, by asking the providers again,
//! one book at a time. Where it is stands in the `genre_backfill` table, so it survives
//! restarts. It never touches `work_match`: no match attempt is used.

use db::Db;
use domain::genre::Source;
use metadata::Candidate;

use crate::{Matcher, plan};

/// Failed tries after which a book is left as it is.
const MAX_ASKS: i64 = 3;
/// How long a provider that refused the key is left alone by the fill.
pub(crate) const REFUSED_SECS: i64 = 6 * 60 * 60;
/// The first wait for a provider that cannot be reached or fails as a whole; it doubles each
/// time, up to a day.
const DOWN_SECS: i64 = 15 * 60;
/// The first wait for a book whose answer was bad; four times longer the next time.
const BOOK_RETRY_SECS: i64 = 60 * 60;
const DAY_SECS: i64 = 86_400;

/// The fill's requests a day, well below each provider's quota (Google Books: 1000).
pub fn daily_budget(provider: &str) -> i64 {
    match provider {
        "hardcover" | "openlibrary" => 1000,
        "audnexus" => 500,
        _ => 300,
    }
}

/// The genres, subjects and tags of a candidate. Records stored before candidates had the lists
/// are read from their raw form.
pub(crate) fn terms_of(candidate: &Candidate) -> Vec<String> {
    let (genres, tags) = if candidate.genres.is_empty() && candidate.tags.is_empty() {
        metadata::terms::from_raw(&candidate.provider, &candidate.raw)
    } else {
        (candidate.genres.clone(), candidate.tags.clone())
    };
    genres.into_iter().chain(tags).collect()
}

/// The terms of several candidates, by provider.
pub(crate) fn by_provider<'a>(
    candidates: impl IntoIterator<Item = &'a Candidate>,
) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for candidate in candidates {
        let terms = terms_of(candidate);
        if terms.is_empty() {
            continue;
        }
        match out.iter_mut().find(|(p, _)| *p == candidate.provider) {
            Some((_, list)) => {
                for term in terms {
                    if !list.contains(&term) {
                        list.push(term);
                    }
                }
            }
            None => out.push((candidate.provider.clone(), terms)),
        }
    }
    out
}

fn sources(list: Vec<(String, Vec<String>)>) -> Vec<(Source, Vec<String>)> {
    list.into_iter()
        .filter_map(|(provider, terms)| Some((Source::parse(&provider)?, terms)))
        .collect()
}

/// The applied records of a work that are about the same book as the latest one: an earlier
/// match that was wrong does not come back.
async fn applied(db: &Db, work_id: i64) -> db::Result<Vec<Candidate>> {
    let mut records = db::matching::sources(db, work_id).await?;
    records.retain(|s| s.applied_at.is_some());
    records.sort_by_key(|s| std::cmp::Reverse((s.applied_at, s.id)));
    let mut records = records
        .into_iter()
        .filter_map(|s| serde_json::from_str::<Candidate>(&s.raw_json).ok());
    let Some(latest) = records.next() else {
        return Ok(Vec::new());
    };
    let mut same: Vec<Candidate> = records.filter(|c| plan::same_book(c, &latest)).collect();
    same.insert(0, latest);
    Ok(same)
}

/// Fill the works that still wait for their stored records to be read. No network. Returns how
/// many were done; an interrupted run carries on with the rest.
pub async fn from_records(db: &Db, now: i64) -> db::Result<usize> {
    let ids = db::genres::pending_local(db).await?;
    for id in &ids {
        // Newest first: the latest record of each provider is the one that counts.
        let mut records = applied(db, *id).await?;
        let mut seen = Vec::new();
        records.retain(|c| {
            let new = !seen.contains(&c.provider);
            seen.push(c.provider.clone());
            new
        });
        db::genres::finish_local(db, *id, &sources(by_provider(&records)), now).await?;
        tokio::task::yield_now().await;
    }
    Ok(ids.len())
}

/// What [`Matcher::ask_next_genres`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Nothing is waiting (or no provider is enabled).
    Idle,
    /// Not now: books wait to be matched, which the matching job sees to.
    Busy,
    /// Not yet: the last request was a moment ago.
    Paced,
    /// One book was finished.
    Done(i64),
    /// A provider could not be asked: the book stays for later.
    Later(i64),
}

/// How one provider took the questions about one book.
enum Answer {
    Answered,
    /// Not to be asked before then: rate limited, out of budget, key refused, out of reach.
    Blocked(i64),
    Failed,
}

impl Matcher {
    /// Ask `provider` about a book whose records are `records`.
    #[allow(clippy::too_many_arguments)]
    async fn ask_one(
        &self,
        provider: &dyn metadata::MetadataProvider,
        records: &[Candidate],
        isbn: Option<&str>,
        asin: Option<&str>,
        found: &mut Vec<Candidate>,
        now: i64,
    ) -> db::Result<Answer> {
        let name = provider.name();
        if let Some(until) = self.cooldowns.until(name, now) {
            return Ok(Answer::Blocked(until));
        }
        if let Some(until) = self.fill_blocked(name, now) {
            return Ok(Answer::Blocked(until));
        }
        enum Question<'a> {
            Record(&'a str),
            Isbn(&'a str),
            Asin(&'a str),
        }
        let questions = records
            .iter()
            .filter(|c| c.provider == name)
            .map(|c| Question::Record(&c.external_id))
            .chain(isbn.map(Question::Isbn))
            .chain(asin.map(Question::Asin));
        let mut failed = false;
        for question in questions {
            let day = now.div_euclid(DAY_SECS);
            if db::genres::requests_on(&self.db, name, day).await? >= daily_budget(name) {
                return Ok(Answer::Blocked((day + 1) * DAY_SECS));
            }
            let answer = match question {
                Question::Record(id) => provider.lookup_record(id).await,
                Question::Isbn(isbn) => provider.lookup_isbn(isbn).await,
                Question::Asin(asin) => provider.lookup_asin(asin).await,
            };
            // What a provider cannot do made no request.
            if !matches!(
                answer,
                Err(metadata::Error::Unsupported { .. } | metadata::Error::InvalidInput(_))
            ) {
                db::genres::count_request(&self.db, name, now).await?;
            }
            match answer {
                Ok(candidate) => {
                    self.fill_reached(name);
                    found.extend(candidate);
                }
                Err(metadata::Error::NotFound { .. }) => self.fill_reached(name),
                Err(metadata::Error::Unsupported { .. } | metadata::Error::InvalidInput(_)) => {}
                Err(metadata::Error::RateLimited { retry_after, .. }) => {
                    let wait = self.cooldowns.rate_limited(name, retry_after, now);
                    let wait = i64::try_from(wait.as_secs()).unwrap_or(DAY_SECS);
                    return Ok(Answer::Blocked(now + wait.max(1)));
                }
                Err(e @ metadata::Error::Auth { .. }) => {
                    tracing::warn!(provider = name, error = %e, "the provider refuses the key");
                    let until = self.block_fill(name, now, |_| REFUSED_SECS);
                    return Ok(Answer::Blocked(until));
                }
                // The network or the provider as a whole: no fault of the book's.
                Err(e) if e.is_retryable() || matches!(e, metadata::Error::Api { .. }) => {
                    tracing::debug!(provider = name, error = %e, "the provider is out of reach");
                    let until = self.block_fill(name, now, |before| {
                        (DOWN_SECS << before.min(7)).min(DAY_SECS)
                    });
                    return Ok(Answer::Blocked(until));
                }
                Err(e) => {
                    tracing::debug!(provider = name, error = %e, "cannot ask for genres");
                    failed = true;
                }
            }
        }
        Ok(if failed {
            Answer::Failed
        } else {
            Answer::Answered
        })
    }

    /// Ask the providers about one book whose stored records had no genres. Matching goes
    /// first, and at least `pace` seconds pass after the last request.
    pub async fn ask_next_genres(&self, now: i64, pace: i64) -> db::Result<Asked> {
        if self.providers.is_empty() {
            return Ok(Asked::Idle);
        }
        let Some(work_id) = db::genres::next_to_ask(&self.db, now).await? else {
            return Ok(Asked::Idle);
        };
        if !db::matching::pending_works(&self.db, now, 1)
            .await?
            .is_empty()
        {
            return Ok(Asked::Busy);
        }
        if db::genres::last_ask(&self.db)
            .await?
            .is_some_and(|at| (0..pace).contains(&(now - at)))
        {
            return Ok(Asked::Paced);
        }
        let Some(work) = db::works::get(&self.db, work_id).await? else {
            return Ok(Asked::Idle);
        };
        let records = applied(&self.db, work_id).await?;
        let isbn = work
            .work
            .isbn
            .clone()
            .or_else(|| records.iter().find_map(|c| c.isbn13.clone()));
        let asin = work
            .work
            .asin
            .clone()
            .or_else(|| records.iter().find_map(|c| c.asin.clone()));

        let mut answered = db::genres::answered(&self.db, work_id).await?;
        let mut found: Vec<Candidate> = Vec::new();
        let (mut blocked, mut failed): (Option<i64>, bool) = (None, false);
        for provider in &self.providers {
            let name = provider.name();
            if answered.iter().any(|a| a == name) {
                continue;
            }
            let answer = self
                .ask_one(
                    provider.as_ref(),
                    &records,
                    isbn.as_deref(),
                    asin.as_deref(),
                    &mut found,
                    now,
                )
                .await?;
            match answer {
                Answer::Answered => answered.push(name.to_owned()),
                Answer::Blocked(until) => {
                    blocked = Some(blocked.map_or(until, |b| b.min(until)));
                }
                Answer::Failed => failed = true,
            }
        }
        db::genres::record_answers(
            &self.db,
            work_id,
            &sources(by_provider(&found)),
            &answered,
            now,
        )
        .await?;
        if let Some(until) = blocked {
            db::genres::postpone_ask(&self.db, work_id, until, false, MAX_ASKS).await?;
        } else if failed {
            let before = db::genres::attempts(&self.db, work_id).await?;
            let retry_at = now + (BOOK_RETRY_SECS << (2 * before.clamp(0, 2))).min(DAY_SECS);
            db::genres::postpone_ask(&self.db, work_id, retry_at, true, MAX_ASKS).await?;
        } else {
            db::genres::finish_ask(&self.db, work_id).await?;
            return Ok(Asked::Done(work_id));
        }
        Ok(Asked::Later(work_id))
    }

    pub(crate) fn fill_blocked(&self, provider: &str, now: i64) -> Option<i64> {
        self.blocks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(provider)
            .map(|(until, _)| *until)
            .filter(|until| *until > now)
    }

    /// Leave `provider` alone; `wait` is told how often in a row this has happened before.
    pub(crate) fn block_fill(
        &self,
        provider: &'static str,
        now: i64,
        wait: impl Fn(u32) -> i64,
    ) -> i64 {
        let mut blocks = self.blocks.lock().unwrap_or_else(|e| e.into_inner());
        let before = blocks.get(provider).map_or(0, |(_, n)| *n);
        let until = now + wait(before);
        blocks.insert(provider, (until, before.saturating_add(1)));
        until
    }

    fn fill_reached(&self, provider: &str) {
        self.blocks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(provider);
    }
}
