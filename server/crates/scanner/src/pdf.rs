//! PDF metadata via `lopdf`: Info dictionary title and author, page count.
//! Cover rendering is out of scope here.

use crate::isbn;
use crate::model::{Metadata, Person};
use crate::util::{catch_panic, classify_identifier, push_unique_identifier};
use std::path::Path;

/// Reads a PDF's Info dictionary and page count. A malformed file, or a panic inside lopdf, is
/// an `Err`.
pub fn read(path: &Path) -> Result<Metadata, String> {
    catch_panic("PDF parser", || read_inner(path))
}

fn read_inner(path: &Path) -> Result<Metadata, String> {
    let info = lopdf::Document::load_metadata(path).map_err(|e| format!("cannot read PDF: {e}"))?;
    let mut m = Metadata {
        title: clean(info.title),
        authors: clean(info.author)
            .map(|a| split_authors(&a))
            .unwrap_or_default()
            .into_iter()
            .map(Person::author)
            .collect(),
        page_count: Some(info.page_count).filter(|n| *n > 0),
        description: clean(info.subject),
        ..Metadata::default()
    };
    // Keywords and subject sometimes carry an ISBN.
    let text = [
        info.keywords.as_deref().unwrap_or(""),
        m.description.as_deref().unwrap_or(""),
    ]
    .join(" ");
    for found in isbn::find_isbns(&text) {
        push_unique_identifier(
            &mut m.identifiers,
            classify_identifier(Some("isbn"), &found),
        );
    }
    Ok(m)
}

fn clean(s: Option<String>) -> Option<String> {
    let s = s?;
    let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    // Word writes `Microsoft Word - file.docx` as the title when the author never set one.
    let t = t.strip_prefix("Microsoft Word - ").unwrap_or(t);
    let junk =
        t.is_empty() || t.eq_ignore_ascii_case("untitled") || t.eq_ignore_ascii_case("unknown");
    (!junk).then(|| t.to_string())
}

fn split_authors(s: &str) -> Vec<String> {
    s.split([';', '\n'])
        .flat_map(|p| p.split(" and "))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::make_pdf;

    #[test]
    fn reads_title_author_and_page_count() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        make_pdf(
            &p,
            3,
            Some("A Study in Scarlet"),
            Some("Arthur Conan Doyle"),
        );
        let m = read(&p).unwrap();
        assert_eq!(m.title.as_deref(), Some("A Study in Scarlet"));
        assert_eq!(m.authors, vec![Person::author("Arthur Conan Doyle")]);
        assert_eq!(m.page_count, Some(3));
    }

    #[test]
    fn missing_info_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        make_pdf(&p, 1, None, None);
        let m = read(&p).unwrap();
        assert_eq!(m.title, None);
        assert!(m.authors.is_empty());
        assert_eq!(m.page_count, Some(1));
    }

    #[test]
    fn several_authors_are_split() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        make_pdf(
            &p,
            1,
            Some("Good Omens"),
            Some("Neil Gaiman; Terry Pratchett"),
        );
        let m = read(&p).unwrap();
        assert_eq!(m.authors.len(), 2);
    }

    #[test]
    fn truncated_pdfs_do_not_panic() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.pdf");
        make_pdf(&good, 3, Some("T"), Some("A"));
        let bytes = std::fs::read(&good).unwrap();
        for cut in (0..bytes.len()).step_by(7) {
            let p = dir.path().join("cut.pdf");
            std::fs::write(&p, &bytes[..cut]).unwrap();
            let _ = read(&p); // Ok or Err, but it returns
        }
        // Whole-file garbage that starts like a PDF.
        let p = dir.path().join("garbage.pdf");
        std::fs::write(&p, b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 99999999 0 R >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF").unwrap();
        let _ = read(&p);
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("broken.pdf");
        std::fs::write(&p, b"this is not a pdf").unwrap();
        assert!(read(&p).is_err());
    }
}
