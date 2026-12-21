//! The queries behind one-time invite links (ADR 0021), and the race between two redeems on a
//! database with several connections.

use db::invites::{self, InviteAccess, RedeemOutcome, RevokeOutcome};
use db::{Db, Error, UserRole, libraries, users};

const NOW: i64 = 1_000_000;

fn hash(n: u32) -> String {
    format!("{n:064}")
}

async fn admin(db: &Db) -> i64 {
    users::create(db, "admin", "hash", UserRole::Admin)
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn an_invite_is_usable_until_it_expires_is_used_or_is_revoked() {
    let db = Db::open_in_memory().await.unwrap();
    let admin = admin(&db).await;
    let open = InviteAccess::default();
    let a = invites::create(&db, &hash(1), admin, &open, NOW, NOW + 10)
        .await
        .unwrap();
    assert_eq!(
        invites::usable_until(&db, &hash(1), NOW + 9).await.unwrap(),
        Some(NOW + 10)
    );
    // Expired from the second it names.
    for (h, at) in [(1, NOW + 10), (2, NOW)] {
        assert_eq!(
            invites::usable_until(&db, &hash(h), at).await.unwrap(),
            None
        );
        assert_eq!(
            invites::redeem(&db, &hash(h), "late", "hash", at)
                .await
                .unwrap(),
            RedeemOutcome::Unusable
        );
    }
    assert_eq!(users::count(&db).await.unwrap(), 1);
    assert_eq!(
        invites::revoke(&db, a.id).await.unwrap(),
        RevokeOutcome::Revoked
    );
    assert_eq!(
        invites::revoke(&db, a.id).await.unwrap(),
        RevokeOutcome::NotFound
    );
    assert_eq!(
        invites::usable_until(&db, &hash(1), NOW).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn redeeming_copies_the_access_and_a_taken_name_rolls_back() {
    let db = Db::open_in_memory().await.unwrap();
    let admin = admin(&db).await;
    let dir = tempfile::tempdir().unwrap();
    let lib = libraries::create(&db, "L", dir.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    let access = InviteAccess {
        limit_libraries: true,
        library_ids: vec![lib, lib],
        max_age_rating: Some("mature (17+)".to_owned()),
        allow_unrated: Some(true),
    };
    let made = invites::create(&db, &hash(1), admin, &access, NOW, NOW + 10)
        .await
        .unwrap();
    assert_eq!(made.access.library_ids, [lib]);
    assert_eq!(made.access.max_age_rating.as_deref(), Some("Mature 17+"));

    assert_eq!(
        invites::redeem(&db, &hash(1), "Admin", "hash", NOW + 1)
            .await
            .unwrap(),
        RedeemOutcome::UsernameTaken
    );
    assert_eq!(invites::list(&db).await.unwrap()[0].used_at, None);

    let RedeemOutcome::Redeemed(user) = invites::redeem(&db, &hash(1), "kid", "hash", NOW + 2)
        .await
        .unwrap()
    else {
        panic!("not redeemed");
    };
    assert_eq!(user.role, UserRole::User);
    assert_eq!(user.library_access, "some");
    assert_eq!(user.max_age_rating.as_deref(), Some("Mature 17+"));
    assert!(user.allow_unrated);
    assert_eq!(
        db::access::user_library_ids(&db, user.id).await.unwrap(),
        [lib]
    );
    let listed = &invites::list(&db).await.unwrap()[0];
    assert_eq!(listed.used_at, Some(NOW + 2));
    assert_eq!(listed.used_by_name.as_deref(), Some("kid"));
    assert_eq!(listed.created_by_name, "admin");
    assert_eq!(listed.library_ids, [lib]);
    assert_eq!(
        invites::revoke(&db, made.id).await.unwrap(),
        RevokeOutcome::Used
    );
    // The invite stays used when its account goes.
    users::delete(&db, user.id).await.unwrap();
    let listed = &invites::list(&db).await.unwrap()[0];
    assert_eq!(
        (listed.used_at, &listed.used_by_name),
        (Some(NOW + 2), &None)
    );
    assert_eq!(
        invites::usable_until(&db, &hash(1), NOW + 3).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn a_library_deleted_meanwhile_leaves_the_account_with_less() {
    let db = Db::open_in_memory().await.unwrap();
    let admin = admin(&db).await;
    let dir = tempfile::tempdir().unwrap();
    let lib = libraries::create(&db, "L", dir.path().to_str().unwrap(), None)
        .await
        .unwrap()
        .id;
    let access = InviteAccess {
        limit_libraries: true,
        library_ids: vec![lib],
        ..InviteAccess::default()
    };
    invites::create(&db, &hash(1), admin, &access, NOW, NOW + 10)
        .await
        .unwrap();
    libraries::delete(&db, lib).await.unwrap();
    let RedeemOutcome::Redeemed(user) = invites::redeem(&db, &hash(1), "kid", "hash", NOW + 1)
        .await
        .unwrap()
    else {
        panic!("not redeemed");
    };
    assert_eq!(user.library_access, "some");
    assert!(
        db::access::user_library_ids(&db, user.id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn access_that_cannot_be_meant_is_refused_and_nothing_is_stored() {
    let db = Db::open_in_memory().await.unwrap();
    let admin = admin(&db).await;
    for access in [
        InviteAccess {
            library_ids: vec![1],
            ..InviteAccess::default()
        },
        InviteAccess {
            limit_libraries: true,
            library_ids: vec![999],
            ..InviteAccess::default()
        },
        InviteAccess {
            max_age_rating: Some("spicy".to_owned()),
            ..InviteAccess::default()
        },
    ] {
        let refused = invites::create(&db, &hash(1), admin, &access, NOW, NOW + 1).await;
        assert!(matches!(refused, Err(Error::Invalid(_))), "{access:?}");
    }
    assert!(invites::list(&db).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn of_concurrent_redeems_exactly_one_wins() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path().join("moreader.db")).await.unwrap();
    let admin = admin(&db).await;
    for round in 0..20 {
        invites::create(
            &db,
            &hash(round),
            admin,
            &InviteAccess::default(),
            NOW,
            NOW + 10,
        )
        .await
        .unwrap();
        let mut tasks = tokio::task::JoinSet::new();
        for n in 0..4 {
            let db = db.clone();
            tasks.spawn(async move {
                let name = format!("u{round}-{n}");
                invites::redeem(&db, &hash(round), &name, "hash", NOW + 1)
                    .await
                    .unwrap()
            });
        }
        let outcomes = tasks.join_all().await;
        let won = outcomes
            .iter()
            .filter(|o| matches!(o, RedeemOutcome::Redeemed(_)))
            .count();
        assert_eq!(won, 1, "{outcomes:?}");
        assert!(
            outcomes
                .iter()
                .all(|o| !matches!(o, RedeemOutcome::UsernameTaken))
        );
    }
    assert_eq!(users::count(&db).await.unwrap(), 21);
}
