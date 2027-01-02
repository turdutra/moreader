//! Every provider against a mock HTTP server serving recorded (or documented) responses, so the
//! whole request path is tested: URL, query, headers, status handling, parsing. No network.

use std::time::Duration;

use metadata::providers::{
    audnexus::Audnexus, googlebooks::GoogleBooks, hardcover::Hardcover, openlibrary::OpenLibrary,
};
use metadata::{Error, Kind, MetadataProvider, Query, Quota, USER_AGENT};
use serde_json::{Value, json};
use wiremock::matchers::{body_partial_json, header, header_exists, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn data(file: &str) -> Value {
    let p = format!("{}/tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}")))
        .unwrap()
}

fn ok(file: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(data(file))
}

/// Fast enough that rate limiting never slows a test.
fn fast() -> Quota {
    Quota::per_second(1000.try_into().unwrap())
}

// ---------------------------------------------------------------- Open Library

async fn ol(server: &MockServer) -> OpenLibrary {
    OpenLibrary::new()
        .unwrap()
        .with_base_url(server.uri())
        .with_quota(fast())
}

#[tokio::test]
async fn openlibrary_lookup_isbn_follows_edition_author_and_sends_a_generic_user_agent() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/isbn/9780141439471.json"))
        .and(header("user-agent", USER_AGENT))
        .respond_with(ok("openlibrary/isbn_edition.json"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/authors/OL25342A.json"))
        .respond_with(ok("openlibrary/author.json"))
        .expect(1)
        .mount(&server)
        .await;
    // The recorded edition has a description, so the work must not be fetched.
    Mock::given(method("GET"))
        .and(path("/works/OL450063W.json"))
        .respond_with(ok("openlibrary/work.json"))
        .expect(0)
        .mount(&server)
        .await;

    let c = ol(&server)
        .await
        .lookup_isbn("978-0-14-143947-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.provider, "openlibrary");
    assert_eq!(c.external_id, "OL3701481M");
    assert_eq!(c.title, "Frankenstein");
    assert_eq!(c.authors, ["Mary Shelley"]);
    assert_eq!(c.isbn13.as_deref(), Some("9780141439471"));
    assert_eq!(c.isbn10.as_deref(), Some("0141439475"));
    assert_eq!(c.published_year, Some(2003));
    assert_eq!(c.page_count, Some(273));
    assert_eq!(c.language.as_deref(), Some("en"));
    assert!(
        c.description
            .as_deref()
            .unwrap()
            .starts_with("Presents the story of Dr. Frankenstein")
    );
    assert_eq!(
        c.cover_urls,
        [
            "https://covers.openlibrary.org/b/id/109033-L.jpg",
            "https://covers.openlibrary.org/b/id/109033-M.jpg"
        ]
    );
    // The raw record is kept for later re-use.
    assert_eq!(c.raw["edition"]["key"], "/books/OL3701481M");
    assert_eq!(c.raw["authors"][0]["name"], "Mary Shelley");
}

#[tokio::test]
async fn openlibrary_takes_the_description_from_the_work_when_the_edition_has_none() {
    let server = MockServer::start().await;
    let mut edition = data("openlibrary/isbn_edition.json");
    edition.as_object_mut().unwrap().remove("description");
    Mock::given(path("/isbn/9780141439471.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(edition))
        .mount(&server)
        .await;
    Mock::given(path("/authors/OL25342A.json"))
        .respond_with(ok("openlibrary/author.json"))
        .mount(&server)
        .await;
    Mock::given(path("/works/OL450063W.json"))
        .respond_with(ok("openlibrary/work.json"))
        .expect(1)
        .mount(&server)
        .await;

    let c = ol(&server)
        .await
        .lookup_isbn("9780141439471")
        .await
        .unwrap()
        .unwrap();
    assert!(
        c.description
            .as_deref()
            .unwrap()
            .contains("1818 novel written by English author Mary Shelley")
    );
}

#[tokio::test]
async fn openlibrary_isbn10_input_works_and_unknown_isbn_is_none() {
    let server = MockServer::start().await;
    Mock::given(path("/isbn/0141439475.json"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    let p = ol(&server).await;
    assert!(p.lookup_isbn("0-14-143947-5").await.unwrap().is_none());
}

#[tokio::test]
async fn openlibrary_missing_author_record_keeps_the_book() {
    let server = MockServer::start().await;
    Mock::given(path("/isbn/9780141439471.json"))
        .respond_with(ok("openlibrary/isbn_edition.json"))
        .mount(&server)
        .await;
    Mock::given(path("/authors/OL25342A.json"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let c = ol(&server)
        .await
        .lookup_isbn("9780141439471")
        .await
        .unwrap()
        .unwrap();
    assert!(c.authors.is_empty());
    assert_eq!(c.title, "Frankenstein");
}

#[tokio::test]
async fn openlibrary_rejects_an_invalid_isbn_without_a_request() {
    let server = MockServer::start().await; // no mocks: any request would 404 and fail the call differently
    let err = ol(&server)
        .await
        .lookup_isbn("9780141439472")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn openlibrary_search() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/search.json"))
        .and(query_param("title", "Frankenstein"))
        .and(query_param("author", "Mary Shelley"))
        .and(query_param("limit", "10"))
        .respond_with(ok("openlibrary/search.json"))
        .expect(1)
        .mount(&server)
        .await;
    let q = Query::new("Frankenstein", Kind::Ebook).author("Mary Shelley");
    let found = ol(&server).await.search(&q).await.unwrap();
    assert_eq!(found.len(), 3);
    let first = &found[0];
    assert_eq!(first.external_id, "OL450063W");
    assert_eq!(first.title, "Frankenstein; or, The Modern Prometheus");
    assert_eq!(first.authors, ["Mary Shelley"]);
    assert_eq!(first.published_year, Some(1818));
    assert_eq!(
        first.cover_urls[0],
        "https://covers.openlibrary.org/b/id/12356249-L.jpg"
    );
    assert_eq!(first.isbn13, None, "a work hit is not one edition");
    assert_eq!(first.raw["key"], "/works/OL450063W");
    // and scoring ranks the right one first
    let best = metadata::rank(&q, found).remove(0);
    assert!(best.0 > 0.95, "{}", best.0);
}

#[tokio::test]
async fn openlibrary_search_rejects_an_empty_title() {
    let server = MockServer::start().await;
    let err = ol(&server)
        .await
        .search(&Query::new("  ", Kind::Ebook))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)));
}

#[tokio::test]
async fn openlibrary_asin_lookup_is_unsupported() {
    let server = MockServer::start().await;
    let err = ol(&server)
        .await
        .lookup_asin("B00FQRCM9O")
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::Unsupported {
                provider: "openlibrary",
                ..
            }
        ),
        "{err:?}"
    );
}

#[tokio::test]
async fn errors_map_429_5xx_and_garbage() {
    let server = MockServer::start().await;
    Mock::given(path("/isbn/9780141439471.json"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "30"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/isbn/9780141439471.json"))
        .respond_with(ResponseTemplate::new(503).set_body_string("down for maintenance"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/isbn/9780141439471.json"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>not json</html>"))
        .mount(&server)
        .await;
    let p = ol(&server).await;

    let e = p.lookup_isbn("9780141439471").await.unwrap_err();
    assert!(
        matches!(e, Error::RateLimited { retry_after: Some(d), .. } if d == Duration::from_secs(30)),
        "{e:?}"
    );
    assert!(e.is_retryable());

    let e = p.lookup_isbn("9780141439471").await.unwrap_err();
    assert!(
        matches!(
            e,
            Error::Http {
                status: Some(503),
                ..
            }
        ),
        "{e:?}"
    );
    assert!(e.is_retryable());

    let e = p.lookup_isbn("9780141439471").await.unwrap_err();
    assert!(matches!(e, Error::Parse { .. }), "{e:?}");
    assert!(!e.is_retryable());
}

#[tokio::test]
async fn connection_failure_is_an_http_error() {
    // Nothing listens here.
    let p = OpenLibrary::new()
        .unwrap()
        .with_base_url("http://127.0.0.1:9")
        .with_quota(fast());
    let e = p.lookup_isbn("9780141439471").await.unwrap_err();
    assert!(matches!(e, Error::Http { status: None, .. }), "{e:?}");
}

#[tokio::test]
async fn the_rate_limiter_spaces_requests() {
    let server = MockServer::start().await;
    Mock::given(path("/search.json"))
        .respond_with(ok("openlibrary/search.json"))
        .mount(&server)
        .await;
    // 5 requests per second, burst 1: the 3 calls need at least 2 x 200 ms.
    let quota = Quota::per_second(5.try_into().unwrap()).allow_burst(1.try_into().unwrap());
    let p = OpenLibrary::new()
        .unwrap()
        .with_base_url(server.uri())
        .with_quota(quota);
    let t = std::time::Instant::now();
    for _ in 0..3 {
        p.search(&Query::new("Frankenstein", Kind::Ebook))
            .await
            .unwrap();
    }
    assert!(
        t.elapsed() >= Duration::from_millis(380),
        "{:?}",
        t.elapsed()
    );
}

// ---------------------------------------------------------------- Google Books

fn gb(server: &MockServer, key: Option<&str>) -> GoogleBooks {
    GoogleBooks::new(key.map(str::to_string))
        .unwrap()
        .with_base_url(server.uri())
        .with_quota(fast())
}

#[tokio::test]
async fn googlebooks_lookup_isbn_prefers_the_volume_with_that_isbn() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/volumes"))
        .and(query_param("q", "isbn:9780141439471"))
        .and(header("user-agent", USER_AGENT))
        .respond_with(ok("googlebooks/isbn.json"))
        .expect(1)
        .mount(&server)
        .await;
    let c = gb(&server, None)
        .lookup_isbn("978-0-14-143947-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.external_id, "fixture-frankenstein");
    assert_eq!(c.title, "Frankenstein");
    assert_eq!(c.subtitle.as_deref(), Some("Or, The Modern Prometheus"));
    assert_eq!(c.authors, ["Mary Wollstonecraft Shelley"]);
    assert_eq!(c.isbn13.as_deref(), Some("9780141439471"));
    assert_eq!(c.isbn10.as_deref(), Some("0141439475"));
    assert_eq!(c.published_year, Some(2003));
    assert_eq!(c.page_count, Some(273));
    assert_eq!(c.language.as_deref(), Some("en"));
    assert_eq!(
        c.description.as_deref(),
        Some(
            "Mary Shelley's Gothic novel of a scientist and the creature he made.\nThis edition includes an introduction & notes."
        )
    );
    assert_eq!(
        c.cover_urls,
        [
            "https://books.google.com/books/content?id=fixture-frankenstein&printsec=frontcover&img=1&zoom=1&source=gbs_api",
            "https://books.google.com/books/content?id=fixture-frankenstein&printsec=frontcover&img=1&zoom=5&source=gbs_api"
        ]
    );
    assert_eq!(c.raw["id"], "fixture-frankenstein");
}

#[tokio::test]
async fn googlebooks_sends_the_key_only_when_configured_and_never_prints_it() {
    let server = MockServer::start().await;
    Mock::given(path("/volumes"))
        .and(query_param("key", "SECRET-TEST-KEY"))
        .respond_with(ok("googlebooks/empty.json"))
        .expect(1)
        .mount(&server)
        .await;
    assert!(
        gb(&server, Some("SECRET-TEST-KEY"))
            .lookup_isbn("9780141439471")
            .await
            .unwrap()
            .is_none()
    );

    let anon = MockServer::start().await;
    Mock::given(path("/volumes"))
        .respond_with(ok("googlebooks/empty.json"))
        .mount(&anon)
        .await;
    gb(&anon, None).lookup_isbn("9780141439471").await.unwrap();
    assert!(
        !anon.received_requests().await.unwrap()[0]
            .url
            .query()
            .unwrap()
            .contains("key=")
    );

    // A transport error must not leak the key through the URL.
    let p = GoogleBooks::new(Some("SECRET-TEST-KEY".into()))
        .unwrap()
        .with_base_url("http://127.0.0.1:9")
        .with_quota(fast());
    let e = p.lookup_isbn("9780141439471").await.unwrap_err();
    assert!(!format!("{e} {e:?}").contains("SECRET-TEST-KEY"));
}

#[tokio::test]
async fn googlebooks_search_builds_the_intitle_inauthor_query() {
    let server = MockServer::start().await;
    Mock::given(path("/volumes"))
        .and(query_param(
            "q",
            "intitle:\"Frankenstein\" inauthor:\"Mary Shelley\"",
        ))
        .and(query_param("maxResults", "10"))
        .respond_with(ok("googlebooks/search.json"))
        .expect(1)
        .mount(&server)
        .await;
    let q = Query::new("Frankenstein", Kind::Ebook).author("Mary Shelley");
    let found = gb(&server, None).search(&q).await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1].external_id, "fixture-search-2");
    assert_eq!(found[1].authors, ["Mary Shelley", "Maurice Hindle"]);
    assert_eq!(found[1].published_year, Some(1818));
    assert_eq!(found[1].language.as_deref(), Some("fr"));
    assert_eq!(found[1].page_count, None, "pageCount 0 means unknown");
    assert!(found[1].cover_urls.is_empty());
}

#[tokio::test]
async fn googlebooks_no_results_is_empty_not_an_error() {
    let server = MockServer::start().await;
    Mock::given(path("/volumes"))
        .respond_with(ok("googlebooks/empty.json"))
        .mount(&server)
        .await;
    let p = gb(&server, None);
    assert!(
        p.search(&Query::new("zzzz", Kind::Ebook))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(p.lookup_isbn("9780141439471").await.unwrap().is_none());
}

#[tokio::test]
async fn googlebooks_real_429_body_is_rate_limited() {
    let server = MockServer::start().await;
    Mock::given(path("/volumes"))
        .respond_with(ResponseTemplate::new(429).set_body_json(data("googlebooks/error_429.json")))
        .mount(&server)
        .await;
    let e = gb(&server, None)
        .lookup_isbn("9780141439471")
        .await
        .unwrap_err();
    assert!(
        matches!(
            e,
            Error::RateLimited {
                provider: "googlebooks",
                ..
            }
        ),
        "{e:?}"
    );
}

#[tokio::test]
async fn googlebooks_403_quota_is_rate_limited_but_other_403_is_auth() {
    let server = MockServer::start().await;
    Mock::given(path("/volumes"))
        .and(query_param("q", "isbn:9780141439471"))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_string(r#"{"error":{"errors":[{"reason":"dailyLimitExceeded"}]}}"#),
        )
        .mount(&server)
        .await;
    Mock::given(path("/volumes"))
        .and(query_param("q", "isbn:9780306406157"))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_string(r#"{"error":{"errors":[{"reason":"keyInvalid"}]}}"#),
        )
        .mount(&server)
        .await;
    let p = gb(&server, None);
    assert!(matches!(
        p.lookup_isbn("9780141439471").await.unwrap_err(),
        Error::RateLimited { .. }
    ));
    assert!(matches!(
        p.lookup_isbn("9780306406157").await.unwrap_err(),
        Error::Auth { .. }
    ));
}

// ---------------------------------------------------------------- Audnexus

fn an(server: &MockServer) -> Audnexus {
    Audnexus::new()
        .unwrap()
        .with_base_url(server.uri())
        .with_quota(fast())
}

#[tokio::test]
async fn audnexus_lookup_asin() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/books/B00FQRCM9O"))
        .and(header("user-agent", USER_AGENT))
        .respond_with(ok("audnexus/book.json"))
        .expect(1)
        .mount(&server)
        .await;
    let c = an(&server)
        .lookup_asin("B00FQRCM9O")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.provider, "audnexus");
    assert_eq!(c.external_id, "B00FQRCM9O");
    assert_eq!(c.asin.as_deref(), Some("B00FQRCM9O"));
    assert_eq!(c.title, "Frankenstein");
    assert_eq!(c.authors, ["Mary Shelley"]);
    assert_eq!(c.narrators, ["Dan Stevens"]);
    assert_eq!(c.language.as_deref(), Some("en"));
    assert_eq!(c.published_year, Some(2013));
    assert_eq!(c.isbn13.as_deref(), Some("9781603932905"));
    assert_eq!(c.duration_secs, Some(515 * 60));
    assert_eq!(
        c.cover_urls,
        ["https://m.media-amazon.com/images/I/815sLi+gYLL.jpg"]
    );
    assert!(
        c.description
            .as_deref()
            .unwrap()
            .contains("Audie Award Finalist")
    );
    assert!(!c.description.as_deref().unwrap().contains('<'));
    assert_eq!(c.series, None);
    assert_eq!(c.raw["asin"], "B00FQRCM9O");
}

#[tokio::test]
async fn audnexus_series_and_region() {
    let server = MockServer::start().await;
    Mock::given(path("/books/B017V4IM1G"))
        .and(query_param("region", "uk"))
        .respond_with(ok("audnexus/book_series.json"))
        .expect(1)
        .mount(&server)
        .await;
    let c = an(&server)
        .with_region("uk")
        .lookup_asin("B017V4IM1G")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.series.as_deref(), Some("Harry Potter"));
    assert_eq!(c.series_index, Some(1.0));
    assert_eq!(c.narrators, ["Jim Dale"]);
}

#[tokio::test]
async fn audnexus_series_position_variants() {
    let server = MockServer::start().await;
    for (asin, pos, want) in [
        ("B000000001", "2.5", Some(2.5)),
        ("B000000002", "1-3", Some(1.0)),
        ("B000000003", "", None),
    ] {
        let mut book = data("audnexus/book_series.json");
        book["asin"] = json!(asin);
        book["seriesPrimary"]["position"] = json!(pos);
        Mock::given(path(format!("/books/{asin}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(book))
            .mount(&server)
            .await;
        let c = an(&server).lookup_asin(asin).await.unwrap().unwrap();
        assert_eq!(c.series_index, want, "{pos:?}");
    }
}

#[tokio::test]
async fn audnexus_not_found_variants_are_none() {
    let server = MockServer::start().await;
    Mock::given(path("/books/B000000404"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"error":{"code":"NOT_FOUND"}})),
        )
        .mount(&server)
        .await;
    // Audnexus passes an Audible 404 through as a 500 with this message.
    Mock::given(path("/books/B000000500"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({"statusCode":500,"error":"Internal Server Error","message":"An error occured while fetching data from Audible API. Response: 404, ASIN: B000000500"})))
        .mount(&server)
        .await;
    // Audible's own 503 is a real failure.
    Mock::given(path("/books/B000000503"))
        .respond_with(
            ResponseTemplate::new(500)
                .set_body_json(json!({"message":"... Response: 503, ASIN: B000000503"})),
        )
        .mount(&server)
        .await;
    let p = an(&server);
    assert!(p.lookup_asin("B000000404").await.unwrap().is_none());
    assert!(p.lookup_asin("B000000500").await.unwrap().is_none());
    assert!(matches!(
        p.lookup_asin("B000000503").await.unwrap_err(),
        Error::Http {
            status: Some(500),
            ..
        }
    ));
}

#[tokio::test]
async fn audnexus_validates_asin_and_rejects_isbn_and_search() {
    let server = MockServer::start().await;
    let p = an(&server);
    assert!(matches!(
        p.lookup_asin("not-an-asin").await.unwrap_err(),
        Error::InvalidInput(_)
    ));
    assert!(matches!(
        p.lookup_isbn("9780141439471").await.unwrap_err(),
        Error::Unsupported { .. }
    ));
    assert!(matches!(
        p.search(&Query::new("x", Kind::Audiobook))
            .await
            .unwrap_err(),
        Error::Unsupported { .. }
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn audnexus_chapters() {
    let server = MockServer::start().await;
    Mock::given(path("/books/B00FQRCM9O/chapters"))
        .respond_with(ok("audnexus/chapters.json"))
        .expect(1)
        .mount(&server)
        .await;
    let list = an(&server).chapters("B00FQRCM9O").await.unwrap().unwrap();
    assert!(list.runtime_ms.is_some_and(|ms| ms > 0));
    let ch = list.chapters;
    assert_eq!(ch.len(), 6);
    assert_eq!(ch[0].title, "Opening Credits");
    assert_eq!((ch[0].start_ms, ch[0].length_ms), (0, 25920));
    assert_eq!(ch[3].title, "Letter 1");
    assert_eq!(ch[3].start_ms, 46198);
}

// ---------------------------------------------------------------- Hardcover

fn hc(server: &MockServer) -> Hardcover {
    Hardcover::new("test-token-123")
        .unwrap()
        .with_base_url(format!("{}/v1/graphql", server.uri()))
        .with_quota(fast())
}

#[tokio::test]
async fn hardcover_lookup_isbn() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/graphql"))
        .and(header("authorization", "Bearer test-token-123"))
        .and(header("user-agent", USER_AGENT))
        .and(body_partial_json(
            json!({"variables": {"where": {"isbn_13": {"_eq": "9780141439471"}}}}),
        ))
        .respond_with(ok("hardcover/edition_isbn.json"))
        .expect(1)
        .mount(&server)
        .await;
    let c = hc(&server)
        .lookup_isbn("978-0-14-143947-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.provider, "hardcover");
    assert_eq!(c.external_id, "10001");
    assert_eq!(c.title, "Frankenstein");
    assert_eq!(
        c.subtitle.as_deref(),
        Some("Or, The Modern Prometheus"),
        "falls back to the book's subtitle"
    );
    assert_eq!(c.authors, ["Mary Shelley"], "editors are not authors");
    assert!(c.narrators.is_empty());
    assert_eq!(c.isbn13.as_deref(), Some("9780141439471"));
    assert_eq!(c.isbn10.as_deref(), Some("0141439475"));
    assert_eq!(c.page_count, Some(273));
    assert_eq!(c.published_year, Some(1818));
    assert_eq!(c.language.as_deref(), Some("en"));
    assert_eq!(c.series, None);
    assert_eq!(c.cover_urls.len(), 2);
    assert_eq!(c.raw["id"], 30000001);
}

#[tokio::test]
async fn hardcover_isbn10_uses_the_isbn_10_column() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_partial_json(
            json!({"variables": {"where": {"isbn_10": {"_eq": "0141439475"}}}}),
        ))
        .respond_with(ok("hardcover/edition_none.json"))
        .expect(1)
        .mount(&server)
        .await;
    assert!(
        hc(&server)
            .lookup_isbn("0141439475")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn hardcover_lookup_asin_gets_narrator_duration_and_series() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_partial_json(
            json!({"variables": {"where": {"asin": {"_eq": "B00FIXTURE"}}}}),
        ))
        .respond_with(ok("hardcover/edition_asin.json"))
        .expect(1)
        .mount(&server)
        .await;
    let c = hc(&server)
        .lookup_asin("B00FIXTURE")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.authors, ["Jane Writer"]);
    assert_eq!(c.narrators, ["Sam Voice"]);
    assert_eq!(c.duration_secs, Some(30900));
    assert_eq!(c.asin.as_deref(), Some("B00FIXTURE"));
    assert_eq!(
        c.series.as_deref(),
        Some("Fixture Saga"),
        "the series with a position wins"
    );
    assert_eq!(c.series_index, Some(2.5));
    assert_eq!(c.published_year, Some(2012));
    assert_eq!(
        c.cover_urls,
        ["https://assets.hardcover.app/books/10002/fixture.jpg"]
    );
}

#[tokio::test]
async fn hardcover_search() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_partial_json(
            json!({"variables": {"q": "Frankenstein Mary Shelley", "per_page": 10}}),
        ))
        .respond_with(ok("hardcover/search.json"))
        .expect(1)
        .mount(&server)
        .await;
    let q = Query::new("Frankenstein", Kind::Ebook).author("Mary Shelley");
    let found = hc(&server).search(&q).await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].external_id, "10001");
    assert_eq!(found[0].authors, ["Mary Shelley"]);
    assert_eq!(found[0].published_year, Some(1818));
    assert_eq!(found[0].isbn13, None);
    assert_eq!(found[1].series.as_deref(), Some("Fixture Saga"));
    assert_eq!(found[1].series_index, Some(2.0));
    assert_eq!(found[1].raw["slug"], "fixture-saga-part-two");
}

#[tokio::test]
async fn hardcover_search_accepts_results_as_a_json_string() {
    let server = MockServer::start().await;
    let mut body = data("hardcover/search.json");
    let results = body["data"]["search"]["results"].to_string();
    body["data"]["search"]["results"] = json!(results);
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;
    assert_eq!(
        hc(&server)
            .search(&Query::new("Frankenstein", Kind::Ebook))
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn hardcover_errors() {
    let server = MockServer::start().await;
    Mock::given(path("/v1/graphql"))
        .and(body_partial_json(
            json!({"variables": {"where": {"isbn_13": {"_eq": "9780141439471"}}}}),
        ))
        .respond_with(ok("hardcover/error_graphql.json"))
        .mount(&server)
        .await;
    Mock::given(path("/v1/graphql"))
        .and(body_partial_json(
            json!({"variables": {"where": {"isbn_13": {"_eq": "9780306406157"}}}}),
        ))
        .respond_with(ResponseTemplate::new(401).set_body_json(data("hardcover/error_401.json")))
        .mount(&server)
        .await;
    Mock::given(path("/v1/graphql"))
        .and(body_partial_json(
            json!({"variables": {"where": {"isbn_13": {"_eq": "9791090636071"}}}}),
        ))
        .respond_with(
            ResponseTemplate::new(429)
                .set_body_json(json!({"error": "Too Many Requests", "message": "try again later"})),
        )
        .mount(&server)
        .await;
    let p = hc(&server);
    let e = p.lookup_isbn("9780141439471").await.unwrap_err();
    assert!(
        matches!(&e, Error::Api { message, .. } if message.contains("not found in type")),
        "{e:?}"
    );
    let e = p.lookup_isbn("9780306406157").await.unwrap_err();
    assert!(matches!(e, Error::Auth { .. }), "{e:?}");
    let e = p.lookup_isbn("9791090636071").await.unwrap_err();
    assert!(matches!(e, Error::RateLimited { .. }), "{e:?}");
}

#[tokio::test]
async fn hardcover_token_forms() {
    let server = MockServer::start().await;
    Mock::given(header("authorization", "Bearer abc"))
        .respond_with(ok("hardcover/edition_none.json"))
        .expect(2)
        .mount(&server)
        .await;
    for token in ["abc", "Bearer abc"] {
        let p = Hardcover::new(token)
            .unwrap()
            .with_base_url(server.uri())
            .with_quota(fast());
        assert!(p.lookup_isbn("9780141439471").await.unwrap().is_none());
    }
    assert!(matches!(
        Hardcover::new("  ").err(),
        Some(Error::InvalidInput(_))
    ));
}

#[tokio::test]
async fn every_request_has_a_user_agent_and_no_cookie_or_referer() {
    let server = MockServer::start().await;
    Mock::given(header_exists("user-agent"))
        .respond_with(ok("audnexus/book.json"))
        .mount(&server)
        .await;
    an(&server).lookup_asin("B00FQRCM9O").await.unwrap();
    let req = &server.received_requests().await.unwrap()[0];
    assert_eq!(
        req.headers.get("user-agent").unwrap().to_str().unwrap(),
        USER_AGENT
    );
    assert!(req.headers.get("cookie").is_none());
    assert!(req.headers.get("referer").is_none());
}

// ------------------------------------------------------------- Body size and redirects

fn redirect_to(location: &str) -> ResponseTemplate {
    ResponseTemplate::new(302).insert_header("location", location)
}

#[tokio::test]
async fn an_answer_over_4_mib_is_not_read() {
    let server = MockServer::start().await;
    let huge = format!(
        "{{\"docs\":[], \"pad\":\"{}\"}}",
        "x".repeat(4 * 1024 * 1024)
    );
    Mock::given(method("GET"))
        .and(path("/search.json"))
        .respond_with(ResponseTemplate::new(200).set_body_string(huge))
        .mount(&server)
        .await;
    let err = ol(&server)
        .await
        .search(&Query::new("Dune", Kind::Ebook))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Parse { .. }), "{err:?}");
    assert!(err.to_string().contains("over 4194304 bytes"), "{err}");

    // An error status keeps its meaning however long its body is.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429).set_body_string("x".repeat(5 * 1024 * 1024)))
        .mount(&server)
        .await;
    let err = ol(&server)
        .await
        .search(&Query::new("Dune", Kind::Ebook))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::RateLimited { .. }), "{err:?}");
}

#[tokio::test]
async fn open_library_follows_a_redirect_within_its_own_origin_only() {
    let other = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"key": "/books/OL1M", "title": "Elsewhere"})),
        )
        .expect(0)
        .mount(&other)
        .await;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/isbn/9780140328721.json"))
        .respond_with(redirect_to("/books/OL7353617M.json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/books/OL7353617M.json"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"key": "/books/OL7353617M", "title": "Fantastic Mr Fox"})),
        )
        .mount(&server)
        .await;
    let found = ol(&server)
        .await
        .lookup_isbn("9780140328721")
        .await
        .unwrap();
    assert_eq!(found.unwrap().title, "Fantastic Mr Fox");

    // Another host or port (here: the other server) is not contacted.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(redirect_to(&format!("{}/books/OL1M.json", other.uri())))
        .mount(&server)
        .await;
    let err = ol(&server)
        .await
        .lookup_isbn("9780140328721")
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::Http {
                status: Some(302),
                ..
            }
        ),
        "{err:?}"
    );
}

#[tokio::test]
async fn the_other_providers_follow_no_redirect() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/elsewhere"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"items": []})))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(wiremock::matchers::any())
        .respond_with(redirect_to("/elsewhere"))
        .with_priority(10)
        .mount(&server)
        .await;
    let providers: Vec<Box<dyn MetadataProvider>> = vec![
        Box::new(
            GoogleBooks::new(None)
                .unwrap()
                .with_base_url(server.uri())
                .with_quota(fast()),
        ),
        Box::new(
            Audnexus::new()
                .unwrap()
                .with_base_url(server.uri())
                .with_quota(fast()),
        ),
        Box::new(
            Hardcover::new("token")
                .unwrap()
                .with_base_url(server.uri())
                .with_quota(fast()),
        ),
    ];
    for provider in providers {
        let err = match provider.lookup_asin("B002V1A0WE").await {
            Err(Error::Unsupported { .. }) => provider
                .search(&Query::new("Dune", Kind::Ebook))
                .await
                .unwrap_err(),
            other => other.unwrap_err(),
        };
        assert!(
            matches!(
                err,
                Error::Http {
                    status: Some(302),
                    ..
                }
            ),
            "{}: {err:?}",
            provider.name()
        );
    }
}

/// Answer the two questions of a similar-books fetch.
async fn similar_server(ids: Value, books: Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_partial_json(json!({"variables": {"id": 1}})))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({"data": {"books": [{"id": 1, "cached_similar_book_ids": ids}]}}),
            ),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {"books": books}})))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn hardcover_similar_books_keep_the_order_of_the_list() {
    let long = format!("<p>{}</p>", "word ".repeat(900));
    let server = similar_server(
        json!([3, 1, 2, 3, 4]),
        json!([
            {"id": 2, "slug": "two", "title": "Two"},
            {"id": 4, "slug": "no/link", "title": "Four"},
            {"id": 3, "slug": "three", "title": "Three", "release_year": 1999, "description": long,
             "image": {"url": "https://example.org/3.jpg"},
             "contributions": [{"contribution": null, "author": {"name": "Ann"}},
                               {"contribution": "Translator", "author": {"name": "Tom"}}],
             "featured_book_series": {"position": 2.0, "series": {"name": "Saga"}},
             "default_physical_edition": {"isbn_10": "0141439475", "isbn_13": null, "asin": null},
             "default_audio_edition": {"asin": "B00FIXTURE"}},
        ]),
    )
    .await;
    let list = hc(&server).similar_books(1).await.unwrap().unwrap();
    // The book itself and repeats are left out; a book without a usable page is not described.
    assert_eq!(list.ids, [3, 2, 4]);
    let got: Vec<i64> = list.books.iter().map(|b| b.id).collect();
    assert_eq!(got, [3, 2]);
    let three = &list.books[0];
    assert_eq!(three.authors, ["Ann"]);
    assert_eq!(three.published_year, Some(1999));
    assert_eq!(three.isbns, ["9780141439471"]);
    assert_eq!(three.asins, ["B00FIXTURE"]);
    assert_eq!(
        (three.series.as_deref(), three.series_index),
        (Some("Saga"), Some(2.0))
    );
    let description = three.description.as_deref().unwrap();
    assert!(
        description.len() <= 4000 && description.ends_with("word"),
        "{description:?}"
    );

    // Only ids are sent.
    let sent: Vec<Value> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| serde_json::from_slice::<Value>(&r.body).unwrap()["variables"].clone())
        .collect();
    assert_eq!(sent, [json!({"id": 1}), json!({"ids": [3, 2, 4]})]);
}

#[tokio::test]
async fn hardcover_similar_books_missing_unknown_and_errors() {
    for none in [json!(null), json!([])] {
        let server = similar_server(none, json!([])).await;
        let list = hc(&server).similar_books(1).await.unwrap().unwrap();
        assert!(list.ids.is_empty() && list.books.is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": {"books": []}})))
        .mount(&server)
        .await;
    assert!(hc(&server).similar_books(9).await.unwrap().is_none());

    for response in [
        ResponseTemplate::new(503),
        ResponseTemplate::new(200).set_body_json(json!({"errors": [{"message": "no"}]})),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(response)
            .mount(&server)
            .await;
        assert!(hc(&server).similar_books(1).await.is_err());
    }
}

// ---------------------------------------------------------------- AniList

mod anilist_provider {
    use std::time::Duration;

    use metadata::providers::anilist::{AniList, recommendations, rules_entry};
    use metadata::{Error, USER_AGENT};
    use serde_json::{Value, json};
    use wiremock::matchers::{body_partial_json, header, method};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::fast;

    fn provider(server: &MockServer) -> AniList {
        AniList::new()
            .unwrap()
            .with_base_url(server.uri())
            .with_quota(fast())
    }

    fn page(media: Value) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({"data": {"Page": {"media": media}}}))
    }

    fn entry() -> Value {
        json!({
            "id": 30002, "format": "MANGA", "isAdult": false,
            "title": {"romaji": "Beruseruku", "english": "Berserk", "native": "ベルセルク"},
            "synonyms": ["Berserk Max"],
            "description": "Dark.<br>\n(Source: x)",
            "genres": ["Action", "Fantasy"],
            "tags": [
                {"name": "Seinen", "rank": 90, "isGeneralSpoiler": false, "isMediaSpoiler": false},
                {"name": "Weak", "rank": 59, "isGeneralSpoiler": false, "isMediaSpoiler": false},
                {"name": "Spoiler", "rank": 90, "isGeneralSpoiler": false, "isMediaSpoiler": true}
            ],
            "staff": {"edges": [
                {"role": "Art", "node": {"name": {"full": "An Artist"}}},
                {"role": "Translator (English)", "node": {"name": {"full": "A Translator"}}},
                {"role": "Story (vols 1-3)", "node": {"name": {"full": "A Writer"}}}
            ]},
            "startDate": {"year": 1989}, "volumes": null, "chapters": null,
            "siteUrl": "https://anilist.co/manga/30002",
            "coverImage": {"extraLarge": "https://s4.anilist.co/a.jpg", "large": "https://s4.anilist.co/b.jpg"},
            "recommendations": {"nodes": [
                {"rating": 10, "mediaRecommendation": {"id": 2, "type": "MANGA", "format": "MANGA",
                    "isAdult": false, "title": {"romaji": "Vagabond"},
                    "siteUrl": "https://anilist.co/manga/2"}},
                {"rating": 9, "mediaRecommendation": {"id": 3, "type": "MANGA", "format": "MANGA",
                    "isAdult": true, "title": {"romaji": "Adult"},
                    "siteUrl": "https://anilist.co/manga/3"}},
                {"rating": 8, "mediaRecommendation": {"id": 4, "type": "ANIME", "format": "TV",
                    "isAdult": false, "title": {"romaji": "An anime"},
                    "siteUrl": "https://anilist.co/anime/4"}},
                {"rating": 7, "mediaRecommendation": null}
            ]}
        })
    }

    #[tokio::test]
    async fn a_search_sends_only_the_title_and_reads_the_entry() {
        let server = MockServer::start().await;
        let novel = json!({"id": 1, "format": "NOVEL", "title": {"romaji": "Berserk"}});
        Mock::given(method("POST"))
            .and(header("user-agent", USER_AGENT))
            .and(body_partial_json(
                json!({"variables": {"search": "Berserk", "perPage": 10}}),
            ))
            .respond_with(page(json!([entry(), novel])))
            .expect(1)
            .mount(&server)
            .await;
        let found = provider(&server).search("Berserk").await.unwrap();
        assert_eq!(found.len(), 1, "a novel is not a comic");
        let c = &found[0];
        assert_eq!(
            (c.provider.as_str(), c.external_id.as_str()),
            ("anilist", "30002")
        );
        assert_eq!(c.title, "Berserk");
        assert_eq!(c.authors, ["A Writer", "An Artist"]);
        assert_eq!(c.description.as_deref(), Some("Dark."));
        assert_eq!(c.genres, ["Action", "Fantasy"]);
        assert_eq!(c.tags, ["Seinen"]);
        assert_eq!(c.published_year, Some(1989));
        assert_eq!(c.cover_urls.len(), 2);
        assert_eq!(
            rules_entry(c).titles,
            ["Beruseruku", "Berserk", "ベルセルク"]
        );
        let recommended = recommendations(c);
        assert_eq!(recommended.len(), 1);
        assert_eq!(recommended[0].title, "Vagabond");
        let sent = &server.received_requests().await.unwrap()[0];
        let body: Value = serde_json::from_slice(&sent.body).unwrap();
        assert_eq!(
            body["variables"],
            json!({"search": "Berserk", "perPage": 10})
        );
    }

    /// The wait a refused call asks for; the next call must not be sent.
    async fn refused(response: ResponseTemplate) -> Duration {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(response)
            .expect(1)
            .mount(&server)
            .await;
        let anilist = provider(&server);
        let _ = anilist.search("a").await;
        match anilist.search("b").await {
            Err(Error::RateLimited { retry_after, .. }) => retry_after.unwrap(),
            other => panic!("not held back: {other:?}"),
        }
    }

    #[tokio::test]
    async fn retry_after_403_and_a_spent_quota_are_waited_out() {
        let wait = refused(ResponseTemplate::new(429).insert_header("retry-after", "30")).await;
        assert!(
            wait > Duration::from_secs(25) && wait <= Duration::from_secs(30),
            "{wait:?}"
        );
        let wait = refused(ResponseTemplate::new(403)).await;
        assert!(
            wait > Duration::from_secs(3590),
            "off for an hour: {wait:?}"
        );
        let wait = refused(page(json!([])).insert_header("x-ratelimit-remaining", "0")).await;
        assert!(wait > Duration::from_secs(50), "{wait:?}");
    }
}
