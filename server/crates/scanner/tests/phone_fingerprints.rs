//! The fingerprints the Android app has to reproduce (ADR 0024): the files of `fixtures/phone/`
//! and a few generated ones, with their values in `fixtures/phone/expected.json`. The app's
//! `FingerprintTest` reads the same file, so a change of the scheme fails on both sides.
//!
//! `MOREADER_UPDATE_FIXTURES=1` writes `comic.cbr` (the RAR writer lives in this crate's tests) and
//! the fingerprints anew; see `fixtures/phone/make.py`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/phone")
}

/// The bytes of a generated case: the same formula as the app's test.
fn generated(case: &Value) -> Vec<u8> {
    let len = case["len"].as_u64().unwrap() as u32;
    let mut out = Vec::new();
    let id3v2 = case["id3v2"].as_u64().unwrap_or(0) as usize;
    if id3v2 > 0 {
        out.extend_from_slice(b"ID3\x03\x00\x00");
        out.extend((0..4).rev().map(|i| ((id3v2 >> (7 * i)) & 0x7f) as u8));
        out.extend(std::iter::repeat_n(b'x', id3v2));
    }
    out.extend((0..len).map(|i| (i.wrapping_mul(31) >> 3) as u8));
    if case["id3v1"].as_bool().unwrap_or(false) {
        out.extend_from_slice(b"TAG");
        out.extend_from_slice(&[0; 125]);
    }
    let ape = case["ape"].as_u64().unwrap_or(0) as u32;
    if ape > 0 {
        out.extend(std::iter::repeat_n(b'i', ape as usize));
        out.extend_from_slice(b"APETAGEX");
        for word in [2000, ape + 32, 1, 0] {
            out.extend_from_slice(&u32::to_le_bytes(word));
        }
        out.extend_from_slice(&[0; 8]);
    }
    out
}

#[test]
fn the_fingerprints_the_app_reproduces() {
    let dir = dir();
    let expected = dir.join("expected.json");
    let update = std::env::var_os("MOREADER_UPDATE_FIXTURES").is_some();
    if update {
        let page = fs::read(dir.join("comic.cbz")).unwrap();
        scanner::testutil::write_rar(&dir.join("comic.cbr"), &[("1.png", &png(&page))], false);
    }
    let mut all: Value = serde_json::from_slice(&fs::read(&expected).unwrap()).unwrap();
    let tmp = tempfile::tempdir().unwrap();

    for (name, value) in all["files"].as_object_mut().unwrap() {
        let got = scanner::fingerprint(dir.join(name)).unwrap();
        if update {
            *value = json!(got);
        }
        assert_eq!(value.as_str(), Some(got.as_str()), "{name}");
    }
    for case in all["generated"].as_array_mut().unwrap() {
        let path = tmp.path().join(case["name"].as_str().unwrap());
        fs::write(&path, generated(case)).unwrap();
        let got = scanner::fingerprint(&path).unwrap();
        if update {
            case["fingerprint"] = json!(got);
        }
        assert_eq!(case["fingerprint"].as_str(), Some(got.as_str()), "{case}");
    }
    if update {
        let text = serde_json::to_string_pretty(&all).unwrap();
        fs::write(&expected, text + "\n").unwrap();
    }
}

/// The first page of the comic fixture (stored, so it is found by its signature).
fn png(zip: &[u8]) -> Vec<u8> {
    let start = zip
        .windows(8)
        .position(|w| w == b"\x89PNG\r\n\x1a\n")
        .unwrap();
    let end = zip[start..].windows(4).position(|w| w == b"IEND").unwrap() + start + 8;
    zip[start..end].to_vec()
}
