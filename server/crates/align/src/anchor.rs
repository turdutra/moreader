//! Where the audio is in the text, roughly: stretches of letters that the model heard and that
//! are found once in the text, in the same order in both.

use std::collections::HashMap;

/// One letter that was heard (`a`, an index into the transcript) is this letter of the text (`b`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub a: usize,
    pub b: usize,
}

/// Lengths of the stretches looked for, longest first. A short one is only looked for between two
/// anchors that are near, where being found once means something.
const LENGTHS: [usize; 3] = [14, 10, 7];
/// A gap of fewer letters than this on either side is left to the forced alignment.
const SMALL_GAP: usize = 60;

/// The stretches of `n` letters found exactly once in `text`, with their place.
fn once(text: &[u8], n: usize) -> HashMap<&[u8], Option<usize>> {
    let mut found = HashMap::new();
    for (i, gram) in text.windows(n).enumerate() {
        found
            .entry(gram)
            .and_modify(|at| *at = None)
            .or_insert(Some(i));
    }
    found
}

/// The longest chain of pairs whose `b` grows with `a`. `pairs` are in the order of `a`.
fn chain(pairs: &[Anchor]) -> Vec<Anchor> {
    // `tails[k]`: the pair that ends the best chain of k + 1 pairs.
    let mut tails: Vec<usize> = Vec::new();
    let mut back = vec![usize::MAX; pairs.len()];
    for (i, pair) in pairs.iter().enumerate() {
        let k = tails.partition_point(|&t| pairs[t].b < pair.b);
        if k > 0 {
            back[i] = tails[k - 1];
        }
        if k == tails.len() {
            tails.push(i);
        } else {
            tails[k] = i;
        }
    }
    let mut out = Vec::new();
    let mut at = tails.last().copied().unwrap_or(usize::MAX);
    while at != usize::MAX {
        out.push(pairs[at]);
        at = back[at];
    }
    out.reverse();
    out
}

fn search(a: &[u8], b: &[u8], offset: (usize, usize), depth: usize, out: &mut Vec<Anchor>) {
    let Some(&n) = LENGTHS.get(depth) else {
        return;
    };
    if a.len() < n || b.len() < n {
        return;
    }
    let in_b = once(b, n);
    let in_a = once(a, n);
    let pairs: Vec<Anchor> = a
        .windows(n)
        .enumerate()
        .filter_map(|(i, gram)| {
            in_a.get(gram).copied().flatten()?;
            let j = in_b.get(gram).copied().flatten()?;
            Some(Anchor { a: i, b: j })
        })
        .collect();
    let mut anchors = chain(&pairs);
    // A stretch that stands alone, far from the line of its neighbours, is chance.
    let agrees = |x: Anchor, y: Anchor| {
        let (da, db) = (x.a.abs_diff(y.a), x.b.abs_diff(y.b));
        da < 300 && db < 300 && da.abs_diff(db) <= 3 + da.max(db) / 4
    };
    let kept: Vec<bool> = (0..anchors.len())
        .map(|i| {
            // At least two others on the same line, one of which is not the same words shifted.
            let from = i.saturating_sub(n + 4);
            let to = (i + n + 5).min(anchors.len());
            anchors[from..to]
                .iter()
                .any(|&other| agrees(anchors[i], other) && anchors[i].a.abs_diff(other.a) >= 3)
        })
        .collect();
    let mut keep = kept.into_iter();
    anchors.retain(|_| keep.next().unwrap_or(false));

    let mut previous = Anchor { a: 0, b: 0 };
    let ends = anchors.iter().copied().chain([Anchor {
        a: a.len(),
        b: b.len(),
    }]);
    for (i, next) in ends.enumerate() {
        if next.a >= previous.a + SMALL_GAP && next.b >= previous.b + SMALL_GAP {
            // With no anchor at all, the next length looks at the same ground.
            search(
                &a[previous.a..next.a],
                &b[previous.b..next.b],
                (offset.0 + previous.a, offset.1 + previous.b),
                depth + 1,
                out,
            );
        }
        if i < anchors.len() {
            out.push(Anchor {
                a: offset.0 + next.a,
                b: offset.1 + next.b,
            });
            previous = Anchor {
                a: next.a + 1,
                b: next.b + 1,
            };
        }
    }
}

/// The anchors between what was heard and the text, both as classes without spaces, strictly
/// growing in both.
pub fn anchors(heard: &[u8], text: &[u8]) -> Vec<Anchor> {
    let mut out = Vec::new();
    search(heard, text, (0, 0), 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters that do not repeat themselves.
    fn letters(seed: u64, n: usize) -> Vec<u8> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                (x >> 60) as u8
            })
            .collect()
    }

    #[test]
    fn a_chapter_in_the_middle_of_a_book_with_an_intro_and_mistakes() {
        let book = letters(1, 20_000);
        let mut heard = letters(2, 300);
        for (i, &c) in book[8_000..11_000].iter().enumerate() {
            // Every 23rd letter heard wrong, every 41st not at all.
            if i % 41 != 7 {
                heard.push(if i % 23 == 11 { (c + 1) % 16 } else { c });
            }
        }
        heard.extend(letters(3, 300));
        let found = anchors(&heard, &book);
        assert!(found.len() > 300, "{}", found.len());
        assert!(found.windows(2).all(|w| w[0].a < w[1].a && w[0].b < w[1].b));
        for anchor in &found {
            assert!((8_000..11_000).contains(&anchor.b), "{anchor:?}");
            assert!(
                (anchor.b - 8_000 + 300).abs_diff(anchor.a) < 90,
                "{anchor:?}"
            );
        }
    }

    #[test]
    fn nothing_in_common_is_no_anchor() {
        assert!(anchors(&letters(4, 5_000), &letters(5, 5_000)).is_empty());
        assert!(anchors(&[], &letters(5, 50)).is_empty());
        assert!(anchors(&[1; 500], &[1; 500]).is_empty());
    }
}
