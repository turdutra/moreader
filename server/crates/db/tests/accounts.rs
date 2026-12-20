//! Repository functions added for the accounts slice: listing, password change, deletion rules.

use db::users::DeleteOutcome;
use db::{Db, UserRole, devices, users};

async fn user(db: &Db, name: &str, role: UserRole) -> users::User {
    users::create(db, name, "hash", role).await.unwrap()
}

#[tokio::test]
async fn find_by_id_list_and_count_admins() {
    let db = Db::open_in_memory().await.unwrap();
    assert_eq!(users::find_by_id(&db, 1).await.unwrap(), None);
    assert!(users::list(&db).await.unwrap().is_empty());
    assert_eq!(users::count_admins(&db).await.unwrap(), 0);

    let a = user(&db, "alice", UserRole::Admin).await;
    let b = user(&db, "bob", UserRole::User).await;
    let c = user(&db, "carol", UserRole::Admin).await;

    assert_eq!(users::find_by_id(&db, b.id).await.unwrap(), Some(b.clone()));
    assert_eq!(users::list(&db).await.unwrap(), vec![a, b, c]);
    assert_eq!(users::count_admins(&db).await.unwrap(), 2);
}

#[tokio::test]
async fn create_if_empty_only_works_once() {
    let db = Db::open_in_memory().await.unwrap();
    let first = users::create_if_empty(&db, "root", "h", UserRole::Admin)
        .await
        .unwrap()
        .expect("the table was empty");
    assert_eq!(first.username, "root");
    assert_eq!(first.role, UserRole::Admin);

    let second = users::create_if_empty(&db, "other", "h", UserRole::Admin)
        .await
        .unwrap();
    assert_eq!(second, None);
    assert_eq!(users::count(&db).await.unwrap(), 1);
}

#[tokio::test]
async fn set_password_replaces_the_hash() {
    let db = Db::open_in_memory().await.unwrap();
    let u = user(&db, "alice", UserRole::User).await;
    assert!(users::set_password(&db, u.id, "new-hash").await.unwrap());
    let found = users::find_by_id(&db, u.id).await.unwrap().unwrap();
    assert_eq!(found.password_hash, "new-hash");
    assert!(!users::set_password(&db, 999, "x").await.unwrap());
}

#[tokio::test]
async fn delete_refuses_the_last_admin_and_cascades_to_devices() {
    let db = Db::open_in_memory().await.unwrap();
    let admin = user(&db, "alice", UserRole::Admin).await;
    let other_admin = user(&db, "carol", UserRole::Admin).await;
    let plain = user(&db, "bob", UserRole::User).await;
    devices::create(&db, plain.id, "phone", "t-bob")
        .await
        .unwrap();

    assert_eq!(
        users::delete(&db, 999).await.unwrap(),
        DeleteOutcome::NotFound
    );
    assert_eq!(
        users::delete(&db, plain.id).await.unwrap(),
        DeleteOutcome::Deleted
    );
    assert_eq!(
        devices::find_by_token_hash(&db, "t-bob").await.unwrap(),
        None,
        "devices are deleted with their user"
    );

    // Two admins: one can go, then the other is the last one and stays.
    assert_eq!(
        users::delete(&db, other_admin.id).await.unwrap(),
        DeleteOutcome::Deleted
    );
    assert_eq!(
        users::delete(&db, admin.id).await.unwrap(),
        DeleteOutcome::LastAdmin
    );
    assert_eq!(users::count(&db).await.unwrap(), 1);
}

#[tokio::test]
async fn device_listing_and_scoped_deletion() {
    let db = Db::open_in_memory().await.unwrap();
    let alice = user(&db, "alice", UserRole::User).await;
    let bob = user(&db, "bob", UserRole::User).await;
    let d1 = devices::create(&db, alice.id, "laptop", "t1")
        .await
        .unwrap();
    let d2 = devices::create(&db, alice.id, "phone", "t2").await.unwrap();
    let d3 = devices::create(&db, alice.id, "tablet", "t3")
        .await
        .unwrap();
    let b1 = devices::create(&db, bob.id, "bob-phone", "t4")
        .await
        .unwrap();
    devices::touch(&db, d1.id, 2_000_000_000).await.unwrap();
    devices::touch(&db, d2.id, 2_000_000_100).await.unwrap();

    let listed = devices::list_for_user(&db, alice.id).await.unwrap();
    let ids: Vec<i64> = listed.iter().map(|d| d.id).collect();
    assert_eq!(ids, vec![d2.id, d1.id, d3.id], "most recently seen first");
    assert!(devices::list_for_user(&db, 999).await.unwrap().is_empty());

    assert!(
        !devices::delete_for_user(&db, b1.id, alice.id)
            .await
            .unwrap(),
        "cannot delete someone else's device"
    );
    assert!(
        devices::delete_for_user(&db, d3.id, alice.id)
            .await
            .unwrap()
    );
    assert!(
        !devices::delete_for_user(&db, d3.id, alice.id)
            .await
            .unwrap()
    );

    assert_eq!(
        devices::delete_others(&db, alice.id, d1.id).await.unwrap(),
        1
    );
    let left = devices::list_for_user(&db, alice.id).await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, d1.id);
    assert_eq!(
        devices::list_for_user(&db, bob.id).await.unwrap().len(),
        1,
        "other users are untouched"
    );
}
