//! Migration 0007 (ADR 0012: comics and more formats) on a database that already holds data
//! written under 0006: the `items` and `libraries` rebuilds must not lose or cascade away a row.

use db::{Db, items, libraries, works};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::path::Path;

async fn database_at_0006(path: &Path) -> SqlitePool {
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
        .run_to(6, &pool)
        .await
        .unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 6, "only 0001..0006 are applied");
    pool
}

/// Rows in every table that points at `items` or `libraries`.
const SAMPLE_0006: &[&str] = &[
    "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'alice', 'h', 'admin')",
    "INSERT INTO devices (id, user_id, name, token_hash) VALUES (1, 1, 'Pixel', 't')",
    "INSERT INTO libraries (id, name, root, kind_hint) VALUES
        (1, 'Books', '/books', 'ebooks'), (2, 'Audio', '/audio', 'mixed'), (3, 'Plain', '/x', NULL)",
    "INSERT INTO series (id, name, name_key) VALUES (1, 'Dune', 'dune')",
    "INSERT INTO works (id, title, series_id, series_index, language, published_year, locked_fields, updated_at)
        VALUES (1, 'Dune', 1, 1.0, 'en', 1965, '[\"title\"]', 111), (2, 'Loose', NULL, NULL, NULL, NULL, '[]', 222)",
    "INSERT INTO items (id, library_id, work_id, kind, root_path, duration_s, pages, added_at, missing_since, updated_at)
        VALUES (1, 1, 1, 'epub', 'dune.epub', NULL, 600, 1000, NULL, 1111),
               (2, 2, 1, 'audio', 'Dune', 7200.5, NULL, 1001, 1500, 1112),
               (3, 1, 2, 'pdf', 'loose.pdf', NULL, 10, 1002, NULL, 1113)",
    "INSERT INTO item_files (id, item_id, library_id, path, fingerprint, size, track_no, duration_s, missing_since, koreader_md5)
        VALUES (1, 1, 1, 'dune.epub', 'fa', 300, NULL, NULL, NULL, 'md5'),
               (2, 2, 2, 'Dune/01.mp3', 'fb', 100, 1, 3600.0, 1500, NULL),
               (3, 3, 1, 'loose.pdf', 'fc', 400, NULL, NULL, NULL, NULL)",
    "INSERT INTO chapters (id, item_id, position, title, start_s) VALUES (1, 2, 0, 'One', 0), (2, 2, 1, 'Two', 3600)",
    "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at, changed_at, device_id)
        VALUES (1, 1, '{\"x\":1}', 42.5, 10, 11, 1), (1, 3, '{}', 5, 10, 11, NULL)",
    "INSERT INTO listening_sessions (id, user_id, item_id, started_at, seconds, device_id, client_id)
        VALUES (1, 1, 2, 100, 60, 1, 'c1')",
    "INSERT INTO covers (work_id, path, source) VALUES (1, '1.jpg', 'embedded')",
];

async fn populated(path: &Path) {
    let pool = database_at_0006(path).await;
    for sql in SAMPLE_0006 {
        sqlx::query(sqlx::AssertSqlSafe(*sql))
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    pool.close().await;
}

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

#[tokio::test]
async fn data_written_under_0006_survives_the_rebuilds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    populated(&path).await;

    let db = Db::open(&path).await.unwrap();
    let (applied,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1 AND version >= 7")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert!(applied >= 1, "0007 is applied");

    let broken: Vec<(String, i64, String, i64)> = sqlx::query_as("PRAGMA foreign_key_check")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert!(broken.is_empty(), "foreign key violations: {broken:?}");
    let (fk,): (i64,) = sqlx::query_as("PRAGMA foreign_keys")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(fk, 1, "foreign keys are back on");

    // Nothing cascaded away while the parent tables were dropped.
    for (table, expected) in [
        ("libraries", 3),
        ("items", 3),
        ("item_files", 3),
        ("chapters", 2),
        ("progress", 2),
        ("listening_sessions", 1),
        ("works", 2),
        ("covers", 1),
    ] {
        assert_eq!(count(&db, table).await, expected, "{table}");
    }

    let libs = libraries::list(&db).await.unwrap();
    assert_eq!(
        libs.iter()
            .map(|l| (l.id, l.name.as_str(), l.root.as_str(), l.kind_hint))
            .collect::<Vec<_>>(),
        [
            (1, "Books", "/books", Some(db::LibraryKind::Ebooks)),
            (2, "Audio", "/audio", Some(db::LibraryKind::Mixed)),
            (3, "Plain", "/x", None),
        ]
    );

    let audio = items::get(&db, 2).await.unwrap().unwrap();
    assert_eq!(
        (audio.library_id, audio.work_id, audio.root_path.as_str()),
        (2, 1, "Dune")
    );
    assert_eq!(audio.duration_s, Some(7200.5));
    assert_eq!(
        (audio.added_at, audio.missing_since, audio.updated_at),
        (1001, Some(1500), 1112)
    );
    assert_eq!(items::get(&db, 1).await.unwrap().unwrap().pages, Some(600));
    let files = items::files(&db, 1).await.unwrap();
    assert_eq!(files[0].path, "dune.epub");
    let (md5,): (Option<String>,) =
        sqlx::query_as("SELECT koreader_md5 FROM item_files WHERE id = 1")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(md5.as_deref(), Some("md5"));
    assert_eq!(items::for_work(&db, 1).await.unwrap().len(), 2);

    // Works kept their data and got the new columns with their defaults.
    let work = works::get(&db, 1).await.unwrap().unwrap().work;
    assert_eq!(work.title, "Dune");
    assert_eq!(
        (work.series_id, work.series_index, work.updated_at),
        (Some(1), Some(1.0), 111)
    );
    assert_eq!(work.locked(), ["title"]);
    assert_eq!(work.volume_number, None);
    assert_eq!(work.chapter_number, None);
    assert_eq!(work.reading_direction, None);
    assert_eq!(work.direction(), None);
    assert_eq!(work.age_rating, None);
    assert_eq!((work.genres.as_str(), work.tags.as_str()), ("[]", "[]"));
}

#[tokio::test]
async fn the_new_kinds_and_hints_are_accepted_and_junk_still_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    populated(&path).await;
    let db = Db::open(&path).await.unwrap();

    for (n, kind) in ["comic", "mobi", "fb2", "epub", "pdf", "audio"]
        .iter()
        .enumerate()
    {
        exec(
            &db,
            &format!(
                "INSERT INTO items (library_id, work_id, kind, root_path) VALUES (1, 2, '{kind}', 'new{n}')"
            ),
        )
        .await
        .unwrap_or_else(|e| panic!("{kind}: {e}"));
    }
    let err = exec(
        &db,
        "INSERT INTO items (library_id, work_id, kind, root_path) VALUES (1, 2, 'cbz', 'bad')",
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("CHECK"), "{err}");
    // The other rules of the old table are still there.
    let err = exec(
        &db,
        "INSERT INTO items (library_id, work_id, kind, root_path) VALUES (1, 2, 'comic', '/abs')",
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("CHECK"), "{err}");
    let err = exec(
        &db,
        "INSERT INTO items (library_id, work_id, kind, root_path) VALUES (99, 2, 'comic', 'x')",
    )
    .await
    .unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("foreign key"),
        "{err}"
    );
    let err = exec(&db, "DELETE FROM works WHERE id = 1")
        .await
        .unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("foreign key"),
        "work_id RESTRICT: {err}"
    );

    // item_files still follows its item and library.
    exec(
        &db,
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (1, 1, 'a.cbz', 'f', 1)",
    )
    .await
    .unwrap();
    let err = exec(
        &db,
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (1, 2, 'b.cbz', 'f', 1)",
    )
    .await
    .unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("foreign key"),
        "{err}"
    );
    // Deleting an item still cascades to what hangs off it.
    exec(&db, "DELETE FROM items WHERE id = 2").await.unwrap();
    assert_eq!(count(&db, "chapters").await, 0);
    assert_eq!(count(&db, "listening_sessions").await, 0);

    let comics = libraries::create(&db, "Manga", "/manga", Some(db::LibraryKind::Comics))
        .await
        .unwrap();
    assert_eq!(comics.kind_hint, Some(db::LibraryKind::Comics));
    let err = exec(
        &db,
        "INSERT INTO libraries (name, root, kind_hint) VALUES ('x', '/y', 'videos')",
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("CHECK"), "{err}");

    // The new work columns are checked too.
    for (column, value) in [
        ("reading_direction", "'diagonal'"),
        ("genres", "'not json'"),
        ("genres", "'{}'"),
        ("tags", "'\"x\"'"),
    ] {
        let err = exec(
            &db,
            &format!("UPDATE works SET {column} = {value} WHERE id = 1"),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("CHECK"), "{column}: {err}");
    }
    exec(
        &db,
        "UPDATE works SET reading_direction = 'rtl', volume_number = 3, chapter_number = 44.5,
                          age_rating = 'Teen', genres = '[\"Action\"]', tags = '[]' WHERE id = 1",
    )
    .await
    .unwrap();
    let work = works::get(&db, 1).await.unwrap().unwrap().work;
    assert_eq!(work.direction(), Some(db::ReadingDirection::Rtl));
    assert_eq!(
        (work.volume_number, work.chapter_number),
        (Some(3.0), Some(44.5))
    );
    assert_eq!(work.genre_list(), ["Action"]);
}

#[tokio::test]
async fn the_indexes_of_items_are_recreated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    populated(&path).await;
    let db = Db::open(&path).await.unwrap();
    let names: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'items' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(
        names.into_iter().map(|n| n.0).collect::<Vec<_>>(),
        [
            "items_root_path",
            "items_trashed",
            "items_work_id",
            "items_work_library"
        ]
    );
    // Opening again changes nothing.
    db.close().await;
    let db = Db::open(&path).await.unwrap();
    assert_eq!(count(&db, "items").await, 3);
}

#[tokio::test]
async fn an_empty_0006_database_migrates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    database_at_0006(&path).await.close().await;
    let db = Db::open(&path).await.unwrap();
    assert_eq!(count(&db, "items").await, 0);
    let broken: Vec<(String, i64, String, i64)> = sqlx::query_as("PRAGMA foreign_key_check")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert!(broken.is_empty());
}
