//! Series pages: the list with counts and covers, and the reading order of one series.

use db::items::{self, NewItem, NewItemFile};
use db::series::{self, SeriesFilter};
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind, ReadingDirection, UserRole, libraries, progress, users};

struct Fixture {
    db: Db,
    lib: i64,
    user: i64,
}

impl Fixture {
    async fn new() -> Self {
        let db = Db::open_in_memory().await.unwrap();
        let lib = libraries::create(&db, "Comics", "/c", None)
            .await
            .unwrap()
            .id;
        let user = users::create(&db, "alice", "h", UserRole::Admin)
            .await
            .unwrap()
            .id;
        Self { db, lib, user }
    }

    /// A comic work in `series` with one `.cbz` item; returns `(work id, item id)`.
    async fn comic(
        &self,
        title: &str,
        series: Option<&str>,
        volume: Option<f64>,
        chapter: Option<f64>,
    ) -> (i64, i64) {
        self.comic_in(self.lib, title, series, volume, chapter)
            .await
    }

    async fn comic_in(
        &self,
        lib: i64,
        title: &str,
        series: Option<&str>,
        volume: Option<f64>,
        chapter: Option<f64>,
    ) -> (i64, i64) {
        let series_id = match series {
            Some(name) => Some(works::series_get_or_create(&self.db, name).await.unwrap()),
            None => None,
        };
        let work = works::insert(
            &self.db,
            &NewWork {
                title: title.into(),
                series_id,
                volume_number: volume,
                chapter_number: chapter,
                reading_direction: Some(ReadingDirection::Rtl),
                genres: vec![
                    "Action".into(),
                    "action".into(),
                    " ".into(),
                    "Comedy".into(),
                ],
                authors: vec![NewContributor::new("Eiichiro Oda", ContributorRole::Author)],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let item = items::insert(
            &self.db,
            &NewItem {
                library_id: lib,
                work_id: work,
                kind: ItemKind::Comic,
                root_path: format!("{title}.cbz"),
                duration_s: None,
                pages: Some(20),
                files: vec![NewItemFile {
                    path: format!("{title}.cbz"),
                    fingerprint: format!("fp-{title}"),
                    size: 1,
                    track_no: None,
                    duration_s: None,
                }],
            },
        )
        .await
        .unwrap();
        (work, item)
    }
}

#[tokio::test]
async fn works_are_listed_in_reading_order_with_specials_last() {
    let f = Fixture::new().await;
    let (v2, _) = f.comic("OP v02", Some("One Piece"), Some(2.0), None).await;
    let (special, _) = f.comic("OP Omake", Some("One Piece"), None, None).await;
    let (loose, _) = f
        .comic("OP c105", Some("One Piece"), None, Some(105.0))
        .await;
    let (v1c10, _) = f
        .comic("OP v01 c010", Some("One Piece"), Some(1.0), Some(10.0))
        .await;
    let (v1c2, _) = f
        .comic("OP v01 c002", Some("One Piece"), Some(1.0), Some(2.0))
        .await;
    let (v1, _) = f.comic("OP v01", Some("One Piece"), Some(1.0), None).await;
    let (other, _) = f.comic("Berserk 1", Some("Berserk"), Some(1.0), None).await;

    let list = series::list(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        &SeriesFilter::default(),
        50,
        0,
    )
    .await
    .unwrap();
    assert_eq!(list.total, 2);
    let names: Vec<_> = list
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r.work_count))
        .collect();
    assert_eq!(names, [("Berserk", 1), ("One Piece", 6)]);
    assert_eq!(list.rows[0].cover_work_id, None, "no cover yet");
    let op = list.rows[1].id;

    let order: Vec<i64> =
        series::works(&f.db, &db::access::Access::unrestricted(f.user), op, false)
            .await
            .unwrap()
            .iter()
            .map(|w| w.work.id)
            .collect();
    // A whole volume before its own chapters (chapter NULL sorts last), loose chapters after
    // the volumes, specials at the end.
    assert_eq!(order, [v1c2, v1c10, v1, v2, loose, special]);
    assert!(!order.contains(&other));

    let w = &series::works(&f.db, &db::access::Access::unrestricted(f.user), op, false)
        .await
        .unwrap()[0];
    assert_eq!(w.kinds, [ItemKind::Comic]);
    assert!(!w.missing && !w.has_cover);
    assert!(w.item_id.is_some());
    assert_eq!(w.progress_percent, None);
    assert_eq!(w.work.direction(), Some(ReadingDirection::Rtl));
    assert_eq!(
        w.work.genre_list(),
        ["adventure", "humor"],
        "mapped to slugs, no empties or repeats"
    );
}

#[tokio::test]
async fn covers_progress_and_finished_counts_are_per_user() {
    let f = Fixture::new().await;
    let (w1, i1) = f.comic("S v01", Some("S"), Some(1.0), None).await;
    let (w2, _) = f.comic("S v02", Some("S"), Some(2.0), None).await;
    for work in [w2] {
        sqlx::query("INSERT INTO covers (work_id, path, source) VALUES (?, 'c.jpg', 'embedded')")
            .bind(work)
            .execute(f.db.pool())
            .await
            .unwrap();
    }
    let bob = users::create(&f.db, "bob", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    progress::put(
        &f.db,
        f.user,
        i1,
        &progress::NewProgress {
            locator_json: "{}".into(),
            percent: 40.0,
            position_s: None,
            updated_at: 5,
            device_id: None,
        },
        6,
    )
    .await
    .unwrap();
    db::reads::insert(
        &f.db,
        f.user,
        w1,
        &db::reads::NewRead {
            status: db::reads::ReadStatus::Reading,
            started_on: Some("2026-01-01".into()),
            finished_on: None,
            format_hint: None,
        },
        7,
    )
    .await
    .unwrap();

    let mine = series::list(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        &SeriesFilter::default(),
        50,
        0,
    )
    .await
    .unwrap();
    assert_eq!(
        mine.rows[0].cover_work_id,
        Some(w2),
        "the first work that has a cover"
    );
    assert_eq!(mine.rows[0].finished_count, 0);
    let works = series::works(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        mine.rows[0].id,
        false,
    )
    .await
    .unwrap();
    assert_eq!(works[0].progress_percent, Some(40.0));
    assert_eq!(works[1].progress_percent, None);
    assert!(works[1].has_cover);
    let theirs = series::works(
        &f.db,
        &db::access::Access::unrestricted(bob),
        mine.rows[0].id,
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        theirs[0].progress_percent, None,
        "someone else's progress is not mine"
    );

    // Finish v01: the count follows the latest read.
    db::reads::update(
        &f.db,
        f.user,
        db::reads::for_work(&f.db, f.user, w1).await.unwrap()[0].id,
        &db::reads::ReadPatch {
            status: Some(db::reads::ReadStatus::Finished),
            finished_on: Some(Some("2026-02-01".into())),
            ..Default::default()
        },
        8,
    )
    .await
    .unwrap();
    let mine = series::get(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        mine.rows[0].id,
        false,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(mine.finished_count, 1);
    let bobs = series::get(
        &f.db,
        &db::access::Access::unrestricted(bob),
        mine.id,
        false,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(bobs.finished_count, 0);
    assert!(
        series::get(&f.db, &db::access::Access::unrestricted(f.user), 999, false)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn the_list_filters_by_name_and_library_and_pages() {
    let f = Fixture::new().await;
    let other_lib = libraries::create(&f.db, "Other", "/o", None)
        .await
        .unwrap()
        .id;
    f.comic("a1", Some("Alpha Saga"), Some(1.0), None).await;
    f.comic("b1", Some("Beta Saga"), Some(1.0), None).await;
    f.comic("g1", Some("Gamma"), Some(1.0), None).await;
    works::series_get_or_create(&f.db, "Empty").await.unwrap();
    // Gamma also lives in the other library.
    f.comic_in(other_lib, "g2", Some("Gamma"), Some(2.0), None)
        .await;

    let names = |page: &db::series::SeriesPage| {
        page.rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>()
    };
    let all = series::list(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        &SeriesFilter::default(),
        50,
        0,
    )
    .await
    .unwrap();
    assert_eq!(
        names(&all),
        ["Alpha Saga", "Beta Saga", "Gamma"],
        "a series without works is left out"
    );
    assert_eq!(all.total, 3);

    let saga = SeriesFilter {
        q: Some("SAGA".into()),
        library_id: None,
        include_hidden: false,
        ..SeriesFilter::default()
    };
    assert_eq!(
        names(
            &series::list(
                &f.db,
                &db::access::Access::unrestricted(f.user),
                &saga,
                50,
                0
            )
            .await
            .unwrap()
        ),
        ["Alpha Saga", "Beta Saga"]
    );
    let a_saga = SeriesFilter {
        q: Some("alpha saga".into()),
        library_id: None,
        include_hidden: false,
        ..SeriesFilter::default()
    };
    assert_eq!(
        names(
            &series::list(
                &f.db,
                &db::access::Access::unrestricted(f.user),
                &a_saga,
                50,
                0
            )
            .await
            .unwrap()
        ),
        ["Alpha Saga"]
    );
    let wild = SeriesFilter {
        q: Some("%".into()),
        library_id: None,
        include_hidden: false,
        ..SeriesFilter::default()
    };
    assert!(
        series::list(
            &f.db,
            &db::access::Access::unrestricted(f.user),
            &wild,
            50,
            0
        )
        .await
        .unwrap()
        .rows
        .is_empty()
    );
    let lib = SeriesFilter {
        q: None,
        library_id: Some(other_lib),
        include_hidden: false,
        ..SeriesFilter::default()
    };
    let in_other = series::list(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        &lib,
        50,
        0,
    )
    .await
    .unwrap();
    assert_eq!(names(&in_other), ["Gamma"]);
    assert_eq!(
        in_other.rows[0].work_count, 2,
        "the count is of the series, not of the library"
    );

    let page = series::list(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        &SeriesFilter::default(),
        1,
        1,
    )
    .await
    .unwrap();
    assert_eq!(
        (names(&page), page.total),
        (vec!["Beta Saga".to_owned()], 3)
    );

    let authors = series::authors(
        &f.db,
        &db::access::Access::unrestricted(f.user),
        all.rows[2].id,
        10,
    )
    .await
    .unwrap();
    assert_eq!(
        authors.len(),
        1,
        "one person credited on several works is listed once"
    );
    assert_eq!(authors[0].name, "Eiichiro Oda");
}
