//! The reading history that Goodreads and StoryGraph export as CSV (ADR 0039, slice 6): from the
//! bytes of the file to one [`Book`] per line, or the reason a line cannot be read. Pure: no
//! database, no network. Columns are found by name, in any order.

use std::collections::{BTreeSet, HashMap};

/// The largest file that is read.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// The most lines (books) a file may have.
pub const MAX_LINES: usize = 20_000;
/// The most reads of one book that are taken over, from all its lines together.
pub const MAX_READS: usize = 200;
/// The most reads of a whole file.
const MAX_ALL_READS: usize = 5 * MAX_LINES;

/// The sites write 24 and 23. A file of 10 MB could have millions, each to be kept by its name.
const MAX_COLUMNS: usize = 200;
const MAX_TITLE: usize = 500;
const MAX_NAME: usize = 200;
const MAX_AUTHORS: usize = 20;
const MAX_SHELVES: usize = 20;
/// The same limit as a review written by hand.
const MAX_REVIEW: usize = 20_000;

/// Where the file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Goodreads,
    StoryGraph,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Goodreads => "goodreads",
            Self::StoryGraph => "storygraph",
        }
    }
}

/// Why a whole file cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileError {
    /// Bigger than [`MAX_BYTES`].
    TooLarge,
    /// More than [`MAX_LINES`] books, or more reads of them than a person has.
    TooManyLines,
    /// Not the export of Goodreads or StoryGraph (the columns are not there).
    UnknownFormat,
}

/// Why one line cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    NoTitle,
    /// Not UTF-8 text.
    NotText,
    /// Not a CSV record.
    Broken,
}

impl Problem {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoTitle => "no_title",
            Self::NotText => "not_text",
            Self::Broken => "broken",
        }
    }
}

/// How much of a date is known, as `reads` has it. A year alone is not a day or a month, so it
/// counts as unknown rather than as a made-up month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Date {
    /// `YYYY-MM-DD`.
    Day(String),
    /// The first day of the month.
    Month(String),
    Unknown,
}

impl Date {
    /// The day to store, if any.
    pub fn day(&self) -> Option<&str> {
        match self {
            Self::Day(d) | Self::Month(d) => Some(d),
            Self::Unknown => None,
        }
    }
}

/// What the book says was done with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadState {
    Want,
    Reading,
    Finished,
    Abandoned,
}

/// One read the file tells of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRead {
    pub state: ReadState,
    /// `YYYY-MM-DD`, only when the day is known.
    pub started: Option<String>,
    /// When it ended (finished or dropped).
    pub ended: Date,
}

/// One book of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub line: u64,
    /// Without the series Goodreads writes after it.
    pub title: String,
    /// The number in the series, as text (`1`, `2.5`).
    pub series_index: Option<String>,
    /// The first is the author, the rest are what the file calls additional ones.
    pub authors: Vec<String>,
    /// ISBN-10 and ISBN-13, both written as 13 digits.
    pub isbns: Vec<String>,
    pub reads: Vec<ImportRead>,
    /// The day the book was added to the site (`YYYY-MM-DD`).
    pub added: Option<String>,
    /// 1 to 10 half stars.
    pub half_stars: Option<u8>,
    /// Plain text; empty for none.
    pub review: String,
    /// The reader's own shelves (Goodreads) or tags (StoryGraph).
    pub shelves: Vec<String>,
    /// `Some(true)`: listened to; `Some(false)`: read as text on a screen.
    pub audio: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Book(Box<Book>),
    Unreadable {
        line: u64,
        title: String,
        problem: Problem,
    },
}

/// Read the whole file.
pub fn parse(bytes: &[u8]) -> Result<(Source, Vec<Row>), FileError> {
    if bytes.len() > MAX_BYTES {
        return Err(FileError::TooLarge);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(true)
        .from_reader(bytes);
    let header = reader
        .byte_headers()
        .map_err(|_| FileError::UnknownFormat)?;
    let columns: HashMap<String, usize> = header
        .iter()
        .take(MAX_COLUMNS)
        .enumerate()
        .map(|(i, name)| (String::from_utf8_lossy(name).trim().to_lowercase(), i))
        .collect();
    let has = |name: &str| columns.contains_key(name);
    let source = if has("title") && has("author") && (has("exclusive shelf") || has("book id")) {
        Source::Goodreads
    } else if has("title") && has("read status") {
        Source::StoryGraph
    } else {
        return Err(FileError::UnknownFormat);
    };

    let mut rows = Vec::new();
    let mut reads = 0;
    let mut record = csv::ByteRecord::new();
    let mut lines = Lines::new(bytes);
    loop {
        let start = reader.position().byte();
        match reader.read_byte_record(&mut record) {
            Ok(false) => break,
            Ok(true) => {}
            Err(_) => {
                rows.push(Row::Unreadable {
                    line: lines.of(start),
                    title: String::new(),
                    problem: Problem::Broken,
                });
                // The reader cannot go on after an error it did not recover from.
                if reader.is_done() {
                    break;
                }
                continue;
            }
        }
        // Blank lines are not books.
        if record.iter().all(|field| field.trim_ascii().is_empty()) {
            continue;
        }
        if rows.len() >= MAX_LINES {
            return Err(FileError::TooManyLines);
        }
        let row = row(source, &columns, &record, lines.of(start));
        if let Row::Book(book) = &row {
            reads += book.reads.len();
            if reads > MAX_ALL_READS {
                return Err(FileError::TooManyLines);
            }
        }
        rows.push(row);
    }
    Ok((source, rows))
}

/// The line of the file a record starts on, counted as the records go by. The CSV reader's own
/// count is one short after a CRLF, whose `\n` it takes with the next record.
struct Lines<'a> {
    bytes: &'a [u8],
    at: usize,
    line: u64,
}

impl<'a> Lines<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            line: 1,
        }
    }

    /// `start` is where the reader was before the record; it only ever grows.
    fn of(&mut self, start: u64) -> u64 {
        let mut start = usize::try_from(start).unwrap_or(usize::MAX);
        while matches!(self.bytes.get(start), Some(b'\r' | b'\n')) {
            start += 1;
        }
        let start = start.min(self.bytes.len()).max(self.at);
        let breaks = self.bytes[self.at..start].iter().filter(|&&b| b == b'\n');
        self.line += breaks.count() as u64;
        self.at = start;
        self.line
    }
}

fn row(
    source: Source,
    columns: &HashMap<String, usize>,
    record: &csv::ByteRecord,
    line: u64,
) -> Row {
    let mut not_text = false;
    let mut field = |name: &str| -> String {
        let bytes = columns
            .get(name)
            .and_then(|&i| record.get(i))
            .unwrap_or_default();
        match std::str::from_utf8(bytes) {
            Ok(text) => text.trim().to_owned(),
            Err(_) => {
                not_text = true;
                String::new()
            }
        }
    };
    let raw_title = field("title");
    let book = match source {
        Source::Goodreads => goodreads(&mut field, line, &raw_title),
        Source::StoryGraph => storygraph(&mut field, line, &raw_title),
    };
    let unreadable = |problem| Row::Unreadable {
        line,
        title: clip(&raw_title, MAX_TITLE),
        problem,
    };
    if not_text {
        unreadable(Problem::NotText)
    } else if book.title.is_empty() {
        unreadable(Problem::NoTitle)
    } else {
        Row::Book(Box::new(book))
    }
}

fn goodreads(field: &mut impl FnMut(&str) -> String, line: u64, raw_title: &str) -> Book {
    let (title, series_index) = split_series(raw_title);
    let authors = names(
        std::iter::once(field("author"))
            .chain(field("additional authors").split(',').map(str::to_owned)),
    );
    let isbns = isbns([field("isbn13"), field("isbn")]);
    let exclusive = field("exclusive shelf").to_lowercase();
    let state = goodreads_state(&exclusive);
    let read_on = parse_date(&field("date read"));
    let mut reads = Vec::new();
    // The date it was read is a read of its own when the book is being read again.
    let past = read_on.day().is_some() || state == Some(ReadState::Finished);
    match state {
        Some(ReadState::Want) => reads.push(entry(ReadState::Want, None, Date::Unknown)),
        Some(ReadState::Reading) => {
            if read_on.day().is_some() {
                reads.push(entry(ReadState::Finished, None, read_on));
            }
            reads.push(entry(ReadState::Reading, None, Date::Unknown));
        }
        Some(ReadState::Abandoned) => reads.push(entry(ReadState::Abandoned, None, read_on)),
        _ => {
            if past {
                reads.push(entry(ReadState::Finished, None, read_on));
            }
        }
    }
    let shelves = shelves(
        field("bookshelves")
            .split(',')
            .filter(|s| s.trim().to_lowercase() != exclusive || state.is_none()),
    );
    let binding = field("binding").to_lowercase();
    let audio = if binding.contains("audi") {
        Some(true)
    } else if binding.contains("kindle") || binding.contains("ebook") {
        Some(false)
    } else {
        None
    };
    Book {
        line,
        title,
        series_index,
        authors,
        isbns,
        reads,
        added: parse_day(&field("date added")),
        half_stars: half_stars(&field("my rating")),
        review: plain_text(&field("my review")),
        shelves,
        audio,
    }
}

fn goodreads_state(shelf: &str) -> Option<ReadState> {
    match shelf {
        "to-read" => Some(ReadState::Want),
        "currently-reading" => Some(ReadState::Reading),
        "read" => Some(ReadState::Finished),
        "dnf" | "did-not-finish" | "did-not-finished" | "abandoned" | "gave-up" | "unfinished" => {
            Some(ReadState::Abandoned)
        }
        _ => None,
    }
}

fn storygraph(field: &mut impl FnMut(&str) -> String, line: u64, raw_title: &str) -> Book {
    let authors = names(field("authors").split(',').map(str::to_owned));
    let isbns = isbns([field("isbn/uid")]);
    let state = match field("read status").to_lowercase().as_str() {
        "to-read" => Some(ReadState::Want),
        "currently-reading" | "paused" => Some(ReadState::Reading),
        "read" => Some(ReadState::Finished),
        "did-not-finish" => Some(ReadState::Abandoned),
        _ => None,
    };
    // Ranges `start-end` or single days, several separated by commas.
    let mut ranges: Vec<(Option<String>, Date)> = field("dates read")
        .split(',')
        .filter_map(date_range)
        .take(MAX_READS)
        .collect();
    if ranges.is_empty() {
        let last = parse_date(&field("last date read"));
        if last.day().is_some() {
            ranges.push((None, last));
        }
    }
    // A range that has not ended yet is the read going on.
    let open_start = ranges
        .iter()
        .find(|(_, end)| *end == Date::Unknown)
        .and_then(|(start, _)| start.clone());
    ranges.retain(|(_, end)| end.day().is_some());
    let mut reads = Vec::new();
    match state {
        Some(ReadState::Want) => reads.push(entry(ReadState::Want, None, Date::Unknown)),
        Some(ReadState::Reading) => {
            for (start, end) in ranges {
                reads.push(entry(ReadState::Finished, start, end));
            }
            reads.push(entry(ReadState::Reading, open_start, Date::Unknown));
        }
        Some(ReadState::Abandoned) => {
            // The latest of the dates is the day it was dropped.
            ranges.sort_by(|a, b| a.1.day().cmp(&b.1.day()));
            let last = ranges.pop();
            for (start, end) in ranges {
                reads.push(entry(ReadState::Finished, start, end));
            }
            let (start, end) = last.unwrap_or((open_start, Date::Unknown));
            reads.push(entry(ReadState::Abandoned, start, end));
        }
        _ => {
            if ranges.is_empty() && state == Some(ReadState::Finished) {
                ranges.push((None, Date::Unknown));
            }
            for (start, end) in ranges {
                reads.push(entry(ReadState::Finished, start, end));
            }
        }
    }
    let format = field("format").to_lowercase();
    let audio = match format.as_str() {
        "audio" | "audiobook" => Some(true),
        "digital" | "ebook" => Some(false),
        _ => None,
    };
    Book {
        line,
        title: clip(raw_title, MAX_TITLE),
        series_index: None,
        authors,
        isbns,
        reads,
        added: parse_day(&field("date added")),
        half_stars: half_stars(&field("star rating")),
        review: plain_text(&field("review")),
        shelves: shelves(field("tags").split(',')),
        audio,
    }
}

fn entry(state: ReadState, started: Option<String>, ended: Date) -> ImportRead {
    // A start after the end is a mistake of the file: the end is what counts.
    let started = started.filter(|s| ended.day().is_none_or(|e| s.as_str() <= e));
    ImportRead {
        state,
        started,
        ended,
    }
}

/// One item of StoryGraph's "Dates Read": `2026/01/02-2026/01/20`, `2026/01/20` or `2026/01/02-`.
fn date_range(text: &str) -> Option<(Option<String>, Date)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // With dashes inside the dates (`2026-01-20`) there is no telling a range from a date.
    match text.split_once('-').filter(|_| text.contains('/')) {
        Some((start, end)) => {
            let end = parse_date(end);
            let start = parse_day(start);
            (start.is_some() || end.day().is_some()).then_some((start, end))
        }
        None => {
            let end = parse_date(text);
            end.day().is_some().then_some((None, end))
        }
    }
}

/// `2026/03/21`, `2026-03-21`, `2026/03` or `2026` (which is unknown: a year is not a date).
fn parse_date(text: &str) -> Date {
    let mut parts = text.trim().split(['/', '-']);
    let number = |part: Option<&str>, digits: std::ops::RangeInclusive<usize>| {
        part.filter(|p| digits.contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|p| p.parse::<u32>().ok())
    };
    let year = number(parts.next(), 4..=4).filter(|y| (1000..=2999).contains(y));
    let month = parts.next();
    let day = parts.next();
    let (Some(year), None) = (year, parts.next()) else {
        return Date::Unknown;
    };
    let Some(month) = number(month, 1..=2).filter(|m| (1..=12).contains(m)) else {
        return Date::Unknown;
    };
    match day {
        None => Date::Month(format!("{year:04}-{month:02}-01")),
        Some(day) => match number(Some(day), 1..=2) {
            Some(d) if d >= 1 && d <= days_in(year, month) => {
                Date::Day(format!("{year:04}-{month:02}-{d:02}"))
            }
            _ => Date::Unknown,
        },
    }
}

/// A date known to the day, or nothing.
fn parse_day(text: &str) -> Option<String> {
    match parse_date(text) {
        Date::Day(d) => Some(d),
        _ => None,
    }
}

fn days_in(year: u32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Stars from 0.25 to 5 (quarters) as half stars, quarters going up. 0 and anything else: none.
pub fn half_stars(text: &str) -> Option<u8> {
    let stars: f64 = text.trim().parse().ok()?;
    if !(stars > 0.0 && stars <= 5.0) {
        return None;
    }
    // Within 1..=10 by the check above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let half = (stars * 2.0 + 0.5).floor().clamp(1.0, 10.0) as u8;
    Some(half)
}

/// The text of a review: `<br>` and the ends of paragraphs are line breaks, other tags go, and
/// the entities are the characters they stand for.
pub fn plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    // After the last `>` nothing is a tag: looked for from every `<`, it would take minutes to find
    // that out of a text made of them.
    let last_end = html.rfind('>').unwrap_or(0);
    while let Some(at) = rest.find(['<', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let ends = html.len() - rest.len() < last_end;
        if let Some((tag, after)) = ends.then(|| tag(rest)).flatten() {
            match tag.as_str() {
                "br" => out.push('\n'),
                "/p" | "/div" | "/li" | "/blockquote" => out.push_str("\n\n"),
                _ => {}
            }
            rest = after;
        } else if let Some((c, after)) = entity(rest) {
            out.push(c);
            rest = after;
        } else {
            // A `<` or `&` that is only itself.
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    let mut lines: Vec<&str> = Vec::new();
    for line in out.lines().map(str::trim_end) {
        // No more than one empty line in a row.
        if !(line.is_empty() && lines.last().is_none_or(|l: &&str| l.is_empty())) {
            lines.push(line);
        }
    }
    clip(lines.join("\n").trim(), MAX_REVIEW)
}

/// `<name ...>` at the start of `text`: its name in lower case (with a leading `/`) and the rest.
fn tag(text: &str) -> Option<(String, &str)> {
    let inner = text.strip_prefix('<')?;
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    if !inner.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let end = inner.find('>')?;
    let name: String = inner[..end]
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let name = if closing { format!("/{name}") } else { name };
    Some((name, &inner[end + 1..]))
}

fn entity(text: &str) -> Option<(char, &str)> {
    let inner = text.strip_prefix('&')?;
    let end = inner.bytes().take(10).position(|b| b == b';')?;
    let name = &inner[..end];
    let c = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code).filter(|c| !c.is_control() || *c == '\n')?
        }
    };
    Some((c, &inner[end + 1..]))
}

/// `Dune (Dune Chronicles, #1)` is `Dune`, number 1. Only a last parenthesis with a `#` in it is
/// a series.
fn split_series(title: &str) -> (String, Option<String>) {
    let plain = || (clip(title, MAX_TITLE), None);
    let Some(inner) = title.strip_suffix(')') else {
        return plain();
    };
    // The parenthesis that the last one closes (series names may have their own).
    let mut depth = 0;
    let mut open = None;
    for (i, c) in inner.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth == 0 => {
                open = Some(i);
                break;
            }
            '(' => depth -= 1,
            _ => {}
        }
    }
    let Some(open) = open else { return plain() };
    let (name, series) = (inner[..open].trim(), &inner[open + 1..]);
    let Some((_, number)) = series.split_once('#') else {
        return plain();
    };
    if name.is_empty() {
        return plain();
    }
    let index: String = number
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    // `#1-3` is an omnibus: no single number.
    let range = number[index.len()..].starts_with(['-', '–']);
    let index = (!range && index.parse::<f64>().is_ok()).then_some(index);
    (clip(name, MAX_TITLE), index)
}

/// The names that are there, each once, with the double spaces Goodreads writes made single.
fn names(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    names
        .map(|n| {
            clip(
                &n.split_whitespace().collect::<Vec<_>>().join(" "),
                MAX_NAME,
            )
        })
        .filter(|n| !n.is_empty() && seen.insert(n.to_lowercase()))
        .take(MAX_AUTHORS)
        .collect()
}

fn shelves<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    names
        .map(|n| clip(n.trim(), MAX_NAME))
        .filter(|n| !n.is_empty() && seen.insert(n.to_lowercase()))
        .take(MAX_SHELVES)
        .collect()
}

/// The ISBNs among these texts, as 13 digits. Goodreads writes `="0123456789"`; StoryGraph has
/// its own ids in the same column, which the check digit leaves out.
fn isbns<const N: usize>(texts: [String; N]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for text in texts {
        let text: String = text
            .chars()
            .filter(|c| !matches!(c, '=' | '"' | '-' | ' '))
            .collect::<String>()
            .to_ascii_uppercase();
        if is_isbn(&text) {
            let isbn = crate::link::isbn13(&text);
            if !found.contains(&isbn) {
                found.push(isbn);
            }
        }
    }
    found
}

/// Whether the digits are an ISBN-10 or ISBN-13 with the right check digit.
fn is_isbn(text: &str) -> bool {
    let digits: Option<Vec<u32>> = text
        .chars()
        .enumerate()
        .map(|(i, c)| match c {
            'X' if i == 9 && text.len() == 10 => Some(10),
            c => c.to_digit(10),
        })
        .collect();
    let Some(digits) = digits else { return false };
    match digits.len() {
        10 => digits
            .iter()
            .zip((1..=10).rev())
            .map(|(d, w)| d * w)
            .sum::<u32>()
            .is_multiple_of(11),
        13 => digits
            .iter()
            .zip([1, 3].into_iter().cycle())
            .map(|(d, w)| d * w)
            .sum::<u32>()
            .is_multiple_of(10),
        _ => false,
    }
}

fn clip(text: &str, chars: usize) -> String {
    text.chars()
        .take(chars)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOODREADS: &str = "Book Id,Title,Author,Author l-f,Additional Authors,ISBN,ISBN13,My Rating,Average Rating,Publisher,Binding,Number of Pages,Year Published,Original Publication Year,Date Read,Date Added,Bookshelves,Bookshelves with positions,Exclusive Shelf,My Review,Spoiler,Private Notes,Read Count,Owned Copies";

    fn books(text: &str) -> Vec<Book> {
        let (_, rows) = parse(text.as_bytes()).unwrap();
        rows.into_iter()
            .map(|row| match row {
                Row::Book(book) => *book,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn goodreads_row(line: &str) -> Book {
        books(&format!("{GOODREADS}\n{line}\n")).remove(0)
    }

    #[test]
    fn a_text_of_tags_that_never_end_is_read_at_once() {
        let started = std::time::Instant::now();
        let text = format!("<b>Good</b> {}", "<a".repeat(1_000_000));
        assert!(plain_text(&text).starts_with("Good <a<a"));
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }

    #[test]
    fn a_goodreads_line() {
        let book = goodreads_row(
            "1,\"Dune (Dune Chronicles, #1)\",Frank  Herbert,\"Herbert, Frank\",,\"=\"\"0441013597\"\"\",\"=\"\"9780441013593\"\"\",4,4.2,Ace,Kindle Edition,500,2005,1965,2026/03/21,2025/01/02,\"favourites, sci-fi, read\",,read,\"Great.<br/><br/>Sand &amp; <i>worms</i>, 3 < 4\",,,1,0",
        );
        assert_eq!(book.title, "Dune");
        assert_eq!(book.series_index.as_deref(), Some("1"));
        assert_eq!(book.authors, ["Frank Herbert"]);
        assert_eq!(book.isbns, ["9780441013593"], "10 and 13 are one");
        assert_eq!(book.half_stars, Some(8));
        assert_eq!(book.review, "Great.\n\nSand & worms, 3 < 4");
        assert_eq!(book.shelves, ["favourites", "sci-fi"]);
        assert_eq!(book.audio, Some(false));
        assert_eq!(book.added.as_deref(), Some("2025-01-02"));
        assert_eq!(
            book.reads,
            [ImportRead {
                state: ReadState::Finished,
                started: None,
                ended: Date::Day("2026-03-21".into()),
            }]
        );
    }

    #[test]
    fn goodreads_shelves_say_the_state_and_dates_may_be_partial() {
        let row = |shelf: &str, date: &str| {
            goodreads_row(&format!("1,T,A,,,,,0,,,,,,,{date},,,,{shelf},,,,,")).reads
        };
        let states = |reads: Vec<ImportRead>| reads.iter().map(|r| r.state).collect::<Vec<_>>();
        assert_eq!(states(row("to-read", "")), [ReadState::Want]);
        assert_eq!(states(row("currently-reading", "")), [ReadState::Reading]);
        assert_eq!(
            states(row("currently-reading", "2024/05/01")),
            [ReadState::Finished, ReadState::Reading]
        );
        assert_eq!(states(row("dnf", "")), [ReadState::Abandoned]);
        assert_eq!(states(row("wishlist", "")), []);
        assert_eq!(row("read", "")[0].ended, Date::Unknown);
        assert_eq!(row("read", "2026")[0].ended, Date::Unknown, "a year alone");
        assert_eq!(
            row("read", "2026/02")[0].ended,
            Date::Month("2026-02-01".into())
        );
        assert_eq!(row("read", "2026/02/30")[0].ended, Date::Unknown);
    }

    #[test]
    fn a_storygraph_file_with_bom_crlf_any_order_and_several_reads() {
        let text = "\u{feff}Read Status,Title,ISBN/UID,Authors,Star Rating,Review,Tags,Dates Read,Format,Date Added,Last Date Read,Read Count,Contributors,Owned?\r\n\
             read,\"A, \"\"Quoted\"\"\r\nTitle\",abc-uid,\"Ann Author, Bo Writer\",3.75,<p>One</p><p>Two</p>,\"x, y\",\"2024/01/02-2024/01/20, 2026/03/04\",audio,2023/12/01,2026/03/04,2,,No\r\n\
             did-not-finish,B,9780306406157,C,0.25,,,2025/05/01,,,,,,\r\n";
        let (source, _) = parse(text.as_bytes()).unwrap();
        assert_eq!(source, Source::StoryGraph);
        let books = books(text);
        assert_eq!(books[0].title, "A, \"Quoted\"\r\nTitle");
        assert_eq!(books[0].authors, ["Ann Author", "Bo Writer"]);
        assert_eq!(books[0].isbns, Vec::<String>::new(), "a StoryGraph id");
        assert_eq!(books[0].half_stars, Some(8), "3.75 goes up to 4");
        assert_eq!(books[0].review, "One\n\nTwo");
        assert_eq!(books[0].audio, Some(true));
        assert_eq!(
            books[0].reads,
            [
                ImportRead {
                    state: ReadState::Finished,
                    started: Some("2024-01-02".into()),
                    ended: Date::Day("2024-01-20".into()),
                },
                ImportRead {
                    state: ReadState::Finished,
                    started: None,
                    ended: Date::Day("2026-03-04".into()),
                },
            ]
        );
        assert_eq!(books[1].half_stars, Some(1));
        assert_eq!(books[1].reads[0].state, ReadState::Abandoned);
        assert_eq!(books[1].reads[0].ended, Date::Day("2025-05-01".into()));
        assert_eq!(books[1].line, 4, "the title before it has a line break");
    }

    #[test]
    fn stars_round_quarters_up() {
        for (text, half) in [
            ("0", None),
            ("", None),
            ("6", None),
            ("NaN", None),
            ("0.25", Some(1)),
            ("1", Some(2)),
            ("3.25", Some(7)),
            ("3.5", Some(7)),
            ("5.0", Some(10)),
        ] {
            assert_eq!(half_stars(text), half, "{text}");
        }
    }

    #[test]
    fn series_are_only_a_last_parenthesis_with_a_number_sign() {
        let split = |t: &str| split_series(t);
        assert_eq!(
            split("Emma (Penguin Classics)").0,
            "Emma (Penguin Classics)"
        );
        assert_eq!(
            split("Saga (Big (new) Saga, #2.5)"),
            ("Saga".into(), Some("2.5".into()))
        );
        assert_eq!(split("Box (Saga, #1-3)"), ("Box".into(), None));
        assert_eq!(split("(Saga, #1)").0, "(Saga, #1)");
    }

    #[test]
    fn lines_that_cannot_be_read_say_why_and_other_files_are_refused() {
        let mut text = b"Title,Author,Exclusive Shelf\n,Somebody,read\n".to_vec();
        text.extend_from_slice(b"Bad \xff,A,read\n\nGood,A,read\n");
        let (_, rows) = parse(&text).unwrap();
        let problems: Vec<_> = rows
            .iter()
            .map(|row| match row {
                Row::Unreadable { line, problem, .. } => Some((*line, *problem)),
                Row::Book(_) => None,
            })
            .collect();
        assert_eq!(
            problems,
            [
                Some((2, Problem::NoTitle)),
                Some((3, Problem::NotText)),
                None
            ]
        );
        assert_eq!(parse(b"name,age\nx,1\n"), Err(FileError::UnknownFormat));
        assert_eq!(parse(b""), Err(FileError::UnknownFormat));
        let wide = format!("{}Title,Author,Book Id\n", "x,".repeat(MAX_COLUMNS));
        assert_eq!(parse(wide.as_bytes()), Err(FileError::UnknownFormat));
        assert_eq!(parse(&vec![b'a'; MAX_BYTES + 1]), Err(FileError::TooLarge));
        let mut many = String::from("Title,Author,Book Id\n");
        many.push_str(&"T,A,1\n".repeat(MAX_LINES));
        assert!(parse(many.as_bytes()).is_ok());
        many.push_str("T,A,1\n");
        assert_eq!(parse(many.as_bytes()), Err(FileError::TooManyLines));
    }

    /// Each of a million `<` was followed to the end of the text: 10 MB took 25 minutes.
    #[test]
    fn a_review_made_to_be_slow_is_not() {
        let started = std::time::Instant::now();
        let text = plain_text(&"<a".repeat(1_500_000));
        assert!(text.starts_with("<a<a"));
        assert_eq!(plain_text("a <b>c</b> < d & e <f"), "a c < d & e <f");
        let taken = started.elapsed();
        assert!(taken < std::time::Duration::from_secs(20), "{taken:?}");
    }

    #[test]
    fn a_book_has_no_more_reads_than_a_person() {
        let header = "Title,Authors,Read Status,Dates Read\n";
        let dates = vec!["2024/01/02"; MAX_READS + 50].join(",");
        let line = format!("T,A,read,\"{dates}\"\n");
        assert_eq!(books(&format!("{header}{line}"))[0].reads.len(), MAX_READS);
        let lines = line.repeat(MAX_ALL_READS / MAX_READS);
        assert!(parse(format!("{header}{lines}").as_bytes()).is_ok());
        let over = parse(format!("{header}{lines}{line}").as_bytes());
        assert_eq!(over, Err(FileError::TooManyLines));
    }
}
