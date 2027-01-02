//! When the chapters of an audiobook's files say nothing, so that fetched ones may take their
//! place (ADR 0039).

use std::ffi::OsStr;
use std::path::Path;

/// Do the chapters of the files say nothing: none, or at most one a file, each named like a track
/// or like its file (or, for a single one, like the book)?
pub fn unnamed<'a>(
    titles: impl ExactSizeIterator<Item = &'a str>,
    files: &[String],
    book: &str,
) -> bool {
    if titles.len() > files.len() {
        return false;
    }
    let single = titles.len() == 1;
    let stems: Vec<String> = files
        .iter()
        .filter_map(|f| Path::new(f).file_stem().and_then(OsStr::to_str))
        .map(str::to_lowercase)
        .collect();
    let mut titles = titles;
    titles.all(|title| {
        let title = title.trim().to_lowercase();
        track_number(&title)
            || stems
                .iter()
                .any(|s| *s == title || without_number(s) == without_number(&title))
            || [".mp3", ".m4a", ".m4b", ".ogg", ".opus", ".flac"]
                .iter()
                .any(|ext| title.ends_with(ext))
            || (single && title == book.trim().to_lowercase())
    })
}

/// `name` without a number and separators in front.
fn without_number(name: &str) -> &str {
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit() || " -_.".contains(c));
    if rest.is_empty() { name } else { rest }
}

/// "", "07", "1-03", "track 2", "faixa 02".
fn track_number(title: &str) -> bool {
    let rest = ["track", "faixa", "pista", "piste", "disc", "cd"]
        .iter()
        .find_map(|word| title.strip_prefix(word))
        .unwrap_or(title);
    rest.chars()
        .all(|c| c.is_ascii_digit() || " -_./#".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says_nothing(titles: &[&str], files: &[&str]) -> bool {
        let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
        unnamed(titles.iter().copied(), &files, "Emma")
    }

    #[test]
    fn chapters_named_like_tracks_or_files_say_nothing() {
        assert!(says_nothing(&[], &["a.mp3"]));
        assert!(says_nothing(&["001"], &["emma.m4b"]));
        assert!(says_nothing(&["Track 1"], &["emma.m4b"]));
        assert!(says_nothing(&["Emma"], &["Austen/emma.m4b"]));
        assert!(says_nothing(
            &["01 - Emma part one"],
            &["01 - Emma part one.m4b"]
        ));
        assert!(says_nothing(&["1", "2"], &["a.m4b", "b.m4b"]));
        assert!(!says_nothing(&["Volume I, Chapter I"], &["emma.m4b"]));
        assert!(
            !says_nothing(&["1", "2", "3"], &["emma.m4b"]),
            "more than one a file"
        );
        assert!(!says_nothing(&["1", "The Ball"], &["a.m4b", "b.m4b"]));
    }
}
