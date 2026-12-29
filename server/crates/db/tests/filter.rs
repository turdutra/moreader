//! The filter language run against a real database: every condition, the combinators, sorting,
//! the access fragment inside filters, and injection attempts.

mod support;

use db::access::Access;
use db::filter::{Filter, check_references};
use db::reads::{NewRead, ReadFormat, ReadStatus};
use db::works::{NewContributor, NewWork, Sort};
use db::{ContributorRole, Db, ItemKind, UserRole, libraries, progress, reads, reviews, works};
use serde_json::{Value, json};

struct Lib {
    db: Db,
    lib1: i64,
    lib2: i64,
    me: i64,
    other: i64,
    dune: i64,
    emma: i64,
    akira: i64,
    raven: i64,
}

#[allow(clippy::too_many_arguments)]
async fn add(
    db: &Db,
    title: &str,
    author: &str,
    narrator: Option<&str>,
    series: Option<(&str, f64)>,
    lang: Option<&str>,
    genres: &[&str],
    tags: &[&str],
    age: Option<&str>,
    lib: i64,
    kind: ItemKind,
) -> i64 {
    let series_id = match series {
        Some((name, _)) => Some(works::series_get_or_create(db, name).await.unwrap()),
        None => None,
    };
    let mut authors = vec![NewContributor::new(author, ContributorRole::Author)];
    if let Some(n) = narrator {
        authors.push(NewContributor::new(n, ContributorRole::Narrator));
    }
    let id = works::insert(
        db,
        &NewWork {
            title: title.into(),
            series_id,
            series_index: series.map(|s| s.1),
            language: lang.map(str::to_owned),
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            tags: tags.iter().map(|g| (*g).to_owned()).collect(),
            age_rating: age.map(str::to_owned),
            authors,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    support::item(db, id, lib, kind, title).await;
    id
}

async fn lib() -> Lib {
    let db = Db::open_in_memory().await.unwrap();
    let lib1 = libraries::create(&db, "One", "/one", None)
        .await
        .unwrap()
        .id;
    let lib2 = libraries::create(&db, "Two", "/two", None)
        .await
        .unwrap()
        .id;
    let me = support::user(&db, "me", UserRole::User).await;
    let other = support::user(&db, "other", UserRole::User).await;
    let dune = add(
        &db,
        "Dune",
        "Frank Herbert",
        Some("Scott Brick"),
        Some(("Dune", 1.0)),
        Some("en"),
        &["Science Fiction"],
        &["desert", "canon"],
        None,
        lib1,
        ItemKind::Epub,
    )
    .await;
    let emma = add(
        &db,
        "Emma",
        "Jane Austen",
        None,
        None,
        Some("en-GB"),
        &["Romance"],
        &["canon"],
        Some("Everyone"),
        lib1,
        ItemKind::Pdf,
    )
    .await;
    let akira = add(
        &db,
        "Akira",
        "Katsuhiro Otomo",
        None,
        Some(("Akira", 1.0)),
        Some("ja"),
        &["Science Fiction", "Action"],
        &[],
        Some("Mature 17+"),
        lib2,
        ItemKind::Comic,
    )
    .await;
    let raven = add(
        &db,
        "The Raven",
        "Edgar Allan Poe",
        Some("Bob"),
        None,
        Some("en"),
        &[],
        &["poem"],
        Some("Teen"),
        lib2,
        ItemKind::Audio,
    )
    .await;
    Lib {
        db,
        lib1,
        lib2,
        me,
        other,
        dune,
        emma,
        akira,
        raven,
    }
}

impl Lib {
    async fn access(&self, user: i64) -> Access {
        db::access::load(&self.db, user).await.unwrap().unwrap()
    }

    async fn q(&self, f: Value) -> Vec<String> {
        self.q_as(self.me, f, None).await
    }

    async fn q_as(&self, user: i64, f: Value, sort: Option<Sort>) -> Vec<String> {
        let a = self.access(user).await;
        let filter = works::WorkFilter {
            expr: Some(Filter::from_value(&f).unwrap_or_else(|e| panic!("{f}: {e}"))),
            sort,
            ..works::WorkFilter::default()
        };
        works::search(&self.db, &a, &filter, 100, 0)
            .await
            .unwrap_or_else(|e| panic!("{f}: {e}"))
            .works
            .into_iter()
            .map(|s| s.work.title)
            .collect()
    }

    async fn finish(&self, user: i64, work: i64, on: &str, status: ReadStatus) {
        reads::insert(
            &self.db,
            user,
            work,
            &NewRead {
                status,
                started_on: None,
                finished_on: (status == ReadStatus::Finished || status == ReadStatus::Abandoned)
                    .then(|| on.to_owned()),
                format_hint: Some(ReadFormat::Ebook),
            },
            1000,
        )
        .await
        .unwrap();
    }

    async fn rate(&self, user: i64, work: i64, half_stars: i64) {
        reviews::upsert(
            &self.db,
            user,
            work,
            &reviews::NewReview {
                rating_half_stars: Some(half_stars),
                body: String::new(),
            },
            1000,
        )
        .await
        .unwrap();
    }
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn t(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[tokio::test]
async fn catalogue_conditions() {
    let l = lib().await;
    assert_eq!(l.q(json!({"kind": "epub"})).await, ["Dune"]);
    assert_eq!(
        sorted(l.q(json!({"kind": ["epub", "comic"]})).await),
        t(&["Akira", "Dune"])
    );
    assert_eq!(
        sorted(l.q(json!({"library_id": l.lib2})).await),
        t(&["Akira", "The Raven"])
    );
    assert_eq!(l.q(json!({"author": "frank herbert"})).await, ["Dune"]);
    assert_eq!(
        l.q(json!({"author": "Frank  HERBERT"})).await,
        ["Dune"],
        "case and spacing"
    );
    assert_eq!(l.q(json!({"narrator": "Scott Brick"})).await, ["Dune"]);
    assert!(
        l.q(json!({"narrator": "Frank Herbert"})).await.is_empty(),
        "a name counts in its role"
    );
    assert!(l.q(json!({"author": "Scott Brick"})).await.is_empty());
    assert_eq!(l.q(json!({"series": "dune"})).await, ["Dune"]);
    assert_eq!(
        sorted(l.q(json!({"genre": "science fiction"})).await),
        t(&["Akira", "Dune"])
    );
    assert_eq!(
        sorted(l.q(json!({"tag": "CANON"})).await),
        t(&["Dune", "Emma"])
    );
    assert_eq!(
        sorted(l.q(json!({"language": "en"})).await),
        t(&["Dune", "Emma", "The Raven"]),
        "en matches en-GB"
    );
    assert_eq!(l.q(json!({"language": "en-gb"})).await, ["Emma"]);
    assert_eq!(l.q(json!({"age_rating": "teen"})).await, ["The Raven"]);
    assert_eq!(
        sorted(l.q(json!({"age_rating": {"max": "Teen"}})).await),
        t(&["Emma", "The Raven"])
    );
    assert_eq!(l.q(json!({"age_rating": "unrated"})).await, ["Dune"]);
    assert_eq!(l.q(json!({"text": "herbert"})).await, ["Dune"]);
    assert_eq!(l.q(json!({"text": "poe raven"})).await, ["The Raven"]);
    let ids = [l.dune, l.emma, l.akira, l.raven];
    assert!(ids.iter().all(|i| *i > 0));
}

#[tokio::test]
async fn personal_conditions_use_the_viewer_only() {
    let l = lib().await;
    l.finish(l.me, l.dune, "2024-03-10", ReadStatus::Finished)
        .await;
    l.finish(l.me, l.emma, "2023-12-31", ReadStatus::Finished)
        .await;
    l.finish(l.me, l.akira, "2024-06-01", ReadStatus::Reading)
        .await;
    l.finish(l.other, l.raven, "2024-03-10", ReadStatus::Finished)
        .await;
    l.rate(l.me, l.dune, 9).await;
    l.rate(l.me, l.emma, 4).await;
    l.rate(l.other, l.raven, 10).await;
    let item = db::items::for_work(&l.db, l.akira).await.unwrap()[0].id;
    progress::put(
        &l.db,
        l.me,
        item,
        &progress::NewProgress {
            locator_json: "{}".into(),
            percent: 12.0,
            position_s: None,
            updated_at: 5,
            device_id: None,
        },
        5,
    )
    .await
    .unwrap();

    assert_eq!(
        sorted(l.q(json!({"read_status": "finished"})).await),
        t(&["Dune", "Emma"])
    );
    assert_eq!(l.q(json!({"read_status": "reading"})).await, ["Akira"]);
    assert_eq!(
        l.q(json!({"read_status": "unread"})).await,
        ["The Raven"],
        "someone else's read is not mine"
    );
    assert_eq!(
        sorted(l.q(json!({"read_status": ["unread", "reading"]})).await),
        t(&["Akira", "The Raven"])
    );
    assert_eq!(l.q(json!({"rating": {"min": 8}})).await, ["Dune"]);
    assert_eq!(l.q(json!({"rating": {"max": 5}})).await, ["Emma"]);
    assert_eq!(
        sorted(l.q(json!({"rating": {"min": 1, "max": 10}})).await),
        t(&["Dune", "Emma"])
    );
    assert_eq!(
        sorted(l.q(json!({"rating": "none"})).await),
        t(&["Akira", "The Raven"])
    );
    assert_eq!(
        l.q(json!({"finished_on": {"from": "2024-01-01", "to": "2024-12-31"}}))
            .await,
        ["Dune"]
    );
    assert_eq!(
        l.q(json!({"finished_on": {"to": "2023-12-31"}})).await,
        ["Emma"],
        "both ends are included"
    );
    assert_eq!(
        l.q(json!({"finished_on": {"from": "2024-03-10"}})).await,
        ["Dune"]
    );
    assert_eq!(l.q(json!({"has_progress": true})).await, ["Akira"]);
    assert_eq!(l.q(json!({"has_progress": false})).await.len(), 3);
    // What the other user sees with the same filters.
    assert_eq!(
        l.q_as(l.other, json!({"read_status": "finished"}), None)
            .await,
        ["The Raven"]
    );
    assert_eq!(
        l.q_as(l.other, json!({"rating": {"min": 1}}), None).await,
        ["The Raven"]
    );
    assert!(
        l.q_as(l.other, json!({"has_progress": true}), None)
            .await
            .is_empty()
    );
    // added_at: every work was just added, in today's UTC day.
    let today = db::dates::date_of_unix(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64,
    );
    assert_eq!(
        l.q(json!({"added_at": {"from": today.clone(), "to": today}}))
            .await
            .len(),
        4
    );
    assert!(
        l.q(json!({"added_at": {"to": "2000-01-01"}}))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn groups_combine_and_nest() {
    let l = lib().await;
    assert_eq!(
        sorted(
            l.q(json!({"all": [{"genre": "science fiction"}, {"kind": "epub"}]}))
                .await
        ),
        ["Dune"]
    );
    assert_eq!(
        sorted(
            l.q(json!({"any": [{"kind": "epub"}, {"kind": "audio"}]}))
                .await
        ),
        t(&["Dune", "The Raven"])
    );
    assert_eq!(
        sorted(
            l.q(json!({"all": [
                {"any": [{"tag": "canon"}, {"tag": "poem"}]},
                {"any": [{"language": "en"}, {"language": "ja"}]},
                {"all": [{"age_rating": {"max": "Teen"}}]}
            ]}))
            .await
        ),
        t(&["Emma", "The Raven"])
    );
    assert_eq!(
        l.q(json!({"all": []})).await.len(),
        4,
        "an empty all matches everything"
    );
}

#[tokio::test]
async fn folders_in_filters() {
    let l = lib().await;
    let folder = db::collections::create(
        &l.db,
        l.me,
        &db::collections::NewCollection {
            name: "Read soon".into(),
            ..Default::default()
        },
        10,
    )
    .await
    .unwrap();
    let smart = db::collections::create(
        &l.db,
        l.me,
        &db::collections::NewCollection {
            name: "Smart".into(),
            smart: true,
            filter_json: Some("{\"all\":[]}".into()),
            ..Default::default()
        },
        10,
    )
    .await
    .unwrap();
    let a = l.access(l.me).await;
    db::collections::add_works(&l.db, &a, folder.id, &[l.emma, l.raven], 11)
        .await
        .unwrap();
    assert_eq!(
        sorted(l.q(json!({"in_collection": folder.id})).await),
        t(&["Emma", "The Raven"])
    );
    // Another user's private folder matches nothing for me; a shared one does.
    assert!(
        l.q_as(l.other, json!({"in_collection": folder.id}), None)
            .await
            .is_empty()
    );
    let f = Filter::from_value(&json!({"in_collection": folder.id})).unwrap();
    assert!(
        check_references(&l.db, &l.access(l.other).await, &f)
            .await
            .unwrap()
            .is_err()
    );
    assert!(check_references(&l.db, &a, &f).await.unwrap().is_ok());
    db::collections::update(
        &l.db,
        &a,
        folder.id,
        &db::collections::CollectionPatch {
            shared: Some(true),
            ..Default::default()
        },
        12,
    )
    .await
    .unwrap();
    assert_eq!(
        sorted(
            l.q_as(l.other, json!({"in_collection": folder.id}), None)
                .await
        ),
        t(&["Emma", "The Raven"])
    );
    assert!(
        check_references(&l.db, &l.access(l.other).await, &f)
            .await
            .unwrap()
            .is_ok()
    );
    // A smart folder cannot be used (no recursion), and a missing one is reported.
    let by_smart = Filter::from_value(&json!({"in_collection": smart.id})).unwrap();
    let e = check_references(&l.db, &a, &by_smart)
        .await
        .unwrap()
        .unwrap_err();
    assert!(e.message.contains("smart folder"), "{e}");
    let missing = Filter::from_value(&json!({"in_collection": 999})).unwrap();
    assert!(
        check_references(&l.db, &a, &missing)
            .await
            .unwrap()
            .is_err()
    );
}

#[tokio::test]
async fn access_applies_inside_filters_too() {
    let l = lib().await;
    db::users::update(
        &l.db,
        l.me,
        &db::users::UserPatch {
            limit_libraries: Some(true),
            library_ids: Some(vec![l.lib1]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    // The matching works of library 2 stay out; asking for its library or its kinds finds nothing.
    assert_eq!(
        sorted(l.q(json!({"genre": "science fiction"})).await),
        ["Dune"]
    );
    assert!(l.q(json!({"library_id": l.lib2})).await.is_empty());
    assert!(l.q(json!({"kind": ["comic", "audio"]})).await.is_empty());
    assert_eq!(l.q(json!({"all": []})).await.len(), 2);
}

#[tokio::test]
async fn sorting() {
    let l = lib().await;
    let all = json!({"all": []});
    let by = |s: &str| Sort::parse(s).unwrap();
    assert_eq!(
        l.q_as(l.me, all.clone(), Some(by("title"))).await,
        ["Akira", "Dune", "Emma", "The Raven"]
    );
    assert_eq!(
        l.q_as(l.me, all.clone(), Some(by("-title"))).await,
        ["The Raven", "Emma", "Dune", "Akira"]
    );
    assert_eq!(l.q_as(l.me, all.clone(), Some(by("-added"))).await.len(), 4);
    // Series: by series name, works without a series last.
    assert_eq!(
        l.q_as(l.me, all.clone(), Some(by("series"))).await[..2],
        ["Akira", "Dune"]
    );
    // Rating: best first, unrated last.
    l.rate(l.me, l.emma, 9).await;
    l.rate(l.me, l.dune, 3).await;
    let r = l.q_as(l.me, all.clone(), Some(by("rating"))).await;
    assert_eq!(r[..2], ["Emma", "Dune"]);
    assert_eq!(
        l.q_as(l.me, all.clone(), Some(by("-rating"))).await[..2],
        ["Dune", "Emma"]
    );
    // Last read: the most recent position first, never-opened works last.
    for (work, at) in [(l.raven, 50), (l.akira, 90)] {
        let item = db::items::for_work(&l.db, work).await.unwrap()[0].id;
        progress::put(
            &l.db,
            l.me,
            item,
            &progress::NewProgress {
                locator_json: "{}".into(),
                percent: 5.0,
                position_s: None,
                updated_at: at,
                device_id: None,
            },
            at,
        )
        .await
        .unwrap();
    }
    let lr = l.q_as(l.me, all.clone(), Some(by("last_read"))).await;
    assert_eq!(lr[..2], ["Akira", "The Raven"]);
    assert!(Sort::parse("popularity").unwrap_err().contains("last_read"));
    assert!(Sort::parse("--title").is_err());
}

/// Hostile text in every field that accepts text: it is data. Nothing breaks, nothing leaks,
/// nothing is dropped, and the tables are all still there.
#[tokio::test]
async fn injection_attempts_are_just_text() {
    let l = lib().await;
    let evil = [
        "'; DROP TABLE works; --",
        "x' OR '1'='1",
        "\" OR 1=1 --",
        "%' UNION SELECT password_hash FROM users --",
        "%",
        "_",
        "a\\",
        "Robert'); DROP TABLE users;--",
        "dune' AND 1=0 UNION SELECT 1,2,3 --",
        "𝔘𝔫𝔦𝔠𝔬𝔡𝔢 \u{202e} text",
    ];
    for e in evil {
        for field in [
            "author", "narrator", "series", "genre", "tag", "text", "language",
        ] {
            let value = json!({ field: e });
            let Ok(f) = Filter::from_value(&value) else {
                continue;
            };
            let a = l.access(l.me).await;
            let found = works::search(
                &l.db,
                &a,
                &works::WorkFilter {
                    expr: Some(f),
                    ..Default::default()
                },
                50,
                0,
            )
            .await
            .unwrap_or_else(|err| panic!("{value}: {err}"));
            assert_eq!(
                found.total,
                0,
                "{value} matched {:?}",
                found
                    .works
                    .iter()
                    .map(|w| &w.work.title)
                    .collect::<Vec<_>>()
            );
        }
    }
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM works")
        .fetch_one(l.db.pool())
        .await
        .unwrap();
    assert_eq!(n, 4);
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(l.db.pool())
        .await
        .unwrap();
    assert_eq!(n, 2);
    // `%` and `_` are literals, not wildcards, in text search.
    assert!(l.q(json!({"text": "%"})).await.is_empty());
    assert!(l.q(json!({"text": "_une"})).await.is_empty());
    assert_eq!(l.q(json!({"text": "une"})).await, ["Dune"]);
}

/// Every word is a look through all titles and names.
#[test]
fn a_filter_looks_for_a_bounded_number_of_words() {
    let texts = |conditions: usize| {
        let list: Vec<_> = (0..conditions)
            .map(|c| {
                let words: Vec<String> = (0..16).map(|w| format!("w{c}x{w}y")).collect();
                json!({"text": words.join(" ")})
            })
            .collect();
        Filter::from_value(&json!({ "all": list }))
    };
    assert!(texts(4).is_ok());
    let e = texts(5).unwrap_err();
    assert!(e.message.contains("64 words"), "{e}");
}
