//! The speech model: for a piece of audio, the probability of each letter every 20 ms.
//!
//! A voice model is a folder with `model.onnx` and `vocab.txt` (`<token> <id>` per line, `▁` the
//! space, `<blk>` the CTC blank), as the ONNX exports of NeMo's QuartzNet 15x5 have them, and
//! optionally `voice.json` (`{"language": "en"}`).

use std::path::Path;
use std::sync::Arc;

use tract_onnx::prelude::*;

use crate::Fail;
use crate::mel::{HOP, MELS, Mel};
use crate::resample::RATE;

/// Samples of one frame of the model's answer (20 ms).
pub const FRAME: usize = 2 * HOP;
/// Seconds of audio whose answer is kept of each window.
const CORE_SECONDS: usize = 30;
/// Seconds of audio on each side that the model hears and whose answer is thrown away: it places
/// letters badly near the edges of what it hears.
const CONTEXT_SECONDS: usize = 2;
pub const CORE: usize = CORE_SECONDS * RATE as usize;
pub const CONTEXT: usize = CONTEXT_SECONDS * RATE as usize;
/// The frames given to the model: a whole window, rounded up to a multiple of 16.
const INPUT_FRAMES: usize = ((CORE + 2 * CONTEXT) / HOP + 1).next_multiple_of(16);
const MAX_VOCAB_BYTES: u64 = 64 * 1024;
const MAX_MODEL_BYTES: u64 = 600 * 1024 * 1024;

/// The letters of a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letters {
    /// By class; `'\0'` for the blank.
    chars: Vec<char>,
    pub blank: usize,
}

impl Letters {
    pub fn parse(vocab: &str) -> Result<Self, Fail> {
        let mut pairs = Vec::new();
        for line in vocab.lines().filter(|l| !l.is_empty()) {
            let (token, id) = line
                .rsplit_once(' ')
                .ok_or_else(|| Fail::new("vocab.txt: a line without an id"))?;
            let id: usize = id
                .parse()
                .map_err(|_| Fail::new("vocab.txt: an id that is no number"))?;
            let c = match token {
                "<blk>" => '\0',
                "▁" => ' ',
                _ => {
                    let mut chars = token.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => c,
                        _ => return Err(Fail::new("vocab.txt: only models of single letters")),
                    }
                }
            };
            pairs.push((id, c));
        }
        pairs.sort_unstable_by_key(|p| p.0);
        if pairs.len() < 2 || pairs.len() > 200 || pairs.iter().enumerate().any(|(i, p)| i != p.0) {
            return Err(Fail::new("vocab.txt: the ids are not 0, 1, 2 and so on"));
        }
        let chars: Vec<char> = pairs.into_iter().map(|p| p.1).collect();
        let blank = chars
            .iter()
            .position(|&c| c == '\0')
            .ok_or_else(|| Fail::new("vocab.txt: no <blk>"))?;
        Ok(Self { chars, blank })
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn char(&self, class: usize) -> char {
        self.chars.get(class).copied().unwrap_or('\0')
    }

    pub fn class(&self, c: char) -> Option<u8> {
        if c == '\0' {
            return None;
        }
        self.chars.iter().position(|&x| x == c).map(|i| i as u8)
    }
}

/// What the alignment needs of a speech model. The real one is [`QuartzNet`]; tests bring their
/// own, so that they need no download.
pub trait Acoustic: Sync {
    fn letters(&self) -> &Letters;

    /// Natural log probabilities, `frames * letters().len()`, with at least
    /// `samples.len() / FRAME` frames. `samples` is at most `CORE + 2 * CONTEXT` long.
    fn logprobs(&self, samples: &[f32]) -> Result<Vec<f32>, Fail>;

    /// About what one run needs, for the memory limit.
    fn bytes_per_thread(&self) -> usize {
        0
    }
}

/// Measured on x86-64 (ADR 0040): four threads peak 118 MB above one, 40 MB each. With room to
/// spare, for their peaks do not always fall together.
pub(crate) const BYTES_PER_THREAD: usize = 75 << 20;

/// A NeMo QuartzNet 15x5 exported to ONNX, run by `tract`.
pub struct QuartzNet {
    plan: Arc<TypedRunnableModel>,
    letters: Letters,
    mel: Mel,
}

impl QuartzNet {
    pub fn load(folder: &Path) -> Result<Self, Fail> {
        let read = |name: &str, cap: u64| -> Result<std::path::PathBuf, Fail> {
            let path = folder.join(name);
            let size = std::fs::metadata(&path)
                .map_err(|e| Fail::new(format!("{}: {e}", path.display())))?
                .len();
            if size > cap {
                return Err(Fail::new(format!("{}: too big", path.display())));
            }
            Ok(path)
        };
        let vocab = std::fs::read_to_string(read("vocab.txt", MAX_VOCAB_BYTES)?)
            .map_err(|e| Fail::new(format!("vocab.txt: {e}")))?;
        let letters = Letters::parse(&vocab)?;
        let path = read("model.onnx", MAX_MODEL_BYTES)?;
        let plan = guard(|| {
            onnx()
                .model_for_path(&path)?
                .with_input_fact(0, f32::fact([1, MELS, INPUT_FRAMES]).into())?
                .into_optimized()?
                .into_runnable()
        })?;
        Ok(Self {
            plan,
            letters,
            mel: Mel::default(),
        })
    }
}

/// A model file that makes `tract` panic is an error.
fn guard<T>(f: impl FnOnce() -> TractResult<T>) -> Result<T, Fail> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .map_err(|_| Fail::new("model.onnx: tract gave up"))?
        .map_err(|e| Fail::new(format!("model.onnx: {e:#}")))
}

impl Acoustic for QuartzNet {
    fn letters(&self) -> &Letters {
        &self.letters
    }

    fn logprobs(&self, samples: &[f32]) -> Result<Vec<f32>, Fail> {
        let (features, frames) = self.mel.features(samples);
        if frames > INPUT_FRAMES {
            return Err(Fail::new("a window too long for the model"));
        }
        // Zero is the mean of each band.
        let mut input = vec![0.0f32; MELS * INPUT_FRAMES];
        let (bands, _) = input.as_chunks_mut::<INPUT_FRAMES>();
        for (to, from) in bands.iter_mut().zip(features.chunks_exact(frames)) {
            to[..frames].copy_from_slice(from);
        }
        let output = guard(|| {
            let input = Tensor::from_shape(&[1, MELS, INPUT_FRAMES], &input)?;
            let output = self.plan.run(tvec!(input.into()))?;
            let view = output[0].to_plain_array_view::<f32>()?;
            if view.shape() != [1, INPUT_FRAMES / 2, self.letters.len()] {
                anyhow_shape(view.shape())?;
            }
            Ok(view.iter().copied().collect::<Vec<f32>>())
        })?;
        Ok(output)
    }

    fn bytes_per_thread(&self) -> usize {
        BYTES_PER_THREAD
    }
}

fn anyhow_shape(shape: &[usize]) -> TractResult<()> {
    Err(TractError::msg(format!(
        "the model answers with the shape {shape:?}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_of_a_model() {
        let letters = Letters::parse("▁ 0\na 1\nb 2\n' 3\n<blk> 4\n").unwrap();
        assert_eq!((letters.len(), letters.blank), (5, 4));
        assert_eq!(letters.class('b'), Some(2));
        assert_eq!(letters.class(' '), Some(0));
        assert_eq!(letters.class('z'), None);
        assert_eq!(letters.class('\0'), None);
        for bad in [
            "",
            "a 0\n",
            "a 0\nb 2\n<blk> 3",
            "ab 0\n<blk> 1",
            "a x\n<blk> 1",
        ] {
            assert!(Letters::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_folder_without_a_model_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(QuartzNet::load(dir.path()).is_err());
        std::fs::write(dir.path().join("vocab.txt"), "a 0\n<blk> 1\n").unwrap();
        std::fs::write(dir.path().join("model.onnx"), b"not a model").unwrap();
        assert!(QuartzNet::load(dir.path()).is_err());
    }
}
