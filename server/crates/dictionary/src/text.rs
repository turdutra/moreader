//! Normalising words, the same way when a dictionary is built and when it is asked. The Android
//! app does the same on the downloaded file (ADR 0020).
//!
//! A text is put in Unicode NFC, typographic apostrophes become `'`, soft hyphens go, and it is
//! split at white space and dashes (`—`, `–`) and ellipses; each word loses the punctuation at its
//! ends (inner apostrophes and hyphens stay) and is lower-cased.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The longest selection that is looked up, in characters.
pub const MAX_QUERY_CHARS: usize = 200;
/// The most words of a selection.
pub const MAX_QUERY_WORDS: usize = 12;

/// One word of a selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// As selected (NFC, punctuation trimmed, original case).
    pub shown: String,
    /// Normalised: what is looked up.
    pub key: String,
}

/// The words of a text, normalised.
pub fn words(text: &str) -> Vec<Word> {
    let clean: String = text
        .nfc()
        .filter(|&c| c != '\u{ad}')
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{2bc}' => '\'',
            c => c,
        })
        .collect();
    clean
        .split(|c: char| {
            c.is_whitespace() || c.is_control() || matches!(c, '\u{2013}' | '\u{2014}' | '\u{2026}')
        })
        .map(|w| w.trim_matches(|c: char| !(c.is_alphanumeric() || is_combining_mark(c))))
        .filter(|w| !w.is_empty())
        .map(|w| Word {
            shown: w.to_owned(),
            key: w.to_lowercase(),
        })
        .collect()
}

/// The key a headword or form is stored under: its normalised words joined by one space. A word
/// made of punctuation only (`&`) is its own key.
pub fn key(word: &str) -> String {
    let joined = words(word)
        .into_iter()
        .map(|w| w.key)
        .collect::<Vec<_>>()
        .join(" ");
    if joined.is_empty() {
        word.trim().nfc().collect::<String>().to_lowercase()
    } else {
        joined
    }
}

/// A selection to look up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum QueryError {
    #[error("The selection has no words.")]
    Empty,
    #[error("At most {MAX_QUERY_CHARS} characters can be looked up.")]
    TooLong,
    #[error("At most {MAX_QUERY_WORDS} words can be looked up.")]
    TooManyWords,
}

impl Query {
    pub fn parse(text: &str) -> Result<Self, QueryError> {
        if text.chars().count() > MAX_QUERY_CHARS {
            return Err(QueryError::TooLong);
        }
        let words = words(text);
        if words.is_empty() {
            Err(QueryError::Empty)
        } else if words.len() > MAX_QUERY_WORDS {
            Err(QueryError::TooManyWords)
        } else {
            Ok(Self { words })
        }
    }

    /// The whole selection, normalised.
    pub fn key(&self) -> String {
        let keys: Vec<&str> = self.words.iter().map(|w| w.key.as_str()).collect();
        keys.join(" ")
    }

    /// The whole selection, as shown.
    pub fn shown(&self) -> String {
        let shown: Vec<&str> = self.words.iter().map(|w| w.shown.as_str()).collect();
        shown.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_trimmed_folded_and_split() {
        assert_eq!(
            key("  \u{201c}Kicked THE bucket!\u{201d} "),
            "kicked the bucket"
        );
        assert_eq!(key("one\u{2019}s"), "one's");
        assert_eq!(key("well-known,"), "well-known");
        assert_eq!(key("end\u{2014}and\u{2026}start"), "end and start");
        // NFD input is the same key as NFC.
        assert_eq!(key("Cafe\u{301}"), "caf\u{e9}");
        assert_eq!(key("co\u{ad}operate"), "cooperate");
        // A final combining mark that NFC cannot fold is part of the word.
        assert_eq!(key("\u{915}\u{94d}"), "\u{915}\u{94d}");
        assert_eq!(key("&"), "&");
    }

    #[test]
    fn the_query_limits() {
        assert_eq!(Query::parse(" ... "), Err(QueryError::Empty));
        assert_eq!(Query::parse(&"a".repeat(201)), Err(QueryError::TooLong));
        assert!(Query::parse(&"a".repeat(200)).is_ok());
        assert_eq!(
            Query::parse(&"a ".repeat(13)),
            Err(QueryError::TooManyWords)
        );
        let q = Query::parse("\"Hello, World\"").unwrap();
        assert_eq!(
            (q.shown().as_str(), q.key().as_str()),
            ("Hello World", "hello world")
        );
    }
}
