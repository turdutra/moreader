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

/// How a world differs from the default one.
#[derive(Clone, Copy)]
struct Opts {
    /// The age rating text of the `forbidden_age` set, as a file's metadata could spell it.
    forbidden_age_rating: &'static str,
    /// Write it to the database as it is (as an old build or a manual edit would have), skipping
    /// the normaliser that `works::insert` applies.
    raw_rating: bool,
    /// The kid's `allow_unrated` (the old default was on).
    allow_unrated: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            forbidden_age_rating: "Mature 17+",
            raw_rating: false,
            allow_unrated: false,
        }
    }
}

impl World {
    async fn new() -> Self {
        Self::with(Opts::default()).await
    }

    async fn with(opts: Opts) -> Self {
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
                opts.forbidden_age_rating,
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
                    genres: vec![genre_of(label).to_owned()],
                    language: Some(language_of(label).to_owned()),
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
            db::edit::apply(
                db,
                work,
                &db::edit::WorkPatch {
                    tags: Some(vec![format!("tag of {label}")]),
                    ..Default::default()
                },
                &[],
                &[],
                1,
            )
            .await
            .unwrap();
            if opts.raw_rating && label == "forbidden_age" {
                sqlx::query("UPDATE works SET age_rating = ? WHERE id = ?")
                    .bind(age)
                    .bind(work)
                    .execute(db.pool())
                    .await
                    .unwrap();
            }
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
                },
                300,
            )
            .await
            .unwrap();
            let looked_up = format!("lookup{label}");
            db::words::save(
                db,
                &unrestricted,
                &db::words::NewWord {
                    id: &format!("00000000-0000-4000-8000-00000000000{tag}"),
                    word: &looked_up,
                    word_key: &looked_up,
                    language: "en",
                    lang_key: "en",
                    sentence: None,
                    item_id: Some(item),
                    locator_json: Some("{\"href\":\"c1\"}"),
                },
                250,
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
            let clipping = format!("clipping-{label}-0001");
            db::clippings::add(
                db,
                kid_id,
                comic_item,
                &db::clippings::NewClipping {
                    id: clipping.clone(),
                    kind: "page",
                    page_index: Some(0),
                    note: Some(format!("note on {label}")),
                    ..Default::default()
                },
                450,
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
            progress::add_reading(
                db,
                kid_id,
                item,
                &progress::NewReading {
                    started_at: 1_714_000_000,
                    seconds: 700,
                    words: None,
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
            if label == "forbidden_lib" {
                // Unticked before the admin took the library away: it must not show up again.
                db::hidden_libraries::set(db, &unrestricted, &[library])
                    .await
                    .unwrap();
            }

            let mut vars = Vars::new();
            for (k, v) in [
                ("work", work.to_string()),
                ("library", library.to_string()),
                ("item", item.to_string()),
                ("fingerprint", format!("fp-epub-{tag}")),
                ("file", file.to_string()),
                ("comic_item", comic_item.to_string()),
                ("comic_file", comic_file.to_string()),
                ("series", series_id.to_string()),
                ("author", author_id.to_string()),
                ("read", read.id.to_string()),
                ("bookmark", bookmark),
                ("clipping", clipping),
                ("title", title),
                ("author_name", author),
                ("series_name", series),
                ("genre", genre_of(label).to_owned()),
                ("tag", format!("tag of {label}")),
                ("lang", language_of(label).to_owned()),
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
                                 "max_age_rating": "Teen",
                                 "allow_unrated": opts.allow_unrated})),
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
    /// An admin-only operation that does not say it exists: the restricted user gets 404.
    HiddenAdmin,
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

const fn hidden_admin(
    method: &'static str,
    route: &'static str,
    path: &'static str,
    body: Option<&'static str>,
) -> Probe {
    Probe {
        method,
        route,
        path,
        body,
        auth: Auth::Bearer,
        kind: Kind::HiddenAdmin,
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

/// A genre and a language of its own for each set, so that a count of them shows a leak.
fn genre_of(label: &str) -> &'static str {
    match label {
        "allowed" => "fantasy",
        "forbidden_lib" => "horror",
        _ => "poetry",
    }
}

fn language_of(label: &str) -> &'static str {
    match label {
        "allowed" => "en",
        "forbidden_lib" => "fr",
        _ => "de",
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
        "/api/v1/items/by-fingerprint/{fingerprint}",
        "/api/v1/items/by-fingerprint/{fingerprint}",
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
        "/api/v1/items/{id}/pages/{index}/hide",
        "/api/v1/items/{comic_item}/pages/1/hide",
        None,
        &[200],
    ),
    direct(
        "POST",
        "/api/v1/items/{id}/pages/{index}/show",
        "/api/v1/items/{comic_item}/pages/1/show",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/series/{id}/repeated-pages",
        "/api/v1/series/{series}/repeated-pages",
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
    direct(
        "GET",
        "/api/v1/works/{id}/similar",
        "/api/v1/works/{work}/similar",
        None,
        &[200],
    ),
    // Without a matcher no cover is fetched: see `similar.rs` for a cover that is served.
    direct(
        "GET",
        "/api/v1/works/{id}/similar/{book_id}/cover",
        "/api/v1/works/{work}/similar/1/cover",
        None,
        &[404],
    ),
    listing(
        "GET",
        "/api/v1/me/recommendations",
        "/api/v1/me/recommendations",
        &[],
        &[TITLE, ID_TITLE, WORK_ID],
    ),
    listing(
        "GET",
        "/api/v1/genres",
        "/api/v1/genres",
        &["{\"slug\":\"{genre}\",\"count\":1}"],
        &["{genre}", "\"count\":2"],
    ),
    listing(
        "GET",
        "/api/v1/genres",
        "/api/v1/genres?include_hidden=true",
        &["{genre}"],
        &["{genre}", "\"count\":2"],
    ),
    listing(
        "GET",
        "/api/v1/facets",
        "/api/v1/facets",
        &["{genre}", "\"code\":\"{lang}\""],
        &["{genre}", "\"code\":\"{lang}\"", "\"count\":2"],
    ),
    // The tags and the shelf counts (ADR 0036): the reader's folder holds all three works.
    listing(
        "GET",
        "/api/v1/facets",
        "/api/v1/facets?include_hidden=true&tag_q=tag",
        &[
            "{\"tag\":\"{tag}\",\"count\":1}",
            "\"name\":\"Mine\",\"parent_id\":null,\"count\":1",
        ],
        &["{tag}", "\"count\":2", "\"count\":3"],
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
        "/api/v1/series/{id}/similar",
        "/api/v1/series/{series}/similar",
        None,
        &[200],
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
    // --- my own view: the libraries I unticked -----------------------------------------------
    listing(
        "GET",
        "/api/v1/me/libraries",
        "/api/v1/me/libraries",
        &["\"hidden_library_ids\":[]"],
        &["\"hidden_library_ids\":[{library_two}]"],
    ),
    Probe {
        method: "PUT",
        route: "/api/v1/me/libraries",
        path: "/api/v1/me/libraries",
        body: Some("{\"hidden_library_ids\": [{library_one}]}"),
        auth: Auth::Bearer,
        kind: Kind::Listing {
            present: &["\"hidden_library_ids\":[{library_one}]"],
            absent: &["{library_two}]"],
        },
    },
    // --- my account's settings (ADR 0025) ---------------------------------------------------
    exempt(
        "GET",
        "/api/v1/me/settings",
        "the caller's own preferences: takes no id and names no work, library or person",
    ),
    // The default filter names shelves (ADR 0036): only those the caller may read come back.
    Probe {
        method: "PATCH",
        route: "/api/v1/me/settings",
        path: "/api/v1/me/settings",
        body: Some("{\"library_filter\": {\"shelves\": [{my_folder}, {smart_folder}, 999999]}}"),
        auth: Auth::Bearer,
        kind: Kind::Listing {
            present: &["\"shelves\":[{my_folder}]"],
            absent: &[],
        },
    },
    direct(
        "GET",
        "/api/v1/works/{id}/in-step",
        "/api/v1/works/{work}/in-step",
        None,
        &[200],
    ),
    // Following the voice (ADR 0040, level 2).
    direct(
        "GET",
        "/api/v1/works/{id}/in-step/sentences",
        "/api/v1/works/{work}/in-step/sentences",
        None,
        &[204],
    ),
    admin(
        "GET",
        "/api/v1/works/{id}/alignment",
        "/api/v1/works/{work}/alignment",
    ),
    admin(
        "POST",
        "/api/v1/works/{id}/alignment",
        "/api/v1/works/{work}/alignment",
    ),
    admin(
        "DELETE",
        "/api/v1/works/{id}/alignment",
        "/api/v1/works/{work}/alignment",
    ),
    admin(
        "POST",
        "/api/v1/works/{id}/alignment/accept",
        "/api/v1/works/{work}/alignment/accept",
    ),
    admin("GET", "/api/v1/voice-models", "/api/v1/voice-models"),
    admin(
        "POST",
        "/api/v1/voice-models/{language}",
        "/api/v1/voice-models/en",
    ),
    admin(
        "DELETE",
        "/api/v1/voice-models/{language}",
        "/api/v1/voice-models/en",
    ),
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
    direct(
        "POST",
        "/api/v1/items/{id}/reading",
        "/api/v1/items/{item}/reading",
        Some("{\"seconds\": 30, \"words\": 10}"),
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
        "/api/v1/me/activity",
        "/api/v1/me/activity?year=2024",
        &["\"read_s\":700", "\"listened_s\":600"],
        &[
            "\"read_s\":1400",
            "\"read_s\":2100",
            "\"listened_s\":1200",
            "\"listened_s\":1800",
        ],
    ),
    listing(
        "GET",
        "/api/v1/me/changes",
        "/api/v1/me/changes",
        &[WORK_ID, "{bookmark}", "{clipping}"],
        &[
            WORK_ID,
            ITEM_ID,
            "\"item_id\":{comic_item}",
            "{title}",
            "{bookmark}",
            "{clipping}",
        ],
    ),
    listing(
        "GET",
        "/api/v1/koreader/progress",
        "/api/v1/koreader/progress",
        &["md5-"],
        &[ITEM_ID, WORK_ID],
    ),
    // --- books and series in one list (ADR 0034) --------------------------------------------
    listing(
        "GET",
        "/api/v1/library",
        "/api/v1/library",
        &[TITLE],
        &[TITLE, ID_TITLE, "{series_name}", "{author_name}"],
    ),
    listing(
        "GET",
        "/api/v1/library",
        "/api/v1/library?include_hidden=true&q=saga",
        &[TITLE],
        &[TITLE, "{series_name}"],
    ),
    listing(
        "GET",
        "/api/v1/library/ids",
        "/api/v1/library/ids?include_hidden=true",
        &["\"total\":1,\"ids\":[{work}]"],
        &[],
    ),
    // --- selecting many (ADR 0028) ----------------------------------------------------------
    listing(
        "GET",
        "/api/v1/works/ids",
        "/api/v1/works/ids?include_hidden=true",
        &["\"total\":1,\"ids\":[{work}]"],
        &[],
    ),
    listing(
        "GET",
        "/api/v1/series/ids",
        "/api/v1/series/ids?include_hidden=true",
        &["\"total\":1,\"ids\":[{series}]"],
        &[],
    ),
    direct(
        "POST",
        "/api/v1/series/works",
        "/api/v1/series/works",
        Some("{\"series_ids\": [{series}], \"include_hidden\": true}"),
        &[200],
    ),
    direct(
        "POST",
        "/api/v1/me/hidden/remove",
        "/api/v1/me/hidden/remove",
        Some("{\"work_ids\": [{work}]}"),
        &[200],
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
    // --- annotations (ADR 0020) --------------------------------------------------------------
    direct(
        "GET",
        "/api/v1/items/{id}/annotations",
        "/api/v1/items/{comic_item}/annotations",
        None,
        &[200],
    ),
    direct(
        "POST",
        "/api/v1/items/{id}/annotations",
        "/api/v1/items/{item}/annotations",
        Some(
            "{\"kind\": \"highlight\", \"locator\": {\"href\": \"c1\", \"text\": {\"highlight\": \"x\"}}}",
        ),
        &[201],
    ),
    direct(
        "PATCH",
        "/api/v1/annotations/{id}",
        "/api/v1/annotations/{bookmark}",
        Some("{\"note\": \"hi\"}"),
        &[200],
    ),
    direct(
        "DELETE",
        "/api/v1/annotations/{id}",
        "/api/v1/annotations/{bookmark}",
        None,
        &[204],
    ),
    listing(
        "GET",
        "/api/v1/me/annotations",
        "/api/v1/me/annotations",
        &["{bookmark}", WORK_ID, TITLE],
        &[
            "{bookmark}",
            WORK_ID,
            ITEM_ID,
            "\"item_id\":{comic_item}",
            TITLE,
        ],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}/annotations/export.md",
        "/api/v1/works/{work}/annotations/export.md",
        None,
        &[200],
    ),
    // --- clippings and the Journal (ADR 0023) --------------------------------------------------
    direct(
        "POST",
        "/api/v1/items/{id}/clippings",
        "/api/v1/items/{comic_item}/clippings",
        Some("{\"kind\": \"page\", \"page_index\": 1}"),
        &[201],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}/clippings",
        "/api/v1/works/{work}/clippings",
        None,
        &[200],
    ),
    listing(
        "GET",
        "/api/v1/me/clippings",
        "/api/v1/me/clippings",
        &["{clipping}", WORK_ID, TITLE],
        &["{clipping}", WORK_ID, TITLE, "\"item_id\":{comic_item}"],
    ),
    listing(
        "GET",
        "/api/v1/me/clippings",
        "/api/v1/me/clippings?work_id={work}&q=note",
        &["{clipping}"],
        &["{clipping}", TITLE],
    ),
    direct(
        "GET",
        "/api/v1/series/{id}/clippings",
        "/api/v1/series/{series}/clippings",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/clippings/{id}",
        "/api/v1/clippings/{clipping}",
        None,
        &[200],
    ),
    direct(
        "PATCH",
        "/api/v1/clippings/{id}",
        "/api/v1/clippings/{clipping}",
        Some("{\"note\": \"hi\"}"),
        &[200],
    ),
    direct(
        "DELETE",
        "/api/v1/clippings/{id}",
        "/api/v1/clippings/{clipping}",
        None,
        &[204],
    ),
    // The file is the user's own text, so a probe cannot tell an echo from a leak.
    exempt(
        "POST",
        "/api/v1/me/imports/preview",
        "see an_import_matches_only_what_the_user_may_see",
    ),
    exempt(
        "POST",
        "/api/v1/me/imports",
        "see an_import_matches_only_what_the_user_may_see",
    ),
    exempt(
        "GET",
        "/api/v1/me/imports",
        "see an_imported_book_is_its_importers_alone",
    ),
    exempt(
        "DELETE",
        "/api/v1/me/imports/{id}",
        "see an_imported_book_is_its_importers_alone",
    ),
    listing(
        "GET",
        "/api/v1/me/journal",
        "/api/v1/me/journal",
        &[TITLE, "review of allowed"],
        &[TITLE, ID_TITLE, "{author_name}"],
    ),
    direct(
        "GET",
        "/api/v1/me/journal",
        "/api/v1/me/journal?read={read}",
        None,
        &[200],
    ),
    listing(
        "GET",
        "/api/v1/me/journal",
        "/api/v1/me/journal?include_clipped=true&q=note",
        &[],
        &[TITLE, ID_TITLE, "{author_name}", "{clipping}"],
    ),
    listing(
        "GET",
        "/api/v1/me/journal/summary",
        "/api/v1/me/journal/summary?year=2024",
        &["\"books_finished\":1"],
        &["\"books_finished\":2", "\"books_finished\":3"],
    ),
    listing(
        "GET",
        "/api/v1/me/journal/export.md",
        "/api/v1/me/journal/export.md",
        &[TITLE, "review of allowed", "note on allowed"],
        &[TITLE, "{author_name}"],
    ),
    // The kid's own words stay listed, with the title they were saved with, but lead to no book
    // they may not see (tests/words.rs).
    listing(
        "GET",
        "/api/v1/me/words",
        "/api/v1/me/words",
        &["lookupallowed", WORK_ID, ITEM_ID],
        &[WORK_ID, ITEM_ID],
    ),
    direct(
        "POST",
        "/api/v1/me/words",
        "/api/v1/me/words",
        Some("{\"word\": \"spice\", \"language\": \"en\", \"item_id\": {item}}"),
        &[200, 201],
    ),
    exempt(
        "PATCH",
        "/api/v1/me/words/{id}",
        "the user's own word; tests/words.rs",
    ),
    exempt(
        "DELETE",
        "/api/v1/me/words/{id}",
        "the user's own word; tests/words.rs",
    ),
    listing(
        "GET",
        "/api/v1/me/words/export",
        "/api/v1/me/words/export?format=csv",
        &["lookupallowed"],
        &[],
    ),
    exempt(
        "GET",
        "/api/v1/me/fonts",
        "the user's own files; tests/fonts.rs",
    ),
    exempt(
        "POST",
        "/api/v1/me/fonts",
        "the user's own files; tests/fonts.rs",
    ),
    exempt(
        "DELETE",
        "/api/v1/me/fonts/{id}",
        "the user's own files; tests/fonts.rs",
    ),
    exempt(
        "GET",
        "/api/v1/me/fonts/{id}/file",
        "the user's own files; tests/fonts.rs",
    ),
    // The allowed book already has a finished read, so 409; the others must look missing.
    direct(
        "POST",
        "/api/v1/works/{id}/journal-review",
        "/api/v1/works/{work}/journal-review",
        Some("{\"rating_half_stars\": 6}"),
        &[409],
    ),
    exempt(
        "GET",
        "/api/v1/me/reading-goals/{year}",
        "a number the user chose; no library data",
    ),
    exempt(
        "PUT",
        "/api/v1/me/reading-goals/{year}",
        "a number the user chose; no library data",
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
    admin(
        "POST",
        "/api/v1/users/{id}/password",
        "/api/v1/users/1/password",
    ),
    admin(
        "POST",
        "/api/v1/users/{id}/sign-out",
        "/api/v1/users/1/sign-out",
    ),
    admin("GET", "/api/v1/libraries", "/api/v1/libraries"),
    admin("POST", "/api/v1/libraries", "/api/v1/libraries"),
    hidden_admin("GET", "/api/v1/invites", "/api/v1/invites", None),
    hidden_admin("POST", "/api/v1/invites", "/api/v1/invites", None),
    hidden_admin("DELETE", "/api/v1/invites/{id}", "/api/v1/invites/1", None),
    admin("GET", "/api/v1/trash", "/api/v1/trash"),
    exempt(
        "POST",
        "/api/v1/items/deleted",
        "answers with ids only: `deleted_items_are_told_to_who_could_see_them` in tests/trash.rs",
    ),
    admin("POST", "/api/v1/trash", "/api/v1/trash"),
    admin("DELETE", "/api/v1/trash", "/api/v1/trash"),
    admin("DELETE", "/api/v1/trash/{id}", "/api/v1/trash/1"),
    admin(
        "POST",
        "/api/v1/trash/{id}/restore",
        "/api/v1/trash/1/restore",
    ),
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
    admin(
        "POST",
        "/api/v1/quarantine/{id}/retry",
        "/api/v1/quarantine/1/retry",
    ),
    admin("GET", "/api/v1/quarantine", "/api/v1/quarantine"),
    // --- identify (ADR 0022) ------------------------------------------------------------------
    // The kid has the permission (the default), so these are about which books. This world has
    // no providers: 503 says the request got past the access check.
    direct(
        "GET",
        "/api/v1/works/{id}/match",
        "/api/v1/works/{work}/match",
        None,
        &[200],
    ),
    direct(
        "GET",
        "/api/v1/candidates/cover",
        "/api/v1/candidates/cover?work_id={work}&provider=x&external_id=y",
        None,
        &[503],
    ),
    direct(
        "GET",
        "/api/v1/works/{id}/candidates",
        "/api/v1/works/{work}/candidates",
        None,
        &[503],
    ),
    direct(
        "POST",
        "/api/v1/works/{id}/apply",
        "/api/v1/works/{work}/apply",
        Some(r#"{"provider":"x","external_id":"y"}"#),
        &[503],
    ),
    direct(
        "POST",
        "/api/v1/works/{id}/no-match",
        "/api/v1/works/{work}/no-match",
        None,
        &[204],
    ),
    admin("POST", "/api/v1/works/merge", "/api/v1/works/merge"),
    admin(
        "POST",
        "/api/v1/works/link-duplicates",
        "/api/v1/works/link-duplicates",
    ),
    // Finding duplicates (ADR 0039, 12): not there for anybody but an admin.
    hidden_admin(
        "GET",
        "/api/v1/works/duplicates",
        "/api/v1/works/duplicates",
        None,
    ),
    hidden_admin(
        "POST",
        "/api/v1/works/duplicates/different",
        "/api/v1/works/duplicates/different",
        Some(r#"{"work_ids":[1,2]}"#),
    ),
    // Genres and tags are for who may identify the book (ADR 0036), the rest for admins.
    direct(
        "PATCH",
        "/api/v1/works/{id}",
        "/api/v1/works/{work}",
        Some("{\"tags\": [\"mine\"]}"),
        &[200],
    ),
    Probe {
        method: "PATCH",
        route: "/api/v1/works/{id}",
        path: "/api/v1/works/{work}",
        body: Some("{\"title\": \"Mine\"}"),
        auth: Auth::Bearer,
        kind: Kind::Admin,
    },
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
    exempt(
        "POST",
        "/api/v1/invite/check",
        "public, about an invite code only (tests/invites.rs)",
    ),
    exempt(
        "POST",
        "/api/v1/invite/redeem",
        "public account creation; the new account's limits are tested in tests/invites.rs",
    ),
    exempt("POST", "/api/v1/auth/login", "signing in; no library data"),
    exempt("POST", "/api/v1/auth/logout", "the user's own session"),
    exempt("GET", "/api/v1/auth/me", "the user's own account"),
    exempt("GET", "/api/v1/auth/devices", "the user's own sessions"),
    exempt("DELETE", "/api/v1/auth/devices", "the user's own sessions"),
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
    exempt(
        "GET",
        "/api/v1/dictionaries",
        "the installed dictionaries (Wiktionary text), no library data",
    ),
    exempt(
        "GET",
        "/api/v1/dictionaries/{lang}/file",
        "a dictionary file, no library data",
    ),
    exempt(
        "GET",
        "/api/v1/dictionaries/{lang}/lookup",
        "looks up the words the client sends in Wiktionary text, no library data",
    ),
    // Installing and removing them (ADR 0020, amendment).
    hidden_admin(
        "GET",
        "/api/v1/dictionary-jobs",
        "/api/v1/dictionary-jobs",
        None,
    ),
    hidden_admin(
        "POST",
        "/api/v1/dictionary-jobs",
        "/api/v1/dictionary-jobs",
        Some(r#"{"lang":"en","targets":["pt"],"source":"download"}"#),
    ),
    hidden_admin(
        "DELETE",
        "/api/v1/dictionary-jobs",
        "/api/v1/dictionary-jobs",
        None,
    ),
    hidden_admin(
        "DELETE",
        "/api/v1/dictionaries/{lang}",
        "/api/v1/dictionaries/en",
        None,
    ),
    exempt(
        "POST",
        "/api/v1/translate",
        "translates the text the client sends, no library data",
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
/// Put a readable EPUB where the item's file is, and add an audiobook of it in the same library.
async fn make_pair(w: &World, work: i64, ebook: i64) -> i64 {
    let db = w.app.db();
    let file = items::files(db, ebook).await.unwrap().remove(0);
    let library = libraries::get(db, file.library_id).await.unwrap().unwrap();
    common::write_epub(&std::path::Path::new(&library.root).join(&file.path));
    common::add_audiobook(db, file.library_id, work, &format!("audio-{ebook}")).await
}

/// The map of a book needs both its formats to be visible (ADR 0040).
#[tokio::test]
async fn a_map_needs_both_formats_to_be_visible() {
    let w = World::new().await;
    let vars = w.vars(&w.allowed);
    let (work, ebook): (i64, i64) = (vars["work"].parse().unwrap(), vars["item"].parse().unwrap());
    let other: i64 = vars["library_two"].parse().unwrap();
    let uri = format!("/api/v1/works/{work}/in-step");
    let file = items::files(w.app.db(), ebook).await.unwrap().remove(0);
    let library = libraries::get(w.app.db(), file.library_id)
        .await
        .unwrap()
        .unwrap();
    common::write_epub(&std::path::Path::new(&library.root).join(&file.path));
    // The audiobook is in the library the kid may not use.
    let audio = common::add_audiobook(w.app.db(), other, work, "elsewhere").await;
    for asked in [uri.clone(), format!("{uri}?item={ebook}")] {
        let r = w.app.send(Req::get(&asked).bearer(&w.kid)).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{asked}: {}", text(&r));
    }
    for asked in ["", &format!("?item={ebook}")] {
        let uri = format!("{uri}/sentences{asked}");
        let r = w.app.send(Req::get(&uri).bearer(&w.kid)).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{uri}: {}", text(&r));
    }
    let r = w
        .app
        .send(Req::get(&format!("{uri}/sentences?item={audio}")).bearer(&w.kid))
        .await;
    assert_eq!(r.error_code(), "not_found", "{}", text(&r));
    // Nor may its id be asked about.
    let r = w
        .app
        .send(Req::get(&format!("{uri}?item={audio}")).bearer(&w.kid))
        .await;
    assert_eq!(r.error_code(), "not_found", "{}", text(&r));
    let r = w.app.send(Req::get(&uri).bearer(&w.admin)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", text(&r));
}

async fn run(probe: &Probe) {
    run_with(probe, Opts::default()).await;
}

async fn run_with(probe: &Probe, opts: Opts) {
    let w = World::with(opts).await;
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
    if probe.route.ends_with("/in-step") {
        // The three books get an EPUB that can be read and an audiobook of it.
        for vars in [&allowed, &f_lib, &f_age] {
            make_pair(
                &w,
                vars["work"].parse().unwrap(),
                vars["item"].parse().unwrap(),
            )
            .await;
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
            missing.insert("fingerprint", "v2:0-no-such-file".to_owned());
            missing.insert("clipping", "no-such-clipping".to_owned());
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
        Kind::HiddenAdmin => {
            let r = w.send(probe, probe.path, &allowed).await;
            assert_eq!(r.status, StatusCode::NOT_FOUND, "{label}: {}", text(&r));
            assert_eq!(r.error_code(), "not_found", "{label}");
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

/// Spellings of an adult rating that used to count as "unrated" (not on the scale) and so passed a
/// Teen limit when `allow_unrated` was on (the default). Each is run through the read probes
/// below, as the metadata of a file would write it, and as a raw database value that skipped the
/// normaliser (an old build, a manual edit); text nobody can read is restricted too.
const EXPLOIT_RATINGS: &[(&str, bool)] = &[
    ("18+", false),
    ("R18 +", false),
    ("Adults Only 18 +", false),
    ("Mature (17+)", false),
    ("M", false),
    ("  mature 17+  ", false),
    ("Spicy", false),
    // Straight into the database, bypassing the normaliser: restricted all the same.
    ("R18 +", true),
    ("Adults Only 18 +", true),
    ("Spicy", true),
];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_adult_rating_in_any_spelling_is_hidden_on_every_kind_of_route() {
    // Reads only (lists, details, covers, pages, downloads, OPDS, KOReader), in worlds where the
    // kid has `allow_unrated` ON, so that "unrated" would let a misread rating through.
    let probes: Vec<&'static Probe> = PROBES
        .iter()
        .filter(|p| {
            p.method == "GET" && matches!(p.kind, Kind::Direct { .. } | Kind::Listing { .. })
        })
        .collect();
    assert!(probes.len() > 30, "{} read probes", probes.len());
    let mut tasks = tokio::task::JoinSet::new();
    for (rating, raw) in EXPLOIT_RATINGS {
        let opts = Opts {
            forbidden_age_rating: rating,
            raw_rating: *raw,
            allow_unrated: true,
        };
        let probes = probes.clone();
        tasks.spawn(async move {
            for probe in probes {
                // `run_with` panics with the probe and the set that leaked; say which rating.
                let tag = format!("rating {rating:?} (raw: {raw})");
                let result = tokio::spawn(run_with(probe, opts)).await;
                if let Err(e) = result {
                    panic!("{tag}: {e}");
                }
            }
        });
    }
    while let Some(done) = tasks.join_next().await {
        done.unwrap();
    }
}

#[test]
fn the_spellings_are_what_the_probes_think_they_are() {
    // The exploit list means something: each readable spelling is a name of the scale above Teen
    // (rank 4); "Spicy" is not readable at all.
    for (rating, _) in EXPLOIT_RATINGS {
        match db::access::age_rank(rating) {
            Some(rank) => assert!(rank > 4, "{rating:?} is rank {rank}"),
            None => assert_eq!(*rating, "Spicy"),
        }
    }
}

// ------------------------------------------------------------------------------------------
// Finding the routes
//
// Two independent ways, which must agree (and a probe for each):
//  1. introspection of the real `Router` (`api::routes()`): axum keeps every registered path and
//     its methods and shows them in its `Debug` output, whatever the source layout. The format is
//     axum's, not ours, so a self-test checks the parser against a router built here, and the
//     parser refuses to answer when it finds nothing;
//  2. a tolerant scan of the sources of the `api` crate for `.route(` calls (any whitespace and
//     line breaks, comments left out), which must find the very same paths.
// A route that exists is also checked against the OpenAPI document: everything registered is
// documented, or is a protocol route (`/opds`, `/koreader`).
// ------------------------------------------------------------------------------------------

/// `METHOD /path` for every route of a router, read from its `Debug` output. Only GET, POST, PUT,
/// PATCH and DELETE are reported (HEAD and OPTIONS are implied by axum, not routes of ours).
fn routes_of(router: &dyn std::fmt::Debug) -> BTreeSet<String> {
    let dump = format!("{router:?}");
    // The first `PathRouter` holds the routes; the second one is the fallback.
    let main = dump
        .split("fallback_router")
        .next()
        .expect("split always yields one part");
    let routes_at = main
        .find("routes: {")
        .expect("axum's Debug output no longer has `routes: {`: update routes_of");
    let node_at = main
        .find("node: Node { paths: {")
        .expect("axum's Debug output no longer has `node: Node { paths: {`: update routes_of");
    let (routes, paths) = (&main[routes_at..node_at], &main[node_at..]);

    // RouteId(n): "/path"
    let mut path_of: HashMap<u32, String> = HashMap::new();
    let mut rest = paths;
    while let Some(i) = rest.find("RouteId(") {
        rest = &rest[i + 8..];
        let id: u32 = rest
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .expect("a route id");
        let after = &rest[rest.find("): \"").expect("a path after the id") + 4..];
        let path: String = after.chars().take_while(|c| *c != '"').collect();
        path_of.insert(id, path);
    }
    // RouteId(n): MethodRouter(MethodRouter { ..., allow_header: Bytes(b"GET,HEAD,POST") })
    let mut found = BTreeSet::new();
    let mut with_methods = 0;
    let mut rest = routes;
    while let Some(i) = rest.find("RouteId(") {
        rest = &rest[i + 8..];
        let id: u32 = rest
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .expect("a route id");
        let end = rest.find("RouteId(").unwrap_or(rest.len());
        let entry = &rest[..end];
        let allow = entry
            .split("allow_header: Bytes(b\"")
            .nth(1)
            .and_then(|a| a.split('"').next())
            .unwrap_or_else(|| panic!("route {id} has no allow_header: update routes_of"));
        with_methods += 1;
        let path = path_of
            .get(&id)
            .unwrap_or_else(|| panic!("route {id} has no path"));
        for method in allow.split(',') {
            if ["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&method) {
                found.insert(format!("{method} {path}"));
            }
        }
    }
    assert_eq!(
        with_methods,
        path_of.len(),
        "every path must have a method router"
    );
    found
}

/// The paths of every `.route("...")` call in `source`: any whitespace (and line breaks) between
/// the tokens, comments left out. Also returns the constructs it cannot follow (`.nest(`,
/// `.route_service(`, a route whose path is not a string literal), as a message each.
fn route_calls_in(source: &str) -> (BTreeSet<String>, Vec<String>) {
    // Line comments (`// ...` and `/// ...`) out; no route path or handler contains `//`.
    let code: String = source
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let mut paths = BTreeSet::new();
    let mut unfollowed = Vec::new();
    let bytes = code.as_bytes();
    let skip_ws = |mut i: usize| {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    };
    let mut at = 0;
    while let Some(dot) = code[at..].find('.').map(|i| i + at) {
        at = dot + 1;
        let name_start = skip_ws(dot + 1);
        let name: String = code[name_start..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let after_name = skip_ws(name_start + name.len());
        if bytes.get(after_name) != Some(&b'(') {
            continue;
        }
        match name.as_str() {
            "route" => {
                let arg = skip_ws(after_name + 1);
                if bytes.get(arg) == Some(&b'"') {
                    let path: String = code[arg + 1..].chars().take_while(|c| *c != '"').collect();
                    paths.insert(path);
                } else {
                    unfollowed.push(format!(
                        ".route( with a path that is not a string literal, near byte {arg}"
                    ));
                }
            }
            "nest" | "nest_service" | "route_service" | "fallback_service" => {
                unfollowed.push(format!(".{name}( near byte {after_name}"));
            }
            _ => {}
        }
    }
    (paths, unfollowed)
}

/// The OpenAPI operations (`METHOD /path`) and the routes registered in the real router.
fn all_routes() -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let doc: serde_json::Value = serde_json::from_str(&api::openapi_json()).unwrap();
    let mut documented = BTreeSet::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            documented.insert(format!("{} {path}", method.to_uppercase()));
        }
    }
    let registered = routes_of(&api::routes());
    // What the router has and the document has not: the protocol routes (`/opds`, `/koreader`),
    // which third-party apps use with app passwords.
    let protocol: BTreeSet<String> = registered.difference(&documented).cloned().collect();
    (documented, protocol, registered)
}

#[test]
fn the_route_finder_follows_any_layout() {
    // A router built here, written the way `lib.rs` is *not* always written.
    async fn h() {}
    let router: axum::Router<()> = axum::Router::new()
        .route("/one", axum::routing::get(h))
        .route("/two/{id}", axum::routing::get(h).patch(h).delete(h))
        .route("/three", axum::routing::post(h).put(h))
        .merge(axum::Router::new().route("/four", axum::routing::get(h)));
    let found: Vec<String> = routes_of(&router).into_iter().collect();
    assert_eq!(
        found,
        [
            "DELETE /two/{id}",
            "GET /four",
            "GET /one",
            "GET /two/{id}",
            "PATCH /two/{id}",
            "POST /three",
            "PUT /three",
        ]
    );

    // And the source scanner finds the same on the text, with a multi-line call, odd spacing,
    // a commented-out route and a doc comment that mentions one.
    let snippet = r#"
        Router::new()
            .route("/one", get(h))
            .route(
                "/two/{id}",
                get(h).patch(h).delete(h),
            )
            .route
            (
                "/three", post(h).put(h))
            . route ( "/five" , get(h))
            // .route("/commented", get(h))
            /// .route("/documented", get(h))
            .merge(other().route("/four", get(h)))
    "#;
    let (paths, unfollowed) = route_calls_in(snippet);
    assert_eq!(
        paths.into_iter().collect::<Vec<_>>(),
        ["/five", "/four", "/one", "/three", "/two/{id}"]
    );
    assert!(unfollowed.is_empty(), "{unfollowed:?}");

    // What it cannot follow it says so, instead of silently missing routes.
    let (_, unfollowed) = route_calls_in(
        "Router::new().nest(\"/x\", inner()).route(PATH, get(h)).route_service(\"/y\", svc)",
    );
    assert_eq!(unfollowed.len(), 3, "{unfollowed:?}");
}

/// Every `.rs` file of the `api` crate's `src/`, as text.
fn api_sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("the api sources") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            files.push((
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
    files
}

#[test]
fn every_route_has_an_access_probe() {
    let (documented, protocol, registered) = all_routes();

    // The two ways of finding routes agree. (1) The router itself is the truth; (2) the sources
    // register exactly these paths, nothing through a construct the scanner cannot follow.
    let router_paths: BTreeSet<String> = registered
        .iter()
        .map(|r| r.split_once(' ').unwrap().1.to_owned())
        .collect();
    let mut source_paths = BTreeSet::new();
    for (file, text) in api_sources() {
        let (paths, unfollowed) = route_calls_in(&text);
        assert!(
            unfollowed.is_empty(),
            "{file} registers routes in a way this test cannot follow ({unfollowed:?}): teach \
             route_calls_in about it, or the probes will miss routes"
        );
        source_paths.extend(paths);
    }
    // `src/` has other `.route(` text (doc examples, tests of the limiter...): only paths that
    // look like ours count, and every router path must be among the source paths.
    let missing_in_source: Vec<&String> = router_paths.difference(&source_paths).collect();
    assert!(
        missing_in_source.is_empty(),
        "routes the router has but no `.route(\"...\")` in src/ spells (built another way?): \
         {missing_in_source:#?}"
    );
    let missing_in_router: Vec<&String> = source_paths
        .iter()
        .filter(|p| p.starts_with('/'))
        .filter(|p| !router_paths.contains(*p))
        .collect();
    assert!(
        missing_in_router.is_empty(),
        "`.route(\"...\")` calls in src/ that api::routes() does not have: {missing_in_router:#?}"
    );
    // Counts, a third look: operations in the document + protocol routes = routes of the router.
    assert_eq!(
        documented.len() + protocol.len(),
        registered.len(),
        "documented {documented:?}"
    );
    assert!(documented.len() > 70, "{} operations", documented.len());
    assert!(registered.len() > 85, "{} routes", registered.len());

    // Everything the document lists is registered, and what is registered but not documented is
    // exactly a protocol route.
    let phantom: Vec<&String> = documented.difference(&registered).collect();
    assert!(
        phantom.is_empty(),
        "documented but not registered: {phantom:?}"
    );
    let stray: Vec<&String> = protocol
        .iter()
        .filter(|r| {
            let path = r.split_once(' ').unwrap().1;
            !(path == "/opds" || path.starts_with("/opds/") || path.starts_with("/koreader/"))
        })
        .collect();
    assert!(
        stray.is_empty(),
        "registered, not in the OpenAPI document and not an /opds or /koreader protocol route: \
         document them (utoipa) or extend this test on purpose: {stray:?}"
    );
    assert!(protocol.len() >= 14, "{protocol:?}");

    // Every route has a probe, and every probe is for a route.
    let probed: BTreeSet<String> = PROBES
        .iter()
        .map(|p| format!("{} {}", p.method, p.route))
        .collect();
    let missing: Vec<&String> = registered.iter().filter(|r| !probed.contains(*r)).collect();
    assert!(
        missing.is_empty(),
        "these routes have no entry in PROBES (tests/access.rs): decide how they are protected \
         and add one:\n{missing:#?}"
    );
    let unknown: Vec<&String> = probed.iter().filter(|r| !registered.contains(*r)).collect();
    assert!(
        unknown.is_empty(),
        "PROBES names routes that do not exist: {unknown:#?}"
    );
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

    // `library_ids` never names a library the user may not use, in any answer that carries it.
    let lib1: i64 = w.shared["library_one"].parse().unwrap();
    let detail_uri = format!("/api/v1/works/{allowed_work}");
    assert_eq!(detail.json["library_ids"], json!([lib1]));
    assert_eq!(listed.json["items"][0]["library_ids"], json!([lib1]));
    let r = w
        .app
        .send(
            Req::post("/api/v1/me/hidden")
                .bearer(&w.kid)
                .json(json!({"work_ids": [allowed_work]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    for uri in [
        "/api/v1/works?include_hidden=true".to_owned(),
        format!("/api/v1/works?library_id={lib2}&include_hidden=true"),
        "/api/v1/me/hidden".to_owned(),
        format!("/api/v1/collections/{}/works", w.shared["my_folder"]),
        format!(
            "/api/v1/collections/{}/works?include_hidden=true",
            w.shared["smart_folder"]
        ),
    ] {
        let r = w.app.send(Req::get(&uri).bearer(&w.kid)).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}");
        // (The library_id filter of a forbidden library matches nothing.)
        let works = r.json["items"].as_array().unwrap();
        assert_eq!(works.is_empty(), uri.contains("library_id="), "{uri}");
        for work in works {
            assert_eq!(work["library_ids"], json!([lib1]), "{uri}: {work}");
        }
    }
    // An admin is told both, once each and in order (the work has two items in library one).
    let all = json!([lib1, lib2]);
    let r = w.app.send(Req::get(&detail_uri).bearer(&w.admin)).await;
    assert_eq!(r.json["library_ids"], all);
    let r = w
        .app
        .send(Req::get("/api/v1/works?include_hidden=true").bearer(&w.admin))
        .await;
    let listed = r.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == allowed_work)
        .unwrap()
        .clone();
    assert_eq!(listed["library_ids"], all);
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
            Req::post(&format!("/api/v1/items/{item}/reading")).json(json!({"seconds": 600})),
            "reading",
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

// ------------------------------------------------------------------------------------------
// Revoked access and the sync feeds (`resync`)
// ------------------------------------------------------------------------------------------

/// Set when an admin last changed the kid's access, to a time the test chooses.
async fn set_access_changed_at(w: &World, at: i64) {
    sqlx::query("UPDATE users SET access_changed_at = ? WHERE username = ?")
        .bind(at)
        .bind(KID)
        .execute(w.app.db().pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_change_of_access_makes_the_sync_feeds_ask_for_a_full_resync() {
    let w = World::new().await;
    let get = |uri: String| {
        let req = Req::get(&uri).bearer(&w.kid);
        async { w.app.send(req).await }
    };
    // The kid's access was changed by the admin when the world was built: that is recorded.
    let kid = users::find_by_username(w.app.db(), KID)
        .await
        .unwrap()
        .unwrap();
    assert!(kid.access_changed_at.is_some_and(|t| t > 1_600_000_000));

    set_access_changed_at(&w, 1000).await;
    let full = get("/api/v1/me/changes?since=0".into()).await;
    assert_eq!(full.status, StatusCode::OK);
    assert_eq!(full.json["resync"], false, "a full read needs no resync");
    let reviews: Vec<String> = full.json["reviews"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["work_id"].to_string())
        .collect();
    assert_eq!(
        reviews,
        [w.allowed["work"].clone()],
        "only what is visible now"
    );

    for (since, resync) in [
        (1, true),
        (999, true),
        (1000, true),
        (1001, false),
        (5000, false),
    ] {
        let r = get(format!("/api/v1/me/changes?since={since}")).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
        assert_eq!(r.json["resync"], resync, "since={since}: {:?}", r.json);
        if resync {
            // A resync answer is complete, as if `since` were 0: the client replaces its data.
            for key in [
                "reviews",
                "reads",
                "collections",
                "collection_works",
                "hidden_works",
                "annotations",
            ] {
                assert_eq!(r.json[key], full.json[key], "since={since} {key}");
            }
        } else {
            assert!(
                r.json["reviews"].as_array().unwrap().is_empty(),
                "since={since}"
            );
        }
        // The progress feed says the same.
        let p = get(format!("/api/v1/progress?since={since}")).await;
        assert_eq!(p.json["resync"], resync, "progress since={since}");
        if resync {
            let items: Vec<String> = p.json["progress"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["item_id"].to_string())
                .collect();
            assert_eq!(
                items,
                [w.allowed["item"].clone()],
                "the forbidden progress is gone"
            );
        } else {
            assert!(p.json["progress"].as_array().unwrap().is_empty());
        }
    }
    let p = get("/api/v1/progress?since=0".into()).await;
    assert_eq!(p.json["resync"], false);

    // Never changed: never a resync.
    sqlx::query("UPDATE users SET access_changed_at = NULL WHERE username = ?")
        .bind(KID)
        .execute(w.app.db().pool())
        .await
        .unwrap();
    let r = get("/api/v1/me/changes?since=1".into()).await;
    assert_eq!(r.json["resync"], false);
}

#[tokio::test]
async fn an_admin_narrowing_access_is_what_triggers_the_resync() {
    let w = World::new().await;
    let kid_id = users::find_by_username(w.app.db(), KID)
        .await
        .unwrap()
        .unwrap()
        .id;
    // The kid synced a while ago: a `since` from before the change. Lift the limits (so the kid
    // holds forbidden data on a device), sync, and then narrow again.
    let patch = |body: serde_json::Value| {
        let req = Req::patch(&format!("/api/v1/users/{kid_id}"))
            .bearer(&w.admin)
            .json(body);
        async { w.app.send(req).await }
    };
    let r = patch(json!({"library_access": "all", "max_age_rating": null})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let first = w
        .app
        .send(Req::get("/api/v1/me/changes?since=0").bearer(&w.kid))
        .await;
    assert_eq!(first.json["resync"], false);
    assert_eq!(
        first.json["reviews"].as_array().unwrap().len(),
        3,
        "everything is visible now"
    );
    let synced_at = first.json["server_time"].as_i64().unwrap();
    // The device is offline for a while; the admin narrows access again.
    set_access_changed_at(&w, 0).await;
    let narrow = patch(json!({"library_access": "some", "library_ids": [w.shared["library_one"].parse::<i64>().unwrap()],
                              "max_age_rating": "Teen"}))
    .await;
    assert_eq!(narrow.status, StatusCode::OK, "{:?}", narrow.json);
    // The next sync from `synced_at` (5 s before the first answer) is a resync: complete, with
    // the forbidden reviews absent, so the client drops what it holds and takes this.
    let after = w
        .app
        .send(Req::get(&format!("/api/v1/me/changes?since={synced_at}")).bearer(&w.kid))
        .await;
    assert_eq!(after.json["resync"], true, "{:?}", after.json);
    let work_ids: Vec<String> = after.json["reviews"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["work_id"].to_string())
        .collect();
    assert_eq!(work_ids, [w.allowed["work"].clone()]);

    // Changes that do not alter access (the same patch again) do not ask for one.
    let kid = users::find_by_id(w.app.db(), kid_id)
        .await
        .unwrap()
        .unwrap();
    let changed_at = kid.access_changed_at.unwrap();
    let again = patch(json!({"max_age_rating": "Teen"})).await;
    assert_eq!(again.status, StatusCode::OK);
    let kid = users::find_by_id(w.app.db(), kid_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kid.access_changed_at, Some(changed_at));
    let r = w
        .app
        .send(Req::get(&format!("/api/v1/me/changes?since={}", changed_at + 1)).bearer(&w.kid))
        .await;
    assert_eq!(r.json["resync"], false);
}

#[tokio::test]
async fn the_openapi_document_describes_resync() {
    let doc: serde_json::Value = serde_json::from_str(&api::openapi_json()).unwrap();
    for schema in ["ChangesInfo", "ProgressSync"] {
        let prop = &doc["components"]["schemas"][schema]["properties"]["resync"];
        assert_eq!(prop["type"], "boolean", "{schema}");
        assert!(
            prop["description"].as_str().unwrap().contains("drop"),
            "{schema} says what a client must do"
        );
        assert!(
            doc["components"]["schemas"][schema]["required"]
                .as_array()
                .unwrap()
                .contains(&json!("resync")),
            "{schema}"
        );
    }
}

// ------------------------------------------------------------------------------------------
// Imports of a reading history (ADR 0039, slice 6; ADR 0014, "Imported books")
// ------------------------------------------------------------------------------------------

/// A Goodreads file with one finished book per `(title, author)`.
fn goodreads(books: &[(&str, &str)]) -> String {
    let mut csv = "Title,Author,Exclusive Shelf,Date Read,My Rating,Bookshelves\n".to_owned();
    for (title, author) in books {
        csv.push_str(&format!(
            "\"{title}\",{author},read,2019/09/09,4,shelf-of-{}\n",
            title.split(' ').nth(1).unwrap_or("x")
        ));
    }
    csv
}

async fn send_csv(w: &World, token: &str, uri: &str, csv: &str) -> Res {
    let r = w
        .app
        .send(Req::post(uri).bearer(token).raw_body("text/csv", csv))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{uri}: {}", text(&r));
    r
}

async fn get_as(w: &World, token: &str, uri: &str) -> Res {
    w.app.send(Req::get(uri).bearer(token)).await
}

#[tokio::test]
async fn an_import_matches_only_what_the_user_may_see() {
    // With unrated books allowed, so that the books it cannot find are kept.
    let w = World::with(Opts {
        allow_unrated: true,
        ..Opts::default()
    })
    .await;
    let sets = [&w.allowed, &w.forbidden_lib, &w.forbidden_age];
    let books: Vec<(&str, &str)> = sets
        .iter()
        .map(|v| (v["title"].as_str(), v["author_name"].as_str()))
        .collect();
    // Each work has an ISBN, and the file names it: the surest match there is.
    let mut csv =
        "Title,Author,Exclusive Shelf,Date Read,My Rating,Bookshelves,ISBN13\n".to_owned();
    let isbns = ["9780306406157", "9780441013593", "9780131103627"];
    for ((vars, line), isbn) in sets
        .iter()
        .zip(goodreads(&books).lines().skip(1))
        .zip(isbns)
    {
        csv.push_str(&format!("{line},{isbn}\n"));
        sqlx::query("UPDATE works SET isbn = ? WHERE id = ?")
            .bind(isbn)
            .bind(&vars["work"])
            .execute(w.app.db().pool())
            .await
            .unwrap();
    }
    for uri in ["/api/v1/me/imports/preview", "/api/v1/me/imports"] {
        let r = send_csv(&w, &w.kid, uri, &csv).await;
        if uri.ends_with("preview") {
            let lines = r.json["lines"].as_array().unwrap();
            assert_eq!(lines[0]["state"], "library");
            assert_eq!(lines[0]["work_id"].to_string(), w.allowed["work"]);
            for line in &lines[1..] {
                assert_eq!(line["state"], "new", "{line}");
                assert!(line["work_id"].is_null() && line["work_title"].is_null());
            }
            assert_eq!(r.json["shelves"], json!(["shelf-of-allowed"]));
        } else {
            assert_eq!(r.json["counts"]["library"], 1, "{}", text(&r));
            assert_eq!(r.json["counts"]["new"], 2, "{}", text(&r));
        }
    }
    // Nothing was written on the books the user may not see.
    for vars in [&w.forbidden_lib, &w.forbidden_age] {
        let work: i64 = vars["work"].parse().unwrap();
        let reads: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM reads WHERE work_id = ?")
            .bind(work)
            .fetch_one(w.app.db().pool())
            .await
            .unwrap();
        assert_eq!(reads, 1, "only the one from before the restriction");
    }
    // The new books are in the user's Journal, as gone books.
    let journal = text(&get_as(&w, &w.kid, "/api/v1/me/journal").await);
    assert!(journal.contains(&w.forbidden_lib["title"]), "{journal}");
    let id_title = format!("\"id\":{},\"title\"", w.forbidden_lib["work"]);
    assert!(!journal.contains(&id_title), "{journal}");
}

#[tokio::test]
async fn an_imported_book_is_its_importers_alone() {
    let w = World::new().await;
    // An admin imports a book, and so does another user; neither book is in the library.
    let other_id = w.app.create_user(&w.admin, "other", "user").await;
    let other = w.app.token("other", "test").await;
    let csv = goodreads(&[("Only imported books", "Ilse Nowhere")]);
    let mut ids = Vec::new();
    for token in [&other, &w.admin] {
        let r = send_csv(&w, token, "/api/v1/me/imports", &csv).await;
        assert_eq!(r.json["counts"]["new"], 1, "not the other's: {}", text(&r));
        ids.push(r.json["id"].as_i64().unwrap());
    }
    let works: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT id, imported_by FROM works WHERE imported_by IS NOT NULL ORDER BY id",
    )
    .fetch_all(w.app.db().pool())
    .await
    .unwrap();
    assert_eq!(works.len(), 2, "one each");
    assert_eq!(works[0].1, other_id);
    let (theirs, admins) = (works[0].0, works[1].0);

    // The importer reaches it through the Journal's routes.
    let r = get_as(&w, &other, &format!("/api/v1/works/{theirs}/reads")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", text(&r));
    // Nobody else does, the admin included, by any route about it.
    for (token, work) in [(&w.admin, theirs), (&other, admins), (&w.kid, theirs)] {
        for route in ["reads", "review", ""] {
            let uri = format!("/api/v1/works/{work}/{route}");
            let r = get_as(&w, token, uri.trim_end_matches('/')).await;
            assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}: {}", text(&r));
        }
        let r = w
            .app
            .send(
                Req::post(&format!("/api/v1/works/{work}/reads"))
                    .bearer(token)
                    .json(json!({"status": "want"})),
            )
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", text(&r));
    }
    // Nor may the admin change it, have it looked up at the providers, or make it everybody's by
    // merging it with a book of the library.
    let book: i64 = w.allowed["work"].parse().unwrap();
    let refused = [
        Req::patch(&format!("/api/v1/works/{theirs}")).json(json!({"title": "Mine now"})),
        Req::patch(&format!("/api/v1/works/{theirs}")).json(json!({"reading_direction": "rtl"})),
        Req::post(&format!("/api/v1/works/{theirs}/match")),
        Req::post("/api/v1/works/merge").json(json!({"into": theirs, "from": [book]})),
        Req::post("/api/v1/works/merge").json(json!({"into": book, "from": [theirs]})),
        Req::post(&format!("/api/v1/works/{theirs}/cover"))
            .raw_body("multipart/form-data; boundary=x", "--x--\r\n"),
    ];
    for request in refused {
        let r = w.app.send(request.bearer(&w.admin)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", text(&r));
    }
    let kept: (String, i64, i64) = sqlx::query_as(
        "SELECT title, imported_by, (SELECT COUNT(*) FROM reads WHERE work_id = works.id)
         FROM works WHERE id = ?",
    )
    .bind(theirs)
    .fetch_one(w.app.db().pool())
    .await
    .unwrap();
    assert_eq!(kept, ("Only imported books".to_owned(), other_id, 1));

    // Not in the catalogue, nor by search, nor as an author.
    for uri in [
        "/api/v1/works?q=imported",
        "/api/v1/library?q=imported",
        "/api/v1/authors?q=Nowhere",
    ] {
        let r = get_as(&w, &other, uri).await;
        assert!(!text(&r).contains("Only imported"), "{uri}: {}", text(&r));
        assert!(!text(&r).contains("Ilse"), "{uri}: {}", text(&r));
    }
    // Each lists and takes back only their own.
    let r = get_as(&w, &other, "/api/v1/me/imports").await;
    assert_eq!(r.json.as_array().unwrap().len(), 1, "{}", text(&r));
    assert_eq!(r.json[0]["id"], ids[0]);
    let r = w
        .app
        .send(Req::delete(&format!("/api/v1/me/imports/{}", ids[1])).bearer(&other))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", text(&r));

    // Should a row of somebody else's ever sit on it, it still shows them nothing.
    sqlx::query(
        "INSERT INTO reads (user_id, work_id, status, finished_on)
         SELECT id, ?, 'finished', '2020-01-01' FROM users WHERE username = 'admin'",
    )
    .bind(theirs)
    .execute(w.app.db().pool())
    .await
    .unwrap();
    let r = get_as(&w, &w.admin, "/api/v1/me/journal").await;
    let shown = r.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["work"]["id"] == theirs);
    assert!(!shown, "{}", text(&r));
}

#[tokio::test]
async fn an_age_limit_hides_imported_books_and_a_library_limit_does_not() {
    // The kid may not see unrated books: a book that is not in the library is not imported.
    let w = World::new().await;
    let csv = goodreads(&[("Not in any library", "Ilse Nowhere")]);
    let r = send_csv(&w, &w.kid, "/api/v1/me/imports", &csv).await;
    assert_eq!(r.json["counts"]["age_limit"], 1, "{}", text(&r));
    assert!(r.json["id"].is_null());

    // Allowed unrated books: kept, and seen although the kid is held to one library.
    let w = World::with(Opts {
        allow_unrated: true,
        ..Opts::default()
    })
    .await;
    send_csv(&w, &w.kid, "/api/v1/me/imports", &csv).await;
    let journal = text(&get_as(&w, &w.kid, "/api/v1/me/journal").await);
    assert!(journal.contains("Not in any library"), "{journal}");
    // A limit set afterwards hides it.
    sqlx::query("UPDATE users SET allow_unrated = 0 WHERE username = ?")
        .bind(KID)
        .execute(w.app.db().pool())
        .await
        .unwrap();
    let journal = text(&get_as(&w, &w.kid, "/api/v1/me/journal").await);
    assert!(!journal.contains("Not in any library"), "{journal}");
}

#[tokio::test]
async fn an_imported_book_joins_only_a_book_its_importer_may_see() {
    let w = World::with(Opts {
        allow_unrated: true,
        ..Opts::default()
    })
    .await;
    let csv = goodreads(&[("Arrives later", "Ilse Nowhere")]);
    send_csv(&w, &w.kid, "/api/v1/me/imports", &csv).await;
    let imported: i64 = sqlx::query_scalar("SELECT id FROM works WHERE imported_by IS NOT NULL")
        .fetch_one(w.app.db().pool())
        .await
        .unwrap();
    let arrive = |library: &str| {
        let library: i64 = library.parse().unwrap();
        let db = w.app.db().clone();
        async move {
            let work = works::insert(
                &db,
                &works::NewWork {
                    title: "Arrives later".into(),
                    authors: vec![works::NewContributor::new(
                        "Ilse Nowhere",
                        db::ContributorRole::Author,
                    )],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            items::insert(
                &db,
                &items::NewItem {
                    library_id: library,
                    work_id: work,
                    kind: ItemKind::Epub,
                    root_path: format!("arrives-{work}.epub"),
                    duration_s: None,
                    pages: None,
                    files: Vec::new(),
                },
            )
            .await
            .unwrap();
            work
        }
    };
    let on = |work: i64| {
        let db = w.app.db().clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM reads WHERE work_id = ? AND deleted_at IS NULL",
            )
            .bind(work)
            .fetch_one(db.pool())
            .await
            .unwrap()
        }
    };
    // In the library the kid may not use: nothing moves.
    let hidden = arrive(&w.forbidden_lib["library"]).await;
    assert_eq!(db::imports::join_arrived(w.app.db(), 10).await.unwrap(), 0);
    assert_eq!((on(imported).await, on(hidden).await), (1, 0));
    // In theirs: it moves there (the other one is not a candidate for them).
    let seen = arrive(&w.allowed["library"]).await;
    assert_eq!(db::imports::join_arrived(w.app.db(), 20).await.unwrap(), 1);
    assert_eq!(
        (on(imported).await, on(seen).await, on(hidden).await),
        (0, 1, 0)
    );
}
