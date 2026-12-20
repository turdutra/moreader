//! Reviews and reads (migration 0005): validation, tombstones, visibility, cascades, the
//! "one open read" rule, the lists, the changes feed and the merge helper.

use db::reads::{self, NewRead, ReadFilter, ReadPatch};
use db::reads::{ReadFormat, ReadStatus};
use db::reviews::{self, NewReview};
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, Error, UserRole, dates, users};

const T0: i64 = 1_700_000_000; // 2023-11-14

async fn setup() -> (Db, i64, i64) {
    let db = Db::open_in_memory().await.unwrap();
    let a = users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap();
    let b = users::create(&db, "bob", "h", UserRole::User)
        .await
        .unwrap();
    (db, a.id, b.id)
}

async fn work(db: &Db, title: &str) -> i64 {
    works::insert(
        db,
        &NewWork {
            title: title.into(),
            authors: vec![NewContributor::new("An Author", ContributorRole::Author)],
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

fn review(rating: Option<i64>, body: &str, private: bool) -> NewReview {
    NewReview {
        rating_half_stars: rating,
        body: body.into(),
        private,
    }
}

fn finished(on: &str) -> NewRead {
    NewRead {
        finished_on: Some(on.into()),
        ..NewRead::new(ReadStatus::Finished)
    }
}

async fn statuses(db: &Db, user: i64, work: i64) -> Vec<&'static str> {
    let reads = reads::for_work(db, user, work).await.unwrap();
    let mut v: Vec<_> = reads.iter().map(|r| r.status.as_str()).collect();
    v.sort_unstable();
    v
}

fn is_invalid<T: std::fmt::Debug>(r: db::Result<T>) -> bool {
    matches!(r, Err(Error::Invalid(_)))
}

// ---- dates

#[test]
fn dates_are_checked_for_real_calendar_days() {
    for ok in ["2024-02-29", "2000-02-29", "1999-12-31", "2024-01-01"] {
        assert!(dates::is_valid_date(ok), "{ok}");
    }
    for bad in [
        "2023-02-29",
        "1900-02-29",
        "2024-13-01",
        "2024-00-10",
        "2024-04-31",
        "2024-2-3",
        "2024-02-03T10:00",
        "20240203",
        "",
        "abcd-ef-gh",
        "0999-01-01",
        " 2024-01-01",
        "2024-01-1٣",
    ] {
        assert!(!dates::is_valid_date(bad), "{bad}");
    }
}

#[test]
fn unix_time_becomes_a_utc_date() {
    assert_eq!(dates::date_of_unix(0), "1970-01-01");
    assert_eq!(dates::date_of_unix(86_399), "1970-01-01");
    assert_eq!(dates::date_of_unix(86_400), "1970-01-02");
    assert_eq!(dates::date_of_unix(T0), "2023-11-14");
    assert_eq!(dates::date_of_unix(951_782_400), "2000-02-29");
    assert_eq!(dates::date_of_unix(-1), "1969-12-31");
    assert_eq!(dates::year_of_unix(1_704_067_199), 2023);
    assert_eq!(dates::year_of_unix(1_704_067_200), 2024);
    assert_eq!(
        dates::year_bounds(2024),
        ("2024-01-01".into(), "2025-01-01".into())
    );
}

// ---- reviews

#[tokio::test]
async fn a_review_is_created_replaced_and_deleted() {
    let (db, alice, _) = setup().await;
    let w = work(&db, "W").await;
    assert_eq!(reviews::get(&db, alice, w).await.unwrap(), None);

    let r = reviews::upsert(
        &db,
        alice,
        w,
        &review(Some(7), "  Good\r\nbook \n", false),
        T0,
    )
    .await
    .unwrap();
    assert_eq!(
        (r.rating_half_stars, r.body.as_str(), r.private),
        (Some(7), "Good\nbook", false)
    );
    assert_eq!((r.created_at, r.updated_at, r.deleted_at), (T0, T0, None));

    let r = reviews::upsert(&db, alice, w, &review(None, "Only words", true), T0 + 10)
        .await
        .unwrap();
    assert_eq!(r.rating_half_stars, None);
    assert!(r.private);
    assert_eq!(
        (r.created_at, r.updated_at),
        (T0, T0 + 10),
        "created_at is kept"
    );
    assert_eq!(reviews::get(&db, alice, w).await.unwrap(), Some(r));

    assert!(reviews::delete(&db, alice, w, T0 + 20).await.unwrap());
    assert_eq!(reviews::get(&db, alice, w).await.unwrap(), None);
    assert!(
        !reviews::delete(&db, alice, w, T0 + 21).await.unwrap(),
        "already gone"
    );

    // Writing again after a delete starts a new review.
    let r = reviews::upsert(&db, alice, w, &review(Some(2), "", false), T0 + 30)
        .await
        .unwrap();
    assert_eq!(
        (r.created_at, r.updated_at, r.deleted_at),
        (T0 + 30, T0 + 30, None)
    );
}

#[tokio::test]
async fn reviews_are_validated() {
    let (db, alice, _) = setup().await;
    let w = work(&db, "W").await;
    for rating in [0, 11, -1] {
        assert!(
            is_invalid(reviews::upsert(&db, alice, w, &review(Some(rating), "x", false), T0).await),
            "{rating}"
        );
    }
    for rating in [1, 10] {
        reviews::upsert(&db, alice, w, &review(Some(rating), "", false), T0)
            .await
            .unwrap();
    }
    assert!(is_invalid(
        reviews::upsert(&db, alice, w, &review(None, " \n ", false), T0).await
    ));
    let long = "é".repeat(reviews::MAX_BODY_CHARS);
    reviews::upsert(&db, alice, w, &review(None, &long, false), T0)
        .await
        .unwrap();
    assert!(is_invalid(
        reviews::upsert(&db, alice, w, &review(None, &format!("{long}x"), false), T0).await
    ));
    // The database refuses a rating out of range by itself, too.
    let raw = sqlx::query("UPDATE reviews SET rating_half_stars = 11")
        .execute(db.pool())
        .await;
    assert!(raw.is_err());
    // Nothing was stored by the refused calls.
    assert_eq!(
        reviews::get(&db, alice, w).await.unwrap().unwrap().body,
        long
    );
}

#[tokio::test]
async fn others_see_only_public_live_reviews_and_never_their_own() {
    let (db, alice, bob) = setup().await;
    let carol = users::create(&db, "carol", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let w = work(&db, "W").await;
    let other = work(&db, "Other").await;
    reviews::upsert(&db, alice, w, &review(Some(8), "alice public", false), T0)
        .await
        .unwrap();
    reviews::upsert(&db, bob, w, &review(Some(2), "bob private", true), T0 + 1)
        .await
        .unwrap();
    reviews::upsert(&db, carol, w, &review(Some(4), "", false), T0 + 2)
        .await
        .unwrap();
    reviews::upsert(&db, carol, other, &review(None, "elsewhere", false), T0 + 3)
        .await
        .unwrap();

    let seen_by_bob = reviews::list_public(&db, w, bob).await.unwrap();
    let names: Vec<_> = seen_by_bob.iter().map(|r| r.username.as_str()).collect();
    assert_eq!(
        names,
        ["carol", "alice"],
        "newest first; bob's private one is hidden"
    );
    let seen_by_alice = reviews::list_public(&db, w, alice).await.unwrap();
    assert_eq!(
        seen_by_alice.len(),
        1,
        "alice's own review is not in the others' list"
    );
    assert_eq!(seen_by_alice[0].username, "carol");

    // Deleting, or going private, hides a review.
    reviews::delete(&db, carol, w, T0 + 5).await.unwrap();
    reviews::upsert(
        &db,
        alice,
        w,
        &review(Some(8), "alice public", true),
        T0 + 6,
    )
    .await
    .unwrap();
    assert!(reviews::list_public(&db, w, bob).await.unwrap().is_empty());
}

#[tokio::test]
async fn reviews_and_reads_go_when_the_work_or_the_user_goes() {
    let (db, alice, bob) = setup().await;
    let w = work(&db, "W").await;
    let keep = work(&db, "Keep").await;
    for (u, ww) in [(alice, w), (bob, w), (alice, keep)] {
        reviews::upsert(&db, u, ww, &review(Some(6), "x", false), T0)
            .await
            .unwrap();
        reads::insert(&db, u, ww, &finished("2024-01-01"), T0)
            .await
            .unwrap();
    }
    assert!(works::delete(&db, w).await.unwrap());
    for u in [alice, bob] {
        assert_eq!(reviews::get(&db, u, w).await.unwrap(), None);
        assert!(
            reads::changed_since(&db, &db::access::Access::unrestricted(u), 0)
                .await
                .unwrap()
                .iter()
                .all(|r| r.work_id != w)
        );
        assert!(
            reviews::changed_since(&db, &db::access::Access::unrestricted(u), 0)
                .await
                .unwrap()
                .iter()
                .all(|r| r.work_id != w)
        );
    }
    assert!(reviews::get(&db, alice, keep).await.unwrap().is_some());

    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(alice)
        .execute(db.pool())
        .await
        .unwrap();
    assert!(
        reviews::changed_since(&db, &db::access::Access::unrestricted(alice), 0)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        reads::changed_since(&db, &db::access::Access::unrestricted(alice), 0)
            .await
            .unwrap()
            .is_empty()
    );
}

// ---- reads

#[tokio::test]
async fn read_dates_are_validated_and_defaults_filled() {
    let (db, alice, _) = setup().await;
    let w = work(&db, "W").await;
    let bad = |status, started: Option<&str>, finished: Option<&str>| NewRead {
        status,
        started_on: started.map(Into::into),
        finished_on: finished.map(Into::into),
        format_hint: None,
    };
    for new in [
        bad(ReadStatus::Reading, Some("2024-02-30"), None),
        bad(ReadStatus::Finished, Some("2024-02-01"), Some("2024-1-1")),
        bad(ReadStatus::Finished, Some("2024-03-02"), Some("2024-03-01")), // ends before it starts
        bad(ReadStatus::Reading, None, Some("2024-03-01")),
        bad(ReadStatus::Want, Some("2024-03-01"), None),
        bad(ReadStatus::Want, None, Some("2024-03-01")),
    ] {
        assert!(
            is_invalid(reads::insert(&db, alice, w, &new, T0).await),
            "{new:?}"
        );
    }
    // Same day is fine, and so is a finished read with only an end, or an abandoned one with none.
    for new in [
        bad(ReadStatus::Finished, Some("2024-03-01"), Some("2024-03-01")),
        bad(ReadStatus::Finished, None, Some("2024-03-01")),
        bad(ReadStatus::Abandoned, Some("2024-03-01"), None),
        bad(ReadStatus::Abandoned, None, Some("2024-03-01")),
    ] {
        reads::insert(&db, alice, w, &new, T0).await.unwrap();
    }
    // A finished read without a date is finished today (UTC).
    let r = reads::insert(&db, alice, w, &NewRead::new(ReadStatus::Finished), T0)
        .await
        .unwrap();
    assert_eq!(r.finished_on.as_deref(), Some("2023-11-14"));
    // Finished today but started in the future: not possible.
    let new = NewRead {
        started_on: Some("2030-01-01".into()),
        ..NewRead::new(ReadStatus::Finished)
    };
    assert!(is_invalid(reads::insert(&db, alice, w, &new, T0).await));
}

#[tokio::test]
async fn the_database_checks_back_up_the_rules() {
    let (db, alice, _) = setup().await;
    let w = work(&db, "W").await;
    let insert = |status: &'static str, start: Option<&'static str>, end: Option<&'static str>| {
        let db = db.clone();
        async move {
            sqlx::query("INSERT INTO reads (user_id, work_id, status, started_on, finished_on) VALUES (?, ?, ?, ?, ?)")
                .bind(alice).bind(w).bind(status).bind(start).bind(end)
                .execute(db.pool()).await
        }
    };
    assert!(
        insert("finished", None, Some("2024-02-30")).await.is_err(),
        "not a real day"
    );
    assert!(
        insert("finished", None, Some("2024-2-3")).await.is_err(),
        "not zero padded"
    );
    assert!(
        insert("finished", Some("2024-05-02"), Some("2024-05-01"))
            .await
            .is_err()
    );
    assert!(
        insert("finished", None, None).await.is_err(),
        "finished needs a date"
    );
    assert!(insert("reading", None, Some("2024-05-01")).await.is_err());
    assert!(insert("want", Some("2024-05-01"), None).await.is_err());
    assert!(insert("dnf", None, None).await.is_err());
    assert!(insert("finished", None, Some("2024-05-01")).await.is_ok());
}

#[tokio::test]
async fn only_one_open_read_per_user_and_work_but_rereads_are_fine() {
    let (db, alice, bob) = setup().await;
    let w = work(&db, "W").await;
    let r = reads::insert(&db, alice, w, &NewRead::new(ReadStatus::Want), T0)
        .await
        .unwrap();
    for status in [ReadStatus::Want, ReadStatus::Reading] {
        let again = reads::insert(&db, alice, w, &NewRead::new(status), T0).await;
        assert!(matches!(again, Err(Error::Conflict)), "{status}");
    }
    // Somebody else, or another work, is not affected.
    reads::insert(&db, bob, w, &NewRead::new(ReadStatus::Reading), T0)
        .await
        .unwrap();
    // Finished reads pile up: a re-read.
    reads::insert(&db, alice, w, &finished("2020-01-01"), T0)
        .await
        .unwrap();
    reads::insert(&db, alice, w, &finished("2021-01-01"), T0)
        .await
        .unwrap();
    // Deleting the open one frees the slot.
    assert!(reads::delete(&db, alice, r.id, T0 + 1).await.unwrap());
    reads::insert(&db, alice, w, &NewRead::new(ReadStatus::Reading), T0 + 2)
        .await
        .unwrap();
}

#[tokio::test]
async fn updating_a_read_follows_the_status() {
    let (db, alice, bob) = setup().await;
    let w = work(&db, "W").await;
    let r = reads::insert(&db, alice, w, &NewRead::new(ReadStatus::Want), T0)
        .await
        .unwrap();

    let patch = ReadPatch {
        status: Some(ReadStatus::Reading),
        started_on: Some(Some("2023-03-01".into())),
        format_hint: Some(Some(ReadFormat::Audiobook)),
        ..Default::default()
    };
    let r = reads::update(&db, alice, r.id, &patch, T0 + 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.status, ReadStatus::Reading);
    assert_eq!(r.started_on.as_deref(), Some("2023-03-01"));
    assert_eq!(r.format_hint, Some(ReadFormat::Audiobook));
    assert_eq!(r.updated_at, T0 + 1);

    // Finishing without a date: today. The hint is kept.
    let patch = ReadPatch {
        status: Some(ReadStatus::Finished),
        ..Default::default()
    };
    let r = reads::update(&db, alice, r.id, &patch, T0 + 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (r.status, r.finished_on.as_deref()),
        (ReadStatus::Finished, Some("2023-11-14"))
    );
    assert_eq!(r.format_hint, Some(ReadFormat::Audiobook));

    // Changing a date alone keeps the rest, and the order of the dates is checked.
    let patch = ReadPatch {
        finished_on: Some(Some("2024-03-09".into())),
        ..Default::default()
    };
    let r = reads::update(&db, alice, r.id, &patch, T0 + 3)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.finished_on.as_deref(), Some("2024-03-09"));
    let patch = ReadPatch {
        finished_on: Some(Some("2023-02-28".into())),
        ..Default::default()
    };
    assert!(is_invalid(
        reads::update(&db, alice, r.id, &patch, T0 + 4).await
    ));
    let patch = ReadPatch {
        started_on: Some(Some("2024-4-1".into())),
        ..Default::default()
    };
    assert!(is_invalid(
        reads::update(&db, alice, r.id, &patch, T0 + 4).await
    ));
    // Clearing the hint.
    let patch = ReadPatch {
        format_hint: Some(None),
        ..Default::default()
    };
    let r = reads::update(&db, alice, r.id, &patch, T0 + 5)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.format_hint, None);

    // Reopening it clears the end date; asking for one at the same time is an error.
    let patch = ReadPatch {
        status: Some(ReadStatus::Reading),
        finished_on: Some(Some("2024-03-09".into())),
        ..Default::default()
    };
    assert!(is_invalid(
        reads::update(&db, alice, r.id, &patch, T0 + 6).await
    ));
    let patch = ReadPatch {
        status: Some(ReadStatus::Reading),
        ..Default::default()
    };
    let r = reads::update(&db, alice, r.id, &patch, T0 + 6)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((r.status, r.finished_on), (ReadStatus::Reading, None));

    // Back to the want list drops the start date, too.
    let patch = ReadPatch {
        status: Some(ReadStatus::Want),
        ..Default::default()
    };
    let r = reads::update(&db, alice, r.id, &patch, T0 + 7)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((r.started_on, r.finished_on), (None, None));

    // Not mine, deleted, or missing: nothing happens.
    assert_eq!(
        reads::update(&db, bob, r.id, &ReadPatch::default(), T0)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        reads::update(&db, alice, 9999, &ReadPatch::default(), T0)
            .await
            .unwrap(),
        None
    );
    assert!(!reads::delete(&db, bob, r.id, T0).await.unwrap());
    assert!(reads::delete(&db, alice, r.id, T0 + 8).await.unwrap());
    assert_eq!(
        reads::update(&db, alice, r.id, &ReadPatch::default(), T0)
            .await
            .unwrap(),
        None
    );
    assert_eq!(reads::get(&db, alice, r.id).await.unwrap(), None);
}

#[tokio::test]
async fn reopening_a_read_while_another_is_open_conflicts() {
    let (db, alice, _) = setup().await;
    let w = work(&db, "W").await;
    let done = reads::insert(&db, alice, w, &finished("2020-01-01"), T0)
        .await
        .unwrap();
    reads::insert(&db, alice, w, &NewRead::new(ReadStatus::Reading), T0)
        .await
        .unwrap();
    let patch = ReadPatch {
        status: Some(ReadStatus::Reading),
        ..Default::default()
    };
    assert!(matches!(
        reads::update(&db, alice, done.id, &patch, T0).await,
        Err(Error::Conflict)
    ));
    // The failed update changed nothing.
    assert_eq!(
        reads::get(&db, alice, done.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        ReadStatus::Finished
    );
}

#[tokio::test]
async fn reads_of_a_work_and_the_history_list() {
    let (db, alice, bob) = setup().await;
    let a = work(&db, "Alpha").await;
    let b = work(&db, "Beta").await;
    reads::insert(&db, alice, a, &finished("2022-12-31"), T0)
        .await
        .unwrap();
    reads::insert(&db, alice, a, &finished("2024-01-01"), T0)
        .await
        .unwrap();
    reads::insert(&db, alice, b, &finished("2024-06-15"), T0)
        .await
        .unwrap();
    reads::insert(
        &db,
        alice,
        b,
        &NewRead {
            started_on: Some("2024-07-01".into()),
            ..NewRead::new(ReadStatus::Reading)
        },
        T0,
    )
    .await
    .unwrap();
    // Want has no dates: filed under the year it was added (T0 is in 2023).
    let c = work(&db, "Gamma").await;
    reads::insert(&db, alice, c, &NewRead::new(ReadStatus::Want), T0)
        .await
        .unwrap();
    reads::insert(&db, bob, a, &finished("2024-02-02"), T0)
        .await
        .unwrap();

    let mine = reads::for_work(&db, alice, a).await.unwrap();
    let dates: Vec<_> = mine
        .iter()
        .map(|r| r.finished_on.as_deref().unwrap())
        .collect();
    assert_eq!(dates, ["2024-01-01", "2022-12-31"], "newest first");

    let page = reads::list(
        &db,
        &db::access::Access::unrestricted(alice),
        &ReadFilter::default(),
        10,
        0,
    )
    .await
    .unwrap();
    assert_eq!(page.total, 5, "bob's read is not mine");
    let order: Vec<_> = page
        .reads
        .iter()
        .map(|r| (r.title.as_str(), r.read.status))
        .collect();
    assert_eq!(
        order,
        [
            ("Beta", ReadStatus::Reading),   // 2024-07-01
            ("Beta", ReadStatus::Finished),  // 2024-06-15
            ("Alpha", ReadStatus::Finished), // 2024-01-01
            ("Gamma", ReadStatus::Want),     // 2023-11-14
            ("Alpha", ReadStatus::Finished), // 2022-12-31
        ]
    );
    assert_eq!(page.reads[0].authors[0].name, "An Author");
    assert!(!page.reads[0].has_cover);

    let y = |year| ReadFilter {
        year: Some(year),
        ..Default::default()
    };
    assert_eq!(
        reads::list(
            &db,
            &db::access::Access::unrestricted(alice),
            &y(2024),
            10,
            0
        )
        .await
        .unwrap()
        .total,
        3
    );
    assert_eq!(
        reads::list(
            &db,
            &db::access::Access::unrestricted(alice),
            &y(2023),
            10,
            0
        )
        .await
        .unwrap()
        .total,
        1
    );
    assert_eq!(
        reads::list(
            &db,
            &db::access::Access::unrestricted(alice),
            &y(2022),
            10,
            0
        )
        .await
        .unwrap()
        .total,
        1
    );
    assert_eq!(
        reads::list(
            &db,
            &db::access::Access::unrestricted(alice),
            &y(2021),
            10,
            0
        )
        .await
        .unwrap()
        .total,
        0
    );
    let f = ReadFilter {
        status: Some(ReadStatus::Finished),
        year: Some(2024),
    };
    assert_eq!(
        reads::list(&db, &db::access::Access::unrestricted(alice), &f, 10, 0)
            .await
            .unwrap()
            .total,
        2
    );
    // Paging keeps the total.
    let page = reads::list(
        &db,
        &db::access::Access::unrestricted(alice),
        &ReadFilter::default(),
        2,
        3,
    )
    .await
    .unwrap();
    assert_eq!((page.total, page.reads.len()), (5, 2));
    assert_eq!(page.reads[0].title, "Gamma");
}

#[tokio::test]
async fn marks_give_the_rating_and_the_latest_read_status() {
    let (db, alice, bob) = setup().await;
    let (a, b, c) = (
        work(&db, "A").await,
        work(&db, "B").await,
        work(&db, "C").await,
    );
    reviews::upsert(&db, alice, a, &review(Some(9), "", false), T0)
        .await
        .unwrap();
    reviews::upsert(&db, alice, b, &review(None, "words only", false), T0)
        .await
        .unwrap();
    reviews::upsert(&db, bob, c, &review(Some(3), "", false), T0)
        .await
        .unwrap();
    reads::insert(&db, alice, a, &finished("2020-05-05"), T0)
        .await
        .unwrap();
    reads::insert(&db, alice, a, &finished("2022-05-05"), T0)
        .await
        .unwrap();
    let again = reads::insert(
        &db,
        alice,
        a,
        &NewRead {
            started_on: Some("2024-01-01".into()),
            ..NewRead::new(ReadStatus::Reading)
        },
        T0,
    )
    .await
    .unwrap();

    let m = reads::marks(&db, alice, &[a, b, c, 999]).await.unwrap();
    assert_eq!(m.len(), 1, "only works with something to show");
    assert_eq!(m[&a].rating_half_stars, Some(9));
    assert_eq!(
        m[&a].read_status,
        Some(ReadStatus::Reading),
        "the re-read in progress is the latest"
    );
    reads::delete(&db, alice, again.id, T0 + 1).await.unwrap();
    let m = reads::marks(&db, alice, &[a]).await.unwrap();
    assert_eq!(m[&a].read_status, Some(ReadStatus::Finished));
    assert!(reads::marks(&db, alice, &[]).await.unwrap().is_empty());
    assert_eq!(reads::marks(&db, bob, &[a, c]).await.unwrap().len(), 1);
}

// ---- changes feed

#[tokio::test]
async fn the_changes_feed_has_everything_since_a_time_with_tombstones() {
    let (db, alice, bob) = setup().await;
    let (a, b) = (work(&db, "A").await, work(&db, "B").await);
    reviews::upsert(&db, alice, a, &review(Some(5), "old", false), 100)
        .await
        .unwrap();
    reviews::upsert(&db, alice, b, &review(Some(6), "new", false), 200)
        .await
        .unwrap();
    reviews::upsert(&db, bob, b, &review(Some(1), "bob", false), 250)
        .await
        .unwrap();
    let r1 = reads::insert(&db, alice, a, &finished("2024-01-01"), 150)
        .await
        .unwrap();
    let r2 = reads::insert(&db, alice, b, &finished("2024-01-02"), 300)
        .await
        .unwrap();

    let alice_access = db::access::Access::unrestricted(alice);
    let reviews_since = |t| reviews::changed_since(&db, &alice_access, t);
    assert_eq!(reviews_since(0).await.unwrap().len(), 2);
    assert_eq!(
        reviews_since(200).await.unwrap().len(),
        1,
        "since is inclusive"
    );
    assert_eq!(reviews_since(201).await.unwrap().len(), 0);
    let ids: Vec<_> = reads::changed_since(&db, &db::access::Access::unrestricted(alice), 0)
        .await
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, [r1.id, r2.id], "oldest change first");

    // Deleting leaves a tombstone, which the feed carries.
    reviews::delete(&db, alice, a, 400).await.unwrap();
    reads::delete(&db, alice, r1.id, 410).await.unwrap();
    let rs = reviews_since(300).await.unwrap();
    assert_eq!(rs.len(), 1);
    assert_eq!(
        (rs[0].work_id, rs[0].deleted_at, rs[0].updated_at),
        (a, Some(400), 400)
    );
    assert_eq!(
        (rs[0].rating_half_stars, rs[0].body.as_str()),
        (None, ""),
        "the text is gone"
    );
    let rd = reads::changed_since(&db, &db::access::Access::unrestricted(alice), 400)
        .await
        .unwrap();
    assert_eq!(rd.len(), 1);
    assert_eq!((rd[0].id, rd[0].deleted_at), (r1.id, Some(410)));
    // A deleted review written again comes back live.
    reviews::upsert(&db, alice, a, &review(Some(2), "", false), 500)
        .await
        .unwrap();
    let rs = reviews_since(500).await.unwrap();
    assert_eq!((rs.len(), rs[0].deleted_at), (1, None));
}

// ---- merging works

#[tokio::test]
async fn moving_reviews_and_reads_to_another_work_resolves_conflicts() {
    let (db, alice, bob) = setup().await;
    let carol = users::create(&db, "carol", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let dave = users::create(&db, "dave", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let (from, to) = (work(&db, "From").await, work(&db, "To").await);

    // alice: reviews on both, the one on `from` is newer -> it wins.
    reviews::upsert(&db, alice, from, &review(Some(9), "new", false), 200)
        .await
        .unwrap();
    reviews::upsert(&db, alice, to, &review(Some(3), "old", false), 100)
        .await
        .unwrap();
    // bob: both, `to` is newer -> it stays.
    reviews::upsert(&db, bob, from, &review(Some(1), "old", false), 100)
        .await
        .unwrap();
    reviews::upsert(&db, bob, to, &review(Some(8), "new", true), 200)
        .await
        .unwrap();
    // carol: only on `from` -> moves. dave: live on `from`, deleted on `to` -> live wins.
    reviews::upsert(&db, carol, from, &review(None, "carol", false), 150)
        .await
        .unwrap();
    reviews::upsert(&db, dave, from, &review(Some(4), "dave", false), 50)
        .await
        .unwrap();
    reviews::upsert(&db, dave, to, &review(Some(5), "x", false), 300)
        .await
        .unwrap();
    reviews::delete(&db, dave, to, 310).await.unwrap();

    // reads: alice reading on both, bob want on `from` and reading on `to`, carol has a
    // want on `from` and a want on `to`, dave has finished reads only.
    reads::insert(&db, alice, from, &NewRead::new(ReadStatus::Reading), 10)
        .await
        .unwrap();
    reads::insert(&db, alice, to, &NewRead::new(ReadStatus::Reading), 10)
        .await
        .unwrap();
    reads::insert(&db, bob, from, &NewRead::new(ReadStatus::Reading), 10)
        .await
        .unwrap();
    reads::insert(&db, bob, to, &NewRead::new(ReadStatus::Want), 10)
        .await
        .unwrap();
    reads::insert(&db, carol, from, &NewRead::new(ReadStatus::Want), 10)
        .await
        .unwrap();
    reads::insert(&db, carol, to, &NewRead::new(ReadStatus::Want), 10)
        .await
        .unwrap();
    reads::insert(&db, dave, from, &finished("2020-01-01"), 10)
        .await
        .unwrap();
    reads::insert(&db, dave, to, &finished("2021-01-01"), 10)
        .await
        .unwrap();
    reads::insert(&db, dave, to, &finished("2021-01-01"), 10)
        .await
        .unwrap(); // same day, twice

    let counts = reviews::move_reviews_and_reads(&db, from, to, 1000)
        .await
        .unwrap();
    // reviews: alice moved (to's dropped), bob's from dropped, carol moved, dave moved (to's tombstone dropped).
    assert_eq!((counts.reviews_moved, counts.reviews_dropped), (3, 3));
    // reads: the 4 rows of `from` move. Three open reads lost: alice's `from` (a tie, `to` wins),
    // bob's `to` (a want against a reading), carol's `from` (a tie).
    assert_eq!((counts.reads_moved, counts.reads_dropped), (4, 3));

    let get = |u, w| reviews::get(&db, u, w);
    assert_eq!(get(alice, to).await.unwrap().unwrap().body, "new");
    assert_eq!(get(bob, to).await.unwrap().unwrap().body, "new");
    assert_eq!(get(carol, to).await.unwrap().unwrap().body, "carol");
    assert_eq!(get(dave, to).await.unwrap().unwrap().body, "dave");
    for u in [alice, bob, carol, dave] {
        assert_eq!(get(u, from).await.unwrap(), None);
        assert_eq!(reads::for_work(&db, u, from).await.unwrap().len(), 0);
    }
    // The moved rows show up in the feed.
    let changed = reviews::changed_since(&db, &db::access::Access::unrestricted(alice), 1000)
        .await
        .unwrap();
    assert_eq!((changed.len(), changed[0].work_id), (1, to));

    assert_eq!(statuses(&db, alice, to).await, ["reading"]);
    assert_eq!(
        statuses(&db, bob, to).await,
        ["reading"],
        "reading beats want, both ways"
    );
    assert_eq!(statuses(&db, carol, to).await, ["want"]);
    assert_eq!(
        statuses(&db, dave, to).await,
        ["finished", "finished", "finished"]
    );

    // The old work can now be deleted with nothing lost.
    assert!(works::delete(&db, from).await.unwrap());
    assert!(reviews::get(&db, alice, to).await.unwrap().is_some());
}

#[tokio::test]
async fn moving_onto_itself_or_to_a_missing_work() {
    let (db, alice, _) = setup().await;
    let w = work(&db, "W").await;
    reviews::upsert(&db, alice, w, &review(Some(5), "x", false), 1)
        .await
        .unwrap();
    let counts = reviews::move_reviews_and_reads(&db, w, w, 2).await.unwrap();
    assert_eq!(counts, reviews::MoveCounts::default());
    assert_eq!(
        reviews::get(&db, alice, w)
            .await
            .unwrap()
            .unwrap()
            .updated_at,
        1
    );
    assert!(
        reviews::move_reviews_and_reads(&db, w, 999, 2)
            .await
            .is_err()
    );
    assert!(
        reviews::get(&db, alice, w).await.unwrap().is_some(),
        "the failed move changed nothing"
    );
}
