//! A database restored from an older copy (ADR 0038): the feed says so to a device that synced in the
//! time that was lost, and a write of such a device is refused until it has taken that over.

mod common;

use std::path::Path;

use api::AppState;
use axum::http::StatusCode;
use common::{App, PASSWORD, Req, Res, test_config};
use db::Db;
use db::reviews::NewReview;
use db::works::NewWork;
use serde_json::json;

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

struct Server {
    app: App,
    admin: String,
    user: i64,
    work: i64,
}

async fn start(path: &Path) -> App {
    let config = tempfile::tempdir().unwrap();
    let state = AppState::with_config(Db::open(path).await.unwrap(), test_config())
        .with_config_dir(config.path());
    App::from_state(state, config)
}

fn review(body: &str) -> NewReview {
    NewReview {
        rating_half_stars: Some(8),
        body: body.into(),
    }
}

/// A server with one book and one review, started from a copy whose last sync was an hour ago.
async fn restored(dir: &Path) -> Server {
    let path = dir.join("moreader.db");
    let app = start(&path).await;
    let admin = app.setup_admin().await;
    let user = db::users::find_by_username(app.db(), "admin")
        .await
        .unwrap()
        .unwrap()
        .id;
    let work = db::works::insert(
        app.db(),
        &NewWork {
            title: "Dune".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    db::reviews::upsert(app.db(), user, work, &review("From the copy"), now() - 9000)
        .await
        .unwrap();
    sqlx::query("UPDATE sync_history SET synced_until = ?")
        .bind(now() - 3600)
        .execute(app.db().pool())
        .await
        .unwrap();
    app.db().close().await;
    Server {
        app: start(&path).await,
        admin,
        user,
        work,
    }
}

impl Server {
    async fn changes(&self, since: i64) -> Res {
        let uri = format!("/api/v1/me/changes?since={since}");
        let r = self.app.send(Req::get(&uri).bearer(&self.admin)).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        r
    }

    /// A review written by a device that synced from `synced` last.
    async fn write(&self, synced: Option<&str>) -> Res {
        let mut req = Req::put(&format!("/api/v1/works/{}/review", self.work))
            .bearer(&self.admin)
            .json(json!({"body": "Later", "rating_half_stars": 9}));
        if let Some(time) = synced {
            req = req.header("moreader-synced", time);
        }
        self.app.send(req).await
    }
}

#[tokio::test]
async fn a_device_that_synced_in_the_lost_time_is_told_and_gets_everything() {
    let dir = tempfile::tempdir().unwrap();
    let server = restored(dir.path()).await;

    let r = server.changes(now() - 1800).await;
    let known = &r.json["restored"];
    assert_eq!(known["known_work"], server.work);
    assert_eq!(known["known_item"], 0);
    let until = known["known_until"].as_i64().unwrap();
    assert!((now() - 3700..now() - 3600).contains(&until), "{until}");
    // An app that does not know the field must not drop its copies.
    assert_eq!(r.json["resync"], false);
    let reviews = r.json["reviews"].as_array().unwrap();
    assert_eq!(reviews.len(), 1, "older than `since`, and there");
    assert_eq!(reviews[0]["body"], "From the copy");

    // The next one starts from the time it was given now.
    let next = server
        .changes(r.json["server_time"].as_i64().unwrap())
        .await;
    assert!(next.json.get("restored").is_none(), "{:?}", next.json);
    assert!(next.json["reviews"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn a_device_that_synced_before_the_copy_or_never_goes_on_as_ever() {
    let dir = tempfile::tempdir().unwrap();
    let server = restored(dir.path()).await;
    for since in [0, now() - 9999, now() - 3700] {
        let r = server.changes(since).await;
        assert!(r.json.get("restored").is_none(), "{since}: {:?}", r.json);
    }
    let r = server.changes(now() - 3700).await;
    assert!(r.json["reviews"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn the_positions_of_the_lost_time_are_all_sent_too() {
    let dir = tempfile::tempdir().unwrap();
    let server = restored(dir.path()).await;
    let db = server.app.db();
    let library = db::libraries::create(db, "Books", "/b", None)
        .await
        .unwrap()
        .id;
    let item = db::items::insert(
        db,
        &db::items::NewItem {
            library_id: library,
            work_id: server.work,
            kind: db::ItemKind::Epub,
            root_path: "a.epub".into(),
            duration_s: None,
            pages: None,
            files: vec![],
        },
    )
    .await
    .unwrap();
    let place = db::progress::NewProgress {
        locator_json: json!({"href": "a.xhtml", "locations": {}}).to_string(),
        percent: 10.0,
        position_s: None,
        updated_at: now() - 9000,
        device_id: None,
    };
    db::progress::put(db, server.user, item, &place, now() - 9000)
        .await
        .unwrap();
    for (since, rows) in [(now() - 1800, 1), (now() - 3700, 0)] {
        let uri = format!("/api/v1/progress?since={since}");
        let r = server.app.send(Req::get(&uri).bearer(&server.admin)).await;
        assert_eq!(r.json["progress"].as_array().unwrap().len(), rows);
    }
}

#[tokio::test]
async fn a_write_of_a_device_that_does_not_know_yet_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let server = restored(dir.path()).await;
    let lost = (now() - 1800).to_string();

    let r = server.write(Some(&lost)).await;
    assert_eq!(r.status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(r.error_code(), "restored");
    let stored = db::reviews::get(server.app.db(), server.user, server.work)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.body, "From the copy");

    // It can read, which is how it learns of it.
    let r = server
        .app
        .send(
            Req::get("/api/v1/me/changes")
                .bearer(&server.admin)
                .header("moreader-synced", &lost),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let given = r.json["server_time"].to_string();

    for synced in [Some(given.as_str()), Some("0"), Some("soon"), None] {
        let r = server.write(synced).await;
        assert!(r.status.is_success(), "{synced:?}: {:?}", r.json);
    }
}

#[tokio::test]
async fn whoever_is_not_signed_in_is_not_told() {
    let dir = tempfile::tempdir().unwrap();
    let server = restored(dir.path()).await;
    let r = server
        .app
        .send(
            Req::put(&format!("/api/v1/works/{}/review", server.work))
                .bearer("nobody")
                .header("moreader-synced", &(now() - 1800).to_string())
                .json(json!({"body": "x"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // Signing in is no write of a device that synced.
    let r = server
        .app
        .send(
            Req::post("/api/v1/auth/login")
                .header("moreader-synced", &(now() - 1800).to_string())
                .json(json!({"username": "admin", "password": PASSWORD, "device_name": "d"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
}
