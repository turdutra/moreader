//! The ADR 0020 annotation routes over HTTP: highlights and bookmarks in every kind of item, their
//! limits, the list of everything, the changes feed and the Markdown export. (The comic bookmark
//! routes are tested in `organisation.rs`, access control in `access.rs`.)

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
    audio_file: i64,
}

const TITLE: &str = "Moby *Dick* <b>";

async fn books() -> Books {
    let lib = Library::new().await;
    let work = lib.work(TITLE, "Herman [Melville]").await;
    let (epub, _) = lib
        .item(work, ItemKind::Epub, "m.epub", &[("m.epub", 1)])
        .await;
    let (comic, _) = lib
        .item(work, ItemKind::Comic, "m.cbz", &[("m.cbz", 1)])
        .await;
    sqlx::query("UPDATE items SET pages = 10 WHERE id = ?")
        .bind(comic)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let (audio, files) = lib
        .item(work, ItemKind::Audio, "a", &[("a/1.mp3", 1)])
        .await;
    Books {
        lib,
        work,
        epub,
        comic,
        audio,
        audio_file: files[0],
    }
}

fn highlight(text: &str, at: f64) -> Value {
    json!({"kind": "highlight", "locator": {
        "href": "OEBPS/c1.xhtml", "type": "application/xhtml+xml", "title": "Loomings",
        "locations": {"totalProgression": at},
        "text": {"before": "so ", "highlight": text, "after": " and"},
    }})
}

impl Books {
    async fn post(&self, item: i64, body: Value) -> Res {
        self.lib
            .app
            .send(
                Req::post(&format!("/api/v1/items/{item}/annotations"))
                    .bearer(&self.lib.user)
                    .json(body),
            )
            .await
    }

    async fn created(&self, item: i64, body: Value) -> Value {
        let r = self.post(item, body).await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
        r.json
    }

    async fn patch(&self, id: &str, body: Value) -> Res {
        self.lib
            .app
            .send(
                Req::patch(&format!("/api/v1/annotations/{id}"))
                    .bearer(&self.lib.user)
                    .json(body),
            )
            .await
    }

    async fn list(&self, item: i64, query: &str) -> Vec<Value> {
        let r = self
            .lib
            .get(&format!("/api/v1/items/{item}/annotations{query}"))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        r.json.as_array().unwrap().clone()
    }

    async fn export(&self) -> (Res, String) {
        let r = self
            .lib
            .get(&format!(
                "/api/v1/works/{}/annotations/export.md",
                self.work
            ))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        let text = String::from_utf8(r.body.clone()).unwrap();
        (r, text)
    }
}

#[tokio::test]
async fn highlights_and_bookmarks_of_every_kind_of_item() {
    let b = books().await;
    // A highlight is yellow unless said otherwise.
    let h = b.created(b.epub, highlight("Call me Ishmael.", 0.5)).await;
    assert_eq!(h["kind"], "highlight");
    assert_eq!(h["color"], "yellow");
    assert_eq!(h["note"], Value::Null);
    assert_eq!(h["page"], Value::Null);
    assert_eq!(h["locator"]["text"]["highlight"], "Call me Ishmael.");
    let id = h["id"].as_str().unwrap();
    let mark = b
        .created(
            b.epub,
            json!({"kind": "bookmark", "locator": {"href": "c0", "locations": {"totalProgression": 0.1}},
                   "note": "  start  ", "color": "blue"}),
        )
        .await;
    assert_eq!(mark["note"], "start");
    assert_eq!(mark["color"], "blue");

    // Reading order, and by kind.
    let all = b.list(b.epub, "").await;
    assert_eq!(
        all.iter().map(|a| &a["id"]).collect::<Vec<_>>(),
        [&mark["id"], &h["id"]]
    );
    assert_eq!(b.list(b.epub, "?kind=highlight").await.len(), 1);
    assert_eq!(b.list(b.epub, "?kind=bookmark").await[0]["id"], mark["id"]);
    let r = b
        .lib
        .get(&format!("/api/v1/items/{}/annotations?kind=note", b.epub))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // The colour and note can change; a highlight keeps a colour.
    let r = b
        .patch(id, json!({"color": "pink", "note": "famous"}))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        (&r.json["color"], &r.json["note"]),
        (&json!("pink"), &json!("famous"))
    );
    let r = b.patch(id, json!({"note": null})).await;
    assert_eq!(
        (&r.json["color"], &r.json["note"]),
        (&json!("pink"), &Value::Null)
    );
    assert_eq!(
        b.patch(id, json!({"color": null})).await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        b.patch(id, json!({"color": "red"})).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Comics and audiobooks.
    let page = b
        .created(
            b.comic,
            json!({"kind": "bookmark", "locator": {"type": "comic", "page": 4, "pages": 99}}),
        )
        .await;
    assert_eq!(page["page"], 4);
    assert_eq!(page["locator"]["pages"], 10, "the real count");
    // The same page again, here or through the comic route, is the same bookmark.
    let again = b
        .post(
            b.comic,
            json!({"kind": "bookmark", "locator": {"type": "comic", "page": 4, "pages": 10}, "note": "n"}),
        )
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.json["id"], page["id"]);
    let old_route = b
        .lib
        .get(&format!("/api/v1/items/{}/bookmarks", b.comic))
        .await;
    assert_eq!(old_route.json[0]["id"], page["id"]);
    assert_eq!(old_route.json[0]["note"], "n");

    let heard = b
        .created(
            b.audio,
            json!({"kind": "bookmark", "locator":
                {"type": "audio", "position_s": 3723.5, "file_id": b.audio_file}}),
        )
        .await;
    assert_eq!(heard["locator"]["position_s"], 3723.5);
    assert_eq!(heard["color"], Value::Null);

    // Delete: gone from the lists, a tombstone in the changes feed.
    let r = b
        .lib
        .app
        .send(Req::delete(&format!("/api/v1/annotations/{id}")).bearer(&b.lib.user))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(b.list(b.epub, "").await.len(), 1);
    assert_eq!(
        b.patch(id, json!({"note": "x"})).await.status,
        StatusCode::NOT_FOUND
    );
    let feed = b.lib.get("/api/v1/me/changes").await;
    let rows = feed.json["annotations"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    let gone = rows.iter().find(|a| a["id"] == id).unwrap();
    assert_eq!(
        (&gone["deleted"], &gone["kind"]),
        (&json!(true), &json!("highlight"))
    );
    assert_eq!(rows.iter().filter(|a| a["deleted"] == false).count(), 3);

    // Everything of mine, newest first, with the title, in pages.
    let r = b.lib.get("/api/v1/me/annotations?limit=2").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!((&r.json["total"], &r.json["limit"]), (&json!(3), &json!(2)));
    let items = r.json["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["work_title"], TITLE);
    assert_eq!(items[0]["work_id"], b.work);
    let rest = b.lib.get("/api/v1/me/annotations?limit=2&offset=2").await;
    assert_eq!(rest.json["items"].as_array().unwrap().len(), 1);
    let kinds: Vec<&str> = items
        .iter()
        .chain(rest.json["items"].as_array().unwrap())
        .map(|a| a["item_kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"comic") && kinds.contains(&"audio") && kinds.contains(&"epub"));
    for bad in ["limit=0", "offset=-1", "limit=x"] {
        let r = b.lib.get(&format!("/api/v1/me/annotations?{bad}")).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // They are private: another user (the admin included) sees and touches nothing.
    let admin = &b.lib.admin;
    let r = b
        .lib
        .app
        .send(Req::get("/api/v1/me/annotations").bearer(admin))
        .await;
    assert_eq!(r.json["total"], 0);
    let mine = mark["id"].as_str().unwrap();
    let r = b
        .lib
        .app
        .send(Req::delete(&format!("/api/v1/annotations/{mine}")).bearer(admin))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // Signed out.
    let r = b.lib.app.send(Req::get("/api/v1/me/annotations")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // A cookie alone cannot write.
    let r = b
        .lib
        .app
        .send(Req::delete(&format!("/api/v1/annotations/{mine}")).cookie(&b.lib.user))
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
}

#[tokio::test]
async fn what_is_refused() {
    let b = books().await;
    let refused = async |item: i64, body: Value, status: StatusCode, code: &str| {
        let r = b.post(item, body.clone()).await;
        assert_eq!(
            (r.status, r.error_code()),
            (status, code),
            "{body} {:?}",
            r.json
        );
    };
    let bad = StatusCode::BAD_REQUEST;
    // Highlights are for ebooks.
    for item in [b.comic, b.audio] {
        refused(item, highlight("x", 0.1), bad, "unsupported_item").await;
    }
    // Locators that do not fit the item.
    let comic = json!({"type": "comic", "page": 1, "pages": 10});
    let audio = json!({"type": "audio", "position_s": 1});
    for (item, locator) in [
        (b.epub, comic.clone()),
        (b.epub, audio.clone()),
        (b.epub, json!({"locations": {}})),
        (b.epub, json!("c1")),
        (b.comic, audio.clone()),
        (b.comic, json!({"type": "comic", "page": 11, "pages": 20})),
        (b.audio, comic),
        (b.audio, json!({"type": "audio"})),
        (b.audio, json!({"type": "audio", "position_s": -1})),
        (
            b.audio,
            json!({"type": "audio", "position_s": 1, "file_id": 999_999}),
        ),
    ] {
        let body = json!({"kind": "bookmark", "locator": locator});
        refused(item, body, bad, "invalid_request").await;
    }
    // A highlight without text.
    for text in [
        json!({}),
        json!({"highlight": "  "}),
        json!({"highlight": 3}),
    ] {
        let body = json!({"kind": "highlight", "locator": {"href": "c", "text": text}});
        refused(b.epub, body, bad, "invalid_request").await;
    }
    // Kinds and colours that do not exist in v1.
    for body in [
        json!({"kind": "note", "locator": {"href": "c"}}),
        json!({"kind": "bookmark", "locator": {"href": "c"}, "color": "red"}),
        json!({"kind": "bookmark"}),
    ] {
        refused(
            b.epub,
            body,
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
        )
        .await;
    }
    // Sizes, at the limit and just past it.
    let text = |n: usize| highlight(&"a".repeat(n), 0.2);
    b.created(b.epub, text(4096)).await;
    refused(b.epub, text(4097), bad, "invalid_request").await;
    let note =
        |n: usize| json!({"kind": "bookmark", "locator": {"href": "c"}, "note": "n".repeat(n)});
    b.created(b.epub, note(10 * 1024)).await;
    refused(b.epub, note(10 * 1024 + 1), bad, "invalid_request").await;
    let big = json!({"kind": "bookmark", "locator": {"href": "c", "x": "y".repeat(16 * 1024)}});
    refused(b.epub, big, bad, "invalid_request").await;
    // Ids.
    let with_id = |id: &str, kind: &str| {
        let mut body = highlight("x", 0.3);
        body["id"] = json!(id);
        body["kind"] = json!(kind);
        body
    };
    refused(
        b.epub,
        with_id("short", "highlight"),
        bad,
        "invalid_request",
    )
    .await;
    let first = b
        .created(b.epub, with_id("0000-aaaa-1111", "highlight"))
        .await;
    let retry = b.post(b.epub, with_id("0000-aaaa-1111", "highlight")).await;
    assert_eq!(retry.status, StatusCode::OK);
    assert_eq!(retry.json["id"], first["id"]);
    refused(
        b.epub,
        with_id("0000-aaaa-1111", "bookmark"),
        StatusCode::CONFLICT,
        "conflict",
    )
    .await;
}

#[tokio::test]
async fn at_most_5000_per_item() {
    let b = books().await;
    let user = db::users::find_by_username(b.lib.app.db(), "reader")
        .await
        .unwrap()
        .unwrap()
        .id;
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 4999)
         INSERT INTO annotations (id, user_id, item_id, kind, locator_json)
         SELECT printf('bulk-%08d', i), ?, ?, 'bookmark', '{\"href\":\"c\"}' FROM n",
    )
    .bind(user)
    .bind(b.epub)
    .execute(b.lib.app.db().pool())
    .await
    .unwrap();
    let last = b.created(b.epub, highlight("the 5000th", 0.9)).await;
    let r = b.post(b.epub, highlight("one too many", 0.9)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(r.json["message"].as_str().unwrap().contains("5000"));
    // Deleting one makes room, and the other items have their own room.
    let id = last["id"].as_str().unwrap();
    let r = b
        .lib
        .app
        .send(Req::delete(&format!("/api/v1/annotations/{id}")).bearer(&b.lib.user))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    b.created(b.epub, highlight("in its place", 0.9)).await;
    b.created(
        b.audio,
        json!({"kind": "bookmark", "locator": {"type": "audio", "position_s": 1}}),
    )
    .await;
}

#[tokio::test]
async fn the_markdown_export() {
    let b = books().await;
    let (r, empty) = b.export().await;
    assert_eq!(r.header("content-type"), "text/markdown; charset=utf-8");
    assert!(
        r.header("content-disposition")
            .starts_with("attachment; filename=")
    );
    assert!(empty.contains("No highlights or bookmarks yet."), "{empty}");
    // The title and authors are escaped too.
    assert!(
        empty.starts_with("# Moby \\*Dick\\* \\<b\\>\n\nHerman \\[Melville\\]\n"),
        "{empty}"
    );

    let mut evil = highlight(
        "# [click](javascript:alert(1)) <img src=x onerror=alert(1)> http://evil.example/a\n\n- www.evil.example ![i](y)",
        0.25,
    );
    evil["note"] = json!("my own note <script>");
    evil["color"] = json!("green");
    b.created(b.epub, evil).await;
    b.created(
        b.audio,
        json!({"kind": "bookmark", "locator": {"type": "audio", "position_s": 3723.9},
               "note": "the whale"}),
    )
    .await;

    let (_, text) = b.export().await;
    // Two formats, each with its own section; the chapter of the locator.
    assert!(text.contains("\n## Ebook\n\n### Loomings\n"), "{text}");
    assert!(text.contains("\n## Audiobook\n"), "{text}");
    assert!(text.contains("**1:02:03** · "), "{text}");
    assert!(text.contains("\n\nthe whale\n"), "{text}");
    // The quote is a blockquote in which nothing is Markdown or HTML.
    assert!(
        text.contains(
            "> \\# \\[click\\](javascript:alert(1)) \\<img src\\=x onerror\\=alert(1)\\> `http://evil.example/a`\n\
             >\n\
             > \\- `www.evil.example` !\\[i\\](y)\n"
        ),
        "{text}"
    );
    assert!(text.contains("\nmy own note \\<script\\>\n"), "{text}");
    assert!(text.contains(" · green · 25%*\n"), "{text}");
    // No unescaped `<` or `[` outside code spans anywhere.
    for (at, c) in text.char_indices() {
        if c == '<' || c == '[' {
            assert_eq!(text[..at].chars().next_back(), Some('\\'), "{text}");
        }
    }

    // Only my own annotations.
    let r = b
        .lib
        .app
        .send(
            Req::get(&format!("/api/v1/works/{}/annotations/export.md", b.work))
                .bearer(&b.lib.admin),
        )
        .await;
    assert!(!String::from_utf8(r.body).unwrap().contains("Loomings"));
    let r = b
        .lib
        .get("/api/v1/works/999999/annotations/export.md")
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}
