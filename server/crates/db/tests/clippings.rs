//! Clippings (migration 0016): they follow their item through a split and their work through a
//! merge, and outlive the item.

use db::access::Access;
use db::clippings::{self, NewClipping};
use db::items::{self, NewItem, NewItemFile};
use db::works::{self, NewWork};
use db::{Db, ItemKind, UserRole, edit, libraries, users};

async fn item(db: &Db, library: i64, work: i64, name: &str) -> i64 {
    items::insert(
        db,
        &NewItem {
            library_id: library,
            work_id: work,
            kind: ItemKind::Comic,
            root_path: name.into(),
            duration_s: None,
            pages: Some(3),
            files: vec![NewItemFile {
                path: name.into(),
                fingerprint: format!("fp-{name}"),
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap()
}

async fn work(db: &Db, title: &str) -> i64 {
    works::insert(
        db,
        &NewWork {
            title: title.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

fn page(id: &str) -> NewClipping {
    NewClipping {
        id: id.into(),
        kind: "page",
        page_index: Some(1),
        ..Default::default()
    }
}

#[tokio::test]
async fn clippings_follow_their_book() {
    let db = Db::open_in_memory().await.unwrap();
    let user = users::create(&db, "ana", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let access = Access::unrestricted(user);
    let library = libraries::create(&db, "Books", "/books", None)
        .await
        .unwrap()
        .id;
    let first = work(&db, "Saga").await;
    let a = item(&db, library, first, "a.cbz").await;
    let b = item(&db, library, first, "b.cbz").await;
    clippings::add(&db, user, a, &page("clipping-a"), 1)
        .await
        .unwrap();
    clippings::add(&db, user, b, &page("clipping-b"), 1)
        .await
        .unwrap();
    let of = |id: &'static str| {
        let (db, access) = (&db, &access);
        async move { clippings::get(db, access, id).await.unwrap().unwrap() }
    };

    // A split: the clipping goes with its item.
    let split = edit::split_item(&db, b, 2).await.unwrap().unwrap();
    assert_eq!(of("clipping-a").await.work_id, first);
    assert_eq!(of("clipping-b").await.work_id, split.new_work_id);

    // A purged item: the clipping stays on its work, with no place to open.
    sqlx::query("DELETE FROM items WHERE id = ?")
        .bind(a)
        .execute(db.pool())
        .await
        .unwrap();
    let orphan = of("clipping-a").await;
    assert_eq!((orphan.work_id, orphan.item_id), (first, None));

    // A merge moves both, the one without an item too.
    let target = work(&db, "Saga, all of it").await;
    edit::merge_works(&db, target, &[first, split.new_work_id], 3)
        .await
        .unwrap();
    assert_eq!(of("clipping-a").await.work_id, target);
    assert_eq!(of("clipping-b").await.work_id, target);
    assert_eq!(of("clipping-b").await.item_id, Some(b));
}
