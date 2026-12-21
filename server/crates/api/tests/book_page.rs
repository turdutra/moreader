//! What the book page and its gear need from the server: the `match_state` filter and badge (for
//! those who may identify books), the matching state of one work, and the libraries a user chose not to see. (Who may
//! reach which route is in `access.rs`.)

mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;
use db::items::{NewItem, NewItemFile};
use db::matching::MatchState;
use serde_json::{Value, json};

struct Env {
    lib: Library,
    /// A second library, with `other` in it.
    second: i64,
    here: i64,
    other: i64,
    /// An item in each library.
    both: i64,
}

async fn add_item(lib: &Library, library_id: i64, work_id: i64, path: &str) {
    db::items::insert(
        lib.app.db(),
        &NewItem {
            library_id,
            work_id,
            kind: ItemKind::Epub,
            root_path: path.into(),
            duration_s: None,
            pages: None,
            files: vec![NewItemFile {
                path: path.into(),
                fingerprint: format!("fp-{library_id}-{path}"),
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap();
}

async fn env() -> Env {
    let lib = Library::new().await;
    let dir = tempfile::tempdir().unwrap();
    let second = db::libraries::create(lib.app.db(), "Second", dir.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    let here = lib.work("Here", "Ann").await;
    let other = lib.work("Other", "Ann").await;
    let both = lib.work("Both", "Ann").await;
    add_item(&lib, lib.library_id, here, "here.epub").await;
    add_item(&lib, second, other, "other.epub").await;
    add_item(&lib, lib.library_id, both, "both.epub").await;
    add_item(&lib, second, both, "both2.epub").await;
    let series = db::works::series_get_or_create(lib.app.db(), "Saga")
        .await
        .unwrap();
    sqlx::query("UPDATE works SET series_id = ?")
        .bind(series)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    Env {
        lib,
        second,
        here,
        other,
        both,
    }
}

impl Env {
    async fn get(&self, token: &str, uri: &str) -> Res {
        self.lib.app.send(Req::get(uri).bearer(token)).await
    }
    async fn put(&self, token: &str, uri: &str, body: Value) -> Res {
        self.lib
            .app
            .send(Req::put(uri).bearer(token).json(body))
            .await
    }
    async fn titles(&self, token: &str, uri: &str) -> Vec<String> {
        let r = self.get(token, uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["title"].as_str().unwrap().to_owned())
            .collect()
    }
}

/// `?filter=` with the JSON percent-encoded.
fn filtered(filter: Value) -> String {
    let text = filter.to_string();
    let encoded: String = text.bytes().map(|b| format!("%{b:02X}")).collect();
    format!("/api/v1/works?filter={encoded}")
}

#[tokio::test]
async fn unticked_libraries_leave_the_lists_but_their_books_still_open() {
    let e = env().await;
    let user = e.lib.user.clone();
    let admin = e.lib.admin.clone();
    let none = e.get(&user, "/api/v1/me/libraries").await;
    assert_eq!(none.json, json!({"hidden_library_ids": []}));

    let r = e
        .put(
            &user,
            "/api/v1/me/libraries",
            json!({"hidden_library_ids": [e.second, e.second]}),
        )
        .await;
    assert_eq!(
        (r.status, r.json.clone()),
        (StatusCode::OK, json!({"hidden_library_ids": [e.second]}))
    );
    // A book that is only in the unticked library leaves; one that is also elsewhere stays.
    assert_eq!(e.titles(&user, "/api/v1/works").await, ["Both", "Here"]);
    assert_eq!(e.titles(&user, "/api/v1/works?q=other").await.len(), 0);
    assert_eq!(
        e.titles(&user, "/api/v1/works?include_hidden=true")
            .await
            .len(),
        3
    );
    let series = e.get(&user, "/api/v1/series").await;
    assert_eq!(
        series.json["items"][0]["work_count"], 2,
        "{:?}",
        series.json
    );
    let summary = e.get(&user, "/api/v1/libraries/summary").await;
    let flags: Vec<(i64, bool)> = summary
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["id"].as_i64().unwrap(), l["hidden"].as_bool().unwrap()))
        .collect();
    assert_eq!(flags, [(e.lib.library_id, false), (e.second, true)]);
    let changes = e.get(&user, "/api/v1/me/changes").await;
    assert_eq!(changes.json["hidden_libraries"], json!([e.second]));
    // It is not access control, and it is not a hidden book.
    let r = e.get(&user, &format!("/api/v1/works/{}", e.other)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["hidden"], false);
    assert_eq!(e.titles(&user, "/api/v1/me/hidden").await.len(), 0);
    // Smart folders follow it.
    let folder = e
        .lib
        .app
        .send(
            Req::post("/api/v1/collections")
                .bearer(&user)
                .json(json!({"name": "All", "kind": "smart", "filter": {"all": []}})),
        )
        .await;
    assert_eq!(folder.status, StatusCode::CREATED, "{:?}", folder.json);
    let works = format!("/api/v1/collections/{}/works", folder.json["id"]);
    assert_eq!(e.titles(&user, &works).await, ["Both", "Here"]);
    // Other users are not affected.
    assert_eq!(e.titles(&admin, "/api/v1/works").await.len(), 3);
    // A library that does not exist, or that the user may not use, is refused.
    let r = e
        .put(
            &user,
            "/api/v1/me/libraries",
            json!({"hidden_library_ids": [9999]}),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // Ticking it again brings the books back.
    let r = e
        .put(
            &user,
            "/api/v1/me/libraries",
            json!({"hidden_library_ids": []}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(e.titles(&user, "/api/v1/works").await.len(), 3);
}

/// Take the "may identify books" permission away from the reader.
async fn no_identify(e: &Env) {
    let me = e.get(&e.lib.user, "/api/v1/auth/me").await;
    let r = e
        .lib
        .app
        .send(
            Req::patch(&format!("/api/v1/users/{}", me.json["id"]))
                .bearer(&e.lib.admin)
                .json(json!({"can_identify": false})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn those_who_may_identify_find_the_books_that_need_review() {
    let e = env().await;
    let user = e.lib.user.clone();
    let admin = e.lib.admin.clone();
    let db = e.lib.app.db();
    db::matching::set_match(db, e.other, MatchState::NeedsReview, Some(0.4), 10)
        .await
        .unwrap();
    db::matching::set_match(db, e.both, MatchState::Confirmed, None, 10)
        .await
        .unwrap();

    let review = filtered(json!({"match_state": "needs_review"}));
    assert_eq!(e.titles(&admin, &review).await, ["Other"]);
    // A user may identify books unless the admin says otherwise (ADR 0022).
    assert_eq!(e.titles(&user, &review).await, ["Other"]);
    no_identify(&e).await;
    // Never looked at is `unmatched`.
    let unmatched = filtered(json!({"match_state": ["unmatched", "confirmed"]}));
    assert_eq!(e.titles(&admin, &unmatched).await, ["Both", "Here"]);
    let r = e.get(&user, &review).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_filter")
    );
    // A shared smart folder of the admin shows a user nothing through it.
    let folder = e
        .lib
        .app
        .send(Req::post("/api/v1/collections").bearer(&admin).json(json!({
            "name": "Review", "kind": "smart", "visibility": "shared",
            "filter": {"match_state": "needs_review"}
        })))
        .await;
    assert_eq!(folder.status, StatusCode::CREATED, "{:?}", folder.json);
    let works = format!("/api/v1/collections/{}/works", folder.json["id"]);
    assert_eq!(e.titles(&admin, &works).await, ["Other"]);
    assert_eq!(e.titles(&user, &works).await.len(), 0);

    // The badge: only those who may identify are told.
    for (token, expected) in [(&admin, true), (&user, false)] {
        let list = e.get(token, "/api/v1/works?q=other").await;
        assert_eq!(list.json["items"][0]["needs_review"], expected);
    }
}

#[tokio::test]
async fn the_match_of_one_work_has_its_candidates_files_and_set_aside_files() {
    let e = env().await;
    let admin = e.lib.admin.clone();
    let db = e.lib.app.db();
    let uri = format!("/api/v1/works/{}/match", e.here);
    let r = e.get(&admin, &uri).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["state"], Value::Null);
    assert_eq!(r.json["candidates"], json!([]));
    assert_eq!(r.json["items"][0]["library"], "Books");
    assert_eq!(r.json["items"][0]["path"], "here.epub");

    db::matching::set_match(db, e.here, MatchState::NeedsReview, Some(0.4), 10)
        .await
        .unwrap();
    // Set aside: a file of this book (same library), and two that are not.
    for (library, path) in [
        (e.lib.library_id, "here.epub"),
        (e.second, "here.epub"),
        (e.lib.library_id, "stranger.pdf"),
    ] {
        db::quarantine::add(
            db,
            library,
            path.as_bytes(),
            db::quarantine::Reason::Crashed,
            5,
        )
        .await
        .unwrap();
    }
    let r = e.get(&admin, &uri).await;
    assert_eq!(r.json["state"], "needs_review");
    assert_eq!(r.json["best_score"], 0.4);
    let aside = r.json["quarantined"].as_array().unwrap();
    assert_eq!(aside.len(), 1, "{aside:?}");
    assert_eq!(aside[0]["path"], "here.epub");

    let missing = e.get(&admin, "/api/v1/works/9999/match").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    // A user who may identify books gets the same, without the set-aside files.
    let user = e.get(&e.lib.user, &uri).await;
    assert_eq!(user.status, StatusCode::OK, "{:?}", user.json);
    assert_eq!(user.json["quarantined"], json!([]));
    no_identify(&e).await;
    let user = e.get(&e.lib.user, &uri).await;
    assert_eq!(user.status, StatusCode::NOT_FOUND);
}
