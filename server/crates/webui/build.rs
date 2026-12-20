//! Tells the crate where the web client lives, so `cargo build` works with or without Node.
//!
//! - `web/build/index.html` exists (after `just web-build`): embed `web/build`.
//! - Otherwise: write a one-page placeholder into `OUT_DIR` and embed that. The server still
//!   compiles and tells you to run `just web-build`.
//!
//! The chosen folder goes to the crate as `MOREADER_WEB_DIR`. `MOREADER_WEB_STAMP` changes
//! whenever the files change, so cargo recompiles the crate after a new web build.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

const PLACEHOLDER: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>moreader: web UI not built</title>
<style>body{font-family:system-ui,sans-serif;max-width:36rem;margin:3rem auto;padding:0 1rem;line-height:1.5}code{background:#8883;padding:.1em .3em;border-radius:4px}</style>
</head>
<body>
<h1>moreader</h1>
<p>The server is running, but the web UI was not built into this binary.</p>
<p>Run <code>just web-build</code>, then rebuild the server. The API is available at <code>/api/v1/info</code>.</p>
</body>
</html>
"#;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let web_build = manifest.join("../../../web/build");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", web_build.display());

    let dir = if web_build.join("index.html").is_file() {
        web_build.canonicalize().unwrap()
    } else {
        let dir = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("web-placeholder");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.html"), PLACEHOLDER).unwrap();
        dir
    };

    let mut hasher = DefaultHasher::new();
    hash_tree(&dir, &mut hasher).unwrap();
    println!("cargo:rustc-env=MOREADER_WEB_DIR={}", dir.display());
    println!("cargo:rustc-env=MOREADER_WEB_STAMP={:x}", hasher.finish());
}

/// Hash names, sizes and modification times, in a stable order.
fn hash_tree(dir: &Path, hasher: &mut DefaultHasher) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let meta = entry.metadata()?;
        entry.file_name().hash(hasher);
        if meta.is_dir() {
            hash_tree(&entry.path(), hasher)?;
        } else {
            meta.len().hash(hasher);
            meta.modified()?.hash(hasher);
        }
    }
    Ok(())
}
