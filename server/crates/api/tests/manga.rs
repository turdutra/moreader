//! Manga metadata from AniList (ADR 0029), over the API with a mock AniList.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use api::AppState;
use axum::http::StatusCode;
use common::{App, Library, Req, test_config};
use db::ItemKind;
use db::reviews::NewReview;
use db::works::{NewContributor, NewWork};
use matcher::{Matcher, MatcherConfig, comics};
use metadata::Quota;
use metadata::providers::anilist::AniList;
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// An AniList that knows the entries by the title searched for, or by id.
#[derive(Clone, Default)]
struct Ani(Arc<Mutex<Known>>);

#[derive(Default)]
struct Known {
    searches: HashMap<String, Vec<Value>>,
    /// Answered instead of any entry.
    refuse: Option<u16>,
    asked: Vec<String>,
}

impl Ani {
    fn knows(&self, title: &str, entries: Vec<Value>) {
        self.0
            .lock()
            .unwrap()
            .searches
            .insert(title.into(), entries);
    }

    fn asked(&self) -> Vec<String> {
        self.0.lock().unwrap().asked.clone()
    }
}

impl Respond for Ani {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).unwrap();
        let v = &body["variables"];
        let mut known = self.0.lock().unwrap();
        let what = v["search"]
            .as_str()
            .map_or_else(|| format!("id {}", v["id"]), str::to_owned);
        known.asked.push(what.clone());
        if let Some(status) = known.refuse {
            return ResponseTemplate::new(status);
        }
        let media = match v["id"].as_i64() {
            Some(id) => known
                .searches
                .values()
                .flatten()
                .find(|m| m["id"] == id)
                .into_iter()
                .cloned()
                .collect(),
            None => known.searches.get(&what).cloned().unwrap_or_default(),
        };
        ResponseTemplate::new(200).set_body_json(json!({"data": {"Page": {"media": media}}}))
    }
}

fn entry(id: i64, title: &str, author: &str) -> Value {
    json!({
        "id": id, "format": "MANGA", "isAdult": false,
        "title": {"romaji": title, "english": title},
        "synonyms": [],
        "description": format!("About {title}."),
        "genres": ["Fantasy", "Comedy"],
        "tags": [{"name": "Seinen", "rank": 90}],
        "staff": {"edges": [{"role": "Story & Art", "node": {"name": {"full": author}}}]},
        "startDate": {"year": 1999}, "volumes": null, "chapters": null,
        "siteUrl": format!("https://anilist.co/manga/{id}"),
        "coverImage": {"large": "https://s4.anilist.co/x.jpg"},
        "recommendations": {"nodes": []}
    })
}

fn recommended(id: i64, title: &str, adult: bool) -> Value {
    json!({"rating": 5, "mediaRecommendation": {
        "id": id, "type": "MANGA", "format": "MANGA", "isAdult": adult,
        "title": {"romaji": title}, "siteUrl": format!("https://anilist.co/manga/{id}"),
        "description": "Recommended.", "startDate": {"year": 2001},
        "coverImage": {"large": "https://s4.anilist.co/r.jpg"}
    }})
}

struct Rig {
    lib: Library,
    ani: Ani,
    matcher: Arc<Matcher>,
    reader: i64,
    _server: MockServer,
}

async fn rig() -> Rig {
    let server = MockServer::start().await;
    let ani = Ani::default();
    Mock::given(method("POST"))
        .respond_with(ani.clone())
        .mount(&server)
        .await;
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let anilist = AniList::new()
        .unwrap()
        .with_base_url(server.uri())
        .with_quota(Quota::per_second(1000.try_into().unwrap()));
    let matcher = Arc::new(
        Matcher::with_cover_guard(
            db.clone(),
            dir.path(),
            Vec::new(),
            MatcherConfig::default(),
            matcher::CoverGuard::Disabled,
        )
        .unwrap()
        .with_anilist(Some(anilist)),
    );
    let state = AppState::with_config(db, test_config())
        .with_config_dir(dir.path())
        .with_matcher(matcher.clone());
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    let reader = app.create_user(&admin, "reader", "user").await;
    let user = app.token("reader", "test").await;
    let files = tempfile::tempdir().unwrap();
    let library = db::libraries::create(app.db(), "Comics", files.path().to_str().unwrap(), None)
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
        ani,
        matcher,
        reader,
        _server: server,
    }
}

impl Rig {
    fn db(&self) -> &db::Db {
        self.lib.app.db()
    }

    async fn add(&self, library: i64, new: NewWork, kind: ItemKind) -> i64 {
        let work = db::works::insert(self.db(), &new).await.unwrap();
        let file = format!("{work}.cbz");
        let item = db::items::NewItem {
            library_id: library,
            work_id: work,
            kind,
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

    async fn volume_in(&self, library: i64, series: &str, n: u32) -> i64 {
        let id = db::works::series_get_or_create(self.db(), series)
            .await
            .unwrap();
        let new = NewWork {
            title: format!("{series} v{n}"),
            series_id: Some(id),
            series_index: Some(f64::from(n)),
            volume_number: Some(f64::from(n)),
            ..Default::default()
        };
        self.add(library, new, ItemKind::Comic).await
    }

    async fn volume(&self, series: &str, n: u32) -> i64 {
        self.volume_in(self.lib.library_id, series, n).await
    }

    async fn run(&self) {
        comics::run_pending(&self.matcher, true).await.unwrap();
    }

    async fn send_as(&self, token: &str, req: Req) -> common::Res {
        self.lib.app.send(req.bearer(token)).await
    }

    /// As the admin.
    async fn get(&self, uri: &str) -> Value {
        let r = self.send_as(&self.lib.admin, Req::get(uri)).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json
    }

    async fn work(&self, id: i64) -> Value {
        self.get(&format!("/api/v1/works/{id}")).await
    }

    async fn series(&self, work: i64) -> Value {
        let series = self.work(work).await["series"]["id"].as_i64().unwrap();
        self.get(&format!("/api/v1/series/{series}")).await
    }

    async fn apply(&self, token: &str, work: i64, entry: i64) -> common::Res {
        self.send_as(
            token,
            Req::post(&format!("/api/v1/works/{work}/apply"))
                .json(json!({"provider": "anilist", "external_id": entry.to_string()})),
        )
        .await
    }

    async fn restrict(&self, patch: Value) {
        let r = self
            .send_as(
                &self.lib.admin,
                Req::patch(&format!("/api/v1/users/{}", self.reader)).json(patch),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    }

    async fn exec(&self, sql: &'static str, value: &str, work: i64) {
        sqlx::query(sql)
            .bind(value)
            .bind(work)
            .execute(self.db().pool())
            .await
            .unwrap();
    }
}

fn names(work: &Value) -> Vec<String> {
    work["authors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_series_is_asked_once_and_new_volumes_are_filled_from_the_answer() {
    let t = rig().await;
    t.ani
        .knows("Berserk", vec![entry(1, "Berserk", "Kentaro Miura")]);
    let one = t.volume("Berserk", 1).await;
    let two = t.volume("Berserk", 2).await;
    t.run().await;
    t.run().await;
    assert_eq!(t.ani.asked(), ["Berserk"]);
    for id in [one, two] {
        let w = t.work(id).await;
        assert_eq!(w["description"], "About Berserk.");
        assert_eq!(names(&w), ["Kentaro Miura"]);
        assert_eq!(w["genres"], json!(["fantasy", "humor"]));
        assert_eq!(w["tags"], json!(["Seinen"]));
        assert_eq!(w["match_state"], "auto_matched");
        assert_eq!(w["published_year"], Value::Null, "the year is the series'");
        assert_eq!(
            w["source"],
            json!({"provider": "anilist", "name": "AniList",
            "url": "https://anilist.co/manga/1"})
        );
    }
    assert_eq!(t.work(one).await["title"], "Berserk v1");
    let s = t.series(one).await;
    assert_eq!(s["description"], "About Berserk.");
    assert_eq!(s["published_year"], 1999);
    assert_eq!(s["source"]["name"], "AniList");

    let three = t.volume("Berserk", 3).await;
    t.run().await;
    assert_eq!(t.work(three).await["description"], "About Berserk.");
    assert_eq!(t.ani.asked(), ["Berserk"], "no new request");
}

#[tokio::test]
async fn locked_fields_and_the_files_values_win() {
    let t = rig().await;
    t.ani
        .knows("Akira", vec![entry(1, "Akira", "Katsuhiro Otomo")]);
    let locked = t.volume("Akira", 1).await;
    let filed = t.volume("Akira", 2).await;
    t.exec(
        "UPDATE works SET locked_fields = '[\"description\",\"authors\"]', description = ?
         WHERE id = ?",
        "Mine.",
        locked,
    )
    .await;
    t.exec(
        "UPDATE works SET description = ? WHERE id = ?",
        "From the file.",
        filed,
    )
    .await;
    t.exec(
        "UPDATE works SET age_rating = ? WHERE id = ?",
        "Teen",
        filed,
    )
    .await;
    t.exec(
        "INSERT INTO work_genre_sources (source, terms, work_id) VALUES ('file', ?, ?)",
        "[\"Horror\"]",
        filed,
    )
    .await;
    t.run().await;
    let w = t.work(locked).await;
    assert_eq!(
        (&w["description"], &w["source"]),
        (&json!("Mine."), &Value::Null)
    );
    assert!(names(&w).is_empty());
    let w = t.work(filed).await;
    assert_eq!(w["description"], "From the file.");
    assert_eq!(w["source"], Value::Null);
    assert_eq!(w["genres"], json!(["horror"]));
    assert_eq!(w["tags"], json!(["Seinen"]));
    assert_eq!(w["age_rating"], "Teen");
}

#[tokio::test]
async fn identify_is_for_the_whole_series_and_replaces_what_was_filled() {
    let t = rig().await;
    // Two entries with one name: nothing is applied, and nothing needs review.
    t.ani.knows(
        "Monster",
        vec![entry(1, "Monster", "Naoki Urasawa"), {
            let mut other = entry(2, "Monster", "Someone Else");
            other["description"] = json!("The other one.");
            other["genres"] = json!(["Horror"]);
            other["tags"] = json!([]);
            other
        }],
    );
    let one = t.volume("Monster", 1).await;
    let two = t.volume("Monster", 2).await;
    t.run().await;
    let w = t.work(one).await;
    assert_eq!(w["description"], Value::Null);
    assert_eq!(w["match_state"], Value::Null);
    let found = t.get(&format!("/api/v1/works/{one}/match")).await;
    assert_eq!(found["state"], Value::Null);
    assert_eq!(found["candidates"].as_array().unwrap().len(), 2);

    let found = t.get(&format!("/api/v1/works/{two}/candidates")).await;
    assert_eq!(found["candidates"][0]["provider"], "anilist");
    assert_eq!(found["candidates"][0]["title"], "Monster");

    let r = t.apply(&t.lib.user, one, 1).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["match_state"], "confirmed");
    assert_eq!(t.work(two).await["description"], "About Monster.");
    assert_eq!(t.work(two).await["identified_by"], "reader");

    assert_eq!(t.apply(&t.lib.user, two, 2).await.status, StatusCode::OK);
    let w = t.work(one).await;
    assert_eq!(w["description"], "The other one.");
    assert_eq!(names(&w), ["Someone Else"]);
    assert_eq!(w["genres"], json!(["horror"]));
    assert_eq!(w["tags"], json!([]));

    let r = t
        .send_as(
            &t.lib.user,
            Req::post(&format!("/api/v1/works/{one}/no-match")),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    for id in [one, two] {
        let w = t.work(id).await;
        assert_eq!(w["description"], Value::Null);
        assert_eq!(w["genres"], json!([]));
        assert!(names(&w).is_empty());
        assert_eq!(w["match_state"], "no_match");
    }
    assert_eq!(t.series(one).await["description"], Value::Null);
    let asked = t.ani.asked().len();
    t.volume("Monster", 3).await;
    t.run().await;
    assert_eq!(t.ani.asked().len(), asked);

    // The provider of a book is not one a comic takes.
    let r = t
        .send_as(
            &t.lib.user,
            Req::post(&format!("/api/v1/works/{one}/apply"))
                .json(json!({"provider": "hardcover", "external_id": "1"})),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "candidate_gone")
    );
    t.restrict(json!({"can_identify": false})).await;
    assert_eq!(
        t.apply(&t.lib.user, one, 1).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_volume_that_moves_takes_its_new_series_match() {
    let t = rig().await;
    t.ani
        .knows("Pluto", vec![entry(1, "Pluto", "Naoki Urasawa")]);
    t.ani
        .knows("Dorohedoro", vec![entry(2, "Dorohedoro", "Q Hayashida")]);
    let pluto = t.volume("Pluto", 1).await;
    let moved = t.volume("Dorohedoro", 1).await;
    t.run().await;
    // Renamed to a series AniList does not know, then into Pluto, then the series rows go.
    let edit = async |series: &str| {
        let r = t
            .send_as(
                &t.lib.admin,
                Req::patch(&format!("/api/v1/works/{moved}"))
                    .json(json!({"series": {"name": series, "index": 2}})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        t.run().await;
        t.work(moved).await
    };
    // Authors a match filled are not the files': they do not speak against the new title.
    let w = edit("Unknown to AniList").await;
    assert_eq!(w["description"], Value::Null);
    assert!(names(&w).is_empty());
    assert_eq!(w["match_state"], Value::Null);
    let asked = t.ani.asked().len();
    let w = edit("Pluto").await;
    assert_eq!(w["description"], "About Pluto.");
    assert_eq!(names(&w), ["Naoki Urasawa"]);
    assert_eq!(t.ani.asked().len(), asked, "Pluto is known already");

    sqlx::query("DELETE FROM series")
        .execute(t.db().pool())
        .await
        .unwrap();
    t.run().await;
    // Without a series each comic is looked up by its own title, which AniList does not know.
    assert_eq!(t.work(pluto).await["description"], Value::Null);
    assert!(t.ani.asked().contains(&"Pluto v1".to_owned()));
}

#[tokio::test]
async fn refusals_are_waited_out() {
    for status in [429, 403, 500] {
        let t = rig().await;
        t.ani.0.lock().unwrap().refuse = Some(status);
        t.volume("A", 1).await;
        t.volume("B", 1).await;
        let held = comics::run_pending(&t.matcher, true).await.unwrap();
        let again = comics::run_pending(&t.matcher, true).await.unwrap();
        match status {
            // Nothing more is sent, neither for the other series nor in the next round.
            429 | 403 => {
                assert_eq!(t.ani.asked(), ["A"], "{status}");
                let least = if status == 403 { 3500 } else { 50 };
                assert!(held.unwrap().as_secs() > least, "{status}: {held:?}");
                assert!(again.is_some());
                let r = t
                    .send_as(&t.lib.admin, Req::get("/api/v1/works/1/candidates"))
                    .await;
                assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
                assert_eq!(r.json["candidates"], json!([]));
                assert!(!r.json["errors"].as_array().unwrap().is_empty());
                assert_eq!(t.ani.asked(), ["A"]);
            }
            // A failure of one series: each is tried once and then waits.
            _ => {
                assert_eq!(t.ani.asked(), ["A", "B"]);
                assert_eq!((held, again), (None, None));
            }
        }
    }
}

#[tokio::test]
async fn nothing_is_asked_with_lookups_off_or_automatic_matching_off() {
    let t = rig().await;
    t.ani
        .knows("Pluto", vec![entry(1, "Pluto", "Naoki Urasawa")]);
    let one = t.volume("Pluto", 1).await;
    // MOREADER_AUTO_MATCH=0
    comics::run_pending(&t.matcher, false).await.unwrap();
    assert!(t.ani.asked().is_empty());
    // A person may still identify, and new volumes follow.
    let found = t.get(&format!("/api/v1/works/{one}/candidates")).await;
    assert_eq!(found["candidates"].as_array().unwrap().len(), 1);
    assert_eq!(t.apply(&t.lib.user, one, 1).await.status, StatusCode::OK);
    let two = t.volume("Pluto", 2).await;
    comics::run_pending(&t.matcher, false).await.unwrap();
    assert_eq!(t.work(two).await["description"], "About Pluto.");

    let t = rig().await;
    let one = t.volume("Pluto", 1).await;
    sqlx::query("UPDATE libraries SET metadata_lookups = 0")
        .execute(t.db().pool())
        .await
        .unwrap();
    t.run().await;
    let r = t
        .send_as(
            &t.lib.admin,
            Req::get(&format!("/api/v1/works/{one}/candidates")),
        )
        .await;
    assert_eq!(r.error_code(), "lookups_disabled");
    assert!(t.ani.asked().is_empty());
}

#[tokio::test]
async fn without_anilist_comics_are_as_before() {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    // MOREADER_ANILIST=0
    let off = AniList::from_env(|_| Some("0".to_owned())).unwrap();
    let matcher = Matcher::new(db, dir.path(), Vec::new(), MatcherConfig::default())
        .unwrap()
        .with_anilist(off);
    assert!(!matcher.has_anilist());
    assert_eq!(comics::run_pending(&matcher, true).await.unwrap(), None);
    assert_eq!(matcher.comic_target(1).await.unwrap(), None);
}

#[tokio::test]
async fn what_a_restricted_user_sees_and_an_adult_title() {
    let t = rig().await;
    let mut adult = entry(1, "Gantz", "Hiroya Oku");
    adult["isAdult"] = json!(true);
    t.ani.knows("Gantz", vec![adult]);
    let secret = db::libraries::create(t.db(), "Secret", "/secret", None)
        .await
        .unwrap()
        .id;
    let seen = t.volume("Gantz", 1).await;
    let unseen = t.volume_in(secret, "Gantz", 2).await;
    t.restrict(json!({"library_access": "some", "library_ids": [t.lib.library_id]}))
        .await;
    let found = t
        .send_as(
            &t.lib.user,
            Req::get(&format!("/api/v1/works/{seen}/candidates")),
        )
        .await;
    assert_eq!(found.status, StatusCode::OK, "{:?}", found.json);
    let r = t.apply(&t.lib.user, seen, 1).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert!(!r.json.to_string().contains("Gantz v2"));
    assert_eq!(r.json["age_rating"], "Adults Only 18+");
    assert_eq!(t.work(unseen).await["description"], "About Gantz.");
    assert_eq!(
        t.apply(&t.lib.user, unseen, 1).await.status,
        StatusCode::NOT_FOUND
    );

    t.restrict(json!({"max_age_rating": "Teen", "allow_unrated": true}))
        .await;
    let r = t
        .send_as(&t.lib.user, Req::get(&format!("/api/v1/works/{seen}")))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // A volume the file rates for them stays visible, without the word of an adult entry.
    let teen = t.volume("Gantz", 3).await;
    t.exec("UPDATE works SET age_rating = ? WHERE id = ?", "Teen", teen)
        .await;
    t.run().await;
    let series = t.work(teen).await["series"]["id"].as_i64().unwrap();
    let r = t
        .send_as(&t.lib.user, Req::get(&format!("/api/v1/series/{series}")))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        (&r.json["description"], &r.json["source"]),
        (&Value::Null, &Value::Null)
    );
    for uri in [
        format!("/api/v1/works/{teen}/match"),
        format!("/api/v1/works/{teen}/candidates"),
    ] {
        let r = t.send_as(&t.lib.user, Req::get(&uri)).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        assert_eq!(r.json["candidates"], json!([]), "{uri}");
    }
    assert_eq!(
        t.apply(&t.lib.user, teen, 1).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn similar_series_and_for_you() {
    let t = rig().await;
    let mut berserk = entry(1, "Berserk", "Kentaro Miura");
    berserk["recommendations"]["nodes"] = json!([
        recommended(2, "Vagabond", false),
        recommended(5, "Vinland Saga", false),
        recommended(9, "Adult", true),
    ]);
    t.ani.knows("Berserk", vec![berserk]);
    t.ani
        .knows("Vagabond", vec![entry(2, "Vagabond", "Takehiko Inoue")]);
    let liked = t.volume("Berserk", 1).await;
    t.volume("Berserk", 2).await;
    let first = t.volume("Vagabond", 1).await;
    let second = t.volume("Vagabond", 2).await;
    // A book that Hardcover knows by the id AniList gives to Vinland Saga.
    let book = t
        .add(
            t.lib.library_id,
            NewWork {
                title: "A novel".into(),
                authors: vec![NewContributor::new(
                    "A. Author",
                    db::ContributorRole::Author,
                )],
                ..Default::default()
            },
            ItemKind::Epub,
        )
        .await;
    sqlx::query(
        "INSERT INTO metadata_sources
             (work_id, provider, external_id, raw_json, fetched_at, applied_at)
         VALUES (?, 'hardcover', '5', '{}', 1, 1)",
    )
    .bind(book)
    .execute(t.db().pool())
    .await
    .unwrap();
    t.run().await;

    let uri = format!("/api/v1/works/{liked}/similar");
    let answer = t.get(&uri).await;
    assert_eq!(
        (&answer["status"], &answer["source"]),
        (&json!("ready"), &json!("anilist"))
    );
    let items = answer["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(items[0]["work"]["id"], first);
    let external = &items[1]["external"];
    assert_eq!(
        (&external["id"], &external["provider"]),
        (&json!(5), &json!("anilist"))
    );
    assert_eq!(external["url"], "https://anilist.co/manga/5");
    assert_eq!(
        external["cover_url"],
        format!("/api/v1/works/{liked}/similar/5/cover")
    );

    // The first volume that is not read stands for the series.
    let finish = db::reads::NewRead::new(db::reads::ReadStatus::Finished);
    db::reads::insert(t.db(), t.reader, first, &finish, 1)
        .await
        .unwrap();
    let r = t.send_as(&t.lib.user, Req::get(&uri)).await;
    assert_eq!(r.json["items"][0]["work"]["id"], second, "{:?}", r.json);

    db::reviews::upsert(
        t.db(),
        t.reader,
        liked,
        &NewReview {
            rating_half_stars: Some(10),
            ..NewReview::default()
        },
        1,
    )
    .await
    .unwrap();
    let r = t
        .send_as(&t.lib.user, Req::get("/api/v1/me/recommendations"))
        .await;
    let items = r.json["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i["external"]["id"] == 5), "{items:?}");
    assert!(
        items.iter().all(|i| i["work"]["id"] != book),
        "a liked manga gives manga"
    );

    t.restrict(json!({"max_age_rating": "Teen", "allow_unrated": true}))
        .await;
    let r = t.send_as(&t.lib.user, Req::get(&uri)).await;
    assert!(
        r.json["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["external"].is_null()),
        "{:?}",
        r.json
    );
    let cover = t
        .send_as(&t.lib.user, Req::get(&format!("{uri}/5/cover")))
        .await;
    assert_eq!(cover.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_old_answer_is_asked_for_again_when_somebody_looks() {
    let t = rig().await;
    t.ani
        .knows("Pluto", vec![entry(1, "Pluto", "Naoki Urasawa")]);
    let one = t.volume("Pluto", 1).await;
    t.run().await;
    sqlx::query("UPDATE comic_match SET fetched_at = fetched_at - 91 * 86400")
        .execute(t.db().pool())
        .await
        .unwrap();
    let uri = format!("/api/v1/works/{one}/similar");
    assert_eq!(t.get(&uri).await["status"], "pending");
    t.run().await;
    assert_eq!(t.ani.asked(), ["Pluto", "id 1"]);
    assert_eq!(t.get(&uri).await["status"], "ready");
}
