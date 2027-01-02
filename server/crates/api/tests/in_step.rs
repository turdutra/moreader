//! `GET /api/v1/works/{id}/in-step` (ADR 0040, level 1).

mod common;

use axum::http::StatusCode;
use common::{EPUB_CHAPTERS, Library, Req, add_audiobook, write_epub};
use db::ItemKind;

/// A book with an ebook on disk and an audiobook of the same chapters.
async fn book() -> (Library, i64, i64, i64) {
    let lib = Library::new().await;
    let work = lib.work("The Book", "Somebody").await;
    write_epub(&lib.dir.path().join("b.epub"));
    let (ebook, _) = lib
        .item(work, ItemKind::Epub, "b.epub", &[("b.epub", 1)])
        .await;
    let audio = add_audiobook(lib.app.db(), lib.library_id, work, "b").await;
    (lib, work, ebook, audio)
}

#[tokio::test]
async fn a_map_is_made_kept_and_made_anew() {
    let (lib, work, ebook, audio) = book().await;
    let uri = format!("/api/v1/works/{work}/in-step");
    let first = lib.get(&uri).await;
    assert_eq!(first.status, StatusCode::OK, "{:?}", first.json);
    assert_eq!(first.json["level"], 1);
    assert_eq!(first.json["ebook_item_id"], ebook);
    assert_eq!(first.json["audio_item_id"], audio);
    assert_eq!(first.json["chapters"][1], "c2.xhtml");
    // Chapter 2 starts where its audio does.
    let second = EPUB_CHAPTERS[0] as f64 / 15.0;
    let anchors = first.json["anchors"].as_array().unwrap();
    assert!(
        anchors
            .iter()
            .any(|a| a[0] == second && a[1] == 1 && a[2] == 0.0),
        "{anchors:?}"
    );
    assert_eq!(first.json["titles"][1]["title"], "Chapter 2");

    let etag = first.headers["etag"].to_str().unwrap().to_owned();
    let again = lib
        .app
        .send(
            Req::get(&uri)
                .bearer(&lib.user)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);

    // Opening either format asks for its pair.
    for item in [ebook, audio] {
        let r = lib.get(&format!("{uri}?item={item}")).await;
        assert_eq!(r.json["audio_item_id"], audio, "{:?}", r.json);
    }
    let r = lib.get(&format!("{uri}?item=999999")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.error_code(), "not_found");

    // Another chapter list (a fetched one, say) is another map.
    sqlx::query("UPDATE chapters SET start_s = start_s + 5 WHERE item_id = ? AND position > 0")
        .bind(audio)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let changed = lib.get(&uri).await;
    assert_ne!(changed.json["anchors"], first.json["anchors"]);
    assert_ne!(changed.headers["etag"].to_str().unwrap(), etag);

    let info = lib.get("/api/v1/info").await;
    assert_eq!(info.json["features"]["in_step"], true);
}

#[tokio::test]
async fn what_cannot_be_matched_has_no_map_and_is_not_worked_out_again() {
    let (lib, work, ebook, audio) = book().await;
    let uri = format!("/api/v1/works/{work}/in-step");
    sqlx::query("DELETE FROM chapters WHERE item_id = ? AND position > 2")
        .bind(audio)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let r = lib.get(&uri).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let stored = db::in_step::get(lib.app.db(), ebook, audio)
        .await
        .unwrap()
        .expect("noted");
    assert_eq!(stored.map_json, None);
}

#[tokio::test]
async fn an_ebook_that_is_no_epub_and_a_file_that_is_not_there() {
    let lib = Library::new().await;
    let work = lib.work("The Book", "Somebody").await;
    let (ebook, _) = lib
        .item(work, ItemKind::Epub, "b.mobi", &[("b.mobi", 1)])
        .await;
    let audio = add_audiobook(lib.app.db(), lib.library_id, work, "b").await;
    let uri = format!("/api/v1/works/{work}/in-step");
    assert_eq!(lib.get(&uri).await.status, StatusCode::NO_CONTENT);

    // A second ebook, an EPUB whose file cannot be opened yet: nothing is noted of it.
    let (missing, _) = lib
        .item(work, ItemKind::Epub, "c.epub", &[("c.epub", 1)])
        .await;
    assert_eq!(lib.get(&uri).await.status, StatusCode::NO_CONTENT);
    let stored = db::in_step::get(lib.app.db(), missing, audio)
        .await
        .unwrap();
    assert_eq!(stored, None);
    write_epub(&lib.dir.path().join("c.epub"));
    let found = lib.get(&uri).await;
    assert_eq!(found.json["ebook_item_id"], missing, "{:?}", found.json);
    assert_ne!(found.json["ebook_item_id"], ebook);
}

#[tokio::test]
async fn files_are_known_by_their_title_tags() {
    let lib = Library::new().await;
    let work = lib.work("The Book", "Somebody").await;
    write_epub(&lib.dir.path().join("b.epub"));
    lib.item(work, ItemKind::Epub, "b.epub", &[("b.epub", 1)])
        .await;
    // Names that say nothing, tags that name the chapter.
    let names = ["a.mp3", "b.mp3", "c.mp3", "d.mp3", "e.mp3", "f.mp3"];
    for (i, name) in names.iter().enumerate() {
        let title = format!("Chapter {}", i + 1);
        scanner::testutil::write_mp3(&lib.dir.path().join(name), None, None, Some(&title), None);
    }
    let files: Vec<(&str, i64)> = names.iter().map(|n| (*n, 1)).collect();
    let (audio, _) = lib.item(work, ItemKind::Audio, "a", &files).await;
    // The lengths of the chapters, as the scan would have them.
    for (name, letters) in names.iter().zip(EPUB_CHAPTERS) {
        sqlx::query("UPDATE item_files SET duration_s = ? WHERE path = ?")
            .bind(letters as f64 / 15.0)
            .bind(name)
            .execute(lib.app.db().pool())
            .await
            .unwrap();
    }
    let found = lib.get(&format!("/api/v1/works/{work}/in-step")).await;
    assert_eq!(found.status, StatusCode::OK, "{:?}", found.json);
    assert_eq!(found.json["audio_item_id"], audio);
}

/// The map is an answer, and keeping it only saves work: a full disk does not take it away.
#[tokio::test]
async fn a_map_that_cannot_be_kept_is_answered() {
    let (lib, work, ebook, audio) = book().await;
    let uri = format!("/api/v1/works/{work}/in-step");
    for (pragma, kept) in [
        ("PRAGMA query_only = 1", false),
        ("PRAGMA query_only = 0", true),
    ] {
        sqlx::query(pragma)
            .execute(lib.app.db().pool())
            .await
            .unwrap();
        let r = lib.get(&uri).await;
        assert_eq!(r.status, StatusCode::OK, "{pragma}: {:?}", r.json);
        let stored = db::in_step::get(lib.app.db(), ebook, audio).await.unwrap();
        assert_eq!(stored.is_some(), kept);
    }
}

/// A book that could not be read in time (a disk that was busy) is not one without a map for ever.
#[tokio::test]
async fn a_book_that_took_too_long_is_tried_again_after_an_hour() {
    let (lib, work, ebook, audio) = book().await;
    let uri = format!("/api/v1/works/{work}/in-step");
    assert_eq!(lib.get(&uri).await.status, StatusCode::OK);
    let slow = async |ago: i64| {
        sqlx::query(
            "UPDATE in_step_maps SET map_json = NULL, made_at = unixepoch() - ?,
                 ebook_fingerprint = replace(ebook_fingerprint, ':slow', '') || ':slow'",
        )
        .bind(ago)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    };
    slow(60).await;
    assert_eq!(lib.get(&uri).await.status, StatusCode::NO_CONTENT);
    slow(2 * 3600).await;
    assert_eq!(lib.get(&uri).await.status, StatusCode::OK);
    let stored = db::in_step::get(lib.app.db(), ebook, audio).await.unwrap();
    assert!(stored.is_some_and(|s| s.map_json.is_some()));
}
