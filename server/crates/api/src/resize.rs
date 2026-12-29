//! Making comic pages and covers smaller: scaled down to JPEG within a memory budget (ADR 0018,
//! "Memory"), or only turned into a JPEG when the original is heavy for its size (ADR 0037).
//!
//! The decoded image is the big allocation, so its size is worked out from the header first and
//! an image that does not fit [`BUDGET_BYTES`] is not decoded at all. Scaling is a plain area
//! average that reads the decoded image once and needs a few rows of working memory: no
//! intermediate image (`image::imageops::resize` keeps one of *source width × target height* at
//! 16 bytes a pixel, 170 MB for a 6000 px wide page).

use std::io::Cursor;

use image::{
    DynamicImage, GenericImageView, GrayImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb,
    RgbImage, codecs::jpeg::JpegEncoder,
};

/// The most memory one decode may need: the compressed bytes, the decoded image and the scaled
/// copy together. 88 MiB fits a 24 megapixel JPEG (4000 × 6000) and leaves a request under
/// 100 MB in all.
pub(crate) const BUDGET_BYTES: u64 = 88 * 1024 * 1024;
const MAX_SOURCE_WIDTH: u32 = 16_000;
const MAX_SOURCE_HEIGHT: u32 = 32_000;

/// The quality of a page that is scaled down. Scaling takes away the finest detail anyway.
const SCALED_QUALITY: u8 = 85;
/// The quality of a page that keeps its size, where screentones and small text show more.
const SAME_SIZE_QUALITY: u8 = 90;
/// An image that is not wider than asked is tried as a JPEG from this size on: below it the
/// original is quick enough, and it is exact.
const HEAVY_BYTES: usize = 1024 * 1024;

/// What became of a request for an image of at most some width. All but the first mean: send the
/// original.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Fitted {
    Jpeg(Vec<u8>),
    /// The image is not wider than asked, nor heavy.
    NotWider,
    /// It is not wider, and a JPEG of it was made but does not save a third: clean line art and
    /// flat colours are smaller as a PNG.
    NotSmaller,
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

/// Whether a PNG or JPEG of this many bytes may become a JPEG of the same size. An animated PNG may
/// not: only its first picture would be left.
fn may_be_reencoded(bytes: &[u8], format: Option<ImageFormat>) -> bool {
    let animated = || {
        bytes[..bytes.len().min(4096)]
            .windows(4)
            .any(|w| w == b"acTL")
    };
    bytes.len() >= HEAVY_BYTES
        && match format {
            Some(ImageFormat::Jpeg) => true,
            Some(ImageFormat::Png) => !animated(),
            _ => false,
        }
}

/// Make a JPEG of the image in `bytes` that is at most `width` pixels wide: scaled down, or, when it
/// is not wider, of the same size if that saves at least a third of a heavy image. The image is
/// decoded straight from the borrowed bytes. An error means they are not an image the decoder can
/// read.
pub(crate) fn fit(bytes: &[u8], width: u32) -> Result<Fitted, String> {
    let reader = reader(bytes)?;
    let format = reader.format();
    let decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    let same_size = w <= width;
    if same_size && !may_be_reencoded(bytes, format) {
        return Ok(Fitted::NotWider);
    }
    let width = width.min(w);
    if w > MAX_SOURCE_WIDTH || h > MAX_SOURCE_HEIGHT {
        return Ok(Fitted::TooLarge);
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
        return Ok(Fitted::TooLarge);
    }
    let image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    if !same_size {
        let scaled = flatten_scaled(&image, width, height);
        drop(image);
        return encode(scaled, SCALED_QUALITY).map(Fitted::Jpeg);
    }
    let jpeg = match image {
        flat @ (DynamicImage::ImageLuma8(_) | DynamicImage::ImageRgb8(_)) => {
            encode(flat, SAME_SIZE_QUALITY)?
        }
        other => encode(flatten_scaled(&other, w, h), SAME_SIZE_QUALITY)?,
    };
    Ok(if jpeg.len() / 2 <= bytes.len() / 3 {
        Fitted::Jpeg(jpeg)
    } else {
        Fitted::NotSmaller
    })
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

/// A JPEG of `image` (gray, or without transparency): in shades of gray if it has no colour (most
/// pages of a manga, also those that were scanned in colour), which takes half the time.
pub(crate) fn encode(image: DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let gray = |p: &Rgb<u8>| p.0[0] == p.0[1] && p.0[1] == p.0[2];
    let image = match image {
        DynamicImage::ImageRgb8(image) if image.pixels().all(gray) => {
            let shades = image.pixels().map(|p| p.0[0]).collect();
            GrayImage::from_raw(image.width(), image.height(), shades)
                .map(DynamicImage::ImageLuma8)
                .ok_or("an image of the wrong size")?
        }
        image => image,
    };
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

/// `image` on a white background, scaled to `width` × `height`, which must not be larger than it:
/// gray if it is stored so, else RGB.
pub(crate) fn flatten_scaled(image: &DynamicImage, width: u32, height: u32) -> DynamicImage {
    let (from, to) = (image.dimensions(), (width, height));
    let rgb = |samples| RgbImage::from_raw(width, height, samples).map(DynamicImage::ImageRgb8);
    let scaled = match image {
        DynamicImage::ImageLuma8(b) => {
            let shades = area_average(from, to, b.rows().map(|row| row.map(|p| p.0)));
            GrayImage::from_raw(width, height, shades).map(DynamicImage::ImageLuma8)
        }
        DynamicImage::ImageRgb8(b) => {
            let rows = b.rows().map(|row| row.map(|p| p.0));
            rgb(area_average(from, to, rows))
        }
        DynamicImage::ImageRgba8(b) => {
            let rows = b.rows().map(|row| row.map(|p| on_white(p.0)));
            rgb(area_average(from, to, rows))
        }
        other => {
            let row = |y| (0..from.0).map(move |x| on_white(other.get_pixel(x, y).0));
            rgb(area_average(from, to, (0..from.1).map(row)))
        }
    };
    // `area_average` returns as many samples as the target has.
    scaled.unwrap_or_default()
}

/// Every target pixel is the mean of the source area it covers. Positions are counted in units
/// of 1/target of a source pixel, so all weights are whole numbers. A source pixel falls into at
/// most two target pixels in each direction, because the target is not larger.
///
/// This is the longest step of making a page (the decoder and the encoder are written for speed),
/// so what is the same for every row is worked out once and nothing is divided in the loops.
fn area_average<const C: usize>(
    (sw, sh): (u32, u32),
    (tw, th): (u32, u32),
    rows: impl Iterator<Item = impl Iterator<Item = [u8; C]>>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(tw as usize * th as usize * C);
    // For each source column: the target column it falls into, how much of it (of `tw`) does, and
    // how much falls into the next one.
    let columns: Vec<(usize, u32, u32)> = (0..u64::from(sw))
        .map(|x| {
            let (sw, tw) = (u64::from(sw), u64::from(tw));
            let start = x * tw;
            let into = start / sw;
            let first = ((into + 1) * sw - start).min(tw);
            // None is larger than `tw`.
            (into as usize, first as u32, (tw - first) as u32)
        })
        .collect();
    let (sh64, th64) = (u64::from(sh), u64::from(th));
    // One source row squeezed to the target width (at most 255 * MAX_SOURCE_WIDTH), with room for
    // the "next one" of the last column, which gets nothing; and the sum of such rows.
    let mut squeezed = vec![[0u32; C]; tw as usize + 1];
    let mut sum = vec![[0u64; C]; tw as usize];
    // The mean is (sum + total / 2) / total, rounded down. All these numbers are far below 2^53,
    // and two different quotients are at least 1 / total > 1e-9 apart: with a nudge smaller than
    // that, and larger than any rounding error, the product with 1 / total rounds down the same.
    let total = u64::from(sw) * sh64;
    let (half, inverse) = (total / 2, 1.0 / total as f64);
    let mean = |sum: u64| ((sum + half) as f64 * inverse + 1e-10) as u8;
    let mut ty = 0u64;
    for (y, row) in (0u64..).zip(rows) {
        squeezed.fill([0; C]);
        for (pixel, &(into, first, rest)) in row.zip(&columns) {
            for c in 0..C {
                squeezed[into][c] += u32::from(pixel[c]) * first;
                squeezed[into + 1][c] += u32::from(pixel[c]) * rest;
            }
        }
        let start = y * th64;
        let first = ((ty + 1) * sh64 - start).min(th64);
        for (sum, row) in sum.iter_mut().zip(&squeezed) {
            for c in 0..C {
                sum[c] += u64::from(row[c]) * first;
            }
        }
        if start + th64 >= (ty + 1) * sh64 {
            out.extend(sum.as_flattened().iter().map(|&sum| mean(sum)));
            ty += 1;
            for (sum, row) in sum.iter_mut().zip(&squeezed) {
                for c in 0..C {
                    sum[c] = u64::from(row[c]) * (th64 - first);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba, RgbaImage};

    fn png(image: &RgbaImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn scaled(image: &DynamicImage, width: u32, height: u32) -> RgbImage {
        flatten_scaled(image, width, height).into_rgb8()
    }

    #[test]
    fn scaling_is_the_exact_mean() {
        let mut seed = 3;
        for (sw, sh, tw, th) in [
            (97u32, 61u32, 40u32, 25u32),
            (64, 64, 64, 64),
            (100, 7, 99, 6),
            (33, 90, 1, 1),
            (50, 41, 25, 41),
        ] {
            let mut sample = || noise(&mut seed, 8);
            let image = RgbImage::from_fn(sw, sh, |_, _| Rgb([sample(), sample(), sample()]));
            // How much of source pixel i is in target pixel t, times both sizes.
            let overlap = |i: u32, s: u32, t: u32, n: u32| {
                let (from, to) = ((i * n).max(t * s), ((i + 1) * n).min((t + 1) * s));
                u64::from(to.saturating_sub(from))
            };
            let mean = |tx, ty, c: usize| {
                let mut sum = 0;
                for (x, y, p) in image.enumerate_pixels() {
                    sum += u64::from(p.0[c]) * overlap(x, sw, tx, tw) * overlap(y, sh, ty, th);
                }
                let total = u64::from(sw * sh);
                u8::try_from((sum + total / 2) / total).unwrap()
            };
            let got = scaled(&DynamicImage::ImageRgb8(image.clone()), tw, th);
            for tx in (0..tw).step_by(7) {
                for ty in (0..th).step_by(5) {
                    let want = [0, 1, 2].map(|c| mean(tx, ty, c));
                    assert_eq!(got.get_pixel(tx, ty).0, want, "{sw}x{sh} to {tw}x{th}");
                }
            }
            // A gray image gives what the same one in RGB gives, and stays gray.
            let gray = DynamicImage::ImageRgb8(image).to_luma8();
            let as_rgb = DynamicImage::ImageLuma8(gray.clone()).into_rgb8();
            let small = flatten_scaled(&DynamicImage::ImageLuma8(gray), tw, th);
            assert!(matches!(small, DynamicImage::ImageLuma8(_)));
            assert_eq!(
                small.into_rgb8(),
                scaled(&DynamicImage::ImageRgb8(as_rgb), tw, th)
            );
        }
        // White stays white, whatever the sizes.
        let white = DynamicImage::ImageLuma8(GrayImage::from_pixel(1601, 907, image::Luma([255])));
        assert!(scaled(&white, 1280, 725).pixels().all(|p| p.0 == [255; 3]));
    }

    #[test]
    fn pixels_are_averaged_over_the_area_they_cover() {
        // 4 x 2 to 2 x 1: each target pixel is the mean of a 2 x 2 block.
        let src = ImageBuffer::from_fn(4, 2, |x, y| Rgb([(x * 40 + y * 20) as u8; 3]));
        let out = scaled(&DynamicImage::ImageRgb8(src), 2, 1);
        assert_eq!(out.get_pixel(0, 0).0, [30; 3]);
        assert_eq!(out.get_pixel(1, 0).0, [110; 3]);
        // 3 to 2: the middle pixel is shared half and half (weights 2:1 and 1:2).
        let src = ImageBuffer::from_fn(3, 1, |x, _| Rgb([[0u8, 90, 180][x as usize]; 3]));
        let out = scaled(&DynamicImage::ImageRgb8(src), 2, 1);
        assert_eq!(out.get_pixel(0, 0).0, [30; 3]);
        assert_eq!(out.get_pixel(1, 0).0, [150; 3]);
        // The same size changes nothing; odd ratios keep a flat colour flat.
        let flat = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(1013, 757, Rgb([9, 200, 77])));
        for (w, h) in [(1013, 757), (1000, 700), (333, 1), (1, 757)] {
            let out = scaled(&flat, w, h);
            assert_eq!(out.dimensions(), (w, h));
            assert!(out.pixels().all(|p| p.0 == [9, 200, 77]), "{w}x{h}");
        }
    }

    #[test]
    fn transparency_goes_on_white() {
        let src = DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0])));
        assert!(scaled(&src, 2, 2).pixels().all(|p| p.0 == [255; 3]));
        let half = DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 128])));
        assert!(scaled(&half, 2, 2).pixels().all(|p| p.0 == [127; 3]));
        // A 16-bit image takes the general path.
        let deep = DynamicImage::ImageRgb16(ImageBuffer::from_pixel(4, 4, Rgb([65535u16, 0, 0])));
        assert!(scaled(&deep, 2, 2).pixels().all(|p| p.0 == [255, 0, 0]));
    }

    #[test]
    fn pages_are_scaled_down_never_up_and_junk_is_an_error() {
        let big = png(&RgbaImage::from_pixel(1200, 800, Rgba([10, 20, 30, 255])));
        let Fitted::Jpeg(jpeg) = fit(&big, 300).unwrap() else {
            panic!("not scaled")
        };
        let scaled = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((scaled.width(), scaled.height()), (300, 200));
        assert_eq!(fit(&big, 1200).unwrap(), Fitted::NotWider);
        assert_eq!(fit(&big, 4000).unwrap(), Fitted::NotWider);
        assert!(fit(b"not an image", 100).is_err());
    }

    /// `n` pseudo-random bits.
    fn noise(seed: &mut u32, n: u32) -> u8 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        u8::try_from(*seed >> (32 - n)).unwrap()
    }

    #[test]
    fn a_heavy_page_keeps_its_size_and_loses_weight_only_if_that_saves_a_third() {
        let mut seed = 1;
        // Paint with some grain: a PNG stores the grain exactly.
        let mut paint = |w, h| {
            RgbaImage::from_fn(w, h, |x, y| {
                let v = ((x / 8 + y / 8) % 200) as u8;
                Rgba([
                    v + noise(&mut seed, 3),
                    v + noise(&mut seed, 3),
                    220 - v,
                    255,
                ])
            })
        };
        let heavy = png(&paint(900, 1100));
        assert!(heavy.len() > HEAVY_BYTES, "{}", heavy.len());
        let Fitted::Jpeg(jpeg) = fit(&heavy, 900).unwrap() else {
            panic!("not made smaller")
        };
        assert!(jpeg.len() * 3 <= heavy.len() * 2);
        let image = image::load_from_memory(&jpeg).unwrap().into_rgb8();
        assert_eq!(image.dimensions(), (900, 1100));
        // The same picture: the mean error of a sample is a few steps of 256.
        let before = image::load_from_memory(&heavy).unwrap().into_rgb8();
        let error: u64 = before
            .as_raw()
            .iter()
            .zip(image.as_raw())
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        assert!(error / (before.as_raw().len() as u64) < 4);

        // The same page as an animated PNG (a chunk that says so in front of the picture).
        let mut animated = heavy.clone();
        animated.splice(33..33, *b"\0\0\0\x08acTL\0\0\0\x01\0\0\0\0\xb4\x2d\xe9\xa0");
        assert_eq!(fit(&animated, 900).unwrap(), Fitted::NotWider);
        // A light one is not even decoded.
        assert_eq!(fit(&png(&paint(100, 100)), 900).unwrap(), Fitted::NotWider);

        // Dots in eight colours: exact and small as a PNG, blurred and bigger as a JPEG.
        let mut seed = 5;
        let dots = png(&RgbaImage::from_fn(1800, 1800, |_, _| {
            let mut dot = || noise(&mut seed, 1) * 255;
            Rgba([dot(), dot(), dot(), 255])
        }));
        assert!(dots.len() > HEAVY_BYTES, "{}", dots.len());
        assert_eq!(fit(&dots, 1800).unwrap(), Fitted::NotSmaller);
    }

    #[test]
    fn a_page_without_colour_is_a_gray_jpeg() {
        let gray = RgbImage::from_fn(64, 48, |x, y| Rgb([(x * 3 + y) as u8; 3]));
        let mut blot = gray.clone();
        blot.put_pixel(60, 40, Rgb([200, 10, 10]));
        for (image, colour) in [(gray, false), (blot, true)] {
            let jpeg = encode(DynamicImage::ImageRgb8(image), 90).unwrap();
            let back = image::load_from_memory(&jpeg).unwrap();
            assert_eq!(back.color().has_color(), colour);
            assert_eq!(back.dimensions(), (64, 48));
            let near = back.into_rgb8().get_pixel(10, 10).0[0].abs_diff(40);
            assert!(near < 8, "{near}");
        }
    }

    #[test]
    fn an_image_that_does_not_fit_the_budget_is_not_decoded() {
        // 6000 x 5200 RGBA is 119 MiB decoded. A flat PNG of it is tiny.
        let huge = png(&RgbaImage::from_pixel(6000, 5200, Rgba([1, 2, 3, 255])));
        assert_eq!(fit(&huge, 1200).unwrap(), Fitted::TooLarge);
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
