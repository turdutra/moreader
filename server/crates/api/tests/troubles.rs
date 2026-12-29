//! What the server answers when something around it goes wrong: a disk that is full, a handler that
//! panics, a clock that was wrong.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;
use serde_json::json;

/// The database refuses every write from now on, as with a full or read-only disk. (The test
/// database has one connection.)
async fn stop_writes(l: &Library, stop: bool) {
    let pragma = if stop {
        "PRAGMA query_only = 1"
    } else {
        "PRAGMA query_only = 0"
    };
    sqlx::query(pragma)
        .execute(l.app.db().pool())
        .await
        .unwrap();
}

/// Every session and app password was last used so long ago that its next use would be noted.
async fn long_ago(l: &Library) {
    for sql in [
        "UPDATE devices SET last_seen = unixepoch() - 3600",
        "UPDATE app_passwords SET last_used = unixepoch() - 3600",
    ] {
        sqlx::query(sql).execute(l.app.db().pool()).await.unwrap();
    }
}

#[tokio::test]
async fn a_full_disk_does_not_stop_reading() {
    let l = Library::new().await;
    l.write("Dune.epub", b"a book");
    let work = l.work("Dune", "Frank Herbert").await;
    let (item, files) = l
        .item(work, ItemKind::Epub, "Dune.epub", &[("Dune.epub", 6)])
        .await;
    let (_, secret) = l.app.app_password(&l.user, "Kobo", "opds").await;
    long_ago(&l).await;
    stop_writes(&l, true).await;

    for uri in [
        "/api/v1/works".to_owned(),
        format!("/api/v1/works/{work}"),
        format!("/api/v1/files/{}/content", files[0]),
        "/api/v1/me/changes?since=0".to_owned(),
    ] {
        let r = l.get(&uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
    }
    let r = l
        .app
        .send(Req::get("/opds/all").basic("reader", &secret))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    // What has to be stored says why it is not, with a status that clients try again later.
    let position = json!({"locator": {"href": "a"}, "percent": 5.0, "updated_at": 1_700_000_000});
    let put = async || {
        l.app
            .send(
                Req::put(&format!("/api/v1/items/{item}/progress"))
                    .bearer(&l.user)
                    .json(position.clone()),
            )
            .await
    };
    let r = put().await;
    assert_eq!(r.status, StatusCode::INSUFFICIENT_STORAGE, "{:?}", r.json);
    assert_eq!(r.error_code(), "storage_unavailable");
    let text = r.json["message"].as_str().unwrap();
    assert!(!text.contains("code"), "no text of the database: {text}");

    stop_writes(&l, false).await;
    assert_eq!(put().await.status, StatusCode::OK);
}

/// An idle session is over, whether its row can be deleted or not.
#[tokio::test]
async fn an_idle_session_is_refused_also_when_nothing_can_be_written() {
    let l = Library::new().await;
    sqlx::query("UPDATE devices SET last_seen = 1000")
        .execute(l.app.db().pool())
        .await
        .unwrap();
    stop_writes(&l, true).await;
    let r = l.get("/api/v1/works").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{:?}", r.json);
}

/// `server_time` of an answer given while the server's clock was ahead comes back as `since`.
#[tokio::test]
async fn a_since_from_the_future_answers_everything() {
    let l = Library::new().await;
    let work = l.work("Dune", "Frank Herbert").await;
    let (item, _) = l
        .item(work, ItemKind::Epub, "Dune.epub", &[("Dune.epub", 6)])
        .await;
    let position = json!({"locator": {"href": "a"}, "percent": 5.0, "updated_at": 1_700_000_000});
    let r = l
        .app
        .send(
            Req::put(&format!("/api/v1/items/{item}/progress"))
                .bearer(&l.user)
                .json(position),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let r = l
        .app
        .send(
            Req::post("/api/v1/me/hidden")
                .bearer(&l.user)
                .json(json!({"work_ids": [work]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    let since = 4_000_000_000_i64;
    let r = l.get(&format!("/api/v1/progress?since={since}")).await;
    assert_eq!(r.json["progress"].as_array().unwrap().len(), 1);
    assert_eq!(r.json["resync"], false, "nothing has to be dropped");
    let r = l.get(&format!("/api/v1/me/changes?since={since}")).await;
    assert_eq!(r.json["hidden_works"].as_array().unwrap().len(), 1);
    let next = r.json["server_time"].as_i64().unwrap();
    assert!(next < since);
}

/// A folder that is asked for in a filter is looked up; a database in trouble is not the filter's
/// fault, and what it says is not for the client.
#[tokio::test]
async fn a_database_error_is_not_told_as_a_bad_filter() {
    let l = Library::new().await;
    sqlx::query("ALTER TABLE collections RENAME COLUMN visibility TO seen")
        .execute(l.app.db().pool())
        .await
        .unwrap();
    let r = l
        .get("/api/v1/works?filter=%7B%22in_collection%22%3A1%7D")
        .await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR, "{:?}", r.json);
    assert_eq!(r.error_code(), "internal");
}

/// A search costs a look through the library per word.
#[tokio::test]
async fn a_search_for_a_hundred_words_is_answered_like_any_other() {
    let l = Library::new().await;
    l.work("A b c d e f g h i j k l m n o p q r s t u v w x y z", "Ann")
        .await;
    let letters: String = ('a'..='z')
        .cycle()
        .take(100)
        .flat_map(|c| [c, '+'])
        .collect();
    let r = l
        .get(&format!(
            "/api/v1/works?q={}",
            letters.trim_end_matches('+')
        ))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["total"], 1);
}
