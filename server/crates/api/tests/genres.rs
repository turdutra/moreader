//! ADR 0026 and the 2026-12-22 amendment of ADR 0023 over HTTP: genres and facets, the default
//! filter, statistics per genre, editing, and clippings in the Journal.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;
use serde_json::{Value, json};

async fn book(lib: &Library, title: &str, genres: &[&str], language: &str) -> (i64, i64) {
    let id = db::works::insert(
        lib.app.db(),
        &db::works::NewWork {
            title: title.into(),
            language: Some(language.into()),
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            authors: vec![db::works::NewContributor::new(
                "Madeline Miller",
                db::ContributorRole::Author,
            )],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let name = format!("{title}.epub");
    let (item, _) = lib
        .item(id, ItemKind::Epub, &name, &[(name.as_str(), 1)])
        .await;
    (id, item)
}

async fn get(lib: &Library, uri: &str) -> Value {
    let r = lib.app.send(Req::get(uri).bearer(&lib.user)).await;
    assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
    r.json
}

async fn send(lib: &Library, req: Req, token: &str) -> (StatusCode, Value) {
    let r = lib.app.send(req.bearer(token)).await;
    (r.status, r.json)
}

fn quote(text: &str) -> Value {
    json!({"kind": "quote", "locator": {"href": "c.xhtml", "type": "application/xhtml+xml",
        "locations": {"totalProgression": 0.5}, "text": {"highlight": text}}})
}

async fn clip(lib: &Library, item: i64, body: Value) -> String {
    let (status, json) = send(
        lib,
        Req::post(&format!("/api/v1/items/{item}/clippings")).json(body),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{json:?}");
    json["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn genres_and_facets_count_what_the_filter_leaves() {
    let lib = Library::new().await;
    book(&lib, "Circe", &["Fantasy", "Mythology"], "en").await;
    book(&lib, "Dune", &["Science fiction"], "pt").await;
    let genres = get(&lib, "/api/v1/genres").await;
    assert_eq!(
        genres["items"],
        json!([
            {"slug": "fantasy", "count": 1},
            {"slug": "mythology", "count": 1},
            {"slug": "science-fiction", "count": 1}
        ])
    );
    let filter = "%7B%22language%22%3A%5B%22en%22%5D%7D";
    let facets = get(&lib, &format!("/api/v1/facets?filter={filter}")).await;
    assert_eq!(facets["languages"], json!([{"code": "en", "count": 1}]));
    assert_eq!(facets["formats"], json!([{"kind": "epub", "count": 1}]));
    assert_eq!(facets["genres"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn the_default_filter_is_checked_and_what_no_longer_applies_is_left_out() {
    let lib = Library::new().await;
    let uri = "/api/v1/me/settings";
    let filter = json!({
        "formats": ["epub", "epub"], "genres": ["fantasy", "gone-genre"],
        "statuses": ["unread", "want"], "libraries": [999], "languages": ["en"],
        "show_hidden": true, "needs_review": true
    });
    let (status, saved) = send(
        &lib,
        Req::patch(uri).json(json!({"library_filter": filter})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved:?}");
    // The unknown genre and the library that is not there are left out.
    let want = json!({
        "formats": ["epub"], "genres": ["fantasy"], "statuses": ["unread", "want"],
        "libraries": [], "languages": ["en"], "show_hidden": true, "needs_review": true,
        "shelves": [], "tags": []
    });
    assert_eq!(saved["library_filter"], want);
    assert_eq!(get(&lib, uri).await["library_filter"], want);
    assert_eq!(
        get(&lib, "/api/v1/me/changes").await["settings"]["library_filter"],
        want
    );

    for (bad, code) in [
        (
            json!({"genres": vec!["x".repeat(41)]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"libraries": (0..101).collect::<Vec<_>>()}),
            StatusCode::BAD_REQUEST,
        ),
        (json!({"languages": ["en us"]}), StatusCode::BAD_REQUEST),
        (
            json!({"formats": ["vinyl"]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, json) = send(
            &lib,
            Req::patch(uri).json(json!({"library_filter": bad})),
            &lib.user,
        )
        .await;
        assert_eq!(status, code, "{json:?}");
    }
    let (_, cleared) = send(
        &lib,
        Req::patch(uri).json(json!({"library_filter": null})),
        &lib.user,
    )
    .await;
    assert!(cleared["library_filter"].is_null());
}

#[tokio::test]
async fn an_admin_edit_locks_the_genres_and_statistics_count_them() {
    let lib = Library::new().await;
    let (work, _) = book(&lib, "Circe", &["Fantasy"], "en").await;
    let uri = format!("/api/v1/works/{work}");
    let (status, edited) = send(
        &lib,
        Req::patch(&uri).json(json!({"genres": ["mythology", "mythology"], "tags": ["Gods"]})),
        &lib.admin,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited:?}");
    assert_eq!(edited["genres"], json!(["mythology"]));
    assert_eq!(edited["locked_fields"], json!(["genres", "tags"]));
    let (status, _) = send(
        &lib,
        Req::patch(&uri).json(json!({"genres": ["Mythology"]})),
        &lib.admin,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, read) = send(
        &lib,
        Req::post(&format!("{uri}/reads"))
            .json(json!({"status": "finished", "finished_on": "2025-03-01"})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{read:?}");
    let stats = get(&lib, "/api/v1/me/stats?year=2025").await;
    let want = json!([{"slug": "mythology", "books": 1}]);
    assert_eq!(stats["selected"]["genres"], want);
    assert_eq!(stats["all_time"]["genres"], want);

    let (_, unlocked) = send(
        &lib,
        Req::patch(&uri).json(json!({"unlock": ["genres"]})),
        &lib.admin,
    )
    .await;
    assert_eq!(unlocked["genres"], json!(["fantasy"]));
}

#[tokio::test]
async fn books_with_clippings_and_no_read_are_in_the_timeline() {
    let lib = Library::new().await;
    let (clipped, item) = book(&lib, "Circe", &["Fantasy"], "en").await;
    let (read, _) = book(&lib, "Dune", &[], "en").await;
    let (status, json) = send(
        &lib,
        Req::post(&format!("/api/v1/works/{read}/reads"))
            .json(json!({"status": "finished", "finished_on": "2020-01-01"})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{json:?}");
    let long = format!(
        "{} then the Nymph spoke {}",
        "one ".repeat(80),
        "two ".repeat(80)
    );
    let first = clip(&lib, item, quote(&long)).await;
    for n in 0..3 {
        clip(&lib, item, quote(&format!("quote {n}"))).await;
    }
    sqlx::query("UPDATE clippings SET created_at = 1000 WHERE id = ?")
        .bind(&first)
        .execute(lib.app.db().pool())
        .await
        .unwrap();

    // Older clients see what they saw before.
    let old = get(&lib, "/api/v1/me/journal").await;
    assert_eq!(
        (
            old["total"].as_i64(),
            old["clipped"].as_array().unwrap().len()
        ),
        (Some(1), 0)
    );

    let page = get(&lib, "/api/v1/me/journal?include_clipped=true").await;
    assert_eq!(page["total"], 2);
    let card = &page["clipped"][0];
    assert_eq!(card["work"]["id"], clipped);
    assert_eq!(card["work"]["genres"], json!(["fantasy"]));
    assert_eq!(card["work"]["language"], "en");
    assert_eq!(card["clippings"], 4);
    assert_eq!(card["clipping_previews"].as_array().unwrap().len(), 3);
    assert!(card["matched_clipping"].is_null());
    assert_eq!(card["position"], 0);
    assert_eq!(page["items"][0]["position"], 1);
    assert!(card["date"].as_str().unwrap() > "2020-01-01");

    // Pages count both lists.
    let second = get(
        &lib,
        "/api/v1/me/journal?include_clipped=true&limit=1&offset=1",
    )
    .await;
    assert_eq!(second["clipped"], json!([]));
    assert_eq!(second["items"][0]["position"], 1);

    let found = get(&lib, "/api/v1/me/journal?include_clipped=true&q=nymph").await;
    let matched = &found["clipped"][0]["matched_clipping"];
    assert_eq!(matched["id"], first.as_str());
    let text = matched["text"].as_str().unwrap();
    assert!(
        text.starts_with('…') && text.contains("Nymph") && text.ends_with('…'),
        "{text}"
    );
    assert_eq!(found["items"], json!([]));
    for none in ["status=finished", "has_review=true", "year=1999"] {
        let page = get(
            &lib,
            &format!("/api/v1/me/journal?include_clipped=true&{none}"),
        )
        .await;
        assert_eq!(page["clipped"], json!([]), "{none}");
    }

    // The book's clippings, newest first or in the order of the book, at one of them.
    let base = format!("/api/v1/works/{clipped}/clippings");
    let newest = get(&lib, &format!("{base}?sort=newest&kind=quote")).await;
    assert_eq!(newest["items"][3]["id"], first.as_str());
    let in_book = get(&lib, &format!("{base}?sort=book")).await;
    assert_eq!(in_book["items"][0]["id"], first.as_str());
    let at = get(&lib, &format!("{base}?limit=2&clipping={first}")).await;
    assert_eq!(at["offset"], 2);
    assert_eq!(at["items"][1]["id"], first.as_str());

    // With a read, the book is on the read's card.
    let (status, json) = send(
        &lib,
        Req::post(&format!("/api/v1/works/{clipped}/reads"))
            .json(json!({"status": "finished", "finished_on": "2019-01-01"})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{json:?}");
    let page = get(&lib, "/api/v1/me/journal?include_clipped=true").await;
    assert_eq!(page["clipped"], json!([]));
    assert_eq!(page["items"][1]["clippings"], 4);
    assert_eq!(
        page["items"][1]["clipping_previews"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // Another user sees none of it.
    let other = {
        lib.app.create_user(&lib.admin, "other", "user").await;
        lib.app.token("other", "phone").await
    };
    let (_, page) = send(
        &lib,
        Req::get("/api/v1/me/journal?include_clipped=true"),
        &other,
    )
    .await;
    assert_eq!(page["total"], 0);
}

#[tokio::test]
async fn every_sort_reverses_keeps_blanks_last_and_pages_without_overlap() {
    let lib = Library::new().await;
    // Titles with accents and ties; two without a year and one without an author.
    let mut ids = Vec::new();
    for (title, author, year) in [
        ("Zeta", Some("Álvaro"), Some(1990)),
        ("Ágape", Some("zoe"), None),
        ("agape", Some("Bruno"), Some(2000)),
        ("Beta", None, Some(1990)),
        ("Gamma", Some("Bruno"), None),
    ] {
        let id = db::works::insert(
            lib.app.db(),
            &db::works::NewWork {
                title: title.into(),
                authors: author
                    .map(|a| db::works::NewContributor::new(a, db::ContributorRole::Author))
                    .into_iter()
                    .collect(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE works SET published_year = ?, created_at = 100 WHERE id = ?")
            .bind(year)
            .bind(id)
            .execute(lib.app.db().pool())
            .await
            .unwrap();
        let name = format!("{id}.epub");
        lib.item(id, ItemKind::Epub, &name, &[(name.as_str(), 1)])
            .await;
        ids.push(id);
    }
    let titles = async |sort: &str| {
        // One at a time: ties must not make pages overlap.
        let mut out = Vec::new();
        for offset in 0..5 {
            let page = get(
                &lib,
                &format!("/api/v1/works?sort={sort}&limit=1&offset={offset}"),
            )
            .await;
            out.push(page["items"][0]["title"].as_str().unwrap().to_owned());
        }
        out
    };
    assert_eq!(
        titles("title").await,
        ["Ágape", "agape", "Beta", "Gamma", "Zeta"]
    );
    assert_eq!(
        titles("-title").await,
        ["Zeta", "Gamma", "Beta", "agape", "Ágape"]
    );
    assert_eq!(
        titles("author").await,
        ["Zeta", "agape", "Gamma", "Ágape", "Beta"]
    );
    assert_eq!(
        titles("-author").await,
        ["Ágape", "agape", "Gamma", "Zeta", "Beta"]
    );
    assert_eq!(
        titles("published").await,
        ["agape", "Beta", "Zeta", "Ágape", "Gamma"]
    );
    assert_eq!(
        titles("-published").await,
        ["Beta", "Zeta", "agape", "Ágape", "Gamma"]
    );
    assert_eq!(
        titles("added").await,
        ["Ágape", "agape", "Beta", "Gamma", "Zeta"]
    );

    // What is yours: rating and last read, the same list for another user without any.
    let (status, _) = send(
        &lib,
        Req::put(&format!("/api/v1/works/{}/review", ids[0]))
            .json(json!({"rating_half_stars": 8, "body": ""})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let user: i64 = sqlx::query_scalar("SELECT user_id FROM reviews")
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at, changed_at)
         SELECT ?, id, '{}', 10, 500, 500 FROM items WHERE work_id = ?",
    )
    .bind(user)
    .bind(ids[4])
    .execute(lib.app.db().pool())
    .await
    .unwrap();
    assert_eq!(titles("rating").await[0], "Zeta");
    assert_eq!(titles("-rating").await[0], "Zeta");
    assert_eq!(titles("last_read").await[0], "Gamma");
    assert_eq!(titles("-last_read").await[0], "Gamma");
    let first = get(&lib, "/api/v1/works?sort=last_read").await;
    assert_eq!(first["items"][0]["last_read_at"], 500);
    assert_eq!(first["items"][0]["added_at"], 100);
    let other = {
        lib.app.create_user(&lib.admin, "other", "user").await;
        lib.app.token("other", "phone").await
    };
    let (_, theirs) = send(&lib, Req::get("/api/v1/works?sort=last_read"), &other).await;
    assert!(theirs["items"][0]["last_read_at"].is_null());
    assert_eq!(theirs["items"][0]["title"], "Ágape");

    let (status, _) = send(&lib, Req::get("/api/v1/works?sort=size"), &lib.user).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn series_sort_by_name_newest_book_and_last_read_and_the_default_sort_is_kept() {
    let lib = Library::new().await;
    for (series, created) in [("Ébano", 300), ("Dune", 100), ("Fundação", 200)] {
        let sid = db::works::series_get_or_create(lib.app.db(), series)
            .await
            .unwrap();
        let (id, _) = book(&lib, series, &[], "en").await;
        sqlx::query("UPDATE works SET series_id = ?, created_at = ? WHERE id = ?")
            .bind(sid)
            .bind(created)
            .bind(id)
            .execute(lib.app.db().pool())
            .await
            .unwrap();
    }
    let names = async |query: &str| {
        get(&lib, &format!("/api/v1/series{query}")).await["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("").await, ["Dune", "Ébano", "Fundação"]);
    assert_eq!(names("?sort=-name").await, ["Fundação", "Ébano", "Dune"]);
    assert_eq!(names("?sort=added").await, ["Ébano", "Fundação", "Dune"]);
    assert_eq!(
        names("?sort=last_read").await,
        ["Dune", "Ébano", "Fundação"]
    );

    let uri = "/api/v1/me/settings";
    let (status, saved) = send(
        &lib,
        Req::patch(uri).json(json!({"library_sort": "-added"})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved:?}");
    assert_eq!(
        get(&lib, "/api/v1/me/changes").await["settings"]["library_sort"],
        "-added"
    );
    let (status, _) = send(
        &lib,
        Req::patch(uri).json(json!({"library_sort": "size"})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, cleared) = send(
        &lib,
        Req::patch(uri).json(json!({"library_sort": null})),
        &lib.user,
    )
    .await;
    assert!(cleared["library_sort"].is_null());
}

/// Authors are filed by surname, or as their file says; the client is told how.
#[tokio::test]
async fn the_author_sort_goes_by_surname_or_the_files_own_name() {
    let lib = Library::new().await;
    let add = async |title: &str, author: &str, file_as: Option<&str>| {
        let id = db::works::insert(
            lib.app.db(),
            &db::works::NewWork {
                title: title.into(),
                authors: vec![db::works::NewContributor {
                    sort_name: file_as.map(str::to_owned),
                    ..db::works::NewContributor::new(author, db::ContributorRole::Author)
                }],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let name = format!("{id}.epub");
        lib.item(id, ItemKind::Epub, &name, &[(name.as_str(), 1)])
            .await;
        id
    };
    let circe = add("Circe", "Madeline Miller", None).await;
    add("Dom Casmurro", "Machado de Assis", None).await;
    add("Cem anos", "Gabriel García Márquez", None).await;
    let listed = async || {
        get(&lib, "/api/v1/works?sort=author").await["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["author_sort"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed().await,
        [
            "Assis, Machado de",
            "Márquez, Gabriel García",
            "Miller, Madeline"
        ]
    );
    // A later file says how this one is filed, and the order follows.
    add(
        "Cem anos, outra vez",
        "Gabriel García Márquez",
        Some("García Márquez, Gabriel"),
    )
    .await;
    assert_eq!(listed().await[1], "García Márquez, Gabriel");
    // An edit of the authors moves the book.
    db::edit::apply(
        lib.app.db(),
        circe,
        &db::edit::WorkPatch {
            authors: Some(vec!["Jane Austen".into()]),
            ..Default::default()
        },
        &[],
        &[],
        1,
    )
    .await
    .unwrap();
    assert_eq!(listed().await[0], "Assis, Machado de");
    assert_eq!(listed().await[1], "Austen, Jane");
}

/// Every sort, both ways, over pages of two: ties go by title, books without the value come
/// last, and no book is seen twice or missed.
#[tokio::test]
async fn every_sort_pages_without_overlap_in_both_directions() {
    let lib = Library::new().await;
    let saga = db::works::series_get_or_create(lib.app.db(), "Saga")
        .await
        .unwrap();
    // (title, series position, year, added, stars, last read)
    let books = [
        ("A", Some(2.0), Some(2000), 100, Some(8), Some(50)),
        ("B", Some(1.0), Some(2000), 100, Some(8), Some(50)),
        ("C", None, None, 100, None, None),
        ("D", None, Some(1990), 200, Some(4), Some(90)),
        ("E", None, None, 200, None, None),
    ];
    let mut ids = Vec::new();
    for (title, index, year, added, _, _) in books {
        let (id, _) = book(&lib, title, &[], "en").await;
        sqlx::query(
            "UPDATE works SET series_id = ?, series_index = ?, published_year = ?,
                 created_at = ? WHERE id = ?",
        )
        .bind(index.map(|_| saga))
        .bind(index)
        .bind(year)
        .bind(added)
        .bind(id)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
        ids.push(id);
    }
    let user: i64 = sqlx::query_scalar("SELECT id FROM users WHERE role = 'user'")
        .fetch_one(lib.app.db().pool())
        .await
        .unwrap();
    for (id, (.., stars, read)) in ids.iter().zip(books) {
        if let Some(stars) = stars {
            let (status, _) = send(
                &lib,
                Req::put(&format!("/api/v1/works/{id}/review"))
                    .json(json!({"rating_half_stars": stars, "body": ""})),
                &lib.user,
            )
            .await;
            assert_eq!(status, StatusCode::OK);
        }
        if let Some(read) = read {
            sqlx::query(
                "INSERT INTO progress (user_id, item_id, locator_json, percent, updated_at,
                     changed_at)
                 SELECT ?, id, '{}', 10, ?, ? FROM items WHERE work_id = ?",
            )
            .bind(user)
            .bind(read)
            .bind(read)
            .bind(id)
            .execute(lib.app.db().pool())
            .await
            .unwrap();
        }
    }
    for (sort, want) in [
        ("title", "ABCDE"),
        ("-title", "EDCBA"),
        ("author", "ABCDE"),
        ("-author", "ABCDE"),
        ("added", "DEABC"),
        ("-added", "ABCDE"),
        ("published", "ABDCE"),
        ("-published", "DABCE"),
        ("series", "BACDE"),
        ("-series", "ABCDE"),
        ("rating", "ABDCE"),
        ("-rating", "DABCE"),
        ("last_read", "DABCE"),
        ("-last_read", "ABDCE"),
    ] {
        let mut got = String::new();
        for offset in [0, 2, 4] {
            let page = get(
                &lib,
                &format!("/api/v1/works?sort={sort}&limit=2&offset={offset}"),
            )
            .await;
            for work in page["items"].as_array().unwrap() {
                got.push_str(work["title"].as_str().unwrap());
            }
        }
        assert_eq!(got, want, "{sort}");
    }
}
