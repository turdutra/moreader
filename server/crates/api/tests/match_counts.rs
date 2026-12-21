//! The counts on the series and folder lists (ADR 0023, "API"): how many works each has, how
//! many match the chips of the works list, and how many the user finished.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;
use serde_json::{Value, json};

struct Shelf {
    lib: Library,
    /// Volumes 1 (EPUB, finished), 2 (EPUB and audiobook) and 3 (audiobook) of the series.
    works: [i64; 3],
    items: Vec<i64>,
    folder: i64,
    smart: i64,
}

async fn item(lib: &Library, work: i64, kind: ItemKind, name: &str) -> i64 {
    lib.item(work, kind, name, &[(name, 1)]).await.0
}

async fn shelf() -> Shelf {
    let lib = Library::new().await;
    let db = lib.app.db().clone();
    let series = db::works::series_get_or_create(&db, "Saga").await.unwrap();
    let mut works = [0; 3];
    for (i, work) in works.iter_mut().enumerate() {
        *work = lib.work(&format!("Saga {}", i + 1), "A Writer").await;
        sqlx::query("UPDATE works SET series_id = ?, series_index = ? WHERE id = ?")
            .bind(series)
            .bind(i as i64 + 1)
            .bind(*work)
            .execute(db.pool())
            .await
            .unwrap();
    }
    let items = vec![
        item(&lib, works[0], ItemKind::Epub, "1.epub").await,
        item(&lib, works[1], ItemKind::Epub, "2.epub").await,
        item(&lib, works[1], ItemKind::Audio, "2.mp3").await,
        item(&lib, works[2], ItemKind::Audio, "3.mp3").await,
    ];
    let mut shelf = Shelf {
        lib,
        works,
        items,
        folder: 0,
        smart: 0,
    };
    shelf.folder = shelf
        .create("/api/v1/collections", json!({"name": "All of it"}))
        .await;
    let r = shelf
        .lib
        .app
        .send(
            Req::post(&format!("/api/v1/collections/{}/works", shelf.folder))
                .bearer(&shelf.lib.user)
                .json(json!({"work_ids": works})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    // Smart: what is an audiobook.
    shelf.smart = shelf
        .create(
            "/api/v1/collections",
            json!({"name": "Heard", "kind": "smart", "filter": {"all": [{"kind": "audio"}]}}),
        )
        .await;
    shelf
        .create(
            &format!("/api/v1/works/{}/reads", works[0]),
            json!({"status": "finished", "finished_on": "2025-01-01"}),
        )
        .await;
    shelf
}

impl Shelf {
    async fn create(&self, uri: &str, body: Value) -> i64 {
        let r = self
            .lib
            .app
            .send(Req::post(uri).bearer(&self.lib.user).json(body))
            .await;
        assert_eq!(r.status, StatusCode::CREATED, "{uri}: {:?}", r.json);
        r.json["id"].as_i64().unwrap()
    }

    /// `(work_count, matching_count, finished_count)` of the one series listed, if it is.
    async fn series(&self, query: &str) -> Option<(i64, i64, i64)> {
        let r = self.lib.get(&format!("/api/v1/series?{query}")).await;
        assert_eq!(r.status, StatusCode::OK, "{query}: {:?}", r.json);
        let items = r.json["items"].as_array().unwrap();
        assert_eq!(r.json["total"], items.len(), "{query}");
        items.first().map(|s| {
            let n = |k: &str| s[k].as_i64().unwrap();
            (n("work_count"), n("matching_count"), n("finished_count"))
        })
    }

    /// The counts of a folder in the list.
    async fn folder(&self, id: i64, query: &str) -> (Value, Value, Value) {
        let r = self.lib.get(&format!("/api/v1/collections?{query}")).await;
        assert_eq!(r.status, StatusCode::OK, "{query}: {:?}", r.json);
        let found = r
            .json
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("folder {id} is not listed for {query}"))
            .clone();
        (
            found["work_count"].clone(),
            found["matching_count"].clone(),
            found["finished_count"].clone(),
        )
    }

    async fn folders(&self, query: &str) -> [(Value, Value, Value); 2] {
        [
            self.folder(self.folder, query).await,
            self.folder(self.smart, query).await,
        ]
    }
}

fn counts(work: i64, matching: i64, finished: i64) -> (Value, Value, Value) {
    (json!(work), json!(matching), json!(finished))
}

/// `filter=` for the "Ebooks" chip.
const EBOOKS: &str = "filter=%7B%22kind%22%3A%5B%22epub%22%2C%22mobi%22%5D%7D";

#[tokio::test]
async fn series_and_folders_count_what_the_chips_match() {
    let s = shelf().await;
    assert_eq!(s.series("").await, Some((3, 3, 1)));
    assert_eq!(s.series("kind=audio").await, Some((3, 2, 1)));
    assert_eq!(s.series(EBOOKS).await, Some((3, 2, 1)));
    assert_eq!(s.series("kind=pdf").await, None, "nothing matches");
    let library = format!("library_id={}", s.lib.library_id);
    assert_eq!(s.series(&library).await, Some((3, 3, 1)));
    // Both at once: the same work must be both.
    assert_eq!(
        s.series(&format!("kind=audio&{EBOOKS}")).await,
        Some((3, 1, 1))
    );

    // Without counts the folder list is as it was.
    assert_eq!(
        s.folders("").await,
        [
            (json!(3), Value::Null, Value::Null),
            (Value::Null, Value::Null, Value::Null)
        ]
    );
    assert_eq!(
        s.folders("counts=true").await,
        [counts(3, 3, 1), counts(2, 2, 0)]
    );
    assert_eq!(
        s.folders("kind=audio").await,
        [counts(3, 2, 1), counts(2, 2, 0)]
    );
    assert_eq!(s.folders(EBOOKS).await, [counts(3, 2, 1), counts(2, 1, 0)]);
    // Every folder stays, also with nothing to show.
    assert_eq!(
        s.folders("kind=pdf").await,
        [counts(3, 0, 1), counts(2, 0, 0)]
    );
    assert_eq!(
        s.folders(&library).await,
        [counts(3, 3, 1), counts(2, 2, 0)]
    );

    for uri in ["/api/v1/series", "/api/v1/collections"] {
        let r = s
            .lib
            .get(&format!("{uri}?filter=%7B%22nope%22%3A1%7D"))
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{uri}: {:?}", r.json);
        assert_eq!(r.error_code(), "invalid_filter", "{uri}");
    }
}

#[tokio::test]
async fn counts_leave_out_hidden_works_unless_asked() {
    let s = shelf().await;
    let r = s
        .lib
        .app
        .send(
            Req::post("/api/v1/me/hidden")
                .bearer(&s.lib.user)
                .json(json!({"work_ids": [s.works[0]]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(s.series("").await, Some((2, 2, 0)));
    assert_eq!(s.series("include_hidden=true").await, Some((3, 3, 1)));
    assert_eq!(s.series(EBOOKS).await, Some((2, 1, 0)));
    assert_eq!(
        s.folders("counts=true").await,
        [counts(2, 2, 0), counts(2, 2, 0)]
    );
    assert_eq!(
        s.folders("counts=true&include_hidden=true").await,
        [counts(3, 3, 1), counts(2, 2, 0)]
    );
}

#[tokio::test]
async fn counts_leave_out_what_a_restricted_user_cannot_see() {
    let s = shelf().await;
    // Volume 3 is rated for adults.
    sqlx::query("UPDATE works SET age_rating = 'R18+' WHERE id = ?")
        .bind(s.works[2])
        .execute(s.lib.app.db().pool())
        .await
        .unwrap();
    let user = db::users::find_by_username(s.lib.app.db(), "reader")
        .await
        .unwrap()
        .unwrap()
        .id;
    let restrict = |body: Value| {
        Req::patch(&format!("/api/v1/users/{user}"))
            .bearer(&s.lib.admin)
            .json(body)
    };
    let r = s
        .lib
        .app
        .send(restrict(
            json!({"max_age_rating": "Teen", "allow_unrated": true}),
        ))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(s.series("").await, Some((2, 2, 1)));
    assert_eq!(s.series("kind=audio").await, Some((2, 1, 1)));
    assert_eq!(
        s.folders("counts=true").await,
        [counts(2, 2, 1), counts(1, 1, 0)]
    );

    let r = s
        .lib
        .app
        .send(restrict(
            json!({"library_access": "some", "library_ids": []}),
        ))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(s.series("").await, None);
    assert_eq!(
        s.folders("counts=true").await,
        [counts(0, 0, 0), counts(0, 0, 0)]
    );
}

#[tokio::test]
async fn counts_leave_out_gone_works() {
    let s = shelf().await;
    // Volume 1 was read, so the purge keeps it as a gone work, still in the series and folder.
    let db = s.lib.app.db();
    db::items::mark_item_missing(db, s.items[0], 1_000)
        .await
        .unwrap();
    let purged = db::items::purge_missing(db, 2_000).await.unwrap();
    assert_eq!((purged.items, purged.works), (1, 0));
    assert_eq!(s.series("").await, Some((2, 2, 0)));
    assert_eq!(s.series("include_hidden=true").await, Some((2, 2, 0)));
    assert_eq!(
        s.folders("counts=true").await,
        [counts(2, 2, 0), counts(2, 2, 0)]
    );
}

/// More smart folders than one query takes: each still gets its own numbers.
#[tokio::test]
async fn many_smart_folders_are_each_counted() {
    let s = shelf().await;
    let mut made = Vec::new();
    for i in 0..60 {
        let kind = if i % 2 == 0 { "audio" } else { "pdf" };
        made.push((
            s.create(
                "/api/v1/collections",
                json!({"name": format!("s{i}"), "kind": "smart", "filter": {"kind": kind}}),
            )
            .await,
            if i % 2 == 0 { 2 } else { 0 },
        ));
    }
    let r = s.lib.get("/api/v1/collections?counts=true").await;
    for (id, expected) in made {
        let found = r.json.as_array().unwrap().iter().find(|c| c["id"] == id);
        assert_eq!(found.unwrap()["work_count"], expected, "{id}");
    }
}
