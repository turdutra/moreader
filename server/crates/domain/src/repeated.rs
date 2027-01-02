//! Pages that scan groups repeat in many volumes (ADR 0039 slice 13): which pages of a comic are
//! noted, and which of them make a group worth a person's look. Pure.

use std::collections::{BTreeMap, BTreeSet};

/// How many pages at the start and at the end of a comic are noted.
pub const ENDS: u32 = 5;

/// What a page is, whatever file it lies in: its CRC-32 and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Content {
    pub crc32: u32,
    pub size: u64,
}

/// True when page `index` of a comic of `count` pages is one of those that are noted: among the
/// first or last [`ENDS`], and not the cover.
pub fn is_noted(index: u32, count: u32) -> bool {
    index != 0 && index < count && (index < ENDS || index >= count.saturating_sub(ENDS))
}

/// The pages of `contents`, the pages of a comic in order, that are noted. One whose archive has no
/// checksum (`None`) is not.
pub fn noted(contents: impl ExactSizeIterator<Item = Option<Content>>) -> Vec<(u32, Content)> {
    let count = u32::try_from(contents.len()).unwrap_or(u32::MAX);
    contents
        .zip(0u32..)
        .filter(|&(_, index)| is_noted(index, count))
        .filter_map(|(content, index)| Some((index, content?)))
        .collect()
}

/// A noted page of one comic of a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub item_id: i64,
    pub index: u32,
    pub content: Content,
}

/// A picture that is in several comics of a series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub content: Content,
    /// Decided for this series: its copies are skipped.
    pub hidden: bool,
    /// One page per comic that has it, by item.
    pub pages: Vec<(i64, u32)>,
}

/// The fewest comics a picture must be in to be suggested, in a series of `comics` of them: three,
/// and all of them while there are at most five.
pub fn threshold(comics: usize) -> usize {
    match comics {
        0..=2 => 3,
        3..=5 => comics,
        _ => 3,
    }
}

/// The groups of a series of `comics` comics whose noted pages are `seen`. `hidden` was decided for
/// this series, `elsewhere` for another one: that is a suggestion here, however few comics have
/// it. Hidden ones first, then by the number of comics.
pub fn groups(
    comics: usize,
    seen: &[Seen],
    hidden: &BTreeSet<Content>,
    elsewhere: &BTreeSet<Content>,
) -> Vec<Group> {
    let mut by_content: BTreeMap<Content, BTreeMap<i64, u32>> = BTreeMap::new();
    for page in seen.iter().filter(|p| p.index != 0) {
        let first = by_content
            .entry(page.content)
            .or_default()
            .entry(page.item_id)
            .or_insert(page.index);
        *first = (*first).min(page.index);
    }
    let enough = threshold(comics);
    let mut groups: Vec<Group> = by_content
        .into_iter()
        .filter(|(content, pages)| {
            hidden.contains(content) || elsewhere.contains(content) || pages.len() >= enough
        })
        .map(|(content, pages)| Group {
            content,
            hidden: hidden.contains(&content),
            pages: pages.into_iter().collect(),
        })
        .collect();
    groups.sort_by(|a, b| {
        (b.hidden, b.pages.len(), a.content).cmp(&(a.hidden, a.pages.len(), b.content))
    });
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_without_the_cover_are_noted() {
        let noted =
            |count: u32| -> Vec<u32> { (0..count).filter(|&i| is_noted(i, count)).collect() };
        assert_eq!(noted(20), [1, 2, 3, 4, 15, 16, 17, 18, 19]);
        assert_eq!(noted(7), [1, 2, 3, 4, 5, 6]);
        assert!(noted(1).is_empty());
        assert!(noted(0).is_empty());
        assert!(!is_noted(20, 20));
    }

    #[test]
    fn a_page_without_a_checksum_is_not_noted_and_the_others_keep_their_numbers() {
        let pages: Vec<Option<Content>> = (0..20)
            .map(|crc| (crc != 2).then(|| content(crc)))
            .collect();
        let list = noted(pages.into_iter());
        let numbers: Vec<u32> = list.iter().map(|(index, _)| *index).collect();
        assert_eq!(numbers, [1, 3, 4, 15, 16, 17, 18, 19]);
        assert_eq!(list[1], (3, content(3)));
    }

    fn content(crc32: u32) -> Content {
        Content { crc32, size: 100 }
    }

    /// `comics` comics; picture `crc` is on page 1 of each of `items`.
    fn seen(pages: &[(u32, &[i64])]) -> Vec<Seen> {
        pages
            .iter()
            .flat_map(|&(crc, items)| {
                items.iter().map(move |&item_id| Seen {
                    item_id,
                    index: 1,
                    content: content(crc),
                })
            })
            .collect()
    }

    fn found(
        comics: usize,
        pages: &[(u32, &[i64])],
        hidden: &[u32],
        other: &[u32],
    ) -> Vec<(u32, bool, usize)> {
        let set = |list: &[u32]| list.iter().map(|&c| content(c)).collect();
        groups(comics, &seen(pages), &set(hidden), &set(other))
            .into_iter()
            .map(|g| (g.content.crc32, g.hidden, g.pages.len()))
            .collect()
    }

    #[test]
    fn three_comics_make_a_group_and_a_small_series_needs_all() {
        let pages: &[(u32, &[i64])] = &[(1, &[1, 2, 3]), (2, &[1, 2]), (3, &[1, 2, 3, 4])];
        assert_eq!(found(9, pages, &[], &[]), [(3, false, 4), (1, false, 3)]);
        assert_eq!(found(4, pages, &[], &[]), [(3, false, 4)]);
        assert_eq!(found(3, &[(1, &[1, 2, 3])], &[], &[]), [(1, false, 3)]);
        // Two comics repeat much by chance.
        assert!(found(2, &[(1, &[1, 2])], &[], &[]).is_empty());
    }

    #[test]
    fn what_was_decided_is_listed_and_elsewhere_is_only_a_suggestion() {
        let pages: &[(u32, &[i64])] = &[(1, &[1]), (2, &[2]), (3, &[1, 2, 3])];
        assert_eq!(
            found(9, pages, &[1], &[2]),
            [(1, true, 1), (3, false, 3), (2, false, 1)]
        );
    }

    #[test]
    fn a_comic_counts_once_and_a_cover_not_at_all() {
        let mut pages = seen(&[(1, &[1, 2, 3])]);
        pages.push(Seen {
            item_id: 1,
            index: 9,
            content: content(1),
        });
        pages.push(Seen {
            item_id: 4,
            index: 0,
            content: content(1),
        });
        let groups = groups(9, &pages, &BTreeSet::new(), &BTreeSet::new());
        assert_eq!(groups[0].pages, [(1, 1), (2, 1), (3, 1)]);
    }
}
