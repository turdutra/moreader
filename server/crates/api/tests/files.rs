mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;

/// 0123456789abcdefghijklmnopqrstuvwxyz, 36 bytes.
const BYTES: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

struct Setup {
    lib: Library,
    file: i64,
}

async fn setup() -> Setup {
    let lib = Library::new().await;
    lib.write("Dune/01.mp3", BYTES);
    let work = lib.work("Dune", "Frank Herbert").await;
    let (_, files) = lib
        .item(
            work,
            ItemKind::Audio,
            "Dune",
            &[("Dune/01.mp3", BYTES.len() as i64)],
        )
        .await;
    Setup {
        lib,
        file: files[0],
    }
}

fn content(file: i64) -> String {
    format!("/api/v1/files/{file}/content")
}

async fn ranged(s: &Setup, range: &str) -> Res {
    s.lib
        .app
        .send(
            Req::get(&content(s.file))
                .bearer(&s.lib.user)
                .header("range", range),
        )
        .await
}

#[tokio::test]
async fn files_are_listed_in_play_order_with_their_details() {
    let lib = Library::new().await;
    let work = lib.work("Dune", "Frank Herbert").await;
    let (item, ids) = lib
        .item(
            work,
            ItemKind::Audio,
            "Dune",
            &[
                ("Dune/01.mp3", 100),
                ("Dune/02.m4b", 200),
                ("Dune/cover.bin", 3),
            ],
        )
        .await;
    db::items::mark_file_missing(lib.app.db(), ids[2], 9)
        .await
        .unwrap();

    let r = lib.get(&format!("/api/v1/items/{item}/files")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let files = r.json.as_array().unwrap();
    assert_eq!(files.len(), 3);
    assert_eq!(files[0]["id"], ids[0]);
    assert_eq!(files[0]["path"], "Dune/01.mp3");
    assert_eq!(files[0]["size"], 100);
    assert_eq!(files[0]["track_no"], 1);
    assert_eq!(files[0]["duration_s"], 60.0);
    assert_eq!(files[0]["missing"], false);
    assert_eq!(files[0]["content_type"], "audio/mpeg");
    assert_eq!(
        files[0]["content_url"],
        format!("/api/v1/files/{}/content", ids[0])
    );
    assert_eq!(files[1]["content_type"], "audio/mp4");
    assert_eq!(files[2]["missing"], true);
    assert_eq!(files[2]["content_type"], "application/octet-stream");

    let r = lib.get("/api/v1/items/9999/files").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
}

#[tokio::test]
async fn the_whole_file_is_served_with_the_right_headers() {
    let s = setup().await;
    let r = s.lib.get(&content(s.file)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, BYTES);
    assert_eq!(r.header("content-type"), "audio/mpeg");
    assert_eq!(r.header("content-length"), "36");
    assert_eq!(r.header("accept-ranges"), "bytes");
    assert!(r.header("etag").starts_with('"'));
    assert!(r.header("last-modified").ends_with("GMT"));
    assert_eq!(
        r.header("content-disposition"),
        "inline; filename=\"01.mp3\"; filename*=UTF-8''01.mp3"
    );
    assert_eq!(r.header("x-content-type-options"), "nosniff");
    assert!(r.header("cache-control").starts_with("private"));
}

#[tokio::test]
async fn a_range_gives_206_with_content_range() {
    let s = setup().await;
    for (range, body, content_range) in [
        ("bytes=0-9", &BYTES[0..10], "bytes 0-9/36"),
        ("bytes=10-", &BYTES[10..], "bytes 10-35/36"),
        ("bytes=30-1000", &BYTES[30..], "bytes 30-35/36"),
        ("bytes=-6", &BYTES[30..], "bytes 30-35/36"),
        ("bytes=-1000", BYTES, "bytes 0-35/36"),
        ("bytes=35-35", &BYTES[35..], "bytes 35-35/36"),
    ] {
        let r = ranged(&s, range).await;
        assert_eq!(r.status, StatusCode::PARTIAL_CONTENT, "{range}");
        assert_eq!(r.body, body, "{range}");
        assert_eq!(r.header("content-range"), content_range, "{range}");
        assert_eq!(
            r.header("content-length"),
            body.len().to_string(),
            "{range}"
        );
        assert_eq!(r.header("content-type"), "audio/mpeg");
        assert_eq!(r.header("accept-ranges"), "bytes");
    }
}

/// Up to 64 KB is read before the answer begins, more is streamed: nobody can tell the difference.
#[tokio::test]
async fn small_and_long_answers_have_the_same_bytes_and_headers() {
    let lib = Library::new().await;
    let bytes: Vec<u8> = (0..200_000u32).map(|n| ((n * 7) >> 4) as u8).collect();
    lib.write("long.epub", &bytes);
    let work = lib.work("Long", "Someone").await;
    let (_, files) = lib
        .item(
            work,
            db::ItemKind::Epub,
            "long.epub",
            &[("long.epub", 200_000)],
        )
        .await;
    let uri = format!("/api/v1/files/{}/content", files[0]);
    let whole = lib.get(&uri).await;
    assert_eq!(whole.status, StatusCode::OK);
    assert!(whole.body == bytes);
    for (start, length) in [
        (0usize, 1usize),
        (199_978, 22),
        (100, 65_535),
        (100, 65_536),
        (100, 65_537),
        (3, 150_000),
    ] {
        let end = start + length - 1;
        let request = Req::get(&uri)
            .bearer(&lib.user)
            .header("range", &format!("bytes={start}-{end}"));
        let r = lib.app.send(request).await;
        assert_eq!(r.status, StatusCode::PARTIAL_CONTENT);
        assert!(r.body == bytes[start..=end], "{start} {length}");
        assert_eq!(r.header("content-length"), length.to_string());
        assert_eq!(
            r.header("content-range"),
            format!("bytes {start}-{end}/200000")
        );
        assert_eq!(r.header("etag"), whole.header("etag"));
    }
}

#[tokio::test]
async fn an_impossible_range_gives_416_with_the_size() {
    let s = setup().await;
    for range in [
        "bytes=36-",
        "bytes=100-200",
        "bytes=9-3",
        "bytes=-0",
        "bytes=x-1",
    ] {
        let r = ranged(&s, range).await;
        assert_eq!(r.status, StatusCode::RANGE_NOT_SATISFIABLE, "{range}");
        assert_eq!(r.error_code(), "range_not_satisfiable", "{range}");
        assert_eq!(r.header("content-range"), "bytes */36", "{range}");
    }
}

#[tokio::test]
async fn unsupported_range_forms_fall_back_to_the_whole_file() {
    let s = setup().await;
    for range in ["bytes=0-1,5-6", "items=0-3"] {
        let r = ranged(&s, range).await;
        assert_eq!(r.status, StatusCode::OK, "{range}");
        assert_eq!(r.body, BYTES);
    }
}

#[tokio::test]
async fn if_range_applies_the_range_only_to_the_same_version() {
    let s = setup().await;
    let first = s.lib.get(&content(s.file)).await;
    let etag = first.header("etag").to_owned();
    let date = first.header("last-modified").to_owned();
    let with = |value: String| {
        let req = Req::get(&content(s.file))
            .bearer(&s.lib.user)
            .header("range", "bytes=0-3")
            .header("if-range", &value);
        s.lib.app.send(req)
    };
    assert_eq!(with(etag.clone()).await.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(with(date).await.status, StatusCode::PARTIAL_CONTENT);
    let stale = with("\"something-else\"".into()).await;
    assert_eq!(stale.status, StatusCode::OK, "the whole file again");
    assert_eq!(stale.body, BYTES);
}

#[tokio::test]
async fn conditional_requests_give_304() {
    let s = setup().await;
    let first = s.lib.get(&content(s.file)).await;
    let etag = first.header("etag").to_owned();
    let r = s
        .lib
        .app
        .send(
            Req::get(&content(s.file))
                .bearer(&s.lib.user)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_MODIFIED);
    assert!(r.body.is_empty());
    assert_eq!(r.header("etag"), etag);
    let r = s
        .lib
        .app
        .send(
            Req::get(&content(s.file))
                .bearer(&s.lib.user)
                .header("if-modified-since", first.header("last-modified")),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_MODIFIED);
    let r = s
        .lib
        .app
        .send(
            Req::get(&content(s.file))
                .bearer(&s.lib.user)
                .header("if-none-match", "\"x\""),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn the_etag_changes_when_the_file_changes() {
    let s = setup().await;
    let before = s.lib.get(&content(s.file)).await.header("etag").to_owned();
    s.lib
        .write("Dune/01.mp3", b"a different and longer content");
    let after = s.lib.get(&content(s.file)).await;
    assert_ne!(after.header("etag"), before);
    assert_eq!(after.body, b"a different and longer content");
}

#[tokio::test]
async fn head_requests_have_headers_and_no_body() {
    let s = setup().await;
    let r = s
        .lib
        .app
        .send(Req::new(axum::http::Method::HEAD, &content(s.file)).bearer(&s.lib.user))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header("content-length"), "36");
    assert!(r.body.is_empty());
}

#[tokio::test]
async fn content_types_and_dispositions_follow_the_file_type() {
    let lib = Library::new().await;
    let work = lib.work("Mixed", "A").await;
    let names = [
        ("a.epub", "application/epub+zip"),
        ("b.pdf", "application/pdf"),
        ("c.mp3", "audio/mpeg"),
        ("d.m4b", "audio/mp4"),
        ("e.M4A", "audio/mp4"),
        ("f.flac", "audio/flac"),
        ("g.ogg", "audio/ogg"),
        ("h.opus", "audio/ogg"),
        ("i.bin", "application/octet-stream"),
        ("Zoé \"quoted\".epub", "application/epub+zip"),
    ];
    for (name, _) in names {
        lib.write(name, b"data");
    }
    let spec: Vec<(&str, i64)> = names.iter().map(|(n, _)| (*n, 4)).collect();
    let (_, ids) = lib.item(work, ItemKind::Audio, "x", &spec).await;
    for ((name, mime), id) in names.iter().zip(&ids) {
        let r = lib.get(&content(*id)).await;
        assert_eq!(r.status, StatusCode::OK, "{name}");
        assert_eq!(r.header("content-type"), *mime, "{name}");
        // An unknown type is never shown, only saved.
        let expected = if *mime == "application/octet-stream" {
            "attachment;"
        } else {
            "inline;"
        };
        assert!(
            r.header("content-disposition").starts_with(expected),
            "{name}"
        );
    }

    // ?download=1 asks for an attachment with the original name.
    let epub = lib.get(&format!("{}?download=1", content(ids[0]))).await;
    assert_eq!(
        epub.header("content-disposition"),
        "attachment; filename=\"a.epub\"; filename*=UTF-8''a.epub"
    );
    let odd = lib.get(&format!("{}?download=1", content(ids[9]))).await;
    assert_eq!(
        odd.header("content-disposition"),
        "attachment; filename=\"Zo_ _quoted_.epub\"; filename*=UTF-8''Zo%C3%A9%20%22quoted%22.epub"
    );
}

#[tokio::test]
async fn a_file_that_is_gone_from_the_disk_is_a_404_with_a_clear_code() {
    let s = setup().await;
    std::fs::remove_file(s.lib.dir.path().join("Dune/01.mp3")).unwrap();
    let r = s.lib.get(&content(s.file)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.error_code(), "file_missing");
    assert!(r.json["message"].as_str().unwrap().contains("not on disk"));
}

#[tokio::test]
async fn a_file_marked_missing_is_a_404_even_if_something_is_at_the_path() {
    let s = setup().await;
    db::items::mark_file_missing(s.lib.app.db(), s.file, 5)
        .await
        .unwrap();
    let r = s.lib.get(&content(s.file)).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "file_missing")
    );
}

#[tokio::test]
async fn an_unmounted_library_folder_is_a_404_too() {
    let s = setup().await;
    let gone = s.lib.dir.path().join("sub");
    db::libraries::update(
        s.lib.app.db(),
        s.lib.library_id,
        &db::libraries::LibraryUpdate {
            root: Some(gone.to_str().unwrap().into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let r = s.lib.get(&content(s.file)).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "file_missing")
    );
}

#[tokio::test]
async fn unknown_files_and_directories_are_404() {
    let s = setup().await;
    let r = s.lib.get(&content(9999)).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_found")
    );
    s.lib.write("somedir/inner.txt", b"x");
    let work = s.lib.work("D", "A").await;
    let (_, ids) = s
        .lib
        .item(work, ItemKind::Epub, "d", &[("somedir", 1)])
        .await;
    let r = s.lib.get(&content(ids[0])).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "file_missing")
    );
}

/// A library next to a folder with a secret, and stored paths that try to reach it.
#[tokio::test]
async fn paths_that_leave_the_library_are_never_served() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("library");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(outer.path().join("secret.txt"), b"TOP SECRET").unwrap();
    std::fs::create_dir(outer.path().join("library-evil")).unwrap();
    std::fs::write(outer.path().join("library-evil/loot.txt"), b"LOOT").unwrap();
    std::fs::write(root.join("fine.mp3"), b"fine").unwrap();

    let lib = Library::new().await;
    db::libraries::update(
        lib.app.db(),
        lib.library_id,
        &db::libraries::LibraryUpdate {
            root: Some(root.to_str().unwrap().into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    // Symlinks inside the library: one to a file outside, one to a folder outside, one inside.
    std::os::unix::fs::symlink(outer.path().join("secret.txt"), root.join("link-to-secret"))
        .unwrap();
    std::os::unix::fs::symlink(outer.path(), root.join("link-to-parent")).unwrap();
    std::os::unix::fs::symlink(root.join("fine.mp3"), root.join("link-inside")).unwrap();

    let work = lib.work("W", "A").await;
    let paths = [
        "../secret.txt",
        "a/../../secret.txt",
        "../library-evil/loot.txt",
        "./fine.mp3",
        "fine.mp3/../../secret.txt",
        "link-to-secret",
        "link-to-parent/secret.txt",
        "",
    ];
    let spec: Vec<(&str, i64)> = paths.iter().map(|p| (*p, 1)).collect();
    let (_, ids) = lib.item(work, ItemKind::Audio, "x", &spec).await;
    for (path, id) in paths.iter().zip(&ids) {
        let r = lib.get(&content(*id)).await;
        assert_eq!(
            r.status,
            StatusCode::FORBIDDEN,
            "{path:?} -> {:?}",
            String::from_utf8_lossy(&r.body)
        );
        assert_eq!(r.error_code(), "path_outside_library", "{path:?}");
        let text = String::from_utf8_lossy(&r.body);
        assert!(
            !text.contains("SECRET") && !text.contains("LOOT"),
            "{path:?}"
        );
    }

    // `../library-evil/loot.txt` above is a sibling whose name starts like the root: the
    // check is on path components, not on a string prefix.

    // A symlink that stays inside the library is fine.
    let (_, ok) = lib
        .item(
            work,
            ItemKind::Audio,
            "z",
            &[("link-inside", 4), ("fine.mp3", 4)],
        )
        .await;
    for id in ok {
        let r = lib.get(&content(id)).await;
        assert_eq!(
            (r.status, r.body.as_slice()),
            (StatusCode::OK, b"fine".as_slice())
        );
    }
}

#[tokio::test]
async fn files_work_as_audio_sources_with_the_session_cookie() {
    let s = setup().await;
    let login = s.lib.app.login("reader", common::PASSWORD, "browser").await;
    let cookie = login.cookie_token();
    // What `<audio src>` sends: the cookie and a Range, but no Authorization or X-Requested-With.
    let r = s
        .lib
        .app
        .send(
            Req::get(&content(s.file))
                .cookie(&cookie)
                .header("range", "bytes=2-4"),
        )
        .await;
    assert_eq!(r.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(r.body, b"234");
    let anonymous = s
        .lib
        .app
        .send(Req::get(&content(s.file)).header("range", "bytes=2-4"))
        .await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_large_file_streams_completely_and_in_ranges() {
    let lib = Library::new().await;
    let big: Vec<u8> = (0..1_000_000_u32).map(|i| (i % 251) as u8).collect();
    lib.write("big.m4b", &big);
    let work = lib.work("Big", "A").await;
    let (_, ids) = lib
        .item(
            work,
            ItemKind::Audio,
            "big.m4b",
            &[("big.m4b", big.len() as i64)],
        )
        .await;
    let all = lib.get(&content(ids[0])).await;
    assert_eq!(all.body, big);
    let r = lib
        .app
        .send(
            Req::get(&content(ids[0]))
                .bearer(&lib.user)
                .header("range", "bytes=700000-899999"),
        )
        .await;
    assert_eq!(r.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(r.body, &big[700_000..900_000]);
}

#[tokio::test]
async fn a_symlink_inside_the_library_that_points_outside_is_refused() {
    let lib = Library::new().await;
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.mp3"), b"top secret").unwrap();
    lib.write("Dune/01.mp3", BYTES);
    std::fs::create_dir_all(lib.dir.path().join("Dune")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("secret.mp3"),
        lib.dir.path().join("Dune/02.mp3"),
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.path(), lib.dir.path().join("Dune/dir")).unwrap();
    let work = lib.work("Dune", "Frank Herbert").await;
    let (_, files) = lib
        .item(
            work,
            ItemKind::Audio,
            "Dune",
            &[
                ("Dune/01.mp3", BYTES.len() as i64),
                ("Dune/02.mp3", 10),
                ("Dune/dir/secret.mp3", 10),
            ],
        )
        .await;

    let ok = lib.get(&content(files[0])).await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.body, BYTES);
    for file in &files[1..] {
        let r = lib.get(&content(*file)).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(r.error_code(), "path_outside_library");
        assert!(!r.body.windows(10).any(|w| w == b"top secret"));
    }
}

#[tokio::test]
async fn a_file_a_browser_would_run_is_served_as_a_download_never_as_a_page() {
    let lib = Library::new().await;
    let work = lib.work("Hostile", "A").await;
    let page: &[u8] = b"<html><script>fetch('/api/v1/me')</script></html>";
    let names = [
        "a.html",
        "b.htm",
        "c.xhtml",
        "d.XHTML",
        "e.svg",
        "f.svgz",
        "g.js",
        "h.mjs",
        "i.xml",
        "j.xsl",
        "k.css",
        "l.epub.html", // an extension that hides behind an allowed one
        "m",
        "n.",
    ];
    for name in names {
        lib.write(name, page);
    }
    let spec: Vec<(&str, i64)> = names.iter().map(|n| (*n, page.len() as i64)).collect();
    let (item, ids) = lib.item(work, ItemKind::Audio, "x", &spec).await;
    let listed = lib.get(&format!("/api/v1/items/{item}/files")).await;
    for ((name, id), info) in names.iter().zip(&ids).zip(listed.json.as_array().unwrap()) {
        assert_eq!(info["content_type"], "application/octet-stream", "{name}");
        for uri in [content(*id), format!("{}?download=1", content(*id))] {
            let r = lib.get(&uri).await;
            assert_eq!(r.status, StatusCode::OK, "{name}");
            assert_eq!(
                r.header("content-type"),
                "application/octet-stream",
                "{name}"
            );
            assert!(
                r.header("content-disposition").starts_with("attachment;"),
                "{name}: {}",
                r.header("content-disposition")
            );
            assert_eq!(r.header("x-content-type-options"), "nosniff", "{name}");
        }
    }
}
