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

/// It holds password hashes and what people read.
#[tokio::test]
async fn a_new_database_is_readable_by_the_server_only() {
    use std::os::unix::fs::PermissionsExt;
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    let db = Db::open(&path).await.unwrap();
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&dir.path().join("moreader.db-wal")), 0o600);
    db.close().await;

    // Somebody who changed it had a reason.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    let db = Db::open(&path).await.unwrap();
    assert_eq!(mode(&path), 0o640);
    db.sync_to_disk().await.unwrap();
}

/// A database that cannot grow: what a full disk gives.
#[tokio::test]
async fn a_write_that_the_disk_refuses_is_told_from_other_errors() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path().join("moreader.db")).await.unwrap();
    users::create(&db, "alice", "hash", UserRole::Admin)
        .await
        .unwrap();
    let taken = users::create(&db, "alice", "hash", UserRole::User).await;
    assert!(!taken.unwrap_err().cannot_write());

    let mut connection = db.pool().acquire().await.unwrap();
    let pages: i64 = sqlx::query_scalar("PRAGMA page_count")
        .fetch_one(&mut *connection)
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA max_page_count = {pages}"
    )))
    .execute(&mut *connection)
    .await
    .unwrap();
    let full = sqlx::query("INSERT INTO series (name, name_key) VALUES (?1, ?1)")
        .bind("x".repeat(1 << 20))
        .execute(&mut *connection)
        .await
        .map_err(db::Error::from)
        .unwrap_err();
    assert!(full.cannot_write() && !full.is_busy(), "{full}");

    sqlx::query("PRAGMA query_only = 1")
        .execute(&mut *connection)
        .await
        .unwrap();
    let read_only = sqlx::query("DELETE FROM users")
        .execute(&mut *connection)
        .await
        .map_err(db::Error::from)
        .unwrap_err();
    assert!(read_only.cannot_write(), "{read_only}");
}
