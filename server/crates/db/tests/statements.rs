//! How many statements some things take. Alone in its file: it counts all that the process sends.

use std::sync::atomic::{AtomicUsize, Ordering};

use db::access::Access;
use db::{Db, UserRole, imports, users};
use domain::import::{Row, parse};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

static SENT: AtomicUsize = AtomicUsize::new(0);

/// Counts what sqlx says it sent.
struct Counter;

impl Subscriber for Counter {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target() == "sqlx::query"
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {
        SENT.fetch_add(1, Ordering::SeqCst);
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// An import writes in one transaction, and whoever saves a place meanwhile waits for it, for 5 s at
/// most. With some statements for every book, a long history took longer than that.
#[tokio::test]
async fn an_import_takes_no_statement_for_each_book() {
    tracing::subscriber::set_global_default(Counter).unwrap();
    let db = Db::open_in_memory().await.unwrap();
    let user = users::create(&db, "ann", "h", UserRole::User)
        .await
        .unwrap();
    let mut csv =
        String::from("Book Id,Title,Author,ISBN13,My Rating,Date Read,Exclusive Shelf,My Review\n");
    for i in 0..1000 {
        let author = i % 10;
        csv.push_str(&format!(
            "{i},Some Book {i},Author {author},{},4,2020/05/11,read,good\n",
            9_780_000_000_000_u64 + i
        ));
    }
    let (source, rows) = parse(csv.as_bytes()).unwrap();
    let books: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row {
            Row::Book(book) => Some(*book),
            Row::Unreadable { .. } => None,
        })
        .collect();
    let before = SENT.load(Ordering::SeqCst);
    let access = Access::unrestricted(user.id);
    let (_, plan) = imports::run(&db, &access, source, &books, Default::default(), 10)
        .await
        .unwrap();
    let sent = SENT.load(Ordering::SeqCst) - before;
    assert_eq!((plan.books, plan.reads, plan.reviews), (1000, 1000, 1000));
    // Three for each of ten authors, twenty of 200 rows, and the plan.
    assert!((20..80).contains(&sent), "{sent} statements");

    let rows: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM works WHERE imported_by IS NOT NULL),
                (SELECT COUNT(*) FROM work_authors), (SELECT COUNT(*) FROM reads),
                (SELECT COUNT(*) FROM reviews)",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(rows, (1000, 1000, 1000, 1000));
}
