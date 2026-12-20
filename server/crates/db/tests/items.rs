use db::items::{self, FileMove, NewItem, NewItemFile};
use db::works::{self, NewWork};
use db::{Db, Error, ItemKind, libraries};

/// The id of the library that most tests use (the first one created).
const LIB: i64 = 1;

async fn new_library(db: &Db) -> i64 {
    libraries::create(db, "Books", "/library", None)
        .await
        .unwrap()
        .id
}

/// A database with one library (id [`LIB`]) and a helper to add works.
async fn new_db() -> Db {
    let db = Db::open_in_memory().await.unwrap();
    assert_eq!(new_library(&db).await, LIB);
    db
}

async fn new_work(db: &Db) -> i64 {
    works::insert(
        db,
        &NewWork {
            title: "W".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

fn file(path: &str, fingerprint: &str, track_no: Option<i64>) -> NewItemFile {
    NewItemFile {
        path: path.into(),
        fingerprint: fingerprint.into(),
        size: 1000,
        track_no,
        duration_s: Some(60.5),
    }
}

fn item(work_id: i64, kind: ItemKind, root: &str, files: Vec<NewItemFile>) -> NewItem {
    NewItem {
        library_id: LIB,
        work_id,
        kind,
        root_path: root.into(),
        duration_s: None,
        pages: None,
        files,
    }
}

#[tokio::test]
async fn insert_and_read_an_item_with_files() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let id = items::insert(
        &db,
        &NewItem {
            duration_s: Some(7200.25),
            pages: None,
            ..item(
                work_id,
                ItemKind::Audio,
                "audiobooks/Dune",
                vec![
                    file("audiobooks/Dune/02.mp3", "f2", Some(2)),
                    file("audiobooks/Dune/01.mp3", "f1", Some(1)),
                    file("audiobooks/Dune/extra.mp3", "f3", None),
                ],
            )
        },
    )
    .await
    .unwrap();

    let got = items::get(&db, id).await.unwrap().unwrap();
    assert_eq!(got.work_id, work_id);
    assert_eq!(got.library_id, LIB);
    assert!(got.updated_at > 0);
    assert_eq!(got.kind, ItemKind::Audio);
    assert_eq!(got.root_path, "audiobooks/Dune");
    assert_eq!(got.duration_s, Some(7200.25));
    assert_eq!(got.pages, None);
    assert!(got.added_at > 0);
    assert_eq!(got.missing_since, None);

    let files = items::files(&db, id).await.unwrap();
    let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "audiobooks/Dune/01.mp3",
            "audiobooks/Dune/02.mp3",
            "audiobooks/Dune/extra.mp3"
        ],
        "play order: by track number, untracked last"
    );
    assert_eq!(files[0].item_id, id);
    assert_eq!(
        files[0].library_id, LIB,
        "files belong to the library of their item"
    );
    assert!(files[0].updated_at > 0);
    assert_eq!(files[0].fingerprint, "f1");
    assert_eq!(files[0].size, 1000);
    assert_eq!(files[0].track_no, Some(1));
    assert_eq!(files[0].duration_s, Some(60.5));
    assert_eq!(files[0].missing_since, None);

    assert_eq!(items::get(&db, id + 1).await.unwrap(), None);
}

#[tokio::test]
async fn items_for_a_work_cover_every_format() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let other = new_work(&db).await;
    let epub = items::insert(
        &db,
        &NewItem {
            pages: Some(300),
            ..item(
                work_id,
                ItemKind::Epub,
                "books/a.epub",
                vec![file("books/a.epub", "e", None)],
            )
        },
    )
    .await
    .unwrap();
    let pdf = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "books/a.pdf",
            vec![file("books/a.pdf", "p", None)],
        ),
    )
    .await
    .unwrap();
    items::insert(
        &db,
        &item(
            other,
            ItemKind::Pdf,
            "books/b.pdf",
            vec![file("books/b.pdf", "q", None)],
        ),
    )
    .await
    .unwrap();

    let found = items::for_work(&db, work_id).await.unwrap();
    assert_eq!(found.iter().map(|i| i.id).collect::<Vec<_>>(), [epub, pdf]);
    assert_eq!(found[0].kind, ItemKind::Epub);
    assert_eq!(found[0].pages, Some(300));
    assert_eq!(found[1].kind, ItemKind::Pdf);
}

#[tokio::test]
async fn find_file_by_path_and_by_fingerprint() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let a = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "b/a.epub",
            vec![file("b/a.epub", "same", None)],
        ),
    )
    .await
    .unwrap();
    let b = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "b/copy/a.epub",
            vec![file("b/copy/a.epub", "same", None)],
        ),
    )
    .await
    .unwrap();
    items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "b/z.pdf",
            vec![file("b/z.pdf", "other", None)],
        ),
    )
    .await
    .unwrap();

    let by_path = items::find_file_by_path(&db, LIB, "b/a.epub")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(by_path.item_id, a);
    assert_eq!(
        items::find_file_by_path(&db, LIB, "b/nope.epub")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        items::find_file_by_path(&db, LIB, "B/A.EPUB")
            .await
            .unwrap(),
        None,
        "paths are case sensitive"
    );

    let same = items::find_files_by_fingerprint(&db, "same").await.unwrap();
    assert_eq!(same.iter().map(|f| f.item_id).collect::<Vec<_>>(), [a, b]);
    assert!(
        items::find_files_by_fingerprint(&db, "unknown")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_duplicate_path_is_a_conflict_and_inserts_nothing() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "b/a.epub",
            vec![file("b/a.epub", "x", None)],
        ),
    )
    .await
    .unwrap();
    let err = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "b/dir",
            vec![
                file("b/dir/1.mp3", "y", Some(1)),
                file("b/a.epub", "z", Some(2)),
            ],
        ),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    assert_eq!(
        items::for_work(&db, work_id).await.unwrap().len(),
        1,
        "rolled back"
    );
    assert_eq!(
        items::find_file_by_path(&db, LIB, "b/dir/1.mp3")
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn an_item_needs_an_existing_work() {
    let db = new_db().await;
    let err = items::insert(&db, &item(404, ItemKind::Pdf, "b/a.pdf", vec![]))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "{err:?}");
}

#[tokio::test]
async fn mark_and_clear_a_missing_file() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "b/d",
            vec![
                file("b/d/1.mp3", "a", Some(1)),
                file("b/d/2.mp3", "b", Some(2)),
            ],
        ),
    )
    .await
    .unwrap();
    let files = items::files(&db, item_id).await.unwrap();

    assert!(
        items::mark_file_missing(&db, files[0].id, 100)
            .await
            .unwrap()
    );
    assert!(
        items::mark_file_missing(&db, files[0].id, 200)
            .await
            .unwrap()
    );
    let after = items::files(&db, item_id).await.unwrap();
    assert_eq!(after[0].missing_since, Some(100), "the first time is kept");
    assert_eq!(after[1].missing_since, None, "other files are untouched");
    assert_eq!(
        items::get(&db, item_id)
            .await
            .unwrap()
            .unwrap()
            .missing_since,
        None
    );

    assert!(
        items::clear_file_missing(&db, files[0].id, 300)
            .await
            .unwrap()
    );
    assert_eq!(
        items::files(&db, item_id).await.unwrap()[0].missing_since,
        None
    );

    assert!(!items::mark_file_missing(&db, 9999, 1).await.unwrap());
    assert!(!items::clear_file_missing(&db, 9999, 1).await.unwrap());
}

#[tokio::test]
async fn mark_and_clear_a_missing_item_covers_its_files() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "b/d",
            vec![
                file("b/d/1.mp3", "a", Some(1)),
                file("b/d/2.mp3", "b", Some(2)),
            ],
        ),
    )
    .await
    .unwrap();
    let other = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "b/e.epub",
            vec![file("b/e.epub", "c", None)],
        ),
    )
    .await
    .unwrap();
    let files = items::files(&db, item_id).await.unwrap();
    items::mark_file_missing(&db, files[0].id, 50)
        .await
        .unwrap();

    assert!(items::mark_item_missing(&db, item_id, 100).await.unwrap());
    assert_eq!(
        items::get(&db, item_id)
            .await
            .unwrap()
            .unwrap()
            .missing_since,
        Some(100)
    );
    let marked = items::files(&db, item_id).await.unwrap();
    assert_eq!(marked[0].missing_since, Some(50), "earlier marks are kept");
    assert_eq!(marked[1].missing_since, Some(100));
    assert_eq!(
        items::get(&db, other).await.unwrap().unwrap().missing_since,
        None
    );
    assert_eq!(
        items::files(&db, other).await.unwrap()[0].missing_since,
        None
    );

    assert!(items::clear_item_missing(&db, item_id, 400).await.unwrap());
    assert_eq!(
        items::get(&db, item_id)
            .await
            .unwrap()
            .unwrap()
            .missing_since,
        None
    );
    assert!(
        items::files(&db, item_id)
            .await
            .unwrap()
            .iter()
            .all(|f| f.missing_since.is_none())
    );

    assert!(!items::mark_item_missing(&db, 9999, 1).await.unwrap());
    assert!(!items::clear_item_missing(&db, 9999, 1).await.unwrap());
}

#[tokio::test]
async fn missing_files_are_still_found_by_fingerprint() {
    // The scanner relies on this to recognise a file that was moved.
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "old/a.pdf",
            vec![file("old/a.pdf", "fp", None)],
        ),
    )
    .await
    .unwrap();
    items::mark_item_missing(&db, item_id, 10).await.unwrap();
    let found = items::find_files_by_fingerprint(&db, "fp").await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].missing_since, Some(10));
}

// --- paths: libraries, missing files and moves -------------------------------------------------

#[tokio::test]
async fn a_missing_file_does_not_block_its_path() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let old = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "b/a.epub",
            vec![file("b/a.epub", "old-fp", None)],
        ),
    )
    .await
    .unwrap();
    items::mark_item_missing(&db, old, 100).await.unwrap();

    // A different book is dropped at the same path.
    let new = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "b/a.epub",
            vec![file("b/a.epub", "new-fp", None)],
        ),
    )
    .await
    .unwrap();

    let at_path = items::find_file_by_path(&db, LIB, "b/a.epub")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        at_path.item_id, new,
        "the path belongs to the file that is there"
    );
    assert_eq!(at_path.fingerprint, "new-fp");
    let old_file = items::find_files_by_fingerprint(&db, "old-fp")
        .await
        .unwrap();
    assert_eq!(
        old_file.len(),
        1,
        "the missing file is kept, found by fingerprint"
    );
    assert_eq!(old_file[0].path, "b/a.epub");
    assert_eq!(old_file[0].missing_since, Some(100));

    // A second file that is not missing at the same path is still refused.
    let err = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "b/a.epub",
            vec![file("b/a.epub", "third", None)],
        ),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");

    // The old file cannot come back to a path that is taken again...
    let err = items::clear_item_missing(&db, old, 200).await.unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    let old_file_id = old_file[0].id;
    let err = items::clear_file_missing(&db, old_file_id, 200)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    assert_eq!(
        items::files(&db, old).await.unwrap()[0].missing_since,
        Some(100),
        "the failed clear changed nothing"
    );
    // ...but it can come back at another one.
    assert!(
        items::relocate_file(&db, old_file_id, "b/renamed.epub", 300)
            .await
            .unwrap()
    );
    let back = items::files(&db, old).await.unwrap();
    assert_eq!(back[0].path, "b/renamed.epub");
    assert_eq!(back[0].missing_since, None);
}

#[tokio::test]
async fn several_missing_files_can_share_a_path() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    for fp in ["v1", "v2", "v3"] {
        let id = items::insert(
            &db,
            &item(
                work_id,
                ItemKind::Pdf,
                "b/a.pdf",
                vec![file("b/a.pdf", fp, None)],
            ),
        )
        .await
        .unwrap();
        items::mark_item_missing(&db, id, 10).await.unwrap();
    }
    let live = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "b/a.pdf",
            vec![file("b/a.pdf", "v4", None)],
        ),
    )
    .await
    .unwrap();
    let found = items::find_file_by_path(&db, LIB, "b/a.pdf")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.item_id, live);
}

#[tokio::test]
async fn the_same_relative_path_may_exist_in_two_libraries() {
    let db = new_db().await;
    let other = libraries::create(&db, "Audio", "/audio", None)
        .await
        .unwrap()
        .id;
    let work_id = new_work(&db).await;
    let a = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "x.pdf",
            vec![file("x.pdf", "a", None)],
        ),
    )
    .await
    .unwrap();
    let b = items::insert(
        &db,
        &NewItem {
            library_id: other,
            ..item(
                work_id,
                ItemKind::Pdf,
                "x.pdf",
                vec![file("x.pdf", "b", None)],
            )
        },
    )
    .await
    .unwrap();
    assert_eq!(
        items::find_file_by_path(&db, LIB, "x.pdf")
            .await
            .unwrap()
            .unwrap()
            .item_id,
        a
    );
    let in_other = items::find_file_by_path(&db, other, "x.pdf")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(in_other.item_id, b);
    assert_eq!(in_other.library_id, other);
}

#[tokio::test]
async fn paths_must_be_relative_and_the_library_must_exist() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let err = items::insert(&db, &item(work_id, ItemKind::Pdf, "/abs/a.pdf", vec![]))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "absolute root_path: {err:?}");
    let err = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "a.pdf",
            vec![file("/abs/a.pdf", "x", None)],
        ),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "absolute file path: {err:?}");
    assert!(items::for_work(&db, work_id).await.unwrap().is_empty());

    let err = items::insert(
        &db,
        &NewItem {
            library_id: 999,
            ..item(work_id, ItemKind::Pdf, "a.pdf", vec![])
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "unknown library: {err:?}");
}

#[tokio::test]
async fn two_files_can_swap_names_in_one_transaction() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "d",
            vec![
                file("d/1.mp3", "one", Some(1)),
                file("d/2.mp3", "two", Some(2)),
            ],
        ),
    )
    .await
    .unwrap();
    let before = items::files(&db, item_id).await.unwrap();
    let (one, two) = (before[0].id, before[1].id);

    let moved = items::relocate_files(
        &db,
        &[
            FileMove {
                file_id: one,
                path: "d/2.mp3".into(),
            },
            FileMove {
                file_id: two,
                path: "d/1.mp3".into(),
            },
        ],
        500,
    )
    .await
    .unwrap();
    assert_eq!(moved, 2);

    let a = items::find_file_by_path(&db, LIB, "d/2.mp3")
        .await
        .unwrap()
        .unwrap();
    let b = items::find_file_by_path(&db, LIB, "d/1.mp3")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((a.id, a.fingerprint.as_str()), (one, "one"));
    assert_eq!((b.id, b.fingerprint.as_str()), (two, "two"));
    assert_eq!(a.updated_at, 500);
    assert_eq!(b.updated_at, 500);
}

#[tokio::test]
async fn relocating_clears_the_missing_mark_and_rotates_paths() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "d",
            vec![
                file("d/a.mp3", "a", None),
                file("d/b.mp3", "b", None),
                file("d/c.mp3", "c", None),
            ],
        ),
    )
    .await
    .unwrap();
    let ids: Vec<i64> = items::files(&db, item_id)
        .await
        .unwrap()
        .iter()
        .map(|f| f.id)
        .collect();
    items::mark_item_missing(&db, item_id, 10).await.unwrap();

    // a -> b, b -> c, c -> a, and a folder rename on top.
    let paths = ["e/b.mp3", "e/c.mp3", "e/a.mp3"];
    let moves: Vec<_> = ids
        .iter()
        .zip(paths)
        .map(|(id, p)| FileMove {
            file_id: *id,
            path: p.into(),
        })
        .collect();
    assert_eq!(items::relocate_files(&db, &moves, 99).await.unwrap(), 3);
    assert!(items::set_root_path(&db, item_id, "e", 99).await.unwrap());

    let after = items::files(&db, item_id).await.unwrap();
    assert!(after.iter().all(|f| f.missing_since.is_none()));
    let by_id = |id: i64| after.iter().find(|f| f.id == id).unwrap().path.clone();
    assert_eq!(by_id(ids[0]), "e/b.mp3");
    assert_eq!(by_id(ids[2]), "e/a.mp3");
    assert_eq!(
        items::get(&db, item_id).await.unwrap().unwrap().root_path,
        "e"
    );
    assert!(!items::set_root_path(&db, 9999, "x", 1).await.unwrap());
}

#[tokio::test]
async fn a_clashing_relocation_changes_nothing() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let a = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "a.pdf",
            vec![file("a.pdf", "a", None)],
        ),
    )
    .await
    .unwrap();
    items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "b.pdf",
            vec![file("b.pdf", "b", None)],
        ),
    )
    .await
    .unwrap();
    items::mark_item_missing(&db, a, 5).await.unwrap();
    let a_file = items::files(&db, a).await.unwrap()[0].id;

    let err = items::relocate_file(&db, a_file, "b.pdf", 50)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    let still = items::files(&db, a).await.unwrap();
    assert_eq!(still[0].path, "a.pdf");
    assert_eq!(
        still[0].missing_since,
        Some(5),
        "rolled back, still missing"
    );
    assert_eq!(still[0].updated_at, 5);

    assert!(
        !items::relocate_file(&db, 9999, "z.pdf", 1).await.unwrap(),
        "unknown file"
    );
}

#[tokio::test]
async fn a_file_cannot_name_another_library_than_its_item() {
    let db = new_db().await;
    let other = libraries::create(&db, "Other", "/other", None)
        .await
        .unwrap()
        .id;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "a.pdf",
            vec![file("a.pdf", "a", None)],
        ),
    )
    .await
    .unwrap();
    let err = sqlx::query(
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (?, ?, 'x', 'f', 1)",
    )
    .bind(item_id)
    .bind(other)
    .execute(db.pool())
    .await
    .unwrap_err();
    assert!(
        err.as_database_error()
            .is_some_and(|e| e.is_foreign_key_violation()),
        "{err}"
    );
}

// --- works: moving items ------------------------------------------------------------------------

async fn work_updated_at(db: &Db, id: i64) -> i64 {
    works::get(db, id).await.unwrap().unwrap().work.updated_at
}

#[tokio::test]
async fn deleting_a_work_with_items_fails_until_the_items_are_moved() {
    let db = new_db().await;
    let from = new_work(&db).await;
    let to = new_work(&db).await;
    let epub = items::insert(
        &db,
        &item(
            from,
            ItemKind::Epub,
            "a.epub",
            vec![file("a.epub", "e", None)],
        ),
    )
    .await
    .unwrap();
    let pdf = items::insert(
        &db,
        &item(from, ItemKind::Pdf, "a.pdf", vec![file("a.pdf", "p", None)]),
    )
    .await
    .unwrap();

    let err = works::delete(&db, from).await.unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "{err:?}");
    assert_eq!(items::for_work(&db, from).await.unwrap().len(), 2);
    assert!(works::get(&db, from).await.unwrap().is_some());

    assert_eq!(
        items::move_all_to_work(&db, from, to, 1_000).await.unwrap(),
        2
    );
    let moved = items::for_work(&db, to).await.unwrap();
    assert_eq!(moved.iter().map(|i| i.id).collect::<Vec<_>>(), [epub, pdf]);
    assert!(moved.iter().all(|i| i.updated_at == 1_000));
    assert_eq!(
        items::files(&db, epub).await.unwrap().len(),
        1,
        "files go along"
    );

    assert!(works::delete(&db, from).await.unwrap());
    assert_eq!(works::get(&db, from).await.unwrap(), None);
    assert!(!works::delete(&db, from).await.unwrap(), "already gone");
    assert_eq!(
        items::for_work(&db, to).await.unwrap().len(),
        2,
        "items survive"
    );
}

#[tokio::test]
async fn moving_items_touches_both_works() {
    let db = new_db().await;
    let a = new_work(&db).await;
    let b = new_work(&db).await;
    let c = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(a, ItemKind::Epub, "a.epub", vec![file("a.epub", "e", None)]),
    )
    .await
    .unwrap();
    let before = work_updated_at(&db, c).await;

    assert!(items::move_to_work(&db, item_id, b, 2_000).await.unwrap());
    let got = items::get(&db, item_id).await.unwrap().unwrap();
    assert_eq!((got.work_id, got.updated_at), (b, 2_000));
    assert_eq!(work_updated_at(&db, a).await, 2_000);
    assert_eq!(work_updated_at(&db, b).await, 2_000);
    assert_eq!(
        work_updated_at(&db, c).await,
        before,
        "other works are untouched"
    );

    assert!(!items::move_to_work(&db, 9999, b, 1).await.unwrap());
    let err = items::move_to_work(&db, item_id, 9999, 3_000)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "{err:?}");
    assert_eq!(
        items::get(&db, item_id).await.unwrap().unwrap().work_id,
        b,
        "a failed move changes nothing"
    );

    // Merging into itself and moving from an empty work do nothing.
    assert_eq!(items::move_all_to_work(&db, b, b, 4_000).await.unwrap(), 0);
    assert_eq!(items::move_all_to_work(&db, c, a, 4_000).await.unwrap(), 0);
    assert_eq!(work_updated_at(&db, a).await, 2_000);
}

// --- updated_at ---------------------------------------------------------------------------------

#[tokio::test]
async fn every_change_to_an_item_or_file_sets_updated_at() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "d",
            vec![file("d/1.mp3", "a", Some(1)), file("d/2.mp3", "b", Some(2))],
        ),
    )
    .await
    .unwrap();
    let file_ids: Vec<i64> = items::files(&db, item_id)
        .await
        .unwrap()
        .iter()
        .map(|f| f.id)
        .collect();

    async fn times(db: &Db, item_id: i64) -> (i64, Vec<i64>) {
        let item = items::get(db, item_id).await.unwrap().unwrap().updated_at;
        let files = items::files(db, item_id)
            .await
            .unwrap()
            .iter()
            .map(|f| f.updated_at)
            .collect();
        (item, files)
    }
    // Start from a known value so the test does not depend on the clock.
    sqlx::query("UPDATE items SET updated_at = 1")
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE item_files SET updated_at = 1")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(times(&db, item_id).await, (1, vec![1, 1]));

    items::mark_file_missing(&db, file_ids[0], 10)
        .await
        .unwrap();
    assert_eq!(
        times(&db, item_id).await,
        (1, vec![10, 1]),
        "mark_file_missing"
    );
    items::mark_file_missing(&db, file_ids[0], 11)
        .await
        .unwrap();
    assert_eq!(
        times(&db, item_id).await,
        (1, vec![10, 1]),
        "no change, no new stamp"
    );

    items::clear_file_missing(&db, file_ids[0], 20)
        .await
        .unwrap();
    assert_eq!(
        times(&db, item_id).await,
        (1, vec![20, 1]),
        "clear_file_missing"
    );

    items::mark_item_missing(&db, item_id, 30).await.unwrap();
    assert_eq!(
        times(&db, item_id).await,
        (30, vec![30, 30]),
        "mark_item_missing"
    );

    items::clear_item_missing(&db, item_id, 40).await.unwrap();
    assert_eq!(
        times(&db, item_id).await,
        (40, vec![40, 40]),
        "clear_item_missing"
    );

    items::relocate_file(&db, file_ids[1], "d/9.mp3", 50)
        .await
        .unwrap();
    assert_eq!(
        times(&db, item_id).await,
        (40, vec![40, 50]),
        "relocate_file"
    );

    items::set_root_path(&db, item_id, "d2", 60).await.unwrap();
    assert_eq!(times(&db, item_id).await.0, 60, "set_root_path");
}

#[tokio::test]
async fn get_file_and_file_count() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "a",
            vec![
                file("a/1.mp3", "f1", Some(1)),
                file("a/2.mp3", "f2", Some(2)),
            ],
        ),
    )
    .await
    .unwrap();
    let files = items::files(&db, item_id).await.unwrap();
    assert_eq!(
        items::get_file(&db, files[1].id).await.unwrap(),
        Some(files[1].clone())
    );
    assert_eq!(items::get_file(&db, 9999).await.unwrap(), None);
    assert_eq!(items::file_count(&db, item_id).await.unwrap(), 2);
    items::mark_item_missing(&db, item_id, 3).await.unwrap();
    assert_eq!(
        items::file_count(&db, item_id).await.unwrap(),
        2,
        "missing files count"
    );
    assert_eq!(items::file_count(&db, 9999).await.unwrap(), 0);
}
