//! Lays the text of a book over its audiobook, sentence by sentence (ADR 0040, level 2).
//!
//! 1. A small speech model says for every 20 ms of the audio which letter it probably hears
//!    ([`model`]). The audio is decoded and answered window by window ([`audio`]).
//! 2. Stretches of letters that the model heard and that occur once in the book say roughly which
//!    audio is which text ([`anchor`]), whatever intro, credits or unread chapters there are.
//! 3. Between two anchors the known text is laid over the answer letter by letter ([`ctc`]).
//!
//! No network, no `unsafe`; the model's answers kept for the alignment are about 5 MB for an hour
//! of audio, beside a fixed part for the model and its windows.

pub mod anchor;
pub mod audio;
pub mod ctc;
pub mod mel;
pub mod model;
pub mod numbers;
pub mod resample;
pub mod text;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;

use crate::ctc::{Emissions, STAR, Said};
pub use crate::model::QuartzNet;
use crate::model::{Acoustic, CONTEXT, CORE, FRAME};
use crate::resample::RATE;
pub use crate::text::{Chapter, Language, Sentence};

/// Why there is no alignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fail(pub String);

impl Fail {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Fail {}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Windows answered at once.
    pub threads: usize,
    /// The process stops rather than grow beyond this.
    pub memory_mb: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            threads: 4,
            memory_mb: 1500,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    /// So many seconds of audio have been answered.
    Heard(f64),
    /// The anchors have been found: so many of them.
    Anchored(usize),
    /// So many of the sentences have been laid over the audio.
    Aligned(usize, usize),
}

#[derive(Debug, Clone, Serialize)]
pub struct Timed {
    pub href: String,
    pub progression: f64,
    /// Seconds from the start of the first file.
    pub start: Option<f64>,
    pub end: Option<f64>,
    /// 0 to 1: how well the letters of the sentence are heard there.
    pub confidence: f32,
    pub matched: bool,
    pub text: String,
    /// The letters that were looked for.
    pub spoken: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Alignment {
    pub seconds: f64,
    /// The seconds of each file, as decoded; empty when the audio did not come from files.
    pub files: Vec<f64>,
    pub sentences: Vec<Timed>,
}

/// Most audio of one book.
const MAX_SECONDS: usize = 200 * 3600;
/// A sentence with a lower confidence is not matched.
const MIN_CONFIDENCE: f32 = 0.4;
/// A segment between two cuts has about this many letters.
const SEGMENT_LETTERS: usize = 400;
/// No narrator says more letters than this in a frame (25 a second).
const MOST_LETTERS_PER_FRAME: f64 = 0.5;
/// The largest table of one forced alignment (one byte a cell).
const MAX_CELLS: usize = 80_000_000;
/// QuartzNet writes a letter this much after it is heard; the end is measured after the last
/// letter's frame. Both from the trial of ADR 0040, against another model's alignment.
const START_OFFSET: f64 = -0.22;
const END_OFFSET: f64 = -0.12;

/// As many windows at once as the memory has room for, beside the model, the book and what was heard.
fn threads(options: &Options, each: usize) -> usize {
    let room = (options.memory_mb << 20).saturating_sub(300 << 20);
    match each {
        0 => options.threads,
        each => options.threads.min(room / each),
    }
    .clamp(1, 64)
}

/// The memory of this process, in MB; `None` where there is no `/proc`.
fn resident_mb() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    line.trim()
        .split(' ')
        .next()?
        .parse::<usize>()
        .ok()
        .map(|kb| kb / 1024)
}

/// One window of the audio and which frames of its answer count.
struct Window {
    samples: Vec<f32>,
    skip: usize,
    keep: usize,
}

/// What a window was answered, and which of them it is.
type Answer = (usize, Result<Vec<f32>, Fail>);

/// Cuts the stream of samples into windows and hands them to the threads that run the model, so that
/// these go on while the audio is decoded.
struct Listener {
    memory_mb: usize,
    buffer: Vec<f32>,
    /// The sample `buffer[0]` is.
    start: usize,
    /// The window that is next.
    next: usize,
    /// Holds a few windows: whoever cuts faster than the model answers waits.
    windows: SyncSender<(usize, Window)>,
    answers: Receiver<Answer>,
    /// Answers that came before those of an earlier window.
    early: BTreeMap<usize, Vec<f32>>,
    /// The window whose answer comes next in `emissions`.
    answered: usize,
    emissions: Emissions,
    samples: usize,
}

/// One of the threads that run the model: until there are no more windows.
fn answer<M: Acoustic + ?Sized>(
    model: &M,
    windows: &Mutex<Receiver<(usize, Window)>>,
    answers: &Sender<Answer>,
) {
    loop {
        // The lock is held while it waits: the others wait behind it.
        let next = windows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv();
        let Ok((number, window)) = next else { return };
        let kept = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut answer = model.logprobs(&window.samples)?;
            let classes = model.letters().len();
            let end = (window.skip + window.keep) * classes;
            if answer.len() < end {
                return Err(Fail::new("the model answered too little"));
            }
            answer.truncate(end);
            answer.drain(..window.skip * classes);
            Ok(answer)
        }))
        .unwrap_or_else(|_| Err(Fail::new("the model gave up")));
        if answers.send((number, kept)).is_err() {
            return;
        }
    }
}

impl Listener {
    fn push(&mut self, samples: &[f32], progress: &mut dyn FnMut(Progress)) -> Result<(), Fail> {
        self.samples += samples.len();
        if self.samples > MAX_SECONDS * RATE as usize {
            return Err(Fail::new("the audio is too long"));
        }
        self.buffer.extend_from_slice(samples);
        while self.start + self.buffer.len() >= (self.next + 1) * CORE + CONTEXT {
            self.cut(CORE)?;
            while let Ok(answer) = self.answers.try_recv() {
                self.take(answer, progress)?;
            }
        }
        Ok(())
    }

    /// The window `next`, of which `core` samples are left.
    fn cut(&mut self, core: usize) -> Result<(), Fail> {
        let from = (self.next * CORE).saturating_sub(CONTEXT);
        let to = (self.next * CORE + core + CONTEXT).min(self.start + self.buffer.len());
        let window = Window {
            samples: self.buffer[from - self.start..to - self.start].to_vec(),
            skip: (self.next * CORE - from) / FRAME,
            keep: core / FRAME,
        };
        self.windows
            .send((self.next, window))
            .map_err(|_| Fail::new("the model gave up"))?;
        self.next += 1;
        let needed = (self.next * CORE).saturating_sub(CONTEXT);
        let gone = needed.saturating_sub(self.start).min(self.buffer.len());
        self.buffer.drain(..gone);
        self.start += gone;
        Ok(())
    }

    /// Puts an answer behind those of the windows before it, as soon as they are all there.
    fn take(
        &mut self,
        (number, answer): Answer,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), Fail> {
        self.early.insert(number, answer?);
        while let Some(answer) = self.early.remove(&self.answered) {
            self.emissions.push(&answer);
            self.answered += 1;
        }
        if resident_mb().is_some_and(|mb| mb > self.memory_mb) {
            return Err(Fail::new(format!(
                "more memory than the {} MB allowed",
                self.memory_mb
            )));
        }
        progress(Progress::Heard(
            (self.emissions.frames() * FRAME) as f64 / f64::from(RATE),
        ));
        Ok(())
    }

    fn finish(mut self, progress: &mut dyn FnMut(Progress)) -> Result<(Emissions, usize), Fail> {
        let end = self.start + self.buffer.len();
        while self.next * CORE + FRAME <= end {
            let core = (end - self.next * CORE).min(CORE);
            self.cut(core)?;
        }
        while self.answered < self.next {
            let answer = self
                .answers
                .recv()
                .map_err(|_| Fail::new("the model gave up"))?;
            self.take(answer, progress)?;
        }
        Ok((self.emissions, self.samples))
    }
}

/// What the model hears in the audio that `feed` hands over, and how many samples that were.
fn listen<M: Acoustic + ?Sized>(
    model: &M,
    options: Options,
    feed: impl FnOnce(&mut dyn FnMut(&[f32]) -> Result<(), Fail>) -> Result<(), Fail>,
    progress: &mut dyn FnMut(Progress),
) -> Result<(Emissions, usize), Fail> {
    let (windows, waiting) = sync_channel(1);
    let (answered, answers) = channel();
    // Dropped with the last of the threads, so that nobody waits for a thread that is gone.
    let waiting = Arc::new(Mutex::new(waiting));
    std::thread::scope(|scope| {
        for _ in 0..threads(&options, model.bytes_per_thread()) {
            let (waiting, answered) = (waiting.clone(), answered.clone());
            scope.spawn(move || answer(model, &waiting, &answered));
        }
        drop((waiting, answered));
        // Dropped at the end of this block, also after a failure: the threads then end.
        let mut listener = Listener {
            memory_mb: options.memory_mb,
            buffer: Vec::new(),
            start: 0,
            next: 0,
            windows,
            answers,
            early: BTreeMap::new(),
            answered: 0,
            emissions: Emissions::new(model.letters().len()),
            samples: 0,
        };
        feed(&mut |samples| listener.push(samples, progress))?;
        listener.finish(progress)
    })
}

/// The letters of the whole book without spaces, and where words and sentences begin.
struct Book {
    letters: Vec<u8>,
    /// The sentence of each letter.
    sentence: Vec<u32>,
    new_word: Vec<bool>,
}

fn book(sentences: &[Sentence], space: Option<u8>) -> Book {
    let mut out = Book {
        letters: Vec::new(),
        sentence: Vec::new(),
        new_word: Vec::new(),
    };
    for (i, s) in sentences.iter().enumerate() {
        let mut start = true;
        for &class in &s.spoken {
            if Some(class) == space {
                start = true;
                continue;
            }
            out.letters.push(class);
            out.sentence.push(i as u32);
            out.new_word.push(start);
            start = false;
        }
    }
    out
}

/// A piece of the alignment: these frames say these letters.
#[derive(Debug, PartialEq)]
struct Segment {
    frames: (usize, usize),
    /// The audio after the last anchor.
    open_end: bool,
    letters: Vec<(usize, usize)>,
}

/// The pieces between the anchors that can be trusted to cut at. `cuts` are (frame, letter).
fn segments(cuts: &[(usize, usize)], frames: usize, letters: usize) -> Vec<Segment> {
    let Some(&first) = cuts.first() else {
        return Vec::new();
    };
    let room = |f: usize| (f as f64 * MOST_LETTERS_PER_FRAME) as usize;
    let mut out = Vec::new();
    // Before the first cut: as much of the text before it as the audio could hold.
    if first.0 > 0 && first.1 > 0 {
        out.push(Segment {
            frames: (0, first.0),
            open_end: false,
            letters: vec![(first.1.saturating_sub(room(first.0)), first.1)],
        });
    }
    let last = cuts.len() - 1;
    let ends = cuts.iter().copied().skip(1).chain([(frames, letters)]);
    for (i, (&(f, l), (to_f, mut to_l))) in cuts.iter().zip(ends).enumerate() {
        let (f_count, l_count) = (to_f - f, to_l - l);
        let letters = if i == last {
            to_l = l + l_count.min(room(f_count));
            vec![(l, to_l)]
        } else if l_count > room(f_count) {
            // Text that is not read, a chapter perhaps: only its two ends can be here.
            let each = room(f_count) / 2;
            vec![(l, l + each), (to_l - each, to_l)]
        } else {
            vec![(l, to_l)]
        };
        out.push(Segment {
            frames: (f, to_f),
            open_end: i == last,
            letters,
        });
    }
    out.retain(|s| s.frames.1 > s.frames.0 && s.letters.iter().any(|r| r.1 > r.0));
    out
}

/// The labels of a segment, for each the letter of the book it is, and which of them is the gap
/// (see [`ctc::align`]): where the audio begins or ends, or where it leaves text out.
fn labels(
    book: &Book,
    segment: &Segment,
    space: Option<u8>,
) -> (Vec<u16>, Vec<Option<usize>>, Option<usize>) {
    let (mut labels, mut which) = (Vec::new(), Vec::new());
    let mut put = |label: u16, letter: Option<usize>| {
        labels.push(label);
        which.push(letter);
        labels.len() - 1
    };
    let mut gap = None;
    // Before the first anchor there may be an introduction.
    if segment.frames.0 == 0 {
        gap = Some(put(STAR, None));
    }
    for (r, &(from, to)) in segment.letters.iter().enumerate() {
        if r > 0 {
            gap = Some(put(STAR, None));
        }
        for i in from..to {
            if i > from && book.new_word[i] {
                if let Some(space) = space {
                    put(space.into(), None);
                }
                if book.sentence[i] != book.sentence[i - 1] {
                    put(STAR, None);
                }
            }
            put(book.letters[i].into(), Some(i));
        }
    }
    if segment.open_end {
        gap = Some(put(STAR, None));
    } else if segment.frames.0 > 0 && segment.letters.len() == 1 {
        // The end of a piece whose beginning is open (the head, or after a stretch left out) is
        // where its last letter is: a star there would let the letters drift away from it.
        put(STAR, None);
    }
    (labels, which, gap)
}

/// Aligns `chapters` with the audio that `feed` hands over in pieces of 16 kHz mono.
pub fn align_with<M: Acoustic + ?Sized>(
    model: &M,
    chapters: &[Chapter],
    language: Language,
    options: Options,
    feed: impl FnOnce(&mut dyn FnMut(&[f32]) -> Result<(), Fail>) -> Result<(), Fail>,
    progress: &mut dyn FnMut(Progress),
) -> Result<Alignment, Fail> {
    let letters = model.letters();
    let sentences = text::sentences(chapters, language, letters)?;
    if sentences.is_empty() {
        return Err(Fail::new("the book has no text"));
    }

    let (emissions, samples) = listen(model, options, feed, progress)?;

    let space = letters.class(' ');
    let book = book(&sentences, space);
    // What was heard, letter by letter, with the frame of each.
    let (mut heard, mut at) = (Vec::new(), Vec::new());
    let mut previous = letters.blank;
    for t in 0..emissions.frames() {
        let class = emissions.best(t).0;
        if class != previous && class != letters.blank && Some(class as u8) != space {
            heard.push(class as u8);
            at.push(t);
        }
        previous = class;
    }
    let anchors = anchor::anchors(&heard, &book.letters);
    progress(Progress::Anchored(anchors.len()));

    // A cut is safe in the middle of a run of five anchors that follow one another.
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    for run in anchors.windows(5) {
        let follow = run
            .windows(2)
            .all(|w| w[1].a == w[0].a + 1 && w[1].b == w[0].b + 1);
        let here = (at[run[2].a], run[2].b);
        if follow && cuts.last().is_none_or(|c| here.1 >= c.1 + SEGMENT_LETTERS) {
            cuts.push(here);
        }
    }

    let mut said: Vec<Option<Said>> = vec![None; book.letters.len()];
    let max_cells = MAX_CELLS.min((options.memory_mb << 20) / 8);
    for segment in segments(&cuts, emissions.frames(), book.letters.len()) {
        let (labels, which, gap) = labels(&book, &segment, space);
        let (from, to) = segment.frames;
        // Too big (hours that are not in the text): these sentences stay unmatched.
        let blank = letters.blank;
        let Some(found) = ctc::align(&emissions, from, to, &labels, gap, blank, max_cells) else {
            continue;
        };
        for (letter, place) in which.into_iter().zip(found) {
            if let Some(i) = letter {
                said[i] = place;
            }
        }
        if let Some(i) = segment.letters.last().and_then(|r| r.1.checked_sub(1)) {
            progress(Progress::Aligned(
                book.sentence[i] as usize + 1,
                sentences.len(),
            ));
        }
    }

    let seconds = samples as f64 / f64::from(RATE);
    let frame_seconds = FRAME as f64 / f64::from(RATE);
    let mut letter = 0;
    let timed = sentences
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let first = letter;
            while letter < book.sentence.len() && book.sentence[letter] as usize == i {
                letter += 1;
            }
            let found: Vec<Said> = said[first..letter].iter().filter_map(|s| *s).collect();
            let count = letter - first;
            let confidence = found.iter().map(|s| s.fit).sum::<f32>() / count.max(1) as f32;
            let times = found.first().zip(found.last()).map(|(a, b)| {
                let start = (a.first as f64 * frame_seconds + START_OFFSET).clamp(0.0, seconds);
                let end = ((b.last + 1) as f64 * frame_seconds + END_OFFSET).clamp(start, seconds);
                (start, end)
            });
            // Letters said faster than anyone can were squeezed in.
            let possible = times.is_some_and(|(a, b)| count as f64 <= 2.0 + (b - a) * 40.0);
            let matched = possible && confidence >= MIN_CONFIDENCE && found.len() * 5 >= count * 4;
            Timed {
                href: chapters[s.chapter].href.clone(),
                progression: s.progression,
                start: times.filter(|_| matched).map(|t| t.0),
                end: times.filter(|_| matched).map(|t| t.1),
                confidence,
                matched,
                text: s.text.clone(),
                spoken: s.spoken.iter().map(|&c| letters.char(c.into())).collect(),
            }
        })
        .collect();
    Ok(Alignment {
        seconds,
        files: Vec::new(),
        sentences: timed,
    })
}

/// Aligns `chapters` with the audio files, in their order.
pub fn align<M: Acoustic + ?Sized>(
    model: &M,
    chapters: &[Chapter],
    language: Language,
    files: &[PathBuf],
    options: Options,
    progress: &mut dyn FnMut(Progress),
) -> Result<Alignment, Fail> {
    let mut lengths = Vec::with_capacity(files.len());
    let mut result = align_with(
        model,
        chapters,
        language,
        options,
        |sink| {
            files.iter().try_for_each(|file| {
                let mut samples = 0;
                audio::decode(file, &mut |piece| {
                    samples += piece.len();
                    sink(piece)
                })?;
                lengths.push(samples as f64 / f64::from(RATE));
                Ok(())
            })
        },
        progress,
    )?;
    result.files = lengths;
    Ok(result)
}

#[cfg(test)]
mod tests;
