//! File-name and folder-name clues (PLAN.md, "Scanner for a messy library", items 5 and 6).
//!
//! Clues are *hints with a confidence*, never a final answer: matching and scoring is done
//! later, together with the metadata providers. Nothing here touches the disk.

use regex::Regex;
use std::sync::LazyLock;

/// Where a clue came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClueSource {
    /// The name of the file itself (for an audiobook folder: the name of the folder).
    FileName,
    /// The folder that holds the item. `depth` 0 is the closest one, 1 its parent, and so on.
    /// The library root itself is never used.
    Folder { depth: u8 },
}

/// What a name seems to say about a book. Every field is optional.
#[derive(Debug, Clone, PartialEq)]
pub struct Clue {
    pub source: ClueSource,
    /// 0.0 to 1.0: how much to trust it, relative to other clues. Never above 0.6: only
    /// identifiers inside the file and (later) the user's corrections are worth more.
    pub confidence: f32,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<String>,
    pub year: Option<u16>,
    /// The name as found on disk (without extension).
    pub raw: String,
}

/// The result of parsing one name, before it is turned into a [`Clue`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedName {
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<String>,
    pub year: Option<u16>,
    /// Which pattern matched; drives the confidence.
    pub pattern: Pattern,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pattern {
    /// Nothing recognisable: the whole name is taken as a title.
    #[default]
    TitleOnly,
    AuthorDashTitle,
    TitleByAuthor,
    SeriesIndexTitle,
    AuthorSeriesTitle,
    /// A leading number only (`03 - Title`): the number is dropped.
    IndexTitle,
}

fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid regex")
}

/// Words that mark release noise when they are all that is inside brackets or parentheses.
static NOISE_WORDS: &[&str] = &[
    "retail",
    "z-lib",
    "zlib",
    "z-library",
    "libgen",
    "epub",
    "pdf",
    "mobi",
    "azw3",
    "m4b",
    "mp3",
    "ebook",
    "e-book",
    "ocr",
    "scan",
    "scanned",
    "true pdf",
    "true epub",
    "proper",
    "repack",
    "unabridged",
    "abridged",
    "audiobook",
    "kindle",
    "calibre",
    "converted",
    "conv",
    "vk",
    "anna's archive",
    "annas-archive",
    "1lib",
    "b-ok",
    "bookzz",
    "mobilism",
    "pdfdrive",
    "oceanofpdf",
];

static SITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)(z-?lib(rary)?|1lib|libgen|b-?ok|pdfdrive|oceanofpdf|bookzz|annas?-archive)(\.[a-z]{2,4})?",
    )
});
static DOMAIN_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(www\.)?[a-z0-9-]+(\.[a-z0-9-]+)*\.(org|com|net|io|sk|ru|to|se|cc|info)$")
});
static BRACKET_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\[([^\]]*)\]"));
static PAREN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\(([^()]*)\)"));
static YEAR_ONLY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(1[5-9]\d\d|20\d\d)$"));
static PAREN_SERIES_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(.+?)[,\s]+(?:#|no\.?\s*|book\s*|vol(?:ume|\.)?\s*|part\s*)(\d{1,3}(?:\.\d)?)$")
});
static TRAILING_SITE_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\s*[-–—_]\s*(?:www\.)?[a-z0-9-]+\.(?:org|com|net|io|sk|ru|to|cc|info)\s*$")
});
// `Series 03 - Title`, `Series #3 - Title`, `Series Book 3 - Title`, `Series, Vol. 3 - Title`
static SERIES_INDEX_TITLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(.+?)[,\s]+(?:(#|no\.?\s*|book\s*|vol(?:ume|\.)?\s*|part\s*)(\d{1,3}(?:\.\d)?)|(0\d{1,2}|\d{1,2}(?:\.\d)?))\s*[-–—:.]\s*(\S.*)$",
    )
});
static INDEX_TITLE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d{1,3})\s*[-–—.]\s*(\S.*)$"));
static TITLE_BY_AUTHOR_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(.+)\s+by\s+(\S.*)$"));
static DASH_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\s+[-–—]\s+"));
static TRAILING_INDEX_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(.+?)[,\s]+(?:#|no\.?\s*|book\s*|vol(?:ume|\.)?\s*)?(\d{1,3}(?:\.\d)?)$")
});

/// Cleans a raw file or folder name: underscores, noise brackets, release tags, spacing.
/// Returns the cleaned name and the year, series and index found in parentheses on the way.
pub fn clean_name(raw: &str) -> (String, Option<u16>, Option<String>, Option<String>) {
    let mut s = raw.replace(['_', '\u{a0}'], " ");
    let mut year = None;
    let mut series = None;
    let mut index = None;

    s = TRAILING_SITE_RE.replace(&s, "").into_owned();

    // [anything in square brackets] is noise (tags, ids, release groups).
    s = BRACKET_RE.replace_all(&s, "").into_owned();

    // (parentheses): noise words, years and "(Series #3)" are consumed; the rest stays.
    // Repeated because removing one group can expose another, and nested groups are rare.
    loop {
        let mut changed = false;
        let mut out = String::with_capacity(s.len());
        let mut last = 0;
        for cap in PAREN_RE.captures_iter(&s) {
            let whole = cap.get(0).unwrap();
            let inner = cap[1].trim();
            let lower = inner.to_lowercase();
            let consumed = if is_noise(&lower) {
                true
            } else if YEAR_ONLY_RE.is_match(inner) {
                year = inner.parse().ok();
                true
            } else if let Some(m) = PAREN_SERIES_RE.captures(inner) {
                series = Some(m[1].trim().trim_end_matches(',').to_string());
                index = Some(normalise_index(&m[2]));
                true
            } else {
                false
            };
            if consumed {
                out.push_str(&s[last..whole.start()]);
                last = whole.end();
                changed = true;
            }
        }
        out.push_str(&s[last..]);
        s = out;
        if !changed {
            break;
        }
    }

    // `Title.2019.epub`-style leftovers: a trailing bare " 2019" is only a year in `Title 2019`
    // when the rest is long enough to be a title; we keep it in the title otherwise.
    let s = collapse_spaces(&s);
    (s, year, series, index)
}

fn is_noise(lower: &str) -> bool {
    NOISE_WORDS.contains(&lower)
        || SITE_RE.is_match(lower) && lower.len() < 30
        || DOMAIN_RE.is_match(lower)
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalise_index(s: &str) -> String {
    let t = s.trim_start_matches('0');
    if t.is_empty() {
        "0".to_string()
    } else if t.starts_with('.') {
        format!("0{t}")
    } else {
        t.to_string()
    }
}

/// `Poe, Edgar Allan` becomes `Edgar Allan Poe`. Anything else is returned trimmed.
pub fn normalise_person(name: &str) -> String {
    let name =
        collapse_spaces(name.trim_matches(|c: char| c == '-' || c == ',' || c.is_whitespace()));
    let parts: Vec<&str> = name.split(',').map(str::trim).collect();
    if parts.len() == 2
        && !parts[0].is_empty()
        && !parts[1].is_empty()
        && word_count(parts[0]) <= 2
        && word_count(parts[1]) <= 3
        && !has_digit(&name)
        && !is_suffix(parts[1])
    {
        format!("{} {}", parts[1], parts[0])
    } else {
        name
    }
}

fn is_suffix(s: &str) -> bool {
    matches!(
        s.to_lowercase().trim_end_matches('.'),
        "jr" | "sr" | "ii" | "iii" | "phd" | "md"
    )
}

fn word_count(s: &str) -> usize {
    s.split_whitespace().count()
}

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

const STOPWORDS: &[&str] = &[
    "the",
    "a",
    "an",
    "of",
    "and",
    "in",
    "on",
    "to",
    "for",
    "with",
    "from",
    "or",
    "at",
    "by",
    "is",
    "are",
    "was",
    "my",
    "your",
    "how",
    "why",
    "what",
    "book",
    "books",
    "novel",
    "novels",
    "complete",
    "collection",
    "stories",
    "volume",
    "vol",
    "part",
    "series",
    "edition",
    "guide",
    "library",
    "audiobooks",
    "ebooks",
    "books",
    "pdf",
    "epub",
];

/// Heuristic: does this text look like a person's name (`Mary Shelley`, `J. R. R. Tolkien`,
/// `Poe, Edgar Allan`, `Poe`)? Used only to decide whether a lone folder name is an author or
/// a title, so it errs on the side of "title".
pub fn looks_like_person(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || has_digit(s) || s.len() > 50 {
        return false;
    }
    let normalised = normalise_person(s);
    let words: Vec<&str> = normalised.split_whitespace().collect();
    if words.is_empty() || words.len() > 4 {
        return false;
    }
    if words.len() == 1 {
        // A single word is only a name if it is clearly one: capitalised, not a stopword.
        // That is too weak to call it a person, except for `Poe, Edgar` style input.
        return s.contains(',') && s.chars().next().is_some_and(char::is_uppercase);
    }
    words.iter().all(|w| {
        let first = w.chars().next().unwrap();
        let lower = w.to_lowercase();
        let particle = matches!(
            lower.as_str(),
            "van" | "von" | "de" | "der" | "da" | "di" | "du" | "le" | "la" | "ibn" | "bin" | "al"
        );
        (first.is_uppercase() || particle)
            && !STOPWORDS.contains(&lower.trim_end_matches('.'))
            && w.chars()
                .all(|c| c.is_alphabetic() || matches!(c, '.' | '\'' | '-' | '’'))
    })
}

/// `looks_like_person` for a list: `Neil Gaiman & Terry Pratchett`, `A; B`.
pub fn looks_like_people(s: &str) -> bool {
    let parts: Vec<&str> = s.split([';', '&']).flat_map(|p| p.split(" and ")).collect();
    if parts.len() > 1 {
        parts
            .iter()
            .all(|p| looks_like_person(p) || word_count(p) == 1 && !p.trim().is_empty())
    } else {
        looks_like_person(s)
    }
}

/// Splits `A, B & C` / `A and B` / `A; B` into people.
fn split_authors(s: &str) -> Vec<String> {
    // `Poe, Edgar Allan` is one person, `Neil Gaiman, Terry Pratchett` is two. Decide by
    // whether the comma separates two things that each look like a full name.
    let semi: Vec<&str> = s.split(';').collect();
    let mut people = Vec::new();
    for chunk in semi {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        let amp: Vec<&str> = chunk.split(" & ").flat_map(|p| p.split(" and ")).collect();
        for part in amp {
            let pieces: Vec<&str> = part.split(',').map(str::trim).collect();
            let multiple = pieces.len() > 1
                && pieces
                    .iter()
                    .all(|p| word_count(p) >= 2 && looks_like_person(p));
            if multiple {
                people.extend(pieces.iter().map(|p| p.to_string()));
            } else {
                people.push(normalise_person(part));
            }
        }
    }
    people.retain(|p| !p.is_empty());
    people
}

/// Parses a cleaned or raw file/folder name (no extension) into title, authors, series.
pub fn parse_name(raw: &str) -> ParsedName {
    let (s, mut year, mut series, mut series_index) = clean_name(raw);
    let mut parsed = ParsedName::default();
    if s.is_empty() {
        return parsed;
    }

    // Split on " - ": `Author - Title`, `Author - Series 03 - Title`, `Series 03 - Title`...
    let parts: Vec<&str> = DASH_SPLIT_RE
        .split(&s)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();

    if parts.len() >= 3 {
        // Author - [Series N -] Title [- Subtitle]
        let author = parts[0];
        let second = parts[1];
        if let Some((name, idx)) = trailing_index(second) {
            parsed.pattern = Pattern::AuthorSeriesTitle;
            parsed.authors = split_authors(author);
            series = Some(name);
            series_index = Some(idx);
            parsed.title = Some(parts[2..].join(" - "));
        } else if looks_like_people(author) || !looks_like_person(parts[parts.len() - 1]) {
            parsed.pattern = Pattern::AuthorDashTitle;
            parsed.authors = split_authors(author);
            parsed.title = Some(parts[1..].join(" - "));
        } else {
            // `Title - Subtitle - Author`
            parsed.pattern = Pattern::AuthorDashTitle;
            parsed.authors = split_authors(parts[parts.len() - 1]);
            parsed.title = Some(parts[..parts.len() - 1].join(" - "));
        }
    } else if parts.len() == 2 {
        let (left, right) = (parts[0], parts[1]);
        if let Some(c) = SERIES_INDEX_TITLE_RE
            .captures(&s)
            .filter(|_| !looks_like_person(left))
        {
            // `Series 03 - Title`
            parsed.pattern = Pattern::SeriesIndexTitle;
            series = Some(c[1].trim().to_string());
            series_index = Some(normalise_index(
                c.get(3).or_else(|| c.get(4)).map_or("", |m| m.as_str()),
            ));
            parsed.title = Some(c[5].trim().to_string());
        } else if let Some(c) = INDEX_TITLE_RE.captures(&s) {
            parsed.pattern = Pattern::IndexTitle;
            parsed.title = Some(c[2].trim().to_string());
        } else if let Some((name, idx)) = trailing_index(left).filter(|_| !looks_like_person(left))
        {
            parsed.pattern = Pattern::SeriesIndexTitle;
            series = Some(name);
            series_index = Some(idx);
            parsed.title = Some(right.to_string());
        } else if looks_like_person(right) && !looks_like_people(left) && word_count(left) >= 2 {
            // `Title - Author`: only when the left side clearly is not a name (it has a word
            // like "The" or "of"). `Dune Messiah - Frank Herbert` is indistinguishable from
            // `Frank Herbert - Dune Messiah`, and `Author - Title` is the common layout.
            parsed.pattern = Pattern::AuthorDashTitle;
            parsed.authors = split_authors(right);
            parsed.title = Some(left.to_string());
        } else {
            // `Author - Title`, the most common layout, also for one-word authors (`Poe - ...`)
            parsed.pattern = Pattern::AuthorDashTitle;
            parsed.authors = split_authors(left);
            parsed.title = Some(right.to_string());
        }
    } else if let Some(c) = INDEX_TITLE_RE.captures(&s) {
        parsed.pattern = Pattern::IndexTitle;
        parsed.title = Some(c[2].trim().to_string());
    } else if let Some(c) = TITLE_BY_AUTHOR_RE.captures(&s) {
        // `Title by Author`: the *last* " by " wins (`Stand by Me by Stephen King`).
        let idx = s.to_lowercase().rfind(" by ").unwrap_or(0);
        let (t, a) = if idx > 0 {
            (&s[..idx], &s[idx + 4..])
        } else {
            (&c[1], &c[2])
        };
        parsed.pattern = Pattern::TitleByAuthor;
        parsed.title = Some(t.trim().to_string());
        parsed.authors = split_authors(a);
    } else {
        parsed.title = Some(s.clone());
    }

    // `Title (2019)` handled in clean_name; also accept a trailing ", 2019" or " - 2019".
    if parsed.title.is_some()
        && year.is_none()
        && let Some(t) = parsed.title.as_deref()
        && let Some((rest, y)) = split_trailing_year(t)
    {
        year = Some(y);
        parsed.title = Some(rest);
    }

    parsed.year = year;
    parsed.series = series.filter(|s| !s.is_empty());
    parsed.series_index = series_index;
    parsed.title = parsed
        .title
        .map(|t| collapse_spaces(&t))
        .filter(|t| !t.is_empty());
    parsed
}

fn split_trailing_year(t: &str) -> Option<(String, u16)> {
    let (rest, tail) = t.rsplit_once([',', ' '])?;
    let rest = rest.trim().trim_end_matches([',', '-']).trim();
    (YEAR_ONLY_RE.is_match(tail) && word_count(rest) >= 2 && t.contains(','))
        .then(|| (rest.to_string(), tail.parse().unwrap()))
}

fn trailing_index(s: &str) -> Option<(String, String)> {
    let c = TRAILING_INDEX_RE.captures(s)?;
    let name = c[1].trim().trim_end_matches(',').to_string();
    (!name.is_empty()).then(|| (name, normalise_index(&c[2])))
}

fn confidence(p: Pattern, has_year_or_series: bool) -> f32 {
    let base = match p {
        Pattern::AuthorSeriesTitle => 0.6,
        Pattern::SeriesIndexTitle => 0.5,
        Pattern::TitleByAuthor => 0.55,
        Pattern::AuthorDashTitle => 0.5,
        Pattern::IndexTitle => 0.3,
        Pattern::TitleOnly => 0.3,
    };
    if has_year_or_series && p == Pattern::TitleOnly {
        base + 0.05
    } else {
        base
    }
}

/// The clue for a file name (stem, without extension).
pub fn clue_from_file_name(stem: &str) -> Clue {
    let p = parse_name(stem);
    let c = confidence(p.pattern, p.year.is_some() || p.series.is_some());
    Clue {
        source: ClueSource::FileName,
        confidence: c,
        title: p.title,
        authors: p.authors,
        series: p.series,
        series_index: p.series_index,
        year: p.year,
        raw: stem.to_string(),
    }
}

/// The clue for a folder name. `depth` 0 is the folder next to the item. `as_item_name` is true
/// for the folder of an audiobook, whose name is the best title hint there is (like a file
/// name).
pub fn clue_from_folder(name: &str, depth: u8, as_item_name: bool) -> Clue {
    let mut p = parse_name(name);
    // A folder with no pattern is either an author (`Mary Shelley/`) or a title.
    if p.pattern == Pattern::TitleOnly || p.pattern == Pattern::IndexTitle {
        let title = p.title.take().unwrap_or_default();
        if looks_like_person(&title) {
            p.authors = split_authors(&title);
        } else if !title.is_empty() {
            p.title = Some(title);
        }
    }
    // Lower weight for each level up, and a ceiling below the file-name clues.
    let base = confidence(p.pattern, false).min(0.4);
    let weight = match (depth, as_item_name) {
        (0, true) => 1.0,
        (0, false) => 0.7,
        (1, _) => 0.5,
        _ => 0.3,
    };
    Clue {
        source: if as_item_name {
            ClueSource::FileName
        } else {
            ClueSource::Folder { depth }
        },
        confidence: (base * weight * 100.0).round() / 100.0,
        title: p.title,
        authors: p.authors,
        series: p.series,
        series_index: p.series_index,
        year: p.year,
        raw: name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> ParsedName {
        parse_name(s)
    }

    fn assert_parse(s: &str, title: &str, authors: &[&str]) {
        let p = parse(s);
        assert_eq!(p.title.as_deref(), Some(title), "title of {s:?}");
        let got: Vec<&str> = p.authors.iter().map(String::as_str).collect();
        assert_eq!(got, authors, "authors of {s:?}");
    }

    #[test]
    fn author_dash_title() {
        assert_parse("Poe - The Raven", "The Raven", &["Poe"]);
        assert_parse("Isaac Asimov - Foundation", "Foundation", &["Isaac Asimov"]);
        assert_parse("Isaac Asimov – Foundation", "Foundation", &["Isaac Asimov"]);
        assert_parse(
            "Frank Herbert - Dune - Part One",
            "Dune - Part One",
            &["Frank Herbert"],
        );
    }

    #[test]
    fn title_dash_author_when_only_the_right_side_is_a_name() {
        assert_parse(
            "The Left Hand of Darkness - Ursula K. Le Guin",
            "The Left Hand of Darkness",
            &["Ursula K. Le Guin"],
        );
        // Ambiguous by shape: the common layout `Author - Title` wins.
        assert_parse(
            "Dune Messiah - Frank Herbert",
            "Frank Herbert",
            &["Dune Messiah"],
        );
    }

    #[test]
    fn last_first_authors_are_flipped() {
        assert_parse(
            "Poe, Edgar Allan - The Raven",
            "The Raven",
            &["Edgar Allan Poe"],
        );
        assert_parse(
            "Shelley, Mary - Frankenstein",
            "Frankenstein",
            &["Mary Shelley"],
        );
    }

    #[test]
    fn title_by_author() {
        assert_parse(
            "Frankenstein by Mary Shelley",
            "Frankenstein",
            &["Mary Shelley"],
        );
        assert_parse(
            "Stand by Me by Stephen King",
            "Stand by Me",
            &["Stephen King"],
        );
        assert_parse(
            "the raven BY edgar allan poe",
            "the raven",
            &["edgar allan poe"],
        );
        assert_eq!(
            parse("Frankenstein by Mary Shelley").pattern,
            Pattern::TitleByAuthor
        );
    }

    #[test]
    fn year_in_parentheses() {
        let p = parse("Dune (1965)");
        assert_eq!(p.title.as_deref(), Some("Dune"));
        assert_eq!(p.year, Some(1965));
        let p = parse("Frank Herbert - Dune (1965)");
        assert_eq!((p.title.as_deref(), p.year), (Some("Dune"), Some(1965)));
        assert_eq!(p.authors, vec!["Frank Herbert"]);
    }

    #[test]
    fn series_index_title() {
        let p = parse("Discworld 03 - Equal Rites");
        assert_eq!(p.title.as_deref(), Some("Equal Rites"));
        assert_eq!(p.series.as_deref(), Some("Discworld"));
        assert_eq!(p.series_index.as_deref(), Some("3"));
        assert!(p.authors.is_empty());

        let p = parse("The Expanse Book 2 - Caliban's War");
        assert_eq!(p.series.as_deref(), Some("The Expanse"));
        assert_eq!(p.series_index.as_deref(), Some("2"));
        assert_eq!(p.title.as_deref(), Some("Caliban's War"));

        let p = parse("Dune #1 - Dune");
        assert_eq!(
            (p.series.as_deref(), p.series_index.as_deref()),
            (Some("Dune"), Some("1"))
        );

        let p = parse("Foundation 1.5 - A Side Story");
        assert_eq!(p.series_index.as_deref(), Some("1.5"));
    }

    #[test]
    fn author_series_title() {
        let p = parse("Terry Pratchett - Discworld 03 - Equal Rites");
        assert_eq!(p.authors, vec!["Terry Pratchett"]);
        assert_eq!(p.series.as_deref(), Some("Discworld"));
        assert_eq!(p.series_index.as_deref(), Some("3"));
        assert_eq!(p.title.as_deref(), Some("Equal Rites"));
        assert_eq!(p.pattern, Pattern::AuthorSeriesTitle);
    }

    #[test]
    fn series_in_parentheses_after_the_title() {
        let p = parse("Equal Rites (Discworld, #3)");
        assert_eq!(p.title.as_deref(), Some("Equal Rites"));
        assert_eq!(p.series.as_deref(), Some("Discworld"));
        assert_eq!(p.series_index.as_deref(), Some("3"));
    }

    #[test]
    fn leading_track_numbers_are_dropped() {
        assert_parse("03 - Chapter Three", "Chapter Three", &[]);
        assert_parse("12. The Library", "The Library", &[]);
    }

    #[test]
    fn noise_is_stripped() {
        assert_parse("Frankenstein [retail]", "Frankenstein", &[]);
        assert_parse("Frankenstein (z-lib.org)", "Frankenstein", &[]);
        assert_parse(
            "Mary Shelley - Frankenstein (Z-Library)",
            "Frankenstein",
            &["Mary Shelley"],
        );
        assert_parse("Dune [B07ABCDEF1] [epub]", "Dune", &[]);
        assert_parse("Dune (retail) (epub)", "Dune", &[]);
        assert_parse("Dune - www.example.com", "Dune", &[]);
        assert_parse("Frank_Herbert_-_Dune", "Dune", &["Frank Herbert"]);
        assert_parse("  Dune   ", "Dune", &[]);
        assert_parse("Dune (www.oceanofpdf.com)", "Dune", &[]);
    }

    #[test]
    fn meaningful_parentheses_survive() {
        assert_parse(
            "Dune (Illustrated Edition)",
            "Dune (Illustrated Edition)",
            &[],
        );
        assert_parse(
            "Poe - The Raven (annotated)",
            "The Raven (annotated)",
            &["Poe"],
        );
    }

    #[test]
    fn messy_real_world_names() {
        assert_parse(
            "Tolkien, J.R.R. - The Hobbit (1937) [retail]",
            "The Hobbit",
            &["J.R.R. Tolkien"],
        );
        assert_parse(
            "Neil Gaiman & Terry Pratchett - Good Omens",
            "Good Omens",
            &["Neil Gaiman", "Terry Pratchett"],
        );
        assert_parse(
            "Good Omens by Neil Gaiman and Terry Pratchett",
            "Good Omens",
            &["Neil Gaiman", "Terry Pratchett"],
        );
        assert_parse("pg11", "pg11", &[]);
        assert_parse("book (1)", "book (1)", &[]);
        assert_parse("Catch-22", "Catch-22", &[]);
        assert_parse("Fahrenheit 451", "Fahrenheit 451", &[]);
        assert_parse("1984", "1984", &[]);
    }

    #[test]
    fn empty_and_noise_only_names_give_nothing() {
        assert_eq!(parse("").title, None);
        assert_eq!(parse("[retail]").title, None);
        assert_eq!(parse("___").title, None);
    }

    #[test]
    fn unicode_names() {
        assert_parse(
            "Dostoïevski - Les Frères Karamazov",
            "Les Frères Karamazov",
            &["Dostoïevski"],
        );
        assert_parse("村上春樹 - 1Q84", "1Q84", &["村上春樹"]);
    }

    #[test]
    fn person_heuristic() {
        assert!(looks_like_person("Mary Shelley"));
        assert!(looks_like_person("J. R. R. Tolkien"));
        assert!(looks_like_person("Ursula K. Le Guin"));
        assert!(looks_like_person("Poe, Edgar Allan"));
        assert!(looks_like_person("Ludwig van Beethoven"));
        assert!(!looks_like_person("The Raven"));
        assert!(!looks_like_person(
            "The Raven and The Philosophy of Composition"
        ));
        assert!(!looks_like_person("Foundation"));
        assert!(!looks_like_person("Dune 1965"));
        assert!(!looks_like_person("Audiobooks"));
    }

    #[test]
    fn person_normalisation() {
        assert_eq!(normalise_person("Poe, Edgar Allan"), "Edgar Allan Poe");
        assert_eq!(normalise_person("Edgar Allan Poe"), "Edgar Allan Poe");
        assert_eq!(normalise_person("King, Stephen "), "Stephen King");
        assert_eq!(
            normalise_person("Martin Luther King, Jr."),
            "Martin Luther King, Jr."
        );
    }

    #[test]
    fn file_name_clue_has_confidence_and_source() {
        let c = clue_from_file_name("Poe - The Raven");
        assert_eq!(c.source, ClueSource::FileName);
        assert_eq!(c.title.as_deref(), Some("The Raven"));
        assert_eq!(c.authors, vec!["Poe"]);
        assert!(c.confidence > 0.3 && c.confidence <= 0.6);
        let none = clue_from_file_name("pg11");
        assert!(none.confidence < c.confidence);
    }

    #[test]
    fn folder_clues_are_weaker_than_file_clues() {
        let file = clue_from_file_name("Mary Shelley - Frankenstein");
        let author_folder = clue_from_folder("Mary Shelley", 0, false);
        assert_eq!(author_folder.authors, vec!["Mary Shelley"]);
        assert_eq!(author_folder.title, None);
        assert_eq!(author_folder.source, ClueSource::Folder { depth: 0 });
        assert!(author_folder.confidence < file.confidence);

        let title_folder = clue_from_folder("The Raven and The Philosophy of Composition", 0, true);
        assert_eq!(
            title_folder.title.as_deref(),
            Some("The Raven and The Philosophy of Composition")
        );
        assert_eq!(title_folder.source, ClueSource::FileName);

        let far = clue_from_folder("Terry Pratchett", 2, false);
        let near = clue_from_folder("Terry Pratchett", 0, false);
        assert!(far.confidence < near.confidence);
    }

    #[test]
    fn folder_with_author_and_title() {
        let c = clue_from_folder("Poe - The Raven", 0, true);
        assert_eq!(c.title.as_deref(), Some("The Raven"));
        assert_eq!(c.authors, vec!["Poe"]);
    }
}
