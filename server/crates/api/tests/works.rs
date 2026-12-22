mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;

fn titles(json: &serde_json::Value) -> Vec<&str> {
    json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["title"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn browsing_needs_a_session() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    let (item, files) = lib
        .item(work, ItemKind::Epub, "w.epub", &[("w.epub", 1)])
        .await;
    for uri in [
        "/api/v1/works".to_owned(),
        format!("/api/v1/works/{work}"),
        format!("/api/v1/works/{work}/cover"),
        format!("/api/v1/items/{item}/files"),
        format!("/api/v1/files/{}/content", files[0]),
    ] {
        let r = lib.app.send(Req::get(&uri)).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{uri}");
        assert_eq!(r.error_code(), "unauthorized", "{uri}");
        let bad = lib.app.send(Req::get(&uri).bearer("not-a-token")).await;
        assert_eq!(bad.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn the_list_is_paged_ordered_by_title_and_counts_everything() {
    let lib = Library::new().await;
    for t in ["banana", "Cherry", "apple", "Date", "elder"] {
        let w = lib.work(t, "Someone").await;
        lib.item(w, ItemKind::Epub, &format!("{t}.epub"), &[]).await;
    }
    let r = lib.get("/api/v1/works").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["total"], 5);
    assert_eq!(
        (r.json["limit"].as_i64(), r.json["offset"].as_i64()),
        (Some(50), Some(0))
    );
    assert_eq!(
        titles(&r.json),
        ["apple", "banana", "Cherry", "Date", "elder"]
    );

    let r = lib.get("/api/v1/works?limit=2&offset=2").await;
    assert_eq!(r.json["total"], 5, "total is not the page size");
    assert_eq!(titles(&r.json), ["Cherry", "Date"]);
    assert_eq!(r.json["limit"], 2);
    assert_eq!(r.json["offset"], 2);

    let r = lib.get("/api/v1/works?limit=1000").await;
    assert_eq!(r.json["limit"], 200, "the page size is capped");
    let r = lib.get("/api/v1/works?offset=50").await;
    assert_eq!(
        (
            r.json["total"].as_i64(),
            r.json["items"].as_array().unwrap().len()
        ),
        (Some(5), 0)
    );
}

#[tokio::test]
async fn bad_query_parameters_get_the_standard_error() {
    let lib = Library::new().await;
    for uri in [
        "/api/v1/works?limit=0",
        "/api/v1/works?limit=-1",
        "/api/v1/works?offset=-1",
        "/api/v1/works?limit=abc",
        "/api/v1/works?kind=video",
        "/api/v1/works?library_id=x",
    ] {
        let r = lib.get(uri).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(r.error_code(), "invalid_request", "{uri}");
        assert!(!r.json["message"].as_str().unwrap().is_empty(), "{uri}");
    }
    let long = "a".repeat(201);
    let r = lib.get(&format!("/api/v1/works?q={long}")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = lib.get("/api/v1/works/abc").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );
}

#[tokio::test]
async fn search_matches_titles_and_authors_ignoring_case() {
    let lib = Library::new().await;
    lib.work("The Hobbit", "J. R. R. Tolkien").await;
    lib.work("Dune", "Frank Herbert").await;
    lib.work("Dune Messiah", "Frank Herbert").await;

    let q = |q: &str| format!("/api/v1/works?q={}", q.replace(' ', "%20"));
    assert_eq!(titles(&lib.get(&q("hobb")).await.json), ["The Hobbit"]);
    assert_eq!(titles(&lib.get(&q("TOLKIEN")).await.json), ["The Hobbit"]);
    let r = lib.get(&q("frank herbert")).await;
    assert_eq!(r.json["total"], 2);
    assert_eq!(titles(&r.json), ["Dune", "Dune Messiah"]);
    let r = lib.get(&q("dune messiah")).await;
    assert_eq!(titles(&r.json), ["Dune Messiah"]);
    assert_eq!(lib.get(&q("nothing")).await.json["total"], 0);
    assert_eq!(lib.get("/api/v1/works?q=").await.json["total"], 3);
    // A page of a search still reports the total of the search.
    let r = lib.get("/api/v1/works?q=frank&limit=1").await;
    assert_eq!(
        (
            r.json["total"].as_i64(),
            r.json["items"].as_array().unwrap().len()
        ),
        (Some(2), 1)
    );
}

#[tokio::test]
async fn works_can_be_filtered_by_library_and_kind() {
    let lib = Library::new().await;
    let other_dir = tempfile::tempdir().unwrap();
    let other = db::libraries::create(
        lib.app.db(),
        "Audio",
        other_dir.path().to_str().unwrap(),
        None,
    )
    .await
    .unwrap();
    let epub = lib.work("Epub only", "A").await;
    lib.item(epub, ItemKind::Epub, "e.epub", &[]).await;
    let both = lib.work("Both", "A").await;
    lib.item(both, ItemKind::Epub, "b.epub", &[]).await;
    let audio_item = db::items::NewItem {
        library_id: other.id,
        work_id: both,
        kind: ItemKind::Audio,
        root_path: "b".into(),
        duration_s: Some(10.0),
        pages: None,
        files: vec![],
    };
    db::items::insert(lib.app.db(), &audio_item).await.unwrap();

    let r = lib
        .get(&format!("/api/v1/works?library_id={}", other.id))
        .await;
    assert_eq!(titles(&r.json), ["Both"]);
    let r = lib.get("/api/v1/works?kind=audio").await;
    assert_eq!(titles(&r.json), ["Both"]);
    let r = lib.get("/api/v1/works?kind=epub").await;
    assert_eq!(titles(&r.json), ["Both", "Epub only"]);
    let r = lib
        .get(&format!(
            "/api/v1/works?kind=audio&library_id={}",
            lib.library_id
        ))
        .await;
    assert_eq!(r.json["total"], 0, "the same item must match both filters");
}

#[tokio::test]
async fn a_summary_has_the_fields_a_grid_needs() {
    let lib = Library::new().await;
    let series = db::works::series_get_or_create(lib.app.db(), "Discworld")
        .await
        .unwrap();
    let id = db::works::insert(
        lib.app.db(),
        &db::works::NewWork {
            title: "Guards! Guards!".into(),
            subtitle: Some("A Discworld novel".into()),
            series_id: Some(series),
            series_index: Some(8.0),
            language: Some("en-gb".into()),
            genres: vec!["Fiction, fantasy, epic".into()],
            authors: vec![
                db::works::NewContributor::new("Terry Pratchett", db::ContributorRole::Author),
                db::works::NewContributor::new("Nigel Planer", db::ContributorRole::Narrator),
            ],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    lib.item(id, ItemKind::Epub, "g.epub", &[("g.epub", 5)])
        .await;
    lib.item(id, ItemKind::Audio, "g", &[("g/1.mp3", 5)]).await;

    let r = lib.get("/api/v1/works").await;
    let w = &r.json["items"][0];
    assert_eq!(w["id"], id);
    assert_eq!(w["title"], "Guards! Guards!");
    assert_eq!(w["subtitle"], "A Discworld novel");
    assert_eq!(w["authors"][0]["name"], "Terry Pratchett");
    assert_eq!(w["authors"][0]["role"], "author");
    assert_eq!(w["authors"][1]["role"], "narrator");
    assert_eq!(w["series"]["name"], "Discworld");
    assert_eq!(w["series"]["index"], 8.0);
    assert_eq!(w["kinds"], serde_json::json!(["audio", "epub"]));
    assert!(w["cover_url"].is_null());
    assert_eq!(w["missing"], false);
    assert_eq!(w["genres"], serde_json::json!(["fantasy"]));
    assert_eq!(w["language"], "en-gb");
    // A change of either is seen by the clients: it moves the work's `updated_at`.
    let before = db::works::get(lib.app.db(), id)
        .await
        .unwrap()
        .unwrap()
        .work;
    let patch = db::edit::WorkPatch {
        genres: Some(vec!["horror".into()]),
        language: Some(Some("pt".into())),
        ..Default::default()
    };
    let later = before.updated_at + 100;
    db::edit::apply(lib.app.db(), id, &patch, &[], &[], later)
        .await
        .unwrap();
    let after = db::works::get(lib.app.db(), id)
        .await
        .unwrap()
        .unwrap()
        .work;
    assert_eq!(after.updated_at, later);
    let w = &lib.get("/api/v1/works").await.json["items"][0];
    assert_eq!(w["genres"], serde_json::json!(["horror"]));
    assert_eq!(w["language"], "pt");
}

#[tokio::test]
async fn work_detail_has_items_files_and_missing_flags() {
    let lib = Library::new().await;
    let series = db::works::series_get_or_create(lib.app.db(), "Dune Chronicles")
        .await
        .unwrap();
    let id = db::works::insert(
        lib.app.db(),
        &db::works::NewWork {
            title: "Dune".into(),
            description: Some("Spice".into()),
            series_id: Some(series),
            series_index: Some(1.0),
            language: Some("en".into()),
            isbn: Some("9780441172719".into()),
            asin: Some("B002ZZ".into()),
            authors: vec![db::works::NewContributor::new(
                "Frank Herbert",
                db::ContributorRole::Author,
            )],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let (epub, _) = lib
        .item(id, ItemKind::Epub, "dune.epub", &[("dune.epub", 10)])
        .await;
    let (audio, _) = lib
        .item(
            id,
            ItemKind::Audio,
            "dune",
            &[("dune/1.mp3", 1), ("dune/2.mp3", 2)],
        )
        .await;
    db::items::mark_item_missing(lib.app.db(), audio, 5)
        .await
        .unwrap();

    let r = lib.get(&format!("/api/v1/works/{id}")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let w = &r.json;
    assert_eq!(w["title"], "Dune");
    assert_eq!(w["description"], "Spice");
    assert_eq!(w["language"], "en");
    assert_eq!(w["isbn"], "9780441172719");
    assert_eq!(w["asin"], "B002ZZ");
    assert_eq!(
        w["series"],
        serde_json::json!({"id": series, "name": "Dune Chronicles", "index": 1.0})
    );
    assert_eq!(w["authors"][0]["name"], "Frank Herbert");
    assert!(w["cover_url"].is_null());
    assert!(w["created_at"].as_i64().unwrap() > 0);
    let items = w["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], epub);
    assert_eq!(items[0]["kind"], "epub");
    assert_eq!(items[0]["files_count"], 1);
    assert_eq!(items[0]["missing"], false);
    assert_eq!(items[0]["library_id"], lib.library_id);
    assert_eq!(items[1]["kind"], "audio");
    assert_eq!(items[1]["files_count"], 2);
    assert_eq!(items[1]["missing"], true);

    let r = lib.get("/api/v1/works/9999").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
}

#[tokio::test]
async fn a_work_with_only_missing_items_is_flagged_in_the_list() {
    let lib = Library::new().await;
    let w = lib.work("Gone", "A").await;
    let (item, _) = lib
        .item(w, ItemKind::Epub, "g.epub", &[("g.epub", 1)])
        .await;
    assert_eq!(
        lib.get("/api/v1/works").await.json["items"][0]["missing"],
        false
    );
    db::items::mark_item_missing(lib.app.db(), item, 1)
        .await
        .unwrap();
    assert_eq!(
        lib.get("/api/v1/works").await.json["items"][0]["missing"],
        true
    );
}
