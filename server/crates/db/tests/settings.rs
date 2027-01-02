//! Account settings (ADR 0025) and migration 0017, which adds them: accounts that already exist
//! count as set up, later ones do not.

use std::path::Path;

use db::settings::{self, Patch, Settings};
use db::{Db, UserRole, users};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

async fn database_before_0017(path: &Path) {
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
        .filter(|m| m.version < 17)
        .cloned()
        .collect();
    migrator.run(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'ana', 'h', 'user')",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
}

#[tokio::test]
async fn an_account_from_before_the_upgrade_is_not_asked_to_set_up_and_a_new_one_is() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    database_before_0017(&path).await;

    let db = Db::open(&path).await.unwrap();
    let old = settings::get(&db, 1).await.unwrap();
    assert_eq!(
        old,
        Settings {
            setup_done: true,
            ..Settings::default()
        }
    );

    let new = users::create(&db, "bob", "h", UserRole::User)
        .await
        .unwrap();
    assert_eq!(
        settings::get(&db, new.id).await.unwrap(),
        Settings::default()
    );
}

#[tokio::test]
async fn a_patch_changes_only_what_it_names_and_goes_with_the_account() {
    let db = Db::open_in_memory().await.unwrap();
    let id = users::create(&db, "ana", "h", UserRole::User)
        .await
        .unwrap()
        .id;

    let first = Patch {
        ui_language: Some("pt-BR".into()),
        translation_target: Some(Some("pt".into())),
        dictionaries: Some(vec!["en".into(), "fr".into()]),
        ..Patch::default()
    };
    settings::update(&db, id, first, 10).await.unwrap();
    let second = Patch {
        appearance: Some("dark".into()),
        setup_done: Some(true),
        ..Patch::default()
    };
    let all = settings::update(&db, id, second, 11).await.unwrap();
    assert_eq!(
        all,
        Settings {
            library_filter: None,
            library_sort: None,
            ui_language: Some("pt-BR".into()),
            appearance: Some("dark".into()),
            translation_target: Some("pt".into()),
            dictionaries: vec!["en".into(), "fr".into()],
            setup_done: true,
            keep_words: true,
        }
    );
    assert_eq!(settings::get(&db, id).await.unwrap(), all);

    let forget = Patch {
        translation_target: Some(None),
        ..Patch::default()
    };
    let all = settings::update(&db, id, forget, 12).await.unwrap();
    assert_eq!(all.translation_target, None);
    assert_eq!(all.appearance.as_deref(), Some("dark"));

    users::delete(&db, id).await.unwrap();
    let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM user_settings")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(rows, 0);
}
