//! Grouping of the audio files of one folder into audiobooks (ADR 0004). Pure logic: it works
//! on what the tags said, so it is tested without audio files.

use crate::util::natural_cmp;
use regex::Regex;
use std::path::PathBuf;
use std::sync::LazyLock;

/// What grouping needs to know about one audio file.
#[derive(Debug, Clone)]
pub struct AudioCandidate {
    pub path: PathBuf,
    pub album: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub is_m4b: bool,
}

impl AudioCandidate {
    fn album_key(&self) -> Option<String> {
        let a = self.album.as_deref()?;
        let key: String = a
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        (!key.is_empty()).then_some(key)
    }

    /// Track number from the tags, else from the file name (`01 - Foreword.mp3`).
    fn effective_track(&self) -> Option<u32> {
        self.track.or_else(|| track_from_file_name(&self.path))
    }
}

/// One audiobook found among the files of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Indices into the input slice, in playing order.
    pub members: Vec<usize>,
    /// True for a loose audio file we could not place.
    pub needs_review: bool,
}

static LEADING_NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:track|chapter|ch|part|cd\s*\d+[\s._-]*)?[\s._-]*(\d{1,3})(?:[\s._-]|$)")
        .unwrap()
});
static EMBEDDED_NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[_\s-](\d{1,3})(?:[_\s-]|$)").unwrap());

/// `01 - Foreword` gives 1; `ravenphilosophy_02_poe_64kb` gives 2; `Foreword` gives None.
pub fn track_from_file_name(path: &std::path::Path) -> Option<u32> {
    let stem = path.file_stem()?.to_str()?;
    LEADING_NUMBER_RE
        .captures(stem)
        .or_else(|| EMBEDDED_NUMBER_RE.captures(stem))
        .and_then(|c| c[1].parse().ok())
}

/// Groups the audio files of one folder.
///
/// * a lone audio file is its own item;
/// * files that share an album tag form an audiobook;
/// * files without an album tag but with track numbers join the only album group, or form one
///   if the folder has no album group;
/// * anything left is its own item and, unless it is an M4B (a whole book by itself), needs
///   review.
pub fn group_audio(files: &[AudioCandidate]) -> Vec<Group> {
    let n = files.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![Group {
            members: vec![0],
            needs_review: false,
        }];
    }

    let mut assigned = vec![false; n];
    let mut groups: Vec<Vec<usize>> = Vec::new();

    // 1. Same album tag.
    let mut by_album: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, f) in files.iter().enumerate() {
        if let Some(key) = f.album_key() {
            match by_album.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(i),
                None => by_album.push((key, vec![i])),
            }
        }
    }
    for (_, members) in by_album {
        if members.len() >= 2 {
            for &i in &members {
                assigned[i] = true;
            }
            groups.push(members);
        }
    }

    // 2. Numbered files that are still free.
    let numbered_free: Vec<usize> = (0..n)
        .filter(|&i| !assigned[i] && files[i].effective_track().is_some())
        .collect();
    if groups.is_empty() {
        if numbered_free.len() >= 2 {
            for &i in &numbered_free {
                assigned[i] = true;
            }
            groups.push(numbered_free);
        }
    } else if groups.len() == 1 {
        // Strays without any album tag are most likely more tracks of the same book.
        for i in numbered_free {
            if files[i].album_key().is_none() {
                assigned[i] = true;
                groups[0].push(i);
            }
        }
    }

    // Order inside each group, then groups by their first member's position in the folder.
    for g in &mut groups {
        g.sort_by(|&a, &b| order(&files[a], &files[b]));
    }
    let mut result: Vec<Group> = groups
        .into_iter()
        .map(|members| Group {
            members,
            needs_review: false,
        })
        .collect();

    // 3. Leftovers.
    for i in 0..n {
        if !assigned[i] {
            result.push(Group {
                members: vec![i],
                needs_review: !files[i].is_m4b,
            });
        }
    }
    result.sort_by_key(|g| g.members.iter().copied().min().unwrap_or(0));
    result
}

fn order(a: &AudioCandidate, b: &AudioCandidate) -> std::cmp::Ordering {
    let key = |f: &AudioCandidate| (f.disc.unwrap_or(0), f.effective_track().unwrap_or(u32::MAX));
    key(a).cmp(&key(b)).then_with(|| {
        let name = |f: &AudioCandidate| {
            f.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string()
        };
        natural_cmp(&name(a), &name(b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(name: &str, album: Option<&str>, track: Option<u32>) -> AudioCandidate {
        AudioCandidate {
            path: PathBuf::from(format!("/lib/{name}")),
            album: album.map(str::to_string),
            track,
            disc: None,
            is_m4b: name.ends_with(".m4b"),
        }
    }

    fn members(g: &[Group]) -> Vec<Vec<usize>> {
        g.iter().map(|g| g.members.clone()).collect()
    }

    #[test]
    fn empty_folder() {
        assert!(group_audio(&[]).is_empty());
    }

    #[test]
    fn a_lone_file_is_its_own_item_without_review() {
        let g = group_audio(&[f("whatever.mp3", None, None)]);
        assert_eq!(
            g,
            vec![Group {
                members: vec![0],
                needs_review: false
            }]
        );
    }

    #[test]
    fn shared_album_makes_one_audiobook_ordered_by_track() {
        let files = [
            f("c.mp3", Some("The Book"), Some(3)),
            f("a.mp3", Some("the  book "), Some(1)),
            f("b.mp3", Some("The Book"), Some(2)),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![1, 2, 0]]);
        assert!(!g[0].needs_review);
    }

    #[test]
    fn track_numbers_alone_group_the_files() {
        let files = [f("x.mp3", None, Some(2)), f("y.mp3", None, Some(1))];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![1, 0]]);
    }

    #[test]
    fn numbers_in_file_names_count_as_track_numbers() {
        let files = [
            f("02 - Chapter Two.mp3", None, None),
            f("01 - Chapter One.mp3", None, None),
            f("10 - Chapter Ten.mp3", None, None),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![1, 0, 2]]);
    }

    #[test]
    fn disc_comes_before_track() {
        let mut a = f("a.mp3", Some("B"), Some(1));
        a.disc = Some(2);
        let mut b = f("b.mp3", Some("B"), Some(5));
        b.disc = Some(1);
        let g = group_audio(&[a, b]);
        assert_eq!(members(&g), vec![vec![1, 0]]);
    }

    #[test]
    fn natural_filename_order_when_tracks_are_equal_or_missing() {
        let files = [
            f("part10.mp3", Some("B"), None),
            f("part2.mp3", Some("B"), None),
            f("part1.mp3", Some("B"), None),
        ];
        let g = group_audio(&files);
        // Name numbers act as tracks: 10, 2, 1
        assert_eq!(members(&g), vec![vec![2, 1, 0]]);
    }

    #[test]
    fn loose_untagged_files_are_separate_and_flagged() {
        let files = [f("alpha.mp3", None, None), f("beta.mp3", None, None)];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![0], vec![1]]);
        assert!(g.iter().all(|g| g.needs_review));
    }

    #[test]
    fn different_albums_stay_separate_and_are_flagged() {
        let files = [f("a.mp3", Some("One"), None), f("b.mp3", Some("Two"), None)];
        let g = group_audio(&files);
        assert_eq!(g.len(), 2);
        assert!(g.iter().all(|g| g.needs_review));
    }

    #[test]
    fn m4b_files_with_different_albums_are_separate_items_without_review() {
        let files = [
            f("one.m4b", Some("One"), None),
            f("two.m4b", Some("Two"), None),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![0], vec![1]]);
        assert!(g.iter().all(|g| !g.needs_review));
    }

    #[test]
    fn an_m4b_next_to_an_album_is_its_own_item() {
        let files = [
            f("a.mp3", Some("Album"), Some(1)),
            f("b.mp3", Some("Album"), Some(2)),
            f("whole.m4b", Some("Other"), None),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![0, 1], vec![2]]);
        assert!(!g[1].needs_review);
    }

    #[test]
    fn untagged_numbered_strays_join_the_single_album() {
        let files = [
            f("a.mp3", Some("Album"), Some(1)),
            f("b.mp3", Some("Album"), Some(2)),
            f("c.mp3", None, Some(3)),
            f("noise.mp3", None, None),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![0, 1, 2], vec![3]]);
        assert!(g[1].needs_review);
    }

    #[test]
    fn two_albums_in_one_folder() {
        let files = [
            f("a1.mp3", Some("A"), Some(1)),
            f("b1.mp3", Some("B"), Some(1)),
            f("a2.mp3", Some("A"), Some(2)),
            f("b2.mp3", Some("B"), Some(2)),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![0, 2], vec![1, 3]]);
    }

    #[test]
    fn chapters_with_their_own_album_but_numbered_are_grouped() {
        // Each chapter tagged with a different album string, all numbered: one book.
        let files = [
            f("c1.mp3", Some("Chapter 1"), Some(1)),
            f("c2.mp3", Some("Chapter 2"), Some(2)),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![0, 1]]);
    }

    #[test]
    fn name_track_numbers() {
        let t = |s: &str| track_from_file_name(std::path::Path::new(s));
        assert_eq!(t("01 - Foreword.mp3"), Some(1));
        assert_eq!(t("Track 07.mp3"), Some(7));
        assert_eq!(t("ravenphilosophy_02_poe_64kb.mp3"), Some(2));
        assert_eq!(t("Foreword.mp3"), None);
        assert_eq!(t("Chapter 12.mp3"), Some(12));
    }
}
