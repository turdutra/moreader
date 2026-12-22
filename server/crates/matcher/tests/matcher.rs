//! The matcher with a fake provider (no network) and a local mock server for cover downloads.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use db::edit::{self, WorkPatch};
use db::items::{NewItem, NewItemFile};
use db::matching::{self, MatchState};
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind};
use matcher::job::{self, JobSettings, MatchTrigger};
use matcher::{Candidate, CoverGuard, MatchOutcome, Matcher, MatcherConfig, MetadataProvider};
use metadata::{Error as ProviderError, Query};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Clone, Copy)]
enum Failure {
    RateLimited(u64),
    /// Rate limited without a `Retry-After`.
    RateLimitedSilently,
    Auth,
    /// A 503.
    Down,
    /// An answer that makes no sense.
    Garbled,
}

struct Fake {
    name: &'static str,
    by_isbn: HashMap<String, Candidate>,
    results: Vec<Candidate>,
    failing: Mutex<Option<Failure>>,
    searches: AtomicUsize,
    lookups: AtomicUsize,
    /// Lookups work, searches are rate limited.
    search_fails: bool,
    /// Something a person does while the providers are being asked.
    on_search: Option<(Db, SearchHook)>,
}

/// What happens in the middle of a match (after the work was read, before it is written).
enum SearchHook {
    /// A person edits the title and locks it.
    EditAndLockTitle(i64),
    /// A person merges the work into another one, which deletes it.
    MergeAway { work: i64, into: i64 },
}

impl Fake {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            by_isbn: HashMap::new(),
            results: Vec::new(),
            failing: Mutex::new(None),
            searches: AtomicUsize::new(0),
            lookups: AtomicUsize::new(0),
            search_fails: false,
            on_search: None,
        }
    }
    fn during_search(mut self, db: &Db, hook: SearchHook) -> Self {
        self.on_search = Some((db.clone(), hook));
        self
    }
    fn searching_fails(mut self) -> Self {
        self.search_fails = true;
        self
    }
    fn with_results(mut self, results: Vec<Candidate>) -> Self {
        self.results = results;
        self
    }
    fn with_isbn(mut self, isbn: &str, c: Candidate) -> Self {
        self.by_isbn.insert(isbn.into(), c);
        self
    }
    fn fail(&self, f: Option<Failure>) {
        *self.failing.lock().unwrap() = f;
    }
    fn failure(&self) -> Option<ProviderError> {
        self.failing.lock().unwrap().map(|f| match f {
            Failure::RateLimited(secs) => ProviderError::RateLimited {
                provider: self.name,
                retry_after: Some(Duration::from_secs(secs)),
            },
            Failure::RateLimitedSilently => ProviderError::RateLimited {
                provider: self.name,
                retry_after: None,
            },
            Failure::Down => ProviderError::Http {
                provider: self.name,
                status: Some(503),
                message: "unavailable".into(),
            },
            Failure::Garbled => ProviderError::Parse {
                provider: self.name,
                message: "no title".into(),
            },
            Failure::Auth => ProviderError::Auth {
                provider: self.name,
                message: "bad token".into(),
            },
        })
    }
}

#[async_trait::async_trait]
impl MetadataProvider for Fake {
    fn name(&self) -> &'static str {
        self.name
    }
    async fn lookup_isbn(&self, isbn: &str) -> metadata::Result<Option<Candidate>> {
        self.lookups.fetch_add(1, Ordering::SeqCst);
        if let Some(e) = self.failure() {
            return Err(e);
        }
        Ok(self.by_isbn.get(isbn).cloned())
    }
    async fn search(&self, _query: &Query) -> metadata::Result<Vec<Candidate>> {
        self.searches.fetch_add(1, Ordering::SeqCst);
        if let Some(e) = self.failure() {
            return Err(e);
        }
        if self.search_fails {
            return Err(ProviderError::RateLimited {
                provider: self.name,
                retry_after: None,
            });
        }
        match &self.on_search {
            Some((db, SearchHook::EditAndLockTitle(id))) => {
                let mine = WorkPatch {
                    title: Some("My own title".into()),
                    ..Default::default()
                };
                edit::apply(db, *id, &mine, &["title"], &[], 5)
                    .await
                    .unwrap();
            }
            Some((db, SearchHook::MergeAway { work, into })) => {
                edit::merge_works(db, *into, &[*work], 5).await.unwrap();
            }
            None => {}
        }
        Ok(self.results.clone())
    }
}

fn candidate(provider: &str, id: &str, title: &str, authors: &[&str]) -> Candidate {
    Candidate {
        provider: provider.into(),
        external_id: id.into(),
        title: title.into(),
        authors: authors.iter().map(|a| (*a).into()).collect(),
        raw: serde_json::json!({"id": id}),
        ..Default::default()
    }
}

fn dune(provider: &str, cover: Option<String>) -> Candidate {
    Candidate {
        subtitle: Some("Book one".into()),
        description: Some("A desert planet.".into()),
        narrators: vec!["Scott Brick".into()],
        series: Some("Dune Chronicles".into()),
        series_index: Some(1.0),
        language: Some("en".into()),
        published_year: Some(1965),
        isbn13: Some("9780441172719".into()),
        cover_urls: cover.into_iter().collect(),
        ..candidate(provider, "D1", "Dune", &["Frank Herbert"])
    }
}

fn jpeg() -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0];
    b.resize(3000, 7);
    b
}

struct Rig {
    db: Db,
    config: tempfile::TempDir,
}

impl Rig {
    async fn new() -> Self {
        Self {
            db: Db::open_in_memory().await.unwrap(),
            config: tempfile::tempdir().unwrap(),
        }
    }

    fn matcher(&self, providers: Vec<Arc<dyn MetadataProvider>>) -> Matcher {
        Matcher::with_cover_guard(
            self.db.clone(),
            self.config.path(),
            providers,
            MatcherConfig::default(),
            CoverGuard::Disabled, // the covers come from a mock server on 127.0.0.1
        )
        .unwrap()
    }

    async fn work(&self, title: &str, author: &str, isbn: Option<&str>) -> i64 {
        let library = match db::libraries::list(&self.db)
            .await
            .unwrap()
            .into_iter()
            .next()
        {
            Some(l) => l,
            None => db::libraries::create(&self.db, "L", "/l", None)
                .await
                .unwrap(),
        };
        let id = works::insert(
            &self.db,
            &NewWork {
                title: title.into(),
                isbn: isbn.map(Into::into),
                authors: vec![NewContributor::new(author, ContributorRole::Author)],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        db::items::insert(
            &self.db,
            &NewItem {
                library_id: library.id,
                work_id: id,
                kind: ItemKind::Epub,
                root_path: format!("{id}.epub"),
                duration_s: None,
                pages: None,
                files: vec![NewItemFile {
                    path: format!("{id}.epub"),
                    fingerprint: format!("fp{id}"),
                    size: 1,
                    track_no: None,
                    duration_s: None,
                }],
            },
        )
        .await
        .unwrap();
        id
    }

    async fn state(&self, id: i64) -> MatchState {
        matching::get_match(&self.db, id)
            .await
            .unwrap()
            .unwrap()
            .state
    }
}

async fn cover_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cover.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_clear_match_is_applied_with_every_field_and_the_cover() {
    let rig = Rig::new().await;
    let server = cover_server().await;
    let id = rig.work("dune", "Frank Herbert", None).await;
    let provider = Arc::new(Fake::new("fake").with_results(vec![dune(
        "fake",
        Some(format!("{}/cover.jpg", server.uri())),
    )]));
    let m = rig.matcher(vec![provider]);

    let outcome = m.match_work(id, false, 1_000).await.unwrap();
    assert!(
        matches!(&outcome, MatchOutcome::Applied { provider, external_id, score } if provider == "fake" && external_id == "D1" && *score > 0.85),
        "{outcome:?}"
    );
    let w = works::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(w.work.title, "Dune");
    assert_eq!(w.work.subtitle.as_deref(), Some("Book one"));
    assert_eq!(w.work.description.as_deref(), Some("A desert planet."));
    assert_eq!(w.work.language.as_deref(), Some("en"));
    assert_eq!(w.work.published_year, Some(1965));
    assert_eq!(w.work.isbn.as_deref(), Some("9780441172719"));
    assert_eq!(w.work.series_index, Some(1.0));
    assert_eq!(
        works::series_name(&rig.db, w.work.series_id.unwrap())
            .await
            .unwrap()
            .as_deref(),
        Some("Dune Chronicles")
    );
    let roles: Vec<_> = w
        .authors
        .iter()
        .map(|c| (c.name.as_str(), c.role))
        .collect();
    assert_eq!(
        roles,
        [
            ("Frank Herbert", ContributorRole::Author),
            ("Scott Brick", ContributorRole::Narrator)
        ]
    );
    assert!(w.work.locked().is_empty(), "matching never locks");

    let cover = db::covers::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(cover.source, "fake");
    assert!(rig.config.path().join(&cover.path).is_file());

    let sources = matching::sources(&rig.db, id).await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(
        (sources[0].provider.as_str(), sources[0].applied_at),
        ("fake", Some(1_000))
    );
    let stored: Candidate = serde_json::from_str(&sources[0].raw_json).unwrap();
    assert_eq!(stored.raw["id"], "D1", "the provider's own record is kept");
    let state = matching::get_match(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(state.state, MatchState::AutoMatched);
    assert!(state.score.unwrap() > 0.85);
    assert!(matching::candidates(&rig.db, id).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_isbn_lookup_settles_it_without_searching() {
    let rig = Rig::new().await;
    let id = rig
        .work("Some scanned title", "Nobody", Some("9780441172719"))
        .await;
    let first = Arc::new(Fake::new("first").with_isbn("9780441172719", dune("first", None)));
    let second = Arc::new(Fake::new("second").with_results(vec![dune("second", None)]));
    let m = rig.matcher(vec![first.clone(), second.clone()]);

    let outcome = m.match_work(id, false, 5).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::Applied { ref provider, score, .. } if provider == "first" && score == 1.0),
        "{outcome:?}"
    );
    assert_eq!(first.searches.load(Ordering::SeqCst), 0);
    assert_eq!(second.searches.load(Ordering::SeqCst), 0);
    assert_eq!(
        second.lookups.load(Ordering::SeqCst),
        0,
        "the first provider was enough"
    );
    assert_eq!(
        works::get(&rig.db, id).await.unwrap().unwrap().work.title,
        "Dune"
    );
}

#[tokio::test]
async fn an_unknown_isbn_falls_back_to_the_search() {
    let rig = Rig::new().await;
    let id = rig
        .work("Dune", "Frank Herbert", Some("9780306406157"))
        .await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    let m = rig.matcher(vec![p.clone()]);
    let outcome = m.match_work(id, false, 5).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::Applied { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        (
            p.lookups.load(Ordering::SeqCst),
            p.searches.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
}

#[tokio::test]
async fn two_close_candidates_need_a_person_and_nothing_is_changed() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![
        candidate("fake", "A", "Dune", &["Frank Herbert"]),
        candidate("fake", "B", "Dune", &["Frank Herbert Jr"]),
        candidate("fake", "C", "Dune Messiah", &["Frank Herbert"]),
    ]));
    let m = rig.matcher(vec![p]);
    let outcome = m.match_work(id, false, 7).await.unwrap();
    let MatchOutcome::NeedsReview { candidates, best } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(candidates, 3);
    assert!(best.unwrap() > 0.85, "good, but not clearly ahead");
    assert_eq!(rig.state(id).await, MatchState::NeedsReview);
    let stored = matching::candidates(&rig.db, id).await.unwrap();
    assert_eq!(stored.len(), 3);
    assert!(stored[0].score >= stored[1].score);
    assert_eq!(
        works::get(&rig.db, id).await.unwrap().unwrap().work.title,
        "Dune"
    );
    assert!(matching::sources(&rig.db, id).await.unwrap().is_empty());
    assert_eq!(matching::needs_review_count(&rig.db).await.unwrap(), 1);
}

#[tokio::test]
async fn a_weak_match_and_no_match_at_all_both_go_to_the_inbox() {
    let rig = Rig::new().await;
    let weak = rig.work("Dune", "Frank Herbert", None).await;
    let nothing = rig.work("Zzzz Qqqq", "Nobody Here", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![candidate(
        "fake",
        "X",
        "Dune Messiah",
        &["Someone Else"],
    )]));
    let m = rig.matcher(vec![p]);
    let outcome = m.match_work(weak, false, 7).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::NeedsReview { candidates: 1, .. }),
        "{outcome:?}"
    );

    let empty = rig.matcher(vec![Arc::new(Fake::new("empty"))]);
    let outcome = empty.match_work(nothing, false, 7).await.unwrap();
    assert!(
        matches!(
            outcome,
            MatchOutcome::NeedsReview {
                candidates: 0,
                best: None
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(rig.state(nothing).await, MatchState::NeedsReview);
}

#[tokio::test]
async fn locked_fields_and_a_locked_cover_are_never_touched() {
    let rig = Rig::new().await;
    let server = cover_server().await;
    let id = rig.work("My own title", "Frank Herbert", None).await;
    // The person edited the title and the description, uploaded a cover and locked the authors.
    let mine = WorkPatch {
        title: Some("Dune".into()), // still matches the candidate, so it would be auto-applied
        description: Some(Some("My description".into())),
        ..Default::default()
    };
    edit::apply(
        &rig.db,
        id,
        &mine,
        &["title", "description", "authors", "cover"],
        &[],
        1,
    )
    .await
    .unwrap();
    db::covers::store_cover(
        &rig.db,
        rig.config.path(),
        id,
        &jpeg(),
        "image/jpeg",
        "upload",
        None,
    )
    .await
    .unwrap();
    let before_cover =
        std::fs::read(rig.config.path().join("covers").join(format!("{id}.jpg"))).unwrap();

    let mut c = dune("fake", Some(format!("{}/cover.jpg", server.uri())));
    c.title = "Dune (provider spelling)".into();
    c.authors = vec!["F. Herbert".into()];
    c.description = Some("Provider description".into());
    let m = rig.matcher(vec![Arc::new(Fake::new("fake").with_results(vec![c]))]);
    let outcome = m.match_work(id, false, 9).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::Applied { .. }),
        "{outcome:?}"
    );

    let w = works::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(
        w.work.title, "Dune",
        "locked: the person's text stays, not the provider's"
    );
    assert_eq!(w.work.description.as_deref(), Some("My description"));
    let credits: Vec<_> = w
        .authors
        .iter()
        .map(|c| (c.name.as_str(), c.role))
        .collect();
    assert_eq!(
        credits,
        [
            ("Frank Herbert", ContributorRole::Author),
            ("Scott Brick", ContributorRole::Narrator)
        ],
        "the locked authors stay; the narrators were free"
    );
    assert_eq!(
        w.work.subtitle.as_deref(),
        Some("Book one"),
        "unlocked fields are filled"
    );
    assert_eq!(
        w.work.locked(),
        ["authors", "cover", "description", "title"]
    );

    let cover = db::covers::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(cover.source, "upload", "a locked cover is not replaced");
    let after = std::fs::read(rig.config.path().join(&cover.path)).unwrap();
    assert_eq!(after, before_cover);
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        0,
        "it was not even downloaded"
    );
}

#[tokio::test]
async fn an_unlocked_scan_cover_is_replaced_by_the_provider_cover() {
    let rig = Rig::new().await;
    let server = cover_server().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let scan = {
        let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        b.resize(2000, 1);
        b
    };
    db::covers::store_cover(
        &rig.db,
        rig.config.path(),
        id,
        &scan,
        "image/png",
        "embedded",
        None,
    )
    .await
    .unwrap();
    let p = Arc::new(Fake::new("fake").with_results(vec![dune(
        "fake",
        Some(format!("{}/cover.jpg", server.uri())),
    )]));
    rig.matcher(vec![p]).match_work(id, false, 9).await.unwrap();
    let cover = db::covers::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(
        (cover.source.as_str(), cover.path.as_str()),
        ("fake", format!("covers/{id}.jpg").as_str())
    );
    assert!(
        !rig.config.path().join(format!("covers/{id}.png")).exists(),
        "the old file is gone"
    );
}

#[tokio::test]
async fn a_cover_that_cannot_be_downloaded_does_not_stop_the_match() {
    let rig = Rig::new().await;
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/missing.jpg"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/page.html"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b'<'; 4000]))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/tiny.gif"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"GIF89a\x01".to_vec()))
        .mount(&server)
        .await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let mut c = dune("fake", None);
    c.cover_urls = ["missing.jpg", "page.html", "tiny.gif", "ftp-not-http"]
        .iter()
        .map(|p| {
            if p.contains("ftp") {
                "ftp://example.com/c.jpg".to_owned()
            } else {
                format!("{}/{p}", server.uri())
            }
        })
        .collect();
    let m = rig.matcher(vec![Arc::new(Fake::new("fake").with_results(vec![c]))]);
    let outcome = m.match_work(id, false, 9).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::Applied { .. }),
        "{outcome:?}"
    );
    assert!(
        db::covers::get(&rig.db, id).await.unwrap().is_none(),
        "no valid image: no cover"
    );
    assert_eq!(
        works::get(&rig.db, id).await.unwrap().unwrap().work.title,
        "Dune"
    );
}

#[tokio::test]
async fn a_huge_cover_is_refused() {
    let rig = Rig::new().await;
    let server = MockServer::start().await;
    let mut big = jpeg();
    big.resize(300_000, 3);
    Mock::given(method("GET"))
        .and(path("/big.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(big))
        .mount(&server)
        .await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune(
        "fake",
        Some(format!("{}/big.jpg", server.uri())),
    )]));
    let config = MatcherConfig {
        max_cover_bytes: 100_000,
        ..MatcherConfig::default()
    };
    let m = Matcher::with_cover_guard(
        rig.db.clone(),
        rig.config.path(),
        vec![p],
        config,
        CoverGuard::Disabled,
    )
    .unwrap();
    m.match_work(id, false, 9).await.unwrap();
    assert!(db::covers::get(&rig.db, id).await.unwrap().is_none());
}

#[tokio::test]
async fn a_failing_provider_is_retried_with_a_growing_delay_and_then_goes_to_review() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    p.fail(Some(Failure::RateLimited(0)));
    let m = rig.matcher(vec![p.clone()]);

    let mut now = 10_000;
    let first = m.match_work(id, false, now).await.unwrap();
    assert_eq!(
        first,
        MatchOutcome::Deferred {
            error: first_error(&first),
            retry_at: now + 300,
            attempts: 1
        }
    );
    let row = matching::get_match(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(
        (row.state, row.attempts, row.next_attempt_at),
        (MatchState::Unmatched, 1, Some(now + 300))
    );
    assert!(row.last_error.unwrap().contains("rate limited"));
    assert!(
        matching::pending_works(&rig.db, now + 299, 5)
            .await
            .unwrap()
            .is_empty(),
        "waiting"
    );
    assert_eq!(
        matching::pending_works(&rig.db, now + 300, 5)
            .await
            .unwrap(),
        [id]
    );

    now += 300;
    let second = m.match_work(id, false, now).await.unwrap();
    assert!(
        matches!(second, MatchOutcome::Deferred { retry_at, attempts: 2, .. } if retry_at == now + 600),
        "{second:?}"
    );

    // The provider recovers: the next attempt succeeds and clears the failure.
    p.fail(None);
    now += 600;
    assert!(matches!(
        m.match_work(id, false, now).await.unwrap(),
        MatchOutcome::Applied { .. }
    ));
    let row = matching::get_match(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(
        (row.state, row.attempts, row.last_error),
        (MatchState::AutoMatched, 0, None)
    );

    // A work that keeps failing is eventually left to a person.
    let other = rig.work("Another", "Somebody", None).await;
    p.fail(Some(Failure::RateLimited(0)));
    let mut last = None;
    for _ in 0..matcher::plan::MAX_ATTEMPTS {
        now += 100_000;
        last = Some(m.match_work(other, false, now).await.unwrap());
    }
    assert!(
        matches!(last, Some(MatchOutcome::NeedsReview { .. })),
        "{last:?}"
    );
    assert_eq!(rig.state(other).await, MatchState::NeedsReview);
}

fn first_error(outcome: &MatchOutcome) -> String {
    match outcome {
        MatchOutcome::Deferred { error, .. } => error.clone(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn retry_after_from_the_provider_is_respected() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake"));
    p.fail(Some(Failure::RateLimited(7_200)));
    let m = rig.matcher(vec![p]);
    let out = m.match_work(id, false, 0).await.unwrap();
    assert!(
        matches!(
            out,
            MatchOutcome::Deferred {
                retry_at: 7_200,
                ..
            }
        ),
        "{out:?}"
    );
}

#[tokio::test]
async fn a_provider_that_always_refuses_us_does_not_hold_up_the_others() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let broken = Arc::new(Fake::new("broken"));
    broken.fail(Some(Failure::Auth));
    let good = Arc::new(Fake::new("good").with_results(vec![dune("good", None)]));
    let m = rig.matcher(vec![broken, good]);
    let out = m.match_work(id, false, 3).await.unwrap();
    assert!(matches!(out, MatchOutcome::Applied { .. }), "{out:?}");

    // Nobody answered and the failure is permanent: retried later (maybe the token is fixed).
    let only_broken = Arc::new(Fake::new("broken"));
    only_broken.fail(Some(Failure::Auth));
    let id2 = rig.work("Other", "Someone", None).await;
    let out = rig
        .matcher(vec![only_broken])
        .match_work(id2, false, 3)
        .await
        .unwrap();
    assert!(matches!(out, MatchOutcome::Deferred { .. }), "{out:?}");
}

#[tokio::test]
async fn one_rate_limited_provider_does_not_defer_what_another_answered() {
    let rig = Rig::new().await;
    let found = rig.work("Dune", "Frank Herbert", None).await;
    let unknown = rig.work("Unknowable", "Nobody", None).await;
    let limited = Arc::new(Fake::new("limited"));
    limited.fail(Some(Failure::RateLimited(0)));
    let good = Arc::new(Fake::new("good").with_results(vec![dune("good", None)]));
    let m = rig.matcher(vec![limited.clone(), good]);

    let out = m.match_work(found, false, 5).await.unwrap();
    assert!(matches!(out, MatchOutcome::Applied { .. }), "{out:?}");
    let row = matching::get_match(&rig.db, found).await.unwrap().unwrap();
    assert_eq!(
        (row.state, row.attempts, row.last_error, row.next_attempt_at),
        (MatchState::AutoMatched, 0, None, None)
    );
    // Nothing good enough from the one that answered: a person decides, nobody waits.
    let out = m.match_work(unknown, false, 5).await.unwrap();
    assert!(matches!(out, MatchOutcome::NeedsReview { .. }), "{out:?}");

    // Even when the one that answered found nothing at all.
    let empty = rig.work("Nothing", "Nobody", None).await;
    let m = rig.matcher(vec![limited, Arc::new(Fake::new("empty"))]);
    assert_eq!(
        m.match_work(empty, false, 5).await.unwrap(),
        MatchOutcome::NeedsReview {
            candidates: 0,
            best: None
        }
    );
}

#[tokio::test]
async fn a_work_is_deferred_when_every_provider_failed() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let limited = Arc::new(Fake::new("limited"));
    limited.fail(Some(Failure::RateLimited(0)));
    let broken = Arc::new(Fake::new("broken"));
    broken.fail(Some(Failure::Auth));
    let m = rig.matcher(vec![limited, broken]);
    let out = m.match_work(id, false, 100).await.unwrap();
    let MatchOutcome::Deferred {
        error,
        retry_at: 400,
        attempts: 1,
    } = out
    else {
        panic!("{out:?}");
    };
    assert!(error.contains("limited: rate limited"), "{error}");
    assert!(error.contains("broken: not authorised"), "{error}");
}

#[tokio::test]
async fn an_unknown_identifier_is_no_answer_when_every_search_failed() {
    let rig = Rig::new().await;
    let id = rig
        .work("Dune", "Frank Herbert", Some("9780441172719"))
        .await;
    // Answers the lookup with "unknown", then the search with an error.
    let lookups_only = Arc::new(Fake::new("lookups").searching_fails());
    let m = rig.matcher(vec![lookups_only]);
    let out = m.match_work(id, false, 100).await.unwrap();
    assert!(matches!(out, MatchOutcome::Deferred { .. }), "{out:?}");
}

#[tokio::test]
async fn a_rate_limited_provider_is_left_alone_until_its_cooldown_ends() {
    let rig = Rig::new().await;
    let a = rig.work("Dune", "Frank Herbert", None).await;
    let b = rig.work("Dune", "Frank Herbert", None).await;
    let c = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    p.fail(Some(Failure::RateLimited(1_000)));
    let good = Arc::new(Fake::new("good").with_results(vec![dune("good", None)]));
    let m = rig.matcher(vec![p.clone(), good]);
    let searches = || p.searches.load(Ordering::SeqCst);

    m.match_work(a, false, 10_000).await.unwrap();
    assert_eq!(searches(), 1);
    p.fail(None);
    let out = m.match_work(b, false, 10_999).await.unwrap();
    assert!(
        matches!(out, MatchOutcome::Applied { ref provider, .. } if provider == "good"),
        "{out:?}"
    );
    assert_eq!(searches(), 1, "skipped while cooling down");
    let out = m.match_work(c, false, 11_000).await.unwrap();
    assert!(matches!(out, MatchOutcome::Applied { .. }), "{out:?}");
    assert_eq!(searches(), 2, "asked again");
}

#[tokio::test]
async fn works_not_asked_about_because_of_a_cooldown_keep_their_attempts() {
    let rig = Rig::new().await;
    let first = rig.work("Dune", "Frank Herbert", None).await;
    let waiting = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    p.fail(Some(Failure::RateLimitedSilently));
    let m = rig.matcher(vec![p.clone()]);

    // No `Retry-After`: the work waits for the 15 minute cooldown, not just its 5 minutes.
    let out = m.match_work(first, false, 1_000).await.unwrap();
    assert!(
        matches!(
            out,
            MatchOutcome::Deferred {
                retry_at: 1_900,
                attempts: 1,
                ..
            }
        ),
        "{out:?}"
    );
    for _ in 0..=matcher::plan::MAX_ATTEMPTS {
        let out = m.match_work(waiting, false, 1_001).await.unwrap();
        assert!(
            matches!(
                out,
                MatchOutcome::Deferred {
                    retry_at: 1_900,
                    attempts: 0,
                    ..
                }
            ),
            "{out:?}"
        );
    }
    assert_eq!(p.searches.load(Ordering::SeqCst), 1);
    let row = matching::get_match(&rig.db, waiting)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (row.state, row.attempts, row.next_attempt_at),
        (MatchState::Unmatched, 0, Some(1_900))
    );
    assert!(row.last_error.unwrap().contains("rate limited"));

    // A manual search says why it has nothing from that provider.
    p.fail(Some(Failure::RateLimited(3_000_000_000)));
    let other = rig.work("Dune", "Frank Herbert", None).await;
    let m = rig.matcher(vec![p.clone()]);
    assert_eq!(m.search(other, None, None).await.unwrap().errors.len(), 1);
    let again = m.search(other, None, None).await.unwrap();
    assert!(again.errors[0].contains("not asked again"), "{again:?}");
    assert_eq!(p.searches.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_forced_run_reports_failures_without_touching_the_state() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    matching::set_match(&rig.db, id, MatchState::Confirmed, Some(1.0), 1)
        .await
        .unwrap();
    let p = Arc::new(Fake::new("fake"));
    p.fail(Some(Failure::RateLimited(0)));
    let m = rig.matcher(vec![p]);
    assert!(matches!(
        m.match_work(id, true, 5).await.unwrap(),
        MatchOutcome::Failed { .. }
    ));
    assert_eq!(rig.state(id).await, MatchState::Confirmed);
}

#[tokio::test]
async fn settled_works_are_skipped_unless_forced() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    let m = rig.matcher(vec![p.clone()]);
    matching::set_match(&rig.db, id, MatchState::NoMatch, None, 1)
        .await
        .unwrap();
    assert_eq!(rig.state(id).await, MatchState::NoMatch);
    assert_eq!(
        m.match_work(id, false, 2).await.unwrap(),
        MatchOutcome::Skipped {
            state: MatchState::NoMatch
        }
    );
    assert_eq!(p.searches.load(Ordering::SeqCst), 0);
    assert!(matches!(
        m.match_work(id, true, 3).await.unwrap(),
        MatchOutcome::Applied { .. }
    ));
    assert_eq!(rig.state(id).await, MatchState::AutoMatched);
    assert!(matches!(
        m.match_work(404, false, 3).await,
        Err(matcher::Error::NoSuchWork)
    ));
}

#[tokio::test]
async fn without_providers_nothing_happens() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let m = rig.matcher(vec![]);
    assert_eq!(
        m.match_work(id, false, 1).await.unwrap(),
        MatchOutcome::NoProviders
    );
    assert!(matching::get_match(&rig.db, id).await.unwrap().is_none());
    assert_eq!(job::run_pending(&m, Duration::ZERO).await, 0);
}

#[tokio::test]
async fn a_manual_search_stores_nothing_and_a_chosen_result_can_be_applied() {
    let rig = Rig::new().await;
    let server = cover_server().await;
    let id = rig.work("scan garbage 01", "", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![
        dune("fake", Some(format!("{}/cover.jpg", server.uri()))),
        candidate("fake", "M", "Dune Messiah", &["Frank Herbert"]),
    ]));
    let m = rig.matcher(vec![p]);

    let found = m
        .search(id, Some("Dune"), Some("Frank Herbert"))
        .await
        .unwrap();
    assert_eq!(found.candidates.len(), 2);
    assert_eq!(found.candidates[0].candidate.external_id, "D1");
    assert!(found.candidates[0].score > found.candidates[1].score);
    assert!(
        matching::get_match(&rig.db, id).await.unwrap().is_none(),
        "searching changes nothing"
    );
    assert!(matching::candidates(&rig.db, id).await.unwrap().is_empty());

    let report = m.apply(id, "fake", "D1", 50).await.unwrap();
    assert!(
        report.changed.contains(&"title") && report.cover_updated,
        "{report:?}"
    );
    let w = works::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(w.work.title, "Dune");
    assert_eq!(rig.state(id).await, MatchState::Confirmed);

    assert!(matches!(
        m.apply(id, "fake", "never-seen", 51).await,
        Err(matcher::Error::CandidateGone { .. })
    ));
}

#[tokio::test]
async fn a_stored_candidate_from_the_inbox_can_be_applied_and_leaves_the_inbox() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![
        candidate("fake", "A", "Dune", &["Frank Herbert"]),
        candidate("fake", "B", "Dune", &["Frank Herbert Jr"]),
    ]));
    let m = rig.matcher(vec![p]);
    assert!(matches!(
        m.match_work(id, false, 1).await.unwrap(),
        MatchOutcome::NeedsReview { .. }
    ));
    // A fresh matcher knows nothing from memory: the stored candidates are enough.
    let fresh = rig.matcher(vec![Arc::new(Fake::new("fake"))]);
    fresh.apply(id, "fake", "B", 2).await.unwrap();
    assert_eq!(rig.state(id).await, MatchState::Confirmed);
    assert!(matching::candidates(&rig.db, id).await.unwrap().is_empty());
    assert_eq!(matching::needs_review_count(&rig.db).await.unwrap(), 0);
    let w = works::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(w.authors[0].name, "Frank Herbert Jr");
}

#[tokio::test]
async fn applying_refreshes_the_candidate_from_its_provider_when_it_can() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let mut thin = candidate("fake", "D1", "Dune", &["Frank Herbert"]);
    thin.isbn13 = Some("9780441172719".into());
    let mut full = dune("fake", None);
    full.description = Some("Fresh description".into());
    let p = Arc::new(
        Fake::new("fake")
            .with_results(vec![thin])
            .with_isbn("9780441172719", full),
    );
    let m = rig.matcher(vec![p]);
    m.search(id, Some("Dune"), None).await.unwrap();
    m.apply(id, "fake", "D1", 5).await.unwrap();
    let w = works::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(w.work.description.as_deref(), Some("Fresh description"));
    assert_eq!(w.work.published_year, Some(1965));
}

#[tokio::test]
async fn the_job_matches_every_pending_work_once_and_skips_settled_ones() {
    let rig = Rig::new().await;
    let a = rig.work("Dune", "Frank Herbert", None).await;
    let b = rig.work("Unknowable", "Nobody", None).await;
    let settled = rig.work("Settled", "Someone", None).await;
    matching::set_match(&rig.db, settled, MatchState::Confirmed, None, 1)
        .await
        .unwrap();
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    let m = rig.matcher(vec![p.clone()]);

    assert_eq!(job::run_pending(&m, Duration::ZERO).await, 2);
    assert_eq!(rig.state(a).await, MatchState::AutoMatched);
    assert_eq!(rig.state(b).await, MatchState::NeedsReview);
    assert_eq!(rig.state(settled).await, MatchState::Confirmed);
    let searches = p.searches.load(Ordering::SeqCst);
    // Resumable: a second run finds nothing left to do and asks nobody anything.
    assert_eq!(job::run_pending(&m, Duration::ZERO).await, 0);
    assert_eq!(p.searches.load(Ordering::SeqCst), searches);
}

#[tokio::test]
async fn the_job_waits_for_a_failed_work_and_wakes_up_when_triggered() {
    let rig = Rig::new().await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    let m = Arc::new(rig.matcher(vec![p]));
    let trigger = MatchTrigger::new();
    let handle = job::spawn(
        m,
        &trigger,
        JobSettings {
            fill_pause: std::time::Duration::from_millis(10),
            pause: Duration::ZERO,
            idle: Duration::from_secs(3600),
        },
    );
    // The job is idle (nothing to do); a work arrives (a scan ended) and the trigger is pulled.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    trigger.trigger();
    let mut matched = false;
    for _ in 0..100 {
        if matching::get_match(&rig.db, id).await.unwrap().is_some() {
            matched = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    handle.abort();
    assert!(matched, "the job matched the new work after the trigger");
    assert_eq!(rig.state(id).await, MatchState::AutoMatched);
}

#[tokio::test]
async fn candidate_covers_are_fetched_for_the_inbox_and_cached() {
    let rig = Rig::new().await;
    let server = cover_server().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let mut a = candidate("fake", "A", "Dune", &["Frank Herbert"]);
    a.cover_urls = vec![format!("{}/cover.jpg", server.uri())];
    let b = candidate("fake", "B", "Dune", &["Frank Herbert Jr"]);
    let m = rig.matcher(vec![Arc::new(Fake::new("fake").with_results(vec![a, b]))]);
    m.match_work(id, false, 1).await.unwrap();

    let image = m.candidate_cover(id, "fake", "A").await.unwrap();
    assert_eq!(image.mime, "image/jpeg");
    assert_eq!(image.bytes.len(), 3000);
    m.candidate_cover(id, "fake", "A").await.unwrap();
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        1,
        "the second call came from memory"
    );
    assert!(
        m.candidate_cover(id, "fake", "B").await.is_none(),
        "no cover URL"
    );
    assert!(m.candidate_cover(id, "fake", "nope").await.is_none());
}

#[test]
fn the_threshold_comes_from_a_number_between_zero_and_one() {
    assert_eq!(MatcherConfig::with_threshold(None).unwrap().threshold, 0.85);
    assert_eq!(
        MatcherConfig::with_threshold(Some(" ")).unwrap().threshold,
        0.85
    );
    assert_eq!(
        MatcherConfig::with_threshold(Some("0.9"))
            .unwrap()
            .threshold,
        0.9
    );
    assert!(MatcherConfig::with_threshold(Some("1.5")).is_err());
    assert!(MatcherConfig::with_threshold(Some("high")).is_err());
    assert!(MatcherConfig::with_threshold(Some("-0.1")).is_err());
}

#[tokio::test]
async fn a_stricter_threshold_sends_a_good_match_to_review() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let p = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    let config = MatcherConfig::with_threshold(Some("1.0")).unwrap();
    let m = Matcher::with_cover_guard(
        rig.db.clone(),
        rig.config.path(),
        vec![p],
        config,
        CoverGuard::Disabled,
    )
    .unwrap();
    assert!(matches!(
        m.match_work(id, false, 1).await.unwrap(),
        MatchOutcome::NeedsReview { .. }
    ));
}

#[tokio::test]
async fn a_field_locked_while_the_providers_were_asked_is_not_overwritten() {
    let rig = Rig::new().await;
    let server = cover_server().await;
    let id = rig.work("dune", "Frank Herbert", None).await;
    // Between reading the work and writing the match, a person retitles it and locks the title.
    let p = Arc::new(
        Fake::new("fake")
            .with_results(vec![dune(
                "fake",
                Some(format!("{}/cover.jpg", server.uri())),
            )])
            .during_search(&rig.db, SearchHook::EditAndLockTitle(id)),
    );
    let outcome = rig.matcher(vec![p]).match_work(id, false, 9).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::Applied { .. }),
        "{outcome:?}"
    );
    let w = works::get(&rig.db, id).await.unwrap().unwrap();
    assert_eq!(
        w.work.title, "My own title",
        "the lock set after the snapshot wins over the provider's title"
    );
    assert_eq!(w.work.locked(), ["title"]);
    assert_eq!(
        w.work.description.as_deref(),
        Some("A desert planet."),
        "the unlocked fields are still filled"
    );
}

#[tokio::test]
async fn a_work_merged_away_while_matching_gets_nothing_written() {
    let rig = Rig::new().await;
    let server = cover_server().await;
    let id = rig.work("dune", "Frank Herbert", None).await;
    let into = rig.work("Another book", "Someone", None).await;
    let p = Arc::new(
        Fake::new("fake")
            .with_results(vec![dune(
                "fake",
                Some(format!("{}/cover.jpg", server.uri())),
            )])
            .during_search(&rig.db, SearchHook::MergeAway { work: id, into }),
    );
    let outcome = rig.matcher(vec![p]).match_work(id, false, 9).await.unwrap();
    assert_eq!(outcome, MatchOutcome::WorkGone);
    assert!(works::get(&rig.db, id).await.unwrap().is_none());
    assert!(
        matching::sources(&rig.db, id).await.unwrap().is_empty(),
        "no provider record for a work that is gone"
    );
    assert!(matching::get_match(&rig.db, id).await.unwrap().is_none());
    assert!(db::covers::get(&rig.db, id).await.unwrap().is_none());
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        0,
        "the cover was not even downloaded"
    );
    // The work it was merged into is untouched.
    let kept = works::get(&rig.db, into).await.unwrap().unwrap();
    assert_eq!(kept.work.title, "Another book");
    assert!(matching::sources(&rig.db, into).await.unwrap().is_empty());
    assert!(db::covers::get(&rig.db, into).await.unwrap().is_none());
}

#[tokio::test]
async fn a_person_applying_a_candidate_to_a_vanished_work_gets_no_such_work() {
    let rig = Rig::new().await;
    let m = rig.matcher(vec![Arc::new(Fake::new("fake"))]);
    let err = m.apply(4242, "fake", "D1", 1).await.unwrap_err();
    assert!(matches!(err, matcher::Error::NoSuchWork), "{err:?}");
}

#[tokio::test]
async fn covers_are_only_fetched_from_public_addresses() {
    let rig = Rig::new().await;
    let server = cover_server().await; // 127.0.0.1: loopback
    let id = rig.work("dune", "Frank Herbert", None).await;
    let provider = Arc::new(Fake::new("fake").with_results(vec![dune(
        "fake",
        Some(format!("{}/cover.jpg", server.uri())),
    )]));
    // The production guard: the match still works, the cover is not fetched.
    let m = Matcher::new(
        rig.db.clone(),
        rig.config.path(),
        vec![provider],
        MatcherConfig::default(),
    )
    .unwrap();
    let outcome = m.match_work(id, false, 9).await.unwrap();
    assert!(
        matches!(outcome, MatchOutcome::Applied { .. }),
        "{outcome:?}"
    );
    assert!(db::covers::get(&rig.db, id).await.unwrap().is_none());
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}

#[tokio::test]
async fn nothing_is_sent_about_a_work_of_a_library_that_opted_out() {
    let rig = Rig::new().await;
    let work = rig
        .work("Dune", "Frank Herbert", Some("9780441172719"))
        .await;
    let library = db::libraries::list(&rig.db).await.unwrap()[0].id;
    db::libraries::update(
        &rig.db,
        library,
        &db::libraries::LibraryUpdate {
            metadata_lookups: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let fake = Arc::new(Fake::new("fake").with_results(vec![dune("fake", None)]));
    let matcher = rig.matcher(vec![fake.clone()]);

    for force in [false, true] {
        assert_eq!(
            matcher.match_work(work, force, 100).await.unwrap(),
            MatchOutcome::LookupsDisabled,
            "force {force}"
        );
    }
    let search = matcher.search(work, Some("Dune"), None).await;
    assert!(
        matches!(search, Err(matcher::Error::LookupsDisabled)),
        "{search:?}"
    );
    let apply = matcher.apply(work, "fake", "D1", 100).await;
    assert!(
        matches!(apply, Err(matcher::Error::LookupsDisabled)),
        "{apply:?}"
    );
    assert!(matcher.candidate_cover(work, "fake", "D1").await.is_none());
    assert_eq!(job::run_pending(&matcher, Duration::ZERO).await, 0);
    assert_eq!(
        (
            fake.searches.load(Ordering::SeqCst),
            fake.lookups.load(Ordering::SeqCst)
        ),
        (0, 0),
        "no provider was asked"
    );
}

#[tokio::test]
async fn genres_come_from_every_provider_that_knows_the_book_and_locks_hold() {
    let rig = Rig::new().await;
    let isbn = "9780441172719";
    let mut ol = dune("openlibrary", None);
    ol.genres = vec!["Fiction, science fiction, general".into(), "Deserts".into()];
    let mut hardcover = dune("hardcover", None);
    hardcover.genres = vec!["Classics".into()];
    let matcher = rig.matcher(vec![
        Arc::new(Fake::new("openlibrary").with_isbn(isbn, ol)),
        Arc::new(Fake::new("hardcover").with_results(vec![hardcover])),
    ]);
    let id = rig.work("Dune", "Frank Herbert", None).await;
    let found = matcher.search(id, None, None).await.unwrap();
    assert!(!found.candidates.is_empty());
    let id2 = rig.work("Dune", "Frank Herbert", Some(isbn)).await;
    matcher.match_work(id2, false, 100).await.unwrap();
    let work = works::get(&rig.db, id2).await.unwrap().unwrap().work;
    assert!(
        work.genre_list().contains(&"science-fiction".to_owned()),
        "{work:?}"
    );
    assert!(work.tag_list().contains(&"Deserts".to_owned()));
}

/// Books matched before genres were kept: the stored record first, then the provider again.
#[tokio::test]
async fn older_books_are_filled_from_records_and_then_by_asking() {
    let rig = Rig::new().await;
    let isbn = "9780441172719";
    let with_record = rig.work("Dune", "Frank Herbert", None).await;
    let without = rig.work("Dune Messiah", "Frank Herbert", Some(isbn)).await;
    for (work, raw) in [
        (
            with_record,
            serde_json::json!({"provider": "googlebooks", "external_id": "a", "title": "Dune",
                "authors": [], "narrators": [], "cover_urls": [],
                "raw": {"volumeInfo": {"categories": ["Fiction / Science Fiction / Space Opera"]}}}),
        ),
        (
            without,
            serde_json::json!({"provider": "openlibrary", "external_id": "b", "title": "Dune",
                "authors": [], "narrators": [], "cover_urls": [], "raw": {}}),
        ),
    ] {
        sqlx::query(
            "INSERT INTO metadata_sources (work_id, provider, external_id, raw_json, fetched_at,
                 applied_at) VALUES (?, ?, 'x', ?, 1, 1)",
        )
        .bind(work)
        .bind(raw["provider"].as_str().unwrap())
        .bind(raw.to_string())
        .execute(rig.db.pool())
        .await
        .unwrap();
        sqlx::query("INSERT INTO genre_backfill (work_id, stage) VALUES (?, 'local')")
            .bind(work)
            .execute(rig.db.pool())
            .await
            .unwrap();
    }
    assert_eq!(matcher::fill::from_records(&rig.db, 100).await.unwrap(), 2);
    let genres = async |id| {
        works::get(&rig.db, id)
            .await
            .unwrap()
            .unwrap()
            .work
            .genre_list()
    };
    assert_eq!(genres(with_record).await, ["science-fiction"]);
    assert!(genres(without).await.is_empty());

    // Books still waiting to be matched go first.
    let mut fresh = dune("openlibrary", None);
    fresh.genres = vec!["Fantasy fiction".into()];
    let matcher = rig.matcher(vec![Arc::new(
        Fake::new("openlibrary").with_isbn(isbn, fresh),
    )]);
    assert_eq!(
        matcher.ask_next_genres(200, 0).await.unwrap(),
        matcher::fill::Asked::Busy
    );
    settle(&rig.db, &[with_record, without]).await;
    assert_eq!(
        matcher.ask_next_genres(200, 0).await.unwrap(),
        matcher::fill::Asked::Done(without)
    );
    assert_eq!(genres(without).await, ["fantasy"]);
    assert_eq!(
        matcher.ask_next_genres(200, 0).await.unwrap(),
        matcher::fill::Asked::Idle
    );
}

/// Matched works that wait for the fill, with nothing left to match.
async fn settle(db: &Db, works: &[i64]) {
    for id in works {
        matching::set_match(db, *id, MatchState::Confirmed, None, 1)
            .await
            .unwrap();
    }
}

/// Matched books whose records have no genres, waiting to be asked about.
async fn waiting_books(rig: &Rig, count: usize) -> Vec<i64> {
    let mut ids = Vec::new();
    for n in 0..count {
        let id = rig
            .work(&format!("Book {n}"), "Someone", Some("9780441172719"))
            .await;
        sqlx::query("INSERT INTO genre_backfill (work_id, stage) VALUES (?, 'ask')")
            .bind(id)
            .execute(rig.db.pool())
            .await
            .unwrap();
        ids.push(id);
    }
    settle(&rig.db, &ids).await;
    ids
}

async fn backfill_rows(db: &Db) -> Vec<(i64, i64, String, Option<i64>)> {
    sqlx::query_as(
        "SELECT work_id, attempts, answered, next_attempt_at FROM genre_backfill ORDER BY work_id",
    )
    .fetch_all(db.pool())
    .await
    .unwrap()
}

/// A 429 from one provider: the books move on, keep waiting for it and use no try; the others'
/// answers are kept.
#[tokio::test]
async fn a_cooling_provider_does_not_hold_the_fill_up_or_use_a_try() {
    let rig = Rig::new().await;
    let books = waiting_books(&rig, 2).await;
    let mut found = dune("openlibrary", None);
    found.genres = vec!["Fantasy fiction".into()];
    let google = Arc::new(Fake::new("googlebooks"));
    google.fail(Some(Failure::RateLimited(600)));
    let matcher = rig.matcher(vec![
        google.clone(),
        Arc::new(Fake::new("openlibrary").with_isbn("9780441172719", found)),
    ]);
    let at = 1_000_000;
    assert_eq!(
        matcher.ask_next_genres(at, 0).await.unwrap(),
        matcher::fill::Asked::Later(books[0])
    );
    // The same book is not asked again: the next one is.
    assert_eq!(
        matcher.ask_next_genres(at + 30, 60).await.unwrap(),
        matcher::fill::Asked::Paced,
        "paced by the last request"
    );
    assert_eq!(
        matcher.ask_next_genres(at + 90, 60).await.unwrap(),
        matcher::fill::Asked::Later(books[1])
    );
    assert_eq!(
        matcher.ask_next_genres(at + 200, 60).await.unwrap(),
        matcher::fill::Asked::Idle
    );
    assert_eq!(google.lookups.load(Ordering::SeqCst), 1);
    for (_, attempts, answered, next) in backfill_rows(&rig.db).await {
        assert_eq!((attempts, &*answered), (0, "[\"openlibrary\"]"));
        assert!(next.unwrap() >= at + 600);
    }
    let work = works::get(&rig.db, books[0]).await.unwrap().unwrap().work;
    assert_eq!(work.genre_list(), ["fantasy"]);
}

/// A refused key and a spent budget leave the books in the fill.
#[tokio::test]
async fn a_bad_key_or_a_spent_budget_loses_no_book() {
    let rig = Rig::new().await;
    let books = waiting_books(&rig, 1).await;
    let google = Arc::new(Fake::new("googlebooks"));
    google.fail(Some(Failure::Auth));
    let matcher = rig.matcher(vec![google.clone()]);
    let mut at = 1_000_000;
    for _ in 0..5 {
        assert_eq!(
            matcher.ask_next_genres(at, 0).await.unwrap(),
            matcher::fill::Asked::Later(books[0])
        );
        at += 7 * 60 * 60;
    }
    assert_eq!(backfill_rows(&rig.db).await.len(), 1);

    // Today's budget is spent: nothing is asked until tomorrow.
    let day: i64 = at / 86_400;
    sqlx::query(
        "INSERT OR REPLACE INTO genre_fill_usage (provider, day, requests)
         VALUES ('googlebooks', ?, ?)",
    )
    .bind(day)
    .bind(matcher::fill::daily_budget("googlebooks"))
    .execute(rig.db.pool())
    .await
    .unwrap();
    google.fail(None);
    let before = google.lookups.load(Ordering::SeqCst);
    assert_eq!(
        matcher.ask_next_genres(at, 0).await.unwrap(),
        matcher::fill::Asked::Later(books[0])
    );
    assert_eq!(google.lookups.load(Ordering::SeqCst), before);
    assert_eq!(backfill_rows(&rig.db).await[0].3, Some((day + 1) * 86_400));
}

/// An earlier, wrong match does not come back through the fill.
#[tokio::test]
async fn only_records_of_the_book_last_applied_are_used() {
    let rig = Rig::new().await;
    let id = rig.work("Dune", "Frank Herbert", None).await;
    for (provider, title, author, category, applied_at) in [
        ("googlebooks", "Cooking with Sand", "A Cook", "Cooking", 1),
        ("openlibrary", "Dune", "Frank Herbert", "Science fiction", 2),
    ] {
        let raw = match provider {
            "googlebooks" => serde_json::json!({"volumeInfo": {"categories": [category]}}),
            _ => serde_json::json!({"subject": [category]}),
        };
        let record = serde_json::json!({"provider": provider, "external_id": title,
            "title": title, "authors": [author], "narrators": [], "cover_urls": [], "raw": raw});
        sqlx::query(
            "INSERT INTO metadata_sources (work_id, provider, external_id, raw_json, fetched_at,
                 applied_at) VALUES (?, ?, ?, ?, 1, ?)",
        )
        .bind(id)
        .bind(provider)
        .bind(title)
        .bind(record.to_string())
        .bind(applied_at)
        .execute(rig.db.pool())
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO genre_backfill (work_id, stage) VALUES (?, 'local')")
        .bind(id)
        .execute(rig.db.pool())
        .await
        .unwrap();
    matcher::fill::from_records(&rig.db, 100).await.unwrap();
    let work = works::get(&rig.db, id).await.unwrap().unwrap().work;
    assert_eq!(work.genre_list(), ["science-fiction"]);
}

/// An outage costs no book its place; an answer that makes no sense does after three, each later.
#[tokio::test]
async fn outages_do_not_count_against_a_book_and_bad_answers_back_off() {
    let rig = Rig::new().await;
    let books = waiting_books(&rig, 1).await;
    let ol = Arc::new(Fake::new("openlibrary"));
    ol.fail(Some(Failure::Down));
    let matcher = rig.matcher(vec![ol.clone()]);
    let mut at = 1_000_000;
    let mut waits = Vec::new();
    for _ in 0..5 {
        assert_eq!(
            matcher.ask_next_genres(at, 0).await.unwrap(),
            matcher::fill::Asked::Later(books[0])
        );
        let (_, attempts, _, next) = backfill_rows(&rig.db).await.remove(0);
        assert_eq!(attempts, 0);
        waits.push(next.unwrap() - at);
        at = next.unwrap();
    }
    assert_eq!(waits, [900, 1800, 3600, 7200, 14_400]);

    ol.fail(Some(Failure::Garbled));
    for want in [3600, 4 * 3600] {
        matcher.ask_next_genres(at, 0).await.unwrap();
        let next = backfill_rows(&rig.db).await[0].3.unwrap();
        assert_eq!(next - at, want);
        at = next;
    }
    matcher.ask_next_genres(at, 0).await.unwrap();
    assert!(backfill_rows(&rig.db).await.is_empty());
}

/// A book whose matching fails every time waits like any failure and does not stop the fill.
#[tokio::test]
async fn a_match_that_errs_backs_off_and_lets_the_fill_run() {
    let rig = Rig::new().await;
    let books = waiting_books(&rig, 1).await;
    let isbn = "9780441172719";
    let broken = rig.work("Dune", "Frank Herbert", Some(isbn)).await;
    sqlx::query(
        "CREATE TRIGGER broken BEFORE INSERT ON metadata_sources
         BEGIN SELECT RAISE(ABORT, 'broken'); END",
    )
    .execute(rig.db.pool())
    .await
    .unwrap();
    let matcher = rig.matcher(vec![Arc::new(
        Fake::new("openlibrary").with_isbn(isbn, dune("openlibrary", None)),
    )]);
    assert_eq!(job::run_pending(&matcher, Duration::ZERO).await, 1);
    let failed = matching::get_match(&rig.db, broken).await.unwrap().unwrap();
    assert_eq!((failed.state, failed.attempts), (MatchState::Unmatched, 1));
    assert_eq!(job::run_pending(&matcher, Duration::ZERO).await, 0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert_eq!(
        matcher.ask_next_genres(now, 0).await.unwrap(),
        matcher::fill::Asked::Done(books[0])
    );
}
