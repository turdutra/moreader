mod common;

use std::sync::{Arc, Mutex};

use api::{AppState, ChannelScanTrigger, ScanBoard, ScanCounts, ScanTrigger};
use axum::http::StatusCode;
use common::{App, Library, Req};
use serde_json::json;

fn dir_str(dir: &tempfile::TempDir) -> String {
    dir.path().to_str().unwrap().to_owned()
}

#[tokio::test]
async fn library_routes_need_an_admin() {
    let lib = Library::new().await;
    let id = lib.library_id;
    let uris: [(axum::http::Method, String); 6] = [
        (axum::http::Method::GET, "/api/v1/libraries".into()),
        (axum::http::Method::POST, "/api/v1/libraries".into()),
        (axum::http::Method::PATCH, format!("/api/v1/libraries/{id}")),
        (
            axum::http::Method::DELETE,
            format!("/api/v1/libraries/{id}"),
        ),
        (
            axum::http::Method::POST,
            format!("/api/v1/libraries/{id}/scan"),
        ),
        (
            axum::http::Method::GET,
            format!("/api/v1/libraries/{id}/scan"),
        ),
    ];
    for (method, uri) in uris {
        let body = json!({"name": "x", "root": "/tmp"});
        let anonymous = lib
            .app
            .send(Req::new(method.clone(), &uri).json(body.clone()))
            .await;
        assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        assert_eq!(anonymous.error_code(), "unauthorized");
        let user = lib
            .app
            .send(Req::new(method.clone(), &uri).bearer(&lib.user).json(body))
            .await;
        assert_eq!(user.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(user.error_code(), "admin_required");
    }
}

#[tokio::test]
async fn admin_creates_lists_renames_and_moves_a_library() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let r = app
        .send(Req::post("/api/v1/libraries").bearer(&admin).json(
            json!({"name": " Books ", "root": format!("{}/", dir_str(&a)), "kind_hint": "ebooks"}),
        ))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["name"], "Books", "trimmed");
    assert_eq!(
        r.json["root"],
        dir_str(&a),
        "stored without the trailing slash"
    );
    assert_eq!(r.json["kind_hint"], "ebooks");
    assert_eq!(r.json["item_count"], 0);
    let id = r.json["id"].as_i64().unwrap();

    let list = app.send(Req::get("/api/v1/libraries").bearer(&admin)).await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json.as_array().unwrap().len(), 1);
    assert_eq!(list.json[0]["id"], id);

    let patch = |body| {
        Req::new(
            axum::http::Method::PATCH,
            &format!("/api/v1/libraries/{id}"),
        )
        .bearer(&admin)
        .json(body)
    };
    let r = app.send(patch(json!({"name": "Ebooks"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        (r.json["name"].as_str(), r.json["root"].as_str()),
        (Some("Ebooks"), Some(dir_str(&a).as_str()))
    );
    assert_eq!(r.json["kind_hint"], "ebooks", "kept");

    let r = app
        .send(patch(json!({"root": dir_str(&b), "kind_hint": "mixed"})))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["root"], dir_str(&b));
    assert_eq!(r.json["kind_hint"], "mixed");
    assert_eq!(r.json["name"], "Ebooks");

    let missing = app
        .send(
            Req::new(axum::http::Method::PATCH, "/api/v1/libraries/999")
                .bearer(&admin)
                .json(json!({"name": "x"})),
        )
        .await;
    assert_eq!(
        (missing.status, missing.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
}

#[tokio::test]
async fn bad_names_and_folders_are_refused_with_clear_codes() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let create = |name: &str, root: &str| {
        app.send(
            Req::post("/api/v1/libraries")
                .bearer(&admin)
                .json(json!({"name": name, "root": root})),
        )
    };
    let cases = [
        ("", dir_str(&dir), "invalid_name"),
        ("x", "relative/path".into(), "invalid_root"),
        ("x", format!("{}/../etc", dir_str(&dir)), "invalid_root"),
        ("x", format!("{}/nope", dir_str(&dir)), "root_not_found"),
        ("x", file.to_str().unwrap().into(), "root_not_a_directory"),
    ];
    for (name, root, code) in cases {
        let r = create(name, &root).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{root}: {:?}", r.json);
        assert_eq!(r.error_code(), code, "{root}");
        assert!(!r.json["message"].as_str().unwrap().is_empty());
    }
    let bad_json = app
        .send(
            Req::post("/api/v1/libraries")
                .bearer(&admin)
                .raw_body("application/json", "{"),
        )
        .await;
    assert_eq!(bad_json.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad_json.error_code(), "invalid_request");
    assert!(db::libraries::list(app.db()).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_folder_cannot_be_used_twice_or_nested() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let outer = tempfile::tempdir().unwrap();
    let inner = outer.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    let other = tempfile::tempdir().unwrap();
    let create = |root: String| {
        let admin = admin.clone();
        let app = &app;
        async move {
            app.send(
                Req::post("/api/v1/libraries")
                    .bearer(&admin)
                    .json(json!({"name": "L", "root": root})),
            )
            .await
        }
    };
    assert_eq!(create(dir_str(&outer)).await.status, StatusCode::CREATED);
    let twice = create(format!("{}/", dir_str(&outer))).await;
    assert_eq!(
        (twice.status, twice.error_code()),
        (StatusCode::CONFLICT, "root_in_use")
    );
    let nested = create(inner.to_str().unwrap().into()).await;
    assert_eq!(
        (nested.status, nested.error_code()),
        (StatusCode::CONFLICT, "root_overlaps")
    );

    let second = create(dir_str(&other)).await;
    let id = second.json["id"].as_i64().unwrap();
    let r = app
        .send(
            Req::new(
                axum::http::Method::PATCH,
                &format!("/api/v1/libraries/{id}"),
            )
            .bearer(&admin)
            .json(json!({"root": dir_str(&outer)})),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "root_in_use")
    );
    // Setting the library to its own root is fine.
    let r = app
        .send(
            Req::new(
                axum::http::Method::PATCH,
                &format!("/api/v1/libraries/{id}"),
            )
            .bearer(&admin)
            .json(json!({"root": dir_str(&other)})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn only_an_empty_library_can_be_deleted() {
    let lib = Library::new().await;
    let admin = &lib.admin;
    let work = lib.work("W", "A").await;
    lib.item(work, db::ItemKind::Epub, "w.epub", &[("w.epub", 3)])
        .await;

    let listed = lib
        .app
        .send(Req::get("/api/v1/libraries").bearer(admin))
        .await;
    assert_eq!(listed.json[0]["item_count"], 1);

    let r = lib
        .app
        .send(Req::delete(&format!("/api/v1/libraries/{}", lib.library_id)).bearer(admin))
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "library_not_empty")
    );

    let other = tempfile::tempdir().unwrap();
    let created = lib
        .app
        .send(
            Req::post("/api/v1/libraries")
                .bearer(admin)
                .json(json!({"name": "Empty", "root": dir_str(&other)})),
        )
        .await;
    let id = created.json["id"].as_i64().unwrap();
    let r = lib
        .app
        .send(Req::delete(&format!("/api/v1/libraries/{id}")).bearer(admin))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = lib
        .app
        .send(Req::delete(&format!("/api/v1/libraries/{id}")).bearer(admin))
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
}

#[tokio::test]
async fn cookie_sessions_need_the_csrf_header_to_change_libraries() {
    let lib = Library::new().await;
    let login = lib.app.login("admin", common::PASSWORD, "web").await;
    let cookie = login.cookie_token();
    let uri = format!("/api/v1/libraries/{}/scan", lib.library_id);
    let without = lib.app.send(Req::post(&uri).cookie(&cookie)).await;
    assert_eq!(
        (without.status, without.error_code()),
        (StatusCode::FORBIDDEN, "csrf")
    );
    let with = lib.app.send(Req::post(&uri).cookie(&cookie).csrf()).await;
    assert_eq!(with.status, StatusCode::ACCEPTED);
}

#[derive(Default)]
struct Recorder(Mutex<Vec<i64>>);

impl ScanTrigger for Recorder {
    fn request_scan(&self, library_id: i64) {
        self.0.lock().unwrap().push(library_id);
    }
}

#[tokio::test]
async fn a_scan_request_is_accepted_and_handed_to_the_trigger() {
    let db = db::Db::open_in_memory().await.unwrap();
    let recorder = Arc::new(Recorder::default());
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::new(db)
        .with_config_dir(dir.path())
        .with_scan_trigger(recorder.clone());
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    let books = tempfile::tempdir().unwrap();
    let library = db::libraries::create(app.db(), "B", books.path().to_str().unwrap(), None)
        .await
        .unwrap();

    let r = app
        .send(Req::post(&format!("/api/v1/libraries/{}/scan", library.id)).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(r.json["library_id"], library.id);
    assert_eq!(r.json["status"], "requested");
    assert_eq!(*recorder.0.lock().unwrap(), [library.id]);

    let r = app
        .send(Req::post("/api/v1/libraries/999/scan").bearer(&admin))
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
    assert_eq!(
        recorder.0.lock().unwrap().len(),
        1,
        "nothing was requested for a missing library"
    );
}

#[tokio::test]
async fn the_default_scan_trigger_accepts_requests() {
    let lib = Library::new().await;
    let r = lib
        .app
        .send(Req::post(&format!("/api/v1/libraries/{}/scan", lib.library_id)).bearer(&lib.admin))
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn the_scan_status_follows_the_scan_from_queued_to_idle() {
    let db = db::Db::open_in_memory().await.unwrap();
    let board = Arc::new(ScanBoard::new());
    let (trigger, mut queue) = ChannelScanTrigger::new(board.clone());
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::new(db)
        .with_config_dir(dir.path())
        .with_scan_board(board.clone())
        .with_scan_trigger(Arc::new(trigger));
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    let books = tempfile::tempdir().unwrap();
    let id = db::libraries::create(app.db(), "B", books.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    let uri = format!("/api/v1/libraries/{id}/scan");

    let r = app.send(Req::get(&uri).bearer(&admin)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        r.json,
        json!({"state": "idle", "last_started": null, "last_finished": null,
               "last_summary": null, "last_error": null}),
        "never scanned"
    );

    // Asking twice queues it once.
    for _ in 0..2 {
        let r = app.send(Req::post(&uri).bearer(&admin)).await;
        assert_eq!(r.status, StatusCode::ACCEPTED);
    }
    assert_eq!(queue.try_recv(), Ok(id));
    assert!(queue.try_recv().is_err());
    let r = app.send(Req::get(&uri).bearer(&admin)).await;
    assert_eq!(r.json["state"], "queued");

    board.start(id, 1_000);
    let r = app.send(Req::get(&uri).bearer(&admin)).await;
    assert_eq!(
        (r.json["state"].as_str(), r.json["last_started"].as_i64()),
        (Some("running"), Some(1_000))
    );

    board.finish(
        id,
        1_005,
        Ok(ScanCounts {
            new_works: 5,
            new_items: 5,
            new_files: 6,
            ..Default::default()
        }),
    );
    let r = app.send(Req::get(&uri).bearer(&admin)).await;
    assert_eq!(r.json["state"], "idle");
    assert_eq!(r.json["last_finished"], 1_005);
    assert_eq!(r.json["last_error"], json!(null));
    assert_eq!(r.json["last_summary"]["new_works"], 5);
    assert_eq!(r.json["last_summary"]["new_files"], 6);
    assert_eq!(r.json["last_summary"]["errors"], 0);

    board.start(id, 2_000);
    board.finish(id, 2_001, Err("library folder /x cannot be scanned".into()));
    let r = app.send(Req::get(&uri).bearer(&admin)).await;
    assert_eq!(r.json["last_error"], "library folder /x cannot be scanned");
    assert_eq!(
        r.json["last_summary"]["new_works"], 5,
        "the last good summary stays"
    );

    let r = app
        .send(Req::get("/api/v1/libraries/999/scan").bearer(&admin))
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
}

#[tokio::test]
async fn a_symlink_to_a_library_folder_is_the_same_library_root() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let (books, other, links) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let sub = books.path().join("sci-fi");
    std::fs::create_dir(&sub).unwrap();
    let books2 = links.path().join("books2");
    let sci = links.path().join("sci");
    let to_other = links.path().join("elsewhere");
    std::os::unix::fs::symlink(books.path(), &books2).unwrap();
    std::os::unix::fs::symlink(&sub, &sci).unwrap();
    std::os::unix::fs::symlink(other.path(), &to_other).unwrap();
    let create = |root: &std::path::Path| {
        app.send(
            Req::post("/api/v1/libraries")
                .bearer(&admin)
                .json(json!({"name": "L", "root": root.to_str().unwrap()})),
        )
    };

    let first = create(&books2).await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.json);
    assert_eq!(
        first.json["root"],
        std::fs::canonicalize(books.path())
            .unwrap()
            .to_str()
            .unwrap(),
        "stored as the real folder, not the link"
    );
    let same = create(books.path()).await;
    assert_eq!(
        (same.status, same.error_code()),
        (StatusCode::CONFLICT, "root_in_use"),
        "the real folder is the library behind the link"
    );
    let inside = create(&sci).await;
    assert_eq!(
        (inside.status, inside.error_code()),
        (StatusCode::CONFLICT, "root_overlaps"),
        "a link into a subfolder nests"
    );
    let fine = create(&to_other).await;
    assert_eq!(fine.status, StatusCode::CREATED);
    let id = fine.json["id"].as_i64().unwrap();

    // Moving a library onto a link to another one's folder is refused as well.
    let r = app
        .send(
            Req::new(
                axum::http::Method::PATCH,
                &format!("/api/v1/libraries/{id}"),
            )
            .bearer(&admin)
            .json(json!({"root": books2.to_str().unwrap()})),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "root_in_use")
    );
}

#[tokio::test]
async fn the_config_folder_cannot_be_a_library() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let covers = app.config.path().join("covers");
    std::fs::create_dir_all(&covers).unwrap();
    let link = tempfile::tempdir().unwrap();
    let link = link.path().join("cfg");
    std::os::unix::fs::symlink(app.config.path(), &link).unwrap();
    let parent = app.config.path().parent().unwrap().to_owned();

    for root in [app.config.path(), covers.as_path(), link.as_path(), &parent] {
        let r = app
            .send(
                Req::post("/api/v1/libraries")
                    .bearer(&admin)
                    .json(json!({"name": "L", "root": root.to_str().unwrap()})),
            )
            .await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::BAD_REQUEST, "invalid_root"),
            "{}",
            root.display()
        );
    }
    assert!(db::libraries::list(app.db()).await.unwrap().is_empty());

    // An existing library cannot be moved there either.
    let ok = tempfile::tempdir().unwrap();
    let created = app
        .send(
            Req::post("/api/v1/libraries")
                .bearer(&admin)
                .json(json!({"name": "L", "root": dir_str(&ok)})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let id = created.json["id"].as_i64().unwrap();
    let r = app
        .send(
            Req::new(
                axum::http::Method::PATCH,
                &format!("/api/v1/libraries/{id}"),
            )
            .bearer(&admin)
            .json(json!({"root": covers.to_str().unwrap()})),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_root")
    );
}

#[tokio::test]
async fn any_user_can_list_the_library_summaries_but_never_sees_the_folders() {
    let lib = Library::new().await;
    // A second, empty library with a hint.
    let other = tempfile::tempdir().unwrap();
    db::libraries::create(
        lib.app.db(),
        "Audio",
        other.path().to_str().unwrap(),
        Some(db::LibraryKind::Audiobooks),
    )
    .await
    .unwrap();
    // Two works in the first library (one of them with two formats), none in the second.
    let (a, b) = (lib.work("A", "X").await, lib.work("B", "Y").await);
    lib.item(a, db::ItemKind::Epub, "A", &[("A/a.epub", 1)])
        .await;
    lib.item(a, db::ItemKind::Pdf, "A.pdf", &[("A/a.pdf", 1)])
        .await;
    lib.item(b, db::ItemKind::Epub, "B", &[("B/b.epub", 1)])
        .await;

    let anonymous = lib.app.send(Req::get("/api/v1/libraries/summary")).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);

    let r = lib.get("/api/v1/libraries/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let list = r.json.as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["id"], lib.library_id);
    assert_eq!(list[0]["name"], "Books");
    assert_eq!(list[0]["kind_hint"], serde_json::Value::Null);
    assert_eq!(list[0]["work_count"], 2, "works, not items");
    assert_eq!(list[1]["name"], "Audio");
    assert_eq!(list[1]["kind_hint"], "audiobooks");
    assert_eq!(list[1]["work_count"], 0);
    let text = String::from_utf8_lossy(&r.body);
    assert!(
        !text.contains("root") && !text.contains(other.path().to_str().unwrap()),
        "no folders in {text}"
    );

    // The same number the works list gives for that library.
    let works = lib
        .get(&format!("/api/v1/works?library_id={}", lib.library_id))
        .await;
    assert_eq!(works.json["total"], 2);

    // The admin-only list is still admin-only.
    let admin_only = lib.get("/api/v1/libraries").await;
    assert_eq!(admin_only.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_full_scan_can_be_asked_for() {
    let db = db::Db::open_in_memory().await.unwrap();
    let board = Arc::new(ScanBoard::new());
    let (trigger, mut queue) = ChannelScanTrigger::new(board.clone());
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::new(db)
        .with_config_dir(dir.path())
        .with_scan_board(board.clone())
        .with_scan_trigger(Arc::new(trigger));
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    let books = tempfile::tempdir().unwrap();
    let id = db::libraries::create(app.db(), "B", books.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;

    for (query, full) in [("", false), ("?full=false", false), ("?full=true", true)] {
        let r = app
            .send(Req::post(&format!("/api/v1/libraries/{id}/scan{query}")).bearer(&admin))
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{query}");
        assert_eq!(queue.try_recv(), Ok(id));
        assert_eq!(board.start(id, 1), full, "{query}");
        board.finish(id, 2, Ok(Default::default()));
    }
    let r = app
        .send(Req::post(&format!("/api/v1/libraries/{id}/scan?full=maybe")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_inbox_lists_files_set_aside_and_an_admin_can_retry_one() {
    let db = db::Db::open_in_memory().await.unwrap();
    let recorder = Arc::new(Recorder::default());
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::new(db)
        .with_config_dir(dir.path())
        .with_scan_trigger(recorder.clone());
    let app = App::from_state(state, dir);
    let admin = app.setup_admin().await;
    let books = tempfile::tempdir().unwrap();
    let library = db::libraries::create(app.db(), "Books", books.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    db::quarantine::add(
        app.db(),
        library,
        b"Author/bad.pdf",
        db::quarantine::Reason::Crashed,
        100,
    )
    .await
    .unwrap();
    db::quarantine::add(
        app.db(),
        library,
        b"loop.cbr",
        db::quarantine::Reason::TimedOut,
        200,
    )
    .await
    .unwrap();

    let r = app.send(Req::get("/api/v1/inbox").bearer(&admin)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["total"], 0, "not works that need a person to match");
    let list = r.json["quarantined"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["path"], "loop.cbr");
    assert_eq!(list[0]["reason"], "timed_out");
    assert_eq!(list[1]["library"], "Books");
    assert_eq!(list[1]["reason"], "crashed_scanner");
    assert_eq!(list[1]["message"], "crashed the scanner");

    let entry = list[1]["id"].as_i64().unwrap();
    let uri = format!("/api/v1/quarantine/{entry}/retry");
    let r = app.send(Req::post(&uri).bearer(&admin)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(r.json["library_id"], library);
    assert_eq!(*recorder.0.lock().unwrap(), [library]);
    let r = app.send(Req::get("/api/v1/inbox").bearer(&admin)).await;
    assert_eq!(r.json["quarantined"].as_array().unwrap().len(), 1);

    let r = app.send(Req::post(&uri).bearer(&admin)).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
}
