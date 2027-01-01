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
    /// The same database with `MOREADER_ANILIST=0`, and its app.
    off: (Arc<Matcher>, App),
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
    let off = Arc::new(
        Matcher::new(db.clone(), dir.path(), Vec::new(), MatcherConfig::default())
            .unwrap()
            .with_anilist(AniList::from_env(|_| Some("0".to_owned())).unwrap()),
    );
    let off_dir = tempfile::tempdir().unwrap();
    let off_app = App::from_state(
        AppState::with_config(db.clone(), test_config())
            .with_config_dir(off_dir.path())
            .with_matcher(off.clone()),
        off_dir,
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
        off: (off, off_app),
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
            // An outage: a short quiet, then the next series; the one that met it waits longer.
            _ => {
                assert_eq!(t.ani.asked(), ["A", "B"]);
                assert_eq!(held.unwrap().as_secs(), 60);
                assert!(again.is_some());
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
async fn with_anilist_off_the_stored_answers_still_fill_rate_and_decide() {
    let t = rig().await;
    let mut adult = entry(1, "Gantz", "Hiroya Oku");
    adult["isAdult"] = json!(true);
    t.ani.knows("Gantz", vec![adult]);
    let one = t.volume("Gantz", 1).await;
    t.run().await;
    let (off, app) = &t.off;
    let two = t.volume("Gantz", 2).await;
    assert_eq!(comics::run_pending(off, true).await.unwrap(), None);
    let w = t.work(two).await;
    assert_eq!(w["age_rating"], "Adults Only 18+");
    assert_eq!(w["description"], "About Gantz.");

    let admin = &t.lib.admin;
    let get = async |uri: String| app.send(Req::get(&uri).bearer(admin)).await;
    let post = async |uri: String| app.send(Req::post(&uri).bearer(admin)).await;
    let r = get(format!("/api/v1/works/{one}/candidates")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["candidates"], json!([]));
    assert!(r.json["errors"][0].as_str().unwrap().contains("turned off"));
    let r = post(format!("/api/v1/works/{one}/match")).await;
    assert_eq!(r.json["result"], "no_providers", "{:?}", r.json);
    let r = post(format!("/api/v1/works/{one}/no-match")).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    for id in [one, two] {
        assert_eq!(t.work(id).await["description"], Value::Null, "the series");
    }
    assert_eq!(t.ani.asked(), ["Gantz"]);
}

#[tokio::test]
async fn an_age_limit_cannot_lift_a_rating_from_a_series() {
    // Matched to an adult entry, or with a volume the file rates above the limit.
    for adult in [true, false] {
        let t = rig().await;
        let mut first = entry(1, "Gantz", "Hiroya Oku");
        first["isAdult"] = json!(adult);
        t.ani.knows("Gantz", vec![first]);
        let teen = t.volume("Gantz", 1).await;
        let other = t.volume("Gantz", 2).await;
        t.exec("UPDATE works SET age_rating = ? WHERE id = ?", "Teen", teen)
            .await;
        if !adult {
            t.exec(
                "UPDATE works SET age_rating = ? WHERE id = ?",
                "R18+",
                other,
            )
            .await;
        }
        t.run().await;
        // An entry that is not adult, among what a search remembers.
        t.ani.knows("Other", vec![entry(2, "Other", "Someone")]);
        let r = t
            .send_as(
                &t.lib.admin,
                Req::get(&format!("/api/v1/works/{teen}/candidates?q=Other")),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        t.restrict(json!({"max_age_rating": "Teen", "allow_unrated": true}))
            .await;
        let rating = t.work(other).await["age_rating"].clone();
        let r = t
            .send_as(
                &t.lib.user,
                Req::post(&format!("/api/v1/works/{teen}/no-match")),
            )
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{adult}: {:?}", r.json);
        let r = t.apply(&t.lib.user, teen, 2).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{adult}: {:?}", r.json);
        assert_eq!(t.work(other).await["age_rating"], rating);
        assert_eq!(t.work(teen).await["match_state"], "auto_matched");

        if adult {
            // Nothing of the adult entry on the volume they may see.
            let r = t
                .send_as(&t.lib.user, Req::get(&format!("/api/v1/works/{teen}")))
                .await;
            assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
            assert_eq!(
                (&r.json["description"], &r.json["source"]),
                (&Value::Null, &Value::Null)
            );
            assert_eq!(t.work(teen).await["source"]["name"], "AniList");
            let (_, secret) = t.lib.app.app_password(&t.lib.user, "Reader", "opds").await;
            let r = t
                .lib
                .app
                .send(Req::get("/opds/all").basic("reader", &secret))
                .await;
            let feed = String::from_utf8(r.body).unwrap();
            assert!(feed.contains("Gantz v1"), "{feed}");
            assert!(!feed.contains("About Gantz."), "{feed}");
        }
    }
}

#[tokio::test]
async fn match_again_that_is_not_sure_keeps_the_decision() {
    let t = rig().await;
    t.ani
        .knows("Monster", vec![entry(1, "Monster", "Naoki Urasawa")]);
    let one = t.volume("Monster", 1).await;
    let two = t.volume("Monster", 2).await;
    t.run().await;
    assert_eq!(t.apply(&t.lib.admin, one, 1).await.status, StatusCode::OK);
    // Now two entries fit, so nothing is sure.
    t.ani.knows(
        "Monster",
        vec![
            entry(2, "Monster", "Someone"),
            entry(3, "Monster", "Another"),
        ],
    );
    let again = async || {
        let r = t
            .send_as(
                &t.lib.admin,
                Req::post(&format!("/api/v1/works/{one}/match")),
            )
            .await;
        assert_eq!(r.json["result"], "needs_review", "{:?}", r.json);
        t.run().await;
        t.get(&format!("/api/v1/works/{two}/match")).await
    };
    let found = again().await;
    assert_eq!(found["state"], "confirmed");
    assert_eq!(found["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(t.work(two).await["description"], "About Monster.");

    let r = t
        .send_as(
            &t.lib.admin,
            Req::post(&format!("/api/v1/works/{one}/no-match")),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(again().await["state"], "no_match");
}

#[tokio::test]
async fn new_volumes_are_filled_while_anilist_wants_quiet() {
    let t = rig().await;
    t.ani
        .knows("Akira", vec![entry(1, "Akira", "Katsuhiro Otomo")]);
    t.volume("Akira", 1).await;
    t.run().await;
    t.ani.0.lock().unwrap().refuse = Some(403);
    t.volume("Other", 1).await;
    let trigger = matcher::job::MatchTrigger::new();
    let job = comics::spawn(t.matcher.clone(), &trigger, true);
    let wait = async || tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    for _ in 0..250 {
        if t.ani.asked().contains(&"Other".to_owned()) {
            break;
        }
        wait().await;
    }
    assert!(t.ani.asked().contains(&"Other".to_owned()));
    // Past the round that met the refusal.
    wait().await;
    let two = t.volume("Akira", 2).await;
    trigger.trigger();
    let mut description = Value::Null;
    for _ in 0..250 {
        description = t.work(two).await["description"].clone();
        if !description.is_null() {
            break;
        }
        wait().await;
    }
    job.abort();
    assert_eq!(description, "About Akira.");
}

#[tokio::test]
async fn an_outage_uses_up_no_attempts() {
    let t = rig().await;
    t.ani
        .knows("Akira", vec![entry(1, "Akira", "Katsuhiro Otomo")]);
    let one = t.volume("Akira", 1).await;
    t.ani.0.lock().unwrap().refuse = Some(503);
    for _ in 0..8 {
        sqlx::query("UPDATE comic_match SET next_attempt_at = 0")
            .execute(t.db().pool())
            .await
            .unwrap();
        t.run().await;
    }
    assert_eq!(t.ani.asked().len(), 8);
    t.ani.0.lock().unwrap().refuse = None;
    sqlx::query("UPDATE comic_match SET next_attempt_at = 0")
        .execute(t.db().pool())
        .await
        .unwrap();
    t.run().await;
    assert_eq!(t.work(one).await["description"], "About Akira.");
}

#[tokio::test]
async fn a_split_copy_knows_what_was_filled_and_a_merge_brings_none_of_it() {
    // In a series, and a comic without one.
    for series in [true, false] {
        let t = rig().await;
        t.ani
            .knows("Pluto", vec![entry(1, "Pluto", "Naoki Urasawa")]);
        let one = if series {
            t.volume("Pluto", 1).await
        } else {
            let new = NewWork {
                title: "Pluto".into(),
                ..Default::default()
            };
            t.add(t.lib.library_id, new, ItemKind::Comic).await
        };
        t.run().await;
        assert_eq!(t.apply(&t.lib.admin, one, 1).await.status, StatusCode::OK);
        let item = db::items::NewItem {
            library_id: t.lib.library_id,
            work_id: one,
            kind: ItemKind::Comic,
            root_path: "second.cbz".into(),
            duration_s: None,
            pages: None,
            files: Vec::new(),
        };
        let item = db::items::insert(t.db(), &item).await.unwrap();
        let r = t
            .send_as(
                &t.lib.admin,
                Req::post(&format!("/api/v1/items/{item}/split")),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        let copy = r.json["work_id"].as_i64().unwrap();
        t.run().await;
        assert_eq!(t.work(copy).await["source"]["name"], "AniList", "{series}");
        let r = t
            .send_as(
                &t.lib.admin,
                Req::post(&format!("/api/v1/works/{copy}/no-match")),
            )
            .await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
        let w = t.work(copy).await;
        assert_eq!(w["description"], Value::Null, "{series}");
        assert!(names(&w).is_empty(), "{series}");
        if series {
            continue;
        }
        // Merged into a comic of another series, its genres do not come along.
        let three = t.volume("Pluto", 3).await;
        let other = t.volume("Unknown", 1).await;
        t.run().await;
        assert_eq!(t.apply(&t.lib.admin, three, 1).await.status, StatusCode::OK);
        let r = t
            .send_as(
                &t.lib.admin,
                Req::post("/api/v1/works/merge").json(json!({"into": other, "from": [three]})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        t.run().await;
        assert_eq!(t.work(other).await["genres"], json!([]));
    }
}

#[tokio::test]
async fn a_light_novel_in_the_series_says_nothing_about_the_manga() {
    let t = rig().await;
    t.ani
        .knows("Akira", vec![entry(1, "Akira", "Katsuhiro Otomo")]);
    let one = t.volume("Akira", 1).await;
    let series = db::works::series_get_or_create(t.db(), "Akira")
        .await
        .unwrap();
    let novel = NewWork {
        title: "Akira, the novel".into(),
        series_id: Some(series),
        authors: vec![NewContributor::new(
            "Somebody Else",
            db::ContributorRole::Author,
        )],
        ..Default::default()
    };
    t.add(t.lib.library_id, novel, ItemKind::Epub).await;
    t.run().await;
    assert_eq!(t.work(one).await["description"], "About Akira.");
}

#[tokio::test]
async fn a_refreshed_answer_that_turns_adult_changes_the_ratings() {
    let t = rig().await;
    t.ani
        .knows("Pluto", vec![entry(1, "Pluto", "Naoki Urasawa")]);
    let one = t.volume("Pluto", 1).await;
    t.run().await;
    for (adult, rating) in [(true, json!("Adults Only 18+")), (false, Value::Null)] {
        let mut fresh = entry(1, "Pluto", "Naoki Urasawa");
        fresh["isAdult"] = json!(adult);
        t.ani.knows("Pluto", vec![fresh]);
        sqlx::query("UPDATE comic_match SET fetched_at = fetched_at - 91 * 86400")
            .execute(t.db().pool())
            .await
            .unwrap();
        t.get(&format!("/api/v1/works/{one}/similar")).await;
        t.run().await;
        assert_eq!(t.work(one).await["age_rating"], rating);
    }
}

#[tokio::test]
async fn locking_a_filled_description_keeps_its_credit() {
    let t = rig().await;
    t.ani
        .knows("Pluto", vec![entry(1, "Pluto", "Naoki Urasawa")]);
    let one = t.volume("Pluto", 1).await;
    t.run().await;
    let r = t
        .send_as(
            &t.lib.admin,
            Req::patch(&format!("/api/v1/works/{one}"))
                .json(json!({"description": "About Pluto.", "authors": ["Naoki Urasawa"]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let r = t.apply(&t.lib.admin, one, 1).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["source"]["name"], "AniList", "{:?}", r.json);
    // Still not an author the files name.
    let target = t.matcher.comic_target(one).await.unwrap().unwrap();
    let files = db::comics::files(t.db(), target).await.unwrap();
    assert!(files.authors.is_empty(), "{files:?}");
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

    // The page of the series shows the same.
    let series: i64 = sqlx::query_scalar("SELECT series_id FROM works WHERE id = ?")
        .bind(liked)
        .fetch_one(t.db().pool())
        .await
        .unwrap();
    let of_series = t.get(&format!("/api/v1/series/{series}/similar")).await;
    assert_eq!(of_series, answer);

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

fn from(country: &str, mut entry: Value) -> Value {
    entry["countryOfOrigin"] = json!(country);
    entry
}

impl Rig {
    /// The cover a scan takes from the first page, by its size.
    async fn cover(&self, work: i64, width: i64, height: i64) {
        sqlx::query(
            "INSERT OR REPLACE INTO covers (work_id, path, source, width, height)
             VALUES (?, 'covers/x.jpg', 'embedded', ?, ?)",
        )
        .bind(work)
        .bind(width)
        .bind(height)
        .execute(self.db().pool())
        .await
        .unwrap();
    }

    async fn direction(&self, work: i64) -> Value {
        self.work(work).await["reading_direction"].clone()
    }

    async fn updated_at(&self, work: i64) -> i64 {
        sqlx::query_scalar("SELECT updated_at FROM works WHERE id = ?")
            .bind(work)
            .fetch_one(self.db().pool())
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn the_match_says_how_a_comic_is_read_and_takes_it_back() {
    let r = rig().await;
    r.ani
        .knows("Vinland", vec![from("JP", entry(1, "Vinland", "Yukimura"))]);
    r.ani
        .knows("Tower", vec![from("KR", entry(2, "Tower", "SIU"))]);
    r.ani
        .knows("Strips", vec![from("JP", entry(3, "Strips", "Someone"))]);
    r.ani.knows(
        "Elsewhere",
        vec![from("KR", entry(4, "Elsewhere", "Nobody"))],
    );
    let manga = r.volume("Vinland", 1).await;
    let manhwa = r.volume("Tower", 1).await;
    let strip = r.volume("Strips", 1).await;
    r.cover(manga, 800, 1200).await;
    r.cover(manhwa, 800, 1200).await;
    r.cover(strip, 800, 12_000).await;
    sqlx::query("UPDATE works SET updated_at = 1")
        .execute(r.db().pool())
        .await
        .unwrap();
    r.run().await;
    assert_eq!(r.direction(manga).await, "rtl");
    assert_eq!(r.direction(manhwa).await, Value::Null, "left to right");
    assert_eq!(
        r.direction(strip).await,
        "webtoon",
        "Japanese strips are no rtl"
    );
    assert!(r.updated_at(manga).await > 1, "the apps hear of it");

    // A new volume gets it too.
    let second = r.volume("Vinland", 2).await;
    r.run().await;
    assert_eq!(r.direction(second).await, "rtl");

    // Another match takes back exactly that; so does "no match".
    r.matcher
        .search_comic(
            manga,
            comics_target(&r, manga).await,
            Some("Elsewhere"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(r.apply(&r.lib.admin, manga, 4).await.status, StatusCode::OK);
    assert_eq!(r.direction(manga).await, Value::Null);
    r.matcher
        .search_comic(manga, comics_target(&r, manga).await, Some("Vinland"), None)
        .await
        .unwrap();
    assert_eq!(r.apply(&r.lib.admin, manga, 1).await.status, StatusCode::OK);
    assert_eq!(r.direction(second).await, "rtl");
    let no = r
        .send_as(
            &r.lib.admin,
            Req::post(&format!("/api/v1/works/{manga}/no-match")),
        )
        .await;
    assert_eq!(no.status, StatusCode::NO_CONTENT, "{:?}", no.json);
    assert_eq!(r.direction(second).await, Value::Null);

    // A person's choice is locked and stays.
    let chosen = r
        .send_as(
            &r.lib.admin,
            Req::patch(&format!("/api/v1/works/{manga}")).json(json!({"reading_direction": "ltr"})),
        )
        .await;
    assert_eq!(chosen.status, StatusCode::OK, "{:?}", chosen.json);
    assert!(
        chosen.json["locked_fields"]
            .as_array()
            .unwrap()
            .contains(&json!("reading_direction"))
    );
    assert_eq!(r.apply(&r.lib.admin, manga, 1).await.status, StatusCode::OK);
    assert_eq!(r.direction(manga).await, "ltr");
    assert_eq!(r.direction(second).await, "rtl");

    // Handed back, the match says it again.
    let back = r
        .send_as(
            &r.lib.admin,
            Req::patch(&format!("/api/v1/works/{manga}"))
                .json(json!({"unlock": ["reading_direction"]})),
        )
        .await;
    assert_eq!(back.status, StatusCode::OK, "{:?}", back.json);
    r.run().await;
    assert_eq!(r.direction(manga).await, "rtl");
}

async fn comics_target(r: &Rig, work: i64) -> db::comics::Target {
    db::comics::target_of(r.db(), work).await.unwrap().unwrap()
}

#[tokio::test]
async fn stored_matches_are_filled_again_without_asking() {
    let r = rig().await;
    r.ani
        .knows("Vinland", vec![from("JP", entry(1, "Vinland", "Yukimura"))]);
    let manga = r.volume("Vinland", 1).await;
    r.run().await;
    // As the database is after the update from a version that did not fill directions.
    for sql in [
        "UPDATE works SET reading_direction = NULL",
        "UPDATE comic_fill SET reading_direction = NULL, revision = -1",
    ] {
        sqlx::query(sql).execute(r.db().pool()).await.unwrap();
    }
    let asked = r.ani.asked().len();
    r.matcher.fill_comics(2_000_000_000).await.unwrap();
    assert_eq!(r.direction(manga).await, "rtl");
    assert_eq!(r.ani.asked().len(), asked);
}

#[tokio::test]
async fn a_series_says_what_is_missing_of_what_the_viewer_may_see() {
    let r = rig().await;
    let mut entry = entry(1, "Vinland", "Yukimura");
    entry["status"] = json!("FINISHED");
    entry["volumes"] = json!(5);
    r.ani.knows("Vinland", vec![entry]);
    let first = r.volume("Vinland", 1).await;
    // The second volume is in a library the reader does not get.
    let secret = db::libraries::create(r.db(), "Secret", "/secret", None)
        .await
        .unwrap()
        .id;
    let hidden = r.volume_in(secret, "Vinland", 2).await;
    r.volume("Vinland", 4).await;
    r.run().await;

    let all = r.series(first).await["completeness"].clone();
    assert_eq!(
        all,
        json!({"status": "finished", "total_volumes": 5, "total_chapters": null,
               "missing": ["3", "5"], "unit": "volume", "have": 3})
    );

    r.restrict(json!({"library_access": "some", "library_ids": [r.lib.library_id]}))
        .await;
    let series = r.work(first).await["series"]["id"].as_i64().unwrap();
    let seen = r
        .send_as(&r.lib.user, Req::get(&format!("/api/v1/series/{series}")))
        .await;
    assert_eq!(seen.status, StatusCode::OK, "{:?}", seen.json);
    // Only "missing": nothing says that the volume is there for somebody else.
    assert_eq!(seen.json["completeness"]["missing"], json!(["2–3", "5"]));
    assert_eq!(seen.json["completeness"]["have"], 2);
    assert!(
        seen.json["works"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| w["id"] != hidden)
    );
}

#[tokio::test]
async fn an_age_limit_says_nothing_of_an_adult_series() {
    let r = rig().await;
    let mut adult = entry(1, "Gantz", "Oku");
    adult["isAdult"] = json!(true);
    adult["status"] = json!("FINISHED");
    adult["volumes"] = json!(37);
    r.ani.knows("Gantz", vec![adult]);
    let first = r.volume("Gantz", 1).await;
    r.run().await;
    assert_eq!(r.series(first).await["completeness"]["total_volumes"], 37);
    // The files' own rating lets the reader see the volume.
    r.exec(
        "UPDATE works SET age_rating = ? WHERE id = ?",
        "Teen",
        first,
    )
    .await;
    r.restrict(json!({"max_age_rating": "Teen"})).await;
    let series = r.work(first).await["series"]["id"].as_i64().unwrap();
    let seen = r
        .send_as(&r.lib.user, Req::get(&format!("/api/v1/series/{series}")))
        .await;
    assert_eq!(seen.status, StatusCode::OK, "{:?}", seen.json);
    assert_eq!(seen.json["completeness"], Value::Null);
}
