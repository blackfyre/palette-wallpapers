//! Shared fixture builders for the scene-core integration tests.
//!
//! Fixtures are built from explicit bytes: PNG and APNG files come from the png
//! encoder and are then edited chunk by chunk, JPEG files come from the committed
//! files in `tests/fixtures/jpeg` with explicit APP segments spliced in.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

/// A temporary directory removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "scene-core-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, relative: &str, bytes: &[u8]) {
        let target = self.0.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(target, bytes).unwrap();
    }

    pub fn write_manifest(&self, manifest: &Value) {
        self.write(
            "scene.json",
            serde_json::to_string_pretty(manifest).unwrap().as_bytes(),
        );
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The normative example from handover §3, read from the committed fixture.
pub fn normative_example() -> Value {
    serde_json::from_str(include_str!("../fixtures/normative-example.json")).unwrap()
}

/// The schema shipped as `scene-v1.schema.json`.
pub fn schema() -> Value {
    serde_json::from_str(include_str!("../../../../schema/scene-v1.schema.json")).unwrap()
}

/// A minimal valid manifest with one image layer referencing `file`.
pub fn image_manifest(file: &str, width: u32, height: u32) -> Value {
    json!({
        "version": 1,
        "title": "Fixture",
        "canvas": {"width": width, "height": height, "background": "#000000", "sampling": "linear"},
        "layers": [{"id": "a", "type": "image", "file": file, "x": 0, "y": 0, "opacity": 1.0}]
    })
}

// ---------------------------------------------------------------- PNG

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

pub fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

/// Splits a PNG into its chunks as (type, data).
pub fn chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 8;
    while at < png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = png[at + 4..at + 8].try_into().unwrap();
        out.push((kind, png[at + 8..at + 8 + length].to_vec()));
        at += 12 + length;
    }
    out
}

pub fn assemble(parts: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    for (kind, data) in parts {
        out.extend(chunk(kind, data));
    }
    out
}

/// Inserts a chunk immediately after IHDR.
pub fn insert_after_ihdr(png: &[u8], kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut parts = chunks(png);
    parts.insert(1, (*kind, data.to_vec()));
    assemble(&parts)
}

/// Applies `edit` to the data of the `nth` chunk of type `kind`.
pub fn edit_chunk(
    png: &[u8],
    kind: &[u8; 4],
    nth: usize,
    edit: impl FnOnce(&mut Vec<u8>),
) -> Vec<u8> {
    let mut parts = chunks(png);
    let (_, data) = parts
        .iter_mut()
        .filter(|(found, _)| found == kind)
        .nth(nth)
        .expect("chunk present");
    edit(data);
    assemble(&parts)
}

/// Encodes a PNG with the given colour type, bit depth and raw (packed) rows.
pub fn encode_png(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    data: &[u8],
    palette: Option<&[u8]>,
    trns: Option<&[u8]>,
) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if let Some(palette) = palette {
            encoder.set_palette(palette.to_vec());
        }
        if let Some(trns) = trns {
            encoder.set_trns(trns.to_vec());
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
    }
    out
}

/// An opaque palette of `entries` distinct grey levels.
pub fn grey_palette(entries: usize) -> Vec<u8> {
    (0..entries)
        .flat_map(|index| {
            let level = u8::try_from(index).unwrap();
            [level, level, level]
        })
        .collect()
}

/// An 8-bit indexed PNG of `width` × `height` with a `palette_len` palette;
/// pixel indices run 0, 1, 2, … modulo the palette length.
pub fn indexed_png(width: u32, height: u32, palette_len: usize, trns: Option<&[u8]>) -> Vec<u8> {
    let pixels: Vec<u8> = (0..width * height)
        .map(|index| u8::try_from(index as usize % palette_len).unwrap())
        .collect();
    encode_png(
        width,
        height,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &pixels,
        Some(&grey_palette(palette_len)),
        trns,
    )
}

/// An 8-bit RGBA PNG filled with one colour.
pub fn rgba_png(width: u32, height: u32) -> Vec<u8> {
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|_| [10, 20, 30, 255])
        .collect();
    encode_png(
        width,
        height,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &pixels,
        None,
        None,
    )
}

/// An RGBA APNG with `frames` full-canvas frames, each with the given delay.
pub fn apng(width: u32, height: u32, frames: u32, delay: (u16, u16)) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_animated(frames, 0).unwrap();
        encoder.set_frame_delay(delay.0, delay.1).unwrap();
        let mut writer = encoder.write_header().unwrap();
        let frame: Vec<u8> = (0..width * height).flat_map(|_| [200, 0, 0, 128]).collect();
        for _ in 0..frames {
            writer.write_image_data(&frame).unwrap();
        }
        writer.finish().unwrap();
    }
    out
}

/// A 16-entry indexed PNG whose palette is opaque except where `trns` says otherwise.
pub fn palette_png_for_cycles(palette_len: usize, trns: Option<&[u8]>) -> Vec<u8> {
    indexed_png(8, 4, palette_len, trns)
}

// ---------------------------------------------------------------- JPEG

pub fn jpeg_fixture(name: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/jpeg")
            .join(name),
    )
    .unwrap()
}

/// Inserts an APPn segment right after SOI.
pub fn with_segment(jpeg: &[u8], marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&u16::try_from(payload.len() + 2).unwrap().to_be_bytes());
    out.extend_from_slice(payload);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// A big-endian EXIF APP1 payload. `ifd0` and `sub` are (tag, type, count, value) entries;
/// when `sub` is not empty, an EXIF sub-IFD pointer is added to IFD0.
pub fn exif_payload(ifd0: &[(u16, u16, u32, u32)], sub: &[(u16, u16, u32, u32)]) -> Vec<u8> {
    let mut entries0: Vec<(u16, u16, u32, u32)> = ifd0.to_vec();
    let ifd0_len = 2 + 12 * (entries0.len() + usize::from(!sub.is_empty())) + 4;
    let sub_offset = 8 + ifd0_len;
    if !sub.is_empty() {
        entries0.push((0x8769, 4, 1, u32::try_from(sub_offset).unwrap()));
    }
    let mut tiff = b"MM\0*".to_vec();
    tiff.extend_from_slice(&8u32.to_be_bytes());
    let write_ifd = |tiff: &mut Vec<u8>, entries: &[(u16, u16, u32, u32)]| {
        tiff.extend_from_slice(&u16::try_from(entries.len()).unwrap().to_be_bytes());
        for &(tag, kind, count, value) in entries {
            tiff.extend_from_slice(&tag.to_be_bytes());
            tiff.extend_from_slice(&kind.to_be_bytes());
            tiff.extend_from_slice(&count.to_be_bytes());
            if kind == 3 {
                // A SHORT is left-aligned in the 4-byte value field.
                tiff.extend_from_slice(&u16::try_from(value).unwrap().to_be_bytes());
                tiff.extend_from_slice(&[0, 0]);
            } else {
                tiff.extend_from_slice(&value.to_be_bytes());
            }
        }
        tiff.extend_from_slice(&0u32.to_be_bytes());
    };
    write_ifd(&mut tiff, &entries0);
    if !sub.is_empty() {
        write_ifd(&mut tiff, sub);
    }
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend(tiff);
    payload
}

pub fn with_orientation(jpeg: &[u8], orientation: u32) -> Vec<u8> {
    with_segment(
        jpeg,
        0xE1,
        &exif_payload(&[(0x0112, 3, 1, orientation)], &[]),
    )
}

// ---------------------------------------------------------------- APNG builder

/// One frame for [`build_apng`]: a rectangle of straight RGBA pixels.
pub struct TestFrame {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub delay: (u16, u16),
    pub dispose: png::DisposeOp,
    pub blend: png::BlendOp,
    pub rgba: Vec<u8>,
}

impl TestFrame {
    /// A rectangle filled with one colour.
    pub fn solid(
        (x, y, width, height): (u32, u32, u32, u32),
        colour: [u8; 4],
        dispose: png::DisposeOp,
        blend: png::BlendOp,
    ) -> TestFrame {
        TestFrame {
            x,
            y,
            width,
            height,
            delay: (1, 10),
            dispose,
            blend,
            rgba: colour.repeat((width * height) as usize),
        }
    }
}

/// An 8-bit RGBA APNG. With `default_image` the IDAT image is a separate
/// default image that is not part of the animation.
pub fn build_apng(
    width: u32,
    height: u32,
    plays: u32,
    default_image: Option<[u8; 4]>,
    frames: &[TestFrame],
) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .set_animated(u32::try_from(frames.len()).unwrap(), plays)
            .unwrap();
        encoder.set_sep_def_img(default_image.is_some()).unwrap();
        let mut writer = encoder.write_header().unwrap();
        if let Some(colour) = default_image {
            writer
                .write_image_data(&colour.repeat((width * height) as usize))
                .unwrap();
        }
        for frame in frames {
            writer.set_frame_position(0, 0).unwrap();
            writer
                .set_frame_dimension(frame.width, frame.height)
                .unwrap();
            writer.set_frame_position(frame.x, frame.y).unwrap();
            writer
                .set_frame_delay(frame.delay.0, frame.delay.1)
                .unwrap();
            writer.set_dispose_op(frame.dispose).unwrap();
            writer.set_blend_op(frame.blend).unwrap();
            writer.write_image_data(&frame.rgba).unwrap();
        }
        writer.finish().unwrap();
    }
    out
}

/// An 8-bit indexed PNG with explicit indices and an RGB palette.
pub fn indexed_png_with(width: u32, height: u32, indices: &[u8], palette: &[[u8; 3]]) -> Vec<u8> {
    let flat: Vec<u8> = palette.iter().flatten().copied().collect();
    encode_png(
        width,
        height,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        indices,
        Some(&flat),
        None,
    )
}

/// An 8-bit RGBA PNG with explicit pixels.
pub fn rgba_png_with(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    encode_png(
        width,
        height,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        pixels,
        None,
        None,
    )
}
