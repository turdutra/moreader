//! Map the many ways providers spell a language to a lower-case ISO 639-1 code.

const TABLE: &[(&str, &str, &str)] = &[
    // (639-1, 639-2/B or /T, English name)
    ("en", "eng", "english"),
    ("fr", "fre", "french"),
    ("de", "ger", "german"),
    ("es", "spa", "spanish"),
    ("it", "ita", "italian"),
    ("pt", "por", "portuguese"),
    ("nl", "dut", "dutch"),
    ("sv", "swe", "swedish"),
    ("da", "dan", "danish"),
    ("no", "nor", "norwegian"),
    ("fi", "fin", "finnish"),
    ("pl", "pol", "polish"),
    ("cs", "cze", "czech"),
    ("ru", "rus", "russian"),
    ("uk", "ukr", "ukrainian"),
    ("el", "gre", "greek"),
    ("la", "lat", "latin"),
    ("ja", "jpn", "japanese"),
    ("zh", "chi", "chinese"),
    ("ko", "kor", "korean"),
    ("ar", "ara", "arabic"),
    ("he", "heb", "hebrew"),
    ("hu", "hun", "hungarian"),
    ("tr", "tur", "turkish"),
    ("ca", "cat", "catalan"),
    ("ro", "rum", "romanian"),
    ("hi", "hin", "hindi"),
];

/// `"eng"`, `"/languages/eng"`, `"English"`, `"en-US"`, `"pt_BR"` -> `Some("en"|"pt")`.
/// Unknown languages give `None` (we do not guess).
pub fn normalize_language(input: &str) -> Option<String> {
    let s = input.trim().rsplit('/').next()?.to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    let head = s.split(['-', '_']).next().unwrap_or(&s);
    for (two, three, name) in TABLE {
        if head == *two || s == *three || head == *three || s == *name {
            return Some((*two).to_string());
        }
    }
    // 639-2/T spellings that differ from /B
    match head {
        "fra" => Some("fr".into()),
        "deu" => Some("de".into()),
        "nld" => Some("nl".into()),
        "ces" => Some("cs".into()),
        "ell" => Some("el".into()),
        "zho" => Some("zh".into()),
        "ron" => Some("ro".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_spellings() {
        assert_eq!(normalize_language("eng").as_deref(), Some("en"));
        assert_eq!(normalize_language("/languages/fre").as_deref(), Some("fr"));
        assert_eq!(normalize_language("English").as_deref(), Some("en"));
        assert_eq!(normalize_language("en-US").as_deref(), Some("en"));
        assert_eq!(normalize_language("pt_BR").as_deref(), Some("pt"));
        assert_eq!(normalize_language("deu").as_deref(), Some("de"));
        assert_eq!(normalize_language("ger").as_deref(), Some("de"));
        assert_eq!(normalize_language("german").as_deref(), Some("de"));
    }

    #[test]
    fn unknown_is_none() {
        assert_eq!(normalize_language(""), None);
        assert_eq!(normalize_language("klingon"), None);
        assert_eq!(normalize_language("xx"), None);
    }
}
