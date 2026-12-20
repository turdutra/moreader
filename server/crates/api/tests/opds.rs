mod common;

use axum::http::StatusCode;
use common::{Library, Req, Res};
use db::works::{NewContributor, NewWork};
use db::{ContributorRole, ItemKind};
use image::{ImageFormat, Rgba, RgbaImage};

const USER: &str = "reader";

struct Link {
    rel: String,
    ty: String,
    href: String,
    title: Option<String>,
    length: Option<String>,
}

struct Entry {
    title: String,
    id: String,
    authors: Vec<String>,
    content: Option<String>,
    links: Vec<Link>,
}

impl Entry {
    fn link(&self, rel: &str) -> Option<&Link> {
        self.links.iter().find(|l| l.rel == rel)
    }
    fn acquisitions(&self) -> Vec<&Link> {
        self.links
            .iter()
            .filter(|l| l.rel == "http://opds-spec.org/acquisition")
            .collect()
    }
}

struct Feed {
    title: String,
    links: Vec<Link>,
    entries: Vec<Entry>,
    total: Option<i64>,
}

impl Feed {
    fn link(&self, rel: &str) -> Option<&Link> {
        self.links.iter().find(|l| l.rel == rel)
    }
}

fn link_of(n: roxmltree::Node) -> Link {
    let a = |name: &str| n.attribute(name).map(str::to_owned);
    Link {
        rel: a("rel").unwrap_or_default(),
        ty: a("type").unwrap_or_default(),
        href: a("href").expect("every link has an href"),
        title: a("title"),
        length: a("length"),
    }
}

/// Parse a feed (this fails on malformed XML) and check the Atom/OPDS skeleton.
fn parse(res: &Res) -> Feed {
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let ct = res.header("content-type");
    assert!(
        ct.starts_with("application/atom+xml;profile=opds-catalog;kind="),
        "{ct}"
    );
    let text = std::str::from_utf8(&res.body).unwrap();
    let doc = roxmltree::Document::parse(text).expect("well-formed XML");
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "feed");
    assert_eq!(
        root.tag_name().namespace(),
        Some("http://www.w3.org/2005/Atom")
    );
    let child_text = |n: roxmltree::Node, name: &str| {
        n.children()
            .find(|c| c.has_tag_name(name))
            .and_then(|c| c.text().map(str::to_owned))
    };
    // Required Atom feed children.
    for required in ["id", "title", "updated"] {
        assert!(
            child_text(root, required).is_some(),
            "feed has no {required}"
        );
    }
    assert!(root.children().any(|c| c.has_tag_name("author")));
    let mut feed = Feed {
        title: child_text(root, "title").unwrap(),
        links: Vec::new(),
        entries: Vec::new(),
        total: None,
    };
    for n in root.children().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "link" => feed.links.push(link_of(n)),
            "totalResults" => feed.total = n.text().and_then(|t| t.parse().ok()),
            "entry" => {
                for required in ["id", "title", "updated"] {
                    assert!(child_text(n, required).is_some(), "entry has no {required}");
                }
                feed.entries.push(Entry {
                    title: child_text(n, "title").unwrap(),
                    id: child_text(n, "id").unwrap(),
                    authors: n
                        .children()
                        .filter(|c| c.has_tag_name("author") || c.has_tag_name("contributor"))
                        .filter_map(|c| child_text(c, "name"))
                        .collect(),
                    content: child_text(n, "content"),
                    links: n
                        .children()
                        .filter(|c| c.has_tag_name("link"))
                        .map(link_of)
                        .collect(),
                });
            }
            _ => {}
        }
    }
    feed
}

fn png() -> Vec<u8> {
    let img = RgbaImage::from_pixel(600, 900, Rgba([10, 120, 200, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A library with an `opds` app password for `reader`.
struct Fixture {
    lib: Library,
    secret: String,
}

impl Fixture {
    async fn new() -> Self {
        let lib = Library::new().await;
        let (_, secret) = lib.app.app_password(&lib.user, "Reader app", "opds").await;
        Self { lib, secret }
    }

    async fn get(&self, uri: &str) -> Res {
        self.lib
            .app
            .send(Req::get(uri).basic(USER, &self.secret))
            .await
    }

    async fn feed(&self, uri: &str) -> Feed {
        parse(&self.get(uri).await)
    }

    /// A work with a series, an epub and a cover on disk.
    async fn epub(&self, title: &str, author: &str, series: Option<(&str, f64)>) -> (i64, i64) {
        let series_id = match series {
            Some((name, _)) => Some(
                db::works::series_get_or_create(self.lib.app.db(), name)
                    .await
                    .unwrap(),
            ),
            None => None,
        };
        let work = db::works::insert(
            self.lib.app.db(),
            &NewWork {
                title: title.into(),
                description: Some(format!("About {title} & <more>")),
                series_id,
                series_index: series.map(|s| s.1),
                language: Some("en".into()),
                isbn: Some("9780441013593".into()),
                authors: vec![NewContributor::new(author, ContributorRole::Author)],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let path = format!("{title}.epub");
        self.lib.write(&path, format!("EPUB {title}").as_bytes());
        let (_, files) = self
            .lib
            .item(work, ItemKind::Epub, &path, &[(path.as_str(), 12)])
            .await;
        (work, files[0])
    }

    async fn cover(&self, work: i64) {
        db::covers::store_cover(
            self.lib.app.db(),
            self.lib.app.config.path(),
            work,
            &png(),
            "image/png",
            "test",
            None,
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn every_feed_needs_an_app_password() {
    let f = Fixture::new().await;
    for uri in [
        "/opds",
        "/opds/",
        "/opds/new",
        "/opds/all",
        "/opds/authors",
        "/opds/authors/1",
        "/opds/series",
        "/opds/series/1",
        "/opds/search?q=x",
        "/opds/opensearch.xml",
        "/opds/works/1/cover",
        "/opds/files/1/content",
    ] {
        let r = f.lib.app.send(Req::get(uri)).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{uri}");
        assert!(r.header("www-authenticate").starts_with("Basic"), "{uri}");
        // The REST session of the same user is not enough.
        let r = f.lib.app.send(Req::get(uri).bearer(&f.lib.user)).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn the_root_links_to_the_other_feeds_and_to_search() {
    let f = Fixture::new().await;
    let feed = f.feed("/opds").await;
    assert_eq!(feed.title, "moreader");
    assert!(feed.link("up").is_none());
    for rel in ["self", "start"] {
        assert!(feed.link(rel).unwrap().href.ends_with("/opds"));
        assert!(feed.link(rel).unwrap().ty.contains("kind=navigation"));
    }
    let hrefs: Vec<_> = feed
        .entries
        .iter()
        .map(|e| e.link("subsection").unwrap().href.as_str())
        .collect();
    assert_eq!(
        hrefs,
        ["/opds/new", "/opds/all", "/opds/authors", "/opds/series"]
    );
    // Both kinds of search link: the OpenSearch description and a template.
    let searches: Vec<_> = feed.links.iter().filter(|l| l.rel == "search").collect();
    assert_eq!(searches.len(), 2);
    assert_eq!(searches[0].ty, "application/opensearchdescription+xml");
    assert_eq!(searches[0].href, "/opds/opensearch.xml");
    assert_eq!(searches[1].href, "/opds/search?q={searchTerms}");
    // Every subsection answers.
    for href in hrefs {
        parse(&f.get(href).await);
    }
    // /opds/ is the same feed.
    assert_eq!(parse(&f.get("/opds/").await).entries.len(), 4);
    // Unknown paths below /opds are a 404, not the web page.
    let r = f.get("/opds/nothing").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn links_are_absolute_when_the_request_names_its_host() {
    let f = Fixture::new().await;
    f.epub("Dune", "Frank Herbert", None).await;
    let r = f
        .lib
        .app
        .send(
            Req::get("/opds/all")
                .basic(USER, &f.secret)
                .header("host", "truenas.example.ts.net:8080")
                .header("x-forwarded-proto", "https"),
        )
        .await;
    let feed = parse(&r);
    assert_eq!(
        feed.link("self").unwrap().href,
        "https://truenas.example.ts.net:8080/opds/all?page=1"
    );
    let acquisition = feed.entries[0].acquisitions()[0].href.clone();
    assert!(acquisition.starts_with("https://truenas.example.ts.net:8080/opds/files/"));
    // A hostile Host header cannot break the XML out of an attribute.
    let r = f
        .lib
        .app
        .send(
            Req::get("/opds/all")
                .basic(USER, &f.secret)
                .header("host", "a\"b<c"),
        )
        .await;
    parse(&r);
}

#[tokio::test]
async fn entries_carry_title_authors_summary_cover_and_acquisition_links() {
    let f = Fixture::new().await;
    let (work, file) = f
        .epub("Dune", "Frank Herbert", Some(("Dune Chronicles", 1.0)))
        .await;
    f.cover(work).await;
    let feed = f.feed("/opds/all").await;
    assert_eq!(feed.total, Some(1));
    let e = &feed.entries[0];
    assert_eq!(e.title, "Dune");
    assert_eq!(e.id, format!("urn:moreader:work:{work}"));
    assert_eq!(e.authors, ["Frank Herbert"]);
    // Special characters survive escaping, and the series leads the summary.
    assert_eq!(
        e.content.as_deref(),
        Some("Series: Dune Chronicles #1\n\nAbout Dune & <more>")
    );
    let image = e.link("http://opds-spec.org/image").unwrap();
    assert_eq!(image.href, format!("/opds/works/{work}/cover"));
    let thumb = e.link("http://opds-spec.org/image/thumbnail").unwrap();
    assert_eq!(thumb.href, format!("/opds/works/{work}/cover?size=thumb"));
    let acquisitions = e.acquisitions();
    assert_eq!(acquisitions.len(), 1);
    assert_eq!(acquisitions[0].ty, "application/epub+zip");
    assert_eq!(acquisitions[0].href, format!("/opds/files/{file}/content"));
    assert_eq!(acquisitions[0].length.as_deref(), Some("12"));

    // The links work with the same Basic credentials.
    let cover = f.get(&image.href).await;
    assert_eq!(cover.status, StatusCode::OK);
    assert_eq!(cover.header("content-type"), "image/png");
    let small = f.get(&thumb.href).await;
    assert_eq!(small.status, StatusCode::OK);
    assert_eq!(small.header("content-type"), "image/jpeg");
    let book = f.get(&acquisitions[0].href).await;
    assert_eq!(book.status, StatusCode::OK);
    assert_eq!(book.body, b"EPUB Dune");
    assert_eq!(book.header("content-type"), "application/epub+zip");
    assert!(
        book.header("content-disposition")
            .starts_with("attachment;")
    );
    // A work without a cover has no image links.
    f.epub("Emma", "Jane Austen", None).await;
    let feed = f.feed("/opds/all").await;
    let emma = feed.entries.iter().find(|e| e.title == "Emma").unwrap();
    assert!(emma.link("http://opds-spec.org/image").is_none());
    assert_eq!(emma.content.as_deref(), Some("About Emma & <more>"));
}

#[tokio::test]
async fn downloads_support_ranges_and_conditional_requests() {
    let f = Fixture::new().await;
    let (_, file) = f.epub("Dune", "Frank Herbert", None).await;
    let uri = format!("/opds/files/{file}/content");
    let r = f
        .lib
        .app
        .send(
            Req::get(&uri)
                .basic(USER, &f.secret)
                .header("range", "bytes=5-8"),
        )
        .await;
    assert_eq!(r.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(r.body, b"Dune");
    assert_eq!(r.header("content-range"), "bytes 5-8/9");
    let r = f
        .lib
        .app
        .send(
            Req::get(&uri)
                .basic(USER, &f.secret)
                .header("range", "bytes=50-"),
        )
        .await;
    assert_eq!(r.status, StatusCode::RANGE_NOT_SATISFIABLE);
    let whole = f.get(&uri).await;
    let etag = whole.header("etag").to_owned();
    let r = f
        .lib
        .app
        .send(
            Req::get(&uri)
                .basic(USER, &f.secret)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_MODIFIED);
    // Missing files are a JSON 404.
    let r = f.get("/opds/files/9999/content").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn audiobooks_are_offered_as_one_audio_link_per_file() {
    let f = Fixture::new().await;
    let work = f.lib.work("Dune", "Frank Herbert").await;
    f.lib.write("Dune/01 Intro.mp3", b"aaaa");
    f.lib.write("Dune/02.m4b", b"bbbbbb");
    let (_, files) = f
        .lib
        .item(
            work,
            ItemKind::Audio,
            "Dune",
            &[("Dune/01 Intro.mp3", 4), ("Dune/02.m4b", 6)],
        )
        .await;
    let feed = f.feed("/opds/all").await;
    let links = feed.entries[0].acquisitions();
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].ty, "audio/mpeg");
    assert_eq!(links[0].title.as_deref(), Some("01 Intro.mp3"));
    assert_eq!(links[1].ty, "audio/mp4");
    let r = f.get(&links[1].href).await;
    assert_eq!(r.body, b"bbbbbb");
    assert_eq!(links[1].href, format!("/opds/files/{}/content", files[1]));
}

#[tokio::test]
async fn works_with_every_file_missing_are_left_out() {
    let f = Fixture::new().await;
    let (_, gone) = f.epub("Gone", "Nobody", Some(("Lost", 1.0))).await;
    f.epub("Here", "Somebody", None).await;
    db::items::mark_file_missing(f.lib.app.db(), gone, 5)
        .await
        .unwrap();
    let item = db::items::get_file(f.lib.app.db(), gone)
        .await
        .unwrap()
        .unwrap()
        .item_id;
    db::items::mark_item_missing(f.lib.app.db(), item, 5)
        .await
        .unwrap();
    for uri in [
        "/opds/all",
        "/opds/new",
        "/opds/search?q=gone",
        "/opds/search?q=Nobody",
    ] {
        let feed = f.feed(uri).await;
        assert!(feed.entries.iter().all(|e| e.title != "Gone"), "{uri}");
    }
    assert_eq!(f.feed("/opds/all").await.total, Some(1));
    let authors = f.feed("/opds/authors").await;
    assert_eq!(authors.entries.len(), 1);
    assert_eq!(authors.entries[0].title, "Somebody");
    assert!(f.feed("/opds/series").await.entries.is_empty());
}

#[tokio::test]
async fn long_lists_are_paged_with_first_previous_next_and_last_links() {
    let f = Fixture::new().await;
    for i in 0..120 {
        f.epub(&format!("Book {i:03}"), "Writer", None).await;
    }
    let first = f.feed("/opds/all").await;
    assert_eq!(first.entries.len(), 50);
    assert_eq!(first.total, Some(120));
    assert_eq!(first.entries[0].title, "Book 000");
    assert!(first.link("previous").is_none());
    assert_eq!(first.link("next").unwrap().href, "/opds/all?page=2");
    assert_eq!(first.link("last").unwrap().href, "/opds/all?page=3");
    assert_eq!(first.link("first").unwrap().href, "/opds/all?page=1");

    let second = f.feed("/opds/all?page=2").await;
    assert_eq!(second.entries[0].title, "Book 050");
    assert_eq!(second.link("previous").unwrap().href, "/opds/all?page=1");
    assert_eq!(second.link("next").unwrap().href, "/opds/all?page=3");

    let third = f.feed(&second.link("next").unwrap().href).await;
    assert_eq!(third.entries.len(), 20);
    assert!(third.link("next").is_none());
    // Past the end is an empty page; page 0 and junk are the first page and an error.
    assert!(f.feed("/opds/all?page=9").await.entries.is_empty());
    assert_eq!(
        f.feed("/opds/all?page=0").await.entries[0].title,
        "Book 000"
    );
    assert_eq!(
        f.get("/opds/all?page=abc").await.status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn recently_added_lists_the_newest_first() {
    let f = Fixture::new().await;
    for name in ["Old", "Middle", "New"] {
        let (work, _) = f.epub(name, "Writer", None).await;
        let at = match name {
            "Old" => 100,
            "Middle" => 200,
            _ => 300,
        };
        sqlx_set_created(&f, work, at).await;
    }
    let titles: Vec<_> = f
        .feed("/opds/new")
        .await
        .entries
        .into_iter()
        .map(|e| e.title)
        .collect();
    assert_eq!(titles, ["New", "Middle", "Old"]);
}

async fn sqlx_set_created(f: &Fixture, work: i64, at: i64) {
    sqlx::query("UPDATE works SET created_at = ? WHERE id = ?")
        .bind(at)
        .bind(work)
        .execute(f.lib.app.db().pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn authors_and_series_are_browsable() {
    let f = Fixture::new().await;
    f.epub("Dune Messiah", "Frank Herbert", Some(("Dune", 2.0)))
        .await;
    f.epub("Dune", "Frank Herbert", Some(("Dune", 1.0))).await;
    f.epub("Emma", "Jane Austen", None).await;
    // A narrator is not listed as an author.
    let work = f.lib.work("Audio", "Some Writer").await;
    db::works::insert(
        f.lib.app.db(),
        &NewWork {
            title: "Narrated".into(),
            authors: vec![NewContributor::new("A Narrator", ContributorRole::Narrator)],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let _ = work;

    let authors = f.feed("/opds/authors").await;
    let names: Vec<_> = authors.entries.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(names, ["Frank Herbert", "Jane Austen"]);
    assert_eq!(authors.entries[0].content.as_deref(), Some("2 books"));
    assert_eq!(authors.entries[1].content.as_deref(), Some("1 book"));
    let herbert = f
        .feed(&authors.entries[0].link("subsection").unwrap().href)
        .await;
    assert_eq!(herbert.title, "Frank Herbert");
    assert_eq!(herbert.link("up").unwrap().href, "/opds/authors");
    let titles: Vec<_> = herbert.entries.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["Dune", "Dune Messiah"]);

    let series = f.feed("/opds/series").await;
    assert_eq!(series.entries.len(), 1);
    assert_eq!(series.entries[0].title, "Dune");
    let dune = f
        .feed(&series.entries[0].link("subsection").unwrap().href)
        .await;
    // Reading order, not alphabetical: Dune (1) before Dune Messiah (2).
    let titles: Vec<_> = dune.entries.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["Dune", "Dune Messiah"]);

    assert_eq!(
        f.get("/opds/authors/9999").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.get("/opds/series/9999").await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn search_finds_titles_and_authors_and_keeps_the_query_when_paging() {
    let f = Fixture::new().await;
    f.epub("Dune", "Frank Herbert", None).await;
    f.epub("Emma", "Jane Austen", None).await;
    for i in 0..60 {
        f.epub(&format!("Austen Study {i:02}"), "Critic", None)
            .await;
    }

    let feed = f.feed("/opds/search?q=dune").await;
    assert_eq!(feed.title, "Search: dune");
    assert_eq!(feed.entries.len(), 1);
    assert_eq!(feed.entries[0].title, "Dune");
    // By author name, with paging links that keep the query (percent-encoded).
    let feed = f.feed("/opds/search?q=jane%20austen").await;
    assert_eq!(feed.entries.len(), 1);
    let feed = f.feed("/opds/search?q=austen").await;
    assert_eq!(feed.total, Some(61));
    assert_eq!(
        feed.link("next").unwrap().href,
        "/opds/search?q=austen&page=2"
    );
    assert_eq!(
        f.feed(&feed.link("next").unwrap().href).await.entries.len(),
        11
    );
    // No query, or no match: an empty feed, not an error.
    assert!(f.feed("/opds/search").await.entries.is_empty());
    assert!(f.feed("/opds/search?q=zzzz").await.entries.is_empty());
    // A query with markup is escaped in the feed.
    let feed = f.feed("/opds/search?q=%3Cscript%3E%26").await;
    assert_eq!(feed.title, "Search: <script>&");
    // Too long is a 400.
    let long = "a".repeat(201);
    assert_eq!(
        f.get(&format!("/opds/search?q={long}")).await.status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn the_opensearch_description_points_at_the_search_feed() {
    let f = Fixture::new().await;
    let r = f
        .lib
        .app
        .send(
            Req::get("/opds/opensearch.xml")
                .basic(USER, &f.secret)
                .header("host", "books.local:8080"),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.header("content-type")
            .starts_with("application/opensearchdescription+xml")
    );
    let text = String::from_utf8(r.body).unwrap();
    let doc = roxmltree::Document::parse(&text).unwrap();
    let url = doc.descendants().find(|n| n.has_tag_name("Url")).unwrap();
    assert_eq!(url.attribute("type"), Some("application/atom+xml"));
    assert_eq!(
        url.attribute("template"),
        Some("http://books.local:8080/opds/search?q={searchTerms}")
    );
}

#[tokio::test]
async fn the_account_password_never_opens_the_catalogue() {
    let f = Fixture::new().await;
    let r = f
        .lib
        .app
        .send(Req::get("/opds").basic(USER, common::PASSWORD))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_huge_page_number_is_a_400_not_an_overflow() {
    let f = Fixture::new().await;
    f.epub("Book", "Writer", None).await;
    let max = i64::MAX;
    for feed in [
        "/opds/all",
        "/opds/new",
        "/opds/authors",
        "/opds/series",
        "/opds/search?q=book",
    ] {
        let sep = if feed.contains('?') { '&' } else { '?' };
        for page in [max, 1_000_001] {
            let res = f.get(&format!("{feed}{sep}page={page}")).await;
            assert_eq!(res.status, StatusCode::BAD_REQUEST, "{feed} page={page}");
        }
        let res = f.get(&format!("{feed}{sep}page=1000000")).await;
        assert_eq!(res.status, StatusCode::OK, "{feed}: the last allowed page");
        let res = f.get(&format!("{feed}{sep}page={}", i64::MIN)).await;
        assert_eq!(res.status, StatusCode::OK, "{feed}: below 1 is page 1");
    }
}

#[tokio::test]
async fn opds_never_serves_a_page_or_script_even_if_the_library_holds_one() {
    let f = Fixture::new().await;
    let work = f.lib.work("Hostile", "A").await;
    let page = b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>";
    f.lib.write("evil.svg", page);
    f.lib.write("evil.html", page);
    let (_, ids) = f
        .lib
        .item(
            work,
            ItemKind::Epub,
            "x",
            &[
                ("evil.svg", page.len() as i64),
                ("evil.html", page.len() as i64),
            ],
        )
        .await;
    for id in ids {
        let r = f.get(&format!("/opds/files/{id}/content")).await;
        assert_eq!(r.status, StatusCode::OK);
        assert_eq!(r.header("content-type"), "application/octet-stream");
        assert!(r.header("content-disposition").starts_with("attachment;"));
        assert_eq!(r.header("x-content-type-options"), "nosniff");
    }
}
