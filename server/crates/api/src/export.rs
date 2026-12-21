//! The Markdown export of a book's highlights and bookmarks (ADR 0020):
//! `GET /api/v1/works/{id}/annotations/export.md`.
//!
//! Everything that goes into the document (the text of the book, the titles, the user's notes) is
//! written as **plain text**: Markdown-significant characters are escaped, and anything that looks
//! like a web or mail address is put in a code span, so a quote cannot make a link, an image, HTML,
//! a heading or anything else in whatever opens the file.

use std::fmt::Write as _;

use axum::extract::State;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use db::annotations::{self, AnnotationWithWork};
use db::dates::date_of_unix;
use db::{ContributorRole, ItemKind};
use serde_json::Value;

use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::serve::content_disposition;
use crate::session::AuthUser;
use crate::state::AppState;

/// Your highlights and bookmarks of a book as a Markdown file: title, authors, then per chapter
/// the quotes with their notes and dates; audiobook bookmarks as `h:mm:ss`.
#[utoipa::path(
    get, path = "/api/v1/works/{id}/annotations/export.md", operation_id = "export_work_annotations", tag = "annotations",
    security(("bearer" = []), ("cookie" = [])),
    params(("id" = i64, Path, description = "Work id")),
    responses(
        (status = 200, description = "A UTF-8 Markdown document, as an attachment", body = String, content_type = "text/markdown"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "No such work", body = ErrorBody),
    )
)]
pub(crate) async fn export(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(work_id): ApiPath<i64>,
) -> Result<Response, ApiError> {
    crate::access::require_work(&state, &user.access, work_id).await?;
    let work = db::works::get(&state.db, work_id)
        .await?
        .ok_or_else(crate::access::no_such_work)?;
    let rows = annotations::of_work(&state.db, &user.access, work_id).await?;
    let authors: Vec<&str> = work
        .authors
        .iter()
        .filter(|a| a.role == ContributorRole::Author)
        .map(|a| a.name.as_str())
        .collect();
    let markdown = render(&work.work.title, &authors, &rows);
    let name = format!("{} - annotations.md", file_stem(&work.work.title));
    markdown_attachment(markdown, &name)
}

/// A Markdown document as a download named `name`, never cached.
pub(crate) fn markdown_attachment(markdown: String, name: &str) -> Result<Response, ApiError> {
    let mut response = markdown.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/markdown; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(true, name)).map_err(ApiError::internal)?,
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

/// A title as part of a file name: no path characters, not too long.
fn file_stem(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(80)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        "book".to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// The document. `rows` come item by item, each in reading order.
fn render(title: &str, authors: &[&str], rows: &[AnnotationWithWork]) -> String {
    let mut out = format!("# {}\n", line(title));
    if !authors.is_empty() {
        let names: Vec<String> = authors.iter().map(|a| line(a)).collect();
        let _ = write!(out, "\n{}\n", names.join(", "));
    }
    if rows.is_empty() {
        out.push_str("\nNo highlights or bookmarks yet.\n");
        return out;
    }
    let several = rows
        .iter()
        .any(|r| r.annotation.item_id != rows[0].annotation.item_id);
    let chapter_marks = if several { "###" } else { "##" };
    let mut item = None;
    let mut chapter: Option<String> = None;
    for row in rows {
        let a = &row.annotation;
        if item != Some(a.item_id) {
            item = Some(a.item_id);
            chapter = None;
            if several {
                let format = match row.item_kind {
                    ItemKind::Audio => "Audiobook",
                    ItemKind::Comic => "Comic",
                    ItemKind::Pdf => "PDF",
                    ItemKind::Epub | ItemKind::Mobi | ItemKind::Fb2 => "Ebook",
                };
                let _ = write!(out, "\n## {format}\n");
            }
        }
        let locator: Value = serde_json::from_str(&a.locator_json).unwrap_or(Value::Null);
        let here = locator
            .get("title")
            .and_then(Value::as_str)
            .map(line)
            .filter(|t| !t.is_empty());
        if here != chapter {
            let heading = here.clone().unwrap_or_else(|| "Elsewhere".to_owned());
            let _ = write!(out, "\n{chapter_marks} {heading}\n");
            chapter = here;
        }
        let date = date_of_unix(a.created_at);
        let note = a.note.as_deref().map(block).filter(|n| !n.is_empty());
        if a.kind == "highlight" {
            out.push('\n');
            let quote = block(a.text.as_deref().unwrap_or_default());
            for quoted in quote.lines() {
                if quoted.is_empty() {
                    out.push_str(">\n");
                } else {
                    let _ = writeln!(out, "> {quoted}");
                }
            }
            if let Some(note) = note {
                let _ = write!(out, "\n{note}\n");
            }
            let mut meta = vec![date];
            meta.extend(a.color.as_deref().map(line));
            meta.extend(page_of(row.item_kind, &locator));
            let _ = write!(out, "\n*{}*\n", meta.join(" · "));
        } else {
            let mut meta = vec![match row.item_kind {
                ItemKind::Audio => {
                    let seconds = locator
                        .get("position_s")
                        .and_then(Value::as_f64)
                        .unwrap_or_default();
                    format!("**{}**", clock(seconds))
                }
                ItemKind::Comic => {
                    let page = locator.get("page").and_then(Value::as_i64).unwrap_or(1);
                    format!("**Page {page}**")
                }
                _ => "**Bookmark**".to_owned(),
            }];
            meta.extend(page_of(row.item_kind, &locator));
            meta.push(date);
            let _ = write!(out, "\n{}\n", meta.join(" · "));
            if let Some(note) = note {
                let _ = write!(out, "\n{note}\n");
            }
        }
    }
    out
}

/// Where in an ebook: the page of a PDF, else how far through the book.
fn page_of(kind: ItemKind, locator: &Value) -> Option<String> {
    let locations = locator.get("locations")?;
    match kind {
        ItemKind::Pdf => locations
            .get("position")
            .and_then(Value::as_i64)
            .map(|p| format!("page {p}")),
        ItemKind::Epub | ItemKind::Mobi | ItemKind::Fb2 => locations
            .get("totalProgression")
            .and_then(Value::as_f64)
            .map(|p| format!("{:.0}%", p.clamp(0.0, 1.0) * 100.0)),
        ItemKind::Audio | ItemKind::Comic => None,
    }
}

/// Seconds as `h:mm:ss`.
pub(crate) fn clock(seconds: f64) -> String {
    // A float to integer cast saturates, and NaN is 0.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Untrusted text as one line of Markdown (for headings and names).
pub(crate) fn line(text: &str) -> String {
    let joined = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .map(word)
        .collect::<Vec<_>>()
        .join(" ");
    at_line_start(joined)
}

/// Untrusted text as Markdown lines: its line breaks stay, nothing else in it means anything.
/// Leading and trailing blank lines go.
pub(crate) fn block(text: &str) -> String {
    let lines: Vec<String> = text
        .replace("\r\n", "\n")
        .split(['\n', '\r', '\u{2028}', '\u{2029}'])
        // Words only: no indentation (a code block), no trailing spaces (a hard break).
        .map(line)
        .collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

/// One word, escaped. An address becomes a code span: that is the one way no Markdown viewer
/// turns it into a link.
fn word(w: &str) -> String {
    let lower = w.to_lowercase();
    let address = lower.contains("://")
        || lower.match_indices("www.").any(|(at, _)| {
            !lower[..at]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
        })
        || lower
            .split_once('@')
            .is_some_and(|(_, domain)| domain.contains('.'));
    if address {
        // A fence longer than any run of backticks inside.
        let longest = w
            .split(|c| c != '`')
            .map(str::len)
            .max()
            .unwrap_or_default();
        let fence = "`".repeat(longest + 1);
        let pad = if w.starts_with('`') || w.ends_with('`') {
            " "
        } else {
            ""
        };
        return format!("{fence}{pad}{w}{pad}{fence}");
    }
    let mut out = String::with_capacity(w.len());
    for c in w.chars() {
        if matches!(
            c,
            '\\' | '`'
                | '*'
                | '_'
                | '['
                | ']'
                | '<'
                | '>'
                | '&'
                | '|'
                | '~'
                | '#'
                | '$'
                | '%'
                | '='
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Escape what only means something at the start of a line: list markers and `---`.
fn at_line_start(mut line: String) -> String {
    if line.starts_with(['-', '+']) {
        line.insert(0, '\\');
        return line;
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = &line[digits..];
    if digits > 0
        && (rest.starts_with(". ") || rest.starts_with(") ") || rest == "." || rest == ")")
    {
        line.insert(digits, '\\');
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn book_text_cannot_make_markup() {
        assert_eq!(
            block("[click](http://evil.example) ![i](x.png) <script>alert(1)</script>"),
            "`[click](http://evil.example)` !\\[i\\](x.png) \\<script\\>alert(1)\\</script\\>"
        );
        assert_eq!(block("# not a heading"), "\\# not a heading");
        assert_eq!(
            block("- not a list\n+ either"),
            "\\- not a list\n\\+ either"
        );
        assert_eq!(block("1. one\n2) two"), "1\\. one\n2\\) two");
        assert_eq!(block("3.14 is fine"), "3.14 is fine");
        assert_eq!(block("---"), "\\---");
        assert_eq!(
            block("> nested &amp; _x_ **y**"),
            "\\> nested \\&amp; \\_x\\_ \\*\\*y\\*\\*"
        );
        // No indented code block, no hard break.
        assert_eq!(block("\n      indented  \n\n"), "indented");
        assert_eq!(block("a\r\nb\u{2028}c\u{0}d"), "a\nb\nc d");
    }

    #[test]
    fn addresses_become_code_spans() {
        assert_eq!(word("www.example.org"), "`www.example.org`");
        assert_eq!(word("someone@example.org"), "`someone@example.org`");
        assert_eq!(word("xmpp://a`b``c"), "```xmpp://a`b``c```");
        assert_eq!(word("`://"), "`` `:// ``");
        assert_eq!(word("(www.example.org)"), "`(www.example.org)`");
        assert_eq!(word("Awww."), "Awww.");
        assert_eq!(word("@home"), "@home");
    }

    #[test]
    fn clock_is_hours_minutes_seconds() {
        assert_eq!(clock(0.0), "0:00:00");
        assert_eq!(clock(3723.9), "1:02:03");
        assert_eq!(clock(-4.0), "0:00:00");
        assert_eq!(clock(36_000.0), "10:00:00");
    }

    #[test]
    fn file_names_have_no_path_characters() {
        assert_eq!(file_stem("A/B: c?"), "A_B_ c_");
        assert_eq!(file_stem("..."), "book");
    }
}
