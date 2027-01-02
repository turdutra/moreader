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
    let guess = (letters as f64 / seconds.max(1.0)).clamp(11.0, 18.0);
    let first = align(passages, parts, guess);
    let pace = median(first.iter().map(|p| rate(passages, parts, p)).collect())?;
    let found = align(passages, parts, pace.clamp(SLOWEST, FASTEST));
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
