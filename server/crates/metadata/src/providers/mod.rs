//! One module per provider. Each is built with `new()` (real endpoint) and can be pointed at a
//! mock server with `with_base_url` and given another rate limit with `with_quota`.

pub mod anilist;
pub mod audnexus;
pub mod googlebooks;
pub mod hardcover;
pub mod openlibrary;
