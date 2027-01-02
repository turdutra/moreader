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

/// Lays `labels` over the frames `from..to`, all of them and in order. `None` when there are
/// fewer frames than the labels need, or more cells than `max_cells`.
pub fn align(
    emissions: &Emissions,
    from: usize,
    to: usize,
    labels: &[u16],
    blank: usize,
    max_cells: usize,
) -> Option<Vec<Said>> {
    let frames = to.checked_sub(from)?;
    let n = labels.len();
    let states = 2 * n + 1;
    if n == 0 || to > emissions.frames() || frames.checked_mul(states)? > max_cells {
        return None;
    }
    // State 2i is the blank before label i, state 2i + 1 is label i.
    let mut score = vec![f32::NEG_INFINITY; states];
    let mut next = vec![f32::NEG_INFINITY; states];
    // How many states back the best way came from.
    let mut back = vec![0u8; frames * states];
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
        // Only states that can be reached by now and can still reach the end.
        let low = states.saturating_sub(2 * (frames - t) + 1);
        let high = (2 * t + 2).min(states);
        next.fill(f32::NEG_INFINITY);
        for s in low..high {
            let (mut value, mut step) = if t == 0 { (0.0, 0) } else { (score[s], 0) };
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
    let mut said = vec![
        Said {
            first: usize::MAX,
            last: 0,
            fit: 0.0
        };
        n
    ];
    for t in (0..frames).rev() {
        if state % 2 == 1 {
            let label = &mut said[state / 2];
            let at = from + t;
            if label.first == usize::MAX {
                label.last = at;
            }
            label.first = at;
            if labels[state / 2] != STAR {
                let value = emissions.frame(at)[usize::from(labels[state / 2])];
                let fit =
                    (Emissions::logprob(value) - Emissions::logprob(emissions.best(at).1)).exp();
                label.fit = label.fit.max(fit);
            }
        }
        state -= usize::from(back[t * states + state]);
    }
    said.iter().all(|s| s.first != usize::MAX).then_some(said)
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
        let said = align(&e, 0, 11, &[1, 2, 2, 3], 0, 1000).unwrap();
        let places: Vec<_> = said.iter().map(|s| (s.first, s.last)).collect();
        assert_eq!(places, [(2, 3), (5, 5), (8, 8), (9, 9)]);
        assert!(said.iter().all(|s| s.fit > 0.99));
    }

    #[test]
    fn a_star_takes_what_is_not_in_the_text() {
        // "4 4 4 4" is said before the text and after it.
        let e = heard(&[4, 0, 4, 0, 4, 0, 1, 2, 3, 0, 4, 4, 0]);
        let said = align(&e, 0, 13, &[STAR, 1, 2, 3, STAR], 0, 1000).unwrap();
        assert_eq!(said[1].first, 6);
        assert_eq!(said[3].last, 8);
        assert!(said[1..4].iter().all(|s| s.fit > 0.99));
    }

    #[test]
    fn a_letter_that_was_not_said_fits_badly() {
        let e = heard(&[1, 0, 2, 0]);
        let said = align(&e, 0, 4, &[1, 4], 0, 1000).unwrap();
        assert!(said[1].fit < 0.01);
    }

    #[test]
    fn what_cannot_be_is_none() {
        let e = heard(&[1, 2, 3]);
        assert!(align(&e, 0, 3, &[1, 2, 3, 1], 0, 1000).is_none());
        assert!(align(&e, 0, 3, &[1], 0, 2).is_none());
        assert!(align(&e, 0, 4, &[1], 0, 1000).is_none());
        assert!(align(&e, 2, 1, &[1], 0, 1000).is_none());
        assert!(align(&e, 0, 3, &[], 0, 1000).is_none());
        // The same letter twice needs a blank between.
        assert!(align(&heard(&[1, 1]), 0, 2, &[1, 1], 0, 1000).is_none());
    }
}
