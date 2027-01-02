//! The pairing on the contents and the chapters of public domain books (Project Gutenberg's
//! EPUBs against LibriVox's recordings; titles and lengths only), and the conversions on the
//! table the web client and the app are held to too.

use serde_json::Value;

use super::*;

const BOOKS: &str = include_str!("../../../../../fixtures/in-step-books.json");
const TABLE: &str = include_str!("../../../../../fixtures/in-step.json");

fn uint(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

fn book(case: &Value) -> (Text, Audio) {
    let lengths: Vec<usize> = case["files"].as_array().unwrap().iter().map(uint).collect();
    let text = Text {
        hrefs: (0..lengths.len()).map(|i| format!("f{i}.xhtml")).collect(),
        lengths,
        entries: case["toc"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| TocEntry {
                depth: uint(&e[0]),
                file: uint(&e[1]),
                offset: uint(&e[2]),
                title: e[3].as_str().unwrap().into(),
            })
            .collect(),
        end: Some((uint(&case["end"][0]), uint(&case["end"][1]))),
    };
    let mut audio = Audio::default();
    for chapter in case["audio"].as_array().unwrap() {
        let title = chapter[0].as_str().unwrap().to_owned();
        audio.chapters.push((title, audio.duration_s));
        audio.duration_s += chapter[1].as_f64().unwrap();
    }
    (text, audio)
}

/// Every title is weighed against every other one, word by word.
#[test]
fn titles_made_to_be_slow_are_not() {
    const CHAPTERS: usize = 400;
    let title = |side: char, i: usize| {
        let words: Vec<String> = (0..72).map(|w| format!("{side}{}", (w + i) % 99)).collect();
        format!("Chapter {} {}", i + 1, words.join(" "))
    };
    let text = Text {
        hrefs: (0..CHAPTERS).map(|i| format!("{i}.xhtml")).collect(),
        lengths: vec![1000; CHAPTERS],
        entries: (0..CHAPTERS)
            .map(|file| TocEntry {
                title: title('x', file),
                file,
                offset: 0,
                depth: 0,
            })
            .collect(),
        end: None,
    };
    // Of several lengths: audio cut into equal pieces is left alone before a title is looked at.
    let mut audio = Audio::default();
    for i in 0..CHAPTERS {
        audio.chapters.push((title('y', i), audio.duration_s));
        audio.duration_s += 64.0 + (i % 5) as f64 * 3.0;
    }
    let started = std::time::Instant::now();
    assert!(pair(&text, &audio).is_some());
    let taken = started.elapsed();
    assert!(taken < std::time::Duration::from_secs(20), "{taken:?}");
}

#[test]
fn real_books_are_paired_or_left_alone() {
    let cases: Vec<Value> = serde_json::from_str(BOOKS).unwrap();
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let (text, audio) = book(case);
        let map = pair(&text, &audio);
        assert_eq!(map.is_some(), case["mapped"].as_bool().unwrap(), "{name}");
        let Some(map) = map else { continue };
        for pair in map.anchors.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(a.seconds <= b.seconds, "{name}: {a:?} {b:?}");
            assert!(
                (a.chapter, a.progression) <= (b.chapter, b.progression),
                "{name}: {a:?} {b:?}"
            );
        }
        // The chapter of the contents starts in the chapter of the audio that reads it.
        for check in case["checks"].as_array().unwrap() {
            let (title, n) = (check[0].as_str().unwrap(), uint(&check[1]));
            let from = audio.chapters[n - 1].1;
            let to = audio.chapters.get(n).map_or(audio.duration_s, |c| c.1);
            let found = map
                .titles
                .iter()
                .find(|t| t.1.contains(&super::as_said(title)));
            assert!(
                found.is_some_and(|t| t.0 >= from - 1.0 && t.0 < to),
                "{name}: {title} at {found:?}, not in {from}..{to}"
            );
        }
    }
}

/// The case of [`BOOKS`] whose name starts so, with its contents and audio read into the two
/// lists that are laid beside each other.
fn lists(name: &str) -> (Vec<align::Passage>, Vec<align::Part>) {
    let cases: Vec<Value> = serde_json::from_str(BOOKS).unwrap();
    let case = cases
        .iter()
        .find(|c| c["name"].as_str().unwrap().starts_with(name))
        .unwrap();
    let (text, audio) = book(case);
    let mut starts = vec![0];
    for length in &text.lengths {
        starts.push(starts[starts.len() - 1] + length);
    }
    let at = |file: usize, offset: usize| Some(starts[file] + offset);
    let (file, offset) = text.end.unwrap();
    let end = starts[file] + offset;
    (
        passages(&text, &at, end, 9),
        align::parts(&audio.chapters, audio.duration_s),
    )
}

#[test]
fn names_against_numbers_one_chapter_off_either_way_is_refused() {
    // Where chapter 1 stands in the contents: after the title pages.
    for (name, first) in [("Dom Casmurro:", 2), ("Memórias", 6)] {
        let (passages, parts) = lists(name);
        let named = align::names_against_numbers(&passages, &parts);
        assert_eq!(named, Some(align::Named::Text), "{name}");
        let counting = |offset| align::counting(&passages, &parts, align::Named::Text, offset);
        let right = counting(first).unwrap();
        assert!(right.is_clear(), "{name}: {right:?}");
        assert!(right.beside.iter().all(|b| *b > 0.11), "{name}: {right:?}");
        for offset in [first - 1, first + 1] {
            // Off the end of the book, or read unevenly.
            assert!(
                counting(offset).is_none_or(|c| !c.is_clear()),
                "{name}: one off at {offset}: {:?}",
                counting(offset)
            );
        }
    }
}

#[test]
fn a_title_is_said_without_its_full_stop() {
    for (title, said) in [
        ("Do titulo.", "Do titulo"),
        ("E bem, e o resto?", "E bem, e o resto?"),
        ("And then...", "And then..."),
        ("II", "II"),
    ] {
        assert_eq!(super::as_said(title), said);
    }
}

#[test]
fn titles_are_read() {
    let read = |t: &str| title::read(t);
    for (text, number) in [
        ("Chapter Twelve", 12),
        ("CHAPTER XII.", 12),
        ("12. The Ship", 12),
        ("Capítulo 12", 12),
        ("CAPÍTULO DÉCIMO SEGUNDO", 12),
        ("Capítulo vinte e um", 21),
        ("Capítulo cento e trinta e cinco", 135),
        ("Chapter one hundred and thirty-five", 135),
        ("CHAPTERXXVII.", 27),
        ("A note for her. CHAPTER VII.", 7),
        ("07 - Loomings", 7),
        ("XII", 12),
    ] {
        assert_eq!(read(text).number(), Some(number), "{text}");
    }
    let range = read("Capítulos XI a XV");
    assert_eq!((range.chapter, range.chapter_end), (Some(11), Some(15)));
    let range = read("Chapter 001-002");
    assert_eq!((range.chapter, range.chapter_end), (Some(1), Some(2)));
    let range = read("01 At the Inn - 02 The Dog");
    assert_eq!((range.chapter, range.chapter_end), (Some(1), Some(2)));
    let piece = read("Chapter 24: Part 2");
    assert_eq!(
        (piece.chapter, piece.piece, piece.part),
        (Some(24), Some(2), None)
    );
    assert_eq!(read("PART TWO—The Sea-cook").part, Some(2));
    assert_eq!(read("Primeira Parte").part, Some(1));
    assert_eq!(read("Livro II").part, Some(2));
    assert_eq!(read("Letter 4").letter, Some(4));
    assert!(read("Epílogo").epilogue && read("Prologue").prologue);
    assert_eq!(read("One Day").number(), None);
    assert_eq!(read("1818").number(), None);
    // "I" is a number only in a list that counts on.
    assert_eq!(title::read_all(&["I Am Born", "The Inn"])[0].number(), None);
    assert_eq!(
        title::read_all(&["I The Inn", "II The Dog"])[0].number(),
        Some(1)
    );
    // The book's name in every file name is left out.
    let names = [
        "moby_001_melville",
        "moby_002_melville",
        "moby_003_melville",
        "moby_004_melville",
        "moby_005_melville",
    ];
    let numbers: Vec<_> = title::read_all(&names)
        .iter()
        .map(title::Title::number)
        .collect();
    assert_eq!(numbers, [Some(1), Some(2), Some(3), Some(4), Some(5)]);
}

fn map(case: &Value) -> Map {
    Map {
        chapters: case["chapters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().into())
            .collect(),
        anchors: case["anchors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| Anchor {
                seconds: a[0].as_f64().unwrap(),
                chapter: uint(&a[1]),
                progression: a[2].as_f64().unwrap(),
            })
            .collect(),
        titles: case["titles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    t["seconds"].as_f64().unwrap(),
                    t["title"].as_str().unwrap().into(),
                )
            })
            .collect(),
    }
}

#[test]
fn the_shared_table_of_conversions() {
    let table: Value = serde_json::from_str(TABLE).unwrap();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    for case in table["maps"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let map = map(case);
        for row in case["to_place"].as_array().unwrap() {
            let seconds = row[0].as_f64().unwrap();
            let found = map.place_at(seconds);
            match row[1].as_u64() {
                None => assert_eq!(found, None, "{name}: {seconds}"),
                Some(chapter) => {
                    let found = found.unwrap_or_else(|| panic!("{name}: {seconds}"));
                    assert_eq!(
                        found.href, map.chapters[chapter as usize],
                        "{name}: {seconds}"
                    );
                    assert!(
                        near(found.progression, row[2].as_f64().unwrap()),
                        "{name}: {seconds} gave {found:?}"
                    );
                }
            }
        }
        for row in case["to_seconds"].as_array().unwrap() {
            let (href, progression) = (row[0].as_str().unwrap(), row[1].as_f64().unwrap());
            let found = map.seconds_of(href, progression);
            match row[2].as_f64() {
                None => assert_eq!(found, None, "{name}: {href} {progression}"),
                Some(s) => assert!(
                    found.is_some_and(|f| near(f, s)),
                    "{name}: {href} {progression} gave {found:?}"
                ),
            }
        }
        for row in case["offer"].as_array().unwrap() {
            let (here, there) = (row[0].as_f64().unwrap(), row[1].as_f64().unwrap());
            assert_eq!(
                map.worth_offering(here, there),
                row[2].as_bool().unwrap(),
                "{name}: {here} to {there}"
            );
        }
    }
}
