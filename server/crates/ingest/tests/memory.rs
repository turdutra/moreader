//! Peak memory and time of a scan of a synthetic library (review M1, M2). Ignored: it writes
//! and reads hundreds of files. Run it alone:
//!
//! ```sh
//! cargo test --release -p ingest --test memory -- --ignored --nocapture
//! ```
//!
//! `MOREADER_BENCH_BOOKS` (default 500) EPUBs, each with a `MOREADER_BENCH_COVER_KIB` (default
//! 1024) cover. Linux only (`/proc/self/status`).
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use db::Db;
use ingest::{FsCoverSink, ScanOptions};
use scanner::testutil::write_epub_with_cover_bytes;

fn env(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn status_mib(field: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with(field)).unwrap();
    line.split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u64>()
        .unwrap()
        / 1024
}

/// Start a new `VmHWM` measurement.
fn reset_peak() {
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
}

#[tokio::test]
#[ignore = "a benchmark: run alone with --ignored --nocapture"]
async fn scan_memory_of_a_synthetic_library() {
    let books = env("MOREADER_BENCH_BOOKS", 500);
    let cover_kib = env("MOREADER_BENCH_COVER_KIB", 1024);
    let library = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    {
        // A JPEG start and then zeros: small on disk inside the zip is not needed, in memory it
        // is as big as any cover.
        let mut cover = vec![0u8; cover_kib * 1024];
        cover[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
        for i in 0..books {
            write_epub_with_cover_bytes(
                &library.path().join(format!("{:03}/book {i}.epub", i / 100)),
                &format!(
                    r#"<dc:identifier id="uid">urn:uuid:{i}</dc:identifier><dc:title>Book {i}</dc:title><dc:creator>Author {}</dc:creator>"#,
                    i % 37
                ),
                &cover,
            );
        }
    }
    let db = Db::open(&config.path().join("moreader.db")).await.unwrap();
    let row = db::libraries::create(&db, "Bench", library.path().to_str().unwrap(), None)
        .await
        .unwrap();
    let covers = FsCoverSink::new(config.path());
    let options = ScanOptions {
        min_file_age: Duration::ZERO,
        ..ScanOptions::default()
    };
    println!("{books} books, {cover_kib} KiB covers");
    for pass in ["first scan", "rescan"] {
        reset_peak();
        let start = status_mib("VmRSS:");
        let began = Instant::now();
        let summary = ingest::scan_library(&db, &row, &covers, &options)
            .await
            .unwrap();
        println!(
            "{pass}: {:.2} s, RSS {start} MiB at start, peak {} MiB ({summary})",
            began.elapsed().as_secs_f64(),
            status_mib("VmHWM:"),
        );
    }
}
