//! Selecting many books and series (ADR 0028): the ids of everything a list matches, the works of
//! several series, and hiding with undo.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;
use serde_json::{Value, json};

struct Shelf {
    lib: Library,
    /// Volumes 1 to 3 of "Saga" (inserted out of order), then 1 and 2 of "Another".
    saga: [i64; 3],
    another: [i64; 2],
    loose: i64,
    series: [i64; 2],
}

async fn shelf() -> Shelf {
    let lib = Library::new().await;
    let db = lib.app.db().clone();
    let saga_id = db::works::series_get_or_create(&db, "Saga").await.unwrap();
    let another_id = db::works::series_get_or_create(&db, "Another")
        .await
        .unwrap();
    let mut add = Vec::new();
    for (title, series, index) in [
        ("Saga C", Some(saga_id), 3),
        ("Saga A", Some(saga_id), 1),
        ("Saga B", Some(saga_id), 2),
        ("Another one", Some(another_id), 1),
        ("Another two", Some(another_id), 2),
        ("Loose book", None, 0),
    ] {
        let work = lib.work(title, "A Writer").await;
        sqlx::query("UPDATE works SET series_id = ?, series_index = ? WHERE id = ?")
            .bind(series)
            .bind(index)
            .bind(work)
            .execute(db.pool())
            .await
            .unwrap();
        let kind = if index == 2 {
            ItemKind::Audio
        } else {
            ItemKind::Epub
        };
        let name = format!("{title}.bin");
        lib.item(work, kind, &name, &[(&name, 1)]).await;
        add.push(work);
    }
    Shelf {
        lib,
        saga: [add[1], add[2], add[0]],
        another: [add[3], add[4]],
        loose: add[5],
        series: [saga_id, another_id],
    }
}

impl Shelf {
    async fn get(&self, uri: &str) -> Value {
        let r = self.lib.get(uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json
    }

    async fn post(&self, uri: &str, body: Value) -> common::Res {
        self.lib
            .app
            .send(Req::post(uri).bearer(&self.lib.user).json(body))
            .await
    }

    /// Every id of a paged list, one item per page.
    async fn paged(&self, list: &str, query: &str) -> Vec<i64> {
        let mut ids = Vec::new();
        loop {
            let page = self
                .get(&format!("{list}?{query}&limit=1&offset={}", ids.len()))
                .await;
            let Some(item) = page["items"].as_array().unwrap().first() else {
                return ids;
            };
            ids.push(item["id"].as_i64().unwrap());
        }
    }

    async fn check_ids(&self, list: &str, query: &str) {
        let expected = self.paged(list, query).await;
        let got = self.get(&format!("{list}/ids?{query}")).await;
        assert_eq!(got["ids"], json!(expected), "{list}?{query}");
        assert_eq!(got["total"], expected.len(), "{list}?{query}");
    }
}

#[tokio::test]
async fn the_ids_are_those_of_the_pages_in_their_order() {
    let s = shelf().await;
    let r = s
        .post("/api/v1/me/hidden", json!({"work_ids": [s.saga[0]]}))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    for query in [
        "",
        "q=saga",
        "q=nothing",
        "kind=audio",
        "sort=-title",
        "sort=series",
        "sort=-added",
        "include_hidden=true",
        "filter=%7B%22kind%22%3A%22epub%22%7D&sort=author",
    ] {
        s.check_ids("/api/v1/works", query).await;
    }
    for query in [
        "",
        "q=saga",
        "kind=audio",
        "sort=-name",
        "sort=added",
        "sort=last_read",
        "include_hidden=true",
    ] {
        s.check_ids("/api/v1/series", query).await;
    }
    let r = s.lib.get("/api/v1/works/ids?sort=nope").await;
    assert_eq!(r.error_code(), "invalid_sort");
}

#[tokio::test]
async fn the_works_of_series_come_series_by_series_in_reading_order() {
    let s = shelf().await;
    let [saga, another] = s.series;
    s.post("/api/v1/me/hidden", json!({"work_ids": [s.saga[1]]}))
        .await;
    let r = s
        .post(
            "/api/v1/series/works",
            json!({"series_ids": [saga, another, saga]}),
        )
        .await;
    assert_eq!(
        r.json["ids"],
        json!([s.saga[0], s.saga[2], s.another[0], s.another[1]]),
        "{:?}",
        r.json
    );
    let r = s
        .post(
            "/api/v1/series/works",
            json!({"series_ids": [another, saga], "include_hidden": true}),
        )
        .await;
    assert_eq!(
        r.json["ids"],
        json!([s.another[0], s.another[1], s.saga[0], s.saga[1], s.saga[2]])
    );
    let r = s
        .post(
            "/api/v1/series/works",
            json!({"series_ids": [saga, 999999]}),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = s
        .post(
            "/api/v1/series/works",
            json!({"series_ids": (0..501).collect::<Vec<_>>()}),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn undo_shows_again_exactly_what_the_hiding_hid() {
    let s = shelf().await;
    let [a, b, _] = s.saga;
    s.post("/api/v1/me/hidden", json!({"work_ids": [a]})).await;
    let r = s
        .post("/api/v1/me/hidden", json!({"work_ids": [a, b, b, s.loose]}))
        .await;
    assert_eq!(r.json, json!({"hidden": 2, "work_ids": [b, s.loose]}));

    // A foreign id changes nothing.
    let r = s
        .post("/api/v1/me/hidden/remove", json!({"work_ids": [a, 999999]}))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(s.get("/api/v1/me/hidden").await["total"], 3);

    let r = s
        .post(
            "/api/v1/me/hidden/remove",
            json!({"work_ids": [b, s.loose, s.another[0]]}),
        )
        .await;
    assert_eq!(r.json, json!({"shown": 2}), "{:?}", r.json);
    assert_eq!(s.get("/api/v1/me/hidden").await["total"], 1);
}

/// Not run by default: `cargo test -p api --test selecting -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "a timing, not a check"]
async fn ten_thousand_ids() {
    let s = shelf().await;
    let db = s.lib.app.db().clone();
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
         INSERT INTO works (title) SELECT 'Bulk ' || i FROM n",
    )
    .execute(db.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO items (library_id, work_id, kind, root_path)
         SELECT ?, id, 'epub', 'bulk/' || id FROM works WHERE title LIKE 'Bulk %'",
    )
    .bind(s.lib.library_id)
    .execute(db.pool())
    .await
    .unwrap();
    for query in ["", "sort=series", "q=bulk"] {
        let start = std::time::Instant::now();
        let got = s.get(&format!("/api/v1/works/ids?{query}")).await;
        println!(
            "works/ids?{query}: {} of {} in {:?}",
            got["ids"].as_array().unwrap().len(),
            got["total"],
            start.elapsed()
        );
    }
}
