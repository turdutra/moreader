//! FictionBook 2 (`.fb2`, `.fb2.zip`) metadata and cover (ADR 0012).
//!
//! Only the `<description>` block is parsed as XML: an FB2 can be tens of MB of book text, and
//! the scanner needs the title page only. The cover is the `<binary>` the `<coverpage>` image
//! points at, base64 decoded (capped). Old files are often `windows-1251` or `koi8-r`: the
//! encoding named in the XML declaration is honoured.

use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use base64::Engine;
use regex::Regex;

use crate::limits::{MAX_COVER_BYTES, MAX_FB2_BYTES};
use crate::model::{CoverImage, Identifier, Metadata, Person, Series};
use crate::util::{catch_panic, classify_identifier, push_unique_identifier};

/// What was read from an FB2 file.
#[derive(Debug)]
pub struct Fb2Info {
    pub metadata: Metadata,
    pub cover: Option<CoverImage>,
}

/// The `<description>` block is far smaller than this in any real file.
const MAX_DESCRIPTION_BYTES: usize = 2 * 1024 * 1024;

static ENCODING_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*<\?xml[^>]*encoding\s*=\s*["']([^"']+)["']"#).expect("valid regex")
});
static BINARY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<binary\b([^>]*)>").expect("valid regex"));
static ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"([A-Za-z_:][\w:.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).expect("valid regex")
});

/// Read an `.fb2` file, or the first `.fb2` in a `.fb2.zip`. A malformed file, or a panic
/// inside a parser, is an `Err`.
pub fn read(path: &Path) -> Result<Fb2Info, String> {
    catch_panic("FB2 parser", || {
        let bytes = load(path)?;
        read_bytes(&bytes)
    })
}

/// The bytes of the FictionBook document, unzipped if the file is a zip.
fn load(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("cannot open the file: {e}"))?;
    let mut magic = [0u8; 4];
    let n = file
        .read(&mut magic)
        .map_err(|e| format!("cannot read the file: {e}"))?;
    drop(file);
    let file = std::fs::File::open(path).map_err(|e| format!("cannot open the file: {e}"))?;
    let mut bytes = Vec::new();
    if n == 4 && &magic == b"PK\x03\x04" {
        let mut zip =
            zip::ZipArchive::new(file).map_err(|e| format!("cannot read the zip: {e}"))?;
        let index = (0..zip.len())
            .find(|&i| {
                zip.by_index_raw(i)
                    .ok()
                    .and_then(|e| e.name().ok().map(|n| n.to_ascii_lowercase()))
                    .is_some_and(|n| n.ends_with(".fb2"))
            })
            .ok_or("the zip has no .fb2 file")?;
        let mut entry = zip
            .by_index(index)
            .map_err(|e| format!("cannot read the zip entry: {e}"))?;
        entry
            .by_ref()
            .take(MAX_FB2_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("cannot read the zip entry: {e}"))?;
    } else {
        file.take(MAX_FB2_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("cannot read the file: {e}"))?;
    }
    if bytes.len() as u64 > MAX_FB2_BYTES {
        return Err(format!("the FB2 is larger than {MAX_FB2_BYTES} bytes"));
    }
    Ok(bytes)
}

/// Decode the document to text, using the encoding of its XML declaration.
fn decode(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]);
    let label = ENCODING_RE
        .captures(&head)
        .map(|c| c[1].to_ascii_lowercase());
    let encoding = label
        .as_deref()
        .filter(|l| !matches!(*l, "utf-8" | "utf8"))
        .and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    encoding.decode(bytes).0.into_owned()
}

fn clean(text: &str) -> Option<String> {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!collapsed.is_empty()).then_some(collapsed)
}

fn child<'a, 'i>(node: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
    node.children()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}

fn child_text(node: roxmltree::Node<'_, '_>, name: &str) -> Option<String> {
    child(node, name).and_then(|n| clean(&all_text(n)))
}

fn all_text(node: roxmltree::Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect::<Vec<_>>()
        .join("")
}

fn person(node: roxmltree::Node<'_, '_>) -> Option<String> {
    let parts: Vec<String> = ["first-name", "middle-name", "last-name"]
        .iter()
        .filter_map(|n| child_text(node, n))
        .collect();
    if parts.is_empty() {
        child_text(node, "nickname")
    } else {
        Some(parts.join(" "))
    }
}

/// `sf_fantasy` becomes `Sf fantasy`.
fn genre_name(code: &str) -> String {
    let spaced = code.trim().replace('_', " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn read_bytes(bytes: &[u8]) -> Result<Fb2Info, String> {
    let text = decode(bytes);
    let start = text
        .find("<description")
        .ok_or("not a FictionBook file (no <description>)")?;
    let end = text[start..]
        .find("</description>")
        .map(|i| start + i + "</description>".len())
        .ok_or("the FictionBook <description> is not closed")?;
    if end - start > MAX_DESCRIPTION_BYTES {
        return Err("the FictionBook <description> is too large".into());
    }
    let fragment = format!(
        "<FictionBook xmlns:l=\"http://www.w3.org/1999/xlink\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\">{}</FictionBook>",
        &text[start..end]
    );
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 100_000,
        ..roxmltree::ParsingOptions::default()
    };
    let doc = roxmltree::Document::parse_with_options(&fragment, options)
        .map_err(|e| format!("the FictionBook description is not valid XML: {e}"))?;
    let description = child(doc.root_element(), "description").ok_or("no <description>")?;
    let info = child(description, "title-info").ok_or("no <title-info>")?;

    let mut m = Metadata {
        title: child_text(info, "book-title"),
        language: child_text(info, "lang"),
        published: child(info, "date").and_then(|d| {
            d.attribute("value")
                .map(str::to_owned)
                .or_else(|| clean(&all_text(d)))
        }),
        ..Metadata::default()
    };
    for author in info
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "author")
    {
        if let Some(name) = person(author) {
            m.authors.push(Person::author(name));
        }
    }
    for translator in info
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "translator")
    {
        if let Some(name) = person(translator) {
            m.authors.push(Person {
                name,
                role: Some("trl".into()),
                sort_name: None,
            });
        }
    }
    if let Some(annotation) = child(info, "annotation") {
        let paragraphs: Vec<String> = annotation
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "p")
            .filter_map(|p| clean(&all_text(p)))
            .collect();
        m.description = if paragraphs.is_empty() {
            clean(&all_text(annotation))
        } else {
            Some(paragraphs.join("\n\n"))
        };
    }
    for genre in info
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "genre")
    {
        if let Some(code) = clean(&all_text(genre)) {
            let name = genre_name(&code);
            if !name.is_empty() && !m.genres.iter().any(|g| g.eq_ignore_ascii_case(&name)) {
                m.genres.push(name);
            }
        }
    }
    if let Some(seq) = child(info, "sequence")
        && let Some(name) = seq.attribute("name").and_then(clean)
    {
        m.series = Some(Series {
            name,
            index: seq
                .attribute("number")
                .and_then(clean)
                .filter(|n| n.parse::<f64>().is_ok()),
        });
    }
    if let Some(publish) = child(description, "publish-info") {
        m.publisher = child_text(publish, "publisher");
        if let Some(isbn) = child_text(publish, "isbn") {
            let id: Identifier = classify_identifier(Some("isbn"), &isbn);
            push_unique_identifier(&mut m.identifiers, id);
        }
        if m.published.is_none() {
            m.published = child_text(publish, "year");
        }
    }

    let cover = child(info, "coverpage")
        .and_then(|c| {
            c.descendants()
                .find(|n| n.is_element() && n.tag_name().name() == "image")
        })
        .and_then(|image| {
            image
                .attributes()
                .find(|a| a.name() == "href")
                .map(|a| a.value().trim_start_matches('#').to_owned())
        })
        .and_then(|id| binary(&text, &id));
    Ok(Fb2Info { metadata: m, cover })
}

/// The decoded `<binary id="...">` of the document, if it is an image of reasonable size.
fn binary(text: &str, id: &str) -> Option<CoverImage> {
    for tag in BINARY_RE.captures_iter(text) {
        let attrs = tag.get(1)?.as_str();
        let mut found_id = None;
        let mut content_type = None;
        for a in ATTR_RE.captures_iter(attrs) {
            let value = a.get(2).or(a.get(3)).map(|m| m.as_str());
            match &a[1] {
                "id" => found_id = value,
                "content-type" => content_type = value,
                _ => {}
            }
        }
        if found_id != Some(id) {
            continue;
        }
        let body_start = tag.get(0)?.end();
        let body_end = text[body_start..].find("</binary>")? + body_start;
        let encoded: String = text[body_start..body_end]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if encoded.len() as u64 > MAX_COVER_BYTES * 4 / 3 + 8 {
            return None;
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded.as_bytes())
            .ok()?;
        let mime = match content_type.map(str::to_ascii_lowercase).as_deref() {
            Some("image/jpeg" | "image/jpg") => "image/jpeg",
            Some("image/png") => "image/png",
            Some("image/gif") => "image/gif",
            Some("image/webp") => "image/webp",
            _ => return None,
        };
        return (!bytes.is_empty() && bytes.len() as u64 <= MAX_COVER_BYTES).then(|| CoverImage {
            mime: mime.to_owned(),
            bytes,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::IdentifierKind;
    use crate::testutil::{PNG, write_zip};

    fn doc(encoding: &str, cover_id: &str, body_extra: &str) -> String {
        format!(
            r##"<?xml version="1.0" encoding="{encoding}"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description>
 <title-info>
  <genre>sf_fantasy</genre><genre>adventure</genre><genre>sf_fantasy</genre>
  <author><first-name>Ursula</first-name><middle-name>K.</middle-name><last-name>Le Guin</last-name></author>
  <author><nickname>Anon</nickname></author>
  <book-title>A Wizard of Earthsea</book-title>
  <annotation><p>A young mage.</p><p>An island world.</p></annotation>
  <date value="1968-09-01">1968</date>
  <coverpage><image l:href="#{cover_id}"/></coverpage>
  <lang>en</lang>
  <translator><first-name>Tom</first-name><last-name>Translator</last-name></translator>
  <sequence name="Earthsea" number="1"/>
 </title-info>
 <src-title-info><book-title>Original</book-title></src-title-info>
 <publish-info><publisher>Parnassus</publisher><isbn>978-0-306-40615-7</isbn><year>1968</year></publish-info>
</description>
<body><section><p>Text.</p></section></body>
<binary id="cover.png" content-type="image/png">{png}</binary>
{body_extra}
</FictionBook>"##,
            png = base64::engine::general_purpose::STANDARD.encode(PNG),
        )
    }

    #[test]
    fn title_page_and_cover_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("earthsea.fb2");
        std::fs::write(&path, doc("utf-8", "cover.png", "")).unwrap();
        let info = read(&path).unwrap();
        let m = info.metadata;
        assert_eq!(m.title.as_deref(), Some("A Wizard of Earthsea"));
        assert_eq!(
            m.authors,
            [
                Person::author("Ursula K. Le Guin"),
                Person::author("Anon"),
                Person {
                    name: "Tom Translator".into(),
                    role: Some("trl".into()),
                    sort_name: None
                }
            ]
        );
        assert_eq!(
            m.description.as_deref(),
            Some("A young mage.\n\nAn island world.")
        );
        assert_eq!(m.language.as_deref(), Some("en"));
        assert_eq!(m.published.as_deref(), Some("1968-09-01"));
        assert_eq!(m.publisher.as_deref(), Some("Parnassus"));
        assert_eq!(m.genres, ["Sf fantasy", "Adventure"]);
        assert_eq!(
            m.series,
            Some(Series {
                name: "Earthsea".into(),
                index: Some("1".into())
            })
        );
        assert_eq!(m.identifiers[0].kind, IdentifierKind::Isbn13);
        assert_eq!(m.identifiers[0].value, "9780306406157");
        let cover = info.cover.unwrap();
        assert_eq!(cover.mime, "image/png");
        assert_eq!(cover.bytes, PNG);
    }

    #[test]
    fn a_zipped_fb2_is_read_too() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("book.fb2.zip");
        let xml = doc("utf-8", "cover.png", "");
        write_zip(&path, &[("readme.txt", b"x"), ("book.fb2", xml.as_bytes())]);
        let info = read(&path).unwrap();
        assert_eq!(info.metadata.title.as_deref(), Some("A Wizard of Earthsea"));
        assert!(info.cover.is_some());
        let empty = dir.path().join("none.fb2.zip");
        write_zip(&empty, &[("readme.txt", b"x")]);
        assert!(read(&empty).unwrap_err().contains("no .fb2"));
    }

    #[test]
    fn old_cyrillic_encodings_are_decoded() {
        let xml = r#"<?xml version="1.0" encoding="windows-1251"?>
<FictionBook><description><title-info><book-title>Война и мир</book-title>
<author><first-name>Лев</first-name><last-name>Толстой</last-name></author><lang>ru</lang></title-info></description></FictionBook>"#;
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(xml);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("war.fb2");
        std::fs::write(&path, &*bytes).unwrap();
        let m = read(&path).unwrap().metadata;
        assert_eq!(m.title.as_deref(), Some("Война и мир"));
        assert_eq!(m.authors, [Person::author("Лев Толстой")]);
        assert_eq!(m.language.as_deref(), Some("ru"));
    }

    #[test]
    fn a_missing_or_broken_cover_is_just_no_cover() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.fb2");
        std::fs::write(&path, doc("utf-8", "nothere.png", "")).unwrap();
        let info = read(&path).unwrap();
        assert!(info.cover.is_none());
        assert_eq!(info.metadata.title.as_deref(), Some("A Wizard of Earthsea"));
        let broken = doc("utf-8", "cover.png", "").replace(
            &base64::engine::general_purpose::STANDARD.encode(PNG),
            "@@@not base64@@@",
        );
        std::fs::write(&path, broken).unwrap();
        assert!(read(&path).unwrap().cover.is_none());
    }

    #[test]
    fn bad_files_are_errors_not_panics() {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [
            ("empty.fb2", &b""[..]),
            ("text.fb2", b"just some text"),
            ("open.fb2", b"<FictionBook><description><title-info>"),
            ("nodesc.fb2", b"<FictionBook><body/></FictionBook>"),
            ("dtd.fb2", b"<FictionBook><description><!DOCTYPE x [<!ENTITY a 'b'>]></description></FictionBook>"),
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            assert!(read(&path).is_err(), "{name}");
        }
        let notzip = dir.path().join("bad.fb2.zip");
        std::fs::write(&notzip, b"PK\x03\x04garbage").unwrap();
        assert!(read(&notzip).is_err());
    }
}
