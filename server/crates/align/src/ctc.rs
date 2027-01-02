//! CTC forced alignment of a short stretch of text over a short stretch of the model's answer.

/// A label that matches anything, at a price: audio that is not in the text.
pub const STAR: u16 = u16::MAX;
/// What a frame under [`STAR`] costs below the best letter of that frame (natural log).
const STAR_PENALTY: f32 = 1.5;

/// The model's answers, kept small: minus the log probability in eighths, one byte each.
pub struct Emissions {
    pub classes: usize,
    values: Vec<u8>,
}

impl Emissions {
    pub fn new(classes: usize) -> Self {
        Self {
            classes,
            values: Vec::new(),
        }
    }

    pub fn push(&mut self, logprobs: &[f32]) {
        self.values
            .extend(logprobs.iter().map(|&p| (-p * 8.0).clamp(0.0, 255.0) as u8));
    }

    pub fn frames(&self) -> usize {
        self.values.len() / self.classes
    }

    pub fn frame(&self, t: usize) -> &[u8] {
        &self.values[t * self.classes..(t + 1) * self.classes]
    }

    pub fn logprob(value: u8) -> f32 {
        f32::from(value) * -0.125
    }

    /// The likeliest class of a frame and its value.
    pub fn best(&self, t: usize) -> (usize, u8) {
        self.frame(t)
            .iter()
            .enumerate()
            .min_by_key(|&(_, &v)| v)
            .map_or((0, 0), |(c, &v)| (c, v))
    }
}

/// Where one label was said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Said {
    pub first: usize,
    /// The last frame of it.
    pub last: usize,
    /// The probability of the letter against the likeliest of the frame, where it fitted best.
    pub fit: f32,
}

/// Steps back in the table that are no small number of states.
const INTO_GAP: u8 = 3;
const OUT_OF_GAP: u8 = 4;

/// Lays `labels` over the frames `from..to` in order. All of them are said, except around `gap`:
/// that label (a [`STAR`]) may be entered from anywhere before it and left to anywhere after it,
/// so that text at an open end, or a stretch that the audio skips, is left unsaid instead of
/// being squeezed in. A label that was not said is `None`.
///
/// `None` when there are fewer frames than the labels need, or more cells than `max_cells`.
pub fn align(
    emissions: &Emissions,
    from: usize,
    to: usize,
    labels: &[u16],
    gap: Option<usize>,
    blank: usize,
    max_cells: usize,
) -> Option<Vec<Option<Said>>> {
    let frames = to.checked_sub(from)?;
    let n = labels.len();
    let states = 2 * n + 1;
    if n == 0 || to > emissions.frames() || frames.checked_mul(states)? > max_cells {
        return None;
    }
    // State 2i is the blank before label i, state 2i + 1 is label i.
    let mut score = vec![f32::NEG_INFINITY; states];
    let mut next = vec![f32::NEG_INFINITY; states];
    // How many states back the best way came from, or one of the two steps of the gap.
    let mut back = vec![0u8; frames * states];
    let gap = gap.map(|label| 2 * label + 1).filter(|&g| g < states);
    // For each frame, where the gap was entered from.
    let mut entered = vec![0usize; if gap.is_some() { frames } else { 0 }];
    for t in 0..frames {
        let frame = emissions.frame(from + t);
        let best = Emissions::logprob(emissions.best(from + t).1);
        let emit = |state: usize| {
            if state % 2 == 0 {
                Emissions::logprob(frame[blank])
            } else if labels[state / 2] == STAR {
                best - STAR_PENALTY
            } else {
                Emissions::logprob(frame[usize::from(labels[state / 2])])
            }
        };
        // Only states that can be reached by now and can still reach the end; with a gap,
        // states can be jumped.
        let (low, high) = match gap {
            Some(_) => (0, states),
            None => (
                states.saturating_sub(2 * (frames - t) + 1),
                (2 * t + 2).min(states),
            ),
        };
        let before_gap = gap.filter(|_| t > 0).and_then(|g| {
            (0..g)
                .max_by(|&a, &b| score[a].total_cmp(&score[b]))
                .map(|from| (from, score[from]))
        });
        next.fill(f32::NEG_INFINITY);
        for s in low..high {
            // A way begins before the first label or on it.
            let (mut value, mut step) = if t > 0 {
                (score[s], 0)
            } else if s < 2 {
                (0.0, 0)
            } else {
                (f32::NEG_INFINITY, 0)
            };
            if t > 0 {
                if s >= 1 && score[s - 1] > value {
                    (value, step) = (score[s - 1], 1);
                }
                // Past the blank, unless the same letter twice.
                if s % 2 == 1
                    && s >= 2
                    && labels[s / 2] != labels[s / 2 - 1]
                    && score[s - 2] > value
                {
                    (value, step) = (score[s - 2], 2);
                }
                if let Some(g) = gap {
                    if s == g
                        && let Some((from, into)) = before_gap
                        && into > value
                    {
                        (value, step) = (into, INTO_GAP);
                        entered[t] = from;
                    }
                    if s > g && score[g] > value {
                        (value, step) = (score[g], OUT_OF_GAP);
                    }
                }
            }
            next[s] = value + emit(s);
            back[t * states + s] = step;
        }
        std::mem::swap(&mut score, &mut next);
    }
    // It ends on the last label or the blank after it.
    let mut state = if score[states - 1] >= score[states - 2] {
        states - 1
    } else {
        states - 2
    };
    if !score[state].is_finite() {
        return None;
    }
    let mut said: Vec<Option<Said>> = vec![None; n];
    for t in (0..frames).rev() {
        if state % 2 == 1 {
            let at = from + t;
            let label = said[state / 2].get_or_insert(Said {
                first: at,
                last: at,
                fit: 0.0,
            });
            label.first = at;
            if labels[state / 2] != STAR {
                let value = emissions.frame(at)[usize::from(labels[state / 2])];
                let fit =
                    (Emissions::logprob(value) - Emissions::logprob(emissions.best(at).1)).exp();
                label.fit = label.fit.max(fit);
            }
        }
        state = match back[t * states + state] {
            INTO_GAP => entered[t],
            OUT_OF_GAP => gap?,
            step => state - usize::from(step),
        };
    }
    Some(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames that hear `said`: one class each, almost certain. Class 0 is the blank.
    pub fn heard(said: &[usize]) -> Emissions {
        let mut e = Emissions::new(5);
        for &class in said {
            let mut frame = [-12.0f32; 5];
            frame[class] = -0.01;
            e.push(&frame);
        }
        e
    }

    #[test]
    fn letters_fall_where_they_were_heard() {
        let e = heard(&[0, 0, 1, 1, 0, 2, 0, 0, 2, 3, 0]);
        let said = all(align(&e, 0, 11, &[1, 2, 2, 3], None, 0, 1000));
        let places: Vec<_> = said.iter().map(|s| (s.first, s.last)).collect();
        assert_eq!(places, [(2, 3), (5, 5), (8, 8), (9, 9)]);
        assert!(said.iter().all(|s| s.fit > 0.99));
    }

    #[test]
    fn a_star_takes_what_is_not_in_the_text() {
        // "4 4 4 4" is said before the text and after it.
        let e = heard(&[4, 0, 4, 0, 4, 0, 1, 2, 3, 0, 4, 4, 0]);
        let said = all(align(&e, 0, 13, &[STAR, 1, 2, 3, STAR], None, 0, 1000));
        assert_eq!(said[1].first, 6);
        assert_eq!(said[3].last, 8);
        assert!(said[1..4].iter().all(|s| s.fit > 0.99));
    }

    #[test]
    fn a_letter_that_was_not_said_fits_badly() {
        let e = heard(&[1, 0, 2, 0]);
        let said = all(align(&e, 0, 4, &[1, 4], None, 0, 1000));
        assert!(said[1].fit < 0.01);
    }

    #[test]
    fn text_that_is_not_said_is_left_out_at_a_gap() {
        // Heard: something else, then 1 2 3. The text has 4 4 before it that nobody said.
        let e = heard(&[2, 0, 3, 0, 2, 0, 1, 2, 3, 0]);
        let said = align(&e, 0, 10, &[STAR, 4, 4, 1, 2, 3], Some(0), 0, 1000).unwrap();
        assert!(said[1].is_none() && said[2].is_none());
        assert_eq!(said[3].map(|s| s.first), Some(6));
        // After it.
        let e = heard(&[1, 2, 3, 0, 2, 0, 3, 0]);
        let said = align(&e, 0, 8, &[1, 2, 3, 4, 4, STAR], Some(5), 0, 1000).unwrap();
        assert!(said[3].is_none() && said[4].is_none());
        assert_eq!(said[2].map(|s| s.last), Some(2));
        // And in the middle.
        let e = heard(&[1, 2, 0, 3, 4, 0]);
        let said = align(&e, 0, 6, &[1, 2, 2, 2, STAR, 3, 3, 3, 4], Some(4), 0, 1000).unwrap();
        assert_eq!(said[8].map(|s| s.first), Some(4));
        assert!(said.iter().filter(|s| s.is_none()).count() >= 3);
    }

    fn all(said: Option<Vec<Option<Said>>>) -> Vec<Said> {
        said.unwrap().into_iter().map(Option::unwrap).collect()
    }

    #[test]
    fn what_cannot_be_is_none() {
        let e = heard(&[1, 2, 3]);
        assert!(align(&e, 0, 3, &[1, 2, 3, 1], None, 0, 1000).is_none());
        assert!(align(&e, 0, 3, &[1], None, 0, 2).is_none());
        assert!(align(&e, 0, 4, &[1], None, 0, 1000).is_none());
        assert!(align(&e, 2, 1, &[1], None, 0, 1000).is_none());
        assert!(align(&e, 0, 3, &[], None, 0, 1000).is_none());
        // The same letter twice needs a blank between.
        assert!(align(&heard(&[1, 1]), 0, 2, &[1, 1], None, 0, 1000).is_none());
    }
}
