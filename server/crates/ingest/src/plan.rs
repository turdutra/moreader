//! Deciding what each scanned file is, without touching the database: unchanged, moved or
//! renamed, changed in place, back from missing, or new (ADR 0004). Pure functions over the
//! scan and the rows already stored, so they are easy to test.

use std::collections::HashMap;
use std::path::{Component, Path};

use db::items::LibraryFile;

/// A scanned file: its path relative to the library root and its fingerprint.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub path: String,
    pub fingerprint: String,
}

/// What a scanned file is. `usize` values index the rows given to [`classify`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// A file that is not missing is at this path with this fingerprint.
    Unchanged(usize),
    /// A row that was missing is at its old path again.
    Reappeared(usize),
    /// A row with this fingerprint was somewhere else (or missing): the file moved or was renamed.
    Relocated(usize),
    /// The row at this path has a new fingerprint and nothing else explains it: edited in place.
    Changed(usize),
    New,
}

impl Outcome {
    pub fn row(self) -> Option<usize> {
        match self {
            Self::Unchanged(r) | Self::Reappeared(r) | Self::Relocated(r) | Self::Changed(r) => {
                Some(r)
            }
            Self::New => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Classified {
    /// One per entry, in the order of the entries.
    pub outcomes: Vec<Outcome>,
    /// Rows that are not missing but were not seen in this scan, and are not under a path the
    /// scan could not read: they become missing.
    pub unseen: Vec<usize>,
}

/// The path of `path` relative to `root`, with `/` between the parts, and whether a name had to
/// be converted lossily (it was not valid UTF-8). `None` when `path` is not inside `root` (or
/// goes through `..`). The root itself is the empty string.
pub(crate) fn relative_path(root: &Path, path: &Path) -> Option<(String, bool)> {
    let rest = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    let mut lossy = false;
    for component in rest.components() {
        match component {
            Component::Normal(name) => {
                lossy |= name.to_str().is_none();
                parts.push(name.to_string_lossy().into_owned());
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some((parts.join("/"), lossy))
}

/// True when `path` is `dir` or lies inside it. The empty `dir` is the library root.
pub(crate) fn is_inside(path: &str, dir: &str) -> bool {
    dir.is_empty()
        || path == dir
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, n)| n)
}

/// Match the scanned `entries` against the stored `rows` of the library.
///
/// 1. Same path and same fingerprint as a row that is not missing: unchanged.
/// 2. Otherwise a row with the same fingerprint that is missing, or that is not at its path any
///    more (no scanned file has that path and fingerprint): the file moved. Each row is claimed
///    once, so two files can swap names. With several candidates (identical copies) the one that
///    is not in the trash, then was at the same path, folder or file name wins, then the oldest.
/// 3. Otherwise a row that is at this path but has another fingerprint and was not claimed: the
///    file was edited in place.
/// 4. Otherwise new.
///
/// `unreadable` lists folders (or files) the scan could not read, relative to the root: rows
/// under them are neither marked missing nor taken for a moved file, because they may well still
/// be there.
pub(crate) fn classify(
    entries: &[Entry],
    rows: &[LibraryFile],
    unreadable: &[String],
) -> Classified {
    let live_by_path: HashMap<&str, usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.missing_since.is_none())
        .map(|(i, r)| (r.path.as_str(), i))
        .collect();
    let protected = |row: &LibraryFile| {
        row.missing_since.is_none() && unreadable.iter().any(|dir| is_inside(&row.path, dir))
    };
    let mut taken = vec![false; rows.len()];
    let mut outcomes: Vec<Option<Outcome>> = vec![None; entries.len()];

    for (e, entry) in entries.iter().enumerate() {
        if let Some(&r) = live_by_path.get(entry.path.as_str())
            && rows[r].fingerprint == entry.fingerprint
        {
            outcomes[e] = Some(Outcome::Unchanged(r));
            taken[r] = true;
        }
    }

    let mut by_fingerprint: HashMap<&str, Vec<usize>> = HashMap::new();
    for (r, row) in rows.iter().enumerate() {
        if !taken[r] && !protected(row) {
            by_fingerprint.entry(&row.fingerprint).or_default().push(r);
        }
    }
    for (e, entry) in entries.iter().enumerate() {
        if outcomes[e].is_some() {
            continue;
        }
        let best = by_fingerprint
            .get(entry.fingerprint.as_str())
            .into_iter()
            .flatten()
            .copied()
            .filter(|&r| !taken[r])
            .min_by_key(|&r| {
                let old = rows[r].path.as_str();
                (
                    rows[r].item_trashed_at.is_some(),
                    old != entry.path,
                    parent(old) != parent(&entry.path),
                    name(old) != name(&entry.path),
                    rows[r].id,
                )
            });
        if let Some(r) = best {
            taken[r] = true;
            outcomes[e] = Some(if rows[r].path == entry.path {
                Outcome::Reappeared(r)
            } else {
                Outcome::Relocated(r)
            });
        }
    }

    for (e, entry) in entries.iter().enumerate() {
        if outcomes[e].is_some() {
            continue;
        }
        outcomes[e] = Some(match live_by_path.get(entry.path.as_str()) {
            Some(&r) if !taken[r] => {
                taken[r] = true;
                Outcome::Changed(r)
            }
            _ => Outcome::New,
        });
    }

    let unseen = rows
        .iter()
        .enumerate()
        .filter(|(r, row)| !taken[*r] && row.missing_since.is_none() && !protected(row))
        .map(|(r, _)| r)
        .collect();
    Classified {
        outcomes: outcomes
            .into_iter()
            .map(|o| o.expect("set above"))
            .collect(),
        unseen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64, item_id: i64, path: &str, fp: &str, missing: Option<i64>) -> LibraryFile {
        LibraryFile {
            id,
            item_id,
            path: path.into(),
            fingerprint: fp.into(),
            missing_since: missing,
            size: 1,
            mtime_ns: None,
            inode: None,
            item_root_path: path.into(),
            item_missing_since: missing,
            item_trashed_at: None,
        }
    }

    fn entry(path: &str, fp: &str) -> Entry {
        Entry {
            path: path.into(),
            fingerprint: fp.into(),
        }
    }

    #[test]
    fn relative_paths() {
        let root = Path::new("/lib");
        assert_eq!(
            relative_path(root, Path::new("/lib/a/b.epub")),
            Some(("a/b.epub".into(), false))
        );
        assert_eq!(
            relative_path(root, Path::new("/lib")),
            Some((String::new(), false))
        );
        assert_eq!(relative_path(root, Path::new("/other/a.epub")), None);
        assert_eq!(relative_path(root, Path::new("/library/a.epub")), None);
        assert_eq!(relative_path(root, Path::new("/lib/../etc/passwd")), None);
    }

    #[cfg(unix)]
    #[test]
    fn invalid_utf8_names_are_converted_and_flagged() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new("/lib").join(std::ffi::OsStr::from_bytes(b"caf\xe9.epub"));
        let (rel, lossy) = relative_path(Path::new("/lib"), &path).unwrap();
        assert!(lossy);
        assert_eq!(rel, "caf\u{fffd}.epub");
    }

    #[test]
    fn inside_means_the_folder_or_below_it() {
        assert!(is_inside("a/b.epub", "a"));
        assert!(is_inside("a", "a"));
        assert!(is_inside("anything", ""));
        assert!(!is_inside("ab/c.epub", "a"));
    }

    #[test]
    fn the_four_outcomes() {
        let rows = vec![
            row(1, 1, "same.epub", "fp1", None),
            row(2, 2, "old/name.epub", "fp2", None),
            row(3, 3, "edited.epub", "fp3", None),
            row(4, 4, "gone.epub", "fp4", None),
            row(5, 5, "missing.epub", "fp5", Some(10)),
        ];
        let entries = vec![
            entry("same.epub", "fp1"),
            entry("new/name2.epub", "fp2"),
            entry("edited.epub", "fp3-new"),
            entry("brand-new.epub", "fp9"),
            entry("missing.epub", "fp5"),
        ];
        let c = classify(&entries, &rows, &[]);
        assert_eq!(
            c.outcomes,
            vec![
                Outcome::Unchanged(0),
                Outcome::Relocated(1),
                Outcome::Changed(2),
                Outcome::New,
                Outcome::Reappeared(4),
            ]
        );
        assert_eq!(c.unseen, vec![3]);
    }

    #[test]
    fn a_swap_is_two_relocations_not_two_edits() {
        let rows = vec![
            row(1, 1, "a.epub", "fpa", None),
            row(2, 2, "b.epub", "fpb", None),
        ];
        let entries = vec![entry("a.epub", "fpb"), entry("b.epub", "fpa")];
        let c = classify(&entries, &rows, &[]);
        assert_eq!(
            c.outcomes,
            vec![Outcome::Relocated(1), Outcome::Relocated(0)]
        );
        assert!(c.unseen.is_empty());
    }

    #[test]
    fn a_new_file_at_the_path_of_a_missing_file_is_new() {
        let rows = vec![row(1, 1, "a.epub", "fpa", Some(5))];
        let c = classify(&[entry("a.epub", "other")], &rows, &[]);
        assert_eq!(c.outcomes, vec![Outcome::New]);
        assert!(c.unseen.is_empty(), "already missing: nothing to mark");
    }

    #[test]
    fn a_copy_is_new_but_a_move_of_one_of_two_identical_files_is_a_move() {
        // One row, the file is still there and a copy appeared: the copy is new.
        let rows = vec![row(1, 1, "a.epub", "fp", None)];
        let c = classify(
            &[entry("a.epub", "fp"), entry("copy.epub", "fp")],
            &rows,
            &[],
        );
        assert_eq!(c.outcomes, vec![Outcome::Unchanged(0), Outcome::New]);

        // Two identical files; one of them was moved. The one that was in the same folder wins.
        let rows = vec![
            row(1, 1, "x/a.epub", "fp", None),
            row(2, 2, "y/a.epub", "fp", None),
        ];
        let c = classify(
            &[entry("x/a.epub", "fp"), entry("z/a.epub", "fp")],
            &rows,
            &[],
        );
        assert_eq!(
            c.outcomes,
            vec![Outcome::Unchanged(0), Outcome::Relocated(1)]
        );
    }

    #[test]
    fn rows_under_unreadable_folders_are_left_alone() {
        let rows = vec![
            row(1, 1, "locked/a.epub", "fp1", None),
            row(2, 2, "open/b.epub", "fp2", None),
        ];
        let c = classify(&[entry("new.epub", "fp1")], &rows, &["locked".to_string()]);
        assert_eq!(
            c.outcomes,
            vec![Outcome::New],
            "the locked file may still be there"
        );
        assert_eq!(
            c.unseen,
            vec![1],
            "only the readable folder's file is unseen"
        );

        let c = classify(&[], &rows, &[String::new()]);
        assert!(
            c.unseen.is_empty(),
            "an unreadable root protects everything"
        );
    }
}
