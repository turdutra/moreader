//! Metadata providers for moreader: look books up by ISBN/ASIN or search by title and author,
//! and score how well a candidate fits what the scanner knows.
//!
//! - [`MetadataProvider`]: the trait; [`providers`]: Open Library, Google Books, Hardcover,
//!   Audnexus; [`providers_from_env`]: the enabled ones.
//! - [`score`]: the beets-style match score; [`isbn`]: validation and ISBN-10/13 conversion.
//!
//! This crate does no IO other than the HTTP calls, and knows nothing about the database.
//! Keys and tokens come from environment variables, never from the repository.

pub mod error;
pub mod http;
pub mod isbn;
pub mod lang;
pub mod model;
pub mod provider;
pub mod providers;
pub mod registry;
pub mod score;
pub mod terms;
pub mod text;

pub use error::{Error, Result};
pub use governor::Quota;
pub use http::USER_AGENT;
pub use model::{Candidate, Chapter, ChapterList, Kind, Query, SimilarBook, SimilarList};
pub use provider::MetadataProvider;
pub use registry::{
    Disabled, disabled_from, disabled_from_env, providers_from, providers_from_env,
};
pub use score::{rank, score};
