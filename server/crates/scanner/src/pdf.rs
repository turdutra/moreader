//! PDF metadata: Info dictionary title and author, page count. `lopdf` reads ordinary files;
//! it loads the whole file, so one above a size limit is read from its end instead
//! (`pdf_tail`). Cover rendering is out of scope here.

use crate::isbn;
use crate::limits::DEFAULT_PDF_MAX_BYTES;
use crate::model::{Metadata, Person};
use crate::pdf_tail;
use crate::util::{catch_panic, classify_identifier, push_unique_identifier};
use std::fmt;
use std::path::Path;

#[derive(Debug)]
pub enum Error {
    /// The file could not be read or parsed.
    Unreadable(String),
    /// Above the size limit, and reading only its end did not work.
    TooLarge(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(m) | Self::TooLarge(m) => f.write_str(m),
        }
    }
}

/// Reads a PDF's Info dictionary and page count, with the default size limit
/// ([`DEFAULT_PDF_MAX_BYTES`]). A malformed file, or a panic inside the parser, is an `Err`.
pub fn read(path: &Path) -> Result<Metadata, Error> {
    read_with(path, DEFAULT_PDF_MAX_BYTES)
}

/// [`read`]; a file of more than `max_bytes` is not loaded into memory.
pub fn read_with(path: &Path, max_bytes: u64) -> Result<Metadata, Error> {
    let len = std::fs::metadata(path)
        .map_err(|e| Error::Unreadable(format!("cannot read PDF: {e}")))?
        .len();
    if len <= max_bytes {
        return catch_panic("PDF parser", || read_whole(path)).map_err(Error::Unreadable);
    }
    catch_panic("PDF parser", || pdf_tail::read(path))
        .map(|info| {
            metadata(
                info.title,
                info.author,
                info.subject,
                info.keywords,
                info.page_count,
            )
        })
        .map_err(|e| {
            Error::TooLarge(format!(
                "too large to inspect: {} MiB is above the {} MiB limit, and reading its end \
                 failed: {e}",
                len >> 20,
                max_bytes >> 20
            ))
        })
}

fn read_whole(path: &Path) -> Result<Metadata, String> {
    let info = lopdf::Document::load_metadata(path).map_err(|e| format!("cannot read PDF: {e}"))?;
    Ok(metadata(
        info.title,
        info.author,
        info.subject,
        info.keywords,
        info.page_count,
    ))
}

fn metadata(
    title: Option<String>,
    author: Option<String>,
    subject: Option<String>,
    keywords: Option<String>,
    page_count: u32,
) -> Metadata {
    let mut m = Metadata {
        title: clean(title),
        authors: clean(author)
            .map(|a| split_authors(&a))
            .unwrap_or_default()
            .into_iter()
            .map(Person::author)
            .collect(),
        page_count: Some(page_count).filter(|n| *n > 0),
        description: clean(subject),
        ..Metadata::default()
    };
    // Keywords and subject sometimes carry an ISBN.
    let text = [
        keywords.as_deref().unwrap_or(""),
        m.description.as_deref().unwrap_or(""),
    ]
    .join(" ");
    for found in isbn::find_isbns(&text) {
        push_unique_identifier(
            &mut m.identifiers,
            classify_identifier(Some("isbn"), &found),
        );
    }
    m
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
    fn above_the_limit_only_the_end_is_read_and_gives_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        make_pdf(
            &p,
            7,
            Some("Good Omens"),
            Some("Neil Gaiman; Terry Pratchett"),
        );
        assert_eq!(read_with(&p, 0).unwrap(), read(&p).unwrap());
    }

    #[test]
    fn a_big_file_that_cannot_be_followed_is_too_large_to_inspect() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        std::fs::write(&p, vec![b'x'; 5000]).unwrap();
        assert!(matches!(read_with(&p, 4000), Err(Error::TooLarge(_))));
        assert!(matches!(read_with(&p, 6000), Err(Error::Unreadable(_))));
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("broken.pdf");
        std::fs::write(&p, b"this is not a pdf").unwrap();
        assert!(read(&p).is_err());
    }
}
