//! Audiobooks (ADR 0039): the length in matching, and chapters by ASIN, with a fake provider.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use db::edit::{self, WorkPatch};
use db::items::{NewItem, NewItemFile};
use db::matching::{self, MatchState};
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind};
use matcher::{Candidate, CoverGuard, MatchOutcome, Matcher, MatcherConfig, MetadataProvider};
use metadata::{Chapter, ChapterList, Query};

const HOUR: u32 = 3600;

#[derive(Default)]
struct Audible {
    found: Vec<Candidate>,
    /// By ASIN.
    chapters: Mutex<HashMap<String, ChapterList>>,
    /// The ASINs whose chapters were asked for.
    asked: Mutex<Vec<String>>,
    failure: Mutex<Option<fn() -> metadata::Error>>,
}

#[async_trait::async_trait]
impl MetadataProvider for Audible {
    fn name(&self) -> &'static str {
        "audnexus"
    }
    async fn lookup_isbn(&self, _isbn: &str) -> metadata::Result<Option<Candidate>> {
        Ok(None)
    }
    async fn search(&self, _query: &Query) -> metadata::Result<Vec<Candidate>> {
        Ok(self.found.clone())
    }
    async fn chapters(&self, asin: &str) -> metadata::Result<Option<ChapterList>> {
        self.asked.lock().unwrap().push(asin.to_owned());
        if let Some(failure) = *self.failure.lock().unwrap() {
            return Err(failure());
        }
        Ok(self.chapters.lock().unwrap().get(asin).cloned())
    }
}

impl Audible {
    fn knows(self: &Arc<Self>, asin: &str, runtime_s: u32, titles: &[&str]) {
        let step = u64::from(runtime_s) * 1000 / titles.len() as u64;
        let chapters = (0..)
            .zip(titles)
            .map(|(i, title)| Chapter {
                title: (*title).to_owned(),
                start_ms: i * step,
                length_ms: step,
            })
            .collect();
        self.chapters.lock().unwrap().insert(
            asin.to_owned(),
            ChapterList {
                runtime_ms: Some(u64::from(runtime_s) * 1000),
                chapters,
            },
        );
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

fn edition(asin: &str, secs: u32) -> Candidate {
    Candidate {
        provider: "audnexus".into(),
        external_id: asin.into(),
        title: "Emma".into(),
        authors: vec!["Jane Austen".into()],
        asin: Some(asin.into()),
        duration_secs: Some(secs),
        raw: serde_json::json!({}),
        ..Default::default()
    }
}

struct Rig {
    db: Db,
    config: tempfile::TempDir,
    audible: Arc<Audible>,
    matcher: Matcher,
}

impl Rig {
    async fn new(found: Vec<Candidate>) -> Self {
        let db = Db::open_in_memory().await.unwrap();
        db::libraries::create(&db, "L", "/l", None).await.unwrap();
        let config = tempfile::tempdir().unwrap();
        let audible = Arc::new(Audible {
            found,
            ..Audible::default()
        });
        let matcher = Matcher::with_cover_guard(
            db.clone(),
            config.path(),
            vec![audible.clone()],
            MatcherConfig::default(),
            CoverGuard::Disabled,
        )
        .unwrap();
        Self {
            db,
            config,
            audible,
            matcher,
        }
    }

    /// An audiobook of the given files (seconds each). Returns `(work, item)`.
    async fn book(&self, asin: Option<&str>, files: &[u32]) -> (i64, i64) {
        let _ = &self.config;
        let work = works::insert(
            &self.db,
            &NewWork {
                title: "Emma".into(),
                asin: asin.map(Into::into),
                authors: vec![NewContributor::new("Jane Austen", ContributorRole::Author)],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let files = (1..)
            .zip(files)
            .map(|(n, secs)| NewItemFile {
                path: format!("{work}/{n:02}.mp3"),
                fingerprint: format!("fp{work}-{n}"),
                size: 1,
                track_no: Some(n),
                duration_s: Some(f64::from(*secs)),
            })
            .collect();
        let item = db::items::insert(
            &self.db,
            &NewItem {
                library_id: 1,
                work_id: work,
                kind: ItemKind::Audio,
                root_path: format!("{work}"),
                // Not what counts: the sum of the files does.
                duration_s: None,
                pages: None,
                files,
            },
        )
        .await
        .unwrap();
        (work, item)
    }

    async fn titles(&self, item: i64) -> Vec<String> {
        db::items::chapters(&self.db, item)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.title)
            .collect()
    }

    async fn fetch(&self, now: i64) {
        self.matcher.fetch_chapters(now, Duration::ZERO).await;
    }
}

#[tokio::test]
async fn the_edition_of_our_length_is_applied() {
    // Abridged (3 h), another narrator (16 h 40) and ours (12 h 8); the files are 12 h 7 min.
    let rig = Rig::new(vec![
        edition("B00ABRIDGD", 3 * HOUR),
        edition("B00OTHERNA", 16 * HOUR + 40 * 60),
        edition("B00OURS000", 12 * HOUR + 8 * 60),
    ])
    .await;
    let (work, _) = rig.book(None, &[6 * HOUR, 6 * HOUR + 7 * 60]).await;
    let outcome = rig.matcher.match_work(work, false, 1).await.unwrap();
    assert!(
        matches!(&outcome, MatchOutcome::Applied { external_id, .. } if external_id == "B00OURS000"),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn an_edition_of_another_length_waits_for_a_person() {
    let rig = Rig::new(vec![edition("B00ABRIDGD", 3 * HOUR)]).await;
    let (work, _) = rig.book(None, &[12 * HOUR]).await;
    let outcome = rig.matcher.match_work(work, false, 1).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::NeedsReview { candidates: 1, .. }),
        "{outcome:?}"
    );
    // Identify still shows it.
    let found = rig.matcher.search(work, None, None).await.unwrap();
    assert_eq!(found.candidates.len(), 1);
}

#[tokio::test]
async fn files_without_chapters_get_those_of_their_asin_once() {
    let rig = Rig::new(Vec::new()).await;
    rig.audible
        .knows("B000000001", 2 * HOUR, &["Volume I", "Volume II"]);
    let (_, item) = rig.book(Some("B000000001"), &[HOUR, HOUR]).await;
    rig.fetch(10).await;
    assert_eq!(rig.titles(item).await, ["Volume I", "Volume II"]);
    let starts: Vec<_> = db::items::chapters(&rig.db, item)
        .await
        .unwrap()
        .iter()
        .map(|c| c.start_s)
        .collect();
    assert_eq!(starts, [Some(0.0), Some(3600.0)], "on the item's timeline");
    assert_eq!(rig.audible.asked(), ["B000000001"]);
    rig.fetch(1_000_000).await;
    assert!(rig.audible.asked().is_empty());

    // Unknown ASIN, and another length: remembered too.
    let (_, unknown) = rig.book(Some("B000000404"), &[HOUR]).await;
    let (_, other) = rig.book(Some("B000000001"), &[HOUR]).await;
    rig.fetch(20).await;
    assert_eq!(rig.audible.asked().len(), 2);
    rig.fetch(2_000_000).await;
    assert!(rig.audible.asked().is_empty());
    assert!(rig.titles(unknown).await.is_empty() && rig.titles(other).await.is_empty());
}

#[tokio::test]
async fn chapters_of_the_files_with_names_are_left_alone() {
    let rig = Rig::new(Vec::new()).await;
    let (_, named) = rig.book(Some("B000000001"), &[HOUR]).await;
    let (_, tracks) = rig.book(Some("B000000001"), &[HOUR]).await;
    let chapter = |title: &str| vec![(title.to_owned(), 0.0)];
    db::items::insert_chapters(&rig.db, named, &chapter("The Picnic"))
        .await
        .unwrap();
    db::items::insert_chapters(&rig.db, tracks, &chapter("01"))
        .await
        .unwrap();
    rig.audible.knows("B000000001", HOUR, &["One", "Two"]);
    rig.fetch(10).await;
    assert_eq!(rig.titles(named).await, ["The Picnic"]);
    assert_eq!(rig.titles(tracks).await, ["One", "Two"]);
    assert_eq!(rig.audible.asked().len(), 1);
}

#[tokio::test]
async fn they_follow_the_match_and_go_when_it_is_taken_back() {
    let rig = Rig::new(Vec::new()).await;
    rig.audible.knows("B000000001", HOUR, &["One", "Two"]);
    rig.audible.knows("B000000002", HOUR, &["Uno", "Dos"]);
    let (work, item) = rig.book(Some("B000000001"), &[HOUR]).await;
    db::items::insert_chapters(&rig.db, item, &[("01".to_owned(), 0.0)])
        .await
        .unwrap();
    rig.fetch(10).await;
    assert_eq!(rig.titles(item).await, ["One", "Two"]);

    let asin = |asin: Option<&str>| WorkPatch {
        asin: Some(asin.map(Into::into)),
        ..Default::default()
    };
    edit::apply(&rig.db, work, &asin(Some("B000000002")), &[], &[], 11)
        .await
        .unwrap();
    assert_eq!(rig.titles(item).await, ["01"], "the old ones go at once");
    rig.fetch(12).await;
    assert_eq!(rig.titles(item).await, ["Uno", "Dos"]);

    matching::set_match(&rig.db, work, MatchState::NoMatch, None, 13)
        .await
        .unwrap();
    assert_eq!(rig.titles(item).await, ["01"]);
    rig.audible.asked();
    rig.fetch(1_000_000).await;
    assert!(rig.audible.asked().is_empty());

    matching::set_match(&rig.db, work, MatchState::Confirmed, None, 14)
        .await
        .unwrap();
    rig.fetch(15).await;
    assert_eq!(rig.titles(item).await, ["Uno", "Dos"]);
    edit::apply(&rig.db, work, &asin(None), &[], &[], 16)
        .await
        .unwrap();
    assert_eq!(rig.titles(item).await, ["01"]);
}

#[tokio::test]
async fn nothing_is_asked_without_online_lookups_and_failures_wait() {
    let rig = Rig::new(Vec::new()).await;
    rig.audible.knows("B000000001", HOUR, &["One", "Two"]);
    let (_, item) = rig.book(Some("B000000001"), &[HOUR]).await;
    let lookups = |on| db::libraries::LibraryUpdate {
        metadata_lookups: Some(on),
        ..Default::default()
    };
    db::libraries::update(&rig.db, 1, &lookups(false))
        .await
        .unwrap();
    rig.fetch(10).await;
    assert!(rig.audible.asked().is_empty());
    db::libraries::update(&rig.db, 1, &lookups(true))
        .await
        .unwrap();

    *rig.audible.failure.lock().unwrap() = Some(|| metadata::Error::RateLimited {
        provider: "audnexus",
        retry_after: Some(Duration::from_secs(100)),
    });
    rig.fetch(1000).await;
    assert_eq!(rig.audible.asked().len(), 1);
    rig.fetch(1050).await;
    assert!(rig.audible.asked().is_empty(), "cooling down");

    *rig.audible.failure.lock().unwrap() = Some(|| metadata::Error::Http {
        provider: "audnexus",
        status: Some(503),
        message: "down".into(),
    });
    rig.fetch(2000).await;
    assert_eq!(rig.audible.asked().len(), 1);
    let retry = db::chapters::next_retry_at(&rig.db).await.unwrap();
    assert_eq!(retry, Some(2000 + 300));
    rig.fetch(2299).await;
    assert!(rig.audible.asked().is_empty());
    *rig.audible.failure.lock().unwrap() = None;
    rig.fetch(2300).await;
    assert_eq!(rig.titles(item).await, ["One", "Two"]);
    assert_eq!(db::chapters::next_retry_at(&rig.db).await.unwrap(), None);
}

/// A failed request that comes due while the provider has asked for a pause waits for the end of that
/// pause. The job sleeps until the next retry, and woke every second for hours.
#[tokio::test]
async fn a_retry_waits_for_the_end_of_a_rate_limit() {
    let rig = Rig::new(Vec::new()).await;
    rig.book(Some("B000000001"), &[HOUR]).await;
    assert_eq!(rig.matcher.next_chapter_retry(1000).await.unwrap(), None);
    *rig.audible.failure.lock().unwrap() = Some(|| metadata::Error::Http {
        provider: "audnexus",
        status: Some(503),
        message: "down".into(),
    });
    rig.fetch(1000).await;
    let due = Some(1300);
    assert_eq!(rig.matcher.next_chapter_retry(1001).await.unwrap(), due);
    *rig.audible.failure.lock().unwrap() = Some(|| metadata::Error::RateLimited {
        provider: "audnexus",
        retry_after: Some(Duration::from_secs(5000)),
    });
    rig.fetch(1300).await;
    let allowed = Some(6300);
    assert_eq!(rig.matcher.next_chapter_retry(1301).await.unwrap(), allowed);
    assert_eq!(rig.matcher.next_chapter_retry(6300).await.unwrap(), due);
}
