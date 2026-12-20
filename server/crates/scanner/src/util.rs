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
