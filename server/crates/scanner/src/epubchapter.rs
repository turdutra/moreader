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
        (!items.is_empty()).then_some(Spine { items })
    }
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
