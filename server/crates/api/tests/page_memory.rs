//! Peak memory of serving large comic pages (ADR 0018, "Memory"). Ignored: it needs a release
//! build and a process to itself, since it reads the peak RSS of the whole test binary. Run by
//! `just rss-check`, or by hand:
//!
//! ```text
//! MALLOC_ARENA_MAX=2 MALLOC_MMAP_THRESHOLD_=1048576 MALLOC_TRIM_THRESHOLD_=1048576 \
//!     cargo test --release -p api --test page_memory -- --ignored --nocapture
//! ```
//!
//! Those are the settings of the image (Dockerfile); without them glibc keeps hundreds of MB after
//! the requests and the last assertion fails.

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::{App, Library};
use http_body_util::BodyExt;
use image::{ImageBuffer, ImageFormat, Rgb};
use ingest::FsCoverSink;
use scanner::ScanOptions;
use scanner::testutil::write_zip;
use tower::ServiceExt;

/// The most the peak may grow while one page is served (the review's target).
const ONE_REQUEST_MB: u64 = 100;
/// The most the peak may grow while eight requests for large pages arrive together.
const EIGHT_REQUESTS_MB: u64 = 300;
/// The most of it that may still be held when all of them are answered.
const RETAINED_MB: u64 = 100;

/// `VmRSS` or `VmHWM` of this process in MB.
fn status(key: &str) -> u64 {
    let text = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = text.lines().find(|l| l.starts_with(key)).unwrap();
    let kb: u64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kb / 1024
}

/// Make `VmHWM` the current `VmRSS` again.
fn reset_peak() {
    std::fs::write("/proc/self/clear_refs", "5").expect("cannot reset the peak RSS");
}

/// A page with some texture, so that it is neither trivial to decode nor bigger than real scans.
fn page(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
    let image = ImageBuffer::from_fn(w, h, |x, y| {
        let noise = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) >> 29;
        let v = u8::try_from((x / 24 + y / 32) % 240).unwrap() + u8::try_from(noise).unwrap();
        Rgb([v, v, v.saturating_add(8)])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, format).unwrap();
    out.into_inner()
}

/// A page with the grain of paint and paper, which a PNG keeps exactly: many MB.
fn grainy(w: u32, h: u32) -> Vec<u8> {
    let mut seed = 1u32;
    let image = ImageBuffer::from_fn(w, h, |x, y| {
        let v = u8::try_from((x / 24 + y / 32) % 240).unwrap();
        Rgb([0, 4, 8].map(|tint| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            v + tint + u8::try_from(seed >> 29).unwrap()
        }))
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Ask for a page and read the answer without keeping it, as a client's socket would.
async fn fetch(app: &App, token: &str, uri: &str) -> (StatusCode, usize) {
    let request = Request::get(uri)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let mut body = response.into_body();
    let mut length = 0;
    while let Some(frame) = body.frame().await {
        length += frame.unwrap().data_ref().map_or(0, |d| d.len());
    }
    (status, length)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "measures peak RSS: release build, on its own (just rss-check)"]
async fn serving_large_pages_stays_within_the_memory_budget() {
    let lib = Library::new().await;
    let cases = [
        ("strip.png", page(6000, 9000, ImageFormat::Png)),
        ("scan.jpg", page(4000, 6000, ImageFormat::Jpeg)),
        ("scan.png", page(3000, 4500, ImageFormat::Png)),
        // Heavy enough to become a JPEG of the same size.
        ("paint.png", grainy(2600, 3900)),
    ];
    let names = cases.each_ref().map(|(name, _)| *name);
    for (i, (name, bytes)) in cases.into_iter().enumerate() {
        println!("{name}: {} KB", bytes.len() / 1024);
        write_zip(
            &lib.dir.path().join(format!("Large v{:02}.cbz", i + 1)),
            &[(name, bytes.as_slice())],
        );
    }
    let library = db::libraries::get(lib.app.db(), lib.library_id)
        .await
        .unwrap()
        .unwrap();
    let options = ScanOptions {
        min_file_age: Duration::ZERO,
        ..ScanOptions::default()
    };
    ingest::scan_library(
        lib.app.db(),
        &library,
        &FsCoverSink::new(lib.app.config.path()),
        &options,
    )
    .await
    .unwrap();

    let mut worst_one = 0;
    let mut worst_eight = 0;
    let start = status("VmRSS");
    for (i, name) in names.into_iter().enumerate() {
        let (item,): (i64,) = sqlx::query_as("SELECT id FROM items WHERE root_path = ?")
            .bind(format!("Large v{:02}.cbz", i + 1))
            .fetch_one(lib.app.db().pool())
            .await
            .unwrap();
        for (what, query) in [
            ("original", ""),
            ("width=1200", "?width=1200"),
            // Not wider than that: a JPEG of the same size, where that is worth it.
            ("width=4096", "?width=4096"),
        ] {
            let uri = format!("/api/v1/items/{item}/pages/0{query}");
            // No cached copy: every round does the whole work.
            let _ = std::fs::remove_dir_all(lib.app.config.path().join("cache"));
            let before = status("VmRSS");
            reset_peak();
            let (code, length) = fetch(&lib.app, &lib.admin, &uri).await;
            let grew = status("VmHWM").saturating_sub(before);
            assert_eq!(code, StatusCode::OK, "{name} {what}");
            println!("{name} {what}: peak +{grew} MB, sent {} KB", length / 1024);
            worst_one = worst_one.max(grew);
        }
        // Each another width: two requests for the same one share the work.
        let uris: Vec<String> = (1200..1208)
            .map(|width| format!("/api/v1/items/{item}/pages/0?width={width}"))
            .collect();
        let _ = std::fs::remove_dir_all(lib.app.config.path().join("cache"));
        let before = status("VmRSS");
        reset_peak();
        let codes = futures_join(&lib.app, &lib.admin, &uris).await;
        let grew = status("VmHWM").saturating_sub(before);
        assert!(
            codes.iter().all(|c| *c == StatusCode::OK),
            "{name}: {codes:?}"
        );
        println!("{name} width=1200, 8 at once: peak +{grew} MB");
        worst_eight = worst_eight.max(grew);
    }
    let retained = status("VmRSS").saturating_sub(start);
    println!(
        "worst: one request +{worst_one} MB, eight at once +{worst_eight} MB, kept +{retained} MB"
    );
    assert!(
        worst_one < ONE_REQUEST_MB,
        "one request grew by {worst_one} MB"
    );
    assert!(
        worst_eight < EIGHT_REQUESTS_MB,
        "eight requests grew by {worst_eight} MB"
    );
    assert!(retained < RETAINED_MB, "{retained} MB stayed");
}

async fn futures_join(app: &App, token: &str, uris: &[String]) -> Vec<StatusCode> {
    let mut tasks = tokio::task::JoinSet::new();
    for uri in uris {
        let (router, token, uri) = (app.router.clone(), token.to_owned(), uri.clone());
        tasks.spawn(async move {
            let request = Request::get(uri)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap();
            let response = router.oneshot(request).await.unwrap();
            let status = response.status();
            let mut body = response.into_body();
            while let Some(frame) = body.frame().await {
                frame.unwrap();
            }
            status
        });
    }
    let mut out = Vec::new();
    while let Some(code) = tasks.join_next().await {
        out.push(code.unwrap());
    }
    out
}
