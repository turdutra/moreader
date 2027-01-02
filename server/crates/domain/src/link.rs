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
//!   are the same text), unless it names a volume or part (`Volume 2`, `Parte II`, a number);
//!   two different subtitle fields never match.
//! - **Authors**: at least one author in common, `Miller, Madeline` being `Madeline Miller`.
//!   Placeholders (`Unknown`, `Various`) are nobody.
//! - **Format family**: each [`MediaKind`] is one (EPUB, PDF, MOBI with AZW3, FB2, audiobook);
//!   comics are never linked. Two works are of a common family when both have an item of one
//!   kind, and only then do the two rules below that look for a second edition apply: across
//!   formats, each file has its own identifiers and may lack a tag the other has.
//! - **Volumes**: two different series indexes, volumes or chapter numbers never match. A number
//!   only one side has keeps works of a common family apart (an omnibus is not volume 1).
//! - **Identifiers**: works of a common family that both have an ISBN (or both an ASIN) and share
//!   none are two books (or two editions a person has to put together).

use std::collections::BTreeSet;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::{MediaKind, normalise_person};

/// Leading articles (English, Portuguese, Spanish, French), already folded.
pub(crate) const ARTICLES: &[&str] = &[
    "the", "a", "an", "o", "os", "as", "um", "uma", "el", "la", "los", "las", "un", "una", "le",
    "les", "une",
];

/// Titles that say nothing about the book.
pub(crate) const PLACEHOLDER_TITLES: &[&str] =
    &["untitled", "unknown", "sem titulo", "desconhecido"];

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

/// Words that make a subtitle name one of several books (already folded).
const VOLUME_WORDS: &[&str] = &[
    "vol", "vols", "volume", "volumes", "volumen", "book", "books", "part", "parts", "parte",
    "partes", "partie", "livro", "livros", "libro", "libros", "livre", "buch", "teil", "band",
    "tomo", "tomos", "tome", "ii", "iii", "iv", "vi", "vii", "viii", "ix", "xi", "xii", "xiii",
    "xiv", "xv",
];

/// Whether a folded subtitle says which of several books this is.
fn names_a_volume(subtitle: &str) -> bool {
    subtitle.chars().any(char::is_numeric)
        || subtitle.split(' ').any(|word| VOLUME_WORDS.contains(&word))
}

/// An ISBN as 13 digits (an ISBN-10 is converted), so that both forms of one compare equal.
pub(crate) fn isbn13(isbn: &str) -> String {
    let text: String = isbn
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    if text.len() != 10 || !text.is_ascii() || !text[..9].bytes().all(|b| b.is_ascii_digit()) {
        return text;
    }
    let body = format!("978{}", &text[..9]);
    let sum: u32 = body
        .bytes()
        .zip([1, 3].into_iter().cycle())
        .map(|(b, weight)| u32::from(b - b'0') * weight)
        .sum();
    format!("{body}{}", (10 - sum % 10) % 10)
}

/// The comparison form of a title or a name (see the module docs).
pub fn fold(text: &str) -> String {
    // Most texts: nothing to normalise, only case and punctuation.
    if text.is_ascii() {
        return letters(text.chars().map(|c| c.to_ascii_lowercase()), text.len());
    }
    fold_unicode(text)
}

fn fold_unicode(text: &str) -> String {
    // Upper then lower case is a close stand-in for Unicode case folding (`ß` becomes `ss`).
    let cased = text.to_uppercase().to_lowercase();
    letters(cased.nfkd(), cased.len()).nfc().collect()
}

/// The letters, digits and symbols that count, without accents, with single spaces between words.
fn letters(chars: impl Iterator<Item = char>, capacity: usize) -> String {
    let mut out = String::with_capacity(capacity);
    let mut base = ' ';
    let mut space = false;
    for c in chars {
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
    out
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

/// The names of the authors as they are compared; placeholders are left out.
pub(crate) fn author_keys<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    names
        .into_iter()
        .map(|name| fold(&normalise_person(name)))
        .filter(|name| !name.is_empty() && !PLACEHOLDER_AUTHORS.contains(&name.as_str()))
        .collect()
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
    isbn: Option<String>,
    asin: Option<String>,
    formats: Vec<MediaKind>,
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
            authors: author_keys(authors),
            series_index: None,
            volume: None,
            chapter: None,
            isbn: None,
            asin: None,
            formats: Vec::new(),
        }
    }

    /// The kinds of the work's items (their format families).
    #[must_use]
    pub fn in_formats(mut self, formats: impl IntoIterator<Item = MediaKind>) -> Self {
        self.formats = formats.into_iter().collect();
        self
    }

    /// The identifiers of this edition.
    #[must_use]
    pub fn identified(mut self, isbn: Option<&str>, asin: Option<&str>) -> Self {
        self.isbn = isbn.map(isbn13).filter(|v| !v.is_empty());
        self.asin = asin
            .map(|a| a.trim().to_ascii_uppercase())
            .filter(|v| !v.is_empty());
        self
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
        let common_family = self.formats.iter().any(|f| other.formats.contains(f));
        let numbers_agree = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            (a, b) => !common_family || (a.is_none() && b.is_none()),
        };
        self.is_linkable()
            && other.is_linkable()
            && !self.authors.is_disjoint(&other.authors)
            && numbers_agree(self.series_index, other.series_index)
            && numbers_agree(self.volume, other.volume)
            && numbers_agree(self.chapter, other.chapter)
            && !(common_family && self.identifiers_conflict(other))
            && self.titles_match(other)
    }

    /// Both have an identifier of one kind, and no identifier is the same.
    fn identifiers_conflict(&self, other: &Self) -> bool {
        let pairs = [(&self.isbn, &other.isbn), (&self.asin, &other.asin)];
        let both = pairs.iter().filter_map(|(a, b)| a.as_ref().zip(b.as_ref()));
        both.clone().count() > 0 && both.clone().all(|(a, b)| a != b)
    }

    fn titles_match(&self, other: &Self) -> bool {
        if titles_equal(&self.title, &other.title) {
            return match (&self.subtitle, &other.subtitle) {
                (Some(a), Some(b)) => a == b,
                (Some(only), None) | (None, Some(only)) => !names_a_volume(only),
                (None, None) => true,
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

    /// The short way for ASCII gives what the long one does, for every character next to every
    /// other, at the start, inside and at the end of a word.
    #[test]
    fn the_short_way_to_fold_ascii_agrees_with_the_long_one() {
        for a in 0..128_u8 {
            for b in 0..128_u8 {
                let (a, b) = (char::from(a), char::from(b));
                for text in [
                    format!("{a}{b}"),
                    format!("x{a}{b}Y"),
                    format!("{a}F{b} {a}"),
                ] {
                    assert_eq!(fold(&text), fold_unicode(&text), "{text:?}");
                }
            }
        }
    }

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
        let volume = |index| {
            book("Saga", "Ann Author")
                .numbered(index, None, None)
                .in_formats([MediaKind::Epub])
        };
        assert!(!volume(Some(1.0)).same_book(&volume(Some(2.0))));
        assert!(volume(Some(1.0)).same_book(&volume(Some(1.0))));
        assert!(volume(None).same_book(&volume(None)));
        // An omnibus, or a copy that does not say, is not volume 1.
        assert!(!volume(Some(1.0)).same_book(&volume(None)));
        assert!(!volume(None).same_book(&volume(Some(1.0))));
        // Across formats a missing number is only a missing tag; different ones still differ.
        let mobi = |index| volume(index).in_formats([MediaKind::Mobi]);
        assert!(volume(Some(1.0)).same_book(&mobi(None)));
        assert!(mobi(None).same_book(&volume(Some(1.0))));
        assert!(!volume(Some(1.0)).same_book(&mobi(Some(2.0))));
        let comic = |v| book("Saga", "Ann Author").numbered(None, v, None);
        assert!(!comic(Some(1.0)).same_book(&comic(Some(2.0))));
    }

    #[test]
    fn a_subtitle_that_names_a_volume_is_not_ignored() {
        let plain = book("Collected Stories", "Ann Author");
        let with = |subtitle| BookKey::new("Collected Stories", Some(subtitle), ["Ann Author"]);
        for volume in [
            "Volume 2",
            "Vol. II",
            "Book One",
            "Part Three",
            "Livro 2",
            "Parte Um",
            "Tomo III",
            "Band Zwei",
            "1990-2000",
        ] {
            assert!(!plain.same_book(&with(volume)), "{volume}");
            assert!(!with(volume).same_book(&plain), "{volume}");
            assert!(with(volume).same_book(&with(volume)), "{volume}");
        }
        assert!(plain.same_book(&with("A Novel")));
    }

    #[test]
    fn two_editions_with_different_identifiers_are_left_to_a_person() {
        let poems = |isbn, asin| {
            book("Selected Poems", "Ann Author")
                .identified(isbn, asin)
                .in_formats([MediaKind::Epub])
        };
        let one = poems(Some("9780306406157"), None);
        assert!(!one.same_book(&poems(Some("9780131103627"), None)));
        assert!(one.same_book(&poems(Some("9780306406157"), None)));
        assert!(
            one.same_book(&poems(Some("0-306-40615-2"), None)),
            "ISBN-10"
        );
        assert!(one.same_book(&poems(None, None)), "one side only");
        assert!(
            one.same_book(&poems(None, Some("B07ABCDEF1"))),
            "other kinds"
        );
        let kindle = poems(None, Some("B07ABCDEF1"));
        assert!(!kindle.same_book(&poems(None, Some("B000000000"))));
        assert!(kindle.same_book(&poems(None, Some("b07abcdef1"))));
        // One shared identifier is enough.
        let both = poems(Some("9780306406157"), Some("B07ABCDEF1"));
        assert!(both.same_book(&poems(Some("9780131103627"), Some("B07ABCDEF1"))));
        assert!(!both.same_book(&poems(Some("9780131103627"), Some("B000000000"))));
    }

    #[test]
    fn every_format_has_its_own_identifiers() {
        let edition = |formats: &[MediaKind], isbn| {
            book("Circe", "Madeline Miller")
                .identified(Some(isbn), None)
                .in_formats(formats.iter().copied())
        };
        let epub = edition(&[MediaKind::Epub], "9780306406157");
        for other in [
            MediaKind::Mobi,
            MediaKind::Pdf,
            MediaKind::Fb2,
            MediaKind::Audio,
        ] {
            assert!(
                epub.same_book(&edition(&[other], "9780131103627")),
                "{other}"
            );
        }
        // A work that already has an EPUB among its formats shares that family.
        let both = edition(&[MediaKind::Audio, MediaKind::Epub], "9780131103627");
        assert!(!epub.same_book(&both) && !both.same_book(&epub));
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
