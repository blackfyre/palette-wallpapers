//! Bounded PNG chunk scanner.
//!
//! The scanner reads chunk headers and the small fixed-size chunks that decide
//! acceptance (IHDR, PLTE, tRNS, acTL, fcTL and the colour chunks) without
//! decompressing anything. It runs before the png crate allocates pixel buffers,
//! so dimension ceilings and APNG limits are enforced from headers (handover §3.1,
//! §5). CRCs and image data are verified later by the png crate.

use crate::diag::Code;

/// PNG file signature.
pub const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Canonical sRGB fallback gAMA value (PNG specification, sRGB chunk).
pub const SRGB_GAMMA: u32 = 45_455;

/// Canonical sRGB fallback cHRM values: white x, y, red x, y, green x, y, blue x, y.
pub const SRGB_CHROMATICITIES: [u32; 8] = [
    31_270, 32_900, 64_000, 33_000, 30_000, 60_000, 15_000, 6_000,
];

/// One APNG frame control record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameControl {
    /// Frame width.
    pub width: u32,
    /// Frame height.
    pub height: u32,
    /// Horizontal offset in the APNG canvas.
    pub x_offset: u32,
    /// Vertical offset in the APNG canvas.
    pub y_offset: u32,
    /// Delay numerator.
    pub delay_num: u16,
    /// Delay denominator.
    pub delay_den: u16,
    /// Disposal operation, 0–2.
    pub dispose_op: u8,
    /// Blend operation, 0–1.
    pub blend_op: u8,
}

/// What the scanner found in a PNG file.
#[derive(Debug, Clone, Default)]
pub struct PngScan {
    /// Image width from IHDR.
    pub width: u32,
    /// Image height from IHDR.
    pub height: u32,
    /// Bit depth from IHDR.
    pub bit_depth: u8,
    /// Colour type from IHDR.
    pub color_type: u8,
    /// PLTE entries as RGB triples.
    pub palette: Vec<[u8; 3]>,
    /// tRNS payload.
    pub trns: Option<Vec<u8>>,
    /// acTL frame count and play count.
    pub animation: Option<(u32, u32)>,
    /// fcTL records in file order.
    pub frames: Vec<FrameControl>,
    /// Whether the first fcTL precedes the first IDAT, making the default image frame 0.
    pub default_image_is_frame: bool,
    /// gAMA values.
    pub gamma: Vec<u32>,
    /// cHRM values.
    pub chromaticities: Vec<[u32; 8]>,
    /// Number of sRGB chunks.
    pub srgb_count: usize,
    /// Whether an iCCP chunk is present.
    pub has_iccp: bool,
    /// Whether a cICP chunk is present.
    pub has_cicp: bool,
}

/// A scan failure: an error code and a stable message key.
pub type ScanError = (Code, &'static str);

const MALFORMED: ScanError = (Code::UnsupportedFormat, "png.malformed");

fn be32(bytes: &[u8], at: usize) -> Result<u32, ScanError> {
    bytes
        .get(at..at + 4)
        .and_then(|slice| slice.try_into().ok())
        .map(u32::from_be_bytes)
        .ok_or(MALFORMED)
}

fn be16(bytes: &[u8], at: usize) -> Result<u16, ScanError> {
    bytes
        .get(at..at + 2)
        .and_then(|slice| slice.try_into().ok())
        .map(u16::from_be_bytes)
        .ok_or(MALFORMED)
}

/// Whether the bit depth is valid for the colour type (PNG specification, IHDR).
pub fn valid_depth(color_type: u8, bit_depth: u8) -> bool {
    match color_type {
        0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(bit_depth, 1 | 2 | 4 | 8),
        2 | 4 | 6 => matches!(bit_depth, 8 | 16),
        _ => false,
    }
}

/// Scans a PNG file. Fails on a bad signature, truncated or misordered chunks,
/// invalid IHDR values or malformed fixed-size chunks.
pub fn scan(bytes: &[u8]) -> Result<PngScan, ScanError> {
    if bytes.get(..8) != Some(&SIGNATURE[..]) {
        return Err((Code::UnsupportedFormat, "asset.signature"));
    }
    let mut out = PngScan::default();
    let mut at = 8usize;
    let mut seen_ihdr = false;
    let mut seen_idat = false;
    let mut seen_iend = false;
    while !seen_iend {
        let length = usize::try_from(be32(bytes, at)?).map_err(|_| MALFORMED)?;
        if length > 0x7FFF_FFFF {
            return Err(MALFORMED);
        }
        let kind: [u8; 4] = bytes
            .get(at + 4..at + 8)
            .and_then(|slice| slice.try_into().ok())
            .ok_or(MALFORMED)?;
        let data_start = at + 8;
        let data_end = data_start.checked_add(length).ok_or(MALFORMED)?;
        let chunk_end = data_end.checked_add(4).ok_or(MALFORMED)?;
        let data = bytes.get(data_start..data_end).ok_or(MALFORMED)?;
        if chunk_end > bytes.len() {
            return Err(MALFORMED);
        }
        if !seen_ihdr && &kind != b"IHDR" {
            return Err(MALFORMED);
        }
        match &kind {
            b"IHDR" => {
                if seen_ihdr || data.len() != 13 {
                    return Err(MALFORMED);
                }
                seen_ihdr = true;
                out.width = be32(data, 0)?;
                out.height = be32(data, 4)?;
                out.bit_depth = data[8];
                out.color_type = data[9];
                if out.width == 0
                    || out.height == 0
                    || data[10] != 0
                    || data[11] != 0
                    || data[12] > 1
                {
                    return Err(MALFORMED);
                }
                if !valid_depth(out.color_type, out.bit_depth) {
                    return Err(MALFORMED);
                }
                check_dimensions(out.width, out.height)?;
            }
            b"PLTE" => {
                if !out.palette.is_empty() || seen_idat || data.is_empty() || data.len() % 3 != 0 {
                    return Err(MALFORMED);
                }
                if data.len() / 3 > 256 {
                    return Err(MALFORMED);
                }
                out.palette = data.as_chunks::<3>().0.to_vec();
            }
            b"tRNS" => {
                if out.trns.is_some() || seen_idat {
                    return Err(MALFORMED);
                }
                out.trns = Some(data.to_vec());
            }
            b"acTL" => {
                if out.animation.is_some() || seen_idat || data.len() != 8 {
                    return Err(MALFORMED);
                }
                out.animation = Some((be32(data, 0)?, be32(data, 4)?));
            }
            b"fcTL" => {
                if data.len() != 26 {
                    return Err(MALFORMED);
                }
                if out.frames.is_empty() && !seen_idat {
                    out.default_image_is_frame = true;
                }
                out.frames.push(FrameControl {
                    width: be32(data, 4)?,
                    height: be32(data, 8)?,
                    x_offset: be32(data, 12)?,
                    y_offset: be32(data, 16)?,
                    delay_num: be16(data, 20)?,
                    delay_den: be16(data, 22)?,
                    dispose_op: data[24],
                    blend_op: data[25],
                });
                if out.frames.len() > 1_000_000 {
                    return Err(MALFORMED);
                }
            }
            b"IDAT" => seen_idat = true,
            b"IEND" => seen_iend = true,
            b"gAMA" => {
                if data.len() != 4 || seen_idat {
                    return Err(MALFORMED);
                }
                out.gamma.push(be32(data, 0)?);
            }
            b"cHRM" => {
                if data.len() != 32 || seen_idat {
                    return Err(MALFORMED);
                }
                let mut values = [0u32; 8];
                for (index, value) in values.iter_mut().enumerate() {
                    *value = be32(data, index * 4)?;
                }
                out.chromaticities.push(values);
            }
            b"sRGB" => {
                if data.len() != 1 || data[0] > 3 || seen_idat {
                    return Err(MALFORMED);
                }
                out.srgb_count += 1;
            }
            b"iCCP" => out.has_iccp = true,
            b"cICP" => out.has_cicp = true,
            _ => {
                // An unknown critical chunk (upper-case first letter) cannot be ignored.
                if kind[0].is_ascii_uppercase() {
                    return Err((Code::UnsupportedFormat, "png.unknown_critical_chunk"));
                }
            }
        }
        at = chunk_end;
    }
    if !seen_idat {
        return Err(MALFORMED);
    }
    if out.color_type == 3 && out.palette.is_empty() {
        return Err(MALFORMED);
    }
    Ok(out)
}

/// Enforces the per-asset dimension ceilings: 8192 pixels per edge and
/// 33,554,432 pixels in total.
pub fn check_dimensions(width: u32, height: u32) -> Result<(), ScanError> {
    if width > crate::manifest::MAX_EDGE
        || height > crate::manifest::MAX_EDGE
        || u64::from(width) * u64::from(height) > crate::manifest::MAX_PIXELS
    {
        return Err((Code::ResourceLimit, "asset.dimensions"));
    }
    Ok(())
}

/// Checks SDR sRGB colour signalling (handover §3.1): iCCP and cICP are
/// rejected, gAMA and cHRM are accepted only with the canonical sRGB fallback
/// values, and repeated colour chunks are rejected as conflicting.
pub fn check_colour(scan: &PngScan) -> Result<(), ScanError> {
    if scan.has_iccp {
        return Err((Code::UnsupportedFormat, "colour.png_iccp"));
    }
    if scan.has_cicp {
        return Err((Code::UnsupportedFormat, "colour.png_cicp"));
    }
    if scan.gamma.len() > 1 || scan.chromaticities.len() > 1 || scan.srgb_count > 1 {
        return Err((Code::UnsupportedFormat, "colour.png_conflict"));
    }
    if scan.gamma.iter().any(|&gamma| gamma != SRGB_GAMMA) {
        return Err((Code::UnsupportedFormat, "colour.png_gama"));
    }
    if scan
        .chromaticities
        .iter()
        .any(|values| *values != SRGB_CHROMATICITIES)
    {
        return Err((Code::UnsupportedFormat, "colour.png_chrm"));
    }
    Ok(())
}
