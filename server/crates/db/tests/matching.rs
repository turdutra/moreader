//! Match state, candidates and provider records (migration 0004).

use db::items::{NewItem, NewItemFile};
use db::matching::{self, MatchState, NewCandidate};
use db::works::{self, NewWork};
use db::{Db, ItemKind};

async fn work_with_item(db: &Db, title: &str) -> i64 {
    let library = match db::libraries::list(db).await.unwrap().into_iter().next() {
        Some(l) => l,
        None => db::libraries::create(db, "L", "/l", None).await.unwrap(),
    };
    let work_id = works::insert(
        db,
        &NewWork {
            title: title.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    db::items::insert(
        db,
        &NewItem {
            library_id: library.id,
            work_id,
            kind: ItemKind::Epub,
            root_path: format!("{title}.epub"),
            duration_s: None,
            pages: None,
            files: vec![NewItemFile {
                path: format!("{title}.epub"),
                fingerprint: format!("fp-{title}"),
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap();
    work_id
}

fn candidate(provider: &str, id: &str, score: f64) -> NewCandidate {
    NewCandidate {
        provider: provider.into(),
        external_id: id.into(),
        score,
        candidate_json: format!(r#"{{"title":"{id}"}}"#),
    }
}

#[tokio::test]
async fn a_work_nobody_looked_at_has_no_state_and_is_pending() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    let b = work_with_item(&db, "B").await;
    assert_eq!(matching::get_match(&db, a).await.unwrap(), None);
    assert_eq!(matching::pending_works(&db, 100, 10).await.unwrap(), [a, b]);
    assert_eq!(matching::pending_works(&db, 100, 1).await.unwrap(), [a]);
}

#[tokio::test]
async fn set_match_stores_state_and_score_and_resets_failures() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    matching::record_failure(&db, a, "boom", 500, 100)
        .await
        .unwrap();
    matching::set_match(&db, a, MatchState::AutoMatched, Some(0.93), 200)
        .await
        .unwrap();
    let m = matching::get_match(&db, a).await.unwrap().unwrap();
    assert_eq!(m.state, MatchState::AutoMatched);
    assert_eq!(m.score, Some(0.93));
    assert_eq!(
        (m.attempts, m.last_error, m.next_attempt_at),
        (0, None, None)
    );
    assert_eq!(m.updated_at, 200);
    // Settled works are no longer pending.
    assert!(
        matching::pending_works(&db, 10_000, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn failures_count_up_and_delay_the_next_attempt() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    assert_eq!(
        matching::record_failure(&db, a, "timeout", 1_000, 100)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        matching::record_failure(&db, a, "again", 2_000, 200)
            .await
            .unwrap(),
        2
    );
    let m = matching::get_match(&db, a).await.unwrap().unwrap();
    assert_eq!(m.state, MatchState::Unmatched);
    assert_eq!(m.last_error.as_deref(), Some("again"));
    assert_eq!(m.next_attempt_at, Some(2_000));
    assert!(
        matching::pending_works(&db, 1_999, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(matching::pending_works(&db, 2_000, 10).await.unwrap(), [a]);
    assert_eq!(matching::next_retry_at(&db).await.unwrap(), Some(2_000));
}

#[tokio::test]
async fn works_with_only_missing_items_are_not_pending() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    let item = db::items::for_work(&db, a).await.unwrap()[0].id;
    db::items::mark_item_missing(&db, item, 50).await.unwrap();
    assert!(
        matching::pending_works(&db, 100, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn candidates_are_replaced_as_a_set_and_listed_best_first() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    let b = work_with_item(&db, "B").await;
    matching::replace_candidates(
        &db,
        a,
        &[
            candidate("openlibrary", "OL1", 0.5),
            candidate("hardcover", "7", 0.8),
        ],
    )
    .await
    .unwrap();
    matching::replace_candidates(&db, b, &[candidate("hardcover", "9", 0.4)])
        .await
        .unwrap();
    let ids = |v: Vec<matching::StoredCandidate>| {
        v.into_iter().map(|c| c.external_id).collect::<Vec<_>>()
    };
    assert_eq!(
        ids(matching::candidates(&db, a).await.unwrap()),
        ["7", "OL1"]
    );
    matching::replace_candidates(&db, a, &[candidate("googlebooks", "G1", 0.6)])
        .await
        .unwrap();
    assert_eq!(ids(matching::candidates(&db, a).await.unwrap()), ["G1"]);
    assert_eq!(ids(matching::candidates(&db, b).await.unwrap()), ["9"]);
    let one = matching::candidate(&db, a, "googlebooks", "G1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(one.score, 0.6);
    assert!(
        matching::candidate(&db, a, "googlebooks", "nope")
            .await
            .unwrap()
            .is_none()
    );
    matching::clear_candidates(&db, a).await.unwrap();
    assert!(matching::candidates(&db, a).await.unwrap().is_empty());
}

#[tokio::test]
async fn sources_keep_the_provider_record_and_when_it_was_applied() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    matching::upsert_source(&db, a, "openlibrary", "OL1", r#"{"v":1}"#, false, 100)
        .await
        .unwrap();
    let s = matching::sources(&db, a).await.unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].fetched_at, s[0].applied_at), (100, None));

    matching::upsert_source(&db, a, "openlibrary", "OL1", r#"{"v":2}"#, true, 200)
        .await
        .unwrap();
    // Seen again without applying: the application time stays.
    matching::upsert_source(&db, a, "openlibrary", "OL1", r#"{"v":3}"#, false, 300)
        .await
        .unwrap();
    matching::upsert_source(&db, a, "googlebooks", "G1", r#"{"g":1}"#, false, 150)
        .await
        .unwrap();
    let s = matching::sources(&db, a).await.unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].provider, "openlibrary", "newest first");
    assert_eq!(s[0].raw_json, r#"{"v":3}"#);
    assert_eq!((s[0].fetched_at, s[0].applied_at), (300, Some(200)));
}

#[tokio::test]
async fn the_inbox_lists_works_that_need_review_oldest_first() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    let b = work_with_item(&db, "B").await;
    let c = work_with_item(&db, "C").await;
    matching::set_match(&db, a, MatchState::NeedsReview, Some(0.4), 300)
        .await
        .unwrap();
    matching::set_match(&db, b, MatchState::NeedsReview, None, 100)
        .await
        .unwrap();
    matching::set_match(&db, c, MatchState::Confirmed, Some(1.0), 50)
        .await
        .unwrap();
    assert_eq!(matching::needs_review_count(&db).await.unwrap(), 2);
    let list = matching::needs_review(&db, 10, 0).await.unwrap();
    assert_eq!(list.iter().map(|m| m.work_id).collect::<Vec<_>>(), [b, a]);
    let page = matching::needs_review(&db, 1, 1).await.unwrap();
    assert_eq!(page[0].work_id, a);
}

#[tokio::test]
async fn deleting_a_work_deletes_its_matching_rows() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    matching::set_match(&db, a, MatchState::NeedsReview, None, 1)
        .await
        .unwrap();
    matching::replace_candidates(&db, a, &[candidate("p", "1", 0.1)])
        .await
        .unwrap();
    matching::upsert_source(&db, a, "p", "1", "{}", false, 1)
        .await
        .unwrap();
    let item = db::items::for_work(&db, a).await.unwrap()[0].id;
    let other = work_with_item(&db, "B").await;
    db::items::move_all_to_work(&db, a, other, 5).await.unwrap();
    let _ = item;
    assert!(works::delete(&db, a).await.unwrap());
    assert!(matching::get_match(&db, a).await.unwrap().is_none());
    assert!(matching::candidates(&db, a).await.unwrap().is_empty());
    assert!(matching::sources(&db, a).await.unwrap().is_empty());
}

#[test]
fn match_states_round_trip_through_text() {
    for s in [
        MatchState::Unmatched,
        MatchState::AutoMatched,
        MatchState::NeedsReview,
        MatchState::Confirmed,
        MatchState::NoMatch,
    ] {
        assert_eq!(s.as_str().parse::<MatchState>().unwrap(), s);
    }
    assert!("maybe".parse::<MatchState>().is_err());
}

#[tokio::test]
async fn the_database_rejects_an_unknown_state() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work_with_item(&db, "A").await;
    let err = sqlx::query("INSERT INTO work_match (work_id, state, updated_at) VALUES (?, 'x', 1)")
        .bind(a)
        .execute(db.pool())
        .await
        .unwrap_err();
    assert!(err.as_database_error().unwrap().is_check_violation());
}

#[tokio::test]
async fn works_of_libraries_without_lookups_are_left_out() {
    let db = Db::open_in_memory().await.unwrap();
    // The first library, where the helper puts its items: lookups are on by default.
    let public = db::libraries::create(&db, "L", "/l", None).await.unwrap();
    assert!(public.metadata_lookups);
    let private = db::libraries::create_with(&db, "P", "/p", None, false)
        .await
        .unwrap();
    assert!(!private.metadata_lookups);
    let open = work_with_item(&db, "Open").await;
    let closed = work_with_item(&db, "Closed").await;
    let both = work_with_item(&db, "Both").await;
    for (work, keep) in [(closed, false), (both, true)] {
        let item = NewItem {
            library_id: private.id,
            work_id: work,
            kind: ItemKind::Pdf,
            root_path: format!("{work}.pdf"),
            duration_s: None,
            pages: None,
            files: vec![NewItemFile {
                path: format!("{work}.pdf"),
                fingerprint: format!("private-{work}"),
                size: 1,
                track_no: None,
                duration_s: None,
            }],
        };
        db::items::insert(&db, &item).await.unwrap();
        if !keep {
            sqlx::query("DELETE FROM items WHERE work_id = ? AND library_id <> ?")
                .bind(work)
                .bind(private.id)
                .execute(db.pool())
                .await
                .unwrap();
        }
    }

    // Only when every item is in a library that opted out.
    for (work, allowed) in [(open, true), (closed, false), (both, true), (999, true)] {
        assert_eq!(
            matching::lookups_allowed(&db, work).await.unwrap(),
            allowed,
            "work {work}"
        );
    }
    assert_eq!(
        matching::pending_works(&db, 100, 10).await.unwrap(),
        [open, both]
    );
    // A failure from before the library opted out does not wake the job again and again.
    matching::record_failure(&db, closed, "down", 50, 10)
        .await
        .unwrap();
    assert_eq!(matching::next_retry_at(&db).await.unwrap(), None);
    matching::record_failure(&db, open, "down", 70, 10)
        .await
        .unwrap();
    assert_eq!(matching::next_retry_at(&db).await.unwrap(), Some(70));

    // Turned on again, it is due.
    db::libraries::update(
        &db,
        private.id,
        &db::libraries::LibraryUpdate {
            metadata_lookups: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(matching::next_retry_at(&db).await.unwrap(), Some(50));
    assert!(
        matching::pending_works(&db, 100, 10)
            .await
            .unwrap()
            .contains(&closed)
    );
}
