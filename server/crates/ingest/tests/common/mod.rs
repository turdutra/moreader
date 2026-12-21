//! Shared helpers: a database with one library, tiny generated EPUBs, copies of the fixtures.
#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use std::time::{Duration, SystemTime};

use db::Db;
use db::libraries::{self, Library};
use ingest::{FsCoverSink, IngestSummary};
use scanner::ScanOptions;

/// 1x1 PNG.
pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59, 0xe7, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// Scan options for tests that write files and scan at once: no "still being written" wait.
pub fn no_age() -> ScanOptions {
    ScanOptions {
        min_file_age: Duration::ZERO,
        ..ScanOptions::default()
    }
}

/// Pretend `path` was last modified an hour ago.
pub fn age(path: &Path) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
}

pub fn fixtures_library() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/library");
    assert!(
        dir.is_dir(),
        "fixtures/library/ is missing: run `just fixtures` first (CI does this before `just test`)"
    );
    dir.canonicalize().unwrap()
}

/// A database, a library whose folder is `root`, and a cover sink in a temporary config dir.
pub struct Env {
    pub db: Db,
    pub library: Library,
    pub covers: FsCoverSink,
    pub config: tempfile::TempDir,
    pub root: PathBuf,
}

impl Env {
    pub async fn new(root: &Path) -> Self {
        let db = Db::open_in_memory().await.unwrap();
        let root = root.canonicalize().unwrap();
        let library = libraries::create(&db, "Test", root.to_str().unwrap(), None)
            .await
            .unwrap();
        let config = tempfile::tempdir().unwrap();
        Self {
            covers: FsCoverSink::new(config.path()),
            db,
            library,
            config,
            root,
        }
    }

    /// Scan the library folder and ingest it at time `now`.
    pub async fn rescan(&self, now: i64) -> IngestSummary {
        self.rescan_with(now, &no_age()).await
    }

    /// [`Self::rescan`] with explicit scan options.
    pub async fn rescan_with(&self, now: i64, options: &ScanOptions) -> IngestSummary {
        let (root, options) = (self.root.clone(), options.clone());
        let report = tokio::task::spawn_blocking(move || scanner::scan_with(&[root], &options))
            .await
            .unwrap();
        ingest::ingest(
            &self.db,
            &self.library,
            report,
            &self.covers,
            &Default::default(),
            now,
        )
        .await
        .unwrap()
    }

    pub async fn files(&self) -> Vec<db::items::ItemFile> {
        sqlx::query_as("SELECT * FROM item_files ORDER BY id")
            .fetch_all(self.db.pool())
            .await
            .unwrap()
    }

    pub async fn items(&self) -> Vec<db::items::Item> {
        sqlx::query_as("SELECT * FROM items ORDER BY id")
            .fetch_all(self.db.pool())
            .await
            .unwrap()
    }

    pub async fn count(&self, table: &str) -> i64 {
        let (n,): (i64,) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
                .fetch_one(self.db.pool())
                .await
                .unwrap();
        n
    }

    /// Every row of every table the ingest writes, as text: two equal dumps mean nothing changed
    /// (including every `updated_at`).
    pub async fn dump(&self) -> String {
        let mut out = String::new();
        for table in [
            "series",
            "works",
            "authors",
            "work_authors",
            "items",
            "item_files",
            "chapters",
            "covers",
        ] {
            let columns: Vec<(String,)> =
                sqlx::query_as("SELECT name FROM pragma_table_info(?) ORDER BY cid")
                    .bind(table)
                    .fetch_all(self.db.pool())
                    .await
                    .unwrap();
            let object = columns
                .iter()
                .map(|(c,)| format!("'{c}', {c}"))
                .collect::<Vec<_>>()
                .join(", ");
            let (json,): (String,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT json_group_array(json_object({object})) FROM (SELECT * FROM {table} ORDER BY 1, 2)"
            )))
            .fetch_one(self.db.pool())
            .await
            .unwrap();
            out.push_str(&format!("{table}: {json}\n"));
        }
        out
    }
}

/// Write a minimal EPUB 3. `extra` goes into the OPF `<metadata>`.
pub fn write_epub(path: &Path, title: &str, author: &str, extra: &str, with_cover: bool) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let cover_item = if with_cover {
        r#"<item id="cover" href="cover.png" media-type="image/png" properties="cover-image"/>"#
    } else {
        ""
    };
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
<dc:identifier id="uid">urn:uuid:{title}</dc:identifier><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator>{extra}
</metadata>
<manifest>
<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
<item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/>
{cover_item}
</manifest>
<spine><itemref idref="c1"/></spine>
</package>"#
    );
    let xhtml = r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>x</title></head><body><nav epub:type="toc"><ol><li><a href="c1.xhtml">One</a></li></ol></nav><p>Hello</p></body></html>"#;
    let container = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut add = |name: &str, data: &[u8]| {
        zip.start_file(name, opts).unwrap();
        zip.write_all(data).unwrap();
    };
    add("mimetype", b"application/epub+zip");
    add("META-INF/container.xml", container.as_bytes());
    add("OEBPS/content.opf", opf.as_bytes());
    add("OEBPS/nav.xhtml", xhtml.as_bytes());
    add("OEBPS/c1.xhtml", xhtml.as_bytes());
    if with_cover {
        add("OEBPS/cover.png", PNG);
    }
    zip.finish().unwrap();
}

/// Copy a file of the fixture library into `dest_root/rel_dest` (folders are created).
pub fn copy_fixture(rel: &str, dest_root: &Path, rel_dest: &str) {
    let to = dest_root.join(rel_dest);
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::copy(fixtures_library().join(rel), to).unwrap();
}

pub const ALICE: &str = "pg11.epub";
pub const RAVEN_EPUB: &str = "Poe - The Raven.epub";
pub const MP3_DIR: &str = "The Raven and The Philosophy of Composition";
pub const MP3_0: &str =
    "The Raven and The Philosophy of Composition/ravenphilosophy_00_poe_64kb.mp3";
pub const MP3_2: &str =
    "The Raven and The Philosophy of Composition/ravenphilosophy_02_poe_64kb.mp3";
