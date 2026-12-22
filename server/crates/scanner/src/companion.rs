//! Companion files next to a book: `cover.jpg`/`cover.png`, `folder.jpg`, `metadata.opf`
//! (Calibre) and `desc.txt`.

use crate::model::{Companion, Metadata, Person, Series};
use crate::util::{classify_identifier, push_unique_identifier};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Looks for the companion files among the names in one folder. Cheap: only file names are
/// looked at, the files are read here only when they are small text (`metadata.opf`,
/// `desc.txt`).
pub fn find(files_in_folder: &[PathBuf]) -> (Companion, Vec<(PathBuf, String)>) {
    let mut c = Companion::default();
    let mut errors = Vec::new();
    // Preference order inside each group: the list order.
    let find_by = |names: &[&str]| -> Option<PathBuf> {
        names.iter().find_map(|want| {
            files_in_folder
                .iter()
                .find(|p| file_name_lower(p) == *want)
                .cloned()
        })
    };
    c.cover = find_by(&[
        "cover.jpg",
        "cover.jpeg",
        "cover.png",
        "folder.jpg",
        "folder.jpeg",
        "folder.png",
    ]);
    c.opf = find_by(&["metadata.opf"]);
    c.description_file = find_by(&["desc.txt"]);

    if let Some(opf) = &c.opf {
        match read_limited(opf) {
            Ok(text) => c.opf_metadata = Some(parse_opf(&text)),
            Err(e) => errors.push((opf.clone(), format!("cannot read metadata.opf: {e}"))),
        }
    }
    if let Some(desc) = &c.description_file {
        match read_limited(desc) {
            Ok(text) => c.description = Some(text.trim().to_string()).filter(|t| !t.is_empty()),
            Err(e) => errors.push((desc.clone(), format!("cannot read desc.txt: {e}"))),
        }
    }
    (c, errors)
}

/// MIME type for a cover file name.
pub fn cover_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        _ => "image/jpeg",
    }
}

fn file_name_lower(p: &Path) -> String {
    p.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Companion text files are small; refuse anything over 2 MB rather than load a mislabelled
/// huge file.
fn read_limited(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err(format!("file is too large ({} bytes)", meta.len()));
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .to_string())
}

static ELEMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    // <dc:title ...>text</dc:title>, also without the dc: prefix.
    Regex::new(r"(?s)<(?:dc:)?(title|creator|language|publisher|description|date|identifier)\b([^>]*)>(.*?)</(?:dc:)?(?:title|creator|language|publisher|description|date|identifier)>").unwrap()
});
static META_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)<meta\b([^>]*?)/?>"#).unwrap());

fn attr(attrs: &str, name: &str) -> Option<String> {
    // Matches name="..." or opf:name="..." (either quote style).
    let re = Regex::new(&format!(
        r#"(?:^|[\s:]){}\s*=\s*(?:"([^"]*)"|'([^']*)')"#,
        regex::escape(name)
    ))
    .ok()?;
    let c = re.captures(attrs)?;
    c.get(1)
        .or_else(|| c.get(2))
        .map(|m| decode_entities(m.as_str()))
}

/// Parses a Calibre-style `metadata.opf`. Never fails: unknown or broken input gives empty
/// fields.
pub fn parse_opf(xml: &str) -> Metadata {
    let mut m = Metadata::default();
    for cap in ELEMENT_RE.captures_iter(xml) {
        let value = text_of(&cap[3]);
        if value.is_empty() {
            continue;
        }
        let attrs = &cap[2];
        match &cap[1] {
            "title" => m.title.get_or_insert(value),
            "creator" => {
                m.authors.push(Person {
                    name: value,
                    role: attr(attrs, "role"),
                    sort_name: attr(attrs, "file-as").filter(|s| !s.trim().is_empty()),
                });
                continue;
            }
            "language" => m.language.get_or_insert(value),
            "publisher" => m.publisher.get_or_insert(value),
            "description" => m.description.get_or_insert(value),
            "date" => m.published.get_or_insert(value),
            "identifier" => {
                push_unique_identifier(
                    &mut m.identifiers,
                    classify_identifier(attr(attrs, "scheme").as_deref(), &value),
                );
                continue;
            }
            _ => continue,
        };
    }
    let (mut name, mut index) = (None, None);
    for cap in META_RE.captures_iter(xml) {
        let attrs = &cap[1];
        let (Some(n), Some(content)) = (attr(attrs, "name"), attr(attrs, "content")) else {
            continue;
        };
        match n.as_str() {
            "calibre:series" if !content.trim().is_empty() => {
                name = Some(content.trim().to_string())
            }
            "calibre:series_index" => {
                index = Some(content.trim().trim_end_matches(".0").to_string())
            }
            _ => {}
        }
    }
    m.series = name.map(|name| Series { name, index });
    m
}

fn text_of(raw: &str) -> String {
    let raw = raw.trim();
    let raw = raw
        .strip_prefix("<![CDATA[")
        .and_then(|r| r.strip_suffix("]]>"))
        .unwrap_or(raw);
    decode_entities(raw).trim().to_string()
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(end) = tail.find(';').filter(|e| *e <= 10) {
            let ent = &tail[1..end];
            let decoded = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => ent
                    .strip_prefix('#')
                    .and_then(|n| {
                        n.strip_prefix(['x', 'X']).map_or_else(
                            || n.parse::<u32>().ok(),
                            |h| u32::from_str_radix(h, 16).ok(),
                        )
                    })
                    .and_then(char::from_u32),
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::IdentifierKind;

    const OPF: &str = r#"<?xml version='1.0' encoding='utf-8'?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:identifier opf:scheme="ISBN">978-0-306-40615-7</dc:identifier>
    <dc:identifier opf:scheme="calibre">1234</dc:identifier>
    <dc:title>Equal Rites &amp; Other Matters</dc:title>
    <dc:creator opf:file-as="Pratchett, Terry" opf:role="aut">Terry Pratchett</dc:creator>
    <dc:creator>Second Author</dc:creator>
    <dc:publisher>Gollancz</dc:publisher>
    <dc:date>1987-01-01T00:00:00+00:00</dc:date>
    <dc:language>eng</dc:language>
    <dc:description><![CDATA[<p>A girl wizard.</p>]]></dc:description>
    <meta name="calibre:series" content="Discworld"/>
    <meta name="calibre:series_index" content="3.0"/>
  </metadata>
</package>"#;

    #[test]
    fn calibre_opf_is_parsed() {
        let m = parse_opf(OPF);
        assert_eq!(m.title.as_deref(), Some("Equal Rites & Other Matters"));
        assert_eq!(m.authors.len(), 2);
        assert_eq!(m.authors[0].name, "Terry Pratchett");
        assert_eq!(m.authors[0].sort_name.as_deref(), Some("Pratchett, Terry"));
        assert_eq!(m.authors[0].role.as_deref(), Some("aut"));
        assert_eq!(m.authors[1].role, None);
        assert_eq!(m.publisher.as_deref(), Some("Gollancz"));
        assert_eq!(m.language.as_deref(), Some("eng"));
        assert_eq!(m.description.as_deref(), Some("<p>A girl wizard.</p>"));
        assert_eq!(
            m.series,
            Some(Series {
                name: "Discworld".into(),
                index: Some("3".into())
            })
        );
        assert_eq!(m.identifiers[0].kind, IdentifierKind::Isbn13);
        assert_eq!(m.identifiers[0].value, "9780306406157");
    }

    #[test]
    fn broken_opf_gives_empty_metadata() {
        let m = parse_opf("<<<not xml at all");
        assert_eq!(m, Metadata::default());
    }

    #[test]
    fn entities_decode() {
        assert_eq!(
            decode_entities("a &amp; b &#233; &#xE9; &unknown; &"),
            "a & b é é &unknown; &"
        );
    }

    #[test]
    fn finds_companions_case_insensitively() {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<PathBuf> = [
            "Cover.JPG",
            "folder.png",
            "Metadata.OPF",
            "desc.txt",
            "book.epub",
        ]
        .iter()
        .map(|n| {
            let p = dir.path().join(n);
            fs::write(
                &p,
                if *n == "desc.txt" {
                    "  A description.\n"
                } else {
                    OPF
                },
            )
            .unwrap();
            p
        })
        .collect();
        let (c, errors) = find(&files);
        assert!(errors.is_empty());
        assert_eq!(
            c.cover.as_deref(),
            Some(files[0].as_path()),
            "cover.jpg wins over folder.png"
        );
        assert!(c.opf_metadata.is_some());
        assert_eq!(c.description.as_deref(), Some("A description."));
    }

    #[test]
    fn nothing_found_is_fine() {
        let (c, errors) = find(&[PathBuf::from("/x/book.epub")]);
        assert_eq!(c, Companion::default());
        assert!(errors.is_empty());
    }
}
