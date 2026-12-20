use db::{Db, Error, UserRole, devices, users};

#[tokio::test]
async fn create_find_and_count_users() {
    let db = Db::open_in_memory().await.unwrap();
    assert_eq!(users::count(&db).await.unwrap(), 0);
    assert_eq!(users::find_by_username(&db, "alice").await.unwrap(), None);

    let alice = users::create(&db, "Alice", "hash-a", UserRole::Admin)
        .await
        .unwrap();
    assert_eq!(alice.username, "Alice");
    assert_eq!(alice.password_hash, "hash-a");
    assert_eq!(alice.role, UserRole::Admin);
    assert!(alice.created_at > 0);
    users::create(&db, "bob", "hash-b", UserRole::User)
        .await
        .unwrap();

    assert_eq!(users::count(&db).await.unwrap(), 2);
    let found = users::find_by_username(&db, "ALICE").await.unwrap();
    assert_eq!(found, Some(alice), "lookup ignores case");
    let bob = users::find_by_username(&db, "bob").await.unwrap().unwrap();
    assert_eq!(bob.role, UserRole::User);
}

#[tokio::test]
async fn a_username_differing_only_by_case_is_a_conflict() {
    let db = Db::open_in_memory().await.unwrap();
    users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap();
    let err = users::create(&db, "ALICE", "h", UserRole::User)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    assert_eq!(users::count(&db).await.unwrap(), 1);
}

#[tokio::test]
async fn device_lifecycle() {
    let db = Db::open_in_memory().await.unwrap();
    let user = users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap();

    assert_eq!(devices::find_by_token_hash(&db, "t1").await.unwrap(), None);
    let device = devices::create(&db, user.id, "Pixel", "t1").await.unwrap();
    assert_eq!(device.user_id, user.id);
    assert_eq!(device.name, "Pixel");
    assert_eq!(device.token_hash, "t1");

    let found = devices::find_by_token_hash(&db, "t1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found, device);

    assert!(devices::touch(&db, device.id, 1_900_000_000).await.unwrap());
    let touched = devices::find_by_token_hash(&db, "t1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(touched.last_seen, 1_900_000_000);
    assert_eq!(
        touched.created_at, device.created_at,
        "touch only changes last_seen"
    );
    assert!(!devices::touch(&db, 9999, 1).await.unwrap());

    assert!(devices::delete(&db, device.id).await.unwrap());
    assert_eq!(devices::find_by_token_hash(&db, "t1").await.unwrap(), None);
    assert!(
        !devices::delete(&db, device.id).await.unwrap(),
        "already gone"
    );
}

#[tokio::test]
async fn token_hashes_are_unique_and_devices_need_an_existing_user() {
    let db = Db::open_in_memory().await.unwrap();
    let user = users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap();
    devices::create(&db, user.id, "a", "t").await.unwrap();
    let err = devices::create(&db, user.id, "b", "t").await.unwrap_err();
    assert!(matches!(err, Error::Conflict), "{err:?}");
    let err = devices::create(&db, user.id + 1, "c", "t2")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Sqlx(_)), "{err:?}");
}

#[tokio::test]
async fn debug_output_never_contains_secrets() {
    let db = Db::open_in_memory().await.unwrap();
    let user = users::create(
        &db,
        "alice",
        "$argon2id$secret-password-hash",
        UserRole::Admin,
    )
    .await
    .unwrap();
    let device = devices::create(&db, user.id, "Pixel", "secret-token-hash")
        .await
        .unwrap();

    for text in [
        format!("{user:?}"),
        format!("{user:#?}"),
        format!("{:?}", Some(&user)),
    ] {
        assert!(!text.contains("secret-password-hash"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
        assert!(text.contains("alice"), "other fields stay visible: {text}");
    }
    for text in [format!("{device:?}"), format!("{device:#?}")] {
        assert!(!text.contains("secret-token-hash"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
        assert!(text.contains("Pixel"), "other fields stay visible: {text}");
    }
    // The value itself is still there for the code that needs it.
    assert_eq!(user.password_hash, "$argon2id$secret-password-hash");
    assert_eq!(device.token_hash, "secret-token-hash");
}
