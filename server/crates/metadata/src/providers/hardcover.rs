//! Hardcover GraphQL API (<https://docs.hardcover.app/api/getting-started/>).
//!
//! Needs a personal API token in `MOREADER_HARDCOVER_TOKEN` (the provider is simply not enabled
//! without it). Only the public catalogue is read: we never touch user data (libraries,
//! ratings, reviews), which Hardcover forbids for public or commercial use.
//!
//! Limits (free plan): 60 requests/minute, burst 10, 5000/day, queries time out after 30 s and
//! searches after 2 s. Every top-level GraphQL field counts as one request; we send one per call.
//! The token is sent in the `authorization` header and never logged.

use governor::Quota;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::http::{Http, Redirects, per_minute, str_of, year_of};
use crate::isbn::{both_forms, normalize_isbn};
use crate::lang::normalize_language;
use crate::model::{Candidate, Query, SimilarBook, SimilarList};
use crate::provider::MetadataProvider;
use crate::text::strip_html;

pub const NAME: &str = "hardcover";
pub const TOKEN_ENV: &str = "MOREADER_HARDCOVER_TOKEN";
const ENDPOINT: &str = "https://api.hardcover.app/v1/graphql";
const SEARCH_LIMIT: u32 = 10;

/// An edition by ISBN-10/13 (`$isbn`) or ASIN (`$asin`), with the book it belongs to.
const EDITION_QUERY: &str = r#"
query EditionLookup($where: editions_bool_exp!) {
  editions(where: $where, limit: 1) {
    id
    title
    subtitle
    isbn_10
    isbn_13
    asin
    pages
    audio_seconds
    release_date
    language { language code2 }
    image { url }
    contributions { contribution author { name } }
    book {
      id
      slug
      title
      subtitle
      description
      release_year
      image { url }
      contributions { contribution author { name } }
      book_series { position series { name } }
      cached_tags
    }
  }
}"#;

/// The most ids of a list that are kept and described.
const SIMILAR_LIMIT: usize = 100;
const DESCRIPTION_CHARS: usize = 4000;

const SIMILAR_IDS_QUERY: &str = r#"
query SimilarIds($id: Int!) {
  books(where: { id: { _eq: $id } }, limit: 1) {
    id
    cached_similar_book_ids
  }
}"#;

const SIMILAR_BOOKS_QUERY: &str = r#"
query SimilarBooks($ids: [Int!]!) {
  books(where: { id: { _in: $ids } }) {
    id
    slug
    title
    release_year
    description
    image { url }
    contributions { contribution author { name } }
    featured_book_series { position series { name } }
    default_physical_edition { isbn_10 isbn_13 asin }
    default_ebook_edition { isbn_10 isbn_13 asin }
    default_audio_edition { isbn_10 isbn_13 asin }
  }
}"#;

const SEARCH_QUERY: &str = r#"
query BookSearch($q: String!, $per_page: Int!) {
  search(query: $q, query_type: "Book", per_page: $per_page, page: 1) {
    results
  }
}"#;

pub struct Hardcover {
    http: Http,
    endpoint: String,
    authorization: String,
}

impl Hardcover {
    /// `token`: the API token from the Hardcover account settings, with or without the
    /// `Bearer ` prefix.
    pub fn new(token: &str) -> Result<Self> {
        let token = token.trim();
        if token.is_empty() {
            return Err(Error::InvalidInput("empty Hardcover token".into()));
        }
        let authorization = if token.to_ascii_lowercase().starts_with("bearer ") {
            token.to_string()
        } else {
            format!("Bearer {token}")
        };
        Ok(Self {
            http: Http::new(NAME, per_minute(60, 10), Redirects::None)?,
            endpoint: ENDPOINT.to_string(),
            authorization,
        })
    }

    /// Use another endpoint (tests): the full URL of the GraphQL endpoint.
    pub fn with_base_url(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into();
        self
    }

    pub fn with_quota(mut self, quota: Quota) -> Self {
        self.http.set_quota(quota);
        self
    }

    async fn graphql(&self, query: &str, variables: Value, what: &str) -> Result<Value> {
        let req = self
            .http
            .post(&self.endpoint)
            .header("authorization", &self.authorization)
            .json(&json!({ "query": query, "variables": variables }));
        let v = self.http.json(req, what).await?;
        if let Some(errors) = v["errors"].as_array().filter(|e| !e.is_empty()) {
            let message = errors
                .iter()
                .filter_map(|e| e["message"].as_str())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(Error::Api {
                provider: NAME,
                message,
            });
        }
        Ok(v["data"].clone())
    }

    async fn edition(&self, where_: Value, what: &str) -> Result<Option<Candidate>> {
        let data = self
            .graphql(EDITION_QUERY, json!({ "where": where_ }), what)
            .await?;
        let edition = match data["editions"].as_array().and_then(|a| a.first()) {
            Some(e) => e.clone(),
            None => return Ok(None),
        };
        candidate_from_edition(edition).map(Some)
    }
}

/// Contributors with no role are authors; "Narrator" ones are narrators.
fn contributors(v: &Value) -> (Vec<String>, Vec<String>) {
    let mut authors = Vec::new();
    let mut narrators = Vec::new();
    for c in v["contributions"].as_array().into_iter().flatten() {
        let Some(name) = str_of(&c["author"]["name"]) else {
            continue;
        };
        match c["contribution"].as_str().map(|s| s.to_ascii_lowercase()) {
            None => authors.push(name),
            Some(role) if role.is_empty() || role == "author" => authors.push(name),
            Some(role) if role.contains("narrat") => narrators.push(name),
            Some(_) => {} // illustrator, translator, editor...
        }
    }
    (authors, narrators)
}

fn series_of(book: &Value) -> (Option<String>, Option<f32>) {
    // Prefer an entry that has a position (a book can be in a "collection" series without one).
    let list = book["book_series"].as_array();
    let pick = list
        .into_iter()
        .flatten()
        .find(|s| s["position"].is_number() && str_of(&s["series"]["name"]).is_some())
        .or_else(|| list.and_then(|l| l.first()));
    match pick {
        Some(s) => (
            str_of(&s["series"]["name"]),
            s["position"].as_f64().map(|p| p as f32),
        ),
        None => (None, None),
    }
}

fn candidate_from_edition(e: Value) -> Result<Candidate> {
    let book = &e["book"];
    let id = book["id"]
        .as_i64()
        .map(|i| i.to_string())
        .or_else(|| e["id"].as_i64().map(|i| i.to_string()))
        .ok_or_else(|| Error::Parse {
            provider: NAME,
            message: "edition has no book id".into(),
        })?;
    let title = str_of(&e["title"])
        .or_else(|| str_of(&book["title"]))
        .ok_or_else(|| Error::Parse {
            provider: NAME,
            message: "edition has no title".into(),
        })?;

    let (mut authors, mut narrators) = contributors(&e);
    let (book_authors, book_narrators) = contributors(book);
    if authors.is_empty() {
        authors = book_authors;
    }
    if narrators.is_empty() {
        narrators = book_narrators;
    }

    let (isbn10, isbn13) = e["isbn_13"]
        .as_str()
        .into_iter()
        .chain(e["isbn_10"].as_str())
        .find_map(both_forms)
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((None, None));
    let (series, series_index) = series_of(book);

    let cover_urls = [&e["image"]["url"], &book["image"]["url"]]
        .into_iter()
        .filter_map(str_of)
        .fold(Vec::<String>::new(), |mut v, u| {
            if !v.contains(&u) {
                v.push(u);
            }
            v
        });

    Ok(Candidate {
        provider: NAME.into(),
        external_id: id,
        title,
        subtitle: str_of(&e["subtitle"]).or_else(|| str_of(&book["subtitle"])),
        authors,
        narrators,
        series,
        series_index,
        description: book["description"]
            .as_str()
            .map(strip_html)
            .filter(|s| !s.is_empty()),
        language: e["language"]["code2"]
            .as_str()
            .or_else(|| e["language"]["language"].as_str())
            .and_then(normalize_language),
        published_year: book["release_year"]
            .as_i64()
            .and_then(|y| i32::try_from(y).ok())
            .or_else(|| e["release_date"].as_str().and_then(year_of)),
        isbn10,
        isbn13,
        asin: str_of(&e["asin"]),
        page_count: e["pages"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0),
        duration_secs: e["audio_seconds"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0),
        cover_urls,
        raw: e,
        ..Candidate::default()
    }
    .with_terms())
}

/// A search hit's `document` (Typesense record of a book).
fn candidate_from_hit(doc: Value) -> Option<Candidate> {
    let id = match &doc["id"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let title = str_of(&doc["title"])?;
    let strings = |k: &str| -> Vec<String> {
        doc[k]
            .as_array()
            .map(|a| a.iter().filter_map(str_of).collect())
            .unwrap_or_default()
    };
    let series = strings("series_names").into_iter().next();
    let series_index = doc["featured_series_position"].as_f64().map(|p| p as f32);
    // `isbns` lists every edition's ISBNs: not one edition, so leave the ISBN fields empty
    // (the list stays in `raw`).
    Some(
        Candidate {
            provider: NAME.into(),
            external_id: id,
            title,
            subtitle: str_of(&doc["subtitle"]),
            authors: strings("author_names"),
            series_index: series_index.filter(|_| series.is_some()),
            series,
            description: doc["description"]
                .as_str()
                .map(strip_html)
                .filter(|s| !s.is_empty()),
            published_year: doc["release_year"]
                .as_i64()
                .and_then(|y| i32::try_from(y).ok()),
            page_count: doc["pages"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0),
            duration_secs: doc["audio_seconds"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0),
            cover_urls: str_of(&doc["image"]["url"]).into_iter().collect(),
            raw: doc,
            ..Candidate::default()
        }
        .with_terms(),
    )
}

/// `text` cut to `max` characters, at a word.
fn cut_at_word(text: &str, max: usize) -> String {
    let Some((end, next)) = text.char_indices().nth(max) else {
        return text.to_owned();
    };
    let head = &text[..end];
    let cut = if next.is_whitespace() {
        head
    } else {
        head.rsplit_once(char::is_whitespace)
            .map_or(head, |(before, _)| before)
    };
    cut.trim_end().to_owned()
}

fn similar_book(book: &Value) -> Option<SimilarBook> {
    let id = book["id"].as_i64()?;
    let title = str_of(&book["title"])?;
    // It becomes part of a link.
    let slug = str_of(&book["slug"]).filter(|s| {
        s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
    })?;
    let editions = [
        "default_physical_edition",
        "default_ebook_edition",
        "default_audio_edition",
    ]
    .map(|k| &book[k]);
    let mut isbns = Vec::new();
    let mut asins = Vec::new();
    for e in editions {
        if let Some((_, isbn13)) = e["isbn_13"]
            .as_str()
            .into_iter()
            .chain(e["isbn_10"].as_str())
            .find_map(both_forms)
            && !isbns.contains(&isbn13)
        {
            isbns.push(isbn13);
        }
        if let Some(asin) = str_of(&e["asin"])
            && !asins.contains(&asin)
        {
            asins.push(asin);
        }
    }
    let series = &book["featured_book_series"];
    Some(SimilarBook {
        id,
        title,
        authors: contributors(book).0,
        published_year: book["release_year"]
            .as_i64()
            .and_then(|y| i32::try_from(y).ok()),
        description: book["description"]
            .as_str()
            .map(strip_html)
            .map(|d| cut_at_word(d.trim(), DESCRIPTION_CHARS))
            .filter(|d| !d.is_empty()),
        slug,
        image_url: str_of(&book["image"]["url"]),
        isbns,
        asins,
        series: str_of(&series["series"]["name"]),
        series_index: series["position"].as_f64(),
    })
}

#[async_trait::async_trait]
impl MetadataProvider for Hardcover {
    fn offers_similar(&self) -> bool {
        true
    }

    /// Two requests: the ids of the list, then the books in one go.
    async fn similar_books(&self, book_id: i64) -> Result<Option<SimilarList>> {
        let data = self
            .graphql(SIMILAR_IDS_QUERY, json!({ "id": book_id }), "similar books")
            .await?;
        let books = data["books"].as_array().ok_or_else(|| Error::Parse {
            provider: NAME,
            message: "the answer has no books".into(),
        })?;
        let Some(book) = books.first() else {
            return Ok(None);
        };
        let mut ids: Vec<i64> = Vec::new();
        for v in book["cached_similar_book_ids"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let id = v.as_i64().or_else(|| v.as_str()?.parse().ok());
            if let Some(id) = id
                && id != book_id
                && i32::try_from(id).is_ok()
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        ids.truncate(SIMILAR_LIMIT);
        if ids.is_empty() {
            return Ok(Some(SimilarList::default()));
        }
        let data = self
            .graphql(SIMILAR_BOOKS_QUERY, json!({ "ids": ids }), "similar books")
            .await?;
        let mut described: std::collections::HashMap<i64, SimilarBook> = data["books"]
            .as_array()
            .ok_or_else(|| Error::Parse {
                provider: NAME,
                message: "the answer has no books".into(),
            })?
            .iter()
            .filter_map(similar_book)
            .map(|b| (b.id, b))
            .collect();
        let books = ids.iter().filter_map(|id| described.remove(id)).collect();
        Ok(Some(SimilarList { ids, books }))
    }

    fn name(&self) -> &'static str {
        NAME
    }

    async fn lookup_isbn(&self, isbn: &str) -> Result<Option<Candidate>> {
        let isbn = normalize_isbn(isbn)
            .ok_or_else(|| Error::InvalidInput(format!("not a valid ISBN: {isbn:?}")))?;
        let field = if isbn.len() == 13 {
            "isbn_13"
        } else {
            "isbn_10"
        };
        self.edition(json!({ field: { "_eq": isbn } }), &format!("ISBN {isbn}"))
            .await
    }

    async fn lookup_asin(&self, asin: &str) -> Result<Option<Candidate>> {
        let asin = asin.trim();
        if asin.len() != 10 || !asin.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(Error::InvalidInput(format!("not an ASIN: {asin:?}")));
        }
        self.edition(json!({ "asin": { "_eq": asin } }), asin).await
    }

    async fn search(&self, query: &Query) -> Result<Vec<Candidate>> {
        let title = query.title.trim();
        if title.is_empty() {
            return Err(Error::InvalidInput("empty title".into()));
        }
        // The default Book search covers title, author names, ISBNs and series in one string.
        let q = match query
            .author
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            Some(a) => format!("{title} {a}"),
            None => title.to_string(),
        };
        let data = self
            .graphql(
                SEARCH_QUERY,
                json!({ "q": q, "per_page": SEARCH_LIMIT }),
                "search",
            )
            .await?;
        // `results` is a JSON scalar: the Typesense response, normally an object.
        let results = match &data["search"]["results"] {
            Value::String(s) => serde_json::from_str(s).map_err(|e| Error::Parse {
                provider: NAME,
                message: format!("search results: {e}"),
            })?,
            other => other.clone(),
        };
        let hits = results["hits"].as_array().ok_or_else(|| Error::Parse {
            provider: NAME,
            message: "search results have no hits array".into(),
        })?;
        Ok(hits
            .iter()
            .filter_map(|h| candidate_from_hit(h["document"].clone()))
            .collect())
    }
}
