//! Access control (ADR 0014): a restricted user must never get at a work, item, file, cover,
//! page, progress row, review, statistic, feed entry or folder entry of a library or an age
//! rating they may not use. This file is the test of that boundary and of its completeness:
//!
//! - There are three sets of resources: one the user **may** see (`allowed`), one in a library
//!   they may not use (`forbidden_lib`) and one rated above their age limit (`forbidden_age`).
//!   The user already had progress, reads, reviews, bookmarks, folder entries and hidden marks
//!   on all three, from before the admin restricted them: restricting must hide those too.
//! - [`PROBES`] holds one entry for **every operation of the OpenAPI document** and **every OPDS and
//!   KOReader route**. Each says how the route must behave: `Direct` (an id in the URL: 200-ish
//!   for the allowed set, 404 for both forbidden sets), `Listing` (the answer shows the allowed
//!   set and none of the needles of the forbidden ones), `Admin` (403 for the user) or `Exempt`
//!   (touches no library data, with the reason).
//! - [`every_route_has_an_access_probe`] fails when a route exists without an entry, so a new
//!   route cannot be added without deciding how it is protected.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use common::{App, PASSWORD, Req, Res};
use db::access::Access;
use db::{
    ItemKind, UserRole, collections, hidden, items, kosync, libraries, progress, reads, reviews,
    users, works,
};
use image::{ImageFormat, Rgba, RgbaImage};
use lettre::transport::stub::AsyncStubTransport;
use scanner::testutil::write_zip;
use serde_json::json;

fn png(seed: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    RgbaImage::from_pixel(40, 60, Rgba([seed, 30, 200, 255]))
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// Everything about one set of resources, as the `{placeholders}` of the probes.
type Vars = HashMap<&'static str, String>;

struct World {
    app: App,
    admin: String,
    kid: String,
    opds_secret: String,
    /// The mail stub, to check what was (not) sent.
    mailer: AsyncStubTransport,
    allowed: Vars,
    forbidden_lib: Vars,
    forbidden_age: Vars,
    shared: Vars,
    _dirs: Vec<tempfile::TempDir>,
}

const KID: &str = "kid";

impl World {
    async fn new() -> Self {
        let mailer = AsyncStubTransport::new_ok();
        let config = tempfile::tempdir().unwrap();
        let db = db::Db::open_in_memory().await.unwrap();
        let state = api::AppState::with_config(db, common::test_config())
            .with_config_dir(config.path())
            .with_mail(api::mail::Mail::new(
                Arc::new(mailer.clone()),
                "moreader <books@example.org>".parse().unwrap(),
                50 * 1024 * 1024,
            ));
        let app = App::from_state(state, config);
        let admin = app.setup_admin().await;
        let kid_id = app.create_user(&admin, KID, "user").await;
        let kid = app.token(KID, "test").await;
        let (_, opds_secret) = app.app_password(&kid, "e-reader", "any").await;
        let dir1 = tempfile::tempdir().unwrap();
        let dir2 = tempfile::tempdir().unwrap();
        let db_owned = app.db().clone();
        let db = &db_owned;
        let lib1 = libraries::create(db, "Lib-One", dir1.path().to_str().unwrap(), None)
            .await
            .unwrap()
            .id;
        let lib2 = libraries::create(db, "Lib-Two", dir2.path().to_str().unwrap(), None)
            .await
            .unwrap()
            .id;
        let admin_id = users::find_by_username(db, "admin")
            .await
            .unwrap()
            .unwrap()
            .id;

        let mut world = Self {
            app,
            admin,
            kid,
            opds_secret,
            mailer,
            allowed: Vars::new(),
            forbidden_lib: Vars::new(),
            forbidden_age: Vars::new(),
            shared: Vars::new(),
            _dirs: Vec::new(),
        };
        // (label, library, directory, age rating)
        let specs = [
            ("allowed", lib1, dir1.path().to_path_buf(), "Teen", "a"),
            (
                "forbidden_lib",
                lib2,
                dir2.path().to_path_buf(),
                "Everyone",
                "b",
            ),
            (
                "forbidden_age",
                lib1,
                dir1.path().to_path_buf(),
                "Mature 17+",
                "c",
            ),
        ];
        let unrestricted = Access::unrestricted(kid_id);
        let admin_access = Access::admin(admin_id);
        // The kid's own folder (ordered) with every work, filled below.
        let my_folder = collections::create(
            db,
            kid_id,
            &collections::NewCollection {
                name: "Mine".into(),
                ordered: true,
                ..Default::default()
            },
            1,
        )
        .await
        .unwrap();
        let smart = collections::create(
            db,
            admin_id,
            &collections::NewCollection {
                name: "Everything".into(),
                smart: true,
                filter_json: Some("{\"all\":[]}".into()),
                shared: true,
                ..Default::default()
            },
            1,
        )
        .await
        .unwrap();
        for (label, library, dir, age, tag) in specs {
            let title = format!("Zorblax {label} title");
            let author = format!("Quillon {label} author");
            let series = format!("Serial {label} saga");
            let series_id = works::series_get_or_create(db, &series).await.unwrap();
            let work = works::insert(
                db,
                &works::NewWork {
                    title: title.clone(),
                    series_id: Some(series_id),
                    series_index: Some(1.0),
                    age_rating: Some(age.to_owned()),
                    authors: vec![works::NewContributor::new(
                        &author,
                        db::ContributorRole::Author,
                    )],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            // An EPUB (bytes on disk) and a three-page comic.
            std::fs::write(dir.join(format!("{tag}.epub")), b"PK epub bytes").unwrap();
            let item = items::insert(
                db,
                &items::NewItem {
                    library_id: library,
                    work_id: work,
                    kind: ItemKind::Epub,
                    root_path: format!("{tag}.epub"),
                    duration_s: None,
                    pages: Some(100),
                    files: vec![items::NewItemFile {
                        path: format!("{tag}.epub"),
                        fingerprint: format!("fp-epub-{tag}"),
                        size: 13,
                        track_no: None,
                        duration_s: None,
                    }],
                },
            )
            .await
            .unwrap();
            let pages = [png(10), png(20), png(30)];
            write_zip(
                &dir.join(format!("{tag}.cbz")),
                &[
                    ("1.png", &pages[0]),
                    ("2.png", &pages[1]),
                    ("3.png", &pages[2]),
                ],
            );
            let comic_item = items::insert(
                db,
                &items::NewItem {
                    library_id: library,
                    work_id: work,
                    kind: ItemKind::Comic,
                    root_path: format!("{tag}.cbz"),
                    duration_s: None,
                    pages: Some(3),
                    files: vec![items::NewItemFile {
                        path: format!("{tag}.cbz"),
                        fingerprint: format!("fp-cbz-{tag}"),
                        size: 100,
                        track_no: None,
                        duration_s: None,
                    }],
                },
            )
            .await
            .unwrap();
            db::covers::store_cover(
                db,
                world.app.config.path(),
                work,
                &png(99),
                "image/png",
                "test",
                None,
            )
            .await
            .unwrap();
            let file = items::files(db, item).await.unwrap()[0].id;
            let comic_file = items::files(db, comic_item).await.unwrap()[0].id;
            let author_id = works::get(db, work).await.unwrap().unwrap().authors[0].author_id;
            kosync::set_file_md5(db, file, &format!("md5-{label}"))
                .await
                .unwrap();
            kosync::set_file_md5(db, comic_file, "").await.unwrap();

            // What the kid did before the admin restricted them.
            progress::put(
                db,
                kid_id,
                item,
                &progress::NewProgress {
                    locator_json: "{\"href\":\"c1\"}".into(),
                    percent: 40.0,
                    position_s: None,
                    updated_at: 100,
                    device_id: None,
                },
                100,
            )
            .await
            .unwrap();
            let read = reads::insert(
                db,
                kid_id,
                work,
                &reads::NewRead {
                    status: reads::ReadStatus::Finished,
                    started_on: None,
                    finished_on: Some("2024-05-05".into()),
                    format_hint: Some(reads::ReadFormat::Ebook),
                },
                200,
            )
            .await
            .unwrap();
            reviews::upsert(
                db,
                kid_id,
                work,
                &reviews::NewReview {
                    rating_half_stars: Some(8),
                    body: format!("review of {label}"),
                    private: false,
                },
                300,
            )
            .await
            .unwrap();
            let bookmark = format!("bookmark-{label}-0001");
            db::annotations::add_bookmark(
                db,
                kid_id,
                comic_item,
                &db::annotations::NewBookmark {
                    id: bookmark.clone(),
                    locator_json: "{\"type\":\"comic\",\"page\":1,\"pages\":3}".into(),
                    page: 1,
                    color: None,
                    note: None,
                },
                400,
            )
            .await
            .unwrap();
            kosync::put_progress(
                db,
                &kosync::Progress {
                    user_id: kid_id,
                    document: format!("md5-{label}"),
                    progress: "0.4".into(),
                    percentage: 0.4,
                    device: "kobo".into(),
                    device_id: "k".into(),
                    updated_at: 500,
                },
            )
            .await
            .unwrap();
            progress::add_listening(
                db,
                kid_id,
                item,
                &progress::NewListening {
                    started_at: 1_714_000_000,
                    seconds: 600,
                    device_id: None,
                    client_id: None,
                },
            )
            .await
            .unwrap();
            assert_eq!(
                collections::add_works(db, &unrestricted, my_folder.id, &[work], 600)
                    .await
                    .unwrap(),
                collections::WorksOutcome::Done(1)
            );
            // An admin's shared folder per set, with the work as its cover.
            let shared = collections::create(
                db,
                admin_id,
                &collections::NewCollection {
                    name: format!("Shared {label}"),
                    shared: true,
                    ..Default::default()
                },
                2,
            )
            .await
            .unwrap();
            collections::add_works(db, &admin_access, shared.id, &[work], 3)
                .await
                .unwrap();
            collections::update(
                db,
                &admin_access,
                shared.id,
                &collections::CollectionPatch {
                    cover_work_id: Some(Some(work)),
                    ..Default::default()
                },
                4,
            )
            .await
            .unwrap();
            if label != "allowed" {
                hidden::hide(db, &unrestricted, &[work], 700).await.unwrap();
            }

            let mut vars = Vars::new();
            for (k, v) in [
                ("work", work.to_string()),
                ("item", item.to_string()),
                ("file", file.to_string()),
                ("comic_item", comic_item.to_string()),
                ("comic_file", comic_file.to_string()),
                ("series", series_id.to_string()),
                ("author", author_id.to_string()),
                ("read", read.id.to_string()),
                ("bookmark", bookmark),
                ("title", title),
                ("author_name", author),
                ("series_name", series),
                ("md5", format!("md5-{label}")),
                ("shared_folder", shared.id.to_string()),
            ] {
                vars.insert(k, v);
            }
            match label {
                "allowed" => world.allowed = vars,
                "forbidden_lib" => world.forbidden_lib = vars,
                _ => world.forbidden_age = vars,
            }
        }
        for (k, v) in [
            ("my_folder", my_folder.id.to_string()),
            ("smart_folder", smart.id.to_string()),
            ("library_one", lib1.to_string()),
            ("library_two", lib2.to_string()),
        ] {
            world.shared.insert(k, v);
        }
        let ereader = db::ereaders::add(db, kid_id, "Kindle", "kid@kindle.com")
            .await
            .unwrap();
        world.shared.insert("ereader", ereader.id.to_string());
        world._dirs = vec![dir1, dir2];

        // Now the admin restricts the kid: library one only, nothing above Teen, no unrated.
        let r = world
            .app
            .send(
                Req::patch(&format!("/api/v1/users/{kid_id}"))
                    .bearer(&world.admin)
                    .json(json!({"library_access": "some", "library_ids": [lib1],
                                 "max_age_rating": "Teen", "allow_unrated": false})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        world
    }

    fn vars(&self, set: &Vars) -> Vars {
        let mut all = self.shared.clone();
        all.extend(set.iter().map(|(k, v)| (*k, v.clone())));
        all
    }

    async fn send(&self, probe: &Probe, path: &str, vars: &Vars) -> Res {
        let uri = expand(path, vars);
        let method: Method = probe.method.parse().unwrap();
        let mut req = Req::new(method, &uri);
        req = match probe.auth {
            Auth::Bearer => req.bearer(&self.kid).csrf(),
            Auth::Opds => req.basic(KID, &self.opds_secret),
            Auth::Kosync => req.kosync(KID, &self.opds_secret),
        };
        if let Some(body) = probe.body {
            req = req.json(serde_json::from_str(&expand(body, vars)).unwrap());
        }
        self.app.send(req).await
    }
}

fn expand(template: &str, vars: &Vars) -> String {
    let mut out = template.to_owned();
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    // Every `{name}` placeholder must have been filled (JSON braces are followed by a quote).
    let bytes = out.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'{' && bytes.get(i + 1).is_some_and(|c| c.is_ascii_lowercase()) {
            let rest = &out[i..];
            let end = rest.find('}').unwrap_or(rest.len() - 1);
            let name = &rest[..=end];
            assert!(
                name == "{searchTerms}" || name == "{pageNumber}" || name == "{maxWidth}",
                "unexpanded placeholder {name} in {out}"
            );
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Auth {
    Bearer,
    Opds,
    Kosync,
}

enum Kind {
    /// An id in the path: `ok` statuses for the allowed set, 404 for the forbidden ones.
    Direct { ok: &'static [u16] },
    /// Several paths whose answers must show `present` (for the allowed set) and none of
    /// `absent` (expanded for each forbidden set).
    Listing {
        present: &'static [&'static str],
        absent: &'static [&'static str],
    },
    /// An admin-only operation: the restricted user gets 403.
    Admin,
    /// No library data is touched (the reason says why), or a dedicated test below covers it.
    Exempt(&'static str),
}

struct Probe {
    method: &'static str,
    /// The path as the OpenAPI document (or the router) spells it.
    route: &'static str,
    /// The request path with `{placeholders}`; `route` when it has none.
    path: &'static str,
    body: Option<&'static str>,
    auth: Auth,
    kind: Kind,
}

const fn direct(
    method: &'static str,
    route: &'static str,
    path: &'static str,
    body: Option<&'static str>,
    ok: &'static [u16],
) -> Probe {
    Probe {
        method,
        route,
        path,
        body,
        auth: Auth::Bearer,
        kind: Kind::Direct { ok },
    }
}

const fn listing(
    method: &'static str,
    route: &'static str,
    path: &'static str,
    present: &'static [&'static str],
    absent: &'static [&'static str],
) -> Probe {
    Probe {
        method,
        route,
        path,
        body: None,
        auth: Auth::Bearer,
        kind: Kind::Listing { present, absent },
    }
}

const fn admin(method: &'static str, route: &'static str, path: &'static str) -> Probe {
    Probe {
        method,
        route,
        path,
        body: None,
        auth: Auth::Bearer,
        kind: Kind::Admin,
    }
}

const fn exempt(method: &'static str, route: &'static str, why: &'static str) -> Probe {
    Probe {
        method,
        route,
        path: route,
        body: None,
        auth: Auth::Bearer,
        kind: Kind::Exempt(why),
    }
}

const fn opds_direct(route: &'static str, path: &'static str, ok: &'static [u16]) -> Probe {
    Probe {
        method: "GET",
        route,
        path,
        body: None,
        auth: Auth::Opds,
        kind: Kind::Direct { ok },
    }
}

const fn opds_listing(
    route: &'static str,
    path: &'static str,
    present: &'static [&'static str],
    absent: &'static [&'static str],
) -> Probe {
    Probe {
        method: "GET",
        route,
        path,
        body: None,
        auth: Auth::Opds,
        kind: Kind::Listing { present, absent },
    }
}

const TITLE: &str = "{title}";
const WORK_ID: &str = "\"work_id\":{work}";
const ID_TITLE: &str = "\"id\":{work},\"title\"";
const ITEM_ID: &str = "\"item_id\":{item}";

/// One entry per operation (`METHOD route`), see the module docs.
const PROBES: &[Probe] = &[
    // --- works, items, files, covers, pages ------------------------------------------------
    listing(
        "GET",
        "/api/v1/works",
        "/api/v1/works",
        &[TITLE],
        &[TITLE, ID_TITLE, "{series_name}", "{author_name}"],
    ),
    listing(
        "GET",
        "/api/v1/works",
        "/api/v1/works?include_hidden=true&q=Zorblax",
        &[TITLE],
        &[TITLE],
    ),
    listing(
        "GET",
        "/api/v1/works",
        "/api/v1/works?include_hidden=true&filter=%7B%22all%22%3A%5B%7B%22read_status%22%3A%22finished%22%7D%5D%7D",
        &[TITLE],
        &[TITLE],
    ),
    listing(
        "GET",
        "/api/v1/works",
        "/api/v1/works?include_hidden=true&sort=-added&library_id={library_two}",
        &[],
        &[TITLE],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}",
        "/api/v1/works/{work}",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}/cover",
        "/api/v1/works/{work}/cover",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}/cover",
        "/api/v1/works/{work}/cover?size=thumb",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/items/{id}",
        "/api/v1/items/{item}",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/items/{id}/files",
        "/api/v1/items/{item}/files",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/files/{id}/content",
        "/api/v1/files/{file}/content",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/files/{id}/content",
        "/api/v1/files/{comic_file}/content?download=1",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/items/{id}/chapters",
        "/api/v1/items/{item}/chapters",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/items/{id}/pages",
        "/api/v1/items/{comic_item}/pages",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/items/{id}/pages/{index}",
        "/api/v1/items/{comic_item}/pages/0",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/items/{id}/pages/{index}",
        "/api/v1/items/{comic_item}/pages/1?width=20",
        None,
        &[200],
    ),
    direct(
        "POST",
        "/api/v1/files/{id}/send",
        "/api/v1/files/{file}/send",
        Some("{\"ereader_id\": {ereader}}"),
        &[200],
    ),
    listing(
        "GET",
        "/api/v1/series",
        "/api/v1/series",
        &["{series_name}"],
        &["{series_name}", "\"cover_work_id\":{work}"],
    ),
    listing(
        "GET",
        "/api/v1/series",
        "/api/v1/series?include_hidden=true",
        &["{series_name}"],
        &["{series_name}"],
    ),
    direct(
        "GET",
        "/api/v1/series/{id}",
        "/api/v1/series/{series}?include_hidden=true",
        None,
        &[200],
    ),
    Probe {
        method: "POST",
        route: "/api/v1/filters/validate",
        path: "/api/v1/filters/validate",
        body: Some("{\"filter\": {\"all\": []}}"),
        auth: Auth::Bearer,
        kind: Kind::Listing {
            present: &["\"matches\":1"],
            absent: &["\"matches\":2", "\"matches\":3"],
        },
    },
    Probe {
        method: "POST",
        route: "/api/v1/filters/validate",
        path: "/api/v1/filters/validate",
        body: Some("{\"filter\": {\"in_collection\": {my_folder}}}"),
        auth: Auth::Bearer,
        kind: Kind::Listing {
            present: &["\"matches\":1"],
            absent: &["\"matches\":2", "\"matches\":3"],
        },
    },
    // --- progress, reading data ------------------------------------------------------------
    direct(
        "GET",
        "/api/v1/items/{id}/progress",
        "/api/v1/items/{item}/progress",
        None,
        &[200],
    ),
    direct(
        "PUT",
        "/api/v1/items/{id}/progress",
        "/api/v1/items/{item}/progress",
        Some("{\"locator\": {\"href\": \"c9\"}, \"percent\": 50, \"updated_at\": 4000000000}"),
        &[200],
    ),
    direct(
        "POST",
        "/api/v1/items/{id}/listening",
        "/api/v1/items/{item}/listening",
        Some("{\"seconds\": 30}"),
        &[201],
    ),
    listing(
        "GET",
        "/api/v1/progress",
        "/api/v1/progress",
        &[ITEM_ID],
        &[ITEM_ID],
    ),
    listing(
        "GET",
        "/api/v1/continue",
        "/api/v1/continue",
        &[TITLE],
        &[TITLE, ITEM_ID],
    ),
    listing(
        "GET",
        "/api/v1/continue",
        "/api/v1/continue?include_hidden=true",
        &[TITLE],
        &[TITLE, ITEM_ID],
    ),
    // --- reviews, reads, history, stats, feed ----------------------------------------------
    direct(
        "GET",
        "/api/v1/works/{id}/review",
        "/api/v1/works/{work}/review",
        None,
        &[200],
    ),
    direct(
        "PUT",
        "/api/v1/works/{id}/review",
        "/api/v1/works/{work}/review",
        Some("{\"rating_half_stars\": 6}"),
        &[200],
    ),
    direct(
        "DELETE",
        "/api/v1/works/{id}/review",
        "/api/v1/works/{work}/review",
        None,
        &[204],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}/reviews",
        "/api/v1/works/{work}/reviews",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}/reads",
        "/api/v1/works/{work}/reads",
        None,
        &[200],
    ),
    direct(
        "POST",
        "/api/v1/works/{id}/reads",
        "/api/v1/works/{work}/reads",
        Some("{\"status\": \"want\"}"),
        &[201],
    ),
    direct(
        "PATCH",
        "/api/v1/reads/{id}",
        "/api/v1/reads/{read}",
        Some("{\"started_on\": \"2024-01-01\"}"),
        &[200],
    ),
    direct(
        "DELETE",
        "/api/v1/reads/{id}",
        "/api/v1/reads/{read}",
        None,
        &[204],
    ),
    listing(
        "GET",
        "/api/v1/me/reads",
        "/api/v1/me/reads",
        &[TITLE],
        &[TITLE, "{author_name}"],
    ),
    listing(
        "GET",
        "/api/v1/me/stats",
        "/api/v1/me/stats?year=2024",
        &["\"books_finished\":1", "{author_name}"],
        &[
            "{author_name}",
            "\"books_finished\":2",
            "\"books_finished\":3",
        ],
    ),
    listing(
        "GET",
        "/api/v1/me/changes",
        "/api/v1/me/changes",
        &[WORK_ID, "{bookmark}"],
        &[
            WORK_ID,
            ITEM_ID,
            "\"item_id\":{comic_item}",
            "{title}",
            "{bookmark}",
        ],
    ),
    listing(
        "GET",
        "/api/v1/koreader/progress",
        "/api/v1/koreader/progress",
        &["md5-"],
        &[ITEM_ID, WORK_ID],
    ),
    // --- hiding, folders, bookmarks ---------------------------------------------------------
    listing(
        "GET",
        "/api/v1/me/hidden",
        "/api/v1/me/hidden",
        &[TITLE],
        &[TITLE],
    ),
    direct(
        "POST",
        "/api/v1/me/hidden",
        "/api/v1/me/hidden",
        Some("{\"work_ids\": [{work}]}"),
        &[200],
    ),
    direct(
        "DELETE",
        "/api/v1/me/hidden/{work_id}",
        "/api/v1/me/hidden/{work}",
        None,
        &[204],
    ),
    listing(
        "GET",
        "/api/v1/collections",
        "/api/v1/collections",
        &["Shared allowed"],
        &["\"cover_work_id\":{work}"],
    ),
    exempt(
        "POST",
        "/api/v1/collections",
        "creates an empty folder or a smart folder; works only enter a folder through its works route, and a smart folder is evaluated through the viewer's access",
    ),
    listing(
        "GET",
        "/api/v1/collections/{id}",
        "/api/v1/collections/{shared_folder}",
        &[],
        &["\"cover_work_id\":{work}"],
    ),
    listing(
        "GET",
        "/api/v1/collections/{id}/works",
        "/api/v1/collections/{my_folder}/works",
        &[TITLE],
        &[TITLE, ID_TITLE],
    ),
    listing(
        "GET",
        "/api/v1/collections/{id}/works",
        "/api/v1/collections/{smart_folder}/works?include_hidden=true",
        &[TITLE],
        &[TITLE],
    ),
    listing(
        "GET",
        "/api/v1/collections/{id}/works",
        "/api/v1/collections/{shared_folder}/works",
        &[],
        &[TITLE],
    ),
    direct(
        "PATCH",
        "/api/v1/collections/{id}",
        "/api/v1/collections/{my_folder}",
        Some("{\"cover_work_id\": {work}}"),
        &[200],
    ),
    exempt(
        "DELETE",
        "/api/v1/collections/{id}",
        "deletes the user's own folder; discloses nothing",
    ),
    exempt(
        "POST",
        "/api/v1/collections/{id}/move",
        "moves the user's own folder in their own tree; discloses nothing",
    ),
    direct(
        "POST",
        "/api/v1/collections/{id}/works",
        "/api/v1/collections/{my_folder}/works",
        Some("{\"work_ids\": [{work}]}"),
        &[200],
    ),
    direct(
        "DELETE",
        "/api/v1/collections/{id}/works/{work_id}",
        "/api/v1/collections/{my_folder}/works/{work}",
        None,
        &[204],
    ),
    direct(
        "PUT",
        "/api/v1/collections/{id}/order",
        "/api/v1/collections/{my_folder}/order",
        Some("{\"work_ids\": [{work}]}"),
        &[204],
    ),
    direct(
        "GET",
        "/api/v1/items/{id}/bookmarks",
        "/api/v1/items/{comic_item}/bookmarks",
        None,
        &[200],
    ),
    direct(
        "POST",
        "/api/v1/items/{id}/bookmarks",
        "/api/v1/items/{comic_item}/bookmarks",
        Some("{\"page\": 2}"),
        &[201],
    ),
    direct(
        "PATCH",
        "/api/v1/bookmarks/{id}",
        "/api/v1/bookmarks/{bookmark}",
        Some("{\"note\": \"hi\"}"),
        &[200],
    ),
    direct(
        "DELETE",
        "/api/v1/bookmarks/{id}",
        "/api/v1/bookmarks/{bookmark}",
        None,
        &[204],
    ),
    listing(
        "GET",
        "/api/v1/libraries/summary",
        "/api/v1/libraries/summary",
        &["Lib-One"],
        &["Lib-Two"],
    ),
    // --- admin only -------------------------------------------------------------------------
    admin("GET", "/api/v1/users", "/api/v1/users"),
    admin("POST", "/api/v1/users", "/api/v1/users"),
    admin("DELETE", "/api/v1/users/{id}", "/api/v1/users/1"),
    admin("PATCH", "/api/v1/users/{id}", "/api/v1/users/1"),
    admin("GET", "/api/v1/libraries", "/api/v1/libraries"),
    admin("POST", "/api/v1/libraries", "/api/v1/libraries"),
    admin(
        "PATCH",
        "/api/v1/libraries/{id}",
        "/api/v1/libraries/{library_one}",
    ),
    admin(
        "DELETE",
        "/api/v1/libraries/{id}",
        "/api/v1/libraries/{library_one}",
    ),
    admin(
        "GET",
        "/api/v1/libraries/{id}/scan",
        "/api/v1/libraries/{library_two}/scan",
    ),
    admin(
        "POST",
        "/api/v1/libraries/{id}/scan",
        "/api/v1/libraries/{library_two}/scan",
    ),
    admin("GET", "/api/v1/inbox", "/api/v1/inbox"),
    admin(
        "GET",
        "/api/v1/candidates/cover",
        "/api/v1/candidates/cover?url=http://example.org/x.png",
    ),
    admin("POST", "/api/v1/works/merge", "/api/v1/works/merge"),
    admin("PATCH", "/api/v1/works/{id}", "/api/v1/works/{work}"),
    admin(
        "POST",
        "/api/v1/works/{id}/cover",
        "/api/v1/works/{work}/cover",
    ),
    admin(
        "POST",
        "/api/v1/works/{id}/match",
        "/api/v1/works/{work}/match",
    ),
    admin(
        "GET",
        "/api/v1/works/{id}/candidates",
        "/api/v1/works/{work}/candidates",
    ),
    admin(
        "POST",
        "/api/v1/works/{id}/apply",
        "/api/v1/works/{work}/apply",
    ),
    admin(
        "POST",
        "/api/v1/works/{id}/no-match",
        "/api/v1/works/{work}/no-match",
    ),
    admin(
        "POST",
        "/api/v1/items/{id}/split",
        "/api/v1/items/{item}/split",
    ),
    // --- no library data --------------------------------------------------------------------
    exempt("GET", "/healthz", "public liveness check"),
    exempt(
        "GET",
        "/api/v1/info",
        "public server facts (no library data)",
    ),
    exempt("POST", "/api/v1/setup", "first-run admin creation"),
    exempt("POST", "/api/v1/auth/login", "signing in; no library data"),
    exempt("POST", "/api/v1/auth/logout", "the user's own session"),
    exempt("GET", "/api/v1/auth/me", "the user's own account"),
    exempt("GET", "/api/v1/auth/devices", "the user's own sessions"),
    exempt(
        "DELETE",
        "/api/v1/auth/devices/{id}",
        "the user's own sessions",
    ),
    exempt("PUT", "/api/v1/auth/password", "the user's own password"),
    exempt(
        "GET",
        "/api/v1/auth/app-passwords",
        "the user's own app passwords",
    ),
    exempt(
        "POST",
        "/api/v1/auth/app-passwords",
        "the user's own app passwords",
    ),
    exempt(
        "DELETE",
        "/api/v1/auth/app-passwords/{id}",
        "the user's own app passwords",
    ),
    exempt(
        "GET",
        "/api/v1/me/ereaders",
        "the user's own saved addresses",
    ),
    exempt(
        "POST",
        "/api/v1/me/ereaders",
        "the user's own saved addresses",
    ),
    exempt(
        "DELETE",
        "/api/v1/me/ereaders/{id}",
        "the user's own saved addresses",
    ),
    // --- OPDS -------------------------------------------------------------------------------
    opds_listing("/opds", "/opds", &["moreader"], &[TITLE]),
    opds_listing("/opds/", "/opds/", &["moreader"], &[TITLE]),
    opds_listing(
        "/opds/new",
        "/opds/new",
        &[TITLE],
        &[
            TITLE,
            "{series_name}",
            "/opds/files/{file}/",
            "/opds/works/{work}/",
        ],
    ),
    opds_listing(
        "/opds/all",
        "/opds/all",
        &[TITLE],
        &[
            TITLE,
            "/opds/files/{file}/",
            "/opds/files/{comic_file}/",
            "/opds/works/{work}/",
        ],
    ),
    opds_listing(
        "/opds/authors",
        "/opds/authors",
        &["{author_name}"],
        &["{author_name}"],
    ),
    opds_direct("/opds/authors/{id}", "/opds/authors/{author}", &[200]),
    opds_listing(
        "/opds/series",
        "/opds/series",
        &["{series_name}"],
        &["{series_name}"],
    ),
    opds_direct("/opds/series/{id}", "/opds/series/{series}", &[200]),
    opds_listing("/opds/search", "/opds/search?q=Zorblax", &[TITLE], &[TITLE]),
    opds_listing("/opds/search", "/opds/search?q=Quillon", &[TITLE], &[TITLE]),
    opds_listing(
        "/opds/opensearch.xml",
        "/opds/opensearch.xml",
        &["OpenSearch"],
        &[TITLE],
    ),
    opds_direct("/opds/works/{id}/cover", "/opds/works/{work}/cover", &[200]),
    opds_direct(
        "/opds/files/{id}/content",
        "/opds/files/{file}/content",
        &[200],
    ),
    opds_direct(
        "/opds/files/{id}/pages/{page}",
        "/opds/files/{comic_file}/pages/0",
        &[200],
    ),
    // --- KOReader sync (dedicated tests below: the answers depend on the stored positions) ----
    Probe {
        method: "GET",
        route: "/koreader/healthcheck",
        path: "/koreader/healthcheck",
        body: None,
        auth: Auth::Kosync,
        kind: Kind::Exempt("a liveness check"),
    },
    Probe {
        method: "POST",
        route: "/koreader/users/create",
        path: "/koreader/users/create",
        body: None,
        auth: Auth::Kosync,
        kind: Kind::Exempt("always refuses: accounts are not made here"),
    },
    Probe {
        method: "PUT",
        route: "/koreader/users/create",
        path: "/koreader/users/create",
        body: None,
        auth: Auth::Kosync,
        kind: Kind::Exempt("always refuses: accounts are not made here"),
    },
    Probe {
        method: "GET",
        route: "/koreader/users/auth",
        path: "/koreader/users/auth",
        body: None,
        auth: Auth::Kosync,
        kind: Kind::Exempt("checks the credentials only"),
    },
    Probe {
        method: "PUT",
        route: "/koreader/syncs/progress",
        path: "/koreader/syncs/progress",
        body: None,
        auth: Auth::Kosync,
        kind: Kind::Exempt("see koreader_sync_ignores_forbidden_documents"),
    },
    Probe {
        method: "GET",
        route: "/koreader/syncs/progress/{document}",
        path: "/koreader/syncs/progress/{md5}",
        body: None,
        auth: Auth::Kosync,
        kind: Kind::Exempt("see koreader_sync_ignores_forbidden_documents"),
    },
];

fn text(r: &Res) -> String {
    String::from_utf8_lossy(&r.body).into_owned()
}

/// Run one probe in a fresh world: the allowed set first, then the forbidden ones.
async fn run(probe: &Probe) {
    let w = World::new().await;
    let allowed = w.vars(&w.allowed);
    let f_lib = w.vars(&w.forbidden_lib);
    let f_age = w.vars(&w.forbidden_age);
    let label = format!("{} {}", probe.method, probe.path);
    if probe.route.starts_with("/api/v1/me/hidden") {
        // The hiding probes need the allowed work to be hidden already.
        let kid_id = users::find_by_username(w.app.db(), KID)
            .await
            .unwrap()
            .unwrap()
            .id;
        let work: i64 = allowed["work"].parse().unwrap();
        if probe.method != "POST" {
            hidden::hide(w.app.db(), &Access::unrestricted(kid_id), &[work], 1)
                .await
                .unwrap();
        }
    }
    match &probe.kind {
        Kind::Direct { ok } => {
            let r = w.send(probe, probe.path, &allowed).await;
            assert!(
                ok.contains(&r.status.as_u16()),
                "{label} for the allowed set: expected {ok:?}, got {} {:?}",
                r.status,
                text(&r).chars().take(300).collect::<String>()
            );
            for (name, vars) in [("forbidden_lib", &f_lib), ("forbidden_age", &f_age)] {
                let r = w.send(probe, probe.path, vars).await;
                assert_eq!(
                    r.status,
                    StatusCode::NOT_FOUND,
                    "{label} for {name}: expected 404, got {} {:?}",
                    r.status,
                    text(&r).chars().take(300).collect::<String>()
                );
                let body = text(&r);
                for needle in [&vars["title"], &vars["author_name"], &vars["series_name"]] {
                    assert!(
                        !body.contains(needle.as_str()),
                        "{label} for {name}: the 404 mentions {needle}"
                    );
                }
            }
            // The 404 is the same as for an id that does not exist.
            let mut missing = allowed.clone();
            for k in [
                "work",
                "item",
                "file",
                "comic_item",
                "comic_file",
                "series",
                "author",
                "read",
            ] {
                missing.insert(k, "999999".to_owned());
            }
            missing.insert("bookmark", "no-such-bookmark".to_owned());
            let nothing = w.send(probe, probe.path, &missing).await;
            assert_eq!(
                nothing.status,
                StatusCode::NOT_FOUND,
                "{label}: a missing id is 404"
            );
        }
        Kind::Listing { present, absent } => {
            let r = w.send(probe, probe.path, &allowed).await;
            assert!(r.status.is_success(), "{label}: {} {}", r.status, text(&r));
            let body = text(&r);
            for needle in *present {
                let n = expand(needle, &allowed);
                assert!(
                    body.contains(&n),
                    "{label}: the allowed set should show {n:?} in {body}"
                );
            }
            for (name, vars) in [("forbidden_lib", &f_lib), ("forbidden_age", &f_age)] {
                for needle in *absent {
                    let n = expand(needle, vars);
                    assert!(!body.contains(&n), "{label}: {name} leaks {n:?} in {body}");
                }
            }
        }
        Kind::Admin => {
            let r = w.send(probe, probe.path, &allowed).await;
            assert_eq!(r.status, StatusCode::FORBIDDEN, "{label}: {}", text(&r));
            assert_eq!(r.error_code(), "admin_required", "{label}");
        }
        Kind::Exempt(_) => {}
    }
}

#[tokio::test]
async fn restricted_user_cannot_reach_forbidden_resources_through_any_route() {
    // Each probe builds fresh worlds (a few ms each), so a state-changing request cannot affect
    // the next one.
    for probe in PROBES {
        run(probe).await;
    }
}

/// The operations of the OpenAPI document and the routes registered in `lib.rs`.
fn all_routes() -> (BTreeSet<String>, BTreeSet<String>) {
    let doc: serde_json::Value = serde_json::from_str(&api::openapi_json()).unwrap();
    let mut documented = BTreeSet::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            documented.insert(format!("{} {path}", method.to_uppercase()));
        }
    }
    // The protocol routes (`/opds`, `/koreader`) are not in the document: read them from the
    // router's source, so a new one cannot be added unnoticed.
    let source = include_str!("../src/lib.rs");
    let mut protocol = BTreeSet::new();
    let body = source
        .split("fn protocol_routes()")
        .nth(1)
        .expect("protocol_routes in lib.rs");
    let body = body.split("/// The server, ready to serve").next().unwrap();
    let mut rest = body;
    while let Some(i) = rest.find(".route(") {
        rest = &rest[i + 7..];
        let rest_trim = rest.trim_start();
        let path: String = rest_trim
            .trim_start_matches('"')
            .chars()
            .take_while(|c| *c != '"')
            .collect();
        // The methods that follow, up to the matching closing parenthesis of `.route(`.
        let end = rest.find("\n        .route(").unwrap_or(rest.len());
        let handlers = &rest[..end];
        for method in ["get", "post", "put", "patch", "delete"] {
            if handlers.contains(&format!("{method}(")) || handlers.contains(&format!(".{method}("))
            {
                protocol.insert(format!("{} {path}", method.to_uppercase()));
            }
        }
    }
    (documented, protocol)
}

#[test]
fn every_route_has_an_access_probe() {
    let (documented, protocol) = all_routes();
    assert!(documented.len() > 70, "{} operations", documented.len());
    assert!(protocol.len() >= 14, "{protocol:?}");
    let probed: BTreeSet<String> = PROBES
        .iter()
        .map(|p| format!("{} {}", p.method, p.route))
        .collect();
    let missing: Vec<&String> = documented
        .union(&protocol)
        .filter(|r| !probed.contains(*r))
        .collect();
    assert!(
        missing.is_empty(),
        "these routes have no entry in PROBES (tests/access.rs): decide how they are protected \
         and add one:\n{missing:#?}"
    );
    let unknown: Vec<&String> = probed
        .iter()
        .filter(|r| !documented.contains(*r) && !protocol.contains(*r))
        .collect();
    assert!(
        unknown.is_empty(),
        "PROBES names routes that do not exist: {unknown:#?}"
    );
    // Every route registered in `lib.rs` is documented or a protocol route.
    let source = include_str!("../src/lib.rs");
    let mut registered = 0;
    for line in source.lines() {
        if let Some(i) = line.find(".route(\"") {
            registered += 1;
            let path: String = line[i + 8..].chars().take_while(|c| *c != '"').collect();
            let known = documented.iter().any(|d| d.ends_with(&format!(" {path}")))
                || protocol.iter().any(|d| d.ends_with(&format!(" {path}")));
            assert!(
                known,
                "the route {path} is neither in the OpenAPI document nor a protocol route"
            );
        }
    }
    assert!(registered >= 20, "{registered}");
}

#[test]
fn exempt_routes_say_why() {
    for probe in PROBES {
        if let Kind::Exempt(why) = probe.kind {
            assert!(
                why.len() > 8,
                "{} {}: say why it is exempt",
                probe.method,
                probe.route
            );
        }
    }
}

// ------------------------------------------------------------------------------------------
// What the generic probes cannot say
// ------------------------------------------------------------------------------------------

#[tokio::test]
async fn the_restricted_user_still_sees_the_allowed_set_and_an_admin_sees_everything() {
    let w = World::new().await;
    let r = w
        .app
        .send(Req::get("/api/v1/works?include_hidden=true").bearer(&w.kid))
        .await;
    assert_eq!(r.json["total"], 1, "{:?}", r.json);
    assert_eq!(r.json["items"][0]["title"], w.allowed["title"]);
    let all = w.app.send(Req::get("/api/v1/works").bearer(&w.admin)).await;
    assert_eq!(all.json["total"], 3);
    for vars in [&w.forbidden_lib, &w.forbidden_age] {
        let r = w
            .app
            .send(Req::get(&format!("/api/v1/works/{}", vars["work"])).bearer(&w.admin))
            .await;
        assert_eq!(r.status, StatusCode::OK);
        let r = w
            .app
            .send(Req::get(&format!("/api/v1/files/{}/content", vars["file"])).bearer(&w.admin))
            .await;
        assert_eq!(r.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn a_work_in_two_libraries_shows_only_the_items_the_user_may_use() {
    let w = World::new().await;
    // Give the allowed work (library one) an extra PDF in library two.
    let allowed_work: i64 = w.allowed["work"].parse().unwrap();
    let lib2: i64 = w.shared["library_two"].parse().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("x.pdf"), b"%PDF").unwrap();
    let root = libraries::get(w.app.db(), lib2)
        .await
        .unwrap()
        .unwrap()
        .root;
    std::fs::write(std::path::Path::new(&root).join("x.pdf"), b"%PDF").unwrap();
    let pdf = items::insert(
        w.app.db(),
        &items::NewItem {
            library_id: lib2,
            work_id: allowed_work,
            kind: ItemKind::Pdf,
            root_path: "x.pdf".into(),
            duration_s: None,
            pages: Some(1),
            files: vec![items::NewItemFile {
                path: "x.pdf".into(),
                fingerprint: "fp-x".into(),
                size: 4,
                track_no: None,
                duration_s: None,
            }],
        },
    )
    .await
    .unwrap();
    let detail = w
        .app
        .send(Req::get(&format!("/api/v1/works/{allowed_work}")).bearer(&w.kid))
        .await;
    let ids: Vec<i64> = detail.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert!(
        !ids.contains(&pdf),
        "the item of the other library is not listed: {ids:?}"
    );
    assert_eq!(ids.len(), 2, "the epub and the comic");
    let r = w
        .app
        .send(Req::get(&format!("/api/v1/items/{pdf}/files")).bearer(&w.kid))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let listed = w.app.send(Req::get("/api/v1/works").bearer(&w.kid)).await;
    let kinds: Vec<&str> = listed.json["items"][0]["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap())
        .collect();
    assert!(!kinds.contains(&"pdf"), "{kinds:?}");
}

#[tokio::test]
async fn changing_access_applies_to_the_next_request() {
    let w = World::new().await;
    let uri = format!("/api/v1/works/{}", w.forbidden_age["work"]);
    assert_eq!(
        w.app.send(Req::get(&uri).bearer(&w.kid)).await.status,
        StatusCode::NOT_FOUND
    );
    let kid_id = users::find_by_username(w.app.db(), KID)
        .await
        .unwrap()
        .unwrap()
        .id;
    let patch = |body: serde_json::Value| {
        let app = &w.app;
        let admin = w.admin.clone();
        async move {
            app.send(
                Req::patch(&format!("/api/v1/users/{kid_id}"))
                    .bearer(&admin)
                    .json(body),
            )
            .await
        }
    };
    assert_eq!(
        patch(json!({"max_age_rating": null})).await.status,
        StatusCode::OK
    );
    assert_eq!(
        w.app.send(Req::get(&uri).bearer(&w.kid)).await.status,
        StatusCode::OK,
        "same token, new access"
    );
    assert_eq!(
        patch(json!({"max_age_rating": "Teen"})).await.status,
        StatusCode::OK
    );
    assert_eq!(
        w.app.send(Req::get(&uri).bearer(&w.kid)).await.status,
        StatusCode::NOT_FOUND
    );
    // Library access.
    let uri = format!("/api/v1/works/{}", w.forbidden_lib["work"]);
    assert_eq!(
        w.app.send(Req::get(&uri).bearer(&w.kid)).await.status,
        StatusCode::NOT_FOUND
    );
    let both = [
        w.shared["library_one"].parse::<i64>().unwrap(),
        w.shared["library_two"].parse::<i64>().unwrap(),
    ];
    assert_eq!(
        patch(json!({"library_ids": both})).await.status,
        StatusCode::OK
    );
    assert_eq!(
        w.app.send(Req::get(&uri).bearer(&w.kid)).await.status,
        StatusCode::OK
    );
    assert_eq!(
        patch(json!({"library_access": "all"})).await.status,
        StatusCode::OK
    );
    let r = patch(json!({"max_age_rating": "nonsense"})).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );
    let r = patch(json!({"library_ids": [9999]})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // The user list reports it.
    let list = w.app.send(Req::get("/api/v1/users").bearer(&w.admin)).await;
    let me = list
        .json
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == KID)
        .unwrap();
    assert_eq!(me["library_access"], "all");
    assert_eq!(me["max_age_rating"], "Teen");
    assert_eq!(me["allow_unrated"], false);
    assert_eq!(me["library_ids"], json!(both));
    // Only an admin may change it, and the last admin stays.
    let r = w
        .app
        .send(
            Req::patch(&format!("/api/v1/users/{kid_id}"))
                .bearer(&w.kid)
                .json(json!({"role": "admin"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let admin_id = users::find_by_username(w.app.db(), "admin")
        .await
        .unwrap()
        .unwrap()
        .id;
    let r = w
        .app
        .send(
            Req::patch(&format!("/api/v1/users/{admin_id}"))
                .bearer(&w.admin)
                .json(json!({"role": "user"})),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "last_admin")
    );
    let r = w
        .app
        .send(
            Req::patch("/api/v1/users/999")
                .bearer(&w.admin)
                .json(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn nothing_was_changed_by_the_refused_requests() {
    let w = World::new().await;
    let db = w.app.db();
    let kid_id = users::find_by_username(db, KID).await.unwrap().unwrap().id;
    let f = &w.forbidden_age;
    let item: i64 = f["item"].parse().unwrap();
    let work: i64 = f["work"].parse().unwrap();
    let before_progress = progress::get(db, kid_id, item).await.unwrap().unwrap();
    for (req, _) in [
        (
            Req::put(&format!("/api/v1/items/{item}/progress")).json(
                json!({"locator": {"href": "x"}, "percent": 99, "updated_at": 4_000_000_000_i64}),
            ),
            "progress",
        ),
        (
            Req::post(&format!("/api/v1/items/{item}/listening")).json(json!({"seconds": 600})),
            "listening",
        ),
        (
            Req::put(&format!("/api/v1/works/{work}/review")).json(json!({"rating_half_stars": 2})),
            "review",
        ),
        (
            Req::post(&format!("/api/v1/works/{work}/reads")).json(json!({"status": "reading"})),
            "read",
        ),
        (
            Req::post("/api/v1/me/hidden").json(json!({"work_ids": [work]})),
            "hide",
        ),
    ] {
        let r = w.app.send(req.bearer(&w.kid).csrf()).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{:?}", r.json);
    }
    assert_eq!(
        progress::get(db, kid_id, item).await.unwrap().unwrap(),
        before_progress
    );
    assert_eq!(
        reviews::get(db, kid_id, work)
            .await
            .unwrap()
            .unwrap()
            .rating_half_stars,
        Some(8)
    );
    assert_eq!(reads::for_work(db, kid_id, work).await.unwrap().len(), 1);
    // Adding forbidden works to a folder is refused as a whole.
    let mine = &w.shared["my_folder"];
    let r = w
        .app
        .send(
            Req::post(&format!("/api/v1/collections/{mine}/works"))
                .bearer(&w.kid)
                .csrf()
                .json(json!({"work_ids": [w.allowed["work"].parse::<i64>().unwrap(), work]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // And a smart folder cannot be made to leak through in_collection of a folder it cannot read.
    let r = w
        .app
        .send(
            Req::post("/api/v1/collections")
                .bearer(&w.kid)
                .csrf()
                .json(json!({
                    "name": "x", "kind": "smart", "filter": {"in_collection": 999_999}
                })),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_filter")
    );
}

#[tokio::test]
async fn koreader_sync_ignores_forbidden_documents() {
    let w = World::new().await;
    let db = w.app.db();
    let kid_id = users::find_by_username(db, KID).await.unwrap().unwrap().id;
    let put = |doc: String| {
        let secret = w.opds_secret.clone();
        let app = &w.app;
        async move {
            app.send(Req::put("/koreader/syncs/progress").kosync(KID, &secret).json(json!({
                "document": doc, "progress": "7", "percentage": 0.77, "device": "kobo", "device_id": "k"
            })))
            .await
        }
    };
    let before = |item: i64| {
        let db = db.clone();
        async move { progress::get(&db, kid_id, item).await.unwrap().unwrap() }
    };
    // The allowed document mirrors to the web progress...
    let item: i64 = w.allowed["item"].parse().unwrap();
    let r = put(w.allowed["md5"].clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert!((before(item).await.percent - 77.0).abs() < 0.01);
    // ...a forbidden one does not touch the progress of its item.
    for set in [&w.forbidden_lib, &w.forbidden_age] {
        let item: i64 = set["item"].parse().unwrap();
        let stored = before(item).await;
        let r = put(set["md5"].clone()).await;
        assert_eq!(
            r.status,
            StatusCode::OK,
            "the app is not told why: {:?}",
            r.json
        );
        assert_eq!(
            before(item).await,
            stored,
            "the web progress of {} is untouched",
            set["title"]
        );
        // Pulling answers only from the app's own stored position, never from the item.
        let r = w
            .app
            .send(
                Req::get(&format!("/koreader/syncs/progress/{}", set["md5"]))
                    .kosync(KID, &w.opds_secret),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK);
        assert!(!text(&r).contains(&set["title"]), "{}", text(&r));
        assert!(
            !text(&r).contains("moreader web"),
            "no web position for a forbidden item: {}",
            text(&r)
        );
    }
    let r = w
        .app
        .send(Req::get("/api/v1/koreader/progress").bearer(&w.kid))
        .await;
    let docs: Vec<&str> = r
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["document"].as_str().unwrap())
        .collect();
    assert!(docs.contains(&w.allowed["md5"].as_str()));
    for set in [&w.forbidden_lib, &w.forbidden_age] {
        let row = r
            .json
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["document"] == set["md5"]);
        assert!(
            row.is_none(),
            "the mapped row of a forbidden document is not listed: {row:?}"
        );
    }
}

#[tokio::test]
async fn opds_honours_hiding_and_access_everywhere() {
    let w = World::new().await;
    let opds = |uri: String| {
        let secret = w.opds_secret.clone();
        let app = &w.app;
        async move { app.send(Req::get(&uri).basic(KID, &secret)).await }
    };
    // The kid hides the allowed work (the two forbidden ones were hidden already): nothing is listed...
    let work = &w.allowed["work"];
    let r = w
        .app
        .send(
            Req::post("/api/v1/me/hidden")
                .bearer(&w.kid)
                .csrf()
                .json(json!({"work_ids": [work.parse::<i64>().unwrap()]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    for uri in [
        "/opds/new",
        "/opds/all",
        "/opds/search?q=Zorblax",
        "/opds/authors",
        "/opds/series",
    ] {
        let r = opds(uri.to_owned()).await;
        assert_eq!(r.status, StatusCode::OK);
        let body = text(&r);
        for set in [&w.allowed, &w.forbidden_lib, &w.forbidden_age] {
            for key in ["title", "author_name", "series_name"] {
                assert!(
                    !body.contains(set[key].as_str()),
                    "{uri}: shows {}",
                    set[key]
                );
            }
        }
    }
    // ...until they unhide the allowed one; the forbidden ones stay out.
    let r = w
        .app
        .send(
            Req::delete(&format!("/api/v1/me/hidden/{work}"))
                .bearer(&w.kid)
                .csrf(),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = opds("/opds/all".to_owned()).await;
    let body = text(&r);
    assert!(body.contains(&w.allowed["title"]));
    assert!(
        !body.contains(&w.forbidden_lib["title"]) && !body.contains(&w.forbidden_age["title"]),
        "{body}"
    );
    // The links only name files the kid may use.
    assert!(body.contains(&format!("/opds/files/{}/content", w.allowed["file"])));
    assert!(!body.contains(&format!("/opds/files/{}/", w.forbidden_lib["file"])));
    // Hiding never blocks a direct download (it is not a security boundary).
    let r = opds(format!("/opds/files/{}/content", w.allowed["file"])).await;
    assert_eq!(r.status, StatusCode::OK);
    // An unknown or forbidden author, series, file or page is a plain 404.
    for uri in [
        format!("/opds/authors/{}", w.forbidden_lib["author"]),
        format!("/opds/series/{}", w.forbidden_age["series"]),
        format!("/opds/files/{}/pages/0", w.forbidden_lib["comic_file"]),
        format!("/opds/works/{}/cover", w.forbidden_age["work"]),
    ] {
        assert_eq!(
            opds(uri.clone()).await.status,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn sending_to_an_ereader_checks_access_recipient_format_size_and_rate() {
    let w = World::new().await;
    let kid_id = users::find_by_username(w.app.db(), KID)
        .await
        .unwrap()
        .unwrap()
        .id;
    let send = |file: &str, ereader: &str| {
        let req = Req::post(&format!("/api/v1/files/{file}/send"))
            .bearer(&w.kid)
            .csrf()
            .json(json!({"ereader_id": ereader.parse::<i64>().unwrap()}));
        let app = &w.app;
        async move { app.send(req).await }
    };
    let ereader = w.shared["ereader"].clone();
    let r = send(&w.allowed["file"], &ereader).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["sent_to"], "Kindle");
    let messages = w.mailer.messages().await;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].0.to().len(), 1);
    assert_eq!(messages[0].0.to()[0].to_string(), "kid@kindle.com");
    assert!(messages[0].1.contains("a.epub"), "the attachment is named");
    // Forbidden files, and files of another kind, send nothing.
    assert_eq!(
        send(&w.forbidden_lib["file"], &ereader).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&w.forbidden_age["file"], &ereader).await.status,
        StatusCode::NOT_FOUND
    );
    let r = send(&w.allowed["comic_file"], &ereader).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "unsupported_format")
    );
    // Only the user's own saved addresses: another user's e-reader id, or one that is not there.
    let other = db::ereaders::add(w.app.db(), 1, "Admin's", "admin@kindle.com")
        .await
        .unwrap();
    assert_eq!(
        send(&w.allowed["file"], &other.id.to_string()).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&w.allowed["file"], "999999").await.status,
        StatusCode::NOT_FOUND
    );
    // A recipient cannot be named in the request: an extra `to` is ignored.
    let r = w
        .app
        .send(
            Req::post(&format!("/api/v1/files/{}/send", w.allowed["file"]))
                .bearer(&w.kid)
                .csrf()
                .json(json!({"ereader_id": ereader.parse::<i64>().unwrap(), "to": "evil@example.org"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let sent = w.mailer.messages().await;
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|(env, body)| env.to().len() == 1
        && env.to()[0].to_string() == "kid@kindle.com"
        && !body.contains("evil@example.org")));
    let _ = kid_id;
}

#[tokio::test]
async fn the_send_route_is_off_without_smtp_and_limited_when_on() {
    // No mail set up: 404 and the feature flag says so.
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let info = app.send(Req::get("/api/v1/info")).await;
    assert_eq!(info.json["features"]["send_to_ereader"], false);
    let r = app
        .send(
            Req::post("/api/v1/files/1/send")
                .bearer(&admin)
                .csrf()
                .json(json!({"ereader_id": 1})),
        )
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::NOT_FOUND, "send_disabled")
    );

    // With mail: the flag is on and the 21st send in an hour is refused.
    let w = World::new().await;
    let info = w.app.send(Req::get("/api/v1/info")).await;
    assert_eq!(info.json["features"]["send_to_ereader"], true);
    assert!(
        info.json["age_ratings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "Teen")
    );
    let mut statuses = Vec::new();
    for _ in 0..21 {
        let r = w
            .app
            .send(
                Req::post(&format!("/api/v1/files/{}/send", w.allowed["file"]))
                    .bearer(&w.kid)
                    .csrf()
                    .json(json!({"ereader_id": w.shared["ereader"].parse::<i64>().unwrap()})),
            )
            .await;
        statuses.push(r);
    }
    assert!(statuses[..20].iter().all(|r| r.status == StatusCode::OK));
    let last = &statuses[20];
    assert_eq!(
        (last.status, last.error_code()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(last.headers.get("retry-after").is_some());
    assert_eq!(w.mailer.messages().await.len(), 20);
    let _ = (PASSWORD, UserRole::User);
}
