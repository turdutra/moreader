//! The pure decisions of matching: how good is good enough, which fields a candidate may change
//! and how long to wait after a failure. No IO here, so every rule has a plain unit test.

use std::time::Duration;

use db::ContributorRole;
use db::edit::{SeriesPatch, WorkPatch};
use db::works::WorkWithAuthors;
use domain::normalize_name;
use metadata::Candidate;

/// Seconds to wait before the first retry of a failed work; doubles with each failure.
pub const BACKOFF_BASE_SECS: i64 = 5 * 60;
/// The longest wait between two attempts.
pub const BACKOFF_MAX_SECS: i64 = 24 * 60 * 60;
/// After this many failures in a row the work goes to the Inbox instead of waiting any longer.
pub const MAX_ATTEMPTS: i64 = 6;

/// Seconds to wait after the `attempts`-th failure (1 = the first): 5 min, 10, 20, ... up to a
/// day. `retry_after` is what the provider asked for (rate limit); it is never undercut.
pub fn backoff_secs(attempts: i64, retry_after: Option<Duration>) -> i64 {
    let exponent = u32::try_from((attempts - 1).clamp(0, 20)).unwrap_or(0);
    let wait = BACKOFF_BASE_SECS
        .saturating_mul(1_i64 << exponent)
        .min(BACKOFF_MAX_SECS);
    let asked = retry_after.map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    wait.max(asked.min(BACKOFF_MAX_SECS))
}

/// Do two candidates describe the same book (one provider's record of it and another's)? Same
/// ISBN, or the same title and first author once names are normalised.
pub fn same_book(a: &Candidate, b: &Candidate) -> bool {
    if let (Some(x), Some(y)) = (&a.isbn13, &b.isbn13)
        && x == y
    {
        return true;
    }
    if let (Some(x), Some(y)) = (&a.asin, &b.asin)
        && x.eq_ignore_ascii_case(y)
    {
        return true;
    }
    let title = |c: &Candidate| normalize_name(&metadata::text::normalize_title(&c.title));
    let first_author = |c: &Candidate| c.authors.first().map(|n| normalize_name(n));
    title(a) == title(b)
        && match (first_author(a), first_author(b)) {
            (Some(x), Some(y)) => x == y,
            _ => true,
        }
}

/// Which of `ranked` (best first) to apply without asking, if any: the best must score at least
/// `threshold` and be ahead of the best *different* book by at least `margin`. The same book
/// found at several providers is not a rival. A candidate that is `held_back` (an audiobook of
/// another length) is never the one: at most another record of the same book behind it.
pub fn decide(
    ranked: &[(f32, Candidate)],
    threshold: f32,
    margin: f32,
    held_back: impl Fn(&Candidate) -> bool,
) -> Option<usize> {
    let first = &ranked.first()?.1;
    let (chosen, (top_score, top)) = ranked
        .iter()
        .enumerate()
        .find(|(_, (_, c))| !held_back(c) && same_book(first, c))?;
    if *top_score < threshold {
        return None;
    }
    let rival = ranked
        .iter()
        .find(|(_, c)| !same_book(top, c))
        .map(|(s, _)| *s);
    match rival {
        Some(r) if top_score - r < margin => None,
        _ => Some(chosen),
    }
}

fn clean(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Round a series position to two decimals (`2.1f32` is `2.0999999` as an `f64`).
fn series_index(index: f32) -> f64 {
    (f64::from(index) * 100.0).round() / 100.0
}

fn people(work: &WorkWithAuthors, role: ContributorRole) -> Vec<String> {
    work.authors
        .iter()
        .filter(|c| c.role == role)
        .map(|c| c.name.clone())
        .collect()
}

fn same_names(current: &[String], new: &[String]) -> bool {
    current.len() == new.len()
        && current
            .iter()
            .zip(new)
            .all(|(a, b)| normalize_name(a) == normalize_name(b))
}

/// What applying `candidate` changes on `work`: every field the candidate has and that is not in
/// `locked`, when its value differs from the work's. Fields the candidate lacks are never
/// cleared, and locked fields are never in the patch. `series_name` is the name of the work's
/// current series.
pub fn patch_for(
    work: &WorkWithAuthors,
    series_name: Option<&str>,
    locked: &[String],
    c: &Candidate,
) -> WorkPatch {
    let free = |field: &str| !locked.iter().any(|l| l == field);
    let w = &work.work;
    let mut patch = WorkPatch::default();

    if free("title")
        && let Some(title) = clean(&c.title)
        && title != w.title
    {
        patch.title = Some(title);
    }
    let text = |field: &str, new: Option<&String>, current: Option<&String>| {
        let new = new.and_then(|t| clean(t))?;
        (free(field) && Some(&new) != current).then_some(Some(new))
    };
    patch.subtitle = text("subtitle", c.subtitle.as_ref(), w.subtitle.as_ref());
    patch.description = text(
        "description",
        c.description.as_ref(),
        w.description.as_ref(),
    );
    patch.language = text(
        "language",
        c.language.as_ref().map(|l| l.to_lowercase()).as_ref(),
        w.language.as_ref(),
    );
    patch.asin = text("asin", c.asin.as_ref(), w.asin.as_ref());

    let isbn = c
        .isbn13
        .as_deref()
        .or(c.isbn10.as_deref())
        .and_then(metadata::isbn::to_isbn13);
    patch.isbn = text("isbn", isbn.as_ref(), w.isbn.as_ref());

    if free("published_year")
        && let Some(year) = c.published_year.map(i64::from)
        && Some(year) != w.published_year
    {
        patch.published_year = Some(Some(year));
    }

    if free("series")
        && let Some(name) = c.series.as_deref().and_then(clean)
    {
        let same_series = series_name.map(normalize_name) == Some(normalize_name(&name));
        let index = c
            .series_index
            .map(series_index)
            .or(same_series.then_some(w.series_index).flatten());
        if !same_series || index != w.series_index {
            patch.series = Some(Some(SeriesPatch { name, index }));
        }
    }

    if free("authors") && !c.authors.is_empty() {
        let names: Vec<String> = c.authors.iter().filter_map(|n| clean(n)).collect();
        if !names.is_empty() && !same_names(&people(work, ContributorRole::Author), &names) {
            patch.authors = Some(names);
        }
    }
    if free("narrators") && !c.narrators.is_empty() {
        let names: Vec<String> = c.narrators.iter().filter_map(|n| clean(n)).collect();
        if !names.is_empty() && !same_names(&people(work, ContributorRole::Narrator), &names) {
            patch.narrators = Some(names);
        }
    }
    patch
}

/// May a downloaded cover replace the work's current one? Not when a person set it (locked).
pub fn cover_allowed(locked: &[String]) -> bool {
    !locked.iter().any(|l| l == "cover")
}

#[cfg(test)]
mod tests {
    use super::*;
    use db::works::{Contributor, Work};

    fn cand(provider: &str, id: &str, title: &str, authors: &[&str]) -> Candidate {
        Candidate {
            provider: provider.into(),
            external_id: id.into(),
            title: title.into(),
            authors: authors.iter().map(|a| (*a).into()).collect(),
            ..Default::default()
        }
    }

    fn work(title: &str) -> WorkWithAuthors {
        WorkWithAuthors {
            work: Work {
                id: 1,
                title: title.into(),
                subtitle: None,
                description: None,
                series_id: None,
                series_index: None,
                language: None,
                isbn: None,
                asin: None,
                created_at: 0,
                updated_at: 0,
                published_year: None,
                locked_fields: "[]".into(),
                ..Work::default()
            },
            authors: Vec::new(),
        }
    }

    fn credit(name: &str, role: ContributorRole) -> Contributor {
        Contributor {
            author_id: 1,
            name: name.into(),
            role,
            position: 0,
        }
    }

    #[test]
    fn backoff_doubles_up_to_a_day_and_respects_retry_after() {
        assert_eq!(backoff_secs(1, None), 300);
        assert_eq!(backoff_secs(2, None), 600);
        assert_eq!(backoff_secs(3, None), 1200);
        assert_eq!(backoff_secs(12, None), BACKOFF_MAX_SECS);
        assert_eq!(backoff_secs(500, None), BACKOFF_MAX_SECS);
        assert_eq!(backoff_secs(0, None), 300);
        assert_eq!(backoff_secs(1, Some(Duration::from_secs(3600))), 3600);
        assert_eq!(backoff_secs(3, Some(Duration::from_secs(10))), 1200);
        assert_eq!(
            backoff_secs(1, Some(Duration::from_secs(10 * 86_400))),
            BACKOFF_MAX_SECS
        );
    }

    #[test]
    fn a_candidate_of_another_length_is_not_applied_but_another_record_of_it_may_be() {
        let ranked = vec![
            (1.0, cand("audnexus", "abridged", "Emma", &["Jane Austen"])),
            (0.9, cand("openlibrary", "1", "Emma", &["Jane Austen"])),
        ];
        let held = |c: &Candidate| c.external_id == "abridged";
        assert_eq!(decide(&ranked, 0.85, 0.05, held), Some(1));
        assert_eq!(decide(&ranked[..1], 0.85, 0.05, held), None);
        // Not a different book behind it.
        let other = vec![
            ranked[0].clone(),
            (
                0.9,
                cand("openlibrary", "2", "Persuasion", &["Jane Austen"]),
            ),
        ];
        assert_eq!(decide(&other, 0.85, 0.05, held), None);
    }

    #[test]
    fn a_clear_winner_is_applied() {
        let ranked = vec![
            (0.95, cand("a", "1", "Dune", &["Frank Herbert"])),
            (0.60, cand("a", "2", "Dune Messiah", &["Frank Herbert"])),
        ];
        assert_eq!(decide(&ranked, 0.85, 0.05, |_| false), Some(0));
        assert_eq!(
            decide(&ranked, 0.96, 0.05, |_| false),
            None,
            "below the threshold"
        );
        assert_eq!(decide(&[], 0.85, 0.05, |_| false), None);
    }

    #[test]
    fn a_close_rival_needs_a_person() {
        let ranked = vec![
            (0.90, cand("a", "1", "Dune", &["Frank Herbert"])),
            (0.88, cand("a", "2", "Dune", &["Brian Herbert"])),
        ];
        assert_eq!(decide(&ranked, 0.85, 0.05, |_| false), None);
        assert_eq!(
            decide(&ranked, 0.85, 0.01, |_| false),
            Some(0),
            "a smaller margin accepts it"
        );
    }

    #[test]
    fn the_same_book_at_two_providers_is_not_a_rival() {
        let ranked = vec![
            (1.0, cand("hardcover", "9", "Dune", &["Frank Herbert"])),
            (
                1.0,
                cand("openlibrary", "OL1W", "Dune", &["Frank  Herbert"]),
            ),
            (
                0.5,
                cand("googlebooks", "g", "Children of Dune", &["Frank Herbert"]),
            ),
        ];
        assert_eq!(decide(&ranked, 0.85, 0.05, |_| false), Some(0));
        let mut by_isbn = ranked.clone();
        by_isbn[1].1.title = "Dune (Special edition)".into();
        by_isbn[0].1.isbn13 = Some("9780441172719".into());
        by_isbn[1].1.isbn13 = Some("9780441172719".into());
        assert_eq!(decide(&by_isbn, 0.85, 0.05, |_| false), Some(0));
    }

    #[test]
    fn same_book_compares_ids_then_title_and_first_author() {
        let a = cand("a", "1", "The Hobbit", &["J. R. R. Tolkien"]);
        let mut b = cand("b", "2", "Hobbit, The", &["Someone Else"]);
        assert!(!same_book(&a, &b));
        b.asin = Some("B0".into());
        let mut a2 = a.clone();
        a2.asin = Some("b0".into());
        assert!(same_book(&a2, &b), "ASIN ignoring case");
        let no_author = cand("c", "3", "The Hobbit", &[]);
        assert!(
            same_book(&a, &no_author),
            "a missing author is not a contradiction"
        );
    }

    #[test]
    fn the_patch_fills_and_overwrites_what_is_not_locked() {
        let mut w = work("old title");
        w.work.description = Some("old description".into());
        w.authors = vec![credit("Old Author", ContributorRole::Author)];
        let c = Candidate {
            title: "New Title".into(),
            subtitle: Some("A subtitle".into()),
            description: Some("New description".into()),
            authors: vec!["Ann Author".into(), "Bob Author".into()],
            narrators: vec!["Nora".into()],
            series: Some("Saga".into()),
            series_index: Some(2.1),
            language: Some("EN".into()),
            published_year: Some(1999),
            isbn10: Some("0306406152".into()),
            asin: Some("B0ASIN".into()),
            ..cand("p", "1", "x", &[])
        };
        let p = patch_for(&w, None, &[], &c);
        assert_eq!(p.title.as_deref(), Some("New Title"));
        assert_eq!(p.subtitle, Some(Some("A subtitle".into())));
        assert_eq!(p.description, Some(Some("New description".into())));
        assert_eq!(p.language, Some(Some("en".into())));
        assert_eq!(p.published_year, Some(Some(1999)));
        assert_eq!(
            p.isbn,
            Some(Some("9780306406157".into())),
            "ISBN-10 becomes ISBN-13"
        );
        assert_eq!(p.asin, Some(Some("B0ASIN".into())));
        assert_eq!(
            p.authors,
            Some(vec!["Ann Author".into(), "Bob Author".into()])
        );
        assert_eq!(p.narrators, Some(vec!["Nora".into()]));
        assert_eq!(
            p.series,
            Some(Some(SeriesPatch {
                name: "Saga".into(),
                index: Some(2.1)
            }))
        );
    }

    #[test]
    fn locked_fields_never_appear_in_the_patch() {
        let w = work("my title");
        let c = Candidate {
            title: "Provider title".into(),
            subtitle: Some("S".into()),
            description: Some("D".into()),
            authors: vec!["A".into()],
            narrators: vec!["N".into()],
            series: Some("Saga".into()),
            language: Some("en".into()),
            published_year: Some(2000),
            isbn13: Some("9780306406157".into()),
            asin: Some("B0".into()),
            ..cand("p", "1", "x", &[])
        };
        let all: Vec<String> = db::edit::LOCKABLE_FIELDS
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert!(patch_for(&w, None, &all, &c).is_empty());
        assert!(!cover_allowed(&all));
        assert!(cover_allowed(&[]));

        let only_title = vec!["title".to_owned(), "authors".to_owned()];
        let p = patch_for(&w, None, &only_title, &c);
        assert_eq!(p.title, None);
        assert_eq!(p.authors, None);
        assert_eq!(
            p.subtitle,
            Some(Some("S".into())),
            "other fields still fill in"
        );
    }

    #[test]
    fn values_the_candidate_lacks_or_the_work_already_has_are_left_alone() {
        let mut w = work("Same");
        w.work.description = Some("Keep me".into());
        w.work.language = Some("en".into());
        w.authors = vec![
            credit("Ann Author", ContributorRole::Author),
            credit("Nora", ContributorRole::Narrator),
        ];
        let c = Candidate {
            title: "Same".into(),
            description: None,
            language: Some("en".into()),
            authors: vec!["ann author".into()],
            narrators: vec!["NORA".into()],
            ..cand("p", "1", "Same", &[])
        };
        assert!(patch_for(&w, None, &[], &c).is_empty(), "nothing differs");
    }

    #[test]
    fn a_series_keeps_its_position_when_the_candidate_has_none() {
        let mut w = work("T");
        w.work.series_id = Some(3);
        w.work.series_index = Some(4.0);
        let mut c = cand("p", "1", "T", &[]);
        c.series = Some("SAGA".into());
        assert!(
            patch_for(&w, Some("Saga"), &[], &c).series.is_none(),
            "same series, same position"
        );
        c.series_index = Some(5.0);
        assert_eq!(
            patch_for(&w, Some("Saga"), &[], &c).series,
            Some(Some(SeriesPatch {
                name: "SAGA".into(),
                index: Some(5.0)
            }))
        );
        c.series = Some("Other".into());
        c.series_index = None;
        assert_eq!(
            patch_for(&w, Some("Saga"), &[], &c).series,
            Some(Some(SeriesPatch {
                name: "Other".into(),
                index: None
            })),
            "another series does not inherit the old position"
        );
    }
}
