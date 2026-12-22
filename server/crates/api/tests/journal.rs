//! ADR 0023 over HTTP: clippings, the Journal timeline, "I read this before", the reading goal
//! and the export. (Access of every route is also probed in `access.rs`.)

mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;
use serde_json::{Value, json};

struct Books {
    lib: Library,
    work: i64,
    epub: i64,
    comic: i64,
    audio: i64,
}

async fn books() -> Books {
    let lib = Library::new().await;
    let work = lib.work("A Canção de Aquiles", "Madeline Miller").await;
    let (epub, _) = lib
        .item(work, ItemKind::Epub, "a.epub", &[("a.epub", 1)])
        .await;
    let (comic, _) = lib
        .item(work, ItemKind::Comic, "a.cbz", &[("a.cbz", 1)])
        .await;
    sqlx::query("UPDATE items SET pages = 10 WHERE id = ?")
        .bind(comic)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let (audio, _) = lib
        .item(work, ItemKind::Audio, "a", &[("a/1.mp3", 1)])
        .await;
    Books {
        lib,
        work,
        epub,
        comic,
        audio,
    }
}

fn locator(text: &str) -> Value {
    json!({"href": "OEBPS/c1.xhtml", "type": "application/xhtml+xml", "title": "Chapter 1",
        "locations": {"totalProgression": 0.25},
        "text": {"before": "so ", "highlight": text, "after": " and"}})
}

fn cover() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(40, 60, image::Rgba([1, 2, 3, 255]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn quote(text: &str) -> Value {
    json!({"kind": "quote", "locator": locator(text)})
}

impl Books {
    async fn send(&self, req: Req) -> Res {
        self.lib.app.send(req.bearer(&self.lib.user)).await
    }

    async fn get(&self, uri: &str) -> Value {
        let r = self.send(Req::get(uri)).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json
    }

    async fn post(&self, uri: &str, body: Value) -> Res {
        self.send(Req::post(uri).json(body)).await
    }

    async fn created(&self, uri: &str, body: Value) -> Value {
        let r = self.post(uri, body).await;
        assert_eq!(r.status, StatusCode::CREATED, "{uri}: {:?}", r.json);
        r.json
    }

    async fn clip(&self, item: i64, body: Value) -> Value {
        self.created(&format!("/api/v1/items/{item}/clippings"), body)
            .await
    }

    async fn read(&self, work: i64, body: Value) -> i64 {
        self.created(&format!("/api/v1/works/{work}/reads"), body)
            .await["id"]
            .as_i64()
            .unwrap()
    }

    async fn review(&self, work: i64, stars: i64, body: &str) {
        let r = self
            .send(
                Req::put(&format!("/api/v1/works/{work}/review"))
                    .json(json!({"rating_half_stars": stars, "body": body})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    }

    async fn other_user(&self) -> String {
        self.lib
            .app
            .create_user(&self.lib.admin, "other", "user")
            .await;
        self.lib.app.token("other", "phone").await
    }
}

fn ids(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect()
}

fn read_ids(entries: &Value) -> Vec<i64> {
    entries
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["read"]["id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn every_kind_of_clipping_keeps_its_exact_place() {
    let b = books().await;
    let q = b.clip(b.epub, quote("Sing, goddess")).await;
    assert_eq!(q["kind"], "quote");
    assert_eq!(q["quote"], "Sing, goddess");
    assert_eq!(q["locator"]["href"], "OEBPS/c1.xhtml");
    assert_eq!(q["item_kind"], "epub");
    assert_eq!(q["work_id"], b.work);

    let region = b
        .clip(
            b.comic,
            json!({"kind": "region", "page_index": 2, "note": "  the panel  ",
                "rect": {"x": 0.1, "y": 0.2, "w": 0.5, "h": 0.3}}),
        )
        .await;
    assert_eq!(region["note"], "the panel");
    assert_eq!(region["rect"]["w"], 0.5);
    assert_eq!(
        region["locator"],
        json!({"type": "comic", "page": 3, "pages": 10})
    );

    let page = b
        .clip(b.comic, json!({"kind": "page", "page_index": 0}))
        .await;
    assert_eq!(page["page_index"], 0);

    let moment = b
        .clip(b.audio, json!({"kind": "moment", "position_s": 723.5}))
        .await;
    assert_eq!(moment["span_s"], 30.0);
    assert_eq!(
        moment["locator"],
        json!({"type": "audio", "position_s": 723.5})
    );

    // An image in an ebook: a rectangle with a locator instead of a page.
    let image = b
        .clip(
            b.epub,
            json!({"kind": "region", "rect": {"x": 0, "y": 0, "w": 1, "h": 1},
                "locator": {"href": "OEBPS/map.xhtml"}}),
        )
        .await;
    assert_eq!(image["locator"]["href"], "OEBPS/map.xhtml");

    // The address of a clipping gives the book and the place.
    let found = b
        .get(&format!(
            "/api/v1/clippings/{}",
            region["id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(found["item_id"], b.comic);
    assert_eq!(found["item_kind"], "comic");
    assert_eq!(found["page_index"], 2);
    assert_eq!(found["rect"]["y"], 0.2);
    assert_eq!(found["work"]["title"], "A Canção de Aquiles");
}

#[tokio::test]
async fn wrong_places_are_refused() {
    let b = books().await;
    let rect = json!({"x": 0.5, "y": 0, "w": 0.6, "h": 1});
    for (item, body, code) in [
        (b.comic, quote("x"), "unsupported_item"),
        (
            b.epub,
            json!({"kind": "page", "page_index": 1}),
            "unsupported_item",
        ),
        (
            b.epub,
            json!({"kind": "moment", "position_s": 1}),
            "unsupported_item",
        ),
        (b.epub, json!({"kind": "quote"}), "invalid_request"),
        (
            b.epub,
            json!({"kind": "quote", "locator": {"href": "a"}}),
            "invalid_request",
        ),
        (
            b.comic,
            json!({"kind": "page", "page_index": 10}),
            "invalid_request",
        ),
        (b.comic, json!({"kind": "page"}), "invalid_request"),
        (
            b.comic,
            json!({"kind": "region", "page_index": 0}),
            "invalid_request",
        ),
        (
            b.comic,
            json!({"kind": "region", "page_index": 0, "rect": rect}),
            "invalid_request",
        ),
        (
            b.comic,
            json!({"kind": "page", "page_index": 0, "position_s": 3}),
            "invalid_request",
        ),
        (
            b.audio,
            json!({"kind": "moment", "position_s": -1}),
            "invalid_request",
        ),
        (
            b.audio,
            json!({"kind": "moment", "position_s": 1, "span_s": 0}),
            "invalid_request",
        ),
        (
            b.epub,
            json!({"kind": "quote", "source_highlight_id": "no-such-highlight"}),
            "invalid_request",
        ),
    ] {
        let r = b
            .post(&format!("/api/v1/items/{item}/clippings"), body.clone())
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}: {:?}", r.json);
        assert_eq!(r.error_code(), code, "{body}: {:?}", r.json);
    }
}

#[tokio::test]
async fn a_highlight_is_copied_once_and_outlives_it() {
    let b = books().await;
    let highlight = b
        .created(
            &format!("/api/v1/items/{}/annotations", b.epub),
            json!({"kind": "highlight", "locator": locator("the rage")}),
        )
        .await;
    let hid = highlight["id"].as_str().unwrap();
    // Highlights are only highlights: none is a clipping by itself.
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 0);

    let body = json!({"id": "clip-from-highlight", "kind": "quote", "source_highlight_id": hid});
    let first = b.clip(b.epub, body.clone()).await;
    assert_eq!(first["quote"], "the rage");
    assert_eq!(first["source_highlight_id"], hid);
    let again = b
        .post(
            &format!("/api/v1/items/{}/clippings", b.epub),
            json!({"kind": "quote", "source_highlight_id": hid}),
        )
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.json["id"], first["id"]);

    let r = b
        .send(Req::delete(&format!("/api/v1/annotations/{hid}")))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    // A retry of the same create still answers.
    let retry = b
        .post(&format!("/api/v1/items/{}/clippings", b.epub), body)
        .await;
    assert_eq!(retry.status, StatusCode::OK, "{:?}", retry.json);
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 1);
}

#[tokio::test]
async fn clippings_are_private_and_can_be_changed_and_deleted() {
    let b = books().await;
    let moment = b
        .clip(b.audio, json!({"kind": "moment", "position_s": 10}))
        .await;
    let id = moment["id"].as_str().unwrap().to_owned();
    let uri = format!("/api/v1/clippings/{id}");

    let other = b.other_user().await;
    for req in [
        Req::get(&uri),
        Req::patch(&uri).json(json!({"note": "mine now"})),
        Req::delete(&uri),
    ] {
        let r = b.lib.app.send(req.bearer(&other)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{:?}", r.json);
    }
    let r = b
        .lib
        .app
        .send(Req::get("/api/v1/me/clippings").bearer(&other))
        .await;
    assert_eq!(r.json["total"], 0);
    // Not even an admin, and the id cannot be taken over.
    let r = b.lib.app.send(Req::get(&uri).bearer(&b.lib.admin)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = b
        .lib
        .app
        .send(
            Req::post(&format!("/api/v1/items/{}/clippings", b.audio))
                .bearer(&other)
                .json(json!({"id": id, "kind": "moment", "position_s": 1})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{:?}", r.json);

    let r = b
        .send(Req::patch(&uri).json(json!({"note": "ótimo", "span_s": 45, "position_s": 8})))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["note"], "ótimo");
    assert_eq!(r.json["span_s"], 45.0);
    assert_eq!(r.json["position_s"], 8.0);
    assert_eq!(b.get("/api/v1/me/clippings?q=OTIMO").await["total"], 1);
    let r = b
        .send(Req::patch(&uri).json(json!({"rect": {"x": 0, "y": 0, "w": 1, "h": 1}})))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = b.send(Req::patch(&uri).json(json!({"note": null}))).await;
    assert_eq!(r.json["note"], Value::Null);
    assert_eq!(b.get("/api/v1/me/clippings?q=otimo").await["total"], 0);

    let since = b.get("/api/v1/me/changes").await;
    assert_eq!(since["clippings"][0]["id"], id.as_str());
    assert_eq!(since["clippings"][0]["deleted"], false);
    let r = b.send(Req::delete(&uri)).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = b.send(Req::get(&uri)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = b.send(Req::delete(&uri)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(
        b.get("/api/v1/me/changes").await["clippings"][0]["deleted"],
        true
    );
    // An offline device that sends the same create again brings it back.
    let back = b
        .clip(
            b.audio,
            json!({"id": id, "kind": "moment", "position_s": 12}),
        )
        .await;
    assert_eq!(back["position_s"], 12.0);
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 1);
}

#[tokio::test]
async fn clippings_are_filtered_searched_and_paged_newest_first() {
    let b = books().await;
    let other_work = b.lib.work("Circe", "Madeline Miller").await;
    let (other_epub, _) = b
        .lib
        .item(other_work, ItemKind::Epub, "c.epub", &[("c.epub", 1)])
        .await;
    for (i, (item, mut body)) in [
        (b.epub, quote("A canção")),
        (b.comic, json!({"kind": "page", "page_index": 1})),
        (other_epub, quote("the witch")),
    ]
    .into_iter()
    .enumerate()
    {
        body["id"] = json!(format!("clipping-{i}"));
        b.clip(item, body).await;
        sqlx::query("UPDATE clippings SET created_at = ? WHERE id = ?")
            .bind(1000 + i as i64)
            .bind(format!("clipping-{i}"))
            .execute(b.lib.app.db().pool())
            .await
            .unwrap();
    }
    let all = b.get("/api/v1/me/clippings").await;
    assert_eq!(all["total"], 3);
    assert_eq!(
        ids(&all["items"]),
        ["clipping-2", "clipping-1", "clipping-0"]
    );
    assert_eq!(all["items"][0]["work"]["title"], "Circe");

    let page = b.get("/api/v1/me/clippings?limit=1&offset=1").await;
    assert_eq!(page["total"], 3);
    assert_eq!(ids(&page["items"]), ["clipping-1"]);
    let quotes = b.get("/api/v1/me/clippings?kind=quote").await;
    assert_eq!(ids(&quotes["items"]), ["clipping-2", "clipping-0"]);
    let found = b.get("/api/v1/me/clippings?q=CANCAO").await;
    assert_eq!(ids(&found["items"]), ["clipping-0"]);
    assert_eq!(b.get("/api/v1/me/clippings?q=%3F%3F").await["total"], 0);

    let of_work = b.get(&format!("/api/v1/works/{}/clippings", b.work)).await;
    assert_eq!(ids(&of_work["items"]), ["clipping-1", "clipping-0"]);
    let same = b
        .get(&format!("/api/v1/me/clippings?work_id={other_work}"))
        .await;
    assert_eq!(ids(&same["items"]), ["clipping-2"]);
}

#[tokio::test]
async fn losing_access_hides_clippings_until_it_returns() {
    let b = books().await;
    let clip = b.clip(b.epub, quote("kept")).await;
    let id = clip["id"].as_str().unwrap();
    b.read(
        b.work,
        json!({"status": "finished", "finished_on": "2025-01-02"}),
    )
    .await;
    let user_id = b.lib.app.db();
    let user_id = db::users::find_by_username(user_id, "reader")
        .await
        .unwrap()
        .unwrap()
        .id;
    let restrict = |access: &'static str| {
        Req::patch(&format!("/api/v1/users/{user_id}"))
            .bearer(&b.lib.admin)
            .json(json!({"library_access": access, "library_ids": []}))
    };
    let r = b.lib.app.send(restrict("some")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let r = b.send(Req::get(&format!("/api/v1/clippings/{id}"))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 0);
    assert_eq!(b.get("/api/v1/me/journal").await["total"], 0);

    let r = b.lib.app.send(restrict("all")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 1);
}

/// The files are gone for more than 30 days and the purge runs, as the server does it.
async fn purge(b: &Books, items: &[i64]) -> db::items::Purged {
    for &item in items {
        assert!(
            db::items::mark_item_missing(b.lib.app.db(), item, 1_000)
                .await
                .unwrap()
        );
    }
    db::items::purge_missing(b.lib.app.db(), 2_000)
        .await
        .unwrap()
}

impl Books {
    async fn status(&self, token: &str, uri: &str) -> StatusCode {
        self.lib.app.send(Req::get(uri).bearer(token)).await.status
    }
}

#[tokio::test]
async fn the_purge_keeps_what_the_journal_keeps() {
    let b = books().await;
    let read = b
        .read(
            b.work,
            json!({"status": "finished", "finished_on": "2025-01-02"}),
        )
        .await;
    b.review(b.work, 8, "kept review").await;
    let clip = b.clip(b.epub, quote("still here")).await;
    let id = clip["id"].as_str().unwrap();
    db::covers::store_cover(
        b.lib.app.db(),
        b.lib.app.config.path(),
        b.work,
        &cover(),
        "image/png",
        "test",
        None,
    )
    .await
    .unwrap();
    // A book nobody keeps anything on goes entirely.
    let unused = b.lib.work("Unread", "Nobody").await;
    let (unused_item, _) = b
        .lib
        .item(unused, ItemKind::Epub, "u.epub", &[("u.epub", 1)])
        .await;
    let other = b.other_user().await;
    sqlx::query("UPDATE clippings SET updated_at = 1")
        .execute(b.lib.app.db().pool())
        .await
        .unwrap();

    // One file first: the clipping loses its place, and sync clients hear of it.
    let purged = purge(&b, &[b.epub]).await;
    assert_eq!((purged.items, purged.works), (1, 0));
    let changes = b.get("/api/v1/me/changes?since=100").await;
    assert_eq!(changes["clippings"][0]["id"], id);
    assert_eq!(changes["clippings"][0]["item_id"], Value::Null);
    assert_eq!(changes["clippings"][0]["deleted"], false);

    let purged = purge(&b, &[b.comic, b.audio, unused_item]).await;
    assert_eq!((purged.items, purged.works), (3, 1));

    // Not in any catalogue, the admin's neither.
    for token in [&b.lib.user, &b.lib.admin, &other] {
        let list = b
            .lib
            .app
            .send(Req::get("/api/v1/works?include_hidden=true").bearer(token))
            .await;
        assert_eq!(list.json["total"], 0, "{:?}", list.json);
        let uri = format!("/api/v1/works/{}", b.work);
        assert_eq!(b.status(token, &uri).await, StatusCode::NOT_FOUND);
    }

    // The owner still has all of it, with title, authors and cover.
    let j = b.get("/api/v1/me/journal").await;
    assert_eq!(read_ids(&j["items"]), [read]);
    let entry = &j["items"][0];
    assert_eq!(entry["work"]["title"], "A Canção de Aquiles");
    assert_eq!(entry["work"]["gone"], true);
    assert_eq!(entry["work"]["authors"][0]["name"], "Madeline Miller");
    assert_eq!(entry["review"]["body"], "kept review");
    assert_eq!(entry["clippings"], 1);
    let cover_url = entry["work"]["cover_url"].as_str().unwrap().to_owned();
    assert_eq!(b.status(&b.lib.user, &cover_url).await, StatusCode::OK);
    for uri in [
        format!("/api/v1/clippings/{id}"),
        format!("/api/v1/works/{}/clippings", b.work),
        format!("/api/v1/works/{}/review", b.work),
        format!("/api/v1/works/{}/reads", b.work),
    ] {
        assert_eq!(b.status(&b.lib.user, &uri).await, StatusCode::OK, "{uri}");
        assert_eq!(b.status(&other, &uri).await, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(
            b.status(&b.lib.admin, &uri).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(b.status(&other, &cover_url).await, StatusCode::NOT_FOUND);
    assert_eq!(b.get("/api/v1/me/reads").await["total"], 1);
    let year = b.get("/api/v1/me/journal/summary?year=2025").await;
    assert_eq!(year["books_finished"], 1);
    assert_eq!(year["rating_count"], 1);
    let export = b.send(Req::get("/api/v1/me/journal/export.md")).await;
    let text = String::from_utf8_lossy(&export.body).into_owned();
    assert!(
        text.contains("kept review") && text.contains("still here"),
        "{text}"
    );

    // A full sync sends the read, the review and the clipping as they are: no false deletions.
    let changes = b.get("/api/v1/me/changes").await;
    for feed in ["reads", "reviews", "clippings"] {
        assert_eq!(changes[feed].as_array().unwrap().len(), 1, "{feed}");
        assert_eq!(changes[feed][0]["deleted"], false, "{feed}");
    }

    // The owner can still edit it, and a deletion reaches the other devices.
    b.review(b.work, 9, "on second thoughts").await;
    let r = b.send(Req::delete(&format!("/api/v1/reads/{read}"))).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    let r = b
        .send(Req::delete(&format!("/api/v1/clippings/{id}")))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let changes = b.get("/api/v1/me/changes").await;
    assert_eq!(changes["reads"][0]["deleted"], true);
    assert_eq!(changes["clippings"][0]["deleted"], true);
    // The review is left, without a read.
    let j = b.get("/api/v1/me/journal").await;
    assert_eq!(j["reviews_without_read"][0]["work"]["id"], b.work);

    // A file for it again (an ISBN match, a merge): an ordinary book once more.
    b.lib
        .item(b.work, ItemKind::Epub, "back.epub", &[("back.epub", 1)])
        .await;
    assert_eq!(b.get("/api/v1/works").await["total"], 1);
    assert_eq!(
        b.status(&other, &format!("/api/v1/works/{}", b.work)).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_purge_never_widens_what_a_restricted_user_sees() {
    let b = books().await;
    // A second library, with the audiobook of the same book.
    let elsewhere = tempfile::tempdir().unwrap();
    let second = db::libraries::create(
        b.lib.app.db(),
        "Elsewhere",
        elsewhere.path().to_str().unwrap(),
        None,
    )
    .await
    .unwrap()
    .id;
    let audio = db::items::insert(
        b.lib.app.db(),
        &db::items::NewItem {
            library_id: second,
            work_id: b.work,
            kind: ItemKind::Audio,
            root_path: "b".into(),
            duration_s: None,
            pages: None,
            files: vec![db::items::NewItemFile {
                path: "b/1.mp3".into(),
                fingerprint: "fp-b".into(),
                size: 1,
                track_no: Some(1),
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap();
    let moment = b
        .clip(audio, json!({"kind": "moment", "position_s": 5}))
        .await;
    let id = moment["id"].as_str().unwrap();
    let user_id = db::users::find_by_username(b.lib.app.db(), "reader")
        .await
        .unwrap()
        .unwrap()
        .id;
    let allow = |libraries: Vec<i64>| {
        Req::patch(&format!("/api/v1/users/{user_id}"))
            .bearer(&b.lib.admin)
            .json(json!({"library_access": "some", "library_ids": libraries}))
    };
    let r = b.lib.app.send(allow(vec![b.lib.library_id])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    b.read(
        b.work,
        json!({"status": "finished", "finished_on": "2025-01-02"}),
    )
    .await;
    let uri = format!("/api/v1/clippings/{id}");
    assert_eq!(b.status(&b.lib.user, &uri).await, StatusCode::NOT_FOUND);

    // Its file is purged; the book is still there through the other library.
    purge(&b, &[audio]).await;
    assert_eq!(b.status(&b.lib.user, &uri).await, StatusCode::NOT_FOUND);
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 0);

    // The whole book is gone: it was never in a library this user may use for that clipping.
    purge(&b, &[b.epub, b.comic, b.audio]).await;
    assert_eq!(b.status(&b.lib.user, &uri).await, StatusCode::NOT_FOUND);
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 0);
    let changes = b.get("/api/v1/me/changes").await;
    assert_eq!(changes["clippings"], json!([]));

    // Allowed only the other library: the book's last files were not in it, it stays away.
    let r = b.lib.app.send(allow(vec![second])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(b.get("/api/v1/me/journal").await["total"], 0);
    assert_eq!(b.status(&b.lib.user, &uri).await, StatusCode::NOT_FOUND);
    // Only the last files' library: the read, but not the clipping made in the other one.
    let r = b.lib.app.send(allow(vec![b.lib.library_id])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(b.get("/api/v1/me/journal").await["total"], 1);
    assert_eq!(b.status(&b.lib.user, &uri).await, StatusCode::NOT_FOUND);
    // Both: everything.
    let r = b.lib.app.send(allow(vec![b.lib.library_id, second])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(b.status(&b.lib.user, &uri).await, StatusCode::OK);
}

#[tokio::test]
async fn a_new_library_with_an_old_id_shows_nothing_of_the_old_one() {
    let b = books().await;
    // A clipping whose file is purged while the book lives on in another library...
    let elsewhere = tempfile::tempdir().unwrap();
    let kept = db::libraries::create(
        b.lib.app.db(),
        "Kept",
        elsewhere.path().to_str().unwrap(),
        None,
    )
    .await
    .unwrap()
    .id;
    let other = b.lib.work("Circe", "Madeline Miller").await;
    b.lib
        .item(other, ItemKind::Epub, "c.epub", &[("c.epub", 1)])
        .await;
    // ... and a whole book that goes, both in a library that is then deleted.
    let clip = b.clip(b.epub, quote("old words")).await;
    let id = clip["id"].as_str().unwrap();
    b.read(
        b.work,
        json!({"status": "finished", "finished_on": "2025-01-02"}),
    )
    .await;
    b.review(other, 8, "old review").await;
    let other_item = db::items::for_work(b.lib.app.db(), other).await.unwrap()[0].id;
    purge(&b, &[b.epub, b.comic, b.audio, other_item]).await;

    let r = b
        .lib
        .app
        .send(Req::delete(&format!("/api/v1/libraries/{}", b.lib.library_id)).bearer(&b.lib.admin))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    // `kept` has the higher id, so take it away too: the next library gets the old id again.
    let r = b
        .lib
        .app
        .send(Req::delete(&format!("/api/v1/libraries/{kept}")).bearer(&b.lib.admin))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    let again = tempfile::tempdir().unwrap();
    let new = db::libraries::create(b.lib.app.db(), "New", again.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    assert_eq!(new, b.lib.library_id, "the id is given out again");

    // Everything is still the reader's while nothing restricts them.
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 1);
    assert_eq!(b.get("/api/v1/me/journal").await["total"], 1);

    let user_id = db::users::find_by_username(b.lib.app.db(), "reader")
        .await
        .unwrap()
        .unwrap()
        .id;
    let r = b
        .lib
        .app
        .send(
            Req::patch(&format!("/api/v1/users/{user_id}"))
                .bearer(&b.lib.admin)
                .json(json!({"library_access": "some", "library_ids": [new]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(b.get("/api/v1/me/clippings").await["total"], 0);
    let j = b.get("/api/v1/me/journal").await;
    assert_eq!(j["total"], 0);
    assert_eq!(j["reviews_without_read"], json!([]));
    for uri in [
        format!("/api/v1/clippings/{id}"),
        format!("/api/v1/works/{}/review", b.work),
        format!("/api/v1/works/{other}/review"),
    ] {
        assert_eq!(
            b.status(&b.lib.user, &uri).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn a_read_known_to_the_month_can_be_given_its_days() {
    let b = books().await;
    let made = b
        .created(
            &format!("/api/v1/works/{}/journal-review", b.work),
            json!({"rating_half_stars": 6, "year": 2024, "month": 3}),
        )
        .await;
    let read = made["read"]["id"].as_i64().unwrap();
    let patch = |body: Value| b.send(Req::patch(&format!("/api/v1/reads/{read}")).json(body));

    // A start within the month: it stays a month read.
    let r = patch(json!({"started_on": "2024-03-10"})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["date_precision"], "month");
    assert_eq!(r.json["finished_on"], "2024-03-01");
    let r = patch(json!({"started_on": "2024-04-01"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // "It really was the first of March."
    let r =
        patch(json!({"started_on": null, "finished_on": "2024-03-01", "date_precision": "day"}))
            .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["date_precision"], "day");
    // Back to the month only, of another date.
    let r = patch(json!({"finished_on": "2023-11-20", "date_precision": "month"})).await;
    assert_eq!(r.json["finished_on"], "2023-11-01", "{:?}", r.json);
    // "I don't remember after all", and then a date again.
    let r = patch(json!({"date_precision": "unknown"})).await;
    assert_eq!(r.json["finished_on"], Value::Null, "{:?}", r.json);
    for body in [
        json!({"date_precision": "day"}),
        json!({"date_precision": "month"}),
        json!({"date_precision": "unknown", "finished_on": "2024-01-01"}),
        json!({"status": "reading", "date_precision": "month"}),
    ] {
        let r = patch(body.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}: {:?}", r.json);
    }
    let r = patch(json!({"finished_on": "2024-05-05", "date_precision": "month"})).await;
    assert_eq!(r.json["finished_on"], "2024-05-01", "{:?}", r.json);
}

#[tokio::test]
async fn the_timeline_has_every_read_and_one_review_per_book() {
    let b = books().await;
    let other = b.lib.work("Circe", "Madeline Miller").await;
    b.lib
        .item(other, ItemKind::Epub, "c.epub", &[("c.epub", 1)])
        .await;
    let first = b
        .read(
            b.work,
            json!({"status": "finished", "finished_on": "2024-03-01"}),
        )
        .await;
    let middle = b
        .read(
            other,
            json!({"status": "abandoned", "started_on": "2024-06-01", "finished_on": "2024-06-09"}),
        )
        .await;
    let again = b
        .read(
            b.work,
            json!({"status": "finished", "finished_on": "2025-02-10"}),
        )
        .await;
    b.review(b.work, 9, "Devastating and beautiful").await;
    b.clip(b.epub, quote("grief")).await;

    let j = b.get("/api/v1/me/journal").await;
    assert_eq!(j["total"], 3);
    assert_eq!(read_ids(&j["items"]), [again, middle, first]);
    assert_eq!(j["items"][0]["review"]["rating_half_stars"], 9);
    assert_eq!(j["items"][0]["clippings"], 1);
    assert_eq!(j["items"][0]["date"], "2025-02-10");
    assert_eq!(j["items"][2]["review"], Value::Null);
    assert_eq!(j["items"][2]["has_review"], true);
    assert_eq!(j["items"][1]["has_review"], false);
    assert_eq!(j["years"], json!([2025, 2024]));
    assert_eq!(j["reviews_without_read"], json!([]));

    let of = |uri: &'static str| async {
        let v = b.get(uri).await;
        read_ids(&v["items"])
    };
    assert_eq!(of("/api/v1/me/journal?year=2024").await, [middle, first]);
    assert_eq!(of("/api/v1/me/journal?status=abandoned").await, [middle]);
    assert_eq!(of("/api/v1/me/journal?has_review=true").await, [again]);
    assert_eq!(of("/api/v1/me/journal?q=aquiles").await, [again, first]);
    assert_eq!(of("/api/v1/me/journal?q=devastating").await, [again]);
    assert_eq!(of("/api/v1/me/journal?q=GRIEF").await, [again]);
    assert_eq!(
        of("/api/v1/me/journal?q=miller").await,
        [again, middle, first]
    );
    assert_eq!(of("/api/v1/me/journal?q=nothing").await, Vec::<i64>::new());

    // Paging, and a link to an entry lands on its page.
    let second = b.get("/api/v1/me/journal?limit=2&offset=2").await;
    assert_eq!(read_ids(&second["items"]), [first]);
    let linked = b
        .get(&format!("/api/v1/me/journal?limit=2&read={first}"))
        .await;
    assert_eq!(linked["offset"], 2);
    assert_eq!(read_ids(&linked["items"]), [first]);
    let r = b.send(Req::get("/api/v1/me/journal?read=99999")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = b.send(Req::get("/api/v1/me/journal?status=want")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Somebody else's Journal is empty, and the read is not theirs to link to.
    let token = b.other_user().await;
    let r = b
        .lib
        .app
        .send(Req::get("/api/v1/me/journal").bearer(&token))
        .await;
    assert_eq!(r.json["total"], 0);
    let r = b
        .lib
        .app
        .send(Req::get(&format!("/api/v1/me/journal?read={first}")).bearer(&token))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn reading_now_shows_the_position_and_carries_a_review_without_a_finished_read() {
    let b = books().await;
    let read = b.read(b.work, json!({"status": "reading"})).await;
    b.review(b.work, 7, "so far so good").await;
    let r = b
        .send(
            Req::put(&format!("/api/v1/items/{}/progress", b.epub)).json(json!({
                "locator": {"href": "c1"}, "percent": 37.5, "updated_at": 1_700_000_000
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    let j = b.get("/api/v1/me/journal").await;
    assert_eq!(j["total"], 0);
    assert_eq!(read_ids(&j["reading_now"]), [read]);
    let now = &j["reading_now"][0];
    assert_eq!(now["progress"]["percent"], 37.5);
    assert_eq!(now["progress"]["item_id"], b.epub);
    assert_eq!(now["review"]["body"], "so far so good");
    assert_eq!(j["reviews_without_read"], json!([]));
}

#[tokio::test]
async fn a_book_read_before_gets_a_read_with_its_review() {
    let b = books().await;
    let older = b.lib.work("Circe", "Madeline Miller").await;
    b.lib
        .item(older, ItemKind::Epub, "c.epub", &[("c.epub", 1)])
        .await;
    let recent = b
        .read(
            b.work,
            json!({"status": "finished", "finished_on": "2025-05-05"}),
        )
        .await;
    let uri = format!("/api/v1/works/{older}/journal-review");

    // A rating given from the book page has no read: it is listed apart.
    b.review(older, 8, "").await;
    let j = b.get("/api/v1/me/journal").await;
    assert_eq!(j["reviews_without_read"][0]["work"]["id"], older);
    let j = b.get("/api/v1/me/journal?year=2025").await;
    assert_eq!(j["reviews_without_read"], json!([]));

    for body in [
        json!({"body": "x", "month": 3}),
        json!({"body": "x", "year": 2019}),
        json!({"body": "x", "year": 2019, "month": 13}),
        json!({"body": "x", "year": 2999, "month": 1}),
        json!({}),
    ] {
        let r = b.post(&uri, body.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}: {:?}", r.json);
    }

    let made = b
        .created(&uri, json!({"rating_half_stars": 10, "body": "loved it"}))
        .await;
    assert_eq!(made["read"]["status"], "finished");
    assert_eq!(made["read"]["date_precision"], "unknown");
    assert_eq!(made["read"]["finished_on"], Value::Null);
    assert_eq!(made["review"]["body"], "loved it");
    let unknown = made["read"]["id"].as_i64().unwrap();
    let r = b.post(&uri, json!({"body": "again"})).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.error_code(), "read_exists");

    // "Earlier" is at the bottom, in no year, and counts in no year's statistics.
    let j = b.get("/api/v1/me/journal").await;
    assert_eq!(read_ids(&j["items"]), [recent, unknown]);
    assert_eq!(j["items"][1]["date"], Value::Null);
    assert_eq!(j["items"][1]["review"]["body"], "loved it");
    assert_eq!(j["years"], json!([2025]));
    assert_eq!(j["reviews_without_read"], json!([]));
    let year = b.get("/api/v1/me/journal/summary?year=2025").await;
    assert_eq!(year["books_finished"], 1);

    // Changing something else keeps it undated; a date makes it an ordinary read.
    let patch = |body: Value| Req::patch(&format!("/api/v1/reads/{unknown}")).json(body);
    let r = b.send(patch(json!({"format_hint": "ebook"}))).await;
    assert_eq!(r.json["date_precision"], "unknown", "{:?}", r.json);
    let r = b.send(patch(json!({"started_on": "2019-01-01"}))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = b.send(patch(json!({"finished_on": "2019-07-04"}))).await;
    assert_eq!(r.json["date_precision"], "day", "{:?}", r.json);

    // With a month.
    let third = b.lib.work("Galatea", "Madeline Miller").await;
    b.lib
        .item(third, ItemKind::Epub, "g.epub", &[("g.epub", 1)])
        .await;
    let made = b
        .created(
            &format!("/api/v1/works/{third}/journal-review"),
            json!({"rating_half_stars": 6, "year": 2019, "month": 3}),
        )
        .await;
    assert_eq!(made["read"]["date_precision"], "month");
    assert_eq!(made["read"]["finished_on"], "2019-03-01");
    let month = b.get("/api/v1/me/journal?year=2019&q=galatea").await;
    assert_eq!(month["total"], 1);
}

#[tokio::test]
async fn the_reading_goal_is_per_user_and_year() {
    let b = books().await;
    let uri = "/api/v1/me/reading-goals/2025";
    assert_eq!(b.get(uri).await, json!({"year": 2025, "books": null}));
    let r = b.send(Req::put(uri).json(json!({"books": 24}))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(b.get(uri).await["books"], 24);
    let summary = b.get("/api/v1/me/journal/summary?year=2025").await;
    assert_eq!(summary["goal"], 24);
    assert_eq!(
        b.get("/api/v1/me/journal/summary?year=2024").await["goal"],
        Value::Null
    );
    let token = b.other_user().await;
    let r = b.lib.app.send(Req::get(uri).bearer(&token)).await;
    assert_eq!(r.json["books"], Value::Null);
    for books in [0, -1, 10_001] {
        let r = b.send(Req::put(uri).json(json!({"books": books}))).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{books}");
    }
    let r = b.send(Req::put(uri).json(json!({"books": null}))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(b.get(uri).await["books"], Value::Null);
}

#[tokio::test]
async fn the_journal_exports_as_markdown() {
    let b = books().await;
    let empty = b.send(Req::get("/api/v1/me/journal/export.md")).await;
    assert!(String::from_utf8_lossy(&empty.body).contains("Nothing here yet."));

    b.read(
        b.work,
        json!({"status": "finished", "started_on": "2025-01-01", "finished_on": "2025-01-20"}),
    )
    .await;
    b.review(b.work, 7, "# not a heading").await;
    let mut q = quote("*sing*");
    q["note"] = json!("opening line");
    b.clip(b.epub, q).await;
    b.clip(b.audio, json!({"kind": "moment", "position_s": 3723}))
        .await;
    b.clip(b.comic, json!({"kind": "page", "page_index": 3}))
        .await;
    b.clip(
        b.comic,
        json!({"kind": "region", "page_index": 4, "rect": {"x": 0, "y": 0, "w": 1, "h": 0.5}}),
    )
    .await;

    let r = b.send(Req::get("/api/v1/me/journal/export.md")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.header("content-type").starts_with("text/markdown"));
    assert!(r.header("content-disposition").contains("Journal.md"));
    let text = String::from_utf8_lossy(&r.body).into_owned();
    for part in [
        "# Journal",
        "## A Canção de Aquiles",
        "Madeline Miller",
        "- Finished 2025-01-20 (started 2025-01-01)",
        "★ 3.5 / 5",
        "\\# not a heading",
        "> \\*sing\\*",
        "opening line",
        "**1:02:03** (30 s)",
        "**Page 4**",
        "**Page 5, region**",
    ] {
        assert!(text.contains(part), "{part:?} in\n{text}");
    }
    let other_year = b
        .send(Req::get("/api/v1/me/journal/export.md?year=2024"))
        .await;
    assert!(!String::from_utf8_lossy(&other_year.body).contains("Aquiles"));

    // Read again the next year: the review moves to that entry, the export of 2025 keeps it.
    b.read(
        b.work,
        json!({"status": "finished", "finished_on": "2026-02-02"}),
    )
    .await;
    let first_year = b
        .send(Req::get("/api/v1/me/journal/export.md?year=2025"))
        .await;
    let text = String::from_utf8_lossy(&first_year.body).into_owned();
    assert!(
        text.contains("★ 3.5 / 5") && !text.contains("2026-02-02"),
        "{text}"
    );
}

/// A series of three comic volumes (numbers 1, 2 and 10), added out of order; volume 1 is
/// rated for adults.
struct Saga {
    b: Books,
    series: i64,
    /// `(work, item)` by volume: 1, 2, 10.
    volumes: [(i64, i64); 3],
}

async fn saga() -> Saga {
    let b = books().await;
    let series = db::works::series_get_or_create(b.lib.app.db(), "Berserk")
        .await
        .unwrap();
    let mut volumes = [(0, 0); 3];
    for (slot, number) in [(2, 10.0), (0, 1.0), (1, 2.0)] {
        let work = b.lib.work(&format!("Berserk {number}"), "Miura").await;
        let file = format!("{number}.cbz");
        let (item, _) = b
            .lib
            .item(work, ItemKind::Comic, &file, &[(&file, 1)])
            .await;
        sqlx::query(
            "UPDATE works SET series_id = ?, volume_number = ?, age_rating = ? WHERE id = ?",
        )
        .bind(series)
        .bind(number)
        .bind(if number == 1.0 {
            "Mature 17+"
        } else {
            "Everyone"
        })
        .bind(work)
        .execute(b.lib.app.db().pool())
        .await
        .unwrap();
        volumes[slot] = (work, item);
    }
    // Made in the reverse of reading order, and page 5 before page 1.
    for (volume, page, id) in [
        (2, 0, "vol10-p0"),
        (1, 5, "vol02-p5"),
        (1, 1, "vol02-p1"),
        (0, 3, "vol01-p3"),
    ] {
        b.clip(
            volumes[volume].1,
            json!({"kind": "page", "page_index": page, "id": id, "note": format!("note {id}")}),
        )
        .await;
    }
    Saga { b, series, volumes }
}

#[tokio::test]
async fn a_series_lists_its_volumes_in_reading_order_and_each_in_book_order() {
    let Saga { b, series, volumes } = saga().await;
    let uri = format!("/api/v1/series/{series}/clippings");
    let all = b.get(&uri).await;
    assert_eq!(all["total"], 4);
    assert_eq!(
        ids(&all["items"]),
        ["vol01-p3", "vol02-p1", "vol02-p5", "vol10-p0"]
    );
    assert_eq!(all["items"][0]["work"]["id"], volumes[0].0);
    assert_eq!(all["items"][3]["work"]["title"], "Berserk 10");

    let page = b.get(&format!("{uri}?limit=2&offset=2")).await;
    assert_eq!(ids(&page["items"]), ["vol02-p5", "vol10-p0"]);
    let around = b.get(&format!("{uri}?limit=2&clipping=vol02-p5")).await;
    assert_eq!(around["offset"], 2);
    assert_eq!(ids(&around["items"]), ["vol02-p5", "vol10-p0"]);
    let found = b.get(&format!("{uri}?q=VOL02")).await;
    assert_eq!(ids(&found["items"]), ["vol02-p1", "vol02-p5"]);
    assert_eq!(b.get(&format!("{uri}?kind=quote")).await["total"], 0);
    assert_eq!(b.get(&format!("{uri}?kind=page")).await["total"], 4);

    // A hidden volume stays in your own lists.
    let r = b
        .post("/api/v1/me/hidden", json!({"work_ids": [volumes[1].0]}))
        .await;
    assert!(r.status.is_success(), "{:?}", r.json);
    assert_eq!(b.get(&uri).await["total"], 4);
    // Another user has none of them.
    let other = b.other_user().await;
    let theirs = b.lib.app.send(Req::get(&uri).bearer(&other)).await;
    assert_eq!(theirs.json["total"], 0);
    assert_eq!(
        b.status(&other, "/api/v1/series/999999/clippings").await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_series_shows_only_the_volumes_you_may_see_and_keeps_gone_ones() {
    let Saga { b, series, volumes } = saga().await;
    let uri = format!("/api/v1/series/{series}/clippings");
    let user_id = db::users::find_by_username(b.lib.app.db(), "reader")
        .await
        .unwrap()
        .unwrap()
        .id;
    let r = b
        .lib
        .app
        .send(
            Req::patch(&format!("/api/v1/users/{user_id}"))
                .bearer(&b.lib.admin)
                .json(json!({"max_age_rating": "Teen"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        ids(&b.get(&uri).await["items"]),
        ["vol02-p1", "vol02-p5", "vol10-p0"]
    );

    // The files of volume 2, then of every volume, are purged: the clippings stay.
    purge(&b, &[volumes[1].1]).await;
    let kept = b.get(&uri).await;
    assert_eq!(ids(&kept["items"]), ["vol02-p1", "vol02-p5", "vol10-p0"]);
    assert_eq!(kept["items"][0]["work"]["gone"], true);
    purge(&b, &[volumes[2].1]).await;
    assert_eq!(b.get(&uri).await["total"], 3);
}

#[tokio::test]
async fn the_journal_search_finds_the_note_of_every_kind_and_names_it() {
    let b = books().await;
    let mut page = json!({"kind": "page", "page_index": 1});
    let mut region =
        json!({"kind": "region", "page_index": 2, "rect": {"x": 0, "y": 0, "w": 0.5, "h": 0.5}});
    let mut moment = json!({"kind": "moment", "position_s": 10});
    let mut words = quote("Sing, goddess");
    words["note"] = json!("Ágata");
    page["note"] = json!("Berílio");
    region["note"] = json!("Citrino");
    moment["note"] = json!("Diamante");
    let ids = [
        (b.clip(b.epub, words).await, ["agata", "goddess"]),
        (b.clip(b.comic, page).await, ["berilio", "BER%C3%8DLIO"]),
        (b.clip(b.comic, region).await, ["citrino", "citrino"]),
        (b.clip(b.audio, moment).await, ["diamante", "diamante"]),
    ];
    for (clip, searches) in ids {
        for q in searches {
            let found = b
                .get(&format!("/api/v1/me/journal?include_clipped=true&q={q}"))
                .await;
            assert_eq!(found["total"], 1, "{q}: {found}");
            assert_eq!(
                found["clipped"][0]["matched_clipping"]["id"], clip["id"],
                "{q}"
            );
        }
    }
}

#[tokio::test]
async fn the_journal_says_the_series_and_formats_of_a_book_also_when_gone() {
    let Saga { b, series, volumes } = saga().await;
    let (work, item) = volumes[1];
    b.read(
        work,
        json!({"status": "finished", "finished_on": "2025-01-02"}),
    )
    .await;
    let expected = json!({"id": series, "name": "Berserk", "index": null});
    let check = async || {
        let journal = b.get("/api/v1/me/journal?include_clipped=true").await;
        let history = b.get("/api/v1/me/reads").await;
        let clippings = b.get(&format!("/api/v1/works/{work}/clippings")).await;
        for found in [
            &journal["items"][0]["work"],
            &history["items"][0]["work"],
            &clippings["items"][0]["work"],
        ] {
            assert_eq!(found["series"], expected, "{found}");
            assert_eq!(found["kinds"], json!(["comic"]), "{found}");
        }
        // A book without a series.
        assert_eq!(journal["total"], 3);
    };
    check().await;
    purge(&b, &[item]).await;
    check().await;
    let other = b.clip(b.epub, quote("plain")).await;
    let found = b
        .get(&format!(
            "/api/v1/clippings/{}",
            other["id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(found["work"]["series"], Value::Null);
    assert_eq!(found["work"]["kinds"], json!(["audio", "comic", "epub"]));
}
