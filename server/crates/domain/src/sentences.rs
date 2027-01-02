//! Finding sentences, cut from a chapter by other code, in the chapter's text again
//! ([`crate::xpointer::Chapter::find_sentences`]).

/// How far after the last sentence the next one is looked for first, in characters that are not
/// white space. Beyond it only an exact match counts.
const NEAR: usize = 4_000;
/// The most characters that a sentence can have in the middle that are not in it (a note mark, a
/// page number, a note set inside a paragraph).
const MAX_GAP: usize = 600;
/// Characters of the chapter looked at for all sentences together, as a multiple of its length: a
/// chapter made to be slow ends the search.
const WORK_PER_CHAR: usize = 400;

fn ignored(c: char) -> bool {
    c.is_whitespace() || c == '\u{ad}'
}

/// The end (exclusive) of `needle` laid over `hay` from `start`, skipping at most `gap`
/// characters at a time.
fn lay(hay: &[char], needle: &[char], start: usize, gap: usize, work: &mut usize) -> Option<usize> {
    let mut at = start;
    for (i, &c) in needle.iter().enumerate() {
        let limit = if i == 0 { 0 } else { gap };
        let skipped = hay.get(at..)?.iter().take(limit + 1).position(|&h| h == c);
        *work = work.saturating_sub(skipped.unwrap_or(limit) + 1);
        at += skipped? + 1;
    }
    Some(at)
}

/// The latest start from which `needle` still ends at `end`: the shortest stretch.
fn tighten(hay: &[char], needle: &[char], end: usize) -> usize {
    let mut at = end;
    for &c in needle.iter().rev() {
        while at > 0 {
            at -= 1;
            if hay[at] == c {
                break;
            }
        }
    }
    at
}

/// The first place at or after `from` where `needle` is, as `(start, end)`.
fn search(hay: &[char], needle: &[char], from: usize, work: &mut usize) -> Option<(usize, usize)> {
    let first = *needle.first()?;
    // A short sentence with holes would be found anywhere.
    let gap = needle.len().clamp(4, MAX_GAP);
    let passes = [(from + NEAR, 0), (from + NEAR, gap), (hay.len(), 0)];
    for (until, gap) in passes {
        for start in from..until.min(hay.len()) {
            if *work == 0 {
                return None;
            }
            *work -= 1;
            if hay[start] != first {
                continue;
            }
            if let Some(end) = lay(hay, needle, start, gap, work) {
                let start = if gap == 0 {
                    start
                } else {
                    tighten(hay, needle, end)
                };
                return Some((start, end));
            }
        }
    }
    None
}

pub(crate) fn find(chars: &[char], sentences: &[&str]) -> Vec<Option<(usize, usize)>> {
    let (hay, places): (Vec<char>, Vec<usize>) = chars
        .iter()
        .enumerate()
        .filter(|(_, c)| !ignored(**c))
        .map(|(i, &c)| (c, i))
        .unzip();
    let mut work = hay.len().saturating_mul(WORK_PER_CHAR) + 100_000;
    let mut from = 0;
    sentences
        .iter()
        .map(|sentence| {
            let needle: Vec<char> = sentence.chars().filter(|&c| !ignored(c)).collect();
            let (start, end) = search(&hay, &needle, from, &mut work)?;
            from = end;
            let offset = places[start];
            Some((offset, places[end - 1] + 1 - offset))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::xpointer::Chapter;

    fn found(body: &str, sentences: &[&str]) -> Vec<Option<String>> {
        let xhtml = format!("<html><body>{body}</body></html>");
        let chapter = Chapter::parse(&xhtml).unwrap();
        chapter
            .find_sentences(sentences)
            .into_iter()
            .map(|f| f.map(|(offset, length)| chapter.text(offset, length)))
            .collect()
    }

    #[test]
    fn sentences_are_found_where_they_are() {
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(
            found(
                "<h1>One</h1>\n<p>It was\na day.<sup>1</sup> Yes.</p>\n\
                 <p><span>7</span>He said\u{a0}no\u{ad}thing<sup>2</sup> at all. Yes.</p>",
                &[
                    "One",
                    "It was a day.",
                    "Yes.",
                    "He said nothing at all.",
                    "Yes."
                ],
            ),
            [
                some("One"),
                some("It was a day."),
                some("Yes."),
                some("He said\u{a0}no\u{ad}thing2 at all."),
                some("Yes."),
            ]
        );
    }

    #[test]
    fn the_offsets_count_code_points_of_the_chapter() {
        let chapter =
            Chapter::parse("<html><body><p>Ação é 𝔸.</p> <p>Fim.</p></body></html>").unwrap();
        let places = chapter.find_sentences(&["Ação é 𝔸.", "Fim."]);
        assert_eq!(places, [Some((0, 9)), Some((9, 4))]);
        assert_eq!(chapter.len(), 13);
    }

    #[test]
    fn what_is_not_there_is_not_made_up() {
        assert_eq!(
            found(
                "<p>A long way round. No other. End.</p>",
                &["Absent from here.", "No.", "End."],
            ),
            [None, None, Some("End.".to_owned())]
        );
    }
}
