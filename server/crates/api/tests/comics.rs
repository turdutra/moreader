//! Comics over HTTP (ADR 0012): pages in every archive format and in a folder of images, resized
//! pages and the page cache, series pages, comic progress, the new work fields and OPDS.

mod common;

use std::path::Path;
use std::time::Duration;

use axum::http::StatusCode;
use common::{Library, Req};
use image::{Rgba, RgbaImage};
use ingest::FsCoverSink;
use scanner::ScanOptions;
use scanner::testutil::{write_7z, write_rar, write_tar, write_zip};
use serde_json::{Value, json};

/// A decodable PNG, `w` by `h`, of one colour per `seed`.
fn png(w: u32, h: u32, seed: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    RgbaImage::from_pixel(w, h, Rgba([seed.wrapping_mul(40), 30, 200 - seed, 255]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn pages() -> Vec<(String, Vec<u8>)> {
    (1..=3u8)
        .map(|i| (format!("{i:03}.png"), png(800, 1200, i)))
        .collect()
}

fn borrowed(p: &[(String, Vec<u8>)]) -> Vec<(&str, &[u8])> {
    p.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect()
}

/// Scan and ingest the library folder.
async fn ingest(lib: &Library) {
    let library = db::libraries::get(lib.app.db(), lib.library_id)
        .await
        .unwrap()
        .unwrap();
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
    let (id,): (i64,) = sqlx::query_as("SELECT id FROM items WHERE root_path = ?")
        .bind(root_path)
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap_or_else(|e| panic!("no item at {root_path}: {e}"));
    id
}

async fn work_of(lib: &Library, item: i64) -> i64 {
    db::items::get(lib.app.db(), item)
        .await
        .unwrap()
        .unwrap()
        .work_id
}

fn cache_dirs(lib: &Library) -> Vec<std::path::PathBuf> {
    let root = lib.app.config.path().join("cache/pages");
    match std::fs::read_dir(root) {
        Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
        Err(_) => Vec::new(),
    }
}

/// How many archives were extracted into the cache.
fn extractions(lib: &Library) -> usize {
    let dirs = cache_dirs(lib);
    dirs.iter().filter(|d| d.join("done").exists()).count()
}

fn dimensions(bytes: &[u8]) -> (u32, u32) {
    let img = image::load_from_memory(bytes).unwrap();
    (img.width(), img.height())
}

#[tokio::test]
async fn every_format_lists_its_pages_and_serves_them() {
    let lib = Library::new().await;
    let p = pages();
    let entries = borrowed(&p);
    write_zip(&lib.dir.path().join("Zip v01.cbz"), &entries);
    write_tar(&lib.dir.path().join("Tar v02.cbt"), &entries);
    write_7z(&lib.dir.path().join("Seven v03.cb7"), &entries);
    write_rar(&lib.dir.path().join("Rar v04.cbr"), &entries, false);
    write_rar(&lib.dir.path().join("Solid v05.cbr"), &entries, true);
    ingest(&lib).await;

    for (file, solid_cache) in [
        ("Zip v01.cbz", false),
        ("Tar v02.cbt", false),
        ("Seven v03.cb7", true),
        ("Rar v04.cbr", true),
        ("Solid v05.cbr", true),
    ] {
        let item = item_at(&lib, file).await;
        let listing = lib.get(&format!("/api/v1/items/{item}/pages")).await;
        assert_eq!(listing.status, StatusCode::OK, "{file}: {:?}", listing.json);
        assert_eq!(listing.json["count"], 3, "{file}");
        let names: Vec<&str> = listing.json["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["001.png", "002.png", "003.png"], "{file}");
        assert_eq!(listing.json["pages"][1]["index"], 1);
        assert!(listing.json["pages"][1]["width"].is_null());
        assert!(listing.json["pages"][1]["height"].is_null());

        let before = extractions(&lib);
        for (i, (_, bytes)) in p.iter().enumerate() {
            let r = lib.get(&format!("/api/v1/items/{item}/pages/{i}")).await;
            assert_eq!(r.status, StatusCode::OK, "{file} page {i}");
            assert_eq!(r.header("content-type"), "image/png", "{file}");
            assert_eq!(&r.body, bytes, "{file} page {i}");
            assert!(r.header("etag").starts_with('"'));
            assert_eq!(r.header("cache-control"), "private, max-age=86400");
        }
        // The last page is served as soon as it is there; the note that all are comes after it.
        let wanted = usize::from(solid_cache);
        for _ in 0..400 {
            if extractions(&lib) - before == wanted {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(extractions(&lib) - before, wanted, "{file}: extractions");
    }
}

#[tokio::test]
async fn solid_archives_are_extracted_once_for_concurrent_requests() {
    let lib = Library::new().await;
    let p = pages();
    write_rar(&lib.dir.path().join("Solid v01.cbr"), &borrowed(&p), true);
    ingest(&lib).await;
    let item = item_at(&lib, "Solid v01.cbr").await;
    let uris: Vec<String> = (0..3)
        .cycle()
        .take(9)
        .map(|i| format!("/api/v1/items/{item}/pages/{i}"))
        .collect();
    let results = futures_all(&lib, &uris).await;
    for (n, r) in results.iter().enumerate() {
        assert_eq!(r.status, StatusCode::OK);
        assert_eq!(r.body, p[n % 3].1, "request {n}");
    }
    let dirs = cache_dirs(&lib);
    assert_eq!(dirs.len(), 1, "one extraction: {dirs:?}");
    // The last page was served as soon as it was there; the note that all are comes after it.
    while extractions(&lib) == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    for name in ["index", "done", "p00000", "p00001", "p00002"] {
        assert!(dirs[0].join(name).exists(), "{name}");
    }
    assert!(
        std::fs::read_dir(&dirs[0])
            .unwrap()
            .flatten()
            .all(|e| e.path().extension().is_none_or(|x| x != "tmp")),
        "no temporary files are left"
    );
}

/// Several clients open the same solid comic at once and ask for the same small pictures. Whoever makes
/// one gives its turn back while the archive is extracted: those that wait for that picture must not
/// hold all the turns meanwhile, or nobody ever goes on.
#[tokio::test]
async fn the_same_thumbnail_of_a_solid_archive_can_be_asked_for_many_times_at_once() {
    let lib = Library::new().await;
    let p = pages();
    write_rar(&lib.dir.path().join("Solid v01.cbr"), &borrowed(&p), true);
    ingest(&lib).await;
    let item = item_at(&lib, "Solid v01.cbr").await;
    let uris: Vec<String> = (0..3)
        .cycle()
        .take(12)
        .map(|i| format!("/api/v1/items/{item}/pages/{i}?width=200"))
        .collect();
    let results = tokio::time::timeout(Duration::from_secs(20), futures_all(&lib, &uris))
        .await
        .expect("the requests wait for each other");
    for r in &results {
        assert_eq!(r.status, StatusCode::OK);
        assert_eq!(dimensions(&r.body), (200, 300));
    }
}

async fn futures_all(lib: &Library, uris: &[String]) -> Vec<common::Res> {
    let mut out = Vec::new();
    // `oneshot` futures are polled one after the other here; interleave them by spawning.
    let mut handles = Vec::new();
    for uri in uris {
        let router = lib.app.router.clone();
        let token = lib.user.clone();
        let uri = uri.clone();
        handles.push(tokio::spawn(async move {
            use http_body_util::BodyExt;
            use tower::ServiceExt;
            let (status, headers, body) = {
                let req = axum::http::Request::builder()
                    .uri(&uri)
                    .header("authorization", format!("Bearer {token}"))
                    .body(axum::body::Body::empty())
                    .unwrap();
                let response = router.oneshot(req).await.unwrap();
                let status = response.status();
                let headers = response.headers().clone();
                (
                    status,
                    headers,
                    response.into_body().collect().await.unwrap().to_bytes(),
                )
            };
            common::Res {
                status,
                headers,
                json: Value::Null,
                body: body.to_vec(),
            }
        }));
    }
    for h in handles {
        out.push(h.await.unwrap());
    }
    out
}

/// Three pages of about `kb` KB each that do not compress to nothing.
fn heavy_pages(kb: usize) -> Vec<(String, Vec<u8>)> {
    (1..=3u8)
        .map(|i| {
            let data: Vec<u8> = (0..kb as u32 * 1024)
                .map(|n| (n.wrapping_mul(u32::from(i) * 7919) >> 5) as u8)
                .collect();
            (format!("{i:03}.png"), data)
        })
        .collect()
}

/// The bytes of all pages in the page cache.
fn cache_size(lib: &Library) -> u64 {
    cache_dirs(lib)
        .iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .filter(|f| f.file_name().to_string_lossy().starts_with('p'))
        .map(|f| f.metadata().map_or(0, |m| m.len()))
        .sum()
}

#[tokio::test]
async fn a_solid_archive_bigger_than_the_cache_is_refused_without_filling_it() {
    let lib = Library::new().await;
    let p = heavy_pages(100);
    write_7z(&lib.dir.path().join("Seven v01.cb7"), &borrowed(&p));
    write_rar(&lib.dir.path().join("Rar v02.cbr"), &borrowed(&p), true);
    write_zip(&lib.dir.path().join("Zip v03.cbz"), &borrowed(&p));
    ingest(&lib).await;
    let _ = lib.app.state.clone().with_page_cache_limit(250 * 1024);

    for file in ["Seven v01.cb7", "Rar v02.cbr"] {
        let item = item_at(&lib, file).await;
        let listing = lib.get(&format!("/api/v1/items/{item}/pages")).await;
        assert_eq!(listing.status, StatusCode::OK, "listing reads no pages");
        for _ in 0..2 {
            let r = lib.get(&format!("/api/v1/items/{item}/pages/0")).await;
            assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{file}");
            assert_eq!(r.error_code(), "comic_too_large", "{file}");
        }
        assert_eq!(cache_size(&lib), 0, "{file}");
    }
    // A zip is read page by page: its size does not matter.
    let item = item_at(&lib, "Zip v03.cbz").await;
    let r = lib.get(&format!("/api/v1/items/{item}/pages/2")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, p[2].1);
}

#[tokio::test]
async fn an_extraction_evicts_the_others_to_stay_within_the_cache_limit() {
    let lib = Library::new().await;
    let p = heavy_pages(100);
    write_7z(&lib.dir.path().join("Seven v01.cb7"), &borrowed(&p));
    write_rar(&lib.dir.path().join("Rar v02.cbr"), &borrowed(&p), true);
    ingest(&lib).await;
    // Room for one of the two (300 KB of pages each).
    let limit = 500 * 1024;
    let _ = lib.app.state.clone().with_page_cache_limit(limit);
    let seven = item_at(&lib, "Seven v01.cb7").await;
    let rar = item_at(&lib, "Rar v02.cbr").await;

    for item in [seven, rar, seven] {
        for (i, (_, bytes)) in p.iter().enumerate() {
            let r = lib.get(&format!("/api/v1/items/{item}/pages/{i}")).await;
            assert_eq!(r.status, StatusCode::OK, "item {item} page {i}");
            assert_eq!(&r.body, bytes);
            assert_eq!(r.header("content-length"), bytes.len().to_string());
        }
        assert_eq!(cache_dirs(&lib).len(), 1, "the other one is gone");
        assert!(cache_size(&lib) <= limit, "{}", cache_size(&lib));
    }

    // A page that went missing from a finished extraction is made again.
    let folder = &cache_dirs(&lib)[0];
    std::fs::remove_file(folder.join("p00001")).unwrap();
    let r = lib.get(&format!("/api/v1/items/{seven}/pages/1")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, p[1].1);
}

#[tokio::test]
async fn two_solid_archives_asked_for_together_are_both_served() {
    let lib = Library::new().await;
    let p = pages();
    write_7z(&lib.dir.path().join("Seven v01.cb7"), &borrowed(&p));
    write_rar(&lib.dir.path().join("Rar v02.cbr"), &borrowed(&p), true);
    ingest(&lib).await;
    let seven = item_at(&lib, "Seven v01.cb7").await;
    let rar = item_at(&lib, "Rar v02.cbr").await;
    let uris: Vec<String> = [seven, rar]
        .iter()
        .flat_map(|item| (0..3).map(move |i| format!("/api/v1/items/{item}/pages/{i}?width=200")))
        .collect();
    for r in futures_all(&lib, &uris).await {
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        assert_eq!(dimensions(&r.body), (200, 300));
    }
}

#[tokio::test]
async fn a_page_over_the_cap_is_refused() {
    let lib = Library::new().await;
    let pages_dir = lib.dir.path().join("Folder");
    std::fs::create_dir(&pages_dir).unwrap();
    std::fs::write(pages_dir.join("001.png"), png(10, 10, 1)).unwrap();
    std::fs::write(pages_dir.join("002.png"), png(10, 10, 2)).unwrap();
    ingest(&lib).await;
    let item = item_at(&lib, "Folder").await;
    // Grown after the scan.
    let file = std::fs::File::options()
        .write(true)
        .open(pages_dir.join("002.png"))
        .unwrap();
    file.set_len(32 * 1024 * 1024 + 1).unwrap();
    let r = lib.get(&format!("/api/v1/items/{item}/pages/1")).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{:?}", r.json);
    assert!(
        r.json["message"].as_str().unwrap().contains("32 MiB"),
        "{:?}",
        r.json
    );
    let r = lib.get(&format!("/api/v1/items/{item}/pages/0")).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn pages_can_be_scaled_and_are_cached_and_revalidated() {
    let lib = Library::new().await;
    let p = pages();
    write_zip(&lib.dir.path().join("Zip v01.cbz"), &borrowed(&p));
    ingest(&lib).await;
    let item = item_at(&lib, "Zip v01.cbz").await;
    let uri = format!("/api/v1/items/{item}/pages/0");

    let scaled = lib.get(&format!("{uri}?width=300")).await;
    assert_eq!(scaled.status, StatusCode::OK);
    assert_eq!(scaled.header("content-type"), "image/jpeg");
    assert_eq!(dimensions(&scaled.body), (300, 450));
    let dirs = cache_dirs(&lib);
    assert_eq!(dirs.len(), 1);
    assert!(
        dirs[0].join("w300-00000.jpg").exists(),
        "the copy is cached"
    );
    let again = lib.get(&format!("{uri}?width=300")).await;
    assert_eq!(again.body, scaled.body);
    assert_eq!(again.header("etag"), scaled.header("etag"));

    // `maxWidth` is the OPDS-PSE name for the same thing.
    let max = lib.get(&format!("{uri}?maxWidth=300")).await;
    assert_eq!(max.body, scaled.body);

    // Never enlarged; width 0 means "as it is".
    let wide = lib.get(&format!("{uri}?width=2000")).await;
    assert_eq!(wide.header("content-type"), "image/png");
    assert_eq!(wide.body, p[0].1);
    assert_eq!(lib.get(&format!("{uri}?width=0")).await.body, p[0].1);

    for bad in ["width=5000", "width=abc", "width=-3"] {
        let r = lib.get(&format!("{uri}?{bad}")).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(r.error_code(), "invalid_request");
    }

    // ETag: a revalidation is a 304, a different page or width is a different tag.
    let first = lib.get(&uri).await;
    let etag = first.header("etag").to_owned();
    let r = lib
        .app
        .send(
            Req::get(&uri)
                .bearer(&lib.user)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_MODIFIED);
    assert_eq!(r.header("etag"), etag);
    assert!(r.body.is_empty());
    let other = lib.get(&format!("/api/v1/items/{item}/pages/1")).await;
    assert_ne!(other.header("etag"), etag);
    assert_ne!(scaled.header("etag"), etag);
    let r = lib
        .app
        .send(
            Req::get(&format!("{uri}?width=300"))
                .bearer(&lib.user)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "the tag of the original is not the scaled one's"
    );
}

/// Overwrite `at..at + bytes.len()` of a file of the library and put its time back: a test that
/// something is not read again.
fn spoil(path: &Path, at: u64, bytes: &[u8]) {
    use std::io::{Seek, SeekFrom, Write};
    let mut file = std::fs::File::options().write(true).open(path).unwrap();
    let time = file.metadata().unwrap().modified().unwrap();
    file.seek(SeekFrom::Start(at)).unwrap();
    file.write_all(bytes).unwrap();
    file.set_modified(time).unwrap();
}

#[tokio::test]
async fn an_archive_is_opened_once_and_its_index_kept() {
    let lib = Library::new().await;
    let p = pages();
    write_zip(&lib.dir.path().join("Zip v01.cbz"), &borrowed(&p));
    write_tar(&lib.dir.path().join("Tar v02.cbt"), &borrowed(&p));
    ingest(&lib).await;
    for file in ["Zip v01.cbz", "Tar v02.cbt"] {
        let path = lib.dir.path().join(file);
        let item = item_at(&lib, file).await;
        let uri = format!("/api/v1/items/{item}/pages");
        let listing = lib.get(&uri).await;
        assert_eq!(listing.json["count"], 3, "{file}");

        // Without its directory the file cannot be opened as an archive any more: the list and
        // the pages come from what was kept.
        let size = std::fs::metadata(&path).unwrap().len();
        let directory = if file.ends_with("cbz") { size - 100 } else { 0 };
        spoil(&path, directory, &[0; 100]);
        assert_eq!(lib.get(&uri).await.json, listing.json, "{file}");
        for (i, (_, bytes)) in p.iter().enumerate() {
            assert_eq!(&lib.get(&format!("{uri}/{i}")).await.body, bytes, "{file}");
        }
        assert_eq!(
            lib.get(&format!("{uri}/3")).await.error_code(),
            "no_such_page"
        );

        // Without the index it is opened again, and that shows.
        for dir in cache_dirs(&lib) {
            std::fs::remove_dir_all(dir).unwrap();
        }
        let r = lib.get(&uri).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::UNPROCESSABLE_ENTITY, "not_a_comic"),
            "{file}"
        );
    }
}

#[tokio::test]
async fn a_file_that_was_replaced_is_read_anew_also_before_a_scan() {
    let lib = Library::new().await;
    let path = lib.dir.path().join("Zip v01.cbz");
    let p = pages();
    write_zip(&path, &borrowed(&p));
    ingest(&lib).await;
    let item = item_at(&lib, "Zip v01.cbz").await;
    let uri = format!("/api/v1/items/{item}/pages");
    assert_eq!(lib.get(&uri).await.json["count"], 3);
    let scaled = lib.get(&format!("{uri}/1?width=20")).await;
    assert_eq!(dimensions(&scaled.body), (20, 30));

    let new = [
        ("a.png".to_owned(), png(50, 60, 4)),
        ("b.png".to_owned(), png(70, 80, 5)),
    ];
    write_zip(&path, &borrowed(&new));
    let listing = lib.get(&uri).await;
    assert_eq!(listing.json["count"], 2);
    assert_eq!(listing.json["pages"][1]["name"], "b.png");
    assert_eq!(lib.get(&format!("{uri}/1")).await.body, new[1].1);
    let scaled = lib.get(&format!("{uri}/1?width=20")).await;
    assert_eq!(dimensions(&scaled.body), (20, 23), "made from the new one");
    let r = lib.get(&format!("{uri}/2")).await;
    assert_eq!(r.error_code(), "no_such_page");
}

#[tokio::test]
async fn a_damaged_page_does_not_take_the_others_with_it() {
    let lib = Library::new().await;
    let path = lib.dir.path().join("Zip v01.cbz");
    let p = pages();
    write_zip(&path, &borrowed(&p));
    ingest(&lib).await;
    // The first bytes of the first page's header.
    spoil(&path, 0, b"PK\x03\x04junkjunk");
    spoil(&path, 40, &[0xAA; 20]);
    let item = item_at(&lib, "Zip v01.cbz").await;
    let uri = format!("/api/v1/items/{item}/pages");
    assert_eq!(lib.get(&uri).await.json["count"], 3);
    let r = lib.get(&format!("{uri}/0?width=300")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::UNPROCESSABLE_ENTITY, "not_a_comic")
    );
    assert_eq!(lib.get(&format!("{uri}/1")).await.body, p[1].1);
}

/// Noise that a PNG cannot make small, in shades of gray or not.
fn heavy_png(w: u32, h: u32, gray: bool) -> Vec<u8> {
    let mut seed = 7u32;
    let image = RgbaImage::from_fn(w, h, |x, y| {
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 29) as u8
        };
        let v = ((x / 8 + y / 8) % 200) as u8;
        let r = v + next();
        if gray {
            Rgba([r, r, r, 255])
        } else {
            Rgba([r, v + next(), 220 - v + next(), 255])
        }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[tokio::test]
async fn a_heavy_page_that_is_not_wider_becomes_a_jpeg_of_the_same_size() {
    let lib = Library::new().await;
    let p = [
        ("1.png".to_owned(), heavy_png(1000, 1200, false)),
        ("2.png".to_owned(), png(1000, 1200, 2)),
    ];
    assert!(p[0].1.len() > 1024 * 1024, "{}", p[0].1.len());
    write_zip(&lib.dir.path().join("Zip v01.cbz"), &borrowed(&p));
    ingest(&lib).await;
    let item = item_at(&lib, "Zip v01.cbz").await;
    let uri = format!("/api/v1/items/{item}/pages");

    let made = lib.get(&format!("{uri}/0?width=1280")).await;
    assert_eq!(made.status, StatusCode::OK);
    assert_eq!(made.header("content-type"), "image/jpeg");
    assert_eq!(dimensions(&made.body), (1000, 1200), "never enlarged");
    assert!(
        made.body.len() * 3 <= p[0].1.len() * 2,
        "{}",
        made.body.len()
    );
    assert!(cache_dirs(&lib)[0].join("w1280-00000.jpg").exists());
    let again = lib.get(&format!("{uri}/0?width=1280")).await;
    assert_eq!(again.body, made.body);
    assert_eq!(again.header("etag"), made.header("etag"));

    // The original is another representation: it has another tag, also without a width.
    let original = lib.get(&format!("{uri}/0")).await;
    assert_eq!(original.header("content-type"), "image/png");
    assert_eq!(original.body, p[0].1);
    assert_ne!(original.header("etag"), made.header("etag"));
    // A client that has the original under this URL, from a server that sent it so, keeps it.
    let old = made.header("etag").replace("-made", "");
    for tag in [made.header("etag"), &old] {
        let request = Req::get(&format!("{uri}/0?width=1280"))
            .bearer(&lib.user)
            .header("if-none-match", tag);
        let r = lib.app.send(request).await;
        assert_eq!(
            (r.status, r.header("etag")),
            (StatusCode::NOT_MODIFIED, tag)
        );
    }

    // A light page stays what it is.
    let light = lib.get(&format!("{uri}/1?width=1280")).await;
    assert_eq!(light.header("content-type"), "image/png");
    assert_eq!(light.body, p[1].1);
}

#[tokio::test]
async fn a_folder_of_images_is_served_page_by_page() {
    let lib = Library::new().await;
    for (n, name) in ["1.png", "2.png", "10.png"].into_iter().enumerate() {
        lib.write(
            &format!("Webtoon/Chapter 1/{name}"),
            &png(600, 900, n as u8 + 1),
        );
    }
    ingest(&lib).await;
    let item = item_at(&lib, "Webtoon/Chapter 1").await;
    let listing = lib.get(&format!("/api/v1/items/{item}/pages")).await;
    assert_eq!(listing.json["count"], 3);
    assert_eq!(listing.json["pages"][2]["name"], "10.png", "natural order");
    let r = lib.get(&format!("/api/v1/items/{item}/pages/2")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, png(600, 900, 3));
    let scaled = lib
        .get(&format!("/api/v1/items/{item}/pages/0?width=100"))
        .await;
    assert_eq!(dimensions(&scaled.body), (100, 150));
    assert_eq!(
        lib.get(&format!("/api/v1/items/{item}/pages/3"))
            .await
            .error_code(),
        "no_such_page"
    );
}

#[tokio::test]
async fn pages_need_a_session_and_a_comic_that_is_there() {
    let lib = Library::new().await;
    let p = pages();
    write_zip(&lib.dir.path().join("Zip v01.cbz"), &borrowed(&p));
    ingest(&lib).await;
    let item = item_at(&lib, "Zip v01.cbz").await;
    let uri = format!("/api/v1/items/{item}/pages/0");

    assert_eq!(
        lib.app.send(Req::get(&uri)).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        lib.app
            .send(Req::get(&format!("/api/v1/items/{item}/pages")))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    // The session cookie works too: the page is an <img src>.
    let login = lib.app.login("reader", common::PASSWORD, "browser").await;
    let r = lib
        .app
        .send(Req::get(&uri).cookie(&login.cookie_token()))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, p[0].1);

    assert_eq!(
        lib.get("/api/v1/items/9999/pages").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        lib.get(&format!("/api/v1/items/{item}/pages/99"))
            .await
            .error_code(),
        "no_such_page"
    );
    assert_eq!(
        lib.get(&format!("/api/v1/items/{item}/pages/x"))
            .await
            .status,
        StatusCode::BAD_REQUEST
    );

    // Not a comic.
    let work = lib.work("A Book", "Someone").await;
    let (epub, _) = lib
        .item(work, db::ItemKind::Epub, "a.epub", &[("a.epub", 10)])
        .await;
    let r = lib.get(&format!("/api/v1/items/{epub}/pages")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "not_a_comic")
    );

    // The file is gone.
    std::fs::remove_file(lib.dir.path().join("Zip v01.cbz")).unwrap();
    let r = lib.get(&uri).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "file_missing")
    );

    // A path that leads out of the library folder is refused, not read.
    let outside = tempfile::tempdir().unwrap();
    write_zip(&outside.path().join("o.cbz"), &borrowed(&p));
    std::os::unix::fs::symlink(
        outside.path().join("o.cbz"),
        lib.dir.path().join("link.cbz"),
    )
    .unwrap();
    let work = lib.work("Linked", "x").await;
    let (linked, _) = lib
        .item(work, db::ItemKind::Comic, "link.cbz", &[("link.cbz", 10)])
        .await;
    let r = lib.get(&format!("/api/v1/items/{linked}/pages/0")).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::FORBIDDEN, "path_outside_library")
    );
    let r = lib.get(&format!("/api/v1/items/{linked}/pages")).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_comic_that_is_not_an_archive_is_a_clean_error() {
    let lib = Library::new().await;
    lib.write("Broken v01.cbz", b"not an archive at all");
    let work = lib.work("Broken", "x").await;
    let (item, _) = lib
        .item(
            work,
            db::ItemKind::Comic,
            "Broken v01.cbz",
            &[("Broken v01.cbz", 21)],
        )
        .await;
    for uri in [
        format!("/api/v1/items/{item}/pages"),
        format!("/api/v1/items/{item}/pages/0"),
    ] {
        let r = lib.get(&uri).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
        assert_eq!(r.error_code(), "not_a_comic");
    }
}

async fn put_progress(lib: &Library, item: i64, body: Value) -> common::Res {
    lib.app
        .send(
            Req::put(&format!("/api/v1/items/{item}/progress"))
                .bearer(&lib.user)
                .json(body),
        )
        .await
}

#[tokio::test]
async fn comic_progress_is_a_page_of_the_pages() {
    let lib = Library::new().await;
    write_zip(&lib.dir.path().join("Zip v01.cbz"), &borrowed(&pages()));
    ingest(&lib).await;
    let item = item_at(&lib, "Zip v01.cbz").await;
    let ok = put_progress(
        &lib,
        item,
        json!({"locator": {"type": "comic", "page": 2, "pages": 3}, "percent": 66.7, "updated_at": 100}),
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{:?}", ok.json);
    assert_eq!(ok.json["locator"]["page"], 2);
    let last = put_progress(
        &lib,
        item,
        json!({"locator": {"type": "comic", "page": 3, "pages": 3}, "percent": 100, "updated_at": 101}),
    )
    .await;
    assert_eq!(last.status, StatusCode::OK);

    for (what, locator) in [
        (
            "past the end",
            json!({"type": "comic", "page": 4, "pages": 3}),
        ),
        ("negative", json!({"type": "comic", "page": -1, "pages": 3})),
        (
            "not a number",
            json!({"type": "comic", "page": "two", "pages": 3}),
        ),
        ("no page", json!({"type": "comic", "pages": 3})),
        ("wrong type", json!({"type": "pdf", "page": 1, "pages": 3})),
        (
            "a Readium locator",
            json!({"href": "x", "locations": {"progression": 0.5}}),
        ),
    ] {
        let r = put_progress(
            &lib,
            item,
            json!({"locator": locator, "percent": 50, "updated_at": 200}),
        )
        .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{what}: {:?}", r.json);
        assert_eq!(r.error_code(), "invalid_request", "{what}");
    }
    // A client that has an older count is checked against the real one.
    let r = put_progress(
        &lib,
        item,
        json!({"locator": {"type": "comic", "page": 5, "pages": 9}, "percent": 50, "updated_at": 300}),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // position_s stays for audio only.
    let r = put_progress(
        &lib,
        item,
        json!({"locator": {"type": "comic", "page": 1, "pages": 3}, "percent": 10, "position_s": 3, "updated_at": 400}),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

fn series_json<'a>(page: &'a Value, name: &str) -> &'a Value {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no series {name} in {page}"))
}

#[tokio::test]
async fn series_are_listed_and_their_works_come_in_reading_order() {
    let lib = Library::new().await;
    let info = br#"<ComicInfo><Series>Berserk</Series><Manga>YesAndRightToLeft</Manga><Genre>Seinen</Genre><AgeRating>Mature 17+</AgeRating><Writer>Kentaro Miura</Writer></ComicInfo>"#;
    let p = pages();
    let with_info = |extra: &'static [u8]| {
        let mut e = borrowed(&p);
        e.push(("ComicInfo.xml", extra));
        e
    };
    write_zip(
        &lib.dir.path().join("Manga/Berserk v02.cbz"),
        &with_info(info),
    );
    write_zip(
        &lib.dir.path().join("Manga/Berserk v01.cbz"),
        &with_info(info),
    );
    write_zip(
        &lib.dir.path().join("Manga/Berserk Omake.cbz"),
        &with_info(info),
    );
    write_zip(
        &lib.dir.path().join("Manga/Vagabond v01.cbz"),
        &borrowed(&p),
    );
    ingest(&lib).await;

    let page = lib.get("/api/v1/series").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(
        (page.json["total"].as_i64(), page.json["limit"].as_i64()),
        (Some(2), Some(50))
    );
    let berserk = series_json(&page.json, "Berserk");
    assert_eq!(berserk["work_count"], 3);
    assert_eq!(berserk["finished_count"], 0);
    let cover_work = berserk["cover_work_id"].as_i64().unwrap();
    assert_eq!(
        berserk["cover_url"],
        format!("/api/v1/works/{cover_work}/cover")
    );
    assert_eq!(
        lib.get(berserk["cover_url"].as_str().unwrap()).await.status,
        StatusCode::OK
    );

    let id = berserk["id"].as_i64().unwrap();
    let detail = lib.get(&format!("/api/v1/series/{id}")).await;
    assert_eq!(detail.status, StatusCode::OK, "{:?}", detail.json);
    let titles: Vec<&str> = detail.json["works"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles,
        ["Berserk - Vol. 1", "Berserk - Vol. 2", "Berserk - Omake"],
        "volumes first, the special last"
    );
    assert_eq!(detail.json["reading_direction"], "rtl");
    assert_eq!(detail.json["genres"], json!([]));
    assert_eq!(detail.json["tags"], json!(["Seinen"]));
    assert_eq!(detail.json["age_rating"], "Mature 17+");
    assert_eq!(detail.json["authors"][0]["name"], "Kentaro Miura");
    let first = &detail.json["works"][0];
    assert_eq!(
        (
            first["volume_number"].as_f64(),
            first["chapter_number"].is_null()
        ),
        (Some(1.0), true)
    );
    assert_eq!(first["kinds"], json!(["comic"]));
    assert!(first["item_id"].as_i64().is_some());
    assert!(first["my_read_status"].is_null());
    assert!(first["progress_percent"].is_null());
    assert_eq!(first["missing"], false);

    // My progress and read status show up, someone else's do not.
    let item = first["item_id"].as_i64().unwrap();
    let r = put_progress(
        &lib,
        item,
        json!({"locator": {"type": "comic", "page": 2, "pages": 3}, "percent": 66.0, "updated_at": 100}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let work = first["id"].as_i64().unwrap();
    let read = lib
        .app
        .send(
            Req::post(&format!("/api/v1/works/{work}/reads"))
                .bearer(&lib.user)
                .json(json!({"status": "finished", "finished_on": "2026-03-01"})),
        )
        .await;
    assert_eq!(read.status, StatusCode::CREATED, "{:?}", read.json);
    let mine = lib.get(&format!("/api/v1/series/{id}")).await;
    assert_eq!(mine.json["works"][0]["progress_percent"], 66.0);
    assert_eq!(mine.json["works"][0]["my_read_status"], "finished");
    assert_eq!(mine.json["finished_count"], 1);
    let admin = lib
        .app
        .send(Req::get(&format!("/api/v1/series/{id}")).bearer(&lib.admin))
        .await;
    assert!(admin.json["works"][0]["progress_percent"].is_null());
    assert_eq!(admin.json["finished_count"], 0);

    // Search, library filter, paging, errors.
    let q = lib.get("/api/v1/series?q=vaga").await;
    assert_eq!(q.json["total"], 1);
    assert_eq!(q.json["items"][0]["name"], "Vagabond");
    let none = lib.get("/api/v1/series?library_id=999").await;
    assert_eq!(none.json["total"], 0);
    let in_lib = lib
        .get(&format!("/api/v1/series?library_id={}", lib.library_id))
        .await;
    assert_eq!(in_lib.json["total"], 2);
    let page2 = lib.get("/api/v1/series?limit=1&offset=1").await;
    assert_eq!(page2.json["items"][0]["name"], "Vagabond");
    assert_eq!(
        lib.get("/api/v1/series?limit=0").await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        lib.get("/api/v1/series/9999").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        lib.app.send(Req::get("/api/v1/series")).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn works_carry_the_comic_fields_and_an_admin_sets_the_direction() {
    let lib = Library::new().await;
    let info = br#"<ComicInfo><Series>One Piece</Series><Number>3</Number><Volume>1</Volume><Genre>Action, Adventure</Genre><Tags>pirates</Tags><AgeRating>Teen</AgeRating></ComicInfo>"#;
    let p = pages();
    let mut e = borrowed(&p);
    e.push(("ComicInfo.xml", info));
    write_zip(&lib.dir.path().join("OP.cbz"), &e);
    ingest(&lib).await;
    let item = item_at(&lib, "OP.cbz").await;
    let work = work_of(&lib, item).await;

    let w = lib.get(&format!("/api/v1/works/{work}")).await;
    assert_eq!(w.status, StatusCode::OK);
    assert_eq!(w.json["volume_number"], 1.0);
    assert_eq!(w.json["chapter_number"], 3.0);
    assert!(w.json["reading_direction"].is_null());
    assert_eq!(w.json["age_rating"], "Teen");
    assert_eq!(w.json["genres"], json!(["adventure"]));
    assert_eq!(w.json["tags"], json!(["pirates"]));
    assert_eq!(w.json["items"][0]["kind"], "comic");
    assert_eq!(w.json["items"][0]["pages"], 3);
    assert_eq!(w.json["series"]["name"], "One Piece");
    let list = lib.get("/api/v1/works?kind=comic").await;
    assert_eq!(list.json["total"], 1);
    assert_eq!(list.json["items"][0]["volume_number"], 1.0);
    assert_eq!(list.json["items"][0]["chapter_number"], 3.0);
    assert_eq!(list.json["items"][0]["kinds"], json!(["comic"]));

    // Only an admin changes it.
    let url = format!("/api/v1/works/{work}");
    let r = lib
        .app
        .send(
            Req::patch(&url)
                .bearer(&lib.user)
                .json(json!({"reading_direction": "rtl"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = lib
        .app
        .send(
            Req::patch(&url)
                .bearer(&lib.admin)
                .json(json!({"reading_direction": "rtl"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["reading_direction"], "rtl");
    assert_eq!(
        r.json["title"], "One Piece - Vol. 1 Ch. 3",
        "nothing else changed"
    );
    // A person's choice: neither a file nor a match replaces it (ADR 0039).
    assert_eq!(r.json["locked_fields"], json!(["reading_direction"]));
    let r = lib
        .app
        .send(
            Req::patch(&url)
                .bearer(&lib.admin)
                .json(json!({"reading_direction": "webtoon"})),
        )
        .await;
    assert_eq!(r.json["reading_direction"], "webtoon");
    let r = lib
        .app
        .send(
            Req::patch(&url)
                .bearer(&lib.admin)
                .json(json!({"reading_direction": "upside-down"})),
        )
        .await;
    assert!(r.status.is_client_error(), "{:?}", r.status);
    let r = lib
        .app
        .send(
            Req::patch("/api/v1/works/9999")
                .bearer(&lib.admin)
                .json(json!({"reading_direction": "ltr"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn libraries_accept_the_comics_hint() {
    let lib = Library::new().await;
    let elsewhere = tempfile::tempdir().unwrap();
    let manga = elsewhere.path().join("manga");
    std::fs::create_dir(&manga).unwrap();
    let r =
        lib.app
            .send(Req::post("/api/v1/libraries").bearer(&lib.admin).json(
                json!({"name": "Manga", "root": manga.to_str().unwrap(), "kind_hint": "comics"}),
            ))
            .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["kind_hint"], "comics");
    let id = r.json["id"].as_i64().unwrap();
    let r = lib
        .app
        .send(
            Req::patch(&format!("/api/v1/libraries/{id}"))
                .bearer(&lib.admin)
                .json(json!({"kind_hint": "mixed"})),
        )
        .await;
    assert_eq!(r.json["kind_hint"], "mixed");
}

// --- OPDS ---

fn pse_link(feed: &str) -> Vec<(String, String)> {
    let doc = roxmltree::Document::parse(feed).unwrap();
    doc.descendants()
        .filter(|n| n.tag_name().name() == "link")
        .filter(|n| n.attribute("rel") == Some("http://vaemendis.net/opds-pse/stream"))
        .map(|n| {
            let count = n
                .attributes()
                .find(|a| a.name() == "count")
                .map(|a| a.value().to_owned())
                .unwrap_or_default();
            (n.attribute("href").unwrap().to_owned(), count)
        })
        .collect()
}

#[tokio::test]
async fn opds_streams_comic_pages_and_offers_every_format() {
    let lib = Library::new().await;
    let p = pages();
    write_zip(&lib.dir.path().join("Zip v01.cbz"), &borrowed(&p));
    write_rar(&lib.dir.path().join("Rar v02.cbr"), &borrowed(&p), true);
    write_7z(&lib.dir.path().join("Seven v03.cb7"), &borrowed(&p));
    write_tar(&lib.dir.path().join("Tar v04.cbt"), &borrowed(&p));
    for n in 1..=2 {
        lib.write(&format!("Webtoon/Chapter {n}/1.png"), &png(100, 100, 1));
        lib.write(&format!("Webtoon/Chapter {n}/2.png"), &png(100, 100, 2));
    }
    scanner::testutil::write_mobi(
        &lib.dir.path().join("Raven.mobi"),
        &scanner::testutil::MobiSpec {
            title: "The Raven",
            authors: &["Poe"],
            ..Default::default()
        },
    );
    scanner::testutil::write_mobi(
        &lib.dir.path().join("Kindle.azw3"),
        &scanner::testutil::MobiSpec {
            title: "Kindle",
            authors: &["K"],
            ..Default::default()
        },
    );
    lib.write(
        "Anna.fb2",
        br#"<FictionBook><description><title-info><book-title>Anna</book-title></title-info></description></FictionBook>"#,
    );
    ingest(&lib).await;

    let (_, secret) = lib.app.app_password(&lib.user, "reader app", "opds").await;
    let get = |uri: String| {
        let req = Req::get(&uri)
            .basic("reader", &secret)
            .header("host", "moreader.test");
        lib.app.send(req)
    };
    let feed = get("/opds/all".into()).await;
    assert_eq!(feed.status, StatusCode::OK);
    let text = String::from_utf8(feed.body).unwrap();
    assert!(
        text.contains("xmlns:pse=\"http://vaemendis.net/opds-pse/ns\""),
        "{text}"
    );

    // Acquisition links with their MIME types.
    let doc = roxmltree::Document::parse(&text).unwrap();
    let acquisitions: std::collections::BTreeSet<String> = doc
        .descendants()
        .filter(|n| n.attribute("rel") == Some("http://opds-spec.org/acquisition"))
        .map(|n| n.attribute("type").unwrap().to_owned())
        .collect();
    for ty in [
        "application/vnd.comicbook+zip",
        "application/vnd.comicbook-rar",
        "application/x-cb7",
        "application/x-cbt",
        "application/x-mobipocket-ebook",
        "application/vnd.amazon.ebook",
        "application/x-fictionbook+xml",
    ] {
        assert!(acquisitions.contains(ty), "{ty} in {acquisitions:?}");
    }

    // A PSE link per comic: archives and folders; a folder has nothing to download.
    let links = pse_link(&text);
    assert_eq!(links.len(), 6, "{links:?}");
    for (href, count) in &links {
        assert!(
            href.starts_with("http://moreader.test/opds/files/")
                && href.contains("/pages/{pageNumber}?maxWidth={maxWidth}"),
            "{href}"
        );
        assert!(count == "3" || count == "2", "{count}");
    }
    let downloads = doc
        .descendants()
        .filter(|n| n.attribute("rel") == Some("http://opds-spec.org/acquisition"))
        .filter(|n| n.attribute("href").is_some_and(|h| h.contains("/content")))
        .count();
    assert_eq!(
        downloads,
        4 + 3,
        "four archives and three books, no folders"
    );

    // The page route: Basic auth, 0-based, maxWidth scales.
    let (href, _) = links.iter().find(|(_, c)| c == "3").unwrap();
    let path = href
        .strip_prefix("http://moreader.test")
        .unwrap()
        .replace("{pageNumber}", "1")
        .replace("{maxWidth}", "200");
    let r = get(path.clone()).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header("content-type"), "image/jpeg");
    assert_eq!(dimensions(&r.body), (200, 300));
    let original = path.split('?').next().unwrap().to_owned();
    assert_eq!(get(original.clone()).await.body, p[1].1);
    assert_eq!(
        get(original.replace("/pages/1", "/pages/7"))
            .await
            .error_code(),
        "no_such_page"
    );
    assert_eq!(
        lib.app.send(Req::get(&original)).await.status,
        StatusCode::UNAUTHORIZED,
        "no credentials"
    );
    assert_eq!(
        lib.app
            .send(Req::get(&original).bearer(&lib.user))
            .await
            .status,
        StatusCode::UNAUTHORIZED,
        "a session token is not an app password"
    );

    // The pages of a folder comic are streamed as well.
    let folder_file: i64 = {
        let (id,): (i64,) =
            sqlx::query_as("SELECT id FROM item_files WHERE path = 'Webtoon/Chapter 1'")
                .fetch_one(lib.app.db().pool())
                .await
                .unwrap();
        id
    };
    let r = get(format!("/opds/files/{folder_file}/pages/0")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, png(100, 100, 1));
    // A file that is not a comic has no pages.
    let (book_file,): (i64,) = sqlx::query_as("SELECT id FROM item_files WHERE path = 'Anna.fb2'")
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap();
    assert_eq!(
        get(format!("/opds/files/{book_file}/pages/0"))
            .await
            .error_code(),
        "not_a_comic"
    );
    assert_eq!(
        get("/opds/files/9999/pages/0".into()).await.status,
        StatusCode::NOT_FOUND
    );
}

#[allow(dead_code)]
fn unused(_: &Path) {}
