//! Migration 0022 (ADR 0029: manga metadata) on a database that already holds comics written
//! under 0021: nothing changes, and the comics wait to be looked up, except those a person had
//! already decided about.

use db::comics::{self, Target};
use db::{Db, works};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

const SAMPLE: &[&str] = &[
    "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'alice', 'h', 'admin')",
    "INSERT INTO libraries (id, name, root, kind_hint) VALUES (1, 'Comics', '/comics', 'comics')",
    "INSERT INTO series (id, name, name_key) VALUES (1, 'Berserk', 'berserk'), (2, 'Akira', 'akira')",
    "INSERT INTO works (id, title, series_id, series_index, volume_number, description)
        VALUES (1, 'Berserk v1', 1, 1, 1, 'From the file.'), (2, 'Akira v1', 2, 1, 1, NULL),
               (3, 'Look Back', NULL, NULL, NULL, NULL)",
    "INSERT INTO items (id, library_id, work_id, kind, root_path, added_at, updated_at)
        VALUES (1, 1, 1, 'comic', 'b.cbz', 1, 1), (2, 1, 2, 'comic', 'a.cbz', 1, 1),
               (3, 1, 3, 'comic', 'l.cbz', 1, 1)",
    "INSERT INTO work_match (work_id, state, updated_at) VALUES (2, 'no_match', 1)",
];

#[tokio::test]
async fn an_existing_database_keeps_its_comics_and_they_become_due() {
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
        .run_to(21, &pool)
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
    let work = works::get(&db, 1).await.unwrap().unwrap();
    assert_eq!(work.work.description.as_deref(), Some("From the file."));
    assert_eq!(
        comics::due(&db, 100, 10).await.unwrap(),
        [Target::Series(1), Target::Work(3)]
    );
    assert!(comics::stale(&db).await.unwrap().is_empty());
}
