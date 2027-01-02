//! Statistics: numbers on seeded data, year boundaries, re-reads, formats, isolation.

use db::items::{self, NewItem};
use db::reads::{self, NewRead, ReadStatus};
use db::reviews::{self, NewReview};
use db::stats::{self, FormatCounts};
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind, UserRole, libraries, users};

const T0: i64 = 1_700_000_000;

async fn work(db: &Db, title: &str, author: &str, formats: &[(ItemKind, Option<i64>)]) -> i64 {
    let id = works::insert(
        db,
        &NewWork {
            title: title.into(),
            authors: vec![NewContributor::new(author, ContributorRole::Author)],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for (n, (kind, pages)) in formats.iter().enumerate() {
        items::insert(
            db,
            &NewItem {
                library_id: 1,
                work_id: id,
                kind: *kind,
                root_path: format!("{title}-{n}"),
                duration_s: None,
                pages: *pages,
                files: vec![],
            },
        )
        .await
        .unwrap();
    }
    id
}

async fn finish(db: &Db, user: i64, work: i64, on: &str, hint: Option<db::reads::ReadFormat>) {
    let new = NewRead {
        finished_on: Some(on.into()),
        format_hint: hint,
        ..NewRead::new(ReadStatus::Finished)
    };
    reads::insert(db, user, work, &new, T0).await.unwrap();
}

async fn rate(db: &Db, user: i64, work: i64, half_stars: i64) {
    let new = NewReview {
        rating_half_stars: Some(half_stars),
        ..Default::default()
    };
    reviews::upsert(db, user, work, &new, T0).await.unwrap();
}

fn counts(ebook: i64, audiobook: i64, unknown: i64) -> FormatCounts {
    FormatCounts {
        ebook,
        audiobook,
        unknown,
    }
}

struct Seed {
    db: Db,
    alice: i64,
    bob: i64,
}

async fn seeded() -> Seed {
    use db::reads::ReadFormat::{Audiobook, Ebook};
    let db = Db::open_in_memory().await.unwrap();
    libraries::create(&db, "L", "/l", None).await.unwrap();
    let alice = users::create(&db, "alice", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let bob = users::create(&db, "bob", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let w1 = work(&db, "Ebook A", "Author X", &[(ItemKind::Epub, Some(300))]).await;
    let w2 = work(&db, "Audio B", "Author X", &[(ItemKind::Audio, None)]).await;
    let w3 = work(
        &db,
        "Both C",
        "Author Y",
        &[(ItemKind::Epub, Some(200)), (ItemKind::Audio, None)],
    )
    .await;
    let w4 = work(&db, "Pdf D", "Author Y", &[(ItemKind::Pdf, Some(100))]).await;
    let w5 = work(&db, "None E", "Author Z", &[]).await;
    let w6 = work(&db, "Unread F", "Author Z", &[]).await;

    // Year boundaries and a re-read of w1 on both sides of New Year's Eve.
    finish(&db, alice, w1, "2023-12-31", None).await;
    finish(&db, alice, w1, "2024-01-01", None).await;
    finish(&db, alice, w1, "2024-12-31", None).await;
    finish(&db, alice, w2, "2024-06-15", None).await;
    finish(&db, alice, w3, "2024-06-30", Some(Audiobook)).await;
    finish(&db, alice, w3, "2024-07-01", Some(Ebook)).await;
    finish(&db, alice, w4, "2025-01-01", None).await;
    finish(&db, alice, w5, "2024-03-03", None).await;
    // Reads that do not count: in progress, abandoned, deleted, and somebody else's.
    reads::insert(&db, alice, w5, &NewRead::new(ReadStatus::Reading), T0)
        .await
        .unwrap();
    let dropped = NewRead {
        finished_on: Some("2024-05-05".into()),
        ..NewRead::new(ReadStatus::Abandoned)
    };
    reads::insert(&db, alice, w4, &dropped, T0).await.unwrap();
    finish(&db, alice, w2, "2024-09-09", None).await;
    let last = reads::changed_since(&db, &db::access::Access::unrestricted(alice), 0)
        .await
        .unwrap()
        .pop()
        .unwrap();
    reads::delete(&db, alice, last.id, T0 + 1).await.unwrap();
    finish(&db, bob, w1, "2024-02-02", None).await;
    rate(&db, bob, w1, 1).await;

    for (w, stars) in [(w1, 10), (w2, 7), (w3, 6), (w4, 3), (w6, 2)] {
        rate(&db, alice, w, stars).await;
    }
    Seed { db, alice, bob }
}

#[tokio::test]
async fn a_year_of_numbers() {
    let s = seeded().await;
    let st = stats::compute(&s.db, &db::access::Access::unrestricted(s.alice), 2024)
        .await
        .unwrap();
    assert_eq!(st.year, 2024);
    assert_eq!(st.available_years, [2023, 2024, 2025]);

    // Months of 2024: the 2023-12-31 and 2025-01-01 reads are in none of them.
    let mut expected = vec![FormatCounts::default(); 12];
    expected[0] = counts(1, 0, 0); // 2024-01-01 w1
    expected[2] = counts(0, 0, 1); // 2024-03-03 w5: no items, no hint
    expected[5] = counts(0, 2, 0); // 06-15 w2 (audio only), 06-30 w3 hinted audiobook
    expected[6] = counts(1, 0, 0); // 07-01 w3 hinted ebook
    expected[11] = counts(1, 0, 0); // 2024-12-31 w1
    assert_eq!(st.months, expected);

    let y = &st.selected;
    assert_eq!(
        (y.books_finished, y.distinct_works),
        (6, 4),
        "w1 twice, w3 twice"
    );
    assert_eq!(
        y.pages_read,
        300 + 300 + 200,
        "w1 read twice, then w3 as an ebook; not w3 as audio"
    );
    // Rated works finished in 2024: w1 (5 stars), w2 (3.5), w3 (3); w5 has no rating.
    assert_eq!(y.rating_count, 3);
    assert_eq!(y.rating_distribution, [0, 0, 0, 0, 0, 1, 1, 0, 0, 1]);
    assert_eq!(y.average_rating, Some(3.83));
    let top: Vec<_> = y
        .top_authors
        .iter()
        .map(|a| (a.name.as_str(), a.books))
        .collect();
    assert_eq!(top, [("Author X", 3), ("Author Y", 2), ("Author Z", 1)]);
    assert_eq!(y.hours_listened, 0.0, "the seed has no listening sessions");
}

#[tokio::test]
async fn all_time_numbers_and_the_yearly_series() {
    let s = seeded().await;
    let st = stats::compute(&s.db, &db::access::Access::unrestricted(s.alice), 2024)
        .await
        .unwrap();
    assert_eq!(
        st.years,
        [
            (2023, counts(1, 0, 0)),
            (2024, counts(3, 2, 1)),
            (2025, counts(1, 0, 0)),
        ]
    );
    let all = &st.all_time;
    assert_eq!((all.books_finished, all.distinct_works), (8, 5));
    assert_eq!(all.pages_read, 3 * 300 + 200 + 100);
    // Every rating given counts, also on the book that was never read.
    assert_eq!(all.rating_count, 5);
    assert_eq!(all.rating_distribution, [0, 1, 1, 0, 0, 1, 1, 0, 0, 1]);
    assert_eq!(all.average_rating, Some(2.8));
    assert_eq!(
        all.top_authors[0].books, 4,
        "Author X: w1 three times, w2 once"
    );
    assert_eq!(all.top_authors[0].name, "Author X");
}

#[tokio::test]
async fn the_boundary_years() {
    let s = seeded().await;
    let st = stats::compute(&s.db, &db::access::Access::unrestricted(s.alice), 2023)
        .await
        .unwrap();
    let mut expected = vec![FormatCounts::default(); 12];
    expected[11] = counts(1, 0, 0);
    assert_eq!(st.months, expected, "2023-12-31 is December of 2023");
    assert_eq!(st.selected.books_finished, 1);
    assert_eq!(st.selected.pages_read, 300);

    let st = stats::compute(&s.db, &db::access::Access::unrestricted(s.alice), 2025)
        .await
        .unwrap();
    let mut expected = vec![FormatCounts::default(); 12];
    expected[0] = counts(1, 0, 0);
    assert_eq!(st.months, expected, "2025-01-01 is January of 2025");
    assert_eq!(st.selected.pages_read, 100, "a PDF counts as an ebook");

    // A year without anything.
    let st = stats::compute(&s.db, &db::access::Access::unrestricted(s.alice), 2022)
        .await
        .unwrap();
    assert_eq!(st.months, vec![FormatCounts::default(); 12]);
    assert_eq!((st.selected.books_finished, st.selected.pages_read), (0, 0));
    assert_eq!(
        (st.selected.average_rating, st.selected.rating_count),
        (None, 0)
    );
    assert!(st.selected.top_authors.is_empty());
    assert_eq!(
        st.all_time.books_finished, 8,
        "the all-time numbers do not depend on the year"
    );
}

#[tokio::test]
async fn users_do_not_see_each_other() {
    let s = seeded().await;
    let st = stats::compute(&s.db, &db::access::Access::unrestricted(s.bob), 2024)
        .await
        .unwrap();
    assert_eq!(st.available_years, [2024]);
    assert_eq!(st.all_time.books_finished, 1);
    assert_eq!(
        st.all_time.rating_distribution,
        [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(st.all_time.average_rating, Some(0.5));
    let nobody = users::create(&s.db, "carol", "h", UserRole::User)
        .await
        .unwrap();
    let st = stats::compute(&s.db, &db::access::Access::unrestricted(nobody.id), 2024)
        .await
        .unwrap();
    assert!(st.available_years.is_empty() && st.years.is_empty());
    assert_eq!(st.all_time.books_finished, 0);
}

#[tokio::test]
async fn years_without_reads_between_the_first_and_the_last_are_listed() {
    let db = Db::open_in_memory().await.unwrap();
    let u = users::create(&db, "u", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let w = work(&db, "W", "A", &[]).await;
    finish(&db, u, w, "2021-05-05", None).await;
    finish(&db, u, w, "2024-05-05", None).await;
    let st = stats::compute(&db, &db::access::Access::unrestricted(u), 2024)
        .await
        .unwrap();
    let years: Vec<_> = st.years.iter().map(|(y, c)| (*y, c.total())).collect();
    assert_eq!(years, [(2021, 1), (2022, 0), (2023, 0), (2024, 1)]);
    assert_eq!(st.available_years, [2021, 2024]);
}

#[tokio::test]
async fn hours_listened_sum_the_users_listening_sessions_in_the_range() {
    let db = Db::open_in_memory().await.unwrap();
    libraries::create(&db, "L", "/l", None).await.unwrap();
    let u = users::create(&db, "u", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let other = users::create(&db, "other", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let w = work(&db, "Heard", "A", &[(ItemKind::Audio, None)]).await;
    let item = items::for_work(&db, w).await.unwrap()[0].id;
    // 2024-03-01 and 2024-03-02 (two half hours), 2023-06-01 (ten minutes), and another user.
    let sessions = [
        (u, 1_709_251_200, 1800),
        (u, 1_709_337_600, 1800),
        (u, 1_685_577_600, 600),
        (other, 1_709_251_200, 3600),
    ];
    for (user, started_at, seconds) in sessions {
        sqlx::query(
            "INSERT INTO listening_sessions (user_id, item_id, started_at, seconds)
             VALUES (?, ?, ?, ?)",
        )
        .bind(user)
        .bind(item)
        .bind(started_at)
        .bind(seconds)
        .execute(db.pool())
        .await
        .unwrap();
    }
    let year_2024 = (1_704_067_200, 1_735_689_600);
    assert_eq!(
        stats::listening_seconds(
            &db,
            &db::access::Access::unrestricted(u),
            year_2024.0,
            year_2024.1
        )
        .await
        .unwrap(),
        3600.0
    );
    assert_eq!(
        stats::listening_seconds(
            &db,
            &db::access::Access::unrestricted(u),
            i64::MIN,
            i64::MAX
        )
        .await
        .unwrap(),
        4200.0
    );
    assert_eq!(
        stats::listening_seconds(
            &db,
            &db::access::Access::unrestricted(other),
            i64::MIN,
            i64::MAX
        )
        .await
        .unwrap(),
        3600.0
    );
}

/// Reading and listening of one day add up, streaks reach over New Year, a day under a minute does
/// not count, today does not break a streak, and a book in the trash still counts.
#[tokio::test]
async fn activity_days_and_streaks() {
    const DAY: i64 = 86_400;
    // 2024-01-01 00:00 UTC.
    const NEW_YEAR: i64 = 1_704_067_200;
    let db = Db::open_in_memory().await.unwrap();
    libraries::create(&db, "L", "/l", None).await.unwrap();
    let u = users::create(&db, "u", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let w = work(&db, "Read", "A", &[(ItemKind::Epub, None)]).await;
    let item = items::for_work(&db, w).await.unwrap()[0].id;
    let add = async |table: &str, day: i64, seconds: i64| {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO {table} (user_id, item_id, started_at, seconds) VALUES (?, ?, ?, ?)"
        )))
        .bind(u)
        .bind(item)
        .bind(NEW_YEAR + day * DAY + 3600)
        .bind(seconds)
        .execute(db.pool())
        .await
        .unwrap();
    };
    // 30 December to 2 January: four days in a row, one of them only listening, and one whose two
    // halves make the minute.
    add("reading_sessions", -2, 100).await;
    add("listening_sessions", -1, 60).await;
    add("reading_sessions", 0, 30).await;
    add("listening_sessions", 0, 30).await;
    add("reading_sessions", 1, 60).await;
    // 3 January: 59 s, no day of a streak. 5 and 6 January: a new one.
    add("reading_sessions", 2, 59).await;
    add("reading_sessions", 4, 60).await;
    add("reading_sessions", 5, 60).await;

    let access = db::access::Access::unrestricted(u);
    let at = async |year, day: i64| {
        stats::activity(&db, &access, year, 0, NEW_YEAR + day * DAY)
            .await
            .unwrap()
    };
    let a = at(2024, 6).await;
    assert_eq!(a.longest_streak, 4, "reaches over New Year");
    assert_eq!(
        a.current_streak, 2,
        "yesterday's streak lives until today ends"
    );
    assert_eq!(a.days[0].date, "2024-01-01");
    assert_eq!((a.days[0].read_s, a.days[0].listened_s), (30, 30));
    assert_eq!(a.days.len(), 5);
    assert_eq!(
        at(2024, 7).await.current_streak,
        0,
        "a whole day was left out"
    );
    assert_eq!(at(2023, 6).await.longest_streak, 4);
    assert_eq!(at(2022, 6).await.longest_streak, 0);

    sqlx::query("UPDATE items SET trashed_at = 1 WHERE id = ?")
        .bind(item)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(at(2024, 6).await.days.len(), 5);
    assert_eq!(
        stats::reading_seconds(&db, &access, i64::MIN, i64::MAX)
            .await
            .unwrap(),
        100.0 + 30.0 + 60.0 + 59.0 + 60.0 + 60.0
    );
}
