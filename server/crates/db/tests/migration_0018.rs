//! Migration 0018 forgets what gone works and orphaned clippings remember of libraries that
//! were already deleted: their ids can be given out again.

use std::path::Path;

use db::Db;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

async fn database_before_0018(path: &Path) {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.migrations = migrator
        .migrations
        .iter()
        .filter(|m| m.version < 18)
        .cloned()
        .collect();
    migrator.run(&pool).await.unwrap();
    for sql in [
        "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'ana', 'h', 'user')",
        "INSERT INTO libraries (id, name, root) VALUES (1, 'Books', '/books')",
        "INSERT INTO works (id, title, genres, gone_at) VALUES (1, 'Dune', '[]', 5)",
        "INSERT INTO gone_work_libraries VALUES (1, 1), (1, 9)",
        "INSERT INTO clippings (id, user_id, work_id, library_id, kind, page_index)
         VALUES ('clipping-there', 1, 1, 1, 'page', 0), ('clipping-gone', 1, 1, 9, 'page', 1)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;
}

#[tokio::test]
async fn deleted_libraries_are_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    database_before_0018(&path).await;

    let db = Db::open(&path).await.unwrap();

    let libraries: Vec<i64> = sqlx::query_scalar("SELECT library_id FROM gone_work_libraries")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert_eq!(libraries, [1]);
    let clippings: Vec<i64> =
        sqlx::query_scalar("SELECT library_id FROM clippings ORDER BY page_index")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(clippings, [1, 0]);
}
