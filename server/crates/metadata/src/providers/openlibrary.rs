//! Open Library (<https://openlibrary.org/developers/api>). No key.
//!
//! `lookup_isbn` follows the edition record: `/isbn/{isbn}.json`, then one request per author
//! (the edition only holds author keys) and, if the edition has no description, the work. The
//! first of these answers with a redirect to the edition: it is the one redirect of any API that
//! is followed, and only within openlibrary.org.
//! Covers come from `covers.openlibrary.org`, which is not rate limited when asked by cover id.
//!
//! Rate limit: Open Library asks unidentified clients for at most 1 request per second; we use
//! that. (Identifying with a contact e-mail in the User-Agent raises it to 3/s, but moreader
//! never sends personal data.)

use governor::Quota;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::http::{Http, Redirects, per_second, str_of, year_of};
use crate::isbn::{both_forms, normalize_isbn};
use crate::lang::normalize_language;
use crate::model::{Candidate, Query};
use crate::provider::MetadataProvider;
use crate::text::strip_html;

pub const NAME: &str = "openlibrary";
const BASE: &str = "https://openlibrary.org";
const COVERS: &str = "https://covers.openlibrary.org";
/// Authors fetched per lookup: books with more credited authors are anthologies.
const MAX_AUTHORS: usize = 5;
const SEARCH_LIMIT: u32 = 10;
const SEARCH_FIELDS: &str = "key,title,subtitle,author_name,author_key,first_publish_year,cover_i,\
number_of_pages_median,edition_count,subject,subject_place,subject_time";

pub struct OpenLibrary {
    http: Http,
    base: String,
}

impl OpenLibrary {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: Http::new(NAME, per_second(1), Redirects::SameOrigin)?,
            base: BASE.to_string(),
        })
    }

    /// Use another API host (tests).
    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_quota(mut self, quota: Quota) -> Self {
        self.http.set_quota(quota);
        self
    }

    async fn get(&self, path: &str, what: &str) -> Result<Value> {
        let url = format!("{}{}", self.base, path);
        self.http.json(self.http.get(&url), what).await
    }
}

fn cover_by_id(id: i64, size: char) -> String {
    format!("{COVERS}/b/id/{id}-{size}.jpg")
}

/// `{"type":"/type/text","value":"..."}` or a bare string.
fn text_value(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => Some(s.as_str()),
        Value::Object(o) => o.get("value").and_then(Value::as_str),
        _ => None,
    }?;
    let s = strip_html(s);
    (!s.is_empty()).then_some(s)
}

fn id_of_key(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

fn string_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(str_of).collect())
        .unwrap_or_default()
}

/// Build a candidate from the combined record `{edition, work, authors}`.
fn candidate_from_lookup(raw: Value, requested_isbn: &str) -> Result<Candidate> {
    let edition = &raw["edition"];
    let work = &raw["work"];
    let key = edition["key"].as_str().ok_or_else(|| Error::Parse {
        provider: NAME,
        message: "edition has no key".into(),
    })?;
    let title = str_of(&edition["title"]).ok_or_else(|| Error::Parse {
        provider: NAME,
        message: "edition has no title".into(),
    })?;

    let authors: Vec<String> = raw["authors"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| str_of(&x["name"])).collect())
        .unwrap_or_default();

    // ISBNs: what the record says, else what was asked for (it was found by it).
    let from_record = string_list(&edition["isbn_13"])
        .into_iter()
        .chain(string_list(&edition["isbn_10"]))
        .find_map(|i| both_forms(&i));
    let (isbn10, isbn13) = from_record
        .or_else(|| both_forms(requested_isbn))
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((None, None));

    let mut cover_urls = Vec::new();
    if let Some(id) = edition["covers"]
        .as_array()
        .and_then(|c| c.iter().filter_map(Value::as_i64).find(|&c| c > 0))
    {
        cover_urls.push(cover_by_id(id, 'L'));
        cover_urls.push(cover_by_id(id, 'M'));
    }

    Ok(Candidate {
        provider: NAME.into(),
        external_id: id_of_key(key).to_string(),
        title,
        subtitle: str_of(&edition["subtitle"]),
        authors,
        narrators: Vec::new(),
        series: None, // edition "series" is the publisher's imprint ("Penguin classics")
        series_index: None,
        description: text_value(&edition["description"])
            .or_else(|| text_value(&work["description"])),
        language: edition["languages"][0]["key"]
            .as_str()
            .and_then(normalize_language),
        published_year: edition["publish_date"].as_str().and_then(year_of),
        isbn10,
        isbn13,
        asin: None,
        page_count: edition["number_of_pages"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0),
        duration_secs: None,
        cover_urls,
        raw,
        ..Candidate::default()
    }
    .with_terms())
}

fn candidate_from_search_doc(doc: Value) -> Option<Candidate> {
    let key = doc["key"].as_str()?;
    let title = str_of(&doc["title"])?;
    let cover_urls = doc["cover_i"]
        .as_i64()
        .filter(|&c| c > 0)
        .map(|id| vec![cover_by_id(id, 'L'), cover_by_id(id, 'M')])
        .unwrap_or_default();
    Some(
        Candidate {
            provider: NAME.into(),
            // A search hit is a *work*; the id is the work id (OL450063W).
            external_id: id_of_key(key).to_string(),
            title,
            subtitle: str_of(&doc["subtitle"]),
            authors: string_list(&doc["author_name"]),
            published_year: doc["first_publish_year"]
                .as_i64()
                .and_then(|y| i32::try_from(y).ok()),
            page_count: doc["number_of_pages_median"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok()),
            cover_urls,
            raw: doc,
            ..Candidate::default()
        }
        .with_terms(),
    )
}

/// Is `key` an Open Library record path (`/authors/OL25342A`, `/works/OL450063W`)? Keys come
/// from a response and are appended to the base URL, so anything else (`@host`, `.host`, `//host`,
/// `../`) could send the request to another server.
fn is_record_key(key: &str) -> bool {
    let id = key
        .strip_prefix("/authors/")
        .or_else(|| key.strip_prefix("/works/"));
    id.is_some_and(|id| {
        !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

#[async_trait::async_trait]
impl MetadataProvider for OpenLibrary {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn lookup_isbn(&self, isbn: &str) -> Result<Option<Candidate>> {
        let isbn = normalize_isbn(isbn)
            .ok_or_else(|| Error::InvalidInput(format!("not a valid ISBN: {isbn:?}")))?;
        let edition = match self
            .get(&format!("/isbn/{isbn}.json"), &format!("ISBN {isbn}"))
            .await
        {
            Ok(v) => v,
            Err(Error::NotFound { .. }) => return Ok(None),
            Err(e) => return Err(e),
        };

        let mut authors = Vec::new();
        let keys = edition["authors"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x["key"].as_str())
                    .filter(|k| is_record_key(k))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for key in keys.into_iter().take(MAX_AUTHORS) {
            match self.get(&format!("{key}.json"), key).await {
                Ok(a) => authors.push(a),
                // A dangling author reference should not lose the whole book.
                Err(Error::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }

        // The work has the description and the subjects when the edition has none.
        let mut work = Value::Null;
        if (text_value(&edition["description"]).is_none()
            || edition["subjects"].as_array().is_none_or(Vec::is_empty))
            && let Some(key) = edition["works"][0]["key"]
                .as_str()
                .filter(|k| is_record_key(k))
        {
            match self.get(&format!("{key}.json"), key).await {
                Ok(w) => work = w,
                Err(Error::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }

        let raw = json!({ "edition": edition, "authors": authors, "work": work });
        candidate_from_lookup(raw, &isbn).map(Some)
    }

    async fn lookup_record(&self, external_id: &str) -> Result<Option<Candidate>> {
        // A search hit is a work (`OL450063W`); editions are found by their ISBN.
        let key = format!("/works/{external_id}");
        if !external_id.ends_with('W') || !is_record_key(&key) {
            return Err(Error::Unsupported {
                provider: NAME,
                operation: "record lookup",
            });
        }
        let work = match self.get(&format!("{key}.json"), &key).await {
            Ok(w) => w,
            Err(Error::NotFound { .. }) => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(Some(
            Candidate {
                provider: NAME.into(),
                external_id: external_id.to_owned(),
                title: str_of(&work["title"]).unwrap_or_default(),
                raw: work,
                ..Candidate::default()
            }
            .with_terms(),
        ))
    }

    async fn search(&self, query: &Query) -> Result<Vec<Candidate>> {
        let title = query.title.trim();
        if title.is_empty() {
            return Err(Error::InvalidInput("empty title".into()));
        }
        let mut params = vec![
            ("title", title.to_string()),
            ("limit", SEARCH_LIMIT.to_string()),
            ("fields", SEARCH_FIELDS.to_string()),
        ];
        if let Some(a) = query
            .author
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            params.push(("author", a.to_string()));
        }
        let url = format!("{}/search.json", self.base);
        let v = self
            .http
            .json(self.http.get(&url).query(&params), "search")
            .await?;
        let docs = v["docs"].as_array().ok_or_else(|| Error::Parse {
            provider: NAME,
            message: "search response has no docs array".into(),
        })?;
        Ok(docs
            .iter()
            .cloned()
            .filter_map(candidate_from_search_doc)
            .collect())
    }
}

#[cfg(test)]
mod key_tests {
    use super::is_record_key;

    #[test]
    fn only_record_paths_are_followed() {
        assert!(is_record_key("/authors/OL25342A"));
        assert!(is_record_key("/works/OL450063W"));
        for bad in [
            "",
            "@evil.example/x",
            ".evil.example",
            "//evil.example/authors/OL1A",
            "/authors/../isbn/1",
            "/authors/OL1A/../../x",
            "/authors/",
            "/books/OL1M",
            "/authors/OL1A?x=1",
            "/authors/OL1A#frag",
            "http://evil.example/authors/OL1A",
        ] {
            assert!(!is_record_key(bad), "{bad:?}");
        }
    }
}
