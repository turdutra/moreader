//! Resetting a password, signing a user out and purging idle sessions and app passwords.

use db::app_passwords::{self, Purpose};
use db::users::Revoked;
use db::{Db, UserRole, devices, users};

async fn user(db: &Db, name: &str) -> users::User {
    users::create(db, name, "hash-1", UserRole::User)
        .await
        .unwrap()
}

/// A session and an app password for `user`, both last used at `at`.
async fn sign_in(db: &Db, user: i64, tag: &str, at: i64) -> (i64, i64) {
    let device = devices::create(db, user, tag, &format!("token-{tag}"))
        .await
        .unwrap();
    devices::touch(db, device.id, at).await.unwrap();
    let app = app_passwords::create(db, user, tag, Purpose::Any, &format!("s-{tag}"), "k")
        .await
        .unwrap();
    app_passwords::touch(db, app.id, at).await.unwrap();
    (device.id, app.id)
}

async fn counts(db: &Db, user: i64) -> (usize, usize) {
    (
        devices::list_for_user(db, user).await.unwrap().len(),
        app_passwords::list_for_user(db, user).await.unwrap().len(),
    )
}

#[tokio::test]
async fn a_reset_replaces_the_hash_and_signs_out_only_that_user() {
    let db = Db::open_in_memory().await.unwrap();
    let a = user(&db, "a").await.id;
    let b = user(&db, "b").await.id;
    sign_in(&db, a, "a1", 10).await;
    sign_in(&db, a, "a2", 10).await;
    sign_in(&db, b, "b1", 10).await;

    let done = users::reset_password(&db, a, "hash-2", false)
        .await
        .unwrap();
    assert_eq!(
        done,
        Some(Revoked {
            sessions: 2,
            app_passwords: 0
        })
    );
    assert_eq!(counts(&db, a).await, (0, 2), "app passwords stay");
    assert_eq!(counts(&db, b).await, (1, 1));
    let hash = users::find_by_id(&db, a)
        .await
        .unwrap()
        .unwrap()
        .password_hash;
    assert_eq!(hash, "hash-2");

    let done = users::reset_password(&db, a, "hash-3", true)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(done.app_passwords, 2);
    assert_eq!(counts(&db, a).await, (0, 0));
    assert_eq!(counts(&db, b).await, (1, 1));
    assert_eq!(
        users::reset_password(&db, 999, "h", true).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn signing_a_user_out_keeps_app_passwords_unless_asked() {
    let db = Db::open_in_memory().await.unwrap();
    let a = user(&db, "a").await.id;
    sign_in(&db, a, "a1", 10).await;
    let done = users::sign_out(&db, a, false).await.unwrap().unwrap();
    assert_eq!((done.sessions, done.app_passwords), (1, 0));
    assert_eq!(counts(&db, a).await, (0, 1));
    let done = users::sign_out(&db, a, true).await.unwrap().unwrap();
    assert_eq!((done.sessions, done.app_passwords), (0, 1));
    assert_eq!(users::sign_out(&db, 999, true).await.unwrap(), None);
}

#[tokio::test]
async fn no_session_for_a_password_that_was_replaced_meanwhile() {
    let db = Db::open_in_memory().await.unwrap();
    let a = user(&db, "a").await.id;
    let ok = devices::create_if_password_unchanged(&db, a, "d", "t1", "hash-1")
        .await
        .unwrap();
    assert_eq!(ok.unwrap().user_id, a);
    users::reset_password(&db, a, "hash-2", false)
        .await
        .unwrap();
    let late = devices::create_if_password_unchanged(&db, a, "d", "t2", "hash-1")
        .await
        .unwrap();
    assert!(late.is_none());
    assert_eq!(counts(&db, a).await.0, 0);
}

#[tokio::test]
async fn a_password_change_does_not_overwrite_a_reset_made_meanwhile() {
    let db = Db::open_in_memory().await.unwrap();
    let a = user(&db, "a").await.id;
    users::reset_password(&db, a, "hash-2", false)
        .await
        .unwrap();
    assert!(
        !users::set_password_if_unchanged(&db, a, "hash-1", "mine")
            .await
            .unwrap()
    );
    assert!(
        users::set_password_if_unchanged(&db, a, "hash-2", "mine")
            .await
            .unwrap()
    );
    let hash = users::find_by_id(&db, a)
        .await
        .unwrap()
        .unwrap()
        .password_hash;
    assert_eq!(hash, "mine");
}

#[tokio::test]
async fn only_what_was_idle_before_the_cutoff_is_purged() {
    let db = Db::open_in_memory().await.unwrap();
    let a = user(&db, "a").await.id;
    let (old_device, old_app) = sign_in(&db, a, "old", 100).await;
    let (edge_device, edge_app) = sign_in(&db, a, "edge", 200).await;
    // Never used: counts from its creation (now), so it survives an early cutoff.
    app_passwords::create(&db, a, "new", Purpose::Any, "s-new", "k")
        .await
        .unwrap();

    assert_eq!(devices::delete_idle(&db, 200).await.unwrap(), 1);
    assert_eq!(app_passwords::delete_idle(&db, 200).await.unwrap(), 1);
    let left: Vec<i64> = devices::list_for_user(&db, a)
        .await
        .unwrap()
        .iter()
        .map(|d| d.id)
        .collect();
    assert_eq!(left, [edge_device]);
    assert_ne!(old_device, edge_device);
    let apps: Vec<i64> = app_passwords::list_for_user(&db, a)
        .await
        .unwrap()
        .iter()
        .map(|p| p.id)
        .collect();
    assert!(apps.contains(&edge_app) && !apps.contains(&old_app));
    assert_eq!(apps.len(), 2);
    // Far in the future everything is idle, the never-used one too.
    assert_eq!(app_passwords::delete_idle(&db, i64::MAX).await.unwrap(), 2);
}
