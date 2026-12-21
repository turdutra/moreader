//! Migration 0014 (ADR 0022) on a database from 0.1.5, which shipped with 0015 and without it:
//! the lower number is applied later, on top of the higher one.

use std::path::Path;

use db::{Db, users};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

async fn database_without_0014(path: &Path) {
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
        .filter(|m| m.version != 14)
        .cloned()
        .collect();
    migrator.run(&pool).await.unwrap();
    for sql in [
        "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'ana', 'h', 'user')",
        "INSERT INTO works (id, title, genres) VALUES (1, 'Dune', '[]')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;
}

#[tokio::test]
async fn an_existing_user_may_identify_after_the_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    database_without_0014(&path).await;

    let db = Db::open(&path).await.unwrap();

    let user = users::find_by_id(&db, 1).await.unwrap().unwrap();
    assert!(user.can_identify);
    assert_eq!(db::matching::identified(&db, 1).await.unwrap(), None);
    let title: String = sqlx::query_scalar("SELECT title FROM works WHERE id = 1")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(title, "Dune");
}
