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
    assert_eq!(a.located_file(&w.db, hidden_file).await.unwrap(), None);
    assert_eq!(a.located_file(&w.db, 9999).await.unwrap(), None);
    let seen_file = items::files(&w.db, visible[0].id).await.unwrap()[0].id;
    assert!(a.can_access_file(&w.db, seen_file).await.unwrap());
    let located = a.located_file(&w.db, seen_file).await.unwrap().unwrap();
    let file = db::items::get_file(&w.db, seen_file)
        .await
        .unwrap()
        .unwrap();
    let library = db::libraries::get(&w.db, file.library_id).await.unwrap();
    assert_eq!(located.library_root, library.unwrap().root);
    assert_eq!(located.file, file);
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
        libraries::work_counts_visible(&w.db, &a).await.unwrap(),
        [(w.lib2, 2)].into(),
        "nothing about the other library"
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
            allow_unrated: Some(true),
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
                // After the read of 2024 below: she is reading it again, so it is in Continue.
                updated_at: 1_750_000_000,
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
            },
            300,
        )
        .await
        .unwrap();
    }
    let unlimited = w.access(w.alice).await;
    assert_eq!(
        progress::continue_list(&w.db, &unlimited, false, 10, 0)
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
    let cont = progress::continue_list(&w.db, &a, false, 10, 0)
        .await
        .unwrap();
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

// ---------------------------------------------------------------------------------------------
// Review fixes: age rating spellings, fail-closed limits, the unrated default, resync
// ---------------------------------------------------------------------------------------------

/// Spellings that used to count as "unrated" (they were not on the scale) and so passed the limit
/// of a user with `allow_unrated` on (the default).
const EXPLOIT_SPELLINGS: &[&str] = &[
    "18+",
    "R18 +",
    "R-18",
    "Adults Only 18 +",
    "adults only",
    "Adult",
    "Mature (17+)",
    "mature 17 +",
    "M",
    "m",
    "X",
    "XXX",
    "NSFW",
    "  MATURE 17+  ",
    "ADULTS ONLY 18+",
    "MA 15+",
    "15+",
];

/// Text nobody can map: restricted, never unrated.
const UNREADABLE: &[&str] = &["Spicy", "Mature 17+ (Manga)", "?", "for grown-ups"];

async fn limit_alice(w: &World, limit: &str, allow_unrated: Option<bool>) {
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            max_age_rating: Some(Some(limit.into())),
            allow_unrated,
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn exploit_spellings_are_stored_canonical_and_hidden_from_a_teen_limit() {
    let w = World::new().await;
    let mut hidden = Vec::new();
    for (i, text) in EXPLOIT_SPELLINGS.iter().enumerate() {
        let (id, item) = work(&w.db, &format!("Exploit {i}"), w.lib1, Some(*text)).await;
        let stored: Option<String> =
            sqlx::query_scalar("SELECT age_rating FROM works WHERE id = ?")
                .bind(id)
                .fetch_one(w.db.pool())
                .await
                .unwrap();
        assert!(
            stored.as_deref().is_some_and(domain::age::is_canonical),
            "{text:?} stored as {stored:?}"
        );
        hidden.push((id, item, format!("Exploit {i}")));
    }
    // allow_unrated explicitly ON (what the old default did): none of them is unrated.
    limit_alice(&w, "Teen", Some(true)).await;
    let a = w.access(w.alice).await;
    let seen = w.titles(w.alice).await;
    for (id, item, title) in &hidden {
        assert!(!seen.contains(title), "{title} is listed");
        assert!(!a.can_access_work(&w.db, *id).await.unwrap(), "{title}");
        assert!(!a.can_access_item(&w.db, *item).await.unwrap(), "{title}");
    }
    // And a user limited to the rank the spelling names sees it.
    limit_alice(&w, "Adults Only 18+", Some(true)).await;
    let seen = w.titles(w.alice).await;
    assert!(
        seen.contains(&"Exploit 0".to_owned()),
        "18+ passes an 18+ limit"
    );
    assert!(
        !seen.contains(&"Exploit 10".to_owned()),
        "X passes only an X18+ limit"
    );
}

#[tokio::test]
async fn unreadable_ratings_are_restricted_even_when_unrated_is_allowed() {
    let w = World::new().await;
    let mut ids = Vec::new();
    for (i, text) in UNREADABLE.iter().enumerate() {
        let (id, item) = work(&w.db, &format!("Odd {i}"), w.lib1, Some(*text)).await;
        ids.push((id, item, format!("Odd {i}")));
    }
    // Rows that skipped the normaliser entirely (written by hand, an old build): still restricted.
    for (i, raw) in [
        "R18 +",
        "18+",
        "Adults Only 18 +",
        "Mature (17+)",
        "\tTeen\n",
        "",
    ]
    .iter()
    .enumerate()
    {
        let (id, item) = work(&w.db, &format!("Raw {i}"), w.lib1, None).await;
        sqlx::query("UPDATE works SET age_rating = ? WHERE id = ?")
            .bind(*raw)
            .bind(id)
            .execute(w.db.pool())
            .await
            .unwrap();
        // A blank string is unrated; everything else that is not a name is restricted.
        if !raw.is_empty() {
            ids.push((id, item, format!("Raw {i}")));
        }
    }
    limit_alice(&w, "X18+", Some(true)).await;
    let a = w.access(w.alice).await;
    let seen = w.titles(w.alice).await;
    for (id, item, title) in &ids {
        assert!(!seen.contains(title), "{title} is listed");
        assert!(!a.can_access_work(&w.db, *id).await.unwrap(), "{title}");
        assert!(!a.can_access_item(&w.db, *item).await.unwrap(), "{title}");
    }
    assert!(
        seen.contains(&"Raw 5".to_owned()),
        "a blank rating is unrated"
    );
    assert!(seen.contains(&"Unrated book".to_owned()));
    assert!(
        seen.contains(&"Pending book".to_owned()),
        "'Rating Pending' means unrated"
    );
    // Not even an admin-set X18+ limit lets them in, and the admin sees them all.
    let admin = w.access(w.admin).await;
    for (id, _, _) in &ids {
        assert!(admin.can_access_work(&w.db, *id).await.unwrap());
    }
    // The list of what the normaliser could not read, for the admin.
    let odd = works::unreadable_age_ratings(&w.db).await.unwrap();
    let texts: Vec<&str> = odd.iter().map(|(t, _)| t.as_str()).collect();
    assert!(
        texts.contains(&"Spicy") && texts.contains(&"R18 +"),
        "{texts:?}"
    );
}

#[tokio::test]
async fn a_limit_that_cannot_be_read_is_the_strictest_not_no_limit() {
    let w = World::new().await;
    sqlx::query("UPDATE users SET max_age_rating = 'spicy' WHERE id = ?")
        .bind(w.alice)
        .execute(w.db.pool())
        .await
        .unwrap();
    let a = w.access(w.alice).await;
    assert_eq!(a.max_age_rank, Some(0));
    assert!(w.titles(w.alice).await.len() < 5);
    assert!(!a.is_unrestricted());
}

#[tokio::test]
async fn setting_a_limit_turns_allow_unrated_off_unless_said_otherwise() {
    let w = World::new().await;
    let unrated = |w: &World| {
        let db = w.db.clone();
        let id = w.alice;
        async move {
            users::find_by_id(&db, id)
                .await
                .unwrap()
                .unwrap()
                .allow_unrated
        }
    };
    assert!(
        unrated(&w).await,
        "the column default is still on (no limit)"
    );
    limit_alice(&w, "Teen", None).await;
    assert!(
        !unrated(&w).await,
        "a new limit defaults to restricting the unrated"
    );
    assert_eq!(
        sorted(w.titles(w.alice).await),
        titles(&["Everyone book", "Teen book"])
    );
    // Said explicitly: kept.
    limit_alice(&w, "Teen", Some(true)).await;
    assert!(unrated(&w).await);
    // Changing the limit does not touch a choice that was made.
    limit_alice(&w, "Everyone", None).await;
    assert!(unrated(&w).await);
    // Removing the limit and setting it again starts over from "off".
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            max_age_rating: Some(None),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    limit_alice(&w, "Teen", None).await;
    assert!(!unrated(&w).await);
    // An explicit "on" together with the first limit is honoured.
    users::update(
        &w.db,
        w.bob,
        &UserPatch {
            max_age_rating: Some(Some("Teen".into())),
            allow_unrated: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        users::find_by_id(&w.db, w.bob)
            .await
            .unwrap()
            .unwrap()
            .allow_unrated
    );
}

#[tokio::test]
async fn existing_ratings_are_normalised_when_the_database_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    let db = db::Db::open(&path).await.unwrap();
    let mut rows = Vec::new();
    for (i, raw) in [
        "R18 +",
        "18+",
        "Mature (17+)",
        "Rating Pending",
        "Spicy  stuff",
        "Teen",
        "  ",
    ]
    .iter()
    .enumerate()
    {
        let id = works::insert(
            &db,
            &works::NewWork {
                title: format!("Old {i}"),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE works SET age_rating = ?, updated_at = 5 WHERE id = ?")
            .bind(*raw)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
        rows.push(id);
    }
    db.close().await;
    let db = db::Db::open(&path).await.unwrap();
    let mut stored = Vec::new();
    for id in &rows {
        let (rating, updated): (Option<String>, i64) =
            sqlx::query_as("SELECT age_rating, updated_at FROM works WHERE id = ?")
                .bind(id)
                .fetch_one(db.pool())
                .await
                .unwrap();
        stored.push((rating, updated > 5));
    }
    let s = |t: &str, changed: bool| (Some(t.to_owned()), changed);
    assert_eq!(
        stored,
        [
            s("R18+", true),
            s("Adults Only 18+", true),
            s("Mature 17+", true),
            (None, true),
            s("Spicy stuff", true),
            s("Teen", false),
            (None, true),
        ]
    );
    // Opening again changes nothing.
    db.close().await;
    let db = db::Db::open(&path).await.unwrap();
    let again: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM works WHERE updated_at > 5")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(again, 6);
    assert_eq!(
        works::unreadable_age_ratings(&db).await.unwrap(),
        [("Spicy stuff".to_owned(), 1)]
    );
}

#[tokio::test]
async fn access_changed_at_moves_only_when_what_a_user_may_see_changes() {
    let w = World::new().await;
    let at = |w: &World, id: i64| {
        let db = w.db.clone();
        async move {
            users::find_by_id(&db, id)
                .await
                .unwrap()
                .unwrap()
                .access_changed_at
        }
    };
    assert_eq!(at(&w, w.alice).await, None);
    // A no-op patch changes nothing.
    users::update(
        &w.db,
        w.alice,
        &UserPatch {
            limit_libraries: Some(false),
            max_age_rating: Some(None),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(at(&w, w.alice).await, None);
    limit_alice(&w, "Teen", None).await;
    let first = at(&w, w.alice).await.expect("a limit is a change");
    assert!(first > 1_600_000_000);
    assert_eq!(at(&w, w.bob).await, None, "only that user");
    // Pin the stored time to see whether the next calls move it.
    sqlx::query("UPDATE users SET access_changed_at = 7 WHERE id = ?")
        .bind(w.alice)
        .execute(w.db.pool())
        .await
        .unwrap();
    limit_alice(&w, "Teen", Some(false)).await; // the same values again
    assert_eq!(at(&w, w.alice).await, Some(7), "same access: not a change");
    for patch in [
        UserPatch {
            limit_libraries: Some(true),
            library_ids: Some(vec![w.lib1]),
            ..Default::default()
        },
        UserPatch {
            library_ids: Some(vec![w.lib2]),
            ..Default::default()
        },
        UserPatch {
            allow_unrated: Some(true),
            ..Default::default()
        },
        UserPatch {
            max_age_rating: Some(Some("Everyone".into())),
            ..Default::default()
        },
        UserPatch {
            role: Some(UserRole::Admin),
            ..Default::default()
        },
        UserPatch {
            max_age_rating: Some(None),
            ..Default::default()
        },
    ] {
        sqlx::query("UPDATE users SET access_changed_at = 7 WHERE id = ?")
            .bind(w.alice)
            .execute(w.db.pool())
            .await
            .unwrap();
        users::update(&w.db, w.alice, &patch).await.unwrap();
        assert!(
            at(&w, w.alice).await.unwrap() > 7,
            "{patch:?} changes what alice may see"
        );
    }
    // The library list of a user who has no limit on libraries is not access.
    sqlx::query("UPDATE users SET access_changed_at = 7, library_access = 'all' WHERE id = ?")
        .bind(w.bob)
        .execute(w.db.pool())
        .await
        .unwrap();
    users::update(
        &w.db,
        w.bob,
        &UserPatch {
            library_ids: Some(vec![w.lib1]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(at(&w, w.bob).await, Some(7));
}

#[tokio::test]
async fn resync_is_needed_only_for_a_since_that_is_not_after_the_change() {
    let mut a = Access::unrestricted(1);
    assert!(!a.resync_needed(100), "never changed");
    a.access_changed_at = Some(100);
    assert!(a.resync_needed(100), "inclusive, like the feeds");
    assert!(a.resync_needed(99));
    assert!(!a.resync_needed(101), "the client read after the change");
    assert!(!a.resync_needed(0), "since=0 is a full read already");
}
