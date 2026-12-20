//! The ADR 0014 API contract over HTTP: hiding, folders, the filter language, bookmarks and
//! e-readers. (Who may see what is in `access.rs`.)

mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;
use serde_json::{Value, json};

struct Env {
    lib: Library,
    a: i64,
    b: i64,
    c: i64,
}

async fn env() -> Env {
    let lib = Library::new().await;
    let a = lib.work("Alpha", "Ann Author").await;
    let b = lib.work("Beta", "Bob Writer").await;
    let c = lib.work("Gamma", "Ann Author").await;
    for (w, name) in [(a, "a"), (b, "b"), (c, "c")] {
        lib.item(
            w,
            ItemKind::Epub,
            &format!("{name}.epub"),
            &[(&format!("{name}.epub"), 1)],
        )
        .await;
    }
    Env { lib, a, b, c }
}

impl Env {
    async fn get(&self, uri: &str) -> Res {
        self.lib.get(uri).await
    }
    async fn send(&self, req: Req) -> Res {
        self.lib.app.send(req.bearer(&self.lib.user).csrf()).await
    }
    async fn post(&self, uri: &str, body: Value) -> Res {
        self.send(Req::post(uri).json(body)).await
    }
    async fn titles(&self, uri: &str) -> Vec<String> {
        let r = self.get(uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["title"].as_str().unwrap().to_owned())
            .collect()
    }
}

#[tokio::test]
async fn hiding_works() {
    let e = env().await;
    let r = e
        .post("/api/v1/me/hidden", json!({"work_ids": [e.a, e.b]}))
        .await;
    assert_eq!(
        (r.status, r.json["hidden"].as_i64()),
        (StatusCode::OK, Some(2))
    );
    assert_eq!(e.titles("/api/v1/works").await, ["Gamma"]);
    assert_eq!(e.titles("/api/v1/works?include_hidden=true").await.len(), 3);
    let all = e.get("/api/v1/works?include_hidden=true").await;
    let flags: Vec<(String, bool)> = all.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            (
                w["title"].as_str().unwrap().to_owned(),
                w["hidden"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        flags,
        [
            ("Alpha".into(), true),
            ("Beta".into(), true),
            ("Gamma".into(), false)
        ]
    );
    assert_eq!(
        e.titles("/api/v1/works?q=alpha").await.len(),
        0,
        "search skips hidden works"
    );
    assert_eq!(e.titles("/api/v1/me/hidden").await, ["Alpha", "Beta"]);
    let detail = e.get(&format!("/api/v1/works/{}", e.a)).await;
    assert_eq!(detail.json["hidden"], true);
    assert_eq!(detail.json["collections"], json!([]));
    // The other user is unaffected.
    let admin = e
        .lib
        .app
        .send(Req::get("/api/v1/works").bearer(&e.lib.admin))
        .await;
    assert_eq!(admin.json["total"], 3);
    let r = e
        .send(Req::delete(&format!("/api/v1/me/hidden/{}", e.a)))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = e
        .send(Req::delete(&format!("/api/v1/me/hidden/{}", e.a)))
        .await;
    assert_eq!(
        (r.status, r.json["error"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
    assert_eq!(e.titles("/api/v1/works").await, ["Alpha", "Gamma"]);
    // Bad requests.
    assert_eq!(
        e.post("/api/v1/me/hidden", json!({"work_ids": [e.c, 99999]}))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        e.titles("/api/v1/works").await,
        ["Alpha", "Gamma"],
        "nothing was hidden by the refused request"
    );
    assert_eq!(
        e.post(
            "/api/v1/me/hidden",
            json!({"work_ids": (1..=501).collect::<Vec<i64>>()})
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    // Needs a session and the CSRF header for cookies.
    assert_eq!(
        e.lib.app.send(Req::get("/api/v1/me/hidden")).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn folders_tree_lists_and_shared_reading() {
    let e = env().await;
    let make = |body: Value| async {
        let r = e.post("/api/v1/collections", body).await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
        r.json
    };
    let root = make(json!({"name": "Fantasy"})).await;
    let rid = root["id"].as_i64().unwrap();
    assert_eq!(
        (
            root["kind"].as_str(),
            root["ordered"].as_bool(),
            root["visibility"].as_str(),
            root["mine"].as_bool()
        ),
        (Some("folder"), Some(false), Some("private"), Some(true))
    );
    assert_eq!(root["parent_id"], Value::Null);
    let child = make(
        json!({"name": "Trilogy", "parent_id": rid, "ordered": true, "description": "in order"}),
    )
    .await;
    let cid = child["id"].as_i64().unwrap();
    assert_eq!(
        (child["parent_id"].as_i64(), child["ordered"].as_bool()),
        (Some(rid), Some(true))
    );
    // Lists.
    let all = e.get("/api/v1/collections").await;
    assert_eq!(all.json.as_array().unwrap().len(), 2);
    let roots = e.get("/api/v1/collections?parent_id=0").await;
    assert_eq!(roots.json.as_array().unwrap().len(), 1);
    let kids = e.get(&format!("/api/v1/collections?parent_id={rid}")).await;
    assert_eq!(kids.json[0]["name"], "Trilogy");
    assert_eq!(
        e.get("/api/v1/collections?parent_id=-3").await.status,
        StatusCode::BAD_REQUEST
    );
    // Works in a reading list keep the order.
    let r = e
        .post(
            &format!("/api/v1/collections/{cid}/works"),
            json!({"work_ids": [e.c, e.a, e.b]}),
        )
        .await;
    assert_eq!(
        (r.status, r.json["added"].as_i64()),
        (StatusCode::OK, Some(3))
    );
    assert_eq!(
        e.titles(&format!("/api/v1/collections/{cid}/works")).await,
        ["Gamma", "Alpha", "Beta"]
    );
    let r = e
        .send(
            Req::put(&format!("/api/v1/collections/{cid}/order"))
                .json(json!({"work_ids": [e.b, e.c]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        e.titles(&format!("/api/v1/collections/{cid}/works")).await,
        ["Beta", "Gamma", "Alpha"]
    );
    assert_eq!(
        e.titles(&format!("/api/v1/collections/{cid}/works?sort=title"))
            .await,
        ["Alpha", "Beta", "Gamma"]
    );
    assert_eq!(
        e.get(&format!("/api/v1/collections/{cid}/works?sort=nope"))
            .await
            .error_code(),
        "invalid_sort"
    );
    let one = e.get(&format!("/api/v1/collections/{cid}")).await;
    assert_eq!(one.json["work_count"], 3);
    // WorkDetail.collections.
    let d = e.get(&format!("/api/v1/works/{}", e.b)).await;
    assert_eq!(
        d.json["collections"],
        json!([{"id": cid, "name": "Trilogy"}])
    );
    // Remove one.
    let r = e
        .send(Req::delete(&format!(
            "/api/v1/collections/{cid}/works/{}",
            e.a
        )))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        e.titles(&format!("/api/v1/collections/{cid}/works")).await,
        ["Beta", "Gamma"]
    );
    assert_eq!(
        e.send(Req::delete(&format!(
            "/api/v1/collections/{cid}/works/{}",
            e.a
        )))
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    // An order for a plain folder is refused; works not in it are refused.
    let plain = e
        .post(
            &format!("/api/v1/collections/{rid}/works"),
            json!({"work_ids": [e.a]}),
        )
        .await;
    assert_eq!(plain.status, StatusCode::OK);
    assert_eq!(
        e.send(
            Req::put(&format!("/api/v1/collections/{rid}/order")).json(json!({"work_ids": [e.a]}))
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        e.send(
            Req::put(&format!("/api/v1/collections/{cid}/order")).json(json!({"work_ids": [e.a]}))
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    // Rename, describe, share, set a cover.
    let r = e
        .send(
            Req::patch(&format!("/api/v1/collections/{cid}")).json(json!({
                "name": "Renamed", "description": null, "visibility": "shared", "cover_work_id": e.b
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        (
            r.json["name"].as_str(),
            r.json["visibility"].as_str(),
            r.json["cover_work_id"].as_i64()
        ),
        (Some("Renamed"), Some("shared"), Some(e.b))
    );
    assert_eq!(r.json["cover_url"], format!("/api/v1/works/{}/cover", e.b));
    // The admin follows it read-only.
    let admin = |req: Req| e.lib.app.send(req.bearer(&e.lib.admin).csrf());
    let seen = admin(Req::get("/api/v1/collections")).await;
    let names: Vec<(&str, bool)> = seen
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["name"].as_str().unwrap(), f["mine"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        names,
        [("Renamed", false)],
        "only the shared folder, not the private root"
    );
    assert_eq!(seen.json[0]["owner"], "reader");
    assert_eq!(
        seen.json[0]["parent_id"],
        Value::Null,
        "the owner's tree is not shown"
    );
    assert_eq!(
        admin(Req::get("/api/v1/collections?shared=true"))
            .await
            .json
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        admin(Req::get("/api/v1/collections?shared=false"))
            .await
            .json
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let w = admin(Req::get(&format!("/api/v1/collections/{cid}/works"))).await;
    assert_eq!(w.json["total"], 2);
    assert_eq!(
        admin(Req::get(&format!("/api/v1/collections/{rid}")))
            .await
            .status,
        StatusCode::NOT_FOUND,
        "private"
    );
    for req in [
        Req::patch(&format!("/api/v1/collections/{cid}")).json(json!({"name": "x"})),
        Req::delete(&format!("/api/v1/collections/{cid}")),
        Req::post(&format!("/api/v1/collections/{cid}/works")).json(json!({"work_ids": [e.a]})),
        Req::delete(&format!("/api/v1/collections/{cid}/works/{}", e.b)),
        Req::put(&format!("/api/v1/collections/{cid}/order")).json(json!({"work_ids": []})),
        Req::post(&format!("/api/v1/collections/{cid}/move")).json(json!({"parent_id": null})),
    ] {
        let r = admin(req).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::FORBIDDEN, "read_only"),
            "{:?}",
            r.json
        );
    }
    // Move: back to the top, then refuse a loop.
    let r = e
        .post(
            &format!("/api/v1/collections/{cid}/move"),
            json!({"parent_id": null}),
        )
        .await;
    assert_eq!(
        (r.status, r.json["parent_id"].clone()),
        (StatusCode::OK, Value::Null)
    );
    let r = e
        .post(
            &format!("/api/v1/collections/{rid}/move"),
            json!({"parent_id": cid}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = e
        .post(
            &format!("/api/v1/collections/{cid}/move"),
            json!({"parent_id": rid}),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.json);
    // Delete: the subtree goes.
    assert_eq!(
        e.send(Req::delete(&format!("/api/v1/collections/{cid}")))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        e.get("/api/v1/collections")
            .await
            .json
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        e.get(&format!("/api/v1/collections/{rid}")).await.status,
        StatusCode::NOT_FOUND
    );
    // Validation.
    for body in [
        json!({"name": ""}),
        json!({"name": "x", "parent_id": 9999}),
        json!({"name": "x", "kind": "smart"}),
        json!({"name": "x", "filter": {"all": []}}),
        json!({"name": "x", "kind": "smart", "ordered": true, "filter": {"all": []}}),
    ] {
        assert_eq!(
            e.post("/api/v1/collections", body.clone()).await.status,
            StatusCode::BAD_REQUEST,
            "{body}"
        );
    }
}

#[tokio::test]
async fn smart_folders_and_the_filter_language() {
    let e = env().await;
    // Ann wrote Alpha and Gamma.
    let f = json!({"all": [{"author": "ann author"}]});
    let q = format!("/api/v1/works?filter={}", urlencode(&f.to_string()));
    assert_eq!(e.titles(&q).await, ["Alpha", "Gamma"]);
    assert_eq!(
        e.titles(&format!("{q}&sort=-title")).await,
        ["Gamma", "Alpha"]
    );
    let smart = e
        .post(
            "/api/v1/collections",
            json!({"name": "By Ann", "kind": "smart", "filter": f}),
        )
        .await;
    assert_eq!(smart.status, StatusCode::CREATED, "{:?}", smart.json);
    assert_eq!(smart.json["kind"], "smart");
    assert_eq!(smart.json["work_count"], Value::Null);
    assert_eq!(smart.json["filter"], f);
    let sid = smart.json["id"].as_i64().unwrap();
    assert_eq!(
        e.titles(&format!("/api/v1/collections/{sid}/works")).await,
        ["Alpha", "Gamma"]
    );
    // Hidden works leave it unless asked.
    e.post("/api/v1/me/hidden", json!({"work_ids": [e.a]}))
        .await;
    assert_eq!(
        e.titles(&format!("/api/v1/collections/{sid}/works")).await,
        ["Gamma"]
    );
    assert_eq!(
        e.titles(&format!(
            "/api/v1/collections/{sid}/works?include_hidden=true"
        ))
        .await
        .len(),
        2
    );
    // A smart folder holds no works and no folders.
    assert_eq!(
        e.post(
            &format!("/api/v1/collections/{sid}/works"),
            json!({"work_ids": [e.b]})
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        e.post(
            "/api/v1/collections",
            json!({"name": "in", "parent_id": sid})
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    // Changing the filter.
    let r = e
        .send(
            Req::patch(&format!("/api/v1/collections/{sid}"))
                .json(json!({"filter": {"any": [{"author": "bob writer"}]}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        e.titles(&format!("/api/v1/collections/{sid}/works")).await,
        ["Beta"]
    );

    // Errors say where.
    let bad = e
        .get(&format!(
            "/api/v1/works?filter={}",
            urlencode(r#"{"all":[{"kind":"epub"},{"kind":"tape"}]}"#)
        ))
        .await;
    assert_eq!(
        (bad.status, bad.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_filter")
    );
    assert!(
        bad.json["message"]
            .as_str()
            .unwrap()
            .contains("all[1].kind"),
        "{:?}",
        bad.json
    );
    assert_eq!(
        e.get("/api/v1/works?filter=%7Bnot-json").await.error_code(),
        "invalid_filter"
    );
    assert_eq!(
        e.get("/api/v1/works?sort=popular").await.error_code(),
        "invalid_sort"
    );
    let r = e
        .post(
            "/api/v1/collections",
            json!({"name": "bad", "kind": "smart", "filter": {"colour": "red"}}),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_filter")
    );

    // POST /filters/validate.
    let ok = e
        .post(
            "/api/v1/filters/validate",
            json!({"filter": {"all": [{"kind": "epub"}]}}),
        )
        .await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(
        (ok.json["valid"].as_bool(), ok.json["matches"].as_i64()),
        (Some(true), Some(3))
    );
    let no = e
        .post(
            "/api/v1/filters/validate",
            json!({"filter": {"all": [{"rating": {"min": 11}}]}}),
        )
        .await;
    assert_eq!(no.status, StatusCode::OK);
    assert_eq!(no.json["valid"], false);
    assert_eq!(no.json["path"], "all[0].rating.min");
    assert!(no.json["message"].as_str().unwrap().contains("half stars"));
    assert_eq!(no.json["matches"], Value::Null);
    // Injection attempts are just text.
    for evil in [
        "'; DROP TABLE works; --",
        "' OR '1'='1",
        "%' UNION SELECT 1 --",
    ] {
        let r = e
            .get(&format!(
                "/api/v1/works?filter={}",
                urlencode(&json!({"author": evil}).to_string())
            ))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{evil}");
        assert_eq!(r.json["total"], 0);
    }
    assert_eq!(
        e.get("/api/v1/works").await.json["total"],
        2,
        "the table is intact (one work is hidden)"
    );
}

fn urlencode(s: &str) -> String {
    percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string()
}

#[tokio::test]
async fn comic_bookmarks() {
    let lib = Library::new().await;
    let w = lib.work("Manga", "Artist").await;
    let (item, _) = lib.item(w, ItemKind::Comic, "m.cbz", &[("m.cbz", 1)]).await;
    db::items::set_pages(lib.app.db(), item, 10, 1)
        .await
        .unwrap();
    let (epub_work, other) = (lib.work("Book", "A").await, 0);
    let (epub, _) = lib
        .item(epub_work, ItemKind::Epub, "b.epub", &[("b.epub", 1)])
        .await;
    let _ = other;
    let post = |uri: String, body: Value| {
        let (app, token) = (&lib.app, lib.user.clone());
        async move {
            app.send(Req::post(&uri).bearer(&token).csrf().json(body))
                .await
        }
    };
    let uri = format!("/api/v1/items/{item}/bookmarks");
    let r = post(
        uri.clone(),
        json!({"page": 4, "note": "  fight scene ", "color": "yellow"}),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    let id = r.json["id"].as_str().unwrap().to_owned();
    assert_eq!(id.len(), 36, "a UUID is made");
    assert_eq!(
        r.json["locator"],
        json!({"type": "comic", "page": 4, "pages": 10})
    );
    assert_eq!(
        (
            r.json["page"].as_i64(),
            r.json["note"].as_str(),
            r.json["kind"].as_str()
        ),
        (Some(4), Some("fight scene"), Some("bookmark"))
    );
    // The same page again is the same bookmark.
    let again = post(
        uri.clone(),
        json!({"locator": {"type": "comic", "page": 4, "pages": 99}, "note": "new note"}),
    )
    .await;
    assert_eq!(
        (again.status, again.json["id"].as_str()),
        (StatusCode::OK, Some(id.as_str()))
    );
    assert_eq!(
        again.json["locator"]["pages"], 10,
        "the server stores the real page count"
    );
    // A client-chosen id, other pages.
    let mine = post(
        uri.clone(),
        json!({"id": "0b9f2d1e-aaaa-4bbb-8ccc-123456789abc", "page": 1}),
    )
    .await;
    assert_eq!(mine.status, StatusCode::CREATED);
    assert_eq!(mine.json["id"], "0b9f2d1e-aaaa-4bbb-8ccc-123456789abc");
    let list = lib.get(&uri).await;
    assert_eq!(
        list.json
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["page"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [1, 4],
        "by page"
    );
    // Bad input.
    for (body, why) in [
        (json!({"page": 0}), "pages start at 1"),
        (json!({"page": 11}), "past the end"),
        (json!({"page": 1.5}), "not a whole number"),
        (json!({}), "no page"),
        (
            json!({"page": 1, "locator": {"type": "comic", "page": 1}}),
            "both",
        ),
        (
            json!({"locator": {"type": "epub", "page": 1}}),
            "wrong locator",
        ),
        (json!({"page": 2, "id": "short"}), "bad id"),
        (json!({"page": 2, "note": "x".repeat(2001)}), "long note"),
    ] {
        let r = post(uri.clone(), body).await;
        assert!(r.status.is_client_error(), "{why}: {:?}", r.json);
    }
    // Only comics.
    let r = post(
        format!("/api/v1/items/{epub}/bookmarks"),
        json!({"page": 1}),
    )
    .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "unsupported_item")
    );
    // Update and delete (also: another user cannot).
    let bm = format!("/api/v1/bookmarks/{id}");
    let r = lib
        .app
        .send(
            Req::patch(&bm)
                .bearer(&lib.user)
                .csrf()
                .json(json!({"note": null, "color": "red"})),
        )
        .await;
    assert_eq!(
        (r.status, r.json["note"].clone(), r.json["color"].as_str()),
        (StatusCode::OK, Value::Null, Some("red"))
    );
    for req in [
        Req::patch(&bm).json(json!({"note": "mine now"})),
        Req::delete(&bm),
    ] {
        let r = lib.app.send(req.bearer(&lib.admin).csrf()).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "private to the user");
    }
    assert_eq!(
        lib.app
            .send(Req::delete(&bm).bearer(&lib.user).csrf())
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        lib.app
            .send(Req::delete(&bm).bearer(&lib.user).csrf())
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    // The feed carries creations and the tombstone.
    let feed = lib.get("/api/v1/me/changes").await;
    let ann = feed.json["annotations"].as_array().unwrap();
    assert_eq!(ann.len(), 2);
    let gone = ann.iter().find(|a| a["id"] == id.as_str()).unwrap();
    assert_eq!(gone["deleted"], true);
    assert_eq!(
        ann.iter()
            .find(|a| a["id"] == "0b9f2d1e-aaaa-4bbb-8ccc-123456789abc")
            .unwrap()["deleted"],
        false
    );
    // Another user may not take an id.
    let r = lib
        .app
        .send(
            Req::post(&uri)
                .bearer(&lib.admin)
                .csrf()
                .json(json!({"id": "0b9f2d1e-aaaa-4bbb-8ccc-123456789abc", "page": 2})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn the_changes_feed_carries_folders_hidden_works_and_tombstones() {
    let e = env().await;
    let f = e
        .post("/api/v1/collections", json!({"name": "F", "ordered": true}))
        .await
        .json;
    let fid = f["id"].as_i64().unwrap();
    e.post(
        &format!("/api/v1/collections/{fid}/works"),
        json!({"work_ids": [e.a, e.b]}),
    )
    .await;
    e.post("/api/v1/me/hidden", json!({"work_ids": [e.c]}))
        .await;
    e.send(Req::delete(&format!(
        "/api/v1/collections/{fid}/works/{}",
        e.b
    )))
    .await;
    let smart = e
        .post(
            "/api/v1/collections",
            json!({"name": "S", "kind": "smart", "filter": {"all": []}}),
        )
        .await
        .json["id"]
        .as_i64()
        .unwrap();
    let feed = e.get("/api/v1/me/changes").await;
    assert_eq!(feed.status, StatusCode::OK);
    let j = &feed.json;
    assert_eq!(j["collections"].as_array().unwrap().len(), 2);
    let smart_row = j["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == smart)
        .unwrap();
    assert_eq!(
        (smart_row["kind"].as_str(), smart_row["filter"].clone()),
        (Some("smart"), json!({"all": []}))
    );
    let members = j["collection_works"].as_array().unwrap();
    assert_eq!(members.len(), 2);
    assert_eq!(
        members.iter().find(|m| m["work_id"] == e.b).unwrap()["deleted"],
        true,
        "the removal is a tombstone"
    );
    assert_eq!(
        members.iter().find(|m| m["work_id"] == e.a).unwrap()["deleted"],
        false
    );
    assert_eq!(j["hidden_works"][0]["work_id"], e.c);
    assert_eq!(j["hidden_works"][0]["deleted"], false);
    assert!(j["annotations"].as_array().unwrap().is_empty());
    // Deleting the folder and unhiding show up as tombstones, and `since` filters.
    let server_time = j["server_time"].as_i64().unwrap();
    e.send(Req::delete(&format!("/api/v1/collections/{fid}")))
        .await;
    e.send(Req::delete(&format!("/api/v1/me/hidden/{}", e.c)))
        .await;
    let later = e
        .get(&format!("/api/v1/me/changes?since={}", server_time + 3600))
        .await;
    assert_eq!(later.json["collections"], json!([]));
    let again = e.get("/api/v1/me/changes").await;
    let gone = again.json["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == fid)
        .unwrap();
    assert_eq!(gone["deleted"], true);
    assert_eq!(again.json["hidden_works"][0]["deleted"], true);
}

#[tokio::test]
async fn ereader_addresses() {
    let e = env().await;
    let r = e
        .post(
            "/api/v1/me/ereaders",
            json!({"name": " Kindle ", "email": " me_1@kindle.com "}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(
        (r.json["name"].as_str(), r.json["email"].as_str()),
        (Some("Kindle"), Some("me_1@kindle.com"))
    );
    let id = r.json["id"].as_i64().unwrap();
    assert_eq!(
        e.post(
            "/api/v1/me/ereaders",
            json!({"name": "Dup", "email": "ME_1@kindle.com"})
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    for bad in [
        json!({"name": "", "email": "a@b.com"}),
        json!({"name": "x", "email": "not an address"}),
        json!({"name": "x", "email": "a@b.com\r\nBcc: c@d.com"}),
        json!({"name": "x", "email": "Name <a@b.com>"}),
        json!({"name": "x", "email": "a@localhost"}),
        json!({"name": "x".repeat(101), "email": "a@b.com"}),
    ] {
        assert_eq!(
            e.post("/api/v1/me/ereaders", bad.clone()).await.status,
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    let list = e.get("/api/v1/me/ereaders").await;
    assert_eq!(list.json.as_array().unwrap().len(), 1);
    // Per user: the admin sees none and cannot delete it.
    let admin = e
        .lib
        .app
        .send(Req::get("/api/v1/me/ereaders").bearer(&e.lib.admin))
        .await;
    assert_eq!(admin.json, json!([]));
    assert_eq!(
        e.lib
            .app
            .send(
                Req::delete(&format!("/api/v1/me/ereaders/{id}"))
                    .bearer(&e.lib.admin)
                    .csrf()
            )
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    // At most ten.
    for i in 0..9 {
        assert_eq!(
            e.post(
                "/api/v1/me/ereaders",
                json!({"name": format!("k{i}"), "email": format!("k{i}@kobo.com")})
            )
            .await
            .status,
            StatusCode::CREATED
        );
    }
    assert_eq!(
        e.post(
            "/api/v1/me/ereaders",
            json!({"name": "eleven", "email": "eleven@kobo.com"})
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        e.send(Req::delete(&format!("/api/v1/me/ereaders/{id}")))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn the_new_routes_need_a_session() {
    let e = env().await;
    for (method, uri) in [
        ("GET", "/api/v1/me/hidden"),
        ("POST", "/api/v1/me/hidden"),
        ("GET", "/api/v1/collections"),
        ("POST", "/api/v1/collections"),
        ("GET", "/api/v1/collections/1/works"),
        ("POST", "/api/v1/filters/validate"),
        ("GET", "/api/v1/items/1/bookmarks"),
        ("PATCH", "/api/v1/bookmarks/abcdefgh"),
        ("GET", "/api/v1/me/ereaders"),
        ("POST", "/api/v1/files/1/send"),
        ("PATCH", "/api/v1/users/1"),
    ] {
        let req = Req::new(method.parse().unwrap(), uri).json(json!({}));
        let r = e.lib.app.send(req).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
}
