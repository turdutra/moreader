//! Migration 0036: pages hidden in a series follow its books to another one, and the length of an
//! audiobook is that of its files. On a database of 0.4.1 that is updated through all of them.

use db::Db;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

const SAMPLE: &[&str] = &[
    "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'a', 'x', 'admin')",
    "INSERT INTO libraries (id, name, root) VALUES (1, 'A', '/a')",
    "INSERT INTO series (id, name, name_key) VALUES (1, 'Saga', 'saga'), (2, 'Saga 2', 'saga 2')",
    "INSERT INTO works (id, title, series_id) VALUES (1, 'Emma', NULL), (2, 'Saga 1', 1), (3, 'Ivo', NULL)",
    "INSERT INTO items (id, library_id, work_id, kind, root_path, duration_s, added_at, updated_at)
        VALUES (1, 1, 1, 'audio', 'e', 100, 1, 1), (2, 1, 2, 'comic', 's.cbz', NULL, 1, 1),
               (3, 1, 3, 'audio', 'i', 50, 1, 1)",
    // One of the first was replaced by a longer one; one is gone; and of one the length is not known.
    "INSERT INTO item_files (item_id, library_id, path, fingerprint, size, duration_s, missing_since)
        VALUES (1, 1, 'e/1.mp3', 'a', 1, 70, NULL), (1, 1, 'e/2.mp3', 'b', 1, 50, NULL),
               (1, 1, 'e/0.mp3', 'c', 1, 50, 5), (3, 1, 'i/1.mp3', 'd', 1, 70, NULL),
               (3, 1, 'i/2.mp3', 'e', 1, NULL, NULL), (2, 1, 's.cbz', 'f', 1, NULL, NULL)",
    "INSERT INTO reads (user_id, work_id, status) VALUES (1, 1, 'reading')",
    "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at, changed_at)
        VALUES (1, 1, '{}', 10, 5, 5)",
];

#[tokio::test]
async fn lengths_are_put_right_and_hidden_pages_follow_the_series() {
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
    // The last migration of 0.4.1.
    sqlx::migrate!("./migrations")
        .run_to(24, &pool)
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
    let lengths: Vec<Option<f64>> = sqlx::query_scalar("SELECT duration_s FROM items ORDER BY id")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert_eq!(lengths, [Some(120.0), None, Some(50.0)]);
    let kept: (i64, i64) =
        sqlx::query_as("SELECT (SELECT COUNT(*) FROM reads), (SELECT COUNT(*) FROM progress)")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(kept, (1, 1));

    for sql in [
        "INSERT INTO hidden_pages (series_id, crc32, size, sample_index, hidden_at) VALUES (1, 7, 8, 1, 1)",
        "UPDATE works SET series_id = 2 WHERE id = 2",
        // Nothing more the second time.
        "UPDATE works SET series_id = 1 WHERE id = 2",
        "UPDATE works SET series_id = NULL WHERE id = 2",
    ] {
        sqlx::query(sql).execute(db.pool()).await.unwrap();
    }
    let hidden: Vec<(Option<i64>, Option<i64>)> =
        sqlx::query_as("SELECT series_id, work_id FROM hidden_pages ORDER BY id")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(hidden, [(Some(1), None), (Some(2), None), (None, Some(2))]);
    db.close().await;
}
