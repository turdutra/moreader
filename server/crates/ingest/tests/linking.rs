//! Linking the formats of one book by title and author when files are scanned (ADR 0006,
//! amendment "linking by title"), and what must never be linked.

mod common;

use std::fs;
use std::io::Write;
use std::path::Path;

use common::*;
use db::UserRole;
use db::users;
use db::works::WorkWithAuthors;
use scanner::testutil::{MobiSpec, write_mobi};

const SONG: &str = "A canção de Aquiles";
const SONG_PLAIN: &str = "A Cancao de Aquiles";
const MILLER: &str = "Madeline Miller";

fn mobi(path: &Path, title: &str, author: &str, cover: bool) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_mobi(
        path,
        &MobiSpec {
            title,
            authors: &[author],
            cover: cover.then_some(PNG),
            ..MobiSpec::default()
        },
    );
    age(path);
}

fn comic(path: &Path, series: &str, writer: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("001.png", opts).unwrap();
    zip.write_all(PNG).unwrap();
    zip.start_file("ComicInfo.xml", opts).unwrap();
    let info = format!("<ComicInfo><Title>{series}</Title><Writer>{writer}</Writer></ComicInfo>");
    zip.write_all(info.as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn epub(path: &Path, title: &str, author: &str, extra: &str) {
    write_epub(path, title, author, extra, false);
}

/// Scan and ingest another library than the environment's own.
async fn scan(env: &Env, library: db::libraries::Library) -> ingest::IngestSummary {
    let root = Path::new(&library.root).to_path_buf();
    let report = tokio::task::spawn_blocking(move || scanner::scan_with(&[root], &no_age()))
        .await
        .unwrap();
    ingest::ingest(
        &env.db,
        &library,
        report,
        &env.covers,
        &Default::default(),
        2_000,
    )
    .await
    .unwrap()
}

/// The works, each with the kinds of its items.
async fn shelf(env: &Env) -> Vec<(WorkWithAuthors, Vec<&'static str>)> {
    let mut out = Vec::new();
    for work in db::works::list(&env.db, 100, 0).await.unwrap() {
        let mut kinds: Vec<&str> = db::items::for_work(&env.db, work.work.id)
            .await
            .unwrap()
            .iter()
            .map(|i| i.kind.as_str())
            .collect();
        kinds.sort_unstable();
        out.push((work, kinds));
    }
    out
}

/// The `(title, kinds)` of every work, ordered.
async fn formats(env: &Env) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = shelf(env)
        .await
        .into_iter()
        .map(|(w, kinds)| (w.work.title, kinds.join("+")))
        .collect();
    all.sort();
    all
}

/// The id of the item made from the file at `rel`.
async fn item_at(env: &Env, rel: &str) -> db::items::Item {
    env.items()
        .await
        .into_iter()
        .find(|i| i.root_path == rel)
        .unwrap_or_else(|| panic!("no item at {rel}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_epub_and_a_mobi_that_differ_in_accents_are_one_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    epub(&root.join("aquiles.epub"), SONG_PLAIN, MILLER, "");
    age(&root.join("aquiles.epub"));
    let env = Env::new(root).await;
    env.rescan(1_000).await;

    // The MOBI arrives later, with the accents, the author the other way round and a cover.
    mobi(
        &root.join("Outro/aquiles.mobi"),
        SONG,
        "Miller, Madeline",
        true,
    );
    let summary = env.rescan(2_000).await;
    assert_eq!(
        (summary.new_works, summary.attached_items, summary.new_items),
        (0, 1, 1),
        "{summary}"
    );
    assert_eq!(
        formats(&env).await,
        [(SONG.to_owned(), "epub+mobi".to_owned())],
        "one work, with the better spelled title"
    );
    let work = &shelf(&env).await[0].0;
    assert_eq!(work.authors.len(), 1, "{:?}", work.authors);
    assert!(
        db::covers::get(&env.db, work.work.id)
            .await
            .unwrap()
            .is_some(),
        "the cover of the new format"
    );

    // Idempotent: nothing changes on the next scan.
    let before = env.dump().await;
    assert!(env.rescan(3_000).await.is_noop());
    assert_eq!(env.dump().await, before);
}

/// The case seen on a real library: the two formats differ in their accents and each has an
/// ISBN of its own.
#[tokio::test(flavor = "multi_thread")]
async fn formats_with_their_own_isbns_are_one_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let isbn = r#"<dc:identifier opf:scheme="ISBN">9780306406157</dc:identifier>"#;
    epub(&root.join("aquiles.epub"), SONG_PLAIN, MILLER, isbn);
    age(&root.join("aquiles.epub"));
    write_mobi(
        &root.join("aquiles.mobi"),
        &MobiSpec {
            title: SONG,
            authors: &[MILLER],
            isbn: Some("9780131103627"),
            ..MobiSpec::default()
        },
    );
    age(&root.join("aquiles.mobi"));
    let env = Env::new(root).await;
    let summary = env.rescan(1_000).await;
    assert!(summary.errors.is_empty(), "{:?}", summary.errors);
    assert_eq!(
        (summary.new_works, summary.attached_items),
        (1, 1),
        "{summary}"
    );
    assert_eq!(
        formats(&env).await,
        [(SONG.to_owned(), "epub+mobi".to_owned())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fixture_book_in_two_formats_and_an_audiobook_join_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    copy_fixture(ALICE, root, "alice.epub");
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    let alice = &shelf(&env).await[0].0;
    let (title, author) = (alice.work.title.clone(), alice.authors[0].name.clone());

    // The same book as a MOBI, and another fixture: an audiobook with its ebook.
    mobi(&root.join("alice.mobi"), &title, &author, false);
    copy_fixture(RAVEN_EPUB, root, "raven.epub");
    env.rescan(2_000).await;
    let works = formats(&env).await;
    assert!(
        works.contains(&(title, "epub+mobi".to_owned())),
        "{works:?}"
    );
    assert_eq!(works.len(), 2, "{works:?}");

    let raven = shelf(&env)
        .await
        .into_iter()
        .find(|(w, _)| w.work.title.contains("Raven"))
        .unwrap()
        .0;
    let mp3 = root.join("Audio/raven.mp3");
    fs::create_dir_all(mp3.parent().unwrap()).unwrap();
    scanner::testutil::write_mp3(
        &mp3,
        Some(&raven.work.title),
        Some(1),
        Some("Part one"),
        Some(&raven.authors[0].name),
    );
    age(&mp3);
    env.rescan(3_000).await;
    let works = formats(&env).await;
    assert!(
        works.contains(&(raven.work.title.clone(), "audio+epub".to_owned())),
        "{works:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn different_books_stay_apart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let env = Env::new(root).await;
    // Volumes of a series, a title with and without its subtitle, another author, no author.
    epub(&root.join("b1.epub"), "Book 1", "Ann Author", "");
    mobi(&root.join("b2.mobi"), "Book 2", "Ann Author", false);
    epub(&root.join("s.epub"), "Sapiens", "Yuval Harari", "");
    mobi(
        &root.join("sub.mobi"),
        "Sapiens: A Brief History",
        "Yuval Harari",
        false,
    );
    epub(&root.join("c.epub"), "Circe", "Madeline Miller", "");
    mobi(&root.join("c.mobi"), "Circe", "Frank Miller", false);
    // A comic with the title and author of a book.
    epub(&root.join("maus.epub"), "Maus", "Art Spiegelman", "");
    comic(&root.join("Comics/maus.cbz"), "Maus", "Art Spiegelman");
    for f in [
        "b1.epub",
        "s.epub",
        "c.epub",
        "maus.epub",
        "Comics/maus.cbz",
    ] {
        age(&root.join(f));
    }
    let summary = env.rescan(1_000).await;
    assert!(summary.errors.is_empty(), "{:?}", summary.errors);
    assert_eq!(summary.attached_items, 0, "{:?}", formats(&env).await);
    assert_eq!(env.count("works").await, 8);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_book_that_could_be_either_of_two_joins_neither() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // Two editions with their own ISBN: a person's to put together.
    let isbn = |n: &str| format!(r#"<dc:identifier opf:scheme="ISBN">{n}</dc:identifier>"#);
    let one = isbn("9780306406157");
    let two = isbn("9780131103627");
    epub(&root.join("one.epub"), "Selected Poems", "Ann Author", &one);
    epub(&root.join("two.epub"), "Selected Poems", "Ann Author", &two);
    for f in ["one.epub", "two.epub"] {
        age(&root.join(f));
    }
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    assert_eq!(env.count("works").await, 2, "two editions");

    mobi(
        &root.join("which.mobi"),
        "Selected Poems",
        "Ann Author",
        false,
    );
    let summary = env.rescan(2_000).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
    assert_eq!(env.count("works").await, 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_omnibus_or_a_named_volume_is_not_the_plain_title() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let volume_one = r##"<meta property="belongs-to-collection" id="c">Saga</meta><meta refines="#c" property="group-position">1</meta>"##;
    epub(&root.join("v1.epub"), "Saga", "Ann Author", volume_one);
    age(&root.join("v1.epub"));
    epub(&root.join("omnibus.epub"), "Saga", "Ann Author", "");
    age(&root.join("omnibus.epub"));
    let env = Env::new(root).await;
    let summary = env.rescan(1_000).await;
    assert!(summary.errors.is_empty(), "{:?}", summary.errors);
    assert_eq!((summary.attached_items, env.count("works").await), (0, 2));
}

/// Two libraries, one of them closed to a child; returns the other library.
async fn closed_library(env: &Env, root: &Path) -> db::libraries::Library {
    let root = root.canonicalize().unwrap();
    let library = db::libraries::create(&env.db, "Adults", root.to_str().unwrap(), None)
        .await
        .unwrap();
    let child = users::create(&env.db, "child", "hash", UserRole::User)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET library_access = 'some' WHERE id = ?")
        .bind(child.id)
        .execute(env.db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_libraries (user_id, library_id) VALUES (?, ?)")
        .bind(child.id)
        .bind(env.library.id)
        .execute(env.db.pool())
        .await
        .unwrap();
    library
}

#[tokio::test(flavor = "multi_thread")]
async fn an_isbn_join_across_audiences_shows_nobody_anything_new() {
    let dir = tempfile::tempdir().unwrap();
    let (books, adults) = (dir.path().join("books"), dir.path().join("adults"));
    for d in [&books, &adults] {
        fs::create_dir_all(d).unwrap();
    }
    let env = Env::new(&books).await;
    let library = closed_library(&env, &adults).await;
    let isbn = r#"<dc:identifier opf:scheme="ISBN">9780306406157</dc:identifier>"#;
    epub(&books.join("a.epub"), "Grim", "Ann Author", isbn);
    age(&books.join("a.epub"));
    env.rescan(1_000).await;

    let extra = format!(
        "{isbn}<dc:description>For adults.</dc:description><dc:subject>secret</dc:subject>"
    );
    epub(&adults.join("b.epub"), "Grim", "Ann Author", &extra);
    age(&adults.join("b.epub"));
    assert_eq!(scan(&env, library).await.attached_items, 1, "same ISBN");
    let work = &shelf(&env).await[0].0.work;
    assert_eq!(work.description, None);
    assert_eq!((work.genres.as_str(), work.tags.as_str()), ("[]", "[]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn libraries_seen_by_different_people_are_not_linked() {
    let dir = tempfile::tempdir().unwrap();
    let books = dir.path().join("books");
    let adults = dir.path().join("adults");
    let same = dir.path().join("same");
    for d in [&books, &adults, &same] {
        fs::create_dir_all(d).unwrap();
    }
    let env = Env::new(&books).await;
    let other = |name: &'static str, root: &Path| {
        let env_db = env.db.clone();
        let root = root.canonicalize().unwrap();
        async move {
            db::libraries::create(&env_db, name, root.to_str().unwrap(), None)
                .await
                .unwrap()
        }
    };
    let adults_library = other("Adults", &adults).await;
    let same_library = other("Same", &same).await;
    // A child sees `Test` and `Same`, not `Adults`.
    let child = users::create(&env.db, "child", "hash", UserRole::User)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET library_access = 'some' WHERE id = ?")
        .bind(child.id)
        .execute(env.db.pool())
        .await
        .unwrap();
    for library in [env.library.id, same_library.id] {
        sqlx::query("INSERT INTO user_libraries (user_id, library_id) VALUES (?, ?)")
            .bind(child.id)
            .bind(library)
            .execute(env.db.pool())
            .await
            .unwrap();
    }

    epub(&books.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&books.join("a.epub"));
    env.rescan(1_000).await;

    mobi(&adults.join("a.mobi"), SONG, MILLER, false);
    let summary = scan(&env, adults_library).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
    mobi(&same.join("b.mobi"), SONG, MILLER, false);
    let summary = scan(&env, same_library).await;
    assert_eq!(
        (summary.attached_items, summary.new_works),
        (1, 0),
        "the same people see both libraries"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_format_that_joins_brings_what_the_work_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    epub(&root.join("a.epub"), "Grim Tales", "Ann Author", "");
    age(&root.join("a.epub"));
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    assert_eq!(shelf(&env).await[0].0.work.description, None);

    epub(
        &root.join("b.epub"),
        "Grim Tales",
        "Ann Author",
        "<dc:description>Dark.</dc:description>",
    );
    age(&root.join("b.epub"));
    assert_eq!(env.rescan(2_000).await.attached_items, 1);
    let work = &shelf(&env).await[0].0.work;
    assert_eq!(work.description.as_deref(), Some("Dark."));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_split_is_never_undone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    epub(&root.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&root.join("a.epub"));
    mobi(&root.join("a.mobi"), SONG, MILLER, false);
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    assert_eq!(env.count("works").await, 1);

    let item = item_at(&env, "a.mobi").await;
    db::edit::split_item(&env.db, item.id, 2_000)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(env.count("works").await, 2);

    // Neither a rescan nor the pass joins them again.
    env.rescan(3_000).await;
    let report = db::link::link_duplicates(&env.db, env.config.path(), 3_000)
        .await
        .unwrap();
    assert_eq!((report.merged, report.kept_apart), (0, 1));
    assert_eq!(env.count("works").await, 2);

    // Not even when the split file is forgotten (missing for long) and then comes back: it
    // must not go back to the book it was taken from.
    let saved = fs::read(root.join("a.mobi")).unwrap();
    fs::remove_file(root.join("a.mobi")).unwrap();
    env.rescan(4_000).await;
    ingest::purge_missing(&env.db, 5_000).await.unwrap();
    assert_eq!(env.count("works").await, 1);
    fs::write(root.join("a.mobi"), saved).unwrap();
    age(&root.join("a.mobi"));
    let summary = env.rescan(6_000).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
    assert_eq!(env.count("works").await, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_split_file_does_not_rejoin_by_its_isbn_either() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let isbn = r#"<dc:identifier opf:scheme="ISBN">9780306406157</dc:identifier>"#;
    epub(&root.join("a.epub"), "One", "Ann Author", isbn);
    epub(&root.join("b.epub"), "Two", "Ann Author", isbn);
    for f in ["a.epub", "b.epub"] {
        age(&root.join(f));
    }
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    assert_eq!(env.count("works").await, 1, "linked by ISBN");

    let item = item_at(&env, "b.epub").await;
    db::edit::split_item(&env.db, item.id, 2_000)
        .await
        .unwrap()
        .unwrap();
    let saved = fs::read(root.join("b.epub")).unwrap();
    fs::remove_file(root.join("b.epub")).unwrap();
    env.rescan(3_000).await;
    ingest::purge_missing(&env.db, 4_000).await.unwrap();
    fs::write(root.join("b.epub"), saved).unwrap();
    age(&root.join("b.epub"));
    let summary = env.rescan(5_000).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn merging_by_hand_forgets_the_split() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    epub(&root.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&root.join("a.epub"));
    mobi(&root.join("a.mobi"), SONG, MILLER, false);
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    let item = item_at(&env, "a.mobi").await;
    let done = db::edit::split_item(&env.db, item.id, 2_000)
        .await
        .unwrap()
        .unwrap();
    db::edit::merge_works(&env.db, done.old_work_id, &[done.new_work_id], 3_000)
        .await
        .unwrap();
    assert_eq!(env.count("unlinked_works").await, 0);
    assert_eq!(env.count("unlinked_files").await, 0);
}

// ---- gone works (ADR 0023) ----

/// A reader of the environment who has read the only book there is.
async fn read_it(env: &Env) -> (i64, i64) {
    let user = users::create(&env.db, "reader", "hash", UserRole::User)
        .await
        .unwrap()
        .id;
    let work = shelf(env).await[0].0.work.id;
    let review = db::reviews::NewReview {
        rating_half_stars: Some(9),
        body: "kept".into(),
    };
    db::reviews::upsert(&env.db, user, work, &review, 1_500)
        .await
        .unwrap();
    (user, work)
}

/// The file goes, and after the 30 days so does its item; the book is read, so it stays, gone.
async fn lose(env: &Env, path: &Path) {
    fs::remove_file(path).unwrap();
    env.rescan(2_000).await;
    ingest::purge_missing(&env.db, 3_000).await.unwrap();
    assert_eq!(env.count("items").await, 0);
    assert_eq!(env.count("works WHERE gone_at IS NOT NULL").await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_book_that_comes_back_in_another_file_gets_its_history() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    epub(&root.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&root.join("a.epub"));
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    let (user, work) = read_it(&env).await;
    lose(&env, &root.join("a.epub")).await;

    // Another format, no identifiers: title and author say it is the same book.
    mobi(&root.join("b.mobi"), SONG, MILLER, false);
    let summary = env.rescan(4_000).await;
    assert_eq!((summary.attached_items, summary.new_works), (1, 0));
    assert_eq!(env.count("works").await, 1);
    assert_eq!(env.count("works WHERE gone_at IS NULL").await, 1);
    assert_eq!(item_at(&env, "b.mobi").await.work_id, work);
    let review = db::reviews::get(&env.db, user, work).await.unwrap();
    assert_eq!(review.unwrap().body, "kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gone_book_is_not_joined_across_audiences_or_by_another_book() {
    let dir = tempfile::tempdir().unwrap();
    let (books, adults) = (dir.path().join("books"), dir.path().join("adults"));
    for d in [&books, &adults] {
        fs::create_dir_all(d).unwrap();
    }
    let env = Env::new(&books).await;
    let library = closed_library(&env, &adults).await;
    epub(&books.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&books.join("a.epub"));
    env.rescan(1_000).await;
    read_it(&env).await;
    lose(&env, &books.join("a.epub")).await;

    // A child may use the old library and not this one.
    mobi(&adults.join("a.mobi"), SONG, MILLER, false);
    let summary = scan(&env, library).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
    // The same title by somebody else is another book.
    epub(&books.join("b.epub"), SONG_PLAIN, "Somebody Else", "");
    age(&books.join("b.epub"));
    let summary = env.rescan(4_000).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
    assert_eq!(env.count("works WHERE gone_at IS NOT NULL").await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gone_book_whose_library_was_deleted_joins_only_an_open_library() {
    let dir = tempfile::tempdir().unwrap();
    let (books, limited, open) = (
        dir.path().join("books"),
        dir.path().join("limited"),
        dir.path().join("open"),
    );
    for d in [&books, &limited, &open] {
        fs::create_dir_all(d).unwrap();
    }
    let env = Env::new(&books).await;
    epub(&books.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&books.join("a.epub"));
    env.rescan(1_000).await;
    let (_, work) = read_it(&env).await;
    lose(&env, &books.join("a.epub")).await;
    db::libraries::delete(&env.db, env.library.id)
        .await
        .unwrap();

    let add = |name: &'static str, root: &Path| {
        let db = env.db.clone();
        let root = root.canonicalize().unwrap();
        async move {
            db::libraries::create(&db, name, root.to_str().unwrap(), None)
                .await
                .unwrap()
        }
    };
    // The next library gets the old one's id, and somebody is limited to it.
    let limited_library = add("Limited", &limited).await;
    assert_eq!(limited_library.id, env.library.id);
    let child = users::create(&env.db, "child", "hash", UserRole::User)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET library_access = 'some' WHERE id = ?")
        .bind(child.id)
        .execute(env.db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_libraries (user_id, library_id) VALUES (?, ?)")
        .bind(child.id)
        .bind(limited_library.id)
        .execute(env.db.pool())
        .await
        .unwrap();
    mobi(&limited.join("a.mobi"), SONG, MILLER, false);
    let summary = scan(&env, limited_library).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));

    // A library nobody is limited to: the book is back.
    let open_library = add("Open", &open).await;
    epub(&open.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&open.join("a.epub"));
    let summary = scan(&env, open_library).await;
    assert_eq!((summary.attached_items, summary.new_works), (1, 0));
    assert_eq!(env.count("works WHERE gone_at IS NOT NULL").await, 0);
    let items = db::items::for_work(&env.db, work).await.unwrap();
    assert_eq!(items.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gone_comic_is_never_joined_by_title() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    comic(&root.join("c.cbz"), SONG_PLAIN, MILLER);
    age(&root.join("c.cbz"));
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    let (_, work) = read_it(&env).await;
    let title = shelf(&env).await[0].0.work.title.clone();
    lose(&env, &root.join("c.cbz")).await;

    epub(&root.join("a.epub"), &title, MILLER, "");
    age(&root.join("a.epub"));
    let summary = env.rescan(4_000).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
    assert_ne!(item_at(&env, "a.epub").await.work_id, work);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_split_from_a_gone_book_is_still_respected() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    epub(&root.join("a.epub"), SONG_PLAIN, MILLER, "");
    age(&root.join("a.epub"));
    mobi(&root.join("a.mobi"), SONG, MILLER, false);
    let env = Env::new(root).await;
    env.rescan(1_000).await;
    let item = item_at(&env, "a.mobi").await;
    db::edit::split_item(&env.db, item.id, 1_200)
        .await
        .unwrap()
        .unwrap();
    // Somebody keeps the EPUB's book; then both files go.
    let user = users::create(&env.db, "reader", "hash", UserRole::User)
        .await
        .unwrap()
        .id;
    let work = item_at(&env, "a.epub").await.work_id;
    let review = db::reviews::NewReview {
        rating_half_stars: Some(9),
        body: "kept".into(),
    };
    db::reviews::upsert(&env.db, user, work, &review, 1_500)
        .await
        .unwrap();
    let saved = fs::read(root.join("a.mobi")).unwrap();
    fs::remove_file(root.join("a.mobi")).unwrap();
    lose(&env, &root.join("a.epub")).await;

    // The split-off file does not come back to the gone work it was taken from.
    fs::write(root.join("a.mobi"), saved).unwrap();
    age(&root.join("a.mobi"));
    let summary = env.rescan(4_000).await;
    assert_eq!((summary.attached_items, summary.new_works), (0, 1));
    assert_ne!(item_at(&env, "a.mobi").await.work_id, work);
}
