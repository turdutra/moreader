//! MP3, AAC (M4B/M4A) and FLAC to 16 kHz mono, a packet at a time.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::Fail;
use crate::resample::Resampler;

/// Most channels of one packet that are mixed down.
const MAX_CHANNELS: usize = 8;
/// A file with this many broken packets in a row is given up.
const MAX_BROKEN: usize = 200;

/// Decodes `path` and hands its samples to `sink` in pieces. A parser that panics is an error of
/// this file (ADR 0017).
pub fn decode(path: &Path, sink: &mut dyn FnMut(&[f32]) -> Result<(), Fail>) -> Result<(), Fail> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode_inner(path, sink)))
        .unwrap_or_else(|_| {
            Err(Fail::new(format!(
                "{}: the decoder gave up",
                path.display()
            )))
        })
}

fn decode_inner(path: &Path, sink: &mut dyn FnMut(&[f32]) -> Result<(), Fail>) -> Result<(), Fail> {
    // The file's name only: the message is shown to the admin.
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fail = |e: &dyn std::fmt::Display| Fail::new(format!("{name}: {e}"));
    // Opus, Ogg and HE-AAC with its extension announced end here.
    let unreadable = |e: &dyn std::fmt::Display| {
        Fail::new(format!(
            "this recording cannot be read ({name}: {e}). MP3, FLAC and AAC-LC can; HE-AAC, Opus \
             and Ogg cannot"
        ))
    };
    let file = File::open(path).map_err(|e| fail(&e))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| unreadable(&e))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| fail(&"no audio in it"))?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| fail(&"no audio in it"))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| unreadable(&e))?;

    let mut resampler: Option<(u32, Resampler)> = None;
    let (mut interleaved, mut mono, mut out) = (Vec::<f32>::new(), Vec::new(), Vec::new());
    let mut broken = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A file cut short: what was read counts.
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(fail(&e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(Error::DecodeError(e)) => {
                broken += 1;
                if broken > MAX_BROKEN {
                    return Err(fail(&e));
                }
                continue;
            }
            Err(e) => return Err(fail(&e)),
        };
        broken = 0;
        let rate = buffer.spec().rate();
        let channels = buffer.spec().channels().count();
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(fail(&"too many channels"));
        }
        interleaved.resize(buffer.samples_interleaved(), 0.0);
        buffer.copy_to_slice_interleaved(&mut interleaved);
        mono.clear();
        mono.extend(
            interleaved
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32)
                // A broken stream may answer with NaN, which would spread through the window.
                .map(|s| {
                    if s.is_finite() {
                        s.clamp(-2.0, 2.0)
                    } else {
                        0.0
                    }
                }),
        );
        if resampler.as_ref().is_none_or(|(r, _)| *r != rate) {
            let new = Resampler::new(rate).ok_or_else(|| fail(&"unusable sample rate"))?;
            resampler = Some((rate, new));
        }
        out.clear();
        if let Some((_, r)) = resampler.as_mut() {
            r.push(&mono, &mut out);
        }
        sink(&out)?;
    }
    if let Some((_, r)) = resampler.as_mut() {
        out.clear();
        r.finish(&mut out);
        sink(&out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
    use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};

    /// What an MP4 says of its AAC (`AudioSpecificConfig`), and the rate the decoder then answers
    /// at.
    fn rate(config: &[u8]) -> Option<u32> {
        let mut params = AudioCodecParameters::new();
        params
            .for_codec(CODEC_ID_AAC)
            .with_sample_rate(44_100)
            .with_extra_data(config.into());
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .ok()?;
        decoder.codec_params().sample_rate
    }

    /// HE-AAC must never give wrong times in silence (ADR 0040).
    #[test]
    fn he_aac_is_refused_or_read_at_the_rate_of_its_core() {
        // AAC-LC at 44100 Hz, stereo.
        assert_eq!(rate(&[0x12, 0x10]), Some(44_100));
        // SBR announced: object type 5, a core of 22050 Hz, extended to 44100 Hz.
        assert_eq!(rate(&[0x2b, 0x92, 0x08, 0x00]), None);
        // SBR not announced: the config names the core (AAC-LC, 22050 Hz) and is read at that
        // rate, whatever the container says, so a second stays a second.
        assert_eq!(rate(&[0x13, 0x90]), Some(22_050));
    }
}
