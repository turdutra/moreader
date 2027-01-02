//! Migration 0026 (ADR 0039) on a database from before it: a person's reading direction is locked,
//! stored matches are filled again and comic files are read again.

use db::Db;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

#[tokio::test]
async fn an_existing_library_is_prepared() {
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
    for sql in [
        "INSERT INTO libraries (id, name, root) VALUES (1, 'L', '/l')",
        "INSERT INTO works (id, title, reading_direction) VALUES
             (1, 'by the file', 'rtl'), (2, 'chosen', 'webtoon'), (3, 'nothing', NULL)",
        "UPDATE works SET locked_fields = '[\"title\"]' WHERE id = 2",
        "INSERT INTO items (id, work_id, library_id, kind, root_path)
             VALUES (1, 1, 1, 'comic', 'a.cbz'), (2, 3, 1, 'epub', 'b.epub')",
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size, mtime_ns, inode)
             VALUES (1, 1, 'a.cbz', 'v2:a', 1, 5, 6), (2, 1, 'b.epub', 'v2:b', 1, 5, 6)",
        "INSERT INTO comic_fill (work_id, revision) VALUES (1, 3)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;

    let db = Db::open(&path).await.unwrap();
    let locked: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, locked_fields FROM works ORDER BY id")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(
        locked,
        [
            (1, "[]".to_owned()),
            (2, "[\"title\",\"reading_direction\"]".to_owned()),
            (3, "[]".to_owned()),
        ]
    );
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM comic_fill")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(revision, -1);
    // Only the comic is read again.
    let stats: Vec<(String, Option<i64>)> =
        sqlx::query_as("SELECT path, mtime_ns FROM item_files ORDER BY path")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(
        stats,
        [("a.cbz".to_owned(), None), ("b.epub".to_owned(), Some(5))]
    );
    assert_eq!(
        db::comics::to_reread(&db, 1).await.unwrap(),
        [1].into_iter().collect()
    );
}
