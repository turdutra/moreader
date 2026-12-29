//! Migration 0024 (ADR 0031) on a database with books from before it: the sort keys are filled in,
//! they follow every change of a title, and the lists keep their order.

mod support;

use db::access::Access;
use db::edit::{SeriesPatch, WorkPatch};
use db::series::{self, SeriesFilter};
use db::works::{self, Sort, SortKey, WorkFilter};
use db::{Db, ItemKind};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

/// Titles whose order depends on the folding: case, accents, punctuation and a number.
const TITLES: [&str; 8] = [
    "zebra",
    "Élan",
    "elan 2",
    "Água Viva",
    "agua",
    "'Tis",
    "The Hobbit",
    "Über",
];

async fn sorted_titles(db: &Db, sort: Option<Sort>) -> Vec<String> {
    let filter = WorkFilter {
        sort,
        ..WorkFilter::default()
    };
    works::search(db, &Access::admin(1), &filter, 50, 0)
        .await
        .unwrap()
        .works
        .into_iter()
        .map(|w| w.work.title)
        .collect()
}

/// Every stored key is the one of its text.
async fn assert_keys(db: &Db) {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT title, sort_title FROM works UNION ALL SELECT name, sort_name FROM series",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert!(!rows.is_empty());
    for (text, key) in rows {
        assert_eq!(key, Some(domain::link::fold(&text)), "{text}");
    }
}

#[tokio::test]
async fn books_from_before_get_their_sort_keys_and_the_order_stays() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("moreader.db");
    let options = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::migrate!("./migrations")
        .run_to(23, &pool)
        .await
        .unwrap();
    for (sql, texts) in [
        ("INSERT INTO works (title) VALUES (?)", &TITLES[..]),
        (
            "INSERT INTO series (name, name_key) VALUES (?1, lower(?1))",
            &["Zorro", "Álbum"][..],
        ),
    ] {
        for text in texts {
            sqlx::query(sql).bind(*text).execute(&pool).await.unwrap();
        }
    }
    pool.close().await;

    let db = Db::open(&path).await.unwrap();
    assert_keys(&db).await;
    let mut expected = TITLES.to_vec();
    expected.sort_by_key(|t| domain::link::fold(t));
    assert_eq!(sorted_titles(&db, None).await, expected);
    expected.reverse();
    let reverse = Sort {
        key: SortKey::Title,
        reverse: true,
    };
    assert_eq!(sorted_titles(&db, Some(reverse)).await, expected);
}

#[tokio::test]
async fn whoever_writes_a_title_or_a_series_writes_its_key() {
    let db = Db::open_in_memory().await.unwrap();
    let library = db::libraries::create(&db, "L", "/l", None)
        .await
        .unwrap()
        .id;
    let (work, item) = support::work(&db, "Água Viva", library, None).await;
    support::item(&db, work, library, ItemKind::Pdf, "another format").await;
    assert_keys(&db).await;

    // Edited by hand (or by a match: the same function), with a new series.
    let patch = WorkPatch {
        title: Some("Élan Vital".into()),
        series: Some(Some(SeriesPatch {
            name: "Série Ótima".into(),
            index: Some(1.0),
        })),
        ..WorkPatch::default()
    };
    db::edit::apply(&db, work, &patch, &[], &[], 5)
        .await
        .unwrap();
    works::series_get_or_create(&db, "Über").await.unwrap();
    assert_keys(&db).await;
    assert_eq!(sorted_titles(&db, None).await, ["Élan Vital"]);

    // The copy a split makes.
    db::edit::split_item(&db, item, 6).await.unwrap().unwrap();
    assert_keys(&db).await;

    let page = series::list(&db, &Access::admin(1), &SeriesFilter::default(), 10, 0)
        .await
        .unwrap();
    assert_eq!(page.rows[0].name, "Série Ótima");
}
