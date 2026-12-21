//! Migration 0008 (ADR 0014) on a database that already holds data written under 0007, and the
//! constraints and triggers it adds.

use db::users::{self};
use db::{Db, UserRole};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::path::Path;

async fn database_at_0007(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::migrate!("./migrations")
        .run_to(7, &pool)
        .await
        .unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 7, "only 0001..0007 are applied");
    pool
}

const SAMPLE_0007: &[&str] = &[
    "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'admin', 'h', 'admin'),
        (2, 'alice', 'h', 'user')",
    "INSERT INTO libraries (id, name, root, kind_hint) VALUES (1, 'Books', '/books', 'ebooks'),
        (2, 'Comics', '/comics', 'comics')",
    "INSERT INTO works (id, title, age_rating, genres) VALUES (1, 'Dune', NULL, '[]'),
        (2, 'Akira', 'Mature 17+', '[\"Sci-fi\"]')",
    "INSERT INTO items (id, library_id, work_id, kind, root_path, pages)
        VALUES (1, 1, 1, 'epub', 'dune.epub', 600), (2, 2, 2, 'comic', 'akira.cbz', 200)",
    "INSERT INTO item_files (id, item_id, library_id, path, fingerprint, size)
        VALUES (1, 1, 1, 'dune.epub', 'fa', 300), (2, 2, 2, 'akira.cbz', 'fb', 400)",
    "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at, changed_at)
        VALUES (2, 2, '{\"type\":\"comic\",\"page\":3,\"pages\":200}', 1.5, 10, 11)",
    "INSERT INTO reviews (user_id, work_id, rating_half_stars, body) VALUES (2, 1, 8, 'good')",
];

async fn count(db: &Db, table: &'static str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
        .fetch_one(db.pool())
        .await
        .unwrap();
    n
}

async fn exec(db: &Db, sql: &str) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(db.pool())
        .await
        .map(|_| ())
}

async fn migrated_db() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    let pool = database_at_0007(&path).await;
    for sql in SAMPLE_0007 {
        sqlx::query(sqlx::AssertSqlSafe(*sql))
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    pool.close().await;
    let db = Db::open(&path).await.unwrap();
    (dir, db)
}

#[tokio::test]
async fn data_written_under_0007_survives_and_users_get_open_access() {
    let (_dir, db) = migrated_db().await;
    let (applied,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1 AND version >= 8")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert!(applied >= 1, "0008 is applied");
    let broken: Vec<(String, i64, String, i64)> = sqlx::query_as("PRAGMA foreign_key_check")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert!(broken.is_empty(), "{broken:?}");
    for (table, n) in [
        ("users", 2),
        ("works", 2),
        ("items", 2),
        ("progress", 1),
        ("reviews", 1),
    ] {
        assert_eq!(count(&db, table).await, n, "{table}");
    }
    for table in [
        "user_libraries",
        "hidden_works",
        "collections",
        "collection_works",
        "annotations",
        "user_ereaders",
    ] {
        assert_eq!(count(&db, table).await, 0, "{table} starts empty");
    }
    // Every existing user keeps seeing everything: no limit, all libraries, unrated allowed.
    for user in users::list(&db).await.unwrap() {
        assert_eq!(user.library_access, "all");
        assert_eq!(user.max_age_rating, None);
        assert!(user.allow_unrated);
        let access = db::access::for_user(&db, &user).await.unwrap();
        assert!(access.is_unrestricted() || user.role == UserRole::Admin);
    }
    // And the access fragment works on the migrated rows: a limit hides the 17+ comic.
    let patch = users::UserPatch {
        max_age_rating: Some(Some("teen".into())),
        ..Default::default()
    };
    users::update(&db, 2, &patch).await.unwrap();
    let access = db::access::load(&db, 2).await.unwrap().unwrap();
    assert!(
        !access.can_access_work(&db, 1).await.unwrap(),
        "a new limit hides the unrated unless allow_unrated is set (migration 0009 note)"
    );
    let patch = users::UserPatch {
        allow_unrated: Some(true),
        ..Default::default()
    };
    users::update(&db, 2, &patch).await.unwrap();
    let access = db::access::load(&db, 2).await.unwrap().unwrap();
    assert!(
        access.can_access_work(&db, 1).await.unwrap(),
        "unrated stays"
    );
    assert!(!access.can_access_work(&db, 2).await.unwrap());
    assert!(!access.can_access_item(&db, 2).await.unwrap());
    assert!(!access.can_access_file(&db, 2).await.unwrap());
}

#[tokio::test]
async fn user_columns_have_checks() {
    let (_dir, db) = migrated_db().await;
    assert!(
        exec(&db, "UPDATE users SET library_access = 'most' WHERE id = 2")
            .await
            .is_err()
    );
    assert!(
        exec(&db, "UPDATE users SET allow_unrated = 2 WHERE id = 2")
            .await
            .is_err()
    );
    assert!(
        exec(
            &db,
            "INSERT INTO user_libraries (user_id, library_id) VALUES (2, 99)"
        )
        .await
        .is_err()
    );
    exec(
        &db,
        "INSERT INTO user_libraries (user_id, library_id) VALUES (2, 1)",
    )
    .await
    .unwrap();
    assert!(
        exec(
            &db,
            "INSERT INTO user_libraries (user_id, library_id) VALUES (2, 1)"
        )
        .await
        .is_err(),
        "one row per pair"
    );
    // A library that goes takes the permission with it.
    exec(&db, "DELETE FROM libraries WHERE id = 1 AND NOT EXISTS (SELECT 1 FROM items WHERE library_id = 1)")
        .await
        .unwrap();
}

async fn folder(
    db: &Db,
    id: i64,
    user: i64,
    parent: Option<i64>,
    depth: i64,
) -> Result<(), sqlx::Error> {
    exec(
        db,
        &format!(
            "INSERT INTO collections (id, user_id, parent_id, depth, name) VALUES ({id}, {user}, {}, {depth}, 'f{id}')",
            parent.map_or("NULL".to_owned(), |p| p.to_string())
        ),
    )
    .await
}

#[tokio::test]
async fn folder_tree_constraints() {
    let (_dir, db) = migrated_db().await;
    folder(&db, 1, 2, None, 1).await.unwrap();
    folder(&db, 2, 2, Some(1), 2).await.unwrap();
    folder(&db, 3, 2, Some(2), 3).await.unwrap();
    // A parent of another user is refused.
    let e = folder(&db, 4, 1, Some(1), 2).await.unwrap_err();
    assert!(e.to_string().contains("another user"), "{e}");
    // A folder is not its own parent.
    assert!(
        exec(&db, "UPDATE collections SET parent_id = 1 WHERE id = 1")
            .await
            .is_err()
    );
    // No cycles: 1 cannot go under its grandchild or child.
    let e = exec(&db, "UPDATE collections SET parent_id = 3 WHERE id = 1")
        .await
        .unwrap_err();
    assert!(e.to_string().contains("subfolders"), "{e}");
    assert!(
        exec(&db, "UPDATE collections SET parent_id = 2 WHERE id = 1")
            .await
            .is_err()
    );
    // Moving under a non-descendant is fine.
    folder(&db, 5, 2, None, 1).await.unwrap();
    exec(&db, "UPDATE collections SET parent_id = 5 WHERE id = 3")
        .await
        .unwrap();
    // Depth 1 to 8.
    assert!(folder(&db, 6, 2, None, 0).await.is_err());
    assert!(folder(&db, 7, 2, None, 9).await.is_err());
    // Kinds: a smart folder needs a filter, a normal one has none, only a normal one is ordered.
    let bad = [
        "INSERT INTO collections (user_id, name, kind) VALUES (2, 'x', 'smart')",
        "INSERT INTO collections (user_id, name, kind, filter_json) VALUES (2, 'x', 'folder', '{}')",
        "INSERT INTO collections (user_id, name, kind, filter_json, ordered) VALUES (2, 'x', 'smart', '{}', 1)",
        "INSERT INTO collections (user_id, name, kind, filter_json) VALUES (2, 'x', 'smart', '{not json')",
        "INSERT INTO collections (user_id, name) VALUES (2, '   ')",
        "INSERT INTO collections (user_id, name, visibility) VALUES (2, 'x', 'public')",
    ];
    for sql in bad {
        assert!(exec(&db, sql).await.is_err(), "{sql}");
    }
    exec(&db, "INSERT INTO collections (user_id, name, kind, filter_json) VALUES (2, 'smart', 'smart', '{\"all\":[]}')")
        .await
        .unwrap();
    // A user that goes takes the folders with them (children first through the cascade).
    exec(&db, "DELETE FROM users WHERE id = 2").await.unwrap();
    assert_eq!(count(&db, "collections").await, 0);
}

#[tokio::test]
async fn annotations_and_ereaders_have_checks() {
    let (_dir, db) = migrated_db().await;
    exec(&db, "INSERT INTO annotations (id, user_id, item_id, kind, locator_json) VALUES ('11111111-aaaa', 2, 2, 'bookmark', '{}')")
        .await
        .unwrap();
    for sql in [
        "INSERT INTO annotations (id, user_id, item_id, kind, locator_json) VALUES ('short', 2, 2, 'bookmark', '{}')",
        "INSERT INTO annotations (id, user_id, item_id, kind, locator_json) VALUES ('22222222-aaaa', 2, 2, 'sticker', '{}')",
        "INSERT INTO annotations (id, user_id, item_id, kind, locator_json) VALUES ('33333333-aaaa', 2, 2, 'bookmark', 'nope')",
        "INSERT INTO annotations (id, user_id, item_id, kind, locator_json) VALUES ('44444444-aaaa', 2, 99, 'bookmark', '{}')",
        "INSERT INTO user_ereaders (user_id, name, email) VALUES (2, '', 'a@b.c')",
    ] {
        assert!(exec(&db, sql).await.is_err(), "{sql}");
    }
    exec(
        &db,
        "INSERT INTO user_ereaders (user_id, name, email) VALUES (2, 'Kindle', 'Me@Kindle.com')",
    )
    .await
    .unwrap();
    assert!(
        exec(
            &db,
            "INSERT INTO user_ereaders (user_id, name, email) VALUES (2, 'Again', 'me@kindle.COM')"
        )
        .await
        .is_err(),
        "the same address twice, ignoring case"
    );
}
