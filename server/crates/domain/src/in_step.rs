//! An ebook and its audiobook in step (ADR 0040): a map of **anchors**, each a moment of the audio
//! and a place in the text, and the conversion between the two. Everything between two anchors is
//! estimated in proportion.
//!
//! Level 1 makes the map from the chapters of both ([`pair`]); level 2 (a sentence per anchor)
//! uses the same map and the same conversions. The web client and the Android app convert by the
//! same rules, held to the same table (`fixtures/in-step.json`).
//!
//! No IO: the caller reads the book and the chapters.

mod align;
mod title;

#[cfg(test)]
mod tests;

use align::{Pair, Passage};

/// Most entries of a table of contents, and most chapters of an audiobook, that are paired.
pub const MAX_ENTRIES: usize = 2000;

/// An entry of the table of contents.
#[derive(Debug, Clone)]
pub struct TocEntry {
    pub title: String,
    /// Entry of the spine, from 0.
    pub file: usize,
    /// Characters of that file before it.
    pub offset: usize,
    /// 0 for the outermost entries.
    pub depth: usize,
}

/// What is known of the ebook.
#[derive(Debug, Clone, Default)]
pub struct Text {
    /// The files of the spine, in order.
    pub hrefs: Vec<String>,
    /// Characters of each.
    pub lengths: Vec<usize>,
    pub entries: Vec<TocEntry>,
    /// Where the book ends and something else begins (a licence): `(file, offset)`.
    pub end: Option<(usize, usize)>,
}

/// What is known of the audiobook.
#[derive(Debug, Clone, Default)]
pub struct Audio {
    /// `(title, start in seconds)`, in order.
    pub chapters: Vec<(String, f64)>,
    pub duration_s: f64,
}

/// A moment of the audio and the place in the text that is read then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub seconds: f64,
    /// Index into [`Map::chapters`].
    pub chapter: usize,
    /// 0 to 1 in that file.
    pub progression: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Map {
    /// In order, of time and of text.
    pub anchors: Vec<Anchor>,
    /// The `href` of every file of the spine.
    pub chapters: Vec<String>,
    /// `(seconds, title)`: the words of a place, from that moment on.
    pub titles: Vec<(f64, String)>,
}

/// A place in the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Place<'a> {
    pub href: &'a str,
    pub progression: f64,
}

/// The least a place has to be away to be worth offering: about a page.
const PAGE_S: f64 = 120.0;
/// Else: this share of the book, or a chapter, whichever is less.
const SHARE: f64 = 0.02;

/// `href` as it is compared: no fragment, no leading slash, no percent-encoding.
fn plain(href: &str) -> String {
    let href = href.split(['#', '?']).next().unwrap_or_default();
    let href = href.trim_start_matches('/');
    let bytes = href.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: &u8| char::from(*b).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(a), Some(b)) = (
                bytes.get(i + 1).and_then(hex),
                bytes.get(i + 2).and_then(hex),
            )
        {
            out.push((a * 16 + b) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Map {
    fn chapter_of(&self, href: &str) -> Option<usize> {
        let wanted = plain(href);
        if wanted.is_empty() {
            return None;
        }
        if let Some(i) = self.chapters.iter().position(|c| plain(c) == wanted) {
            return Some(i);
        }
        // A client that names it from the package's folder.
        let tail = format!("/{wanted}");
        let mut found = self
            .chapters
            .iter()
            .enumerate()
            .filter(|(_, c)| plain(c).ends_with(&tail));
        let first = found.next()?.0;
        found.next().is_none().then_some(first)
    }

    /// The moment a place of the text is read at; `None` outside what is paired.
    pub fn seconds_of(&self, href: &str, progression: f64) -> Option<f64> {
        let chapter = self.chapter_of(href)?;
        let progression = progression.clamp(0.0, 1.0);
        let behind = |a: &Anchor| (a.chapter, a.progression) <= (chapter, progression);
        let first = self.anchors.first()?;
        let last = self.anchors.last()?;
        if !behind(first) || (chapter, progression) > (last.chapter, last.progression) {
            return None;
        }
        let i = self.anchors.iter().rposition(behind)?;
        let a = self.anchors[i];
        Some(match self.anchors.get(i + 1) {
            Some(b)
                if a.chapter == chapter
                    && b.chapter == chapter
                    && b.progression > a.progression =>
            {
                let share = (progression - a.progression) / (b.progression - a.progression);
                a.seconds + (b.seconds - a.seconds) * share
            }
            _ => a.seconds,
        })
    }

    /// The place that is read at a moment of the audio; `None` outside what is paired.
    pub fn place_at(&self, seconds: f64) -> Option<Place<'_>> {
        if seconds < self.anchors.first()?.seconds || seconds > self.anchors.last()?.seconds {
            return None;
        }
        let i = self.anchors.iter().rposition(|a| a.seconds <= seconds)?;
        let a = self.anchors[i];
        let (chapter, progression) = match self.anchors.get(i + 1) {
            Some(b) if b.chapter == a.chapter => {
                let span = b.seconds - a.seconds;
                let share = if span > 0.0 {
                    (seconds - a.seconds) / span
                } else {
                    0.0
                };
                (
                    a.chapter,
                    a.progression + (b.progression - a.progression) * share,
                )
            }
            // Between two files, and no moment of either: what is read next.
            Some(b) if seconds > a.seconds => (b.chapter, b.progression),
            _ => (a.chapter, a.progression),
        };
        Some(Place {
            href: self.chapters.get(chapter)?,
            progression,
        })
    }

    /// Is the place at `there` seconds worth offering to somebody who is at `here` seconds: more
    /// than a page away, and more than 2% of the book or the chapter's length. A `here` outside
    /// the map counts as its start or its end; a `there` outside it is never offered.
    pub fn worth_offering(&self, here: f64, there: f64) -> bool {
        let (Some(first), Some(last)) = (self.anchors.first(), self.anchors.last()) else {
            return false;
        };
        if there < first.seconds || there > last.seconds {
            return false;
        }
        let here = here.clamp(first.seconds, last.seconds);
        let next = self.titles.partition_point(|t| t.0 <= here);
        let chapter = match next.checked_sub(1) {
            Some(i) => self.titles.get(next).map_or(last.seconds, |t| t.0) - self.titles[i].0,
            None => f64::MAX,
        };
        let far = (SHARE * (last.seconds - first.seconds)).min(chapter);
        (there - here).abs() > far.max(PAGE_S)
    }
}

/// The map of an ebook and its audiobook from their chapters, or nothing when it would not be
/// sound: at least 5 chapters paired, at least 70% of the text and of the time covered, and a
/// steady number of letters per second.
pub fn pair(text: &Text, audio: &Audio) -> Option<Map> {
    let files = text.lengths.len();
    if files == 0
        || files != text.hrefs.len()
        || text.entries.len() > MAX_ENTRIES
        || audio.chapters.len() > MAX_ENTRIES
        || !audio.duration_s.is_finite()
        || audio.duration_s <= 0.0
    {
        return None;
    }
    // Where every file starts, in characters of the whole book.
    let mut starts = Vec::with_capacity(files + 1);
    let mut total = 0usize;
    for length in &text.lengths {
        starts.push(total);
        total = total.checked_add(*length)?;
    }
    starts.push(total);
    let at = |file: usize, offset: usize| -> Option<usize> {
        Some(starts.get(file)? + offset.min(*text.lengths.get(file)?))
    };
    let end = text.end.and_then(|(f, o)| at(f, o)).unwrap_or(total);
    let parts = align::parts(&audio.chapters, audio.duration_s);

    // Sections within chapters would stand between a chapter and its length: the outer entries
    // alone are tried too, and the map that covers most wins.
    let deepest = text.entries.iter().map(|e| e.depth).max().unwrap_or(0);
    let mut best: Option<(Vec<Passage>, Vec<Pair>, f64)> = None;
    let mut depths = vec![deepest, 1, 0];
    depths.retain(|d| *d <= deepest);
    depths.dedup();
    for depth in depths {
        let passages = passages(text, &at, end, depth);
        if let Some((pairs, share)) = align::pairs(&passages, &parts, end, audio.duration_s)
            && best.as_ref().is_none_or(|b| share > b.2)
        {
            best = Some((passages, pairs, share));
        }
    }
    let (passages, pairs, _) = best?;
    Some(anchors(text, &starts, &passages, &parts, &pairs))
}

fn passages(
    text: &Text,
    at: &impl Fn(usize, usize) -> Option<usize>,
    end: usize,
    depth: usize,
) -> Vec<Passage> {
    let mut entries: Vec<(usize, &TocEntry)> = text
        .entries
        .iter()
        .filter(|e| e.depth <= depth)
        .filter_map(|e| Some((at(e.file, e.offset)?, e)))
        .filter(|(from, _)| *from < end)
        .collect();
    entries.sort_by_key(|e| e.0);
    // Entries for one place ("Part One", "Chapter 1") are read as one title.
    let mut merged: Vec<(usize, String)> = Vec::with_capacity(entries.len());
    for (from, entry) in entries {
        match merged.last_mut() {
            Some((last, title)) if *last == from => {
                title.push_str(" — ");
                title.push_str(&entry.title);
            }
            _ => merged.push((from, entry.title.clone())),
        }
    }
    let titles: Vec<&str> = merged.iter().map(|m| m.1.as_str()).collect();
    let read = title::read_all(&titles);
    let ends: Vec<usize> = merged.iter().skip(1).map(|m| m.0).chain([end]).collect();
    merged
        .iter()
        .zip(read)
        .zip(ends)
        .map(|(((from, label), title), to)| Passage {
            from: *from,
            to,
            label: title::shown(label),
            title,
        })
        .collect()
}

fn anchors(
    text: &Text,
    starts: &[usize],
    passages: &[Passage],
    parts: &[align::Part],
    pairs: &[Pair],
) -> Map {
    let mut map = Map {
        anchors: Vec::new(),
        chapters: text.hrefs.clone(),
        titles: Vec::new(),
    };
    let round = |value: f64, by: f64| (value * by).round() / by;
    let mut push = |seconds: f64, file: usize, offset: usize| {
        let anchor = Anchor {
            seconds: round(seconds, 10.0),
            chapter: file,
            progression: round(offset as f64 / text.lengths[file].max(1) as f64, 100_000.0),
        };
        if map.anchors.last() != Some(&anchor) {
            map.anchors.push(anchor);
        }
    };
    // The file a character is in, and the one the character before it is in.
    let file_of = |c: usize| starts.partition_point(|s| *s <= c).saturating_sub(1);
    let mut titles = Vec::new();
    for pair in pairs {
        let (from, to) = (passages[pair.first].from, passages[pair.last].to);
        if to <= from {
            continue;
        }
        let part = &parts[pair.part];
        let when =
            |c: usize| part.from + (part.to - part.from) * (c - from) as f64 / (to - from) as f64;
        let first = file_of(from);
        let last = file_of(to - 1);
        push(part.from, first, from - starts[first]);
        for file in first + 1..=last {
            if text.lengths[file] == 0 {
                continue;
            }
            let before = file_of(starts[file] - 1);
            push(when(starts[file]), before, text.lengths[before]);
            push(when(starts[file]), file, 0);
        }
        push(part.to, last, to - starts[last]);
        for passage in &passages[pair.first..=pair.last] {
            // The ebook's words, unless they are a whole sentence.
            let label = if passage.label.chars().count() > 60 || passage.label.is_empty() {
                &part.label
            } else {
                &passage.label
            };
            titles.push((round(when(passage.from), 10.0), as_said(label)));
        }
    }
    map.titles = titles;
    map
}

/// A title inside a sentence of ours: old books end theirs with a full stop.
fn as_said(title: &str) -> String {
    let title = title.trim();
    match title.strip_suffix('.') {
        Some(rest) if !rest.ends_with('.') => rest.to_owned(),
        _ => title.to_owned(),
    }
}
