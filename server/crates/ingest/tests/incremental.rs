//! Incremental scans (ADR 0016) and reading covers only when needed: a second scan opens no
//! file, what changed is read again, and moves are still followed.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use common::{Env, PNG, no_age};
use ingest::{IngestSummary, ScanOptions};
use scanner::testutil::{write_epub_with_cover_bytes, write_mp3, write_zip};

/// Scan options that note every file a parser is given (scans and cover reads alike).
#[derive(Clone, Default)]
struct Parses(Arc<Mutex<Vec<PathBuf>>>);

impl Parses {
    fn options(&self) -> ScanOptions {
        let seen = self.0.clone();
        ScanOptions {
            before_parse: Some(Arc::new(move |path: &Path| {
                seen.lock().unwrap().push(path.to_path_buf());
            })),
            ..no_age()
        }
    }

    /// The names parsed since the last call, with how often, relative to `root`.
    fn take(&self, root: &Path) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for path in self.0.lock().unwrap().drain(..) {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            *out.entry(name).or_default() += 1;
        }
        out
    }
}

fn parsed(entries: &[(&str, usize)]) -> BTreeMap<String, usize> {
    entries
        .iter()
        .map(|(n, c)| ((*n).to_string(), *c))
        .collect()
}

async fn scan(env: &Env, options: &ScanOptions) -> IngestSummary {
    ingest::scan_library(&env.db, &env.library, &env.covers, options)
        .await
        .unwrap()
}

fn epub(path: &Path, title: &str, cover: &[u8]) {
    write_epub_with_cover_bytes(
        path,
        &format!(
            r#"<dc:identifier id="uid">urn:uuid:{title}</dc:identifier><dc:title>{title}</dc:title><dc:creator>Someone</dc:creator>"#
        ),
        cover,
    );
}

fn set_modified(path: &Path, time: SystemTime) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

fn mtime(path: &Path) -> SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

/// One of every shape the scanner knows.
fn mixed_library(root: &Path) {
    epub(&root.join("alone/alone.epub"), "Alone", PNG);
    epub(&root.join("shelf/one.epub"), "One", PNG);
    epub(&root.join("shelf/two.epub"), "Two", PNG);
    for (n, name) in ["01.mp3", "02.mp3", "03.mp3"].iter().enumerate() {
        let track = u32::try_from(n + 1).unwrap();
        write_mp3(
            &root.join("audio/Book").join(name),
            Some("Book"),
            Some(track),
            None,
            Some("Reader"),
        );
    }
    for disc in ["CD1", "CD2"] {
        write_mp3(
            &root.join("audio/Discs").join(disc).join("01.mp3"),
            Some(disc),
            Some(1),
            None,
            Some("Reader"),
        );
    }
    write_zip(
        &root.join("comics/Saga v01.cbz"),
        &[("001.png", PNG), ("002.png", PNG)],
    );
    fs::create_dir_all(root.join("comics/Loose")).unwrap();
    fs::write(root.join("comics/Loose/1.png"), PNG).unwrap();
    fs::write(root.join("comics/Loose/2.png"), PNG).unwrap();
}

/// 3 EPUBs, 5 audio files, one archive and one folder of images.
const FILES: usize = 10;

#[tokio::test]
async fn a_second_scan_opens_no_file() {
    let lib = tempfile::tempdir().unwrap();
    mixed_library(lib.path());
    let env = Env::new(lib.path()).await;
    let parses = Parses::default();
    let options = parses.options();

    let first = scan(&env, &options).await;
    assert!(first.errors.is_empty(), "{:?}", first.errors);
    assert_eq!((first.read, first.new_files), (FILES, FILES), "{first}");
    assert!(!parses.take(&env.root).is_empty());
    let before = env.dump().await;

    let second = scan(&env, &options).await;
    assert_eq!(parses.take(&env.root), parsed(&[]), "no parser ran");
    assert_eq!((second.read, second.unchanged), (0, FILES), "{second}");
    assert!(second.is_noop(), "{second}");
    assert!(second.errors.is_empty(), "{:?}", second.errors);
    assert_eq!(env.dump().await, before, "nothing was written");

    // A full scan reads them all again, and changes nothing either.
    let full = ScanOptions {
        full: true,
        ..parses.options()
    };
    let third = scan(&env, &full).await;
    assert_eq!((third.read, third.unchanged), (FILES, FILES), "{third}");
    // Every work has its cover: ingest reads none. The two multi-file audiobooks have their
    // first file opened once more by the scan, to look for a picture.
    let count: usize = parses.take(&env.root).values().sum();
    assert_eq!(count, FILES + 2);
    assert_eq!(env.dump().await, before);
}

#[tokio::test]
async fn a_cover_is_read_for_a_new_book_and_not_again() {
    let lib = tempfile::tempdir().unwrap();
    epub(&lib.path().join("a.epub"), "A", PNG);
    let env = Env::new(lib.path()).await;
    let parses = Parses::default();

    scan(&env, &parses.options()).await;
    // Once by the scan, once to store the cover.
    assert_eq!(parses.take(&env.root), parsed(&[("a.epub", 2)]));
    assert_eq!(env.count("covers").await, 1);

    let full = ScanOptions {
        full: true,
        ..parses.options()
    };
    scan(&env, &full).await;
    assert_eq!(parses.take(&env.root), parsed(&[("a.epub", 1)]));

    // A work that lost its cover gets it back from a scan that reads the file.
    sqlx::query("DELETE FROM covers")
        .execute(env.db.pool())
        .await
        .unwrap();
    scan(&env, &full).await;
    assert_eq!(parses.take(&env.root), parsed(&[("a.epub", 2)]));
    assert_eq!(env.count("covers").await, 1);
}

#[tokio::test]
async fn a_touched_file_is_read_again_and_then_left_alone() {
    let lib = tempfile::tempdir().unwrap();
    mixed_library(lib.path());
    let env = Env::new(lib.path()).await;
    let parses = Parses::default();
    let options = parses.options();
    scan(&env, &options).await;
    parses.take(&env.root);
    let items = env.items().await;

    set_modified(
        &env.root.join("shelf/one.epub"),
        SystemTime::now() - Duration::from_secs(7200),
    );
    let s = scan(&env, &options).await;
    assert_eq!(parses.take(&env.root), parsed(&[("shelf/one.epub", 1)]));
    assert_eq!((s.read, s.unchanged, s.changed), (1, FILES, 0), "{s}");

    let s = scan(&env, &options).await;
    assert_eq!(parses.take(&env.root), parsed(&[]));
    assert_eq!(s.read, 0, "{s}");

    // One track of a book: the whole folder is read, its grouping needs every tag.
    set_modified(
        &env.root.join("audio/Book/02.mp3"),
        SystemTime::now() - Duration::from_secs(7200),
    );
    let s = scan(&env, &options).await;
    let read = parses.take(&env.root);
    assert_eq!(s.read, 3, "{s} {read:?}");
    assert!(
        read.keys().all(|k| k.starts_with("audio/Book/")),
        "{read:?}"
    );
    assert_eq!(s.unchanged, FILES, "{s}");
    assert_eq!(env.items().await.len(), items.len(), "no item was added");
}

#[tokio::test]
async fn a_moved_file_is_read_and_keeps_its_item() {
    let lib = tempfile::tempdir().unwrap();
    mixed_library(lib.path());
    let env = Env::new(lib.path()).await;
    let parses = Parses::default();
    let options = parses.options();
    scan(&env, &options).await;
    parses.take(&env.root);
    let before: BTreeMap<String, i64> = env
        .files()
        .await
        .into_iter()
        .map(|f| (f.path, f.item_id))
        .collect();

    fs::create_dir_all(env.root.join("moved")).unwrap();
    fs::rename(
        env.root.join("alone/alone.epub"),
        env.root.join("moved/renamed.epub"),
    )
    .unwrap();
    fs::rename(env.root.join("audio/Book"), env.root.join("moved/Book")).unwrap();
    fs::rename(env.root.join("comics/Loose"), env.root.join("moved/Loose")).unwrap();

    let s = scan(&env, &options).await;
    assert_eq!(
        (s.relocated, s.new_items, s.missing),
        (5, 0, 0),
        "{s} {:?}",
        s.errors
    );
    assert_eq!(s.read, 5, "only the moved ones: {s}");
    let after: BTreeMap<String, i64> = env
        .files()
        .await
        .into_iter()
        .map(|f| (f.path, f.item_id))
        .collect();
    for (old, new) in [
        ("alone/alone.epub", "moved/renamed.epub"),
        ("audio/Book/01.mp3", "moved/Book/01.mp3"),
        ("comics/Loose", "moved/Loose"),
    ] {
        assert_eq!(before[old], after[new], "{old} -> {new}");
    }
    // And the new places are known: nothing is read again.
    parses.take(&env.root);
    let s = scan(&env, &options).await;
    assert_eq!((s.read, s.unchanged), (0, FILES), "{s}");
}

#[tokio::test]
async fn swaps_and_replacements_that_keep_size_and_time_are_noticed() {
    let lib = tempfile::tempdir().unwrap();
    let (a, b) = (lib.path().join("a.epub"), lib.path().join("b.epub"));
    epub(&a, "A", PNG);
    epub(&b, "B", PNG);
    let stamp = SystemTime::now() - Duration::from_secs(3600);
    set_modified(&a, stamp);
    set_modified(&b, stamp);
    assert_eq!(
        fs::metadata(&a).unwrap().len(),
        fs::metadata(&b).unwrap().len()
    );
    let env = Env::new(lib.path()).await;
    scan(&env, &no_age()).await;
    let before = env.files().await;

    // Swapped names: same sizes, same times; only the inodes tell.
    let tmp = env.root.join("tmp");
    fs::rename(&a, &tmp).unwrap();
    fs::rename(&b, &a).unwrap();
    fs::rename(&tmp, &b).unwrap();
    let s = scan(&env, &no_age()).await;
    assert_eq!((s.relocated, s.changed), (2, 0), "{s}");
    let after = env.files().await;
    assert_eq!(after[0].path, before[1].path);

    // Replaced by another file of the same size and time (as `rsync --times` does it).
    let other = env.root.join("other.tmp");
    epub(&other, "C", PNG);
    set_modified(&other, mtime(&a));
    fs::rename(&other, &a).unwrap();
    let s = scan(&env, &no_age()).await;
    assert_eq!((s.read, s.changed), (1, 1), "{s}");
}

#[tokio::test]
async fn tracks_added_and_removed_are_seen() {
    let lib = tempfile::tempdir().unwrap();
    let book = lib.path().join("Book");
    let track = |n: u32| {
        write_mp3(
            &book.join(format!("0{n}.mp3")),
            Some("Book"),
            Some(n),
            Some(&format!("Track {n}")),
            Some("Reader"),
        );
    };
    track(1);
    track(2);
    let env = Env::new(lib.path()).await;
    scan(&env, &no_age()).await;
    let item = env.items().await[0].id;

    track(3);
    let s = scan(&env, &no_age()).await;
    assert_eq!((s.new_files, s.new_items, s.read), (1, 0, 3), "{s}");
    assert_eq!(env.items().await.len(), 1);

    fs::remove_file(book.join("03.mp3")).unwrap();
    fs::remove_file(book.join("02.mp3")).unwrap();
    let s = scan(&env, &no_age()).await;
    assert_eq!((s.missing, s.read), (2, 1), "{s}");
    let items = env.items().await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, item);
    assert_eq!(
        items[0].root_path, "Book/01.mp3",
        "as a full scan would say"
    );

    let s = scan(&env, &no_age()).await;
    assert_eq!((s.read, s.unchanged, s.missing), (0, 1, 0), "{s}");
}

#[tokio::test]
async fn rows_from_before_the_migration_are_read_once() {
    let lib = tempfile::tempdir().unwrap();
    epub(&lib.path().join("a.epub"), "A", PNG);
    let env = Env::new(lib.path()).await;
    scan(&env, &no_age()).await;
    sqlx::query("UPDATE item_files SET mtime_ns = NULL, inode = NULL")
        .execute(env.db.pool())
        .await
        .unwrap();
    let updated: Vec<i64> = env.files().await.iter().map(|f| f.updated_at).collect();

    let s = scan(&env, &no_age()).await;
    assert_eq!((s.read, s.unchanged), (1, 1), "{s}");
    let s = scan(&env, &no_age()).await;
    assert_eq!((s.read, s.unchanged), (0, 1), "{s}");
    // Remembering the file is not a change of it.
    let after: Vec<i64> = env.files().await.iter().map(|f| f.updated_at).collect();
    assert_eq!(after, updated);
}

#[tokio::test]
async fn an_edited_file_brings_its_new_cover_and_a_chosen_cover_stays() {
    let lib = tempfile::tempdir().unwrap();
    let path = lib.path().join("a.epub");
    epub(&path, "A", PNG);
    let env = Env::new(lib.path()).await;
    scan(&env, &no_age()).await;
    let stored = || async {
        let (path,): (String,) = sqlx::query_as("SELECT path FROM covers")
            .fetch_one(env.db.pool())
            .await
            .unwrap();
        fs::read(env.config.path().join(path)).unwrap()
    };
    assert_eq!(stored().await, PNG);

    let mut other = PNG.to_vec();
    other.push(0);
    epub(&path, "A", &other);
    let s = scan(&env, &no_age()).await;
    assert_eq!(s.changed, 1, "{s}");
    assert_eq!(stored().await, other);

    // A cover from somewhere else is not replaced by the file's.
    sqlx::query("UPDATE covers SET source = 'openlibrary'")
        .execute(env.db.pool())
        .await
        .unwrap();
    epub(&path, "A", PNG);
    scan(&env, &no_age()).await;
    assert_eq!(stored().await, other);
}

#[tokio::test]
async fn a_companion_cover_is_not_given_to_the_one_new_book_of_a_folder() {
    let lib = tempfile::tempdir().unwrap();
    write_epub_with_cover_bytes(
        &lib.path().join("shelf/old.epub"),
        r#"<dc:identifier id="uid">urn:uuid:old</dc:identifier><dc:title>Old</dc:title>"#,
        PNG,
    );
    let env = Env::new(lib.path()).await;
    scan(&env, &no_age()).await;

    // A second book and a cover.jpg that could be either's. Only the new one is read.
    fs::write(
        lib.path().join("shelf/cover.jpg"),
        b"\xff\xd8\xff companion",
    )
    .unwrap();
    let mut other = PNG.to_vec();
    other.push(1);
    epub(&lib.path().join("shelf/new.epub"), "New", &other);
    let s = scan(&env, &no_age()).await;
    assert_eq!((s.read, s.new_items), (1, 1), "{s}");
    let sources: Vec<(String,)> = sqlx::query_as("SELECT source FROM covers")
        .fetch_all(env.db.pool())
        .await
        .unwrap();
    assert_eq!(sources.len(), 2);
    assert!(sources.iter().all(|(s,)| s == "embedded"), "{sources:?}");
}

/// Chapters fetched for a book (ADR 0039) outlive a rescan that finds none in the files, and
/// chapters found in the files win over them.
#[tokio::test]
async fn a_rescan_keeps_fetched_chapters_unless_the_files_have_their_own() {
    let lib = tempfile::tempdir().unwrap();
    std::fs::copy(
        common::fixtures_library().join("the_raven_librivox.m4b"),
        lib.path().join("raven.m4b"),
    )
    .unwrap();
    // The fixture has a single chapter: give it two with names.
    let path = lib.path().join("raven.m4b");
    let mut tag = mp4ameta::Tag::read_from_path(&path).unwrap();
    let chapters = tag.chapter_list_mut();
    chapters.clear();
    chapters.push(mp4ameta::Chapter::new(Duration::ZERO, "The Midnight"));
    chapters.push(mp4ameta::Chapter::new(Duration::from_secs(5), "The Bust"));
    tag.write_to_path(&path).unwrap();
    for n in 1..=2 {
        write_mp3(
            &lib.path().join(format!("Book/0{n}.mp3")),
            Some("Book"),
            Some(n),
            Some(&format!("Track {n}")),
            Some("Reader"),
        );
    }
    let env = Env::new(lib.path()).await;
    let full = ScanOptions {
        full: true,
        ..no_age()
    };
    scan(&env, &no_age()).await;
    let item = async |root: &str| {
        env.items()
            .await
            .into_iter()
            .find(|i| i.root_path.starts_with(root))
            .unwrap()
            .id
    };
    let (raven, tracks) = (item("raven").await, item("Book").await);
    let stored = async |id| db::items::chapters(&env.db, id).await.unwrap();
    let from_file = stored(raven).await;
    assert!(from_file.len() > 1, "the fixture has chapters");
    for id in [raven, tracks] {
        sqlx::query(
            "INSERT INTO chapters (item_id, position, title, start_s, source)
             VALUES (?, 0, 'Fetched', 0, 'audnexus')",
        )
        .bind(id)
        .execute(env.db.pool())
        .await
        .unwrap();
    }

    scan(&env, &full).await;
    assert_eq!(stored(raven).await, from_file, "those of the file win");
    assert_eq!(stored(tracks).await[0].title, "Fetched");

    // A rescan after a change in the folder, too.
    write_mp3(
        &lib.path().join("Book/03.mp3"),
        Some("Book"),
        Some(3),
        Some("Track 3"),
        Some("Reader"),
    );
    scan(&env, &no_age()).await;
    assert_eq!(stored(tracks).await[0].title, "Fetched");
}

/// The player shows and seeks by the length of the whole book, which is that of the files there are now.
#[tokio::test]
async fn the_length_of_an_audiobook_follows_its_files() {
    let lib = tempfile::tempdir().unwrap();
    let track = |n: u32| {
        write_mp3(
            &lib.path().join(format!("Book/0{n}.mp3")),
            Some("Book"),
            Some(n),
            Some(&format!("Track {n}")),
            Some("Reader"),
        );
    };
    track(1);
    track(2);
    let env = Env::new(lib.path()).await;
    let lengths = async || -> (f64, f64) {
        scan(&env, &no_age()).await;
        sqlx::query_as(
            "SELECT i.duration_s, (SELECT SUM(f.duration_s) FROM item_files f
                                   WHERE f.item_id = i.id AND f.missing_since IS NULL)
             FROM items i",
        )
        .fetch_one(env.db.pool())
        .await
        .unwrap()
    };
    let (two, files) = lengths().await;
    assert!(two > 0.0 && (two - files).abs() < 0.001, "{two} {files}");
    track(3);
    let (three, files) = lengths().await;
    assert!(
        three > two && (three - files).abs() < 0.001,
        "{three} {files}"
    );
    std::fs::remove_file(lib.path().join("Book/01.mp3")).unwrap();
    let (left, files) = lengths().await;
    assert!(
        left < three && (left - files).abs() < 0.001,
        "{left} {files}"
    );
}
