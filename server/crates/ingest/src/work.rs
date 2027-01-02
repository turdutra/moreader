//! From what the scanner found to what a new work is made of (no network providers: phase 3).

use db::works::{NewContributor, NewWork};
use domain::{ContributorRole, normalize_name};
use scanner::{IdentifierKind, Metadata, ScannedItem, isbn};

/// What a new work gets from a scanned item.
#[derive(Debug)]
pub(crate) struct Described {
    /// `series_id` is still empty: the series row is created when the work is.
    pub work: NewWork,
    pub series: Option<String>,
}

// What is taken of the texts of a file. They go into every list, index and search, and a file can
// say anything: these are the limits of the editor (`api::editing`), in characters.
const MAX_TITLE: usize = 500;
const MAX_DESCRIPTION: usize = 20_000;
const MAX_NAME: usize = 300;
const MAX_TERM: usize = 100;
const MAX_PEOPLE: usize = 100;
const MAX_TERMS: usize = 200;
/// Numbers of volumes and dates used as such are below it; it keeps infinity out.
const MAX_SERIES_INDEX: f64 = 1e9;

/// At most `max` characters of `text`.
pub(crate) fn clip(mut text: String, max: usize) -> String {
    if let Some((at, _)) = text.char_indices().nth(max) {
        text.truncate(at);
        text.truncate(text.trim_end().len());
    }
    text
}

fn terms(list: &[String]) -> Vec<String> {
    list.iter()
        .take(MAX_TERMS)
        .map(|t| clip(t.trim().to_owned(), MAX_TERM))
        .collect()
}

fn clean(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The metadata layers in order of trust: the file itself, then `metadata.opf` next to it.
fn layers(item: &ScannedItem) -> impl Iterator<Item = &Metadata> {
    std::iter::once(&item.metadata).chain(item.companion.opf_metadata.as_ref())
}

/// The strongest name clue that has the wanted field.
fn best_clue(
    item: &ScannedItem,
    wanted: impl Fn(&scanner::Clue) -> bool,
) -> Option<&scanner::Clue> {
    item.clues
        .iter()
        .filter(|c| wanted(c))
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
}

fn first_text(item: &ScannedItem, field: impl Fn(&Metadata) -> Option<&String>) -> Option<String> {
    layers(item).find_map(|m| field(m).and_then(|t| clean(t)))
}

/// The role of a person credited in a file: MARC relator codes or the word, none meaning author.
/// Other roles (illustrator, editor...) have no place on a work yet.
fn contributor_role(role: Option<&str>) -> Option<ContributorRole> {
    match role.map(|r| r.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "aut" | "author" | "cre" | "creator") => Some(ContributorRole::Author),
        Some("trl" | "translator") => Some(ContributorRole::Translator),
        Some("nrt" | "narrator" | "read") => Some(ContributorRole::Narrator),
        Some(_) => None,
    }
}

fn credits(item: &ScannedItem) -> Vec<NewContributor> {
    let mut out: Vec<NewContributor> = Vec::new();
    let mut add = |name: &str, role: ContributorRole, sort: Option<&str>| {
        if out.len() >= MAX_PEOPLE {
            return;
        }
        let Some(name) = clean(name).map(|n| clip(n, MAX_NAME)) else {
            return;
        };
        let key = normalize_name(&name);
        // The same person twice in the same role would break the primary key of the credits.
        if !out
            .iter()
            .any(|c| c.role == role && normalize_name(&c.name) == key)
        {
            out.push(NewContributor {
                sort_name: sort.and_then(clean).map(|n| clip(n, MAX_NAME)),
                ..NewContributor::new(name, role)
            });
        }
    };

    match layers(item).find(|m| !m.authors.is_empty()) {
        Some(m) => {
            for person in &m.authors {
                if let Some(role) = contributor_role(person.role.as_deref()) {
                    add(&person.name, role, person.sort_name.as_deref());
                }
            }
        }
        None => {
            if let Some(clue) = best_clue(item, |c| !c.authors.is_empty()) {
                for name in &clue.authors {
                    add(name, ContributorRole::Author, None);
                }
            }
        }
    }
    if let Some(m) = layers(item).find(|m| !m.narrators.is_empty()) {
        for name in &m.narrators {
            add(name, ContributorRole::Narrator, None);
        }
    }
    out
}

/// ISBN-13 (an ISBN-10 is converted, so both forms of one book compare equal) and ASIN.
fn identifiers(item: &ScannedItem) -> (Option<String>, Option<String>) {
    let ids = || layers(item).flat_map(|m| m.identifiers.iter());
    let isbn13 = ids().find(|i| i.kind == IdentifierKind::Isbn13);
    let isbn10 = ids().find(|i| i.kind == IdentifierKind::Isbn10);
    let isbn = isbn13
        .map(|i| i.value.clone())
        .or_else(|| isbn10.map(|i| isbn::isbn10_to_isbn13(&i.value).unwrap_or(i.value.clone())));
    let asin = ids()
        .find(|i| i.kind == IdentifierKind::Asin)
        .map(|i| i.value.clone());
    (isbn, asin)
}

/// `3` or `1.5`; text like `3 of 7` gives its leading number.
fn series_index(text: &str) -> Option<f64> {
    let number: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    number.parse().ok().filter(|n| *n < MAX_SERIES_INDEX)
}

/// The best the file and its neighbours say. The title falls back to the name of the file (the
/// folder, for an audiobook made of several files) so a work always has one.
pub(crate) fn describe(item: &ScannedItem) -> Described {
    let title = item
        .display_title()
        .and_then(|t| clean(&t))
        .or_else(|| {
            let name = if item.files.len() > 1 {
                item.path.file_name()
            } else {
                item.path.file_stem()
            };
            name.and_then(|n| clean(&n.to_string_lossy()))
        })
        .unwrap_or_else(|| "Untitled".to_owned());
    let title = clip(title, MAX_TITLE);

    let series_meta =
        layers(item).find_map(|m| m.series.as_ref().filter(|s| clean(&s.name).is_some()));
    let (series, series_index_text) = match series_meta {
        Some(s) => (clean(&s.name), s.index.clone()),
        None => match best_clue(item, |c| c.series.is_some()) {
            Some(c) => (c.series.as_deref().and_then(clean), c.series_index.clone()),
            None => (None, None),
        },
    };
    let series = series.map(|name| clip(name, MAX_NAME));
    let (isbn, asin) = identifiers(item);
    let comic = item.metadata.comic.as_ref();

    let work = NewWork {
        volume_number: comic.and_then(|c| c.volume),
        chapter_number: comic.and_then(|c| c.chapter),
        reading_direction: comic.and_then(|c| c.reading_direction),
        volume_end: comic.and_then(|c| c.volume_end),
        chapter_end: comic.and_then(|c| c.chapter_end),
        series_count: comic.and_then(|c| c.count).map(i64::from),
        age_rating: first_text(item, |m| m.age_rating.as_ref()).map(|t| clip(t, MAX_TERM)),
        genres: layers(item)
            .find(|m| !m.genres.is_empty())
            .map(|m| terms(&m.genres))
            .unwrap_or_default(),
        tags: layers(item)
            .find(|m| !m.tags.is_empty())
            .map(|m| terms(&m.tags))
            .unwrap_or_default(),
        title,
        subtitle: first_text(item, |m| m.subtitle.as_ref()).map(|t| clip(t, MAX_TITLE)),
        description: first_text(item, |m| m.description.as_ref())
            .or_else(|| item.companion.description.as_deref().and_then(clean))
            .map(|t| clip(t, MAX_DESCRIPTION)),
        series_id: None,
        series_index: series
            .is_some()
            .then(|| series_index_text.as_deref().and_then(series_index))
            .flatten(),
        language: first_text(item, |m| m.language.as_ref())
            .map(|l| clip(l, MAX_TERM).to_ascii_lowercase()),
        isbn,
        asin,
        authors: credits(item),
    };
    Described { work, series }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::MediaKind;
    use scanner::{Companion, Identifier, Person, Series};
    use std::path::PathBuf;

    fn item(path: &str, metadata: Metadata) -> ScannedItem {
        ScannedItem {
            kind: MediaKind::Epub,
            root_path: PathBuf::from("/lib"),
            path: PathBuf::from(path),
            files: Vec::new(),
            metadata,
            clues: Vec::new(),
            cover: None,
            page_marks: None,
            companion: Companion::default(),
            needs_review: false,
            review_reasons: Vec::new(),
        }
    }

    fn person(name: &str, role: Option<&str>) -> Person {
        Person {
            name: name.into(),
            role: role.map(Into::into),
            sort_name: None,
        }
    }

    #[test]
    fn the_title_falls_back_to_the_file_name() {
        let d = describe(&item("/lib/Some Book.v2.epub", Metadata::default()));
        assert_eq!(d.work.title, "Some Book.v2");
        let d = describe(&item(
            "/lib/x.epub",
            Metadata {
                title: Some("  Real  ".into()),
                ..Default::default()
            },
        ));
        assert_eq!(d.work.title, "Real");
    }

    #[test]
    fn roles_are_mapped_and_duplicates_dropped() {
        let metadata = Metadata {
            title: Some("T".into()),
            authors: vec![
                person("Ann Author", None),
                person("ann  author", Some("aut")),
                person("Tom Translator", Some("trl")),
                person("Ivy Illustrator", Some("ill")),
            ],
            narrators: vec!["Nora Narrator".into()],
            ..Default::default()
        };
        let d = describe(&item("/lib/t.epub", metadata));
        let credits: Vec<_> = d
            .work
            .authors
            .iter()
            .map(|c| (c.name.as_str(), c.role))
            .collect();
        assert_eq!(
            credits,
            vec![
                ("Ann Author", ContributorRole::Author),
                ("Tom Translator", ContributorRole::Translator),
                ("Nora Narrator", ContributorRole::Narrator),
            ]
        );
    }

    #[test]
    fn identifiers_series_and_language() {
        let metadata = Metadata {
            title: Some("T".into()),
            language: Some("EN".into()),
            identifiers: vec![
                Identifier {
                    kind: IdentifierKind::Isbn10,
                    value: "0306406152".into(),
                },
                Identifier {
                    kind: IdentifierKind::Asin,
                    value: "B07ABCDEF1".into(),
                },
            ],
            series: Some(Series {
                name: "Saga".into(),
                index: Some("1.5".into()),
            }),
            ..Default::default()
        };
        let d = describe(&item("/lib/t.epub", metadata));
        assert_eq!(
            d.work.isbn.as_deref(),
            Some("9780306406157"),
            "ISBN-10 becomes ISBN-13"
        );
        assert_eq!(d.work.asin.as_deref(), Some("B07ABCDEF1"));
        assert_eq!(d.work.language.as_deref(), Some("en"));
        assert_eq!(d.series.as_deref(), Some("Saga"));
        assert_eq!(d.work.series_index, Some(1.5));
        assert_eq!(series_index("3 of 7"), Some(3.0));
        assert_eq!(series_index("book"), None);
    }

    #[test]
    fn the_opf_next_to_the_book_fills_what_the_file_lacks() {
        let mut i = item("/lib/t.epub", Metadata::default());
        i.companion.opf_metadata = Some(Metadata {
            title: Some("From the OPF".into()),
            authors: vec![person("Opf Author", None)],
            ..Default::default()
        });
        let d = describe(&i);
        assert_eq!(d.work.title, "From the OPF");
        assert_eq!(d.work.authors[0].name, "Opf Author");
    }
}
