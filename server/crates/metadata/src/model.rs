use serde::{Deserialize, Serialize};

/// What the book we are looking for is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Ebook,
    Audiobook,
}

/// A request to identify a book. The scanner fills what it knows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Query {
    pub title: String,
    /// Free text; several authors may be separated by `;`, ` & ` or ` and `.
    /// "Last, First" is understood.
    pub author: Option<String>,
    pub kind: Kind,
    /// Only used by [`crate::score`] (an exact match gives 1.0). Lookups take the id directly.
    pub isbn: Option<String>,
    pub asin: Option<String>,
    /// The length of the whole audiobook we have, when it is known. Only used by
    /// [`crate::score`].
    pub duration_secs: Option<u32>,
}

impl Query {
    pub fn new(title: impl Into<String>, kind: Kind) -> Self {
        Self {
            title: title.into(),
            kind,
            ..Self::default()
        }
    }

    pub fn author(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }

    pub fn isbn(mut self, isbn: impl Into<String>) -> Self {
        self.isbn = Some(isbn.into());
        self
    }

    pub fn asin(mut self, asin: impl Into<String>) -> Self {
        self.asin = Some(asin.into());
        self
    }
}

/// One possible identity for a book, as a provider describes it.
///
/// Every field except `provider`, `external_id`, `title` and `raw` may be missing: providers
/// differ a lot. `raw` is the provider's own record; store it (`metadata_sources.raw_json`) and
/// re-apply it later without asking the provider again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// [`crate::MetadataProvider::name`] of the provider that produced this.
    pub provider: String,
    /// The id at that provider (Open Library `OL3701481M`, Audible ASIN, Hardcover book id...).
    pub external_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Option<String>,
    /// Position in the series. A float because of "1.5" novellas.
    pub series_index: Option<f32>,
    /// Plain text (HTML removed).
    pub description: Option<String>,
    /// Lower-case ISO 639-1 code (`en`) when we could map it.
    pub language: Option<String>,
    pub published_year: Option<i32>,
    /// Canonical, checksum-valid ISBNs without hyphens.
    pub isbn10: Option<String>,
    pub isbn13: Option<String>,
    pub asin: Option<String>,
    pub page_count: Option<u32>,
    pub duration_secs: Option<u32>,
    /// Best first.
    pub cover_urls: Vec<String>,
    /// Genres and subjects as the provider writes them ([`crate::terms`]).
    #[serde(default)]
    pub genres: Vec<String>,
    /// Tags, places and times as the provider writes them.
    #[serde(default)]
    pub tags: Vec<String>,
    pub raw: serde_json::Value,
}

impl Candidate {
    /// Fill `genres` and `tags` from `raw`.
    #[must_use]
    pub fn with_terms(mut self) -> Self {
        (self.genres, self.tags) = crate::terms::from_raw(&self.provider, &self.raw);
        self
    }
}

/// A book a provider calls similar to another (ADR 0027).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SimilarBook {
    /// The provider's book id.
    pub id: i64,
    pub title: String,
    pub authors: Vec<String>,
    pub published_year: Option<i32>,
    /// Plain text, at most 4,000 characters.
    pub description: Option<String>,
    /// The book's page: `https://hardcover.app/books/<slug>`.
    pub slug: String,
    pub image_url: Option<String>,
    /// ISBN-13s of the main editions.
    pub isbns: Vec<String>,
    pub asins: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
}

/// The similar books of one book, closest first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SimilarList {
    /// Every id of the list.
    pub ids: Vec<i64>,
    /// The books it could describe, in the same order.
    pub books: Vec<SimilarBook>,
}

/// The chapters of one audiobook edition (Audnexus).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChapterList {
    /// The length of the edition they belong to.
    pub runtime_ms: Option<u64>,
    pub chapters: Vec<Chapter>,
}

/// A chapter of an audiobook (Audnexus).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub title: String,
    pub start_ms: u64,
    pub length_ms: u64,
}
