//! What is missing of a series (ADR 0039): pure rules, no IO.
//!
//! The caller passes **only the works the viewer may see**. A volume they may not see therefore
//! looks like one that is not there, and nothing else about it can be told from the result.
//! Only gaps that are certain are listed: nothing when a work has no number, or when chapters and
//! volumes are mixed.

use std::collections::BTreeSet;

/// A list of gaps over more numbers than this says the numbers are not what they look like
/// (a year, a legacy issue number).
const MAX_SPAN: i64 = 2000;

/// What one work of the series says about its number.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Piece {
    pub volume: Option<f64>,
    pub volume_end: Option<f64>,
    pub chapter: Option<f64>,
    pub chapter_end: Option<f64>,
    /// The position in the series, used for books.
    pub index: Option<f64>,
    /// The work is a comic.
    pub comic: bool,
    /// How many numbers the series has, as the file says (`ComicInfo` `Count`).
    pub count: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ongoing,
    Finished,
    Hiatus,
    Cancelled,
}

impl Status {
    /// AniList's `status`.
    pub fn from_anilist(text: &str) -> Option<Self> {
        match text {
            "RELEASING" => Some(Self::Ongoing),
            "FINISHED" => Some(Self::Finished),
            "HIATUS" => Some(Self::Hiatus),
            "CANCELLED" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

/// What a provider says about the series as a whole.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Totals {
    pub status: Option<Status>,
    pub volumes: Option<i64>,
    pub chapters: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Volume,
    Chapter,
    Book,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completeness {
    pub status: Option<Status>,
    pub total_volumes: Option<i64>,
    pub total_chapters: Option<i64>,
    /// Numbers (`5`) and ranges (`7–9`) that are not there.
    pub missing: Vec<String>,
    /// What the numbers count. `None` when that is not certain.
    pub unit: Option<Unit>,
    /// How many different whole numbers there are, up to the total. `None` when not certain.
    pub have: Option<i64>,
}

/// The whole numbers a work stands for: `1..=3` for `v01-03`. `.5` is an extra between two
/// numbers and stands for none; other fractions are parts of their whole number.
fn covered(first: f64, end: Option<f64>, into: &mut BTreeSet<i64>) {
    if !first.is_finite() || !(0.0..1e6).contains(&first) {
        return;
    }
    let last = end.filter(|e| e.is_finite() && *e > first && *e - first <= 500.0);
    match last {
        Some(last) => {
            let mut n = first.ceil() as i64;
            while n as f64 <= last {
                into.insert(n);
                n += 1;
            }
        }
        None if (first.fract() - 0.5).abs() < 1e-9 => {}
        None => {
            into.insert(first.floor() as i64);
        }
    }
}

fn ranges(missing: &[i64]) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < missing.len() {
        let start = missing[at];
        let mut end = start;
        while missing.get(at + 1) == Some(&(end + 1)) {
            at += 1;
            end += 1;
        }
        out.push(if end == start {
            start.to_string()
        } else {
            format!("{start}–{end}")
        });
        at += 1;
    }
    out
}

/// What the numbers of these pieces count, and the numbers. `None` when a piece has no number or
/// they count different things.
fn numbers(pieces: &[Piece]) -> Option<(Unit, BTreeSet<i64>)> {
    let comics = pieces.iter().filter(|p| p.comic).count();
    let unit = if comics == 0 {
        Unit::Book
    } else if comics < pieces.len() {
        return None;
    } else if pieces.iter().all(|p| p.chapter.is_some()) {
        Unit::Chapter
    } else if pieces
        .iter()
        .all(|p| p.volume.is_some() && p.chapter.is_none())
    {
        Unit::Volume
    } else {
        return None;
    };
    let mut out = BTreeSet::new();
    for p in pieces {
        match unit {
            Unit::Book => covered(p.index?, None, &mut out),
            Unit::Volume => covered(p.volume?, p.volume_end, &mut out),
            Unit::Chapter => covered(p.chapter?, p.chapter_end, &mut out),
        }
    }
    Some((unit, out))
}

/// `None` when there is nothing certain to say. `edition`: the series is an omnibus or another
/// edition whose numbers are not those the totals count.
pub fn completeness(pieces: &[Piece], totals: Totals, edition: bool) -> Option<Completeness> {
    if pieces.is_empty() {
        return None;
    }
    let found = numbers(pieces);
    let unit = found.as_ref().map(|(unit, _)| *unit);
    let all_comics = pieces.iter().all(|p| p.comic);
    let counted = pieces.iter().filter_map(|p| p.count).max();
    let positive = |n: Option<i64>| n.filter(|n| (1..=MAX_SPAN).contains(n));
    let (mut volumes, mut chapters) = (None, None);
    if all_comics && !edition {
        volumes = positive(totals.volumes);
        chapters = positive(totals.chapters);
        // The file's count is of whatever the files are.
        match unit {
            Some(Unit::Volume) => volumes = volumes.or(positive(counted)),
            Some(Unit::Chapter) => chapters = chapters.or(positive(counted)),
            _ => {}
        }
    }
    let mut missing = Vec::new();
    let mut have = None;
    if let Some((unit, owned)) = &found
        && let (Some(&first), Some(&last)) = (owned.first(), owned.last())
    {
        let total = match unit {
            Unit::Volume => &mut volumes,
            Unit::Chapter => &mut chapters,
            Unit::Book => &mut None,
        };
        // More than there is in all: another numbering, so the total says nothing about it.
        if total.is_some_and(|t| last > t) {
            *total = None;
        }
        let (from, to) = match *total {
            // All of a finished series is known to exist.
            Some(t) if totals.status == Some(Status::Finished) => (first.min(1), t),
            _ => (first, last),
        };
        if to - from <= MAX_SPAN {
            let gaps: Vec<i64> = (from..=to).filter(|n| !owned.contains(n)).collect();
            missing = ranges(&gaps);
            have = Some(owned.iter().filter(|&&n| n >= 1).count() as i64);
        }
    }
    let status = totals.status.filter(|_| all_comics);
    let says = status.is_some() || volumes.is_some() || chapters.is_some() || !missing.is_empty();
    says.then_some(Completeness {
        status,
        total_volumes: volumes,
        total_chapters: chapters,
        missing,
        unit,
        have,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(v: f64) -> Piece {
        Piece {
            volume: Some(v),
            index: Some(v),
            comic: true,
            ..Piece::default()
        }
    }

    fn volumes(list: &[f64]) -> Vec<Piece> {
        list.iter().map(|&v| volume(v)).collect()
    }

    fn chapter(c: f64) -> Piece {
        Piece {
            chapter: Some(c),
            index: Some(c),
            comic: true,
            ..Piece::default()
        }
    }

    fn book(i: f64) -> Piece {
        Piece {
            index: Some(i),
            ..Piece::default()
        }
    }

    const FINISHED_14: Totals = Totals {
        status: Some(Status::Finished),
        volumes: Some(14),
        chapters: None,
    };

    fn of(pieces: &[Piece], totals: Totals) -> Option<(Vec<String>, Option<i64>)> {
        completeness(pieces, totals, false).map(|c| (c.missing, c.have))
    }

    fn gaps(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    /// What, the works, the totals, and the gaps and how many there are.
    type Case = (
        &'static str,
        Vec<Piece>,
        Totals,
        Option<(Vec<String>, Option<i64>)>,
    );

    #[test]
    fn the_table_of_cases() {
        let none = Totals::default();
        let range = |from, to| Piece {
            volume_end: Some(to),
            ..volume(from)
        };
        let cases: Vec<Case> = vec![
            (
                "gaps inside, and up to the total of a finished series",
                volumes(&[1.0, 2.0, 3.0, 4.0, 6.0, 10.0, 11.0, 12.0]),
                FINISHED_14,
                Some((gaps(&["5", "7–9", "13–14"]), Some(8))),
            ),
            (
                "the start of a finished series too",
                volumes(&[3.0]),
                FINISHED_14,
                Some((gaps(&["1–2", "4–14"]), Some(1))),
            ),
            (
                "all of it",
                vec![range(1.0, 14.0)],
                FINISHED_14,
                Some((gaps(&[]), Some(14))),
            ),
            (
                "an unfinished series: only between the first and the last",
                volumes(&[3.0, 5.0]),
                none,
                Some((gaps(&["4"]), Some(2))),
            ),
            (
                "ranges cover their numbers",
                vec![range(1.0, 3.0), volume(5.0)],
                none,
                Some((gaps(&["4"]), Some(4))),
            ),
            (
                "a half is an extra and fills nothing",
                volumes(&[6.0, 7.5, 8.0]),
                none,
                Some((gaps(&["7"]), Some(2))),
            ),
            (
                "other fractions are parts of the number",
                vec![chapter(1.0), chapter(2.1), chapter(2.2), chapter(3.0)],
                none,
                None,
            ),
            (
                "a special without a number: nothing is certain",
                vec![
                    volume(1.0),
                    volume(3.0),
                    Piece {
                        comic: true,
                        ..Piece::default()
                    },
                ],
                none,
                None,
            ),
            (
                "volumes and chapters mixed",
                vec![volume(1.0), volume(2.0), chapter(30.0)],
                none,
                None,
            ),
            (
                "chapters that name their volume are chapters",
                vec![
                    Piece {
                        volume: Some(1.0),
                        ..chapter(1.0)
                    },
                    chapter(3.0),
                ],
                none,
                Some((gaps(&["2"]), Some(2))),
            ),
            ("one book", vec![book(1.0)], none, None),
            (
                "books go by series_index, whole numbers",
                vec![book(1.0), book(2.5), book(4.0)],
                none,
                Some((gaps(&["2–3"]), Some(2))),
            ),
            ("books know no totals", vec![book(1.0)], FINISHED_14, None),
            (
                "a book without a position",
                vec![book(1.0), book(3.0), Piece::default()],
                none,
                None,
            ),
            (
                "comics and books in one series",
                vec![volume(1.0), book(3.0)],
                none,
                None,
            ),
            (
                "a year as a number",
                vec![book(1.0), book(2019.0)],
                none,
                None,
            ),
        ];
        for (what, pieces, totals, expected) in cases {
            let found = of(&pieces, totals);
            // `None` of a series with numbers too far apart still has no gaps to show.
            let found = found.filter(|(m, _)| !m.is_empty() || totals != none);
            assert_eq!(found, expected, "{what}");
        }
    }

    #[test]
    fn totals_status_and_the_unit() {
        let c = completeness(&volumes(&[1.0]), FINISHED_14, false).unwrap();
        assert_eq!(
            (c.status, c.total_volumes, c.total_chapters, c.unit),
            (Some(Status::Finished), Some(14), None, Some(Unit::Volume))
        );
        // An unnumbered work: the total and the status are still said.
        let mut pieces = volumes(&[1.0]);
        pieces.push(Piece {
            comic: true,
            ..Piece::default()
        });
        let c = completeness(&pieces, FINISHED_14, false).unwrap();
        assert_eq!((c.total_volumes, c.have, c.unit), (Some(14), None, None));
        assert!(c.missing.is_empty());
        // Another edition numbers differently.
        let c = completeness(&volumes(&[1.0, 2.0]), FINISHED_14, true).unwrap();
        assert_eq!((c.total_volumes, c.missing.len()), (None, 0));
        // More than the total there is: the total is not about these numbers.
        let c = completeness(&volumes(&[15.0, 17.0]), FINISHED_14, false).unwrap();
        assert_eq!((c.total_volumes, c.missing), (None, gaps(&["16"])));
    }

    #[test]
    fn the_count_of_the_files_stands_in_for_a_total() {
        let counted = |v| Piece {
            count: Some(5),
            ..volume(v)
        };
        let c = completeness(&[counted(1.0), volume(3.0)], Totals::default(), false).unwrap();
        // Not known to be finished: nothing after the last one.
        assert_eq!(
            (c.total_volumes, c.missing, c.have),
            (Some(5), gaps(&["2"]), Some(2))
        );
    }

    #[test]
    fn a_volume_the_viewer_does_not_get_is_only_missing() {
        // The caller leaves it out: the result is that of a library without it.
        let all = volumes(&[1.0, 2.0, 3.0]);
        let seen: Vec<Piece> = all
            .iter()
            .copied()
            .filter(|p| p.volume != Some(2.0))
            .collect();
        assert_eq!(of(&seen, Totals::default()), Some((gaps(&["2"]), Some(2))));
    }
}
