//! Finding duplicates (ADR 0039, 12): whether two works may be one book that is there twice. Pure
//! functions; `db::duplicates` reads the library and builds the blocks in which works are compared.
//!
//! This only *suggests*: a person decides. It is wider than [`crate::link`], which joins works by
//! itself, and still, when unsure, two works are different.
//!
//! # Nearly the same title
//! - Titles are folded ([`fold`]). Edition words ("Unabridged", "2nd edition", "A Novel") are
//!   taken off, and so is a subtitle that only one side has.
//! - Small typing differences count, more of them the longer the title: none under 8 letters, one
//!   under 20, two from there. Only inside a word of five letters or more, whose first and last
//!   letter agree: "Tower" is not "Power", "Witch" is not "Witches".
//! - At least one author in common, who may be credited in full on one and in short on the other
//!   ("Machado de Assis", "Joaquim Maria Machado de Assis"; "H. G. Wells", "Herbert George Wells").
//!
//! # Never one book
//! Different numbers (in the title or in the series), two languages, an abridged and a full
//! reading, a study guide or a graphic novel and the book, collected works, and comics unless
//! series, number and language agree. [`Candidate::certainly_differs`] also keeps such two out of one
//! group that a third work would otherwise join them into.

use std::collections::BTreeSet;

use crate::link::{ARTICLES, PLACEHOLDER_TITLES, author_keys, fold, isbn13};

/// Two readings of one book do not differ by more than this share of the longer one.
const DURATION_TOLERANCE: f64 = 0.15;

/// Words that say which printing it is, not which book. A part of a title that is made of these
/// (and [`EDITION_FILLERS`], and ordinals) is dropped.
const EDITION_WORDS: &[&str] = &[
    "edition",
    "edicao",
    "edicion",
    "ed",
    "unabridged",
    "illustrated",
    "ilustrada",
    "ilustrado",
    "annotated",
    "ebook",
    "audiobook",
];
/// Of [`EDITION_WORDS`], those that also come off the end of a title without punctuation.
const TRAILING_EDITION_WORDS: &[&str] = &[
    "edition",
    "edicao",
    "edicion",
    "unabridged",
    "ebook",
    "audiobook",
];
const EDITION_FILLERS: &[&str] = &[
    "a",
    "the",
    "anniversary",
    "special",
    "deluxe",
    "collectors",
    "definitive",
    "revised",
    "revisada",
    "revisado",
    "updated",
    "expanded",
    "kindle",
    "edicao",
    "de",
    "aniversario",
];
/// A whole subtitle that only says what kind of book it is.
const GENRE_SUBTITLES: &[&str] = &[
    "a novel",
    "novel",
    "a thriller",
    "um romance",
    "romance",
    "una novela",
    "roman",
];

const ABRIDGED: &[&str] = &[
    "abridged",
    "abridgement",
    "abridgment",
    "condensed",
    "adapted",
    "resumido",
    "resumida",
    "condensado",
    "condensada",
    "adaptado",
    "adaptada",
    "abrege",
];
/// What makes a book about, or made from, another one. Each is its own kind.
const DERIVED: &[&str] = &[
    "study guide",
    "reading guide",
    "guia de estudo",
    "guia de leitura",
    "summary",
    "resumo",
    "analysis",
    "companion",
    "workbook",
    "sparknotes",
    "cliffsnotes",
    "graphic novel",
    "graphic adaptation",
    "manga",
    "comic",
    "quadrinhos",
];
/// Titles of collections say too little to be compared: two of them are rarely one book.
const COLLECTED: &[&str] = &[
    "complete works",
    "collected",
    "selected",
    "complete novels",
    "complete stories",
    "complete poems",
    "omnibus",
    "box set",
    "boxed set",
    "anthology",
    "antologia",
    "obras completas",
    "obra completa",
    "contos completos",
    "poesia completa",
    "works of",
];

const ROMAN: &[&str] = &[
    "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv",
    "xvi", "xvii", "xviii", "xix", "xx", "xxi", "xxii", "xxiii", "xxiv", "xxv",
];
/// Numbers in words, English and Portuguese ("um" and "uma" are articles).
const NUMBER_WORDS: &[(&str, u32)] = &[
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("first", 1),
    ("second", 2),
    ("third", 3),
    ("fourth", 4),
    ("fifth", 5),
    ("dois", 2),
    ("duas", 2),
    ("tres", 3),
    ("quatro", 4),
    ("cinco", 5),
    ("seis", 6),
    ("sete", 7),
    ("oito", 8),
    ("nove", 9),
    ("dez", 10),
    ("primeiro", 1),
    ("primeira", 1),
    ("segundo", 2),
    ("segunda", 2),
    ("terceiro", 3),
    ("terceira", 3),
];

/// What is known about a work.
#[derive(Debug, Clone, Default)]
pub struct Facts<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    /// The people credited as author.
    pub authors: &'a [String],
    pub series_id: Option<i64>,
    pub series_index: Option<f64>,
    pub volume: Option<f64>,
    pub chapter: Option<f64>,
    /// The last number of a file that holds several (`v01-03`).
    pub volume_end: Option<f64>,
    pub chapter_end: Option<f64>,
    pub language: Option<&'a str>,
    /// It has a comic among its items.
    pub comic: bool,
    /// It has an ebook (anything read that is not a comic).
    pub ebook: bool,
    /// It has an audiobook.
    pub audio: bool,
    /// The length of its audiobook.
    pub duration_s: Option<f64>,
}

/// A work prepared for comparison: everything is folded once.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// The main title's words, without a leading article.
    main: Vec<String>,
    subtitle: Vec<String>,
    /// Numbers of the title and subtitle, sorted.
    numbers: Vec<u32>,
    abridged: bool,
    derived: Vec<usize>,
    collected: bool,
    placeholder: bool,
    authors: BTreeSet<String>,
    series_id: Option<i64>,
    series_index: Option<f64>,
    volume: Option<f64>,
    chapter: Option<f64>,
    ends: (Option<f64>, Option<f64>),
    language: Option<String>,
    comic: bool,
    ebook: bool,
    audio: bool,
    duration_s: Option<f64>,
}

fn words(text: &str) -> Vec<String> {
    fold(text).split_whitespace().map(str::to_owned).collect()
}

/// `10`, `10th`, `2a` (folded from `2ª`).
fn number_of(word: &str) -> Option<u32> {
    let digits = word.trim_end_matches(char::is_alphabetic);
    if !digits.is_empty() && word.len() - digits.len() <= 2 {
        return digits.parse().ok();
    }
    if let Some(at) = ROMAN.iter().position(|r| *r == word) {
        return u32::try_from(at + 1).ok();
    }
    NUMBER_WORDS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, n)| *n)
}

/// Made of edition words only, with at least one that says so.
fn is_edition(words: &[String]) -> bool {
    let ordinal =
        |w: &str| w.starts_with(|c: char| c.is_ascii_digit()) && w.ends_with(char::is_alphabetic);
    words.iter().any(|w| EDITION_WORDS.contains(&w.as_str()))
        && words.iter().all(|w| {
            EDITION_WORDS.contains(&w.as_str())
                || EDITION_FILLERS.contains(&w.as_str())
                || ordinal(w)
        })
}

/// `Title (Unabridged)` is `Title` and `["Unabridged"]`.
fn parentheses(title: &str) -> (String, Vec<String>) {
    let (mut outside, mut inside) = (String::new(), Vec::new());
    let (mut depth, mut current) = (0_u32, String::new());
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    inside.push(std::mem::take(&mut current));
                }
            }
            _ if depth > 0 => current.push(c),
            _ => outside.push(c),
        }
    }
    if !current.is_empty() {
        inside.push(current);
    }
    (outside, inside)
}

/// The main title and what follows its first `:` or dash.
fn split_subtitle(title: &str) -> (&str, Option<&str>) {
    [":", " - ", " – ", " — "]
        .iter()
        .filter_map(|separator| title.find(separator).map(|at| (at, separator.len())))
        .min()
        .map_or((title, None), |(at, len)| {
            (&title[..at], Some(&title[at + len..]))
        })
}

fn primary_language(code: &str) -> Option<String> {
    let primary = code.split(['-', '_']).next()?.trim().to_ascii_lowercase();
    let short = match primary.as_str() {
        "" | "und" | "mul" | "zxx" => return None,
        "eng" => "en",
        "por" => "pt",
        "spa" => "es",
        "fre" | "fra" => "fr",
        "ger" | "deu" => "de",
        "ita" => "it",
        "jpn" => "ja",
        other => other,
    };
    Some(short.to_owned())
}

impl Candidate {
    pub fn new(facts: &Facts<'_>) -> Self {
        let (outside, mut inside) = parentheses(facts.title);
        // A title that is all in brackets stays as it is.
        let outside = if fold(&outside).is_empty() {
            inside.clear();
            facts.title.to_owned()
        } else {
            outside
        };
        let (head, tail) = split_subtitle(&outside);
        let mut main = words(head);
        let mut rest: Vec<Vec<String>> =
            tail.into_iter().chain(facts.subtitle).map(words).collect();
        // "(Series, #2)" says no more than the series index the work already has.
        rest.extend(inside.iter().map(|part| words(part)).filter(|part| {
            let numbers: Vec<u32> = part.iter().filter_map(|w| number_of(w)).collect();
            let known = |n: &u32| {
                facts
                    .series_index
                    .is_some_and(|i| (i - f64::from(*n)).abs() < 1e-9)
            };
            numbers.is_empty() || !numbers.iter().all(known)
        }));

        // The markers are read before anything is taken off.
        let everything = format!(
            " {} {} ",
            fold(facts.title),
            facts.subtitle.map(fold).unwrap_or_default()
        );
        // Nearly no title has any of them: first whether it is there at all.
        let has = |phrase: &str| {
            everything.contains(phrase) && everything.contains(&format!(" {phrase} "))
        };

        for at in (1..main.len()).rev() {
            let end = &main[at..];
            if is_edition(end)
                && end
                    .iter()
                    .any(|w| TRAILING_EDITION_WORDS.contains(&w.as_str()))
            {
                main.truncate(at);
            }
        }
        rest.retain(|part| {
            !part.is_empty() && !is_edition(part) && !GENRE_SUBTITLES.contains(&&*part.join(" "))
        });
        let mut subtitle: Vec<String> = Vec::new();
        for part in rest {
            // A subtitle written in the title and in its own field is one.
            if !subtitle.ends_with(&part) {
                subtitle.extend(part);
            }
        }
        if main.len() > 1 && ARTICLES.contains(&main[0].as_str()) {
            main.remove(0);
        }
        let mut numbers: Vec<u32> = main
            .iter()
            .chain(&subtitle)
            .filter_map(|w| number_of(w))
            .collect();
        numbers.sort_unstable();
        // "Henry V" is "Henry 5", "Part Two" is "Part 2".
        for word in main.iter_mut().chain(&mut subtitle) {
            if let Some(n) = number_of(word) {
                *word = n.to_string();
            }
        }

        let joined = main.join(" ");
        Self {
            placeholder: joined.is_empty() || PLACEHOLDER_TITLES.contains(&joined.as_str()),
            main,
            subtitle,
            numbers,
            abridged: ABRIDGED.iter().any(|w| has(w)),
            derived: (0..DERIVED.len()).filter(|&i| has(DERIVED[i])).collect(),
            collected: COLLECTED.iter().any(|w| has(w)),
            authors: author_keys(facts.authors.iter().map(String::as_str)),
            series_id: facts.series_id,
            series_index: facts.series_index,
            volume: facts.volume,
            chapter: facts.chapter,
            ends: (facts.volume_end, facts.chapter_end),
            language: facts.language.and_then(primary_language),
            comic: facts.comic,
            ebook: facts.ebook,
            audio: facts.audio,
            duration_s: facts.duration_s.filter(|d| *d > 0.0),
        }
    }

    /// What works must share to be compared at all, so that no library is compared all with all.
    /// Two works for which [`Self::nearly_the_same`] holds have a key in common.
    pub fn block_keys(&self) -> Vec<String> {
        if self.comic {
            if self.series_id.is_none() || self.number().is_none() {
                return Vec::new();
            }
            return vec![format!(
                "c {:?} {:?} {:?} {:?} {:?} {:?}",
                self.series_id,
                self.series_index,
                self.volume,
                self.chapter,
                self.ends,
                self.language
            )];
        }
        let Some(first) = self.main.first().and_then(|w| w.chars().next()) else {
            return Vec::new();
        };
        if self.placeholder || self.collected {
            return Vec::new();
        }
        // By surname: the rest of a name may be written in several ways.
        let surnames: BTreeSet<&str> = self.authors.iter().map(|a| surname(a)).collect();
        surnames
            .into_iter()
            .map(|a| format!("{first}{a}"))
            .collect()
    }

    fn number(&self) -> Option<f64> {
        self.volume.or(self.chapter).or(self.series_index)
    }

    /// Comics: one series, one number, one language.
    fn same_issue(&self, other: &Self) -> bool {
        self.series_id.is_some()
            && self.number().is_some()
            && self.series_id == other.series_id
            && self.series_index == other.series_index
            && self.volume == other.volume
            && self.chapter == other.chapter
            && self.ends == other.ends
            && self.language == other.language
    }

    /// Whether the two cannot be one book, whatever their files or identifiers say.
    pub fn certainly_differs(&self, other: &Self) -> bool {
        if self.comic || other.comic {
            return !(self.comic && other.comic && self.same_issue(other));
        }
        let numbers = |a: Option<f64>, b: Option<f64>| matches!((a, b), (Some(a), Some(b)) if (a - b).abs() > 1e-9);
        let lengths = matches!((self.duration_s, other.duration_s), (Some(a), Some(b))
            if (a - b).abs() > a.max(b) * DURATION_TOLERANCE);
        numbers(self.series_index, other.series_index)
            || numbers(self.volume, other.volume)
            || numbers(self.chapter, other.chapter)
            || self.ends != other.ends
            || matches!((&self.language, &other.language), (Some(a), Some(b)) if a != b)
            || self.numbers != other.numbers
            || self.abridged != other.abridged
            || lengths
            || self.derived != other.derived
            || (!self.subtitle.is_empty()
                && !other.subtitle.is_empty()
                && !nearly(&self.subtitle, &other.subtitle))
    }

    /// Nearly the same title and an author in common (comics: the same issue of a series).
    pub fn nearly_the_same(&self, other: &Self) -> bool {
        if self.certainly_differs(other) {
            return false;
        }
        if self.comic {
            return true;
        }
        !(self.placeholder || other.placeholder || self.collected || other.collected)
            && self
                .authors
                .iter()
                .any(|a| other.authors.iter().any(|b| same_person(a, b)))
            && nearly(&self.main, &other.main)
    }

    /// One has only an ebook and the other only an audiobook: the pair that
    /// [`crate::link`] joins by itself.
    pub fn formats_differ(&self, other: &Self) -> bool {
        let only = |c: &Self, ebook: bool| !c.comic && c.ebook == ebook && c.audio != ebook;
        (only(self, true) && only(other, false)) || (only(self, false) && only(other, true))
    }
}

/// The last word of a folded name.
fn surname(name: &str) -> &str {
    name.rsplit(' ').next().unwrap_or(name)
}

/// One name, or one in full and the other in short: the surname is the same, and the other words
/// of the shorter one are in the longer one in their order, as they are or as initials. A surname
/// alone says too little.
fn same_person(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if surname(a) != surname(b) {
        return false;
    }
    let given = |name: &str| -> Vec<String> {
        let mut words: Vec<String> = name.split(' ').map(ToOwned::to_owned).collect();
        words.pop();
        words
    };
    let (a, b) = (given(a), given(b));
    // "JK Rowling" and "J. K. Rowling".
    if !a.is_empty() && a.concat() == b.concat() {
        return true;
    }
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if short.is_empty() {
        return false;
    }
    let initial = |one: &str, other: &str| one.chars().count() == 1 && other.starts_with(one);
    let mut rest = long.iter();
    short
        .iter()
        .all(|word| rest.any(|w| w == word || initial(w, word) || initial(word, w)))
}

/// Equal, but for spaces ("Spider Man", "Spiderman") or small typing differences.
fn nearly(a: &[String], b: &[String]) -> bool {
    if a == b {
        return true;
    }
    let (joined_a, joined_b) = (a.concat(), b.concat());
    if joined_a == joined_b {
        return true;
    }
    let mut budget = match joined_a.chars().count().min(joined_b.chars().count()) {
        0..8 => 0,
        8..20 => 1,
        _ => 2,
    };
    if a.len() != b.len() {
        return false;
    }
    for (x, y) in a.iter().zip(b).filter(|(x, y)| x != y) {
        let (x, y): (Vec<char>, Vec<char>) = (x.chars().collect(), y.chars().collect());
        if x.len().min(y.len()) < 5
            || x.len().abs_diff(y.len()) > budget
            || x.first() != y.first()
            || !(x.last() == y.last() || swapped_ends(&x, &y))
        {
            return false;
        }
        let distance = distance(&x, &y);
        if distance > budget {
            return false;
        }
        budget -= distance;
    }
    true
}

/// "Neuromancre": only the last two letters changed places.
fn swapped_ends(a: &[char], b: &[char]) -> bool {
    let n = a.len();
    n == b.len()
        && n > 2
        && a[n - 1] == b[n - 2]
        && a[n - 2] == b[n - 1]
        && a[..n - 2] == b[..n - 2]
}

/// Letters added, left out, changed or swapped with their neighbour.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut next = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let changed = usize::from(a[i - 1] != b[j - 1]);
            next[j] = (row[j] + 1).min(next[j - 1] + 1).min(row[j - 1] + changed);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                next[j] = next[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut row, next);
    }
    row[b.len()]
}

/// The ISBN (13 digits, also for an ISBN-10) and the ASIN as works are compared by them. A
/// number that cannot be an ISBN is none: files carry all sorts of placeholders.
pub fn identifiers(isbn: Option<&str>, asin: Option<&str>) -> Vec<String> {
    let isbn = isbn.map(isbn13).filter(|v| {
        (v.starts_with("978") || v.starts_with("979"))
            && v.len() == 13
            && v.bytes().all(|b| b.is_ascii_digit())
            && v.bytes()
                .zip([1, 3].into_iter().cycle())
                .map(|(b, weight)| u32::from(b - b'0') * weight)
                .sum::<u32>()
                % 10
                == 0
    });
    let asin = asin
        .map(|a| a.trim().to_ascii_uppercase())
        .filter(|a| a.len() == 10 && a.bytes().all(|b| b.is_ascii_alphanumeric()));
    // An ASIN that is the book's ISBN-10 says no more than the ISBN does.
    isbn.into_iter()
        .map(|v| format!("isbn {v}"))
        .chain(asin.map(|v| format!("asin {v}")))
        .collect()
}

/// Why two works may be one book, the surest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// They have a file in common.
    SameFile,
    /// One ISBN or ASIN.
    SameId,
    /// Nearly the same title and an author in common.
    Similar,
}

/// Two of the things to group, and why.
#[derive(Debug, Clone, Copy)]
pub struct Pair {
    pub a: usize,
    pub b: usize,
    pub reason: Reason,
}

/// Put pairs together into groups, the surest pairs first. Two groups are only joined when
/// `apart` is false for every member of one with every member of the other, so that no third
/// brings together two that are different. A group's reason is the least sure one that built it.
/// Surest groups first; members in ascending order.
pub fn group(
    mut pairs: Vec<Pair>,
    apart: impl Fn(usize, usize) -> bool,
) -> Vec<(Reason, Vec<usize>)> {
    use std::collections::HashMap;
    pairs.sort_by_key(|p| (p.reason, p.a.min(p.b), p.a.max(p.b)));
    let mut of: HashMap<usize, usize> = HashMap::new();
    let mut groups: Vec<(Reason, Vec<usize>)> = Vec::new();
    for Pair { a, b, reason } in pairs {
        if a == b {
            continue;
        }
        let mut at = |x: usize, groups: &mut Vec<(Reason, Vec<usize>)>| {
            *of.entry(x).or_insert_with(|| {
                groups.push((Reason::SameFile, vec![x]));
                groups.len() - 1
            })
        };
        let (ga, gb) = (at(a, &mut groups), at(b, &mut groups));
        if ga == gb
            || groups[ga]
                .1
                .iter()
                .any(|&x| groups[gb].1.iter().any(|&y| apart(x, y)))
        {
            continue;
        }
        let (other_reason, moved) = std::mem::replace(&mut groups[gb], (reason, Vec::new()));
        for &x in &moved {
            of.insert(x, ga);
        }
        groups[ga].0 = groups[ga].0.max(other_reason).max(reason);
        groups[ga].1.extend(moved);
    }
    groups.retain(|(_, members)| members.len() > 1);
    for (_, members) in &mut groups {
        members.sort_unstable();
    }
    groups.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTHOR: &str = "Ann Author";

    fn candidate(facts: Facts<'_>) -> Candidate {
        let authors = [AUTHOR.to_owned()];
        Candidate::new(&Facts {
            authors: &authors,
            ebook: facts.ebook || !(facts.audio || facts.comic),
            ..facts
        })
    }

    fn titled(title: &str) -> Candidate {
        candidate(Facts {
            title,
            ..Facts::default()
        })
    }

    fn numbered(title: &str, index: f64) -> Candidate {
        candidate(Facts {
            title,
            series_id: Some(1),
            series_index: Some(index),
            ..Facts::default()
        })
    }

    fn with_subtitle(title: &str, subtitle: &str) -> Candidate {
        candidate(Facts {
            title,
            subtitle: Some(subtitle),
            ..Facts::default()
        })
    }

    fn in_language(title: &str, language: &str) -> Candidate {
        candidate(Facts {
            title,
            language: Some(language),
            ..Facts::default()
        })
    }

    fn audio(title: &str, hours: f64) -> Candidate {
        candidate(Facts {
            title,
            audio: true,
            duration_s: Some(hours * 3600.0),
            ..Facts::default()
        })
    }

    fn comic(title: &str, series: i64, volume: f64, language: &str) -> Candidate {
        candidate(Facts {
            title,
            comic: true,
            series_id: Some(series),
            volume: Some(volume),
            language: Some(language),
            ..Facts::default()
        })
    }

    #[test]
    fn nearly_the_same_titles() {
        for (a, b) in [
            ("Dune", "Dune"),
            ("A story that is here twice", "A story that is here twice"),
            ("Dune", "DUNE."),
            ("It", "It"),
            ("The Hobbit", "Hobbit"),
            ("A Canção de Aquiles", "A cancao de Aquiles"),
            ("The Left Hand of Darkness", "The Left Hand of Darknes s"),
            ("Foundation and Empire", "Foundation and Empyre"),
            ("Neuromancer", "Neuromancre"),
            ("The Dispossessed", "The Disposessed"),
            ("Spider Man", "Spiderman"),
            ("Sapiens", "Sapiens: A Brief History of Humankind"),
            ("Circe", "Circe: A Novel"),
            ("Circe", "Circe (Unabridged)"),
            ("Circe", "Circe Unabridged"),
            ("Circe", "Circe (10th Anniversary Edition)"),
            ("Circe", "Circe - Illustrated Edition"),
            ("Henry V", "Henry 5"),
            ("Part Two", "Part 2"),
            ("Fahrenheit 451", "Fahrenheit 451"),
        ] {
            let (x, y) = (titled(a), titled(b));
            assert!(x.nearly_the_same(&y) && y.nearly_the_same(&x), "{a} / {b}");
            assert!(
                x.block_keys().iter().any(|k| y.block_keys().contains(k)),
                "{a} / {b}"
            );
        }
        assert!(numbered("Leviathan Wakes", 1.0).nearly_the_same(&titled("Leviathan Wakes")));
        assert!(
            numbered("Leviathan Wakes", 1.0)
                .nearly_the_same(&numbered("Leviathan Wakes (The Expanse, #1)", 1.0))
        );
        assert!(in_language("Circe", "en-US").nearly_the_same(&in_language("Circe", "eng")));
        assert!(audio("Circe", 12.0).nearly_the_same(&audio("Circe", 12.9)));
        assert!(comic("Saga 1", 7, 1.0, "en").nearly_the_same(&comic(
            "Saga, Vol. 1",
            7,
            1.0,
            "en"
        )));
    }

    #[test]
    fn what_is_never_one_book() {
        for (a, b) in [
            // Volumes and numbers.
            ("Dune", "Dune Messiah"),
            ("Berserk Vol. 1", "Berserk Vol. 2"),
            ("Berserk Vol. 1", "Berserk"),
            ("1984", "1985"),
            ("Kingdom Come, Part One", "Kingdom Come, Part Two"),
            ("Henry IV", "Henry V"),
            ("Rocky II", "Rocky III"),
            ("The Second Book", "The Third Book"),
            ("Dune (Book 1)", "Dune (Book 2)"),
            (
                "Star Wars: A New Hope",
                "Star Wars: The Empire Strikes Back",
            ),
            // Small differences that are words of their own.
            ("The Dark Tower", "The Dark Power"),
            ("The Witches", "The Witch"),
            ("The Last Days of Man", "The Last Days of Men"),
            // Very short titles.
            ("It", "If"),
            ("Emma", "Emmy"),
            ("Ana", "Anna"),
            // A book, and what was made from or about it.
            ("Animal Farm", "Animal Farm: Study Guide"),
            ("Animal Farm", "Summary of Animal Farm"),
            ("Animal Farm", "Animal Farm: The Graphic Novel"),
            ("Dune", "Dune - The Graphic Novel"),
            ("A Revolução dos Bichos", "Resumo de A Revolução dos Bichos"),
            // Abridged.
            ("Emma Woodhouse", "Emma Woodhouse (Abridged)"),
            // Collected works.
            ("Collected Poems", "Collected Poems"),
            ("The Complete Works", "The Complete Works"),
            ("Obras Completas", "Obras Completas"),
            // No title.
            ("Untitled", "Untitled"),
        ] {
            let (x, y) = (titled(a), titled(b));
            assert!(
                !x.nearly_the_same(&y) && !y.nearly_the_same(&x),
                "{a} / {b}"
            );
        }
        let several = candidate(Facts {
            title: "Saga",
            comic: true,
            series_id: Some(7),
            volume: Some(1.0),
            volume_end: Some(3.0),
            language: Some("en"),
            ..Facts::default()
        });
        for (what, x, y) in [
            (
                "one volume and three in one file",
                comic("Saga", 7, 1.0, "en"),
                several,
            ),
            (
                "series numbers",
                numbered("The Saga", 1.0),
                numbered("The Saga", 2.0),
            ),
            (
                "two languages",
                in_language("Circe", "en"),
                in_language("Circe", "pt-BR"),
            ),
            ("two readings", audio("Circe", 12.0), audio("Circe", 6.0)),
            (
                "subtitle fields",
                with_subtitle("Dune", "House Atreides"),
                with_subtitle("Dune", "House Harkonnen"),
            ),
            (
                "two volumes of a comic",
                comic("Saga", 7, 1.0, "en"),
                comic("Saga", 7, 2.0, "en"),
            ),
            (
                "two comic series",
                comic("Saga", 7, 1.0, "en"),
                comic("Saga", 8, 1.0, "en"),
            ),
            (
                "a comic in two languages",
                comic("Saga", 7, 1.0, "en"),
                comic("Saga", 7, 1.0, "pt"),
            ),
            (
                "a novel and its manga",
                titled("Circe"),
                comic("Circe", 7, 1.0, "en"),
            ),
        ] {
            assert!(x.certainly_differs(&y) && y.certainly_differs(&x), "{what}");
            assert!(!x.nearly_the_same(&y), "{what}");
        }
        let other = Candidate::new(&Facts {
            title: "Circe",
            authors: &["Somebody Else".to_owned()],
            ebook: true,
            ..Facts::default()
        });
        assert!(
            !titled("Circe").nearly_the_same(&other),
            "no author in common"
        );
    }

    #[test]
    fn an_author_in_full_and_in_short() {
        let by = |author: &str| {
            Candidate::new(&Facts {
                title: "Dom Casmurro",
                authors: &[author.to_owned()],
                ebook: true,
                ..Facts::default()
            })
        };
        for (a, b) in [
            ("Machado de Assis", "Joaquim Maria Machado de Assis"),
            ("Assis, Machado de", "Joaquim Maria Machado de Assis"),
            ("Mary Shelley", "Mary Wollstonecraft Shelley"),
            ("H. G. Wells", "Herbert George Wells"),
            ("JK Rowling", "J. K. Rowling"),
        ] {
            let (a, b) = (by(a), by(b));
            assert!(
                a.nearly_the_same(&b) && b.nearly_the_same(&a),
                "{a:?} {b:?}"
            );
            // And they are compared at all.
            let keys = a.block_keys();
            assert!(b.block_keys().iter().any(|k| keys.contains(k)), "{keys:?}");
        }
        for (a, b) in [
            ("Percy Shelley", "Mary Shelley"),
            ("Assis", "Machado de Assis"),
            ("George H. Wells", "Herbert George Wells"),
            ("Machado de Assis", "Machado de Castro"),
        ] {
            let (a, b) = (by(a), by(b));
            assert!(
                !a.nearly_the_same(&b) && !b.nearly_the_same(&a),
                "{a:?} {b:?}"
            );
        }
    }

    #[test]
    fn identifiers_as_they_are_compared() {
        assert_eq!(
            identifiers(Some("0-306-40615-2"), None),
            identifiers(Some("978-0-306-40615-7"), None)
        );
        assert_eq!(identifiers(None, Some(" b00abcdef1 ")), ["asin B00ABCDEF1"]);
        for junk in ["0000000000000", "9780000000000", "123", "not an isbn"] {
            assert!(identifiers(Some(junk), Some("x")).is_empty(), "{junk}");
        }
    }

    #[test]
    fn an_ebook_and_an_audiobook_are_of_different_formats() {
        assert!(titled("Circe").formats_differ(&audio("Circe", 12.0)));
        assert!(!titled("Circe").formats_differ(&titled("Circe")));
        assert!(!audio("Circe", 12.0).formats_differ(&audio("Circe", 12.0)));
    }

    fn pair(a: usize, b: usize, reason: Reason) -> Pair {
        Pair { a, b, reason }
    }

    #[test]
    fn groups_are_transitive_and_surest_first() {
        let groups = group(
            vec![
                pair(4, 5, Reason::Similar),
                pair(0, 1, Reason::SameFile),
                pair(2, 3, Reason::SameId),
                pair(1, 6, Reason::Similar),
            ],
            |_, _| false,
        );
        assert_eq!(
            groups,
            [
                (Reason::SameId, vec![2, 3]),
                (Reason::Similar, vec![0, 1, 6]),
                (Reason::Similar, vec![4, 5]),
            ]
        );
    }

    #[test]
    fn a_third_work_never_joins_two_that_differ() {
        // Volume 1 - no number - volume 2.
        let books = [
            numbered("The Saga", 1.0),
            titled("The Saga"),
            numbered("The Saga", 2.0),
        ];
        assert!(books[0].nearly_the_same(&books[1]) && books[1].nearly_the_same(&books[2]));
        let groups = group(
            vec![pair(0, 1, Reason::Similar), pair(1, 2, Reason::Similar)],
            |a, b| books[a].certainly_differs(&books[b]),
        );
        assert_eq!(groups, [(Reason::Similar, vec![0, 1])]);
    }
}
