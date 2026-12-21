//! Surviving a hostile file (ADR 0017): a parser that hangs, panics or takes the process down.

mod common;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Env, PNG, no_age};
use db::quarantine::{self, Reason};
use ingest::{IngestSummary, MarkerDir, ScanOptions};
use scanner::testutil::write_epub_with_cover_bytes;

fn epub(path: &Path, title: &str) {
    write_epub_with_cover_bytes(
        path,
        &format!(
            r#"<dc:identifier id="uid">urn:uuid:{title}</dc:identifier><dc:title>{title}</dc:title>"#
        ),
        PNG,
    );
}

/// A simulated parser: hangs or panics on the named file, and notes what it was given.
#[derive(Clone)]
struct Parser {
    markers: Arc<MarkerDir>,
    seen: Arc<Mutex<Vec<PathBuf>>>,
}

#[derive(Clone, Copy)]
enum Fault {
    None,
    Hang,
    Panic,
}

impl Parser {
    fn new(env: &Env) -> Self {
        Self {
            markers: MarkerDir::new(env.config.path()),
            seen: Arc::default(),
        }
    }

    fn options(&self, fault: Fault, on: &'static str) -> ScanOptions {
        let seen = self.seen.clone();
        ScanOptions {
            marker: Some(self.markers.for_library(0)),
            parse_timeout: Duration::from_millis(500),
            before_parse: Some(Arc::new(move |path: &Path| {
                seen.lock().unwrap().push(path.to_path_buf());
                if path.file_name() == Some(OsStr::new(on)) {
                    match fault {
                        Fault::None => {}
                        Fault::Hang => std::thread::sleep(Duration::from_secs(3600)),
                        Fault::Panic => panic!("simulated parser panic"),
                    }
                }
            })),
            ..no_age()
        }
    }

    fn parsed(&self, name: &str) -> usize {
        self.seen
            .lock()
            .unwrap()
            .drain(..)
            .filter(|p| p.file_name() == Some(OsStr::new(name)))
            .count()
    }
}

async fn scan(env: &Env, options: &ScanOptions) -> IngestSummary {
    ingest::scan_library(&env.db, &env.library, &env.covers, options)
        .await
        .unwrap()
}

async fn set_aside(env: &Env) -> Vec<(Vec<u8>, Reason)> {
    quarantine::for_library(&env.db, env.library.id)
        .await
        .unwrap()
        .into_iter()
        .map(|q| (q.path, q.reason))
        .collect()
}

#[tokio::test]
async fn a_parser_that_hangs_is_given_up_and_the_file_set_aside() {
    let lib = tempfile::tempdir().unwrap();
    epub(&lib.path().join("bad.epub"), "Bad");
    epub(&lib.path().join("good.epub"), "Good");
    let env = Env::new(lib.path()).await;
    let parser = Parser::new(&env);
    let hanging = parser.options(Fault::Hang, "bad.epub");

    let s = scan(&env, &hanging).await;
    assert_eq!((s.new_items, s.not_read), (1, 1), "{s}");
    assert!(
        s.errors
            .iter()
            .any(|e| e.message.contains("did not finish")),
        "{:?}",
        s.errors
    );
    assert_eq!(
        set_aside(&env).await,
        [(b"bad.epub".to_vec(), Reason::TimedOut)]
    );
    assert!(
        parser.markers.suspects(true).is_empty(),
        "moved to the database"
    );
    parser.parsed("bad.epub");

    // The next scan does not give it to a parser, a full one neither.
    let mut full = hanging.clone();
    full.full = true;
    for options in [&hanging, &full] {
        let s = scan(&env, options).await;
        assert_eq!(parser.parsed("bad.epub"), 0);
        assert_eq!(s.not_read, 1, "{s}");
    }

    // Retried (the entry removed), with a parser that works.
    let id = quarantine::for_library(&env.db, env.library.id)
        .await
        .unwrap()[0]
        .id;
    assert!(quarantine::remove(&env.db, id).await.unwrap());
    let s = scan(&env, &parser.options(Fault::None, "")).await;
    assert_eq!(s.new_items, 1, "{s}");
    assert!(set_aside(&env).await.is_empty());
}

#[tokio::test]
async fn a_parser_that_panics_costs_one_file_its_metadata_only() {
    let lib = tempfile::tempdir().unwrap();
    epub(&lib.path().join("bad.epub"), "Bad");
    epub(&lib.path().join("good.epub"), "Good");
    let env = Env::new(lib.path()).await;
    let parser = Parser::new(&env);

    let s = scan(&env, &parser.options(Fault::Panic, "bad.epub")).await;
    assert_eq!((s.new_items, s.needs_review), (2, 1), "{s}");
    assert!(
        s.errors.iter().any(|e| e.message.contains("panicked")),
        "{:?}",
        s.errors
    );
    assert!(set_aside(&env).await.is_empty(), "the server survived it");
    assert!(parser.markers.suspects(true).is_empty());
}

/// What a process killed while reading `file` leaves in the config folder.
fn die_reading(env: &Env, file: &str) {
    let guard = env.config.path().join("scan-guard");
    fs::create_dir_all(&guard).unwrap();
    let mut marker = format!("{}\n", env.library.id).into_bytes();
    marker.extend_from_slice(env.root.join(file).as_os_str().as_bytes());
    fs::write(guard.join("current"), marker).unwrap();
}

/// What the server does at startup.
async fn restart(env: &Env, parser: &Parser) -> usize {
    ingest::record_suspects(&env.db, &parser.markers, true)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_file_the_process_died_on_twice_is_not_read_again() {
    let lib = tempfile::tempdir().unwrap();
    epub(&lib.path().join("Author/bad.epub"), "Bad");
    epub(&lib.path().join("good.epub"), "Good");
    let env = Env::new(lib.path()).await;
    let parser = Parser::new(&env);
    let options = parser.options(Fault::None, "");
    scan(&env, &options).await;
    let before = env.dump().await;
    parser.parsed("bad.epub");

    // The file was edited, and reading it killed the process: the marker is still there. Once
    // is not enough.
    epub(&env.root.join("Author/bad.epub"), "Bad, second edition");
    die_reading(&env, "Author/bad.epub");
    assert_eq!(restart(&env, &parser).await, 0);
    assert!(set_aside(&env).await.is_empty());
    assert!(!env.config.path().join("scan-guard/current").exists());
    // The startup scan reads it again, and dies again.
    die_reading(&env, "Author/bad.epub");
    assert_eq!(restart(&env, &parser).await, 1);
    assert_eq!(
        set_aside(&env).await,
        [(b"Author/bad.epub".to_vec(), Reason::Crashed)]
    );

    let s = scan(&env, &options).await;
    assert_eq!(parser.parsed("bad.epub"), 0);
    assert_eq!((s.missing, s.not_read), (0, 1), "{s}");
    assert_eq!(env.dump().await, before, "what was known of it stays");

    // An entry about a file that is gone goes away by itself.
    fs::remove_file(env.root.join("Author/bad.epub")).unwrap();
    let s = scan(&env, &options).await;
    assert!(set_aside(&env).await.is_empty(), "{s}");
    assert_eq!(s.missing, 1, "{s}");
}

#[tokio::test]
async fn crashes_count_against_the_content_until_a_scan_gets_through() {
    let lib = tempfile::tempdir().unwrap();
    epub(&lib.path().join("a.epub"), "A");
    epub(&lib.path().join("b.epub"), "B");
    let env = Env::new(lib.path()).await;
    let parser = Parser::new(&env);
    let options = parser.options(Fault::None, "");

    // One death on each of two files: neither is blamed.
    die_reading(&env, "a.epub");
    assert_eq!(restart(&env, &parser).await, 0);
    die_reading(&env, "b.epub");
    assert_eq!(restart(&env, &parser).await, 0);
    // A scan that finishes clears the count: an unlucky death later is the first again.
    scan(&env, &options).await;
    die_reading(&env, "a.epub");
    assert_eq!(restart(&env, &parser).await, 0);
    assert!(set_aside(&env).await.is_empty());

    // The same content under another name is the same file.
    fs::rename(env.root.join("a.epub"), env.root.join("moved.epub")).unwrap();
    die_reading(&env, "moved.epub");
    assert_eq!(restart(&env, &parser).await, 1);
    assert_eq!(
        set_aside(&env).await,
        [(b"moved.epub".to_vec(), Reason::Crashed)]
    );

    // Edited between two deaths, it is another file.
    die_reading(&env, "b.epub");
    assert_eq!(restart(&env, &parser).await, 0);
    epub(&env.root.join("b.epub"), "B, second edition");
    die_reading(&env, "b.epub");
    assert_eq!(restart(&env, &parser).await, 0);

    // A marker for a file that is not there any more is dropped.
    die_reading(&env, "gone.epub");
    assert_eq!(restart(&env, &parser).await, 0);
    assert!(!env.config.path().join("scan-guard/current").exists());
}

#[tokio::test]
async fn a_name_that_is_not_utf8_is_set_aside_too() {
    let lib = tempfile::tempdir().unwrap();
    let name = OsStr::from_bytes(b"caf\xe9.epub");
    epub(&lib.path().join(name), "Cafe");
    let env = Env::new(lib.path()).await;
    let parser = Parser::new(&env);
    let mut options = parser.options(Fault::None, "");
    let path = env.root.join(name);
    let blocked = path.clone();
    options.before_parse = Some(Arc::new(move |p: &Path| {
        if p == blocked {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }));
    scan(&env, &options).await;
    assert_eq!(
        set_aside(&env).await,
        [(b"caf\xe9.epub".to_vec(), Reason::TimedOut)]
    );
    let s = scan(&env, &options).await;
    assert!(
        s.errors
            .iter()
            .any(|e| e.message.contains("set aside") || e.message.contains("not read")),
        "{:?}",
        s.errors
    );
    assert_eq!(s.read, 0, "{s}");
}
