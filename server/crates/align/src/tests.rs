//! The whole way with a made-up model: the level of the samples of a frame says which letter
//! was "spoken" there.

use std::path::Path;

use super::*;
use crate::model::Letters;

struct Fake(Letters);

impl Fake {
    fn new() -> Self {
        let mut vocab = String::from("▁ 0\n");
        for (i, c) in ('a'..='z').enumerate() {
            vocab.push_str(&format!("{c} {}\n", i + 1));
        }
        vocab.push_str("<blk> 27\n");
        Self(Letters::parse(&vocab).unwrap())
    }

    /// Audio that says `words`: 60 ms of sound and 20 ms of silence a letter.
    fn say(&self, words: &str) -> Vec<f32> {
        let mut samples = Vec::new();
        for c in words.chars() {
            let class = self.0.class(c).unwrap_or(0);
            samples.extend(std::iter::repeat_n(f32::from(class + 1) / 100.0, 3 * FRAME));
            samples.extend(std::iter::repeat_n(0.0, FRAME));
        }
        samples
    }
}

impl Acoustic for Fake {
    fn letters(&self) -> &Letters {
        &self.0
    }

    fn logprobs(&self, samples: &[f32]) -> Result<Vec<f32>, Fail> {
        let mut out = Vec::new();
        for frame in samples.chunks(FRAME) {
            let level = (frame[frame.len() / 2] * 100.0).round() as usize;
            let heard = level.checked_sub(1).unwrap_or(self.0.blank);
            out.extend((0..self.0.len()).map(|c| if c == heard { -0.01 } else { -9.0 }));
        }
        Ok(out)
    }
}

/// Sentences that do not repeat themselves.
fn sentences(seed: u64, n: usize) -> Vec<String> {
    let mut x = seed;
    let mut random = move |below: u64| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
        (x >> 33) % below
    };
    (0..n)
        .map(|_| {
            let words: Vec<String> = (0..4 + random(6))
                .map(|_| {
                    (0..2 + random(7))
                        .map(|_| char::from(b'a' + random(26) as u8))
                        .collect()
                })
                .collect();
            words.join(" ")
        })
        .collect()
}

fn chapter(name: &str, sentences: &[String]) -> Chapter {
    let body: String = sentences.iter().map(|s| format!("<p>{s}.</p>")).collect();
    Chapter {
        href: name.into(),
        xhtml: format!("<html><body>{body}</body></html>"),
    }
}

fn run(model: &Fake, chapters: &[Chapter], audio: &[f32]) -> Alignment {
    align_with(
        model,
        chapters,
        Language::English,
        Options::default(),
        |sink| audio.chunks(5_000).try_for_each(sink),
        &mut |_| {},
    )
    .unwrap()
}

#[test]
fn a_chapter_out_of_a_book_with_credits_extra_audio_and_a_sentence_left_out() {
    let model = Fake::new();
    let (one, two, three) = (sentences(1, 60), sentences(2, 80), sentences(3, 60));
    let chapters = [chapter("1", &one), chapter("2", &two), chapter("3", &three)];
    // The audio is chapter 2: an introduction, then the sentences with a pause after each, one
    // left out, and in the middle half a minute of something else.
    let mut audio = model.say(&sentences(9, 12).join(" "));
    let mut starts = Vec::new();
    for (i, sentence) in two.iter().enumerate() {
        if i == 40 {
            audio.extend(model.say(&sentences(8, 14).join(" ")));
        }
        if i == 20 {
            starts.push(None);
            continue;
        }
        starts.push(Some(audio.len() as f64 / f64::from(RATE)));
        audio.extend(model.say(sentence));
        audio.extend(vec![0.0; 10 * FRAME]);
    }
    audio.extend(model.say(&sentences(7, 10).join(" ")));

    let out = run(&model, &chapters, &audio);
    assert!((out.seconds - audio.len() as f64 / 16_000.0).abs() < 1e-9);
    let found = &out.sentences[60..140];
    for (i, (sentence, start)) in found.iter().zip(&starts).enumerate() {
        match start {
            Some(start) => {
                assert!(sentence.matched, "sentence {i}: {sentence:?}");
                let off = sentence.start.unwrap() - start;
                // The real model is late by this much, and that is taken off.
                assert!((off + 0.22).abs() < 0.1, "sentence {i} is {off} s off");
            }
            None => assert!(!sentence.matched, "sentence {i} was not read: {sentence:?}"),
        }
    }
    let elsewhere = out.sentences[..60]
        .iter()
        .chain(&out.sentences[140..])
        .filter(|s| s.matched)
        .count();
    assert_eq!(elsewhere, 0);
}

#[test]
fn audio_of_another_book_matches_nothing() {
    let model = Fake::new();
    let chapters = [chapter("1", &sentences(1, 40))];
    let audio = model.say(&sentences(2, 40).join(" "));
    let out = run(&model, &chapters, &audio);
    assert!(
        out.sentences
            .iter()
            .all(|s| !s.matched && s.start.is_none())
    );
    // And no audio at all.
    let out = run(&model, &chapters, &[]);
    assert_eq!((out.seconds, out.sentences.len()), (0.0, 40));
}

#[test]
fn a_chapter_that_was_not_read_is_jumped_over() {
    let model = Fake::new();
    let (one, two, three) = (sentences(4, 40), sentences(5, 200), sentences(6, 40));
    let chapters = [chapter("1", &one), chapter("2", &two), chapter("3", &three)];
    let audio = model.say(&[one.join(" "), three.join(" ")].join(" "));
    let out = run(&model, &chapters, &audio);
    let matched = |r: std::ops::Range<usize>| out.sentences[r].iter().filter(|s| s.matched).count();
    assert!(matched(0..40) >= 38, "{}", matched(0..40));
    assert!(matched(240..280) >= 38, "{}", matched(240..280));
    assert!(matched(40..240) <= 2, "{}", matched(40..240));
}

#[test]
fn a_book_without_text_and_a_file_that_is_no_audio() {
    let model = Fake::new();
    let empty = align_with(
        &model,
        &[chapter("1", &[])],
        Language::English,
        Options::default(),
        |_| Ok(()),
        &mut |_| {},
    );
    assert!(empty.is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.mp3");
    std::fs::write(&path, b"not audio at all").unwrap();
    assert!(audio::decode(&path, &mut |_| Ok(())).is_err());
    assert!(audio::decode(Path::new("/nowhere"), &mut |_| Ok(())).is_err());
}

#[test]
fn an_mp3_comes_out_at_16_khz() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/phone/track1.mp3");
    let mut samples = 0;
    audio::decode(&path, &mut |piece| {
        assert!(piece.iter().all(|s| s.is_finite()));
        samples += piece.len();
        Ok(())
    })
    .unwrap();
    assert!(samples > 1_000, "{samples}");
}

#[test]
fn the_memory_the_server_allows_is_enough_for_four_threads() {
    let with = |threads, memory_mb| {
        let options = Options { threads, memory_mb };
        super::threads(&options, crate::model::BYTES_PER_THREAD)
    };
    // What the server passes by default (`ALIGN_MEMORY_MB`): a book of 8 hours in 10 minutes, not 40.
    assert_eq!(with(4, 600), 4);
    assert_eq!(with(4, 480), 2);
    assert_eq!(with(4, 200), 1);
    assert_eq!(with(2, 1500), 2);
}

/// [`Fake`], which notes its calls and takes longer over a loud beginning.
struct Slow {
    fake: Fake,
    calls: std::sync::atomic::AtomicUsize,
}

impl Acoustic for Slow {
    fn letters(&self) -> &Letters {
        self.fake.letters()
    }

    fn logprobs(&self, samples: &[f32]) -> Result<Vec<f32>, Fail> {
        use std::sync::atomic::Ordering;
        // Every other window is answered late, after those that follow it.
        if self.calls.fetch_add(1, Ordering::SeqCst).is_multiple_of(2) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        self.fake.logprobs(samples)
    }
}

#[test]
fn the_model_answers_while_the_audio_is_decoded_and_answers_are_put_in_order() {
    use std::sync::atomic::Ordering;
    let model = Slow {
        fake: Fake::new(),
        calls: Default::default(),
    };
    let text = sentences(1, 400);
    let chapters = [chapter("1", &text)];
    let audio = model.fake.say(&text.join(" "));
    assert!(audio.len() > 8 * CORE, "{}", audio.len());
    let (first, rest) = audio.split_at(CORE + CONTEXT);
    let mut heard = Vec::new();
    let out = align_with(
        &model,
        &chapters,
        Language::English,
        Options::default(),
        |sink| {
            sink(first)?;
            // One window is there, for four threads: it is not kept waiting for the others.
            let started = std::time::Instant::now();
            while model.calls.load(Ordering::SeqCst) == 0 {
                assert!(started.elapsed().as_secs() < 20, "the model waits");
                std::thread::yield_now();
            }
            rest.chunks(5_000).try_for_each(sink)
        },
        &mut |p| {
            if let Progress::Heard(seconds) = p {
                heard.push(seconds);
            }
        },
    )
    .unwrap();
    assert!(heard.is_sorted(), "{heard:?}");
    let plain = run(&model.fake, &chapters, &audio);
    let times = |a: &Alignment| {
        a.sentences
            .iter()
            .map(|s| (s.start, s.end))
            .collect::<Vec<_>>()
    };
    assert_eq!(times(&out), times(&plain));
    assert!(out.sentences.iter().filter(|s| s.matched).count() > 390);
}

/// A model that panics at its second window.
struct Broken(Slow);

impl Acoustic for Broken {
    fn letters(&self) -> &Letters {
        self.0.letters()
    }

    fn logprobs(&self, samples: &[f32]) -> Result<Vec<f32>, Fail> {
        assert!(self.0.calls.load(std::sync::atomic::Ordering::SeqCst) < 1);
        self.0.logprobs(samples)
    }
}

#[test]
fn a_model_that_gives_up_ends_the_job() {
    let model = Broken(Slow {
        fake: Fake::new(),
        calls: Default::default(),
    });
    let out = align_with(
        &model,
        &[chapter("1", &sentences(1, 40))],
        Language::English,
        Options::default(),
        |sink| (0..20).try_for_each(|_| sink(&vec![0.0; CORE])),
        &mut |_| {},
    );
    assert_eq!(out.unwrap_err(), Fail::new("the model gave up"));
}
