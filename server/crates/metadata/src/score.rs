//! Beets-style matching score: how likely is it that `candidate` is the book in `query`?
//!
//! All functions here are pure. The score is in `0.0..=1.0`:
//! - an exact ISBN or ASIN match is `1.0`;
//! - otherwise `0.6 * title + 0.4 * author` (title only when the query has no author);
//! - for audiobooks, a length that agrees with ours adds to a title and author that both match
//!   ([`Runtime`], ADR 0039).

use strsim::normalized_levenshtein;

use crate::isbn::to_isbn13;
use crate::model::{Candidate, Query};
use crate::text::{name_parts, title_parts};

const TITLE_WEIGHT: f32 = 0.6;
const AUTHOR_WEIGHT: f32 = 0.4;
/// The candidate has no author at all: we cannot confirm, but it is not a contradiction either.
const AUTHOR_UNKNOWN: f32 = 0.4;

/// A length within this many seconds, or this share of the candidate's, fits.
const FITS_SECS: f64 = 60.0;
const FITS_SHARE: f64 = 0.01;
/// A length further off than both of these is another edition (abridged, another narrator).
const FAR_SECS: f64 = 600.0;
const FAR_SHARE: f64 = 0.05;
/// What a fitting length adds, and how alike title and author must be for it.
const FITS_GAIN: f32 = 0.1;
const FITS_NEEDS: f32 = 0.8;

/// How the candidate's length compares with ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Runtime {
    Fits,
    /// One of the two lengths is unknown, or they are neither close nor far apart.
    Unknown,
    Far,
}

/// Compare the length of the audiobook with the one the candidate gives.
pub fn runtime(query: &Query, candidate: &Candidate) -> Runtime {
    let (Some(ours), Some(theirs)) = (query.duration_secs, candidate.duration_secs) else {
        return Runtime::Unknown;
    };
    if ours == 0 || theirs == 0 {
        return Runtime::Unknown;
    }
    let (theirs, off) = (
        f64::from(theirs),
        (f64::from(ours) - f64::from(theirs)).abs(),
    );
    if off <= FITS_SECS.max(theirs * FITS_SHARE) {
        Runtime::Fits
    } else if off > FAR_SECS && off > theirs * FAR_SHARE {
        Runtime::Far
    } else {
        Runtime::Unknown
    }
}

/// Is this candidate never to be applied without asking, whatever its score? One with another
/// length, unless the files name it by ISBN or ASIN.
pub fn held_back(query: &Query, candidate: &Candidate) -> bool {
    runtime(query, candidate) == Runtime::Far && !exact_id_match(query, candidate)
}

/// Score `candidate` against `query`, `0.0..=1.0`. Higher is better.
pub fn score(query: &Query, candidate: &Candidate) -> f32 {
    if exact_id_match(query, candidate) {
        return 1.0;
    }
    let title = title_similarity(
        &query.title,
        &candidate.title,
        candidate.subtitle.as_deref(),
    );
    let author = match query
        .author
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        Some(q) => {
            if candidate.authors.is_empty() {
                Some(AUTHOR_UNKNOWN)
            } else {
                Some(authors_similarity(q, &candidate.authors))
            }
        }
        None => None,
    };
    let mut s = match author {
        Some(a) => TITLE_WEIGHT * title + AUTHOR_WEIGHT * a,
        None => title,
    };
    // Only together with a title and an author that match: never by itself.
    if title >= FITS_NEEDS
        && author.is_some_and(|a| a >= FITS_NEEDS)
        && runtime(query, candidate) == Runtime::Fits
    {
        s += FITS_GAIN;
    }
    s.clamp(0.0, 1.0)
}

/// Rank candidates best-first: by score, then those whose length fits (stable beyond that).
/// Returns `(score, candidate)`.
pub fn rank(query: &Query, candidates: Vec<Candidate>) -> Vec<(f32, Candidate)> {
    let mut v: Vec<(f32, Candidate)> = candidates
        .into_iter()
        .map(|c| (score(query, &c), c))
        .collect();
    v.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| runtime(query, &a.1).cmp(&runtime(query, &b.1)))
    });
    v
}

fn exact_id_match(query: &Query, c: &Candidate) -> bool {
    if let Some(q) = query.isbn.as_deref().and_then(to_isbn13) {
        let matches = |x: &Option<String>| x.as_deref().and_then(to_isbn13).is_some_and(|x| x == q);
        if matches(&c.isbn13) || matches(&c.isbn10) {
            return true;
        }
    }
    if let (Some(q), Some(a)) = (query.asin.as_deref(), c.asin.as_deref()) {
        let q = q.trim();
        if !q.is_empty() && q.eq_ignore_ascii_case(a.trim()) {
            return true;
        }
    }
    false
}

fn sorted_tokens(s: &str) -> String {
    let mut t: Vec<&str> = s.split(' ').filter(|w| !w.is_empty()).collect();
    t.sort_unstable();
    t.join(" ")
}

/// Similarity of two normalised strings: edit distance, or the same words in another order
/// (slightly discounted).
fn text_similarity(a: &str, b: &str) -> f32 {
    if a.is_empty() && b.is_empty() {
        return 0.0; // nothing to compare: no evidence
    }
    let direct = normalized_levenshtein(a, b) as f32;
    let reordered = normalized_levenshtein(&sorted_tokens(a), &sorted_tokens(b)) as f32 * 0.9;
    direct.max(reordered)
}

/// Title similarity. Subtitles are optional decoration: "Frankenstein" matches
/// "Frankenstein: or, The Modern Prometheus", but two *different* subtitles ("Dune: Messiah" vs
/// "Dune: Children") are compared in full.
pub fn title_similarity(query_title: &str, cand_title: &str, cand_subtitle: Option<&str>) -> f32 {
    let q = title_parts(query_title);
    // Providers split the subtitle off; put it back so both sides are comparable.
    let joined;
    let cand_full_title = match cand_subtitle.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sub) if !crate::text::fold(cand_title).contains(&crate::text::fold(sub)) => {
            joined = format!("{}: {}", cand_title.trim(), sub);
            joined.as_str()
        }
        _ => cand_title,
    };
    let c = title_parts(cand_full_title);

    let full = text_similarity(&q.full, &c.full);
    let main = text_similarity(&q.main, &c.main);
    let main_factor = match (q.has_subtitle, c.has_subtitle) {
        (false, false) => 1.0,
        (true, true) => 0.75, // both have one, they differ (the full comparison did not win)
        _ => 0.95,            // one side simply has no subtitle
    };
    full.max(main * main_factor)
}

/// Split "A; B", "A & B", "A and B" into several names. A comma is not a separator
/// ("Shelley, Mary" is one person).
fn split_authors(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for part in s.split(';') {
        for p in part.split(" & ").flat_map(|p| p.split(" and ")) {
            let p = p.trim();
            if !p.is_empty() {
                out.push(p);
            }
        }
    }
    out
}

/// Similarity of two person names, `0.0..=1.0`: family name 70 %, given names/initials 30 %.
pub fn name_similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (name_parts(a), name_parts(b));
    if a.family.is_empty() || b.family.is_empty() {
        return 0.0;
    }
    let family = normalized_levenshtein(&a.family, &b.family) as f32;
    let given = given_similarity(&a.given, &b.given);
    0.7 * family + 0.3 * given
}

fn given_similarity(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.8; // "Tolkien" vs "J. R. R. Tolkien": plausible, not confirmed
    }
    if a == b {
        return 1.0;
    }
    // Initials: "j r r" vs "john ronald reuel", or "mary" vs "mary wollstonecraft".
    let ia: Vec<char> = a.iter().filter_map(|t| t.chars().next()).collect();
    let ib: Vec<char> = b.iter().filter_map(|t| t.chars().next()).collect();
    let n = ia.len().min(ib.len());
    if ia[..n] == ib[..n] {
        // Same initials. If a whole-word pair differs ("john" vs "jon") we still trust it a bit
        // less than an exact match.
        let words_agree = a
            .iter()
            .zip(b.iter())
            .all(|(x, y)| x == y || x.len() == 1 || y.len() == 1);
        return if words_agree { 0.95 } else { 0.8 };
    }
    normalized_levenshtein(&a.join(" "), &b.join(" ")) as f32 * 0.7
}

/// Every query author should be found among the candidate's authors; extra candidate authors
/// (editors, translators) are not penalised. Averages the best match of each query author.
pub fn authors_similarity(query_author: &str, candidate_authors: &[String]) -> f32 {
    let qs = split_authors(query_author);
    if qs.is_empty() || candidate_authors.is_empty() {
        return 0.0;
    }
    let total: f32 = qs
        .iter()
        .map(|q| {
            candidate_authors
                .iter()
                .map(|c| name_similarity(q, c))
                .fold(0.0, f32::max)
        })
        .sum();
    total / qs.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    fn cand(title: &str, authors: &[&str]) -> Candidate {
        Candidate {
            provider: "test".into(),
            external_id: "1".into(),
            title: title.into(),
            authors: authors.iter().map(|s| s.to_string()).collect(),
            ..Candidate::default()
        }
    }

    fn q(title: &str, author: Option<&str>) -> Query {
        Query {
            title: title.into(),
            author: author.map(str::to_string),
            kind: Kind::Ebook,
            ..Query::default()
        }
    }

    #[test]
    fn exact_isbn_is_one_even_if_titles_differ() {
        let query = Query::new("Totally different", Kind::Ebook).isbn("0-14-143947-5");
        let mut c = cand("Frankenstein", &["Mary Shelley"]);
        c.isbn13 = Some("9780141439471".into());
        assert_eq!(score(&query, &c), 1.0);
        // ISBN-10 on one side, ISBN-13 on the other
        let mut c2 = cand("Frankenstein", &[]);
        c2.isbn10 = Some("0141439475".into());
        let q13 = Query::new("x", Kind::Ebook).isbn("978-0-14-143947-1");
        assert_eq!(score(&q13, &c2), 1.0);
    }

    #[test]
    fn different_isbn_does_not_score_one() {
        let query = Query::new("Frankenstein", Kind::Ebook)
            .author("Mary Shelley")
            .isbn("9780306406157");
        let mut c = cand("Frankenstein", &["Mary Shelley"]);
        c.isbn13 = Some("9780141439471".into());
        // titles and authors agree, so it is still a high score, but this is not the id shortcut
        assert!(score(&query, &c) > 0.9);
    }

    #[test]
    fn invalid_query_isbn_is_ignored() {
        let query = Query::new("Zzz", Kind::Ebook).isbn("9780141439472");
        let mut c = cand("Frankenstein", &[]);
        c.isbn13 = Some("9780141439472".into());
        assert!(score(&query, &c) < 0.5);
    }

    #[test]
    fn exact_asin_is_one() {
        let query = Query::new("whatever", Kind::Audiobook).asin("b00fqrcm9o");
        let mut c = cand("Frankenstein", &[]);
        c.asin = Some("B00FQRCM9O".into());
        assert_eq!(score(&query, &c), 1.0);
    }

    #[test]
    fn perfect_title_and_author() {
        let s = score(
            &q("Frankenstein", Some("Mary Shelley")),
            &cand("Frankenstein", &["Mary Shelley"]),
        );
        assert!((s - 1.0).abs() < 1e-6, "{s}");
    }

    #[test]
    fn subtitle_in_candidate_does_not_hurt() {
        let query = q("Frankenstein", Some("Mary Shelley"));
        let c = cand(
            "Frankenstein; or, The Modern Prometheus",
            &["Mary Wollstonecraft Shelley"],
        );
        let s = score(&query, &c);
        assert!(s > 0.9, "{s}");
    }

    #[test]
    fn subtitle_given_separately_is_rejoined() {
        let mut c = cand("Frankenstein", &["Mary Shelley"]);
        c.subtitle = Some("or, The Modern Prometheus".into());
        let full = q(
            "Frankenstein: or, The Modern Prometheus",
            Some("Mary Shelley"),
        );
        assert!((score(&full, &c) - 1.0).abs() < 1e-6);
        let short = q("Frankenstein", Some("Mary Shelley"));
        assert!(score(&short, &c) > 0.95);
    }

    #[test]
    fn different_subtitles_are_told_apart() {
        let messiah = cand("Dune: Messiah", &["Frank Herbert"]);
        let children = cand("Dune: Children of Dune", &["Frank Herbert"]);
        let query = q("Dune: Messiah", Some("Frank Herbert"));
        assert!(score(&query, &messiah) > score(&query, &children) + 0.1);
    }

    #[test]
    fn wrong_book_by_same_author_is_low() {
        let s = score(
            &q("Frankenstein", Some("Mary Shelley")),
            &cand("The Last Man", &["Mary Shelley"]),
        );
        assert!(s < 0.6, "{s}");
    }

    #[test]
    fn same_title_other_author_is_middling() {
        let s = score(
            &q("Frankenstein", Some("Mary Shelley")),
            &cand("Frankenstein", &["Peggy Ann Hall"]),
        );
        assert!((0.55..0.8).contains(&s), "{s}");
    }

    #[test]
    fn typo_and_case_and_punctuation() {
        let s = score(
            &q("ALICE'S ADVENTURES IN WONDERLAND", Some("lewis carroll")),
            &cand("Alice’s Adventures in Wonderland", &["Lewis Carroll"]),
        );
        assert!(s > 0.99, "{s}");
        let typo = score(
            &q("Alice's Adventurs in Wonderland", Some("Lewis Carol")),
            &cand("Alice's Adventures in Wonderland", &["Lewis Carroll"]),
        );
        assert!(typo > 0.9, "{typo}");
    }

    #[test]
    fn diacritics_and_articles() {
        let s = score(&q("The Étranger", None), &cand("Etranger", &[]));
        assert!(s > 0.99, "{s}");
        let s = score(
            &q("Lord of the Rings, The", Some("Tolkien, J.R.R.")),
            &cand("The Lord of the Rings", &["J. R. R. Tolkien"]),
        );
        assert!(s > 0.99, "{s}");
    }

    #[test]
    fn last_first_author_order() {
        assert!(name_similarity("Shelley, Mary", "Mary Shelley") > 0.999);
        assert!(name_similarity("Mary Shelley", "Mary Wollstonecraft Shelley") > 0.95);
        assert!(name_similarity("Tolkien", "J. R. R. Tolkien") > 0.9);
        assert!(name_similarity("John Smith", "Jane Smythe") < 0.9);
        assert!(name_similarity("Shelley", "Herbert") < 0.5);
    }

    #[test]
    fn initials_match_full_names() {
        assert!(name_similarity("J.R.R. Tolkien", "John Ronald Reuel Tolkien") > 0.95);
        assert!(name_similarity("J.K. Rowling", "Joanne Rowling") > 0.9);
        assert!(
            name_similarity("J.K. Rowling", "Stephen Rowling")
                < name_similarity("J.K. Rowling", "Joanne Rowling")
        );
    }

    #[test]
    fn multiple_query_authors() {
        let c = vec!["Neil Gaiman".to_string(), "Terry Pratchett".to_string()];
        assert!(authors_similarity("Terry Pratchett & Neil Gaiman", &c) > 0.99);
        assert!(authors_similarity("Gaiman, Neil; Pratchett, Terry", &c) > 0.99);
        assert!(authors_similarity("Neil Gaiman and Terry Pratchett", &c) > 0.99);
        // Only one of the two query authors is present
        let one = vec!["Neil Gaiman".to_string()];
        let s = authors_similarity("Neil Gaiman & Terry Pratchett", &one);
        assert!((0.5..0.8).contains(&s), "{s}");
        // Extra candidate authors (translator, editor) are fine
        let extra = vec!["Mary Shelley".to_string(), "Maurice Hindle".to_string()];
        assert!(authors_similarity("Mary Shelley", &extra) > 0.99);
    }

    #[test]
    fn missing_candidate_author_is_neutral_not_fatal() {
        let with = score(
            &q("Frankenstein", Some("Mary Shelley")),
            &cand("Frankenstein", &[]),
        );
        let wrong = score(
            &q("Frankenstein", Some("Mary Shelley")),
            &cand("Frankenstein", &["Peggy Ann Hall"]),
        );
        assert!(with > 0.7 && with < 0.9, "{with}");
        assert!(with > wrong - 0.05);
    }

    #[test]
    fn no_query_author_scores_on_title_only() {
        let s = score(
            &q("Frankenstein", None),
            &cand("Frankenstein", &["Mary Shelley"]),
        );
        assert!((s - 1.0).abs() < 1e-6);
        let s = score(
            &q("Frankenstein", Some("  ")),
            &cand("Frankenstein", &["Mary Shelley"]),
        );
        assert!((s - 1.0).abs() < 1e-6);
    }

    #[test]
    fn empty_titles_do_not_match() {
        assert_eq!(score(&q("", None), &cand("", &[])), 0.0);
        assert!(score(&q("???", None), &cand("!!!", &[])) < 0.1);
    }

    #[test]
    fn score_is_within_bounds() {
        let titles = [
            "",
            "a",
            "Frankenstein",
            "The Raven and other poems",
            "Ünïcødé",
            "x:y;z - w",
        ];
        let authors = [
            None,
            Some(""),
            Some("Mary Shelley"),
            Some("Poe, Edgar Allan"),
        ];
        for t1 in titles {
            for t2 in titles {
                for a in authors {
                    let s = score(&q(t1, a), &cand(t2, &["Edgar Allan Poe"]));
                    assert!((0.0..=1.0).contains(&s), "{t1}/{t2}/{a:?}: {s}");
                }
            }
        }
    }

    fn listened(title: &str, author: &str, secs: u32) -> Query {
        Query {
            duration_secs: Some(secs),
            kind: Kind::Audiobook,
            ..q(title, Some(author))
        }
    }

    fn edition(id: &str, title: &str, author: &str, secs: u32) -> Candidate {
        Candidate {
            external_id: id.into(),
            duration_secs: Some(secs),
            ..cand(title, &[author])
        }
    }

    const HOUR: u32 = 3600;

    #[test]
    fn a_length_within_a_minute_or_a_percent_fits_and_one_far_off_does_not() {
        // Pride and Prejudice, about 11 h 35 min.
        let full = 11 * HOUR + 35 * 60;
        let c = edition("a", "Pride and Prejudice", "Jane Austen", full);
        let of = |secs| runtime(&listened("Pride and Prejudice", "Jane Austen", secs), &c);
        assert_eq!(of(full + 60), Runtime::Fits);
        assert_eq!(of(full - 417), Runtime::Fits, "1%");
        assert_eq!(of(full - 419), Runtime::Unknown);
        assert_eq!(of(full - 34 * 60), Runtime::Unknown, "under 5%");
        assert_eq!(of(full - 36 * 60), Runtime::Far);
        // A short story: 9 minutes are 20%, but not more than 10 minutes.
        let short = edition("b", "The Raven", "Poe", 45 * 60);
        assert_eq!(
            runtime(&listened("The Raven", "Poe", 36 * 60), &short),
            Runtime::Unknown
        );
        let mut unknown = c.clone();
        unknown.duration_secs = None;
        assert_eq!(
            runtime(&listened("x", "y", full), &unknown),
            Runtime::Unknown
        );
        assert_eq!(
            runtime(&q("x", None), &c),
            Runtime::Unknown,
            "our length is unknown"
        );
    }

    #[test]
    fn a_fitting_length_lifts_a_title_and_author_match_but_never_alone() {
        let secs = 10 * HOUR + 52 * 60;
        // A name and a title that are close, not sure.
        let query = listened("Mansfeld Prk", "Joan Austin", secs);
        let mut c = edition("a", "Mansfield Park", "Jane Austen", secs + 20);
        let with = score(&query, &c);
        c.duration_secs = None;
        let without = score(&query, &c);
        assert!(
            (with - (without + 0.1).min(1.0)).abs() < 1e-6,
            "{without} {with}"
        );
        assert!(without < 0.85 && with >= 0.85, "{without} {with}");
        // The same length says nothing about another author, another title, or no author.
        for (title, author) in [
            ("The Hobbit", "Peggy Ann Hall"),
            ("The Silmarillion", "J. R. R. Tolkien"),
        ] {
            let query = listened("The Hobbit", "J. R. R. Tolkien", secs);
            let mut other = edition("b", title, author, secs);
            let timed = score(&query, &other);
            other.duration_secs = None;
            assert_eq!(timed, score(&query, &other), "{title} {author}");
        }
        let nameless = Query {
            author: None,
            ..listened("The Hobit", "", secs)
        };
        let mut c = edition("c", "The Hobbit", "J. R. R. Tolkien", secs);
        let timed = score(&nameless, &c);
        c.duration_secs = None;
        assert_eq!(timed, score(&nameless, &c));
    }

    #[test]
    fn two_narrators_and_an_abridged_edition_are_told_apart_by_length() {
        // The files are 12 h 7 min long.
        let query = listened("Emma", "Jane Austen", 12 * HOUR + 7 * 60);
        let ranked = rank(
            &query,
            vec![
                edition("abridged", "Emma", "Jane Austen", 3 * HOUR + 2 * 60),
                edition("slower-reader", "Emma", "Jane Austen", 16 * HOUR + 38 * 60),
                edition("ours", "Emma", "Jane Austen", 12 * HOUR + 8 * 60),
            ],
        );
        let ids: Vec<&str> = ranked.iter().map(|(_, c)| c.external_id.as_str()).collect();
        assert_eq!(ids, ["ours", "abridged", "slower-reader"]);
        assert!(!held_back(&query, &ranked[0].1));
        assert!(held_back(&query, &ranked[1].1) && held_back(&query, &ranked[2].1));
        // Identify still shows them all with their score.
        assert!(ranked[1].0 > 0.99);
    }

    #[test]
    fn an_exact_asin_is_applied_whatever_its_length() {
        let query = Query {
            asin: Some("B00FQRCM9O".into()),
            ..listened("Emma", "Jane Austen", 2 * HOUR)
        };
        let mut c = edition("B00FQRCM9O", "Emma", "Jane Austen", 12 * HOUR);
        c.asin = Some("B00FQRCM9O".into());
        assert_eq!(runtime(&query, &c), Runtime::Far);
        assert!(!held_back(&query, &c));
    }

    #[test]
    fn rank_orders_best_first() {
        let query = q("The Raven", Some("Edgar Allan Poe"));
        let ranked = rank(
            &query,
            vec![
                cand("The Black Cat", &["Edgar Allan Poe"]),
                cand("The Raven", &["Edgar Allan Poe"]),
                cand("The Raven Boys", &["Maggie Stiefvater"]),
            ],
        );
        assert_eq!(ranked[0].1.title, "The Raven");
        assert!(ranked[0].0 > ranked[1].0 && ranked[1].0 >= ranked[2].0);
    }
}
