//! Audnexus (<https://github.com/laxamentumtech/audnexus>, `api.audnex.us`): Audible metadata
//! by ASIN, without a key. Gives narrators, series, runtime, cover, and chapters.
//!
//! It has no search, so `search` is `Unsupported`: find the ASIN first (tags in the audio file,
//! or another provider) and use [`MetadataProvider::lookup_asin`].
//!
//! The server sends `x-ratelimit-limit: 300` per 60 s; we stay at 2 requests/second.

use governor::Quota;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::http::{Http, Redirects, per_second, str_of, year_of};
use crate::isbn::both_forms;
use crate::lang::normalize_language;
use crate::model::{Candidate, Chapter, ChapterList, Query};
use crate::provider::MetadataProvider;
use crate::text::strip_html;

pub const NAME: &str = "audnexus";
const BASE: &str = "https://api.audnex.us";

pub struct Audnexus {
    http: Http,
    base: String,
    region: Option<String>,
}

impl Audnexus {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: Http::new(NAME, per_second(2), Redirects::None)?,
            base: BASE.to_string(),
            region: None,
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

    /// Audible store: `us` (default), `uk`, `de`, `fr`, `ca`, `au`, `it`, `es`, `jp`, `in`.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    async fn get(&self, path: &str, what: &str) -> Result<Value> {
        let url = format!("{}{}", self.base, path);
        let mut req = self.http.get(&url);
        if let Some(r) = &self.region {
            req = req.query(&[("region", r.as_str())]);
        }
        self.http.json(req, what).await
    }

    async fn chapter_list(&self, asin: &str) -> Result<Option<ChapterList>> {
        let asin = check_asin(asin)?;
        let v = match self.get(&format!("/books/{asin}/chapters"), asin).await {
            Ok(v) => v,
            Err(Error::NotFound { .. }) => return Ok(None),
            Err(e) => return Err(e),
        };
        let list = v["chapters"].as_array().ok_or_else(|| Error::Parse {
            provider: NAME,
            message: "no chapters array".into(),
        })?;
        Ok(Some(ChapterList {
            runtime_ms: v["runtimeLengthMs"].as_u64(),
            chapters: list
                .iter()
                .filter_map(|c| {
                    Some(Chapter {
                        title: str_of(&c["title"])?,
                        start_ms: c["startOffsetMs"].as_u64()?,
                        length_ms: c["lengthMs"].as_u64()?,
                    })
                })
                .collect(),
        }))
    }
}

fn check_asin(asin: &str) -> Result<&str> {
    let a = asin.trim();
    if a.len() == 10 && a.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(a)
    } else {
        Err(Error::InvalidInput(format!("not an ASIN: {asin:?}")))
    }
}

fn names(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|x| str_of(&x["name"])).collect())
        .unwrap_or_default()
}

fn candidate_from_book(v: Value) -> Result<Candidate> {
    let asin = str_of(&v["asin"]).ok_or_else(|| Error::Parse {
        provider: NAME,
        message: "book has no asin".into(),
    })?;
    let title = str_of(&v["title"]).ok_or_else(|| Error::Parse {
        provider: NAME,
        message: "book has no title".into(),
    })?;

    // Position is a string: "1", "2.5", sometimes "1-3" (a box set): take the first number.
    let series = &v["seriesPrimary"];
    let series_index = series["position"].as_str().and_then(|p| {
        let end = p
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(p.len());
        p[..end].parse::<f32>().ok()
    });

    let (isbn10, isbn13) = v["isbn"]
        .as_str()
        .and_then(both_forms)
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((None, None));

    let description = v["summary"]
        .as_str()
        .map(strip_html)
        .filter(|s| !s.is_empty())
        .or_else(|| str_of(&v["description"]));

    Ok(Candidate {
        provider: NAME.into(),
        external_id: asin.clone(),
        title,
        subtitle: str_of(&v["subtitle"]),
        authors: names(&v["authors"]),
        narrators: names(&v["narrators"]),
        series: str_of(&series["name"]),
        series_index: series_index.filter(|_| str_of(&series["name"]).is_some()),
        description,
        language: v["language"].as_str().and_then(normalize_language),
        published_year: v["releaseDate"].as_str().and_then(year_of),
        isbn10,
        isbn13,
        asin: Some(asin),
        page_count: None,
        duration_secs: v["runtimeLengthMin"]
            .as_u64()
            .and_then(|m| u32::try_from(m * 60).ok())
            .filter(|&s| s > 0),
        cover_urls: str_of(&v["image"]).into_iter().collect(),
        raw: v,
        ..Candidate::default()
    }
    .with_terms())
}

#[async_trait::async_trait]
impl MetadataProvider for Audnexus {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn lookup_isbn(&self, _isbn: &str) -> Result<Option<Candidate>> {
        Err(Error::Unsupported {
            provider: NAME,
            operation: "ISBN lookup",
        })
    }

    async fn chapters(&self, asin: &str) -> Result<Option<ChapterList>> {
        self.chapter_list(asin).await
    }

    async fn lookup_asin(&self, asin: &str) -> Result<Option<Candidate>> {
        let asin = check_asin(asin)?;
        match self.get(&format!("/books/{asin}"), asin).await {
            Ok(v) => candidate_from_book(v).map(Some),
            Err(Error::NotFound { .. }) => Ok(None),
            // Audnexus relays Audible's answer inside a 500 when Audible says 404.
            Err(Error::Http {
                status: Some(500),
                message,
                ..
            }) if message.contains("Response: 404") => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Candidate>> {
        Err(Error::Unsupported {
            provider: NAME,
            operation: "search",
        })
    }
}
