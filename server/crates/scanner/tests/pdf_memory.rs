//! Peak memory of reading a big PDF (review M3). Alone in its own test binary, so that
//! `VmHWM` is the parser's. Linux only (reads `/proc/self/status`).
#![cfg(target_os = "linux")]

use scanner::testutil::write_sparse_pdf;

fn peak_rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn a_huge_pdf_is_read_in_bounded_memory() {
    const SIZE: u64 = 512 * 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.pdf");
    write_sparse_pdf(&path, 321, "A Huge Scan", "Ada Lovelace", SIZE);

    let before = peak_rss_kib();
    let read = scanner::pdf::read(&path);
    let after = peak_rss_kib();
    println!(
        "peak RSS before {} MiB, after {} MiB",
        before / 1024,
        after / 1024
    );
    assert!(
        after - before < 64 * 1024,
        "reading a {} MiB PDF grew the peak by {} MiB",
        SIZE / (1024 * 1024),
        (after - before) / 1024
    );
    let metadata = read.expect("title and page count");
    assert_eq!(metadata.title.as_deref(), Some("A Huge Scan"));
    assert_eq!(metadata.page_count, Some(321));
}
