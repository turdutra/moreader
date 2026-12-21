//! Scaling comic pages and covers down to JPEG within a memory budget (ADR 0018, "Memory").
//!
//! The decoded image is the big allocation, so its size is worked out from the header first and
//! an image that does not fit [`BUDGET_BYTES`] is not decoded at all. Scaling is a plain area
//! average that reads the decoded image once and needs two rows of working memory: no
//! intermediate image (`image::imageops::resize` keeps one of *source width × target height* at
//! 16 bytes a pixel, 170 MB for a 6000 px wide page).

use std::io::Cursor;

use image::{
    DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage,
    codecs::jpeg::JpegEncoder,
};

/// The most memory one decode may need: the compressed bytes, the decoded image and the scaled
/// copy together. 88 MiB fits a 24 megapixel JPEG (4000 × 6000) and leaves a request under
/// 100 MB in all.
pub(crate) const BUDGET_BYTES: u64 = 88 * 1024 * 1024;
const MAX_SOURCE_WIDTH: u32 = 16_000;
const MAX_SOURCE_HEIGHT: u32 = 32_000;

/// What became of a request to scale an image down.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Scaled {
    Jpeg(Vec<u8>),
    /// The image is not wider than asked: send it as it is.
    NotWider,
    /// Decoding it would not fit the budget: send it as it is.
    TooLarge,
}

/// The height that goes with `width` for an image of `w` × `h`.
pub(crate) fn height_for(w: u32, h: u32, width: u32) -> u32 {
    let rounded = (u64::from(h) * u64::from(width) + u64::from(w) / 2) / u64::from(w.max(1));
    u32::try_from(rounded).unwrap_or(u32::MAX).max(1)
}

/// For a JPEG that stores its image in several passes, the samples of all its components (in whole
/// blocks); 0 for any other JPEG. The decoder keeps them all as coefficients, 2 bytes each,
/// besides the output (measured with zune-jpeg 0.5 on 4:4:4 and 4:2:0 files).
fn progressive_samples(bytes: &[u8]) -> u64 {
    let mut i = 2; // after the start-of-image marker
    while i + 4 <= bytes.len() && bytes[i] == 0xFF {
        let marker = bytes[i + 1];
        match marker {
            0xC2 | 0xC6 | 0xCA | 0xCE => return frame_samples(&bytes[i + 4..]),
            0xC0 | 0xC1 | 0xC3 | 0xDA => return 0,
            0xFF => {
                i += 1; // fill byte
                continue;
            }
            _ => {}
        }
        i += 2 + usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
    }
    0
}

/// The samples a JPEG frame header (from its precision byte on) asks for.
fn frame_samples(frame: &[u8]) -> u64 {
    let Some(&[_, h1, h0, w1, w0, count]) = frame.first_chunk::<6>() else {
        return 0;
    };
    let height = u64::from(u16::from_be_bytes([h1, h0]));
    let width = u64::from(u16::from_be_bytes([w1, w0]));
    let factors: Vec<(u64, u64)> = frame[6..]
        .as_chunks::<3>()
        .0
        .iter()
        .take(usize::from(count))
        .map(|&[_, sampling, _]| (u64::from(sampling >> 4), u64::from(sampling & 15)))
        .collect();
    let max_h = factors.iter().map(|f| f.0).max().unwrap_or(1).max(1);
    let max_v = factors.iter().map(|f| f.1).max().unwrap_or(1).max(1);
    let units = width.div_ceil(8 * max_h) * height.div_ceil(8 * max_v);
    factors.iter().map(|(h, v)| units * h * v * 64).sum()
}

/// Scale the image in `bytes` down to `width` pixels and encode it as a JPEG. The image is
/// decoded straight from the borrowed bytes. An error means they are not an image the decoder
/// can read.
pub(crate) fn scale_down(bytes: &[u8], width: u32, quality: u8) -> Result<Scaled, String> {
    let reader = reader(bytes)?;
    let format = reader.format();
    let decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if w <= width {
        return Ok(Scaled::NotWider);
    }
    if w > MAX_SOURCE_WIDTH || h > MAX_SOURCE_HEIGHT {
        return Ok(Scaled::TooLarge);
    }
    let height = height_for(w, h, width);
    // What the decoder holds: the decoded image, and for some formats its own working copy.
    // 16-bit and float images are converted pixel by pixel, so they need no second image.
    let decoded = decoder.total_bytes();
    let working = match format {
        Some(ImageFormat::Jpeg) => progressive_samples(bytes).saturating_mul(2),
        Some(ImageFormat::WebP) => decoded,
        _ => 0,
    };
    let need = (bytes.len() as u64)
        .saturating_add(decoded)
        .saturating_add(working)
        .saturating_add(u64::from(width) * u64::from(height) * 3);
    if need > BUDGET_BYTES {
        return Ok(Scaled::TooLarge);
    }
    let image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    let scaled = flatten_scaled(&image, width, height);
    drop(image);
    encode(&scaled, quality).map(Scaled::Jpeg)
}

/// A reader over borrowed bytes, with limits on what a header may ask for.
pub(crate) fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_WIDTH);
    limits.max_image_height = Some(MAX_SOURCE_HEIGHT);
    limits.max_alloc = Some(BUDGET_BYTES);
    reader.limits(limits);
    Ok(reader)
}

pub(crate) fn encode(image: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut jpeg = Vec::new();
    image
        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, quality))
        .map_err(|e| e.to_string())?;
    Ok(jpeg)
}

/// `colour` with opacity `alpha` on white (JPEG has no transparency).
fn on_white([r, g, b, alpha]: [u8; 4]) -> [u8; 3] {
    let a = u32::from(alpha);
    let mix =
        |c: u8| u8::try_from((u32::from(c) * a + 255 * (255 - a) + 127) / 255).unwrap_or(u8::MAX);
    [mix(r), mix(g), mix(b)]
}

/// `image` on a white background, scaled to `width` × `height`, which must not be larger than it.
pub(crate) fn flatten_scaled(image: &DynamicImage, width: u32, height: u32) -> RgbImage {
    let size = image.dimensions();
    let target = (width, height);
    match image {
        DynamicImage::ImageRgb8(b) => area_average(size, target, |x, y| b.get_pixel(x, y).0),
        DynamicImage::ImageLuma8(b) => {
            area_average(size, target, |x, y| [b.get_pixel(x, y).0[0]; 3])
        }
        DynamicImage::ImageRgba8(b) => {
            area_average(size, target, |x, y| on_white(b.get_pixel(x, y).0))
        }
        other => area_average(size, target, |x, y| on_white(other.get_pixel(x, y).0)),
    }
}

/// Every target pixel is the mean of the source area it covers. Positions are counted in units
/// of 1/target of a source pixel, so all weights are whole numbers. A source pixel falls into at
/// most two target pixels in each direction, because the target is not larger.
fn area_average(
    (sw, sh): (u32, u32),
    (tw, th): (u32, u32),
    pixel: impl Fn(u32, u32) -> [u8; 3],
) -> RgbImage {
    let mut out = RgbImage::new(tw, th);
    let (sw64, sh64) = (u64::from(sw), u64::from(sh));
    let (tw64, th64) = (u64::from(tw), u64::from(th));
    // One source row squeezed to the target width, and the sum of such rows.
    let mut row = vec![0u64; tw as usize * 3];
    let mut sum = vec![0u64; tw as usize * 3];
    let total = sw64 * sh64;
    let mut ty = 0u32;
    for y in 0..sh {
        row.fill(0);
        for x in 0..sw {
            let p = pixel(x, y);
            let start = u64::from(x) * tw64;
            let tx = start / sw64;
            let first = ((tx + 1) * sw64 - start).min(tw64);
            let at = tx as usize * 3;
            for (c, value) in p.into_iter().enumerate() {
                row[at + c] += u64::from(value) * first;
                if first < tw64 {
                    row[at + 3 + c] += u64::from(value) * (tw64 - first);
                }
            }
        }
        let start = u64::from(y) * th64;
        let first = ((u64::from(ty) + 1) * sh64 - start).min(th64);
        for (s, r) in sum.iter_mut().zip(&row) {
            *s += r * first;
        }
        if start + th64 >= (u64::from(ty) + 1) * sh64 {
            for tx in 0..tw {
                let at = tx as usize * 3;
                let mean =
                    |c: usize| u8::try_from((sum[at + c] + total / 2) / total).unwrap_or(u8::MAX);
                out.put_pixel(tx, ty, image::Rgb([mean(0), mean(1), mean(2)]));
            }
            ty += 1;
            for (s, r) in sum.iter_mut().zip(&row) {
                *s = r * (th64 - first);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb, Rgba, RgbaImage};

    fn png(image: &RgbaImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn pixels_are_averaged_over_the_area_they_cover() {
        // 4 x 2 to 2 x 1: each target pixel is the mean of a 2 x 2 block.
        let src = ImageBuffer::from_fn(4, 2, |x, y| Rgb([(x * 40 + y * 20) as u8; 3]));
        let out = flatten_scaled(&DynamicImage::ImageRgb8(src), 2, 1);
        assert_eq!(out.get_pixel(0, 0).0, [30; 3]);
        assert_eq!(out.get_pixel(1, 0).0, [110; 3]);
        // 3 to 2: the middle pixel is shared half and half (weights 2:1 and 1:2).
        let src = ImageBuffer::from_fn(3, 1, |x, _| Rgb([[0u8, 90, 180][x as usize]; 3]));
        let out = flatten_scaled(&DynamicImage::ImageRgb8(src), 2, 1);
        assert_eq!(out.get_pixel(0, 0).0, [30; 3]);
        assert_eq!(out.get_pixel(1, 0).0, [150; 3]);
        // The same size changes nothing; odd ratios keep a flat colour flat.
        let flat = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(1013, 757, Rgb([9, 200, 77])));
        for (w, h) in [(1013, 757), (1000, 700), (333, 1), (1, 757)] {
            let out = flatten_scaled(&flat, w, h);
            assert_eq!(out.dimensions(), (w, h));
            assert!(out.pixels().all(|p| p.0 == [9, 200, 77]), "{w}x{h}");
        }
    }

    #[test]
    fn transparency_goes_on_white() {
        let src = DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0])));
        assert!(flatten_scaled(&src, 2, 2).pixels().all(|p| p.0 == [255; 3]));
        let half = DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 128])));
        assert!(
            flatten_scaled(&half, 2, 2)
                .pixels()
                .all(|p| p.0 == [127; 3])
        );
        // A 16-bit image takes the general path.
        let deep = DynamicImage::ImageRgb16(ImageBuffer::from_pixel(4, 4, Rgb([65535u16, 0, 0])));
        assert!(
            flatten_scaled(&deep, 2, 2)
                .pixels()
                .all(|p| p.0 == [255, 0, 0])
        );
    }

    #[test]
    fn pages_are_scaled_down_never_up_and_junk_is_an_error() {
        let big = png(&RgbaImage::from_pixel(1200, 800, Rgba([10, 20, 30, 255])));
        let Scaled::Jpeg(jpeg) = scale_down(&big, 300, 85).unwrap() else {
            panic!("not scaled")
        };
        let scaled = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((scaled.width(), scaled.height()), (300, 200));
        assert_eq!(scale_down(&big, 1200, 85).unwrap(), Scaled::NotWider);
        assert_eq!(scale_down(&big, 4000, 85).unwrap(), Scaled::NotWider);
        assert!(scale_down(b"not an image", 100, 85).is_err());
    }

    #[test]
    fn an_image_that_does_not_fit_the_budget_is_not_decoded() {
        // 6000 x 5200 RGBA is 119 MiB decoded. A flat PNG of it is tiny.
        let huge = png(&RgbaImage::from_pixel(6000, 5200, Rgba([1, 2, 3, 255])));
        assert_eq!(scale_down(&huge, 1200, 85).unwrap(), Scaled::TooLarge);
    }

    #[test]
    fn progressive_jpegs_are_told_apart_and_their_coefficients_counted() {
        // A frame header for 100 x 60 pixels, 4:2:0: 7 x 4 units of 16 x 16.
        let jpeg = |marker: u8| {
            let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, marker, 0, 17];
            jpeg.extend([8, 0, 60, 0, 100, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
            jpeg.extend([0xFF, 0xDA, 0, 2]);
            jpeg
        };
        assert_eq!(progressive_samples(&jpeg(0xC2)), 7 * 4 * 6 * 64);
        assert_eq!(progressive_samples(&jpeg(0xC0)), 0);
        for junk in [&b"\xFF\xD8"[..], b"", b"\xFF\xD8\xFF\xC2\x00\x11\x08"] {
            assert_eq!(progressive_samples(junk), 0);
        }
    }

    #[test]
    fn heights_are_rounded_and_never_zero() {
        assert_eq!(height_for(1200, 800, 300), 200);
        assert_eq!(height_for(1000, 1500, 333), 500);
        assert_eq!(height_for(16_000, 1, 10), 1);
    }
}
