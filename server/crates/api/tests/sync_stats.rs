//! The sync margin of `server_time` (progress and the changes feed) and the time zone of the
//! hours listened in `GET /api/v1/me/stats`.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;
use serde_json::{Value, json};

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

async fn setup() -> (Library, i64, i64, i64) {
    let lib = Library::new().await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let (item, _) = lib
        .item(work, ItemKind::Audio, "dune", &[("dune/1.mp3", 10)])
        .await;
    let user = db::users::find_by_username(lib.app.db(), "reader")
        .await
        .unwrap()
        .unwrap()
        .id;
    (lib, work, item, user)
}

async fn get(lib: &Library, uri: &str) -> Value {
    let r = lib.app.send(Req::get(uri).bearer(&lib.user)).await;
    assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
    r.json
}

fn locator() -> String {
    json!({"href": "a.xhtml", "locations": {"progression": 0.1}}).to_string()
}

#[tokio::test]
async fn progress_server_time_is_five_seconds_behind_the_clock() {
    let (lib, _, _, _) = setup().await;
    let before = now();
    let body = get(&lib, "/api/v1/progress").await;
    let after = now();
    let t = body["server_time"].as_i64().unwrap();
    assert!(
        (before - 5..=after - 5).contains(&t),
        "{t} vs {before}..{after}"
    );
}

#[tokio::test]
async fn a_progress_write_that_waited_for_the_lock_is_not_missed_by_the_next_sync() {
    let (lib, _, item, user) = setup().await;
    // Device A syncs: it is handed `server_time`.
    let first = get(&lib, "/api/v1/progress").await;
    let server_time = first["server_time"].as_i64().unwrap();
    assert!(first["progress"].as_array().unwrap().is_empty());

    // Device B's write took its clock reading 3 s ago and was waiting for the database: it
    // commits only now, with `changed_at` older than the clock at A's sync, but newer than
    // the `server_time` A was given.
    let new = db::progress::NewProgress {
        locator_json: locator(),
        percent: 10.0,
        position_s: Some(5.0),
        updated_at: now() - 3,
        device_id: None,
    };
    db::progress::put(lib.app.db(), user, item, &new, now() - 3)
        .await
        .unwrap();

    let next = get(&lib, &format!("/api/v1/progress?since={server_time}")).await;
    assert_eq!(
        next["progress"].as_array().unwrap().len(),
        1,
        "the late write is delivered"
    );
}

#[tokio::test]
async fn the_changes_feed_has_the_same_margin() {
    let (lib, work, _, user) = setup().await;
    let before = now();
    let first = get(&lib, "/api/v1/me/changes").await;
    let after = now();
    let server_time = first["server_time"].as_i64().unwrap();
    assert!((before - 5..=after - 5).contains(&server_time));

    let review = db::reviews::NewReview {
        rating_half_stars: Some(8),
        body: "Late".into(),
        private: true,
    };
    db::reviews::upsert(lib.app.db(), user, work, &review, now() - 3)
        .await
        .unwrap();
    let next = get(&lib, &format!("/api/v1/me/changes?since={server_time}")).await;
    assert_eq!(next["reviews"].as_array().unwrap().len(), 1);
}

/// 2023-12-31T23:00:00Z and 2024-12-31T23:00:00Z.
const NEW_YEARS_EVE_2023: i64 = 1_704_063_600;
const NEW_YEARS_EVE_2024: i64 = 1_735_686_000;

async fn listen(lib: &Library, item: i64, started_at: i64, seconds: i64) {
    let r = lib
        .app
        .send(
            Req::post(&format!("/api/v1/items/{item}/listening"))
                .bearer(&lib.user)
                .json(json!({"seconds": seconds, "started_at": started_at})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
}

async fn hours_2024(lib: &Library, query: &str) -> f64 {
    let body = get(lib, &format!("/api/v1/me/stats?year=2024{query}")).await;
    body["selected"]["hours_listened"].as_f64().unwrap()
}

#[tokio::test]
async fn hours_listened_use_the_readers_local_year() {
    let (lib, _, item, _) = setup().await;
    // 30 min at 23:00 UTC on New Year's Eve 2023 (00:00 or 01:00 on Jan 1 in UTC+1/UTC+2) and
    // 60 min at 23:00 UTC on New Year's Eve 2024.
    listen(&lib, item, NEW_YEARS_EVE_2023, 1800).await;
    listen(&lib, item, NEW_YEARS_EVE_2024, 3600).await;

    // UTC (the default): only the second one is in 2024.
    assert!((hours_2024(&lib, "").await - 1.0).abs() < 1e-9);
    assert!((hours_2024(&lib, "&tz_offset_minutes=0").await - 1.0).abs() < 1e-9);
    // UTC+2: the first one is already 2024 for the reader, the second is 2025.
    assert!((hours_2024(&lib, "&tz_offset_minutes=120").await - 0.5).abs() < 1e-9);
    // UTC+1: 23:00 UTC is exactly midnight: the first one starts the year, the second is 2025.
    assert!((hours_2024(&lib, "&tz_offset_minutes=60").await - 0.5).abs() < 1e-9);
    // UTC-5: both belong to the previous local day: the first is 2023, the second 2024.
    assert!((hours_2024(&lib, "&tz_offset_minutes=-300").await - 1.0).abs() < 1e-9);
    // All time never depends on the offset.
    let all = get(&lib, "/api/v1/me/stats?year=2024&tz_offset_minutes=120").await;
    assert!((all["all_time"]["hours_listened"].as_f64().unwrap() - 1.5).abs() < 1e-9);
}

#[tokio::test]
async fn tz_offset_minutes_is_validated() {
    let (lib, _, _, _) = setup().await;
    for ok in ["-840", "840", "0", "330"] {
        let r = lib
            .app
            .send(Req::get(&format!("/api/v1/me/stats?tz_offset_minutes={ok}")).bearer(&lib.user))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{ok}");
    }
    for bad in ["841", "-841", "99999999999", "abc", "1.5"] {
        let r = lib
            .app
            .send(Req::get(&format!("/api/v1/me/stats?tz_offset_minutes={bad}")).bearer(&lib.user))
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
    }
}
