//! To 16 kHz mono, piece by piece: a windowed sinc, worked out once for each place an output
//! sample can have between two input samples.

/// What the speech models hear.
pub const RATE: u32 = 16_000;

/// Zero crossings of the sinc on each side.
const ZEROS: f64 = 16.0;
/// Most places between two input samples that have weights of their own. The rates audiobooks have
/// need at most 640 (11,025 Hz); for others the nearest place below is taken.
const MAX_PHASES: u64 = 1024;
/// So many products are added side by side: the compiler makes vector instructions of them.
const LANES: usize = 8;

/// Resamples one stream of mono samples to [`RATE`].
pub struct Resampler {
    from: u64,
    /// Input samples on each side of an output sample.
    half: usize,
    phases: u64,
    /// For each phase, `taps` weights.
    weights: Vec<f32>,
    /// `2 * half`, rounded up to whole [`LANES`].
    taps: usize,
    /// Input still needed; `buffer[0]` is input sample `start`. Before the first and after the last
    /// sample it is silent.
    buffer: Vec<f32>,
    start: i64,
    /// Input samples taken so far.
    taken: u64,
    /// The next output sample.
    next: u64,
}

fn greatest_common_divisor(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        greatest_common_divisor(b, a % b)
    }
}

impl Resampler {
    /// `None` for a rate no audiobook has.
    pub fn new(from: u32) -> Option<Self> {
        if !(4_000..=384_000).contains(&from) {
            return None;
        }
        let (from, to) = (u64::from(from), u64::from(RATE));
        let step = from as f64 / to as f64;
        // Below 1 when downsampling, so that nothing folds back.
        let cutoff = (1.0 / step).min(1.0) * 0.95;
        let half = (ZEROS / cutoff).ceil() as usize;
        let taps = (2 * half).next_multiple_of(LANES);
        let phases = (to / greatest_common_divisor(from, to)).min(MAX_PHASES);
        let weight = |distance: f64| {
            let x = distance.abs() * cutoff;
            if x >= ZEROS {
                return 0.0;
            }
            let angle = std::f64::consts::PI * x;
            let sinc = if x == 0.0 { 1.0 } else { angle.sin() / angle };
            (sinc * (0.5 + 0.5 * (angle / ZEROS).cos()) * cutoff) as f32
        };
        let weights = if from == to {
            Vec::new()
        } else {
            (0..phases)
                .flat_map(|phase| {
                    let centre = phase as f64 / phases as f64 + half as f64 - 1.0;
                    (0..taps).map(move |i| weight(i as f64 - centre))
                })
                .collect()
        };
        Some(Self {
            from,
            half,
            phases,
            weights,
            taps,
            buffer: vec![0.0; half],
            start: -(half as i64),
            taken: 0,
            next: 0,
        })
    }

    /// Takes input and appends what can be said to `out`.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.weights.is_empty() {
            out.extend_from_slice(input);
            return;
        }
        self.buffer.extend_from_slice(input);
        self.taken += input.len() as u64;
        self.drain(out);
    }

    /// The end of the stream.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if !self.weights.is_empty() {
            self.buffer.resize(self.buffer.len() + self.taps, 0.0);
            self.drain(out);
        }
    }

    fn drain(&mut self, out: &mut Vec<f32>) {
        let to = u64::from(RATE);
        let first = |next: u64| (next * self.from / to) as i64 - self.half as i64 + 1;
        // Not beyond the input: what follows it in the buffer is the silence at the end.
        while self.next * self.from < self.taken * to {
            let at = (first(self.next) - self.start) as usize;
            let Some(samples) = self.buffer.get(at..at + self.taps) else {
                break;
            };
            let phase = (self.next * self.from % to * self.phases / to) as usize;
            out.push(dot(
                samples,
                &self.weights[phase * self.taps..][..self.taps],
            ));
            self.next += 1;
        }
        let gone = (first(self.next) - self.start).clamp(0, self.buffer.len() as i64);
        self.buffer.drain(..gone as usize);
        self.start += gone;
    }
}

/// The sum of the products. Both are whole [`LANES`] long.
fn dot(samples: &[f32], weights: &[f32]) -> f32 {
    let mut sums = [0.0f32; LANES];
    let (samples, _) = samples.as_chunks::<LANES>();
    let (weights, _) = weights.as_chunks::<LANES>();
    for (a, b) in samples.iter().zip(weights) {
        for lane in 0..LANES {
            sums[lane] += a[lane] * b[lane];
        }
    }
    sums.iter().sum()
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
        // 44,056 Hz has more places between two samples than have weights.
        for rate in [8_000, 11_025, 22_050, 44_056, 44_100, 48_000] {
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

    /// A book of 200 hours at the highest rate does not overflow the count of its samples.
    #[test]
    fn the_end_of_a_very_long_stream_is_still_counted_right() {
        let last: u64 = 200 * 3600 * 384_000;
        assert!(last.checked_mul(u64::from(RATE)).is_some());
    }
}
