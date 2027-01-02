//! One chapter of an EPUB at a time: the spine from the package document, with the size of each
//! entry, and the text of one entry. For KOReader's places (ADR 0011), where reading the whole book
//! would be too slow for a sync.
//!
//! Only `META-INF/container.xml`, the package document and the asked chapter are decompressed, each
//! under a cap on the bytes actually produced. Nothing here recurses, so a deeply nested file cannot
//! overflow the stack. Anything that is not as expected is `None`.

use std::fs::File;
use std::io::{BufReader, Read};

use percent_encoding::percent_decode_str;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use zip::ZipArchive;

use crate::limits::{MAX_ARCHIVE_ENTRIES, MAX_EPUB_CHAPTER_BYTES, MAX_EPUB_OPF_BYTES};

/// Most entries of a spine.
const MAX_SPINE: usize = 10_000;

/// One entry of the spine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineItem {
    /// The file in the zip, decoded (`OEBPS/ch 2.xhtml`): what the web reader and the app call the
    /// `href` of a locator. Empty when the package names no such item.
    pub path: String,
    /// Uncompressed, as the zip directory says; 0 when the file is not there.
    pub size: u64,
    pub linear: bool,
    /// Declared as XHTML or HTML.
    pub markup: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spine {
    pub items: Vec<SpineItem>,
    /// The table of contents: the EPUB 3 navigation document and the EPUB 2 NCX.
    pub nav: Option<String>,
    pub ncx: Option<String>,
}

impl Spine {
    /// The weight of an entry in the place of the whole book, as the web reader counts it
    /// (`SectionProgress` of foliate-js): its uncompressed size, nothing for `linear="no"`.
    fn weight(item: &SpineItem) -> u64 {
        if item.linear { item.size } else { 0 }
    }

    /// How far into the whole book the place `progression` of entry `index` is, 0 to 1.
    pub fn total_progression(&self, index: usize, progression: f64) -> Option<f64> {
        let item = self.items.get(index)?;
        let total: u64 = self.items.iter().map(Self::weight).sum();
        if total == 0 {
            return None;
        }
        let before: u64 = self.items[..index].iter().map(Self::weight).sum();
        let within = progression.clamp(0.0, 1.0) * Self::weight(item) as f64;
        Some(((before as f64 + within) / total as f64).clamp(0.0, 1.0))
    }

    /// The entry a locator's `href` names.
    pub fn index_of(&self, href: &str) -> Option<usize> {
        if href.is_empty() {
            return None;
        }
        let exact = self.items.iter().position(|i| i.path == href);
        exact.or_else(|| {
            let wanted = join("", href)?;
            self.items.iter().position(|i| i.path == wanted)
        })
    }
}

/// `href` (a URL path, relative to the folder of `base`) as a decoded path from the zip's root.
fn join(base: &str, href: &str) -> Option<String> {
    let href = href.split(['#', '?']).next()?;
    let decoded = percent_decode_str(href).decode_utf8().ok()?;
    let mut parts: Vec<&str> = match base.rsplit_once('/') {
        Some((folder, _)) if !decoded.starts_with('/') => folder.split('/').collect(),
        _ => Vec::new(),
    };
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    element
        .attributes()
        .with_checks(false)
        .map_while(Result::ok)
        .find(|a| a.key.as_ref() == name)
        .and_then(|a| {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
}

/// An open EPUB.
pub struct EpubZip(ZipArchive<BufReader<File>>);

impl EpubZip {
    pub fn open(file: File) -> Option<Self> {
        let zip = ZipArchive::new(BufReader::new(file)).ok()?;
        (zip.len() <= MAX_ARCHIVE_ENTRIES).then_some(Self(zip))
    }

    /// The text of the file `name`, at most `cap` bytes, decoded (UTF-8, or UTF-16 with its mark).
    fn text(&mut self, name: &str, cap: u64) -> Option<String> {
        let mut bytes = Vec::new();
        let entry = self.0.by_name(name).ok()?;
        entry.take(cap + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > cap {
            return None;
        }
        match encoding_rs::Encoding::for_bom(&bytes) {
            Some((encoding, _)) => {
                let (text, _, broken) = encoding.decode(&bytes);
                (!broken).then(|| text.into_owned())
            }
            None => String::from_utf8(bytes).ok(),
        }
    }

    /// The chapter of a spine entry.
    pub fn chapter(&mut self, item: &SpineItem) -> Option<String> {
        self.text(&item.path, MAX_EPUB_CHAPTER_BYTES)
    }

    fn size(&mut self, name: &str) -> u64 {
        let Some(index) = self.0.index_for_name(name) else {
            return 0;
        };
        self.0.by_index_raw(index).map_or(0, |entry| entry.size())
    }

    /// The spine of the package document the container names first.
    pub fn spine(&mut self) -> Option<Spine> {
        let container = self.text("META-INF/container.xml", MAX_EPUB_OPF_BYTES)?;
        let mut reader = Reader::from_str(&container);
        let package = loop {
            match reader.read_event().ok()? {
                Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "rootfile" => {
                    break attribute(&e, "full-path")?;
                }
                Event::Eof => return None,
                _ => {}
            }
        };
        let opf = self.text(&package, MAX_EPUB_OPF_BYTES)?;
        let mut reader = Reader::from_str(&opf);
        // id -> (path, markup)
        let mut manifest = std::collections::HashMap::new();
        let (mut nav, mut ncx) = (None, None);
        // (idref, linear)
        let mut spine: Vec<(String, bool)> = Vec::new();
        loop {
            match reader.read_event().ok()? {
                Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                    "item" => {
                        if let (Some(id), Some(href)) = (attribute(&e, "id"), attribute(&e, "href"))
                        {
                            let markup = attribute(&e, "media-type")
                                .is_some_and(|t| t == "application/xhtml+xml" || t == "text/html");
                            if let Some(path) = join(&package, &href) {
                                if attribute(&e, "properties")
                                    .is_some_and(|p| p.split_ascii_whitespace().any(|p| p == "nav"))
                                {
                                    nav = Some(path.clone());
                                }
                                if attribute(&e, "media-type")
                                    .is_some_and(|t| t == "application/x-dtbncx+xml")
                                {
                                    ncx = Some(path.clone());
                                }
                                manifest.entry(id).or_insert((path, markup));
                            }
                        }
                    }
                    "itemref" => {
                        if spine.len() >= MAX_SPINE {
                            return None;
                        }
                        let idref = attribute(&e, "idref").unwrap_or_default();
                        spine.push((idref, attribute(&e, "linear").as_deref() != Some("no")));
                    }
                    _ => {}
                },
                Event::Eof => break,
                _ => {}
            }
        }
        let items = spine
            .into_iter()
            .map(|(idref, linear)| {
                let (path, markup) = manifest.get(&idref).cloned().unwrap_or_default();
                let size = self.size(&path);
                SpineItem {
                    path,
                    size,
                    linear,
                    markup,
                }
            })
            .collect::<Vec<_>>();
        (!items.is_empty()).then_some(Spine { items, nav, ncx })
    }

    /// The entries of the table of contents, in its order, flat, each with its depth. The
    /// navigation document of EPUB 3, else the NCX; empty when there is neither or it cannot be
    /// read. Entries that name no file of the spine are left out.
    pub fn contents(&mut self, spine: &Spine) -> Vec<TocLink> {
        if let Some(nav) = &spine.nav
            && let Some(text) = self.text(nav, MAX_EPUB_OPF_BYTES)
        {
            let found = nav_links(&text, nav, spine);
            if !found.is_empty() {
                return found;
            }
        }
        if let Some(ncx) = &spine.ncx
            && let Some(text) = self.text(ncx, MAX_EPUB_OPF_BYTES)
        {
            return ncx_links(&text, ncx, spine);
        }
        Vec::new()
    }
}

/// Most entries of a table of contents that are read, and characters of one title.
const MAX_TOC: usize = 5_000;
const MAX_TOC_TITLE: usize = 300;

/// An entry of the table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocLink {
    pub title: String,
    /// Entry of the spine, from 0.
    pub file: usize,
    /// The id of the element it points at, when it names one.
    pub fragment: Option<String>,
    /// 0 for the outermost entries.
    pub depth: usize,
}

fn link(spine: &Spine, base: &str, href: &str, title: &str, depth: usize) -> Option<TocLink> {
    let path = if href.starts_with('#') {
        base.to_owned()
    } else {
        join(base, href)?
    };
    let file = spine.items.iter().position(|i| i.path == path)?;
    let fragment = href.split_once('#').and_then(|(_, f)| {
        let decoded = percent_decode_str(f).decode_utf8().ok()?;
        (!decoded.is_empty()).then(|| decoded.into_owned())
    });
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(TocLink {
        title: title.chars().take(MAX_TOC_TITLE).collect(),
        file,
        fragment,
        depth,
    })
}

/// Text of a title as it is gathered: characters and references.
fn gather(title: &mut String, event: &Event<'_>) {
    match event {
        Event::Text(t) => title.push_str(&t.xml10_content()),
        Event::GeneralRef(r) => {
            if let Ok(Some(c)) = r.resolve_char_ref() {
                title.push(c);
            } else {
                let name: &str = r;
                let known = quick_xml::escape::resolve_predefined_entity(name)
                    .or_else(|| quick_xml::escape::resolve_html5_entity(name));
                title.push_str(known.unwrap_or(" "));
            }
        }
        _ => {}
    }
}

/// The links of `<nav epub:type="toc">`, their depth by the lists around them.
fn nav_links(text: &str, base: &str, spine: &Spine) -> Vec<TocLink> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_end_names = false;
    let mut out = Vec::new();
    let (mut in_toc, mut lists) = (false, 0usize);
    let mut open: Option<(String, String)> = None;
    while let Ok(event) = reader.read_event() {
        match &event {
            Event::Start(e) => match e.local_name().as_ref() {
                "nav" => {
                    in_toc = attribute(e, "epub:type")
                        .or_else(|| attribute(e, "type"))
                        .is_some_and(|t| t.split_ascii_whitespace().any(|t| t == "toc"));
                }
                "ol" if in_toc => lists += 1,
                "a" if in_toc => {
                    open = attribute(e, "href").map(|href| (href, String::new()));
                }
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "nav" if in_toc => break,
                "ol" if in_toc => lists = lists.saturating_sub(1),
                "a" => {
                    if let Some((href, title)) = open.take()
                        && out.len() < MAX_TOC
                    {
                        out.extend(link(spine, base, &href, &title, lists.saturating_sub(1)));
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            other => {
                if let Some((_, title)) = &mut open {
                    gather(title, other);
                }
            }
        }
    }
    out
}

/// The `navPoint`s of an NCX.
fn ncx_links(text: &str, base: &str, spine: &Spine) -> Vec<TocLink> {
    let mut reader = Reader::from_str(text);
    let mut out = Vec::new();
    let (mut depth, mut labelling) = (0usize, false);
    let mut title = String::new();
    while let Ok(event) = reader.read_event() {
        match &event {
            Event::Start(e) => match e.local_name().as_ref() {
                "navPoint" => {
                    depth += 1;
                    title.clear();
                }
                "navLabel" => labelling = true,
                _ => {}
            },
            Event::Empty(e) if e.local_name().as_ref() == "content" && depth > 0 => {
                if let Some(href) = attribute(e, "src")
                    && out.len() < MAX_TOC
                {
                    out.extend(link(spine, base, &href, &title, depth - 1));
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "navPoint" => depth = depth.saturating_sub(1),
                "navLabel" => labelling = false,
                _ => {}
            },
            Event::Eof => break,
            other => {
                if labelling {
                    gather(&mut title, other);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::write_zip;

    const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

    fn open(dir: &std::path::Path, entries: &[(&str, &[u8])]) -> Option<EpubZip> {
        let path = dir.join("b.epub");
        write_zip(&path, entries);
        EpubZip::open(File::open(path).unwrap())
    }

    #[test]
    fn the_spine_and_one_chapter() {
        let dir = tempfile::tempdir().unwrap();
        let opf = r#"<?xml version="1.0"?><opf:package xmlns:opf="http://www.idpf.org/2007/opf">
<opf:manifest>
 <opf:item id="cover" href="cover.xhtml" media-type="application/xhtml+xml"/>
 <opf:item id="a" href="text/ch%201.xhtml" media-type="application/xhtml+xml"/>
 <opf:item id="n" href="../notes.xhtml" media-type="application/xhtml+xml"/>
 <opf:item id="s" href="pic.svg" media-type="image/svg+xml"/>
</opf:manifest>
<opf:spine>
 <opf:itemref idref="cover"/><opf:itemref idref="a"/><opf:itemref idref="n" linear="no"/>
 <opf:itemref idref="s"/><opf:itemref idref="gone"/>
</opf:spine></opf:package>"#;
        let utf16: Vec<u8> = std::iter::once(0xfeff)
            .chain("<html/>".encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut book = open(
            dir.path(),
            &[
                ("META-INF/container.xml", CONTAINER.as_bytes()),
                ("OEBPS/content.opf", opf.as_bytes()),
                ("OEBPS/cover.xhtml", &[b'c'; 100]),
                ("OEBPS/text/ch 1.xhtml", &[b'a'; 300]),
                ("notes.xhtml", &utf16),
            ],
        )
        .unwrap();
        let spine = book.spine().unwrap();
        let paths: Vec<_> = spine.items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "OEBPS/cover.xhtml",
                "OEBPS/text/ch 1.xhtml",
                "notes.xhtml",
                "OEBPS/pic.svg",
                ""
            ]
        );
        assert_eq!(spine.items[1].size, 300);
        assert!(!spine.items[2].linear && spine.items[2].markup);
        assert!(!spine.items[3].markup);
        // 100 + 300 bytes count; the notes do not.
        assert_eq!(spine.total_progression(1, 0.5), Some(0.625));
        assert_eq!(spine.total_progression(2, 0.5), Some(1.0));
        assert_eq!(spine.total_progression(9, 0.5), None);
        assert_eq!(spine.index_of("OEBPS/text/ch 1.xhtml"), Some(1));
        assert_eq!(spine.index_of("OEBPS/text/ch%201.xhtml#p3"), Some(1));
        assert_eq!(spine.index_of("/OEBPS/cover.xhtml"), Some(0));
        assert_eq!(spine.index_of("../../x"), None);
        assert_eq!(spine.index_of(""), None);
        assert_eq!(book.chapter(&spine.items[2]).as_deref(), Some("<html/>"));
        assert_eq!(book.chapter(&spine.items[4]), None);
    }

    #[test]
    fn the_contents_of_either_kind() {
        let dir = tempfile::tempdir().unwrap();
        let opf = r#"<package><manifest>
 <item id="a" href="text/a.xhtml" media-type="application/xhtml+xml"/>
 <item id="b" href="text/b.xhtml" media-type="application/xhtml+xml"/>
 <item id="nav" href="text/nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
 <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
</manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
        let nav = r##"<html xmlns:epub="http://www.idpf.org/2007/ops"><body>
<nav epub:type="landmarks"><ol><li><a href="a.xhtml">Start</a></li></ol></nav>
<nav epub:type="toc"><ol><li><a href="a.xhtml">Part&#160;One</a>
 <ol><li><a href="b.xhtml#c%202"><span>Chapter</span> 2 &amp; more</a></li></ol></li>
 <li><a href="gone.xhtml">Gone</a></li></ol></nav></body></html>"##;
        let ncx = r#"<ncx><navMap><navPoint><navLabel><text>One</text></navLabel>
<content src="text/a.xhtml"/><navPoint><navLabel><text>Two</text></navLabel>
<content src="text/b.xhtml#x"/></navPoint></navPoint></navMap></ncx>"#;
        let entries: [(&str, &[u8]); 5] = [
            ("META-INF/container.xml", CONTAINER.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/text/a.xhtml", b"<html/>"),
            ("OEBPS/text/b.xhtml", b"<html/>"),
            ("OEBPS/text/nav.xhtml", nav.as_bytes()),
        ];
        let link = |title: &str, file, fragment: Option<&str>, depth| TocLink {
            title: title.into(),
            file,
            fragment: fragment.map(Into::into),
            depth,
        };
        let mut book = open(dir.path(), &entries).unwrap();
        let spine = book.spine().unwrap();
        assert_eq!(
            book.contents(&spine),
            [
                link("Part One", 0, None, 0),
                link("Chapter 2 & more", 1, Some("c 2"), 1)
            ]
        );
        let mut with_ncx = entries.to_vec();
        with_ncx[4] = ("OEBPS/toc.ncx", ncx.as_bytes());
        let mut book = open(dir.path(), &with_ncx).unwrap();
        let spine = book.spine().unwrap();
        assert_eq!(
            book.contents(&spine),
            [link("One", 0, None, 0), link("Two", 1, Some("x"), 1)]
        );
    }

    #[test]
    fn what_is_not_an_epub_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        std::fs::write(&path, b"not a zip").unwrap();
        assert!(EpubZip::open(File::open(&path).unwrap()).is_none());
        let deep = format!("{}{}", "<a>".repeat(100_000), "</a>".repeat(100_000));
        for opf in ["", "<package/>", "<<<>", deep.as_str()] {
            let mut book = open(
                dir.path(),
                &[
                    ("META-INF/container.xml", CONTAINER.as_bytes()),
                    ("OEBPS/content.opf", opf.as_bytes()),
                ],
            )
            .unwrap();
            assert_eq!(book.spine(), None);
        }
        // A chapter above the cap, whatever the directory says.
        let big = vec![b' '; MAX_EPUB_CHAPTER_BYTES as usize + 1];
        let mut book = open(dir.path(), &[("c.xhtml", &big)]).unwrap();
        let item = SpineItem {
            path: "c.xhtml".into(),
            size: 1,
            linear: true,
            markup: true,
        };
        assert_eq!(book.chapter(&item), None);
        assert_eq!(book.spine(), None);
    }
}
