//! Offline dictionaries (ADR 0020): one SQLite file per language, built from the Wiktionary
//! extracts of [kaikki.org](https://kaikki.org) by [`build`] (`moreader dict build`), read by the
//! lookup route ([`Dictionary`]) and downloaded as a whole by the Android app.
//!
//! The schema and the lookup rules below are a contract with that app (ADR 0020, "Dictionary
//! file"): change [`FORMAT_VERSION`] with them.
//!
//! ```text
//! meta(key TEXT PRIMARY KEY, value TEXT)
//! entries(id INTEGER PRIMARY KEY, word, key, pos, senses)   index on key
//! forms(form, entry_id)                                     an inflected form -> its lemma's entries
//! phrases(tokens, entry_id)                                 entries of two or more words
//! translations(entry_id, lang, words)                       words: a JSON array of text
//! ```
//! `key`, `form` and `tokens` are normalised by [`key`]. `senses` is a JSON array of
//! `{"g": [gloss, ...], "x": [example, ...]}` (`x` left out when empty; `g` goes from the general
//! to the specific meaning, usually a single text).

mod builder;
mod reader;
mod text;

use std::path::{Path, PathBuf};

pub use builder::{
    BuildOptions, BuildStats, MAX_INPUT_BYTES, MAX_LINE_BYTES, PROGRESS_LINES, build,
    build_cancellable, is_gzip, remove_leftovers,
};
pub use reader::{Dictionary, Entry, Info, Lookup, Sense, WordEntries, installed};
pub use text::{MAX_QUERY_CHARS, MAX_QUERY_WORDS, Query, QueryError, Word, key, words};

/// The version of the schema, in `meta.format_version`.
pub const FORMAT_VERSION: &str = "1";
/// The folder of the dictionaries, inside the config folder.
pub const DIR: &str = "dictionaries";

/// What `meta` says about where the text comes from.
pub const SOURCE: &str =
    "Wiktionary (English edition), extracted by wiktextract: https://kaikki.org";
pub const LICENSE: &str = "CC BY-SA 4.0 (https://creativecommons.org/licenses/by-sa/4.0/)";
pub const ATTRIBUTION: &str =
    "Definitions from Wiktionary (https://en.wiktionary.org), CC BY-SA 4.0";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{what} {path}: {source}")]
    Io {
        what: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("the build was cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Is `code` shaped like a language code (`en`, `grc`, `zh-yue`)? It becomes part of a file name.
pub fn valid_lang(code: &str) -> bool {
    let mut parts = code.split('-');
    let first = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    (2..=8).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && rest.len() <= 2
        && rest
            .iter()
            .all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// The file of the dictionary of `lang` in the folder `dir`, or `None` if `lang` is not a
/// language code.
pub fn file(dir: &Path, lang: &str) -> Option<PathBuf> {
    valid_lang(lang).then(|| dir.join(format!("{lang}.sqlite")))
}
