//! Hidden works, folders, bookmarks and e-reader addresses (ADR 0014).

mod support;

use db::access::Access;
use db::annotations::{self, AddOutcome, AnnotationPatch, NewBookmark};
use db::collections::{
    self, CollectionPatch, MAX_DEPTH, NewCollection, UnderParent, Whose, WorksOutcome,
};
use db::filter::Filter;
use db::works::{Sort, SortKey, WorkFilter};
use db::{Error, ItemKind, ereaders, hidden, items, progress, series, works};
use support::World;

fn new(name: &str) -> NewCollection {
    NewCollection {
        name: name.into(),
        ..Default::default()
    }
}

fn titles(page: &works::WorkPage) -> Vec<&str> {
    page.works.iter().map(|w| w.work.title.as_str()).collect()
}

async fn list(w: &World, user: i64) -> Vec<String> {
    w.titles(user).await
}

// ---------------------------------------------------------------------------------------------
// Hidden works
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn hiding_removes_a_work_from_every_list_of_the_user_only() {
    let w = World::new().await;
    let a = w.access(w.alice).await;
    assert_eq!(
        hidden::hide(&w.db, &a, &[w.teen, w.teen, w.unrated], 10)
            .await
            .unwrap(),
        [w.teen, w.unrated]
    );
    assert_eq!(
        hidden::hide(&w.db, &a, &[w.teen], 11).await.unwrap(),
        Vec::<i64>::new(),
        "already hidden"
    );
    assert!(hidden::is_hidden(&w.db, w.alice, w.teen).await.unwrap());
    assert!(!hidden::is_hidden(&w.db, w.bob, w.teen).await.unwrap());
    // Search / list.
    assert_eq!(list(&w, w.alice).await.len(), 3);
    assert_eq!(
        list(&w, w.bob).await.len(),
        5,
        "other users are not affected"
    );
    let shown = works::search(
        &w.db,
        &a,
        &WorkFilter {
            include_hidden: true,
            ..Default::default()
        },
        50,
        0,
    )
    .await
    .unwrap();
    assert_eq!(shown.total, 5);
    assert_eq!(shown.works.iter().filter(|s| s.hidden).count(), 2, "marked");
    // Only the hidden ones.
    let only = hidden::list(&w.db, &a, 50, 0).await.unwrap();
    assert_eq!(only.total, 2);
    assert!(only.works.iter().all(|s| s.hidden));
    // Text search and smart-folder style filters leave them out too.
    let q = works::search(
        &w.db,
        &a,
        &WorkFilter {
            q: Some("teen".into()),
            ..Default::default()
        },
        10,
        0,
    )
    .await
    .unwrap();
    assert_eq!(q.total, 0);
    let f = WorkFilter {
        expr: Some(Filter::from_value(&serde_json::json!({"all": []})).unwrap()),
        ..Default::default()
    };
    assert_eq!(works::search(&w.db, &a, &f, 50, 0).await.unwrap().total, 3);
    // The OPDS lists.
    assert_eq!(db::catalog::all(&w.db, &a, 50, 0).await.unwrap().total, 3);
    assert_eq!(
        db::catalog::search(&w.db, &a, "teen", 50, 0)
            .await
            .unwrap()
            .total,
        0
    );
    assert_eq!(
        db::catalog::authors(&w.db, &a, 10, 0).await.unwrap().rows[0].works,
        3
    );
    // Continue.
    let item = items::for_work(&w.db, w.teen).await.unwrap()[0].id;
    progress::put(
        &w.db,
        w.alice,
        item,
        &progress::NewProgress {
            locator_json: "{}".into(),
            percent: 10.0,
            position_s: None,
            updated_at: 5,
            device_id: None,
        },
        5,
    )
    .await
    .unwrap();
    assert!(
        progress::continue_list(&w.db, &a, false, 10, 0)
            .await
            .unwrap()
            .is_empty()
    );
    let c = progress::continue_list(&w.db, &a, true, 10, 0)
        .await
        .unwrap();
    assert_eq!((c.len(), c[0].hidden), (1, true));
    // Series pages.
    let sid = works::series_get_or_create(&w.db, "Saga").await.unwrap();
    sqlx::query("UPDATE works SET series_id = ? WHERE id IN (?, ?)")
        .bind(sid)
        .bind(w.teen)
        .bind(w.mature)
        .execute(w.db.pool())
        .await
        .unwrap();
    assert_eq!(
        series::get(&w.db, &a, sid, false)
            .await
            .unwrap()
            .unwrap()
            .work_count,
        1
    );
    assert_eq!(series::works(&w.db, &a, sid, false).await.unwrap().len(), 1);
    let with = series::works(&w.db, &a, sid, true).await.unwrap();
    assert_eq!(with.len(), 2);
    assert!(with.iter().any(|s| s.hidden));
    // A series whose works are all hidden leaves the list unless asked.
    hidden::hide(&w.db, &a, &[w.mature], 12).await.unwrap();
    assert!(series::get(&w.db, &a, sid, false).await.unwrap().is_none());
    let filter = series::SeriesFilter {
        include_hidden: true,
        ..Default::default()
    };
    assert_eq!(
        series::list(&w.db, &a, &filter, 50, 0).await.unwrap().total,
        1
    );
    assert_eq!(
        series::list(&w.db, &a, &Default::default(), 50, 0)
            .await
            .unwrap()
            .total,
        0
    );
    // Not a security boundary: the work is still accessible.
    assert!(a.can_access_work(&w.db, w.teen).await.unwrap());
}

#[tokio::test]
async fn unhiding_and_the_changes_feed() {
    let w = World::new().await;
    let a = w.access(w.alice).await;
    hidden::hide(&w.db, &a, &[w.teen], 10).await.unwrap();
    assert!(hidden::unhide(&w.db, w.alice, w.teen, 20).await.unwrap());
    assert!(
        !hidden::unhide(&w.db, w.alice, w.teen, 21).await.unwrap(),
        "not hidden any more"
    );
    assert!(!hidden::unhide(&w.db, w.bob, w.teen, 21).await.unwrap());
    assert_eq!(list(&w, w.alice).await.len(), 5);
    let feed = hidden::changed_since(&w.db, &a, 0).await.unwrap();
    assert_eq!(feed.len(), 1);
    assert_eq!(
        (feed[0].created_at, feed[0].updated_at, feed[0].deleted_at),
        (10, 20, Some(20))
    );
    assert!(
        hidden::changed_since(&w.db, &a, 21)
            .await
            .unwrap()
            .is_empty()
    );
    // Hiding again revives the same row.
    hidden::hide(&w.db, &a, &[w.teen], 30).await.unwrap();
    let feed = hidden::changed_since(&w.db, &a, 25).await.unwrap();
    assert_eq!((feed[0].updated_at, feed[0].deleted_at), (30, None));
    // A work the user cannot see cannot be hidden, and nothing else is hidden with it.
    db::users::update(
        &w.db,
        w.bob,
        &db::users::UserPatch {
            max_age_rating: Some(Some("Teen".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let b = w.access(w.bob).await;
    let e = hidden::hide(&w.db, &b, &[w.teen, w.mature], 40)
        .await
        .unwrap_err();
    assert!(matches!(e, Error::Invalid(_)));
    assert!(!hidden::is_hidden(&w.db, w.bob, w.teen).await.unwrap());
    // Nonexistent ids too.
    assert!(hidden::hide(&w.db, &a, &[99_999], 41).await.is_err());
    // The feed leaves out works the user may no longer see.
    hidden::hide(&w.db, &a, &[w.mature], 42).await.unwrap();
    db::users::update(
        &w.db,
        w.alice,
        &db::users::UserPatch {
            max_age_rating: Some(Some("Teen".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let a = w.access(w.alice).await;
    let ids: Vec<i64> = hidden::changed_since(&w.db, &a, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.work_id)
        .collect();
    assert_eq!(ids, [w.teen]);
}

// ---------------------------------------------------------------------------------------------
// Folders
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn folders_nest_up_to_eight_levels_and_never_loop() {
    let w = World::new().await;
    let me = w.alice;
    let mut parent = None;
    let mut ids = Vec::new();
    for level in 1..=MAX_DEPTH {
        let c = collections::create(
            &w.db,
            me,
            &NewCollection {
                parent_id: parent,
                ..new(&format!("level {level}"))
            },
            10,
        )
        .await
        .unwrap();
        assert_eq!(c.depth, level);
        parent = Some(c.id);
        ids.push(c.id);
    }
    let e = collections::create(
        &w.db,
        me,
        &NewCollection {
            parent_id: parent,
            ..new("too deep")
        },
        10,
    )
    .await
    .unwrap_err();
    assert!(matches!(&e, Error::Invalid(m) if m.contains('8')), "{e:?}");
    // No cycle: the root cannot move under its own descendant or itself.
    for target in [ids[3], ids[7], ids[0]] {
        let e = collections::move_to(&w.db, me, ids[0], Some(target), 20)
            .await
            .unwrap_err();
        assert!(matches!(e, Error::Invalid(_)), "{target}: {e:?}");
    }
    // Moving the level-2 subtree (7 levels) to the top keeps it within the limit...
    let moved = collections::move_to(&w.db, me, ids[1], None, 21)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((moved.parent_id, moved.depth), (None, 1));
    let deepest = collections::get_own(&w.db, me, ids[7])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(deepest.depth, 7, "the whole subtree moved up one level");
    // ...but moving it under the old root again would make 8 levels: allowed (1 + 7 = 8) ...
    collections::move_to(&w.db, me, ids[1], Some(ids[0]), 22)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        collections::get_own(&w.db, me, ids[7])
            .await
            .unwrap()
            .unwrap()
            .depth,
        8
    );
    // ...and one more level is not.
    let extra = collections::create(&w.db, me, &new("extra"), 23)
        .await
        .unwrap();
    let e = collections::move_to(&w.db, me, ids[0], Some(extra.id), 24)
        .await
        .unwrap_err();
    assert!(matches!(e, Error::Invalid(_)), "{e:?}");
    // The failed move changed nothing.
    assert_eq!(
        collections::get_own(&w.db, me, ids[0])
            .await
            .unwrap()
            .unwrap()
            .parent_id,
        None
    );
    // Unknown folders and other users' folders.
    assert!(
        collections::move_to(&w.db, w.bob, ids[0], None, 30)
            .await
            .unwrap()
            .is_none()
    );
    let e = collections::move_to(&w.db, w.bob, extra.id, Some(ids[0]), 30)
        .await
        .unwrap();
    assert!(e.is_none());
    let bob_folder = collections::create(&w.db, w.bob, &new("bob"), 31)
        .await
        .unwrap();
    let e = collections::move_to(&w.db, me, extra.id, Some(bob_folder.id), 32)
        .await
        .unwrap_err();
    assert!(matches!(e, Error::Invalid(_)));
    let e = collections::create(
        &w.db,
        me,
        &NewCollection {
            parent_id: Some(bob_folder.id),
            ..new("x")
        },
        33,
    )
    .await
    .unwrap_err();
    assert!(matches!(e, Error::Invalid(_)));
}

#[tokio::test]
async fn folder_validation() {
    let w = World::new().await;
    let me = w.alice;
    for bad in ["", "   ", &"x".repeat(201)] {
        assert!(
            matches!(
                collections::create(&w.db, me, &new(bad), 1).await,
                Err(Error::Invalid(_))
            ),
            "{bad:?}"
        );
    }
    let named = collections::create(&w.db, me, &new("  Reading  "), 1)
        .await
        .unwrap();
    assert_eq!(named.name, "Reading");
    // Smart folder rules.
    let smart = NewCollection {
        smart: true,
        filter_json: Some("{\"all\":[]}".into()),
        ..new("S")
    };
    assert!(
        collections::create(
            &w.db,
            me,
            &NewCollection {
                filter_json: None,
                ..smart.clone()
            },
            1
        )
        .await
        .is_err()
    );
    assert!(
        collections::create(
            &w.db,
            me,
            &NewCollection {
                ordered: true,
                ..smart.clone()
            },
            1
        )
        .await
        .is_err()
    );
    assert!(
        collections::create(
            &w.db,
            me,
            &NewCollection {
                smart: false,
                ..smart.clone()
            },
            1
        )
        .await
        .is_err(),
        "only smart folders have a filter"
    );
    let s = collections::create(&w.db, me, &smart, 1).await.unwrap();
    assert!(s.is_smart());
    // A smart folder cannot hold folders or works.
    assert!(
        collections::create(
            &w.db,
            me,
            &NewCollection {
                parent_id: Some(s.id),
                ..new("c")
            },
            1
        )
        .await
        .is_err()
    );
    let a = w.access(me).await;
    assert_eq!(
        collections::add_works(&w.db, &a, s.id, &[w.teen], 2)
            .await
            .unwrap(),
        WorksOutcome::NoSuchFolder
    );
    // Sibling order.
    let b = collections::create(&w.db, me, &new("B"), 2).await.unwrap();
    assert!(b.position > named.position);
    // Update.
    let p = CollectionPatch {
        name: Some("Renamed".into()),
        description: Some(Some(" about ".into())),
        shared: Some(true),
        ordered: Some(true),
        ..Default::default()
    };
    let u = collections::update(&w.db, &a, named.id, &p, 5)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            u.name.as_str(),
            u.description.as_deref(),
            u.is_shared(),
            u.ordered,
            u.updated_at
        ),
        ("Renamed", Some("about"), true, true, 5)
    );
    assert!(
        collections::update(
            &w.db,
            &a,
            s.id,
            &CollectionPatch {
                ordered: Some(true),
                ..Default::default()
            },
            6
        )
        .await
        .is_err()
    );
    assert!(
        collections::update(
            &w.db,
            &a,
            named.id,
            &CollectionPatch {
                filter_json: Some("{}".into()),
                ..Default::default()
            },
            6
        )
        .await
        .is_err()
    );
    assert!(
        collections::update(&w.db, &w.access(w.bob).await, named.id, &p, 6)
            .await
            .unwrap()
            .is_none(),
        "not bob's"
    );
    // The cover must be a work the user can see.
    let ok = CollectionPatch {
        cover_work_id: Some(Some(w.teen)),
        ..Default::default()
    };
    assert_eq!(
        collections::update(&w.db, &a, b.id, &ok, 7)
            .await
            .unwrap()
            .unwrap()
            .cover_work_id,
        Some(w.teen)
    );
    assert!(
        collections::update(
            &w.db,
            &a,
            b.id,
            &CollectionPatch {
                cover_work_id: Some(Some(9999)),
                ..Default::default()
            },
            8
        )
        .await
        .is_err()
    );
    let cleared = collections::update(
        &w.db,
        &a,
        b.id,
        &CollectionPatch {
            cover_work_id: Some(None),
            ..Default::default()
        },
        9,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cleared.cover_work_id, None);
}

#[tokio::test]
async fn members_order_and_removal() {
    let w = World::new().await;
    let me = w.alice;
    let a = w.access(me).await;
    let list_folder = collections::create(
        &w.db,
        me,
        &NewCollection {
            ordered: true,
            ..new("Order")
        },
        1,
    )
    .await
    .unwrap();
    let c = &list_folder;
    assert_eq!(
        collections::add_works(&w.db, &a, c.id, &[w.mature, w.teen, w.teen, w.unrated], 2)
            .await
            .unwrap(),
        WorksOutcome::Done(3)
    );
    assert_eq!(
        collections::add_works(&w.db, &a, c.id, &[w.teen, w.both], 3)
            .await
            .unwrap(),
        WorksOutcome::Done(1),
        "teen was in already"
    );
    let page = |sort: Option<Sort>| {
        let (db, a, c) = (w.db.clone(), a.clone(), c.clone());
        async move {
            collections::works(&db, &a, &c, sort, false, 50, 0)
                .await
                .unwrap()
        }
    };
    assert_eq!(
        titles(&page(None).await),
        ["Mature book", "Teen book", "Unrated book", "Everyone book"]
    );
    assert_eq!(page(None).await.total, 4);
    // Re-order: the listed ones first, then the rest in their old order.
    assert_eq!(
        collections::set_order(&w.db, me, c.id, &[w.both, w.unrated], 4)
            .await
            .unwrap(),
        WorksOutcome::Done(4)
    );
    assert_eq!(
        titles(&page(None).await),
        ["Everyone book", "Unrated book", "Mature book", "Teen book"]
    );
    // An explicit sort wins over the reading order.
    assert_eq!(
        titles(&page(Some(Sort::parse("title").unwrap())).await)[0],
        "Everyone book"
    );
    assert_eq!(
        titles(&page(Some(Sort::parse("-title").unwrap())).await)[0],
        "Unrated book"
    );
    // A work that is not in the folder cannot be ordered; an unordered folder has no order.
    let e = collections::set_order(&w.db, me, c.id, &[w.pending], 5)
        .await
        .unwrap_err();
    assert!(matches!(e, Error::Invalid(_)));
    let plain = collections::create(&w.db, me, &new("Plain"), 1)
        .await
        .unwrap();
    assert!(
        collections::set_order(&w.db, me, plain.id, &[], 5)
            .await
            .is_err()
    );
    assert_eq!(
        collections::set_order(&w.db, w.bob, c.id, &[], 5)
            .await
            .unwrap(),
        WorksOutcome::NoSuchFolder
    );
    // Unknown or inaccessible works are refused as a whole.
    assert_eq!(
        collections::add_works(&w.db, &a, plain.id, &[w.teen, 99_999], 6)
            .await
            .unwrap(),
        WorksOutcome::NoSuchWork
    );
    assert_eq!(page_of(&w, &a, &plain).await, 0, "all or nothing");
    assert_eq!(
        collections::add_works(&w.db, &a, 99_999, &[w.teen], 6)
            .await
            .unwrap(),
        WorksOutcome::NoSuchFolder
    );
    assert_eq!(
        collections::add_works(&w.db, &w.access(w.bob).await, c.id, &[w.teen], 6)
            .await
            .unwrap(),
        WorksOutcome::NoSuchFolder,
        "not bob's folder"
    );
    // Removal, tombstones and coming back at the end.
    assert!(
        collections::remove_work(&w.db, me, c.id, w.unrated, 10)
            .await
            .unwrap()
    );
    assert!(
        !collections::remove_work(&w.db, me, c.id, w.unrated, 11)
            .await
            .unwrap()
    );
    assert!(
        !collections::remove_work(&w.db, w.bob, c.id, w.teen, 11)
            .await
            .unwrap(),
        "not bob's"
    );
    assert_eq!(
        titles(&page(None).await),
        ["Everyone book", "Mature book", "Teen book"]
    );
    let feed = collections::members_changed_since(&w.db, &a, 10)
        .await
        .unwrap();
    assert_eq!(feed.len(), 1);
    assert_eq!((feed[0].work_id, feed[0].deleted_at), (w.unrated, Some(10)));
    assert_eq!(
        collections::add_works(&w.db, &a, c.id, &[w.unrated], 12)
            .await
            .unwrap(),
        WorksOutcome::Done(1)
    );
    assert_eq!(
        titles(&page(None).await).last().copied(),
        Some("Unrated book")
    );
    // WorkDetail.collections.
    let of = collections::of_work(&w.db, me, w.teen).await.unwrap();
    assert_eq!(of, [(c.id, "Order".to_owned())]);
    assert!(
        collections::of_work(&w.db, w.bob, w.teen)
            .await
            .unwrap()
            .is_empty()
    );
    collections::remove_work(&w.db, me, c.id, w.teen, 13)
        .await
        .unwrap();
    assert!(
        collections::of_work(&w.db, me, w.teen)
            .await
            .unwrap()
            .is_empty()
    );
}

async fn page_of(w: &World, a: &Access, c: &collections::Collection) -> i64 {
    collections::works(&w.db, a, c, None, false, 50, 0)
        .await
        .unwrap()
        .total
}

#[tokio::test]
async fn shared_folders_show_each_viewer_only_what_they_may_access() {
    let w = World::new().await;
    let mine = w.access(w.alice).await;
    let c = collections::create(
        &w.db,
        w.alice,
        &NewCollection {
            shared: true,
            ..new("Shared")
        },
        1,
    )
    .await
    .unwrap();
    let private = collections::create(&w.db, w.alice, &new("Private"), 1)
        .await
        .unwrap();
    collections::add_works(&w.db, &mine, c.id, &[w.teen, w.mature, w.unrated], 2)
        .await
        .unwrap();
    // Bob may not see 17+ books.
    db::users::update(
        &w.db,
        w.bob,
        &db::users::UserPatch {
            max_age_rating: Some(Some("Teen".into())),
            allow_unrated: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let bob = w.access(w.bob).await;
    // He can read the shared one, not the private one.
    assert!(
        collections::get_readable(&w.db, w.bob, c.id)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        collections::get_readable(&w.db, w.bob, private.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        collections::get_own(&w.db, w.bob, c.id)
            .await
            .unwrap()
            .is_none(),
        "not his to change"
    );
    let found = collections::get_readable(&w.db, w.bob, c.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        titles(
            &collections::works(&w.db, &bob, &found, None, false, 50, 0)
                .await
                .unwrap()
        ),
        ["Teen book", "Unrated book"]
    );
    assert_eq!(
        titles(
            &collections::works(&w.db, &mine, &found, None, false, 50, 0)
                .await
                .unwrap()
        )
        .len(),
        3
    );
    // The lists: the work count is what the viewer may see.
    let rows = collections::list(&w.db, &bob, Whose::MineAndShared, UnderParent::Any)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].owner.as_str(), rows[0].work_count),
        ("alice", Some(2))
    );
    let rows = collections::list(&w.db, &mine, Whose::MineAndShared, UnderParent::Any)
        .await
        .unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| r.collection.name.as_str())
            .collect::<Vec<_>>(),
        ["Shared", "Private"]
    );
    assert_eq!(rows[0].work_count, Some(3));
    assert_eq!(
        collections::list(&w.db, &mine, Whose::SharedByOthers, UnderParent::Any)
            .await
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        collections::list(&w.db, &bob, Whose::SharedByOthers, UnderParent::Any)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        collections::list(&w.db, &bob, Whose::Mine, UnderParent::Any)
            .await
            .unwrap()
            .len(),
        0
    );
    // Unsharing hides it again.
    collections::update(
        &w.db,
        &mine,
        c.id,
        &CollectionPatch {
            shared: Some(false),
            ..Default::default()
        },
        3,
    )
    .await
    .unwrap();
    assert!(
        collections::get_readable(&w.db, w.bob, c.id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn smart_folders_are_evaluated_for_the_viewer() {
    let w = World::new().await;
    let mine = w.access(w.alice).await;
    let filter = "{\"all\":[{\"age_rating\":{\"max\":\"Mature 17+\"}}]}";
    let smart = collections::create(
        &w.db,
        w.alice,
        &NewCollection {
            smart: true,
            filter_json: Some(filter.into()),
            shared: true,
            ..new("Not adult")
        },
        1,
    )
    .await
    .unwrap();
    assert_eq!(
        collections::works(&w.db, &mine, &smart, None, false, 50, 0)
            .await
            .unwrap()
            .total,
        3
    );
    // Hidden works leave a smart folder unless asked for.
    hidden::hide(&w.db, &mine, &[w.teen], 2).await.unwrap();
    assert_eq!(
        collections::works(&w.db, &mine, &smart, None, false, 50, 0)
            .await
            .unwrap()
            .total,
        2
    );
    assert_eq!(
        collections::works(&w.db, &mine, &smart, None, true, 50, 0)
            .await
            .unwrap()
            .total,
        3
    );
    // Bob sees the same folder through his own access and his own hiding.
    db::users::update(
        &w.db,
        w.bob,
        &db::users::UserPatch {
            max_age_rating: Some(Some("Everyone".into())),
            allow_unrated: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let bob = w.access(w.bob).await;
    let page = collections::works(&w.db, &bob, &smart, None, false, 50, 0)
        .await
        .unwrap();
    assert_eq!(titles(&page), ["Everyone book"]);
    // The list shows no count for a smart folder.
    assert_eq!(
        collections::list(&w.db, &mine, Whose::Mine, UnderParent::Any)
            .await
            .unwrap()[0]
            .work_count,
        None
    );
    // A sort applies.
    let by = Some(Sort {
        key: SortKey::Title,
        reverse: true,
    });
    let page = collections::works(&w.db, &mine, &smart, by, true, 50, 0)
        .await
        .unwrap();
    assert_eq!(titles(&page), ["Teen book", "Mature book", "Everyone book"]);
}

#[tokio::test]
async fn deleting_a_folder_deletes_its_subtree_and_leaves_tombstones() {
    let w = World::new().await;
    let me = w.alice;
    let a = w.access(me).await;
    let root = collections::create(&w.db, me, &new("root"), 1)
        .await
        .unwrap();
    let child = collections::create(
        &w.db,
        me,
        &NewCollection {
            parent_id: Some(root.id),
            ..new("child")
        },
        1,
    )
    .await
    .unwrap();
    let other = collections::create(&w.db, me, &new("other"), 1)
        .await
        .unwrap();
    collections::add_works(&w.db, &a, child.id, &[w.teen], 2)
        .await
        .unwrap();
    assert!(collections::delete(&w.db, me, root.id, 50).await.unwrap());
    assert!(!collections::delete(&w.db, me, root.id, 51).await.unwrap());
    assert!(
        !collections::delete(&w.db, w.bob, other.id, 51)
            .await
            .unwrap(),
        "not bob's"
    );
    let rows = collections::list(&w.db, &a, Whose::Mine, UnderParent::Any)
        .await
        .unwrap();
    assert_eq!(
        rows.iter().map(|r| r.collection.id).collect::<Vec<_>>(),
        [other.id]
    );
    assert!(
        collections::get_readable(&w.db, me, child.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        collections::of_work(&w.db, me, w.teen)
            .await
            .unwrap()
            .is_empty()
    );
    // Both are tombstones in the feed.
    let feed = collections::changed_since(&w.db, me, 0).await.unwrap();
    let dead: Vec<i64> = feed
        .iter()
        .filter(|c| c.deleted_at == Some(50))
        .map(|c| c.id)
        .collect();
    assert_eq!(dead.len(), 2);
    assert!(
        feed.iter()
            .any(|c| c.id == other.id && c.deleted_at.is_none())
    );
    // Moving the other folder where the tombstones were is fine, and so is a new root.
    assert!(
        collections::move_to(&w.db, me, root.id, None, 60)
            .await
            .unwrap()
            .is_none(),
        "deleted"
    );
    // Roots / children listing.
    let a1 = collections::create(&w.db, me, &new("a1"), 61)
        .await
        .unwrap();
    let a2 = collections::create(
        &w.db,
        me,
        &NewCollection {
            parent_id: Some(a1.id),
            ..new("a2")
        },
        62,
    )
    .await
    .unwrap();
    let roots = collections::list(&w.db, &a, Whose::Mine, UnderParent::Roots)
        .await
        .unwrap();
    assert_eq!(roots.len(), 2);
    let kids = collections::list(&w.db, &a, Whose::Mine, UnderParent::Of(a1.id))
        .await
        .unwrap();
    assert_eq!(
        kids.iter().map(|r| r.collection.id).collect::<Vec<_>>(),
        [a2.id]
    );
    // Folders and hidden-works rows go with a user.
    assert!(db::users::delete(&w.db, me).await.is_ok());
}

// ---------------------------------------------------------------------------------------------
// Bookmarks
// ---------------------------------------------------------------------------------------------

fn bookmark(id: &str, page: i64) -> NewBookmark {
    NewBookmark {
        id: id.into(),
        locator_json: format!("{{\"type\":\"comic\",\"page\":{page},\"pages\":10}}"),
        page,
        color: None,
        note: None,
    }
}

#[tokio::test]
async fn bookmarks_are_one_per_page_and_private() {
    let w = World::new().await;
    let item = support::item(&w.db, w.teen, w.lib1, ItemKind::Comic, "comic").await;
    let created =
        annotations::add_bookmark(&w.db, w.alice, item, &bookmark("aaaaaaaa-0001", 3), 10)
            .await
            .unwrap();
    let AddOutcome::Created(first) = created else {
        panic!("{created:?}")
    };
    assert_eq!((first.kind.as_str(), first.created_at), ("bookmark", 10));
    // The same page again returns the first, with the new note.
    let again = annotations::add_bookmark(
        &w.db,
        w.alice,
        item,
        &NewBookmark {
            note: Some("great panel".into()),
            ..bookmark("aaaaaaaa-0002", 3)
        },
        11,
    )
    .await
    .unwrap();
    let AddOutcome::Existing(same) = again else {
        panic!("{again:?}")
    };
    assert_eq!(
        (same.id.as_str(), same.note.as_deref()),
        ("aaaaaaaa-0001", Some("great panel"))
    );
    // The same id again is a retry.
    assert!(matches!(
        annotations::add_bookmark(&w.db, w.alice, item, &bookmark("aaaaaaaa-0001", 3), 12)
            .await
            .unwrap(),
        AddOutcome::Existing(_)
    ));
    annotations::add_bookmark(&w.db, w.alice, item, &bookmark("aaaaaaaa-0003", 1), 13)
        .await
        .unwrap();
    let list = annotations::bookmarks(&w.db, w.alice, item).await.unwrap();
    assert_eq!(
        list.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(),
        ["aaaaaaaa-0003", "aaaaaaaa-0001"],
        "by page"
    );
    // Bob has his own and cannot take Alice's id.
    assert!(
        annotations::bookmarks(&w.db, w.bob, item)
            .await
            .unwrap()
            .is_empty()
    );
    let e = annotations::add_bookmark(&w.db, w.bob, item, &bookmark("aaaaaaaa-0001", 4), 14)
        .await
        .unwrap_err();
    assert!(matches!(e, Error::Conflict));
    assert!(
        annotations::get(&w.db, w.bob, "aaaaaaaa-0001")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        annotations::update(
            &w.db,
            w.bob,
            "aaaaaaaa-0001",
            &AnnotationPatch::default(),
            15
        )
        .await
        .unwrap()
        .is_none()
    );
    assert!(
        !annotations::delete(&w.db, w.bob, "aaaaaaaa-0001", 15)
            .await
            .unwrap()
    );
    // Update: absent stays, Some(None) clears.
    let u = annotations::update(
        &w.db,
        w.alice,
        "aaaaaaaa-0001",
        &AnnotationPatch {
            color: Some(Some("yellow".into())),
            ..Default::default()
        },
        16,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        (u.note.as_deref(), u.color.as_deref(), u.updated_at),
        (Some("great panel"), Some("yellow"), 16)
    );
    let u = annotations::update(
        &w.db,
        w.alice,
        "aaaaaaaa-0001",
        &AnnotationPatch {
            note: Some(None),
            ..Default::default()
        },
        17,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!((u.note, u.color.as_deref()), (None, Some("yellow")));
    // Delete leaves a tombstone, and the page can be bookmarked again.
    assert!(
        annotations::delete(&w.db, w.alice, "aaaaaaaa-0001", 20)
            .await
            .unwrap()
    );
    assert!(
        !annotations::delete(&w.db, w.alice, "aaaaaaaa-0001", 21)
            .await
            .unwrap()
    );
    assert_eq!(
        annotations::bookmarks(&w.db, w.alice, item)
            .await
            .unwrap()
            .len(),
        1
    );
    let a = w.access(w.alice).await;
    let feed = annotations::changed_since(&w.db, &a, 18).await.unwrap();
    assert_eq!((feed.len(), feed[0].deleted_at), (1, Some(20)));
    assert!(matches!(
        annotations::add_bookmark(&w.db, w.alice, item, &bookmark("aaaaaaaa-0004", 3), 22)
            .await
            .unwrap(),
        AddOutcome::Created(_)
    ));
    assert!(
        annotations::valid_id("0123456789abcdef")
            && !annotations::valid_id("short")
            && !annotations::valid_id("bad id with space")
    );
    // The feed only shows annotations of items the user can still see.
    db::users::update(
        &w.db,
        w.alice,
        &db::users::UserPatch {
            max_age_rating: Some(Some("Everyone".into())),
            allow_unrated: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        annotations::changed_since(&w.db, &w.access(w.alice).await, 0)
            .await
            .unwrap()
            .is_empty()
    );
}

// ---------------------------------------------------------------------------------------------
// E-readers
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn ereaders_are_per_user_unique_and_limited() {
    let w = World::new().await;
    let k = ereaders::add(&w.db, w.alice, "Kindle", "me@kindle.com")
        .await
        .unwrap();
    assert!(matches!(
        ereaders::add(&w.db, w.alice, "Again", "ME@kindle.com").await,
        Err(Error::Conflict)
    ));
    ereaders::add(&w.db, w.bob, "Kindle", "me@kindle.com")
        .await
        .unwrap();
    assert_eq!(ereaders::list(&w.db, w.alice).await.unwrap().len(), 1);
    assert!(ereaders::get(&w.db, w.bob, k.id).await.unwrap().is_none());
    assert!(!ereaders::delete(&w.db, w.bob, k.id).await.unwrap());
    for i in 1..ereaders::MAX_PER_USER {
        ereaders::add(&w.db, w.alice, "x", &format!("n{i}@kobo.com"))
            .await
            .unwrap();
    }
    let e = ereaders::add(&w.db, w.alice, "eleven", "eleven@kobo.com")
        .await
        .unwrap_err();
    assert!(matches!(e, Error::Invalid(_)));
    assert!(ereaders::delete(&w.db, w.alice, k.id).await.unwrap());
    assert!(
        ereaders::add(&w.db, w.alice, "eleven", "eleven@kobo.com")
            .await
            .is_ok()
    );
}
