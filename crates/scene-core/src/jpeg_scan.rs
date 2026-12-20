//! Bounded JPEG marker scanner with a minimal EXIF reader.
//!
//! The scanner walks marker segments up to the first scan (SOS) and extracts the
//! frame header, EXIF orientation and colour space, and ICC presence. It runs
//! before the decoder allocates anything (handover §3.1, §5).

use crate::diag::Code;
use crate::png_scan::ScanError;

/// What the scanner found in a JPEG file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JpegScan {
    /// Stored width, before orientation.
    pub width: u16,
    /// Stored height, before orientation.
    pub height: u16,
    /// Number of colour components: 1 (greyscale) or 3 (RGB or YCbCr).
    pub components: u8,
    /// EXIF orientation 1–8; 1 when absent.
    pub orientation: u8,
}

impl JpegScan {
    /// Dimensions after applying the EXIF orientation.
    pub fn oriented_dimensions(&self) -> (u32, u32) {
        let (width, height) = (u32::from(self.width), u32::from(self.height));
        if self.orientation >= 5 {
            (height, width)
        } else {
            (width, height)
        }
    }
}

const MALFORMED: ScanError = (Code::UnsupportedFormat, "jpeg.malformed");

/// Scans a JPEG file.
pub fn scan(bytes: &[u8]) -> Result<JpegScan, ScanError> {
    if bytes.get(..3) != Some(&[0xFF, 0xD8, 0xFF][..]) {
        return Err((Code::UnsupportedFormat, "asset.signature"));
    }
    let mut at = 2usize;
    let mut frame: Option<(u16, u16, u8)> = None;
    let mut exif: Option<Exif> = None;
    loop {
        // Skip fill bytes before a marker.
        if bytes.get(at) != Some(&0xFF) {
            return Err(MALFORMED);
        }
        while bytes.get(at) == Some(&0xFF) {
            at += 1;
        }
        let marker = *bytes.get(at).ok_or(MALFORMED)?;
        at += 1;
        match marker {
            // Standalone markers without a length.
            0x01 | 0xD0..=0xD7 => continue,
            0xD8 | 0xD9 | 0x00 => return Err(MALFORMED),
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes(
            bytes
                .get(at..at + 2)
                .and_then(|slice| slice.try_into().ok())
                .ok_or(MALFORMED)?,
        ));
        if length < 2 {
            return Err(MALFORMED);
        }
        let segment = bytes.get(at + 2..at + length).ok_or(MALFORMED)?;
        match marker {
            0xC0..=0xC2 => {
                if frame.is_some() || segment.len() < 6 {
                    return Err(MALFORMED);
                }
                if segment[0] != 8 {
                    return Err((Code::UnsupportedFormat, "asset.sample_depth"));
                }
                let height = u16::from_be_bytes([segment[1], segment[2]]);
                let width = u16::from_be_bytes([segment[3], segment[4]]);
                let components = segment[5];
                if width == 0 || height == 0 {
                    return Err(MALFORMED);
                }
                match components {
                    1 | 3 => {}
                    4 => return Err((Code::UnsupportedFormat, "jpeg.cmyk")),
                    _ => return Err((Code::UnsupportedFormat, "jpeg.components")),
                }
                frame = Some((width, height, components));
            }
            // Lossless, hierarchical and arithmetic-coded frames.
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Err((Code::UnsupportedFormat, "jpeg.coding"));
            }
            0xE1 if segment.starts_with(b"Exif\0\0") => {
                if exif.is_some() {
                    return Err((Code::UnsupportedFormat, "jpeg.exif_conflict"));
                }
                exif = Some(read_exif(&segment[6..])?);
            }
            0xE2 if segment.starts_with(b"ICC_PROFILE\0") => {
                return Err((Code::UnsupportedFormat, "colour.jpeg_icc"));
            }
            0xDA => break,
            _ => {}
        }
        at += length;
    }
    let (width, height, components) = frame.ok_or(MALFORMED)?;
    let exif = exif.unwrap_or_default();
    if let Some(colour_space) = exif.colour_space
        && colour_space != 1
    {
        return Err((Code::UnsupportedFormat, "colour.jpeg_exif_colour_space"));
    }
    let scan = JpegScan {
        width,
        height,
        components,
        orientation: exif.orientation.unwrap_or(1),
    };
    let (oriented_width, oriented_height) = scan.oriented_dimensions();
    crate::png_scan::check_dimensions(oriented_width, oriented_height)?;
    Ok(scan)
}

#[derive(Debug, Default, Clone, Copy)]
struct Exif {
    orientation: Option<u8>,
    colour_space: Option<u16>,
}

const EXIF_MALFORMED: ScanError = (Code::UnsupportedFormat, "jpeg.exif_malformed");
const BAD_ORIENTATION: ScanError = (Code::UnsupportedFormat, "jpeg.orientation");
const MAX_IFD_ENTRIES: usize = 512;

/// Reads IFD0 orientation (0x0112) and the EXIF sub-IFD colour space (0xA001).
fn read_exif(tiff: &[u8]) -> Result<Exif, ScanError> {
    let big_endian = match tiff.get(..4) {
        Some(b"MM\0*") => true,
        Some(b"II*\0") => false,
        _ => return Err(EXIF_MALFORMED),
    };
    let u16_at = |at: usize| -> Result<u16, ScanError> {
        let raw: [u8; 2] = tiff
            .get(at..at + 2)
            .and_then(|slice| slice.try_into().ok())
            .ok_or(EXIF_MALFORMED)?;
        Ok(if big_endian {
            u16::from_be_bytes(raw)
        } else {
            u16::from_le_bytes(raw)
        })
    };
    let u32_at = |at: usize| -> Result<u32, ScanError> {
        let raw: [u8; 4] = tiff
            .get(at..at + 4)
            .and_then(|slice| slice.try_into().ok())
            .ok_or(EXIF_MALFORMED)?;
        Ok(if big_endian {
            u32::from_be_bytes(raw)
        } else {
            u32::from_le_bytes(raw)
        })
    };
    // Each entry: tag u16, type u16, count u32, value or offset u32.
    let entries = |ifd: usize| -> Result<Vec<(u16, u16, u32, usize)>, ScanError> {
        let count = usize::from(u16_at(ifd)?);
        if count > MAX_IFD_ENTRIES {
            return Err(EXIF_MALFORMED);
        }
        (0..count)
            .map(|index| {
                let entry = ifd + 2 + index * 12;
                Ok((
                    u16_at(entry)?,
                    u16_at(entry + 2)?,
                    u32_at(entry + 4)?,
                    entry + 8,
                ))
            })
            .collect()
    };
    // A SHORT value with count 1 sits in the first two bytes of the value field.
    let short = |kind: u16, count: u32, value_at: usize, error: ScanError| {
        if kind != 3 || count != 1 {
            return Err(error);
        }
        u16_at(value_at).map_err(|_| error)
    };

    let ifd0 = usize::try_from(u32_at(4)?).map_err(|_| EXIF_MALFORMED)?;
    let mut exif = Exif::default();
    let mut sub_ifd = None;
    for (tag, kind, count, value_at) in entries(ifd0)? {
        match tag {
            0x0112 => {
                let value = short(kind, count, value_at, BAD_ORIENTATION)?;
                if !(1..=8).contains(&value) {
                    return Err(BAD_ORIENTATION);
                }
                exif.orientation = u8::try_from(value).ok();
            }
            0x8769 => {
                if kind != 4 || count != 1 {
                    return Err(EXIF_MALFORMED);
                }
                sub_ifd = Some(usize::try_from(u32_at(value_at)?).map_err(|_| EXIF_MALFORMED)?);
            }
            _ => {}
        }
    }
    if let Some(sub_ifd) = sub_ifd {
        for (tag, kind, count, value_at) in entries(sub_ifd)? {
            if tag == 0xA001 {
                exif.colour_space = Some(short(kind, count, value_at, EXIF_MALFORMED)?);
            }
        }
    }
    Ok(exif)
}
