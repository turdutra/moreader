//! Small helpers shared by the extractors.

use crate::isbn;
use crate::model::{Identifier, IdentifierKind};

/// Classifies an identifier string from a file. `scheme` is whatever the file says the
/// identifier is (`ISBN`, `asin`, `uuid`...), when it says anything.
pub fn classify_identifier(scheme: Option<&str>, value: &str) -> Identifier {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    let scheme_l = scheme.map(|s| s.trim().to_ascii_lowercase());
    let scheme_l = scheme_l.as_deref();

    // `urn:isbn:...`, `urn:asin:...`, `urn:uuid:...`
    let (prefix_scheme, bare) = match lower.strip_prefix("urn:").and_then(|r| r.split_once(':')) {
        Some((s, _)) => (Some(s.to_string()), &value[4 + s.len() + 1..]),
        None => (None, value),
    };
    let effective = prefix_scheme.as_deref().or(scheme_l);
    // A bare web address with no scheme given.
    let effective = effective.or_else(|| lower.starts_with("http").then_some("url"));

    let wants_asin = matches!(
        effective,
        Some("asin" | "mobi-asin" | "amazon" | "amazon_asin")
    );
    let wants_isbn = matches!(effective, Some("isbn"));

    if !wants_asin {
        if let Some(v) = isbn::validate_isbn13(bare) {
            return Identifier {
                kind: IdentifierKind::Isbn13,
                value: v,
            };
        }
        if (wants_isbn || effective.is_none())
            && let Some(v) = isbn::validate_isbn10(bare)
        {
            return Identifier {
                kind: IdentifierKind::Isbn10,
                value: v,
            };
        }
    }
    if wants_asin || effective.is_none() || matches!(effective, Some("isbn")) {
        if let Some(v) = isbn::validate_asin(bare) {
            return Identifier {
                kind: IdentifierKind::Asin,
                value: v,
            };
        }
        if wants_asin && let Some(v) = isbn::validate_isbn10(bare) {
            // Print books reuse the ISBN-10 as ASIN.
            return Identifier {
                kind: IdentifierKind::Isbn10,
                value: v,
            };
        }
    }
    Identifier {
        kind: IdentifierKind::Other(effective.unwrap_or("unknown").to_string()),
        value: bare.to_string(),
    }
}

/// Adds an identifier unless an equal one is already there. Invalid ISBNs and ASINs that
/// were classified as `Other` with a scheme of `isbn`/`asin` are kept (the caller may want to
/// show them), but they are never promoted to a valid kind.
pub fn push_unique_identifier(list: &mut Vec<Identifier>, id: Identifier) {
    if !list.contains(&id) {
        list.push(id);
    }
}

/// Runs a third-party parser and turns a panic inside it into an error message.
///
/// Parsers of untrusted files (EPUB, audio tags, PDF) may panic on malformed input. One bad file
/// must not stop the whole scan, so every such call goes through here. `what` names the parser in
/// the message.
pub fn catch_panic<T>(what: &str, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(payload) => {
            let detail = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            Err(format!("{what} panicked on this file: {detail}"))
        }
    }
}

/// A `Write` that keeps what it is given in memory but fails once more than `cap` bytes would be
/// stored. Used to read an archive entry whose real size cannot be trusted.
#[derive(Debug)]
pub struct CappedBuffer {
    cap: u64,
    pub data: Vec<u8>,
}

impl CappedBuffer {
    pub fn new(cap: u64) -> Self {
        Self {
            cap,
            data: Vec::new(),
        }
    }
}

impl std::io::Write for CappedBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.data.len() as u64 + buf.len() as u64 > self.cap {
            return Err(std::io::Error::other(format!(
                "larger than the {} byte limit",
                self.cap
            )));
        }
        self.data.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Natural order for file names: `track2` sorts before `track10`, case-insensitively.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    bi.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let (lx, ly) = (
                    x.to_lowercase().next().unwrap_or(x),
                    y.to_lowercase().next().unwrap_or(y),
                );
                if lx != ly {
                    return lx.cmp(&ly);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn natural_order() {
        let mut v = vec!["track10.mp3", "track2.mp3", "Track1.mp3", "track02a.mp3"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            ["Track1.mp3", "track2.mp3", "track02a.mp3", "track10.mp3"]
        );
        assert_eq!(natural_cmp("a", "a"), Ordering::Equal);
        assert_eq!(natural_cmp("a1", "a"), Ordering::Greater);
        assert_eq!(natural_cmp("Chapter 9", "Chapter 10"), Ordering::Less);
    }

    #[test]
    fn a_panic_becomes_an_error_and_other_results_pass_through() {
        let r: Result<u8, String> = catch_panic("test parser", || panic!("boom"));
        let e = r.unwrap_err();
        assert!(e.contains("test parser") && e.contains("boom"), "{e}");
        let r: Result<u8, String> = catch_panic("p", || {
            let v: Vec<u8> = Vec::new();
            Ok(v[3])
        });
        assert!(r.unwrap_err().contains("panicked"));
        assert_eq!(catch_panic("p", || Ok(7)), Ok(7));
        assert_eq!(catch_panic::<u8>("p", || Err("x".into())), Err("x".into()));
    }

    #[test]
    fn capped_buffer_refuses_to_grow_past_the_cap() {
        use std::io::Write;
        let mut b = CappedBuffer::new(4);
        b.write_all(b"abcd").unwrap();
        assert!(b.write_all(b"e").is_err());
        assert_eq!(b.data, b"abcd");
    }

    #[test]
    fn identifier_classification() {
        use IdentifierKind::*;
        let id = |s: Option<&str>, v: &str| classify_identifier(s, v);
        assert_eq!(id(Some("ISBN"), "978-0-306-40615-7").kind, Isbn13);
        assert_eq!(id(None, "urn:isbn:0306406152").kind, Isbn10);
        assert_eq!(id(None, "urn:isbn:0306406152").value, "0306406152");
        assert_eq!(id(Some("asin"), "b07abcdef1").kind, Asin);
        assert_eq!(id(Some("MOBI-ASIN"), "B07ABCDEF1").value, "B07ABCDEF1");
        assert_eq!(id(None, "B07ABCDEF1").kind, Asin);
        assert_eq!(id(None, "urn:uuid:123e4567").kind, Other("uuid".into()));
        assert_eq!(id(None, "urn:uuid:123e4567").value, "123e4567");
        assert_eq!(
            id(Some("URL"), "https://example.com/x").kind,
            Other("url".into())
        );
        // An invalid ISBN is not promoted.
        assert_eq!(id(Some("isbn"), "9780306406158").kind, Other("isbn".into()));
        // A print book's ASIN is its ISBN-10.
        assert_eq!(id(Some("asin"), "0306406152").kind, Isbn10);
    }
}
