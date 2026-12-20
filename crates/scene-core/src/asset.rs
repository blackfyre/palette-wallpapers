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
/// Maximum single APNG frame delay: 60 seconds, in nanoseconds.
pub const MAX_FRAME_DELAY_NS: u128 = 60_000_000_000;
/// Maximum APNG playthrough: 30 minutes, in nanoseconds.
pub const MAX_PLAYTHROUGH_NS: u128 = 1_800_000_000_000;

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

/// Normalised frame delay in nanoseconds, rounded up (handover §3.1: a zero
/// numerator means 10 ms, a zero denominator means 100).
pub fn frame_delay_ns(frame: &FrameControl) -> u128 {
    if frame.delay_num == 0 {
        return 10_000_000;
    }
    let denominator = if frame.delay_den == 0 {
        100
    } else {
        u128::from(frame.delay_den)
    };
    (u128::from(frame.delay_num) * 1_000_000_000).div_ceil(denominator)
}

fn check_apng_structure(scan: &PngScan, frames: u32) -> Result<(), ScanError> {
    if frames > MAX_APNG_FRAMES {
        return Err((Code::ResourceLimit, "apng.frames"));
    }
    let malformed = (Code::UnsupportedFormat, "png.malformed");
    if frames == 0 || usize::try_from(frames).ok() != Some(scan.frames.len()) {
        return Err(malformed);
    }
    let mut total: u128 = 0;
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
        let delay = frame_delay_ns(frame);
        if delay > MAX_FRAME_DELAY_NS {
            return Err((Code::ResourceLimit, "apng.frame_delay"));
        }
        total += delay;
    }
    if total > MAX_PLAYTHROUGH_NS {
        return Err((Code::ResourceLimit, "apng.playthrough"));
    }
    Ok(())
}

fn png_decoder(bytes: &[u8]) -> png::Decoder<Cursor<&[u8]>> {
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

const PNG_DATA: ScanError = (Code::UnsupportedFormat, "png.malformed");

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
    let channels = match output.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(PNG_DATA),
    };
    let width = usize::try_from(output.width).map_err(|_| PNG_DATA)?;
    let mut pixels =
        Vec::with_capacity(width * usize::try_from(output.height).map_err(|_| PNG_DATA)? * 4);
    for row in buffer
        .chunks_exact(output.line_size)
        .take(output.height as usize)
    {
        for sample in row.chunks_exact(channels).take(width) {
            let rgba = match channels {
                1 => [sample[0], sample[0], sample[0], 255],
                2 => [sample[0], sample[0], sample[0], sample[1]],
                3 => [sample[0], sample[1], sample[2], 255],
                _ => [sample[0], sample[1], sample[2], sample[3]],
            };
            pixels.extend_from_slice(&rgba);
        }
    }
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
