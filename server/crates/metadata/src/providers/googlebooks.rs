//! Google Books API v1 (<https://developers.google.com/books/docs/v1/using>).
//!
//! Without a key, requests share a tiny anonymous quota and nearly always get HTTP 429, so
//! [`crate::providers_from_env`] leaves this provider out unless `MOREADER_GOOGLE_BOOKS_KEY` is
//! set. The key goes in the `key` query parameter (Google's only option), so errors never print
//! URLs.
//!
//! Strong at descriptions and ISBN lookup, weak at series (the API has no series name) and
//! it knows nothing about narrators. Default quota with a key is 1000 requests/day, so we
//! keep to 1 request/second and the scanner should not look up the same ISBN twice.

use governor::Quota;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::http::{Http, Redirects, per_second, str_of, year_of};
use crate::isbn::{both_forms, normalize_isbn, to_isbn13};
use crate::lang::normalize_language;
use crate::model::{Candidate, Query};
use crate::provider::MetadataProvider;
use crate::text::strip_html;

pub const NAME: &str = "googlebooks";
pub const KEY_ENV: &str = "MOREADER_GOOGLE_BOOKS_KEY";
const BASE: &str = "https://www.googleapis.com/books/v1";
const SEARCH_LIMIT: u32 = 10;

pub struct GoogleBooks {
    http: Http,
    base: String,
    key: Option<String>,
}

impl GoogleBooks {
    /// `key`: the API key, if any (read it from [`KEY_ENV`]; never hard-code it).
    pub fn new(key: Option<String>) -> Result<Self> {
        Ok(Self {
            http: Http::new(NAME, per_second(1), Redirects::None)?,
            base: BASE.to_string(),
            key: key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()),
        })
    }

    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_quota(mut self, quota: Quota) -> Self {
        self.http.set_quota(quota);
        self
    }

    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    async fn volumes(&self, q: String, max: u32, what: &str) -> Result<Vec<Value>> {
        let mut params = vec![
            ("q", q),
            ("maxResults", max.to_string()),
            ("printType", "books".to_string()),
        ];
        if let Some(k) = &self.key {
            params.push(("key", k.clone()));
        }
        let url = format!("{}/volumes", self.base);
        let v = self
            .http
            .json(self.http.get(&url).query(&params), what)
            .await?;
        // No hits: `totalItems: 0` and no `items` key at all.
        Ok(v["items"].as_array().cloned().unwrap_or_default())
    }
}

/// Thumbnails come as `http://books.google.com/...&edge=curl`: use https, without the page curl.
fn clean_cover(url: &str) -> String {
    let u = url
        .replacen("http://", "https://", 1)
        .replace("&edge=curl", "");
    u.replace("edge=curl&", "")
}

fn candidate_from_volume(item: Value) -> Option<Candidate> {
    let id = item["id"].as_str()?.to_string();
    let info = &item["volumeInfo"];
    let title = str_of(&info["title"])?;

    let mut isbn10 = None;
    let mut isbn13 = None;
    for ident in info["industryIdentifiers"].as_array().into_iter().flatten() {
        let Some(value) = ident["identifier"].as_str() else {
            continue;
        };
        let Some((ten, thirteen)) = both_forms(value) else {
            continue;
        };
        match ident["type"].as_str() {
            Some("ISBN_10") => isbn10 = isbn10.or(ten),
            Some("ISBN_13") => isbn13 = isbn13.or(Some(thirteen)),
            _ => {}
        }
    }

    let links = &info["imageLinks"];
    let cover_urls = [
        "extraLarge",
        "large",
        "medium",
        "small",
        "thumbnail",
        "smallThumbnail",
    ]
    .iter()
    .filter_map(|k| links[*k].as_str())
    .map(clean_cover)
    .collect();

    Some(
        Candidate {
            provider: NAME.into(),
            external_id: id,
            title,
            subtitle: str_of(&info["subtitle"]),
            authors: info["authors"]
                .as_array()
                .map(|a| a.iter().filter_map(str_of).collect())
                .unwrap_or_default(),
            description: info["description"]
                .as_str()
                .map(strip_html)
                .filter(|s| !s.is_empty()),
            language: info["language"].as_str().and_then(normalize_language),
            published_year: info["publishedDate"].as_str().and_then(year_of),
            isbn10,
            isbn13,
            page_count: info["pageCount"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0),
            cover_urls,
            raw: item,
            ..Candidate::default()
        }
        .with_terms(),
    )
}

#[async_trait::async_trait]
impl MetadataProvider for GoogleBooks {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn lookup_isbn(&self, isbn: &str) -> Result<Option<Candidate>> {
        let isbn = normalize_isbn(isbn)
            .ok_or_else(|| Error::InvalidInput(format!("not a valid ISBN: {isbn:?}")))?;
        let items = self
            .volumes(format!("isbn:{isbn}"), 5, &format!("ISBN {isbn}"))
            .await?;
        let wanted = to_isbn13(&isbn);
        let candidates: Vec<Candidate> = items
            .into_iter()
            .filter_map(candidate_from_volume)
            .collect();
        // Prefer the volume that really carries this ISBN (Google also returns near matches).
        let exact = candidates
            .iter()
            .position(|c| c.isbn13.is_some() && c.isbn13 == wanted);
        Ok(match exact {
            Some(i) => candidates.into_iter().nth(i),
            None => candidates.into_iter().next(),
        })
    }

    async fn search(&self, query: &Query) -> Result<Vec<Candidate>> {
        let clean = |s: &str| s.replace('"', " ").trim().to_string();
        let title = clean(&query.title);
        if title.is_empty() {
            return Err(Error::InvalidInput("empty title".into()));
        }
        let mut q = format!("intitle:\"{title}\"");
        if let Some(a) = query.author.as_deref().map(clean).filter(|a| !a.is_empty()) {
            q.push_str(&format!(" inauthor:\"{a}\""));
        }
        let items = self.volumes(q, SEARCH_LIMIT, "search").await?;
        Ok(items
            .into_iter()
            .filter_map(candidate_from_volume)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_are_upgraded_and_cleaned() {
        assert_eq!(
            clean_cover(
                "http://books.google.com/books/content?id=x&printsec=frontcover&img=1&zoom=1&edge=curl&source=gbs_api"
            ),
            "https://books.google.com/books/content?id=x&printsec=frontcover&img=1&zoom=1&source=gbs_api"
        );
    }
}
