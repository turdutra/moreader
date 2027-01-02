//! Which chapter of the audio is which of the text (ADR 0040, level 1): the two lists in order,
//! weighed by their titles and by how many letters each second would be.

use super::title::{self, Title};

/// A piece of the text: from one entry of the contents to the next.
#[derive(Debug, Clone)]
pub(super) struct Passage {
    /// Characters of the whole book, from and to.
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub title: Title,
}

/// A piece of the audio: one chapter, or the pieces of one.
#[derive(Debug, Clone)]
pub(super) struct Part {
    pub from: f64,
    pub to: f64,
    pub label: String,
    pub title: Title,
}

/// A part of the audio and the passages (one, or the several its title names) that are read in it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pair {
    pub first: usize,
    pub last: usize,
    pub part: usize,
}

/// What leaving one out costs.
const SKIP: f64 = 0.4;
/// Letters per second a narrator can read.
const SLOWEST: f64 = 8.0;
const FASTEST: f64 = 24.0;
/// How far from the book's own pace a chapter may be; a short one (its heading and the reader's
/// own words weigh more) further.
const STEADY: f64 = 1.4;
const SHORT_STEADY: f64 = 2.0;
const SHORT_S: f64 = 180.0;

fn titles_score(text: &Title, audio: &Title) -> f64 {
    let mut score = 0.0;
    match (text.letter, audio.letter) {
        (Some(a), Some(b)) => score += if a == b { 4.0 } else { -3.0 },
        (Some(_), None) if audio.number().is_some() => score -= 3.0,
        (None, Some(_)) if text.number().is_some() => score -= 3.0,
        _ => {}
    }
    let numbered = match (text.number(), audio.number()) {
        (Some(a), Some(b)) => {
            let said = text.chapter.is_some() && audio.chapter.is_some();
            score += match (a == b, said) {
                (true, true) => 4.0,
                (true, false) => 2.5,
                (false, true) => -3.0,
                (false, false) => -1.5,
            };
            a == b
        }
        _ => false,
    };
    if let (Some(a), Some(b)) = (text.part, audio.part) {
        score += if a == b { 1.0 } else { -2.0 };
    }
    for (a, b) in [
        (text.prologue, audio.prologue),
        (text.epilogue, audio.epilogue),
    ] {
        match (a, b) {
            (true, true) => score += 3.0,
            (true, false) if audio.number().is_some() => score -= 2.0,
            (false, true) if text.number().is_some() => score -= 2.0,
            _ => {}
        }
    }
    if !text.name.is_empty() && !audio.name.is_empty() {
        let shared = audio.name.iter().filter(|w| text.name.contains(w)).count();
        let share = shared as f64 / audio.name.len().min(text.name.len()) as f64;
        if share >= 0.6 {
            score += 4.0 * share.min(1.0);
        } else if shared == 0 && !numbered {
            score -= 0.5;
        }
    }
    score
}

/// How well the length fits the book's pace.
fn length_score(letters: usize, seconds: f64, pace: f64) -> f64 {
    let rate = letters.max(1) as f64 / seconds.max(1.0);
    (2.0 - 4.0 * (rate / pace).ln().abs()).clamp(-3.0, 2.0)
}

/// The first passage of the run that `part` names and that ends at passage `last`.
fn run_start(passages: &[Passage], part: &Part, last: usize) -> Option<usize> {
    let (from, to) = (part.title.chapter?, part.title.chapter_end?);
    if passages[last].title.number() != Some(to) {
        return None;
    }
    (last.saturating_sub(30)..last)
        .rev()
        .find(|i| passages[*i].title.number() == Some(from))
}

fn weigh(passages: &[Passage], part: &Part, first: usize, last: usize, pace: f64) -> f64 {
    let letters = passages[last].to - passages[first].from;
    let title = if first == last {
        titles_score(&passages[first].title, &part.title)
    } else {
        5.0
    };
    title + length_score(letters, part.to - part.from, pace)
}

/// The best way to lay the two lists beside each other, in order.
fn align(passages: &[Passage], parts: &[Part], pace: f64) -> Vec<Pair> {
    let (n, m) = (passages.len(), parts.len());
    let width = m + 1;
    let mut best = vec![0.0f64; (n + 1) * width];
    // 0: a passage left out, 1: a part left out, k + 1: a pair of k passages.
    let mut step = vec![0u8; (n + 1) * width];
    for j in 1..=m {
        best[j] = -SKIP * j as f64;
        step[j] = 1;
    }
    for i in 1..=n {
        best[i * width] = -SKIP * i as f64;
        for j in 1..=m {
            let part = &parts[j - 1];
            let mut found = (best[(i - 1) * width + j] - SKIP, 0u8);
            let left = best[i * width + j - 1] - SKIP;
            if left > found.0 {
                found = (left, 1);
            }
            let mut consider = |first: usize| {
                let score = weigh(passages, part, first, i - 1, pace);
                let took = i - first;
                let total = best[first * width + j - 1] + score;
                if score > 0.0 && total >= found.0 {
                    found = (total, (took + 1) as u8);
                }
            };
            consider(i - 1);
            if let Some(first) = run_start(passages, part, i - 1) {
                consider(first);
            }
            best[i * width + j] = found.0;
            step[i * width + j] = found.1;
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        match step[i * width + j] {
            0 => i -= 1,
            1 => j -= 1,
            took => {
                let took = usize::from(took) - 1;
                pairs.push(Pair {
                    first: i - took,
                    last: i - 1,
                    part: j - 1,
                });
                i -= took;
                j -= 1;
            }
        }
    }
    pairs.reverse();
    pairs
}

fn rate(passages: &[Passage], parts: &[Part], p: &Pair) -> f64 {
    let letters = passages[p.last].to - passages[p.first].from;
    letters as f64 / (parts[p.part].to - parts[p.part].from).max(1.0)
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// Audio cut into equal pieces (every 30 minutes) has no chapters: its ends are no chapter ends.
fn cut_by_the_clock(parts: &[Part]) -> bool {
    if parts.len() < 5 {
        return false;
    }
    let lengths: Vec<f64> = parts[..parts.len() - 1]
        .iter()
        .map(|p| p.to - p.from)
        .collect();
    let Some(middle) = median(lengths.clone()) else {
        return false;
    };
    let same = lengths
        .iter()
        .filter(|l| (**l - middle).abs() <= middle * 0.01)
        .count();
    same * 5 >= lengths.len() * 4
}

// ---- names against numbers ----
//
// A contents with names alone ("Olhos de ressaca") against audio with numbers alone ("Capítulos
// XXXI a XXXV"), or the reverse: the titles say nothing against each other, so the n-th chapter
// of the named side is chapter n, and the lengths alone have to show where the counting starts.

/// Fewest chapters, and fewest pieces to compare, for the lengths to prove anything.
const COUNTED_CHAPTERS: usize = 12;
const COUNTED_PAIRS: usize = 6;
/// How well the lengths must agree: the correlation of letters and seconds over the pieces, and
/// the mean distance (a logarithm) of a piece's pace from the book's. On real books the right
/// counting gives 0.95 to 0.99 and 0.05 to 0.08; one chapter off gives 0.12 or more.
const CORRELATED: f64 = 0.90;
const EVEN: f64 = 0.10;
/// One chapter off must read this much less evenly, else the lengths do not tell.
const CLEARLY: f64 = 0.7;
/// How much better a run at an end must fit one chapter off for it to be cut away.
const OFF_BY_ONE: f64 = 0.22;
/// The most entries before the first chapter.
const COUNTED_EXTRA: usize = 30;

/// Which side has the names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Named {
    Text,
    Audio,
}

/// Nine in ten of them.
fn nearly_all<'a>(
    titles: impl Iterator<Item = &'a Title> + Clone,
    is: impl Fn(&Title) -> bool,
) -> bool {
    let all = titles.clone().count();
    all > 0 && titles.filter(|t| is(t)).count() * 10 >= all * 9
}

fn only_name(t: &Title) -> bool {
    t.number().is_none() && t.letter.is_none() && !t.name.is_empty()
}

fn only_number(t: &Title) -> bool {
    t.number().is_some() && t.name.is_empty()
}

pub(super) fn names_against_numbers(passages: &[Passage], parts: &[Part]) -> Option<Named> {
    let text = || passages.iter().map(|p| &p.title);
    let audio = || parts.iter().map(|p| &p.title);
    if nearly_all(text(), only_name) && nearly_all(audio(), only_number) {
        Some(Named::Text)
    } else if nearly_all(audio(), only_name) && nearly_all(text(), only_number) {
        Some(Named::Audio)
    } else {
        None
    }
}

/// A piece that has a number: `(first chapter, last chapter, index)`.
type Numbered = (usize, usize, usize);

/// The numbered side: each piece that has a number, counting from 1 without a gap, and the last
/// chapter. `None` when they do not count so.
fn counted<'a>(titles: impl Iterator<Item = &'a Title>) -> Option<(Vec<Numbered>, usize)> {
    let mut out = Vec::new();
    let mut next = 1;
    for (i, t) in titles.enumerate() {
        let Some(from) = t.number().map(|n| n as usize) else {
            continue;
        };
        let to = t.chapter_end.map_or(from, |n| n as usize);
        if from != next {
            return None;
        }
        next = to + 1;
        out.push((from, to, i));
    }
    Some((out, next - 1))
}

/// The pairs when chapter 1 is the named side's entry `offset` (which may be off the book, to see
/// how one chapter off would read). Pieces that fall outside are left out, and say where.
fn counting_from(
    named: Named,
    entries: usize,
    numbered: &[Numbered],
    offset: isize,
) -> Vec<Option<Pair>> {
    numbered
        .iter()
        .map(|(from, to, index)| {
            let first = usize::try_from(*from as isize - 1 + offset).ok()?;
            let last = first + (to - from);
            (last < entries).then_some(match named {
                Named::Text => Pair {
                    first,
                    last,
                    part: *index,
                },
                // The audio is named: one of its entries is one chapter.
                Named::Audio => Pair {
                    first: *index,
                    last: *index,
                    part: first,
                },
            })
        })
        .collect()
}

/// How far each pair reads from `pace`.
fn distances(
    passages: &[Passage],
    parts: &[Part],
    pairs: &[Option<Pair>],
    pace: f64,
) -> Vec<Option<f64>> {
    pairs
        .iter()
        .map(|p| p.map(|p| (rate(passages, parts, &p).max(0.01) / pace).ln().abs()))
        .collect()
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
    (n > 0).then_some(sum / n as f64)
}

fn correlation(values: &[(f64, f64)]) -> f64 {
    let Some((a, b)) = mean(values.iter().map(|v| v.0)).zip(mean(values.iter().map(|v| v.1)))
    else {
        return 0.0;
    };
    let (mut both, mut x, mut y) = (0.0, 0.0, 0.0);
    for v in values {
        both += (v.0 - a) * (v.1 - b);
        x += (v.0 - a) * (v.0 - a);
        y += (v.1 - b) * (v.1 - b);
    }
    if x * y > 0.0 {
        both / (x * y).sqrt()
    } else {
        0.0
    }
}

/// How the lengths agree when the counting starts at `offset`.
#[derive(Debug)]
pub(super) struct Counting {
    pub pairs: Vec<Pair>,
    pub correlation: f64,
    pub unevenness: f64,
    /// The unevenness one chapter earlier and later.
    pub beside: [f64; 2],
}

impl Counting {
    pub fn is_clear(&self) -> bool {
        self.pairs.len() >= COUNTED_PAIRS
            && self.correlation >= CORRELATED
            && self.unevenness <= EVEN
            && self.beside.iter().all(|b| self.unevenness <= CLEARLY * b)
    }
}

/// Count from `offset`. A chapter missing or doubled somewhere puts all that follows one off: a
/// run at either end that reads clearly better one off is cut away (and the coverage asked of a
/// map then decides).
pub(super) fn counting(
    passages: &[Passage],
    parts: &[Part],
    named: Named,
    offset: usize,
) -> Option<Counting> {
    let (numbered, chapters) = match named {
        Named::Text => counted(parts.iter().map(|p| &p.title))?,
        Named::Audio => counted(passages.iter().map(|p| &p.title))?,
    };
    let entries = match named {
        Named::Text => passages.len(),
        Named::Audio => parts.len(),
    };
    if chapters < COUNTED_CHAPTERS || offset + chapters > entries {
        return None;
    }
    let at = |by: isize| counting_from(named, entries, &numbered, offset as isize + by);
    let here = at(0);
    let pace = median(
        here.iter()
            .flatten()
            .map(|p| rate(passages, parts, p))
            .collect(),
    )?;
    let own = distances(passages, parts, &here, pace);
    let beside = [
        distances(passages, parts, &at(-1), pace),
        distances(passages, parts, &at(1), pace),
    ];

    let n = here.len();
    let (mut from, mut to) = (0, n);
    for other in &beside {
        // What cutting from `i` on (or up to `i`) would gain.
        let gain = |i: usize| own[i].zip(other[i]).map_or(0.0, |(a, b)| a - b);
        let (mut sum, mut best, mut cut) = (0.0, OFF_BY_ONE, None);
        for i in (0..n).rev() {
            sum += gain(i);
            if sum > best {
                (best, cut) = (sum, Some(i));
            }
        }
        to = cut.map_or(to, |i| to.min(i));
        let (mut sum, mut best, mut cut) = (0.0, OFF_BY_ONE, None);
        for i in 0..n {
            sum += gain(i);
            if sum > best {
                (best, cut) = (sum, Some(i + 1));
            }
        }
        from = cut.map_or(from, |i| from.max(i));
    }
    // More than a tenth to cut away is not one slip near an end: the counting is not to be
    // trusted at all.
    if from >= to || (to - from) * 10 < n * 9 {
        return None;
    }
    let pairs: Vec<Pair> = here[from..to].iter().flatten().copied().collect();
    let lengths: Vec<(f64, f64)> = pairs
        .iter()
        .map(|p| {
            let letters = passages[p.last].to - passages[p.first].from;
            (letters as f64, parts[p.part].to - parts[p.part].from)
        })
        .collect();
    let beside = [&beside[0], &beside[1]]
        .map(|d| mean(d[from..to].iter().flatten().copied()).unwrap_or(f64::MAX));
    Some(Counting {
        unevenness: mean(own[from..to].iter().flatten().copied())?,
        correlation: correlation(&lengths),
        pairs,
        beside,
    })
}

/// The counting that reads most evenly, when it is clear.
fn by_counting(passages: &[Passage], parts: &[Part], named: Named) -> Option<Vec<Pair>> {
    let entries = match named {
        Named::Text => passages.len(),
        Named::Audio => parts.len(),
    };
    // Front and back matter: this many more entries than chapters at the most.
    (0..entries.min(COUNTED_EXTRA))
        .filter_map(|offset| counting(passages, parts, named, offset))
        .min_by(|a, b| a.unevenness.total_cmp(&b.unevenness))
        .filter(Counting::is_clear)
        .map(|c| c.pairs)
}

/// The pairs, when they are sound, and the share of the text they cover.
pub(super) fn pairs(
    passages: &[Passage],
    parts: &[Part],
    letters: usize,
    seconds: f64,
) -> Option<(Vec<Pair>, f64)> {
    if passages.is_empty() || parts.is_empty() || letters == 0 || cut_by_the_clock(parts) {
        return None;
    }
    let found = match names_against_numbers(passages, parts) {
        Some(named) => by_counting(passages, parts, named)?,
        None => {
            let guess = (letters as f64 / seconds.max(1.0)).clamp(11.0, 18.0);
            let first = align(passages, parts, guess);
            let pace = median(first.iter().map(|p| rate(passages, parts, p)).collect())?;
            align(passages, parts, pace.clamp(SLOWEST, FASTEST))
        }
    };
    let pace = median(found.iter().map(|p| rate(passages, parts, p)).collect())?;
    if !(SLOWEST..=FASTEST).contains(&pace) {
        return None;
    }
    let all = found.len();
    let kept: Vec<Pair> = found
        .into_iter()
        .filter(|p| {
            let short = parts[p.part].to - parts[p.part].from < SHORT_S;
            let limit = if short { SHORT_STEADY } else { STEADY };
            let r = rate(passages, parts, p) / pace;
            r <= limit && r >= 1.0 / limit
        })
        .collect();
    let covered: usize = kept
        .iter()
        .map(|p| passages[p.last].to - passages[p.first].from)
        .sum();
    let heard: f64 = kept
        .iter()
        .map(|p| parts[p.part].to - parts[p.part].from)
        .sum();
    let share = covered as f64 / letters as f64;
    // At most one chapter in seven may read at a pace of its own.
    let sound =
        kept.len() >= 5 && (all - kept.len()) * 7 <= all && share >= 0.7 && heard >= 0.7 * seconds;
    sound.then_some((kept, share))
}

/// The audio chapters as parts, the pieces of one chapter joined.
pub(super) fn parts(chapters: &[(String, f64)], duration: f64) -> Vec<Part> {
    let titles: Vec<&str> = chapters.iter().map(|c| c.0.as_str()).collect();
    let read = title::read_all(&titles);
    let mut out: Vec<Part> = Vec::new();
    for (i, ((label, from), t)) in chapters.iter().zip(read).enumerate() {
        let to = chapters.get(i + 1).map_or(duration, |c| c.1);
        if to <= *from {
            continue;
        }
        if let Some(last) = out.last_mut()
            && t.piece.is_some()
            && last.title.piece.is_some()
            && t.chapter.is_some()
            && last.title.chapter == t.chapter
        {
            last.to = to;
            continue;
        }
        out.push(Part {
            from: *from,
            to,
            label: title::shown(label),
            title: t,
        });
    }
    out
}
