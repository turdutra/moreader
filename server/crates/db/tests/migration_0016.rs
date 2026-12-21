//! Migration 0016 (ADR 0023) rebuilds `reads` on a populated database: every read, its id and the
//! rules on the table survive, and the new date precision works.

use std::path::Path;

use db::{Db, reads};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

async fn database_before_0016(path: &Path) {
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
        .filter(|m| m.version < 16)
        .cloned()
        .collect();
    migrator.run(&pool).await.unwrap();
    for sql in [
        "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'ana', 'h', 'user')",
        "INSERT INTO works (id, title, genres) VALUES (1, 'Dune', '[]')",
        "INSERT INTO reads (id, user_id, work_id, status, started_on, finished_on, format_hint,
                            created_at, updated_at)
         VALUES (7, 1, 1, 'finished', '2024-01-01', '2024-02-01', 'ebook', 10, 11)",
        "INSERT INTO reads (id, user_id, work_id, status, created_at, updated_at, deleted_at)
         VALUES (9, 1, 1, 'reading', 12, 13, 14)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;
}

#[tokio::test]
async fn reads_survive_the_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    database_before_0016(&path).await;

    let db = Db::open(&path).await.unwrap();

    let read = reads::get(&db, 1, 7).await.unwrap().unwrap();
    assert_eq!(read.finished_on.as_deref(), Some("2024-02-01"));
    assert_eq!(read.started_on.as_deref(), Some("2024-01-01"));
    assert_eq!(read.date_precision, reads::DatePrecision::Day);
    assert_eq!((read.created_at, read.updated_at), (10, 11));
    let tombstones: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM reads WHERE id = 9")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(tombstones, 1);

    // The rules of the table: one open read, a finished read is dated unless said to be unknown,
    // and the foreign keys still cascade.
    let insert = |status: &'static str, precision: &'static str| {
        sqlx::query(
            "INSERT INTO reads (user_id, work_id, status, date_precision) VALUES (1, 1, ?, ?)",
        )
        .bind(status)
        .bind(precision)
    };
    insert("want", "day").execute(db.pool()).await.unwrap();
    assert!(insert("reading", "day").execute(db.pool()).await.is_err());
    assert!(insert("finished", "day").execute(db.pool()).await.is_err());
    // A month: the start may be any day of it, not of a later one.
    let month = |start: &'static str| {
        sqlx::query(
            "INSERT INTO reads (user_id, work_id, status, started_on, finished_on, date_precision)
             VALUES (1, 1, 'finished', ?, '2024-03-01', 'month')",
        )
        .bind(start)
    };
    month("2024-03-31").execute(db.pool()).await.unwrap();
    assert!(month("2024-04-01").execute(db.pool()).await.is_err());
    assert!(
        insert("abandoned", "unknown")
            .execute(db.pool())
            .await
            .is_err()
    );
    insert("finished", "unknown")
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("DELETE FROM works WHERE id = 1")
        .execute(db.pool())
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM reads")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(left, 0);
}
