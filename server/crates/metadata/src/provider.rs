use crate::error::{Error, Result};
use crate::model::{Candidate, ChapterList, Query, SimilarList};

/// A source of book metadata.
///
/// This uses `async_trait` rather than native `async fn` in traits because the server keeps the
/// enabled providers in a `Vec<Arc<dyn MetadataProvider>>` chosen at runtime (a provider is on
/// or off depending on its env var), and native async trait methods are not dyn-compatible.
/// The cost is one boxed future per call, which is nothing next to an HTTP request.
#[async_trait::async_trait]
pub trait MetadataProvider: Send + Sync {
    /// Stable lower-case id, stored in `metadata_sources.provider` (`openlibrary`, ...).
    fn name(&self) -> &'static str;

    /// Look a book up by ISBN-10 or ISBN-13 (hyphens allowed). `Ok(None)`: the provider does
    /// not know it. A bad checksum is `Err(InvalidInput)`.
    async fn lookup_isbn(&self, isbn: &str) -> Result<Option<Candidate>>;

    /// Look an audiobook up by ASIN. Not supported by default.
    async fn lookup_asin(&self, _asin: &str) -> Result<Option<Candidate>> {
        Err(Error::Unsupported {
            provider: self.name(),
            operation: "ASIN lookup",
        })
    }

    /// The chapter list of the audiobook with this ASIN (ADR 0039). `Ok(None)`: unknown
    /// ASIN. Not supported by default.
    async fn chapters(&self, _asin: &str) -> Result<Option<ChapterList>> {
        Err(Error::Unsupported {
            provider: self.name(),
            operation: "chapters",
        })
    }

    /// The record with this id of the provider's own, with its subjects. Not supported by
    /// default. Used to fill in genres of books matched before they were kept (ADR 0026).
    async fn lookup_record(&self, _external_id: &str) -> Result<Option<Candidate>> {
        Err(Error::Unsupported {
            provider: self.name(),
            operation: "record lookup",
        })
    }

    /// Whether [`Self::similar_books`] works.
    fn offers_similar(&self) -> bool {
        false
    }

    /// The books like the one with this id of the provider's own (ADR 0027). `Ok(None)`: it
    /// does not know the book; an empty list: it has none. Not supported by default.
    async fn similar_books(&self, _book_id: i64) -> Result<Option<SimilarList>> {
        Err(Error::Unsupported {
            provider: self.name(),
            operation: "similar books",
        })
    }

    /// Title (+ author) search. Best matches first, as the provider ranks them; use
    /// [`crate::score`] to rank across providers. `Err(Unsupported)` when the provider has no
    /// search (Audnexus).
    async fn search(&self, query: &Query) -> Result<Vec<Candidate>>;
}
