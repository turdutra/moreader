//! The ingest step against the public-domain fixture library and temporary copies of it.

mod common;

use std::fs;

use common::*;
use db::works;
use domain::{ContributorRole, MediaKind};

async fn titles_and_authors(env: &Env) -> Vec<(String, Vec<(String, ContributorRole)>)> {
    works::list(&env.db, 100, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|w| {
            (
                w.work.title,
                w.authors.into_iter().map(|a| (a.name, a.role)).collect(),
            )
        })
        .collect()
}

fn work_titled<'a>(
    all: &'a [(String, Vec<(String, ContributorRole)>)],
    part: &str,
) -> &'a (String, Vec<(String, ContributorRole)>) {
    all.iter()
        .find(|(title, _)| title.contains(part))
        .unwrap_or_else(|| panic!("no work with {part:?} in {all:#?}"))
}

#[tokio::test]
async fn the_fixture_library_becomes_five_works() {
    let env = Env::new(&fixtures_library()).await;
    let s = env.rescan(1_000).await;
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    assert_eq!(
        (s.new_works, s.new_items, s.new_files, s.attached_items),
        (5, 5, 6, 0),
        "{s}"
    );
    assert_eq!(
        (s.unchanged, s.missing, s.skipped, s.needs_review),
        (0, 0, 0, 0)
    );
    assert_eq!(env.count("works").await, 5);
    assert_eq!(env.count("items").await, 5);
    assert_eq!(env.count("item_files").await, 6);

    let all = titles_and_authors(&env).await;
    let has = |w: &(String, Vec<(String, ContributorRole)>), name: &str, role| {
        w.1.iter().any(|(n, r)| n.contains(name) && *r == role)
    };
    assert!(has(
        work_titled(&all, "Alice"),
        "Lewis Carroll",
        ContributorRole::Author
    ));
    assert!(has(
        work_titled(&all, "Frankenstein"),
        "Shelley",
        ContributorRole::Author
    ));
    let raven = all.iter().filter(|(t, _)| t.contains("Raven")).count();
    assert!(raven >= 2, "the EPUB and the audiobooks: {all:#?}");
    assert!(has(
        work_titled(&all, "The Raven and The Philosophy"),
        "Edgar Allan Poe",
        ContributorRole::Author
    ));
    assert!(
        all.iter()
            .any(|w| w.0 == "The Raven" && has(w, "Poe", ContributorRole::Author)),
        "the Poe EPUB: {all:#?}"
    );

    // Items: three EPUBs, a two-file audiobook (tracks 0 and 2, in play order), an M4B with a chapter.
    let items = env.items().await;
    assert_eq!(
        items.iter().filter(|i| i.kind == MediaKind::Epub).count(),
        3
    );
    let audiobook = items.iter().find(|i| i.root_path == MP3_DIR).unwrap();
    assert_eq!(audiobook.kind, MediaKind::Audio);
    assert!(audiobook.duration_s.unwrap() > 120.0);
    let files = db::items::files(&env.db, audiobook.id).await.unwrap();
    assert_eq!(
        files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        [MP3_0, MP3_2]
    );
    assert!(
        files
            .iter()
            .all(|f| f.library_id == env.library.id && !f.fingerprint.is_empty())
    );
    let m4b = items
        .iter()
        .find(|i| i.root_path == "the_raven_librivox.m4b")
        .unwrap();
    assert_eq!(env.count("chapters").await, 1);
    assert_eq!(db::items::files(&env.db, m4b.id).await.unwrap().len(), 1);
    // Paths are relative to the library folder.
    assert!(env.files().await.iter().all(|f| !f.path.starts_with('/')));
    assert!(
        items
            .iter()
            .any(|i| i.root_path == "Mary Shelley/Frankenstein.epub")
    );

    // The EPUBs have covers, stored and recorded with their size.
    type CoverRow = (i64, String, String, Option<i64>, Option<i64>);
    let covers: Vec<CoverRow> = sqlx::query_as(
        "SELECT c.work_id, c.path, c.source, c.width, c.height FROM covers c
         JOIN items i ON i.work_id = c.work_id WHERE i.kind = 'epub' ORDER BY c.work_id",
    )
    .fetch_all(env.db.pool())
    .await
    .unwrap();
    assert_eq!(covers.len(), 3);
    for (work_id, path, source, width, height) in covers {
        assert_eq!(path.rsplit_once('.').map(|(_, e)| e), Some("jpg"), "{path}");
        assert!(path.starts_with(&format!("covers/{work_id}.")));
        assert_eq!(source, "embedded");
        assert!(width.unwrap() > 0 && height.unwrap() > 0);
        assert!(env.config.path().join(&path).is_file());
    }
}

#[tokio::test]
async fn a_second_ingest_of_the_same_library_changes_nothing() {
    let env = Env::new(&fixtures_library()).await;
    env.rescan(1_000).await;
    let before = env.dump().await;
    let s = env.rescan(2_000).await;
    assert!(s.is_noop(), "{s}");
    assert_eq!(s.unchanged, 6);
    assert!(s.errors.is_empty());
    assert_eq!(
        env.dump().await,
        before,
        "no new rows and no updated_at bumps"
    );

    // The same report twice, not only the same folder twice.
    let report = scanner::scan_with(std::slice::from_ref(&env.root), &no_age());
    let again = scanner::scan_with(std::slice::from_ref(&env.root), &no_age());
    ingest::ingest(
        &env.db,
        &env.library,
        report,
        &env.covers,
        &Default::default(),
        3_000,
    )
    .await
    .unwrap();
    let s = ingest::ingest(
        &env.db,
        &env.library,
        again,
        &env.covers,
        &Default::default(),
        4_000,
    )
    .await
    .unwrap();
    assert!(s.is_noop(), "{s}");
    assert_eq!(env.dump().await, before);
}

#[tokio::test]
async fn scan_library_scans_and_ingests() {
    let env = Env::new(&fixtures_library()).await;
    let s = ingest::scan_library(&env.db, &env.library, &env.covers, &no_age())
        .await
        .unwrap();
    assert_eq!(s.new_items, 5, "{s}");
    assert!(
        ingest::scan_library(&env.db, &env.library, &env.covers, &no_age())
            .await
            .unwrap()
            .is_noop()
    );
}

#[tokio::test]
async fn a_renamed_file_is_relocated_and_keeps_its_item() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(ALICE, lib.path(), ALICE);
    copy_fixture(RAVEN_EPUB, lib.path(), RAVEN_EPUB);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let before = env.items().await;
    let alice_item = before.iter().find(|i| i.root_path == ALICE).unwrap().id;

    fs::rename(
        lib.path().join(ALICE),
        lib.path().join("Alice in Wonderland.epub"),
    )
    .unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!(
        (s.relocated, s.unchanged, s.new_items, s.missing),
        (1, 1, 0, 0),
        "{s}"
    );

    let after = env.items().await;
    assert_eq!(after.len(), 2, "no new item");
    let item = after.iter().find(|i| i.id == alice_item).unwrap();
    assert_eq!(item.root_path, "Alice in Wonderland.epub");
    assert_eq!(
        item.work_id,
        before.iter().find(|i| i.id == alice_item).unwrap().work_id
    );
    assert_eq!(item.missing_since, None);
    let file = db::items::files(&env.db, alice_item)
        .await
        .unwrap()
        .remove(0);
    assert_eq!(file.path, "Alice in Wonderland.epub");
    assert_eq!(file.updated_at, 2_000);
    assert_eq!(env.count("works").await, 2);
    assert!(env.rescan(3_000).await.is_noop());
}

#[tokio::test]
async fn a_file_moved_into_a_subfolder_is_relocated() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(ALICE, lib.path(), ALICE);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let item_id = env.items().await[0].id;

    fs::create_dir(lib.path().join("Lewis Carroll")).unwrap();
    fs::rename(
        lib.path().join(ALICE),
        lib.path().join("Lewis Carroll").join(ALICE),
    )
    .unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!((s.relocated, s.new_items, s.missing), (1, 0, 0), "{s}");
    let items = env.items().await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, item_id);
    assert_eq!(items[0].root_path, "Lewis Carroll/pg11.epub");
    assert_eq!(env.files().await[0].path, "Lewis Carroll/pg11.epub");
}

#[tokio::test]
async fn a_deleted_file_is_missing_and_comes_back_when_restored() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(ALICE, lib.path(), ALICE);
    copy_fixture(RAVEN_EPUB, lib.path(), RAVEN_EPUB);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let alice = fs::read(lib.path().join(ALICE)).unwrap();

    fs::remove_file(lib.path().join(ALICE)).unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!(
        (s.missing, s.items_missing, s.unchanged, s.new_items),
        (1, 1, 1, 0),
        "{s}"
    );
    let items = env.items().await;
    let gone = items.iter().find(|i| i.root_path == ALICE).unwrap();
    assert_eq!(gone.missing_since, Some(2_000));
    let file = &db::items::files(&env.db, gone.id).await.unwrap()[0];
    assert_eq!(file.missing_since, Some(2_000));
    assert_eq!(env.count("works").await, 2, "nothing is deleted");

    // Still gone later: the first time it went missing is kept and nothing is written.
    let s = env.rescan(3_000).await;
    assert_eq!((s.missing, s.items_missing), (0, 0), "{s}");
    assert_eq!(
        env.items()
            .await
            .iter()
            .find(|i| i.id == gone.id)
            .unwrap()
            .missing_since,
        Some(2_000)
    );

    fs::write(lib.path().join(ALICE), alice).unwrap();
    let s = env.rescan(4_000).await;
    assert_eq!(
        (s.reappeared, s.relocated, s.new_items, s.unchanged),
        (1, 0, 0, 1),
        "{s}"
    );
    let back = env.items().await;
    let item = back.iter().find(|i| i.id == gone.id).unwrap();
    assert_eq!((item.missing_since, back.len()), (None, 2));
    let file = &db::items::files(&env.db, gone.id).await.unwrap()[0];
    assert_eq!((file.missing_since, file.path.as_str()), (None, ALICE));
    assert!(env.rescan(5_000).await.is_noop());
}

#[tokio::test]
async fn a_file_that_comes_back_under_another_name_is_found_by_its_fingerprint() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(ALICE, lib.path(), ALICE);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let bytes = fs::read(lib.path().join(ALICE)).unwrap();
    fs::remove_file(lib.path().join(ALICE)).unwrap();
    env.rescan(2_000).await;

    fs::write(lib.path().join("restored.epub"), bytes).unwrap();
    let s = env.rescan(3_000).await;
    assert_eq!((s.relocated, s.new_items, s.reappeared), (1, 0, 0), "{s}");
    let items = env.items().await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        (items[0].root_path.as_str(), items[0].missing_since),
        ("restored.epub", None)
    );
}

#[tokio::test]
async fn two_files_that_swap_names_are_both_relocated() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(ALICE, lib.path(), "a.epub");
    copy_fixture(RAVEN_EPUB, lib.path(), "b.epub");
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let before = env.items().await;
    let (id_a, id_b) = (before[0].id, before[1].id);
    assert_eq!(
        (before[0].root_path.as_str(), before[1].root_path.as_str()),
        ("a.epub", "b.epub")
    );

    fs::rename(lib.path().join("a.epub"), lib.path().join("tmp.epub")).unwrap();
    fs::rename(lib.path().join("b.epub"), lib.path().join("a.epub")).unwrap();
    fs::rename(lib.path().join("tmp.epub"), lib.path().join("b.epub")).unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!(
        (s.relocated, s.unchanged, s.new_items, s.missing, s.changed),
        (2, 0, 0, 0, 0),
        "{s}"
    );
    assert!(s.errors.is_empty());

    let after = env.items().await;
    assert_eq!(after.len(), 2);
    let path_of = |id| after.iter().find(|i| i.id == id).unwrap().root_path.clone();
    assert_eq!(
        (path_of(id_a).as_str(), path_of(id_b).as_str()),
        ("b.epub", "a.epub")
    );
    let files = env.files().await;
    assert_eq!(
        files.iter().find(|f| f.item_id == id_a).unwrap().path,
        "b.epub"
    );
    assert_eq!(
        files.iter().find(|f| f.item_id == id_b).unwrap().path,
        "a.epub"
    );
    assert!(env.rescan(3_000).await.is_noop());
}

#[tokio::test]
async fn a_new_file_at_the_path_of_a_missing_file_is_a_new_item() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(ALICE, lib.path(), "book.epub");
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let old_item = env.items().await[0].id;

    fs::remove_file(lib.path().join("book.epub")).unwrap();
    env.rescan(2_000).await;
    write_epub(
        &lib.path().join("book.epub"),
        "Another Book",
        "Other Author",
        "",
        false,
    );
    let s = env.rescan(3_000).await;
    assert_eq!(
        (s.new_items, s.new_works, s.relocated, s.reappeared),
        (1, 1, 0, 0),
        "{s}"
    );
    assert!(s.errors.is_empty(), "{:?}", s.errors);

    let items = env.items().await;
    assert_eq!(items.len(), 2);
    let old = items.iter().find(|i| i.id == old_item).unwrap();
    assert_eq!(old.missing_since, Some(2_000), "the old item stays missing");
    let new = items.iter().find(|i| i.id != old_item).unwrap();
    assert_eq!(
        (new.root_path.as_str(), new.missing_since),
        ("book.epub", None)
    );
    let live: Vec<_> = env
        .files()
        .await
        .into_iter()
        .filter(|f| f.missing_since.is_none())
        .collect();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].item_id, new.id);
    assert!(env.rescan(4_000).await.is_noop());
}

#[tokio::test]
async fn a_new_item_with_the_same_isbn_or_asin_joins_the_existing_work() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(
        &lib.path().join("ebook.epub"),
        "The Ebook Title",
        "Ann Author",
        "<dc:identifier>urn:isbn:978-0-306-40615-7</dc:identifier>",
        true,
    );
    let env = Env::new(lib.path()).await;
    let s = env.rescan(1_000).await;
    assert_eq!((s.new_works, s.attached_items), (1, 0));
    let work = works::list(&env.db, 10, 0).await.unwrap().remove(0);
    assert_eq!(work.work.isbn.as_deref(), Some("9780306406157"));
    assert_eq!(work.work.asin, None);

    // The same book from another publisher: another title, the same ISBN (written as ISBN-10),
    // and an ASIN the first one did not have.
    write_epub(
        &lib.path().join("Other edition/book.epub"),
        "A Different Title",
        "Someone Else",
        "<dc:identifier>0-306-40615-2</dc:identifier><dc:identifier opf:scheme=\"ASIN\">B07ABCDEF1</dc:identifier>",
        true,
    );
    let s = env.rescan(2_000).await;
    assert_eq!(
        (s.new_items, s.new_works, s.attached_items),
        (1, 0, 1),
        "{s}"
    );
    assert_eq!(env.count("works").await, 1);
    let items = db::items::for_work(&env.db, work.work.id).await.unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|i| i.kind == MediaKind::Epub));
    let joined = works::get(&env.db, work.work.id).await.unwrap().unwrap();
    assert_eq!(
        joined.work.title, "The Ebook Title",
        "the work keeps its own metadata"
    );
    assert_eq!(
        joined.work.asin.as_deref(),
        Some("B07ABCDEF1"),
        "and learns the ASIN"
    );
    assert_eq!(env.count("covers").await, 1, "the work already had a cover");

    // A third item known only by that ASIN joins as well.
    write_epub(
        &lib.path().join("third.epub"),
        "Third",
        "Third Author",
        "<dc:identifier opf:scheme=\"ASIN\">B07ABCDEF1</dc:identifier>",
        false,
    );
    let s = env.rescan(3_000).await;
    assert_eq!((s.new_items, s.attached_items), (1, 1), "{s}");
    assert_eq!(
        db::items::for_work(&env.db, work.work.id)
            .await
            .unwrap()
            .len(),
        3
    );
    assert!(env.rescan(4_000).await.is_noop());
}

#[tokio::test]
async fn an_item_without_identifiers_joins_the_work_with_its_title_and_author() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(
        &lib.path().join("a.epub"),
        "Same Title",
        "Same Author",
        "",
        false,
    );
    write_epub(
        &lib.path().join("b.epub"),
        "Same Title",
        "Same Author",
        "<dc:language>en</dc:language>",
        false,
    );
    let env = Env::new(lib.path()).await;
    let s = env.rescan(1_000).await;
    assert_eq!((s.new_works, s.attached_items), (1, 1), "{s}");
    assert_eq!(env.count("authors").await, 1);
}

#[tokio::test]
async fn a_moved_audiobook_folder_keeps_its_item() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(MP3_0, lib.path(), MP3_0);
    copy_fixture(MP3_2, lib.path(), MP3_2);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let item = env.items().await.remove(0);
    assert_eq!(item.root_path, MP3_DIR);

    fs::create_dir(lib.path().join("Audio")).unwrap();
    fs::rename(lib.path().join(MP3_DIR), lib.path().join("Audio/Raven")).unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!(
        (s.relocated, s.new_items, s.missing, s.unchanged),
        (2, 0, 0, 0),
        "{s}"
    );
    let moved = env.items().await;
    assert_eq!(moved.len(), 1);
    assert_eq!(
        (moved[0].id, moved[0].root_path.as_str()),
        (item.id, "Audio/Raven")
    );
    let files = db::items::files(&env.db, item.id).await.unwrap();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.path.starts_with("Audio/Raven/")));
    assert!(env.rescan(3_000).await.is_noop());
}

#[tokio::test]
async fn a_track_that_disappears_makes_the_file_missing_but_not_the_item() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(MP3_0, lib.path(), MP3_0);
    copy_fixture(MP3_2, lib.path(), MP3_2);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let item = env.items().await.remove(0);
    let track2 = fs::read(lib.path().join(MP3_2)).unwrap();

    fs::remove_file(lib.path().join(MP3_2)).unwrap();
    let s = env.rescan(2_000).await;
    assert_eq!((s.missing, s.items_missing), (1, 0), "{s}");
    assert_eq!(env.items().await[0].missing_since, None);

    fs::write(lib.path().join(MP3_2), track2).unwrap();
    let s = env.rescan(3_000).await;
    assert_eq!((s.reappeared, s.unchanged), (1, 1), "{s}");
    assert!(env.files().await.iter().all(|f| f.missing_since.is_none()));
    assert_eq!(env.items().await.len(), 1);
    assert_eq!(env.items().await[0].id, item.id);
}

#[tokio::test]
async fn a_new_track_in_a_known_audiobook_folder_joins_its_item() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(MP3_0, lib.path(), MP3_0);
    let env = Env::new(lib.path()).await;
    let s = env.rescan(1_000).await;
    assert_eq!((s.new_items, s.new_files), (1, 1), "{s}");
    let item = env.items().await.remove(0);
    assert_eq!(
        item.root_path, MP3_0,
        "a lone file is its own item, found at its path"
    );

    copy_fixture(MP3_2, lib.path(), MP3_2);
    let s = env.rescan(2_000).await;
    assert_eq!(
        (s.new_items, s.new_files, s.unchanged, s.relocated),
        (0, 1, 1, 0),
        "{s}"
    );
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    let items = env.items().await;
    assert_eq!(items.len(), 1, "the two tracks are one audiobook now");
    assert_eq!(
        (items[0].id, items[0].root_path.as_str()),
        (item.id, MP3_DIR)
    );
    assert_eq!(db::items::files(&env.db, item.id).await.unwrap().len(), 2);
    assert!(env.rescan(3_000).await.is_noop());
}

#[tokio::test]
async fn a_file_edited_in_place_keeps_its_item() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(
        &lib.path().join("book.epub"),
        "First Title",
        "Ann Author",
        "",
        false,
    );
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let (item, file) = (env.items().await.remove(0), env.files().await.remove(0));

    write_epub(
        &lib.path().join("book.epub"),
        "First Title",
        "Ann Author",
        "<dc:language>en</dc:language>",
        false,
    );
    let s = env.rescan(2_000).await;
    assert_eq!(
        (s.changed, s.new_items, s.missing, s.relocated),
        (1, 0, 0, 0),
        "{s}"
    );
    let after = env.files().await.remove(0);
    assert_eq!(after.id, file.id);
    assert_ne!(after.fingerprint, file.fingerprint);
    assert_eq!(after.updated_at, 2_000);
    assert_eq!(env.items().await.remove(0).id, item.id);
    assert!(env.rescan(3_000).await.is_noop());
}

#[tokio::test]
async fn series_language_and_description_are_stored_on_the_work() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(
        &lib.path().join("guards.epub"),
        "Guards! Guards!",
        "Terry Pratchett",
        r#"<dc:language>en</dc:language><dc:description>Dragons.</dc:description><meta name="calibre:series" content="Discworld"/><meta name="calibre:series_index" content="8"/>"#,
        false,
    );
    write_epub(
        &lib.path().join("men.epub"),
        "Men at Arms",
        "Terry Pratchett",
        r#"<meta name="calibre:series" content="DISCWORLD"/><meta name="calibre:series_index" content="15"/>"#,
        false,
    );
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let all = works::list(&env.db, 10, 0).await.unwrap();
    let guards = all
        .iter()
        .find(|w| w.work.title == "Guards! Guards!")
        .unwrap();
    assert_eq!(guards.work.language.as_deref(), Some("en"));
    assert_eq!(guards.work.description.as_deref(), Some("Dragons."));
    assert_eq!(guards.work.series_index, Some(8.0));
    let men = all.iter().find(|w| w.work.title == "Men at Arms").unwrap();
    assert_eq!(
        men.work.series_id, guards.work.series_id,
        "one series, whatever the case"
    );
    assert!(guards.work.series_id.is_some());
    assert_eq!(env.count("series").await, 1);
    assert_eq!(env.count("authors").await, 1);
}

#[tokio::test]
async fn a_broken_file_is_ingested_from_its_name_and_counted_for_review() {
    let lib = tempfile::tempdir().unwrap();
    fs::write(
        lib.path().join("Poe - Annabel Lee.epub"),
        b"this is not a zip file",
    )
    .unwrap();
    let env = Env::new(lib.path()).await;
    let s = env.rescan(1_000).await;
    assert_eq!((s.new_items, s.needs_review), (1, 1), "{s}");
    assert_eq!(
        s.errors.len(),
        1,
        "the scanner's error is reported: {:?}",
        s.errors
    );
    assert!(s.errors[0].path.ends_with("Poe - Annabel Lee.epub"));
    let all = titles_and_authors(&env).await;
    assert_eq!(all[0].0, "Annabel Lee");
    assert_eq!(all[0].1, vec![("Poe".to_string(), ContributorRole::Author)]);
    // Counted again while it is still in the library, but nothing is written.
    let again = env.rescan(2_000).await;
    assert_eq!(again.needs_review, 1);
    assert!(again.is_noop());
}

#[tokio::test]
async fn a_scanned_item_outside_the_library_folder_is_skipped_and_reported() {
    let lib = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    write_epub(
        &elsewhere.path().join("x.epub"),
        "Elsewhere",
        "Nobody",
        "",
        false,
    );
    write_epub(&lib.path().join("y.epub"), "Inside", "Somebody", "", false);
    let env = Env::new(lib.path()).await;
    let report = scanner::scan_with(
        &[env.root.clone(), elsewhere.path().to_path_buf()],
        &no_age(),
    );
    assert_eq!(report.items.len(), 2);
    let s = ingest::ingest(
        &env.db,
        &env.library,
        report,
        &env.covers,
        &Default::default(),
        1_000,
    )
    .await
    .unwrap();
    assert_eq!((s.new_items, s.skipped), (1, 1), "{s}");
    assert_eq!(s.errors.len(), 1);
    assert!(s.errors[0].path.ends_with("x.epub"));
    assert!(s.errors[0].message.contains("outside"));
    assert_eq!(env.count("works").await, 1);
}

#[tokio::test]
async fn files_in_a_folder_the_scan_could_not_read_are_not_marked_missing() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(
        &lib.path().join("locked/a.epub"),
        "Locked Book",
        "A",
        "",
        false,
    );
    write_epub(&lib.path().join("open/b.epub"), "Open Book", "B", "", false);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;

    // A scan that found nothing and could not read `locked/` (a network share that hiccuped).
    let mut report = scanner::ScanReport::default();
    report.errors.push((
        env.root.join("locked"),
        "cannot read folder: timed out".into(),
    ));
    let s = ingest::ingest(
        &env.db,
        &env.library,
        report,
        &env.covers,
        &Default::default(),
        2_000,
    )
    .await
    .unwrap();
    assert_eq!(
        (s.missing, s.items_missing),
        (1, 1),
        "only open/b.epub: {s}"
    );
    assert_eq!(s.errors.len(), 1);
    let files = env.files().await;
    assert_eq!(
        files
            .iter()
            .find(|f| f.path == "locked/a.epub")
            .unwrap()
            .missing_since,
        None
    );
    assert_eq!(
        files
            .iter()
            .find(|f| f.path == "open/b.epub")
            .unwrap()
            .missing_since,
        Some(2_000)
    );
}

#[tokio::test]
async fn an_unavailable_library_folder_changes_nothing() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(&lib.path().join("a.epub"), "A Book", "An Author", "", false);
    let mut env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let before = env.dump().await;

    // The mount point is gone.
    let gone = lib.path().join("not-mounted");
    env.library.root = gone.to_string_lossy().into_owned();
    let err = ingest::scan_library(&env.db, &env.library, &env.covers, &no_age())
        .await
        .unwrap_err();
    assert!(
        matches!(err, ingest::Error::RootUnavailable { .. }),
        "{err}"
    );
    assert_eq!(env.dump().await, before);
}

/// What the server sees when the dataset of a library is not mounted: Docker and TrueNAS leave an
/// empty folder in its place.
#[tokio::test]
async fn an_empty_library_folder_that_had_books_changes_nothing() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(&lib.path().join("a.epub"), "A Book", "An Author", "", false);
    let mut env = Env::new(lib.path()).await;
    let scan =
        async |env: &Env| ingest::scan_library(&env.db, &env.library, &env.covers, &no_age()).await;
    scan(&env).await.unwrap();
    let before = env.dump().await;

    let mount_point = tempfile::tempdir().unwrap();
    let mounted = std::mem::replace(
        &mut env.library.root,
        mount_point.path().to_str().unwrap().to_owned(),
    );
    let err = scan(&env).await.unwrap_err();
    assert!(
        matches!(err, ingest::Error::RootUnavailable { .. }) && err.to_string().contains("empty"),
        "{err}"
    );
    assert_eq!(env.dump().await, before);

    // Mounted again: as if nothing had happened.
    env.library.root = mounted;
    assert!(scan(&env).await.unwrap().is_noop());

    // One book deleted by hand, with something else left in the folder, is still a missing book.
    write_epub(&lib.path().join("b.epub"), "Another", "Author", "", false);
    scan(&env).await.unwrap();
    fs::remove_file(lib.path().join("a.epub")).unwrap();
    assert_eq!(scan(&env).await.unwrap().items_missing, 1);
}

/// A folder that never held a book may be empty.
#[tokio::test]
async fn an_empty_library_folder_without_known_books_is_scanned() {
    let lib = tempfile::tempdir().unwrap();
    let env = Env::new(lib.path()).await;
    let s = ingest::scan_library(&env.db, &env.library, &env.covers, &no_age())
        .await
        .unwrap();
    assert!(s.is_noop(), "{s}");
}

/// The texts of a file go into every list, index and search: they are held to the limits of the
/// editor, and a number that is no position is left out.
#[tokio::test]
async fn what_a_file_says_about_a_book_is_bounded() {
    let lib = tempfile::tempdir().unwrap();
    let long = |c: char, n: usize| c.to_string().repeat(n);
    let extra = format!(
        "<dc:description>{}</dc:description>\
         <meta name=\"calibre:series\" content=\"{}\"/>\
         <meta name=\"calibre:series_index\" content=\"{}\"/>{}",
        long('d', 300_000),
        long('s', 5_000),
        long('9', 400),
        (0..500)
            .map(|n| format!("<dc:creator>Person {n} {}</dc:creator>", long('p', 2_000)))
            .collect::<String>(),
    );
    write_epub(
        &lib.path().join("a.epub"),
        &long('t', 200_000),
        "An Author",
        &extra,
        false,
    );
    let env = Env::new(lib.path()).await;
    let s = env.rescan(1_000).await;
    assert_eq!(s.new_items, 1, "{:?}", s.errors);
    let longest = async |sql: &'static str| -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(env.db.pool())
            .await
            .unwrap()
    };
    assert_eq!(longest("SELECT length(title) FROM works").await, 500);
    assert_eq!(
        longest("SELECT length(description) FROM works").await,
        20_000
    );
    assert_eq!(longest("SELECT MAX(length(name)) FROM series").await, 300);
    assert_eq!(longest("SELECT MAX(length(name)) FROM authors").await, 300);
    assert!(env.count("work_authors").await <= 100);
    let index: Option<f64> = sqlx::query_scalar("SELECT series_index FROM works")
        .fetch_one(env.db.pool())
        .await
        .unwrap();
    assert_eq!(index, None, "not infinity");
    assert!(env.rescan(2_000).await.is_noop());
}

/// Between a new work and its item the process may be killed.
#[tokio::test]
async fn a_work_left_without_files_by_a_stop_half_way_is_removed() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(&lib.path().join("a.epub"), "A Book", "An Author", "", false);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let user = db::users::create(&env.db, "ann", "h", db::UserRole::User)
        .await
        .unwrap()
        .id;
    let mut made = Vec::new();
    for title in ["Half a book", "Rated", "Just being made"] {
        let work = db::works::NewWork {
            title: title.into(),
            ..Default::default()
        };
        made.push(db::works::insert(&env.db, &work).await.unwrap());
    }
    sqlx::query("UPDATE works SET created_at = 1000 WHERE title <> 'Just being made'")
        .execute(env.db.pool())
        .await
        .unwrap();
    let review = db::reviews::NewReview {
        rating_half_stars: Some(8),
        body: String::new(),
    };
    db::reviews::upsert(&env.db, user, made[1], &review, 1_000)
        .await
        .unwrap();

    ingest::purge_missing(&env.db, 0).await.unwrap();
    let left: Vec<String> = sqlx::query_scalar("SELECT title FROM works ORDER BY id")
        .fetch_all(env.db.pool())
        .await
        .unwrap();
    assert_eq!(left, ["A Book", "Rated", "Just being made"]);
}

#[tokio::test]
async fn a_cover_that_cannot_be_stored_is_reported_and_the_item_is_kept() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(&lib.path().join("a.epub"), "A Book", "An Author", "", true);
    let env = Env::new(lib.path()).await;
    let report = scanner::scan_with(std::slice::from_ref(&env.root), &no_age());
    // A config folder that is a file: the cover cannot be written.
    let not_a_folder = lib.path().join("a.epub");
    let sink = ingest::FsCoverSink::new(&not_a_folder);
    let s = ingest::ingest(
        &env.db,
        &env.library,
        report,
        &sink,
        &Default::default(),
        1_000,
    )
    .await
    .unwrap();
    assert_eq!((s.new_items, s.errors.len()), (1, 1), "{s}");
    assert!(s.errors[0].message.contains("cover"));
    assert_eq!(env.count("covers").await, 0);
}

#[tokio::test]
async fn a_cover_file_next_to_the_book_is_stored_as_a_companion_cover() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(
        &lib.path().join("Book/a.epub"),
        "A Book",
        "An Author",
        "",
        false,
    );
    fs::write(lib.path().join("Book/cover.png"), PNG).unwrap();
    let env = Env::new(lib.path()).await;
    let s = env.rescan(1_000).await;
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    let (path, source, w, h): (String, String, Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT path, source, width, height FROM covers")
            .fetch_one(env.db.pool())
            .await
            .unwrap();
    assert_eq!((source.as_str(), w, h), ("companion", Some(1), Some(1)));
    assert!(path.ends_with(".png"));
    assert_eq!(fs::read(env.config.path().join(path)).unwrap(), PNG);
}

#[tokio::test]
async fn purge_missing_deletes_old_missing_items_and_their_works() {
    let lib = tempfile::tempdir().unwrap();
    copy_fixture(ALICE, lib.path(), ALICE);
    copy_fixture(RAVEN_EPUB, lib.path(), RAVEN_EPUB);
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    fs::remove_file(lib.path().join(ALICE)).unwrap();
    env.rescan(2_000).await;

    // Not old enough yet.
    let p = ingest::purge_missing(&env.db, 2_000).await.unwrap();
    assert_eq!((p.items, p.works), (0, 0));
    assert_eq!(env.count("items").await, 2);

    let p = ingest::purge_missing(&env.db, 2_001).await.unwrap();
    assert_eq!((p.items, p.works), (1, 1));
    assert_eq!((env.count("items").await, env.count("works").await), (1, 1));
    assert_eq!(env.count("item_files").await, 1);
    assert_eq!(
        env.count("covers").await,
        1,
        "the cover of the purged work went with it"
    );
    assert!(
        env.rescan(3_000).await.is_noop(),
        "the live item is untouched"
    );
    assert_eq!(ingest::purge_cutoff(100 * 86_400), 70 * 86_400);
}

#[tokio::test]
async fn purge_keeps_a_work_that_still_has_another_item() {
    let lib = tempfile::tempdir().unwrap();
    let isbn = "<dc:identifier>urn:isbn:978-0-306-40615-7</dc:identifier>";
    write_epub(&lib.path().join("a.epub"), "Joined", "Ann", isbn, false);
    write_epub(
        &lib.path().join("b.epub"),
        "Joined Again",
        "Ann",
        isbn,
        false,
    );
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    fs::remove_file(lib.path().join("a.epub")).unwrap();
    env.rescan(2_000).await;
    let p = ingest::purge_missing(&env.db, 10_000).await.unwrap();
    assert_eq!((p.items, p.works), (1, 0));
    assert_eq!((env.count("items").await, env.count("works").await), (1, 1));
}

// --- What the scan did not look at is left alone ---

#[tokio::test]
async fn a_file_still_being_written_is_not_changed_missing_or_moved() {
    let lib = tempfile::tempdir().unwrap();
    for name in ["a.epub", "b.epub"] {
        let path = lib.path().join(name);
        write_epub(&path, name, "Somebody", "", false);
        age(&path);
    }
    let env = Env::new(lib.path()).await;
    env.rescan(1_000).await;
    let before = env.dump().await;

    // a.epub is being replaced by a copy in progress: modified just now, content different.
    write_epub(
        &lib.path().join("a.epub"),
        "Half copied",
        "Somebody",
        "",
        false,
    );
    let default = scanner::ScanOptions::default();
    let s = ingest::scan_library(&env.db, &env.library, &env.covers, &default)
        .await
        .unwrap();
    assert_eq!(s.not_read, 1, "{s}");
    assert_eq!(
        (s.changed, s.missing, s.relocated, s.new_items, s.unchanged),
        (0, 0, 0, 0, 1),
        "{s}"
    );
    assert!(s.is_noop(), "{s}");
    assert_eq!(env.dump().await, before, "nothing was written");

    // A while later it is read, and it is the edit of the same file.
    age(&lib.path().join("a.epub"));
    let s = ingest::scan_library(&env.db, &env.library, &env.covers, &default)
        .await
        .unwrap();
    assert_eq!((s.changed, s.not_read, s.missing), (1, 0, 0), "{s}");
    assert_eq!(env.count("items").await, 2);
}

#[tokio::test]
async fn files_in_a_skipped_folder_are_not_missing_and_not_the_origin_of_a_move() {
    let lib = tempfile::tempdir().unwrap();
    write_epub(&lib.path().join("top.epub"), "Top", "T", "", false);
    write_epub(
        &lib.path().join("d1/d2/d3/deep.epub"),
        "Deep",
        "D",
        "",
        false,
    );
    let env = Env::new(lib.path()).await;
    let s = env.rescan(1_000).await;
    assert_eq!(s.new_items, 2, "{s}");
    let deep_id = env
        .files()
        .await
        .iter()
        .find(|f| f.path == "d1/d2/d3/deep.epub")
        .unwrap()
        .id;

    // The same content appears elsewhere while d3 is too deep to be entered.
    fs::copy(
        lib.path().join("d1/d2/d3/deep.epub"),
        lib.path().join("copy.epub"),
    )
    .unwrap();
    let shallow = scanner::ScanOptions {
        max_depth: 2,
        ..no_age()
    };
    let s = env.rescan_with(2_000, &shallow).await;
    assert_eq!(s.not_read, 1, "{s}");
    assert_eq!(
        (s.missing, s.items_missing, s.relocated, s.new_items),
        (0, 0, 0, 1),
        "the copy is new, deep.epub did not move: {s}"
    );
    let files = env.files().await;
    let deep = files.iter().find(|f| f.id == deep_id).unwrap();
    assert_eq!(
        (deep.path.as_str(), deep.missing_since),
        ("d1/d2/d3/deep.epub", None)
    );
    assert!(files.iter().all(|f| f.missing_since.is_none()));
    assert!(env.items().await.iter().all(|i| i.missing_since.is_none()));

    // Looked at again, everything is where it was.
    let s = env.rescan(3_000).await;
    assert_eq!(
        (s.unchanged, s.relocated, s.missing, s.not_read),
        (3, 0, 0, 0),
        "{s}"
    );
}

// --- Review reasons ---

#[tokio::test]
async fn an_audiobook_with_untagged_files_attached_is_counted_for_review() {
    let lib = tempfile::tempdir().unwrap();
    let env = Env::new(lib.path()).await;
    let file = |name: &str, track| scanner::ScannedFile {
        path: env.root.join("Book").join(name),
        size: 1_000,
        mtime_ns: 0,
        inode: 0,
        fingerprint: format!("v2:mp3:1000-{name}"),
        track: Some(track),
        disc: None,
        duration: Some(std::time::Duration::from_secs(60)),
    };
    let item = scanner::ScannedItem {
        kind: domain::MediaKind::Audio,
        root_path: env.root.clone(),
        path: env.root.join("Book"),
        files: vec![file("01.mp3", 1), file("02.mp3", 2)],
        metadata: scanner::Metadata {
            title: Some("Tagged Book".into()),
            ..Default::default()
        },
        clues: Vec::new(),
        cover: None,
        page_marks: None,
        companion: scanner::Companion::default(),
        needs_review: true,
        review_reasons: vec![scanner::ReviewReason::UntaggedFilesAttached],
    };
    let report = scanner::ScanReport {
        items: vec![item],
        ..Default::default()
    };
    let s = ingest::ingest(
        &env.db,
        &env.library,
        report,
        &env.covers,
        &Default::default(),
        1_000,
    )
    .await
    .unwrap();
    assert_eq!((s.new_items, s.new_files, s.needs_review), (1, 2, 1), "{s}");
    assert!(s.errors.is_empty(), "{:?}", s.errors);
}

// --- The cover sink ---

#[tokio::test]
async fn the_cover_sink_replaces_other_formats_and_the_cached_thumbnail() {
    let lib = tempfile::tempdir().unwrap();
    let env = Env::new(lib.path()).await;
    let work = db::works::insert(
        &env.db,
        &db::works::NewWork {
            title: "W".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let dir = env.config.path().join("covers");
    let data = |mime: &str, bytes: &[u8]| ingest::CoverData {
        mime: mime.into(),
        bytes: bytes.to_vec(),
    };

    let stored = env
        .covers
        .store(&env.db, work, data("image/png", PNG), "embedded")
        .await
        .unwrap();
    assert_eq!(stored.path, format!("covers/{work}.png"));
    assert_eq!((stored.width, stored.height), (Some(1), Some(1)));
    assert_eq!(fs::read(dir.join(format!("{work}.png"))).unwrap(), PNG);
    // The API caches a thumbnail next to the cover; a new cover makes it stale.
    let thumb = db::covers::thumbnail_path(env.config.path(), work);
    fs::write(&thumb, b"old thumbnail").unwrap();

    let mut gif = b"GIF89a".to_vec();
    gif.extend([4, 0, 5, 0]);
    let stored = env
        .covers
        .store(&env.db, work, data("image/gif", &gif), "companion")
        .await
        .unwrap();
    assert_eq!(stored.path, format!("covers/{work}.gif"));
    assert_eq!((stored.width, stored.height), (Some(4), Some(5)));
    let names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        [format!("{work}.gif")],
        "old type, thumbnail and temp files are gone"
    );
    let row = db::covers::get(&env.db, work).await.unwrap().unwrap();
    assert_eq!(
        (row.path, row.source),
        (stored.path, "companion".to_string())
    );

    // The bytes win over a wrong mime type; garbage and a missing work are refused.
    env.covers
        .store(&env.db, work, data("image/jpeg", PNG), "embedded")
        .await
        .unwrap();
    assert!(dir.join(format!("{work}.png")).is_file());
    let err = env
        .covers
        .store(&env.db, work, data("text/plain", b"x"), "embedded")
        .await
        .unwrap_err();
    assert!(matches!(err, ingest::CoverError::Unsupported(_)), "{err}");
    let err = env
        .covers
        .store(&env.db, work + 100, data("image/png", PNG), "embedded")
        .await
        .unwrap_err();
    assert!(matches!(err, ingest::CoverError::Store(_)), "{err}");
}
