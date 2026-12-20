//! Asset acceptance and decoding for `indexed`, `image` and `apng` layers
//! (handover §3.1).
//!
//! Formats are identified by signature, never by extension. Each check runs the
//! bounded scanner first, so dimension, frame and colour rules are enforced
//! before any pixel buffer is allocated. The decoders then verify that the
//! image data is intact. Source bytes are only read, never modified.

use std::io::Cursor;

use crate::diag::Code;
use crate::manifest::LayerType;
use crate::png_scan::{self, PngScan, ScanError};
use crate::{jpeg_scan, png_scan::FrameControl};

/// Maximum APNG frames per layer.
pub const MAX_APNG_FRAMES: u32 = 300;
/// Maximum single APNG frame delay in seconds.
pub const MAX_FRAME_DELAY_S: u32 = 60;
/// Maximum APNG playthrough in seconds: 30 minutes.
pub const MAX_PLAYTHROUGH_S: u32 = 1800;

/// Upper bound for the png decoder's own allocations. The scanner already caps
/// images at 33,554,432 pixels, which is 128 MiB as 8-bit RGBA.
const PNG_DECODER_LIMIT: usize = 320 * 1024 * 1024;

/// A file format identified by signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// PNG, including APNG.
    Png,
    /// JPEG.
    Jpeg,
}

/// Identifies a format by file signature.
pub fn detect(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(&png_scan::SIGNATURE) {
        Some(Format::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else {
        None
    }
}

/// What an accepted asset is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetKind {
    /// A non-animated colour-type-3 PNG accepted for an indexed layer.
    IndexedPng {
        /// Palette entries as RGBA, in PLTE order, alpha from tRNS.
        palette: Vec<[u8; 4]>,
    },
    /// A non-animated PNG accepted for an image layer.
    StaticPng {
        /// PNG colour type.
        color_type: u8,
    },
    /// An APNG accepted for an apng layer.
    Apng {
        /// Animation frame count.
        frames: u32,
        /// Play count; 0 means infinite.
        plays: u32,
    },
    /// A JPEG accepted for an image layer.
    Jpeg {
        /// EXIF orientation 1–8.
        orientation: u8,
    },
}

/// An accepted asset with its decoded, oriented dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInfo {
    /// What the asset is.
    pub kind: AssetKind,
    /// Decoded width after orientation.
    pub width: u32,
    /// Decoded height after orientation.
    pub height: u32,
}

/// Checks that `bytes` are acceptable for a layer of type `layer` and returns
/// the asset's properties.
pub fn inspect(layer: LayerType, bytes: &[u8]) -> Result<AssetInfo, ScanError> {
    let format = detect(bytes).ok_or((Code::UnsupportedFormat, "asset.signature"))?;
    match (format, layer) {
        (Format::Jpeg, LayerType::Image) => inspect_jpeg(bytes),
        (Format::Jpeg, _) => Err((Code::UnsupportedFormat, "asset.type_mismatch")),
        (Format::Png, _) => inspect_png(layer, bytes),
    }
}

fn inspect_png(layer: LayerType, bytes: &[u8]) -> Result<AssetInfo, ScanError> {
    let scan = png_scan::scan(bytes)?;
    let animated = scan.animation.is_some();
    match layer {
        LayerType::Indexed => {
            if animated {
                return Err((Code::UnsupportedFormat, "asset.type_mismatch"));
            }
            if scan.color_type != 3 {
                return Err((Code::UnsupportedFormat, "indexed.color_type"));
            }
            png_scan::check_colour(&scan)?;
            let image = decode_indexed_scanned(bytes, &scan)?;
            Ok(AssetInfo {
                kind: AssetKind::IndexedPng {
                    palette: image.palette,
                },
                width: scan.width,
                height: scan.height,
            })
        }
        LayerType::Image => {
            if animated {
                return Err((Code::UnsupportedFormat, "asset.type_mismatch"));
            }
            check_sample_depth(&scan)?;
            png_scan::check_colour(&scan)?;
            verify_png_data(bytes)?;
            Ok(AssetInfo {
                kind: AssetKind::StaticPng {
                    color_type: scan.color_type,
                },
                width: scan.width,
                height: scan.height,
            })
        }
        LayerType::Apng => {
            let Some((frames, plays)) = scan.animation else {
                return Err((Code::UnsupportedFormat, "apng.not_animated"));
            };
            check_sample_depth(&scan)?;
            png_scan::check_colour(&scan)?;
            check_apng_structure(&scan, frames)?;
            verify_png_data(bytes)?;
            Ok(AssetInfo {
                kind: AssetKind::Apng { frames, plays },
                width: scan.width,
                height: scan.height,
            })
        }
    }
}

fn check_sample_depth(scan: &PngScan) -> Result<(), ScanError> {
    if scan.bit_depth == 16 {
        return Err((Code::UnsupportedFormat, "asset.sample_depth"));
    }
    Ok(())
}

/// Normalised frame delay as an exact fraction of a second,
/// `(numerator, denominator)` (handover §3.1: a zero numerator means 10 ms, a
/// zero denominator means 100).
pub fn frame_delay(frame: &FrameControl) -> (u32, u32) {
    if frame.delay_num == 0 {
        return (1, 100);
    }
    let denominator = if frame.delay_den == 0 {
        100
    } else {
        u32::from(frame.delay_den)
    };
    (u32::from(frame.delay_num), denominator)
}

fn check_apng_structure(scan: &PngScan, frames: u32) -> Result<(), ScanError> {
    if frames > MAX_APNG_FRAMES {
        return Err((Code::ResourceLimit, "apng.frames"));
    }
    let malformed = (Code::UnsupportedFormat, "png.malformed");
    if frames == 0 || usize::try_from(frames).ok() != Some(scan.frames.len()) {
        return Err(malformed);
    }
    let mut total = ExactSeconds::zero();
    for (index, frame) in scan.frames.iter().enumerate() {
        let right = u64::from(frame.x_offset) + u64::from(frame.width);
        let bottom = u64::from(frame.y_offset) + u64::from(frame.height);
        if frame.width == 0
            || frame.height == 0
            || right > u64::from(scan.width)
            || bottom > u64::from(scan.height)
        {
            return Err((Code::UnsupportedFormat, "apng.frame_rectangle"));
        }
        // When the default image is frame 0 its fcTL must cover the whole canvas.
        if index == 0
            && scan.default_image_is_frame
            && (frame.x_offset != 0
                || frame.y_offset != 0
                || frame.width != scan.width
                || frame.height != scan.height)
        {
            return Err((Code::UnsupportedFormat, "apng.frame_rectangle"));
        }
        if frame.dispose_op > 2 || frame.blend_op > 1 {
            return Err(malformed);
        }
        let (numerator, denominator) = frame_delay(frame);
        if u64::from(numerator) > u64::from(MAX_FRAME_DELAY_S) * u64::from(denominator) {
            return Err((Code::ResourceLimit, "apng.frame_delay"));
        }
        total.add(numerator, denominator);
    }
    if total.exceeds(MAX_PLAYTHROUGH_S) {
        return Err((Code::ResourceLimit, "apng.playthrough"));
    }
    Ok(())
}

pub(crate) fn png_decoder(bytes: &[u8]) -> png::Decoder<Cursor<&[u8]>> {
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: PNG_DECODER_LIMIT,
        },
    );
    // Text and ICC payloads are never used; skipping them avoids decompressing them.
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder
}

pub(crate) const PNG_DATA: ScanError = (Code::UnsupportedFormat, "png.malformed");

/// Decodes every frame of a PNG or APNG to verify the image data.
fn verify_png_data(bytes: &[u8]) -> Result<(), ScanError> {
    let mut decoder = png_decoder(bytes);
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().map_err(|_| PNG_DATA)?;
    let size = reader.output_buffer_size().ok_or(PNG_DATA)?;
    let mut buffer = vec![0u8; size];
    // The default image plus at most 300 animation frames.
    for _ in 0..=MAX_APNG_FRAMES {
        match reader.next_frame(&mut buffer) {
            Ok(_) => {}
            Err(png::DecodingError::Parameter(_)) => break,
            Err(_) => return Err(PNG_DATA),
        }
    }
    reader.finish().map_err(|_| PNG_DATA)
}

/// A decoded indexed PNG: palette in PLTE order and one 8-bit index per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Palette entries as RGBA. Alpha comes from tRNS; missing entries are 255.
    pub palette: Vec<[u8; 4]>,
    /// Row-major indices, one byte per pixel.
    pub indices: Vec<u8>,
}

/// Decodes a non-animated colour-type-3 PNG without repalettising it.
pub fn decode_indexed(bytes: &[u8]) -> Result<IndexedImage, ScanError> {
    let scan = png_scan::scan(bytes)?;
    if scan.animation.is_some() || scan.color_type != 3 {
        return Err((Code::UnsupportedFormat, "indexed.color_type"));
    }
    decode_indexed_scanned(bytes, &scan)
}

fn decode_indexed_scanned(bytes: &[u8], scan: &PngScan) -> Result<IndexedImage, ScanError> {
    let trns = scan.trns.as_deref().unwrap_or(&[]);
    if trns.len() > scan.palette.len() {
        return Err(PNG_DATA);
    }
    let palette: Vec<[u8; 4]> = scan
        .palette
        .iter()
        .enumerate()
        .map(|(index, rgb)| {
            [
                rgb[0],
                rgb[1],
                rgb[2],
                trns.get(index).copied().unwrap_or(255),
            ]
        })
        .collect();

    let mut decoder = png_decoder(bytes);
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().map_err(|_| PNG_DATA)?;
    let mut packed = vec![0u8; reader.output_buffer_size().ok_or(PNG_DATA)?];
    let output = reader.next_frame(&mut packed).map_err(|_| PNG_DATA)?;
    reader.finish().map_err(|_| PNG_DATA)?;

    let width = usize::try_from(scan.width).map_err(|_| PNG_DATA)?;
    let height = usize::try_from(scan.height).map_err(|_| PNG_DATA)?;
    let depth = usize::from(scan.bit_depth);
    let mask = u8::try_from((1u16 << depth) - 1).map_err(|_| PNG_DATA)?;
    let mut indices = Vec::new();
    indices
        .try_reserve_exact(width * height)
        .map_err(|_| (Code::ResourceLimit, "asset.dimensions"))?;
    for row in packed.chunks_exact(output.line_size).take(height) {
        for x in 0..width {
            let bit = x * depth;
            let shift = 8 - depth - bit % 8;
            let index = (row[bit / 8] >> shift) & mask;
            if usize::from(index) >= palette.len() {
                return Err((Code::UnsupportedFormat, "indexed.index_out_of_palette"));
            }
            indices.push(index);
        }
    }
    if indices.len() != width * height {
        return Err(PNG_DATA);
    }
    Ok(IndexedImage {
        width: scan.width,
        height: scan.height,
        palette,
        indices,
    })
}

/// Expands decoded 8-bit rows (after `png::Transformations::EXPAND`) to
/// straight RGBA. `stride` is the distance between rows in `buffer`.
pub(crate) fn expand_rows_to_rgba(
    buffer: &[u8],
    output: &png::OutputInfo,
    stride: usize,
) -> Result<Vec<u8>, ScanError> {
    if output.bit_depth != png::BitDepth::Eight {
        return Err((Code::UnsupportedFormat, "asset.sample_depth"));
    }
    let channels = match output.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(PNG_DATA),
    };
    let width = usize::try_from(output.width).map_err(|_| PNG_DATA)?;
    let height = usize::try_from(output.height).map_err(|_| PNG_DATA)?;
    if stride < width * channels
        || buffer.len() < stride * height.saturating_sub(1) + width * channels
    {
        return Err(PNG_DATA);
    }
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(width * height * 4)
        .map_err(|_| (Code::ResourceLimit, "asset.dimensions"))?;
    for row in 0..height {
        let start = row * stride;
        for sample in buffer[start..start + width * channels].chunks_exact(channels) {
            let rgba = match channels {
                1 => [sample[0], sample[0], sample[0], 255],
                2 => [sample[0], sample[0], sample[0], sample[1]],
                3 => [sample[0], sample[1], sample[2], 255],
                _ => [sample[0], sample[1], sample[2], sample[3]],
            };
            pixels.extend_from_slice(&rgba);
        }
    }
    Ok(pixels)
}

/// A decoded RGBA image, 8 bits per sample, not premultiplied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Row-major RGBA samples.
    pub pixels: Vec<u8>,
}

/// Decodes an image-layer asset (non-animated PNG or JPEG) to RGBA, applying
/// JPEG EXIF orientation.
pub fn decode_image_rgba(bytes: &[u8]) -> Result<RgbaImage, ScanError> {
    let info = inspect(LayerType::Image, bytes)?;
    match info.kind {
        AssetKind::Jpeg { orientation } => decode_jpeg_rgba(bytes, orientation),
        _ => decode_png_rgba(bytes),
    }
}

fn decode_png_rgba(bytes: &[u8]) -> Result<RgbaImage, ScanError> {
    let mut decoder = png_decoder(bytes);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|_| PNG_DATA)?;
    let mut buffer = vec![0u8; reader.output_buffer_size().ok_or(PNG_DATA)?];
    let output = reader.next_frame(&mut buffer).map_err(|_| PNG_DATA)?;
    if output.bit_depth != png::BitDepth::Eight {
        return Err((Code::UnsupportedFormat, "asset.sample_depth"));
    }
    let pixels = expand_rows_to_rgba(&buffer, &output, output.line_size)?;
    Ok(RgbaImage {
        width: output.width,
        height: output.height,
        pixels,
    })
}

fn jpeg_options() -> zune_core::options::DecoderOptions {
    zune_core::options::DecoderOptions::default()
        .set_max_width(crate::manifest::MAX_EDGE as usize)
        .set_max_height(crate::manifest::MAX_EDGE as usize)
        .set_strict_mode(true)
}

const JPEG_DATA: ScanError = (Code::UnsupportedFormat, "jpeg.malformed");

fn inspect_jpeg(bytes: &[u8]) -> Result<AssetInfo, ScanError> {
    let scan = jpeg_scan::scan(bytes)?;
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(
        zune_core::bytestream::ZCursor::new(bytes),
        jpeg_options(),
    );
    decoder.decode().map_err(|_| JPEG_DATA)?;
    let (width, height) = scan.oriented_dimensions();
    Ok(AssetInfo {
        kind: AssetKind::Jpeg {
            orientation: scan.orientation,
        },
        width,
        height,
    })
}

fn decode_jpeg_rgba(bytes: &[u8], orientation: u8) -> Result<RgbaImage, ScanError> {
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(
        zune_core::bytestream::ZCursor::new(bytes),
        jpeg_options().jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGBA),
    );
    let stored = decoder.decode().map_err(|_| JPEG_DATA)?;
    let info = decoder.info().ok_or(JPEG_DATA)?;
    let (width, height) = (usize::from(info.width), usize::from(info.height));
    if stored.len() != width * height * 4 {
        return Err(JPEG_DATA);
    }
    let swap = orientation >= 5;
    let (out_width, out_height) = if swap {
        (height, width)
    } else {
        (width, height)
    };
    let mut pixels = vec![0u8; stored.len()];
    for dy in 0..out_height {
        for dx in 0..out_width {
            let (sx, sy) = match orientation {
                2 => (width - 1 - dx, dy),
                3 => (width - 1 - dx, height - 1 - dy),
                4 => (dx, height - 1 - dy),
                5 => (dy, dx),
                6 => (dy, height - 1 - dx),
                7 => (width - 1 - dy, height - 1 - dx),
                8 => (width - 1 - dy, dx),
                _ => (dx, dy),
            };
            let source = (sy * width + sx) * 4;
            let target = (dy * out_width + dx) * 4;
            pixels[target..target + 4].copy_from_slice(&stored[source..source + 4]);
        }
    }
    Ok(RgbaImage {
        width: u32::try_from(out_width).map_err(|_| JPEG_DATA)?,
        height: u32::try_from(out_height).map_err(|_| JPEG_DATA)?,
        pixels,
    })
}

/// An exact sum of fractions of a second, `numerator / denominator`, kept with
/// the least common multiple of the frame denominators as its denominator.
/// Up to 300 denominators of at most 65,535 can need thousands of bits, so both
/// parts are little-endian base-2^32 natural numbers. Per-frame rounding is not
/// used, because it can push an exactly 30-minute playthrough over the limit.
#[derive(Debug, Clone)]
pub struct ExactSeconds {
    numerator: Vec<u32>,
    denominator: Vec<u32>,
}

impl ExactSeconds {
    /// Zero seconds.
    pub fn zero() -> Self {
        ExactSeconds {
            numerator: Vec::new(),
            denominator: vec![1],
        }
    }

    /// Adds `numerator / denominator` seconds. `denominator` must not be zero.
    pub fn add(&mut self, numerator: u32, denominator: u32) {
        let remainder = big_rem(&self.denominator, denominator);
        let common = gcd(remainder, denominator);
        // New denominator: lcm(Q, d) = Q * (d / g). New numerator: P * (d / g) + n * (Q / g).
        let scale = denominator / common;
        let quotient = big_div_exact(&self.denominator, common);
        self.numerator = big_add(
            &big_mul(&self.numerator, scale),
            &big_mul(&quotient, numerator),
        );
        self.denominator = big_mul(&self.denominator, scale);
    }

    /// Whether the sum is strictly greater than `seconds`.
    pub fn exceeds(&self, seconds: u32) -> bool {
        big_cmp(&self.numerator, &big_mul(&self.denominator, seconds))
            == std::cmp::Ordering::Greater
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn trim(mut value: Vec<u32>) -> Vec<u32> {
    while value.last() == Some(&0) {
        value.pop();
    }
    value
}

fn big_mul(value: &[u32], factor: u32) -> Vec<u32> {
    let mut out = Vec::with_capacity(value.len() + 1);
    let mut carry = 0u64;
    for &limb in value {
        let product = u64::from(limb) * u64::from(factor) + carry;
        out.push(product as u32);
        carry = product >> 32;
    }
    out.push(carry as u32);
    trim(out)
}

fn big_add(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len().max(b.len()) + 1);
    let mut carry = 0u64;
    for index in 0..a.len().max(b.len()) {
        let sum = u64::from(a.get(index).copied().unwrap_or(0))
            + u64::from(b.get(index).copied().unwrap_or(0))
            + carry;
        out.push(sum as u32);
        carry = sum >> 32;
    }
    out.push(carry as u32);
    trim(out)
}

fn big_rem(value: &[u32], divisor: u32) -> u32 {
    value.iter().rev().fold(0u64, |remainder, &limb| {
        ((remainder << 32) | u64::from(limb)) % u64::from(divisor)
    }) as u32
}

fn big_div_exact(value: &[u32], divisor: u32) -> Vec<u32> {
    let mut out = vec![0u32; value.len()];
    let mut remainder = 0u64;
    for index in (0..value.len()).rev() {
        let current = (remainder << 32) | u64::from(value[index]);
        out[index] = (current / u64::from(divisor)) as u32;
        remainder = current % u64::from(divisor);
    }
    trim(out)
}

fn big_cmp(a: &[u32], b: &[u32]) -> std::cmp::Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

#[cfg(test)]
mod tests {
    use super::ExactSeconds;

    fn sum(parts: &[(u32, u32)]) -> ExactSeconds {
        let mut total = ExactSeconds::zero();
        for &(numerator, denominator) in parts {
            total.add(numerator, denominator);
        }
        total
    }

    #[test]
    fn thirds_sum_exactly() {
        // 1/3 + 179/3 = 60 exactly; rounding each third up in nanoseconds gives 60 s + 1 ns.
        assert!(!sum(&[(1, 3), (179, 3)]).exceeds(60));
        assert!(sum(&[(1, 3), (179, 3), (1, 65_535)]).exceeds(60));
    }

    #[test]
    fn many_coprime_denominators_stay_exact() {
        // 300 distinct denominators push the common denominator far beyond 128 bits.
        let parts: Vec<(u32, u32)> = (0..300).map(|index| (1, 65_535 - index)).collect();
        let total = sum(&parts);
        assert!(total.exceeds(0));
        assert!(!total.exceeds(1));
        let mut doubled = parts.clone();
        doubled.extend(
            parts
                .iter()
                .map(|&(_, denominator)| (denominator - 1, denominator)),
        );
        // Each pair sums to exactly 1 s, so 300 pairs are exactly 300 s.
        let exact = sum(&doubled);
        assert!(!exact.exceeds(300));
        assert!(exact.exceeds(299));
    }
}
