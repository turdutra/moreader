//! Similar books and recommendations (ADR 0027): the pure ranking. Looking books up is the
//! callers' business.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

/// Genres and tags as numbers, which compare faster than words and take less room: a whole library
/// is compared with a book. Only traits of one `TraitNames` can be compared.
#[derive(Debug, Default)]
pub struct TraitNames(HashMap<String, u32>);

impl TraitNames {
    /// The genres and tags of a book, without regard to case.
    pub fn traits<S: AsRef<str>>(&mut self, names: impl IntoIterator<Item = S>) -> Traits {
        let mut traits = Traits::default();
        for name in names {
            let next = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
            let number = *self.0.entry(name.as_ref().to_lowercase()).or_insert(next);
            traits.insert(number);
        }
        traits
    }
}

/// The genres and tags of a book: each once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Traits(Vec<u32>); // ascending

impl Traits {
    fn insert(&mut self, number: u32) {
        if let Err(at) = self.0.binary_search(&number) {
            self.0.insert(at, number);
        }
    }

    pub fn extend(&mut self, other: &Traits) {
        for &number in &other.0 {
            self.insert(number);
        }
    }

    /// How many both have.
    fn shared(&self, other: &Traits) -> usize {
        let (mut a, mut b) = (self.0.as_slice(), other.0.as_slice());
        let mut shared = 0;
        while let (Some(x), Some(y)) = (a.first(), b.first()) {
            shared += usize::from(x == y);
            if x <= y {
                a = &a[1..];
            }
            if y <= x {
                b = &b[1..];
            }
        }
        shared
    }
}

/// What two books of the library are compared by.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shelved {
    pub id: i64,
    pub series: Option<i64>,
    pub index: Option<f64>,
    pub authors: Vec<i64>,
    pub traits: Traits,
}

/// How many genres or tags two books must share: a single common one says too little.
const MIN_SHARED: usize = 2;

/// The books of `catalog` that are like `of`, best first: its series (the volumes after it, then
/// those before), its authors, then books sharing at least two genres or tags.
pub fn neighbours(of: &Shelved, catalog: &[Shelved], limit: usize) -> Vec<i64> {
    let mut found: Vec<(u8, f64, usize, i64)> = Vec::new();
    for other in catalog {
        if other.id == of.id {
            continue;
        }
        let shared = of.traits.shared(&other.traits);
        if of.series.is_some() && other.series == of.series {
            let index = other.index.unwrap_or(f64::MAX);
            let later = of.index.is_none_or(|at| index > at);
            // Before: the nearest first.
            let (tier, order) = if later { (0, index) } else { (1, -index) };
            found.push((tier, order, shared, other.id));
        } else if other.authors.iter().any(|a| of.authors.contains(a)) {
            found.push((2, 0.0, shared, other.id));
        } else if shared >= MIN_SHARED {
            found.push((3, 0.0, shared, other.id));
        }
    }
    found.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(b.2.cmp(&a.2))
            .then(a.3.cmp(&b.3))
    });
    found.into_iter().take(limit).map(|f| f.3).collect()
}

/// Where a reader is in a series: the position of the last volume they read (or liked).
pub type ReadUpTo = HashMap<String, f64>;

/// Is the volume at `index` of the series `key` the next one for this reader? `first_unread` is
/// the lowest position after what they read that is known to exist; without one, a series not
/// started begins at 1 and a started one goes on with the next number.
pub fn is_next_volume(
    read: &ReadUpTo,
    key: &str,
    index: Option<f64>,
    first_unread: Option<f64>,
) -> bool {
    let at = read.get(key).copied();
    match (index, first_unread) {
        // A volume without a number: only of a series they have not started.
        (None, _) => at.is_none(),
        // A series not started begins at its first volume, whatever the library has.
        (Some(i), Some(first)) => (i - first).abs() < 1e-9 && (at.is_some() || i <= 1.0),
        (Some(i), None) => match at {
            Some(at) => i > at && i <= at.floor() + 1.0,
            None => i <= 1.0,
        },
    }
}

/// A liked book and what is like it, closest first.
#[derive(Debug, Clone)]
pub struct Seed<K> {
    pub work_id: i64,
    /// 8, 9 or 10 half stars.
    pub rating: i64,
    /// How much its list is trusted (1: Hardcover's; less: the library's own guess).
    pub trust: f64,
    pub list: Vec<K>,
}

/// A recommendation with the liked books behind it, strongest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick<K> {
    pub key: K,
    pub because: Vec<i64>,
}

/// What [`recommend`] may take.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub total: usize,
    pub library: usize,
}

/// Each further suggestion from the same liked book counts this much less, so that one book does
/// not fill the row when there are several.
const SAME_SEED: f64 = 0.6;
const MAX_BECAUSE: usize = 2;

/// Combine the lists of the liked books: 5 stars weigh more than 4, a high place more than a low
/// one, and a book found in several lists rises. At most one volume per series.
pub fn recommend<K: Clone + Eq + Hash + Ord>(
    seeds: &[Seed<K>],
    limits: Limits,
    is_library: impl Fn(&K) -> bool,
    series: impl Fn(&K) -> Option<String>,
) -> Vec<Pick<K>> {
    let mut scores: HashMap<K, Vec<(f64, i64)>> = HashMap::new();
    for seed in seeds {
        let weight = seed.trust
            * match seed.rating {
                10.. => 1.5,
                9 => 1.25,
                _ => 1.0,
            };
        let mut seen = HashSet::new();
        for (place, key) in seed.list.iter().enumerate() {
            if seen.insert(key) {
                let score = weight / (1.0 + place as f64 / 10.0);
                scores
                    .entry(key.clone())
                    .or_default()
                    .push((score, seed.work_id));
            }
        }
    }
    let mut pool: Vec<(f64, K, Vec<i64>)> = scores
        .into_iter()
        .map(|(key, mut from)| {
            from.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            let total = from.iter().map(|f| f.0).sum();
            (total, key, from.into_iter().map(|f| f.1).collect())
        })
        .collect();
    pool.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));

    let mut picks: Vec<Pick<K>> = Vec::new();
    let mut used_seeds: HashMap<i64, i32> = HashMap::new();
    let mut used_series: HashSet<String> = HashSet::new();
    let mut library = 0;
    while picks.len() < limits.total {
        let mut best: Option<(f64, usize)> = None;
        for (i, (score, _, from)) in pool.iter().enumerate() {
            // `pool` is sorted: nothing further down can beat this once penalised.
            if best.is_some_and(|(b, _)| *score <= b) {
                break;
            }
            let used = from.first().and_then(|s| used_seeds.get(s)).copied();
            let value = score * SAME_SEED.powi(used.unwrap_or(0));
            if best.is_none_or(|(b, _)| value > b) {
                best = Some((value, i));
            }
        }
        let Some((_, i)) = best else { break };
        let (_, key, from) = pool.remove(i);
        let in_library = is_library(&key);
        if in_library && library >= limits.library {
            continue;
        }
        if let Some(name) = series(&key)
            && !used_series.insert(name)
        {
            continue;
        }
        library += usize::from(in_library);
        if let Some(seed) = from.first() {
            *used_seeds.entry(*seed).or_default() += 1;
        }
        picks.push(Pick {
            key,
            because: from.into_iter().take(MAX_BECAUSE).collect(),
        });
    }
    picks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traits_are_a_set_without_regard_to_case() {
        let mut names = TraitNames::default();
        let mut a = names.traits(["War", "Ficção", "war", "gods"]);
        let b = names.traits(["FICÇÃO", "zen", "Gods"]);
        assert_eq!((a.0.len(), a.shared(&b), b.shared(&a)), (3, 2, 2));
        assert_eq!(a.shared(&Traits::default()), 0);
        a.extend(&b);
        assert_eq!((a.0.len(), a.shared(&b)), (4, 3));
    }

    #[test]
    fn the_series_comes_first_then_the_author_then_two_shared_traits() {
        let mut names = TraitNames::default();
        let mut book = |id, series: Option<(i64, f64)>, authors: &[i64], traits: &[&str]| Shelved {
            id,
            series: series.map(|s| s.0),
            index: series.map(|s| s.1),
            authors: authors.to_vec(),
            traits: names.traits(traits),
        };
        let of = book(1, Some((7, 2.0)), &[1], &["fantasy", "war", "gods"]);
        let catalog = [
            of.clone(),
            book(2, None, &[2], &["fantasy"]),
            book(3, None, &[2], &["fantasy", "war"]),
            book(4, None, &[2], &["fantasy", "war", "gods"]),
            book(5, None, &[1], &[]),
            book(6, Some((7, 1.0)), &[1], &[]),
            book(7, Some((7, 4.0)), &[1], &[]),
            book(8, Some((7, 3.0)), &[1], &[]),
        ];
        assert_eq!(neighbours(&of, &catalog, 20), [8, 7, 6, 5, 4, 3]);
        assert_eq!(neighbours(&of, &catalog, 2), [8, 7]);
    }

    #[test]
    fn only_the_next_volume_of_a_series() {
        let mut read = ReadUpTo::new();
        assert!(is_next_volume(&read, "s", Some(1.0), None));
        assert!(!is_next_volume(&read, "s", Some(2.0), None));
        assert!(!is_next_volume(&read, "s", Some(5.0), Some(5.0)));
        assert!(is_next_volume(&read, "s", Some(1.0), Some(1.0)));
        read.insert("s".into(), 2.0);
        assert!(is_next_volume(&read, "s", Some(3.0), None));
        assert!(is_next_volume(&read, "s", Some(2.5), None));
        assert!(!is_next_volume(&read, "s", Some(4.0), None));
        assert!(!is_next_volume(&read, "s", Some(1.0), None));
        assert!(!is_next_volume(&read, "s", None, None));
        assert!(is_next_volume(&read, "s", Some(5.0), Some(5.0)));
    }

    fn seed(work_id: i64, rating: i64, list: &[u32]) -> Seed<u32> {
        Seed {
            work_id,
            rating,
            trust: 1.0,
            list: list.to_vec(),
        }
    }

    fn run(seeds: &[Seed<u32>], limits: Limits) -> Vec<u32> {
        recommend(seeds, limits, |k| *k < 100, |_| None)
            .into_iter()
            .map(|p| p.key)
            .collect()
    }

    const ALL: Limits = Limits {
        total: 20,
        library: 10,
    };

    #[test]
    fn stars_places_and_repeats_count() {
        assert_eq!(
            run(&[seed(1, 8, &[201]), seed(2, 10, &[202])], ALL),
            [202, 201]
        );
        assert_eq!(run(&[seed(1, 8, &[201, 202])], ALL), [201, 202]);
        // In two lists, lower in each, but first overall.
        let both = recommend(
            &[seed(1, 8, &[201, 203]), seed(2, 8, &[202, 203])],
            ALL,
            |_| false,
            |_| None,
        );
        assert_eq!(both[0].key, 203);
        assert_eq!(both[0].because, [1, 2]);
    }

    #[test]
    fn one_liked_book_does_not_fill_the_row() {
        let first: Vec<u32> = (200..230).collect();
        let got = run(&[seed(1, 10, &first), seed(2, 8, &[300, 301])], ALL);
        assert_eq!(got.len(), 20);
        assert!(got[..5].contains(&300), "{got:?}");
        assert!(got.contains(&301), "{got:?}");
    }

    #[test]
    fn limits_and_one_per_series() {
        let list: Vec<u32> = (1..=15).chain(200..215).collect();
        let got = run(&[seed(1, 10, &list)], ALL);
        assert_eq!(got.len(), 20);
        assert_eq!(got.iter().filter(|k| **k < 100).count(), 10);
        let got = recommend(
            &[seed(1, 10, &[1, 2, 3])],
            ALL,
            |_| true,
            |k| (*k < 3).then(|| "saga".to_owned()),
        );
        assert_eq!(got.iter().map(|p| p.key).collect::<Vec<_>>(), [1, 3]);
    }
}
