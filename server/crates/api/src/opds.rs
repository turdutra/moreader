//! OPDS 1.2 catalogue (Atom feeds) under `/opds`, for e-reader apps (KOReader, Moon+ Reader,
//! Librera, ...). OPDS 2.0 (JSON) is not offered.
//!
//! Sign-in is HTTP Basic with the username and an **app password** (purpose `opds` or `any`, see
//! [`crate::appauth`]); the account password and session tokens do not work here. Since apps
//! cannot use the cookie or bearer routes of `/api`, covers and downloads have their own
//! authenticated routes below `/opds` that share the code (and the `Range` support) of the REST
//! ones.
//!
//! | path | |
//! |---|---|
//! | `/opds` | start: navigation to the feeds below |
//! | `/opds/new` | recently added works (paged, `?page=N`) |
//! | `/opds/all` | every work by title (paged) |
//! | `/opds/authors`, `/opds/authors/{id}` | authors, then the works of one |
//! | `/opds/series`, `/opds/series/{id}` | series, then the works of one in reading order |
//! | `/opds/search?q=...`, `/opds/opensearch.xml` | search and its OpenSearch description |
//! | `/opds/works/{id}/cover[?size=thumb]` | cover image |
//! | `/opds/files/{id}/content` | the file (`Range`, `ETag`, ...) |
//!
//! Each entry has title, authors (narrators and translators as contributors), language, ISBN,
//! description (with the series), the cover and one acquisition link per present file with its
//! MIME type: EPUB `application/epub+zip`, PDF `application/pdf`. **Audiobooks** are offered too, as
//! one acquisition link per audio file (`audio/mpeg`, `audio/mp4`, ...) titled with the file name:
//! few OPDS apps play them, but some can download them. Works with no file on disk are left out.
//! Links are absolute (from the `Host` header) so that apps which do not resolve relative URLs work.

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use db::catalog::{self, WorkFile};
use db::works::WorkSummary;
use db::{ContributorRole, ItemKind};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;

use crate::appauth::OpdsUser;
use crate::covers::{CoverQuery, serve_cover};
use crate::error::{ApiError, ApiPath, ApiQuery};
use crate::files::{content_type_for, serve_item_file};
use crate::session::is_https;
use crate::state::{AppState, unix_now};

/// Entries per page.
const PAGE_SIZE: i64 = 50;
const MAX_QUERY_CHARS: usize = 200;

const NAV: &str = "application/atom+xml;profile=opds-catalog;kind=navigation";
const ACQ: &str = "application/atom+xml;profile=opds-catalog;kind=acquisition";
const REL_ACQ: &str = "http://opds-spec.org/acquisition";
const REL_IMAGE: &str = "http://opds-spec.org/image";
const REL_THUMB: &str = "http://opds-spec.org/image/thumbnail";
/// OPDS Page Streaming Extension: apps such as Panels and Chunky read a comic page by page.
const REL_PSE: &str = "http://vaemendis.net/opds-pse/stream";

/// Escape text for XML content and attribute values, dropping characters XML 1.0 cannot hold.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Unix seconds as an RFC 3339 UTC timestamp (the Atom `updated` format).
fn rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// `scheme://host`, or empty (root-relative links) when the request has no `Host`.
fn base_url(headers: &HeaderMap) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_graphic()));
    match host {
        Some(host) => format!(
            "{}://{host}",
            if is_https(headers) { "https" } else { "http" }
        ),
        None => String::new(),
    }
}

fn atom(content_type: &str, body: String) -> Response {
    let mut response = (StatusCode::OK, body).into_response();
    let headers = response.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&format!("{content_type}; charset=utf-8")) {
        headers.insert(header::CONTENT_TYPE, v);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    response
}

/// One feed under construction.
struct Feed<'a> {
    base: &'a str,
    id: String,
    title: String,
    /// Path (and query) of this feed.
    path: String,
    kind: &'static str,
    up: Option<&'a str>,
    updated: i64,
    /// `(page, total entries)` for the paging links and the OpenSearch counters.
    paging: Option<(i64, i64)>,
    /// The query of the page links other than `page` (e.g. `q=dune`), already encoded.
    extra_query: String,
    entries: String,
}

impl<'a> Feed<'a> {
    fn new(base: &'a str, id: &str, title: &str, path: &str, kind: &'static str) -> Self {
        Self {
            base,
            id: format!("urn:moreader:opds:{id}"),
            title: title.to_owned(),
            path: path.to_owned(),
            kind,
            up: Some("/opds"),
            updated: unix_now(),
            paging: None,
            extra_query: String::new(),
            entries: String::new(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn page_path(&self, page: i64) -> String {
        let sep = if self.extra_query.is_empty() { "" } else { "&" };
        format!("{}?{}{sep}page={page}", self.path, self.extra_query)
    }

    fn render(self) -> Response {
        let mut x = String::with_capacity(4096 + self.entries.len());
        x.push_str(concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<feed xmlns=\"http://www.w3.org/2005/Atom\" xmlns:dc=\"http://purl.org/dc/terms/\" ",
            "xmlns:opds=\"http://opds-spec.org/2010/catalog\" ",
            "xmlns:pse=\"http://vaemendis.net/opds-pse/ns\" ",
            "xmlns:opensearch=\"http://a9.com/-/spec/opensearch/1.1/\">\n"
        ));
        x.push_str(&format!(
            "<id>{}</id>\n<title>{}</title>\n",
            esc(&self.id),
            esc(&self.title)
        ));
        x.push_str(&format!("<updated>{}</updated>\n", rfc3339(self.updated)));
        x.push_str("<author><name>moreader</name></author>\n");
        let link = |rel: &str, ty: &str, href: &str| {
            format!(
                "<link rel=\"{rel}\" type=\"{}\" href=\"{}\"/>\n",
                esc(ty),
                esc(href)
            )
        };
        let self_path = match self.paging {
            Some((page, _)) => self.page_path(page),
            None => self.path.clone(),
        };
        x.push_str(&link("self", self.kind, &self.url(&self_path)));
        x.push_str(&link("start", NAV, &self.url("/opds")));
        if let Some(up) = self.up {
            x.push_str(&link("up", NAV, &self.url(up)));
        }
        x.push_str(&link(
            "search",
            "application/opensearchdescription+xml",
            &self.url("/opds/opensearch.xml"),
        ));
        x.push_str(&link(
            "search",
            "application/atom+xml",
            &self.url("/opds/search?q={searchTerms}"),
        ));
        if let Some((page, total)) = self.paging {
            let last = ((total + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
            x.push_str(&format!(
                "<opensearch:totalResults>{total}</opensearch:totalResults>\n\
                 <opensearch:itemsPerPage>{PAGE_SIZE}</opensearch:itemsPerPage>\n\
                 <opensearch:startIndex>{}</opensearch:startIndex>\n",
                (page - 1).saturating_mul(PAGE_SIZE).saturating_add(1)
            ));
            x.push_str(&link("first", self.kind, &self.url(&self.page_path(1))));
            if page > 1 {
                x.push_str(&link(
                    "previous",
                    self.kind,
                    &self.url(&self.page_path(page - 1)),
                ));
            }
            if page < last {
                x.push_str(&link(
                    "next",
                    self.kind,
                    &self.url(&self.page_path(page + 1)),
                ));
            }
            x.push_str(&link("last", self.kind, &self.url(&self.page_path(last))));
        }
        x.push_str(&self.entries);
        x.push_str("</feed>\n");
        atom(self.kind, x)
    }
}

fn nav_entry(base: &str, id: &str, title: &str, content: &str, href: &str, kind: &str) -> String {
    format!(
        "<entry>\n<title>{}</title>\n<id>urn:moreader:opds:{}</id>\n<updated>{}</updated>\n\
         <content type=\"text\">{}</content>\n\
         <link rel=\"subsection\" type=\"{}\" href=\"{}{}\"/>\n</entry>\n",
        esc(title),
        esc(id),
        rfc3339(unix_now()),
        esc(content),
        esc(kind),
        esc(base),
        esc(href),
    )
}

fn series_label(name: &str, index: Option<f64>) -> String {
    match index {
        Some(i) if i.fract() == 0.0 => format!("{name} #{i:.0}"),
        Some(i) => format!("{name} #{i}"),
        None => name.to_owned(),
    }
}

fn work_entry(base: &str, work: &WorkSummary, files: &[&WorkFile], describe: bool) -> String {
    let w = &work.work;
    let mut x = String::new();
    let title = match &w.subtitle {
        Some(sub) if !sub.is_empty() => format!("{}: {sub}", w.title),
        _ => w.title.clone(),
    };
    x.push_str(&format!(
        "<entry>\n<title>{}</title>\n<id>urn:moreader:work:{}</id>\n<updated>{}</updated>\n",
        esc(&title),
        w.id,
        rfc3339(w.updated_at)
    ));
    for c in &work.authors {
        let tag = if c.role == ContributorRole::Author {
            "author"
        } else {
            "contributor"
        };
        let name = match c.role {
            ContributorRole::Author => c.name.clone(),
            ContributorRole::Narrator => format!("{} (narrator)", c.name),
            ContributorRole::Translator => format!("{} (translator)", c.name),
        };
        x.push_str(&format!("<{tag}><name>{}</name></{tag}>\n", esc(&name)));
    }
    if let Some(lang) = &w.language {
        x.push_str(&format!("<dc:language>{}</dc:language>\n", esc(lang)));
    }
    if let Some(isbn) = &w.isbn {
        x.push_str(&format!(
            "<dc:identifier>urn:isbn:{}</dc:identifier>\n",
            esc(isbn)
        ));
    }
    let mut text = String::new();
    if let Some(series) = &work.series_name {
        text.push_str(&format!("Series: {}", series_label(series, w.series_index)));
    }
    let desc = w
        .description
        .as_deref()
        .filter(|d| describe && !d.trim().is_empty());
    if let Some(desc) = desc {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(desc.trim());
    }
    if !text.is_empty() {
        x.push_str(&format!(
            "<content type=\"text\">{}</content>\n",
            esc(&text)
        ));
    }
    if work.has_cover {
        let cover = format!("{base}/opds/works/{}/cover", w.id);
        x.push_str(&format!(
            "<link rel=\"{REL_IMAGE}\" type=\"image/jpeg\" href=\"{}\"/>\n",
            esc(&cover)
        ));
        x.push_str(&format!(
            "<link rel=\"{REL_THUMB}\" type=\"image/jpeg\" href=\"{}\"/>\n",
            esc(&format!("{cover}?size=thumb"))
        ));
    }
    for f in files {
        let is_comic = f.kind.parse::<ItemKind>() == Ok(ItemKind::Comic);
        if is_comic && let Some(pages) = f.pages.filter(|p| *p > 0) {
            // The pages by number, scaled to the width the app asks for.
            x.push_str(&format!(
                "<link rel=\"{REL_PSE}\" type=\"image/jpeg\" \
                 href=\"{}/opds/files/{}/pages/{{pageNumber}}?maxWidth={{maxWidth}}\" pse:count=\"{pages}\"/>\n",
                esc(base),
                f.file_id,
            ));
        }
        // A folder of images has no file to download.
        if is_comic && db::MediaKind::from_file_name(&f.path) != Some(db::MediaKind::Comic) {
            continue;
        }
        let ty = content_type_for(&f.path);
        let title_attr = if f.kind.parse::<ItemKind>() == Ok(ItemKind::Audio) {
            let name = f.path.rsplit('/').next().unwrap_or(&f.path);
            format!(" title=\"{}\"", esc(name))
        } else {
            String::new()
        };
        x.push_str(&format!(
            "<link rel=\"{REL_ACQ}\" type=\"{ty}\" href=\"{}/opds/files/{}/content\" length=\"{}\"{title_attr}/>\n",
            esc(base),
            f.file_id,
            f.size
        ));
    }
    x.push_str("</entry>\n");
    x
}

#[derive(Debug, Deserialize)]
pub(crate) struct PageQuery {
    page: Option<i64>,
}

impl PageQuery {
    fn page(&self) -> Result<i64, ApiError> {
        checked_page(self.page)
    }
}

/// The highest `?page=` accepted: 50 million entries at 50 per page, far past any library.
const MAX_PAGE: i64 = 1_000_000;

/// `?page=` as a number from 1 to [`MAX_PAGE`] (missing or below 1 is page 1); anything bigger is
/// a 400 instead of arithmetic on a huge number.
fn checked_page(page: Option<i64>) -> Result<i64, ApiError> {
    let page = page.unwrap_or(1).max(1);
    if page > MAX_PAGE {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("page can be at most {MAX_PAGE}."),
        ));
    }
    Ok(page)
}

/// A feed of works: fills entries and paging from a catalogue page.
async fn works_feed(
    state: &AppState,
    access: &db::access::Access,
    mut feed: Feed<'_>,
    page: i64,
    result: db::works::WorkPage,
) -> Result<Response, ApiError> {
    let ids: Vec<i64> = result.works.iter().map(|w| w.work.id).collect();
    let files = catalog::files_of_works(&state.db, access, &ids).await?;
    // With an age limit no description of an adult AniList entry (ADR 0029).
    let adult = match access.has_age_limit() {
        true => db::comics::adult_descriptions(&state.db).await?,
        false => Default::default(),
    };
    for work in &result.works {
        let mine: Vec<&WorkFile> = files.iter().filter(|f| f.work_id == work.work.id).collect();
        feed.entries.push_str(&work_entry(
            feed.base,
            work,
            &mine,
            !adult.contains(&work.work.id),
        ));
    }
    feed.updated = result
        .works
        .iter()
        .map(|w| w.work.updated_at)
        .max()
        .unwrap_or_else(unix_now);
    feed.paging = Some((page, result.total));
    Ok(feed.render())
}

fn offset(page: i64) -> i64 {
    (page - 1).saturating_mul(PAGE_SIZE)
}

pub(crate) async fn root(_user: OpdsUser, headers: HeaderMap) -> Response {
    let base = base_url(&headers);
    let mut feed = Feed::new(&base, "root", "moreader", "/opds", NAV);
    feed.up = None;
    for (id, title, content, href, kind) in [
        (
            "new",
            "Recently added",
            "The newest books",
            "/opds/new",
            ACQ,
        ),
        ("all", "All books", "Every book by title", "/opds/all", ACQ),
        (
            "authors",
            "Authors",
            "Browse by author",
            "/opds/authors",
            NAV,
        ),
        ("series", "Series", "Browse by series", "/opds/series", NAV),
    ] {
        feed.entries
            .push_str(&nav_entry(&base, id, title, content, href, kind));
    }
    feed.render()
}

pub(crate) async fn new(
    State(state): State<AppState>,
    user: OpdsUser,
    headers: HeaderMap,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> Result<Response, ApiError> {
    let base = base_url(&headers);
    let page = q.page()?;
    let result = catalog::recent(&state.db, &user.user.access, PAGE_SIZE, offset(page)).await?;
    let feed = Feed::new(&base, "new", "Recently added", "/opds/new", ACQ);
    works_feed(&state, &user.user.access, feed, page, result).await
}

pub(crate) async fn all(
    State(state): State<AppState>,
    user: OpdsUser,
    headers: HeaderMap,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> Result<Response, ApiError> {
    let base = base_url(&headers);
    let page = q.page()?;
    let result = catalog::all(&state.db, &user.user.access, PAGE_SIZE, offset(page)).await?;
    let feed = Feed::new(&base, "all", "All books", "/opds/all", ACQ);
    works_feed(&state, &user.user.access, feed, page, result).await
}

pub(crate) async fn authors(
    State(state): State<AppState>,
    user: OpdsUser,
    headers: HeaderMap,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> Result<Response, ApiError> {
    let base = base_url(&headers);
    let page = q.page()?;
    let result = catalog::authors(&state.db, &user.user.access, PAGE_SIZE, offset(page)).await?;
    let mut feed = Feed::new(&base, "authors", "Authors", "/opds/authors", NAV);
    for a in &result.rows {
        feed.entries.push_str(&nav_entry(
            &base,
            &format!("author:{}", a.id),
            &a.name,
            &format!("{} book{}", a.works, if a.works == 1 { "" } else { "s" }),
            &format!("/opds/authors/{}", a.id),
            ACQ,
        ));
    }
    feed.paging = Some((page, result.total));
    Ok(feed.render())
}

pub(crate) async fn author(
    State(state): State<AppState>,
    user: OpdsUser,
    headers: HeaderMap,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> Result<Response, ApiError> {
    let base = base_url(&headers);
    if !user.user.access.can_access_author(&state.db, id).await? {
        return Err(ApiError::not_found("No such author."));
    }
    let name = catalog::author_name(&state.db, id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such author."))?;
    let page = q.page()?;
    let result =
        catalog::by_author(&state.db, &user.user.access, id, PAGE_SIZE, offset(page)).await?;
    let mut feed = Feed::new(
        &base,
        &format!("author:{id}"),
        &name,
        &format!("/opds/authors/{id}"),
        ACQ,
    );
    feed.up = Some("/opds/authors");
    works_feed(&state, &user.user.access, feed, page, result).await
}

pub(crate) async fn series_list(
    State(state): State<AppState>,
    user: OpdsUser,
    headers: HeaderMap,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> Result<Response, ApiError> {
    let base = base_url(&headers);
    let page = q.page()?;
    let result = catalog::series(&state.db, &user.user.access, PAGE_SIZE, offset(page)).await?;
    let mut feed = Feed::new(&base, "series", "Series", "/opds/series", NAV);
    for s in &result.rows {
        feed.entries.push_str(&nav_entry(
            &base,
            &format!("series:{}", s.id),
            &s.name,
            &format!("{} book{}", s.works, if s.works == 1 { "" } else { "s" }),
            &format!("/opds/series/{}", s.id),
            ACQ,
        ));
    }
    feed.paging = Some((page, result.total));
    Ok(feed.render())
}

pub(crate) async fn series(
    State(state): State<AppState>,
    user: OpdsUser,
    headers: HeaderMap,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> Result<Response, ApiError> {
    let base = base_url(&headers);
    crate::access::require_series(&state, &user.user.access, id).await?;
    let name = db::works::series_name(&state.db, id)
        .await?
        .ok_or_else(|| ApiError::not_found("No such series."))?;
    let page = q.page()?;
    let result =
        catalog::by_series(&state.db, &user.user.access, id, PAGE_SIZE, offset(page)).await?;
    let mut feed = Feed::new(
        &base,
        &format!("series:{id}"),
        &name,
        &format!("/opds/series/{id}"),
        ACQ,
    );
    feed.up = Some("/opds/series");
    works_feed(&state, &user.user.access, feed, page, result).await
}

#[derive(Debug, Deserialize)]
pub(crate) struct SearchQuery {
    q: Option<String>,
    page: Option<i64>,
}

pub(crate) async fn search(
    State(state): State<AppState>,
    user: OpdsUser,
    headers: HeaderMap,
    ApiQuery(query): ApiQuery<SearchQuery>,
) -> Result<Response, ApiError> {
    let base = base_url(&headers);
    let q = query.q.unwrap_or_default();
    if q.chars().count() > MAX_QUERY_CHARS {
        return Err(ApiError::bad_request(
            "invalid_request",
            format!("q can have at most {MAX_QUERY_CHARS} characters."),
        ));
    }
    let page = checked_page(query.page)?;
    let result = if q.trim().is_empty() {
        db::works::WorkPage {
            total: 0,
            works: Vec::new(),
        }
    } else {
        catalog::search(&state.db, &user.user.access, &q, PAGE_SIZE, offset(page)).await?
    };
    let mut feed = Feed::new(
        &base,
        "search",
        &format!("Search: {q}"),
        "/opds/search",
        ACQ,
    );
    feed.extra_query = format!("q={}", utf8_percent_encode(&q, NON_ALPHANUMERIC));
    works_feed(&state, &user.user.access, feed, page, result).await
}

pub(crate) async fn opensearch(_user: OpdsUser, headers: HeaderMap) -> Response {
    let base = base_url(&headers);
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <OpenSearchDescription xmlns=\"http://a9.com/-/spec/opensearch/1.1/\">\n\
         <ShortName>moreader</ShortName>\n<Description>Search the moreader library</Description>\n\
         <InputEncoding>UTF-8</InputEncoding>\n\
         <Url type=\"application/atom+xml\" template=\"{}/opds/search?q={{searchTerms}}\"/>\n\
         </OpenSearchDescription>\n",
        esc(&base)
    );
    atom("application/opensearchdescription+xml", body)
}

pub(crate) async fn cover(
    State(state): State<AppState>,
    user: OpdsUser,
    ApiPath(work_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<CoverQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let visible = user.user.access.can_access_work(&state.db, work_id).await?;
    serve_cover(
        &state,
        visible,
        work_id,
        query.size.unwrap_or_default(),
        &headers,
    )
    .await
}

/// One page of a comic, for OPDS-PSE: `{pageNumber}` counts from 0, `maxWidth` scales it.
pub(crate) async fn page(
    State(state): State<AppState>,
    user: OpdsUser,
    ApiPath((file_id, page)): ApiPath<(i64, u32)>,
    ApiQuery(query): ApiQuery<crate::pages::PageQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    crate::pages::serve_file_page(&state, &user.user.access, file_id, page, &query, &headers).await
}

pub(crate) async fn content(
    State(state): State<AppState>,
    user: OpdsUser,
    ApiPath(file_id): ApiPath<i64>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    serve_item_file(&state, &user.user.access, file_id, true, &headers).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_text_is_escaped_and_invalid_characters_dropped() {
        assert_eq!(
            esc("a & b <c> \"d\" 'e'"),
            "a &amp; b &lt;c&gt; &quot;d&quot; &apos;e&apos;"
        );
        assert_eq!(esc("x\u{0}y\u{8}z\tw\n"), "xyz\tw\n");
    }

    #[test]
    fn timestamps_are_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_798_000_000), "2026-12-23T04:26:40Z");
        assert_eq!(rfc3339(-1), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn series_positions_read_naturally() {
        assert_eq!(series_label("Dune", Some(1.0)), "Dune #1");
        assert_eq!(series_label("Dune", Some(1.5)), "Dune #1.5");
        assert_eq!(series_label("Dune", None), "Dune");
    }
}
