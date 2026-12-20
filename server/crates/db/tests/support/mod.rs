//! Helpers for the ADR 0014 tests: a database with two libraries, users and works of known
//! age ratings.
#![allow(dead_code)]

use db::access::Access;
use db::items::{NewItem, NewItemFile};
use db::works::{NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind, UserRole, libraries, users, works};

pub struct World {
    pub db: Db,
    pub lib1: i64,
    pub lib2: i64,
    pub admin: i64,
    pub alice: i64,
    pub bob: i64,
    /// Teen, in lib1.
    pub teen: i64,
    /// Mature 17+, in lib2.
    pub mature: i64,
    /// No rating, in lib1.
    pub unrated: i64,
    /// "Rating Pending" (not on the scale), in lib1.
    pub pending: i64,
    /// Everyone, with an item in each library.
    pub both: i64,
}

pub async fn user(db: &Db, name: &str, role: UserRole) -> i64 {
    users::create(db, name, "hash", role).await.unwrap().id
}

/// A work with one epub item in `library_id`; returns `(work id, item id)`.
pub async fn work(db: &Db, title: &str, library_id: i64, age: Option<&str>) -> (i64, i64) {
    let work_id = works::insert(
        db,
        &NewWork {
            title: title.into(),
            age_rating: age.map(str::to_owned),
            authors: vec![NewContributor::new("Someone", ContributorRole::Author)],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let item = item(db, work_id, library_id, ItemKind::Epub, title).await;
    (work_id, item)
}

pub async fn item(db: &Db, work_id: i64, library_id: i64, kind: ItemKind, name: &str) -> i64 {
    db::items::insert(
        db,
        &NewItem {
            library_id,
            work_id,
            kind,
            root_path: format!("{name}.{}", kind.as_str()),
            duration_s: None,
            pages: Some(10),
            files: vec![NewItemFile {
                path: format!("{name}.{}", kind.as_str()),
                fingerprint: format!("fp-{name}-{}-{library_id}", kind.as_str()),
                size: 100,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap()
}

impl World {
    pub async fn new() -> Self {
        let db = Db::open_in_memory().await.unwrap();
        let lib1 = libraries::create(&db, "One", "/one", None)
            .await
            .unwrap()
            .id;
        let lib2 = libraries::create(&db, "Two", "/two", None)
            .await
            .unwrap()
            .id;
        let admin = user(&db, "admin", UserRole::Admin).await;
        let alice = user(&db, "alice", UserRole::User).await;
        let bob = user(&db, "bob", UserRole::User).await;
        let (teen, _) = work(&db, "Teen book", lib1, Some("Teen")).await;
        let (mature, _) = work(&db, "Mature book", lib2, Some("Mature 17+")).await;
        let (unrated, _) = work(&db, "Unrated book", lib1, None).await;
        let (pending, _) = work(&db, "Pending book", lib1, Some("Rating Pending")).await;
        let (both, _) = work(&db, "Everyone book", lib1, Some("Everyone")).await;
        item(&db, both, lib2, ItemKind::Pdf, "everyone-pdf").await;
        Self {
            db,
            lib1,
            lib2,
            admin,
            alice,
            bob,
            teen,
            mature,
            unrated,
            pending,
            both,
        }
    }

    pub async fn access(&self, user_id: i64) -> Access {
        db::access::load(&self.db, user_id).await.unwrap().unwrap()
    }

    /// The titles of the works the user sees in the plain list (hidden ones left out).
    pub async fn titles(&self, user_id: i64) -> Vec<String> {
        let a = self.access(user_id).await;
        let page = works::search(&self.db, &a, &works::WorkFilter::default(), 100, 0)
            .await
            .unwrap();
        page.works.into_iter().map(|w| w.work.title).collect()
    }
}

pub fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}
