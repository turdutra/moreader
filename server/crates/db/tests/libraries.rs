use db::libraries;
use db::{Db, Error, LibraryKind};

#[tokio::test]
async fn create_get_and_list_libraries() {
    let db = Db::open_in_memory().await.unwrap();
    assert!(libraries::list(&db).await.unwrap().is_empty());
    assert_eq!(libraries::get(&db, 1).await.unwrap(), None);

    let books = libraries::create(&db, "Books", "/library/books", Some(LibraryKind::Ebooks))
        .await
        .unwrap();
    let mixed = libraries::create(&db, "Everything", "/library/other", None)
        .await
        .unwrap();
    assert_eq!(books.name, "Books");
    assert_eq!(books.root, "/library/books");
    assert_eq!(books.kind_hint, Some(LibraryKind::Ebooks));
    assert!(books.created_at > 0);
    assert_eq!(mixed.kind_hint, None);

    assert_eq!(
        libraries::get(&db, books.id).await.unwrap(),
        Some(books.clone())
    );
    assert_eq!(libraries::list(&db).await.unwrap(), [books, mixed]);
}

#[tokio::test]
async fn kind_hints_round_trip() {
    let db = Db::open_in_memory().await.unwrap();
    for (i, kind) in [
        LibraryKind::Ebooks,
        LibraryKind::Audiobooks,
        LibraryKind::Mixed,
    ]
    .into_iter()
    .enumerate()
    {
        let lib = libraries::create(&db, "L", &format!("/l{i}"), Some(kind))
            .await
            .unwrap();
        assert_eq!(
            libraries::get(&db, lib.id)
                .await
                .unwrap()
                .unwrap()
                .kind_hint,
            Some(kind)
        );
    }
    let err =
        sqlx::query("INSERT INTO libraries (name, root, kind_hint) VALUES ('x', '/x', 'comics')")
            .execute(db.pool())
            .await
            .unwrap_err();
    assert!(
        err.as_database_error().unwrap().is_check_violation(),
        "{err}"
    );
}

#[tokio::test]
async fn roots_are_unique() {
    let db = Db::open_in_memory().await.unwrap();
    libraries::create(&db, "A", "/a", None).await.unwrap();
    let err = libraries::create(&db, "B", "/a", None).await.unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    assert_eq!(libraries::list(&db).await.unwrap().len(), 1);
}

#[tokio::test]
async fn set_root_changes_only_the_root() {
    let db = Db::open_in_memory().await.unwrap();
    let a = libraries::create(&db, "A", "/old/mount", Some(LibraryKind::Mixed))
        .await
        .unwrap();
    let b = libraries::create(&db, "B", "/b", None).await.unwrap();

    assert!(libraries::set_root(&db, a.id, "/new/mount").await.unwrap());
    let got = libraries::get(&db, a.id).await.unwrap().unwrap();
    assert_eq!(got.root, "/new/mount");
    assert_eq!(
        (got.name.as_str(), got.kind_hint, got.created_at),
        ("A", Some(LibraryKind::Mixed), a.created_at)
    );
    assert_eq!(libraries::get(&db, b.id).await.unwrap().unwrap().root, "/b");

    assert!(!libraries::set_root(&db, 999, "/x").await.unwrap());
    let err = libraries::set_root(&db, a.id, "/b").await.unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    assert_eq!(
        libraries::get(&db, a.id).await.unwrap().unwrap().root,
        "/new/mount"
    );
}

#[tokio::test]
async fn a_library_with_items_cannot_be_deleted() {
    use db::items::{self, NewItem};
    use db::works::{self, NewWork};
    let db = Db::open_in_memory().await.unwrap();
    let lib = libraries::create(&db, "A", "/a", None).await.unwrap();
    let work_id = works::insert(
        &db,
        &NewWork {
            title: "W".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    items::insert(
        &db,
        &NewItem {
            library_id: lib.id,
            work_id,
            kind: db::ItemKind::Pdf,
            root_path: "a.pdf".into(),
            duration_s: None,
            pages: None,
            files: vec![],
        },
    )
    .await
    .unwrap();
    let err = sqlx::query("DELETE FROM libraries WHERE id = ?")
        .bind(lib.id)
        .execute(db.pool())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("FOREIGN KEY"), "{err}");
}
