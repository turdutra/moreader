//! Series, volume and chapter from the names of comic and manga files and folders, in the style
//! of Kavita (ADR 0012). No IO: names in, a [`ComicName`] out.
//!
//! What it understands, case-insensitively:
//!
//! * volumes: `v01`, `Vol.2`, `Vol 2`, `Volume 3`, `Tome 4`; ranges (`v01-03`) give the first;
//! * chapters: `c003`, `Ch.10`, `Chapter 3`, `Ep 12`, `#001`, decimals (`c044.5`), ranges
//!   (`c001-005` gives 1);
//! * a bare number at the end (`Series 097`, `Series - 003`, `Akira 01`): three or more digits as
//!   written is a chapter, one or two is a volume (`097` is chapter 97, `01` is volume 1);
//! * specials: `SP`, `SP01`, `Special`, `Omake`, `OVA`, `One-shot`, `Extra`, at the end of a name
//!   or in parentheses. They get no volume or chapter of their own;
//! * noise: `[Group]` tags, `(Digital)`, `(2019)`, `(c2c)`, scanlator tags, underscores and dots
//!   used as spaces. A `(2016)` before the number stays in the series name (`Batman (2016)` and
//!   `Batman (2011)` are different series); one after it is dropped.
//!
//! The series is the text before the first marker, the title the text after the last one.
//! [`parse_folder`] reads the names of the folders above a file: `Vol 1` and `Chapter 3` folders
//! add a volume or chapter, `Specials` folders mark a special, the first other folder is the
//! series.

use regex::Regex;
use std::sync::LazyLock;

/// What one file name says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComicName {
    /// The text before the first volume or chapter marker, cleaned. `None` when the name has no
    /// such text (`Chapter 3`, `001`) or no marker at all (a standalone title).
    pub series: Option<String>,
    pub volume: Option<f64>,
    pub chapter: Option<f64>,
    /// The text after the last marker (`Vol.1 Ch.3 - The Beginning`), or, for a name with no
    /// markers at all, the whole cleaned name.
    pub title: Option<String>,
    /// `SP`, `Special`, `Omake`, `OVA`, `One-shot` or similar.
    pub special: bool,
    /// A `(2019)` in the name.
    pub year: Option<u16>,
    /// The number came from a bare number at the end (`Series 097`), not from a marker
    /// (`c097`, `v02`): it is a guess, and a `ComicInfo.xml` that says otherwise wins.
    pub bare_number: bool,
}

impl ComicName {
    /// The name has a volume or a chapter number.
    pub fn numbered(&self) -> bool {
        self.volume.is_some() || self.chapter.is_some()
    }
}

fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid regex")
}

const NUM: &str = r"(\d{1,4}(?:\.\d+)?)";
const RANGE: &str = r"(?:\s*[-–~]\s*(?:(?:vol(?:ume)?|ch(?:apter)?|c|v)\.?\s*)?\d{1,4}(?:\.\d+)?)?";
const AFTER: &str = r"(?:$|[\s\-–—,.)#\]])";

static VOLUME_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)(?:^|[\s\-–—,.\]])((?:volumes?|vol|tome|tomo|v)\.?\s*{NUM}{RANGE}){AFTER}"
    ))
});
static CHAPTER_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)(?:^|[\s\-–—,.\]_])((?:chapters?|chap|ch|c|episode|ep|issue|#)\.?\s*{NUM}{RANGE}){AFTER}"
    ))
});
/// A number at the very end: `Series 097`, `Series - 003`, `001`.
static TRAILING_NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?:^|[\s\-–—])({NUM}(?:\s*[-–~]\s*\d{{1,4}}(?:\.\d+)?)?)\s*$"
    ))
});
/// `Series - 003 - Title`.
static MIDDLE_NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"\s[-–]\s({NUM})\s[-–]\s")));
static SPECIAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)(?:^|[\s\-–—.])(?:sp|specials?|omake|ova|ona|oad|one[\s\-]?shots?|extras?|bonus|side[\s\-]stor(?:y|ies))(?:\s*\d{1,3})?\s*$",
    )
});
static FOLDER_VOLUME_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)^(?:volumes?|vol|v|tome|tomo|book)[\s._\-]*{NUM}{RANGE}$"
    ))
});
static FOLDER_CHAPTER_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)^(?:chapters?|chap|ch|c|episode|ep|issue)[\s._\-]*{NUM}{RANGE}$"
    ))
});
static FOLDER_SPECIAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?:specials?|extras?|omake|ova|oad|bonus|one[\s\-]?shots?|side[\s\-]stor(?:y|ies))$")
});
static SPACES_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));

/// Words inside parentheses or brackets that make the file a special.
fn is_special_word(text: &str) -> bool {
    let t = text.trim().to_ascii_lowercase();
    matches!(
        t.as_str(),
        "special"
            | "specials"
            | "omake"
            | "ova"
            | "ona"
            | "oad"
            | "one-shot"
            | "one shot"
            | "oneshot"
            | "extra"
            | "extras"
            | "bonus"
    )
}

fn year_of(text: &str) -> Option<u16> {
    let t = text.trim();
    (t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()))
        .then(|| t.parse::<u16>().ok())
        .flatten()
        .filter(|y| (1900..=2100).contains(y))
}

/// Underscores are spaces; so are dots in a name without any space (`One.Piece.v01`), except
/// the ones inside a number (`c044.5`).
fn spaced(stem: &str) -> String {
    let mut s = stem.replace('_', " ");
    if !s.contains(' ') && s.matches('.').count() >= 2 {
        let chars: Vec<char> = s.chars().collect();
        s = chars
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let digit_before = i > 0 && chars[i - 1].is_ascii_digit();
                let digit_after = chars.get(i + 1).is_some_and(char::is_ascii_digit);
                if c == '.' && !(digit_before && digit_after) {
                    ' '
                } else {
                    c
                }
            })
            .collect();
    }
    s
}

/// The groups of `text` delimited by `open` and `close` (not nested), as `(start, end, inner)`.
fn groups(text: &str, open: char, close: char) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        if c == open {
            start = Some(i);
        } else if c == close
            && let Some(s) = start.take()
        {
            out.push((s, i + c.len_utf8(), text[s + open.len_utf8()..i].to_owned()));
        }
    }
    out
}

/// `text` with the same length where everything inside `(...)` and `[...]` is blanked, so
/// markers are only looked for in the real name.
fn masked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '(' | '[' => {
                depth += 1;
                out.push_str(&" ".repeat(c.len_utf8()));
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                out.push_str(&" ".repeat(c.len_utf8()));
            }
            _ if depth > 0 => out.push_str(&" ".repeat(c.len_utf8())),
            c => out.push(c),
        }
    }
    out
}

/// What cleaning a piece of a name found.
struct Cleaned {
    text: String,
    year: Option<u16>,
    special: bool,
}

/// Remove `[...]` groups and `(...)` groups from `text`; a `(year)` stays when `keep_year`.
fn clean_noise(text: &str, keep_year: bool) -> Cleaned {
    let mut found_year = None;
    let mut special = false;
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    for (open, close) in [('[', ']'), ('(', ')')] {
        for (s, e, inner) in groups(text, open, close) {
            if is_special_word(&inner) {
                special = true;
            }
            if open == '(' && year_of(&inner).is_some() {
                found_year = found_year.or(year_of(&inner));
                if keep_year {
                    continue;
                }
            }
            cuts.push((s, e));
        }
    }
    cuts.sort_unstable();
    let mut out = String::new();
    let mut at = 0;
    for (s, e) in cuts {
        if s >= at {
            out.push_str(&text[at..s]);
            at = e;
        }
    }
    out.push_str(&text[at..]);
    Cleaned {
        text: tidy(&out),
        year: found_year,
        special,
    }
}

/// Collapse spaces and trim separators from both ends.
fn tidy(text: &str) -> String {
    let collapsed = SPACES_RE.replace_all(text, " ");
    collapsed
        .trim_matches(|c: char| {
            c.is_whitespace() || matches!(c, '-' | '–' | '—' | '_' | ',' | ':' | '.')
        })
        .trim_end_matches(" -")
        .trim()
        .to_owned()
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok().filter(|n: &f64| n.is_finite())
}

/// A match of a marker regex: the numbers and where the marker sits.
struct Marker {
    first: f64,
    start: usize,
    end: usize,
}

fn find_marker(re: &Regex, masked: &str) -> Option<Marker> {
    re.captures_iter(masked).find_map(|caps| {
        let core = caps.get(1)?;
        let first = number(caps.get(2)?.as_str())?;
        // `v2019` is a year, not a volume.
        let whole_digits = caps.get(2)?.as_str();
        if whole_digits.len() == 4
            && !whole_digits.contains('.')
            && (1900..=2100).contains(&(first as i32))
        {
            return None;
        }
        Some(Marker {
            first,
            start: core.start(),
            end: core.end(),
        })
    })
}

/// Parse the name of a comic file, without its extension.
pub fn parse_file_stem(stem: &str) -> ComicName {
    let text = spaced(stem.trim());
    let mask = masked(&text);
    let mut name = ComicName::default();

    let volume = find_marker(&VOLUME_RE, &mask);
    let chapter = find_marker(&CHAPTER_RE, &mask);
    name.volume = volume.as_ref().map(|m| m.first);
    name.chapter = chapter.as_ref().map(|m| m.first);
    let mut spans: Vec<(usize, usize)> = [&volume, &chapter]
        .into_iter()
        .flatten()
        .map(|m| (m.start, m.end))
        .collect();

    if spans.is_empty() {
        // A bare number: `Series 097`, `Series - 003`, `Series - 003 - Title`, `01`.
        let bare = TRAILING_NUMBER_RE
            .captures(&mask)
            .and_then(|c| {
                let whole = c.get(1)?;
                let digits = c.get(2)?;
                Some((whole.start(), whole.end(), digits.as_str().to_owned()))
            })
            .or_else(|| {
                MIDDLE_NUMBER_RE.captures(&mask).and_then(|c| {
                    let digits = c.get(1)?;
                    Some((digits.start(), digits.end(), digits.as_str().to_owned()))
                })
            });
        if let Some((start, end, digits)) = bare
            && let Some(value) = number(&digits)
            && year_of(&digits).is_none()
        {
            let width = digits.split('.').next().map_or(0, str::len);
            if width >= 3 {
                name.chapter = Some(value);
            } else {
                name.volume = Some(value);
            }
            name.bare_number = true;
            spans.push((start, end));
        }
    }

    let (series_part, title_part) = match (
        spans.iter().map(|s| s.0).min(),
        spans.iter().map(|s| s.1).max(),
    ) {
        (Some(first), Some(last)) => (&text[..first], &text[last..]),
        _ => ("", text.as_str()),
    };
    let numbered = !spans.is_empty();

    // A year before the number belongs to the series; one after it is noise.
    let series = clean_noise(series_part, true);
    let title = clean_noise(title_part, false);
    name.year = series.year.or(title.year);
    name.special = series.special || title.special;

    if numbered {
        name.series = Some(series.text).filter(|s| !s.is_empty());
        name.title = Some(title.text).filter(|s| !s.is_empty());
    } else {
        name.title = Some(title.text).filter(|s| !s.is_empty());
    }

    // A special at the end: `Series - Omake`, `Series SP01`, `Series Special`.
    if let Some(tail) = name.title.clone()
        && let Some(m) = SPECIAL_RE.find(&tail)
    {
        name.special = true;
        let before = tidy(&tail[..m.start()]);
        if numbered {
            // `Series v01 Omake`: the title is just the special word, keep it.
        } else if before.is_empty() {
            // The whole name is the special word (`Omake`): it stays the title.
        } else {
            name.series = Some(before);
            name.title = Some(tidy(&tail[m.start()..]));
        }
    }
    name
}

/// What a folder above a comic file says.
#[derive(Debug, Clone, PartialEq)]
pub enum FolderRole {
    /// `Vol 1`, `Volume 02`.
    Volume(f64),
    /// `Chapter 3`, `c010`.
    Chapter(f64),
    /// `Specials`, `Extras`, `Omake`.
    Special,
    /// Any other folder: the name of the series (cleaned), with the year kept.
    Series(String),
}

/// Read the name of a folder.
pub fn parse_folder(name: &str) -> FolderRole {
    let cleaned = clean_noise(&spaced(name.trim()), true);
    let text = cleaned.text;
    if let Some(c) = FOLDER_VOLUME_RE.captures(&text)
        && let Some(v) = number(&c[1])
    {
        return FolderRole::Volume(v);
    }
    if let Some(c) = FOLDER_CHAPTER_RE.captures(&text)
        && let Some(v) = number(&c[1])
    {
        return FolderRole::Chapter(v);
    }
    if FOLDER_SPECIAL_RE.is_match(&text) {
        return FolderRole::Special;
    }
    FolderRole::Series(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(stem: &str) -> ComicName {
        parse_file_stem(stem)
    }

    #[track_caller]
    fn check(
        stem: &str,
        series: Option<&str>,
        volume: Option<f64>,
        chapter: Option<f64>,
        title: Option<&str>,
    ) {
        let n = parse(stem);
        assert_eq!(n.series.as_deref(), series, "series of {stem:?}: {n:?}");
        assert_eq!(n.volume, volume, "volume of {stem:?}: {n:?}");
        assert_eq!(n.chapter, chapter, "chapter of {stem:?}: {n:?}");
        assert_eq!(n.title.as_deref(), title, "title of {stem:?}: {n:?}");
    }

    #[test]
    fn volume_and_chapter_markers() {
        check(
            "One Piece v01 c001",
            Some("One Piece"),
            Some(1.0),
            Some(1.0),
            None,
        );
        check("One Piece v01", Some("One Piece"), Some(1.0), None, None);
        check(
            "One Piece c1001",
            Some("One Piece"),
            None,
            Some(1001.0),
            None,
        );
        check("Naruto Vol.12", Some("Naruto"), Some(12.0), None, None);
        check("Naruto Vol 12", Some("Naruto"), Some(12.0), None, None);
        check("Naruto Volume 12", Some("Naruto"), Some(12.0), None, None);
        check("Naruto Chapter 7", Some("Naruto"), None, Some(7.0), None);
        check("Naruto Ch.7", Some("Naruto"), None, Some(7.0), None);
        check("Naruto ch 7", Some("Naruto"), None, Some(7.0), None);
        check(
            "Les Légendaires Tome 4",
            Some("Les Légendaires"),
            Some(4.0),
            None,
            None,
        );
        check("Series Episode 12", Some("Series"), None, Some(12.0), None);
        check(
            "Tower of God Ep.100",
            Some("Tower of God"),
            None,
            Some(100.0),
            None,
        );
    }

    #[test]
    fn group_tags_and_digital_noise_are_removed() {
        check(
            "[Group] Berserk - Vol.02 Ch.010 (Digital)",
            Some("Berserk"),
            Some(2.0),
            Some(10.0),
            None,
        );
        check(
            "[Some Scans] Vinland Saga - c100 [Mangadex] (Digital) (1r0n)",
            Some("Vinland Saga"),
            None,
            Some(100.0),
            None,
        );
        check(
            "Vagabond v03 (c2c)",
            Some("Vagabond"),
            Some(3.0),
            None,
            None,
        );
        check(
            "Bleach v10 (2004) (Digital) (danke-Empire)",
            Some("Bleach"),
            Some(10.0),
            None,
            None,
        );
        assert_eq!(parse("Bleach v10 (2004) (Digital)").year, Some(2004));
    }

    #[test]
    fn bare_numbers_follow_the_digit_width() {
        // Three or more digits: a chapter. One or two: a volume.
        check(
            "Chainsaw Man 097",
            Some("Chainsaw Man"),
            None,
            Some(97.0),
            None,
        );
        check(
            "Chainsaw Man - 097",
            Some("Chainsaw Man"),
            None,
            Some(97.0),
            None,
        );
        check(
            "Akira 01 (1988) (Digital)",
            Some("Akira"),
            Some(1.0),
            None,
            None,
        );
        check("Akira 5", Some("Akira"), Some(5.0), None, None);
        check(
            "Series - 003 - The Beginning",
            Some("Series"),
            None,
            Some(3.0),
            Some("The Beginning"),
        );
        check("001", None, None, Some(1.0), None);
        check("07", None, Some(7.0), None, None);
        check(
            "Mob Psycho 100 v03",
            Some("Mob Psycho 100"),
            Some(3.0),
            None,
            None,
        );
        // A year is not a number.
        check("Series 2019", None, None, None, Some("Series 2019"));
    }

    #[test]
    fn decimal_chapters_and_ranges() {
        check(
            "Spy x Family - c044.5",
            Some("Spy x Family"),
            None,
            Some(44.5),
            None,
        );
        check(
            "Spy x Family c10.5",
            Some("Spy x Family"),
            None,
            Some(10.5),
            None,
        );
        check(
            "Spy x Family 044.5",
            Some("Spy x Family"),
            None,
            Some(44.5),
            None,
        );
        check("Series c001-005", Some("Series"), None, Some(1.0), None);
        check("Series v01-03", Some("Series"), Some(1.0), None, None);
        check(
            "Series Vol.01-Vol.05",
            Some("Series"),
            Some(1.0),
            None,
            None,
        );
        check("Series 001-010", Some("Series"), None, Some(1.0), None);
    }

    #[test]
    fn issue_numbers_and_the_year_of_western_comics() {
        let n = parse("Batman (2016) #001");
        assert_eq!(n.series.as_deref(), Some("Batman (2016)"));
        assert_eq!((n.volume, n.chapter), (None, Some(1.0)));
        assert_eq!(n.year, Some(2016));
        let n = parse("Batman (2011) #052");
        assert_eq!(
            n.series.as_deref(),
            Some("Batman (2011)"),
            "other series, other year"
        );
        let n = parse("Saga #12 (2013)");
        assert_eq!(n.series.as_deref(), Some("Saga"));
        assert_eq!(n.chapter, Some(12.0));
        assert_eq!(n.year, Some(2013));
        let n = parse("The Amazing Spider-Man 036");
        assert_eq!(n.series.as_deref(), Some("The Amazing Spider-Man"));
        assert_eq!(n.chapter, Some(36.0));
    }

    #[test]
    fn titles_after_the_numbers() {
        check(
            "Berserk Vol.1 Ch.3 - The Brand",
            Some("Berserk"),
            Some(1.0),
            Some(3.0),
            Some("The Brand"),
        );
        check(
            "Berserk c003 - The Brand",
            Some("Berserk"),
            None,
            Some(3.0),
            Some("The Brand"),
        );
    }

    #[test]
    fn specials_have_no_numbers_of_their_own() {
        let n = parse("Chainsaw Man - Omake");
        assert!(n.special);
        assert_eq!(n.series.as_deref(), Some("Chainsaw Man"));
        assert!(!n.numbered());
        let n = parse("Berserk SP01");
        assert!(n.special);
        assert_eq!(n.series.as_deref(), Some("Berserk"));
        assert!(!n.numbered());
        let n = parse("Fullmetal Alchemist Special");
        assert!(n.special);
        assert_eq!(n.series.as_deref(), Some("Fullmetal Alchemist"));
        let n = parse("Fire Punch (One-shot)");
        assert!(n.special);
        assert_eq!(n.title.as_deref(), Some("Fire Punch"));
        let n = parse("Haikyuu OVA");
        assert!(n.special);
        assert_eq!(n.series.as_deref(), Some("Haikyuu"));
        let n = parse("Omake");
        assert!(n.special);
        assert_eq!(n.title.as_deref(), Some("Omake"));
        assert_eq!(n.series, None);
        // A special with a volume keeps it.
        let n = parse("Series v02 Omake");
        assert!(n.special);
        assert_eq!(n.volume, Some(2.0));
        // The word at the start of a title is only a word.
        let n = parse("Special Forces v01");
        assert!(!n.special);
        assert_eq!(n.series.as_deref(), Some("Special Forces"));
    }

    #[test]
    fn standalone_titles_have_no_series() {
        let n = parse("Akira");
        assert_eq!(
            (n.series.clone(), n.title.as_deref()),
            (None, Some("Akira"))
        );
        assert!(!n.numbered() && !n.special);
        let n = parse("Maus (Digital)");
        assert_eq!(n.title.as_deref(), Some("Maus"));
        let n = parse("Watchmen - The Deluxe Edition");
        assert_eq!(n.title.as_deref(), Some("Watchmen - The Deluxe Edition"));
    }

    #[test]
    fn separators_used_as_spaces() {
        check(
            "One_Piece_v01_c001",
            Some("One Piece"),
            Some(1.0),
            Some(1.0),
            None,
        );
        check(
            "One.Piece.v01.c001",
            Some("One Piece"),
            Some(1.0),
            Some(1.0),
            None,
        );
        check("Dr.Stone.c100.5", Some("Dr Stone"), None, Some(100.5), None);
        check(
            "  Padded  Name   v02  ",
            Some("Padded Name"),
            Some(2.0),
            None,
            None,
        );
    }

    #[test]
    fn names_that_only_look_like_markers_are_left_alone() {
        // `c` and `v` inside words, `V for Vendetta`, `Vol` without a number.
        check("Vendetta", None, None, None, Some("Vendetta"));
        check(
            "V for Vendetta v01",
            Some("V for Vendetta"),
            Some(1.0),
            None,
            None,
        );
        check(
            "Cells at Work v02",
            Some("Cells at Work"),
            Some(2.0),
            None,
            None,
        );
        check("Voltron", None, None, None, Some("Voltron"));
        check("Vol", None, None, None, Some("Vol"));
        let n = parse("Series v2019");
        assert_eq!(n.volume, None, "a year is not a volume");
    }

    #[test]
    fn folders_say_series_volume_chapter_or_special() {
        assert_eq!(parse_folder("Vol 1"), FolderRole::Volume(1.0));
        assert_eq!(parse_folder("Volume 02"), FolderRole::Volume(2.0));
        assert_eq!(parse_folder("v03"), FolderRole::Volume(3.0));
        assert_eq!(parse_folder("Chapter 10.5"), FolderRole::Chapter(10.5));
        assert_eq!(parse_folder("c010"), FolderRole::Chapter(10.0));
        assert_eq!(parse_folder("Specials"), FolderRole::Special);
        assert_eq!(parse_folder("Omake"), FolderRole::Special);
        assert_eq!(
            parse_folder("One Piece"),
            FolderRole::Series("One Piece".into())
        );
        assert_eq!(
            parse_folder("[Group] Berserk (Digital)"),
            FolderRole::Series("Berserk".into())
        );
        assert_eq!(
            parse_folder("Batman (2016)"),
            FolderRole::Series("Batman (2016)".into())
        );
        assert_eq!(parse_folder("Vol"), FolderRole::Series("Vol".into()));
        assert_eq!(
            parse_folder("Violet Evergarden"),
            FolderRole::Series("Violet Evergarden".into())
        );
    }
}
