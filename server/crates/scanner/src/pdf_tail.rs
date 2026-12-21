//! Title, author and page count of a PDF that is too big to load (ADR 0017).
//!
//! A PDF is read from its end: `startxref` points at the cross-reference data, which says where
//! every object is. Only the objects needed are read: the catalog, the root of the page tree and
//! the document information dictionary. Classic cross-reference tables, cross-reference streams,
//! object streams and incremental updates are followed. Anything else (a damaged file, a filter
//! other than Flate) is an error, and the caller does without.
//!
//! The input is hostile: every read, decompression, nesting level and chain of pointers is
//! bounded.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// How far from the end `startxref` is looked for.
const TAIL: u64 = 64 * 1024;
/// The first window read to parse an object, and the largest one.
const WINDOW: u64 = 4 * 1024;
const MAX_WINDOW: u64 = 4 * 1024 * 1024;
/// Cross-reference sections followed through `/Prev`: one per incremental save.
const MAX_SECTIONS: usize = 64;
/// Subsections of one classic table.
const MAX_SUBSECTIONS: usize = 10_000;
/// A compressed stream (cross-reference or objects) as stored, and inflated.
const MAX_STREAM: u64 = 8 * 1024 * 1024;
const MAX_INFLATED: u64 = 32 * 1024 * 1024;
/// Everything read from one file.
const READ_BUDGET: u64 = 64 * 1024 * 1024;
const MAX_DEPTH: u32 = 32;
/// Values parsed in one array or dictionary.
const MAX_ITEMS: usize = 100_000;
/// The longest title, author, subject or keywords kept.
const MAX_TEXT: usize = 16 * 1024;

/// What is read from the document.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Info {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub page_count: u32,
}

type Parsed<T> = Result<T, String>;

#[derive(Debug, Clone)]
enum Value {
    Null,
    Bool,
    Int(i64),
    Real,
    Name(Vec<u8>),
    Str(Vec<u8>),
    Array(Vec<Value>),
    Dict(Dict),
    Ref(u64),
}

#[derive(Debug, Clone, Default)]
struct Dict(Vec<(Vec<u8>, Value)>);

impl Dict {
    fn get(&self, key: &str) -> Option<&Value> {
        self.0
            .iter()
            .find(|(k, _)| k == key.as_bytes())
            .map(|(_, v)| v)
    }

    fn int(&self, key: &str) -> Option<u64> {
        match self.get(key) {
            Some(Value::Int(n)) => u64::try_from(*n).ok(),
            _ => None,
        }
    }
}

// --- Syntax ------------------------------------------------------------------------------------

/// A cursor over bytes of PDF syntax. Every method returns `None` when the bytes are malformed
/// or end too soon.
struct Lexer<'a> {
    b: &'a [u8],
    at: usize,
}

fn is_space(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delimiter(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn hex(c: u8) -> Option<u8> {
    char::from(c).to_digit(16).map(|d| d as u8)
}

impl<'a> Lexer<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn skip_space(&mut self) {
        while let Some(c) = self.peek() {
            if c == b'%' {
                while !matches!(self.peek(), None | Some(b'\r' | b'\n')) {
                    self.at += 1;
                }
            } else if is_space(c) {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    /// The run of regular characters here (a number or a keyword).
    fn word(&mut self) -> &'a [u8] {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| !is_space(c) && !is_delimiter(c))
        {
            self.at += 1;
        }
        &self.b[start..self.at]
    }

    fn keyword(&mut self, word: &str) -> Option<()> {
        self.skip_space();
        (self.word() == word.as_bytes()).then_some(())
    }

    fn uint(&mut self) -> Option<u64> {
        self.skip_space();
        std::str::from_utf8(self.word()).ok()?.parse().ok()
    }

    fn value(&mut self, depth: u32) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_space();
        match self.peek()? {
            b'/' => Some(Value::Name(self.name()?)),
            b'(' => Some(Value::Str(self.literal()?)),
            b'<' => {
                if self.b.get(self.at + 1) == Some(&b'<') {
                    self.dict(depth).map(Value::Dict)
                } else {
                    self.hex_string().map(Value::Str)
                }
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space();
                    if self.peek()? == b']' {
                        self.at += 1;
                        return Some(Value::Array(items));
                    }
                    if items.len() >= MAX_ITEMS {
                        return None;
                    }
                    items.push(self.value(depth + 1)?);
                }
            }
            _ => self.number_or_word(),
        }
    }

    fn number_or_word(&mut self) -> Option<Value> {
        let word = std::str::from_utf8(self.word()).ok()?;
        match word {
            "null" => Some(Value::Null),
            "true" | "false" => Some(Value::Bool),
            "" => None,
            _ => {
                let Ok(n) = word.parse::<i64>() else {
                    return word.parse::<f64>().ok().map(|_| Value::Real);
                };
                // `12 0 R` is a reference.
                let after = self.at;
                if let Ok(number) = u64::try_from(n)
                    && self.uint().is_some()
                    && self.keyword("R").is_some()
                {
                    return Some(Value::Ref(number));
                }
                self.at = after;
                Some(Value::Int(n))
            }
        }
    }

    fn name(&mut self) -> Option<Vec<u8>> {
        self.at += 1;
        let raw = self.word();
        let mut out = Vec::with_capacity(raw.len());
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == b'#'
                && let (Some(h), Some(l)) = (
                    raw.get(i + 1).copied().and_then(hex),
                    raw.get(i + 2).copied().and_then(hex),
                )
            {
                out.push(h << 4 | l);
                i += 3;
            } else {
                out.push(raw[i]);
                i += 1;
            }
        }
        Some(out)
    }

    fn literal(&mut self) -> Option<Vec<u8>> {
        self.at += 1;
        let mut out = Vec::new();
        let mut open = 1u32;
        loop {
            match self.bump()? {
                b'\\' => match self.bump()? {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    d @ b'0'..=b'7' => {
                        let mut code = u32::from(d - b'0');
                        for _ in 0..2 {
                            match self.peek() {
                                Some(d @ b'0'..=b'7') => {
                                    code = code * 8 + u32::from(d - b'0');
                                    self.at += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push((code & 0xff) as u8);
                    }
                    // A backslash at the end of a line continues the string.
                    b'\r' => {
                        if self.peek() == Some(b'\n') {
                            self.at += 1;
                        }
                    }
                    b'\n' => {}
                    other => out.push(other),
                },
                b'(' => {
                    open = open.checked_add(1)?;
                    out.push(b'(');
                }
                b')' => {
                    open -= 1;
                    if open == 0 {
                        return Some(out);
                    }
                    out.push(b')');
                }
                c => out.push(c),
            }
        }
    }

    fn hex_string(&mut self) -> Option<Vec<u8>> {
        self.at += 1;
        let mut digits = Vec::new();
        loop {
            let c = self.bump()?;
            if c == b'>' {
                break;
            }
            if !is_space(c) {
                digits.push(hex(c)?);
            }
        }
        if digits.len() % 2 == 1 {
            digits.push(0);
        }
        Some(
            digits
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[h, l]| h << 4 | l)
                .collect(),
        )
    }

    fn dict(&mut self, depth: u32) -> Option<Dict> {
        self.skip_space();
        if self.bump()? != b'<' || self.bump()? != b'<' {
            return None;
        }
        let mut entries = Vec::new();
        loop {
            self.skip_space();
            if self.peek()? == b'>' {
                self.at += 1;
                return (self.bump()? == b'>').then_some(Dict(entries));
            }
            if self.peek()? != b'/' || entries.len() >= MAX_ITEMS {
                return None;
            }
            let key = self.name()?;
            let value = self.value(depth + 1)?;
            entries.push((key, value));
        }
    }
}

// --- The file ----------------------------------------------------------------------------------

/// One subsection of a classic table: `count` objects from `first`, their entries from `at`.
#[derive(Debug)]
struct Subsection {
    first: u64,
    count: u64,
    at: u64,
    /// 20 bytes by the standard; some writers end the line with one byte only.
    entry: u64,
}

#[derive(Debug)]
enum Section {
    Table(Vec<Subsection>),
    Stream {
        data: Vec<u8>,
        widths: [usize; 3],
        index: Vec<(u64, u64)>,
    },
}

#[derive(Debug, Clone, Copy)]
enum Entry {
    Free,
    At(u64),
    InStream(u64),
}

/// An object as read: its value, and where its stream starts when it has one.
struct Object {
    value: Value,
    stream_at: Option<u64>,
}

struct Pdf {
    file: File,
    len: u64,
    /// Where `%PDF-` is: offsets are counted from there.
    base: u64,
    budget: u64,
    sections: Vec<Section>,
    root: Option<Value>,
    info: Option<Value>,
    encrypted: bool,
}

impl Pdf {
    /// Up to `len` bytes at `at` (fewer at the end of the file).
    fn read_at(&mut self, at: u64, len: u64) -> Parsed<Vec<u8>> {
        let len = len.min(self.len.saturating_sub(at));
        self.budget = self
            .budget
            .checked_sub(len)
            .ok_or("too much of the file would have to be read")?;
        let mut buf = Vec::new();
        self.file
            .seek(SeekFrom::Start(at))
            .and_then(|_| (&mut self.file).take(len).read_to_end(&mut buf))
            .map_err(|e: io::Error| format!("cannot read the file: {e}"))?;
        Ok(buf)
    }

    /// Run `parse` on the bytes at `at`, with a bigger window while it fails.
    fn window<T>(&mut self, at: u64, parse: impl Fn(&mut Lexer) -> Option<T>) -> Parsed<T> {
        let mut size = WINDOW;
        loop {
            let bytes = self.read_at(at, size)?;
            if let Some(found) = parse(&mut Lexer::new(&bytes)) {
                return Ok(found);
            }
            if size >= MAX_WINDOW || (bytes.len() as u64) < size {
                return Err(format!("malformed data at byte {at}"));
            }
            size = (size * 8).min(MAX_WINDOW);
        }
    }

    /// The object `number` written at `offset` (counted from the header).
    fn object_at(&mut self, offset: u64, number: Option<u64>) -> Parsed<Object> {
        let at = self.base.checked_add(offset).ok_or("bad offset")?;
        self.window(at, |lex| {
            let found = lex.uint()?;
            lex.uint()?;
            lex.keyword("obj")?;
            if number.is_some_and(|n| n != found) {
                return None;
            }
            let value = lex.value(0)?;
            // The word after the value says whether a stream follows; the window must hold it.
            lex.skip_space();
            let word = lex.word();
            let stream_at = if word == b"stream" {
                if lex.peek()? == b'\r' {
                    lex.at += 1;
                }
                if lex.peek()? == b'\n' {
                    lex.at += 1;
                }
                Some(at + lex.at as u64)
            } else if word == b"endobj" {
                None
            } else {
                return None;
            };
            Some(Object { value, stream_at })
        })
    }

    fn entry(&mut self, number: u64) -> Parsed<Option<Entry>> {
        for i in 0..self.sections.len() {
            let found = match &self.sections[i] {
                Section::Table(subsections) => {
                    let Some(sub) = subsections
                        .iter()
                        .find(|s| number >= s.first && number - s.first < s.count)
                    else {
                        continue;
                    };
                    let at = sub.at + (number - sub.first) * sub.entry;
                    let bytes = self.read_at(at, 18)?;
                    let mut lex = Lexer::new(&bytes);
                    let offset = lex.uint().ok_or("bad cross-reference entry")?;
                    lex.uint().ok_or("bad cross-reference entry")?;
                    lex.skip_space();
                    match lex.word() {
                        b"n" => Entry::At(offset),
                        b"f" => Entry::Free,
                        _ => return Err("bad cross-reference entry".into()),
                    }
                }
                Section::Stream {
                    data,
                    widths,
                    index,
                } => {
                    let mut row = 0u64;
                    let mut found = None;
                    for &(first, count) in index {
                        if number >= first && number - first < count {
                            found = Some(row + (number - first));
                            break;
                        }
                        row = row.saturating_add(count);
                    }
                    let Some(row) = found else { continue };
                    let width: usize = widths.iter().sum();
                    let start = usize::try_from(row)
                        .ok()
                        .and_then(|r| r.checked_mul(width))
                        .ok_or("bad cross-reference stream")?;
                    let bytes = data
                        .get(start..start.saturating_add(width))
                        .ok_or("the cross-reference stream is too short")?;
                    let field = |from: usize, len: usize| {
                        bytes[from..from + len]
                            .iter()
                            .fold(0u64, |acc, &b| (acc << 8) | u64::from(b))
                    };
                    // A missing type field means "in use".
                    let kind = if widths[0] == 0 {
                        1
                    } else {
                        field(0, widths[0])
                    };
                    let second = field(widths[0], widths[1]);
                    match kind {
                        1 => Entry::At(second),
                        2 => Entry::InStream(second),
                        _ => Entry::Free,
                    }
                }
            };
            return Ok(Some(found));
        }
        Ok(None)
    }

    /// The value of object `number`.
    fn load(&mut self, number: u64) -> Parsed<Value> {
        match self.entry(number)? {
            None | Some(Entry::Free) => Ok(Value::Null),
            Some(Entry::At(offset)) => Ok(self.object_at(offset, Some(number))?.value),
            Some(Entry::InStream(container)) => self.load_from_stream(container, number),
        }
    }

    /// Follow references (a few: they do not chain in real files).
    fn resolve(&mut self, value: &Value) -> Parsed<Value> {
        let mut value = value.clone();
        for _ in 0..4 {
            match value {
                Value::Ref(number) => value = self.load(number)?,
                other => return Ok(other),
            }
        }
        Err("too many references in a row".into())
    }

    fn load_from_stream(&mut self, container: u64, number: u64) -> Parsed<Value> {
        // An object stream is always written directly in the file.
        let Some(Entry::At(offset)) = self.entry(container)? else {
            return Err("an object stream is missing".into());
        };
        let object = self.object_at(offset, Some(container))?;
        let (Value::Dict(dict), Some(at)) = (object.value, object.stream_at) else {
            return Err("an object stream is not a stream".into());
        };
        let data = self.stream(&dict, at)?;
        let count = dict.int("N").ok_or("an object stream without /N")?;
        let first = dict.int("First").ok_or("an object stream without /First")?;
        let mut lex = Lexer::new(&data);
        for _ in 0..count.min(MAX_ITEMS as u64) {
            let (found, relative) = (
                lex.uint().ok_or("bad object stream")?,
                lex.uint().ok_or("bad object stream")?,
            );
            if found == number {
                let start = first
                    .checked_add(relative)
                    .and_then(|s| usize::try_from(s).ok())
                    .filter(|&s| s < data.len())
                    .ok_or("bad object stream")?;
                return Lexer::new(&data[start..])
                    .value(0)
                    .ok_or_else(|| "bad object in a stream".into());
            }
        }
        Err("the object is not in its stream".into())
    }

    /// The decoded data of a stream that starts at file position `at`.
    fn stream(&mut self, dict: &Dict, at: u64) -> Parsed<Vec<u8>> {
        let length = match dict.get("Length") {
            Some(Value::Int(n)) => u64::try_from(*n).ok(),
            // An indirect length is never in an object stream that needs it.
            Some(Value::Ref(number)) => match self.entry(*number)? {
                Some(Entry::At(offset)) => match self.object_at(offset, Some(*number))?.value {
                    Value::Int(n) => u64::try_from(n).ok(),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
        .ok_or("a stream without a length")?;
        if length > MAX_STREAM {
            return Err("a cross-reference or object stream is too large".into());
        }
        let raw = self.read_at(at, length)?;
        let filter = match dict.get("Filter") {
            Some(Value::Array(a)) => match a.as_slice() {
                [] => None,
                [one] => Some(one),
                _ => return Err("a stream with several filters".into()),
            },
            other => other,
        };
        let data = match filter {
            None => raw,
            Some(Value::Name(name)) if name == b"FlateDecode" => {
                let mut out = Vec::new();
                flate2::read::ZlibDecoder::new(raw.as_slice())
                    .take(MAX_INFLATED + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| format!("cannot inflate a stream: {e}"))?;
                if out.len() as u64 > MAX_INFLATED {
                    return Err("a stream inflates to too much".into());
                }
                out
            }
            Some(_) => return Err("a stream filter that is not Flate".into()),
        };
        let parms = match dict.get("DecodeParms") {
            Some(Value::Array(a)) => a.first(),
            other => other,
        };
        match parms {
            Some(Value::Dict(p)) if p.int("Predictor").unwrap_or(1) > 1 => unpredict(&data, p),
            _ => Ok(data),
        }
    }

    /// Read the section at `offset`. Returns the offsets of the ones it points at, in the order
    /// they take effect.
    fn section(&mut self, offset: u64) -> Parsed<Vec<u64>> {
        let at = self.base.checked_add(offset).ok_or("bad offset")?;
        let head = self.read_at(at, 32)?;
        let mut lex = Lexer::new(&head);
        let trailer = if lex.keyword("xref").is_some() {
            self.table(at + lex.at as u64)?
        } else {
            let object = self.object_at(offset, None)?;
            let (Value::Dict(dict), Some(stream_at)) = (object.value, object.stream_at) else {
                return Err("no cross-reference data where startxref points".into());
            };
            let data = self.stream(&dict, stream_at)?;
            self.stream_section(&dict, data)?;
            dict
        };
        if self.root.is_none() {
            self.root = trailer.get("Root").cloned();
        }
        if self.info.is_none() {
            self.info = trailer.get("Info").cloned();
        }
        self.encrypted |= trailer.get("Encrypt").is_some();
        // A hybrid file's stream (`XRefStm`) comes before the older sections.
        Ok(["XRefStm", "Prev"]
            .iter()
            .filter_map(|key| trailer.int(key))
            .collect())
    }

    fn table(&mut self, mut at: u64) -> Parsed<Dict> {
        let mut subsections = Vec::new();
        loop {
            let head = self.read_at(at, 64)?;
            let mut lex = Lexer::new(&head);
            lex.skip_space();
            if lex.peek() == Some(b't') {
                lex.keyword("trailer").ok_or("bad cross-reference table")?;
                at += lex.at as u64;
                break;
            }
            let first = lex.uint().ok_or("bad cross-reference table")?;
            let count = lex.uint().ok_or("bad cross-reference table")?;
            lex.skip_space();
            let start = at + lex.at as u64;
            let mut entry = 20;
            if count > 0 {
                let line = self.read_at(start, 20)?;
                // `0000000000 65535 f` then two bytes of end of line, or one.
                if line.get(19).is_some_and(u8::is_ascii_digit) {
                    entry = 19;
                }
            }
            at = count
                .checked_mul(entry)
                .and_then(|n| start.checked_add(n))
                .filter(|&end| end <= self.len)
                .ok_or("a cross-reference table longer than the file")?;
            subsections.push(Subsection {
                first,
                count,
                at: start,
                entry,
            });
            if subsections.len() > MAX_SUBSECTIONS {
                return Err("too many cross-reference subsections".into());
            }
        }
        self.sections.push(Section::Table(subsections));
        self.window(at, |lex| lex.dict(0))
    }

    fn stream_section(&mut self, dict: &Dict, data: Vec<u8>) -> Parsed<()> {
        let widths = match dict.get("W") {
            Some(Value::Array(a)) if a.len() == 3 => {
                let mut widths = [0usize; 3];
                for (slot, v) in widths.iter_mut().zip(a) {
                    *slot = match v {
                        Value::Int(n @ 0..=8) => *n as usize,
                        _ => return Err("bad /W".into()),
                    };
                }
                widths
            }
            _ => return Err("a cross-reference stream without /W".into()),
        };
        let numbers: Vec<u64> = match dict.get("Index") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| match v {
                    Value::Int(n) => u64::try_from(*n).ok(),
                    _ => None,
                })
                .collect(),
            _ => vec![0, dict.int("Size").ok_or("no /Size")?],
        };
        let index = numbers
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[a, b]| (a, b))
            .collect();
        // The inflated tables stay in memory: bound their sum, not only each.
        let held: usize = self
            .sections
            .iter()
            .map(|s| match s {
                Section::Stream { data, .. } => data.len(),
                Section::Table(_) => 0,
            })
            .sum();
        if (held + data.len()) as u64 > MAX_INFLATED {
            return Err("the cross-reference data is too large".into());
        }
        self.sections.push(Section::Stream {
            data,
            widths,
            index,
        });
        Ok(())
    }

    fn open(path: &Path) -> Parsed<Self> {
        let file = File::open(path).map_err(|e| format!("cannot open the file: {e}"))?;
        let len = file
            .metadata()
            .map_err(|e| format!("cannot read the file: {e}"))?
            .len();
        let mut pdf = Self {
            file,
            len,
            base: 0,
            budget: READ_BUDGET,
            sections: Vec::new(),
            root: None,
            info: None,
            encrypted: false,
        };
        let head = pdf.read_at(0, 1024)?;
        pdf.base = head
            .windows(5)
            .position(|w| w == b"%PDF-")
            .ok_or("not a PDF")? as u64;
        let tail_at = len.saturating_sub(TAIL);
        let tail = pdf.read_at(tail_at, TAIL)?;
        let at = tail
            .windows(9)
            .rposition(|w| w == b"startxref")
            .ok_or("no startxref near the end")?;
        let start = Lexer::new(&tail[at + 9..])
            .uint()
            .ok_or("startxref without an offset")?;

        let mut queue = std::collections::VecDeque::from([start]);
        let mut seen = std::collections::HashSet::new();
        while let Some(offset) = queue.pop_front() {
            if !seen.insert(offset) {
                continue;
            }
            if seen.len() > MAX_SECTIONS {
                return Err("too many cross-reference sections".into());
            }
            queue.extend(pdf.section(offset)?);
        }
        Ok(pdf)
    }

    fn dict(&mut self, value: Option<&Value>, what: &str) -> Parsed<Dict> {
        match value.map(|v| self.resolve(v)).transpose()? {
            Some(Value::Dict(dict)) => Ok(dict),
            _ => Err(format!("no {what}")),
        }
    }

    fn text(&mut self, dict: &Dict, key: &str) -> Option<String> {
        let value = self.resolve(dict.get(key)?).ok()?;
        let Value::Str(mut bytes) = value else {
            return None;
        };
        bytes.truncate(MAX_TEXT);
        let object = lopdf::Object::String(bytes, lopdf::StringFormat::Literal);
        lopdf::decode_text_string(&object).ok()
    }
}

/// Undo the PNG predictors (`/Predictor` 10 to 15) cross-reference streams are written with.
fn unpredict(data: &[u8], parms: &Dict) -> Parsed<Vec<u8>> {
    let predictor = parms.int("Predictor").unwrap_or(1);
    let colors = parms.int("Colors").unwrap_or(1);
    let bits = parms.int("BitsPerComponent").unwrap_or(8);
    let columns = parms.int("Columns").unwrap_or(1);
    if !(10..=15).contains(&predictor) || colors > 32 || bits > 16 || columns > 1 << 16 {
        return Err("an unsupported stream predictor".into());
    }
    let pixel = usize::try_from((colors * bits).div_ceil(8).max(1)).unwrap_or(1);
    let row = usize::try_from((colors * bits * columns).div_ceil(8)).unwrap_or(0);
    if row == 0 {
        return Err("an unsupported stream predictor".into());
    }
    let mut out = Vec::with_capacity(data.len());
    let mut previous = vec![0u8; row];
    let mut current = vec![0u8; row];
    for line in data.chunks_exact(row + 1) {
        let (&filter, bytes) = line.split_first().ok_or("bad predictor data")?;
        for i in 0..row {
            let left = if i >= pixel { current[i - pixel] } else { 0 };
            let up = previous[i];
            let corner = if i >= pixel { previous[i - pixel] } else { 0 };
            let add = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, corner),
                _ => return Err("bad predictor data".into()),
            };
            current[i] = bytes[i].wrapping_add(add);
        }
        out.extend_from_slice(&current);
        std::mem::swap(&mut previous, &mut current);
    }
    Ok(out)
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let guess = i16::from(left) + i16::from(up) - i16::from(corner);
    let (a, b, c) = (
        (guess - i16::from(left)).abs(),
        (guess - i16::from(up)).abs(),
        (guess - i16::from(corner)).abs(),
    );
    if a <= b && a <= c {
        left
    } else if b <= c {
        up
    } else {
        corner
    }
}

/// Read the page count and the document information of the PDF at `path`. The strings of an
/// encrypted file are left out.
pub(crate) fn read(path: &Path) -> Parsed<Info> {
    let mut pdf = Pdf::open(path)?;
    let root = pdf.root.clone();
    let catalog = pdf.dict(root.as_ref(), "document catalog")?;
    let pages = pdf.dict(catalog.get("Pages"), "page tree")?;
    let count = match pages.get("Count") {
        Some(value) => pdf.resolve(value)?,
        None => Value::Null,
    };
    let page_count = match count {
        Value::Int(n) => u32::try_from(n).map_err(|_| "a bad page count")?,
        _ => return Err("no page count".into()),
    };
    let mut out = Info {
        page_count,
        ..Info::default()
    };
    if !pdf.encrypted {
        let info = pdf.info.clone();
        // Missing or broken document information costs only the names.
        if let Ok(info) = pdf.dict(info.as_ref(), "information") {
            out.title = pdf.text(&info, "Title");
            out.author = pdf.text(&info, "Author");
            out.subject = pdf.text(&info, "Subject");
            out.keywords = pdf.text(&info, "Keywords");
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{make_pdf, write_sparse_pdf};
    use std::io::Write;

    fn info(title: &str, author: &str, pages: u32) -> Info {
        Info {
            title: Some(title.into()),
            author: Some(author.into()),
            page_count: pages,
            ..Info::default()
        }
    }

    #[test]
    fn a_classic_table_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        make_pdf(&p, 3, Some("Title (with) \\ parts"), Some("An Author"));
        assert_eq!(
            read(&p).unwrap(),
            info("Title (with) \\ parts", "An Author", 3)
        );
        write_sparse_pdf(&p, 12, "Sparse", "Someone", 1 << 20);
        assert_eq!(read(&p).unwrap(), info("Sparse", "Someone", 12));
    }

    #[test]
    fn cross_reference_and_object_streams_are_followed() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        make_pdf(&p, 40, Some("Modern"), Some("Writer"));
        let mut doc = lopdf::Document::load(&p).unwrap();
        let mut bytes = Vec::new();
        doc.save_modern(&mut bytes).unwrap();
        std::fs::write(&p, &bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/XRef") && text.contains("/ObjStm"), "{text}");
        assert_eq!(read(&p).unwrap(), info("Modern", "Writer", 40));
    }

    #[test]
    fn an_incremental_update_wins_over_what_it_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        write_sparse_pdf(&p, 5, "Old title", "Old author", 1000);
        let old = std::fs::read(&p).unwrap();
        let tail = String::from_utf8_lossy(&old[old.len() - 40..]).into_owned();
        let previous: u64 = tail
            .split("startxref\n")
            .nth(1)
            .and_then(|s| s.lines().next())
            .and_then(|s| s.parse().ok())
            .unwrap();
        // A new Info object (UTF-16 title) and a table that only holds it.
        let object_at = old.len();
        let object = "3 0 obj\n<< /Title <FEFF004E00E9> /Author 6 0 R >>\nendobj\n";
        let author = "6 0 obj\n(New \\101uthor)\nendobj\n";
        let xref_at = object_at + object.len() + author.len();
        let update = format!(
            "{object}{author}xref\n3 1\n{object_at:010} 00000 n \n6 1\n{:010} 00000 n \n\
             trailer\n<< /Size 7 /Root 1 0 R /Info 3 0 R /Prev {previous} >>\n\
             startxref\n{xref_at}\n%%EOF\n",
            object_at + object.len()
        );
        std::fs::OpenOptions::new()
            .append(true)
            .open(&p)
            .unwrap()
            .write_all(update.as_bytes())
            .unwrap();
        assert_eq!(read(&p).unwrap(), info("Né", "New Author", 5));
    }

    #[test]
    fn damaged_files_are_errors_and_never_panics() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.pdf");
        make_pdf(&good, 3, Some("T"), Some("A"));
        let mut doc = lopdf::Document::load(&good).unwrap();
        let mut modern = Vec::new();
        doc.save_modern(&mut modern).unwrap();
        let p = dir.path().join("cut.pdf");
        for bytes in [std::fs::read(&good).unwrap(), modern] {
            // Cut anywhere, and with each byte spoilt.
            for cut in (0..bytes.len()).step_by(3) {
                std::fs::write(&p, &bytes[..cut]).unwrap();
                let _ = read(&p);
                let mut spoilt = bytes.clone();
                spoilt[cut] = b'9';
                std::fs::write(&p, &spoilt).unwrap();
                let _ = read(&p);
            }
        }
        // A table that points back at itself, and a page tree that is its own parent.
        std::fs::write(
            &p,
            "%PDF-1.5\nxref\n0 0\ntrailer\n<< /Root 1 0 R /Prev 9 >>\nstartxref\n9\n%%EOF",
        )
        .unwrap();
        assert!(read(&p).is_err());
        // Deep nesting.
        std::fs::write(
            &p,
            format!(
                "%PDF-1.5\nxref\n0 0\ntrailer\n<< /A {} >>\nstartxref\n9\n%%EOF",
                "[".repeat(100_000)
            ),
        )
        .unwrap();
        assert!(read(&p).is_err());
    }
}
