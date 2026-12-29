//! Migration 0006: app passwords, KOReader progress and the KOReader file hash.

use db::app_passwords::{self, Purpose};
use db::items::{self, NewItem, NewItemFile};
use db::kosync::{self, Progress};
use db::works::{self, NewWork};
use db::{Db, Error, ItemKind, UserRole, libraries, users};

async fn user(db: &Db, name: &str) -> i64 {
    users::create(db, name, "hash", UserRole::User)
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn app_password_lifecycle() {
    let db = Db::open_in_memory().await.unwrap();
    let alice = user(&db, "alice").await;
    let bob = user(&db, "bob").await;

    let first = app_passwords::create(&db, alice, "Kobo", Purpose::Any, "h1", "k1")
        .await
        .unwrap();
    let second = app_passwords::create(&db, alice, "Moon", Purpose::Opds, "h2", "k2")
        .await
        .unwrap();
    assert_eq!(first.purpose, Purpose::Any);
    assert_eq!(first.last_used, None);
    assert!(first.created_at > 0);
    assert!(
        !format!("{first:?}").contains("h1"),
        "hashes stay out of Debug"
    );

    // Newest first, per user.
    let listed = app_passwords::list_for_user(&db, alice).await.unwrap();
    assert_eq!(
        listed.iter().map(|p| p.id).collect::<Vec<_>>(),
        [second.id, first.id]
    );
    assert!(
        app_passwords::list_for_user(&db, bob)
            .await
            .unwrap()
            .is_empty()
    );

    // The secret hash is unique.
    let err = app_passwords::create(&db, bob, "x", Purpose::Kosync, "h1", "k")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");

    app_passwords::touch(&db, first.id, 1_900_000_000)
        .await
        .unwrap();
    let listed = app_passwords::list_for_user(&db, alice).await.unwrap();
    assert_eq!(listed[1].last_used, Some(1_900_000_000));

    // Only the owner can revoke.
    assert!(
        !app_passwords::delete_for_user(&db, first.id, bob)
            .await
            .unwrap()
    );
    assert!(
        app_passwords::delete_for_user(&db, first.id, alice)
            .await
            .unwrap()
    );
    assert!(
        !app_passwords::delete_for_user(&db, first.id, alice)
            .await
            .unwrap()
    );
    assert_eq!(
        app_passwords::list_for_user(&db, alice)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn purposes_allow_what_they_say() {
    assert!(Purpose::Any.allows(Purpose::Opds) && Purpose::Any.allows(Purpose::Kosync));
    assert!(Purpose::Opds.allows(Purpose::Opds) && !Purpose::Opds.allows(Purpose::Kosync));
    assert!(Purpose::Kosync.allows(Purpose::Kosync) && !Purpose::Kosync.allows(Purpose::Opds));
    for p in [Purpose::Opds, Purpose::Kosync, Purpose::Any] {
        assert_eq!(p.as_str().parse(), Ok(p));
    }
    assert!("everything".parse::<Purpose>().is_err());
}

#[tokio::test]
async fn deleting_a_user_deletes_their_app_passwords_and_progress() {
    let db = Db::open_in_memory().await.unwrap();
    let alice = user(&db, "alice").await;
    app_passwords::create(&db, alice, "Kobo", Purpose::Any, "h1", "k1")
        .await
        .unwrap();
    kosync::put_progress(&db, &progress(alice, "doc", "p", 0.5, 10))
        .await
        .unwrap();
    sqlx_delete_user(&db, alice).await;
    assert!(
        app_passwords::list_for_user(&db, alice)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        kosync::get_progress(&db, alice, "doc")
            .await
            .unwrap()
            .is_none()
    );
}

async fn sqlx_delete_user(db: &Db, id: i64) {
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await
        .unwrap();
}

fn progress(user_id: i64, document: &str, pos: &str, pct: f64, at: i64) -> Progress {
    Progress {
        user_id,
        document: document.into(),
        progress: pos.into(),
        percentage: pct,
        device: "Kobo".into(),
        device_id: "ABC".into(),
        updated_at: at,
    }
}

#[tokio::test]
async fn progress_is_kept_per_user_and_document_and_replaced() {
    let db = Db::open_in_memory().await.unwrap();
    let alice = user(&db, "alice").await;
    let bob = user(&db, "bob").await;
    assert_eq!(kosync::get_progress(&db, alice, "doc").await.unwrap(), None);

    kosync::put_progress(&db, &progress(alice, "doc", "/body/1", 0.25, 100))
        .await
        .unwrap();
    kosync::put_progress(&db, &progress(bob, "doc", "/body/9", 0.9, 150))
        .await
        .unwrap();
    kosync::put_progress(&db, &progress(alice, "doc", "/body/2", 0.5, 200))
        .await
        .unwrap();
    kosync::put_progress(&db, &progress(alice, "other", "7", 0.1, 50))
        .await
        .unwrap();

    let got = kosync::get_progress(&db, alice, "doc")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got, progress(alice, "doc", "/body/2", 0.5, 200));
    let theirs = kosync::get_progress(&db, bob, "doc")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(theirs.progress, "/body/9");

    // Unlinked positions list with no file, most recent first.
    let all = kosync::list_progress(&db, &db::access::Access::unrestricted(alice))
        .await
        .unwrap();
    assert_eq!(
        all.iter()
            .map(|m| m.progress.document.as_str())
            .collect::<Vec<_>>(),
        ["doc", "other"]
    );
    assert!(
        all.iter()
            .all(|m| m.file_id.is_none() && m.work_id.is_none())
    );
}

#[tokio::test]
async fn koreader_hashes_are_filled_in_and_link_progress_to_files() {
    let db = Db::open_in_memory().await.unwrap();
    let lib = libraries::create(&db, "Books", "/books", None)
        .await
        .unwrap()
        .id;
    let alice = user(&db, "alice").await;
    let work = works::insert(
        &db,
        &NewWork {
            title: "Dune".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let new_file = |path: &str, fp: &str| NewItemFile {
        path: path.into(),
        fingerprint: fp.into(),
        size: 10,
        track_no: None,
        duration_s: None,
    };
    let epub = items::insert(
        &db,
        &NewItem {
            library_id: lib,
            work_id: work,
            kind: ItemKind::Epub,
            root_path: "Dune.epub".into(),
            duration_s: None,
            pages: None,
            files: vec![new_file("Dune.epub", "a")],
        },
    )
    .await
    .unwrap();
    // Audio is never hashed: KOReader does not read it.
    items::insert(
        &db,
        &NewItem {
            library_id: lib,
            work_id: work,
            kind: ItemKind::Audio,
            root_path: "Dune".into(),
            duration_s: None,
            pages: None,
            files: vec![new_file("Dune/01.mp3", "b")],
        },
    )
    .await
    .unwrap();
    let file = items::files(&db, epub).await.unwrap()[0].id;

    let todo = kosync::files_to_hash(&db, 0, 10).await.unwrap();
    assert_eq!(todo.len(), 1);
    assert_eq!(
        (todo[0].id, todo[0].library_id, todo[0].path.as_str()),
        (file, lib, "Dune.epub")
    );
    assert_eq!(kosync::file_md5(&db, file).await.unwrap(), None);

    kosync::put_progress(&db, &progress(alice, "abc123", "/body", 0.4, 1))
        .await
        .unwrap();
    assert!(
        kosync::list_progress(&db, &db::access::Access::unrestricted(alice))
            .await
            .unwrap()[0]
            .file_id
            .is_none()
    );

    kosync::set_file_md5(&db, file, "abc123").await.unwrap();
    assert!(kosync::files_to_hash(&db, 0, 10).await.unwrap().is_empty());
    assert_eq!(
        kosync::file_md5(&db, file).await.unwrap().as_deref(),
        Some("abc123")
    );
    let linked = &kosync::list_progress(&db, &db::access::Access::unrestricted(alice))
        .await
        .unwrap()[0];
    assert_eq!(
        (linked.file_id, linked.item_id, linked.work_id),
        (Some(file), Some(epub), Some(work))
    );

    // A file that is gone is not linked.
    items::mark_file_missing(&db, file, 5).await.unwrap();
    assert!(
        kosync::list_progress(&db, &db::access::Access::unrestricted(alice))
            .await
            .unwrap()[0]
            .file_id
            .is_none()
    );
    items::clear_file_missing(&db, file, 6).await.unwrap();

    // New content invalidates the hash, so the file is hashed again.
    items::update_file_content(&db, file, &new_file("Dune.epub", "c"), 7)
        .await
        .unwrap();
    assert_eq!(kosync::file_md5(&db, file).await.unwrap(), None);
    assert_eq!(kosync::files_to_hash(&db, 0, 10).await.unwrap().len(), 1);
    // `limit` is respected.
    assert!(kosync::files_to_hash(&db, 0, 0).await.unwrap().is_empty());
}
