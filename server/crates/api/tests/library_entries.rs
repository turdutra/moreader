//! The books and series of the Library in one list (ADR 0034): `GET /api/v1/library` and
//! `GET /api/v1/library/ids`.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::works::{NewContributor, NewWork};
use db::{ContributorRole, ItemKind};
use serde_json::{Value, json};

/// A book to make: what the orders go by.
#[derive(Clone, Copy)]
struct Book {
    title: &'static str,
    author: Option<&'static str>,
    series: Option<&'static str>,
    volume: i64,
    added: i64,
    year: Option<i64>,
    rating: Option<i64>,
    read: Option<i64>,
}

const NONE: Book = Book {
    title: "",
    author: None,
    series: None,
    volume: 1,
    added: 0,
    year: None,
    rating: None,
    read: None,
};

/// Two series of two books (`Middle`, `Zeta`), a series of one (`Solo`) and books without, with
/// equal and missing values in every order. A book is also titled as the series `Middle`.
const BOOKS: [Book; 8] = [
    Book {
        title: "Zulu",
        author: Some("Young"),
        series: Some("Middle"),
        volume: 1,
        added: 10,
        year: Some(1990),
        rating: Some(4),
        read: Some(100),
    },
    Book {
        title: "Apple",
        author: Some("Adams"),
        series: Some("Middle"),
        volume: 2,
        added: 50,
        year: Some(2000),
        rating: Some(8),
        read: Some(50),
    },
    Book {
        title: "Delta",
        author: Some("Brown"),
        series: Some("Solo"),
        added: 20,
        ..NONE
    },
    Book {
        title: "Alpha",
        author: Some("Brown"),
        added: 20,
        year: Some(2000),
        rating: Some(8),
        ..NONE
    },
    Book {
        title: "Middle",
        author: Some("Young"),
        added: 50,
        read: Some(100),
        ..NONE
    },
    Book {
        title: "Omega",
        added: 30,
        year: Some(1980),
        rating: Some(4),
        read: Some(70),
        ..NONE
    },
    Book {
        title: "Kappa",
        author: Some("Adams"),
        series: Some("Zeta"),
        volume: 1,
        added: 40,
        ..NONE
    },
    Book {
        title: "Lambda",
        author: Some("Adams"),
        series: Some("Zeta"),
        volume: 2,
        added: 40,
        ..NONE
    },
];

struct Shelf {
    lib: Library,
    user_id: i64,
    books: Vec<i64>,
    items: Vec<i64>,
}

impl Shelf {
    async fn new(books: &[Book]) -> Self {
        let lib = Library::new().await;
        let db = lib.app.db().clone();
        let user_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'reader'")
            .fetch_one(db.pool())
            .await
            .unwrap();
        let mut shelf = Shelf {
            lib,
            user_id,
            books: Vec::new(),
            items: Vec::new(),
        };
        for book in books {
            let series = match book.series {
                Some(name) => Some(db::works::series_get_or_create(&db, name).await.unwrap()),
                None => None,
            };
            let work = db::works::insert(
                &db,
                &NewWork {
                    title: book.title.into(),
                    series_id: series,
                    volume_number: series.map(|_| book.volume as f64),
                    authors: book
                        .author
                        .map(|a| NewContributor::new(a, ContributorRole::Author))
                        .into_iter()
                        .collect(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            let name = format!("{work}.epub");
            let (item, _) = shelf
                .lib
                .item(work, ItemKind::Epub, &name, &[(&name, 1)])
                .await;
            shelf
                .sql(&format!(
                    "UPDATE works SET created_at = {}, published_year = {} WHERE id = {work}",
                    book.added,
                    book.year.map_or("NULL".into(), |y| y.to_string())
                ))
                .await;
            if let Some(rating) = book.rating {
                shelf
                    .sql(&format!(
                        "INSERT INTO reviews (user_id, work_id, rating_half_stars, body, private, created_at, updated_at)
                         VALUES ({user_id}, {work}, {rating}, '', 1, 1, 1)"
                    ))
                    .await;
            }
            if let Some(read) = book.read {
                shelf
                    .sql(&format!(
                        "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at, changed_at)
                         VALUES ({user_id}, {item}, '{{}}', 10, {read}, {read})"
                    ))
                    .await;
            }
            shelf.books.push(work);
            shelf.items.push(item);
        }
        shelf
    }

    async fn sql(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(self.lib.app.db().pool())
            .await
            .unwrap_or_else(|e| panic!("{e}: {sql}"));
    }

    async fn get(&self, uri: &str) -> Value {
        let r = self.lib.get(uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
        r.json
    }

    /// The entries of a query: a book is its title, a series `[name matching/all]`.
    async fn entries(&self, query: &str) -> Vec<String> {
        let page = self.get(&format!("/api/v1/library?{query}")).await;
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(shown)
            .collect()
    }
}

fn shown(entry: &Value) -> String {
    let object = entry.as_object().unwrap();
    assert_eq!(object.len(), 1, "{entry}");
    if let Some(work) = object.get("work") {
        work["title"].as_str().unwrap().to_owned()
    } else {
        let series = &object["series"];
        format!(
            "[{} {}/{}]",
            series["name"].as_str().unwrap(),
            series["matching_count"],
            series["work_count"]
        )
    }
}

/// An entry as [`BOOKS`] say it should be: the books (indexes) it stands for, in reading order.
fn expected(sort: &str) -> Vec<(String, Vec<usize>)> {
    let (reverse, key) = match sort.strip_prefix('-') {
        Some(key) => (true, key),
        None => (false, sort),
    };
    let entries: Vec<(String, Vec<usize>)> = vec![
        ("[Middle 2/2]".into(), vec![0, 1]),
        ("Delta".into(), vec![2]),
        ("Alpha".into(), vec![3]),
        ("Middle".into(), vec![4]),
        ("Omega".into(), vec![5]),
        ("[Zeta 2/2]".into(), vec![6, 7]),
    ];
    let name = |e: &(String, Vec<usize>)| {
        if e.1.len() > 1 {
            BOOKS[e.1[0]].series.unwrap().to_lowercase()
        } else {
            BOOKS[e.1[0]].title.to_lowercase()
        }
    };
    let number = |e: &(String, Vec<usize>)| {
        let of = e.1.iter().map(|&i| BOOKS[i]);
        match key {
            "added" => of.map(|b| Some(b.added)).max().unwrap(),
            "published" => of.filter_map(|b| b.year).max(),
            "rating" => of.filter_map(|b| b.rating).max(),
            "last_read" => of.filter_map(|b| b.read).max(),
            _ => None,
        }
    };
    let mut sorted = entries;
    sorted.sort_by(|a, b| {
        // Ties: by name, then books before series (the ids do not come into it here).
        let tie = (name(a), a.1.len() > 1).cmp(&(name(b), b.1.len() > 1));
        let directed = |o: std::cmp::Ordering, descending: bool| {
            if descending != reverse {
                o.reverse()
            } else {
                o
            }
        };
        match key {
            "title" => directed(tie, false),
            "author" => {
                let author = |e: &(String, Vec<usize>)| BOOKS[e.1[0]].author;
                (author(a).is_none().cmp(&author(b).is_none()))
                    .then_with(|| directed(author(a).cmp(&author(b)), false))
                    .then(tie)
            }
            "series" => (a.1.len() == 1)
                .cmp(&(b.1.len() == 1))
                .then_with(|| {
                    if a.1.len() > 1 {
                        directed(name(a).cmp(&name(b)), false)
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then(tie),
            _ => (number(a).is_none().cmp(&number(b).is_none()))
                .then_with(|| directed(number(a).cmp(&number(b)), true))
                .then(tie),
        }
    });
    sorted
}

#[tokio::test]
async fn every_order_pages_without_gaps_and_the_ids_follow_it() {
    let s = Shelf::new(&BOOKS).await;
    for key in [
        "title",
        "author",
        "added",
        "published",
        "series",
        "rating",
        "last_read",
    ] {
        for sort in [key.to_owned(), format!("-{key}")] {
            let want = expected(&sort);
            let names: Vec<&str> = want.iter().map(|e| e.0.as_str()).collect();
            for limit in [1, 2, 4, 200] {
                let mut got = Vec::new();
                for offset in (0..want.len()).step_by(limit) {
                    let page = s
                        .get(&format!(
                            "/api/v1/library?sort={sort}&limit={limit}&offset={offset}"
                        ))
                        .await;
                    assert_eq!(page["total"], 6, "{sort}");
                    assert_eq!(page["work_total"], 8, "{sort}");
                    got.extend(page["items"].as_array().unwrap().iter().map(shown));
                }
                assert_eq!(got, names, "{sort}, by {limit}");
            }
            let ids: Vec<i64> = want
                .iter()
                .flat_map(|e| e.1.iter().map(|&i| s.books[i]))
                .collect();
            let got = s.get(&format!("/api/v1/library/ids?sort={sort}")).await;
            assert_eq!(got, json!({"total": 8, "ids": ids}), "{sort}");
        }
    }
    let past = s.get("/api/v1/library?offset=50").await;
    assert_eq!(
        (&past["total"], &past["work_total"], &past["items"]),
        (&json!(6), &json!(8), &json!([]))
    );
    for (uri, code) in [
        ("/api/v1/library?sort=nope", "invalid_sort"),
        ("/api/v1/library/ids?sort=nope", "invalid_sort"),
        ("/api/v1/library?limit=0", "invalid_request"),
        ("/api/v1/library?filter=nope", "invalid_filter"),
    ] {
        assert_eq!(s.lib.get(uri).await.error_code(), code, "{uri}");
    }
    assert_eq!(s.get("/api/v1/library?limit=1000").await["limit"], 200);
    let info = s.get("/api/v1/info").await;
    assert_eq!(info["features"]["library_entries"], true);
}

#[tokio::test]
async fn an_entry_stands_for_the_books_that_match() {
    let s = Shelf::new(&BOOKS).await;
    assert_eq!(
        s.entries("").await,
        [
            "Alpha",
            "Delta",
            "Middle",
            "[Middle 2/2]",
            "Omega",
            "[Zeta 2/2]"
        ]
    );
    // A filter that leaves one book of a series shows the book.
    s.sql(&format!(
        "UPDATE items SET kind = 'audio' WHERE id = {}",
        s.items[1]
    ))
    .await;
    assert_eq!(s.entries("kind=audio").await, ["Apple"]);
    assert_eq!(
        s.entries("kind=epub").await,
        ["Alpha", "Delta", "Middle", "Omega", "[Zeta 2/2]", "Zulu"]
    );
    // A search for one volume, and one that leaves both.
    assert_eq!(s.entries("q=lambda").await, ["Lambda"]);
    assert_eq!(s.entries("q=adams").await, ["Apple", "[Zeta 2/2]"]);
    // By the name of the series, and with a word of one volume.
    assert_eq!(s.entries("q=ZET").await, ["[Zeta 2/2]"]);
    assert_eq!(s.entries("q=zeta%20kappa").await, ["Kappa"]);
    assert_eq!(s.entries("q=solo").await, ["Delta"]);
    assert_eq!(s.entries("q=middle").await, ["Middle", "[Middle 2/2]"]);
    let page = s.get("/api/v1/library?q=zeta").await;
    assert_eq!(
        (&page["total"], &page["work_total"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(
        s.get("/api/v1/library/ids?q=zeta").await,
        json!({"total": 2, "ids": [s.books[6], s.books[7]]})
    );
    // The list of works does not search series names.
    assert_eq!(s.get("/api/v1/works?q=zeta").await["total"], 0);
    let none = s.get("/api/v1/library?q=nothing").await;
    assert_eq!(
        (&none["total"], &none["work_total"]),
        (&json!(0), &json!(0))
    );
}

#[tokio::test]
async fn a_series_entry_tells_what_the_list_of_series_tells() {
    let s = Shelf::new(&BOOKS).await;
    let user = s.user_id;
    let [zulu, apple] = [s.books[0], s.books[1]];
    s.sql(&format!(
        "INSERT INTO reads (user_id, work_id, status, finished_on, created_at, updated_at)
         VALUES ({user}, {zulu}, 'finished', '2024-01-01', 1, 1)"
    ))
    .await;
    s.sql(&format!(
        "INSERT INTO covers (work_id, path, source) VALUES ({apple}, 'c.jpg', 'file')"
    ))
    .await;
    let page = s.get("/api/v1/library?q=middle").await;
    let entry = &page["items"][1]["series"];
    let series = s.get("/api/v1/series?q=middle").await;
    assert_eq!(entry, &series["items"][0]);
    assert_eq!(entry["finished_count"], 1);
    assert_eq!(entry["cover_work_id"], apple);
    assert_eq!(entry["kinds"], json!(["epub"]));
    // One of its books as an audiobook too: both formats, also when only the other book matches.
    s.sql(&format!(
        "UPDATE items SET kind = 'audio' WHERE work_id = {zulu}"
    ))
    .await;
    let page = s.get("/api/v1/library?q=middle").await;
    assert_eq!(
        page["items"][1]["series"]["kinds"],
        json!(["audio", "epub"])
    );
    let series = s.get("/api/v1/series?q=middle&kind=epub").await;
    assert_eq!(series["items"][0]["matching_count"], 1);
    assert_eq!(series["items"][0]["kinds"], json!(["audio", "epub"]));
    // A book entry is the one of the list of works, rating and all.
    let works = s.get("/api/v1/works?q=omega").await;
    let library = s.get("/api/v1/library?q=omega").await;
    assert_eq!(library["items"][0]["work"], works["items"][0]);
}

#[tokio::test]
async fn hidden_books_do_not_count() {
    let s = Shelf::new(&BOOKS).await;
    let r = s
        .lib
        .app
        .send(
            Req::post("/api/v1/me/hidden")
                .bearer(&s.lib.user)
                .json(json!({"work_ids": [s.books[0], s.books[6], s.books[7]]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(
        s.entries("").await,
        ["Alpha", "Apple", "Delta", "Middle", "Omega"]
    );
    assert!(s.entries("q=zeta").await.is_empty());
    assert_eq!(s.get("/api/v1/library/ids").await["total"], 5);
    assert_eq!(
        s.entries("include_hidden=true").await,
        [
            "Alpha",
            "Delta",
            "Middle",
            "[Middle 2/2]",
            "Omega",
            "[Zeta 2/2]"
        ]
    );
}

#[tokio::test]
async fn a_series_entry_never_tells_of_a_book_the_viewer_may_not_see() {
    let mut books = BOOKS.to_vec();
    // A third book of Middle, first in reading order and newest, rated and read best.
    books.push(Book {
        title: "Secret",
        author: Some("Aaron"),
        series: Some("Middle"),
        volume: 0,
        added: 999,
        year: Some(2999),
        rating: Some(10),
        read: Some(999),
    });
    for how in ["age", "library"] {
        let s = Shelf::new(&books).await;
        let secret = s.books[8];
        let user = s.user_id;
        s.sql(&format!(
            "INSERT INTO covers (work_id, path, source) VALUES ({secret}, 'c.jpg', 'file')"
        ))
        .await;
        s.sql(&format!(
            "UPDATE items SET kind = 'comic' WHERE work_id = {secret}"
        ))
        .await;
        if how == "age" {
            s.sql(&format!(
                "UPDATE works SET age_rating = 'Mature 17+' WHERE id = {secret}"
            ))
            .await;
            s.sql(&format!(
                "UPDATE users SET max_age_rating = 'Teen', allow_unrated = 1 WHERE id = {user}"
            ))
            .await;
        } else {
            let other = tempfile::tempdir().unwrap();
            let other_id = db::libraries::create(
                s.lib.app.db(),
                "Other",
                other.path().to_str().unwrap(),
                None,
            )
            .await
            .unwrap()
            .id;
            // The only file of the book moves to the other library.
            s.sql(&format!("DELETE FROM items WHERE work_id = {secret}"))
                .await;
            db::items::insert(
                s.lib.app.db(),
                &db::items::NewItem {
                    library_id: other_id,
                    work_id: secret,
                    kind: ItemKind::Comic,
                    root_path: "secret.cbz".into(),
                    duration_s: None,
                    pages: None,
                    files: Vec::new(),
                },
            )
            .await
            .unwrap();
            s.sql(&format!(
                "UPDATE users SET library_access = 'some' WHERE id = {user}"
            ))
            .await;
            s.sql(&format!(
                "INSERT INTO user_libraries VALUES ({user}, {})",
                s.lib.library_id
            ))
            .await;
        }
        for sort in [
            "title",
            "author",
            "added",
            "published",
            "series",
            "rating",
            "last_read",
        ] {
            // As if the book were not there.
            let want: Vec<String> = expected(sort).into_iter().map(|e| e.0).collect();
            assert_eq!(
                s.entries(&format!("sort={sort}")).await,
                want,
                "{how} {sort}"
            );
            let ids = s.get(&format!("/api/v1/library/ids?sort={sort}")).await;
            assert_eq!(ids["total"], 8, "{how}");
            assert!(!ids["ids"].as_array().unwrap().contains(&json!(secret)));
        }
        let page = s.get("/api/v1/library?q=middle&include_hidden=true").await;
        assert_eq!(page["items"][1]["series"]["cover_work_id"], Value::Null);
        // Nor of its format.
        assert_eq!(
            page["items"][1]["series"]["kinds"],
            json!(["epub"]),
            "{how}"
        );
        assert!(s.entries("q=secret").await.is_empty(), "{how}");
    }
}

#[tokio::test]
async fn books_without_a_number_read_in_the_order_of_their_titles_as_on_the_series() {
    // As `GET /api/v1/series/{id}` compares titles: ASCII case only, so "Éclair" comes last.
    let books = [
        Book {
            title: "Éclair",
            author: Some("Adams"),
            series: Some("Odds"),
            ..NONE
        },
        Book {
            title: "zebra",
            author: Some("Young"),
            series: Some("Odds"),
            ..NONE
        },
        Book {
            title: "Mule",
            author: Some("Moore"),
            ..NONE
        },
    ];
    let s = Shelf::new(&books).await;
    s.sql("UPDATE works SET volume_number = NULL").await;
    let ids = s.get("/api/v1/library/ids").await;
    assert_eq!(ids["ids"], json!([s.books[2], s.books[1], s.books[0]]));
    // The series sorts by the author of its first book, "zebra".
    assert_eq!(s.entries("sort=author").await, ["Mule", "[Odds 2/2]"]);
}

#[tokio::test]
async fn the_ids_stop_at_the_cap() {
    let s = Shelf::new(&[]).await;
    s.sql("INSERT INTO series (id, name, name_key, sort_name) VALUES (1, 'Long', 'long', 'long')")
        .await;
    // 100 books before the series by title, then 10,000 in it.
    s.sql(
        "WITH RECURSIVE c (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM c WHERE i < 10100)
         INSERT INTO works (id, title, sort_title, series_id, volume_number)
         SELECT i, 'b' || i, CASE WHEN i <= 100 THEN 'a' ELSE 'm' END,
                CASE WHEN i > 100 THEN 1 END, CASE WHEN i > 100 THEN i END FROM c",
    )
    .await;
    let got = s.get("/api/v1/library/ids").await;
    assert_eq!(got["total"], 10_100);
    assert_eq!(got["ids"], json!((1..=10_000).collect::<Vec<i64>>()));
}
