mod common;

use std::io::Write;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::ItemKind;
use md5::{Digest, Md5};
use serde_json::json;

/// Reference for KOReader's `util.partialMD5` (`frontend/util.lua` in
/// https://github.com/koreader/koreader), written from its description rather than from the
/// implementation under test: read the whole file, take 1024 bytes at each of the offsets
/// 0, 1024, 4096, 16384, ..., 2^30 (1024 << 2i for i = -1 wrapped to 0, then i = 0..=10), stop at
/// the first offset at or past the end, and MD5 the samples one after another.
fn reference_partial_md5(file: &[u8]) -> String {
    let offsets: [usize; 12] = [
        0,
        1024,
        4096,
        16_384,
        65_536,
        262_144,
        1_048_576,
        4_194_304,
        16_777_216,
        67_108_864,
        268_435_456,
        1_073_741_824,
    ];
    let mut md5 = Md5::new();
    for offset in offsets {
        if offset >= file.len() {
            break;
        }
        md5.update(&file[offset..file.len().min(offset + 1024)]);
    }
    md5.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Deterministic, not periodic with the sample offsets.
fn pseudo_random(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x1234_5678;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 11) as u8
        })
        .collect()
}

#[test]
fn the_partial_md5_matches_the_koreader_algorithm() {
    let dir = tempfile::tempdir().unwrap();
    // Known value: a file of at most 1024 bytes is hashed whole, so this is MD5("hello").
    let small = dir.path().join("small.epub");
    std::fs::write(&small, b"hello").unwrap();
    assert_eq!(
        api::partial_md5(&small).unwrap(),
        "5d41402abc4b2a76b9719d911017c592"
    );
    // An empty file: MD5 of nothing.
    let empty = dir.path().join("empty");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(
        api::partial_md5(&empty).unwrap(),
        "d41d8cd98f00b204e9800998ecf8427e"
    );

    // Around every offset: just before, at, just after.
    for len in [
        1023, 1024, 1025, 2047, 2048, 4095, 4096, 4097, 5119, 5120, 16_383, 16_384, 16_385, 65_536,
        65_537, 300_000, 1_048_576, 1_048_577, 5_000_000,
    ] {
        let bytes = pseudo_random(len);
        let path = dir.path().join(format!("f{len}"));
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(
            api::partial_md5(&path).unwrap(),
            reference_partial_md5(&bytes),
            "length {len}"
        );
    }
    // Only the sampled bytes matter: changing others does not change the hash.
    let mut bytes = pseudo_random(100_000);
    let before = reference_partial_md5(&bytes);
    bytes[1030] ^= 0xff; // inside the sample at 1024
    assert_ne!(reference_partial_md5(&bytes), before);
    let path = dir.path().join("edited");
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(
        api::partial_md5(&path).unwrap(),
        reference_partial_md5(&bytes)
    );
    bytes[1030] ^= 0xff;
    bytes[3000] ^= 0xff; // 2048..4096: not sampled
    assert_eq!(reference_partial_md5(&bytes), before);
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(api::partial_md5(&path).unwrap(), before);

    assert!(api::partial_md5(&dir.path().join("nope")).is_err());
}

#[test]
fn the_last_offset_of_a_gigabyte_file_is_sampled() {
    // Sparse file: a few bytes at 2^30 decide the hash (the offset of the i = 10 sample).
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.pdf");
    let mut file = std::fs::File::create(&path).unwrap();
    file.set_len((1 << 30) + 3000).unwrap();
    let plain = api::partial_md5(&path).unwrap();
    let mut md5 = Md5::new();
    for _ in 0..12 {
        md5.update([0u8; 1024]);
    }
    let zeros: String = md5.finalize().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(plain, zeros, "twelve samples of zeros");
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(1 << 30)).unwrap();
    file.write_all(b"x").unwrap();
    drop(file);
    assert_ne!(api::partial_md5(&path).unwrap(), plain);
}

struct Fixture {
    lib: Library,
    secret: String,
}

impl Fixture {
    async fn new() -> Self {
        let lib = Library::new().await;
        let (_, secret) = lib.app.app_password(&lib.user, "KOReader", "kosync").await;
        Self { lib, secret }
    }

    async fn send(&self, req: Req) -> Res {
        self.lib.app.send(req).await
    }

    fn auth(&self, req: Req) -> Req {
        req.kosync("reader", &self.secret)
    }

    async fn put(&self, document: &str, progress: &str, percentage: f64) -> Res {
        self.put_from(document, progress, percentage, "Kobo Libra")
            .await
    }

    async fn put_from(&self, document: &str, progress: &str, percentage: f64, device: &str) -> Res {
        self.send(self.auth(Req::put("/koreader/syncs/progress")).json(json!({
            "document": document,
            "progress": progress,
            "percentage": percentage,
            "device": device,
            "device_id": "A1B2C3",
        })))
        .await
    }

    async fn get(&self, document: &str) -> Res {
        self.send(self.auth(Req::get(&format!("/koreader/syncs/progress/{document}"))))
            .await
    }
}

#[tokio::test]
async fn registering_is_refused_with_a_hint() {
    let f = Fixture::new().await;
    for req in [
        Req::post("/koreader/users/create"),
        Req::put("/koreader/users/create"),
    ] {
        let r = f
            .send(
                req.json(
                    json!({"username": "new", "password": "5f4dcc3b5aa765d61d8327deb882cf99"}),
                ),
            )
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert!(r.json["message"].as_str().unwrap().contains("app password"));
    }
    // No account was made.
    assert_eq!(db::users::count(f.lib.app.db()).await.unwrap(), 2);
}

#[tokio::test]
async fn auth_checks_the_username_and_the_md5_of_an_app_password() {
    let f = Fixture::new().await;
    let r = f.send(f.auth(Req::get("/koreader/users/auth"))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json, json!({"authorized": "OK"}));

    let cases = [
        // wrong secret, the account password, another user's name, nothing at all
        Req::get("/koreader/users/auth").kosync("reader", "wrong"),
        Req::get("/koreader/users/auth").kosync("reader", common::PASSWORD),
        Req::get("/koreader/users/auth").kosync("admin", &f.secret),
        Req::get("/koreader/users/auth"),
        // the secret itself instead of its MD5 (a client that does not hash)
        Req::get("/koreader/users/auth")
            .header("x-auth-user", "reader")
            .header("x-auth-key", &f.secret),
    ];
    for req in cases {
        let r = f.send(req).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
        assert!(r.json["message"].is_string());
    }
    // The key is accepted in either case.
    let md5: String = Md5::digest(f.secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    let r = f
        .send(
            Req::get("/koreader/users/auth")
                .header("x-auth-user", "reader")
                .header("x-auth-key", &md5),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);

    // Revoked passwords stop working at once.
    let list = f
        .send(Req::get("/api/v1/auth/app-passwords").bearer(&f.lib.user))
        .await;
    let id = list.json[0]["id"].as_i64().unwrap();
    f.send(Req::delete(&format!("/api/v1/auth/app-passwords/{id}")).bearer(&f.lib.user))
        .await;
    let r = f.send(f.auth(Req::get("/koreader/users/auth"))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn progress_is_stored_per_user_and_replaced_by_the_latest_push() {
    let f = Fixture::new().await;
    let doc = "0123456789abcdef0123456789abcdef";

    // Nothing yet: KOReader reads an empty object as "no progress".
    let r = f.get(doc).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json, json!({}));

    let r = f
        .put(doc, "/body/DocFragment[3]/body/p[12]/text().5", 0.31)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["document"], doc);
    assert!(r.json["timestamp"].as_i64().unwrap() > 1_700_000_000);

    let r = f.get(doc).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["document"], doc);
    assert_eq!(
        r.json["progress"],
        "/body/DocFragment[3]/body/p[12]/text().5"
    );
    assert_eq!(r.json["percentage"], 0.31);
    assert_eq!(r.json["device"], "Kobo Libra");
    assert_eq!(r.json["device_id"], "A1B2C3");
    assert!(r.json["timestamp"].as_i64().unwrap() > 0);

    f.put(doc, "42", 0.5).await;
    assert_eq!(f.get(doc).await.json["progress"], "42");

    // Another user does not see it.
    let (_, other_secret) = {
        f.lib.app.create_user(&f.lib.admin, "sam", "user").await;
        let sam = f.lib.app.token("sam", "t").await;
        f.lib.app.app_password(&sam, "KOReader", "any").await
    };
    let r = f
        .send(Req::get(&format!("/koreader/syncs/progress/{doc}")).kosync("sam", &other_secret))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json, json!({}));

    // Unauthenticated calls change and reveal nothing.
    let r = f
        .send(Req::put("/koreader/syncs/progress").json(json!({
            "document": doc, "progress": "1", "percentage": 0.1, "device": "x", "device_id": "y"
        })))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = f
        .send(Req::get(&format!("/koreader/syncs/progress/{doc}")))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(f.get(doc).await.json["progress"], "42");
}

#[tokio::test]
async fn pushes_are_validated() {
    let f = Fixture::new().await;
    let post = |body: serde_json::Value| async {
        f.send(f.auth(Req::put("/koreader/syncs/progress")).json(body))
            .await
    };
    for body in [
        json!({"document": "", "progress": "1", "percentage": 0.1}),
        json!({"document": "d".repeat(257), "progress": "1", "percentage": 0.1}),
        json!({"document": "bad\ndoc", "progress": "1", "percentage": 0.1}),
        json!({"document": "d", "progress": ["x"], "percentage": 0.1}),
        json!({"document": "d", "progress": "p".repeat(5000), "percentage": 0.1}),
        json!({"document": "d", "progress": "1"}),
        json!({"document": "d", "progress": "1", "percentage": "half"}),
    ] {
        let r = post(body.clone()).await;
        assert!(
            r.status == StatusCode::BAD_REQUEST || r.status == StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {:?}",
            r.json
        );
    }
    // A page number sent as a number, a percentage outside 0..1 and missing device names are fine.
    let r = post(json!({"document": "d", "progress": 12, "percentage": 1.5})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let got = f.get("d").await;
    assert_eq!(got.json["progress"], "12");
    assert_eq!(got.json["percentage"], 1.0);
    assert_eq!(got.json["device"], "");
}

#[tokio::test]
async fn wrong_keys_are_rate_limited() {
    let f = Fixture::new().await;
    for _ in 0..5 {
        let r = f
            .send(
                Req::get("/koreader/users/auth")
                    .kosync("reader", "nope")
                    .ip("192.0.2.9"),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let r = f
        .send(
            Req::get("/koreader/users/auth")
                .kosync("reader", &f.secret)
                .ip("192.0.2.9"),
        )
        .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(r.json["message"].is_string());
}

#[tokio::test]
async fn healthcheck_needs_no_login() {
    let f = Fixture::new().await;
    let r = f.send(Req::get("/koreader/healthcheck")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json, json!({"state": "OK"}));
    let r = f.send(Req::get("/koreader/nothing")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn positions_are_linked_to_library_files_by_their_koreader_hash() {
    let f = Fixture::new().await;
    // A real EPUB-sized file and a PDF, an audiobook and a file that is not on disk.
    let epub_bytes = pseudo_random(200_000);
    f.lib.write("Dune.epub", &epub_bytes);
    f.lib.write("Emma.pdf", &pseudo_random(10_000));
    f.lib.write("Audio/01.mp3", &pseudo_random(5_000));
    let dune = f.lib.work("Dune", "Frank Herbert").await;
    let emma = f.lib.work("Emma", "Jane Austen").await;
    let audio = f.lib.work("Audio", "Someone").await;
    let ghost = f.lib.work("Ghost", "Nobody").await;
    let (dune_item, dune_files) = f
        .lib
        .item(dune, ItemKind::Epub, "Dune.epub", &[("Dune.epub", 200_000)])
        .await;
    let (_, emma_files) = f
        .lib
        .item(emma, ItemKind::Pdf, "Emma.pdf", &[("Emma.pdf", 10_000)])
        .await;
    f.lib
        .item(audio, ItemKind::Audio, "Audio", &[("Audio/01.mp3", 5_000)])
        .await;
    let (_, ghost_files) = f
        .lib
        .item(ghost, ItemKind::Epub, "Ghost.epub", &[("Ghost.epub", 1)])
        .await;

    let dune_doc = reference_partial_md5(&epub_bytes);
    f.put(&dune_doc, "/body/DocFragment[2]", 0.2).await;
    f.put("ffffffffffffffffffffffffffffffff", "5", 0.9).await;
    let r = f
        .send(Req::get("/api/v1/koreader/progress").bearer(&f.lib.user))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let list = r.json.as_array().unwrap();
    assert_eq!(list.len(), 2);
    let linked = list
        .iter()
        .find(|p| p["document"] == dune_doc.as_str())
        .unwrap();
    assert_eq!(linked["file_id"], dune_files[0]);
    assert_eq!(linked["item_id"], dune_item);
    assert_eq!(linked["work_id"], dune);
    assert_eq!(linked["progress"], "/body/DocFragment[2]");
    assert_eq!(linked["percentage"], 0.2);
    assert_eq!(linked["device"], "Kobo Libra");
    let unlinked = list
        .iter()
        .find(|p| p["document"] != dune_doc.as_str())
        .unwrap();
    assert_eq!(unlinked["file_id"], json!(null));
    assert_eq!(unlinked["work_id"], json!(null));

    // EPUB and PDF files were hashed on demand; audio was not; the missing file waits.
    let db = f.lib.app.db();
    assert_eq!(
        db::kosync::file_md5(db, dune_files[0])
            .await
            .unwrap()
            .as_deref(),
        Some(dune_doc.as_str())
    );
    assert_eq!(
        db::kosync::file_md5(db, emma_files[0])
            .await
            .unwrap()
            .as_deref(),
        Some(reference_partial_md5(&pseudo_random(10_000)).as_str())
    );
    assert_eq!(
        db::kosync::file_md5(db, ghost_files[0]).await.unwrap(),
        None
    );
    let audio_file = db::items::for_work(db, audio).await.unwrap()[0].id;
    let audio_file = db::items::files(db, audio_file).await.unwrap()[0].id;
    assert_eq!(db::kosync::file_md5(db, audio_file).await.unwrap(), None);

    // The list is private to the user and needs a session.
    let r = f.send(Req::get("/api/v1/koreader/progress")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = f
        .send(Req::get("/api/v1/koreader/progress").bearer(&f.lib.admin))
        .await;
    assert_eq!(r.json, json!([]));
}

#[tokio::test]
async fn app_passwords_do_not_open_the_rest_api_and_sessions_do_not_open_kosync() {
    let f = Fixture::new().await;
    let r = f
        .send(Req::get("/api/v1/koreader/progress").bearer(&f.secret))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = f
        .send(
            Req::get("/koreader/users/auth")
                .bearer(&f.lib.user)
                .header("x-auth-user", "reader"),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

/// A library with one EPUB and one PDF that KOReader can name by hash.
struct Linked {
    f: Fixture,
    epub_item: i64,
    epub_doc: String,
    pdf_item: i64,
    pdf_doc: String,
}

async fn linked() -> Linked {
    let f = Fixture::new().await;
    let epub = pseudo_random(50_000);
    // Not a prefix of the EPUB: the partial MD5 samples the same offsets.
    let pdf: Vec<u8> = pseudo_random(30_000).iter().map(|b| b ^ 0x5a).collect();
    f.lib.write("Dune.epub", &epub);
    f.lib.write("Emma.pdf", &pdf);
    let dune = f.lib.work("Dune", "Frank Herbert").await;
    let emma = f.lib.work("Emma", "Jane Austen").await;
    let (epub_item, _) = f
        .lib
        .item(dune, ItemKind::Epub, "Dune.epub", &[("Dune.epub", 50_000)])
        .await;
    let (pdf_item, _) = f
        .lib
        .item(emma, ItemKind::Pdf, "Emma.pdf", &[("Emma.pdf", 30_000)])
        .await;
    Linked {
        epub_doc: reference_partial_md5(&epub),
        pdf_doc: reference_partial_md5(&pdf),
        f,
        epub_item,
        pdf_item,
    }
}

impl Linked {
    async fn web_progress(&self, item: i64) -> serde_json::Value {
        self.f
            .send(Req::get(&format!("/api/v1/items/{item}/progress")).bearer(&self.f.lib.user))
            .await
            .json
    }

    async fn web_put(&self, item: i64, body: serde_json::Value) -> Res {
        self.f
            .send(
                Req::put(&format!("/api/v1/items/{item}/progress"))
                    .bearer(&self.f.lib.user)
                    .json(body),
            )
            .await
    }
}

#[tokio::test]
async fn a_koreader_push_updates_the_web_progress_of_an_epub_and_a_pdf() {
    let l = linked().await;
    assert_eq!(l.web_progress(l.epub_item).await, json!(null));

    // First push for a book nobody asked the hash of yet: it is hashed on the miss and linked.
    let xp = "/body/DocFragment[3]/body/p[12]/text().5";
    let r = l.f.put(&l.epub_doc, xp, 0.31).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let web = l.web_progress(l.epub_item).await;
    assert!(
        (web["percent"].as_f64().unwrap() - 31.0).abs() < 1e-9,
        "{web}"
    );
    assert_eq!(web["locator"]["locations"]["totalProgression"], 0.31);
    assert_eq!(web["locator"]["koreader"]["progress"], xp);
    assert_eq!(web["locator"]["koreader"]["document"], l.epub_doc.as_str());
    assert!(web["updated_at"].as_i64().unwrap() > 1_700_000_000);

    // A PDF: KOReader's progress is the page.
    l.f.put(&l.pdf_doc, "7", 0.5).await;
    let web = l.web_progress(l.pdf_item).await;
    assert_eq!(web["percent"], 50.0);
    assert_eq!(web["locator"]["locations"]["position"], 7);
    assert_eq!(web["locator"]["href"], "pdf");

    // It is the user's own row: the admin has nothing, and an unknown hash links nothing.
    let r = l
        .f
        .send(Req::get(&format!("/api/v1/items/{}/progress", l.epub_item)).bearer(&l.f.lib.admin))
        .await;
    assert_eq!(r.json, json!(null));
    l.f.put("ffffffffffffffffffffffffffffffff", "5", 0.9).await;
    let all =
        l.f.send(Req::get("/api/v1/progress").bearer(&l.f.lib.user))
            .await;
    assert_eq!(all.json["progress"].as_array().unwrap().len(), 2);
}

impl Linked {
    async fn user_id(&self) -> i64 {
        db::users::find_by_username(self.f.lib.app.db(), "reader")
            .await
            .unwrap()
            .unwrap()
            .id
    }

    /// A KOReader row as if pushed at `at` (unix seconds).
    async fn kosync_at(&self, document: &str, progress: &str, percentage: f64, at: i64) {
        db::kosync::put_progress(
            self.f.lib.app.db(),
            &db::kosync::Progress {
                user_id: self.user_id().await,
                document: document.into(),
                progress: progress.into(),
                percentage,
                device: "Kobo Libra".into(),
                device_id: "A1B2C3".into(),
                updated_at: at,
            },
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_newer_web_row_is_not_overwritten_by_a_koreader_push() {
    let l = linked().await;
    let db = l.f.lib.app.db();
    // A little ahead of the push below. (A row from the far future does not count as newer: the
    // server's clock was wrong then.)
    let soon = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 + 30;
    let newer = db::progress::NewProgress {
        locator_json: r#"{"href":"c9.xhtml"}"#.into(),
        percent: 99.0,
        position_s: None,
        updated_at: soon,
        device_id: None,
    };
    db::progress::put(db, l.user_id().await, l.epub_item, &newer, 1)
        .await
        .unwrap();
    let r = l.f.put(&l.epub_doc, "/body/DocFragment[2]", 0.2).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let kept = l.web_progress(l.epub_item).await;
    assert_eq!(kept["percent"], 99.0, "the newer web row stays");
    assert_eq!(kept["locator"]["href"], "c9.xhtml");
    // KOReader's own row is still updated, and the web 409 rule is the same one.
    assert_eq!(
        l.f.get(&l.epub_doc).await.json["progress"],
        "/body/DocFragment[2]"
    );
    let r = l
        .web_put(
            l.epub_item,
            json!({"locator": {"href": "c1.xhtml"}, "percent": 5.0, "updated_at": 100}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
}

/// The web reader at `percent` of the EPUB, saved a minute ago (older than any push of the test).
async fn web_was_at(l: &Linked, item: i64, percent: f64) {
    let a_minute_ago = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 - 60;
    let body = json!({"locator": {"href": "c9.xhtml", "locations": {"position": 12}},
                      "percent": percent, "updated_at": a_minute_ago});
    let r = l.web_put(item, body).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

#[tokio::test]
async fn closing_an_out_of_date_book_in_koreader_does_not_move_the_place_back() {
    let l = linked().await;
    web_was_at(&l, l.epub_item, 60.0).await;
    // Closed where it was, and read on a little from there: both are behind the web.
    for (xp, at) in [
        ("/body/DocFragment[2]", 0.2),
        ("/body/DocFragment[3]", 0.25),
    ] {
        let r = l.f.put(&l.epub_doc, xp, at).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        let kept = l.web_progress(l.epub_item).await;
        assert_eq!(kept["percent"], 60.0, "{kept}");
        assert_eq!(kept["locator"]["href"], "c9.xhtml");
        // KOReader's own position is kept for KOReader.
        assert_eq!(l.f.get(&l.epub_doc).await.json["progress"], xp);
    }

    // Read past the web's place: now KOReader is the one that is further on.
    l.f.put(&l.epub_doc, "/body/DocFragment[7]", 0.7).await;
    let web = l.web_progress(l.epub_item).await;
    assert!(
        (web["percent"].as_f64().unwrap() - 70.0).abs() < 1e-9,
        "{web}"
    );
    // The row is KOReader's: the same device may go back, another one may not.
    l.f.put(&l.epub_doc, "/body/DocFragment[5]", 0.5).await;
    assert_eq!(l.web_progress(l.epub_item).await["percent"], 50.0);
    let r =
        l.f.put_from(&l.epub_doc, "/body/DocFragment[1]", 0.1, "Old Kindle")
            .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(l.web_progress(l.epub_item).await["percent"], 50.0);
}

#[tokio::test]
async fn a_finished_book_follows_koreader_again_once_it_is_read_there() {
    let l = linked().await;
    l.kosync_at(&l.epub_doc, "/body/DocFragment[8]", 0.8, 1_000)
        .await;
    web_was_at(&l, l.epub_item, 100.0).await;
    // Opened and closed where it was: still finished.
    l.f.put(&l.epub_doc, "/body/DocFragment[8]", 0.8).await;
    assert_eq!(l.web_progress(l.epub_item).await["percent"], 100.0);
    // Started again in KOReader.
    l.f.put(&l.epub_doc, "/body/DocFragment[1]", 0.02).await;
    assert_eq!(l.web_progress(l.epub_item).await["percent"], 2.0);
}

#[tokio::test]
async fn koreader_is_still_offered_the_pdf_page_it_did_not_move_back() {
    let l = linked().await;
    web_was_at(&l, l.pdf_item, 30.0).await;
    l.f.put(&l.pdf_doc, "3", 0.075).await;
    assert_eq!(l.web_progress(l.pdf_item).await["percent"], 30.0);
    // The push is newer than the web's page, but the web is the one further on.
    let r = l.f.get(&l.pdf_doc).await;
    assert_eq!(r.json["progress"], "12");
    assert_eq!(r.json["device"], "moreader web");
}

#[tokio::test]
async fn koreader_gets_the_web_page_of_a_pdf_when_the_web_is_newer() {
    let l = linked().await;
    let web_pdf = |page: i64, percent: f64| {
        json!({"locator": {"href": "pdf",
                           "locations": {"position": page, "totalProgression": percent / 100.0}},
               "percent": percent, "updated_at": 4_000_000_000i64})
    };

    // The web reader is on page 12 and KOReader has never pushed: it is told page 12.
    let r = l.web_put(l.pdf_item, web_pdf(12, 30.0)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let web_ts = r.json["updated_at"].as_i64().unwrap();
    let r = l.f.get(&l.pdf_doc).await;
    assert_eq!(r.json["document"], l.pdf_doc.as_str());
    assert_eq!(r.json["progress"], "12");
    assert_eq!(r.json["percentage"], 0.3);
    assert_eq!(r.json["device"], "moreader web");
    assert_eq!(r.json["device_id"], "moreader-web");
    assert_eq!(r.json["timestamp"], web_ts);

    // KOReader pushed page 3 long ago: the web (newer) still wins.
    l.kosync_at(&l.pdf_doc, "3", 0.075, 1_000).await;
    assert_eq!(l.f.get(&l.pdf_doc).await.json["progress"], "12");

    // KOReader pushes page 20 now: its row is at least as new, so KOReader gets its own row
    // back, and the web row follows it.
    l.f.put(&l.pdf_doc, "20", 0.5).await;
    let r = l.f.get(&l.pdf_doc).await;
    assert_eq!(r.json["progress"], "20");
    assert_eq!(r.json["device"], "Kobo Libra");
    assert_eq!(
        l.web_progress(l.pdf_item).await["locator"]["locations"]["position"],
        20
    );

    // Another user's web progress is never offered.
    l.f.lib.app.create_user(&l.f.lib.admin, "sam", "user").await;
    let sam = l.f.lib.app.token("sam", "t").await;
    let (_, sam_secret) = l.f.lib.app.app_password(&sam, "KOReader", "any").await;
    let r =
        l.f.send(
            Req::get(&format!("/koreader/syncs/progress/{}", l.pdf_doc)).kosync("sam", &sam_secret),
        )
        .await;
    assert_eq!(r.json, json!({}));
}

#[tokio::test]
async fn koreader_gets_its_own_position_for_an_epub_that_cannot_be_read() {
    let l = linked().await;
    l.f.put(&l.epub_doc, "/body/DocFragment[2]", 0.2).await;
    l.web_put(
        l.epub_item,
        json!({"locator": {"href": "c5.xhtml", "locations": {"cfi": "epubcfi(/6/10)", "totalProgression": 0.6}},
               "percent": 60.0, "updated_at": 4_000_000_000i64}),
    )
    .await;
    let r = l.f.get(&l.epub_doc).await;
    // A percentage alone cannot be applied by KOReader (it jumps with `progress`), and no pointer
    // can be made from a file that is no EPUB: the stored KOReader position comes back.
    assert_eq!(r.json["progress"], "/body/DocFragment[2]");
    assert_eq!(r.json["percentage"], 0.2);
    assert_eq!(r.json["device"], "Kobo Libra");
}

/// The folder of the library is not there for a while (its dataset is not mounted), and a file that
/// can never be read comes first.
#[tokio::test]
async fn a_file_that_cannot_be_hashed_now_is_hashed_later() {
    let f = Fixture::new().await;
    let bytes = pseudo_random(50_000);
    f.lib.write("Dune.epub", &bytes);
    let ghost = f.lib.work("Ghost", "Nobody").await;
    f.lib
        .item(ghost, ItemKind::Epub, "Ghost.epub", &[("Ghost.epub", 1)])
        .await;
    let dune = f.lib.work("Dune", "Frank Herbert").await;
    let (item, _) = f
        .lib
        .item(dune, ItemKind::Epub, "Dune.epub", &[("Dune.epub", 50_000)])
        .await;
    let document = reference_partial_md5(&bytes);
    let linked = async || {
        let r = f
            .send(Req::get("/api/v1/koreader/progress").bearer(&f.lib.user))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        r.json[0]["item_id"].clone()
    };

    let (there, away) = (f.lib.dir.path(), f.lib.dir.path().with_extension("away"));
    std::fs::rename(there, &away).unwrap();
    f.put(&document, "/body/DocFragment[2]", 0.2).await;
    assert_eq!(linked().await, json!(null));
    // An empty folder in its place is the same.
    std::fs::create_dir(there).unwrap();
    assert_eq!(linked().await, json!(null));

    std::fs::remove_dir(there).unwrap();
    std::fs::rename(&away, there).unwrap();
    assert_eq!(linked().await, item);
}

// --- Places in EPUBs (ADR 0011, amendment 2027-01-01) ----------------------------------------

const COVER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>c</title></head><body><div><img src="c.png" alt=""/></div></body></html>"#;
const ONE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>1</title></head>
<body>
<h1>One</h1>
<p>It was a <em>bright</em> cold day in April, and the clocks were striking thirteen.</p>
<p>Winston slipped quickly through the glass doors.</p>
</body></html>
"#;
const TWO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>2</title></head>
<body>
<h1>Two</h1>
<p>Outside, even through the shut window-pane, the world looked cold.</p>
<p>Down in the street little eddies of wind were whirling dust.</p>
<p>There seemed to be no colour in anything 🐱 except the posters.</p>
</body></html>
"#;
const NOTES: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>n</title></head><body><p>A note that is not part of the reading order at all.</p></body></html>"#;

/// "eddies" in the second chapter: the 2nd `p`, after "Down in the street little ".
const EDDIES: &str = "/body/DocFragment[3]/body/p[2]/text()[1].26";
/// The text of the chapter before it: "Two", the first paragraph, and those 26.
fn eddies_offset() -> usize {
    "Two".len() + "Outside, even through the shut window-pane, the world looked cold.".len() + 26
}
fn chars_of_two() -> usize {
    "Two".len()
        + "Outside, even through the shut window-pane, the world looked cold.".len()
        + "Down in the street little eddies of wind were whirling dust.".len()
        + "There seemed to be no colour in anything 🐱 except the posters."
            .chars()
            .count()
}

fn novel(path: &std::path::Path) {
    let container: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let opf: &[u8] = br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0">
<manifest>
<item id="cover" href="cover.xhtml" media-type="application/xhtml+xml"/>
<item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/>
<item id="c2" href="c%202.xhtml" media-type="application/xhtml+xml"/>
<item id="notes" href="notes.xhtml" media-type="application/xhtml+xml"/>
</manifest>
<spine><itemref idref="cover"/><itemref idref="c1"/><itemref idref="c2"/><itemref idref="notes" linear="no"/></spine>
</package>"#;
    scanner::testutil::write_zip(
        path,
        &[
            ("mimetype", b"application/epub+zip".as_slice()),
            ("META-INF/container.xml", container),
            ("OEBPS/content.opf", opf),
            ("OEBPS/cover.xhtml", COVER.as_bytes()),
            ("OEBPS/c1.xhtml", ONE.as_bytes()),
            ("OEBPS/c 2.xhtml", TWO.as_bytes()),
            ("OEBPS/notes.xhtml", NOTES.as_bytes()),
        ],
    );
}

/// A library with the book above, that KOReader can name by hash.
async fn reading() -> Linked {
    let f = Fixture::new().await;
    let path = f.lib.dir.path().join("Novel.epub");
    novel(&path);
    let bytes = std::fs::read(&path).unwrap();
    let work = f.lib.work("Nineteen", "George").await;
    let size = bytes.len() as i64;
    let (epub_item, _) = f
        .lib
        .item(work, ItemKind::Epub, "Novel.epub", &[("Novel.epub", size)])
        .await;
    Linked {
        epub_doc: reference_partial_md5(&bytes),
        pdf_doc: String::new(),
        f,
        epub_item,
        pdf_item: 0,
    }
}

fn a_minute_ago() -> i64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 - 60
}

/// The web reader or the app saves `locator`.
async fn saves(l: &Linked, token: &str, locator: serde_json::Value, percent: f64, at: i64) {
    let r =
        l.f.send(
            Req::put(&format!("/api/v1/items/{}/progress", l.epub_item))
                .bearer(token)
                .json(json!({"locator": locator, "percent": percent, "updated_at": at})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
}

/// `[1]` on every step that has no index, as KOReader writes it in books opened first since August 2026.
fn on_every_step(pointer: &str) -> String {
    let (path, offset) = pointer.rsplit_once('.').unwrap();
    let steps = path.split('/').map(|step| {
        if step.is_empty() || step.ends_with(']') {
            step.to_owned()
        } else {
            format!("{step}[1]")
        }
    });
    format!("{}.{offset}", steps.collect::<Vec<_>>().join("/"))
}

#[tokio::test]
async fn a_koreader_place_becomes_a_place_the_web_and_the_app_open() {
    let l = reading().await;
    let r = l.f.put(&l.epub_doc, EDDIES, 0.5).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let web = l.web_progress(l.epub_item).await;
    let locator = &web["locator"];
    assert_eq!(locator["href"], "OEBPS/c 2.xhtml", "{web}");
    assert_eq!(locator["type"], "application/xhtml+xml");
    let progression = locator["locations"]["progression"].as_f64().unwrap();
    assert!(
        (progression - eddies_offset() as f64 / chars_of_two() as f64).abs() < 1e-9,
        "{progression}"
    );
    // As foliate-js counts it: by the bytes of the entries, the notes (linear="no") not at all.
    let before = (COVER.len() + ONE.len()) as f64;
    let total = (before + progression * TWO.len() as f64) / (before + TWO.len() as f64);
    let stored = locator["locations"]["totalProgression"].as_f64().unwrap();
    assert!((stored - total).abs() < 1e-9, "{stored} {total}");
    assert!((web["percent"].as_f64().unwrap() - total * 100.0).abs() < 1e-9);
    assert!(
        locator["text"]["after"]
            .as_str()
            .unwrap()
            .starts_with("eddies of wind"),
        "{locator}"
    );
    assert!(
        locator["text"]["before"]
            .as_str()
            .unwrap()
            .ends_with("little ")
    );
    assert_eq!(locator["koreader"]["progress"], EDDIES);

    // A book opened first in a newer KOReader has an index on every step: the same place.
    let newer = on_every_step(EDDIES);
    l.f.put(&l.epub_doc, &newer, 0.5).await;
    let web = l.web_progress(l.epub_item).await;
    assert_eq!(web["locator"]["href"], "OEBPS/c 2.xhtml", "{web}");
    assert_eq!(
        web["locator"]["locations"]["progression"].as_f64(),
        Some(progression)
    );
    assert_eq!(web["locator"]["koreader"]["progress"], newer);

    // The last page is a finished book, although it starts before the end.
    l.f.put(&l.epub_doc, "/body/DocFragment[3]/body/p[3]/text().0", 1.0)
        .await;
    let web = l.web_progress(l.epub_item).await;
    assert_eq!(web["percent"], 100.0);
    assert_eq!(web["locator"]["href"], "OEBPS/c 2.xhtml");
}

#[tokio::test]
async fn a_pointer_that_is_not_found_leaves_the_percentage_as_before() {
    let l = reading().await;
    for pointer in [
        "/body/DocFragment[3]/body/p[9]/text().0",
        "/body/DocFragment[9]/body/p/text().0",
        "/body/DocFragment/body/p/text().0",
        "/FictionBook/body/section/p[1]/text().0",
    ] {
        l.f.put(&l.epub_doc, pointer, 0.4).await;
        let web = l.web_progress(l.epub_item).await;
        assert_eq!(web["percent"], 40.0, "{pointer}: {web}");
        assert_eq!(web["locator"]["href"], "");
        assert_eq!(web["locator"]["locations"]["totalProgression"], 0.4);
        assert_eq!(web["locator"]["koreader"]["progress"], pointer);
    }
    // The file is gone meanwhile: the same.
    std::fs::remove_file(l.f.lib.dir.path().join("Novel.epub")).unwrap();
    let r = l.f.put(&l.epub_doc, EDDIES, 0.5).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(l.web_progress(l.epub_item).await["percent"], 50.0);
}

#[tokio::test]
async fn koreader_is_sent_to_the_place_of_the_web_and_of_the_app() {
    let l = reading().await;
    let later = a_minute_ago();
    let inside_eddies = (eddies_offset() + 3) as f64 / chars_of_two() as f64;
    let in_eddies =
        json!({"href": "OEBPS/c%202.xhtml", "locations": {"progression": inside_eddies}});

    // KOReader never pushed this book: it is sent to the web's place all the same.
    saves(&l, &l.f.lib.user, in_eddies.clone(), 70.0, later - 1).await;
    assert_eq!(l.f.get(&l.epub_doc).await.json["progress"], EDDIES);

    l.kosync_at(
        &l.epub_doc,
        "/body/DocFragment[2]/body/p[1]/text().0",
        0.1,
        1_000,
    )
    .await;

    // The web reader: a CFI at "slipped" (chapter 2 of the spine, 2nd `p`, 8 into its text). The
    // progression is only about right, and loses against it.
    saves(
        &l,
        &l.f.lib.user,
        json!({"href": "OEBPS/c1.xhtml",
               "locations": {"cfi": "epubcfi(/6/4!/4/6,/1:8,/1:15)",
                             "progression": 0.1, "totalProgression": 0.3}}),
        30.0,
        later,
    )
    .await;
    let r = l.f.get(&l.epub_doc).await;
    assert_eq!(
        r.json["progress"], "/body/DocFragment[2]/body/p[2]/text()[1].8",
        "{:?}",
        r.json
    );
    assert_eq!(r.json["percentage"], 0.3);
    assert_eq!(r.json["timestamp"], later);
    assert_eq!(r.json["device_id"], "moreader-web");
    assert_eq!(r.json["device"], "test");

    // The app: the chapter and the share of it, from the start of the word there.
    let phone = l.f.lib.app.token("reader", "Pixel 8").await;
    saves(&l, &phone, in_eddies, 70.0, later + 1).await;
    let r = l.f.get(&l.epub_doc).await;
    assert_eq!(r.json["progress"], EDDIES, "{:?}", r.json);
    assert_eq!(r.json["device"], "Pixel 8");

    // A highlight-like locator with words and no CFI: the words decide.
    saves(
        &l,
        &phone,
        json!({"href": "OEBPS/c1.xhtml", "locations": {"progression": 0.9},
               "text": {"after": "the clocks were striking"}}),
        20.0,
        later + 2,
    )
    .await;
    assert_eq!(
        l.f.get(&l.epub_doc).await.json["progress"],
        "/body/DocFragment[2]/body/p[1]/text()[2].24"
    );

    // Nothing to go by: KOReader gets its own place back.
    for (i, locator) in [
        json!({"href": "OEBPS/gone.xhtml", "locations": {"progression": 0.5}}),
        json!({"href": "OEBPS/c1.xhtml", "locations": {"totalProgression": 0.5}}),
    ]
    .into_iter()
    .enumerate()
    {
        saves(&l, &phone, locator, 50.0, later + 3 + i as i64).await;
        let r = l.f.get(&l.epub_doc).await;
        assert_eq!(
            r.json["progress"],
            "/body/DocFragment[2]/body/p[1]/text().0"
        );
        assert_eq!(r.json["device"], "Kobo Libra");
    }
}

#[tokio::test]
async fn the_push_after_a_jump_leaves_the_webs_own_place() {
    let l = reading().await;
    // Further into the word than the pointer KOReader is sent, which starts at the word.
    let inside = (eddies_offset() + 3) as f64 / chars_of_two() as f64;
    let locator = json!({"href": "OEBPS/c%202.xhtml", "locations": {"progression": inside}});
    // A finished book: any push after a move would otherwise take the row.
    saves(&l, &l.f.lib.user, locator.clone(), 99.5, a_minute_ago()).await;
    let r = l.f.get(&l.epub_doc).await;
    let sent = r.json["progress"].as_str().unwrap().to_owned();
    assert_eq!(sent, EDDIES);
    // As it was sent, and as a newer KOReader may write it.
    for pushed in [sent.clone(), on_every_step(&sent)] {
        l.f.put(&l.epub_doc, &pushed, 0.75).await;
        let web = l.web_progress(l.epub_item).await;
        assert_eq!(web["locator"], locator, "{pushed}: {web}");
        assert_eq!(web["percent"], 99.5);
    }
}

#[tokio::test]
async fn which_place_is_further_on_is_told_by_the_book_not_by_the_percent() {
    let l = reading().await;
    let in_two = json!({"href": "OEBPS/c%202.xhtml", "locations": {"progression": 0.5}});
    // The web is in the last chapter, whatever its percent says.
    saves(&l, &l.f.lib.user, in_two.clone(), 10.0, a_minute_ago()).await;
    l.f.put(&l.epub_doc, "/body/DocFragment[2]/body/p[2]/text().0", 0.9)
        .await;
    assert_eq!(l.web_progress(l.epub_item).await["locator"], in_two);
    // And KOReader is sent there, although its own push is the newer one.
    let r = l.f.get(&l.epub_doc).await;
    assert_eq!(r.json["device_id"], "moreader-web", "{:?}", r.json);
    assert!(
        r.json["progress"]
            .as_str()
            .unwrap()
            .starts_with("/body/DocFragment[3]/")
    );

    // The web is in the first chapter with a high percent: KOReader further on takes the row.
    let in_one = json!({"href": "OEBPS/c1.xhtml", "locations": {"progression": 0.1}});
    saves(&l, &l.f.lib.user, in_one, 90.0, a_minute_ago() + 30).await;
    l.f.put(&l.epub_doc, EDDIES, 0.2).await;
    let web = l.web_progress(l.epub_item).await;
    assert_eq!(web["locator"]["koreader"]["progress"], EDDIES, "{web}");
}

#[tokio::test]
async fn a_book_of_one_chapter_needs_no_number_for_it() {
    let f = Fixture::new().await;
    let path = f.lib.dir.path().join("One.epub");
    // Its chapter holds a table of contents ("One") and a paragraph ("Hello").
    scanner::testutil::write_epub(&path, "<dc:title>One</dc:title>", false);
    let bytes = std::fs::read(&path).unwrap();
    let work = f.lib.work("One", "A").await;
    let size = bytes.len() as i64;
    let (item, _) = f
        .lib
        .item(work, ItemKind::Epub, "One.epub", &[("One.epub", size)])
        .await;
    let document = reference_partial_md5(&bytes);
    f.put(&document, "/body/DocFragment/body/p/text().2", 0.5)
        .await;
    let r = f
        .send(Req::get(&format!("/api/v1/items/{item}/progress")).bearer(&f.lib.user))
        .await;
    assert_eq!(r.json["locator"]["href"], "OEBPS/c1.xhtml", "{:?}", r.json);
    assert_eq!(r.json["locator"]["locations"]["progression"], 0.625);
    assert_eq!(r.json["percent"], 62.5);
}
