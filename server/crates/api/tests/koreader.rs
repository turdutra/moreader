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
        self.send(self.auth(Req::put("/koreader/syncs/progress")).json(json!({
            "document": document,
            "progress": progress,
            "percentage": percentage,
            "device": "Kobo Libra",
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

    // EPUB and PDF files were hashed on demand; audio was not; the missing file is marked.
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
        db::kosync::file_md5(db, ghost_files[0])
            .await
            .unwrap()
            .as_deref(),
        Some("")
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
