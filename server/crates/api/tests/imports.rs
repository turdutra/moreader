//! Import of a reading history (ADR 0039, slice 6). Who sees what is in `access.rs`.

mod common;

use axum::body::{Body, Bytes};
use axum::http::{Method, Request, StatusCode};
use common::{Library, Req, Res};
use db::ItemKind;
use serde_json::{Value, json};
use tower::ServiceExt;

const HEADER: &str = "Book Id,Title,Author,Additional Authors,ISBN,ISBN13,My Rating,Binding,Date Read,Date Added,Bookshelves,Exclusive Shelf,My Review";

/// A Goodreads line: title, author, ISBN-13, stars, date read, shelves, shelf, review.
#[allow(clippy::too_many_arguments)]
fn line(
    title: &str,
    author: &str,
    isbn: &str,
    stars: u8,
    read: &str,
    shelves: &str,
    shelf: &str,
    review: &str,
) -> String {
    format!(
        "1,\"{title}\",{author},,,{isbn},{stars},Paperback,{read},2020/01/02,\"{shelves}\",{shelf},\"{review}\""
    )
}

fn file(lines: &[String]) -> String {
    format!("{HEADER}\n{}\n", lines.join("\n"))
}

async fn post(lib: &Library, token: &str, uri: &str, csv: &str) -> Res {
    lib.app
        .send(Req::post(uri).bearer(token).raw_body("text/csv", csv))
        .await
}

async fn preview(lib: &Library, csv: &str) -> Value {
    let r = post(lib, &lib.user, "/api/v1/me/imports/preview", csv).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    r.json
}

async fn import(lib: &Library, csv: &str, query: &str) -> Value {
    let uri = format!("/api/v1/me/imports{query}");
    let r = post(lib, &lib.user, &uri, csv).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    r.json
}

async fn journal(lib: &Library) -> Value {
    lib.get("/api/v1/me/journal?limit=500").await.json
}

/// A book of the library with an EPUB.
async fn book(lib: &Library, title: &str, author: &str, isbn: Option<&str>) -> i64 {
    let work = db::works::insert(
        lib.app.db(),
        &db::works::NewWork {
            title: title.into(),
            isbn: isbn.map(str::to_owned),
            authors: vec![db::works::NewContributor::new(
                author,
                db::ContributorRole::Author,
            )],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let path = format!("{work}.epub");
    lib.item(work, ItemKind::Epub, &path, &[(&path, 10)]).await;
    work
}

fn states(preview: &Value) -> Vec<(&str, &str)> {
    preview["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["title"].as_str().unwrap(), l["state"].as_str().unwrap()))
        .collect()
}

/// `(title, status, finished_on)` of the reads of a Journal, without the want list.
fn entries(journal: &Value) -> Vec<(String, String, String)> {
    let mut all: Vec<_> = ["items", "reading_now"]
        .iter()
        .flat_map(|k| journal[*k].as_array().unwrap())
        .map(|e| {
            let text = |v: &Value| v.as_str().unwrap_or("-").to_owned();
            (
                text(&e["work"]["title"]),
                text(&e["read"]["status"]),
                text(&e["read"]["finished_on"]),
            )
        })
        .collect();
    all.sort();
    all
}

fn entry(title: &str, status: &str, finished: &str) -> (String, String, String) {
    (title.into(), status.into(), finished.into())
}

#[tokio::test]
async fn preview_matches_by_isbn_then_title_and_stores_nothing() {
    let lib = Library::new().await;
    let by_isbn = book(&lib, "Another name", "Nobody", Some("0306406152")).await;
    let by_title = book(&lib, "The Left Hand of Darkness", "Ursula K. Le Guin", None).await;
    book(&lib, "Twins", "Ann Author", None).await;
    book(&lib, "Twins", "Ann Author", None).await;
    let csv = file(&[
        line(
            "Ten and thirteen (Saga, #1)",
            "Somebody",
            "9780306406157",
            4,
            "2024/03/01",
            "",
            "read",
            "",
        ),
        line(
            "Left Hand of Darkness (Hainish Cycle, #4)",
            "Ursula K.  Le Guin",
            "",
            0,
            "",
            "",
            "to-read",
            "",
        ),
        line(
            "Twins",
            "Ann Author",
            "",
            5,
            "2024/01/01",
            "fav",
            "read",
            "",
        ),
        line("Unknown to us", "Zed", "", 0, "", "", "wishlist", ""),
        line("", "Zed", "", 0, "", "", "read", ""),
    ]);
    let p = preview(&lib, &csv).await;
    assert_eq!(p["source"], "goodreads");
    assert_eq!(
        states(&p),
        [
            ("Ten and thirteen", "library"),
            ("Left Hand of Darkness", "library"),
            // Two books it could be: neither.
            ("Twins", "new"),
            ("Unknown to us", "nothing"),
            ("", "unreadable"),
        ]
    );
    assert_eq!(p["lines"][0]["work_id"], by_isbn);
    assert_eq!(p["lines"][0]["work_title"], "Another name");
    assert_eq!(p["lines"][1]["work_id"], by_title);
    assert_eq!(p["lines"][2]["work_id"], Value::Null);
    assert_eq!(p["lines"][4]["problem"], "no_title");
    assert_eq!(p["counts"]["reads"], 3);
    assert_eq!(p["counts"]["reviews"], 2);
    assert_eq!(p["counts"]["shelves_left_out"], 1);
    assert_eq!(journal(&lib).await["total"], 0);
    assert_eq!(lib.get("/api/v1/me/imports").await.json, json!([]));
}

#[tokio::test]
async fn an_import_adds_once_and_overwrites_nothing() {
    let lib = Library::new().await;
    let rated = book(&lib, "Rated", "Ann Author", None).await;
    let shelved = book(&lib, "Shelved", "Ann Author", None).await;
    let put =
        |path: String, body: Value| lib.app.send(Req::put(&path).bearer(&lib.user).json(body));
    put(
        format!("/api/v1/works/{rated}/review"),
        json!({"rating_half_stars": 3}),
    )
    .await;
    let r = lib
        .app
        .send(
            Req::post(&format!("/api/v1/works/{rated}/reads"))
                .bearer(&lib.user)
                .json(json!({"status": "finished", "finished_on": "2024-02-03"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);

    let csv = file(&[
        line(
            "Rated",
            "Ann Author",
            "",
            5,
            "2024/02/03",
            "",
            "read",
            "mine now",
        ),
        line(
            "Shelved",
            "Ann Author",
            "",
            5,
            "2023/07",
            "favourites",
            "read",
            "Good<br/>book",
        ),
        line("Gone one", "Bo Writer", "", 2, "", "favourites", "read", ""),
        line("Later", "Bo Writer", "", 0, "", "", "to-read", ""),
    ]);
    let first = import(&lib, &csv, "").await;
    assert_eq!(first["counts"]["already_there"], 1);
    assert_eq!(first["counts"]["library"], 1);
    assert_eq!(first["counts"]["new"], 2);
    assert_eq!(first["counts"]["shelves_left_out"], 1);
    let journal_after = journal(&lib).await;
    assert_eq!(
        entries(&journal_after),
        [
            entry("Gone one", "finished", "-"),
            entry("Rated", "finished", "2024-02-03"),
            entry("Shelved", "finished", "2023-07-01"),
        ]
    );
    let review = lib.get(&format!("/api/v1/works/{rated}/review")).await.json;
    assert_eq!(review["rating_half_stars"], 3, "{review}");
    let review = lib
        .get(&format!("/api/v1/works/{shelved}/review"))
        .await
        .json;
    assert_eq!(review["body"], "Good\nbook", "{review}");
    let shelves = lib.get("/api/v1/collections?shared=false").await.json;
    assert_eq!(shelves.as_array().unwrap().len(), 1, "{shelves}");
    assert_eq!(shelves[0]["name"], "favourites");
    assert_eq!(shelves[0]["work_count"], 1);
    // The want-to-read book is on the want list.
    let want = lib.get("/api/v1/me/reads?status=want").await.json;
    assert_eq!(want["total"], 1, "{want}");
    assert_eq!(want["items"][0]["work"]["title"], "Later");
    assert_eq!(want["items"][0]["work"]["gone"], true);
    // A read without a date is in no year.
    let year = lib.get("/api/v1/me/journal/summary?year=2020").await.json;
    assert_eq!(year["books_finished"], 0, "{year}");

    let again = import(&lib, &csv, "").await;
    assert_eq!(again["id"], Value::Null);
    assert_eq!(again["counts"]["already_there"], 4, "{again}");
    assert_eq!(journal(&lib).await["total"], journal_after["total"]);
    assert_eq!(
        lib.get("/api/v1/me/imports")
            .await
            .json
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn options_leave_out_reviews_shelves_and_the_want_list() {
    let lib = Library::new().await;
    book(&lib, "Held", "Ann Author", None).await;
    let csv = file(&[
        line(
            "Held",
            "Ann Author",
            "",
            5,
            "2024/02/03",
            "favourites",
            "read",
            "text",
        ),
        line("Later", "Bo Writer", "", 0, "", "", "to-read", ""),
    ]);
    let r = import(&lib, &csv, "?reviews=false&shelves=false&to_read=false").await;
    assert_eq!(r["counts"]["reads"], 1);
    assert_eq!(r["counts"]["reviews"], 0);
    assert_eq!(r["counts"]["shelved"], 0);
    assert_eq!(r["counts"]["nothing"], 1);
    assert_eq!(
        lib.get("/api/v1/collections?shared=false").await.json,
        json!([])
    );
}

#[tokio::test]
async fn undo_takes_back_what_was_not_changed_since() {
    let lib = Library::new().await;
    let kept = book(&lib, "Kept", "Ann Author", None).await;
    book(&lib, "Dropped", "Ann Author", None).await;
    let csv = file(&[
        line(
            "Kept",
            "Ann Author",
            "",
            5,
            "2024/02/03",
            "favourites",
            "read",
            "",
        ),
        line(
            "Dropped",
            "Ann Author",
            "",
            4,
            "2024/02/04",
            "favourites",
            "read",
            "",
        ),
        line(
            "Elsewhere",
            "Bo Writer",
            "",
            2,
            "2024/02/05",
            "",
            "read",
            "",
        ),
    ]);
    let id = import(&lib, &csv, "").await["id"].as_i64().unwrap();
    let reads = lib.get(&format!("/api/v1/works/{kept}/reads")).await.json;
    let read = reads[0]["id"].as_i64().unwrap();
    let r = lib
        .app
        .send(
            Req::patch(&format!("/api/v1/reads/{read}"))
                .bearer(&lib.user)
                .json(json!({"finished_on": "2024-03-03"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let listed = lib.get("/api/v1/me/imports").await.json;
    assert!(listed[0]["undo_until"].is_i64(), "{listed}");

    // Older than 30 days: no.
    let user = db::users::find_by_username(lib.app.db(), "reader")
        .await
        .unwrap()
        .unwrap();
    let later = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
        + db::imports::UNDO_SECS
        + 60;
    assert_eq!(
        db::imports::undo(lib.app.db(), user.id, id, later)
            .await
            .unwrap(),
        db::imports::Undone::TooLate
    );

    let uri = format!("/api/v1/me/imports/{id}");
    let other = lib.app.send(Req::delete(&uri).bearer(&lib.admin)).await;
    assert_eq!(other.status, StatusCode::NOT_FOUND, "another user's import");
    let r = lib.app.send(Req::delete(&uri).bearer(&lib.user)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json, json!({"reads": 2, "reviews": 3, "shelved": 2}));
    assert_eq!(
        entries(&journal(&lib).await),
        [entry("Kept", "finished", "2024-03-03")]
    );
    assert_eq!(
        lib.get("/api/v1/collections?shared=false").await.json,
        json!([])
    );
    let r = lib.app.send(Req::delete(&uri).bearer(&lib.user)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // The same file again brings it back, into the same book that is not in the library.
    let again = import(&lib, &csv, "").await;
    assert_eq!(again["counts"]["new"], 1);
    // The changed read stays; the file's date is another one again.
    assert_eq!(again["counts"]["reads"], 3, "{again}");
    let works: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM works WHERE title = 'Elsewhere'")
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap();
    assert_eq!(works, 1);
}

#[tokio::test]
async fn a_book_that_arrives_takes_over_and_no_file_joins_the_imported_one() {
    let lib = Library::new().await;
    let csv = file(&[line(
        "Dune (Dune, #1)",
        "Frank Herbert",
        "9780441013593",
        5,
        "2024/02/03",
        "",
        "read",
        "spice",
    )]);
    import(&lib, &csv, "").await;
    let db = lib.app.db();
    let imported: i64 = sqlx::query_scalar("SELECT id FROM works WHERE imported_by IS NOT NULL")
        .fetch_one(db.pool())
        .await
        .unwrap();
    // A scan with this ISBN or title does not attach its file to the imported book.
    assert_eq!(
        db::link::find_by_identifiers(db, Some("9780441013593"), None, &[])
            .await
            .unwrap(),
        None
    );
    let since = lib.get("/api/v1/me/changes?since=0").await.json["server_time"].clone();
    let real = book(&lib, "Dune", "Frank Herbert", None).await;
    assert_eq!(
        db::imports::join_arrived(db, 4_000_000_000).await.unwrap(),
        1
    );

    let journal = journal(&lib).await;
    assert_eq!(journal["items"][0]["work"]["id"], real, "{journal}");
    assert_eq!(journal["items"][0]["review"]["body"], "spice");
    assert_eq!(journal["total"], 1);
    // A phone hears of both: the read moved and the old review is gone.
    let changes = lib
        .get(&format!("/api/v1/me/changes?since={since}"))
        .await
        .json;
    assert_eq!(changes["reads"][0]["work_id"], real, "{changes}");
    let reviews = changes["reviews"].as_array().unwrap();
    let deleted = |work: i64| {
        reviews
            .iter()
            .find(|r| r["work_id"] == work)
            .map(|r| r["deleted"] == true)
    };
    assert_eq!(deleted(imported), Some(true), "{changes}");
    assert_eq!(deleted(real), Some(false), "{changes}");
    assert_eq!(
        db::imports::join_arrived(db, 4_000_000_001).await.unwrap(),
        0
    );
    // The same file now matches the book of the library and adds nothing.
    let again = import(&lib, &csv, "").await;
    assert_eq!(again["counts"]["already_there"], 1, "{again}");
}

#[tokio::test]
async fn files_that_cannot_be_imported_are_refused() {
    let lib = Library::new().await;
    let uri = "/api/v1/me/imports/preview";
    let r = post(&lib, &lib.user, uri, "a,b\n1,2\n").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "unknown_format")
    );
    let many = file(&vec!["1,T,A".to_owned(); domain::import::MAX_LINES + 1]);
    let r = post(&lib, &lib.user, uri, &many).await;
    assert_eq!(r.error_code(), "too_many_lines", "{:?}", r.json);
    let big = "x".repeat(domain::import::MAX_BYTES + 1);
    let r = post(&lib, &lib.user, uri, &big).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::PAYLOAD_TOO_LARGE, "import_too_large")
    );
    // A page of another site cannot import with the session cookie.
    let r = lib
        .app
        .send(
            Req::post("/api/v1/me/imports")
                .cookie(&lib.user)
                .raw_body("text/csv", HEADER),
        )
        .await;
    assert_eq!(r.error_code(), "csrf", "{:?}", r.json);
}

#[tokio::test]
async fn one_import_at_a_time_and_not_too_often() {
    let lib = Library::new().await;
    // A file that never ends holds its user's turn.
    let endless =
        Body::from_stream(futures_util::stream::pending::<Result<Bytes, std::io::Error>>());
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/me/imports")
        .header("authorization", format!("Bearer {}", lib.user))
        .body(endless)
        .unwrap();
    let running = tokio::spawn(lib.app.router.clone().oneshot(request));
    let uri = "/api/v1/me/imports/preview";
    // Let it begin: it must take the turn before the next request asks for it.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!running.is_finished());
    let busy = post(&lib, &lib.user, uri, HEADER).await;
    assert_eq!(busy.error_code(), "import_running", "{:?}", busy.json);
    let other = post(&lib, &lib.admin, uri, HEADER).await;
    assert_eq!(other.status, StatusCode::OK, "{:?}", other.json);
    running.abort();
    let _ = running.await;

    let mut last = post(&lib, &lib.user, uri, HEADER).await;
    assert_eq!(last.status, StatusCode::OK, "the turn is given back");
    for _ in 0..40 {
        last = post(&lib, &lib.user, uri, HEADER).await;
    }
    assert_eq!(last.error_code(), "rate_limited", "{:?}", last.json);
}

/// An admin merges duplicates: what the import put on a shelf is then on the shelf under the book that
/// stays, and still goes with the import. What its user had there before stays.
#[tokio::test]
async fn undo_reaches_shelves_after_books_were_merged() {
    let lib = Library::new().await;
    let mut lines = Vec::new();
    for title in ["Gone", "Twice"] {
        book(&lib, title, "Ann Author", None).await;
        lines.push(line(title, "Ann Author", "", 0, "", "sea", "to-read", ""));
    }
    let id = import(&lib, &file(&lines), "").await["id"]
        .as_i64()
        .unwrap();
    let stays = book(&lib, "Gone (another copy)", "Ann Author", None).await;
    let work = async |title: &str| -> i64 {
        sqlx::query_scalar("SELECT id FROM works WHERE title = ?")
            .bind(title)
            .fetch_one(lib.app.db().pool())
            .await
            .unwrap()
    };
    // Put on the same shelf by hand.
    let by_hand = book(&lib, "By hand", "Ann Author", None).await;
    let shelf: i64 = sqlx::query_scalar("SELECT id FROM collections WHERE name = 'sea'")
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO collection_works (collection_id, work_id, position) VALUES (?, ?, 9)")
        .bind(shelf)
        .bind(by_hand)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let later = 4_000_000_000;
    for (into, from) in [(stays, work("Gone").await), (by_hand, work("Twice").await)] {
        db::edit::merge_works(lib.app.db(), into, &[from], later)
            .await
            .unwrap();
    }
    let r = lib
        .app
        .send(Req::delete(&format!("/api/v1/me/imports/{id}")).bearer(&lib.user))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["shelved"], 1);
    let left: Vec<i64> = sqlx::query_scalar(
        "SELECT work_id FROM collection_works WHERE collection_id = ? AND deleted_at IS NULL",
    )
    .bind(shelf)
    .fetch_all(lib.app.db().pool())
    .await
    .unwrap();
    assert_eq!(left, [by_hand]);
}
