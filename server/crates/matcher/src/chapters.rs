//! Chapters by ASIN (ADR 0039): an audiobook whose files have none, or only one per file without
//! a real name, gets those of the Audible edition with its ASIN, when the two are about equally
//! long. Asked once for each item; a failure is tried again later, an unknown ASIN is not.

use std::time::Duration;

use db::chapters::{Answer, Due};
use domain::chapters::unnamed;
use metadata::ChapterList;

use crate::{Matcher, plan};

/// The lengths must be this close: 2% of the edition's, and never more than 5 minutes.
const AGREE_SHARE: f64 = 0.02;
const AGREE_SECS: f64 = 300.0;
/// How many items are looked at before the job turns to its other work.
const BATCH: i64 = 20;
const MAX_CHAPTERS: usize = 10_000;
const MAX_TITLE_CHARS: usize = 500;

/// The chapters to keep for an item of `duration_s` seconds: `None` when the edition is of
/// another length or the list is of no use.
pub fn on_timeline(list: &ChapterList, duration_s: f64) -> Option<Vec<(String, f64)>> {
    let seconds = |ms: u64| ms as f64 / 1000.0;
    let runtime = seconds(list.runtime_ms.or_else(|| {
        list.chapters
            .iter()
            .map(|c| c.start_ms.saturating_add(c.length_ms))
            .max()
    })?);
    if (duration_s - runtime).abs() > (runtime * AGREE_SHARE).min(AGREE_SECS) {
        return None;
    }
    let mut chapters: Vec<(String, f64)> = list
        .chapters
        .iter()
        // A chapter that starts after our last second is not in our files.
        .filter(|c| seconds(c.start_ms) < duration_s - 1.0)
        .map(|c| {
            let title = c.title.trim().chars().take(MAX_TITLE_CHARS).collect();
            (title, seconds(c.start_ms))
        })
        .collect();
    chapters.sort_by(|a, b| a.1.total_cmp(&b.1));
    chapters.truncate(MAX_CHAPTERS);
    // One chapter over the whole book is no better than none.
    (chapters.len() > 1).then_some(chapters)
}

enum Asked {
    Answered(Answer),
    /// Rate limited: nobody is asked for a while, and nothing is counted against the item.
    Wait,
}

impl Matcher {
    /// Look at a batch of the audio items that are due. True when more may be waiting.
    pub async fn fetch_chapters(&self, now: i64, pause: Duration) -> bool {
        match self.chapter_batch(now, pause).await {
            Ok(more) => more,
            Err(e) => {
                tracing::warn!(error = %e, "cannot fetch chapters");
                false
            }
        }
    }

    /// When the next failed request can be made again. Not before the end of a rate limit: the job
    /// would wake for it every second until then, for hours.
    pub async fn next_chapter_retry(&self, now: i64) -> db::Result<Option<i64>> {
        let Some(at) = db::chapters::next_retry_at(&self.db).await? else {
            return Ok(None);
        };
        let allowed = self
            .cooldowns
            .until(metadata::providers::audnexus::NAME, now);
        Ok(Some(allowed.map_or(at, |until| until.max(at))))
    }

    async fn chapter_batch(&self, now: i64, pause: Duration) -> db::Result<bool> {
        if self.providers.is_empty() {
            return Ok(false);
        }
        let due = db::chapters::due(&self.db, now, BATCH).await?;
        let full = i64::try_from(due.len()).is_ok_and(|n| n == BATCH);
        for item in due {
            let titles = item.file_chapters.iter().map(String::as_str);
            if !unnamed(titles, &item.files, &item.title) {
                db::chapters::record(&self.db, &item, &Answer::Nothing, now).await?;
                continue;
            }
            let answer = match self.ask_chapters(&item, now).await {
                Asked::Answered(answer) => answer,
                Asked::Wait => return Ok(false),
            };
            db::chapters::record(&self.db, &item, &answer, now).await?;
            tokio::time::sleep(pause).await;
        }
        Ok(full)
    }

    async fn ask_chapters(&self, item: &Due, now: i64) -> Asked {
        let failed = |retry_after| {
            let attempts = item.attempts + 1;
            Asked::Answered(Answer::Failed {
                retry_at: now + plan::backoff_secs(attempts, retry_after),
                attempts,
            })
        };
        for provider in &self.providers {
            let name = provider.name();
            if self.cooldowns.until(name, now).is_some() {
                // Only a provider that has chapters is worth waiting for.
                if name == metadata::providers::audnexus::NAME {
                    return Asked::Wait;
                }
                continue;
            }
            let answer = match provider.chapters(&item.asin).await {
                Err(metadata::Error::Unsupported { .. }) => continue,
                Ok(Some(list)) => match on_timeline(&list, item.duration_s) {
                    Some(chapters) => {
                        tracing::info!(
                            item_id = item.item_id,
                            asin = %item.asin,
                            chapters = chapters.len(),
                            "fetched the chapters of an audiobook"
                        );
                        Answer::Chapters(chapters)
                    }
                    None => Answer::Nothing,
                },
                Ok(None)
                | Err(metadata::Error::NotFound { .. } | metadata::Error::InvalidInput(_)) => {
                    Answer::Nothing
                }
                Err(metadata::Error::RateLimited { retry_after, .. }) => {
                    self.cooldowns.rate_limited(name, retry_after, now);
                    return Asked::Wait;
                }
                Err(e) => {
                    tracing::info!(provider = name, asin = %item.asin, error = %e, "cannot fetch chapters");
                    return failed(None);
                }
            };
            self.cooldowns.answered(name);
            return Asked::Answered(answer);
        }
        // No provider with chapters is enabled: the item stays due for when one is.
        Asked::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use metadata::Chapter;

    fn list(runtime_s: u64, starts_s: &[u64]) -> ChapterList {
        ChapterList {
            runtime_ms: Some(runtime_s * 1000),
            chapters: starts_s
                .iter()
                .enumerate()
                .map(|(i, s)| Chapter {
                    title: format!("Chapter {}", i + 1),
                    start_ms: s * 1000,
                    length_ms: 1000,
                })
                .collect(),
        }
    }

    #[test]
    fn the_lengths_must_agree_within_two_percent_and_five_minutes() {
        // 2% of an hour is 72 seconds.
        let short = list(3600, &[0, 1800]);
        assert!(on_timeline(&short, 3600.0 + 72.0).is_some());
        assert!(on_timeline(&short, 3600.0 - 73.0).is_none());
        // Of 20 hours it would be 24 minutes: 5 is the most.
        let long = list(72_000, &[0, 1800]);
        assert!(on_timeline(&long, 72_300.0).is_some());
        assert!(on_timeline(&long, 72_301.0).is_none());
    }

    #[test]
    fn a_list_with_absurd_numbers_is_refused() {
        let mut absurd = list(3600, &[0, 1800]);
        absurd.runtime_ms = None;
        absurd.chapters[1].start_ms = u64::MAX;
        assert!(on_timeline(&absurd, 3600.0).is_none());
    }

    #[test]
    fn the_last_chapter_is_within_the_item() {
        let chapters = on_timeline(&list(3600, &[0, 900, 3590]), 3560.0).unwrap();
        assert_eq!(
            chapters,
            [
                ("Chapter 1".to_owned(), 0.0),
                ("Chapter 2".to_owned(), 900.0)
            ]
        );
        assert!(on_timeline(&list(3600, &[0]), 3600.0).is_none());
    }

    #[test]
    fn times_beyond_every_number_are_no_use_and_no_panic() {
        let mut odd = list(3600, &[0, 900]);
        odd.runtime_ms = None;
        odd.chapters[1].start_ms = u64::MAX;
        assert!(on_timeline(&odd, 3600.0).is_none());
    }
}
