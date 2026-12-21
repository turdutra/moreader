//! The migration and the constraints of the schema, checked with raw SQL.

use db::Db;

async fn exec(db: &Db, sql: &'static str) -> Result<(), sqlx::Error> {
    sqlx::query(sql).execute(db.pool()).await.map(|_| ())
}

async fn count(db: &Db, table: &str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
        .fetch_one(db.pool())
        .await
        .unwrap();
    n
}

fn is_check_violation(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|d| d.is_check_violation())
}

fn is_fk_violation(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|d| d.is_foreign_key_violation())
}

#[tokio::test]
async fn migrations_apply_on_a_fresh_database() {
    let db = Db::open_in_memory().await.unwrap();
    let tables: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
         AND name != '_sqlx_migrations' ORDER BY name",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    let tables: Vec<_> = tables.into_iter().map(|(n,)| n).collect();
    // Later migrations add tables of their own: check that these are there, not that nothing
    // else is.
    for expected in [
        "app_passwords",
        "authors",
        "chapters",
        "covers",
        "devices",
        "item_files",
        "items",
        "kosync_progress",
        "libraries",
        "listening_sessions",
        "match_candidates",
        "metadata_sources",
        "progress",
        "reads",
        "reviews",
        "scan_quarantine",
        "series",
        "users",
        "work_authors",
        "work_match",
        "works",
    ] {
        assert!(
            tables.iter().any(|t| t == expected),
            "{expected}: {tables:?}"
        );
    }
    let (applied,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert!(applied >= 3, "{applied} migrations applied");
}

#[tokio::test]
async fn foreign_keys_are_enforced() {
    let db = Db::open_in_memory().await.unwrap();
    let err = exec(
        &db,
        "INSERT INTO devices (user_id, name, token_hash) VALUES (999, 'x', 'h')",
    )
    .await
    .unwrap_err();
    assert!(is_fk_violation(&err), "{err}");
}

#[tokio::test]
async fn usernames_are_unique_ignoring_case() {
    let db = Db::open_in_memory().await.unwrap();
    exec(
        &db,
        "INSERT INTO users (username, password_hash, role) VALUES ('Alice', 'h', 'user')",
    )
    .await
    .unwrap();
    let err = exec(
        &db,
        "INSERT INTO users (username, password_hash, role) VALUES ('aLICE', 'h', 'user')",
    )
    .await
    .unwrap_err();
    assert!(err.as_database_error().unwrap().is_unique_violation());
}

#[tokio::test]
async fn check_constraints_reject_unknown_values() {
    let db = Db::open_in_memory().await.unwrap();
    let err = exec(
        &db,
        "INSERT INTO users (username, password_hash, role) VALUES ('a', 'h', 'root')",
    )
    .await
    .unwrap_err();
    assert!(is_check_violation(&err), "user role: {err}");

    exec(
        &db,
        "INSERT INTO libraries (id, name, root) VALUES (1, 'L', '/l')",
    )
    .await
    .unwrap();
    exec(&db, "INSERT INTO works (id, title) VALUES (1, 'W')")
        .await
        .unwrap();
    exec(
        &db,
        "INSERT INTO authors (id, name, name_key) VALUES (1, 'A', 'a')",
    )
    .await
    .unwrap();
    let err = exec(
        &db,
        "INSERT INTO work_authors (work_id, author_id, role) VALUES (1, 1, 'editor')",
    )
    .await
    .unwrap_err();
    assert!(is_check_violation(&err), "contributor role: {err}");

    let err = exec(
        &db,
        "INSERT INTO items (library_id, work_id, kind, root_path) VALUES (1, 1, 'cbz', 'b')",
    )
    .await
    .unwrap_err();
    assert!(is_check_violation(&err), "item kind: {err}");

    exec(
        &db,
        "INSERT INTO items (id, library_id, work_id, kind, root_path) VALUES (1, 1, 1, 'epub', 'b')",
    )
    .await
    .unwrap();
    let err = exec(
        &db,
        "INSERT INTO chapters (item_id, position, title) VALUES (1, 0, 'No place')",
    )
    .await
    .unwrap_err();
    assert!(
        is_check_violation(&err),
        "chapter without start_s or href: {err}"
    );
    exec(
        &db,
        "INSERT INTO chapters (item_id, position, title, start_s) VALUES (1, 0, 'One', 0.0)",
    )
    .await
    .unwrap();
    exec(
        &db,
        "INSERT INTO chapters (item_id, position, title, href) VALUES (1, 1, 'Two', 'c2.xhtml')",
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn unique_columns_are_unique() {
    let db = Db::open_in_memory().await.unwrap();
    exec(
        &db,
        "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'a', 'h', 'user')",
    )
    .await
    .unwrap();
    exec(
        &db,
        "INSERT INTO devices (user_id, name, token_hash) VALUES (1, 'x', 'same')",
    )
    .await
    .unwrap();
    let err = exec(
        &db,
        "INSERT INTO devices (user_id, name, token_hash) VALUES (1, 'y', 'same')",
    )
    .await
    .unwrap_err();
    assert!(
        err.as_database_error().unwrap().is_unique_violation(),
        "token_hash"
    );

    // Authors are not unique: two people can share a name.
    for _ in 0..2 {
        exec(
            &db,
            "INSERT INTO authors (name, name_key) VALUES ('Ann', 'ann')",
        )
        .await
        .unwrap();
    }
    assert_eq!(count(&db, "authors").await, 2);

    exec(
        &db,
        "INSERT INTO libraries (id, name, root) VALUES (1, 'L', '/l')",
    )
    .await
    .unwrap();
    assert!(
        exec(&db, "INSERT INTO libraries (name, root) VALUES ('M', '/l')")
            .await
            .is_err(),
        "libraries.root"
    );
    exec(&db, "INSERT INTO works (id, title) VALUES (1, 'W')")
        .await
        .unwrap();
    exec(
        &db,
        "INSERT INTO items (id, library_id, work_id, kind, root_path) VALUES (1, 1, 1, 'audio', 'a')",
    )
    .await
    .unwrap();
    exec(
        &db,
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (1, 1, 'a/1.mp3', 'f', 1)",
    )
    .await
    .unwrap();
    // The same fingerprint at another path is allowed (duplicates), the same path is not.
    exec(
        &db,
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (1, 1, 'a/2.mp3', 'f', 1)",
    )
    .await
    .unwrap();
    assert!(
        exec(&db, "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (1, 1, 'a/1.mp3', 'g', 1)")
            .await
            .is_err(),
        "item_files path"
    );
    // ...unless the file that has the path is missing.
    exec(
        &db,
        "UPDATE item_files SET missing_since = 5 WHERE path = 'a/1.mp3'",
    )
    .await
    .unwrap();
    exec(
        &db,
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (1, 1, 'a/1.mp3', 'g', 1)",
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn deleting_a_user_deletes_their_devices() {
    let db = Db::open_in_memory().await.unwrap();
    exec(
        &db,
        "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'a', 'h', 'user')",
    )
    .await
    .unwrap();
    exec(
        &db,
        "INSERT INTO devices (user_id, name, token_hash) VALUES (1, 'x', 't')",
    )
    .await
    .unwrap();
    exec(&db, "DELETE FROM users WHERE id = 1").await.unwrap();
    assert_eq!(count(&db, "devices").await, 0);
}

#[tokio::test]
async fn a_work_with_items_cannot_be_deleted_but_credits_and_cover_go_with_it() {
    let db = Db::open_in_memory().await.unwrap();
    for sql in [
        "INSERT INTO libraries (id, name, root) VALUES (1, 'L', '/l')",
        "INSERT INTO works (id, title) VALUES (1, 'W')",
        "INSERT INTO authors (id, name, name_key) VALUES (1, 'A', 'a')",
        "INSERT INTO work_authors (work_id, author_id, role) VALUES (1, 1, 'author')",
        "INSERT INTO covers (work_id, path, source) VALUES (1, '/c.jpg', 'embedded')",
        "INSERT INTO items (id, library_id, work_id, kind, root_path) VALUES (1, 1, 1, 'audio', 'a')",
        "INSERT INTO item_files (item_id, library_id, path, fingerprint, size) VALUES (1, 1, 'a/1.mp3', 'f', 1)",
        "INSERT INTO chapters (item_id, position, title, start_s) VALUES (1, 0, 'c', 0)",
    ] {
        exec(&db, sql).await.unwrap();
    }
    let err = exec(&db, "DELETE FROM works WHERE id = 1")
        .await
        .unwrap_err();
    // RESTRICT is reported as a trigger-class constraint error, not FOREIGN KEY (787).
    assert!(err.to_string().contains("FOREIGN KEY"), "{err}");
    for table in [
        "works",
        "items",
        "item_files",
        "chapters",
        "covers",
        "work_authors",
    ] {
        assert_eq!(count(&db, table).await, 1, "{table}: nothing was deleted");
    }

    // Without items the work goes, and takes its credits and cover with it.
    exec(&db, "DELETE FROM items WHERE id = 1").await.unwrap();
    for table in ["item_files", "chapters"] {
        assert_eq!(count(&db, table).await, 0, "{table} follow their item");
    }
    exec(&db, "DELETE FROM works WHERE id = 1").await.unwrap();
    for table in ["works", "work_authors", "covers"] {
        assert_eq!(count(&db, table).await, 0, "{table}");
    }
    assert_eq!(
        count(&db, "authors").await,
        1,
        "authors outlive their works"
    );
}

#[tokio::test]
async fn deleting_a_series_keeps_its_works_and_authors_in_use_cannot_be_deleted() {
    let db = Db::open_in_memory().await.unwrap();
    for sql in [
        "INSERT INTO series (id, name, name_key) VALUES (1, 'S', 's')",
        "INSERT INTO works (id, title, series_id, series_index) VALUES (1, 'W', 1, 2.5)",
        "INSERT INTO authors (id, name, name_key) VALUES (1, 'A', 'a')",
        "INSERT INTO work_authors (work_id, author_id, role) VALUES (1, 1, 'author')",
    ] {
        exec(&db, sql).await.unwrap();
    }
    // RESTRICT is reported by SQLite as a trigger-class constraint error, not FOREIGN KEY (787).
    let err = exec(&db, "DELETE FROM authors WHERE id = 1")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("FOREIGN KEY"), "{err}");

    exec(&db, "DELETE FROM series WHERE id = 1").await.unwrap();
    let (series_id,): (Option<i64>,) = sqlx::query_as("SELECT series_id FROM works WHERE id = 1")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(series_id, None);
}
