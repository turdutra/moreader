//! Fetching the lists of similar books (ADR 0027): one work at a time, in its own task, from a
//! queue in the database (so a restart carries on, and no list is fetched twice at once). The
//! lists wanted for recommendations give way to matching; a book page does not. It keeps within its own daily budget. Only facts about books are
//! sent: an id, or a work's ISBN, ASIN, title and authors.

use std::sync::Arc;
use std::time::Duration;

use db::similar::{Book, Outcome, Resolution};
use db::works::WorkWithAuthors;
use metadata::{MetadataProvider, SimilarList};
use tokio::task::JoinHandle;

use crate::fill::REFUSED_SECS;
use crate::job::unix_now;
use crate::{Downloaded, Matcher, cover, plan};

/// How long a list is good for.
const OK_SECS: i64 = 30 * 86_400;
/// How long "there is none" is remembered.
const EMPTY_SECS: i64 = 7 * 86_400;
/// How long a failure is remembered.
const FAILED_SECS: i64 = 60 * 60;
/// Requests a day, well below Hardcover's 5000 (matching and the genre fill share them).
pub const DAILY_BUDGET: i64 = 1000;
/// The pause between two works.
const PAUSE: Duration = Duration::from_secs(1);
/// The queue priority of a book page somebody opened.
const PAGE: i64 = 0;
/// How long the fetcher waits while books wait to be matched.
const GIVE_WAY: Duration = Duration::from_secs(20);
/// The longest sleep without being asked.
const IDLE: Duration = Duration::from_secs(15 * 60);

/// What is known about the similar books of a work.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    /// Hardcover's ids, closest first; empty when there is no list (yet).
    pub ids: Vec<i64>,
    /// A fetch is due: the list is missing or old.
    pub pending: bool,
}

/// What [`Matcher::fetch_next_similar`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetched {
    /// Nobody waits for a list (or Hardcover is off).
    Idle,
    /// The work at the head of the queue was seen to.
    Done(i64),
    /// Hardcover cannot be asked before then (unix seconds): the queue waits.
    Later(i64),
}

/// What a look-up of a Hardcover id goes by; another one means looking again.
fn basis(work: &WorkWithAuthors) -> String {
    let authors: Vec<&str> = work
        .authors
        .iter()
        .filter(|c| c.role == db::ContributorRole::Author)
        .map(|c| c.name.as_str())
        .collect();
    format!(
        "{:?}",
        (&work.work.title, authors, &work.work.isbn, &work.work.asin)
    )
}

/// The Hardcover id of a work, as far as it is known.
enum Id {
    Is(i64),
    None,
    Unknown,
}

enum Trouble {
    Db(db::Error),
    Provider(metadata::Error),
}

impl From<db::Error> for Trouble {
    fn from(e: db::Error) -> Self {
        Self::Db(e)
    }
}

impl Matcher {
    fn similar_provider(&self) -> Option<&Arc<dyn MetadataProvider>> {
        self.providers.iter().find(|p| p.offers_similar())
    }

    /// Is there a source of similar books (Hardcover with a token)?
    pub fn has_similar(&self) -> bool {
        self.similar_provider().is_some()
    }

    async fn hardcover_id(&self, work: &WorkWithAuthors, now: i64) -> db::Result<Id> {
        if let Some(id) = db::similar::applied_hardcover_id(&self.db, work.work.id).await? {
            return Ok(Id::Is(id));
        }
        let Some(found) = db::similar::resolution(&self.db, work.work.id).await? else {
            return Ok(Id::Unknown);
        };
        if found.basis != basis(work) {
            return Ok(Id::Unknown);
        }
        let keep = if found.failed {
            FAILED_SECS
        } else {
            EMPTY_SECS
        };
        Ok(match found.hardcover_id {
            Some(id) => Id::Is(id),
            None if now < found.checked_at + keep => Id::None,
            None => Id::Unknown,
        })
    }

    /// The stored list of a work, and whether one is to be fetched. No network.
    pub async fn similar_known(&self, work_id: i64, now: i64) -> db::Result<Known> {
        if !self.has_similar() || !db::matching::lookups_allowed(&self.db, work_id).await? {
            return Ok(Known::default());
        }
        let Some(work) = db::works::get(&self.db, work_id).await? else {
            return Ok(Known::default());
        };
        let id = match self.hardcover_id(&work, now).await? {
            Id::Is(id) => id,
            Id::None => return Ok(Known::default()),
            Id::Unknown => {
                return Ok(Known {
                    ids: Vec::new(),
                    pending: true,
                });
            }
        };
        Ok(match db::similar::list(&self.db, id).await? {
            None => Known {
                ids: Vec::new(),
                pending: true,
            },
            Some(list) => {
                let keep = match list.outcome {
                    Outcome::Ok => OK_SECS,
                    Outcome::Empty => EMPTY_SECS,
                    Outcome::Failed => FAILED_SECS,
                };
                Known {
                    pending: now >= list.fetched_at + keep,
                    ids: list.book_ids,
                }
            }
        })
    }

    /// Put a work in the queue (0: somebody looks at its page; 1: for recommendations).
    pub async fn want_similar(&self, work_id: i64, priority: i64, now: i64) -> db::Result<()> {
        db::similar::enqueue(&self.db, work_id, priority, now).await?;
        self.similar_wake.notify_one();
        Ok(())
    }

    /// Count one request against the day's budget.
    async fn spend(&self, now: i64) -> db::Result<()> {
        db::similar::count_request(&self.db, now.div_euclid(86_400)).await
    }

    /// Look the work up at Hardcover: its ISBN or ASIN, else a title and author search whose
    /// best hit is as sure as an automatic match.
    async fn find_on_hardcover(
        &self,
        provider: &dyn MetadataProvider,
        work: &WorkWithAuthors,
        now: i64,
    ) -> Result<Option<i64>, Trouble> {
        use metadata::Error::{InvalidInput, NotFound, Unsupported};
        let mut query = self.query_for(work).await.map_err(|e| match e {
            crate::Error::Db(e) => Trouble::Db(e),
            other => Trouble::Provider(metadata::Error::InvalidInput(other.to_string())),
        })?;
        for (isbn, id) in [(true, &query.isbn), (false, &query.asin)] {
            let Some(id) = id else { continue };
            let answer = if isbn {
                provider.lookup_isbn(id).await
            } else {
                provider.lookup_asin(id).await
            };
            if !matches!(answer, Err(Unsupported { .. } | InvalidInput(_))) {
                self.spend(now).await?;
            }
            match answer {
                Ok(Some(c)) => {
                    if let Ok(id) = c.external_id.parse() {
                        return Ok(Some(id));
                    }
                }
                Ok(None) | Err(NotFound { .. } | Unsupported { .. } | InvalidInput(_)) => {}
                Err(e) => return Err(Trouble::Provider(e)),
            }
        }
        // Comics are not searched by title (ADR 0012): the hit would be some novel.
        let items = db::items::for_work(&self.db, work.work.id).await?;
        let comic = !items.is_empty() && items.iter().all(|i| i.kind == db::ItemKind::Comic);
        if comic || query.title.trim().is_empty() {
            return Ok(None);
        }
        self.spend(now).await?;
        let found = match provider.search(&query).await {
            Ok(found) => found,
            Err(NotFound { .. } | InvalidInput(_)) => Vec::new(),
            Err(e) => return Err(Trouble::Provider(e)),
        };
        // The identifiers found nothing: they must not count against the title match.
        query.isbn = None;
        query.asin = None;
        let ranked = metadata::rank(&query, found);
        Ok(
            plan::decide(&ranked, self.config.threshold, self.config.margin)
                .and_then(|i| ranked[i].1.external_id.parse().ok()),
        )
    }

    async fn store(&self, id: i64, list: Option<SimilarList>, now: i64) -> db::Result<()> {
        let list = list.unwrap_or_default();
        let books: Vec<Book> = list
            .books
            .into_iter()
            .map(|b| Book {
                hardcover_id: b.id,
                title: b.title,
                authors: b.authors,
                published_year: b.published_year.map(i64::from),
                description: b.description,
                slug: b.slug,
                image_url: b.image_url,
                isbns: b.isbns,
                asins: b.asins,
                series: b.series,
                series_index: b.series_index,
            })
            .collect();
        db::similar::store_list(&self.db, id, &list.ids, &books, now).await
    }

    /// What a failed call means: `Some(when)` to leave the queue as it is until then, `None`
    /// to remember the failure.
    fn similar_wait(&self, name: &'static str, error: &metadata::Error, now: i64) -> Option<i64> {
        if matches!(error, metadata::Error::Auth { .. }) {
            // As the genre fill does: the key is refused for every book alike.
            tracing::warn!(provider = name, %error, "the provider refuses the key");
            return Some(self.block_fill(name, now, |_| REFUSED_SECS));
        }
        if let metadata::Error::RateLimited { retry_after, .. } = error {
            let wait = self.cooldowns.rate_limited(name, *retry_after, now);
            let wait = i64::try_from(wait.as_secs()).unwrap_or(FAILED_SECS);
            return Some(now + wait.max(1));
        }
        tracing::info!(provider = name, %error, "cannot fetch similar books");
        None
    }

    /// Fetch the list of the work at the head of the queue, finding its Hardcover id first if
    /// need be. A list that is still fresh costs nothing.
    pub async fn fetch_next_similar(&self, now: i64) -> db::Result<Fetched> {
        self.fetch_queued(now, i64::MAX).await
    }

    /// [`Self::fetch_next_similar`] for the works at most this far down the queue.
    async fn fetch_queued(&self, now: i64, max_priority: i64) -> db::Result<Fetched> {
        let Some(provider) = self.similar_provider().map(Arc::clone) else {
            return Ok(Fetched::Idle);
        };
        let name = provider.name();
        let Some(work_id) = db::similar::next_queued(&self.db, max_priority).await? else {
            return Ok(Fetched::Idle);
        };
        if !self.similar_known(work_id, now).await?.pending {
            db::similar::dequeue(&self.db, work_id).await?;
            return Ok(Fetched::Done(work_id));
        }
        if let Some(until) = self
            .cooldowns
            .until(name, now)
            .or_else(|| self.fill_blocked(name, now))
        {
            return Ok(Fetched::Later(until));
        }
        let day = now.div_euclid(86_400);
        if db::similar::requests_on(&self.db, day).await? >= DAILY_BUDGET {
            return Ok(Fetched::Later((day + 1) * 86_400));
        }
        let Some(work) = db::works::get(&self.db, work_id).await? else {
            db::similar::dequeue(&self.db, work_id).await?;
            return Ok(Fetched::Done(work_id));
        };

        let id = match self.hardcover_id(&work, now).await? {
            Id::Is(id) => Some(id),
            Id::None => None,
            Id::Unknown => {
                let found = self.find_on_hardcover(provider.as_ref(), &work, now).await;
                let (hardcover_id, failed) = match found {
                    Ok(id) => (id, false),
                    Err(Trouble::Db(e)) => return Err(e),
                    Err(Trouble::Provider(e)) => match self.similar_wait(name, &e, now) {
                        Some(until) => return Ok(Fetched::Later(until)),
                        None => (None, true),
                    },
                };
                let resolution = Resolution {
                    hardcover_id,
                    basis: basis(&work),
                    failed,
                    checked_at: now,
                };
                db::similar::put_resolution(&self.db, work_id, &resolution).await?;
                hardcover_id
            }
        };
        // Another work of the same book may just have had it fetched.
        if let Some(id) = id
            && self.similar_known(work_id, now).await?.pending
        {
            self.spend(now).await?;
            self.spend(now).await?;
            match provider.similar_books(id).await {
                Ok(list) => self.store(id, list, now).await?,
                Err(e) => match self.similar_wait(name, &e, now) {
                    Some(until) => return Ok(Fetched::Later(until)),
                    None => db::similar::fail_list(&self.db, id, now).await?,
                },
            }
        }
        db::similar::dequeue(&self.db, work_id).await?;
        Ok(Fetched::Done(work_id))
    }

    /// The cover of a suggested book, under the rules of candidate covers. `url` is the one of
    /// the stored record; `admit` is asked only when it has to be fetched.
    pub async fn similar_cover<E>(
        &self,
        work_id: i64,
        book_id: i64,
        url: &str,
        admit: impl FnOnce() -> std::result::Result<(), E>,
    ) -> std::result::Result<Option<Downloaded>, E> {
        if self.require_lookups(work_id).await.is_err() {
            return Ok(None);
        }
        // The two providers' ids may be equal.
        let space = if self.comic_target(work_id).await.ok().flatten().is_some() {
            "similar-anilist"
        } else {
            "similar"
        };
        let key = (space.to_owned(), book_id.to_string());
        if let Some(hit) = self
            .covers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key.0, &key.1)
        {
            return Ok(Some(hit));
        }
        if space == "similar-anilist" && self.anilist.is_none() {
            return Ok(None);
        }
        admit()?;
        match cover::download(&self.http, self.guard, url, self.config.max_cover_bytes).await {
            Ok(image) => {
                self.covers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .put(key, image.clone());
                Ok(Some(image))
            }
            Err(e) => {
                tracing::debug!(error = %e, "cannot fetch the cover of a suggested book");
                Ok(None)
            }
        }
    }
}

/// Start the fetcher. `give_way` (the matching job runs): while books wait to be matched, only
/// the lists of book pages are fetched.
pub fn spawn(matcher: Arc<Matcher>, give_way: bool) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let now = unix_now();
            let busy = give_way
                && matches!(
                    db::matching::pending_works(&matcher.db, now, 1).await,
                    Ok(ids) if !ids.is_empty()
                );
            let most = if busy { PAGE } else { i64::MAX };
            let wait = match matcher.fetch_queued(now, most).await {
                Ok(Fetched::Done(_)) => {
                    tokio::time::sleep(PAUSE).await;
                    continue;
                }
                Ok(Fetched::Idle) if busy => GIVE_WAY,
                Ok(Fetched::Idle) => IDLE,
                Ok(Fetched::Later(at)) => {
                    Duration::from_secs(u64::try_from(at - now).unwrap_or(1).max(1)).min(IDLE)
                }
                Err(e) => {
                    tracing::warn!(error = %e, "cannot fetch similar books");
                    GIVE_WAY
                }
            };
            tokio::select! {
                () = matcher.similar_wake.notified() => {}
                () = tokio::time::sleep(wait) => {}
            }
        }
    })
}
