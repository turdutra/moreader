//! The sentences of the book: what is read aloud of its XHTML, cut into sentences, each also
//! spelled with the letters of the model.

use quick_xml::Reader;
use quick_xml::escape::{resolve_html5_entity, resolve_predefined_entity};
use quick_xml::events::{BytesStart, Event};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::Fail;
use crate::model::Letters;
use crate::numbers;

/// A longer chapter is not read.
const MAX_CHAPTER_BYTES: usize = 16 * 1024 * 1024;
/// Most characters of all chapters together (a very long book has 3 million).
const MAX_BOOK_CHARS: usize = 12_000_000;
const MAX_DEPTH: usize = 400;
/// A run of text without an end of sentence is cut here.
const MAX_SENTENCE_CHARS: usize = 1500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Portuguese,
}

impl Language {
    pub fn from_code(code: &str) -> Option<Self> {
        match code.split(['-', '_']).next()?.to_ascii_lowercase().as_str() {
            "en" | "eng" => Some(Self::English),
            "pt" | "por" => Some(Self::Portuguese),
            _ => None,
        }
    }
}

/// One file of the book's spine.
#[derive(Debug, Clone)]
pub struct Chapter {
    pub href: String,
    pub xhtml: String,
}

#[derive(Debug, Clone)]
pub struct Sentence {
    /// Index into the chapters.
    pub chapter: usize,
    /// Where it begins in the chapter's text, 0 to 1.
    pub progression: f64,
    /// As printed.
    pub text: String,
    /// As said, in the classes of the model: words separated by one space.
    pub spoken: Vec<u8>,
}

/// Elements that end a sentence.
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "br"
            | "li"
            | "tr"
            | "blockquote"
            | "section"
            | "article"
            | "header"
            | "hr"
            | "table"
            | "ul"
            | "ol"
            | "pre"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "dt"
            | "dd"
            | "figcaption"
            | "caption"
            | "body"
    )
}

/// What a narrator does not read: marks of notes, page numbers, Project Gutenberg's own pages.
fn is_silent(element: &BytesStart<'_>) -> bool {
    let name = element.local_name();
    if matches!(
        name.as_ref(),
        "script" | "style" | "head" | "sup" | "rt" | "rp" | "svg" | "nav"
    ) {
        return true;
    }
    element
        .attributes()
        .with_checks(false)
        .map_while(Result::ok)
        .any(|a| {
            let key = a.key.local_name();
            let value = a.value.to_ascii_lowercase();
            match key.as_ref() {
                "type" | "role" => ["noteref", "footnote", "endnote", "rearnote", "pagebreak"]
                    .iter()
                    .any(|t| value.contains(t)),
                "class" => value.split_ascii_whitespace().any(|c| {
                    matches!(
                        c,
                        "pagenum"
                            | "pageno"
                            | "page-number"
                            | "footnote"
                            | "fnanchor"
                            | "noteref"
                            | "pg-boilerplate"
                            | "pgheader"
                    )
                }),
                "id" => value == "pg-header" || value == "pg-footer",
                _ => false,
            }
        })
}

/// The read text of a chapter as blocks, white space collapsed.
fn blocks(xhtml: &str) -> Result<Vec<String>, Fail> {
    if xhtml.len() > MAX_CHAPTER_BYTES {
        return Err(Fail::new("a chapter too large"));
    }
    let mut reader = Reader::from_str(xhtml);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    let mut blocks = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    // The depth of the silent element we are inside.
    let mut silent: Option<usize> = None;
    let push = |current: &mut String, text: &str| {
        for c in text.chars() {
            if c.is_whitespace() {
                if !current.is_empty() && !current.ends_with(' ') {
                    current.push(' ');
                }
            } else if c != '\u{ad}' {
                current.push(c);
            }
        }
    };
    let flush = |current: &mut String, blocks: &mut Vec<String>| {
        let block = current.trim().to_owned();
        if !block.is_empty() {
            blocks.push(block);
        }
        current.clear();
    };
    loop {
        // A broken file: what was read counts.
        let Ok(event) = reader.read_event() else {
            break;
        };
        match event {
            Event::Start(e) => {
                let name = e.local_name();
                // Elements that HTML leaves open.
                if matches!(
                    name.as_ref(),
                    "br" | "hr" | "img" | "meta" | "link" | "input"
                ) {
                    if silent.is_none() && matches!(name.as_ref(), "br" | "hr") {
                        flush(&mut current, &mut blocks);
                    }
                    continue;
                }
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(Fail::new("a chapter nested too deeply"));
                }
                if silent.is_none() {
                    if is_silent(&e) {
                        silent = Some(depth);
                    } else if is_block(name.as_ref()) {
                        flush(&mut current, &mut blocks);
                    }
                }
            }
            Event::Empty(e) => {
                if silent.is_none() && is_block(e.local_name().as_ref()) {
                    flush(&mut current, &mut blocks);
                }
            }
            Event::End(e) => {
                if silent == Some(depth) {
                    silent = None;
                } else if silent.is_none() && is_block(e.local_name().as_ref()) {
                    flush(&mut current, &mut blocks);
                }
                depth = depth.saturating_sub(1);
            }
            Event::Text(t) if silent.is_none() => push(&mut current, &t.xml10_content()),
            Event::CData(t) if silent.is_none() => push(&mut current, &t.xml10_content()),
            Event::GeneralRef(r) if silent.is_none() => {
                let name = r.xml10_content();
                if let Ok(Some(c)) = r.resolve_char_ref() {
                    push(&mut current, c.encode_utf8(&mut [0; 4]));
                } else if let Some(text) =
                    resolve_predefined_entity(&name).or_else(|| resolve_html5_entity(&name))
                {
                    push(&mut current, text);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    flush(&mut current, &mut blocks);
    Ok(blocks)
}

const ABBREVIATIONS: [&str; 22] = [
    "mr", "mrs", "ms", "dr", "st", "prof", "rev", "col", "gen", "capt", "lieut", "sgt", "sr",
    "sra", "srs", "srta", "dra", "exmo", "ilmo", "v", "vv", "no",
];

/// The sentences of a block.
fn split(block: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut count = 0;
    let mut chars = block.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        count += 1;
        let long = count >= MAX_SENTENCE_CHARS && c == ' ';
        if !matches!(c, '.' | '!' | '?' | '…') && !long {
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some(&(i, next)) = chars.peek() {
            if !matches!(
                next,
                '.' | '!' | '?' | '…' | '"' | '\'' | '”' | '’' | '»' | ')' | ']'
            ) {
                break;
            }
            end = i + next.len_utf8();
            chars.next();
        }
        let rest = &block[end..];
        if !long {
            if !rest.is_empty() && !rest.starts_with(' ') {
                continue;
            }
            // "— Que é? — perguntou." and "said the King. ‘and’" go on.
            let next = rest.chars().find(|c| c.is_alphanumeric());
            if next.is_some_and(char::is_lowercase) {
                continue;
            }
            if c == '.' {
                let word = block[start..at]
                    .rsplit(|c: char| !c.is_alphanumeric())
                    .next()
                    .unwrap_or_default();
                let initial = word.chars().count() == 1 && word.chars().all(char::is_uppercase);
                if initial && word != "I" || ABBREVIATIONS.contains(&word.to_lowercase().as_str()) {
                    continue;
                }
            }
        }
        out.push(block[start..end].trim());
        start = end;
        count = 0;
    }
    out.push(block[start..].trim());
    out.retain(|s| !s.is_empty());
    out
}

fn expand_abbreviation(word: &str, dotted: bool, language: Language) -> Option<&'static str> {
    if !dotted {
        return None;
    }
    Some(match (language, word) {
        (Language::English, "mr") => "mister",
        (Language::English, "mrs") => "missus",
        (Language::English, "dr") => "doctor",
        (Language::English, "st") => "saint",
        (Language::English, "etc") => "et cetera",
        (Language::Portuguese, "sr") => "senhor",
        (Language::Portuguese, "sra") => "senhora",
        (Language::Portuguese, "srs") => "senhores",
        (Language::Portuguese, "srta") => "senhorita",
        (Language::Portuguese, "dr") => "doutor",
        (Language::Portuguese, "dra") => "doutora",
        (Language::Portuguese, "d") => "dona",
        (Language::Portuguese, "etc") => "etcetera",
        _ => return None,
    })
}

/// How a sentence is said, as words.
pub fn say(sentence: &str, language: Language) -> String {
    let portuguese = language == Language::Portuguese;
    let heading = sentence.chars().count() < 40;
    let mut out = String::new();
    let mut bracket = 0usize;
    let mut chars = sentence.chars().peekable();
    let mut previous = String::new();
    let add = |out: &mut String, words: &str| {
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push_str(words);
        out.push(' ');
    };
    while let Some(c) = chars.next() {
        match c {
            // "[Illustration]", "[12]".
            '[' | '{' => bracket += 1,
            ']' | '}' => bracket = bracket.saturating_sub(1),
            _ if bracket > 0 => {}
            '0'..='9' => {
                let mut digits = String::from(c);
                let mut grouped = false;
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_digit() {
                        digits.push(next);
                        chars.next();
                        continue;
                    }
                    // "1,000" in English, "1.000" in Portuguese.
                    if next == if portuguese { '.' } else { ',' } {
                        let mut ahead = chars.clone();
                        ahead.next();
                        if ahead.next().is_some_and(|d| d.is_ascii_digit()) {
                            chars.next();
                            grouped = true;
                            continue;
                        }
                    }
                    break;
                }
                let Ok(n) = digits.parse::<u64>() else {
                    continue;
                };
                if n >= 1_000_000_000_000 {
                    continue;
                }
                let mut rest = chars.clone();
                let suffix: String = std::iter::from_fn(|| rest.next_if(|c| c.is_alphabetic()))
                    .take(3)
                    .collect();
                let mark = chars.peek().copied();
                let ordinal = match (portuguese, suffix.to_ascii_lowercase().as_str()) {
                    (false, "st" | "nd" | "rd" | "th") => numbers::ordinal(n, false, false)
                        .inspect(|_| {
                            (0..suffix.len()).for_each(|_| {
                                chars.next();
                            })
                        }),
                    (true, _) if matches!(mark, Some('º' | 'ª')) => {
                        chars.next();
                        numbers::ordinal(n, true, mark == Some('ª'))
                    }
                    _ => None,
                };
                match ordinal {
                    Some(words) => add(&mut out, &words),
                    None => add(&mut out, &numbers::words(n, portuguese, !grouped)),
                }
            }
            '&' => add(&mut out, if portuguese { "e" } else { "and" }),
            '\'' | '’' | '‘' | 'ʼ' => {
                // Inside a word only: "don't".
                if out.ends_with(char::is_alphabetic)
                    && chars.peek().is_some_and(|c| c.is_alphabetic())
                {
                    out.push('\'');
                }
            }
            c if c.is_alphabetic() && c != 'º' && c != 'ª' => {
                let mut word = String::from(c);
                while let Some(next) = chars.next_if(|c| c.is_alphabetic() || is_combining_mark(*c))
                {
                    word.push(next);
                }
                let dotted = chars.peek() == Some(&'.');
                let lower = word.to_lowercase();
                // "XIV", "Chapter I."; a lone "I." is the English word, a lone heading "I" the number.
                let alone = previous.is_empty()
                    && (sentence == word
                        || word.len() > 1 && sentence.trim_end_matches('.') == word);
                let numbered = heading
                    && (alone
                        || matches!(
                            previous.as_str(),
                            "chapter"
                                | "capítulo"
                                | "capitulo"
                                | "part"
                                | "parte"
                                | "book"
                                | "livro"
                        ));
                if let (true, Some(n)) = (numbered, numbers::roman(&word)) {
                    add(&mut out, &numbers::words(n, portuguese, false));
                } else if let Some(long) = expand_abbreviation(&lower, dotted, language) {
                    add(&mut out, long);
                } else {
                    out.push_str(&lower);
                }
                previous = lower;
            }
            _ => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
        }
    }
    out
}

/// `words` in the classes of the model: what it has no letter for loses its accent or goes.
pub fn spell(words: &str, letters: &Letters) -> Vec<u8> {
    let space = letters.class(' ');
    let mut out: Vec<u8> = Vec::new();
    let mut word_end = false;
    let put = |out: &mut Vec<u8>, class: u8, word_end: &mut bool| {
        if *word_end && !out.is_empty() {
            out.extend(space);
        }
        *word_end = false;
        out.push(class);
    };
    for c in words.chars() {
        if c == ' ' {
            word_end = true;
        } else if let Some(class) = letters.class(c) {
            put(&mut out, class, &mut word_end);
        } else {
            let plain: &[char] = match c {
                'æ' => &['a', 'e'],
                'œ' => &['o', 'e'],
                'ø' => &['o'],
                'ß' => &['s', 's'],
                _ => &[],
            };
            let decomposed: Vec<char> = if plain.is_empty() {
                std::iter::once(c)
                    .nfd()
                    .filter(|c| !is_combining_mark(*c))
                    .collect()
            } else {
                plain.to_vec()
            };
            for c in decomposed {
                if let Some(class) = letters.class(c) {
                    put(&mut out, class, &mut word_end);
                }
            }
        }
    }
    out
}

/// All sentences of the book in order; one with nothing to say is left out.
pub fn sentences(
    chapters: &[Chapter],
    language: Language,
    letters: &Letters,
) -> Result<Vec<Sentence>, Fail> {
    let mut out = Vec::new();
    let mut total = 0;
    for (chapter, source) in chapters.iter().enumerate() {
        let blocks = blocks(&source.xhtml)?;
        let length: usize = blocks.iter().map(|b| b.chars().count() + 1).sum();
        total += length;
        if total > MAX_BOOK_CHARS {
            return Err(Fail::new("the book is too long"));
        }
        let mut before = 0;
        for block in &blocks {
            let mut within = 0;
            for sentence in split(block) {
                // The pieces are parts of the block, in order.
                let offset = block[within..]
                    .find(sentence)
                    .map_or(within, |i| within + i);
                within = offset + sentence.len();
                let spoken = spell(&say(sentence, language), letters);
                if spoken.is_empty() {
                    continue;
                }
                let at = before + block[..offset].chars().count();
                out.push(Sentence {
                    chapter,
                    progression: at as f64 / length.max(1) as f64,
                    text: sentence.to_owned(),
                    spoken,
                });
            }
            before += block.chars().count() + 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOCAB: &str = "▁ 0\na 1\nb 2\nc 3\nd 4\ne 5\nf 6\ng 7\nh 8\ni 9\nj 10\nk 11\nl 12\nm 13\nn 14\no 15\np 16\nq 17\nr 18\ns 19\nt 20\nu 21\nv 22\nw 23\nx 24\ny 25\nz 26\n' 27\n<blk> 28\n";

    fn read(spoken: &[u8], letters: &Letters) -> String {
        spoken.iter().map(|&c| letters.char(c.into())).collect()
    }

    #[test]
    fn what_is_read_aloud_of_a_chapter() {
        let letters = Letters::parse(VOCAB).unwrap();
        let chapter = Chapter {
            href: "a.xhtml".into(),
            xhtml: concat!(
                "<html><head><title>Not this</title></head><body>",
                "<section id=\"pg-header\"><p>Licence.</p></section>",
                "<h2>CHAPTER XII.</h2>",
                "<p><span class=\"pagenum\">7</span>Mr. J. Smith doesn&#8217;t owe &amp; paid £1,200 in 1865!",
                "<sup><a href=\"#n1\">1</a></sup> “Why?” she asked.<br/>Done [Illustration]</p>",
                "<aside epub:type=\"footnote\"><p>A note.</p></aside>",
                "<p>* * *</p></body></html>"
            )
            .into(),
        };
        let found = sentences(&[chapter], Language::English, &letters).unwrap();
        let said: Vec<_> = found.iter().map(|s| read(&s.spoken, &letters)).collect();
        assert_eq!(
            said,
            [
                "chapter twelve",
                "mister j smith doesn't owe and paid one thousand two hundred in eighteen sixty five",
                "why she asked",
                "done",
            ]
        );
        assert_eq!(found[2].text, "“Why?” she asked.");
        assert!(
            found
                .windows(2)
                .all(|w| w[0].progression < w[1].progression)
        );
    }

    #[test]
    fn portuguese_without_accents() {
        let letters = Letters::parse(VOCAB).unwrap();
        let said = |s: &str| read(&spell(&say(s, Language::Portuguese), &letters), &letters);
        assert_eq!(
            said("— A Sra. D. Glória não vai à 2ª missa às 10 horas…"),
            "a senhora dona gloria nao vai a segunda missa as dez horas"
        );
        assert_eq!(said("XXIII"), "vinte e tres");
        assert_eq!((said("I"), said("I.")), ("um".into(), "i".into()));
        assert_eq!(
            split("— Que é? — perguntou. Nada. O Sr. Pádua saiu."),
            ["— Que é? — perguntou.", "Nada.", "O Sr. Pádua saiu."]
        );
    }

    #[test]
    fn broken_and_hostile_chapters() {
        let letters = Letters::parse(VOCAB).unwrap();
        let one = |xhtml: String| {
            sentences(
                &[Chapter {
                    href: "x".into(),
                    xhtml,
                }],
                Language::English,
                &letters,
            )
        };
        assert!(one("<p>ok</p><<<".into()).is_ok());
        assert!(one("<a>".repeat(100_000)).is_err());
        assert!(one(" ".repeat(MAX_CHAPTER_BYTES + 1)).is_err());
        let endless = one(format!("<p>{}</p>", "word ".repeat(5_000))).unwrap();
        assert!(endless.len() > 10 && endless.iter().all(|s| s.text.len() <= 1600));
        assert!(
            one("</p></p>&nonsense;&#xffffffff;".into())
                .unwrap()
                .is_empty()
        );
    }
}
