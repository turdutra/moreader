//! The one-off pass that merges the works that are one book (`db::link`, ADR 0006): what it
//! merges, which work survives, what moves with it and what it leaves alone.

mod support;

use std::path::Path;

use db::collections::NewCollection;
use db::covers;
use db::link::{self, LinkReport};
use db::reviews::NewReview;
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind, UserRole, libraries, matching};
use support::{item, user};

/// A database file, so it can be closed and opened again, with one library and a config folder.
struct Shelf {
    db: Db,
    dir: tempfile::TempDir,
    library: i64,
    user: i64,
}

impl Shelf {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path().join("moreader.db")).await.unwrap();
        let library = libraries::create(&db, "Books", "/books", None)
            .await
            .unwrap()
            .id;
        let user = user(&db, "reader", UserRole::User).await;
        Self {
            db,
            dir,
            library,
            user,
        }
    }

    fn config(&self) -> &Path {
        self.dir.path()
    }

    /// As after an upgrade: no comparison keys, and the pass still to run. Opens the file again.
    async fn upgrade(&mut self) {
        sqlx::query("UPDATE works SET title_key = NULL")
            .execute(self.db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT OR IGNORE INTO pending_tasks VALUES ('link_works')")
            .execute(self.db.pool())
            .await
            .unwrap();
        self.db.close().await;
        self.db = Db::open(self.dir.path().join("moreader.db")).await.unwrap();
    }

    /// The `(rating, text)` of the user's review of `work`.
    async fn review_of(&self, work: i64) -> Option<(Option<i64>, String)> {
        sqlx::query_as(
            "SELECT rating_half_stars, body FROM reviews
             WHERE user_id = ? AND work_id = ? AND deleted_at IS NULL",
        )
        .bind(self.user)
        .bind(work)
        .fetch_optional(self.db.pool())
        .await
        .unwrap()
    }

    /// A review that may be only text or only a rating.
    async fn rate(&self, work: i64, stars: Option<i64>, body: &str, now: i64) {
        db::reviews::upsert(
            &self.db,
            self.user,
            work,
            &NewReview {
                rating_half_stars: stars,
                body: body.into(),
            },
            now,
        )
        .await
        .unwrap();
    }

    /// Two works of one book, an EPUB and a MOBI.
    async fn pair(&self, title: &str) -> (i64, i64) {
        let a = self.book(by(title, "Ann Author"), ItemKind::Epub).await;
        let b = self.book(by(title, "Ann Author"), ItemKind::Mobi).await;
        (a, b)
    }

    /// A work with one item of `kind`.
    async fn book(&self, new: NewWork, kind: ItemKind) -> i64 {
        let title = new.title.clone();
        let id = works::insert(&self.db, &new).await.unwrap();
        item(&self.db, id, self.library, kind, &format!("{title}-{id}")).await;
        id
    }

    async fn run(&self) -> LinkReport {
        link::link_duplicates(&self.db, self.config(), 5_000)
            .await
            .unwrap()
    }

    async fn ids(&self) -> Vec<i64> {
        sqlx::query_scalar("SELECT id FROM works ORDER BY id")
            .fetch_all(self.db.pool())
            .await
            .unwrap()
    }

    async fn cover(&self, work: i64) {
        covers::store_cover(
            &self.db,
            self.config(),
            work,
            b"\x89PNG not really",
            "image/png",
            "embedded",
            None,
        )
        .await
        .unwrap();
    }

    async fn review(&self, work: i64, stars: i64, body: &str, now: i64) {
        db::reviews::upsert(
            &self.db,
            self.user,
            work,
            &NewReview {
                rating_half_stars: Some(stars),
                body: body.into(),
            },
            now,
        )
        .await
        .unwrap();
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
            .fetch_one(self.db.pool())
            .await
            .unwrap()
    }
}

fn by(title: &str, author: &str) -> NewWork {
    NewWork {
        title: title.into(),
        authors: vec![NewContributor::new(author, ContributorRole::Author)],
        ..NewWork::default()
    }
}

#[tokio::test]
async fn the_upgrade_merges_the_formats_of_a_book_once() {
    let mut shelf = Shelf::new().await;
    // What a scan made before: an EPUB without accents or cover, a MOBI with both.
    let epub = shelf
        .book(by("A Cancao de Aquiles", "Madeline Miller"), ItemKind::Epub)
        .await;
    let mobi = shelf
        .book(
            NewWork {
                description: Some("Aquiles e Pátroclo.".into()),
                isbn: Some("9780306406157".into()),
                ..by("A canção de Aquiles", "Miller, Madeline")
            },
            ItemKind::Mobi,
        )
        .await;
    let audio = shelf
        .book(
            NewWork {
                authors: vec![
                    NewContributor::new("Madeline Miller", ContributorRole::Author),
                    NewContributor::new("A Voz", ContributorRole::Narrator),
                ],
                age_rating: Some("Mature 17+".into()),
                ..by("Canção de Aquiles", "")
            },
            ItemKind::Audio,
        )
        .await;
    let other = shelf
        .book(by("Circe", "Madeline Miller"), ItemKind::Epub)
        .await;
    shelf.cover(epub).await;
    matching::set_match(
        &shelf.db,
        mobi,
        matching::MatchState::AutoMatched,
        Some(0.9),
        1,
    )
    .await
    .unwrap();
    // The user's things hang off the works that will go.
    shelf.review(epub, 8, "Lindo.", 100).await;
    let folder = db::collections::create(
        &shelf.db,
        shelf.user,
        &NewCollection {
            name: "Favourites".into(),
            ..NewCollection::default()
        },
        1,
    )
    .await
    .unwrap()
    .id;
    sqlx::query("INSERT INTO collection_works (collection_id, work_id, position) VALUES (?, ?, 0)")
        .bind(folder)
        .bind(audio)
        .execute(shelf.db.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE collections SET cover_work_id = ? WHERE id = ?")
        .bind(audio)
        .bind(folder)
        .execute(shelf.db.pool())
        .await
        .unwrap();

    shelf.upgrade().await;
    assert_eq!(
        shelf
            .count("SELECT COUNT(*) FROM works WHERE title_key = 'cancao de aquiles'")
            .await,
        3,
        "the keys are computed when the database is opened"
    );
    let report = link::run_pending_pass(&shelf.db, shelf.config(), 5_000)
        .await
        .unwrap()
        .expect("pending after the upgrade");
    assert_eq!(
        report,
        LinkReport {
            merged: 2,
            kept_apart: 0
        }
    );

    // The work with the provider match and the description survives...
    assert_eq!(shelf.ids().await, [mobi, other]);
    let work = works::get(&shelf.db, mobi).await.unwrap().unwrap();
    assert_eq!(work.work.title, "A canção de Aquiles");
    assert_eq!(
        work.work.age_rating.as_deref(),
        Some("Mature 17+"),
        "stricter"
    );
    let narrators: Vec<&str> = work
        .authors
        .iter()
        .filter(|a| a.role == ContributorRole::Narrator)
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(narrators, ["A Voz"]);
    // ...with all three formats, the cover, the review and the folder.
    assert_eq!(db::items::for_work(&shelf.db, mobi).await.unwrap().len(), 3);
    let cover = covers::get(&shelf.db, mobi).await.unwrap().expect("cover");
    assert!(shelf.config().join(&cover.path).is_file());
    assert!(!shelf.config().join(format!("covers/{epub}.png")).exists());
    assert_eq!(
        shelf
            .count(&format!(
                "SELECT COUNT(*) FROM reviews WHERE work_id = {mobi}"
            ))
            .await,
        1
    );
    assert_eq!(
        shelf
            .count(&format!(
                "SELECT COUNT(*) FROM collection_works WHERE work_id = {mobi} AND deleted_at IS NULL"
            ))
            .await,
        1
    );
    assert_eq!(
        shelf
            .count(&format!(
                "SELECT cover_work_id FROM collections WHERE id = {folder}"
            ))
            .await,
        mobi
    );

    // Once only, and another run finds nothing.
    assert_eq!(
        link::run_pending_pass(&shelf.db, shelf.config(), 6_000)
            .await
            .unwrap(),
        None
    );
    assert_eq!(shelf.run().await, LinkReport::default());
}

#[tokio::test]
async fn a_book_edited_by_hand_survives_and_keeps_its_fields() {
    let shelf = Shelf::new().await;
    let rich = shelf
        .book(
            NewWork {
                description: Some("From a provider.".into()),
                language: Some("pt".into()),
                ..by("A canção de Aquiles", "Madeline Miller")
            },
            ItemKind::Mobi,
        )
        .await;
    shelf.cover(rich).await;
    let edited = shelf
        .book(by("A Cancao de Aquiles", "Madeline Miller"), ItemKind::Epub)
        .await;
    sqlx::query("UPDATE works SET locked_fields = '[\"title\",\"description\"]' WHERE id = ?")
        .bind(edited)
        .execute(shelf.db.pool())
        .await
        .unwrap();

    assert_eq!(shelf.run().await.merged, 1);
    assert_eq!(shelf.ids().await, [edited]);
    let work = works::get(&shelf.db, edited).await.unwrap().unwrap().work;
    assert_eq!(work.title, "A Cancao de Aquiles", "locked");
    assert_eq!(work.description, None, "locked empty");
    assert_eq!(work.language.as_deref(), Some("pt"), "filled");
    assert!(covers::get(&shelf.db, edited).await.unwrap().is_some());
}

#[tokio::test]
async fn what_would_lose_something_is_left_for_a_person() {
    let shelf = Shelf::new().await;
    // Both edited by hand.
    for kind in [ItemKind::Epub, ItemKind::Mobi] {
        let id = shelf.book(by("Both Edited", "Ann Author"), kind).await;
        sqlx::query("UPDATE works SET locked_fields = '[\"title\"]' WHERE id = ?")
            .bind(id)
            .execute(shelf.db.pool())
            .await
            .unwrap();
    }
    // Two different reviews by one person.
    let a = shelf
        .book(by("Two Views", "Ann Author"), ItemKind::Epub)
        .await;
    let b = shelf
        .book(by("Two Views", "Ann Author"), ItemKind::Mobi)
        .await;
    shelf.review(a, 2, "Dull.", 100).await;
    shelf.review(b, 10, "Wonderful.", 200).await;
    // Two editions, and a book that could be either.
    for isbn in [Some("9780306406157"), Some("9780131103627"), None] {
        shelf
            .book(
                NewWork {
                    isbn: isbn.map(str::to_owned),
                    ..by("Saga", "Ann Author")
                },
                ItemKind::Epub,
            )
            .await;
    }
    let before = shelf.ids().await;
    assert_eq!(
        shelf.run().await,
        LinkReport {
            merged: 0,
            kept_apart: 3
        }
    );
    assert_eq!(shelf.ids().await, before);
}

#[tokio::test]
async fn comics_other_libraries_and_near_misses_are_left_alone() {
    let shelf = Shelf::new().await;
    shelf
        .book(by("Maus", "Art Spiegelman"), ItemKind::Epub)
        .await;
    shelf
        .book(by("Maus", "Art Spiegelman"), ItemKind::Comic)
        .await;
    shelf.book(by("Book 1", "Ann Author"), ItemKind::Epub).await;
    shelf.book(by("Book 2", "Ann Author"), ItemKind::Epub).await;
    shelf
        .book(by("Sapiens", "Yuval Harari"), ItemKind::Epub)
        .await;
    shelf
        .book(by("Sapiens: A History", "Yuval Harari"), ItemKind::Mobi)
        .await;
    // The same book in a library the reader may not use.
    let hidden = libraries::create(&shelf.db, "Adults", "/adults", None)
        .await
        .unwrap()
        .id;
    sqlx::query("UPDATE users SET library_access = 'some' WHERE id = ?")
        .bind(shelf.user)
        .execute(shelf.db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_libraries (user_id, library_id) VALUES (?, ?)")
        .bind(shelf.user)
        .bind(shelf.library)
        .execute(shelf.db.pool())
        .await
        .unwrap();
    shelf
        .book(by("Circe", "Madeline Miller"), ItemKind::Epub)
        .await;
    let id = works::insert(&shelf.db, &by("Circe", "Madeline Miller"))
        .await
        .unwrap();
    item(&shelf.db, id, hidden, ItemKind::Mobi, "circe").await;

    assert_eq!(shelf.run().await, LinkReport::default());
    assert_eq!(shelf.ids().await.len(), 8);
}

#[tokio::test]
async fn a_merge_keeps_a_book_hidden_only_for_those_who_hid_both() {
    let shelf = Shelf::new().await;
    let into = shelf.book(by("Kept", "Ann Author"), ItemKind::Epub).await;
    let from = shelf.book(by("Gone", "Ann Author"), ItemKind::Mobi).await;
    let other = user(&shelf.db, "other", UserRole::User).await;
    for (who, work) in [(shelf.user, into), (other, into), (other, from)] {
        sqlx::query("INSERT INTO hidden_works (user_id, work_id) VALUES (?, ?)")
            .bind(who)
            .bind(work)
            .execute(shelf.db.pool())
            .await
            .unwrap();
    }
    db::edit::merge_works(&shelf.db, into, &[from], 10)
        .await
        .unwrap();
    let still_hidden: Vec<i64> = sqlx::query_scalar(
        "SELECT user_id FROM hidden_works WHERE work_id = ? AND deleted_at IS NULL",
    )
    .bind(into)
    .fetch_all(shelf.db.pool())
    .await
    .unwrap();
    assert_eq!(still_hidden, [other]);
}

#[tokio::test]
async fn an_edited_title_is_found_by_its_new_text() {
    let shelf = Shelf::new().await;
    let work = shelf.book(by("Wrong", "Ann Author"), ItemKind::Epub).await;
    db::edit::apply(
        &shelf.db,
        work,
        &db::edit::WorkPatch {
            title: Some("O Alquimista".into()),
            ..Default::default()
        },
        &[],
        &[],
        1,
    )
    .await
    .unwrap();
    let found = link::find_same_book(
        &shelf.db,
        shelf.library,
        ItemKind::Mobi,
        &by("Alquimista", "Ann Author"),
        &[],
    )
    .await
    .unwrap();
    assert_eq!(found, Some(work));
}

#[tokio::test]
async fn a_review_or_rating_is_never_thrown_away() {
    let shelf = Shelf::new().await;
    // A long review on one, a bare rating on the other (the newer one).
    let (a, b) = shelf.pair("Text And Stars").await;
    shelf
        .rate(a, Some(8), "A long and careful review.", 100)
        .await;
    shelf.rate(b, Some(6), "", 200).await;
    // Two ratings that differ, without text.
    let (c, d) = shelf.pair("Two Ratings").await;
    shelf.rate(c, Some(10), "", 100).await;
    shelf.rate(d, Some(4), "", 200).await;
    // Text without a rating against a rating without text.
    let (e, f) = shelf.pair("Words Or Stars").await;
    shelf.rate(e, None, "Only words.", 100).await;
    shelf.rate(f, Some(4), "", 200).await;

    let before = shelf.ids().await;
    assert_eq!(
        shelf.run().await,
        LinkReport {
            merged: 0,
            kept_apart: 3
        }
    );
    assert_eq!(shelf.ids().await, before);
    assert_eq!(shelf.count("SELECT COUNT(*) FROM reviews").await, 6);
}

#[tokio::test]
async fn the_same_rating_with_one_text_merges_and_keeps_the_text() {
    let shelf = Shelf::new().await;
    // The text is on the work that goes, and is the older row: a merge alone would drop it.
    let (keep, gone) = shelf.pair("Older Text Goes").await;
    shelf.cover(keep).await;
    shelf.rate(gone, Some(8), "Kept words.", 100).await;
    shelf.rate(keep, Some(8), "", 200).await;
    // The text is on the work that stays, and is the older row.
    let (keep2, gone2) = shelf.pair("Older Text Stays").await;
    shelf.cover(keep2).await;
    shelf.rate(keep2, Some(6), "Also kept.", 100).await;
    shelf.rate(gone2, Some(6), "", 200).await;
    // Identical reviews.
    let (keep3, gone3) = shelf.pair("Twins").await;
    shelf.cover(keep3).await;
    shelf.rate(keep3, Some(4), "Same.", 100).await;
    shelf.rate(gone3, Some(4), "Same.", 200).await;

    assert_eq!(
        shelf.run().await,
        LinkReport {
            merged: 3,
            kept_apart: 0
        }
    );
    for (work, review) in [
        (keep, (Some(8), "Kept words.".to_owned())),
        (keep2, (Some(6), "Also kept.".to_owned())),
        (keep3, (Some(4), "Same.".to_owned())),
    ] {
        assert_eq!(shelf.review_of(work).await, Some(review));
    }
    assert_eq!(shelf.count("SELECT COUNT(*) FROM reviews").await, 3);
}

#[tokio::test]
async fn one_merge_that_fails_does_not_stop_the_pass_or_come_back_at_every_start() {
    let mut shelf = Shelf::new().await;
    let (stays, stuck) = shelf.pair("Stuck").await;
    shelf.cover(stays).await;
    let (fine, merged) = shelf.pair("Fine").await;
    shelf.cover(fine).await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE TRIGGER stuck BEFORE DELETE ON works WHEN OLD.id = {stuck}
         BEGIN SELECT RAISE(ABORT, 'broken'); END"
    )))
    .execute(shelf.db.pool())
    .await
    .unwrap();
    shelf.upgrade().await;

    let report = link::run_pending_pass(&shelf.db, shelf.config(), 5_000)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        report,
        LinkReport {
            merged: 1,
            kept_apart: 1
        }
    );
    assert_eq!(shelf.ids().await, [stays, stuck, fine]);
    assert!(!shelf.ids().await.contains(&merged));
    // Nothing of the failed merge stays behind.
    assert_eq!(
        db::items::for_work(&shelf.db, stuck).await.unwrap().len(),
        1
    );
    assert!(!link::pass_pending(&shelf.db).await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pass_that_was_interrupted_goes_on_at_the_next_start() {
    const BOOKS: usize = 30;
    let mut shelf = Shelf::new().await;
    for n in 0..BOOKS {
        let (_, gone) = shelf.pair(&format!("Story {}", "x".repeat(n + 1))).await;
        shelf.cover(gone).await;
    }
    shelf.upgrade().await;

    // Cut off after the first merge, as a restart would.
    let merged_one = async {
        while shelf.ids().await.len() == BOOKS * 2 {
            tokio::task::yield_now().await;
        }
    };
    tokio::select! {
        biased;
        () = merged_one => {}
        report = link::run_pending_pass(&shelf.db, shelf.config(), 5_000) => {
            panic!("finished before it could be interrupted: {report:?}");
        }
    }
    let left = shelf.ids().await.len();
    assert!(left > BOOKS && left < BOOKS * 2, "{left}");
    assert!(link::pass_pending(&shelf.db).await.unwrap());

    let report = link::run_pending_pass(&shelf.db, shelf.config(), 6_000)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(report.merged, (left - BOOKS) as u64);
    assert_eq!(shelf.ids().await.len(), BOOKS);
    assert_eq!(
        shelf.count("SELECT COUNT(*) FROM covers").await,
        BOOKS as i64
    );
    for id in shelf.ids().await {
        let cover = covers::get(&shelf.db, id).await.unwrap().unwrap();
        assert!(shelf.config().join(&cover.path).is_file(), "{id}");
    }
}

#[tokio::test]
async fn across_audiences_an_identifier_brings_only_itself_and_the_age_rating() {
    let shelf = Shelf::new().await;
    let work = shelf.book(by("Grim", "Ann Author"), ItemKind::Epub).await;
    let other = libraries::create(&shelf.db, "Adults", "/adults", None)
        .await
        .unwrap()
        .id;
    sqlx::query("UPDATE users SET library_access = 'some' WHERE id = ?")
        .bind(shelf.user)
        .execute(shelf.db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_libraries (user_id, library_id) VALUES (?, ?)")
        .bind(shelf.user)
        .bind(shelf.library)
        .execute(shelf.db.pool())
        .await
        .unwrap();
    let new = NewWork {
        description: Some("Private.".into()),
        language: Some("en".into()),
        isbn: Some("9780306406157".into()),
        age_rating: Some("R18+".into()),
        tags: vec!["secret".into()],
        authors: vec![NewContributor::new("A Voice", ContributorRole::Narrator)],
        ..by("Grim", "Ann Author")
    };
    let donor = link::Donor {
        work: &new,
        series_name: Some("Hidden Series"),
        published_year: Some(1999),
    };
    link::absorb(&shelf.db, work, other, &donor, 10)
        .await
        .unwrap();

    let got = works::get(&shelf.db, work).await.unwrap().unwrap();
    assert_eq!(got.work.isbn.as_deref(), Some("9780306406157"));
    assert_eq!(got.work.age_rating.as_deref(), Some("R18+"));
    assert_eq!(
        (got.work.description, got.work.language, got.work.series_id),
        (None, None, None)
    );
    assert_eq!(got.work.published_year, None);
    assert_eq!(got.work.tags, "[]");
    assert!(
        got.authors
            .iter()
            .all(|a| a.role == ContributorRole::Author)
    );

    // The same people: everything it lacks.
    link::absorb(&shelf.db, work, shelf.library, &donor, 11)
        .await
        .unwrap();
    let got = works::get(&shelf.db, work).await.unwrap().unwrap();
    assert_eq!(got.work.description.as_deref(), Some("Private."));
    assert!(got.work.series_id.is_some());
    assert!(
        got.authors
            .iter()
            .any(|a| a.role == ContributorRole::Narrator)
    );
}

/// Each format of a book has its own ISBN or ASIN, and may lack a tag another has: only two
/// editions of one format are told apart by them.
#[tokio::test]
async fn identifiers_and_missing_numbers_count_within_a_format_only() {
    let shelf = Shelf::new().await;
    let edition = |title: &str, isbn: Option<&str>, index: Option<f64>| NewWork {
        isbn: isbn.map(str::to_owned),
        series_index: index,
        ..by(title, "Ann Author")
    };
    let (one, two) = (Some("9780306406157"), Some("9780131103627"));
    // Across formats: linked.
    for (title, a, b, kinds) in [
        ("Isbn Across", one, two, [ItemKind::Epub, ItemKind::Mobi]),
        ("Audio Across", one, two, [ItemKind::Epub, ItemKind::Audio]),
    ] {
        shelf.book(edition(title, a, None), kinds[0]).await;
        shelf.book(edition(title, b, None), kinds[1]).await;
    }
    shelf
        .book(edition("Index Across", None, Some(1.0)), ItemKind::Epub)
        .await;
    shelf
        .book(edition("Index Across", None, None), ItemKind::Mobi)
        .await;
    // Within one format: apart.
    shelf
        .book(edition("Isbn Within", one, None), ItemKind::Epub)
        .await;
    shelf
        .book(edition("Isbn Within", two, None), ItemKind::Epub)
        .await;
    shelf
        .book(edition("Index Within", None, Some(1.0)), ItemKind::Epub)
        .await;
    shelf
        .book(edition("Index Within", None, None), ItemKind::Epub)
        .await;

    assert_eq!(shelf.run().await.merged, 3);
    let titles: Vec<String> = sqlx::query_scalar("SELECT title FROM works ORDER BY title")
        .fetch_all(shelf.db.pool())
        .await
        .unwrap();
    assert_eq!(
        titles,
        [
            "Audio Across",
            "Index Across",
            "Index Within",
            "Index Within",
            "Isbn Across",
            "Isbn Within",
            "Isbn Within",
        ]
    );
}

#[tokio::test]
async fn genres_and_tags_set_by_hand_stay_with_their_locks() {
    // Two books that were both edited are left for a person, so one of the two has the edits;
    // either one.
    for edited in [0, 1] {
        let shelf = Shelf::new().await;
        let (a, b) = shelf.pair("Circe").await;
        sqlx::query(
            r#"UPDATE works SET genres = '["mythology"]', tags = '["Witches"]',
                 locked_fields = '["genres","tags"]' WHERE id = ?"#,
        )
        .bind([a, b][edited])
        .execute(shelf.db.pool())
        .await
        .unwrap();
        assert_eq!(shelf.run().await.merged, 1);
        let survivor = shelf.ids().await[0];
        let work = works::get(&shelf.db, survivor).await.unwrap().unwrap().work;
        assert_eq!(work.genre_list(), ["mythology"]);
        assert_eq!(work.tag_list(), ["Witches"]);
        assert_eq!(work.locked(), ["genres", "tags"]);
    }
}
