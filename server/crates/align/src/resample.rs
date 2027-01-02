//! To 16 kHz mono, piece by piece: a windowed sinc read from a table.

use std::collections::VecDeque;

/// What the speech models hear.
pub const RATE: u32 = 16_000;

/// Zero crossings of the sinc on each side.
const ZEROS: f64 = 16.0;
/// Table entries per zero crossing.
const STEPS: usize = 512;

/// Resamples one stream of mono samples to [`RATE`].
pub struct Resampler {
    /// Input samples per output sample.
    step: f64,
    /// Input samples on each side of an output sample.
    half: usize,
    /// `sinc(x) * window(x)` for x from 0 to [`ZEROS`].
    table: Vec<f32>,
    /// Input still needed; `buffer[0]` is input sample `start`.
    buffer: VecDeque<f32>,
    start: i64,
    /// The next output sample.
    next: u64,
    /// Below 1 when downsampling, so that nothing folds back.
    cutoff: f64,
    same: bool,
}

impl Resampler {
    /// `None` for a rate no audiobook has.
    pub fn new(from: u32) -> Option<Self> {
        if !(4_000..=384_000).contains(&from) {
            return None;
        }
        let step = f64::from(from) / f64::from(RATE);
        let cutoff = (1.0 / step).min(1.0) * 0.95;
        let half = (ZEROS / cutoff).ceil() as usize;
        let table = (0..=(ZEROS as usize) * STEPS)
            .map(|i| {
                let x = i as f64 / STEPS as f64;
                let sinc = if x == 0.0 {
                    1.0
                } else {
                    (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                };
                let w = 0.5 + 0.5 * (std::f64::consts::PI * x / ZEROS).cos();
                (sinc * w) as f32
            })
            .collect();
        Some(Self {
            step,
            half,
            table,
            buffer: VecDeque::new(),
            start: 0,
            next: 0,
            cutoff,
            same: from == RATE,
        })
    }

    /// Takes input and appends what can be said to `out`.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.same {
            out.extend_from_slice(input);
            return;
        }
        self.buffer.extend(input);
        self.drain(out, false);
    }

    /// The end of the stream.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if !self.same {
            self.drain(out, true);
        }
    }

    fn drain(&mut self, out: &mut Vec<f32>, end: bool) {
        let available = self.start + self.buffer.len() as i64;
        loop {
            let centre = self.next as f64 * self.step;
            let first = centre.floor() as i64 - self.half as i64 + 1;
            let last = centre.floor() as i64 + self.half as i64;
            if centre >= available as f64 || (!end && last >= available) {
                break;
            }
            let mut sum = 0.0f32;
            for i in first.max(self.start)..=last.min(available - 1) {
                let x = (i as f64 - centre).abs() * self.cutoff;
                if x < ZEROS {
                    let at = x * STEPS as f64;
                    let below = at as usize;
                    let part = (at - below as f64) as f32;
                    let a = self.table[below];
                    let b = self.table.get(below + 1).copied().unwrap_or(0.0);
                    sum += self.buffer[(i - self.start) as usize] * (a + (b - a) * part);
                }
            }
            out.push(sum * self.cutoff as f32);
            self.next += 1;
        }
        let needed = (self.next as f64 * self.step).floor() as i64 - self.half as i64;
        while self.start < needed && !self.buffer.is_empty() {
            self.buffer.pop_front();
            self.start += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64, seconds: f64) -> Vec<f32> {
        (0..(f64::from(rate) * seconds) as usize)
            .map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate)).sin() as f32)
            .collect()
    }

    #[test]
    fn a_tone_stays_a_tone_whatever_the_pieces() {
        for rate in [8_000, 22_050, 44_100, 48_000] {
            let input = tone(rate, 440.0, 1.0);
            let mut whole = Vec::new();
            let mut r = Resampler::new(rate).unwrap();
            r.push(&input, &mut whole);
            r.finish(&mut whole);
            assert!(whole.len().abs_diff(16_000) <= 1, "{rate}: {}", whole.len());
            let expected = tone(RATE, 440.0, 1.0);
            for i in 200..15_800 {
                assert!((whole[i] - expected[i]).abs() < 0.02, "{rate} at {i}");
            }
            let mut pieces = Vec::new();
            let mut r = Resampler::new(rate).unwrap();
            for chunk in input.chunks(777) {
                r.push(chunk, &mut pieces);
            }
            r.finish(&mut pieces);
            assert_eq!(whole, pieces);
        }
    }

    #[test]
    fn what_cannot_be_heard_at_16_khz_is_taken_out() {
        let input = tone(44_100, 12_000.0, 0.5);
        let mut out = Vec::new();
        let mut r = Resampler::new(44_100).unwrap();
        r.push(&input, &mut out);
        assert!(out[200..7_000].iter().all(|s| s.abs() < 0.02));
        assert!(Resampler::new(0).is_none());
    }
}
