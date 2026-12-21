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
    // Two volumes, and a book that could be either.
    for index in [Some(1.0), Some(2.0), None] {
        shelf
            .book(
                NewWork {
                    series_index: index,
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
        &by("Alquimista", "Ann Author"),
        &[],
    )
    .await
    .unwrap();
    assert_eq!(found, Some(work));
}
