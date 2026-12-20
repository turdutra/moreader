//! `db::access`: who sees which works, items, files and series (ADR 0014).

mod support;

use db::access::{self, Access};
use db::users::{self, UpdateOutcome, UserPatch};
use db::works::{WorkFilter, series_get_or_create};
use db::{
    Error, UserRole, items, kosync, libraries, progress, reads, reviews, series, stats, works,
};
use support::{World, sorted, user, work};

fn titles(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

const ALL: [&str; 5] = [
    "Everyone book",
    "Mature book",
    "Pending book",
    "Teen book",
    "Unrated book",
];

#[tokio::test]
async fn everyone_sees_everything_until_an_admin_restricts_them() {
    let w = World::new().await;
    assert_eq!(sorted(w.titles(w.alice).await), titles(&ALL));
    assert_eq!(sorted(w.titles(w.admin).await), titles(&ALL));
    assert!(w.access(w.alice).await.is_unrestricted());
}

#[tokio::test]
async fn library_access_limits_works_items_and_files() {
    let w = World::new().await;
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            limit_libraries: Some(true),
            library_ids: Some(vec![w.lib2]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let a = w.access(w.alice).await;
    assert_eq!(a.libraries, Some(vec![w.lib2]));
    // Only the works with an item in library 2.
    assert_eq!(
        sorted(w.titles(w.alice).await),
        titles(&["Everyone book", "Mature book"])
    );
    assert!(a.can_access_work(&w.db, w.mature).await.unwrap());
    assert!(a.can_access_work(&w.db, w.both).await.unwrap());
    assert!(!a.can_access_work(&w.db, w.teen).await.unwrap());
    assert!(
        !a.can_access_work(&w.db, 9999).await.unwrap(),
        "no such work"
    );
    // The work in both libraries shows only the item of library 2.
    let visible = items::for_work_visible(&w.db, &a, w.both).await.unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].library_id, w.lib2);
    let all_items = items::for_work(&w.db, w.both).await.unwrap();
    assert_eq!(all_items.len(), 2);
    let hidden_item = all_items.iter().find(|i| i.library_id == w.lib1).unwrap();
    assert!(!a.can_access_item(&w.db, hidden_item.id).await.unwrap());
    let hidden_file = items::files(&w.db, hidden_item.id).await.unwrap()[0].id;
    assert!(!a.can_access_file(&w.db, hidden_file).await.unwrap());
    let seen_file = items::files(&w.db, visible[0].id).await.unwrap()[0].id;
    assert!(a.can_access_file(&w.db, seen_file).await.unwrap());
    assert_eq!(
        a.visible_work_ids(&w.db, &[w.teen, w.mature, w.mature, 777, w.both])
            .await
            .unwrap(),
        [w.mature, w.both]
    );
    // The kinds a list shows are those of the visible items only.
    let page = works::search(&w.db, &a, &WorkFilter::default(), 50, 0)
        .await
        .unwrap();
    let both = page.works.iter().find(|s| s.work.id == w.both).unwrap();
    assert_eq!(both.kinds, [db::ItemKind::Pdf]);
    // Libraries.
    assert!(a.can_use_library(w.lib2) && !a.can_use_library(w.lib1));
    assert_eq!(
        libraries::work_count_visible(&w.db, &a, w.lib1)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        libraries::work_count_visible(&w.db, &a, w.lib2)
            .await
            .unwrap(),
        2
    );
    // 'some' with no library sees nothing; back to 'all' sees everything again (ids are kept).
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            library_ids: Some(vec![]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(w.titles(w.alice).await.is_empty());
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            limit_libraries: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(w.titles(w.alice).await.len(), 5);
    // An admin is never limited.
    users::update(
        &w.db,
        w.admin,
        &UserPatch {
            limit_libraries: Some(true),
            library_ids: Some(vec![]),
            max_age_rating: Some(Some("Everyone".into())),
            allow_unrated: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(w.titles(w.admin).await.len(), 5);
}

#[tokio::test]
async fn the_age_limit_uses_the_ordered_scale_and_allow_unrated() {
    let w = World::new().await;
    let set = |limit: Option<&str>, unrated: bool| {
        let db = w.db.clone();
        let alice = w.alice;
        let limit = limit.map(str::to_owned);
        async move {
            users::update(
                &db,
                alice,
                &UserPatch {
                    max_age_rating: Some(limit),
                    allow_unrated: Some(unrated),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
    };
    set(Some("Teen"), true).await;
    // Everyone, Teen pass; Mature 17+ does not; unrated and unknown text pass (allow_unrated).
    assert_eq!(
        sorted(w.titles(w.alice).await),
        titles(&["Everyone book", "Pending book", "Teen book", "Unrated book"])
    );
    set(Some("Teen"), false).await;
    assert_eq!(
        sorted(w.titles(w.alice).await),
        titles(&["Everyone book", "Teen book"])
    );
    set(Some("Everyone"), false).await;
    assert_eq!(w.titles(w.alice).await, ["Everyone book"]);
    set(Some("mature 17+"), false).await;
    assert_eq!(
        sorted(w.titles(w.alice).await),
        titles(&["Everyone book", "Mature book", "Teen book"])
    );
    set(Some("X18+"), false).await;
    assert_eq!(
        w.titles(w.alice).await.len(),
        3,
        "unrated stays out while not allowed"
    );
    set(None, false).await;
    assert_eq!(
        w.titles(w.alice).await.len(),
        5,
        "no limit: allow_unrated does not matter"
    );

    // The stored value is the canonical name, and an unknown one is refused.
    set(Some("ma15+"), true).await;
    assert_eq!(
        users::find_by_id(&w.db, w.alice)
            .await
            .unwrap()
            .unwrap()
            .max_age_rating
            .as_deref(),
        Some("MA15+")
    );
    let e = users::update(
        &w.db,
        w.alice,
        &UserPatch {
            max_age_rating: Some(Some("spicy".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&e, Error::Invalid(m) if m.contains("Teen")),
        "{e:?}"
    );
    // Items inherit the rating of their work.
    set(Some("Teen"), false).await;
    let a = w.access(w.alice).await;
    let mature_item = items::for_work(&w.db, w.mature).await.unwrap()[0].id;
    assert!(!a.can_access_item(&w.db, mature_item).await.unwrap());
    let teen_item = items::for_work(&w.db, w.teen).await.unwrap()[0].id;
    assert!(a.can_access_item(&w.db, teen_item).await.unwrap());
    // Both limits together: a work must pass both.
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            limit_libraries: Some(true),
            library_ids: Some(vec![w.lib2]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(w.titles(w.alice).await, ["Everyone book"]);
}

#[tokio::test]
async fn series_and_authors_exist_only_through_visible_works() {
    let w = World::new().await;
    let sid = series_get_or_create(&w.db, "Saga").await.unwrap();
    for work_id in [w.teen, w.mature] {
        sqlx::query("UPDATE works SET series_id = ? WHERE id = ?")
            .bind(sid)
            .bind(work_id)
            .execute(w.db.pool())
            .await
            .unwrap();
    }
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            max_age_rating: Some(Some("Teen".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let a = w.access(w.alice).await;
    let row = series::get(&w.db, &a, sid, false).await.unwrap().unwrap();
    assert_eq!(row.work_count, 1, "the 17+ work is not counted");
    let list = series::works(&w.db, &a, sid, false).await.unwrap();
    assert_eq!(
        list.iter()
            .map(|s| s.work.title.as_str())
            .collect::<Vec<_>>(),
        ["Teen book"]
    );
    assert!(a.can_access_series(&w.db, sid).await.unwrap());
    // A series whose works are all forbidden does not exist for the user.
    sqlx::query("UPDATE works SET series_id = NULL WHERE id = ?")
        .bind(w.teen)
        .execute(w.db.pool())
        .await
        .unwrap();
    assert!(!a.can_access_series(&w.db, sid).await.unwrap());
    assert!(series::get(&w.db, &a, sid, false).await.unwrap().is_none());
    assert!(
        series::list(&w.db, &a, &series::SeriesFilter::default(), 50, 0)
            .await
            .unwrap()
            .rows
            .is_empty()
    );
    let admin = w.access(w.admin).await;
    assert!(
        series::get(&w.db, &admin, sid, false)
            .await
            .unwrap()
            .is_some()
    );
    // Authors: 'Someone' has visible works, so it is fine; the catalogue counts only visible ones.
    assert!(a.can_access_author(&w.db, 1).await.unwrap());
    let authors = db::catalog::authors(&w.db, &a, 10, 0).await.unwrap();
    assert_eq!(authors.rows[0].works, 4, "the author's visible works");
}

#[tokio::test]
async fn progress_reads_reviews_stats_and_changes_follow_access() {
    let w = World::new().await;
    // Alice has progress, a finished read and a rating on a Teen and a Mature book.
    for (work_id, rating) in [(w.teen, 8), (w.mature, 10)] {
        let item = items::for_work(&w.db, work_id).await.unwrap()[0].id;
        progress::put(
            &w.db,
            w.alice,
            item,
            &progress::NewProgress {
                locator_json: "{}".into(),
                percent: 40.0,
                position_s: None,
                updated_at: 100,
                device_id: None,
            },
            100,
        )
        .await
        .unwrap();
        reads::insert(
            &w.db,
            w.alice,
            work_id,
            &reads::NewRead {
                status: db::reads::ReadStatus::Finished,
                started_on: None,
                finished_on: Some("2024-05-05".into()),
                format_hint: Some(db::reads::ReadFormat::Ebook),
            },
            200,
        )
        .await
        .unwrap();
        reviews::upsert(
            &w.db,
            w.alice,
            work_id,
            &reviews::NewReview {
                rating_half_stars: Some(rating),
                body: String::new(),
                private: false,
            },
            300,
        )
        .await
        .unwrap();
    }
    let unlimited = w.access(w.alice).await;
    assert_eq!(
        progress::continue_list(&w.db, &unlimited, false, 10)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        progress::changed_since(&w.db, &unlimited, 0)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        reads::changed_since(&w.db, &unlimited, 0)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        reviews::changed_since(&w.db, &unlimited, 0)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        stats::compute(&w.db, &unlimited, 2024)
            .await
            .unwrap()
            .all_time
            .books_finished,
        2
    );

    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            max_age_rating: Some(Some("Teen".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let a = w.access(w.alice).await;
    let cont = progress::continue_list(&w.db, &a, false, 10).await.unwrap();
    assert_eq!(
        cont.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(),
        ["Teen book"]
    );
    assert_eq!(
        progress::changed_since(&w.db, &a, 0).await.unwrap().len(),
        1
    );
    assert_eq!(reads::changed_since(&w.db, &a, 0).await.unwrap().len(), 1);
    assert_eq!(reviews::changed_since(&w.db, &a, 0).await.unwrap().len(), 1);
    let page = reads::list(&w.db, &a, &reads::ReadFilter::default(), 50, 0)
        .await
        .unwrap();
    assert_eq!((page.total, page.reads.len()), (1, 1));
    let st = stats::compute(&w.db, &a, 2024).await.unwrap();
    assert_eq!(st.all_time.books_finished, 1);
    assert_eq!(st.all_time.rating_count, 1);
    assert_eq!(st.available_years, [2024]);
    assert!(st.all_time.top_authors.iter().all(|t| t.books == 1));
    // Listening time of a forbidden item is not counted.
    let mature_item = items::for_work(&w.db, w.mature).await.unwrap()[0].id;
    let teen_item = items::for_work(&w.db, w.teen).await.unwrap()[0].id;
    for item in [mature_item, teen_item] {
        progress::add_listening(
            &w.db,
            w.alice,
            item,
            &progress::NewListening {
                started_at: 1_714_000_000,
                seconds: 600,
                device_id: None,
                client_id: None,
            },
        )
        .await
        .unwrap();
    }
    let secs = stats::listening_seconds(&w.db, &a, i64::MIN, i64::MAX)
        .await
        .unwrap();
    assert!((secs - 600.0).abs() < f64::EPSILON, "{secs}");
    let all = stats::listening_seconds(&w.db, &unlimited, i64::MIN, i64::MAX)
        .await
        .unwrap();
    assert!((all - 1200.0).abs() < f64::EPSILON);
}

#[tokio::test]
async fn kosync_mapping_ignores_forbidden_files() {
    let w = World::new().await;
    let mature_item = items::for_work(&w.db, w.mature).await.unwrap()[0].id;
    let file = items::files(&w.db, mature_item).await.unwrap()[0].id;
    kosync::set_file_md5(&w.db, file, "abc123").await.unwrap();
    let open = w.access(w.alice).await;
    assert!(
        kosync::item_for_document(&w.db, &open, "abc123")
            .await
            .unwrap()
            .is_some()
    );
    kosync::put_progress(
        &w.db,
        &kosync::Progress {
            user_id: w.alice,
            document: "abc123".into(),
            progress: "5".into(),
            percentage: 0.5,
            device: "kobo".into(),
            device_id: "1".into(),
            updated_at: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        kosync::list_progress(&w.db, &open).await.unwrap()[0].item_id,
        Some(mature_item)
    );
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            max_age_rating: Some(Some("Teen".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let a = w.access(w.alice).await;
    assert!(
        kosync::item_for_document(&w.db, &a, "abc123")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        kosync::list_progress(&w.db, &a).await.unwrap().is_empty(),
        "the mapped row is gone"
    );
}

#[tokio::test]
async fn updating_users_is_checked() {
    let w = World::new().await;
    // Unknown user, unknown library, and the last admin.
    assert_eq!(
        users::update(&w.db, 999, &UserPatch::default())
            .await
            .unwrap(),
        UpdateOutcome::NotFound
    );
    let e = users::update(
        &w.db,
        w.alice,
        &UserPatch {
            library_ids: Some(vec![w.lib1, 999]),
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(e, Error::Invalid(_)));
    assert!(
        access::user_library_ids(&w.db, w.alice)
            .await
            .unwrap()
            .is_empty(),
        "a refused update changes nothing"
    );
    let demote = UserPatch {
        role: Some(UserRole::User),
        ..Default::default()
    };
    assert_eq!(
        users::update(&w.db, w.admin, &demote).await.unwrap(),
        UpdateOutcome::LastAdmin
    );
    // With a second admin the first can step down.
    assert!(matches!(
        users::update(
            &w.db,
            w.bob,
            &UserPatch {
                role: Some(UserRole::Admin),
                ..Default::default()
            }
        )
        .await
        .unwrap(),
        UpdateOutcome::Updated(_)
    ));
    assert!(matches!(
        users::update(&w.db, w.admin, &demote).await.unwrap(),
        UpdateOutcome::Updated(_)
    ));
    assert_eq!(users::count_admins(&w.db).await.unwrap(), 1);
    // The admin screen's map.
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            library_ids: Some(vec![w.lib2, w.lib1]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let all = access::all_user_library_ids(&w.db).await.unwrap();
    assert_eq!(all[&w.alice], [w.lib1, w.lib2]);
    let extra = user(&w.db, "carol", UserRole::User).await;
    assert!(!all.contains_key(&extra));
    let _ = work; // used by other test files
    let _ = Access::unrestricted(0);
}
