//! Trial only: what the decoder, the mel features and the model make of the first 34 s of a file.

use align::model::{Acoustic, CONTEXT, CORE};
use std::path::PathBuf;

fn write(path: PathBuf, values: &[f32]) {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(path, bytes).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (model, audio, out) = (
        PathBuf::from(&args[0]),
        PathBuf::from(&args[1]),
        PathBuf::from(&args[2]),
    );
    let mut samples = Vec::new();
    align::audio::decode(&audio, &mut |piece| {
        samples.extend_from_slice(piece);
        Ok(())
    })
    .unwrap();
    write(out.join("decoded.f32"), &samples);
    samples.truncate(CORE + 2 * CONTEXT);
    let (mel, _) = align::mel::Mel::default().features(&samples);
    write(out.join("mel.f32"), &mel);
    let model = align::QuartzNet::load(&model).unwrap();
    write(out.join("logprobs.f32"), &model.logprobs(&samples).unwrap());
}
