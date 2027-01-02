//! Pages that scan groups repeat in many volumes (ADR 0039 slice 13): the suggestions of a
//! series, hiding and showing, volumes that arrive later, replaced files, and who may see what.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use ingest::FsCoverSink;
use scanner::ScanOptions;
use scanner::testutil::{write_tar, write_zip};
use serde_json::{Value, json};

/// The picture the group puts first in every volume, and its advertisement.
const CREDITS: &[u8] = b"credits of the group";
const ADVERT: &[u8] = b"an advertisement";

fn cover(volume: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(20, 30, image::Rgb([volume * 20, 40, 60]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// Twelve pages: a cover, `second` on page 1, ten of the volume's own (page 6 too far from either
/// end to be counted), `last` at the end.
fn volume(n: u8, second: Option<&[u8]>, last: Option<&[u8]>) -> Vec<(String, Vec<u8>)> {
    (0..12u8)
        .map(|i| {
            let own = format!("volume {n} page {i}").into_bytes();
            let data = match i {
                0 => cover(n),
                1 => second.map_or(own, <[u8]>::to_vec),
                11 => last.map_or(own, <[u8]>::to_vec),
                _ => own,
            };
            (format!("{i:02}.png"), data)
        })
        .collect()
}

/// `write_zip` or `write_tar`.
type Writer = fn(&std::path::Path, &[(&str, &[u8])]);

fn write(dir: &std::path::Path, name: &str, pages: &[(String, Vec<u8>)], writer: Writer) {
    let entries: Vec<(&str, &[u8])> = pages
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    writer(&dir.join(name), &entries);
}

async fn scan(lib: &Library) {
    scan_library(lib, lib.library_id).await;
}

async fn scan_library(lib: &Library, id: i64) {
    let library = db::libraries::get(lib.app.db(), id).await.unwrap().unwrap();
    let sink = FsCoverSink::new(lib.app.config.path());
    let options = ScanOptions {
        min_file_age: Duration::ZERO,
        ..ScanOptions::default()
    };
    let s = ingest::scan_library(lib.app.db(), &library, &sink, &options)
        .await
        .unwrap();
    assert!(s.errors.is_empty(), "{:?}", s.errors);
}

async fn item_at(lib: &Library, root_path: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM items WHERE root_path = ?")
        .bind(root_path)
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap_or_else(|e| panic!("no item at {root_path}: {e}"))
}

async fn series_of(lib: &Library, item: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT w.series_id FROM items i JOIN works w ON w.id = i.work_id WHERE i.id = ?",
    )
    .bind(item)
    .fetch_one(lib.app.db().pool())
    .await
    .unwrap()
}

/// `Saga v01` to `v06`: the credits in all, the advertisement in three.
async fn saga(lib: &Library) -> (Vec<i64>, i64) {
    for n in 1..=6u8 {
        let advert = (n <= 3).then_some(ADVERT);
        write(
            lib.dir.path(),
            &format!("Saga v0{n}.cbz"),
            &volume(n, Some(CREDITS), advert),
            write_zip,
        );
    }
    scan(lib).await;
    let mut items = Vec::new();
    for n in 1..=6 {
        items.push(item_at(lib, &format!("Saga v0{n}.cbz")).await);
    }
    let series = series_of(lib, items[0]).await;
    (items, series)
}

async fn post(lib: &Library, token: &str, uri: &str) -> Res {
    lib.app.send(Req::post(uri).bearer(token)).await
}

async fn change(lib: &Library, item: i64, page: u32, what: &str) -> Value {
    let r = post(
        lib,
        &lib.user,
        &format!("/api/v1/items/{item}/pages/{page}/{what}"),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    r.json
}

/// The hidden page numbers of a comic, as its list says them.
async fn hidden(lib: &Library, item: i64) -> Vec<u64> {
    let r = lib.get(&format!("/api/v1/items/{item}/pages")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["count"], 12, "hiding changes no number");
    r.json["pages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["hidden"] == true)
        .map(|p| p["index"].as_u64().unwrap())
        .collect()
}

async fn groups(lib: &Library, series: i64) -> Vec<Value> {
    let r = lib
        .get(&format!("/api/v1/series/{series}/repeated-pages"))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    r.json["groups"].as_array().unwrap().clone()
}

/// `(hidden, count, page of the sample)` of each group.
fn shape(groups: &[Value]) -> Vec<(bool, u64, u64)> {
    groups
        .iter()
        .map(|g| {
            (
                g["hidden"].as_bool().unwrap(),
                g["count"].as_u64().unwrap(),
                g["sample"]["index"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_series_suggests_what_repeats_and_hiding_reaches_every_volume() {
    let lib = Library::new().await;
    let (items, series) = saga(&lib).await;
    let found = groups(&lib, series).await;
    assert_eq!(shape(&found), [(false, 6, 1), (false, 3, 11)]);
    assert_eq!(found[0]["pages"][1]["item_id"], items[1]);
    assert_eq!(found[0]["pages"][1]["label"], "Saga - Vol. 2");

    // Only asked about: nothing changes.
    let asked = change(&lib, items[0], 1, "hide?dry_run=true").await;
    assert_eq!(
        asked,
        json!({"comics": 6, "exact": true, "page_only": false})
    );
    assert!(hidden(&lib, items[0]).await.is_empty());

    let revision = |lib_changes: Value| lib_changes["hidden_pages_revision"].as_i64().unwrap();
    let before = revision(lib.get("/api/v1/me/changes").await.json);
    change(&lib, items[0], 1, "hide").await;
    for &item in &items {
        assert_eq!(hidden(&lib, item).await, [1]);
    }
    let after = revision(lib.get("/api/v1/me/changes").await.json);
    assert!(after > before);
    let list = lib.get(&format!("/api/v1/items/{}/pages", items[0])).await;
    assert_eq!(list.json["hidden_revision"], after);
    // The page is still there for whoever asks for it (a bookmark).
    let page = lib
        .get(&format!("/api/v1/items/{}/pages/1", items[0]))
        .await;
    assert_eq!(page.body, CREDITS);
    assert_eq!(
        shape(&groups(&lib, series).await),
        [(true, 6, 1), (false, 3, 11)]
    );

    // A volume that arrives later.
    write(
        lib.dir.path(),
        "Saga v07.cbz",
        &volume(7, Some(CREDITS), None),
        write_zip,
    );
    scan(&lib).await;
    let seventh = item_at(&lib, "Saga v07.cbz").await;
    assert_eq!(hidden(&lib, seventh).await, [1]);

    // A file that was replaced: its new page 1 is another picture.
    write(
        lib.dir.path(),
        "Saga v02.cbz",
        &volume(2, None, None),
        write_zip,
    );
    assert!(hidden(&lib, items[1]).await.is_empty());
    scan(&lib).await;
    assert_eq!(groups(&lib, series).await[0]["count"], 6);

    // Shown again, from any of the volumes.
    change(&lib, items[3], 1, "show").await;
    assert!(hidden(&lib, items[0]).await.is_empty());
}

#[tokio::test]
async fn a_page_in_the_middle_is_hidden_and_listed_and_the_cover_never() {
    let lib = Library::new().await;
    let (items, series) = saga(&lib).await;
    let r = post(
        &lib,
        &lib.user,
        &format!("/api/v1/items/{}/pages/0/hide", items[0]),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.json);
    assert_eq!(r.error_code(), "cover_page");
    let r = post(
        &lib,
        &lib.user,
        &format!("/api/v1/items/{}/pages/12/hide", items[0]),
    )
    .await;
    assert_eq!(r.error_code(), "no_such_page");

    let done = change(&lib, items[0], 6, "hide").await;
    assert_eq!(
        done,
        json!({"comics": 1, "exact": false, "page_only": false})
    );
    assert_eq!(hidden(&lib, items[0]).await, [6]);
    assert!(hidden(&lib, items[1]).await.is_empty());
    assert_eq!(shape(&groups(&lib, series).await)[0], (true, 1, 6));
}

#[tokio::test]
async fn without_a_checksum_only_that_page_of_that_file_is_hidden() {
    let lib = Library::new().await;
    for n in 1..=3u8 {
        write(
            lib.dir.path(),
            &format!("Tape v0{n}.cbt"),
            &volume(n, Some(CREDITS), None),
            write_tar,
        );
    }
    scan(&lib).await;
    let first = item_at(&lib, "Tape v01.cbt").await;
    let second = item_at(&lib, "Tape v02.cbt").await;
    let series = series_of(&lib, first).await;
    assert!(groups(&lib, series).await.is_empty(), "no checksums");

    let done = change(&lib, first, 1, "hide").await;
    assert_eq!(done, json!({"comics": 1, "exact": true, "page_only": true}));
    assert_eq!(hidden(&lib, first).await, [1]);
    assert!(hidden(&lib, second).await.is_empty());
    let found = groups(&lib, series).await;
    assert_eq!(found[0]["crc"], Value::Null);
    assert_eq!(shape(&found), [(true, 1, 1)]);

    // Another file at the same place: what was decided was about the old one.
    write(
        lib.dir.path(),
        "Tape v01.cbt",
        &volume(9, None, None),
        write_tar,
    );
    scan(&lib).await;
    let now = item_at(&lib, "Tape v01.cbt").await;
    assert!(hidden(&lib, now).await.is_empty());
}

#[tokio::test]
async fn hidden_in_one_series_is_only_suggested_in_another() {
    let lib = Library::new().await;
    let (items, _) = saga(&lib).await;
    write(
        lib.dir.path(),
        "Other v01.cbz",
        &volume(8, Some(CREDITS), None),
        write_zip,
    );
    scan(&lib).await;
    let other = item_at(&lib, "Other v01.cbz").await;
    let series = series_of(&lib, other).await;
    assert!(groups(&lib, series).await.is_empty(), "one comic alone");
    change(&lib, items[0], 1, "hide").await;
    assert!(hidden(&lib, other).await.is_empty());
    assert_eq!(shape(&groups(&lib, series).await), [(false, 1, 1)]);
}

#[tokio::test]
async fn only_who_may_identify_and_only_what_they_may_see() {
    let lib = Library::new().await;
    // Volumes 1 and 2 are in a library the reader will not get.
    let away = tempfile::tempdir().unwrap();
    let other = db::libraries::create(lib.app.db(), "Other", away.path().to_str().unwrap(), None)
        .await
        .unwrap();
    for n in 1..=6u8 {
        let dir = if n <= 2 { away.path() } else { lib.dir.path() };
        let advert = (n <= 3).then_some(ADVERT);
        let pages = volume(n, Some(CREDITS), advert);
        write(dir, &format!("Saga v0{n}.cbz"), &pages, write_zip);
    }
    scan(&lib).await;
    scan_library(&lib, other.id).await;
    let mut items = Vec::new();
    for n in 1..=6 {
        items.push(item_at(&lib, &format!("Saga v0{n}.cbz")).await);
    }
    let series = series_of(&lib, items[2]).await;
    let reader: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'reader'")
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap();
    let restrict = async |body: Value| {
        let r = lib
            .app
            .send(
                Req::patch(&format!("/api/v1/users/{reader}"))
                    .bearer(&lib.admin)
                    .json(body),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    };
    restrict(json!({"library_access": "some", "library_ids": [lib.library_id]})).await;
    let found = groups(&lib, series).await;
    // Four are left: the advertisement is in one of them, the credits in all.
    assert_eq!(shape(&found), [(false, 4, 1)]);
    let text = serde_json::to_string(&found).unwrap();
    assert!(
        !text.contains("Vol. 1\"") && !text.contains("Vol. 2\""),
        "{text}"
    );
    assert_eq!(
        change(&lib, items[2], 1, "hide?dry_run=true").await["comics"],
        4
    );
    let r = post(
        &lib,
        &lib.user,
        &format!("/api/v1/items/{}/pages/1/hide", items[0]),
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    restrict(json!({"can_identify": false})).await;
    for (method, uri) in [
        ("get", format!("/api/v1/series/{series}/repeated-pages")),
        ("post", format!("/api/v1/items/{}/pages/1/hide", items[2])),
        ("post", format!("/api/v1/items/{}/pages/1/show", items[2])),
    ] {
        let r = match method {
            "get" => lib.get(&uri).await,
            _ => post(&lib, &lib.user, &uri).await,
        };
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}: {:?}", r.json);
    }
}

#[tokio::test]
async fn the_background_pass_notes_the_ends_of_every_comic() {
    let lib = Library::new().await;
    let (items, _) = saga(&lib).await;
    write(
        lib.dir.path(),
        "Tape v01.cbt",
        &volume(1, None, None),
        write_tar,
    );
    scan(&lib).await;
    api::fill_page_marks(lib.app.db()).await.unwrap();
    let marks: Vec<i64> =
        sqlx::query_scalar("SELECT page_index FROM page_marks WHERE item_id = ? ORDER BY 1")
            .bind(items[0])
            .fetch_all(lib.app.db().pool())
            .await
            .unwrap();
    assert_eq!(marks, [1, 2, 3, 4, 7, 8, 9, 10, 11]);
    // Every comic is read, also the tar, which has nothing to note.
    assert!(
        db::repeated::unread(lib.app.db(), 0, 100)
            .await
            .unwrap()
            .is_empty()
    );
}

async fn sql(lib: &Library, sql: &'static str) {
    sqlx::query(sql).execute(lib.app.db().pool()).await.unwrap();
}

/// The marks only serve suggestions. A comic whose marks cannot be stored (a full disk, a database in
/// use) opens all the same, and what is known of the series is answered.
#[tokio::test]
async fn a_comic_opens_when_nothing_can_be_written() {
    let lib = Library::new().await;
    let (items, series) = saga(&lib).await;
    change(&lib, items[0], 1, "hide").await;
    sqlx::query("DELETE FROM page_mark_reads WHERE item_id = ?")
        .bind(items[0])
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    sql(&lib, "PRAGMA query_only = 1").await;
    assert_eq!(hidden(&lib, items[0]).await, [1]);
    assert_eq!(groups(&lib, series).await[0]["count"], 6);

    sql(&lib, "PRAGMA query_only = 0").await;
    hidden(&lib, items[0]).await;
    let noted: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM page_mark_reads WHERE item_id = ?)")
            .bind(items[0])
            .fetch_one(lib.app.db().pool())
            .await
            .unwrap();
    assert!(noted, "the next time");
}

/// A file that took the server down in a scan must not do it again in the pass after the scan.
#[tokio::test]
async fn the_background_pass_leaves_files_alone_that_were_set_aside() {
    let lib = Library::new().await;
    let (items, _) = saga(&lib).await;
    sql(&lib, "DELETE FROM page_mark_reads").await;
    let crashed = db::quarantine::Reason::Crashed;
    db::quarantine::add(lib.app.db(), lib.library_id, b"Saga v03.cbz", crashed, 1)
        .await
        .unwrap();
    api::fill_page_marks(lib.app.db()).await.unwrap();
    let read: Vec<i64> = sqlx::query_scalar("SELECT item_id FROM page_mark_reads ORDER BY item_id")
        .fetch_all(lib.app.db().pool())
        .await
        .unwrap();
    let others: Vec<i64> = items.iter().copied().filter(|i| *i != items[2]).collect();
    assert_eq!(read, others);
}

/// What was hidden stays hidden when the series gets another name, when a book leaves it, and when books are
/// merged and split.
#[tokio::test]
async fn hidden_pages_follow_their_books() {
    let lib = Library::new().await;
    let (items, _) = saga(&lib).await;
    let pages = volume(8, Some(CREDITS), None);
    write(lib.dir.path(), "Other v01.cbz", &pages, write_zip);
    scan(&lib).await;
    let other = item_at(&lib, "Other v01.cbz").await;
    change(&lib, items[0], 1, "hide").await;
    assert!(hidden(&lib, other).await.is_empty());

    let db = lib.app.db();
    let work_of = async |item: i64| db::items::get(db, item).await.unwrap().unwrap().work_id;
    let series = async |item: i64, name: Option<&str>| {
        let patch = db::edit::WorkPatch {
            series: Some(name.map(|name| db::edit::SeriesPatch {
                name: name.into(),
                index: None,
            })),
            ..Default::default()
        };
        assert!(
            db::edit::apply(db, work_of(item).await, &patch, &[], &[], 5)
                .await
                .unwrap()
        );
    };
    let before = db::repeated::revision(db).await.unwrap();
    series(items[0], Some("Saga (2012)")).await;
    assert_eq!(hidden(&lib, items[0]).await, [1], "another name");
    assert_eq!(hidden(&lib, items[1]).await, [1], "the others as before");
    assert!(db::repeated::revision(db).await.unwrap() > before);
    series(items[2], None).await;
    assert_eq!(hidden(&lib, items[2]).await, [1], "no series");

    // A volume that joins a book of a series where nothing is hidden.
    db::edit::merge_works(db, work_of(other).await, &[work_of(items[3]).await], 6)
        .await
        .unwrap();
    assert_eq!(hidden(&lib, items[3]).await, [1], "merged");

    // Two files of a book without a series, taken apart.
    db::edit::merge_works(db, work_of(items[2]).await, &[work_of(items[4]).await], 7)
        .await
        .unwrap();
    db::edit::split_item(db, items[4], 8)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(work_of(items[4]).await, work_of(items[2]).await);
    assert_eq!(hidden(&lib, items[4]).await, [1], "split");
    assert_eq!(hidden(&lib, items[2]).await, [1]);
}
