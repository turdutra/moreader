//! Migration 0002 on a database that already holds data written under 0001.

use db::{Db, items, libraries, works};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::path::Path;

/// A database at schema version 0001 (only the first migration applied), foreign keys on.
async fn database_at_0001(path: &Path) -> SqlitePool {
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
        .run_to(1, &pool)
        .await
        .unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1, "only 0001 is applied");
    pool
}

/// Rows in every table of 0001, with absolute paths, a missing file and a path that is already
/// relative.
const SAMPLE_0001: &[&str] = &[
    "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'alice', 'h', 'admin')",
    "INSERT INTO devices (id, user_id, name, token_hash) VALUES (1, 1, 'Pixel', 't')",
    "INSERT INTO series (id, name) VALUES (1, 'Dune'), (2, 'Les Misérables')",
    "INSERT INTO works (id, title, series_id, series_index, updated_at) VALUES
        (1, 'Dune', 1, 1.0, 111), (2, 'Les Misérables', 2, 1.0, 222), (3, 'Loose', NULL, NULL, 333)",
    "INSERT INTO authors (id, name) VALUES (1, 'Frank Herbert'), (2, 'ÉLAN Narrator')",
    "INSERT INTO work_authors (work_id, author_id, role, position) VALUES
        (1, 1, 'author', 0), (1, 2, 'narrator', 1), (2, 1, 'author', 0)",
    "INSERT INTO items (id, work_id, kind, root_path, duration_s, pages, added_at, missing_since) VALUES
        (1, 1, 'audio', '/audiobooks/Dune', 7200.5, NULL, 1000, NULL),
        (2, 1, 'epub', '/books/dune.epub', NULL, 600, 1001, 1500),
        (3, 3, 'pdf', 'already/relative.pdf', NULL, 10, 1002, NULL)",
    "INSERT INTO item_files (id, item_id, path, fingerprint, size, track_no, duration_s, missing_since) VALUES
        (1, 1, '/audiobooks/Dune/01.mp3', 'fa', 100, 1, 3600.0, NULL),
        (2, 1, '/audiobooks/Dune/02.mp3', 'fb', 200, 2, 3600.5, NULL),
        (3, 2, '/books/dune.epub', 'fc', 300, NULL, NULL, 1500),
        (4, 3, 'already/relative.pdf', 'fd', 400, NULL, NULL, NULL)",
    "INSERT INTO chapters (id, item_id, position, title, start_s) VALUES
        (1, 1, 0, 'One', 0), (2, 1, 1, 'Two', 3600)",
    "INSERT INTO covers (work_id, path, source) VALUES (1, '/covers/1.jpg', 'embedded')",
];

async fn populated_database_at_0001(path: &Path) {
    let pool = database_at_0001(path).await;
    for sql in SAMPLE_0001 {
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

#[tokio::test]
async fn data_written_under_0001_survives_the_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    populated_database_at_0001(&path).await;

    // Db::open applies 0002 (and any later migration).
    let db = Db::open(&path).await.unwrap();
    let (applied,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1")
            .fetch_one(db.pool())
            .await
            .unwrap();
    // Later migrations add to the count; 0001 and 0002 are what this file is about.
    assert!(applied >= 2, "{applied} migrations applied");

    // Nothing dangles, and foreign keys are enforced again on the connections that are used.
    let broken: Vec<(String, i64, String, i64)> = sqlx::query_as("PRAGMA foreign_key_check")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert!(broken.is_empty(), "foreign key violations: {broken:?}");
    let (fk,): (i64,) = sqlx::query_as("PRAGMA foreign_keys")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(fk, 1);

    // No row was lost or cascaded away while the old tables were dropped.
    for (table, expected) in [
        ("users", 1),
        ("devices", 1),
        ("series", 2),
        ("works", 3),
        ("authors", 2),
        ("work_authors", 3),
        ("items", 3),
        ("item_files", 4),
        ("chapters", 2),
        ("covers", 1),
    ] {
        assert_eq!(count(&db, table).await, expected, "{table}");
    }

    // The absolute paths live in one library rooted at '/', stored without the leading '/'.
    let libs = libraries::list(&db).await.unwrap();
    assert_eq!(libs.len(), 1);
    assert_eq!((libs[0].id, libs[0].root.as_str()), (1, "/"));
    assert_eq!(libs[0].kind_hint, None);

    let dune = items::get(&db, 1).await.unwrap().unwrap();
    assert_eq!(dune.library_id, 1);
    assert_eq!(dune.work_id, 1);
    assert_eq!(dune.root_path, "audiobooks/Dune");
    assert_eq!(dune.duration_s, Some(7200.5));
    assert_eq!(dune.added_at, 1000);
    assert!(dune.updated_at > 0);
    let epub = items::get(&db, 2).await.unwrap().unwrap();
    assert_eq!(epub.root_path, "books/dune.epub");
    assert_eq!(epub.missing_since, Some(1500));
    assert_eq!(epub.pages, Some(600));
    assert_eq!(
        items::get(&db, 3).await.unwrap().unwrap().root_path,
        "already/relative.pdf",
        "a path that is not absolute is kept"
    );

    let files = items::files(&db, 1).await.unwrap();
    let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["audiobooks/Dune/01.mp3", "audiobooks/Dune/02.mp3"]);
    assert_eq!((files[1].fingerprint.as_str(), files[1].size), ("fb", 200));
    assert_eq!(files[1].track_no, Some(2));
    assert_eq!(files[1].duration_s, Some(3600.5));
    assert!(files.iter().all(|f| f.library_id == 1 && f.updated_at > 0));
    let missing = items::find_files_by_fingerprint(&db, "fc").await.unwrap();
    assert_eq!(missing[0].missing_since, Some(1500));
    assert_eq!(missing[0].path, "books/dune.epub");
    assert!(
        items::find_file_by_path(&db, 1, "books/dune.epub")
            .await
            .unwrap()
            .is_none(),
        "a missing file does not hold its path"
    );
    assert!(
        items::find_file_by_path(&db, 1, "audiobooks/Dune/01.mp3")
            .await
            .unwrap()
            .is_some()
    );

    // Works keep their data and their series.
    let work = works::get(&db, 2).await.unwrap().unwrap();
    assert_eq!(work.work.title, "Les Misérables");
    assert_eq!(work.work.series_id, Some(2), "series links survive");
    assert_eq!(work.work.updated_at, 222);
    let credits = works::get(&db, 1).await.unwrap().unwrap().authors;
    assert_eq!(
        credits
            .iter()
            .map(|a| (a.name.as_str(), a.position))
            .collect::<Vec<_>>(),
        [("Frank Herbert", 0), ("ÉLAN Narrator", 1)]
    );

    // The name keys that SQL could not compute were filled in by Db::open.
    let keys: Vec<(String,)> = sqlx::query_as("SELECT name_key FROM authors ORDER BY id")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert_eq!(
        keys,
        [("frank herbert".to_owned(),), ("élan narrator".to_owned(),)]
    );
    let keys: Vec<(String,)> = sqlx::query_as("SELECT name_key FROM series ORDER BY id")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert_eq!(keys, [("dune".to_owned(),), ("les misérables".to_owned(),)]);
    assert_eq!(
        works::series_get_or_create(&db, "LES MISÉRABLES")
            .await
            .unwrap(),
        2,
        "old series are found by key"
    );
    let reused = works::insert(
        &db,
        &works::NewWork {
            title: "Dune Messiah".into(),
            authors: vec![works::NewContributor::new(
                "frank  HERBERT",
                db::ContributorRole::Author,
            )],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        works::get(&db, reused).await.unwrap().unwrap().authors[0].author_id,
        1,
        "old authors are found by key"
    );
    assert_eq!(count(&db, "authors").await, 2);

    // The new rules apply to the migrated data too.
    let err = works::delete(&db, 1).await.unwrap_err();
    assert!(
        matches!(err, db::Error::Sqlx(_)),
        "work with items: {err:?}"
    );
    items::insert(
        &db,
        &items::NewItem {
            library_id: 1,
            work_id: 1,
            kind: db::ItemKind::Epub,
            root_path: "books/dune.epub".into(),
            duration_s: None,
            pages: None,
            files: vec![items::NewItemFile {
                path: "books/dune.epub".into(),
                fingerprint: "new".into(),
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .expect("the path of the missing file is free");
}

#[tokio::test]
async fn opening_the_migrated_database_again_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    populated_database_at_0001(&path).await;
    Db::open(&path).await.unwrap().close().await;

    let db = Db::open(&path).await.unwrap();
    assert_eq!(count(&db, "items").await, 3);
    assert_eq!(libraries::list(&db).await.unwrap().len(), 1);
    let (applied,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations")
        .fetch_one(db.pool())
        .await
        .unwrap();
    // Later migrations add to the count; 0001 and 0002 are what this file is about.
    assert!(applied >= 2, "{applied} migrations applied");
}

#[tokio::test]
async fn an_empty_0001_database_gets_no_library() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    database_at_0001(&path).await.close().await;
    let db = Db::open(&path).await.unwrap();
    assert!(libraries::list(&db).await.unwrap().is_empty());
    let broken: Vec<(String, i64, String, i64)> = sqlx::query_as("PRAGMA foreign_key_check")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert!(broken.is_empty());
}

#[tokio::test]
async fn a_crash_between_migration_and_backfill_is_repaired_on_the_next_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    populated_database_at_0001(&path).await;
    Db::open(&path).await.unwrap().close().await;

    // Simulate keys that were never filled in.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&path)
                .foreign_keys(true),
        )
        .await
        .unwrap();
    sqlx::query("UPDATE authors SET name_key = ''")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE series SET name_key = ''")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let db = Db::open(&path).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM authors WHERE name_key = ''")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(n, 0);
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM series WHERE name_key = ''")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(n, 0);
}
