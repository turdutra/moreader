//! Editing, locking, merging and splitting works (db::edit).

use db::ContributorRole::{Author, Narrator};
use db::edit::{self, SeriesPatch, WorkPatch};
use db::items::{NewItem, NewItemFile};
use db::works::{self, NewContributor, NewWork};
use db::{Db, ItemKind};

async fn library(db: &Db) -> i64 {
    match db::libraries::list(db).await.unwrap().into_iter().next() {
        Some(l) => l.id,
        None => db::libraries::create(db, "L", "/l", None).await.unwrap().id,
    }
}

async fn work(db: &Db, title: &str, authors: &[&str]) -> i64 {
    works::insert(
        db,
        &NewWork {
            title: title.into(),
            isbn: Some("9780306406157".into()),
            description: Some("old".into()),
            authors: authors
                .iter()
                .map(|a| NewContributor::new(*a, Author))
                .collect(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

async fn item(db: &Db, work_id: i64, name: &str) -> i64 {
    let library_id = library(db).await;
    db::items::insert(
        db,
        &NewItem {
            library_id,
            work_id,
            kind: ItemKind::Epub,
            root_path: name.into(),
            duration_s: None,
            pages: None,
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

fn names(w: &works::WorkWithAuthors, role: db::ContributorRole) -> Vec<String> {
    w.authors
        .iter()
        .filter(|c| c.role == role)
        .map(|c| c.name.clone())
        .collect()
}

#[tokio::test]
async fn apply_changes_only_the_fields_in_the_patch() {
    let db = Db::open_in_memory().await.unwrap();
    let id = work(&db, "Old title", &["Ann"]).await;
    let patch = WorkPatch {
        title: Some("New title".into()),
        subtitle: Some(Some("Sub".into())),
        language: Some(Some("pt".into())),
        published_year: Some(Some(1999)),
        ..Default::default()
    };
    assert_eq!(
        patch.fields(),
        ["title", "subtitle", "language", "published_year"]
    );
    assert!(edit::apply(&db, id, &patch, &[], &[], 777).await.unwrap());
    let w = works::get(&db, id).await.unwrap().unwrap();
    assert_eq!(w.work.title, "New title");
    assert_eq!(w.work.subtitle.as_deref(), Some("Sub"));
    assert_eq!(w.work.language.as_deref(), Some("pt"));
    assert_eq!(w.work.published_year, Some(1999));
    assert_eq!(w.work.description.as_deref(), Some("old"), "untouched");
    assert_eq!(w.work.isbn.as_deref(), Some("9780306406157"));
    assert_eq!(w.work.updated_at, 777);
    assert_eq!(names(&w, Author), ["Ann"]);
    assert!(w.work.locked().is_empty(), "no lock was asked for");

    // Clearing.
    let clear = WorkPatch {
        subtitle: Some(None),
        isbn: Some(None),
        ..Default::default()
    };
    edit::apply(&db, id, &clear, &[], &[], 778).await.unwrap();
    let w = works::get(&db, id).await.unwrap().unwrap();
    assert_eq!((w.work.subtitle, w.work.isbn), (None, None));
}

#[tokio::test]
async fn a_missing_work_is_reported() {
    let db = Db::open_in_memory().await.unwrap();
    assert!(
        !edit::apply(&db, 99, &WorkPatch::default(), &[], &[], 1)
            .await
            .unwrap()
    );
    assert_eq!(edit::locked_fields(&db, 99).await.unwrap(), None);
}

#[tokio::test]
async fn locks_are_added_removed_and_unknown_names_ignored() {
    let db = Db::open_in_memory().await.unwrap();
    let id = work(&db, "T", &[]).await;
    let patch = WorkPatch {
        title: Some("Mine".into()),
        ..Default::default()
    };
    edit::apply(&db, id, &patch, &["title", "cover", "nonsense"], &[], 1)
        .await
        .unwrap();
    assert_eq!(
        edit::locked_fields(&db, id).await.unwrap().unwrap(),
        ["cover", "title"]
    );
    // Locking again does not repeat; unlock removes (and wins over lock).
    edit::apply(
        &db,
        id,
        &WorkPatch::default(),
        &["title"],
        &["cover", "title"],
        2,
    )
    .await
    .unwrap();
    assert!(
        edit::locked_fields(&db, id)
            .await
            .unwrap()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        works::get(&db, id)
            .await
            .unwrap()
            .unwrap()
            .work
            .locked_fields,
        "[]"
    );
}

#[tokio::test]
async fn series_are_created_or_reused_and_can_be_cleared() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work(&db, "A", &[]).await;
    let b = work(&db, "B", &[]).await;
    let set = |name: &str, index| WorkPatch {
        series: Some(Some(SeriesPatch {
            name: name.into(),
            index,
        })),
        ..Default::default()
    };
    edit::apply(&db, a, &set("Saga", Some(1.0)), &[], &[], 1)
        .await
        .unwrap();
    edit::apply(&db, b, &set("  saga ", Some(2.5)), &[], &[], 1)
        .await
        .unwrap();
    let (wa, wb) = (
        works::get(&db, a).await.unwrap().unwrap().work,
        works::get(&db, b).await.unwrap().unwrap().work,
    );
    assert_eq!(
        wa.series_id, wb.series_id,
        "same series ignoring case and spacing"
    );
    assert_eq!((wa.series_index, wb.series_index), (Some(1.0), Some(2.5)));
    assert_eq!(
        works::series_name(&db, wa.series_id.unwrap())
            .await
            .unwrap()
            .as_deref(),
        Some("Saga")
    );
    let clear = WorkPatch {
        series: Some(None),
        ..Default::default()
    };
    edit::apply(&db, a, &clear, &[], &[], 2).await.unwrap();
    let wa = works::get(&db, a).await.unwrap().unwrap().work;
    assert_eq!((wa.series_id, wa.series_index), (None, None));
}

#[tokio::test]
async fn credits_are_replaced_per_role_and_orphans_removed() {
    let db = Db::open_in_memory().await.unwrap();
    let id = work(&db, "T", &["Ann Author", "Bob Writer"]).await;
    let other = work(&db, "U", &["Bob Writer"]).await;
    let patch = WorkPatch {
        authors: Some(vec![
            "Cy Newman".into(),
            "  ann author ".into(),
            "CY newman".into(),
            " ".into(),
        ]),
        narrators: Some(vec!["Nora Voice".into()]),
        ..Default::default()
    };
    edit::apply(&db, id, &patch, &["authors", "narrators"], &[], 1)
        .await
        .unwrap();
    let w = works::get(&db, id).await.unwrap().unwrap();
    assert_eq!(
        names(&w, Author),
        ["Cy Newman", "Ann Author"],
        "order kept, repeats and blanks dropped"
    );
    assert_eq!(names(&w, Narrator), ["Nora Voice"]);
    // "Ann Author" was reused (same person), "Bob Writer" is still credited elsewhere.
    let authors: Vec<(String,)> = sqlx::query_as("SELECT name FROM authors ORDER BY name")
        .fetch_all(db.pool())
        .await
        .unwrap();
    let authors: Vec<_> = authors.into_iter().map(|a| a.0).collect();
    assert_eq!(
        authors,
        ["Ann Author", "Bob Writer", "Cy Newman", "Nora Voice"]
    );

    // Removing every narrator deletes the now unused person; the other roles stay.
    let none = WorkPatch {
        narrators: Some(vec![]),
        ..Default::default()
    };
    edit::apply(&db, id, &none, &[], &[], 2).await.unwrap();
    let w = works::get(&db, id).await.unwrap().unwrap();
    assert!(names(&w, Narrator).is_empty());
    assert_eq!(names(&w, Author).len(), 2);
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM authors WHERE name = 'Nora Voice'")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(n, 0);
    assert_eq!(
        names(&works::get(&db, other).await.unwrap().unwrap(), Author),
        ["Bob Writer"]
    );
}

#[tokio::test]
async fn merging_moves_the_items_and_deletes_the_emptied_works() {
    let db = Db::open_in_memory().await.unwrap();
    let into = work(&db, "Keep", &["Ann"]).await;
    let a = work(&db, "Dup A", &["Ann"]).await;
    let b = work(&db, "Dup B", &["Bob"]).await;
    let keep_item = item(&db, into, "keep.epub").await;
    let a_item = item(&db, a, "a.epub").await;
    let b_item = item(&db, b, "b.pdf").await;
    db::matching::set_match(&db, a, db::matching::MatchState::NeedsReview, None, 1)
        .await
        .unwrap();

    let out = edit::merge_works(&db, into, &[a, b, a, into, 4242], 900)
        .await
        .unwrap();
    assert_eq!(out.moved_items, 2);
    assert_eq!(out.deleted, [a, b]);
    for it in [keep_item, a_item, b_item] {
        assert_eq!(
            db::items::get(&db, it).await.unwrap().unwrap().work_id,
            into
        );
    }
    assert!(works::get(&db, a).await.unwrap().is_none());
    assert!(works::get(&db, b).await.unwrap().is_none());
    assert!(db::matching::get_match(&db, a).await.unwrap().is_none());
    let kept = works::get(&db, into).await.unwrap().unwrap();
    assert_eq!(kept.work.title, "Keep");
    assert_eq!(kept.work.updated_at, 900);
    assert_eq!(db::items::for_work(&db, into).await.unwrap().len(), 3);
    // Ana's file rows still exist: nothing was deleted with the work.
    assert_eq!(db::items::files(&db, a_item).await.unwrap().len(), 1);
}

#[tokio::test]
async fn merging_moves_reviews_and_reads_and_keeps_progress() {
    use db::reads::{self, NewRead, ReadStatus};
    use db::reviews::{self, NewReview};
    use db::{UserRole, users};

    let db = Db::open_in_memory().await.unwrap();
    let alice = users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let bob = users::create(&db, "bob", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let into = work(&db, "Keep", &["Ann"]).await;
    let a = work(&db, "Dup A", &["Ann"]).await;
    let b = work(&db, "Dup B", &["Ann"]).await;
    let a_item = item(&db, a, "a.epub").await;
    let review = |rating: i64, body: &str| NewReview {
        rating_half_stars: Some(rating),
        body: body.into(),
        private: false,
    };
    // alice: reviews on `into` (old) and `a` (newer): the newer one wins. bob: only on `b`.
    reviews::upsert(&db, alice, into, &review(2, "old"), 100)
        .await
        .unwrap();
    reviews::upsert(&db, alice, a, &review(9, "alice on a"), 200)
        .await
        .unwrap();
    reviews::upsert(&db, bob, b, &review(7, "bob on b"), 150)
        .await
        .unwrap();
    // reads: alice is reading `into` and wants `a`; bob finished `a` and `b`.
    reads::insert(&db, alice, into, &NewRead::new(ReadStatus::Reading), 10)
        .await
        .unwrap();
    reads::insert(&db, alice, a, &NewRead::new(ReadStatus::Want), 10)
        .await
        .unwrap();
    let finished = |on: &str| NewRead {
        finished_on: Some(on.into()),
        ..NewRead::new(ReadStatus::Finished)
    };
    reads::insert(&db, bob, a, &finished("2020-05-01"), 10)
        .await
        .unwrap();
    reads::insert(&db, bob, b, &finished("2021-06-01"), 10)
        .await
        .unwrap();
    // progress hangs off the item and survives the move.
    let np = db::progress::NewProgress {
        locator_json: "{}".into(),
        percent: 42.0,
        position_s: None,
        updated_at: 50,
        device_id: None,
    };
    db::progress::put(&db, alice, a_item, &np, 50)
        .await
        .unwrap();

    let out = edit::merge_works(&db, into, &[a, b], 1000).await.unwrap();
    assert_eq!(out.deleted, [a, b]);
    // alice's review on `into` lost to `a`'s (dropped), her `a` review moved, bob's moved.
    assert_eq!(out.user_data.reviews_moved, 2);
    assert_eq!(out.user_data.reviews_dropped, 1);
    // 3 reads moved (alice's want, both of bob's); alice's want lost to her reading.
    assert_eq!(out.user_data.reads_moved, 3);
    assert_eq!(out.user_data.reads_dropped, 1);

    assert_eq!(
        reviews::get(&db, alice, into).await.unwrap().unwrap().body,
        "alice on a"
    );
    assert_eq!(
        reviews::get(&db, bob, into).await.unwrap().unwrap().body,
        "bob on b"
    );
    let live = |v: Vec<reads::Read>| {
        let mut s: Vec<_> = v
            .into_iter()
            .filter(|r| r.deleted_at.is_none())
            .map(|r| r.status.as_str())
            .collect();
        s.sort_unstable();
        s
    };
    assert_eq!(
        live(reads::for_work(&db, alice, into).await.unwrap()),
        ["reading"]
    );
    assert_eq!(
        live(reads::for_work(&db, bob, into).await.unwrap()),
        ["finished", "finished"]
    );
    // The changes feed shows the moved rows (updated_at = the merge time).
    let rev = reviews::changed_since(&db, &db::access::Access::unrestricted(bob), 1000)
        .await
        .unwrap();
    assert_eq!((rev.len(), rev[0].work_id), (1, into));
    assert_eq!(
        reads::changed_since(&db, &db::access::Access::unrestricted(bob), 1000)
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(
        db::progress::get(&db, alice, a_item)
            .await
            .unwrap()
            .is_some_and(|p| p.percent == 42.0)
    );
}

#[tokio::test]
async fn merging_into_a_missing_work_changes_nothing() {
    let db = Db::open_in_memory().await.unwrap();
    let a = work(&db, "A", &[]).await;
    let a_item = item(&db, a, "a.epub").await;
    assert!(edit::merge_works(&db, 4242, &[a], 5).await.is_err());
    assert_eq!(
        db::items::get(&db, a_item).await.unwrap().unwrap().work_id,
        a
    );
    assert!(works::get(&db, a).await.unwrap().is_some());
}

#[tokio::test]
async fn splitting_gives_the_item_a_copy_of_the_metadata() {
    let db = Db::open_in_memory().await.unwrap();
    let w = work(&db, "Both", &["Ann"]).await;
    let first = item(&db, w, "one.epub").await;
    let second = item(&db, w, "two.epub").await;
    let patch = WorkPatch {
        narrators: Some(vec!["Nora".into()]),
        series: Some(Some(SeriesPatch {
            name: "Saga".into(),
            index: Some(2.0),
        })),
        ..Default::default()
    };
    edit::apply(&db, w, &patch, &["title"], &[], 1)
        .await
        .unwrap();
    db::matching::set_match(&db, w, db::matching::MatchState::Confirmed, Some(1.0), 1)
        .await
        .unwrap();
    db::matching::upsert_source(&db, w, "openlibrary", "OL1", "{}", true, 1)
        .await
        .unwrap();

    let out = edit::split_item(&db, second, 50).await.unwrap().unwrap();
    assert_eq!(out.old_work_id, w);
    assert_ne!(out.new_work_id, w);
    assert_eq!(
        db::items::get(&db, second).await.unwrap().unwrap().work_id,
        out.new_work_id
    );
    assert_eq!(
        db::items::get(&db, first).await.unwrap().unwrap().work_id,
        w
    );

    let old = works::get(&db, w).await.unwrap().unwrap();
    let new = works::get(&db, out.new_work_id).await.unwrap().unwrap();
    assert_eq!(new.work.title, "Both");
    assert_eq!(new.work.isbn, old.work.isbn);
    assert_eq!(new.work.series_id, old.work.series_id);
    assert_eq!(new.work.series_index, Some(2.0));
    assert_eq!(new.work.locked(), ["title"]);
    assert_eq!(names(&new, Author), ["Ann"]);
    assert_eq!(names(&new, Narrator), ["Nora"]);
    assert_eq!((old.work.updated_at, new.work.updated_at), (50, 50));
    let m = db::matching::get_match(&db, out.new_work_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(m.state, db::matching::MatchState::Confirmed);
    assert_eq!(
        db::matching::sources(&db, out.new_work_id)
            .await
            .unwrap()
            .len(),
        1
    );

    assert_eq!(edit::split_item(&db, 9999, 1).await.unwrap(), None);
}

#[tokio::test]
async fn splitting_leaves_reviews_and_reads_on_the_original_work_and_progress_follows_the_item() {
    use db::reads::{self, NewRead, ReadStatus};
    use db::reviews::{self, NewReview};
    use db::{UserRole, users};

    let db = Db::open_in_memory().await.unwrap();
    let alice = users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let w = work(&db, "Both", &["Ann"]).await;
    let epub = item(&db, w, "b.epub").await;
    let _pdf = item(&db, w, "b.pdf").await;
    reviews::upsert(
        &db,
        alice,
        w,
        &NewReview {
            rating_half_stars: Some(8),
            body: "good".into(),
            private: false,
        },
        10,
    )
    .await
    .unwrap();
    reads::insert(&db, alice, w, &NewRead::new(ReadStatus::Reading), 10)
        .await
        .unwrap();
    let np = db::progress::NewProgress {
        locator_json: "{}".into(),
        percent: 10.0,
        position_s: None,
        updated_at: 10,
        device_id: None,
    };
    db::progress::put(&db, alice, epub, &np, 10).await.unwrap();

    let out = edit::split_item(&db, epub, 500).await.unwrap().unwrap();
    assert_eq!(out.old_work_id, w);
    assert_eq!(
        reviews::get(&db, alice, w).await.unwrap().unwrap().body,
        "good"
    );
    assert!(
        reviews::get(&db, alice, out.new_work_id)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(reads::for_work(&db, alice, w).await.unwrap().len(), 1);
    assert!(
        reads::for_work(&db, alice, out.new_work_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(db::progress::get(&db, alice, epub).await.unwrap().is_some());
}
