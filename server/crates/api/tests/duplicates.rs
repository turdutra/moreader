//! Finding duplicates over HTTP (ADR 0039, 12). The comparison has its table in
//! `domain::duplicate`; who may ask is in `access.rs`.

mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;
use serde_json::{Value, json};

const AUTHOR: &str = "Ann Author";

/// A work with one file of its own; returns `(work, item)`.
async fn book(lib: &Library, title: &str, kind: ItemKind, path: &str) -> (i64, i64) {
    let work = lib.work(title, AUTHOR).await;
    let (item, _) = lib.item(work, kind, path, &[(path, 1000)]).await;
    (work, item)
}

/// Make the files of two items the same.
async fn same_content(lib: &Library, items: &[i64]) {
    for item in items {
        sqlx::query("UPDATE item_files SET fingerprint = 'same' WHERE item_id = ?")
            .bind(item)
            .execute(lib.app.db().pool())
            .await
            .unwrap();
    }
}

async fn set(lib: &Library, sql: &'static str, work: i64) {
    sqlx::query(sql)
        .bind(work)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
}

async fn send(lib: &Library, req: Req) -> Res {
    lib.app.send(req.bearer(&lib.admin)).await
}

async fn duplicates(lib: &Library) -> Value {
    let r = send(lib, Req::get("/api/v1/works/duplicates")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    r.json
}

/// The reason and the works of each group.
fn groups(page: &Value) -> Vec<(String, Vec<i64>)> {
    page["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            let works = g["works"].as_array().unwrap();
            (
                g["reason"].as_str().unwrap().to_owned(),
                works.iter().map(|w| w["id"].as_i64().unwrap()).collect(),
            )
        })
        .collect()
}

async fn different(lib: &Library, body: Value) -> Res {
    send(
        lib,
        Req::post("/api/v1/works/duplicates/different").json(body),
    )
    .await
}

#[tokio::test]
async fn groups_come_with_their_reasons_the_surest_first() {
    let lib = Library::new().await;
    // Similar: typed a little differently.
    let (a, _) = book(&lib, "The Dispossessed", ItemKind::Epub, "a.epub").await;
    let (b, _) = book(&lib, "The Disposessed", ItemKind::Epub, "b.epub").await;
    // Same ISBN, in both forms.
    let (c, _) = book(&lib, "Circe", ItemKind::Epub, "c.epub").await;
    let (d, _) = book(&lib, "Circe, a retelling", ItemKind::Pdf, "d.pdf").await;
    set(&lib, "UPDATE works SET isbn = '0306406152' WHERE id = ?", c).await;
    set(
        &lib,
        "UPDATE works SET isbn = '9780306406157' WHERE id = ?",
        d,
    )
    .await;
    // The same file under two titles.
    let (e, ei) = book(&lib, "Neuromancer", ItemKind::Epub, "e.epub").await;
    let (f, fi) = book(&lib, "scan0001", ItemKind::Epub, "f.epub").await;
    same_content(&lib, &[ei, fi]).await;
    // Never: two volumes, a hidden work, a work whose file is gone.
    book(&lib, "Saga Vol. 1", ItemKind::Epub, "g.epub").await;
    book(&lib, "Saga Vol. 2", ItemKind::Epub, "h.epub").await;
    book(&lib, "Solaris", ItemKind::Epub, "i.epub").await;
    let (hidden, _) = book(&lib, "Solaris", ItemKind::Epub, "j.epub").await;
    let r = send(
        &lib,
        Req::post("/api/v1/me/hidden").json(json!({"work_ids": [hidden]})),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    book(&lib, "Ubik", ItemKind::Epub, "k.epub").await;
    let (_, gone) = book(&lib, "Ubik", ItemKind::Epub, "l.epub").await;
    set(
        &lib,
        "UPDATE items SET missing_since = 1 WHERE id = ?",
        gone,
    )
    .await;

    let page = duplicates(&lib).await;
    assert_eq!(
        groups(&page),
        [
            ("same_file".to_owned(), vec![e, f]),
            ("same_id".to_owned(), vec![c, d]),
            ("similar".to_owned(), vec![a, b]),
        ],
        "{page}"
    );
    assert_eq!(page["total"], 3);
    let copy = &page["groups"][0]["works"][0];
    assert_eq!(copy["title"], "Neuromancer");
    assert_eq!(copy["authors"], json!([AUTHOR]));
    let item = &copy["items"][0];
    assert_eq!(item["path"], "e.epub");
    assert_eq!(item["size"], 1000);
    assert_eq!(item["library"], "Books");
    assert_eq!(item["deletable"], false);
    assert_eq!(item["same_file"], json!(ei));

    let second = send(&lib, Req::get("/api/v1/works/duplicates?limit=1&offset=1")).await;
    assert_eq!(groups(&second.json), [("same_id".to_owned(), vec![c, d])]);
    assert_eq!(second.json["total"], 3);

    // Where the library allows deleting, so does the copy.
    let allow = "UPDATE libraries SET allow_delete = 1 WHERE id = ?";
    set(&lib, allow, lib.library_id).await;
    let page = duplicates(&lib).await;
    assert_eq!(page["groups"][0]["works"][0]["items"][0]["deletable"], true);
}

/// ADR 0006: an ebook and an audiobook that linking would join are not listed; those it refused
/// are.
#[tokio::test]
async fn an_ebook_and_an_audiobook_only_when_linking_refused_them() {
    let lib = Library::new().await;
    let (a, _) = book(&lib, "Circe", ItemKind::Epub, "a.epub").await;
    let (b, _) = book(&lib, "Circe", ItemKind::Audio, "a.m4b").await;
    assert!(groups(&duplicates(&lib).await).is_empty());

    // Nearly the same title: linking wants it exact.
    let (c, _) = book(&lib, "The Dispossessed", ItemKind::Epub, "c.epub").await;
    let (d, _) = book(&lib, "The Disposessed", ItemKind::Audio, "c.m4b").await;
    let page = duplicates(&lib).await;
    assert_eq!(groups(&page), [("similar".to_owned(), vec![c, d])]);
    assert_eq!(page["groups"][0]["formats_differ"], true);
    assert!(
        !groups(&page)
            .iter()
            .any(|(_, w)| w.contains(&a) || w.contains(&b))
    );
}

#[tokio::test]
async fn what_a_person_says_is_different_stays_so() {
    let lib = Library::new().await;
    let (a, _) = book(&lib, "Circe", ItemKind::Epub, "a.epub").await;
    let (b, _) = book(&lib, "Circe", ItemKind::Epub, "b.epub").await;
    let (c, _) = book(&lib, "Circe", ItemKind::Epub, "c.epub").await;
    assert_eq!(
        groups(&duplicates(&lib).await),
        [("similar".to_owned(), vec![a, b, c])]
    );

    for bad in [
        json!({}),
        json!({"work_ids": [a]}),
        json!({"work_ids": [a, a]}),
        json!({"work_ids": [a, b], "item_ids": [1, 2]}),
    ] {
        assert_eq!(different(&lib, bad).await.status, StatusCode::BAD_REQUEST);
    }
    let missing = different(&lib, json!({"work_ids": [a, 9999]})).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    let r = different(&lib, json!({"work_ids": [b, a]})).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    // `c` still looks like both, but never brings them together.
    assert_eq!(
        groups(&duplicates(&lib).await),
        [("similar".to_owned(), vec![a, c])]
    );
    // A new file of one of them never joins the other.
    let kept_out: Vec<(String, i64)> =
        sqlx::query_as("SELECT fingerprint, work_id FROM unlinked_files ORDER BY fingerprint")
            .fetch_all(lib.app.db().pool())
            .await
            .unwrap();
    assert_eq!(
        kept_out,
        [("fp-a.epub-0".to_owned(), b), ("fp-b.epub-0".to_owned(), a)]
    );
}

#[tokio::test]
async fn books_a_person_split_apart_are_not_suggested_again() {
    let lib = Library::new().await;
    let (a, _) = book(&lib, "Circe", ItemKind::Epub, "a.epub").await;
    let (pdf, _) = lib
        .item(a, ItemKind::Pdf, "a.pdf", &[("a.pdf", 1000)])
        .await;
    let r = send(&lib, Req::post(&format!("/api/v1/items/{pdf}/split"))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert!(groups(&duplicates(&lib).await).is_empty());
    // A third copy is like both, and brings only one of them with it.
    let b = r.json["work_id"].as_i64().unwrap();
    let (c, _) = book(&lib, "Circe", ItemKind::Epub, "c.epub").await;
    let found = groups(&duplicates(&lib).await);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains(&c) && !(found[0].1.contains(&a) && found[0].1.contains(&b)));
}

#[tokio::test]
async fn merging_duplicate_books_leaves_the_different_ones_alone() {
    let lib = Library::new().await;
    let (a, _) = book(&lib, "Circe", ItemKind::Epub, "a.epub").await;
    let (b, _) = book(&lib, "Circe", ItemKind::Audio, "a.m4b").await;
    different(&lib, json!({"work_ids": [a, b]})).await;
    let r = send(&lib, Req::post("/api/v1/works/link-duplicates")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["merged_works"], 0);
}

/// A merge removes the pairs of the two; what the merged book differed from, the one that stays
/// differs from too.
#[tokio::test]
async fn a_merge_keeps_what_the_merged_book_differed_from() {
    let lib = Library::new().await;
    let (a, _) = book(&lib, "Circe", ItemKind::Epub, "a.epub").await;
    let (b, _) = book(&lib, "Circe", ItemKind::Epub, "b.epub").await;
    let (c, _) = book(&lib, "Circe", ItemKind::Epub, "c.epub").await;
    different(&lib, json!({"work_ids": [b, c]})).await;
    let r = send(
        &lib,
        Req::post("/api/v1/works/merge").json(json!({"into": a, "from": [b]})),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let pairs: Vec<(i64, i64)> = sqlx::query_as("SELECT work_id, other_id FROM different_works")
        .fetch_all(lib.app.db().pool())
        .await
        .unwrap();
    assert_eq!(pairs, [(a, c)]);
    assert!(groups(&duplicates(&lib).await).is_empty());
}

#[tokio::test]
async fn one_work_with_the_same_file_twice_can_be_set_aside() {
    let lib = Library::new().await;
    let (a, first) = book(&lib, "Circe", ItemKind::Epub, "a.epub").await;
    let (second, _) = lib
        .item(a, ItemKind::Epub, "copy.epub", &[("copy.epub", 1000)])
        .await;
    same_content(&lib, &[first, second]).await;
    let page = duplicates(&lib).await;
    assert_eq!(groups(&page), [("same_file".to_owned(), vec![a])]);
    assert_eq!(
        page["groups"][0]["works"][0]["items"][1]["same_file"],
        json!(first)
    );

    let r = different(&lib, json!({"item_ids": [second, first]})).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
    assert!(groups(&duplicates(&lib).await).is_empty());
}

/// An audiobook is the same only when all of its tracks are: a shared jingle is not enough.
#[tokio::test]
async fn one_track_in_common_is_not_the_same_file() {
    let lib = Library::new().await;
    let a = lib.work("First", AUTHOR).await;
    let b = lib.work("Other", AUTHOR).await;
    for (work, dir) in [(a, "a"), (b, "b")] {
        let (one, two) = (format!("{dir}/1.mp3"), format!("{dir}/2.mp3"));
        lib.item(work, ItemKind::Audio, dir, &[(&one, 1), (&two, 2)])
            .await;
    }
    sqlx::query("UPDATE item_files SET fingerprint = 'jingle' WHERE path LIKE '%/1.mp3'")
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    assert!(groups(&duplicates(&lib).await).is_empty());
}
