//! Places in the text of one EPUB chapter, between KOReader's form and ours (ADR 0011, ADR 0039 slice 4).
//!
//! KOReader's engine (crengine) names a place like
//! `/body/DocFragment[12]/body/p[4]/text()[1].37`: the 12th entry of the spine (from 1), then tags
//! with an index from 1 among siblings of the same name (older versions leave out an index where there is
//! one such sibling, newer ones write `[1]` on every step, `/body[1]` included), then the K-th text node directly in the
//! element and an offset in Unicode code points, after runs of white space were collapsed to one.
//! The facts are taken from reading the KOReader, Readest and BookOrbit sources (all AGPL: no code
//! of theirs is used here).
//!
//! No IO: the caller reads the chapter (see `scanner::epubchapter`) and decodes it to a string.
//! Everything is bounded ([`MAX_CHAPTER_BYTES`], [`MAX_NODES`], [`MAX_DEPTH`]) and nothing recurses.
//! Where this code cannot tell what crengine would count, it answers `None` ("not sure"), and the
//! caller falls back to the percentage.
//!
//! A *place* here is an offset in code points into the chapter's text: the text of `<body>` with
//! white space collapsed (`script` and `style` left out).

use quick_xml::Reader;
use quick_xml::escape::{resolve_html5_entity, resolve_predefined_entity};
use quick_xml::events::{BytesStart, Event};

/// A longer chapter is not parsed.
pub const MAX_CHAPTER_BYTES: usize = 16 * 1024 * 1024;
/// Most elements and text nodes of one chapter.
const MAX_NODES: usize = 500_000;
/// Deepest nesting of elements.
const MAX_DEPTH: usize = 200;
/// crengine cuts a text of this many characters or more into several nodes, at a place we do not
/// know, so the count of text nodes after such a text is not ours.
const LONG_TEXT: usize = 8192;
/// A pointer longer than this is not read (KOReader's are short).
const MAX_POINTER_BYTES: usize = 4096;
/// Characters of context kept before and after a place.
const BEFORE_CHARS: usize = 40;
const AFTER_CHARS: usize = 80;

/// Elements whose white space is kept (crengine's built-in `white-space: pre`): `code` also outside
/// of `pre`.
const PRESERVE: [&str; 6] = ["pre", "code", "listing", "plaintext", "xmp", "textarea"];
/// Elements that flow within a line: a blank text between two of them is a node of its own.
const INLINE: [&str; 34] = [
    "a", "abbr", "acronym", "b", "bdi", "bdo", "big", "br", "cite", "code", "data", "del", "dfn",
    "em", "font", "i", "img", "ins", "kbd", "mark", "q", "ruby", "s", "samp", "small", "span",
    "strong", "sub", "sup", "time", "tt", "u", "var", "wbr",
];
/// Elements the web reader removes before it shows a chapter (`web/src/lib/reader/sanitize.ts`):
/// with one of them in the chapter, the indexes of its CFIs are not those of the file.
const REMOVED_BY_WEB: [&str; 10] = [
    "script",
    "iframe",
    "frame",
    "frameset",
    "embed",
    "object",
    "applet",
    "base",
    "foreignobject",
    "form",
];
/// Boxes crengine makes up, which older versions name in a pointer. The indexes under them are not
/// those of the file.
const CRENGINE_BOXES: [&str; 6] = [
    "autoBoxing",
    "floatBox",
    "inlineBox",
    "tabularBox",
    "rubyBox",
    "mathBox",
];

/// A place as KOReader writes it, taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XPointer {
    /// `DocFragment[N]`, from 1. `None`: left out (a book with one spine entry).
    pub fragment: Option<usize>,
    /// From the chapter's `body` down. Empty: the fragment itself.
    steps: Vec<(String, Option<usize>)>,
    /// `text()[K]` with its offset.
    text: Option<(usize, usize)>,
}

/// `name[3]` into `("name", Some(3))`.
fn indexed(part: &str) -> Option<(&str, Option<usize>)> {
    match part.split_once('[') {
        None => Some((part, None)),
        Some((name, rest)) => {
            let index: usize = rest.strip_suffix(']')?.parse().ok()?;
            (index >= 1).then_some((name, Some(index)))
        }
    }
}

/// `x.12` into `("x", Some(12))`.
fn with_offset(part: &str) -> (&str, Option<usize>) {
    if let Some((head, tail)) = part.rsplit_once('.')
        && !tail.is_empty()
        && tail.bytes().all(|b| b.is_ascii_digit())
    {
        return (head, tail.parse().ok());
    }
    (part, None)
}

impl XPointer {
    /// Reads an EPUB pointer. `None` for the other roots (`/FictionBook/...`, `/html/...`), for a
    /// page number and for anything that does not look right.
    pub fn parse(s: &str) -> Option<Self> {
        if s.len() > MAX_POINTER_BYTES {
            return None;
        }
        let s = s.trim();
        // Books opened first in a KOReader of August 2026 or later have `[1]` on the root too.
        let mut parts = s
            .strip_prefix("/body/")
            .or_else(|| s.strip_prefix("/body[1]/"))?
            .split('/')
            .peekable();
        let mut first = parts.next()?;
        if parts.peek().is_none() {
            first = with_offset(first).0;
        }
        let (name, fragment) = indexed(first)?;
        if name != "DocFragment" {
            return None;
        }
        let mut steps = Vec::new();
        let mut text = None;
        while let Some(part) = parts.next() {
            if steps.len() > MAX_DEPTH || text.is_some() {
                return None;
            }
            let last = parts.peek().is_none();
            let (part, offset) = if last {
                with_offset(part)
            } else {
                (part, None)
            };
            let (name, index) = indexed(part)?;
            if name == "text()" {
                if !last || steps.is_empty() {
                    return None;
                }
                text = Some((index.unwrap_or(1), offset.unwrap_or(0)));
            } else if name.is_empty() || CRENGINE_BOXES.contains(&name) {
                return None;
            } else {
                steps.push((name.to_owned(), index));
            }
        }
        if steps.first().is_some_and(|(name, _)| name != "body") {
            return None;
        }
        Some(Self {
            fragment,
            steps,
            text,
        })
    }
}

/// The same place, whether or not the version of crengine that wrote it puts `[1]` on a step that
/// has no sibling.
pub fn same_pointer(a: &str, b: &str) -> bool {
    a == b || a.trim().replace("[1]", "") == b.trim().replace("[1]", "")
}

#[derive(Debug)]
struct Element {
    name: String,
    id: Option<String>,
    parent: usize,
    children: Vec<Child>,
    /// A comment, CDATA section or processing instruction stands between two texts of this element:
    /// how many text nodes that makes differs from engine to engine.
    split: bool,
    /// The place where the element starts.
    start: usize,
}

#[derive(Debug, Clone, Copy)]
enum Child {
    Element(usize),
    Text(usize),
}

#[derive(Debug)]
struct Text {
    /// As parsed (entities resolved, line ends normalized), not collapsed.
    raw: String,
    parent: usize,
    /// Part of the chapter's text: not a blank that crengine drops, not in `script` or `style`.
    kept: bool,
    start: usize,
    /// Code points after collapsing.
    len: usize,
}

/// One chapter, parsed.
#[derive(Debug)]
pub struct Chapter {
    elements: Vec<Element>,
    texts: Vec<Text>,
    /// The kept texts in document order.
    order: Vec<usize>,
    chars: Vec<char>,
    body: usize,
    removed_by_web: bool,
}

fn is_blank(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_whitespace())
}

/// `raw` with runs of ASCII white space collapsed to one space. A no-break space is not white space.
fn collapse(raw: &str, preserve: bool) -> impl Iterator<Item = char> + '_ {
    let mut space = false;
    raw.chars().filter_map(move |c| {
        if !preserve && c.is_ascii_whitespace() {
            let first = !space;
            space = true;
            return first.then_some(' ');
        }
        space = false;
        Some(c)
    })
}

fn element_of(e: &BytesStart<'_>, parent: usize) -> Element {
    let name = e.local_name().as_ref().to_owned();
    let id = e
        .attributes()
        .with_checks(false)
        .map_while(Result::ok)
        .find(|a| a.key.as_ref() == "id")
        .map(|a| a.value.into_owned());
    Element {
        name,
        id,
        parent,
        children: Vec::new(),
        split: false,
        start: 0,
    }
}

impl Chapter {
    /// `None` when the chapter is not well-formed XHTML, is too large or too deep, has an entity
    /// nobody knows, or has no `body`.
    pub fn parse(xhtml: &str) -> Option<Self> {
        if xhtml.len() > MAX_CHAPTER_BYTES {
            return None;
        }
        let xhtml = xhtml.strip_prefix('\u{feff}').unwrap_or(xhtml);
        let mut reader = Reader::from_str(xhtml);
        // Element 0 stands for the document.
        let mut elements = vec![Element {
            name: String::new(),
            id: None,
            parent: 0,
            children: Vec::new(),
            split: false,
            start: 0,
        }];
        let mut texts: Vec<Text> = Vec::new();
        let mut open = vec![0usize];
        // The text being gathered: entities come as events of their own.
        let mut pending = String::new();
        // A comment or the like came after a text of the open element.
        let mut interrupted = false;
        let mut body = None;
        let mut removed_by_web = false;

        loop {
            let event = reader.read_event().ok()?;
            let current = *open.last()?;
            if !matches!(event, Event::Text(_) | Event::GeneralRef(_)) && !pending.is_empty() {
                if current != 0 {
                    if interrupted && !is_blank(&pending) {
                        elements[current].split = true;
                    }
                    elements[current].children.push(Child::Text(texts.len()));
                    texts.push(Text {
                        raw: std::mem::take(&mut pending),
                        parent: current,
                        kept: false,
                        start: 0,
                        len: 0,
                    });
                } else {
                    pending.clear();
                }
                interrupted = false;
            }
            if elements.len() + texts.len() > MAX_NODES {
                return None;
            }
            match event {
                Event::Start(ref e) | Event::Empty(ref e) => {
                    if open.len() > MAX_DEPTH {
                        return None;
                    }
                    let element = element_of(e, current);
                    removed_by_web |= REMOVED_BY_WEB
                        .iter()
                        .any(|n| element.name.eq_ignore_ascii_case(n));
                    let index = elements.len();
                    if element.name == "body" && body.is_none() && open.len() == 2 {
                        body = Some(index);
                    }
                    elements.push(element);
                    elements[current].children.push(Child::Element(index));
                    interrupted = false;
                    if matches!(event, Event::Start(_)) {
                        open.push(index);
                    }
                }
                Event::End(_) => {
                    open.pop()?;
                    interrupted = false;
                }
                Event::Text(t) => pending.push_str(&t.xml10_content()),
                Event::GeneralRef(r) => {
                    if let Some(c) = r.resolve_char_ref().ok()? {
                        pending.push(c);
                    } else {
                        let name: &str = &r;
                        pending.push_str(
                            resolve_predefined_entity(name)
                                .or_else(|| resolve_html5_entity(name))?,
                        );
                    }
                }
                Event::CData(data) => {
                    // Text for a browser, but whether it is a node of its own is not settled.
                    if current != 0 {
                        elements[current].split = true;
                        elements[current].children.push(Child::Text(texts.len()));
                        texts.push(Text {
                            raw: data.xml10_content().into_owned(),
                            parent: current,
                            kept: false,
                            start: 0,
                            len: 0,
                        });
                    }
                }
                Event::Comment(_) | Event::PI(_) => {
                    interrupted |= elements[current]
                        .children
                        .last()
                        .is_some_and(|c| matches!(c, Child::Text(i) if !is_blank(&texts[*i].raw)));
                }
                Event::Decl(_) | Event::DocType(_) => {}
                Event::Eof => break,
            }
        }
        if open.len() != 1 {
            return None; // tags that were never closed
        }
        let mut chapter = Self {
            elements,
            texts,
            order: Vec::new(),
            chars: Vec::new(),
            body: body?,
            removed_by_web,
        };
        chapter.lay_out();
        Some(chapter)
    }

    fn is_inline(&self, element: usize) -> bool {
        INLINE.contains(&self.elements[element].name.as_str())
    }

    /// Does crengine keep this blank text, the `at`-th child of `parent`?
    fn keeps_blank(&self, parent: usize, at: usize) -> bool {
        if self.is_inline(parent) {
            return true;
        }
        if at == 0 {
            return false;
        }
        let children = &self.elements[parent].children;
        let block =
            |child: Option<&Child>| matches!(child, Some(Child::Element(e)) if !self.is_inline(*e));
        !block(children.get(at - 1)) && !block(children.get(at + 1))
    }

    /// Fill in the chapter's text and where every element and text node starts in it.
    fn lay_out(&mut self) {
        // (element, next child, white space kept, text left out)
        let mut stack = vec![(self.body, 0usize, false, false)];
        self.elements[self.body].start = 0;
        while let Some(top) = stack.last_mut() {
            let (element, at, preserve, silent) = *top;
            top.1 += 1;
            let Some(&child) = self.elements[element].children.get(at) else {
                stack.pop();
                continue;
            };
            match child {
                Child::Element(e) => {
                    self.elements[e].start = self.chars.len();
                    let name = self.elements[e].name.as_str();
                    let preserve = preserve || PRESERVE.contains(&name);
                    let silent = silent || name == "script" || name == "style";
                    stack.push((e, 0, preserve, silent));
                }
                Child::Text(t) => {
                    let kept = !silent
                        && (preserve
                            || !is_blank(&self.texts[t].raw)
                            || self.keeps_blank(element, at));
                    let start = self.chars.len();
                    if kept {
                        self.chars.extend(collapse(&self.texts[t].raw, preserve));
                        self.order.push(t);
                    }
                    let text = &mut self.texts[t];
                    text.kept = kept;
                    text.start = start;
                    text.len = self.chars.len() - start;
                }
            }
        }
    }

    /// Where the element with this `id` starts.
    pub fn offset_of_id(&self, id: &str) -> Option<usize> {
        let element = self.elements.iter().find(|e| e.id.as_deref() == Some(id))?;
        Some(element.start)
    }

    /// Code points of the chapter's text.
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// `length` code points of the chapter's text from `offset`, white space collapsed to one
    /// space.
    pub fn text(&self, offset: usize, length: usize) -> String {
        let from = offset.min(self.chars.len());
        let to = offset.saturating_add(length).min(self.chars.len());
        let part: String = self.chars[from..to].iter().collect();
        collapse(&part, false).collect()
    }

    /// Where each of `sentences` is, as `(offset, length)`. They are pieces of the chapter's text
    /// in its order, cut by other code (`align`), which leaves out white space differently and
    /// what is not read aloud (note marks, page numbers, soft hyphens). `None` for one that is
    /// not found.
    pub fn find_sentences(&self, sentences: &[&str]) -> Vec<Option<(usize, usize)>> {
        crate::sentences::find(&self.chars, sentences)
    }

    /// How far into the chapter a place is, 0 to 1.
    pub fn progression(&self, offset: usize) -> f64 {
        if self.chars.is_empty() {
            return 0.0;
        }
        offset.min(self.chars.len()) as f64 / self.chars.len() as f64
    }

    /// The place at a `progression`.
    pub fn offset_at(&self, progression: f64) -> usize {
        if !progression.is_finite() {
            return 0;
        }
        (progression.clamp(0.0, 1.0) * self.chars.len() as f64).round() as usize
    }

    /// The start of the word a place is in.
    pub fn word_start(&self, offset: usize) -> usize {
        let mut at = offset.min(self.chars.len());
        let floor = at.saturating_sub(BEFORE_CHARS);
        while at > floor && at < self.chars.len() && !self.chars[at - 1].is_whitespace() {
            at -= 1;
        }
        at
    }

    /// The words before and after a place.
    pub fn around(&self, offset: usize) -> (String, String) {
        let at = offset.min(self.chars.len());
        let part = |from: usize, to: usize| -> String {
            let text: String = self.chars[from..to].iter().collect();
            // Two text nodes can each have a space where they meet.
            collapse(&text, false).collect()
        };
        (
            part(at.saturating_sub(BEFORE_CHARS), at),
            part(at, (at + AFTER_CHARS).min(self.chars.len())),
        )
    }

    /// The place where `after` follows `before`, white space ignored; of several such places the one
    /// whose words before fit best, then the nearest to `near`. `None` when the words are not there
    /// or are too few to say.
    pub fn find_text(&self, before: &str, after: &str, near: usize) -> Option<usize> {
        let squeeze = |s: &str| -> Vec<char> { s.chars().filter(|c| !c.is_whitespace()).collect() };
        let needle: String = squeeze(after).into_iter().take(40).collect();
        if needle.chars().count() < 8 {
            return None;
        }
        let before = squeeze(before);
        // The chapter without white space, and for each byte position where its character was.
        let mut text = String::new();
        let mut at: Vec<(usize, usize)> = Vec::new();
        for (i, c) in self.chars.iter().enumerate() {
            if !c.is_whitespace() {
                at.push((text.len(), i));
                text.push(*c);
            }
        }
        text.match_indices(&needle)
            .take(1000)
            .filter_map(|(byte, _)| {
                let n = at.binary_search_by_key(&byte, |(b, _)| *b).ok()?;
                let fit = before
                    .iter()
                    .rev()
                    .zip(at[..n].iter().rev())
                    .take_while(|(b, (_, i))| self.chars[*i] == **b)
                    .count();
                Some((fit, at[n].1))
            })
            .max_by_key(|(fit, i)| (*fit, usize::MAX - i.abs_diff(near)))
            .map(|(_, i)| i)
    }

    /// The element child of `parent` that a step names.
    fn child_named(&self, parent: usize, name: &str, index: usize) -> Option<usize> {
        self.elements[parent]
            .children
            .iter()
            .filter_map(|c| match c {
                Child::Element(e) if self.elements[*e].name == name => Some(*e),
                _ => None,
            })
            .nth(index - 1)
    }

    /// The text nodes crengine counts in an element.
    fn counted_texts(&self, element: usize) -> impl Iterator<Item = &Text> {
        self.elements[element]
            .children
            .iter()
            .filter_map(|c| match c {
                Child::Text(t) if self.texts[*t].kept => Some(&self.texts[*t]),
                _ => None,
            })
    }

    /// The place a pointer names. `None` when it is not there, or the count may not be ours.
    pub fn locate(&self, pointer: &XPointer) -> Option<usize> {
        let mut steps = pointer.steps.iter();
        if steps.next().is_none() {
            return Some(0);
        }
        let mut element = self.body;
        for (name, index) in steps {
            element = self.child_named(element, name, index.unwrap_or(1))?;
        }
        let Some((number, offset)) = pointer.text else {
            return Some(self.elements[element].start);
        };
        if self.elements[element].split {
            return None;
        }
        let mut texts = self.counted_texts(element);
        for _ in 1..number {
            if texts.next()?.len >= LONG_TEXT {
                return None;
            }
        }
        let text = texts.next()?;
        if offset > text.len || (text.len >= LONG_TEXT && offset >= LONG_TEXT) {
            return None;
        }
        Some(text.start + offset)
    }

    /// `name[i]` from the body down to `element`.
    fn path(&self, element: usize) -> String {
        let mut parts = Vec::new();
        let mut at = element;
        while at != self.body {
            let parent = self.elements[at].parent;
            let name = &self.elements[at].name;
            let index = self.elements[parent]
                .children
                .iter()
                .filter_map(|c| match c {
                    Child::Element(e) if self.elements[*e].name == *name => Some(*e),
                    _ => None,
                })
                .position(|e| e == at)
                .map_or(1, |i| i + 1);
            parts.push(format!("{name}[{index}]"));
            at = parent;
        }
        parts.push("body".to_owned());
        parts.reverse();
        parts.join("/")
    }

    /// The pointer to a place, in the chapter that is `fragment` of the spine (from 1). Where the
    /// count of text nodes may differ in KOReader, the pointer names the element only.
    pub fn xpointer(&self, fragment: usize, offset: usize) -> String {
        let root = format!("/body/DocFragment[{fragment}]");
        // The text the place is in: the first one that reaches beyond it and is more than blank.
        let words = |t: &&usize| {
            let text = &self.texts[**t];
            text.len > 0 && !is_blank(&text.raw)
        };
        let found = self
            .order
            .iter()
            .filter(words)
            .find(|t| self.texts[**t].start + self.texts[**t].len > offset)
            .or_else(|| self.order.iter().rev().find(words));
        let Some(&t) = found else {
            return format!("{root}.0");
        };
        let text = &self.texts[t];
        let within = offset.saturating_sub(text.start).min(text.len);
        let element = &self.elements[text.parent];
        let path = self.path(text.parent);
        let mut number = 0;
        let mut sure = !element.split && (text.len < LONG_TEXT || within < LONG_TEXT);
        for other in self.counted_texts(text.parent) {
            number += 1;
            if std::ptr::eq(other, text) {
                break;
            }
            sure &= other.len < LONG_TEXT;
        }
        if sure {
            format!("{root}/{path}/text()[{number}].{within}")
        } else {
            format!("{root}/{path}.0")
        }
    }

    /// The place an EPUB CFI (as the web reader writes them) points at, for a CFI of this chapter.
    /// The spine entry is [`cfi_spine_index`]'s business. `None` when the CFI does not fit the file,
    /// or the web reader would have counted the elements differently.
    pub fn locate_cfi(&self, cfi: &str) -> Option<usize> {
        if self.removed_by_web {
            return None;
        }
        let (_, path) = split_cfi(cfi)?;
        // A range is `parent,start,end`: its start is `parent` + `start`.
        let mut parts = Vec::new();
        let mut depth = 0;
        let mut from = 0;
        for (i, c) in path.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(&path[from..i]);
                    from = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&path[from..]);
        let start = match parts.as_slice() {
            [one] => (*one).to_owned(),
            [parent, start, _] => format!("{parent}{start}"),
            _ => return None,
        };
        if start.contains(['!', '^']) {
            return None;
        }

        let (steps, offset) = match start.rsplit_once(':') {
            Some((steps, tail)) => {
                let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
                (steps, Some(digits.parse::<usize>().ok()?))
            }
            None => (start.as_str(), None),
        };
        // The first step is from `html` into `body`.
        let root = self.elements[0].children.iter().find_map(|c| match c {
            Child::Element(e) => Some(*e),
            Child::Text(_) => None,
        })?;
        let mut element = root;
        let mut steps = steps.strip_prefix('/')?.split('/').peekable();
        let mut inside_body = false;
        while let Some(step) = steps.next() {
            if step.len() > 300 {
                return None;
            }
            let (number, id) = match step.split_once('[') {
                Some((n, rest)) => (n, Some(rest.strip_suffix(']')?)),
                None => (step, None),
            };
            let number: usize = number.parse().ok()?;
            let mut elements = self.elements[element]
                .children
                .iter()
                .filter_map(|c| match c {
                    Child::Element(e) => Some(*e),
                    Child::Text(_) => None,
                });
            if number % 2 == 0 {
                element = elements.nth((number / 2).checked_sub(1)?)?;
                if id.is_some_and(|id| self.elements[element].id.as_deref() != Some(id)) {
                    return None;
                }
                inside_body |= element == self.body;
            } else {
                if steps.peek().is_some() || !inside_body {
                    return None;
                }
                return self.in_chunk(element, number / 2, offset.unwrap_or(0));
            }
        }
        inside_body.then(|| self.elements[element].start)
    }

    /// The place `offset` UTF-16 units into the text that follows the `after`-th element child.
    fn in_chunk(&self, element: usize, after: usize, offset: usize) -> Option<usize> {
        let mut seen = 0;
        let mut left = offset;
        let mut last = None;
        for child in &self.elements[element].children {
            match child {
                Child::Element(e) => {
                    seen += 1;
                    if seen > after {
                        return last.or(Some(self.elements[*e].start)).filter(|_| left == 0);
                    }
                }
                Child::Text(t) if seen == after => {
                    let text = &self.texts[*t];
                    let mut units = 0;
                    let mut bytes = text.raw.len();
                    for (i, c) in text.raw.char_indices() {
                        if units >= left {
                            bytes = i;
                            break;
                        }
                        units += c.len_utf16();
                    }
                    if bytes < text.raw.len() || units == left {
                        let preserve = self.preserves(element);
                        let within = collapse(&text.raw[..bytes], preserve).count();
                        return Some(text.start + within.min(text.len));
                    }
                    left -= units;
                    last = Some(text.start + text.len);
                }
                Child::Text(_) => {}
            }
        }
        last.filter(|_| left == 0)
    }

    fn preserves(&self, mut element: usize) -> bool {
        while element != 0 {
            if PRESERVE.contains(&self.elements[element].name.as_str()) {
                return true;
            }
            element = self.elements[element].parent;
        }
        false
    }
}

/// `epubcfi(/6/4!/4/2:7)` into `("/6/4", "/4/2:7")`.
fn split_cfi(cfi: &str) -> Option<(&str, &str)> {
    if cfi.len() > MAX_POINTER_BYTES {
        return None;
    }
    cfi.strip_prefix("epubcfi(")?
        .strip_suffix(')')?
        .split_once('!')
}

/// The spine entry (from 0) a CFI of the web reader is in.
pub fn cfi_spine_index(cfi: &str) -> Option<usize> {
    let (package, _) = split_cfi(cfi)?;
    let step = package.strip_prefix("/6/")?;
    let number: usize = step.split('[').next()?.parse().ok()?;
    (number % 2 == 0).then(|| (number / 2).checked_sub(1))?
}

#[cfg(test)]
mod tests;
