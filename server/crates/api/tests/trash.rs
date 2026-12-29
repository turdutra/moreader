//! Deleting books over HTTP (ADR 0030): who may, what everybody sees, and what the trash lists.

mod common;

use std::sync::Arc;
use std::sync::Mutex;

use api::{AppState, ScanTrigger};
use axum::http::StatusCode;
use common::{App, Library, Req, Res, test_config};
use db::ItemKind;
use serde_json::{Value, json};

const EPUB: &[u8] = b"PK the epub";
const PDF: &[u8] = b"%PDF the pdf";

struct Rig {
    lib: Library,
    work: i64,
    epub: i64,
    pdf: i64,
}

impl Rig {
    /// A book as EPUB and PDF, in a library that allows deleting.
    async fn new() -> Self {
        let lib = Library::new().await;
        lib.write("Dune/dune.epub", EPUB);
        lib.write("Dune/dune.pdf", PDF);
        let work = lib.work("Dune", "Frank Herbert").await;
        let mut ids = Vec::new();
        for (kind, path, bytes) in [
            (ItemKind::Epub, "Dune/dune.epub", EPUB),
            (ItemKind::Pdf, "Dune/dune.pdf", PDF),
        ] {
            let files = [(path, bytes.len() as i64)];
            ids.push(lib.item(work, kind, path, &files).await.0);
        }
        let rig = Self {
            lib,
            work,
            epub: ids[0],
            pdf: ids[1],
        };
        let r = rig.allow(true).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        assert_eq!(r.json["allow_delete"], true);
        rig
    }

    async fn allow(&self, yes: bool) -> Res {
        let uri = format!("/api/v1/libraries/{}", self.lib.library_id);
        self.admin(Req::patch(&uri).json(json!({"allow_delete": yes})))
            .await
    }

    async fn admin(&self, req: Req) -> Res {
        self.lib.app.send(req.bearer(&self.lib.admin)).await
    }

    async fn delete(&self, items: Value) -> Res {
        self.admin(Req::post("/api/v1/trash").json(json!({"item_ids": items})))
            .await
    }

    async fn trash(&self) -> Value {
        let r = self.admin(Req::get("/api/v1/trash")).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        r.json
    }

    async fn total(&self) -> i64 {
        self.lib.get("/api/v1/works").await.json["total"]
            .as_i64()
            .unwrap()
    }

    fn there(&self, path: &str) -> bool {
        self.lib.dir.path().join(path).exists()
    }
}

#[tokio::test]
async fn deleting_is_off_until_an_admin_allows_it() {
    let rig = Rig::new().await;
    rig.allow(false).await;
    let uri = format!("/api/v1/works/{}", rig.work);
    let deletable = |r: &Res| {
        let items = r.json["items"].as_array().unwrap().clone();
        items.iter().all(|i| i["deletable"] == true)
    };
    assert!(!deletable(&rig.admin(Req::get(&uri)).await));
    let r = rig.delete(json!([rig.epub])).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "delete_not_allowed")
    );
    assert!(rig.there("Dune/dune.epub"));

    rig.allow(true).await;
    assert!(deletable(&rig.admin(Req::get(&uri)).await));
    let as_user = rig.lib.get(&uri).await;
    assert_eq!(as_user.json["items"][0]["deletable"], false);
    // A patch of something else leaves it on.
    let library = format!("/api/v1/libraries/{}", rig.lib.library_id);
    let r = rig
        .admin(Req::patch(&library).json(json!({"name": "New name"})))
        .await;
    assert_eq!(r.json["allow_delete"], true);
}

#[tokio::test]
async fn a_folder_that_is_not_there_cannot_be_allowed() {
    let lib = Library::new().await;
    let gone = db::libraries::create(lib.app.db(), "Gone", "/definitely/not/here", None)
        .await
        .unwrap();
    let r = lib
        .app
        .send(
            Req::patch(&format!("/api/v1/libraries/{}", gone.id))
                .bearer(&lib.admin)
                .json(json!({"allow_delete": true})),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "library_unavailable")
    );
}

#[tokio::test]
async fn one_format_is_deleted_and_restored() {
    let rig = Rig::new().await;
    let r = rig.delete(json!([rig.pdf])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let entry = &r.json["entries"][0];
    assert_eq!(entry["title"], "Dune");
    assert_eq!(entry["kind"], "pdf");
    assert_eq!(entry["library"], "Books");
    assert_eq!(entry["deleted_by"], "admin");
    assert_eq!(entry["can_change"], true);
    assert_eq!(
        entry["files"],
        json!([{"path": "Dune/dune.pdf", "size": PDF.len()}])
    );
    assert_eq!(
        entry["expires_at"].as_i64().unwrap() - entry["deleted_at"].as_i64().unwrap(),
        30 * 24 * 3600
    );
    assert!(!rig.there("Dune/dune.pdf") && rig.there("Dune/dune.epub"));

    // The book is still there, without that format, for everybody.
    for token in [&rig.lib.admin, &rig.lib.user] {
        let get = |uri: String| rig.lib.app.send(Req::get(&uri).bearer(token));
        let r = get(format!("/api/v1/works/{}", rig.work)).await;
        assert_eq!(r.json["items"].as_array().unwrap().len(), 1);
        let r = get(format!("/api/v1/items/{}", rig.pdf)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
        let r = get(format!("/api/v1/items/{}/files", rig.pdf)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
        let r = get("/api/v1/works?kind=pdf".into()).await;
        assert_eq!(r.json["total"], 0);
    }
    assert_eq!(rig.total().await, 1);

    let id = entry["id"].as_i64().unwrap();
    let r = rig
        .admin(Req::post(&format!("/api/v1/trash/{id}/restore")))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json, json!({"work_id": rig.work, "item_id": rig.pdf}));
    assert!(rig.there("Dune/dune.pdf"));
    assert_eq!(rig.trash().await, json!({"entries": [], "total_size": 0}));
    let r = rig.lib.get(&format!("/api/v1/works/{}", rig.work)).await;
    assert_eq!(r.json["items"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_whole_book_disappears_but_stays_in_the_journal() {
    let rig = Rig::new().await;
    let lib = &rig.lib;
    let user = |req: Req| lib.app.send(req.bearer(&lib.user));
    let review = format!("/api/v1/works/{}/review", rig.work);
    let r = user(Req::put(&review).json(json!({"rating_half_stars": 9, "body": "Sand."}))).await;
    assert!(r.status.is_success(), "{:?}", r.json);
    let r = user(
        Req::post(&format!("/api/v1/works/{}/reads", rig.work))
            .json(json!({"status": "finished", "finished_on": "2026-05-05"})),
    )
    .await;
    assert!(r.status.is_success(), "{:?}", r.json);
    let r = user(
        Req::post(&format!("/api/v1/items/{}/clippings", rig.pdf))
            .json(json!({"kind": "page", "page_index": 0, "note": "first page"})),
    )
    .await;
    assert!(r.status.is_success(), "{:?}", r.json);
    let clipping = r.json["id"].as_str().unwrap().to_owned();

    let r = rig.delete(json!([rig.epub, rig.pdf, rig.epub])).await;
    assert_eq!(r.json["entries"].as_array().unwrap().len(), 2);
    assert_eq!(rig.total().await, 0);
    for uri in [
        format!("/api/v1/works/{}", rig.work),
        format!("/api/v1/items/{}/files", rig.epub),
    ] {
        assert_eq!(lib.get(&uri).await.status, StatusCode::NOT_FOUND, "{uri}");
        let r = rig.admin(Req::get(&uri)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "admins too: {uri}");
    }

    let journal = lib.get("/api/v1/me/journal").await;
    let work = &journal.json["items"][0]["work"];
    assert_eq!(
        (&work["title"], &work["gone"]),
        (&json!("Dune"), &json!(true))
    );
    assert_eq!(lib.get(&review).await.json["body"], "Sand.");
    let r = lib
        .get(&format!("/api/v1/works/{}/clippings", rig.work))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let text = String::from_utf8_lossy(&r.body).into_owned();
    assert!(text.contains("first page"), "{text}");
    assert!(text.contains("\"item_id\":null"), "nowhere to open: {text}");
    // Offline devices are not told that anything was deleted.
    let changes = lib.get("/api/v1/me/changes?since=0").await;
    assert!(String::from_utf8_lossy(&changes.body).contains(&clipping));

    // Emptied: the same, for good.
    let r = rig.admin(Req::delete("/api/v1/trash")).await;
    assert_eq!(r.json, json!({"deleted": 2, "kept": 0}), "{:?}", r.status);
    assert!(!rig.there(".moreader-trash"));
    let journal = lib.get("/api/v1/me/journal").await;
    assert_eq!(journal.json["items"][0]["work"]["gone"], true);
    assert_eq!(lib.get(&review).await.json["body"], "Sand.");
}

#[tokio::test]
async fn one_entry_is_deleted_for_good() {
    let rig = Rig::new().await;
    let r = rig.delete(json!([rig.epub])).await;
    let id = r.json["entries"][0]["id"].as_i64().unwrap();
    rig.allow(false).await;
    assert_eq!(rig.trash().await["entries"][0]["can_change"], false);
    let uri = format!("/api/v1/trash/{id}");
    let r = rig.admin(Req::delete(&uri)).await;
    assert_eq!(r.error_code(), "delete_not_allowed");
    let r = rig.admin(Req::delete("/api/v1/trash")).await;
    assert_eq!(r.json, json!({"deleted": 0, "kept": 1}));
    rig.allow(true).await;
    assert_eq!(
        rig.admin(Req::delete(&uri)).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        rig.admin(Req::delete(&uri)).await.status,
        StatusCode::NOT_FOUND
    );
    let r = rig.admin(Req::post(&format!("{uri}/restore"))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(rig.total().await, 1, "the PDF is left");
}

#[tokio::test]
async fn bad_requests_delete_nothing() {
    let rig = Rig::new().await;
    for (items, status, code) in [
        (json!([]), StatusCode::BAD_REQUEST, "invalid_items"),
        (
            json!((1..=101).collect::<Vec<_>>()),
            StatusCode::BAD_REQUEST,
            "invalid_items",
        ),
        (json!([rig.epub, 9999]), StatusCode::NOT_FOUND, "not_found"),
    ] {
        let r = rig.delete(items).await;
        assert_eq!((r.status, r.error_code()), (status, code));
    }
    assert!(rig.there("Dune/dune.epub"));
    // A cookie alone (another site's form) is not enough.
    let r = rig
        .lib
        .app
        .send(
            Req::post("/api/v1/trash")
                .cookie(&rig.lib.admin)
                .json(json!({"item_ids": [rig.epub]})),
        )
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
    assert!(rig.there("Dune/dune.epub"));
}

#[tokio::test]
async fn a_comic_that_is_a_folder_is_not_deleted() {
    let rig = Rig::new().await;
    rig.lib.write("Comic/1.png", b"1");
    rig.lib.write("Comic/2.png", b"2");
    let work = rig.lib.work("Comic", "Ann").await;
    let (item, _) = rig
        .lib
        .item(work, ItemKind::Comic, "Comic", &[("Comic", 2)])
        .await;
    let r = rig.admin(Req::get(&format!("/api/v1/works/{work}"))).await;
    assert_eq!(r.json["items"][0]["deletable"], false);
    let r = rig.delete(json!([item])).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "is_a_folder")
    );
    assert!(rig.there("Comic/2.png"));
}

#[tokio::test]
async fn a_library_with_something_in_its_trash_is_not_deleted() {
    let rig = Rig::new().await;
    rig.delete(json!([rig.epub, rig.pdf])).await;
    let uri = format!("/api/v1/libraries/{}", rig.lib.library_id);
    let r = rig.admin(Req::delete(&uri)).await;
    assert_eq!(r.error_code(), "library_not_empty");
    rig.admin(Req::delete("/api/v1/trash")).await;
    let r = rig.admin(Req::delete(&uri)).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
}

#[derive(Default)]
struct Requests(Mutex<Vec<i64>>);

impl ScanTrigger for Requests {
    fn request_scan(&self, library_id: i64) {
        self.0.lock().unwrap().push(library_id);
    }
}

#[tokio::test]
async fn it_waits_for_a_scan_and_a_restore_asks_for_one() {
    let db = db::Db::open_in_memory().await.unwrap();
    let config = tempfile::tempdir().unwrap();
    let scans = Arc::new(tokio::sync::Mutex::new(()));
    let requests = Arc::new(Requests::default());
    let state = AppState::with_config(db, test_config())
        .with_config_dir(config.path())
        .with_scan_lock(scans.clone())
        .with_scan_trigger(requests.clone());
    let app = App::from_state(state, config);
    let admin = app.setup_admin().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.epub"), EPUB).unwrap();
    let library = db::libraries::create(app.db(), "L", dir.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    let lib = Library {
        user: admin.clone(),
        app,
        admin,
        dir,
        library_id: library,
    };
    let work = lib.work("A", "Ann").await;
    let files = [("a.epub", EPUB.len() as i64)];
    let (item, _) = lib.item(work, ItemKind::Epub, "a.epub", &files).await;
    let rig = Rig {
        lib,
        work,
        epub: item,
        pdf: item,
    };
    rig.allow(true).await;

    let scanning = scans.lock().await;
    let r = rig.delete(json!([item])).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "scan_running")
    );
    drop(scanning);
    let r = rig.delete(json!([item])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert!(scans.try_lock().is_ok(), "released");
    assert!(requests.0.lock().unwrap().is_empty());

    let id = &r.json["entries"][0]["id"];
    rig.admin(Req::post(&format!("/api/v1/trash/{id}/restore")))
        .await;
    assert_eq!(*requests.0.lock().unwrap(), [library]);
}

#[tokio::test]
async fn no_catalogue_shows_what_is_in_the_trash() {
    let rig = Rig::new().await;
    let lib = &rig.lib;
    let db = lib.app.db();
    // A series and a folder with the book, and another book that stays.
    let series = db::works::series_get_or_create(db, "Dune Saga")
        .await
        .unwrap();
    sqlx::query("UPDATE works SET series_id = ?, series_index = 1 WHERE id = ?")
        .bind(series)
        .bind(rig.work)
        .execute(db.pool())
        .await
        .unwrap();
    let folder = lib
        .app
        .send(Req::post("/api/v1/collections").bearer(&lib.user).json(
            json!({"name": "Mine", "kind": "folder", "ordered": false, "visibility": "private"}),
        ))
        .await;
    let folder = folder.json["id"].as_i64().unwrap();
    let r = lib
        .app
        .send(
            Req::post(&format!("/api/v1/collections/{folder}/works"))
                .bearer(&lib.user)
                .json(json!({"work_ids": [rig.work]})),
        )
        .await;
    assert!(r.status.is_success(), "{:?}", r.json);
    let (_, opds) = lib.app.app_password(&lib.user, "reader", "any").await;

    let api = [
        "/api/v1/works?include_hidden=true".to_owned(),
        "/api/v1/works?q=dune".into(),
        "/api/v1/works/ids".into(),
        "/api/v1/series".into(),
        "/api/v1/libraries/summary".into(),
        format!("/api/v1/collections/{folder}/works"),
    ];
    let feeds = [
        "/opds/new",
        "/opds/authors",
        "/opds/series",
        "/opds/search?q=dune",
    ];
    let seen = async || {
        let mut found = Vec::new();
        for uri in &api {
            let r = lib.get(uri).await;
            assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
            let text = String::from_utf8_lossy(&r.body).into_owned();
            if text.contains("Dune")
                || text.contains("\"total\":1")
                || text.contains("\"work_count\":1")
            {
                found.push(uri.clone());
            }
        }
        for uri in feeds {
            let r = lib.app.send(Req::get(uri).basic("reader", &opds)).await;
            assert_eq!(r.status, StatusCode::OK, "{uri}");
            let text = String::from_utf8_lossy(&r.body).into_owned();
            // The search feed repeats the words that were searched, in small letters.
            if text.contains("Dune") || text.contains("Herbert") {
                found.push(uri.to_owned());
            }
        }
        found
    };
    assert_eq!(seen().await.len(), 10, "each of them shows the book");

    // One format is left: the book is still there.
    let r = rig.delete(json!([rig.pdf])).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(seen().await.len(), 10);
    // It cannot be split from itself, and the one in the trash cannot be split off.
    for (item, status) in [
        (rig.epub, StatusCode::CONFLICT),
        (rig.pdf, StatusCode::NOT_FOUND),
    ] {
        let r = rig
            .admin(Req::post(&format!("/api/v1/items/{item}/split")))
            .await;
        assert_eq!(r.status, status, "{:?}", r.json);
    }

    rig.delete(json!([rig.epub])).await;
    assert_eq!(seen().await, Vec::<String>::new());
}

#[tokio::test]
async fn deleted_items_are_told_to_who_could_see_them() {
    let rig = Rig::new().await;
    let lib = &rig.lib;
    let ask = async |token: &str| {
        let r = lib
            .app
            .send(
                Req::post("/api/v1/items/deleted")
                    .bearer(token)
                    .json(json!({"item_ids": [rig.pdf, rig.epub, 9999]})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        r.json["item_ids"].clone()
    };
    // Someone without this library, and someone below the age rating of the book.
    lib.app.create_user(&lib.admin, "outsider", "user").await;
    lib.app.create_user(&lib.admin, "kid", "user").await;
    let users = rig.admin(Req::get("/api/v1/users")).await.json;
    let restrict = async |name: &str, body: Value| {
        let user = users
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["username"] == name)
            .unwrap();
        let uri = format!("/api/v1/users/{}", user["id"]);
        let r = rig.admin(Req::patch(&uri).json(body)).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        lib.app.token(name, "phone").await
    };
    let outsider = restrict(
        "outsider",
        json!({"library_access": "some", "library_ids": []}),
    )
    .await;
    let kid = restrict("kid", json!({"max_age_rating": "Teen"})).await;
    sqlx::query("UPDATE works SET age_rating = 'Mature 17+' WHERE id = ?")
        .bind(rig.work)
        .execute(lib.app.db().pool())
        .await
        .unwrap();

    assert_eq!(ask(&lib.user).await, json!([]), "both are there");
    let r = rig.delete(json!([rig.pdf])).await;
    let entry = r.json["entries"][0]["id"].as_i64().unwrap();
    // In the trash, and then gone for good.
    for _ in 0..2 {
        assert_eq!(ask(&lib.user).await, json!([rig.pdf]));
        assert_eq!(ask(&lib.admin).await, json!([rig.pdf]));
        assert_eq!(ask(&outsider).await, json!([]));
        assert_eq!(ask(&kid).await, json!([]));
        rig.admin(Req::delete(&format!("/api/v1/trash/{entry}")))
            .await;
    }
    rig.delete(json!([rig.epub])).await;
    rig.admin(Req::delete("/api/v1/trash")).await;
    assert_eq!(ask(&lib.user).await, json!([rig.epub, rig.pdf]));

    // Their ids are not given to another book.
    let work = lib.work("Another", "Ann").await;
    let (item, _) = lib
        .item(work, ItemKind::Epub, "other.epub", &[("other.epub", 1)])
        .await;
    assert!(item > rig.epub.max(rig.pdf), "{item}");

    let too_many: Vec<i64> = (1..=501).collect();
    let r = lib
        .app
        .send(
            Req::post("/api/v1/items/deleted")
                .bearer(&lib.user)
                .json(json!({"item_ids": too_many})),
        )
        .await;
    assert_eq!(r.error_code(), "invalid_items");
}
