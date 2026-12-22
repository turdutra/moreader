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

/// The applied records of a work, as candidates.
async fn applied(db: &Db, work_id: i64) -> db::Result<Vec<Candidate>> {
    Ok(db::matching::sources(db, work_id)
        .await?
        .into_iter()
        .filter(|s| s.applied_at.is_some())
        .filter_map(|s| serde_json::from_str(&s.raw_json).ok())
        .collect())
}

/// Fill the works that still wait for their stored records to be read. No network. Returns how
/// many were done; an interrupted run carries on with the rest.
pub async fn from_records(db: &Db, now: i64) -> db::Result<usize> {
    let ids = db::genres::pending_local(db).await?;
    for id in &ids {
        // Newest first: the latest applied record of each provider is the one that counts.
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

/// What [`ask_next`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Nothing is waiting (or no provider is enabled).
    Idle,
    /// One book was finished.
    Done(i64),
    /// A provider could not be asked: the book stays for later.
    Later(i64),
}

impl Matcher {
    /// Ask the providers about one book whose stored records had no genres.
    pub async fn ask_next_genres(&self, now: i64) -> db::Result<Asked> {
        if self.providers.is_empty() {
            return Ok(Asked::Idle);
        }
        let Some(work_id) = db::genres::next_to_ask(&self.db, now).await? else {
            return Ok(Asked::Idle);
        };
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

        let mut found: Vec<Candidate> = Vec::new();
        let (mut failed, mut cooling) = (false, false);
        for provider in &self.providers {
            let name = provider.name();
            if self.cooldowns.until(name, now).is_some() {
                cooling = true;
                continue;
            }
            let mut answers = Vec::new();
            for record in records.iter().filter(|c| c.provider == name) {
                answers.push(provider.lookup_record(&record.external_id).await);
            }
            if let Some(isbn) = &isbn {
                answers.push(provider.lookup_isbn(isbn).await);
            }
            if let Some(asin) = &asin {
                answers.push(provider.lookup_asin(asin).await);
            }
            for answer in answers {
                match answer {
                    Ok(candidate) => found.extend(candidate),
                    Err(
                        metadata::Error::Unsupported { .. }
                        | metadata::Error::InvalidInput(_)
                        | metadata::Error::NotFound { .. },
                    ) => {}
                    Err(e) => {
                        if let metadata::Error::RateLimited { retry_after, .. } = &e {
                            self.cooldowns.rate_limited(name, *retry_after, now);
                        }
                        tracing::debug!(provider = name, error = %e, "cannot ask for genres");
                        failed = true;
                    }
                }
            }
        }
        let found = by_provider(&found);
        if found.is_empty() && failed {
            let retry_at = now + plan::backoff_secs(1, None);
            db::genres::postpone_ask(&self.db, work_id, retry_at, MAX_ASKS).await?;
            return Ok(Asked::Later(work_id));
        }
        if found.is_empty() && cooling {
            return Ok(Asked::Later(work_id));
        }
        db::genres::finish_ask(&self.db, work_id, &sources(found), now).await?;
        Ok(Asked::Done(work_id))
    }
}
