mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;
use serde_json::{Value, json};

/// A library with an EPUB item and an audiobook item of the same work.
struct Fx {
    lib: Library,
    epub: i64,
    audio: i64,
}

async fn fx() -> Fx {
    let lib = Library::new().await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let (epub, _) = lib
        .item(work, ItemKind::Epub, "dune.epub", &[("dune.epub", 10)])
        .await;
    let (audio, _) = lib
        .item(
            work,
            ItemKind::Audio,
            "dune",
            &[("dune/1.mp3", 10), ("dune/2.mp3", 10)],
        )
        .await;
    Fx { lib, epub, audio }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn locator(progression: f64) -> Value {
    json!({
        "href": "OEBPS/ch1.xhtml",
        "type": "application/xhtml+xml",
        "locations": {"progression": progression, "totalProgression": progression / 2.0, "position": 3}
    })
}

impl Fx {
    async fn put(&self, token: &str, item: i64, body: Value) -> common::Res {
        self.lib
            .app
            .send(
                Req::put(&format!("/api/v1/items/{item}/progress"))
                    .bearer(token)
                    .json(body),
            )
            .await
    }

    async fn get(&self, token: &str, uri: &str) -> common::Res {
        self.lib.app.send(Req::get(uri).bearer(token)).await
    }

    async fn post(&self, token: &str, uri: &str, body: Value) -> common::Res {
        self.lib
            .app
            .send(Req::post(uri).bearer(token).json(body))
            .await
    }
}

#[tokio::test]
async fn every_route_needs_a_session() {
    let f = fx().await;
    let (epub, audio) = (f.epub, f.audio);
    for req in [
        Req::get(&format!("/api/v1/items/{epub}/progress")),
        Req::put(&format!("/api/v1/items/{epub}/progress")).json(json!({})),
        Req::get("/api/v1/progress"),
        Req::post(&format!("/api/v1/items/{audio}/listening")).json(json!({"seconds": 5})),
        Req::get("/api/v1/continue"),
        Req::get(&format!("/api/v1/items/{audio}/chapters")),
    ] {
        let r = f.lib.app.send(req).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{:?}", r.json);
    }
}

#[tokio::test]
async fn progress_is_empty_then_saved_then_read_back() {
    let f = fx().await;
    let uri = format!("/api/v1/items/{}/progress", f.epub);
    let r = f.get(&f.lib.user, &uri).await;
    assert_eq!((r.status, &r.json), (StatusCode::OK, &Value::Null));

    let t = now() - 10;
    let r = f
        .put(
            &f.lib.user,
            f.epub,
            json!({"locator": locator(0.4), "percent": 20.5, "updated_at": t}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["item_id"], f.epub);
    assert_eq!(r.json["percent"], 20.5);
    assert_eq!(r.json["updated_at"], t);
    assert!(r.json["changed_at"].as_i64().unwrap() >= t);
    assert!(r.json["device_id"].is_i64());
    assert_eq!(r.json["locator"]["locations"]["progression"], 0.4);

    let r = f.get(&f.lib.user, &uri).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["locator"]["href"], "OEBPS/ch1.xhtml");
    assert_eq!(r.json["percent"], 20.5);
}

#[tokio::test]
async fn users_only_see_their_own_progress() {
    let f = fx().await;
    let t = now() - 5;
    f.put(
        &f.lib.user,
        f.epub,
        json!({"locator": locator(0.1), "percent": 10.0, "updated_at": t}),
    )
    .await;

    let uri = format!("/api/v1/items/{}/progress", f.epub);
    let admin = f.get(&f.lib.admin, &uri).await;
    assert_eq!((admin.status, &admin.json), (StatusCode::OK, &Value::Null));
    assert!(
        f.get(&f.lib.admin, "/api/v1/progress").await.json["progress"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        f.get(&f.lib.admin, "/api/v1/continue")
            .await
            .json
            .as_array()
            .unwrap()
            .is_empty()
    );

    // The admin can write the same item with an older time: it is a separate row, not stale.
    let r = f
        .put(
            &f.lib.admin,
            f.epub,
            json!({"locator": locator(0.9), "percent": 90.0, "updated_at": t - 100}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let mine = f.get(&f.lib.user, &uri).await;
    assert_eq!(
        mine.json["percent"], 10.0,
        "the other user's write did not touch mine"
    );
}

#[tokio::test]
async fn a_stale_write_gets_409_with_the_current_row() {
    let f = fx().await;
    let t = now() - 100;
    let ok = f
        .put(
            &f.lib.user,
            f.epub,
            json!({"locator": locator(0.5), "percent": 50.0, "updated_at": t}),
        )
        .await;
    assert_eq!(ok.status, StatusCode::OK);

    let stale = f
        .put(
            &f.lib.user,
            f.epub,
            json!({"locator": locator(0.1), "percent": 10.0, "updated_at": t - 1}),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{:?}", stale.json);
    assert_eq!(stale.error_code(), "stale_progress");
    assert_eq!(stale.json["current"]["percent"], 50.0);
    assert_eq!(stale.json["current"]["updated_at"], t);
    assert_eq!(
        stale.json["current"]["locator"]["locations"]["progression"],
        0.5
    );

    let uri = format!("/api/v1/items/{}/progress", f.epub);
    assert_eq!(
        f.get(&f.lib.user, &uri).await.json["percent"],
        50.0,
        "unchanged"
    );

    // The same second, and a newer one, are accepted.
    for (percent, at) in [(51.0, t), (60.0, t + 1)] {
        let r = f
            .put(
                &f.lib.user,
                f.epub,
                json!({"locator": locator(0.6), "percent": percent, "updated_at": at}),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    }
}

#[tokio::test]
async fn a_time_in_the_future_is_stored_as_now() {
    let f = fx().await;
    let before = now();
    let r = f
        .put(
            &f.lib.user,
            f.epub,
            json!({"locator": locator(0.5), "percent": 50.0, "updated_at": before + 1_000_000}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let stored = r.json["updated_at"].as_i64().unwrap();
    assert!((before..=now()).contains(&stored), "{stored}");
    // So a later honest write is not blocked for a million seconds.
    let r = f
        .put(
            &f.lib.user,
            f.epub,
            json!({"locator": locator(0.6), "percent": 60.0, "updated_at": now() + 2}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn bad_progress_is_rejected() {
    let f = fx().await;
    let t = now();
    let bad = [
        json!({"locator": locator(0.5), "percent": -1.0, "updated_at": t}),
        json!({"locator": locator(0.5), "percent": 100.1, "updated_at": t}),
        json!({"locator": "ch1", "percent": 5.0, "updated_at": t}),
        json!({"locator": [1], "percent": 5.0, "updated_at": t}),
        json!({"locator": locator(0.5), "percent": 5.0, "updated_at": -3}),
        json!({"locator": locator(0.5), "percent": 5.0}),
        json!({"locator": {"text": "x".repeat(20_000)}, "percent": 5.0, "updated_at": t}),
        // position_s is for audio only
        json!({"locator": locator(0.5), "percent": 5.0, "updated_at": t, "position_s": 3.0}),
    ];
    for body in bad {
        let r = f.put(&f.lib.user, f.epub, body.clone()).await;
        assert_eq!(r.status.as_u16() / 100, 4, "{body}");
        assert_ne!(r.status, StatusCode::OK, "{body}");
    }
    // Audio needs position_s, and a sane one.
    for position in [None, Some(-1.0)] {
        let mut body = json!({"locator": {"file_id": 1}, "percent": 5.0, "updated_at": t});
        if let Some(p) = position {
            body["position_s"] = json!(p);
        }
        let r = f.put(&f.lib.user, f.audio, body).await;
        assert_eq!(
            r.status,
            StatusCode::BAD_REQUEST,
            "{position:?} {:?}",
            r.json
        );
        assert_eq!(r.error_code(), "invalid_request");
    }
    let r = f
        .put(
            &f.lib.user,
            f.audio,
            json!({"locator": {"file_id": 1, "position_s": 12.5}, "percent": 5.0,
                   "updated_at": t, "position_s": 12.5}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["position_s"], 12.5);

    // Unknown item.
    let r = f
        .put(
            &f.lib.user,
            9999,
            json!({"locator": locator(0.5), "percent": 5.0, "updated_at": t}),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(
        f.get(&f.lib.user, "/api/v1/items/9999/progress")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn since_returns_only_rows_stored_at_or_after_it() {
    let f = fx().await;
    let t = now() - 1000;
    f.put(
        &f.lib.user,
        f.epub,
        json!({"locator": locator(0.2), "percent": 20.0, "updated_at": t}),
    )
    .await;

    let all = f.get(&f.lib.user, "/api/v1/progress").await;
    assert_eq!(all.status, StatusCode::OK, "{:?}", all.json);
    let server_time = all.json["server_time"].as_i64().unwrap();
    // `server_time` is 5 s behind the clock (see `sync_stats.rs`).
    assert!((now() - 8..=now() - 4).contains(&server_time));
    let rows = all.json["progress"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["item_id"], f.epub);

    // Nothing was stored after the future.
    let r = f
        .get(
            &f.lib.user,
            &format!("/api/v1/progress?since={}", server_time + 100),
        )
        .await;
    assert!(r.json["progress"].as_array().unwrap().is_empty());
    // The client time is old (t), but the server stored it just now: `since` in between still
    // finds it, which is what lets an offline device upload late.
    let r = f
        .get(&f.lib.user, &format!("/api/v1/progress?since={}", t + 500))
        .await;
    assert_eq!(r.json["progress"].as_array().unwrap().len(), 1);

    for bad in ["since=-1", "since=abc"] {
        let r = f.get(&f.lib.user, &format!("/api/v1/progress?{bad}")).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(r.error_code(), "invalid_request");
    }
}

#[tokio::test]
async fn listening_chunks_are_validated() {
    let f = fx().await;
    let uri = format!("/api/v1/items/{}/listening", f.audio);
    for seconds in [0, -1, 3601, 100_000] {
        let r = f.post(&f.lib.user, &uri, json!({"seconds": seconds})).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{seconds}");
        assert_eq!(r.error_code(), "invalid_request");
    }
    for seconds in [1, 15, 3600] {
        let r = f.post(&f.lib.user, &uri, json!({"seconds": seconds})).await;
        assert_eq!(r.status, StatusCode::CREATED, "{seconds}: {:?}", r.json);
        assert_eq!(r.json["seconds"], seconds);
        assert_eq!(r.json["item_id"], f.audio);
    }
    for body in [
        json!({}),
        json!({"seconds": "ten"}),
        json!({"seconds": 5, "client_id": ""}),
        json!({"seconds": 5, "client_id": "x".repeat(65)}),
        json!({"seconds": 5, "started_at": -1}),
    ] {
        let r = f.post(&f.lib.user, &uri, body.clone()).await;
        assert!(r.status.is_client_error(), "{body}: {:?}", r.json);
    }
    let r = f
        .post(
            &f.lib.user,
            "/api/v1/items/9999/listening",
            json!({"seconds": 5}),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // The rows are the user's.
    let rows =
        db::progress::listening_for_item(f.lib.app.db(), user_id(&f, "reader").await, f.audio)
            .await
            .unwrap();
    let mut seconds: Vec<_> = rows.iter().map(|r| r.seconds).collect();
    seconds.sort_unstable();
    assert_eq!(seconds, [1, 15, 3600]);
    let admin_rows =
        db::progress::listening_for_item(f.lib.app.db(), user_id(&f, "admin").await, f.audio)
            .await
            .unwrap();
    assert!(admin_rows.is_empty());
}

async fn user_id(f: &Fx, name: &str) -> i64 {
    db::users::find_by_username(f.lib.app.db(), name)
        .await
        .unwrap()
        .unwrap()
        .id
}

#[tokio::test]
async fn a_retried_chunk_with_the_same_client_id_is_counted_once() {
    let f = fx().await;
    let uri = format!("/api/v1/items/{}/listening", f.audio);
    let body = json!({"seconds": 30, "started_at": now() - 60, "client_id": "dev1-0007"});
    let first = f.post(&f.lib.user, &uri, body.clone()).await;
    assert_eq!(first.status, StatusCode::CREATED);
    let again = f.post(&f.lib.user, &uri, body).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.json["id"], first.json["id"]);
    let rows =
        db::progress::listening_for_item(f.lib.app.db(), user_id(&f, "reader").await, f.audio)
            .await
            .unwrap();
    assert_eq!(rows.len(), 1);
}

#[tokio::test]
async fn continue_lists_what_is_read_with_its_other_format() {
    let f = fx().await;
    let t = now() - 100;
    f.put(
        &f.lib.user,
        f.epub,
        json!({"locator": locator(0.3), "percent": 30.0, "updated_at": t}),
    )
    .await;
    f.put(
        &f.lib.user,
        f.audio,
        json!({"locator": {"file_id": 1, "position_s": 600.0}, "percent": 8.0,
               "position_s": 600.0, "updated_at": t + 50}),
    )
    .await;

    let r = f.get(&f.lib.user, "/api/v1/continue").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let list = r.json.as_array().unwrap();
    assert_eq!(list.len(), 1, "one entry for a book");
    // Both were saved within a minute, as "Listen" on the page does: it is the ebook's.
    assert_eq!(list[0]["item_id"], f.epub);
    assert_eq!(list[0]["kind"], "epub");
    assert_eq!(list[0]["title"], "Dune");
    assert_eq!(list[0]["authors"][0]["name"], "Frank Herbert");
    assert_eq!(list[0]["percent"], 30.0);
    assert_eq!(list[0]["next"], false);
    assert!(list[0]["cover_url"].is_null());
    let other = &list[0]["other"];
    assert_eq!(other["item_id"], f.audio);
    assert_eq!(other["kind"], "audio");
    assert_eq!(other["position_s"], 600.0);
    assert_eq!(other["percent"], 8.0);

    let r = f.get(&f.lib.user, "/api/v1/continue?limit=0").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Finishing a book removes it from the row.
    f.put(
        &f.lib.user,
        f.epub,
        json!({"locator": locator(1.0), "percent": 100.0, "updated_at": t + 200}),
    )
    .await;
    let r = f.get(&f.lib.user, "/api/v1/continue").await;
    assert!(r.json.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn chapters_are_listed_in_order() {
    let f = fx().await;
    let uri = format!("/api/v1/items/{}/chapters", f.audio);
    let r = f.get(&f.lib.user, &uri).await;
    assert_eq!(
        (r.status, r.json.as_array().unwrap().len()),
        (StatusCode::OK, 0)
    );

    db::items::insert_chapters(
        f.lib.app.db(),
        f.audio,
        &[("Opening".into(), 0.0), ("Part one".into(), 125.5)],
    )
    .await
    .unwrap();
    let r = f.get(&f.lib.user, &uri).await;
    let list = r.json.as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(
        (list[1]["title"].as_str(), list[1]["start_s"].as_f64()),
        (Some("Part one"), Some(125.5))
    );
    assert_eq!(list[1]["position"], 1);

    let r = f.get(&f.lib.user, "/api/v1/items/9999/chapters").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cookie_writes_need_the_csrf_header() {
    let f = fx().await;
    let login = f.lib.app.login("reader", common::PASSWORD, "browser").await;
    let cookie = login.cookie_token();
    let body = json!({"locator": locator(0.5), "percent": 5.0, "updated_at": now()});
    let uri = format!("/api/v1/items/{}/progress", f.epub);
    let r = f
        .lib
        .app
        .send(Req::put(&uri).cookie(&cookie).json(body.clone()))
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
    let r = f
        .lib
        .app
        .send(Req::put(&uri).cookie(&cookie).csrf().json(body))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn an_item_knows_its_work() {
    let f = fx().await;
    let r = f
        .get(&f.lib.user, &format!("/api/v1/items/{}", f.audio))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["id"], f.audio);
    assert_eq!(r.json["kind"], "audio");
    assert_eq!(r.json["work_title"], "Dune");
    assert_eq!(r.json["authors"][0]["name"], "Frank Herbert");
    assert_eq!(r.json["files_count"], 2);
    assert!(r.json["cover_url"].is_null());
    assert_eq!(r.json["missing"], false);
    assert_eq!(
        f.get(&f.lib.user, "/api/v1/items/9999").await.status,
        StatusCode::NOT_FOUND
    );
    let anon = f
        .lib
        .app
        .send(Req::get(&format!("/api/v1/items/{}", f.audio)))
        .await;
    assert_eq!(anon.status, StatusCode::UNAUTHORIZED);
}
