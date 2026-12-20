use db::items::{self, NewItem, NewItemFile};
use db::works::{self, NewWork};
use db::{Db, Error, ItemKind};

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
    let db = Db::open_in_memory().await.unwrap();
    let work_id = new_work(&db).await;
    let id = items::insert(
        &db,
        &NewItem {
            duration_s: Some(7200.25),
            pages: None,
            ..item(
                work_id,
                ItemKind::Audio,
                "/audiobooks/Dune",
                vec![
                    file("/audiobooks/Dune/02.mp3", "f2", Some(2)),
                    file("/audiobooks/Dune/01.mp3", "f1", Some(1)),
                    file("/audiobooks/Dune/extra.mp3", "f3", None),
                ],
            )
        },
    )
    .await
    .unwrap();

    let got = items::get(&db, id).await.unwrap().unwrap();
    assert_eq!(got.work_id, work_id);
    assert_eq!(got.kind, ItemKind::Audio);
    assert_eq!(got.root_path, "/audiobooks/Dune");
    assert_eq!(got.duration_s, Some(7200.25));
    assert_eq!(got.pages, None);
    assert!(got.added_at > 0);
    assert_eq!(got.missing_since, None);

    let files = items::files(&db, id).await.unwrap();
    let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/audiobooks/Dune/01.mp3",
            "/audiobooks/Dune/02.mp3",
            "/audiobooks/Dune/extra.mp3"
        ],
        "play order: by track number, untracked last"
    );
    assert_eq!(files[0].item_id, id);
    assert_eq!(files[0].fingerprint, "f1");
    assert_eq!(files[0].size, 1000);
    assert_eq!(files[0].track_no, Some(1));
    assert_eq!(files[0].duration_s, Some(60.5));
    assert_eq!(files[0].missing_since, None);

    assert_eq!(items::get(&db, id + 1).await.unwrap(), None);
}

#[tokio::test]
async fn items_for_a_work_cover_every_format() {
    let db = Db::open_in_memory().await.unwrap();
    let work_id = new_work(&db).await;
    let other = new_work(&db).await;
    let epub = items::insert(
        &db,
        &NewItem {
            pages: Some(300),
            ..item(
                work_id,
                ItemKind::Epub,
                "/books/a.epub",
                vec![file("/books/a.epub", "e", None)],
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
            "/books/a.pdf",
            vec![file("/books/a.pdf", "p", None)],
        ),
    )
    .await
    .unwrap();
    items::insert(
        &db,
        &item(
            other,
            ItemKind::Pdf,
            "/books/b.pdf",
            vec![file("/books/b.pdf", "q", None)],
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
    let db = Db::open_in_memory().await.unwrap();
    let work_id = new_work(&db).await;
    let a = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "/b/a.epub",
            vec![file("/b/a.epub", "same", None)],
        ),
    )
    .await
    .unwrap();
    let b = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "/b/copy/a.epub",
            vec![file("/b/copy/a.epub", "same", None)],
        ),
    )
    .await
    .unwrap();
    items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "/b/z.pdf",
            vec![file("/b/z.pdf", "other", None)],
        ),
    )
    .await
    .unwrap();

    let by_path = items::find_file_by_path(&db, "/b/a.epub")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(by_path.item_id, a);
    assert_eq!(
        items::find_file_by_path(&db, "/b/nope.epub").await.unwrap(),
        None
    );
    assert_eq!(
        items::find_file_by_path(&db, "/B/A.EPUB").await.unwrap(),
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
    let db = Db::open_in_memory().await.unwrap();
    let work_id = new_work(&db).await;
    items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Epub,
            "/b/a.epub",
            vec![file("/b/a.epub", "x", None)],
        ),
    )
    .await
    .unwrap();
    let err = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "/b/dir",
            vec![
                file("/b/dir/1.mp3", "y", Some(1)),
                file("/b/a.epub", "z", Some(2)),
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
        items::find_file_by_path(&db, "/b/dir/1.mp3").await.unwrap(),
        None
    );
}

#[tokio::test]
async fn an_item_needs_an_existing_work() {
    let db = Db::open_in_memory().await.unwrap();
    let err = items::insert(&db, &item(404, ItemKind::Pdf, "/b/a.pdf", vec![]))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "{err:?}");
}

#[tokio::test]
async fn mark_and_clear_a_missing_file() {
    let db = Db::open_in_memory().await.unwrap();
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "/b/d",
            vec![
                file("/b/d/1.mp3", "a", Some(1)),
                file("/b/d/2.mp3", "b", Some(2)),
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

    assert!(items::clear_file_missing(&db, files[0].id).await.unwrap());
    assert_eq!(
        items::files(&db, item_id).await.unwrap()[0].missing_since,
        None
    );

    assert!(!items::mark_file_missing(&db, 9999, 1).await.unwrap());
    assert!(!items::clear_file_missing(&db, 9999).await.unwrap());
}

#[tokio::test]
async fn mark_and_clear_a_missing_item_covers_its_files() {
    let db = Db::open_in_memory().await.unwrap();
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Audio,
            "/b/d",
            vec![
                file("/b/d/1.mp3", "a", Some(1)),
                file("/b/d/2.mp3", "b", Some(2)),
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
            "/b/e.epub",
            vec![file("/b/e.epub", "c", None)],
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

    assert!(items::clear_item_missing(&db, item_id).await.unwrap());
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
    assert!(!items::clear_item_missing(&db, 9999).await.unwrap());
}

#[tokio::test]
async fn missing_files_are_still_found_by_fingerprint() {
    // The scanner relies on this to recognise a file that was moved.
    let db = Db::open_in_memory().await.unwrap();
    let work_id = new_work(&db).await;
    let item_id = items::insert(
        &db,
        &item(
            work_id,
            ItemKind::Pdf,
            "/old/a.pdf",
            vec![file("/old/a.pdf", "fp", None)],
        ),
    )
    .await
    .unwrap();
    items::mark_item_missing(&db, item_id, 10).await.unwrap();
    let found = items::find_files_by_fingerprint(&db, "fp").await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].missing_since, Some(10));
}
