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

// --- The queries of the ingest step ---

#[tokio::test]
async fn library_files_lists_every_file_with_the_state_of_its_item() {
    let db = new_db().await;
    let other_lib = libraries::create(&db, "Other", "/other", None)
        .await
        .unwrap()
        .id;
    let work = new_work(&db).await;
    let a = items::insert(
        &db,
        &item(
            work,
            ItemKind::Epub,
            "a.epub",
            vec![file("a.epub", "fa", None)],
        ),
    )
    .await
    .unwrap();
    let b = items::insert(
        &db,
        &item(
            work,
            ItemKind::Audio,
            "book",
            vec![
                file("book/1.mp3", "f1", Some(1)),
                file("book/2.mp3", "f2", Some(2)),
            ],
        ),
    )
    .await
    .unwrap();
    let mut elsewhere = item(
        work,
        ItemKind::Epub,
        "x.epub",
        vec![file("x.epub", "fx", None)],
    );
    elsewhere.library_id = other_lib;
    items::insert(&db, &elsewhere).await.unwrap();

    items::mark_file_missing(&db, items::files(&db, b).await.unwrap()[1].id, 77)
        .await
        .unwrap();
    items::mark_item_missing(&db, a, 55).await.unwrap();

    let rows = items::library_files(&db, LIB).await.unwrap();
    let shown: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.item_id,
                r.path.as_str(),
                r.fingerprint.as_str(),
                r.missing_since,
                r.item_root_path.as_str(),
                r.item_missing_since,
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (a, "a.epub", "fa", Some(55), "a.epub", Some(55)),
            (b, "book/1.mp3", "f1", None, "book", None),
            (b, "book/2.mp3", "f2", Some(77), "book", None),
        ],
        "the other library's file is not listed; ids ascend"
    );
    assert!(items::library_files(&db, 999).await.unwrap().is_empty());
}

#[tokio::test]
async fn live_file_count_ignores_missing_files() {
    let db = new_db().await;
    let work = new_work(&db).await;
    let id = items::insert(
        &db,
        &item(
            work,
            ItemKind::Audio,
            "book",
            vec![
                file("book/1.mp3", "f1", Some(1)),
                file("book/2.mp3", "f2", Some(2)),
            ],
        ),
    )
    .await
    .unwrap();
    assert_eq!(items::live_file_count(&db, id).await.unwrap(), 2);
    let files = items::files(&db, id).await.unwrap();
    items::mark_file_missing(&db, files[0].id, 10)
        .await
        .unwrap();
    assert_eq!(items::live_file_count(&db, id).await.unwrap(), 1);
    items::mark_file_missing(&db, files[1].id, 10)
        .await
        .unwrap();
    assert_eq!(items::live_file_count(&db, id).await.unwrap(), 0);
    assert_eq!(items::live_file_count(&db, 999).await.unwrap(), 0);
}

#[tokio::test]
async fn clear_item_missing_mark_leaves_the_files_alone() {
    let db = new_db().await;
    let work = new_work(&db).await;
    let id = items::insert(
        &db,
        &item(
            work,
            ItemKind::Epub,
            "a.epub",
            vec![file("a.epub", "fa", None)],
        ),
    )
    .await
    .unwrap();

    // Not missing: nothing changes, not even `updated_at`.
    items::clear_item_missing_mark(&db, id, 500).await.unwrap();
    let before = items::get(&db, id).await.unwrap().unwrap();
    assert_ne!(before.updated_at, 500);

    items::mark_item_missing(&db, id, 100).await.unwrap();
    items::clear_item_missing_mark(&db, id, 200).await.unwrap();
    let item_row = items::get(&db, id).await.unwrap().unwrap();
    assert_eq!((item_row.missing_since, item_row.updated_at), (None, 200));
    assert_eq!(
        items::files(&db, id).await.unwrap()[0].missing_since,
        Some(100),
        "the file keeps its mark: relocate_files or clear_file_missing clear that"
    );
}

#[tokio::test]
async fn add_files_appends_to_an_item_in_one_transaction() {
    let db = new_db().await;
    let work = new_work(&db).await;
    let id = items::insert(
        &db,
        &item(
            work,
            ItemKind::Audio,
            "book",
            vec![file("book/1.mp3", "f1", Some(1))],
        ),
    )
    .await
    .unwrap();

    items::add_files(
        &db,
        id,
        LIB,
        &[
            file("book/2.mp3", "f2", Some(2)),
            file("book/3.mp3", "f3", Some(3)),
        ],
        900,
    )
    .await
    .unwrap();
    let files = items::files(&db, id).await.unwrap();
    assert_eq!(
        files
            .iter()
            .map(|f| (f.path.as_str(), f.track_no, f.library_id, f.updated_at))
            .collect::<Vec<_>>(),
        [
            ("book/1.mp3", Some(1), LIB, files[0].updated_at),
            ("book/2.mp3", Some(2), LIB, 900),
            ("book/3.mp3", Some(3), LIB, 900),
        ]
    );
    assert_eq!(files[1].size, 1000);
    assert_eq!(files[1].duration_s, Some(60.5));
    assert_eq!(items::get(&db, id).await.unwrap().unwrap().updated_at, 900);

    // A taken path fails the whole batch: the new file before it is not kept either.
    let err = items::add_files(
        &db,
        id,
        LIB,
        &[
            file("book/4.mp3", "f4", Some(4)),
            file("book/1.mp3", "f9", None),
        ],
        950,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    assert_eq!(items::file_count(&db, id).await.unwrap(), 3);
    assert_eq!(items::get(&db, id).await.unwrap().unwrap().updated_at, 900);
}

#[tokio::test]
async fn update_file_content_keeps_the_row_and_the_path() {
    let db = new_db().await;
    let work = new_work(&db).await;
    let id = items::insert(
        &db,
        &item(
            work,
            ItemKind::Audio,
            "b.mp3",
            vec![file("b.mp3", "old", Some(1))],
        ),
    )
    .await
    .unwrap();
    let before = items::files(&db, id).await.unwrap().remove(0);

    let mut edited = file("ignored/path.mp3", "new", Some(7));
    edited.size = 4321;
    edited.duration_s = None;
    items::update_file_content(&db, before.id, &edited, 600)
        .await
        .unwrap();

    let after = items::get_file(&db, before.id).await.unwrap().unwrap();
    assert_eq!(after.id, before.id);
    assert_eq!(after.item_id, id);
    assert_eq!(after.path, "b.mp3", "only the content changes");
    assert_eq!(
        (
            after.fingerprint.as_str(),
            after.size,
            after.track_no,
            after.duration_s,
            after.updated_at
        ),
        ("new", 4321, Some(7), None, 600)
    );
    assert_eq!(
        items::find_files_by_fingerprint(&db, "new")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        items::find_files_by_fingerprint(&db, "old")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn insert_chapters_numbers_them_in_order() {
    let db = new_db().await;
    let work = new_work(&db).await;
    let id = items::insert(
        &db,
        &item(
            work,
            ItemKind::Audio,
            "b.m4b",
            vec![file("b.m4b", "fb", Some(1))],
        ),
    )
    .await
    .unwrap();
    items::insert_chapters(&db, id, &[]).await.unwrap();
    items::insert_chapters(
        &db,
        id,
        &[
            ("One".into(), 0.0),
            ("Two".into(), 61.5),
            ("Three".into(), 120.0),
        ],
    )
    .await
    .unwrap();
    let rows: Vec<(i64, String, f64)> = sqlx::query_as(
        "SELECT position, title, start_s FROM chapters WHERE item_id = ? ORDER BY position",
    )
    .bind(id)
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            (0, "One".to_string(), 0.0),
            (1, "Two".to_string(), 61.5),
            (2, "Three".to_string(), 120.0)
        ]
    );

    // The same positions again break the unique key and nothing of the second batch stays.
    let err = items::insert_chapters(&db, id, &[("Four".into(), 5.0)])
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM chapters")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(n, 3);
}

#[tokio::test]
async fn purge_missing_deletes_old_missing_items_and_orphaned_works() {
    let db = new_db().await;
    let mk = |path: &str, fp: &str| item(0, ItemKind::Epub, path, vec![file(path, fp, None)]);
    // Four works: old-missing (purged), recent-missing, present, and one with a purged item
    // plus a present one (kept).
    let (w_old, w_recent, w_live, w_mixed) = (
        new_work(&db).await,
        new_work(&db).await,
        new_work(&db).await,
        new_work(&db).await,
    );
    let mut ids = Vec::new();
    for (w, path) in [
        (w_old, "old.epub"),
        (w_recent, "recent.epub"),
        (w_live, "live.epub"),
        (w_mixed, "mixed-gone.epub"),
        (w_mixed, "mixed-here.epub"),
    ] {
        let mut new = mk(path, path);
        new.work_id = w;
        ids.push(items::insert(&db, &new).await.unwrap());
    }
    items::insert_chapters(&db, ids[0], &[("C".into(), 1.0)])
        .await
        .unwrap();
    items::mark_item_missing(&db, ids[0], 100).await.unwrap();
    items::mark_item_missing(&db, ids[1], 900).await.unwrap();
    items::mark_item_missing(&db, ids[3], 100).await.unwrap();
    // An item marked missing whose file came back is never purged.
    let mut sneaky = mk("sneaky.epub", "sneaky");
    sneaky.work_id = w_live;
    let sneaky_id = items::insert(&db, &sneaky).await.unwrap();
    items::mark_item_missing(&db, sneaky_id, 100).await.unwrap();
    let sneaky_file = items::files(&db, sneaky_id).await.unwrap()[0].id;
    items::clear_file_missing(&db, sneaky_file, 150)
        .await
        .unwrap();

    assert_eq!(
        items::purge_missing(&db, 100).await.unwrap(),
        items::Purged { items: 0, works: 0 },
        "the cutoff is exclusive"
    );
    let purged = items::purge_missing(&db, 500).await.unwrap();
    assert_eq!(purged, items::Purged { items: 2, works: 1 });

    assert!(items::get(&db, ids[0]).await.unwrap().is_none());
    assert!(items::get(&db, ids[3]).await.unwrap().is_none());
    assert!(items::get(&db, ids[1]).await.unwrap().is_some());
    assert!(items::get(&db, sneaky_id).await.unwrap().is_some());
    assert!(works::get(&db, w_old).await.unwrap().is_none());
    assert!(works::get(&db, w_mixed).await.unwrap().is_some());
    assert!(works::get(&db, w_recent).await.unwrap().is_some());
    let (files, chapters): (i64, i64) =
        sqlx::query_as("SELECT (SELECT COUNT(*) FROM item_files), (SELECT COUNT(*) FROM chapters)")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(
        (files, chapters),
        (4, 0),
        "files and chapters go with their item"
    );

    assert_eq!(
        items::purge_missing(&db, 500).await.unwrap(),
        items::Purged::default()
    );
}

#[tokio::test]
async fn set_pages_changes_the_count_and_only_touches_updated_at_when_it_differs() {
    let db = new_db().await;
    let work = new_work(&db).await;
    let item = items::insert(
        &db,
        &NewItem {
            library_id: LIB,
            work_id: work,
            kind: ItemKind::Comic,
            root_path: "a.cbz".into(),
            duration_s: None,
            pages: Some(10),
            files: vec![file("a.cbz", "fp", None)],
        },
    )
    .await
    .unwrap();
    let before = items::get(&db, item).await.unwrap().unwrap();
    assert_eq!((before.kind, before.pages), (ItemKind::Comic, Some(10)));

    items::set_pages(&db, item, 10, before.updated_at + 100)
        .await
        .unwrap();
    let same = items::get(&db, item).await.unwrap().unwrap();
    assert_eq!(
        same.updated_at, before.updated_at,
        "same count: nothing written"
    );

    items::set_pages(&db, item, 12, before.updated_at + 100)
        .await
        .unwrap();
    let changed = items::get(&db, item).await.unwrap().unwrap();
    assert_eq!(
        (changed.pages, changed.updated_at),
        (Some(12), before.updated_at + 100)
    );
    items::set_pages(&db, 999, 1, 1).await.unwrap();
}

#[tokio::test]
async fn a_file_is_found_by_its_fingerprint_while_it_is_on_disk_and_visible() {
    let db = new_db().await;
    let work_id = new_work(&db).await;
    let files = vec![
        file("b/a.mp3", "fa", Some(1)),
        file("b/b.mp3", "fb", Some(2)),
    ];
    let item_id = items::insert(&db, &item(work_id, ItemKind::Audio, "b", files))
        .await
        .unwrap();
    let stored = items::files(&db, item_id).await.unwrap();
    let all = db::access::Access::unrestricted(1);

    let found = items::find_visible_by_fingerprint(&db, &all, "fb").await;
    assert_eq!(found.unwrap(), Some((stored[1].id, item_id, 1000)));
    let none = items::find_visible_by_fingerprint(&db, &all, "nope").await;
    assert_eq!(none.unwrap(), None);
    let mut nothing = db::access::Access::unrestricted(1);
    nothing.libraries = Some(vec![]);
    let hidden = items::find_visible_by_fingerprint(&db, &nothing, "fb").await;
    assert_eq!(hidden.unwrap(), None, "a library the user may not use");

    items::mark_file_missing(&db, stored[1].id, 100)
        .await
        .unwrap();
    let gone = items::find_visible_by_fingerprint(&db, &all, "fb").await;
    assert_eq!(gone.unwrap(), None, "the file is not on disk");
}
