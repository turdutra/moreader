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
}

/// One audiobook found among the files of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Indices into the input slice, in playing order.
    pub members: Vec<usize>,
    /// True for a loose audio file we could not place.
    pub needs_review: bool,
    /// True when files without an album tag were attached to this (tagged) group because they
    /// have track numbers. Probably right, but a human should confirm.
    pub untagged_attached: bool,
}

static LEADING_NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:track|chapter|ch|part|cd\s*\d+[\s._-]*)?[\s._-]*(\d{1,3})(?:[\s._-]|$)")
        .unwrap()
});
static EMBEDDED_NUMBER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[_\s-](\d{1,3})(?:[_\s-]|$)").unwrap());

fn stem_of(path: &std::path::Path) -> Option<String> {
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

fn leading_number(stem: &str) -> Option<u32> {
    LEADING_NUMBER_RE
        .captures(stem)
        .and_then(|c| c[1].parse().ok())
}

/// A number in the middle of a name, with the (normalised) text before it.
fn embedded_number(stem: &str) -> Option<(u32, String)> {
    let c = EMBEDDED_NUMBER_RE.captures(stem)?;
    let number = c[1].parse().ok()?;
    let m = c.get(1)?;
    let prefix: String = stem[..m.start()]
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect();
    Some((number, prefix))
}

/// `01 - Foreword` gives 1; `ravenphilosophy_02_poe_64kb` gives 2; `Foreword` gives None.
///
/// This looks at one name alone, so a number in the middle of a name always counts. Inside
/// [`group_audio`] a middle number only counts when other files in the folder have the same text
/// before theirs (see [`name_tracks`]).
pub fn track_from_file_name(path: &std::path::Path) -> Option<u32> {
    let stem = stem_of(path)?;
    leading_number(&stem).or_else(|| embedded_number(&stem).map(|(n, _)| n))
}

/// Track numbers read from the file names of one folder.
///
/// A number at the start of a name (`01 - Foreword`, `Track 07`) is a track number. A number in
/// the middle (`ravenphilosophy_02_poe_64kb`) is only trusted when at least one other file has the
/// same text before its number: `Harry Potter 2 - Chamber` and `Dune 3 - Children` are two books
/// that happen to contain numbers, not tracks 2 and 3 of one book.
pub fn name_tracks(files: &[AudioCandidate]) -> Vec<Option<u32>> {
    let stems: Vec<String> = files
        .iter()
        .map(|f| stem_of(&f.path).unwrap_or_default())
        .collect();
    let embedded: Vec<Option<(u32, String)>> = stems
        .iter()
        .map(|s| {
            if leading_number(s).is_some() {
                None
            } else {
                embedded_number(s)
            }
        })
        .collect();
    (0..files.len())
        .map(|i| {
            leading_number(&stems[i]).or_else(|| {
                let (number, prefix) = embedded[i].as_ref()?;
                let shared = !prefix.is_empty()
                    && embedded
                        .iter()
                        .enumerate()
                        .any(|(j, e)| j != i && e.as_ref().is_some_and(|(_, p)| p == prefix));
                shared.then_some(*number)
            })
        })
        .collect()
}

/// Playing order of audio files that belong to one book: `extra_disc` (a disc number known from
/// a folder name, if any), then the disc tag, then the track (tag, else file name), then the
/// natural order of the file names. Returns indices into `files`. `extra_disc` must have one entry
/// per file or be empty.
pub fn playing_order(files: &[AudioCandidate], extra_disc: &[Option<u32>]) -> Vec<usize> {
    let tracks = name_tracks(files);
    let mut idx: Vec<usize> = (0..files.len()).collect();
    sort_members(&mut idx, files, &tracks, extra_disc);
    idx
}

fn sort_members(
    members: &mut [usize],
    files: &[AudioCandidate],
    name_tracks: &[Option<u32>],
    extra_disc: &[Option<u32>],
) {
    let key = |i: usize| {
        (
            extra_disc.get(i).copied().flatten().unwrap_or(0),
            files[i].disc.unwrap_or(0),
            files[i].track.or(name_tracks[i]).unwrap_or(u32::MAX),
        )
    };
    let name = |i: usize| {
        files[i]
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    members.sort_by(|&a, &b| {
        key(a)
            .cmp(&key(b))
            .then_with(|| natural_cmp(&name(a), &name(b)))
    });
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
            untagged_attached: false,
        }];
    }
    let tracks = name_tracks(files);
    let track_of = |i: usize| files[i].track.or(tracks[i]);

    let mut assigned = vec![false; n];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut attached = false;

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
        .filter(|&i| !assigned[i] && track_of(i).is_some())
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
                attached = true;
            }
        }
    }

    // Order inside each group, then groups by their first member's position in the folder.
    for g in &mut groups {
        sort_members(g, files, &tracks, &[]);
    }
    let mut result: Vec<Group> = groups
        .into_iter()
        .map(|members| Group {
            members,
            needs_review: false,
            untagged_attached: attached,
        })
        .collect();

    // 3. Leftovers.
    for i in 0..n {
        if !assigned[i] {
            result.push(Group {
                members: vec![i],
                needs_review: !files[i].is_m4b,
                untagged_attached: false,
            });
        }
    }
    result.sort_by_key(|g| g.members.iter().copied().min().unwrap_or(0));
    result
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
                needs_review: false,
                untagged_attached: false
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
        // The numbered stray was attached without an album tag: a human should confirm.
        assert!(g[0].untagged_attached && !g[0].needs_review);
        assert!(!g[1].untagged_attached);
    }

    #[test]
    fn groups_of_tagged_files_only_are_not_marked_as_attached() {
        let files = [
            f("a.mp3", Some("A"), Some(1)),
            f("b.mp3", Some("A"), Some(2)),
        ];
        assert!(!group_audio(&files)[0].untagged_attached);
        let files = [f("x.mp3", None, Some(2)), f("y.mp3", None, Some(1))];
        assert!(!group_audio(&files)[0].untagged_attached);
    }

    #[test]
    fn middle_numbers_need_a_shared_name_prefix() {
        // Two different books whose names merely contain a number.
        let files = [
            f("Harry Potter 2 - Chamber.mp3", None, None),
            f("Dune 3 - Children.mp3", None, None),
        ];
        let g = group_audio(&files);
        assert_eq!(members(&g), vec![vec![0], vec![1]]);
        assert!(g.iter().all(|g| g.needs_review));
        assert_eq!(name_tracks(&files), vec![None, None]);

        // The same prefix in front of the numbers: tracks of one book.
        let files = [
            f("Dune 3 - Children.mp3", None, None),
            f("Dune 1 - Dune.mp3", None, None),
        ];
        assert_eq!(name_tracks(&files), vec![Some(3), Some(1)]);
        assert_eq!(members(&group_audio(&files)), vec![vec![1, 0]]);

        // Leading numbers never need a shared prefix.
        let files = [f("02 - B.mp3", None, None), f("01 - A.mp3", None, None)];
        assert_eq!(name_tracks(&files), vec![Some(2), Some(1)]);
    }

    #[test]
    fn playing_order_puts_folder_discs_first() {
        let files = [
            f("02.mp3", None, None),
            f("01.mp3", None, None),
            f("02.mp3", None, None),
            f("01.mp3", None, None),
        ];
        let discs = [Some(2), Some(2), Some(1), Some(1)];
        assert_eq!(playing_order(&files, &discs), vec![3, 2, 1, 0]);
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
        assert_eq!(t("Harry Potter 2 - Chamber.mp3"), Some(2)); // alone: counts
    }
}
