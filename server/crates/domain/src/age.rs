//! Age ratings (ADR 0014): the ordered scale and the normaliser that maps whatever a book's
//! metadata says ("R18 +", "Adults Only 18 +", "Mature (17+)", "M", ...) onto it.
//!
//! The scale is ComicInfo's `AgeRating` vocabulary, ordered. A limit of an admin and the rating of a
//! work are both compared by **rank**. Pure functions only: the database layer decides what to do
//! with the answer (`db::access`).
//!
//! # Three outcomes, and why the third matters
//! [`parse`] gives:
//! - [`AgeRating::Rated`]: a name on the scale (and its rank);
//! - [`AgeRating::Unrated`]: nothing, or an explicit "we do not know" (`Unknown`, `Rating Pending`,
//!   `Not Rated`, ...): the only case `allow_unrated` lets through;
//! - [`AgeRating::Unrecognised`]: text that says *something* we cannot read (`Adults only!`,
//!   `Mature 17+ (Manga)`). It is **not** unrated: for a user with an age limit it is restricted,
//!   so a spelling nobody anticipated can never be a way past the limit.
//!
//! # The key
//! Spellings are compared by a *key*: the text in NFKC form, lower case, with everything except
//! letters, digits and `+` removed. So `R18 +`, `r-18+`, `R 18+` all become `r18+` and
//! `Mature (17+)` becomes `mature17+`.

/// The ratings an admin can choose from, most permissive first, each with its rank. Equal ranks
/// are equivalent names (`Everyone` and `G`).
///
/// ADR 0014 lists "Everyone, G, Early Childhood, ..."; `Early Childhood` is placed first here
/// because a limit of `Everyone` must not hide the books written for the youngest readers.
pub const AGE_SCALE: &[(&str, u8)] = &[
    ("Early Childhood", 0),
    ("Everyone", 1),
    ("G", 1),
    ("Kids to Adults", 2),
    ("Everyone 10+", 3),
    ("PG", 3),
    ("Teen", 4),
    ("MA15+", 5),
    ("Mature 17+", 6),
    ("M", 6),
    ("R18+", 7),
    ("Adults Only 18+", 8),
    ("X18+", 9),
];

/// The rank of a work whose rating could not be read: above every rank of the scale, so no limit
/// ever lets it through.
pub const UNRECOGNISED_RANK: u8 = u8::MAX;

/// What a piece of text says about an age rating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeRating {
    /// A name on [`AGE_SCALE`] and its rank.
    Rated { name: &'static str, rank: u8 },
    /// Empty, or an explicit "unknown / pending / not rated".
    Unrated,
    /// Something that is not empty and that we cannot map (treated as the most restricted).
    Unrecognised,
}

/// Spellings (as keys, see the module docs) of each name on the scale, besides the name itself.
const ALIASES: &[(&str, &[&str])] = &[
    (
        "Early Childhood",
        &[
            "earlychildhood",
            "early",
            "ec",
            "kids",
            "kid",
            "children",
            "childrens",
            "child",
            "preschool",
            "toddler",
        ],
    ),
    (
        "Everyone",
        &[
            "e",
            "allages",
            "all",
            "everybody",
            "general",
            "generalaudience",
            "generalaudiences",
        ],
    ),
    ("G", &[]),
    ("Kids to Adults", &["kidstoadults", "kidstoadult"]),
    ("Everyone 10+", &["everyone10", "e10+", "e10", "10+"]),
    ("PG", &[]),
    (
        "Teen",
        &["teens", "t", "teen13+", "teen13", "13+", "teenager"],
    ),
    ("MA15+", &["ma15", "ma15+", "15+"]),
    (
        "Mature 17+",
        &["mature17", "mature", "m17+", "m17", "17+", "mature17plus"],
    ),
    ("M", &[]),
    ("R18+", &["r18", "r", "rrated"]),
    (
        "Adults Only 18+",
        &[
            "adultsonly18",
            "adultsonly",
            "adult",
            "adults",
            "adult18+",
            "adults18+",
            "a18+",
            "18+",
            "ao",
            "nc17",
            "nc17+",
        ],
    ),
    (
        "X18+",
        &[
            "x18", "x", "xxx", "nsfw", "explicit", "porn", "hentai", "x18plus",
        ],
    ),
];

/// Keys that say "we do not know" (the only ones that count as unrated, besides empty).
const UNRATED_KEYS: &[&str] = &[
    "unknown",
    "ratingpending",
    "pending",
    "notrated",
    "unrated",
    "nr",
    "none",
    "na",
    "unspecified",
    "notspecified",
    "notapplicable",
    "tbd",
];

/// Words that may come in front of a rating (`Rated: Teen`, `Ages 13+`).
const NOISE_PREFIXES: &[&str] = &["agerating", "rating", "rated", "ages", "age"];

/// The lower-case spellings (name text, not keys) of ratings the database may hold and that mean
/// "unrated". See [`unrated_spellings`].
const UNRATED_TEXTS: &[&str] = &["unknown", "rating pending", "not rated", "unrated"];

/// The comparison key of a text (see the module docs).
pub fn key(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric() || *c == '+')
        .collect()
}

fn named(name: &'static str) -> AgeRating {
    let rank = AGE_SCALE
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(UNRECOGNISED_RANK, |(_, r)| *r);
    AgeRating::Rated { name, rank }
}

/// The name for an age in years: the lowest rating whose minimum age is at least `n` (so an odd
/// age such as 14 lands on the stricter neighbour).
fn named_for_age(n: u32) -> AgeRating {
    named(match n {
        0 => "Everyone",
        1..=10 => "Everyone 10+",
        11..=13 => "Teen",
        14..=15 => "MA15+",
        16..=17 => "Mature 17+",
        _ => "Adults Only 18+",
    })
}

fn lookup(k: &str) -> Option<AgeRating> {
    for (name, aliases) in ALIASES {
        if key(name) == k || aliases.contains(&k) {
            return Some(named(name));
        }
    }
    if UNRATED_KEYS.contains(&k) {
        return Some(AgeRating::Unrated);
    }
    // A bare age: `13`, `13+`, `18`.
    let digits = k.strip_suffix('+').unwrap_or(k);
    if (1..=2).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        return digits.parse().ok().map(named_for_age);
    }
    None
}

/// Does the key contain a standalone two-digit number of 18 or more (`18`, `21`, but not the
/// `2024` of a year)?
fn mentions_adult_age(k: &str) -> bool {
    let bytes = k.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i - start == 2 && k[start..i].parse::<u32>().is_ok_and(|n| n >= 18) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

/// What `text` says about an age rating.
pub fn parse(text: &str) -> AgeRating {
    if text.trim().is_empty() {
        return AgeRating::Unrated;
    }
    let k = key(text);
    if k.is_empty() {
        // Only punctuation (`-`, `?`): somebody wrote something, we cannot read it.
        return AgeRating::Unrecognised;
    }
    if let Some(found) = lookup(&k) {
        return found;
    }
    for prefix in NOISE_PREFIXES {
        if let Some(rest) = k.strip_prefix(prefix)
            && !rest.is_empty()
            && let Some(found) = lookup(rest)
        {
            return found;
        }
    }
    // Anything that mentions an adult age ("18 and over", "Ages 18 and up", "Teen (18+ content)")
    // is at least `Adults Only 18+`: wrong in the strict direction at worst.
    if mentions_adult_age(&k) {
        return if k.starts_with('x') || k.contains("xxx") {
            named("X18+")
        } else {
            named("Adults Only 18+")
        };
    }
    AgeRating::Unrecognised
}

/// The rank of a rating text, `None` if it is unrated or unrecognised.
pub fn rank(text: &str) -> Option<u8> {
    match parse(text) {
        AgeRating::Rated { rank, .. } => Some(rank),
        _ => None,
    }
}

/// The name on [`AGE_SCALE`] for a rating text (`mature (17+)` gives `Mature 17+`), or `None` if
/// it is unrated or unrecognised.
pub fn canonical(text: &str) -> Option<&'static str> {
    match parse(text) {
        AgeRating::Rated { name, .. } => Some(name),
        _ => None,
    }
}

/// What to store in `works.age_rating` for a rating found in a file's metadata: the canonical name
/// for anything on the scale, `None` for nothing or an explicit "unknown", and the original text
/// (trimmed, spaces collapsed) for text we cannot read, so that an admin still sees it. The second
/// value is `true` in that last case, for the caller to log.
pub fn for_storage(raw: Option<&str>) -> (Option<String>, bool) {
    let Some(raw) = raw else {
        return (None, false);
    };
    match parse(raw) {
        AgeRating::Rated { name, .. } => (Some(name.to_owned()), false),
        AgeRating::Unrated => (None, false),
        AgeRating::Unrecognised => (
            Some(raw.split_whitespace().collect::<Vec<_>>().join(" ")),
            true,
        ),
    }
}

/// Is this exactly the text [`for_storage`] would store for a rating on the scale?
pub fn is_canonical(text: &str) -> bool {
    AGE_SCALE.iter().any(|(n, _)| *n == text)
}

/// The lower-case names on the scale whose rank is `max_rank` or below: what a work's stored
/// rating (always canonical, see [`for_storage`]) is compared with in SQL.
pub fn allowed_names(max_rank: u8) -> Vec<String> {
    AGE_SCALE
        .iter()
        .filter(|(_, r)| *r <= max_rank)
        .map(|(n, _)| n.to_lowercase())
        .collect()
}

/// The lower-case names of exactly this rank.
pub fn names_of_rank(rank: u8) -> Vec<String> {
    AGE_SCALE
        .iter()
        .filter(|(_, r)| *r == rank)
        .map(|(n, _)| n.to_lowercase())
        .collect()
}

/// Every lower-case name on the scale.
pub fn known_names() -> Vec<String> {
    allowed_names(u8::MAX)
}

/// The lower-case texts that mean "unrated" besides empty and `NULL`. [`for_storage`] never writes
/// them (it writes `NULL`), but a row from before the normaliser may still hold one.
pub fn unrated_spellings() -> Vec<String> {
    UNRATED_TEXTS.iter().map(|s| (*s).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Option<&'static str> {
        canonical(text)
    }

    #[test]
    fn the_scale_is_ordered_and_names_resolve() {
        let ranks: Vec<u8> = AGE_SCALE.iter().map(|(_, r)| *r).collect();
        assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "{ranks:?}");
        for (n, r) in AGE_SCALE {
            assert_eq!(canonical(n), Some(*n), "{n}");
            assert_eq!(rank(n), Some(*r), "{n}");
            assert!(is_canonical(n));
        }
        assert_eq!(rank("teen"), Some(4));
        assert_eq!(rank("  MATURE 17+ "), Some(6));
    }

    #[test]
    fn the_exploit_spellings_map_to_adult_ranks() {
        for (text, expected) in [
            ("18+", "Adults Only 18+"),
            ("18", "Adults Only 18+"),
            ("R18 +", "R18+"),
            ("R-18", "R18+"),
            ("r 18+", "R18+"),
            ("Adults Only 18 +", "Adults Only 18+"),
            ("ADULTS ONLY", "Adults Only 18+"),
            ("adults only!!!!", "Adults Only 18+"),
            ("Adult", "Adults Only 18+"),
            ("adults", "Adults Only 18+"),
            ("Mature (17+)", "Mature 17+"),
            ("mature 17 +", "Mature 17+"),
            ("MATURE", "Mature 17+"),
            ("17+", "Mature 17+"),
            ("M", "M"),
            ("m", "M"),
            ("X", "X18+"),
            ("xxx", "X18+"),
            ("NSFW", "X18+"),
            ("x 18 +", "X18+"),
            ("X-18+", "X18+"),
            ("MA 15+", "MA15+"),
            ("MA15", "MA15+"),
            ("15+", "MA15+"),
            ("T", "Teen"),
            ("13+", "Teen"),
            ("Teens", "Teen"),
            ("Teen 13+", "Teen"),
            ("10+", "Everyone 10+"),
            ("Everyone10+", "Everyone 10+"),
            ("E10+", "Everyone 10+"),
            ("pg", "PG"),
            ("g", "G"),
            ("E", "Everyone"),
            ("Everyone", "Everyone"),
            ("All Ages", "Everyone"),
            ("all-ages", "Everyone"),
            ("Kids", "Early Childhood"),
            ("Children", "Early Childhood"),
            ("early childhood", "Early Childhood"),
            ("Early-Childhood", "Early Childhood"),
            ("kids to adults", "Kids to Adults"),
            ("Rated: Teen", "Teen"),
            ("Ages 18+", "Adults Only 18+"),
            ("Rated R18+", "R18+"),
            // Fullwidth forms fold (NFKC).
            ("\u{ff11}\u{ff18}\u{ff0b}", "Adults Only 18+"),
        ] {
            assert_eq!(name(text), Some(expected), "{text:?}");
        }
    }

    #[test]
    fn odd_ages_land_on_the_stricter_neighbour() {
        for (text, expected) in [
            ("12+", "Teen"),
            ("14+", "MA15+"),
            ("16+", "Mature 17+"),
            ("19+", "Adults Only 18+"),
            ("21", "Adults Only 18+"),
            ("18 and over", "Adults Only 18+"),
            ("Teen (18+ content)", "Adults Only 18+"),
            ("x rated 18+ only", "X18+"),
            ("6+", "Everyone 10+"),
        ] {
            assert_eq!(name(text), Some(expected), "{text:?}");
        }
        // A year is not an age.
        assert_eq!(
            parse("Everyone 10+ (2024 edition)"),
            AgeRating::Unrecognised
        );
    }

    #[test]
    fn nothing_and_explicit_unknowns_are_unrated() {
        for text in [
            "",
            "   ",
            "Unknown",
            "unknown",
            "Rating Pending",
            "Not Rated",
            "unrated",
            "N/A",
            "None",
        ] {
            assert_eq!(parse(text), AgeRating::Unrated, "{text:?}");
        }
    }

    #[test]
    fn text_that_cannot_be_read_is_unrecognised_not_unrated() {
        for text in [
            "Spicy",
            "Mature 17+ (Manga)",
            "yes please",
            "-",
            "?",
            "\u{5b9c}\u{3057}\u{304f}",
        ] {
            assert_eq!(parse(text), AgeRating::Unrecognised, "{text:?}");
        }
        assert_eq!(rank("Spicy"), None);
        assert_eq!(canonical("Spicy"), None);
    }

    #[test]
    fn what_is_stored() {
        assert_eq!(for_storage(None), (None, false));
        assert_eq!(for_storage(Some("  ")), (None, false));
        assert_eq!(for_storage(Some("Unknown")), (None, false));
        assert_eq!(for_storage(Some("R18 +")), (Some("R18+".to_owned()), false));
        assert_eq!(
            for_storage(Some(" Spicy   stuff ")),
            (Some("Spicy stuff".to_owned()), true)
        );
        // Idempotent.
        for (n, _) in AGE_SCALE {
            assert_eq!(for_storage(Some(n)), (Some((*n).to_owned()), false));
        }
    }

    #[test]
    fn sql_lists_use_canonical_lower_case_names() {
        assert!(allowed_names(1).contains(&"g".to_owned()));
        assert!(allowed_names(1).contains(&"everyone".to_owned()));
        assert!(!allowed_names(1).contains(&"teen".to_owned()));
        assert_eq!(names_of_rank(6), ["mature 17+", "m"]);
        assert_eq!(known_names().len(), AGE_SCALE.len());
        for s in known_names().into_iter().chain(unrated_spellings()) {
            assert!(
                !s.contains('\'') && !s.contains('"') && !s.contains('\\'),
                "{s}"
            );
        }
    }
}
