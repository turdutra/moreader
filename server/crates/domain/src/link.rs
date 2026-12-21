//! Are two works the same book? Decides which works are linked by title and author, when no ISBN
//! or ASIN says so (ADR 0006, amendment "linking by title"). Pure functions; `db::link` does the
//! looking up and the merging.
//!
//! # The rules
//! - **Folding** ([`fold`]): Unicode NFKD, accents of Latin and Greek letters removed, case folded,
//!   apostrophes dropped, other punctuation turned into spaces, spaces collapsed. So
//!   `A canção de Aquiles` and `A Cancao de Aquiles` are one text.
//! - **Leading article**: two titles also match when one of them has a leading article and the
//!   other is the same without it (`The Hobbit` / `Hobbit`). Two titles with *different*
//!   articles (`A Game` / `The Game`) stay different, so no language has to be guessed.
//! - **Subtitle**: `Title: Subtitle` never matches `Title`. It does match a work that keeps the
//!   same subtitle in its own field. A subtitle *field* only one side has is ignored (the titles
//!   are the same text); two different subtitle fields never match.
//! - **Authors**: at least one author in common, `Miller, Madeline` being `Madeline Miller`.
//!   Placeholders (`Unknown`, `Various`) are nobody.
//! - **Volumes**: a different series index, volume or chapter number never matches.

use std::collections::BTreeSet;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::normalise_person;

/// Leading articles (English, Portuguese, Spanish, French), already folded.
const ARTICLES: &[&str] = &[
    "the", "a", "an", "o", "os", "as", "um", "uma", "el", "la", "los", "las", "un", "una", "le",
    "les", "une",
];

/// Titles that say nothing about the book.
const PLACEHOLDER_TITLES: &[&str] = &["untitled", "unknown", "sem titulo", "desconhecido"];

/// Author names that are nobody in particular (folded).
const PLACEHOLDER_AUTHORS: &[&str] = &[
    "unknown",
    "unknown author",
    "desconhecido",
    "autor desconhecido",
    "various",
    "various authors",
    "varios",
    "varios autores",
];

/// The comparison form of a title or a name (see the module docs).
pub fn fold(text: &str) -> String {
    // Upper then lower case is a close stand-in for Unicode case folding (`ß` becomes `ss`).
    let cased = text.to_uppercase().to_lowercase();
    let mut out = String::with_capacity(cased.len());
    let mut base = ' ';
    let mut space = false;
    for c in cased.nfkd() {
        if is_combining_mark(c) {
            // Accents of Latin and Greek letters go. Marks of other scripts are letters in all
            // but name (kana voicing, Devanagari vowels, Cyrillic `й`) and stay.
            if base >= '\u{400}' {
                out.push(c);
            }
            continue;
        }
        base = c;
        if matches!(c, '\'' | '’' | '‘' | 'ʼ' | '`') {
            continue;
        }
        // `C++`, `C#` and `F#` are not `C` and `F`.
        let symbol = c == '+' || (c == '#' && !space && out.ends_with(char::is_alphabetic));
        if c.is_alphanumeric() || symbol {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        } else {
            space = true;
        }
    }
    out.nfc().collect()
}

/// A folded text without its leading article (itself when there is none, or nothing else).
fn without_article(folded: &str) -> &str {
    match folded.split_once(' ') {
        Some((first, rest)) if ARTICLES.contains(&first) => rest,
        _ => folded,
    }
}

/// Equal, or equal once the one of them that has a leading article drops it.
fn titles_equal(a: &str, b: &str) -> bool {
    a == b || without_article(a) == b || without_article(b) == a
}

/// The value indexed for a work (`works.title_key`): its folded title without a leading article.
pub fn title_key(title: &str) -> String {
    without_article(&fold(title)).to_owned()
}

/// Every [`title_key`] under which a work matching this title and subtitle may be indexed. A
/// wider net than [`BookKey::same_book`]: the candidates it finds are checked with that.
pub fn lookup_keys(title: &str, subtitle: Option<&str>) -> Vec<String> {
    let mut texts = vec![title.to_owned()];
    if let Some(subtitle) = subtitle {
        texts.push(format!("{title} {subtitle}"));
    }
    // The title of a work that keeps "Subtitle" apart from `Title: Subtitle`.
    for separator in [":", " - ", " – ", " — "] {
        if let Some((head, _)) = title.split_once(separator) {
            texts.push(head.to_owned());
        }
    }
    let mut keys = BTreeSet::new();
    for text in texts {
        let folded = fold(&text);
        keys.insert(without_article(&folded).to_owned());
        keys.insert(folded);
    }
    keys.remove("");
    keys.into_iter().collect()
}

/// What of a work says which book it is, folded once.
#[derive(Debug, Clone, PartialEq)]
pub struct BookKey {
    title: String,
    subtitle: Option<String>,
    authors: BTreeSet<String>,
    series_index: Option<f64>,
    volume: Option<f64>,
    chapter: Option<f64>,
}

impl BookKey {
    /// `authors` are the people credited as author (not narrators or translators).
    pub fn new<'a>(
        title: &str,
        subtitle: Option<&str>,
        authors: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        Self {
            title: fold(title),
            subtitle: subtitle.map(fold).filter(|s| !s.is_empty()),
            authors: authors
                .into_iter()
                .map(|name| fold(&normalise_person(name)))
                .filter(|name| !name.is_empty() && !PLACEHOLDER_AUTHORS.contains(&name.as_str()))
                .collect(),
            series_index: None,
            volume: None,
            chapter: None,
        }
    }

    /// The position in a series, and the volume and chapter of a numbered book.
    #[must_use]
    pub fn numbered(
        mut self,
        series_index: Option<f64>,
        volume: Option<f64>,
        chapter: Option<f64>,
    ) -> Self {
        self.series_index = series_index;
        self.volume = volume;
        self.chapter = chapter;
        self
    }

    /// Whether there is enough to link this work to another at all.
    pub fn is_linkable(&self) -> bool {
        !self.title.is_empty()
            && !PLACEHOLDER_TITLES.contains(&self.title.as_str())
            && !self.authors.is_empty()
    }

    /// Whether the two are the same book (see the module docs).
    pub fn same_book(&self, other: &Self) -> bool {
        let numbers_agree = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            _ => true,
        };
        self.is_linkable()
            && other.is_linkable()
            && !self.authors.is_disjoint(&other.authors)
            && numbers_agree(self.series_index, other.series_index)
            && numbers_agree(self.volume, other.volume)
            && numbers_agree(self.chapter, other.chapter)
            && self.titles_match(other)
    }

    fn titles_match(&self, other: &Self) -> bool {
        if titles_equal(&self.title, &other.title) {
            return match (&self.subtitle, &other.subtitle) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            };
        }
        // One side writes `Title: Subtitle` in the title, the other keeps the subtitle apart.
        let joined = |a: &Self, b: &Self| {
            b.subtitle.is_none()
                && a.subtitle
                    .as_ref()
                    .is_some_and(|s| titles_equal(&format!("{} {s}", a.title), &b.title))
        };
        joined(self, other) || joined(other, self)
    }
}

/// The number of accents and other marks in a text: of two spellings of one title, the one with
/// more of them is the better written (`A canção` over `A Cancao`).
pub fn accents(text: &str) -> usize {
    text.nfd().filter(|c| is_combining_mark(*c)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(title: &str, author: &str) -> BookKey {
        BookKey::new(title, None, [author])
    }

    fn same(a: &str, b: &str) -> bool {
        book(a, "Ann Author").same_book(&book(b, "Ann Author"))
    }

    #[test]
    fn accents_case_and_punctuation_do_not_matter() {
        assert_eq!(fold("A canção de Aquiles"), "a cancao de aquiles");
        assert!(same("A canção de Aquiles", "A Cancao de Aquiles"));
        assert!(same("A CANÇÃO DE AQUILES", "a cancao  de aquiles."), "case");
        // Precomposed and decomposed.
        assert!(same("Cora\u{e7}\u{e3}o", "Corac\u{327}a\u{303}o"));
        // Spanish and French.
        assert!(same("Cien años de soledad", "Cien anos de soledad"));
        assert!(same("¿Quién mató a Palomino?", "Quien mato a Palomino"));
        assert!(same("L'Étranger", "L’etranger"));
        assert!(same("Les Misérables", "Les miserables"));
        assert!(same("Straße", "STRASSE"));
        assert!(same("Dr. Jekyll and Mr. Hyde", "Dr Jekyll and Mr Hyde"));
        assert!(same("Spider-Man", "Spider Man"));
        assert!(!same("C++ Primer", "C Primer"));
        assert!(!same("Programming C#", "Programming C"));
        assert!(!same("A canção de Aquiles", "A canção de Heitor"));
    }

    #[test]
    fn marks_of_other_scripts_stay() {
        assert_ne!(fold("が"), fold("か"), "kana voicing is a letter");
        assert_ne!(fold("Мой"), fold("Мои"));
        assert_ne!(fold("की"), fold("का"));
        assert_eq!(fold("Ἰλιάς"), fold("Ιλιας"), "Greek accents go");
    }

    #[test]
    fn a_leading_article_may_be_missing_on_one_side_only() {
        assert!(same("The Hobbit", "Hobbit"));
        assert!(same("O Alquimista", "Alquimista"));
        assert!(same("Uma Vida Pequena", "Vida Pequena"));
        assert!(same("A Canção de Aquiles", "Canção de Aquiles"));
        assert!(!same("A Game", "The Game"), "different articles");
        assert!(!same("Um Dia", "O Dia"));
        assert!(!same("The", "A"));
        assert_eq!(title_key("The Hobbit"), "hobbit");
        assert_eq!(title_key("The"), "the");
    }

    #[test]
    fn a_title_with_a_subtitle_is_not_the_title_alone() {
        assert!(!same("Sapiens: A Brief History", "Sapiens"));
        assert!(!same("Dune - The Graphic Novel", "Dune"));
        assert!(same(
            "Sapiens: A Brief History",
            "Sapiens - a brief history"
        ));

        let apart = BookKey::new("Sapiens", Some("A Brief History"), ["Ann Author"]);
        let joined = book("Sapiens: A Brief History", "Ann Author");
        let other = BookKey::new("Sapiens", Some("A Graphic History"), ["Ann Author"]);
        assert!(apart.same_book(&joined) && joined.same_book(&apart));
        assert!(!other.same_book(&joined));
        assert!(!apart.same_book(&other), "two subtitles that differ");
        assert!(
            apart.same_book(&book("Sapiens", "Ann Author")),
            "a subtitle field only one side has"
        );
        // The index finds them: the keys of one include the indexed key of the other.
        assert!(
            lookup_keys("Sapiens: A Brief History", None).contains(&title_key("Sapiens")),
            "joined finds apart"
        );
        assert!(
            lookup_keys("Sapiens", Some("A Brief History"))
                .contains(&title_key("Sapiens: A Brief History")),
            "apart finds joined"
        );
    }

    #[test]
    fn volumes_of_a_series_are_never_the_same_book() {
        assert!(!same("Book 1", "Book 2"));
        assert!(!same("Saga, Vol. 1", "Saga, Vol. 2"));
        let volume = |index| book("Saga", "Ann Author").numbered(index, None, None);
        assert!(!volume(Some(1.0)).same_book(&volume(Some(2.0))));
        assert!(volume(Some(1.0)).same_book(&volume(Some(1.0))));
        assert!(volume(Some(1.0)).same_book(&volume(None)));
        let comic = |v| book("Saga", "Ann Author").numbered(None, v, None);
        assert!(!comic(Some(1.0)).same_book(&comic(Some(2.0))));
    }

    #[test]
    fn one_author_must_be_in_common() {
        let a = book("Circe", "Madeline Miller");
        assert!(a.same_book(&book("Circe", "Miller, Madeline")));
        assert!(a.same_book(&book("Circe", "MADELINE  MILLER")));
        assert!(!a.same_book(&book("Circe", "Frank Miller")));
        assert!(a.same_book(&BookKey::new(
            "Circe",
            None,
            ["Someone Else", "Madeline Miller"]
        )));
        assert!(
            !book("Ficções", "Jorge Luís Borges")
                .same_book(&book("Ficciones", "Jorge Luis Borges")),
            "a translated title is another text"
        );
        assert!(
            book("X", "Gabriel García Márquez").same_book(&book("X", "Garcia Marquez, Gabriel"))
        );
        assert!(!BookKey::new("Circe", None, []).is_linkable());
        for nobody in ["Unknown", "Various Authors", "Vários autores"] {
            assert!(!book("Circe", nobody).is_linkable(), "{nobody}");
        }
        assert!(!book("Untitled", "Ann Author").is_linkable());
        assert!(!book("???", "Ann Author").is_linkable());
    }

    #[test]
    fn accents_are_counted() {
        assert!(accents("A canção") > accents("A Cancao"));
        assert_eq!(accents("plain"), 0);
    }
}
