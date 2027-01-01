//! Time spent reading (ADR 0039, slice 3): `POST /items/{id}/reading`, `hours_read` and
//! `GET /api/v1/me/activity`.

mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;
use serde_json::{Value, json};

/// 2024-03-01 12:00 UTC.
const MARCH_1: i64 = 1_709_294_400;

struct Fx {
    lib: Library,
    work: i64,
    item: i64,
}

impl Fx {
    async fn post(&self, token: &str, item: i64, body: Value) -> Res {
        let uri = format!("/api/v1/items/{item}/reading");
        self.lib
            .app
            .send(Req::post(&uri).bearer(token).json(body))
            .await
    }

    async fn get(&self, token: &str, uri: &str) -> Value {
        let r = self.lib.app.send(Req::get(uri).bearer(token)).await;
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
async fn a_chunk_is_checked_and_counted_once() {
    let f = fx().await;
    let user = &f.lib.user;
    for bad in [
        json!({"seconds": 0}),
        json!({"seconds": 3601}),
        json!({"seconds": 5, "words": -1}),
        json!({"seconds": 5, "words": 100_001}),
        json!({"seconds": 5, "started_at": -1}),
        json!({"seconds": 5, "client_id": ""}),
        json!({"seconds": 5, "client_id": "x".repeat(65)}),
    ] {
        let r = f.post(user, f.item, bad.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(r.error_code(), "invalid_request");
    }
    let r = f.post(user, 9999, json!({"seconds": 5})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    let body = json!({"seconds": 3600, "words": 100_000, "started_at": MARCH_1, "client_id": "a"});
    let first = f.post(user, f.item, body.clone()).await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.json);
    let again = f.post(user, f.item, body).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.json["id"], first.json["id"]);
    assert_eq!(again.json["words"], 100_000);
    // Without words, and a start in the future is now.
    let r = f
        .post(
            user,
            f.item,
            json!({"seconds": 1, "started_at": 9_000_000_000_i64}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert!(r.json["words"].is_null());
    assert!(r.json["started_at"].as_i64().unwrap() < 9_000_000_000);
}

#[tokio::test]
async fn hours_read_are_in_the_summary_and_the_statistics_and_the_calendar() {
    let f = fx().await;
    let user = &f.lib.user;
    for (at, seconds) in [(MARCH_1, 3600), (MARCH_1 + 86_400, 1800)] {
        let r = f
            .post(user, f.item, json!({"seconds": seconds, "started_at": at}))
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
    }
    let summary = f.get(user, "/api/v1/me/journal/summary?year=2024").await;
    assert_eq!(summary["hours_read"], 1.5);
    assert_eq!(summary["hours_listened"], 0.0);
    let stats = f.get(user, "/api/v1/me/stats?year=2024").await;
    assert_eq!(stats["selected"]["hours_read"], 1.5);
    assert_eq!(stats["all_time"]["hours_read"], 1.5);
    let stats = f.get(user, "/api/v1/me/stats?year=2023").await;
    assert_eq!(stats["selected"]["hours_read"], 0.0);
    assert_eq!(stats["all_time"]["hours_read"], 1.5);

    let a = f.get(user, "/api/v1/me/activity?year=2024").await;
    assert_eq!(
        a["days"],
        json!([
            {"date": "2024-03-01", "read_s": 3600, "listened_s": 0},
            {"date": "2024-03-02", "read_s": 1800, "listened_s": 0},
        ])
    );
    assert_eq!(a["longest_streak"], 2);
    assert_eq!(a["current_streak"], 0);
    // At UTC+14 both days are one later.
    let a = f
        .get(user, "/api/v1/me/activity?year=2024&tz_offset_minutes=840")
        .await;
    assert_eq!(a["days"][0]["date"], "2024-03-02");
    // Nothing of one user for another.
    let admin = &f.lib.admin;
    let a = f.get(admin, "/api/v1/me/activity?year=2024").await;
    assert_eq!(a["days"], json!([]));
    assert_eq!(a["longest_streak"], 0);

    let r = f
        .lib
        .app
        .send(Req::get("/api/v1/me/activity?tz_offset_minutes=841").bearer(user))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_best_rated_books_are_those_of_the_scope() {
    let f = fx().await;
    let user = &f.lib.user;
    let other = f.lib.work("Emma", "Jane Austen").await;
    f.lib
        .item(other, ItemKind::Epub, "emma.epub", &[("emma.epub", 10)])
        .await;
    for (work, stars, day) in [(f.work, 6, "2024-02-01"), (other, 10, "2023-02-01")] {
        let uri = format!("/api/v1/works/{work}/reads");
        let read = json!({"status": "finished", "finished_on": day});
        let r = f
            .lib
            .app
            .send(Req::post(&uri).bearer(user).json(read))
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
        let uri = format!("/api/v1/works/{work}/review");
        let review = json!({"rating_half_stars": stars});
        let r = f
            .lib
            .app
            .send(Req::put(&uri).bearer(user).json(review))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    }
    let stats = f.get(user, "/api/v1/me/stats?year=2024").await;
    assert_eq!(
        stats["selected"]["best_rated"],
        json!([{"work_id": f.work, "title": "Dune", "rating_half_stars": 6}])
    );
    assert_eq!(stats["all_time"]["best_rated"][0]["title"], "Emma");
    assert_eq!(stats["all_time"]["best_rated"][1]["title"], "Dune");
}
