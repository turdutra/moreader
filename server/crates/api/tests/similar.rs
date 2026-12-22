//! Similar books and recommendations (ADR 0027) through the real router, with a fake source of
//! lists and a local mock server for covers. The fetcher is stepped by hand.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use api::AppState;
use axum::http::StatusCode;
use common::{App, Library, Req, test_config};
use db::ItemKind;
use db::reads::{NewRead, ReadStatus};
use db::reviews::NewReview;
use matcher::similar::{DAILY_BUDGET, Fetched};
use matcher::{Candidate, Matcher, MatcherConfig, MetadataProvider};
use metadata::{Query, SimilarBook, SimilarList};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Default)]
struct Fake {
    /// Lists by Hardcover id; a missing id is an unknown book.
    lists: Mutex<HashMap<i64, Vec<SimilarBook>>>,
    by_isbn: Mutex<HashMap<String, i64>>,
    search: Mutex<Vec<Candidate>>,
    failing: Mutex<bool>,
    refused: Mutex<bool>,
    /// Every request made, as it was asked.
    asked: Mutex<Vec<String>>,
}

impl Fake {
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    fn list(&self, id: i64, books: Vec<SimilarBook>) {
        self.lists.lock().unwrap().insert(id, books);
    }
}

fn record(id: i64) -> Candidate {
    Candidate {
        provider: "hardcover".into(),
        external_id: id.to_string(),
        ..Default::default()
    }
}

#[async_trait::async_trait]
impl MetadataProvider for Fake {
    fn name(&self) -> &'static str {
        "hardcover"
    }
    async fn lookup_isbn(&self, isbn: &str) -> metadata::Result<Option<Candidate>> {
        self.asked.lock().unwrap().push(format!("isbn {isbn}"));
        Ok(self.by_isbn.lock().unwrap().get(isbn).map(|id| record(*id)))
    }
    async fn search(&self, query: &Query) -> metadata::Result<Vec<Candidate>> {
        let asked = format!("search {} / {:?}", query.title, query.author);
        self.asked.lock().unwrap().push(asked);
        Ok(self.search.lock().unwrap().clone())
    }
    fn offers_similar(&self) -> bool {
        true
    }
    async fn similar_books(&self, book_id: i64) -> metadata::Result<Option<SimilarList>> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("similar {book_id}"));
        if *self.refused.lock().unwrap() {
            return Err(metadata::Error::Auth {
                provider: "hardcover",
                message: "bad token".into(),
            });
        }
        if *self.failing.lock().unwrap() {
            return Err(metadata::Error::Http {
                provider: "hardcover",
                status: Some(503),
                message: "down".into(),
            });
        }
        Ok(self
            .lists
            .lock()
            .unwrap()
            .get(&book_id)
            .map(|books| SimilarList {
                ids: books.iter().map(|b| b.id).collect(),
                books: books.clone(),
            }))
    }
}

fn book(id: i64, title: &str, author: &str) -> SimilarBook {
    SimilarBook {
        id,
        title: title.into(),
        authors: vec![author.into()],
        slug: format!("book-{id}"),
        ..Default::default()
    }
}

struct Rig {
    lib: Library,
    fake: Arc<Fake>,
    matcher: Arc<Matcher>,
    reader: i64,
}

async fn rig_of(providers: Vec<Arc<dyn MetadataProvider>>, fake: Arc<Fake>) -> Rig {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let matcher = Arc::new(
        Matcher::with_cover_guard(
            db.clone(),
            dir.path(),
            providers,
            MatcherConfig::default(),
            matcher::CoverGuard::Disabled,
        )
        .unwrap(),
    );
    let state = AppState::with_config(db, test_config())
        .with_config_dir(dir.path())
        .with_matcher(matcher.clone());
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    let reader = app.create_user(&admin, "reader", "user").await;
    let user = app.token("reader", "test").await;
    let files = tempfile::tempdir().unwrap();
    let library = db::libraries::create(app.db(), "Books", files.path().to_str().unwrap(), None)
        .await
        .unwrap();
    Rig {
        lib: Library {
            app,
            admin,
            user,
            dir: files,
            library_id: library.id,
        },
        fake,
        matcher,
        reader,
    }
}

async fn rig() -> Rig {
    let fake = Arc::new(Fake::default());
    rig_of(vec![fake.clone()], fake).await
}

fn now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
}

impl Rig {
    fn db(&self) -> &db::Db {
        self.lib.app.db()
    }

    /// A book of the library, with a file.
    async fn book(&self, title: &str, author: &str) -> i64 {
        let work = self.lib.work(title, author).await;
        let file = format!("{work}.epub");
        self.lib
            .item(work, ItemKind::Epub, &file, &[(&file, 10)])
            .await;
        work
    }

    /// Say that a work was matched to this Hardcover book.
    async fn matched(&self, work: i64, hardcover_id: i64) {
        sqlx::query(
            "INSERT INTO metadata_sources
                 (work_id, provider, external_id, raw_json, fetched_at, applied_at)
             VALUES (?, 'hardcover', ?, '{}', 1, 1)",
        )
        .bind(work)
        .bind(hardcover_id.to_string())
        .execute(self.db().pool())
        .await
        .unwrap();
    }

    async fn set(&self, sql: &'static str, value: &str, work: i64) {
        sqlx::query(sql)
            .bind(value)
            .bind(work)
            .execute(self.db().pool())
            .await
            .unwrap();
    }

    async fn rate(&self, work: i64, stars: i64) {
        let review = NewReview {
            rating_half_stars: Some(stars),
            body: String::new(),
        };
        db::reviews::upsert(self.db(), self.reader, work, &review, now())
            .await
            .unwrap();
    }

    async fn read(&self, work: i64, status: ReadStatus) {
        let read = NewRead {
            status,
            started_on: None,
            finished_on: (status == ReadStatus::Finished).then(|| "2025-01-02".into()),
            format_hint: None,
        };
        db::reads::insert(self.db(), self.reader, work, &read, now())
            .await
            .unwrap();
    }

    async fn get(&self, uri: &str) -> Value {
        let r = self.lib.get(uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json
    }

    async fn similar(&self, work: i64) -> Value {
        self.get(&format!("/api/v1/works/{work}/similar")).await
    }

    async fn recommendations(&self) -> Value {
        self.get("/api/v1/me/recommendations").await
    }

    /// Fetch everything that is waited for.
    async fn fetch(&self) {
        for _ in 0..100 {
            match self.matcher.fetch_next_similar(now()).await.unwrap() {
                Fetched::Done(_) => {}
                Fetched::Idle => return,
                Fetched::Later(at) => panic!("asked to wait until {at}"),
            }
        }
        panic!("the queue never ran out");
    }
}

/// The items as `w<id>` (library) and `x<id>` (external).
fn keys(answer: &Value) -> Vec<String> {
    answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            assert_ne!(i["work"].is_null(), i["external"].is_null(), "{i}");
            match i["work"]["id"].as_i64() {
                Some(id) => format!("w{id}"),
                None => format!("x{}", i["external"]["id"]),
            }
        })
        .collect()
}

#[tokio::test]
async fn without_hardcover_the_library_answers_and_nothing_is_queued() {
    let fake = Arc::new(Fake::default());
    let t = rig_of(Vec::new(), fake).await;
    let this = t.book("Iliad", "Homer").await;
    let author = t.book("Odyssey", "Homer").await;
    let shared = t.book("Aeneid", "Virgil").await;
    let one = t.book("Emma", "Austen").await;
    for (work, genres) in [
        (this, r#"["poetry","classics"]"#),
        (shared, r#"["classics","poetry"]"#),
        (one, r#"["classics"]"#),
    ] {
        t.set("UPDATE works SET genres = ? WHERE id = ?", genres, work)
            .await;
    }
    let r = t.similar(this).await;
    assert_eq!(r["status"], "ready");
    assert_eq!(r["source"], "library");
    assert_eq!(keys(&r), [format!("w{author}"), format!("w{shared}")]);
    assert_eq!(r["items"][0]["because"], json!([]));
    assert_eq!(
        t.matcher.fetch_next_similar(now()).await.unwrap(),
        Fetched::Idle
    );

    // No liked book, no suggestion; with one, its neighbours.
    assert_eq!(keys(&t.recommendations().await), [""; 0]);
    t.rate(this, 7).await;
    assert_eq!(keys(&t.recommendations().await), [""; 0]);
    t.rate(this, 8).await;
    let r = t.recommendations().await;
    assert_eq!(keys(&r), [format!("w{author}"), format!("w{shared}")]);
    assert_eq!(
        r["items"][0]["because"],
        json!([{"work_id": this, "title": "Iliad"}])
    );
}

#[tokio::test]
async fn a_list_is_fetched_once_and_splits_into_library_and_others() {
    let t = rig().await;
    let this = t.book("Iliad", "Homer").await;
    t.matched(this, 1).await;
    let by_id = t.book("Something else", "Someone").await;
    t.matched(by_id, 12).await;
    let by_isbn = t.book("Another name", "Nobody").await;
    t.set(
        "UPDATE works SET isbn = ? WHERE id = ?",
        "9780141439471",
        by_isbn,
    )
    .await;
    let by_title = t.book("The Áeneid", "Virgil").await;
    let mut isbn = book(13, "Frankenstein", "Mary Shelley");
    isbn.isbns = vec!["9780141439471".into()];
    let mut other = book(14, "Theogony", "Hesiod");
    other.published_year = Some(-700);
    other.description = Some("Gods.".into());
    other.image_url = Some("http://127.0.0.1:1/x.png".into());
    t.fake.list(
        1,
        vec![
            other,
            book(11, "Aeneid", "Virgil"),
            book(12, "Twelve", "A"),
            isbn,
            // This very book, and a second record of an outside one.
            book(15, "Iliad", "Homer"),
            book(16, "Theogony", "Hesiod"),
        ],
    );

    let first = t.similar(this).await;
    assert_eq!(
        (&first["status"], &first["source"]),
        (&json!("pending"), &json!("library"))
    );
    t.similar(this).await;
    t.fetch().await;
    assert_eq!(t.fake.asked(), ["similar 1"]);

    let r = t.similar(this).await;
    assert_eq!(
        (&r["status"], &r["source"]),
        (&json!("ready"), &json!("hardcover"))
    );
    assert_eq!(
        keys(&r),
        [
            format!("w{by_title}"),
            format!("w{by_id}"),
            format!("w{by_isbn}"),
            "x14".to_owned()
        ]
    );
    assert_eq!(
        r["items"][3]["external"],
        json!({
            "id": 14, "provider": "hardcover", "title": "Theogony", "authors": ["Hesiod"], "published_year": -700,
            "description": "Gods.", "url": "https://hardcover.app/books/book-14",
            "cover_url": format!("/api/v1/works/{this}/similar/14/cover"),
        })
    );
    t.fetch().await;
    assert_eq!(
        t.fake.asked(),
        [""; 0],
        "a fresh list is not asked for again"
    );

    // A hidden book is neither offered from the library nor as an outside one.
    db::hidden::hide(
        t.db(),
        &db::access::Access::unrestricted(t.reader),
        &[by_id],
        now(),
    )
    .await
    .unwrap();
    assert_eq!(
        keys(&t.similar(this).await),
        [
            format!("w{by_title}"),
            format!("w{by_isbn}"),
            "x14".to_owned()
        ]
    );

    // An old list is shown while a new one is fetched.
    sqlx::query("UPDATE similar_lists SET fetched_at = fetched_at - 31 * 86400")
        .execute(t.db().pool())
        .await
        .unwrap();
    let old = t.similar(this).await;
    assert_eq!(
        (&old["status"], &old["source"]),
        (&json!("pending"), &json!("hardcover"))
    );
    assert_eq!(keys(&old).len(), 3);
    *t.fake.failing.lock().unwrap() = true;
    t.fetch().await;
    let kept = t.similar(this).await;
    assert_eq!((&kept["status"], keys(&kept).len()), (&json!("ready"), 3));
}

#[tokio::test]
async fn empty_and_failed_answers_are_remembered() {
    let t = rig().await;
    let none = t.book("Iliad", "Homer").await;
    t.matched(none, 1).await;
    t.fake.list(1, Vec::new());
    let unknown = t.book("Odyssey", "Virgil").await;
    t.matched(unknown, 2).await;
    let broken = t.book("Aeneid", "Ovid").await;
    t.matched(broken, 3).await;

    for work in [none, unknown] {
        t.similar(work).await;
    }
    t.fetch().await;
    *t.fake.failing.lock().unwrap() = true;
    t.similar(broken).await;
    t.fetch().await;
    assert_eq!(t.fake.asked(), ["similar 1", "similar 2", "similar 3"]);
    for work in [none, unknown, broken] {
        let r = t.similar(work).await;
        assert_eq!(
            (&r["status"], &r["source"]),
            (&json!("ready"), &json!("library"))
        );
    }
    // A failure is tried again after an hour, an empty answer after a week.
    let later = now() + 2 * 3600;
    assert!(
        t.matcher
            .similar_known(broken, later)
            .await
            .unwrap()
            .pending
    );
    assert!(!t.matcher.similar_known(none, later).await.unwrap().pending);
    assert!(
        t.matcher
            .similar_known(none, now() + 8 * 86_400)
            .await
            .unwrap()
            .pending
    );
}

#[tokio::test]
async fn a_book_is_found_by_isbn_or_a_sure_search_and_only_book_facts_are_sent() {
    let t = rig().await;
    let identified = t.book("Iliad", "Homer").await;
    t.set(
        "UPDATE works SET isbn = ? WHERE id = ?",
        "9780140275360",
        identified,
    )
    .await;
    t.fake
        .by_isbn
        .lock()
        .unwrap()
        .insert("9780140275360".into(), 5);
    t.fake.list(5, vec![book(50, "Theogony", "Hesiod")]);
    t.rate(identified, 10).await;
    t.similar(identified).await;
    t.fetch().await;
    assert_eq!(t.fake.asked(), ["isbn 9780140275360", "similar 5"]);
    assert_eq!(keys(&t.similar(identified).await), ["x50"]);

    let searched = t.book("Emma", "Jane Austen").await;
    let hit = |id: i64, title: &str, author: &str| Candidate {
        title: title.into(),
        authors: vec![author.into()],
        ..record(id)
    };
    *t.fake.search.lock().unwrap() = vec![hit(7, "Emma", "Jane Austen")];
    t.fake.list(7, vec![book(70, "Persuasion", "Jane Austen")]);
    t.similar(searched).await;
    t.fetch().await;
    assert_eq!(
        t.fake.asked(),
        ["search Emma / Some(\"Jane Austen\")", "similar 7"]
    );
    assert_eq!(keys(&t.similar(searched).await), ["x70"]);

    // A search that is not sure gives nothing rather than another book's list.
    let unsure = t.book("Beowulf", "Unknown Poet").await;
    *t.fake.search.lock().unwrap() = vec![hit(8, "Grendel", "John Gardner")];
    t.similar(unsure).await;
    t.fetch().await;
    assert_eq!(t.fake.asked().len(), 1);
    let r = t.similar(unsure).await;
    assert_eq!(
        (&r["status"], &r["source"]),
        (&json!("ready"), &json!("library"))
    );
    assert_eq!(
        t.matcher.fetch_next_similar(now()).await.unwrap(),
        Fetched::Idle
    );

    // A library that opted out of lookups sends nothing.
    sqlx::query("UPDATE libraries SET metadata_lookups = 0")
        .execute(t.db().pool())
        .await
        .unwrap();
    let r = t.similar(identified).await;
    assert_eq!(
        (&r["status"], &r["source"]),
        (&json!("ready"), &json!("library"))
    );
    assert_eq!(t.fake.asked(), [""; 0]);
}

#[tokio::test]
async fn the_daily_budget_holds_the_queue() {
    let t = rig().await;
    let work = t.book("Iliad", "Homer").await;
    t.matched(work, 1).await;
    t.similar(work).await;
    let day = now() / 86_400;
    for _ in 0..DAILY_BUDGET {
        db::similar::count_request(t.db(), day).await.unwrap();
    }
    assert!(matches!(
        t.matcher.fetch_next_similar(now()).await.unwrap(),
        Fetched::Later(_)
    ));
    assert_eq!(t.similar(work).await["status"], "pending");
    assert_eq!(t.fake.asked(), [""; 0]);
}

#[tokio::test]
async fn recommendations_leave_out_what_was_read_and_keep_series_in_order() {
    let t = rig().await;
    let first = t.book("Liked one", "A").await;
    t.matched(first, 1).await;
    let second = t.book("Liked two", "B").await;
    t.matched(second, 2).await;
    let read = t.book("Read already", "C").await;
    let wanted = t.book("Wanted", "D").await;
    let dropped = t.book("Dropped", "E").await;
    let saga = db::works::series_get_or_create(t.db(), "Saga")
        .await
        .unwrap();
    let mut volumes = Vec::new();
    for n in 1..=3 {
        let v = t.book(&format!("Saga {n}"), "F").await;
        sqlx::query("UPDATE works SET series_id = ?, series_index = ? WHERE id = ?")
            .bind(saga)
            .bind(f64::from(n))
            .bind(v)
            .execute(t.db().pool())
            .await
            .unwrap();
        volumes.push(v);
    }
    t.rate(first, 10).await;
    t.rate(second, 8).await;
    t.read(read, ReadStatus::Finished).await;
    t.read(dropped, ReadStatus::Abandoned).await;
    t.read(wanted, ReadStatus::Want).await;
    t.read(volumes[0], ReadStatus::Finished).await;

    let mut far = book(34, "Far volume", "G");
    far.series = Some("Cycle".into());
    far.series_index = Some(3.0);
    t.fake.list(
        1,
        vec![
            book(20, "Read already", "C"),
            book(21, "Liked two", "B"),
            book(22, "Saga 3", "F"),
            book(23, "Saga 2", "F"),
            book(30, "Outside", "Z"),
            far,
        ],
    );
    t.fake.list(
        2,
        vec![
            book(24, "Dropped", "E"),
            book(25, "Wanted", "D"),
            book(30, "Outside", "Z"),
        ],
    );

    assert_eq!(t.recommendations().await["status"], "pending");
    t.fetch().await;
    let r = t.recommendations().await;
    assert_eq!(r["status"], "ready");
    // In both lists first; then by stars and place.
    assert_eq!(
        keys(&r),
        [
            "x30".to_owned(),
            format!("w{wanted}"),
            format!("w{}", volumes[1])
        ]
    );
    assert_eq!(
        r["items"][0]["because"],
        json!([
            {"work_id": first, "title": "Liked one"},
            {"work_id": second, "title": "Liked two"},
        ])
    );
    assert_eq!(
        r["items"][0]["external"]["cover_url"],
        Value::Null,
        "it has no picture"
    );
}

#[tokio::test]
async fn covers_and_lists_stop_at_the_access_rules() {
    let server = MockServer::start().await;
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.resize(2000, 0);
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(png.clone()))
        .expect(1)
        .mount(&server)
        .await;

    let t = rig().await;
    let this = t.book("Iliad", "Homer").await;
    t.matched(this, 1).await;
    // A book of a library the reader may not use.
    let elsewhere = tempfile::tempdir().unwrap();
    let locked = db::libraries::create(t.db(), "Locked", elsewhere.path().to_str().unwrap(), None)
        .await
        .unwrap();
    let secret = t.lib.work("Secret Theogony", "Hesiod").await;
    let item = db::items::NewItem {
        library_id: locked.id,
        work_id: secret,
        kind: ItemKind::Epub,
        root_path: "s.epub".into(),
        duration_s: None,
        pages: None,
        files: vec![db::items::NewItemFile {
            path: "s.epub".into(),
            fingerprint: "fp-secret".into(),
            size: 1,
            track_no: None,
            duration_s: None,
        }],
    };
    db::items::insert(t.db(), &item).await.unwrap();
    t.matched(secret, 2).await;
    let r = t
        .lib
        .app
        .send(
            Req::patch(&format!("/api/v1/users/{}", t.reader))
                .bearer(&t.lib.admin)
                .json(json!({"library_access": "some", "library_ids": [t.lib.library_id]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    let mut outside = book(2, "Secret Theogony", "Hesiod");
    outside.image_url = Some(format!("{}/cover.png", server.uri()));
    t.fake.list(1, vec![outside, book(3, "No picture", "X")]);
    t.similar(this).await;
    t.fetch().await;

    let r = t.similar(this).await;
    // Like any other book that is not in the library: nothing of the local one shows.
    assert_eq!(keys(&r), ["x2", "x3"]);
    assert!(!r.to_string().contains(&format!("/works/{secret}/")));

    let cover = |work: i64, id: i64| format!("/api/v1/works/{work}/similar/{id}/cover");
    for _ in 0..2 {
        let got = t.lib.get(&cover(this, 2)).await;
        assert_eq!(got.status, StatusCode::OK);
        assert_eq!(got.body, png);
    }
    for uri in [
        cover(this, 3),
        cover(this, 99),
        cover(secret, 2),
        cover(999, 2),
    ] {
        assert_eq!(t.lib.get(&uri).await.status, StatusCode::NOT_FOUND, "{uri}");
    }
    let similar = format!("/api/v1/works/{secret}/similar");
    assert_eq!(t.lib.get(&similar).await.status, StatusCode::NOT_FOUND);
}

impl Rig {
    /// A book in a library the reader will not be allowed to use.
    async fn locked_book(&self, library: i64, title: &str, author: &str) -> i64 {
        let work = self.lib.work(title, author).await;
        let file = format!("{work}.epub");
        let item = db::items::NewItem {
            library_id: library,
            work_id: work,
            kind: ItemKind::Epub,
            root_path: file.clone(),
            duration_s: None,
            pages: None,
            files: vec![db::items::NewItemFile {
                path: file.clone(),
                fingerprint: file,
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        };
        db::items::insert(self.db(), &item).await.unwrap();
        work
    }

    async fn restrict(&self, patch: Value) {
        let r = self
            .lib
            .app
            .send(
                Req::patch(&format!("/api/v1/users/{}", self.reader))
                    .bearer(&self.lib.admin)
                    .json(patch),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    }

    async fn series(&self, work: i64, name: &str, index: f64) {
        let series = db::works::series_get_or_create(self.db(), name)
            .await
            .unwrap();
        sqlx::query("UPDATE works SET series_id = ?, series_index = ? WHERE id = ?")
            .bind(series)
            .bind(index)
            .bind(work)
            .execute(self.db().pool())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn an_age_limit_leaves_only_the_books_of_the_library() {
    let server = MockServer::start().await;
    let t = rig().await;
    let this = t.book("Iliad", "Homer").await;
    t.matched(this, 1).await;
    let near = t.book("Odyssey", "Homer").await;
    let listed = t.book("Aeneid", "Virgil").await;
    t.matched(listed, 3).await;
    for work in [this, near, listed] {
        t.set(
            "UPDATE works SET age_rating = ? WHERE id = ?",
            "Everyone",
            work,
        )
        .await;
    }
    t.rate(this, 10).await;
    t.restrict(json!({"max_age_rating": "Teen", "allow_unrated": false}))
        .await;
    let mut outside = book(2, "Theogony", "Hesiod");
    outside.image_url = Some(format!("{}/cover.png", server.uri()));

    t.fake
        .list(1, vec![outside.clone(), book(3, "Aeneid", "Virgil")]);
    t.similar(this).await;
    t.recommendations().await;
    t.fetch().await;
    let r = t.similar(this).await;
    assert_eq!(r["source"], "hardcover");
    assert_eq!(keys(&r), [format!("w{listed}")]);
    assert_eq!(keys(&t.recommendations().await), [format!("w{listed}")]);
    let cover = format!("/api/v1/works/{this}/similar/2/cover");
    assert_eq!(t.lib.get(&cover).await.status, StatusCode::NOT_FOUND);
    assert!(server.received_requests().await.unwrap().is_empty());

    // A list with nothing of the library: the library's own books instead.
    t.fake.list(1, vec![outside]);
    sqlx::query("UPDATE similar_lists SET fetched_at = 0")
        .execute(t.db().pool())
        .await
        .unwrap();
    t.similar(this).await;
    t.fetch().await;
    let r = t.similar(this).await;
    assert_eq!(r["source"], "library");
    assert_eq!(keys(&r), [format!("w{near}")]);
    assert_eq!(keys(&t.recommendations().await), [format!("w{near}")]);
}

#[tokio::test]
async fn a_cover_is_asked_for_with_the_id_its_list_has() {
    let t = rig().await;
    let first = t.book("Liked one", "A").await;
    t.matched(first, 1).await;
    let second = t.book("Liked two", "B").await;
    t.matched(second, 2).await;
    t.rate(first, 8).await;
    t.rate(second, 10).await;
    // Two records of one book, one in each list; the stronger list has the higher id.
    let mut low = book(30, "Outside", "Z");
    low.image_url = Some("http://127.0.0.1:1/30.png".into());
    let mut high = book(31, "Outside", "Z");
    high.image_url = Some("http://127.0.0.1:1/31.png".into());
    t.fake.list(1, vec![low]);
    t.fake.list(2, vec![high]);
    t.recommendations().await;
    t.fetch().await;
    let r = t.recommendations().await;
    assert_eq!(keys(&r), ["x31"]);
    assert_eq!(
        r["items"][0]["external"]["cover_url"],
        format!("/api/v1/works/{second}/similar/31/cover")
    );
}

#[tokio::test]
async fn a_locked_library_shows_in_neither_row() {
    let t = rig().await;
    let elsewhere = tempfile::tempdir().unwrap();
    let locked = db::libraries::create(t.db(), "Locked", elsewhere.path().to_str().unwrap(), None)
        .await
        .unwrap();
    let liked = t.book("Liked", "Homer").await;
    let open = t.book("Open", "Homer").await;
    let author = t.locked_book(locked.id, "Zorb author", "Homer").await;
    let sequel = t.locked_book(locked.id, "Zorb sequel", "Other").await;
    let hidden_like = t.locked_book(locked.id, "Zorb liked", "Homer").await;
    t.series(liked, "Saga", 1.0).await;
    t.series(sequel, "Saga", 2.0).await;
    t.rate(liked, 8).await;
    t.rate(hidden_like, 10).await;
    t.restrict(json!({"library_access": "some", "library_ids": [t.lib.library_id]}))
        .await;

    for r in [t.similar(liked).await, t.recommendations().await] {
        assert_eq!(keys(&r), [format!("w{open}")], "{r}");
        assert!(!r.to_string().contains("Zorb"), "{r}");
    }
    let r = t.recommendations().await;
    assert_eq!(
        r["items"][0]["because"],
        json!([{"work_id": liked, "title": "Liked"}])
    );
    for work in [author, sequel, hidden_like] {
        assert!(!keys(&r).contains(&format!("w{work}")));
    }
}

#[tokio::test]
async fn a_refused_key_holds_the_queue_and_comics_are_not_searched() {
    let t = rig().await;
    let comic = t.lib.work("Saga of pictures", "A").await;
    t.lib
        .item(comic, ItemKind::Comic, "c.cbz", &[("c.cbz", 10)])
        .await;
    t.similar(comic).await;
    t.fetch().await;
    assert_eq!(t.fake.asked(), [""; 0]);

    let one = t.book("Iliad", "Homer").await;
    t.matched(one, 1).await;
    let two = t.book("Emma", "Austen").await;
    t.matched(two, 2).await;
    *t.fake.refused.lock().unwrap() = true;
    t.similar(one).await;
    t.similar(two).await;
    for _ in 0..3 {
        assert!(matches!(
            t.matcher.fetch_next_similar(now()).await.unwrap(),
            Fetched::Later(_)
        ));
    }
    assert_eq!(t.fake.asked().len(), 1);
}

#[tokio::test]
async fn lists_no_work_leads_to_are_removed_in_time() {
    let t = rig().await;
    let work = t.book("Iliad", "Homer").await;
    t.matched(work, 1).await;
    let one = |id| db::similar::Book {
        hardcover_id: id,
        title: "T".into(),
        slug: "t".into(),
        ..Default::default()
    };
    db::similar::store_list(t.db(), 1, &[10], &[one(10)], 0)
        .await
        .unwrap();
    db::similar::store_list(t.db(), 2, &[20], &[one(20)], 0)
        .await
        .unwrap();
    assert_eq!(db::similar::purge(t.db(), 0).await.unwrap(), 0);
    assert_eq!(db::similar::purge(t.db(), 1).await.unwrap(), 2);
    let left = db::similar::books(t.db(), &[10, 20]).await.unwrap();
    assert_eq!(left.keys().collect::<Vec<_>>(), [&10]);
}

/// `cargo test -p api --test similar -- --ignored --nocapture`
#[tokio::test]
#[ignore = "a measurement, not a check"]
async fn ten_thousand_books() {
    let t = rig_of(Vec::new(), Arc::new(Fake::default())).await;
    let genres = ["fantasy", "war", "poetry", "classics", "horror", "history"];
    let mut ids = Vec::new();
    for i in 0..10_000 {
        let work = t
            .book(&format!("Book {i}"), &format!("Author {}", i % 900))
            .await;
        let list = json!([genres[i % 6], genres[(i / 6) % 6], genres[(i / 36) % 6]]).to_string();
        t.set("UPDATE works SET genres = ? WHERE id = ?", &list, work)
            .await;
        ids.push(work);
    }
    for work in ids.iter().step_by(400).take(20) {
        t.rate(*work, 10).await;
    }
    let start = Instant::now();
    assert_eq!(keys(&t.similar(ids[5]).await).len(), 10);
    println!("similar: {:?}", start.elapsed());
    let start = Instant::now();
    assert!(!keys(&t.recommendations().await).is_empty());
    println!("recommendations: {:?}", start.elapsed());
}

#[tokio::test]
async fn a_series_suggests_other_books_and_never_its_own() {
    let t = rig().await;
    let mut volumes = Vec::new();
    // More volumes than the row has room for.
    for i in 1..=12 {
        let id = t.book(&format!("Earthsea {i}"), "Le Guin").await;
        t.series(id, "Earthsea", f64::from(i)).await;
        volumes.push(id);
    }
    let single = t.book("The Dispossessed", "Le Guin").await;
    let second = t.book("Orsinia 2", "Le Guin").await;
    t.series(second, "Orsinia", 2.0).await;
    let first = t.book("Orsinia 1", "Le Guin").await;
    t.series(first, "Orsinia", 1.0).await;
    t.book("Emma", "Jane Austen").await;
    let series: i64 = sqlx::query_scalar("SELECT series_id FROM works WHERE id = ?")
        .bind(volumes[0])
        .fetch_one(t.db().pool())
        .await
        .unwrap();
    let uri = format!("/api/v1/series/{series}/similar");

    // The library's own guess: another series by its first volume.
    let r = t.get(&uri).await;
    assert_eq!(r["source"], json!("library"));
    let mut found = keys(&r);
    found.sort();
    let mut expected = [format!("w{single}"), format!("w{first}")];
    expected.sort();
    assert_eq!(found, expected);

    // Hardcover's list of the first volume, without what belongs to the series.
    t.matched(volumes[0], 1).await;
    let mut missing = book(20, "Earthsea 13", "Le Guin");
    missing.series = Some("EARTHSEA".into());
    t.fake.list(
        1,
        vec![
            book(21, "Earthsea 2", "Le Guin"),
            missing,
            book(22, "Orsinia 2", "Le Guin"),
            book(23, "Orsinia 1", "Le Guin"),
            book(24, "Kindred", "Octavia Butler"),
        ],
    );
    t.get(&uri).await;
    t.fetch().await;
    let r = t.get(&uri).await;
    assert_eq!(r["source"], json!("hardcover"));
    assert_eq!(keys(&r), [format!("w{second}"), "x24".to_owned()]);
}
