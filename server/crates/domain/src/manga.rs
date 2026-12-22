//! Which AniList entry a comic series is (ADR 0029): pure rules, no IO.
//!
//! An entry is taken without asking only when the folded title of the series equals one of its
//! titles or synonyms, the volume and chapter numbers the library has are possible for it, its
//! author agrees when the files name one, and no second entry does all of that. Rather none than
//! a wrong one.

use std::collections::BTreeSet;

use crate::link::fold;
use crate::normalise_person;

/// What the library knows about a comic series (or a comic without one).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Local {
    pub title: String,
    /// The authors the files name.
    pub authors: Vec<String>,
    /// The highest volume and chapter number the library has.
    pub max_volume: Option<f64>,
    pub max_chapter: Option<f64>,
    /// It is a series, not a single comic without one.
    pub series: bool,
}

/// An entry of AniList, as far as the rules look at it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub id: i64,
    /// Romaji, English and native titles.
    pub titles: Vec<String>,
    pub synonyms: Vec<String>,
    /// A light novel, which is no comic.
    pub novel: bool,
    pub one_shot: bool,
    /// Volumes and chapters in all, when the entry is finished.
    pub volumes: Option<i64>,
    pub chapters: Option<i64>,
    /// Story and art, every spelling of every name.
    pub authors: Vec<Vec<String>>,
}

/// Words after a title that name an edition, folded. Longest first.
const EDITIONS: &[&str] = &[
    "3 in 1 edition",
    "2 in 1 edition",
    "collectors edition",
    "official comics",
    "omnibus edition",
    "complete edition",
    "deluxe edition",
    "digital edition",
    "master edition",
    "perfect edition",
    "ultimate edition",
    "vizbig edition",
    "full color edition",
    "box set",
    "3 in 1",
    "2 in 1",
    "full color",
    "omnibus",
    "deluxe",
    "digital",
    "colored",
    "vizbig",
];

/// The title without what stands in brackets (`(Digital)`, `[Group]`, a year).
pub fn without_brackets(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0_u32;
    for c in title.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        title.trim().to_owned()
    } else {
        out
    }
}

/// The comparison form of a title.
pub fn key(title: &str) -> String {
    fold(&title.replace('×', " x ").replace('&', " and "))
}

/// The keys a series title is compared by: as it is, and without its edition words.
fn keys(title: &str) -> Vec<String> {
    let full = key(&without_brackets(title));
    let mut rest = full.as_str();
    while let Some(shorter) = EDITIONS
        .iter()
        .find_map(|e| rest.strip_suffix(e)?.strip_suffix(' '))
    {
        rest = shorter;
    }
    let short = rest.to_owned();
    let mut out = vec![full];
    if out[0] != short {
        out.push(short);
    }
    out.retain(|k| !k.is_empty());
    out
}

/// The title to send to AniList: without brackets and edition words.
pub fn search_title(title: &str) -> String {
    let plain = without_brackets(title);
    let mut words: Vec<&str> = plain.split_whitespace().collect();
    loop {
        let tail = EDITIONS.iter().find_map(|e| {
            let n = e.split(' ').count();
            (words.len() > n && key(&words[words.len() - n..].join(" ")) == *e).then_some(n)
        });
        let Some(n) = tail else { break };
        words.truncate(words.len() - n);
        while words.len() > 1 && words.last().is_some_and(|w| matches!(*w, "-" | ":" | "–")) {
            words.pop();
        }
    }
    words.join(" ")
}

/// A name as a set of words: order and long vowels (`Kentarou`, `Kentaro`) do not matter.
fn name_words(name: &str) -> BTreeSet<String> {
    fold(&normalise_person(name))
        .split(' ')
        .filter(|w| !w.is_empty())
        .map(|w| w.replace("ou", "o").replace("oo", "o").replace("uu", "u"))
        .collect()
}

fn same_person(a: &str, b: &str) -> bool {
    let (a, b) = (name_words(a), name_words(b));
    let smaller = a.len().min(b.len());
    smaller > 0 && (a == b || (smaller >= 2 && (a.is_subset(&b) || b.is_subset(&a))))
}

/// Does the entry credit one of these people?
pub fn author_agrees(authors: &[String], entry: &Entry) -> bool {
    authors.iter().any(|mine| {
        entry
            .authors
            .iter()
            .flatten()
            .any(|theirs| same_person(mine, theirs))
    })
}

/// Is one of the entry's titles or synonyms the title of the series?
pub fn same_title(title: &str, entry: &Entry) -> bool {
    let wanted = keys(title);
    // The whole title first: an edition may be an entry of its own.
    wanted.iter().any(|w| {
        entry
            .titles
            .iter()
            .chain(&entry.synonyms)
            .any(|t| key(t) == *w)
    })
}

/// Can the library's numbers belong to this entry?
fn numbers_possible(local: &Local, entry: &Entry) -> bool {
    let over = |mine: Option<f64>, theirs: Option<i64>, slack: f64| {
        mine.zip(theirs).is_some_and(|(m, t)| m > t as f64 + slack)
    };
    // A finished entry without volumes cannot have more of them than chapters.
    !over(local.max_volume, entry.volumes.or(entry.chapters), 0.0)
        && !over(local.max_chapter, entry.chapters, 1.0)
}

/// May this entry be the series at all, its title aside?
fn possible(local: &Local, entry: &Entry) -> bool {
    !entry.novel
        && numbers_possible(local, entry)
        // The pilot of a serial has its name; a numbered series is not a one-shot.
        && !(entry.one_shot && local.series)
}

/// The entry to apply without asking: its index in `entries`.
pub fn judge(local: &Local, entries: &[Entry]) -> Option<usize> {
    // The whole title first, then without edition words.
    for wanted in keys(&local.title) {
        let mut fits: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| possible(local, e))
            .filter(|(_, e)| e.titles.iter().chain(&e.synonyms).any(|t| key(t) == wanted))
            .map(|(i, _)| i)
            .collect();
        if fits.is_empty() {
            continue;
        }
        if !local.authors.is_empty() {
            fits.retain(|&i| author_agrees(&local.authors, &entries[i]));
        }
        // Without an author to agree, a short nickname is not enough: "Batman" is one of a manga's.
        let telling = |i: usize| {
            wanted.split(' ').count() >= 3 || entries[i].titles.iter().any(|t| key(t) == wanted)
        };
        return match fits.as_slice() {
            [one] if !local.authors.is_empty() || telling(*one) => Some(*one),
            _ => None,
        };
    }
    None
}

/// How well an entry fits, 0 to 1: for the order of the candidates a person chooses from.
pub fn score(local: &Local, entry: &Entry) -> f64 {
    let titled = same_title(&local.title, entry);
    let words = |t: &str| {
        key(t)
            .split(' ')
            .map(str::to_owned)
            .collect::<BTreeSet<_>>()
    };
    let mine = words(&search_title(&local.title));
    let close = entry
        .titles
        .iter()
        .map(|t| {
            let theirs = words(t);
            let shared = mine.intersection(&theirs).count() as f64;
            shared / mine.union(&theirs).count().max(1) as f64
        })
        .fold(0.0, f64::max);
    let mut score = if titled { 0.85 } else { close * 0.6 };
    if author_agrees(&local.authors, entry) {
        score += 0.1;
    }
    if !possible(local, entry) {
        score *= 0.5;
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edition_words_and_brackets_are_left_out() {
        assert_eq!(search_title("Berserk Deluxe Edition"), "Berserk");
        assert_eq!(search_title("Vinland Saga (Digital)"), "Vinland Saga");
        assert_eq!(search_title("Akira [Group] (1988) Omnibus"), "Akira");
        assert_eq!(search_title("Omnibus"), "Omnibus");
        assert_eq!(keys("Berserk - Deluxe"), ["berserk deluxe", "berserk"]);
    }

    #[test]
    fn a_short_nickname_needs_an_author() {
        let entry = Entry {
            titles: vec!["Bat-Manga!".into()],
            synonyms: vec!["Batman".into(), "The Secret History of Batman".into()],
            authors: vec![vec!["Jirou Kuwata".into()]],
            ..Entry::default()
        };
        let local = |title: &str, authors: &[&str]| Local {
            title: title.into(),
            authors: authors.iter().map(|&a| a.to_owned()).collect(),
            series: true,
            ..Local::default()
        };
        let entries = [entry];
        assert_eq!(judge(&local("Batman", &[]), &entries), None);
        assert_eq!(judge(&local("Batman", &["Tom King"]), &entries), None);
        assert_eq!(judge(&local("Batman", &["Jiro Kuwata"]), &entries), Some(0));
        assert_eq!(judge(&local("Bat-Manga!", &[]), &entries), Some(0));
        assert_eq!(
            judge(&local("The Secret History of Batman", &[]), &entries),
            Some(0)
        );
    }

    #[test]
    fn names_agree_in_any_order_and_spelling() {
        let entry = Entry {
            authors: vec![vec!["Kentarou Miura".into(), "三浦建太郎".into()]],
            ..Entry::default()
        };
        for name in ["Miura, Kentaro", "Kentaro Miura", "三浦建太郎"] {
            assert!(author_agrees(&[name.into()], &entry), "{name}");
        }
        assert!(!author_agrees(&["Tom King".into()], &entry));
        assert!(!author_agrees(&["Miura".into()], &entry));
    }
}
