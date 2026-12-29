use db::covers::{self, StoreError};
use db::works::{self, NewWork};
use db::{Db, Error};

async fn work(db: &Db) -> i64 {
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

#[test]
fn mime_types_map_to_extensions_and_back() {
    assert_eq!(covers::extension_for_mime("image/jpeg"), Some("jpg"));
    assert_eq!(covers::extension_for_mime("IMAGE/PNG; q=1"), Some("png"));
    assert_eq!(covers::extension_for_mime("image/webp"), Some("webp"));
    assert_eq!(covers::extension_for_mime("image/gif"), Some("gif"));
    assert_eq!(covers::extension_for_mime("image/svg+xml"), None);
    assert_eq!(covers::extension_for_mime("text/html"), None);
    assert_eq!(covers::mime_for_path("covers/1.png"), "image/png");
    assert_eq!(covers::mime_for_path("covers/1.JPG"), "image/jpeg");
    assert_eq!(covers::mime_for_path("covers/1.webp"), "image/webp");
}

#[tokio::test]
async fn store_cover_writes_the_file_and_the_row() {
    let db = Db::open_in_memory().await.unwrap();
    let config = tempfile::tempdir().unwrap();
    let id = work(&db).await;
    assert_eq!(covers::get(&db, id).await.unwrap(), None);

    let cover = covers::store_cover(
        &db,
        config.path(),
        id,
        b"jpeg-bytes",
        "image/jpeg",
        "epub",
        Some((600, 900)),
    )
    .await
    .unwrap();
    assert_eq!(cover.path, format!("covers/{id}.jpg"));
    assert_eq!(cover.source, "epub");
    assert_eq!((cover.width, cover.height), (Some(600), Some(900)));
    assert_eq!(
        std::fs::read(config.path().join(&cover.path)).unwrap(),
        b"jpeg-bytes"
    );
    assert_eq!(covers::get(&db, id).await.unwrap(), Some(cover));
}

#[tokio::test]
async fn storing_again_replaces_the_cover_and_removes_stale_files() {
    let db = Db::open_in_memory().await.unwrap();
    let config = tempfile::tempdir().unwrap();
    let id = work(&db).await;
    covers::store_cover(&db, config.path(), id, b"one", "image/jpeg", "epub", None)
        .await
        .unwrap();
    // A thumbnail made from the first cover.
    std::fs::write(covers::thumbnail_path(config.path(), id), b"thumb").unwrap();

    let cover = covers::store_cover(&db, config.path(), id, b"two", "image/png", "folder", None)
        .await
        .unwrap();
    assert_eq!(cover.path, format!("covers/{id}.png"));
    assert_eq!(cover.source, "folder");
    assert_eq!((cover.width, cover.height), (None, None));
    assert_eq!(
        std::fs::read(config.path().join(&cover.path)).unwrap(),
        b"two"
    );
    assert!(!config.path().join(format!("covers/{id}.jpg")).exists());
    assert!(!covers::thumbnail_path(config.path(), id).exists());

    // No temp files are left behind.
    let names: Vec<_> = std::fs::read_dir(config.path().join("covers"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, [format!("{id}.png")]);
}

#[tokio::test]
async fn store_cover_refuses_bad_input_without_writing() {
    let db = Db::open_in_memory().await.unwrap();
    let config = tempfile::tempdir().unwrap();
    let id = work(&db).await;

    let err = covers::store_cover(
        &db,
        config.path(),
        id,
        b"<svg/>",
        "image/svg+xml",
        "x",
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, StoreError::UnsupportedMime(_)), "{err:?}");

    let err = covers::store_cover(&db, config.path(), 999, b"x", "image/png", "x", None)
        .await
        .unwrap_err();
    assert!(matches!(err, StoreError::Db(Error::Sqlx(_))), "{err:?}");
    assert!(
        !config.path().join("covers").exists(),
        "nothing was written"
    );
}

#[tokio::test]
async fn delete_forgets_the_row_and_work_deletion_cascades() {
    let db = Db::open_in_memory().await.unwrap();
    let config = tempfile::tempdir().unwrap();
    let a = work(&db).await;
    let b = work(&db).await;
    for id in [a, b] {
        covers::store_cover(&db, config.path(), id, b"x", "image/gif", "t", None)
            .await
            .unwrap();
    }
    assert!(covers::delete(&db, a).await.unwrap());
    assert!(!covers::delete(&db, a).await.unwrap());
    assert_eq!(covers::get(&db, a).await.unwrap(), None);
    assert!(works::delete(&db, b).await.unwrap());
    assert_eq!(covers::get(&db, b).await.unwrap(), None);
}

#[test]
fn write_atomic_creates_folders_and_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("a/b/file.bin");
    covers::write_atomic(&dest, b"1", covers::Flush::Wait).unwrap();
    covers::write_atomic(&dest, b"22", covers::Flush::Later).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), b"22");
    assert_eq!(
        std::fs::read_dir(dest.parent().unwrap()).unwrap().count(),
        1
    );
}
