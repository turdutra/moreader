//! The log mel features NeMo's convolutional models were trained on
//! (`AudioToMelSpectrogramPreprocessor`): pre-emphasis 0.97, a 20 ms Hann window every 10 ms, a
//! 512 point FFT, 64 Slaney mel bands, the natural log, and each band brought to mean 0 and
//! deviation 1 over the piece.

use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

pub const MELS: usize = 64;
/// Samples between two frames (10 ms).
pub const HOP: usize = 160;
const WINDOW: usize = 320;
const FFT: usize = 512;
const PREEMPHASIS: f32 = 0.97;

pub struct Mel {
    window: Vec<f32>,
    /// For each band: the first bin and the weights from there on.
    filters: Vec<(usize, Vec<f32>)>,
    fft: Arc<dyn Fft<f32>>,
}

fn hz_to_mel(hz: f64) -> f64 {
    let linear = 200.0 / 3.0;
    if hz < 1000.0 {
        hz / linear
    } else {
        1000.0 / linear + (hz / 1000.0).ln() / (6.4f64.ln() / 27.0)
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    let linear = 200.0 / 3.0;
    let start = 1000.0 / linear;
    if mel < start {
        mel * linear
    } else {
        1000.0 * ((6.4f64.ln() / 27.0) * (mel - start)).exp()
    }
}

impl Default for Mel {
    fn default() -> Self {
        // A symmetric window in the middle of the FFT, as `torch.hann_window(periodic=False)`
        // centred by `torch.stft`.
        let mut window = vec![0.0; FFT];
        let offset = (FFT - WINDOW) / 2;
        for n in 0..WINDOW {
            let angle = 2.0 * std::f64::consts::PI * n as f64 / (WINDOW - 1) as f64;
            window[offset + n] = (0.5 - 0.5 * angle.cos()) as f32;
        }
        let top = hz_to_mel(8000.0);
        let edges: Vec<f64> = (0..MELS + 2)
            .map(|i| mel_to_hz(top * i as f64 / (MELS + 1) as f64))
            .collect();
        let filters = (0..MELS)
            .map(|m| {
                let (low, centre, high) = (edges[m], edges[m + 1], edges[m + 2]);
                let norm = 2.0 / (high - low);
                let weights: Vec<f32> = (0..=FFT / 2)
                    .map(|k| {
                        let hz = k as f64 * 16_000.0 / FFT as f64;
                        let rising = (hz - low) / (centre - low);
                        let falling = (high - hz) / (high - centre);
                        (rising.min(falling).max(0.0) * norm) as f32
                    })
                    .collect();
                let first = weights.iter().position(|&w| w > 0.0).unwrap_or(0);
                let last = weights.iter().rposition(|&w| w > 0.0).unwrap_or(0);
                (first, weights[first..=last].to_vec())
            })
            .collect();
        Self {
            window,
            filters,
            fft: FftPlanner::new().plan_fft_forward(FFT),
        }
    }
}

impl Mel {
    /// `samples.len() / HOP + 1` frames, as `[band][frame]` in one vector, and their number.
    pub fn features(&self, samples: &[f32]) -> (Vec<f32>, usize) {
        let frames = samples.len() / HOP + 1;
        let mut signal = vec![0.0f32; samples.len() + FFT];
        let pad = FFT / 2;
        for (i, &s) in samples.iter().enumerate() {
            let before = if i == 0 { 0.0 } else { samples[i - 1] };
            signal[pad + i] = s - PREEMPHASIS * before;
        }
        let mut values = vec![0.0f32; MELS * frames];
        let mut buffer = vec![Complex::new(0.0f32, 0.0); FFT];
        let mut scratch = vec![Complex::new(0.0f32, 0.0); self.fft.get_inplace_scratch_len()];
        let mut power = [0.0f32; FFT / 2 + 1];
        for f in 0..frames {
            let at = f * HOP;
            for (i, c) in buffer.iter_mut().enumerate() {
                *c = Complex::new(signal[at + i] * self.window[i], 0.0);
            }
            self.fft.process_with_scratch(&mut buffer, &mut scratch);
            for (p, c) in power.iter_mut().zip(&buffer) {
                *p = c.norm_sqr();
            }
            for (m, (first, weights)) in self.filters.iter().enumerate() {
                let energy: f32 = weights
                    .iter()
                    .zip(&power[*first..])
                    .map(|(w, p)| w * p)
                    .sum();
                values[m * frames + f] = (energy + 2.0f32.powi(-24)).ln();
            }
        }
        for band in values.chunks_exact_mut(frames) {
            let mean = band.iter().map(|&v| f64::from(v)).sum::<f64>() / frames as f64;
            let squares: f64 = band.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum();
            let deviation = (squares / (frames.max(2) - 1) as f64).sqrt() + 1e-5;
            for v in band {
                *v = ((f64::from(*v) - mean) / deviation) as f32;
            }
        }
        (values, frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_is_loudest_in_its_band_and_silence_is_finite() {
        let mel = Mel::default();
        // Half a second of silence, then half a second of 1000 Hz (mel 15 of 45.2, band 21).
        let mut samples = vec![0.0f32; 8_000];
        samples.extend((0..8_000).map(|i| (i as f32 * std::f32::consts::TAU / 16.0).sin()));
        let (values, frames) = mel.features(&samples);
        assert_eq!(frames, 101);
        assert!(values.iter().all(|v| v.is_finite()));
        let loudest = (0..MELS)
            .max_by(|&a, &b| values[a * frames + 75].total_cmp(&values[b * frames + 75]))
            .unwrap();
        assert!((20..=22).contains(&loudest), "band {loudest}");
        for m in 0..MELS {
            let mean: f32 = values[m * frames..(m + 1) * frames].iter().sum::<f32>() / 101.0;
            assert!(mean.abs() < 1e-4);
        }
        let (silent, _) = mel.features(&[0.0; 320]);
        assert!(silent.iter().all(|v| v.is_finite()));
    }
}
