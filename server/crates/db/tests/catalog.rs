use db::items::{self, NewItem, NewItemFile};
use db::works::{self, NewContributor, NewWork};
use db::{ContributorRole, Db, ItemKind, catalog, libraries};

struct Fixture {
    db: Db,
    lib: i64,
}

impl Fixture {
    async fn new() -> Self {
        let db = Db::open_in_memory().await.unwrap();
        let lib = libraries::create(&db, "Books", "/books", None)
            .await
            .unwrap()
            .id;
        Self { db, lib }
    }

    /// A work with one EPUB file; returns `(work id, file id)`.
    async fn work(
        &self,
        title: &str,
        author: &str,
        series: Option<(&str, f64)>,
        created_at: i64,
    ) -> (i64, i64) {
        let series_id = match series {
            Some((name, _)) => Some(works::series_get_or_create(&self.db, name).await.unwrap()),
            None => None,
        };
        let work = works::insert(
            &self.db,
            &NewWork {
                title: title.into(),
                series_id,
                series_index: series.map(|s| s.1),
                authors: vec![NewContributor::new(author, ContributorRole::Author)],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE works SET created_at = ? WHERE id = ?")
            .bind(created_at)
            .bind(work)
            .execute(self.db.pool())
            .await
            .unwrap();
        let item = items::insert(
            &self.db,
            &NewItem {
                library_id: self.lib,
                work_id: work,
                kind: ItemKind::Epub,
                root_path: format!("{title}.epub"),
                duration_s: None,
                pages: None,
                files: vec![NewItemFile {
                    path: format!("{title}.epub"),
                    fingerprint: format!("fp-{title}"),
                    size: 5,
                    track_no: None,
                    duration_s: None,
                }],
            },
        )
        .await
        .unwrap();
        let file = items::files(&self.db, item).await.unwrap()[0].id;
        (work, file)
    }
}

fn titles(page: &works::WorkPage) -> Vec<&str> {
    page.works.iter().map(|w| w.work.title.as_str()).collect()
}

#[tokio::test]
async fn works_by_title_recency_search_author_and_series() {
    let f = Fixture::new().await;
    let (dune, _) = f
        .work("Dune", "Frank Herbert", Some(("Dune", 1.0)), 100)
        .await;
    f.work("Dune Messiah", "Frank Herbert", Some(("Dune", 2.0)), 300)
        .await;
    f.work("Emma", "Jane Austen", None, 200).await;

    assert_eq!(
        titles(
            &catalog::all(&f.db, &db::access::Access::unrestricted(0), 10, 0)
                .await
                .unwrap()
        ),
        ["Dune", "Dune Messiah", "Emma"]
    );
    assert_eq!(
        titles(
            &catalog::recent(&f.db, &db::access::Access::unrestricted(0), 10, 0)
                .await
                .unwrap()
        ),
        ["Dune Messiah", "Emma", "Dune"]
    );
    let page = catalog::recent(&f.db, &db::access::Access::unrestricted(0), 1, 1)
        .await
        .unwrap();
    assert_eq!((page.total, titles(&page)), (3, vec!["Emma"]));
    assert_eq!(
        titles(
            &catalog::search(&f.db, &db::access::Access::unrestricted(0), "austen", 10, 0)
                .await
                .unwrap()
        ),
        ["Emma"]
    );

    let authors = catalog::authors(&f.db, &db::access::Access::unrestricted(0), 10, 0)
        .await
        .unwrap();
    assert_eq!(authors.total, 2);
    assert_eq!(
        authors
            .rows
            .iter()
            .map(|a| (a.name.as_str(), a.works))
            .collect::<Vec<_>>(),
        [("Frank Herbert", 2), ("Jane Austen", 1)]
    );
    let herbert = authors.rows[0].id;
    assert_eq!(
        catalog::author_name(&f.db, herbert)
            .await
            .unwrap()
            .as_deref(),
        Some("Frank Herbert")
    );
    assert_eq!(catalog::author_name(&f.db, 999).await.unwrap(), None);
    assert_eq!(
        titles(
            &catalog::by_author(&f.db, &db::access::Access::unrestricted(0), herbert, 10, 0)
                .await
                .unwrap()
        ),
        ["Dune", "Dune Messiah"]
    );
    assert_eq!(
        catalog::authors(&f.db, &db::access::Access::unrestricted(0), 1, 1)
            .await
            .unwrap()
            .rows[0]
            .name,
        "Jane Austen"
    );

    let series = catalog::series(&f.db, &db::access::Access::unrestricted(0), 10, 0)
        .await
        .unwrap();
    assert_eq!(
        (
            series.total,
            series.rows[0].name.as_str(),
            series.rows[0].works
        ),
        (1, "Dune", 2)
    );
    let in_series = catalog::by_series(
        &f.db,
        &db::access::Access::unrestricted(0),
        series.rows[0].id,
        10,
        0,
    )
    .await
    .unwrap();
    assert_eq!(titles(&in_series), ["Dune", "Dune Messiah"]);
    assert_eq!(in_series.works[0].work.id, dune);
}

#[tokio::test]
async fn missing_works_are_left_out_and_files_come_in_play_order() {
    let f = Fixture::new().await;
    let (gone, gone_file) = f.work("Gone", "Nobody", Some(("Lost", 1.0)), 1).await;
    let (here, here_file) = f.work("Here", "Somebody", None, 2).await;
    let item = items::get_file(&f.db, gone_file)
        .await
        .unwrap()
        .unwrap()
        .item_id;
    items::mark_item_missing(&f.db, item, 9).await.unwrap();

    assert_eq!(
        titles(
            &catalog::all(&f.db, &db::access::Access::unrestricted(0), 10, 0)
                .await
                .unwrap()
        ),
        ["Here"]
    );
    assert_eq!(
        catalog::all(&f.db, &db::access::Access::unrestricted(0), 10, 0)
            .await
            .unwrap()
            .total,
        1
    );
    assert_eq!(
        catalog::authors(&f.db, &db::access::Access::unrestricted(0), 10, 0)
            .await
            .unwrap()
            .total,
        1
    );
    assert_eq!(
        catalog::series(&f.db, &db::access::Access::unrestricted(0), 10, 0)
            .await
            .unwrap()
            .total,
        0
    );

    let files = catalog::files_of_works(&f.db, &db::access::Access::unrestricted(0), &[gone, here])
        .await
        .unwrap();
    assert_eq!(files.len(), 1, "files of missing items are not offered");
    assert_eq!(
        (files[0].work_id, files[0].file_id, files[0].kind.as_str()),
        (here, here_file, "epub")
    );
    assert!(
        catalog::files_of_works(&f.db, &db::access::Access::unrestricted(0), &[])
            .await
            .unwrap()
            .is_empty()
    );
}
