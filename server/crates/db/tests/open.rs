//! `Db::open` on a real file.

use db::{Db, UserRole, users};

#[tokio::test]
async fn open_creates_the_file_and_reopening_keeps_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    assert!(!path.exists());

    let db = Db::open(&path).await.unwrap();
    assert!(path.exists(), "the database file is created");
    users::create(&db, "alice", "hash", UserRole::Admin)
        .await
        .unwrap();
    let applied_before = applied_migrations(&db).await;
    db.close().await;

    let db = Db::open(&path).await.unwrap();
    assert_eq!(
        users::count(&db).await.unwrap(),
        1,
        "data survives, migrations are not re-run"
    );
    assert_eq!(applied_migrations(&db).await, applied_before);
    assert!(applied_before >= 2);
}

async fn applied_migrations(db: &Db) -> i64 {
    let (applied,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations")
        .fetch_one(db.pool())
        .await
        .unwrap();
    applied
}

#[tokio::test]
async fn open_uses_wal_and_enforces_foreign_keys() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path().join("moreader.db")).await.unwrap();

    let (mode,): (String,) = sqlx::query_as("PRAGMA journal_mode")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(mode, "wal");
    let (fk,): (i64,) = sqlx::query_as("PRAGMA foreign_keys")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(fk, 1);
}

#[tokio::test]
async fn open_keeps_the_page_cache_small() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path().join("moreader.db")).await.unwrap();
    let (cache,): (i64,) = sqlx::query_as("PRAGMA cache_size")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(cache, -2000, "2000 KiB a connection");
    assert_eq!(db.pool().options().get_max_connections(), 5);
}

#[tokio::test]
async fn open_fails_when_the_folder_does_not_exist() {
    let dir = tempfile::tempdir().unwrap();
    let result = Db::open(dir.path().join("missing-folder").join("moreader.db")).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn in_memory_databases_are_independent() {
    let a = Db::open_in_memory().await.unwrap();
    let b = Db::open_in_memory().await.unwrap();
    users::create(&a, "alice", "hash", UserRole::User)
        .await
        .unwrap();
    assert_eq!(users::count(&a).await.unwrap(), 1);
    assert_eq!(users::count(&b).await.unwrap(), 0);
}
