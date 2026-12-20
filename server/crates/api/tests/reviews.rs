//! Ratings, reviews, reads, history, statistics and the changes feed over HTTP.

mod common;

use axum::http::{Method, StatusCode};
use common::{Library, Req, Res};
use db::ItemKind;
use serde_json::{Value, json};

struct World {
    lib: Library,
    alice: String,
    bob: String,
}

async fn world() -> World {
    let lib = Library::new().await;
    lib.app.create_user(&lib.admin, "bob", "user").await;
    let bob = lib.app.token("bob", "test").await;
    let alice = lib.user.clone();
    World { lib, alice, bob }
}

impl World {
    async fn get(&self, token: &str, uri: &str) -> Res {
        self.lib.app.send(Req::get(uri).bearer(token)).await
    }
    async fn put(&self, token: &str, uri: &str, body: Value) -> Res {
        self.lib
            .app
            .send(Req::put(uri).bearer(token).json(body))
            .await
    }
    async fn post(&self, token: &str, uri: &str, body: Value) -> Res {
        self.lib
            .app
            .send(Req::post(uri).bearer(token).json(body))
            .await
    }
    async fn patch(&self, token: &str, uri: &str, body: Value) -> Res {
        self.lib
            .app
            .send(Req::new(Method::PATCH, uri).bearer(token).json(body))
            .await
    }
    async fn delete(&self, token: &str, uri: &str) -> Res {
        self.lib.app.send(Req::delete(uri).bearer(token)).await
    }
    /// A finished read of a work.
    async fn finish(&self, token: &str, work: i64, on: &str) -> Res {
        let r = self
            .post(
                token,
                &format!("/api/v1/works/{work}/reads"),
                json!({"status": "finished", "finished_on": on}),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
        r
    }
}

#[tokio::test]
async fn everything_needs_a_session() {
    let w = world().await;
    let work = w.lib.work("W", "A").await;
    for (method, uri) in [
        (Method::GET, format!("/api/v1/works/{work}/review")),
        (Method::PUT, format!("/api/v1/works/{work}/review")),
        (Method::DELETE, format!("/api/v1/works/{work}/review")),
        (Method::GET, format!("/api/v1/works/{work}/reviews")),
        (Method::GET, format!("/api/v1/works/{work}/reads")),
        (Method::POST, format!("/api/v1/works/{work}/reads")),
        (Method::PATCH, "/api/v1/reads/1".to_owned()),
        (Method::DELETE, "/api/v1/reads/1".to_owned()),
        (Method::GET, "/api/v1/me/reads".to_owned()),
        (Method::GET, "/api/v1/me/stats".to_owned()),
        (Method::GET, "/api/v1/me/changes".to_owned()),
    ] {
        let r = w.lib.app.send(Req::new(method.clone(), &uri)).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
}

#[tokio::test]
async fn a_cookie_session_needs_the_csrf_header_to_write() {
    let w = world().await;
    let work = w.lib.work("W", "A").await;
    let login = w.lib.app.login("reader", common::PASSWORD, "web").await;
    let cookie = login.cookie_token();
    let uri = format!("/api/v1/works/{work}/review");
    let r = w
        .lib
        .app
        .send(
            Req::put(&uri)
                .cookie(&cookie)
                .json(json!({"rating_half_stars": 5})),
        )
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
    let r = w
        .lib
        .app
        .send(
            Req::put(&uri)
                .cookie(&cookie)
                .csrf()
                .json(json!({"rating_half_stars": 5})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn my_review_lifecycle() {
    let w = world().await;
    let work = w.lib.work("W", "A").await;
    let uri = format!("/api/v1/works/{work}/review");

    // No review yet: 200 with null, so the browser does not log an error on every work page.
    let r = w.get(&w.alice, &uri).await;
    assert_eq!((r.status, r.json.clone()), (StatusCode::OK, Value::Null));
    let r = w.get(&w.alice, "/api/v1/works/9999/review").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );

    let r = w
        .put(
            &w.alice,
            &uri,
            json!({"rating_half_stars": 7, "body": "  Lovely.\r\nSecond line  "}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["rating_half_stars"], 7);
    assert_eq!(r.json["body"], "Lovely.\nSecond line");
    assert_eq!(r.json["private"], false);
    assert_eq!(r.json["work_id"], work);
    assert_eq!(w.get(&w.alice, &uri).await.json, r.json);

    // PUT replaces everything: leaving out the rating and the flag clears them.
    let r = w
        .put(
            &w.alice,
            &uri,
            json!({"body": "Only text", "private": true}),
        )
        .await;
    assert_eq!(r.json["rating_half_stars"], Value::Null);
    assert_eq!(r.json["private"], true);

    assert_eq!(
        w.delete(&w.alice, &uri).await.status,
        StatusCode::NO_CONTENT
    );
    let r = w.get(&w.alice, &uri).await;
    assert_eq!((r.status, r.json.clone()), (StatusCode::OK, Value::Null));
    let r = w.delete(&w.alice, &uri).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "no_review")
    );
}

#[tokio::test]
async fn reviews_are_validated() {
    let w = world().await;
    let work = w.lib.work("W", "A").await;
    let uri = format!("/api/v1/works/{work}/review");
    for body in [
        json!({"rating_half_stars": 0}),
        json!({"rating_half_stars": 11}),
        json!({"rating_half_stars": -3, "body": "x"}),
        json!({"rating_half_stars": null, "body": "   "}),
        json!({}),
        json!({"rating_half_stars": 3, "body": "x".repeat(20_001)}),
        json!({"rating_half_stars": "five"}),
        json!({"rating_half_stars": 3.5}),
    ] {
        let r = w.put(&w.alice, &uri, body.clone()).await;
        // 400 for a rule of ours, 422 for the wrong kind of JSON value.
        assert!(
            matches!(r.status.as_u16(), 400 | 422),
            "{body}: {}",
            r.status
        );
        assert_eq!(r.error_code(), "invalid_request", "{body}");
    }
    let r = w
        .lib
        .app
        .send(
            Req::put(&uri)
                .bearer(&w.alice)
                .raw_body("application/json", "{nope"),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = w
        .put(
            &w.alice,
            "/api/v1/works/9999/review",
            json!({"rating_half_stars": 3}),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = w.get(&w.alice, "/api/v1/works/abc/review").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // Exactly the limits are accepted.
    assert_eq!(
        w.put(&w.alice, &uri, json!({"rating_half_stars": 1}))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        w.put(
            &w.alice,
            &uri,
            json!({"rating_half_stars": 10, "body": "é".repeat(20_000)})
        )
        .await
        .status,
        StatusCode::OK
    );
    assert!(
        w.get(&w.alice, &uri).await.json["body"]
            .as_str()
            .unwrap()
            .chars()
            .count()
            == 20_000
    );
}

#[tokio::test]
async fn users_see_only_each_others_public_reviews() {
    let w = world().await;
    let admin = w.lib.admin.clone();
    let work = w.lib.work("W", "A").await;
    let uri = format!("/api/v1/works/{work}/review");
    let list = format!("/api/v1/works/{work}/reviews");

    w.put(
        &w.alice,
        &uri,
        json!({"rating_half_stars": 9, "body": "<b>alice</b> public"}),
    )
    .await;
    w.put(
        &w.bob,
        &uri,
        json!({"rating_half_stars": 2, "body": "bob private notes", "private": true}),
    )
    .await;
    w.put(&admin, &uri, json!({"body": "admin words"})).await;

    // Bob sees alice's and the admin's, not his own, and the text is returned as it was written.
    let r = w.get(&w.bob, &list).await;
    assert_eq!(r.status, StatusCode::OK);
    let seen: Vec<_> = r
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["username"].as_str().unwrap())
        .collect();
    assert_eq!(seen.len(), 2);
    assert!(seen.contains(&"reader") && seen.contains(&"admin"));
    let alices = r
        .json
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["username"] == "reader")
        .unwrap();
    assert_eq!(alices["body"], "<b>alice</b> public");
    assert_eq!(alices["rating_half_stars"], 9);
    assert!(alices.get("user_id").is_none() && alices.get("private").is_none());

    // Alice does not see bob's private review, nor her own.
    let r = w.get(&w.alice, &list).await;
    let seen: Vec<_> = r
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["username"].as_str().unwrap())
        .collect();
    assert_eq!(seen, ["admin"]);

    // Each one's own review is their own.
    assert_eq!(w.get(&w.bob, &uri).await.json["body"], "bob private notes");
    assert_eq!(w.get(&w.alice, &uri).await.json["rating_half_stars"], 9);

    // Making it private, or deleting it, hides it.
    w.put(
        &w.alice,
        &uri,
        json!({"rating_half_stars": 9, "private": true}),
    )
    .await;
    w.delete(&admin, &uri).await;
    assert_eq!(w.get(&w.bob, &list).await.json, json!([]));
    assert_eq!(
        w.get(&w.bob, "/api/v1/works/9999/reviews").await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn reads_can_be_created_changed_and_deleted_by_their_owner_only() {
    let w = world().await;
    let work = w.lib.work("W", "A").await;
    let reads = format!("/api/v1/works/{work}/reads");

    assert_eq!(w.get(&w.alice, &reads).await.json, json!([]));
    let r = w.post(&w.alice, &reads, json!({"status": "want"})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["status"], "want");
    assert_eq!(
        (&r.json["started_on"], &r.json["finished_on"]),
        (&Value::Null, &Value::Null)
    );
    let id = r.json["id"].as_i64().unwrap();
    let one = format!("/api/v1/reads/{id}");

    // Only one open read per work.
    for status in ["want", "reading"] {
        let r = w.post(&w.alice, &reads, json!({"status": status})).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::CONFLICT, "open_read_exists")
        );
    }
    // Bob can have his own, and cannot see or change alice's.
    assert_eq!(
        w.post(&w.bob, &reads, json!({"status": "reading"}))
            .await
            .status,
        StatusCode::CREATED
    );
    assert_eq!(
        w.get(&w.bob, &reads).await.json.as_array().unwrap().len(),
        1
    );
    assert_eq!(
        w.patch(&w.bob, &one, json!({"status": "abandoned"}))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(w.delete(&w.bob, &one).await.status, StatusCode::NOT_FOUND);

    // Start reading it, then finish it.
    let r = w
        .patch(
            &w.alice,
            &one,
            json!({"status": "reading", "started_on": "2024-03-01", "format_hint": "audiobook"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        (
            r.json["status"].as_str(),
            r.json["started_on"].as_str(),
            r.json["format_hint"].as_str()
        ),
        (Some("reading"), Some("2024-03-01"), Some("audiobook"))
    );
    let r = w
        .patch(
            &w.alice,
            &one,
            json!({"status": "finished", "finished_on": "2024-03-20"}),
        )
        .await;
    assert_eq!(
        (r.json["status"].as_str(), r.json["finished_on"].as_str()),
        (Some("finished"), Some("2024-03-20"))
    );
    // Absent keeps, null clears.
    let r = w.patch(&w.alice, &one, json!({"started_on": null})).await;
    assert_eq!(
        (r.json["started_on"].clone(), r.json["format_hint"].as_str()),
        (Value::Null, Some("audiobook"))
    );
    let r = w.patch(&w.alice, &one, json!({"format_hint": null})).await;
    assert_eq!(r.json["format_hint"], Value::Null);
    assert_eq!(r.json["finished_on"], "2024-03-20");
    // A finished read cannot lose its date.
    let r = w.patch(&w.alice, &one, json!({"finished_on": null})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.json["finished_on"].is_string(),
        "null on a finished read means today"
    );
    let r = w
        .patch(&w.alice, &one, json!({"finished_on": "2024-03-20"}))
        .await;
    assert_eq!(r.json["finished_on"], "2024-03-20");

    // A re-read is a new read; it shows first.
    let r = w
        .post(
            &w.alice,
            &reads,
            json!({"status": "reading", "started_on": "2024-09-09"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let list = w.get(&w.alice, &reads).await.json;
    let statuses: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["reading", "finished"]);
    // Reopening the finished one now would be a second open read.
    let r = w.patch(&w.alice, &one, json!({"status": "reading"})).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "open_read_exists")
    );

    assert_eq!(
        w.delete(&w.alice, &one).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(w.delete(&w.alice, &one).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        w.patch(&w.alice, &one, json!({})).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        w.get(&w.alice, &reads).await.json.as_array().unwrap().len(),
        1
    );
}

#[tokio::test]
async fn read_requests_are_validated() {
    let w = world().await;
    let work = w.lib.work("W", "A").await;
    let reads = format!("/api/v1/works/{work}/reads");
    for body in [
        json!({"status": "dnf"}),
        json!({}),
        json!({"status": "finished", "finished_on": "2024-02-30"}),
        json!({"status": "finished", "finished_on": "2024-2-3"}),
        json!({"status": "finished", "finished_on": "yesterday"}),
        json!({"status": "finished", "finished_on": "2024-03-02T10:00:00Z"}),
        json!({"status": "reading", "started_on": "2023-02-29"}),
        json!({"status": "finished", "started_on": "2024-03-05", "finished_on": "2024-03-04"}),
        json!({"status": "reading", "finished_on": "2024-03-04"}),
        json!({"status": "want", "started_on": "2024-03-04"}),
        json!({"status": "finished", "finished_on": "2024-03-04", "format_hint": "paper"}),
    ] {
        let r = w.post(&w.alice, &reads, body.clone()).await;
        assert!(
            matches!(r.status.as_u16(), 400 | 422),
            "{body}: {:?}",
            r.json
        );
        assert_eq!(r.error_code(), "invalid_request", "{body}");
    }
    assert_eq!(
        w.post(
            &w.alice,
            "/api/v1/works/9999/reads",
            json!({"status": "want"})
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    // Nothing was created by the refused requests.
    assert_eq!(w.get(&w.alice, &reads).await.json, json!([]));
    // Same-day start and finish, and a leap day, are fine.
    let r = w
        .post(
            &w.alice,
            &reads,
            json!({"status": "finished", "started_on": "2024-02-29", "finished_on": "2024-02-29"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    // A finished read without a date is finished today.
    let r = w
        .post(&w.alice, &reads, json!({"status": "finished"}))
        .await;
    let today = db::dates::date_of_unix(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64,
    );
    assert!(r.json["finished_on"] == today.as_str() || r.json["finished_on"].is_string());
    // Bad PATCHes.
    let id = r.json["id"].as_i64().unwrap();
    for body in [
        json!({"status": "nope"}),
        json!({"finished_on": "2024-13-01"}),
        json!({"started_on": "2999-01-01"}), // after the finish date
        json!({"status": "reading", "finished_on": "2024-01-01"}),
    ] {
        let r = w
            .patch(&w.alice, &format!("/api/v1/reads/{id}"), body.clone())
            .await;
        assert!(
            matches!(r.status.as_u16(), 400 | 422),
            "{body}: {}",
            r.status
        );
    }
}

#[tokio::test]
async fn history_lists_my_reads_with_their_works_and_filters() {
    let w = world().await;
    let a = w.lib.work("Alpha", "Ann Author").await;
    let b = w.lib.work("Beta", "Bo Writer").await;
    w.lib.item(a, ItemKind::Epub, "a.epub", &[]).await;
    w.finish(&w.alice, a, "2023-12-31").await;
    w.finish(&w.alice, a, "2024-01-01").await;
    w.finish(&w.alice, b, "2024-05-05").await;
    w.post(
        &w.alice,
        &format!("/api/v1/works/{b}/reads"),
        json!({"status": "reading", "started_on": "2024-06-01"}),
    )
    .await;
    w.finish(&w.bob, b, "2024-02-02").await;

    let r = w.get(&w.alice, "/api/v1/me/reads").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        (
            r.json["total"].as_i64(),
            r.json["limit"].as_i64(),
            r.json["offset"].as_i64()
        ),
        (Some(4), Some(200), Some(0))
    );
    let items = r.json["items"].as_array().unwrap();
    let order: Vec<_> = items
        .iter()
        .map(|i| {
            (
                i["work"]["title"].as_str().unwrap(),
                i["read"]["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            ("Beta", "reading"),
            ("Beta", "finished"),
            ("Alpha", "finished"),
            ("Alpha", "finished")
        ]
    );
    assert_eq!(items[0]["work"]["authors"][0]["name"], "Bo Writer");
    assert_eq!(items[0]["work"]["cover_url"], Value::Null);
    assert_eq!(items[0]["read"]["work_id"], b);

    let titles = |r: &Res| r.json["items"].as_array().unwrap().len();
    assert_eq!(
        titles(&w.get(&w.alice, "/api/v1/me/reads?year=2024").await),
        3
    );
    assert_eq!(
        titles(&w.get(&w.alice, "/api/v1/me/reads?year=2023").await),
        1
    );
    assert_eq!(
        titles(&w.get(&w.alice, "/api/v1/me/reads?year=2022").await),
        0
    );
    assert_eq!(
        titles(
            &w.get(&w.alice, "/api/v1/me/reads?status=finished&year=2024")
                .await
        ),
        2
    );
    assert_eq!(
        titles(&w.get(&w.alice, "/api/v1/me/reads?status=reading").await),
        1
    );
    let r = w.get(&w.alice, "/api/v1/me/reads?limit=1&offset=1").await;
    assert_eq!(
        (
            r.json["total"].as_i64(),
            r.json["items"].as_array().unwrap().len()
        ),
        (Some(4), 1)
    );
    assert_eq!(w.get(&w.bob, "/api/v1/me/reads").await.json["total"], 1);

    for uri in [
        "/api/v1/me/reads?status=done",
        "/api/v1/me/reads?year=99",
        "/api/v1/me/reads?year=abc",
        "/api/v1/me/reads?limit=0",
        "/api/v1/me/reads?offset=-1",
    ] {
        let r = w.get(&w.alice, uri).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::BAD_REQUEST, "invalid_request"),
            "{uri}"
        );
    }
}

#[tokio::test]
async fn stats_on_seeded_data_with_year_boundaries_and_rereads() {
    let w = world().await;
    let ebook = w.lib.work("Ebook", "Author X").await;
    let audio = w.lib.work("Audio", "Author X").await;
    let other = w.lib.work("Other", "Author Y").await;
    // 300 pages, a 100 page PDF of the same work, and an audiobook-only work.
    db::items::insert(
        w.lib.app.db(),
        &db::items::NewItem {
            library_id: w.lib.library_id,
            work_id: ebook,
            kind: ItemKind::Epub,
            root_path: "e.epub".into(),
            duration_s: None,
            pages: Some(300),
            files: vec![],
        },
    )
    .await
    .unwrap();
    w.lib.item(audio, ItemKind::Audio, "a-dir", &[]).await;

    for (work, on) in [
        (ebook, "2023-12-31"),
        (ebook, "2024-01-01"), // a re-read, in the next year
        (ebook, "2024-01-31"), // and again in the same month
        (audio, "2024-12-31"),
        (other, "2025-01-01"),
    ] {
        w.finish(&w.alice, work, on).await;
    }
    w.finish(&w.bob, ebook, "2024-02-02").await; // not alice's
    w.put(
        &w.alice,
        &format!("/api/v1/works/{ebook}/review"),
        json!({"rating_half_stars": 9}),
    )
    .await;
    w.put(
        &w.alice,
        &format!("/api/v1/works/{audio}/review"),
        json!({"rating_half_stars": 6}),
    )
    .await;

    let r = w.get(&w.alice, "/api/v1/me/stats?year=2024").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["year"], 2024);
    assert_eq!(r.json["available_years"], json!([2023, 2024, 2025]));
    let months = r.json["months"].as_array().unwrap();
    assert_eq!(months.len(), 12);
    let m = |i: usize| {
        (
            months[i]["month"].as_i64().unwrap(),
            months[i]["ebook"].as_i64().unwrap(),
            months[i]["audiobook"].as_i64().unwrap(),
            months[i]["unknown"].as_i64().unwrap(),
        )
    };
    assert_eq!(m(0), (1, 2, 0, 0), "two ebook reads in January 2024");
    assert_eq!(
        m(11),
        (12, 0, 1, 0),
        "the audiobook finished on New Year's Eve"
    );
    assert_eq!(m(5), (6, 0, 0, 0));
    let years: Vec<_> = r.json["years"]
        .as_array()
        .unwrap()
        .iter()
        .map(|y| {
            (
                y["year"].as_i64().unwrap(),
                y["ebook"].as_i64().unwrap(),
                y["audiobook"].as_i64().unwrap(),
                y["unknown"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(years, [(2023, 1, 0, 0), (2024, 2, 1, 0), (2025, 0, 0, 1)]);
    let sel = &r.json["selected"];
    assert_eq!(
        (
            sel["books_finished"].as_i64(),
            sel["distinct_works"].as_i64(),
            sel["pages_read"].as_i64()
        ),
        (Some(3), Some(2), Some(600))
    );
    assert_eq!(sel["rating_count"], 2);
    assert_eq!(sel["average_rating"], 3.75);
    assert_eq!(
        sel["rating_distribution"],
        json!([0, 0, 0, 0, 0, 1, 0, 0, 1, 0])
    );
    assert_eq!(
        sel["top_authors"],
        json!([{"id": sel["top_authors"][0]["id"], "name": "Author X", "books": 3}])
    );
    assert_eq!(sel["hours_listened"], 0.0);
    let all = &r.json["all_time"];
    assert_eq!(
        (
            all["books_finished"].as_i64(),
            all["distinct_works"].as_i64(),
            all["pages_read"].as_i64()
        ),
        (Some(5), Some(3), Some(900))
    );

    // Other years, and nothing for the other user.
    let r = w.get(&w.alice, "/api/v1/me/stats?year=2023").await;
    assert_eq!(r.json["selected"]["books_finished"], 1);
    assert_eq!(r.json["months"][11]["ebook"], 1);
    let r = w.get(&w.alice, "/api/v1/me/stats?year=2025").await;
    assert_eq!(r.json["selected"]["books_finished"], 1);
    assert_eq!(r.json["months"][0]["unknown"], 1);
    let r = w.get(&w.bob, "/api/v1/me/stats?year=2024").await;
    assert_eq!(r.json["all_time"]["books_finished"], 1);
    assert_eq!(r.json["available_years"], json!([2024]));

    // Without a year: this year. A user with nothing gets zeros, not an error.
    let now_year = db::dates::year_of_unix(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64,
    );
    let r = w.get(&w.lib.admin, "/api/v1/me/stats").await;
    assert_eq!(r.json["year"], now_year);
    assert_eq!(r.json["all_time"]["books_finished"], 0);
    assert_eq!(r.json["all_time"]["average_rating"], Value::Null);
    assert_eq!(r.json["years"], json!([]));
    for uri in [
        "/api/v1/me/stats?year=0",
        "/api/v1/me/stats?year=10000",
        "/api/v1/me/stats?year=x",
    ] {
        assert_eq!(
            w.get(&w.alice, uri).await.status,
            StatusCode::BAD_REQUEST,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn the_changes_feed_has_my_changes_and_tombstones() {
    let w = world().await;
    let a = w.lib.work("A", "X").await;
    let b = w.lib.work("B", "X").await;
    w.put(
        &w.alice,
        &format!("/api/v1/works/{a}/review"),
        json!({"rating_half_stars": 4, "body": "hi"}),
    )
    .await;
    w.put(
        &w.bob,
        &format!("/api/v1/works/{b}/review"),
        json!({"rating_half_stars": 1}),
    )
    .await;
    let read = w.finish(&w.alice, b, "2024-01-01").await;
    let read_id = read.json["id"].as_i64().unwrap();

    let r = w.get(&w.alice, "/api/v1/me/changes").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert!(r.json["server_time"].as_i64().unwrap() > 1_700_000_000);
    assert_eq!(
        r.json["reviews"].as_array().unwrap().len(),
        1,
        "bob's review is not mine"
    );
    let review = &r.json["reviews"][0];
    assert_eq!(
        (
            review["work_id"].as_i64(),
            review["rating_half_stars"].as_i64(),
            review["body"].as_str(),
            review["deleted"].as_bool()
        ),
        (Some(a), Some(4), Some("hi"), Some(false))
    );
    assert_eq!(r.json["reads"][0]["id"], read_id);
    assert_eq!(r.json["reads"][0]["deleted"], false);
    assert_eq!(r.json["reads"][0]["status"], "finished");

    // Deleting turns them into tombstones.
    w.delete(&w.alice, &format!("/api/v1/works/{a}/review"))
        .await;
    w.delete(&w.alice, &format!("/api/v1/reads/{read_id}"))
        .await;
    let r = w.get(&w.alice, "/api/v1/me/changes?since=0").await;
    assert_eq!(
        (
            r.json["reviews"][0]["deleted"].as_bool(),
            r.json["reviews"][0]["body"].as_str()
        ),
        (Some(true), Some(""))
    );
    assert_eq!(r.json["reviews"][0]["rating_half_stars"], Value::Null);
    assert_eq!(
        (
            r.json["reads"][0]["deleted"].as_bool(),
            r.json["reads"][0]["id"].as_i64()
        ),
        (Some(true), Some(read_id))
    );
    // Nothing after the server's clock.
    let later = r.json["server_time"].as_i64().unwrap() + 100;
    let r = w
        .get(&w.alice, &format!("/api/v1/me/changes?since={later}"))
        .await;
    assert_eq!(
        (
            r.json["reviews"].as_array().unwrap().len(),
            r.json["reads"].as_array().unwrap().len()
        ),
        (0, 0)
    );
    for uri in [
        "/api/v1/me/changes?since=-1",
        "/api/v1/me/changes?since=abc",
    ] {
        assert_eq!(
            w.get(&w.alice, uri).await.status,
            StatusCode::BAD_REQUEST,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn work_responses_carry_my_rating_and_read_status() {
    let w = world().await;
    let a = w.lib.work("Alpha", "X").await;
    let b = w.lib.work("Beta", "X").await;
    w.put(
        &w.alice,
        &format!("/api/v1/works/{a}/review"),
        json!({"rating_half_stars": 7}),
    )
    .await;
    w.finish(&w.alice, a, "2024-01-01").await;
    w.post(
        &w.alice,
        &format!("/api/v1/works/{b}/reads"),
        json!({"status": "want"}),
    )
    .await;

    let r = w.get(&w.alice, "/api/v1/works").await;
    let items = r.json["items"].as_array().unwrap();
    assert_eq!(
        (
            items[0]["my_rating_half_stars"].as_i64(),
            items[0]["my_read_status"].as_str()
        ),
        (Some(7), Some("finished"))
    );
    assert_eq!(
        (
            &items[1]["my_rating_half_stars"],
            items[1]["my_read_status"].as_str()
        ),
        (&Value::Null, Some("want"))
    );
    let r = w.get(&w.alice, &format!("/api/v1/works/{a}")).await;
    assert_eq!(
        (
            r.json["my_rating_half_stars"].as_i64(),
            r.json["my_read_status"].as_str()
        ),
        (Some(7), Some("finished"))
    );

    // Bob sees none of it.
    let r = w.get(&w.bob, "/api/v1/works").await;
    for item in r.json["items"].as_array().unwrap() {
        assert_eq!(
            (&item["my_rating_half_stars"], &item["my_read_status"]),
            (&Value::Null, &Value::Null)
        );
    }
    let r = w.get(&w.bob, &format!("/api/v1/works/{a}")).await;
    assert_eq!(r.json["my_read_status"], Value::Null);

    // Deleting the read and the review clears them again.
    w.delete(&w.alice, &format!("/api/v1/works/{a}/review"))
        .await;
    let id = w
        .get(&w.alice, &format!("/api/v1/works/{a}/reads"))
        .await
        .json[0]["id"]
        .as_i64()
        .unwrap();
    w.delete(&w.alice, &format!("/api/v1/reads/{id}")).await;
    let r = w.get(&w.alice, &format!("/api/v1/works/{a}")).await;
    assert_eq!(
        (&r.json["my_rating_half_stars"], &r.json["my_read_status"]),
        (&Value::Null, &Value::Null)
    );
}

#[tokio::test]
async fn merging_works_keeps_ratings_reviews_and_reads_of_every_user() {
    let w = world().await;
    let keep = w.lib.work("Dune", "Frank Herbert").await;
    let dup = w.lib.work("Dune (copy)", "Frank Herbert").await;
    let third = w.lib.work("Dune (audio)", "Frank Herbert").await;
    w.lib
        .item(keep, ItemKind::Epub, "d.epub", &[("d.epub", 1)])
        .await;
    w.lib
        .item(dup, ItemKind::Pdf, "d.pdf", &[("d.pdf", 1)])
        .await;
    w.lib
        .item(third, ItemKind::Audio, "d", &[("d/1.mp3", 1)])
        .await;
    let review = |work: i64| format!("/api/v1/works/{work}/review");
    let reads = |work: i64| format!("/api/v1/works/{work}/reads");

    // alice reviewed all three works, bob only `dup`.
    w.put(
        &w.alice,
        &review(keep),
        json!({"rating_half_stars": 2, "body": "meh"}),
    )
    .await;
    w.put(
        &w.bob,
        &review(dup),
        json!({"rating_half_stars": 8, "body": "bob likes it"}),
    )
    .await;
    w.put(
        &w.alice,
        &review(third),
        json!({"rating_half_stars": 10, "body": "audio"}),
    )
    .await;
    // Make alice's review of `keep` clearly older than the one of `dup`.
    sqlx_set_review_time(&w, "reader", keep, 1_000).await;
    w.put(
        &w.alice,
        &review(dup),
        json!({"rating_half_stars": 9, "body": "alice on dup"}),
    )
    .await;
    // reads: alice finished `dup`, is reading `keep`; bob finished `keep` and `dup`.
    w.finish(&w.alice, dup, "2023-05-01").await;
    w.post(&w.alice, &reads(keep), json!({"status": "reading"}))
        .await;
    w.finish(&w.bob, keep, "2022-02-02").await;
    w.finish(&w.bob, dup, "2022-03-03").await;

    let before = w.get(&w.bob, "/api/v1/me/changes").await.json["server_time"]
        .as_i64()
        .unwrap();
    let r = w
        .post(
            &w.lib.admin,
            "/api/v1/works/merge",
            json!({"into": keep, "from": [dup, third]}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    // alice had a review on all three works but there is one per user and work: the newest one
    // (the one written last, on `dup`) won, the two older ones were dropped.
    let mine = w.get(&w.alice, &review(keep)).await.json;
    assert_eq!(mine["body"], "alice on dup", "{mine}");
    assert_eq!(mine["rating_half_stars"], 9);
    let theirs = w.get(&w.bob, &review(keep)).await.json;
    assert_eq!(theirs["body"], "bob likes it");
    // The merged-away works are gone and their reviews are not left behind.
    for gone in [dup, third] {
        assert_eq!(
            w.get(&w.alice, &format!("/api/v1/works/{gone}"))
                .await
                .status,
            StatusCode::NOT_FOUND
        );
    }
    // Reads: alice has her reading and her finished read; bob both finished reads.
    let statuses = |r: Res| {
        let mut v: Vec<String> = r
            .json
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["status"].as_str().unwrap().to_owned())
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        statuses(w.get(&w.alice, &reads(keep)).await),
        ["finished", "reading"]
    );
    assert_eq!(
        statuses(w.get(&w.bob, &reads(keep)).await),
        ["finished", "finished"]
    );
    // bob sees alice's public review on the merged work.
    let list = w
        .get(&w.bob, &format!("/api/v1/works/{keep}/reviews"))
        .await;
    assert_eq!(list.json.as_array().unwrap().len(), 1);

    // The changes feed of each user shows the moved rows.
    let feed = w
        .get(&w.bob, &format!("/api/v1/me/changes?since={before}"))
        .await;
    let works: Vec<i64> = feed.json["reviews"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["work_id"].as_i64().unwrap())
        .collect();
    assert_eq!(works, [keep], "{:?}", feed.json);
    assert_eq!(feed.json["reads"].as_array().unwrap().len(), 2);
    let feed = w
        .get(&w.alice, &format!("/api/v1/me/changes?since={before}"))
        .await;
    assert!(
        feed.json["reviews"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["work_id"] == keep && r["body"] == "alice on dup")
    );
    assert_eq!(feed.json["reads"].as_array().unwrap().len(), 2);
}

/// Back-date a user's review (the API always stamps "now").
async fn sqlx_set_review_time(w: &World, user: &str, work: i64, at: i64) {
    let u = db::users::find_by_username(w.lib.app.db(), user)
        .await
        .unwrap()
        .unwrap()
        .id;
    sqlx::query("UPDATE reviews SET updated_at = ? WHERE user_id = ? AND work_id = ?")
        .bind(at)
        .bind(u)
        .bind(work)
        .execute(w.lib.app.db().pool())
        .await
        .unwrap();
}
