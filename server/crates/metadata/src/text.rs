//! Text normalisation used by the scoring and by the providers. Pure functions.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Lower-case, remove diacritics (`é` -> `e`), expand a few letters NFKD leaves alone.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.nfkd() {
        if is_combining_mark(c) {
            continue;
        }
        match c {
            'ß' => out.push_str("ss"),
            'æ' | 'Æ' => out.push_str("ae"),
            'œ' | 'Œ' => out.push_str("oe"),
            'ø' | 'Ø' => out.push('o'),
            'ł' | 'Ł' => out.push('l'),
            'đ' | 'Đ' => out.push('d'),
            'ð' | 'Ð' => out.push('d'),
            'þ' | 'Þ' => out.push_str("th"),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// Remove `(...)` and `[...]` groups (series markers, "(Unabridged)", "[Illustrated]").
fn strip_brackets(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0u32;
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Cut the subtitle: at `:`, `;`, or a spaced dash. "Frankenstein; or, The Modern Prometheus"
/// -> "Frankenstein". Returns `(main, subtitle)`.
fn split_subtitle(s: &str) -> (&str, Option<&str>) {
    let mut cut: Option<(usize, usize)> = None; // (start, len of separator)
    for (i, c) in s.char_indices() {
        let sep_len = match c {
            ':' | ';' => Some(c.len_utf8()),
            ' ' => {
                let rest = &s[i + 1..];
                let mut it = rest.chars();
                match (it.next(), it.next()) {
                    (Some('-' | '–' | '—'), Some(' ')) => {
                        Some(1 + rest.chars().next().unwrap().len_utf8())
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(len) = sep_len
            && !s[..i].trim().is_empty()
        {
            cut = Some((i, len));
            break;
        }
    }
    match cut {
        Some((i, len)) => {
            let sub = s[i + len..].trim();
            (s[..i].trim(), (!sub.is_empty()).then_some(sub))
        }
        None => (s.trim(), None),
    }
}

/// Lower-case words separated by single spaces: diacritics and punctuation gone, `&` -> `and`,
/// apostrophes dropped (`don't` -> `dont`), "Rings, The" -> "the rings".
fn words(s: &str) -> String {
    let mut t = fold(s);
    t = t.replace(['\'', '’', '`'], "").replace('&', " and ");
    // "Lord of the Rings, The" -> "The Lord of the Rings"
    let trimmed = t.trim().trim_end_matches(|c: char| !c.is_alphanumeric());
    for art in [", the", ", a", ", an"] {
        if let Some(head) = trimmed.strip_suffix(art) {
            t = format!("{} {}", &art[2..], head);
            break;
        }
    }
    let mut out = String::with_capacity(t.len());
    for w in t
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

fn drop_article(s: &str) -> &str {
    for art in ["the ", "a ", "an "] {
        if let Some(rest) = s.strip_prefix(art)
            && !rest.is_empty()
        {
            return rest;
        }
    }
    s
}

/// A title ready for comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleParts {
    /// Without subtitle, brackets, punctuation, leading article.
    pub main: String,
    /// Same, but keeping the subtitle.
    pub full: String,
    pub has_subtitle: bool,
}

pub fn title_parts(title: &str) -> TitleParts {
    let no_brackets = strip_brackets(title);
    let (main, sub) = split_subtitle(&no_brackets);
    let main_w = words(main);
    let main_n = drop_article(&main_w).to_string();
    let full = match sub {
        Some(sub) => format!("{main_n} {}", words(sub)),
        None => main_n.clone(),
    };
    TitleParts {
        main: main_n,
        full,
        has_subtitle: sub.is_some(),
    }
}

/// Convenience: [`title_parts`]`.main`.
pub fn normalize_title(title: &str) -> String {
    title_parts(title).main
}

/// A person's name split for comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameParts {
    pub given: Vec<String>,
    pub family: String,
}

const SUFFIXES: &[&str] = &[
    "jr", "sr", "ii", "iii", "iv", "phd", "md", "dr", "mr", "mrs", "ms", "prof", "esq",
];

/// Parse "Mary Shelley", "Shelley, Mary", "J.R.R. Tolkien", "Tolkien, J. R. R." into parts.
pub fn name_parts(name: &str) -> NameParts {
    let (family_raw, given_raw) = match name.split_once(',') {
        Some((last, first)) if !first.trim().is_empty() => (Some(last), first.to_string()),
        _ => (None, name.replace(',', " ")),
    };
    let tokenize = |s: &str| -> Vec<String> {
        let spaced = fold(s).replace('.', " ").replace(['\'', '’'], "");
        spaced
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && !SUFFIXES.contains(w))
            .map(str::to_string)
            .collect()
    };
    if let Some(last) = family_raw {
        let family = tokenize(last).join(" ");
        return NameParts {
            given: tokenize(&given_raw),
            family,
        };
    }
    let mut toks = tokenize(&given_raw);
    let family = toks.pop().unwrap_or_default();
    NameParts {
        given: toks,
        family,
    }
}

/// Remove HTML tags and common entities; `<br>` and `</p>` become line breaks.
pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '<' {
            out.push(c);
            continue;
        }
        let mut tag = String::new();
        for t in chars.by_ref() {
            if t == '>' {
                break;
            }
            tag.push(t);
        }
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(name.as_str(), "br" | "p" | "li" | "div") && !out.ends_with('\n') {
            out.push('\n');
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let mut lines: Vec<&str> = out.lines().map(str::trim).collect();
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_removes_diacritics() {
        assert_eq!(fold("Éloïse Çelik ÅÄÖ"), "eloise celik aao");
        assert_eq!(
            fold("Straße Œuvre Łódź Øresund"),
            "strasse oeuvre lodz oresund"
        );
    }

    #[test]
    fn titles_lose_subtitles_punctuation_articles() {
        assert_eq!(
            normalize_title("Frankenstein; or, The Modern Prometheus"),
            "frankenstein"
        );
        assert_eq!(
            normalize_title("The Hobbit: Or There and Back Again"),
            "hobbit"
        );
        assert_eq!(normalize_title("Dune - Book One"), "dune");
        assert_eq!(
            normalize_title("A Tale of Two Cities"),
            "tale of two cities"
        );
        assert_eq!(
            normalize_title("An Inconvenient Truth"),
            "inconvenient truth"
        );
        assert_eq!(
            normalize_title("Harry Potter and the Philosopher's Stone (Book 1)"),
            "harry potter and the philosophers stone"
        );
        assert_eq!(
            normalize_title("Alice's Adventures in Wonderland [Illustrated]"),
            "alices adventures in wonderland"
        );
        assert_eq!(
            normalize_title("Lord of the Rings, The"),
            "lord of the rings"
        );
        assert_eq!(normalize_title("Pride & Prejudice"), "pride and prejudice");
        assert_eq!(normalize_title("  L'Étranger  "), "letranger");
    }

    #[test]
    fn title_keeps_a_lone_article() {
        assert_eq!(normalize_title("The"), "the");
        assert_eq!(normalize_title(""), "");
    }

    #[test]
    fn title_parts_track_subtitle() {
        let p = title_parts("Dune: Messiah");
        assert!(p.has_subtitle);
        assert_eq!(p.main, "dune");
        assert_eq!(p.full, "dune messiah");
        let q = title_parts("Dune");
        assert!(!q.has_subtitle);
        assert_eq!(q.full, "dune");
    }

    #[test]
    fn dash_inside_a_word_is_not_a_subtitle() {
        assert_eq!(normalize_title("Spider-Man"), "spider man");
        assert_eq!(normalize_title("Mary Poppins - She Wrote"), "mary poppins");
    }

    #[test]
    fn names_both_orders() {
        let a = name_parts("Mary Shelley");
        let b = name_parts("Shelley, Mary");
        assert_eq!(a, b);
        assert_eq!(a.family, "shelley");
        assert_eq!(a.given, vec!["mary"]);
    }

    #[test]
    fn names_initials_and_suffixes() {
        let a = name_parts("J.R.R. Tolkien");
        assert_eq!(a.given, vec!["j", "r", "r"]);
        assert_eq!(a.family, "tolkien");
        assert_eq!(name_parts("Tolkien, J. R. R."), a);
        assert_eq!(name_parts("Martin Luther King Jr.").family, "king");
        assert_eq!(
            name_parts("García Márquez, Gabriel").family,
            "garcia marquez"
        );
        assert_eq!(name_parts("Madonna").family, "madonna");
        assert!(name_parts("Madonna").given.is_empty());
    }

    #[test]
    fn html_is_stripped() {
        assert_eq!(
            strip_html("<p>One &amp; two</p><p>Three<br>four</p>"),
            "One & two\nThree\nfour"
        );
        assert_eq!(strip_html("<b>THE #1</b> <i>seller</i>"), "THE #1 seller");
        assert_eq!(strip_html("plain"), "plain");
    }
}
