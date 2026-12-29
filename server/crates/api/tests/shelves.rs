//! ADR 0036 over HTTP: correcting genres and tags, lists in `tag` and `in_collection`, the tags and
//! shelves of the facets and of the default filter, and `sort=shelf`.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use db::ItemKind;
use serde_json::{Value, json};

fn encoded(filter: &Value) -> String {
    filter
        .to_string()
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn send(lib: &Library, req: Req, token: &str) -> (StatusCode, Value) {
    let r = lib.app.send(req.bearer(token)).await;
    (r.status, r.json)
}

async fn get(lib: &Library, uri: &str) -> Value {
    let (status, json) = send(lib, Req::get(uri), &lib.user).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {json:?}");
    json
}

/// A book with an EPUB and these tags.
async fn book(lib: &Library, title: &str, tags: &[&str]) -> i64 {
    let id = lib.work(title, "Ann Author").await;
    let name = format!("{title}.epub");
    lib.item(id, ItemKind::Epub, &name, &[(name.as_str(), 1)])
        .await;
    if !tags.is_empty() {
        let (status, json) = send(
            lib,
            Req::patch(&format!("/api/v1/works/{id}")).json(json!({"tags": tags})),
            &lib.admin,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{json:?}");
    }
    id
}

async fn folder(lib: &Library, token: &str, body: Value) -> i64 {
    let (status, json) = send(lib, Req::post("/api/v1/collections").json(body), token).await;
    assert_eq!(status, StatusCode::CREATED, "{json:?}");
    json["id"].as_i64().unwrap()
}

async fn put_in(lib: &Library, token: &str, folder: i64, works: &[i64]) {
    let (status, json) = send(
        lib,
        Req::post(&format!("/api/v1/collections/{folder}/works")).json(json!({"work_ids": works})),
        token,
    )
    .await;
    assert!(status.is_success(), "{status} {json:?}");
}

/// The titles of the books of a list, in its order (`None` for a series entry).
fn titles(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            // A work of a list, or an entry of the Library.
            let title = i.get("title").unwrap_or(&i["work"]["title"]);
            title.as_str().unwrap_or("(series)")
        })
        .collect()
}

async fn user_id(lib: &Library, name: &str) -> i64 {
    db::users::find_by_username(lib.app.db(), name)
        .await
        .unwrap()
        .unwrap()
        .id
}

async fn patch_user(lib: &Library, name: &str, body: Value) {
    let id = user_id(lib, name).await;
    let (status, json) = send(
        lib,
        Req::patch(&format!("/api/v1/users/{id}")).json(body),
        &lib.admin,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json:?}");
}

#[tokio::test]
async fn who_may_identify_corrects_genres_and_tags_and_nothing_else() {
    let lib = Library::new().await;
    let work = book(&lib, "Circe", &[]).await;
    let other = book(&lib, "Dune", &[]).await;
    let series = db::works::series_get_or_create(lib.app.db(), "Saga")
        .await
        .unwrap();
    sqlx::query("UPDATE works SET series_id = ?")
        .bind(series)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let uri = format!("/api/v1/works/{work}");

    let (status, edited) = send(
        &lib,
        Req::patch(&uri).json(json!({"genres": ["mythology"], "tags": ["Gods"]})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited:?}");
    assert_eq!(edited["tags"], json!(["Gods"]));
    assert_eq!(edited["locked_fields"], json!(["genres", "tags"]));
    // Only this book, also in a series.
    let sibling = get(&lib, &format!("/api/v1/works/{other}")).await;
    assert_eq!(sibling["tags"], json!([]));
    assert_eq!(sibling["genres"], json!([]));

    let (status, unlocked) = send(
        &lib,
        Req::patch(&uri).json(json!({"unlock": ["genres", "tags"]})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{unlocked:?}");
    assert_eq!(unlocked["locked_fields"], json!([]));

    let before = get(&lib, &uri).await;
    for body in [
        json!({"title": "X"}),
        json!({"tags": ["a"], "title": "X"}),
        json!({"tags": ["a"], "subtitle": null}),
        json!({"tags": ["a"], "series": null}),
        json!({"tags": ["a"], "authors": []}),
        json!({"tags": ["a"], "reading_direction": "rtl"}),
        json!({"unlock": ["title"]}),
        json!({"unlock": ["tags", "cover"]}),
        json!({"tags": ["a"], "unlock": ["nonsense"]}),
        json!({}),
    ] {
        let (status, json) = send(&lib, Req::patch(&uri).json(body.clone()), &lib.user).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}: {json:?}");
        assert_eq!(json["error"], "admin_required", "{body}");
    }
    assert_eq!(get(&lib, &uri).await, before);
    let many: Vec<String> = (0..16).map(|i| format!("t{i}")).collect();
    let (status, _) = send(
        &lib,
        Req::patch(&uri).json(json!({"tags": many})),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A cookie needs the CSRF header.
    let token = lib
        .app
        .login("reader", common::PASSWORD, "browser")
        .await
        .cookie_token();
    let r = lib
        .app
        .send(Req::patch(&uri).cookie(&token).json(json!({"tags": ["a"]})))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.error_code(), "csrf");
    let r = lib
        .app
        .send(
            Req::patch(&uri)
                .cookie(&token)
                .csrf()
                .json(json!({"tags": ["a"]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);

    // Without the permission to identify.
    patch_user(&lib, "reader", json!({"can_identify": false})).await;
    let (status, _) = send(&lib, Req::patch(&uri).json(json!({"tags": []})), &lib.user).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A book in the trash, and one of a library they do not have, are not there.
    patch_user(&lib, "reader", json!({"can_identify": true})).await;
    sqlx::query("UPDATE items SET trashed_at = 1 WHERE work_id = ?")
        .bind(other)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let trashed = format!("/api/v1/works/{other}");
    for body in [json!({"tags": ["a"]}), json!({"title": "X"})] {
        let (status, _) = send(&lib, Req::patch(&trashed).json(body), &lib.user).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    patch_user(
        &lib,
        "reader",
        json!({"library_access": "some", "library_ids": []}),
    )
    .await;
    for body in [json!({"tags": ["a"]}), json!({"title": "X"})] {
        for at in [&uri, "/api/v1/works/999999"] {
            let (status, _) = send(&lib, Req::patch(at).json(body.clone()), &lib.user).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{at}");
        }
    }
}

#[tokio::test]
async fn tag_and_in_collection_take_lists() {
    let lib = Library::new().await;
    let a = book(&lib, "A", &["Gods", "sea"]).await;
    let b = book(&lib, "B", &["war"]).await;
    book(&lib, "C", &[]).await;
    let one = folder(&lib, &lib.user, json!({"name": "One"})).await;
    let two = folder(&lib, &lib.user, json!({"name": "Two"})).await;
    put_in(&lib, &lib.user, one, &[a]).await;
    put_in(&lib, &lib.user, two, &[b]).await;

    for (filter, want) in [
        (json!({"tag": "GODS"}), vec!["A"]),
        (json!({"tag": ["gods", "War"]}), vec!["A", "B"]),
        // Whole tags only, and a long list is the same as a short one.
        (json!({"tag": "god"}), vec![]),
        (json!({"tag": ["x", "y", "z", "v", "WAR"]}), vec!["B"]),
        (json!({"in_collection": one}), vec!["A"]),
        (json!({"in_collection": [one, two]}), vec!["A", "B"]),
    ] {
        let page = get(&lib, &format!("/api/v1/works?filter={}", encoded(&filter))).await;
        assert_eq!(titles(&page), want, "{filter}");
    }

    // Text that means something in the stored list.
    book(&lib, "D", &["say \"yes\"", "a,b", "[1]", "back\\slash"]).await;
    let by_tag = |tag: &str| format!("/api/v1/works?filter={}", encoded(&json!({"tag": tag})));
    for tag in ["say \"yes\"", "a,b", "[1]", "back\\slash"] {
        assert_eq!(titles(&get(&lib, &by_tag(tag)).await), ["D"], "{tag}");
    }
    for part in ["yes", "a", "b", "1", "slash", "say "] {
        assert!(titles(&get(&lib, &by_tag(part)).await).is_empty(), "{part}");
    }
    let facets = get(&lib, "/api/v1/facets?tag_q=say").await;
    assert_eq!(facets["tags"], json!([{"tag": "say \"yes\"", "count": 1}]));

    let private = folder(&lib, &lib.admin, json!({"name": "Admin's"})).await;
    let shared = folder(
        &lib,
        &lib.admin,
        json!({"name": "For all", "visibility": "shared"}),
    )
    .await;
    put_in(&lib, &lib.admin, shared, &[b]).await;
    let page = get(
        &lib,
        &format!(
            "/api/v1/works?filter={}",
            encoded(&json!({"in_collection": [shared]}))
        ),
    )
    .await;
    assert_eq!(titles(&page), ["B"]);
    let smart = folder(
        &lib,
        &lib.user,
        json!({"name": "Smart", "kind": "smart", "filter": {"all": []}}),
    )
    .await;
    let (status, _) = send(
        &lib,
        Req::delete(&format!("/api/v1/collections/{two}")),
        &lib.user,
    )
    .await;
    assert!(status.is_success());
    for bad in [
        json!({"in_collection": [one, private]}),
        json!({"in_collection": [one, smart]}),
        // A deleted shelf is an error, as a missing folder always was.
        json!({"in_collection": [one, two]}),
        json!({"in_collection": []}),
        json!({"in_collection": (1..=51).collect::<Vec<_>>()}),
        json!({"tag": []}),
        json!({"tag": vec!["x"; 51]}),
        json!({"tag": [1]}),
    ] {
        let (status, json) = send(
            &lib,
            Req::get(&format!("/api/v1/works?filter={}", encoded(&bad))),
            &lib.user,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {json:?}");
        assert_eq!(json["error"], "invalid_filter", "{bad}");
    }
}

#[tokio::test]
async fn facets_count_tags_and_shelves_of_what_matches_and_may_be_seen() {
    let lib = Library::new().await;
    let a = book(&lib, "A", &["Gods", "Ação"]).await;
    let b = book(&lib, "B", &["gods"]).await;
    let c = book(&lib, "C", &["Gods", "secret"]).await;
    let full = folder(&lib, &lib.user, json!({"name": "Full"})).await;
    let empty = folder(&lib, &lib.user, json!({"name": "Empty", "parent_id": full})).await;
    put_in(&lib, &lib.user, full, &[a, b, c]).await;
    // Neither a shared folder of someone else nor a smart one is a shelf of the reader.
    folder(
        &lib,
        &lib.admin,
        json!({"name": "Theirs", "visibility": "shared"}),
    )
    .await;
    folder(
        &lib,
        &lib.user,
        json!({"name": "Smart", "kind": "smart", "filter": {"all": []}}),
    )
    .await;

    let facets = get(&lib, "/api/v1/facets").await;
    assert_eq!(
        facets["tags"],
        json!([{"tag": "Gods", "count": 3}, {"tag": "Ação", "count": 1}, {"tag": "secret", "count": 1}])
    );
    assert_eq!(
        facets["shelves"],
        json!([
            {"id": empty, "name": "Empty", "parent_id": full, "count": 0},
            {"id": full, "name": "Full", "parent_id": null, "count": 3},
        ])
    );
    let found = get(&lib, "/api/v1/facets?tag_q=acao").await;
    assert_eq!(found["tags"], json!([{"tag": "Ação", "count": 1}]));
    let filter = encoded(&json!({"tag": "ação"}));
    let narrowed = get(&lib, &format!("/api/v1/facets?filter={filter}")).await;
    assert_eq!(narrowed["shelves"][1]["count"], 1);

    // A hidden book is counted only when hidden books are shown.
    let (status, _) = send(
        &lib,
        Req::post("/api/v1/me/hidden").json(json!({"work_ids": [c]})),
        &lib.user,
    )
    .await;
    assert!(status.is_success());
    let facets = get(&lib, "/api/v1/facets").await;
    assert_eq!(facets["shelves"][1]["count"], 2);
    assert!(!facets["tags"].to_string().contains("secret"));
    let all = get(&lib, "/api/v1/facets?include_hidden=true").await;
    assert_eq!(all["shelves"][1]["count"], 3);

    // A book above the reader's age limit is nowhere.
    sqlx::query("UPDATE works SET age_rating = 'Mature 17+' WHERE id = ?")
        .bind(c)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    patch_user(
        &lib,
        "reader",
        json!({"max_age_rating": "Teen", "allow_unrated": true}),
    )
    .await;
    let limited = get(&lib, "/api/v1/facets?include_hidden=true&tag_q=s").await;
    assert_eq!(limited["tags"], json!([{"tag": "Gods", "count": 2}]));
    assert_eq!(limited["shelves"][1]["count"], 2);

    // The 50 most used; the others are found by their text.
    for i in 0..4 {
        let tags: Vec<String> = (0..15).map(|j| format!("many {}", i * 15 + j)).collect();
        let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
        book(&lib, &format!("M{i}"), &tags).await;
    }
    let facets = get(&lib, "/api/v1/facets").await;
    assert_eq!(facets["tags"].as_array().unwrap().len(), 50);
    let found = get(&lib, "/api/v1/facets?tag_q=many%2059").await;
    assert_eq!(found["tags"], json!([{"tag": "many 59", "count": 1}]));
}

#[tokio::test]
async fn the_default_filter_keeps_shelves_and_tags() {
    let lib = Library::new().await;
    let uri = "/api/v1/me/settings";
    let mine = folder(&lib, &lib.user, json!({"name": "Mine"})).await;
    let gone = folder(&lib, &lib.user, json!({"name": "Gone"})).await;
    let theirs = folder(
        &lib,
        &lib.admin,
        json!({"name": "Theirs", "visibility": "shared"}),
    )
    .await;
    let private = folder(&lib, &lib.admin, json!({"name": "Private"})).await;
    let save = |filter: Value| {
        send(
            &lib,
            Req::patch(uri).json(json!({"library_filter": filter})),
            &lib.user,
        )
    };
    let (status, saved) = save(json!({
        "shelves": [mine, gone, theirs, private, mine, 999], "tags": ["Gods", "Gods"]
    }))
    .await;
    assert_eq!(status, StatusCode::OK, "{saved:?}");
    assert_eq!(
        saved["library_filter"]["shelves"],
        json!([mine, gone, theirs])
    );
    assert_eq!(saved["library_filter"]["tags"], json!(["Gods"]));

    // Gone and no longer shared are left out.
    send(
        &lib,
        Req::delete(&format!("/api/v1/collections/{gone}")),
        &lib.user,
    )
    .await;
    send(
        &lib,
        Req::patch(&format!("/api/v1/collections/{theirs}")).json(json!({"visibility": "private"})),
        &lib.admin,
    )
    .await;
    let now = get(&lib, uri).await;
    assert_eq!(now["library_filter"]["shelves"], json!([mine]));
    let changes = get(&lib, "/api/v1/me/changes").await;
    assert_eq!(changes["settings"]["library_filter"], now["library_filter"]);

    // A client from before shelves sends neither: they stay.
    let (_, old) = save(json!({"formats": ["epub"]})).await;
    assert_eq!(old["library_filter"]["formats"], json!(["epub"]));
    assert_eq!(old["library_filter"]["shelves"], json!([mine]));
    assert_eq!(old["library_filter"]["tags"], json!(["Gods"]));
    // An empty list drops one; null drops the whole filter.
    let (_, emptied) = save(json!({"shelves": []})).await;
    assert_eq!(emptied["library_filter"]["shelves"], json!([]));
    assert_eq!(emptied["library_filter"]["tags"], json!(["Gods"]));
    for bad in [
        json!({"shelves": (0..101).collect::<Vec<_>>()}),
        json!({"tags": vec!["x"; 101]}),
        json!({"tags": ["x".repeat(61)]}),
    ] {
        let (status, _) = save(bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (_, cleared) = save(Value::Null).await;
    assert!(cleared["library_filter"].is_null());
    let (_, fresh) = save(json!({})).await;
    assert_eq!(fresh["library_filter"]["shelves"], json!([]));
    assert_eq!(fresh["library_filter"]["tags"], json!([]));
}

#[tokio::test]
async fn sort_shelf_lists_the_books_of_one_shelf_in_its_order() {
    let lib = Library::new().await;
    let a = book(&lib, "A", &[]).await;
    let b = book(&lib, "B", &["x"]).await;
    let c = book(&lib, "C", &["x"]).await;
    book(&lib, "Not on it", &[]).await;
    let series = db::works::series_get_or_create(lib.app.db(), "Saga")
        .await
        .unwrap();
    sqlx::query("UPDATE works SET series_id = ? WHERE id IN (?, ?)")
        .bind(series)
        .bind(a)
        .bind(c)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    let shelf = folder(&lib, &lib.user, json!({"name": "Next", "ordered": true})).await;
    put_in(&lib, &lib.user, shelf, &[c, a, b]).await;
    let other = folder(&lib, &lib.user, json!({"name": "Other"})).await;

    let one = encoded(&json!({"in_collection": shelf}));
    let page = get(&lib, &format!("/api/v1/library?sort=shelf&filter={one}")).await;
    assert_eq!(titles(&page), ["C", "A", "B"]);
    assert_eq!(
        (&page["total"], &page["work_total"]),
        (&json!(3), &json!(3))
    );
    let page = get(
        &lib,
        &format!("/api/v1/library?sort=-shelf&limit=2&offset=1&filter={one}"),
    )
    .await;
    assert_eq!(titles(&page), ["A", "C"]);
    let ids = get(
        &lib,
        &format!("/api/v1/library/ids?sort=shelf&filter={one}"),
    )
    .await;
    assert_eq!(ids, json!({"total": 3, "ids": [c, a, b]}));
    // With more conditions, the order stays; the other sorts still group the series.
    let narrowed = encoded(&json!({"all": [{"in_collection": [shelf]}, {"tag": "x"}]}));
    let page = get(
        &lib,
        &format!("/api/v1/library?sort=shelf&filter={narrowed}"),
    )
    .await;
    assert_eq!(titles(&page), ["C", "B"]);
    let page = get(&lib, &format!("/api/v1/library?filter={one}")).await;
    assert_eq!(titles(&page), ["B", "(series)"]);

    for filter in [
        None,
        Some(json!({"tag": "x"})),
        Some(json!({"in_collection": [shelf, other]})),
        Some(json!({"any": [{"in_collection": shelf}, {"tag": "x"}]})),
        Some(json!({"all": [{"in_collection": shelf}, {"in_collection": other}]})),
    ] {
        let filter = filter.map(|f| format!("&filter={}", encoded(&f)));
        for path in ["/api/v1/library", "/api/v1/library/ids"] {
            let uri = format!("{path}?sort=shelf{}", filter.clone().unwrap_or_default());
            let (status, json) = send(&lib, Req::get(&uri), &lib.user).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
            assert_eq!(json["error"], "invalid_sort", "{uri}");
        }
    }
    // Only the Library knows this sort.
    let (status, json) = send(
        &lib,
        Req::get(&format!("/api/v1/works?sort=shelf&filter={one}")),
        &lib.user,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["error"], "invalid_sort");

    // A shared folder of someone else has its order too, of the books the reader may see.
    let shared = folder(
        &lib,
        &lib.admin,
        json!({"name": "Theirs", "visibility": "shared"}),
    )
    .await;
    put_in(&lib, &lib.admin, shared, &[b, a]).await;
    sqlx::query("UPDATE works SET age_rating = 'Mature 17+' WHERE id = ?")
        .bind(b)
        .execute(lib.app.db().pool())
        .await
        .unwrap();
    patch_user(
        &lib,
        "reader",
        json!({"max_age_rating": "Teen", "allow_unrated": true}),
    )
    .await;
    let theirs = encoded(&json!({"in_collection": shared}));
    let page = get(&lib, &format!("/api/v1/library?sort=shelf&filter={theirs}")).await;
    assert_eq!(titles(&page), ["A"]);

    let info = get(&lib, "/api/v1/info").await;
    assert_eq!(info["features"]["shelves"], true);
}
