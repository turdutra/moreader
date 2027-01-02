//! The maps of ebooks and audiobooks in step (ADR 0040).

use db::access::Access;
use db::in_step::{Candidate, StoredMap};
use db::items::{NewItem, NewItemFile};
use db::{Db, ItemKind, UserRole, in_step, libraries, progress, users, works};

#[tokio::test]
async fn candidates_by_last_use_and_the_stored_map() {
    let db = Db::open_in_memory().await.unwrap();
    let user = users::create(&db, "reader", "hash", UserRole::User)
        .await
        .unwrap();
    let library = libraries::create(&db, "Books", "/nowhere", None)
        .await
        .unwrap()
        .id;
    let work = works::insert(
        &db,
        &works::NewWork {
            title: "T".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (kind, name) in [
        (ItemKind::Epub, "a.epub"),
        (ItemKind::Epub, "b.epub"),
        (ItemKind::Audio, "a.m4b"),
    ] {
        let item = NewItem {
            library_id: library,
            work_id: work,
            kind,
            root_path: name.into(),
            duration_s: None,
            pages: None,
            files: vec![NewItemFile {
                path: name.into(),
                fingerprint: name.into(),
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        };
        ids.push(db::items::insert(&db, &item).await.unwrap());
    }
    let (first, second, audio) = (ids[0], ids[1], ids[2]);
    let access = Access::unrestricted(user.id);
    let epubs = |db| in_step::candidates(db, &access, work, ItemKind::Epub);
    let of = |item_id, used_at| Candidate { item_id, used_at };
    assert_eq!(
        epubs(&db).await.unwrap(),
        [of(first, None), of(second, None)]
    );
    progress::put(
        &db,
        user.id,
        second,
        &progress::NewProgress {
            locator_json: "{}".into(),
            percent: 1.0,
            position_s: None,
            updated_at: 7,
            device_id: None,
        },
        7,
    )
    .await
    .unwrap();
    assert_eq!(
        epubs(&db).await.unwrap(),
        [of(second, Some(7)), of(first, None)]
    );

    assert_eq!(in_step::get(&db, first, audio).await.unwrap(), None);
    let map = |level, ebook: &str, json: Option<&str>| StoredMap {
        ebook_fingerprint: ebook.into(),
        audio_fingerprint: "a".into(),
        level,
        map_json: json.map(Into::into),
        made_at: 1,
    };
    let fine = map(2, "1", Some("{}"));
    in_step::put(&db, first, audio, &fine).await.unwrap();
    // A coarser map of the same files does not replace it; of other files it does.
    in_step::put(&db, first, audio, &map(1, "1", None))
        .await
        .unwrap();
    assert_eq!(in_step::get(&db, first, audio).await.unwrap(), Some(fine));
    let other = map(1, "2", None);
    in_step::put(&db, first, audio, &other).await.unwrap();
    assert_eq!(in_step::get(&db, first, audio).await.unwrap(), Some(other));
}
