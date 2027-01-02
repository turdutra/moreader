//! Migration 0028 (ADR 0039) rebuilds `chapters`: what is there stays, as chapters of the files.

use db::Db;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

const SAMPLE: &[&str] = &[
    "INSERT INTO libraries (id, name, root) VALUES (1, 'A', '/a')",
    "INSERT INTO works (id, title) VALUES (1, 'Emma')",
    "INSERT INTO items (id, library_id, work_id, kind, root_path, added_at, updated_at)
        VALUES (1, 1, 1, 'audio', 'e.m4b', 1, 1)",
    "INSERT INTO chapters (item_id, position, title, start_s) VALUES (1, 0, 'I', 0), (1, 1, 'II', 60)",
];

#[tokio::test]
async fn chapters_of_an_existing_database_are_those_of_the_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    let options = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::migrate!("./migrations")
        .run_to(25, &pool)
        .await
        .unwrap();
    for sql in SAMPLE {
        sqlx::query(sqlx::AssertSqlSafe(*sql))
            .execute(&pool)
            .await
            .unwrap();
    }
    pool.close().await;

    let db = Db::open(&path).await.unwrap();
    let titles: Vec<String> = db::items::chapters(&db, 1)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.title)
        .collect();
    assert_eq!(titles, ["I", "II"]);
    let sources: Vec<String> = sqlx::query_scalar("SELECT source FROM chapters")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert_eq!(sources, ["file", "file"]);
}
