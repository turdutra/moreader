//! The words a reader looked up (ADR 0039, slice 7): `/api/v1/me/words`.

mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;
use serde_json::{Value, json};

struct Fx {
    lib: Library,
    work: i64,
    item: i64,
}

impl Fx {
    async fn post(&self, token: &str, body: Value) -> Res {
        let req = Req::post("/api/v1/me/words").bearer(token).json(body);
        self.lib.app.send(req).await
    }

    async fn list(&self, token: &str, query: &str) -> Value {
        let uri = format!("/api/v1/me/words{query}");
        let r = self.lib.app.send(Req::get(&uri).bearer(token)).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json
    }
}

async fn fx() -> Fx {
    let lib = Library::new().await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let (item, _) = lib
        .item(work, ItemKind::Epub, "dune.epub", &[("dune.epub", 10)])
        .await;
    Fx { lib, work, item }
}

#[tokio::test]
async fn a_word_is_kept_once_with_the_newest_sentence_and_place() {
    let f = fx().await;
    let user = &f.lib.user;
    let id = "11111111-2222-4333-8444-555555555555";
    let body = json!({"id": id, "word": " Spice ", "language": "en-US", "sentence": "The spice must flow.",
        "item_id": f.item, "locator": {"href": "c1"}});
    let first = f.post(user, body.clone()).await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.json);
    assert_eq!(first.json["id"], id);
    assert_eq!(first.json["word"], "Spice");
    assert_eq!(first.json["work_id"], f.work);
    assert_eq!(first.json["work_title"], "Dune");
    assert_eq!(first.json["locator"]["href"], "c1");

    // The same upload again is not a second look-up.
    let again = f.post(user, body).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.json["count"], 1);

    let later = f
        .post(
            user,
            json!({"word": "SPICE", "language": "en", "sentence": "More spice.", "item_id": f.item,
                "locator": {"href": "c2"}}),
        )
        .await;
    assert_eq!(later.status, StatusCode::OK);
    assert_eq!(later.json["id"], id);
    assert_eq!(later.json["count"], 2);
    assert_eq!(later.json["sentence"], "More spice.");
    assert_eq!(later.json["locator"]["href"], "c2");
    // Without a sentence or a book the old ones stay.
    let bare = f
        .post(user, json!({"word": "spice", "language": "en"}))
        .await;
    assert_eq!(bare.json["sentence"], "More spice.");
    assert_eq!(bare.json["item_id"], f.item);
    // Another language is another word.
    let other = f
        .post(user, json!({"word": "spice", "language": "fr"}))
        .await;
    assert_eq!(other.status, StatusCode::CREATED);
    assert_eq!(f.list(user, "").await["total"], 2);
}

#[tokio::test]
async fn the_list_searches_filters_and_changes() {
    let f = fx().await;
    let user = &f.lib.user;
    let a = f
        .post(
            user,
            json!({"word": "água", "language": "pt", "sentence": "Um copo de água."}),
        )
        .await;
    f.post(
        user,
        json!({"word": "sand", "language": "en", "item_id": f.item}),
    )
    .await;
    assert_eq!(f.list(user, "?q=%C3%81GUA").await["total"], 1);
    assert_eq!(f.list(user, "?q=copo").await["total"], 1);
    assert_eq!(f.list(user, "?q=dune").await["total"], 1);
    assert_eq!(f.list(user, "?q=%25").await["total"], 0);
    assert_eq!(
        f.list(user, "?limit=1&offset=1").await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let id = a.json["id"].as_str().unwrap();
    let uri = format!("/api/v1/me/words/{id}");
    let r = f
        .lib
        .app
        .send(Req::patch(&uri).bearer(user).json(json!({"known": true})))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(f.list(user, "?known=true").await["total"], 1);
    assert_eq!(f.list(user, "?known=false").await["total"], 1);
    let r = f.lib.app.send(Req::delete(&uri).bearer(user)).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(f.list(user, "").await["total"], 1);
}

#[tokio::test]
async fn words_are_private_and_bounded() {
    let f = fx().await;
    let user = &f.lib.user;
    let a = f
        .post(user, json!({"word": "spice", "language": "en"}))
        .await;
    let uri = format!("/api/v1/me/words/{}", a.json["id"].as_str().unwrap());
    // Admins included.
    assert_eq!(f.list(&f.lib.admin, "").await["total"], 0);
    let r = f.lib.app.send(Req::delete(&uri).bearer(&f.lib.admin)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let req = Req::patch(&uri)
        .bearer(&f.lib.admin)
        .json(json!({"known": true}));
    assert_eq!(f.lib.app.send(req).await.status, StatusCode::NOT_FOUND);

    for bad in [
        json!({"word": "  ", "language": "en"}),
        json!({"word": "x".repeat(201), "language": "en"}),
        json!({"word": "x", "language": "english please"}),
        json!({"word": "x", "language": "en", "sentence": "y".repeat(1001)}),
        json!({"word": "x", "language": "en", "id": "../x"}),
        json!({"word": "x", "language": "en", "item_id": f.item, "locator": [1]}),
    ] {
        let r = f.post(user, bad.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let r = f
        .post(user, json!({"word": "x", "language": "en", "item_id": 999}))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_word_outlives_its_book() {
    let f = fx().await;
    let user = &f.lib.user;
    f.post(
        user,
        json!({"word": "spice", "language": "en", "item_id": f.item, "locator": {"href": "c1"}}),
    )
    .await;
    // Its file has been gone for a month.
    let db = f.lib.app.db();
    assert!(
        db::items::mark_item_missing(db, f.item, 1_000)
            .await
            .unwrap()
    );
    let purged = db::items::purge_missing(db, 2_000).await.unwrap();
    assert_eq!(purged.items, 1);
    let list = f.list(user, "").await;
    let word = &list["items"][0];
    assert_eq!(word["work_title"], "Dune");
    assert_eq!(word["work_id"], Value::Null);
    assert_eq!(word["item_id"], Value::Null);
    assert_eq!(word["locator"], Value::Null);
}

#[tokio::test]
async fn the_export_is_a_file_that_starts_no_formula() {
    let f = fx().await;
    let user = &f.lib.user;
    f.post(user, json!({"word": "=1+1", "language": "en"}))
        .await;
    for (format, needle) in [("csv", "\"'=1+1\""), ("anki", "#separator:tab")] {
        let uri = format!("/api/v1/me/words/export?format={format}");
        let r = f.lib.app.send(Req::get(&uri).bearer(user)).await;
        assert_eq!(r.status, StatusCode::OK);
        assert!(r.header("content-disposition").starts_with("attachment"));
        assert!(
            String::from_utf8_lossy(&r.body).contains(needle),
            "{format}"
        );
    }
    let r = f
        .lib
        .app
        .send(Req::get("/api/v1/me/words/export?format=xml").bearer(user))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn keeping_words_is_on_until_switched_off() {
    let f = fx().await;
    let user = &f.lib.user;
    let uri = "/api/v1/me/settings";
    let r = f.lib.app.send(Req::get(uri).bearer(user)).await;
    assert_eq!(r.json["keep_words"], true);
    let req = Req::patch(uri)
        .bearer(user)
        .json(json!({"keep_words": false}));
    assert_eq!(f.lib.app.send(req).await.json["keep_words"], false);
    let changes = f
        .lib
        .app
        .send(Req::get("/api/v1/me/changes?since=0").bearer(user))
        .await;
    assert_eq!(changes.json["settings"]["keep_words"], false);
}
