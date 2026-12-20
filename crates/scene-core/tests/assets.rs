//! Asset acceptance fixtures (handover §3.1): signatures and type agreement,
//! indexed PNG decoding, image PNG and JPEG acceptance with EXIF orientation,
//! APNG structure, colour signalling and header-bomb bounds.

mod common;

use common::*;
use scene_core::Code;
use scene_core::asset::{self, AssetKind, decode_image_rgba, decode_indexed, inspect};
use scene_core::manifest::LayerType::{Apng, Image, Indexed};
use scene_core::png_scan::FrameControl;

fn rejects(result: Result<asset::AssetInfo, (Code, &'static str)>, code: Code, key: &str) {
    match result {
        Err((found_code, found_key)) => assert_eq!((found_code, found_key), (code, key)),
        Ok(info) => panic!("expected {code} {key}, accepted {info:?}"),
    }
}

// ------------------------------------------------ 3.1 signature and type agreement

#[test]
fn jpeg_bytes_are_detected_by_signature_whatever_the_name() {
    // The file name plays no part: only bytes are inspected.
    let info = inspect(Image, &jpeg_fixture("rgb-400x300.jpg")).unwrap();
    assert!(matches!(info.kind, AssetKind::Jpeg { orientation: 1 }));
}

#[test]
fn static_png_declared_as_apng_is_rejected() {
    rejects(
        inspect(Apng, &rgba_png(4, 4)),
        Code::UnsupportedFormat,
        "apng.not_animated",
    );
}

#[test]
fn type_mismatches_are_rejected() {
    rejects(
        inspect(Indexed, &jpeg_fixture("rgb-2x1.jpg")),
        Code::UnsupportedFormat,
        "asset.type_mismatch",
    );
    rejects(
        inspect(Apng, &jpeg_fixture("rgb-2x1.jpg")),
        Code::UnsupportedFormat,
        "asset.type_mismatch",
    );
    rejects(
        inspect(Image, &apng(4, 4, 2, (1, 10))),
        Code::UnsupportedFormat,
        "asset.type_mismatch",
    );
    rejects(
        inspect(Indexed, &apng(4, 4, 2, (1, 10))),
        Code::UnsupportedFormat,
        "asset.type_mismatch",
    );
}

#[test]
fn unknown_signature_is_rejected() {
    rejects(
        inspect(Image, b"GIF89a......"),
        Code::UnsupportedFormat,
        "asset.signature",
    );
    rejects(
        inspect(Image, b""),
        Code::UnsupportedFormat,
        "asset.signature",
    );
}

#[test]
fn truncated_png_is_rejected() {
    let png = rgba_png(4, 4);
    rejects(
        inspect(Image, &png[..png.len() - 20]),
        Code::UnsupportedFormat,
        "png.malformed",
    );
}

#[test]
fn corrupt_image_data_is_rejected() {
    let png = edit_chunk(&rgba_png(4, 4), b"IDAT", 0, |data| {
        data.iter_mut().for_each(|byte| *byte ^= 0x5A)
    });
    rejects(
        inspect(Image, &png),
        Code::UnsupportedFormat,
        "png.malformed",
    );
}

// ------------------------------------------------ 3.2 indexed PNG

fn pack(indices: &[u8], depth: usize, width: usize) -> Vec<u8> {
    let row_bytes = (width * depth).div_ceil(8);
    let mut out = Vec::new();
    for row in indices.chunks(width) {
        let mut packed = vec![0u8; row_bytes];
        for (x, &index) in row.iter().enumerate() {
            let bit = x * depth;
            packed[bit / 8] |= index << (8 - depth - bit % 8);
        }
        out.extend(packed);
    }
    out
}

#[test]
fn every_indexed_bit_depth_unpacks_to_original_indices() {
    for (depth, bit_depth) in [
        (1usize, png::BitDepth::One),
        (2, png::BitDepth::Two),
        (4, png::BitDepth::Four),
        (8, png::BitDepth::Eight),
    ] {
        let entries = 1usize << depth;
        let (width, height) = (5usize, 3usize);
        let indices: Vec<u8> = (0..width * height)
            .map(|i| u8::try_from((i * 7) % entries).unwrap())
            .collect();
        let bytes = encode_png(
            5,
            3,
            png::ColorType::Indexed,
            bit_depth,
            &pack(&indices, depth, width),
            Some(&grey_palette(entries)),
            None,
        );
        let image = decode_indexed(&bytes).unwrap();
        assert_eq!(image.indices, indices, "bit depth {depth}");
        assert_eq!(image.palette.len(), entries);
        assert!(inspect(Indexed, &bytes).is_ok(), "bit depth {depth}");
    }
}

#[test]
fn duplicate_palette_colours_stay_distinct() {
    let mut palette = grey_palette(64);
    palette[3 * 3..3 * 3 + 3].copy_from_slice(&[9, 9, 9]);
    palette[40 * 3..40 * 3 + 3].copy_from_slice(&[9, 9, 9]);
    let pixels: Vec<u8> = (0..64).collect();
    let bytes = encode_png(
        8,
        8,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &pixels,
        Some(&palette),
        None,
    );
    let image = decode_indexed(&bytes).unwrap();
    assert_eq!(image.palette.len(), 64);
    assert_eq!(image.palette[3], [9, 9, 9, 255]);
    assert_eq!(image.palette[40], [9, 9, 9, 255]);
    assert_eq!(image.indices[3], 3);
    assert_eq!(image.indices[40], 40);
}

#[test]
fn short_trns_leaves_remaining_entries_opaque() {
    let image = decode_indexed(&indexed_png(4, 4, 16, Some(&[0, 10, 20, 30]))).unwrap();
    assert_eq!(image.palette[0][3], 0);
    assert_eq!(image.palette[3][3], 30);
    assert!(image.palette[4..].iter().all(|entry| entry[3] == 255));
}

#[test]
fn truecolour_png_as_indexed_is_rejected() {
    rejects(
        inspect(Indexed, &rgba_png(4, 4)),
        Code::UnsupportedFormat,
        "indexed.color_type",
    );
}

#[test]
fn index_beyond_palette_is_rejected() {
    // Index 5 with a 4-entry palette.
    let bytes = encode_png(
        2,
        1,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &[0, 5],
        Some(&grey_palette(4)),
        None,
    );
    rejects(
        inspect(Indexed, &bytes),
        Code::UnsupportedFormat,
        "indexed.index_out_of_palette",
    );
}

#[test]
fn trns_longer_than_palette_is_rejected() {
    let bytes = edit_chunk(
        &indexed_png(2, 2, 4, Some(&[255, 255])),
        b"tRNS",
        0,
        |data| {
            *data = vec![255; 5];
        },
    );
    rejects(
        inspect(Indexed, &bytes),
        Code::UnsupportedFormat,
        "png.malformed",
    );
}

// ------------------------------------------------ 3.3 image PNG and JPEG

#[test]
fn accepted_png_sample_types() {
    let cases: [(png::ColorType, png::BitDepth, usize); 9] = [
        (png::ColorType::Grayscale, png::BitDepth::One, 1),
        (png::ColorType::Grayscale, png::BitDepth::Two, 1),
        (png::ColorType::Grayscale, png::BitDepth::Four, 1),
        (png::ColorType::Grayscale, png::BitDepth::Eight, 1),
        (png::ColorType::Rgb, png::BitDepth::Eight, 3),
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight, 2),
        (png::ColorType::Rgba, png::BitDepth::Eight, 4),
        (png::ColorType::Indexed, png::BitDepth::One, 0),
        (png::ColorType::Indexed, png::BitDepth::Eight, 0),
    ];
    for (color, depth, channels) in cases {
        let bits = depth as usize;
        let row = if channels == 0 {
            (4 * bits).div_ceil(8)
        } else {
            (4 * bits * channels).div_ceil(8)
        };
        let palette = (color == png::ColorType::Indexed).then(|| grey_palette(2));
        let bytes = encode_png(
            4,
            2,
            color,
            depth,
            &vec![0u8; row * 2],
            palette.as_deref(),
            None,
        );
        let info =
            inspect(Image, &bytes).unwrap_or_else(|error| panic!("{color:?} {depth:?}: {error:?}"));
        assert_eq!((info.width, info.height), (4, 2));
        let rgba = decode_image_rgba(&bytes).unwrap();
        assert_eq!(rgba.pixels.len(), 4 * 2 * 4, "{color:?} {depth:?}");
    }
}

#[test]
fn one_bit_indexed_png_expands_to_rgba() {
    let palette = [255, 0, 0, 0, 0, 255];
    let bytes = encode_png(
        2,
        1,
        png::ColorType::Indexed,
        png::BitDepth::One,
        &[0b0100_0000],
        Some(&palette),
        Some(&[128]),
    );
    let image = decode_image_rgba(&bytes).unwrap();
    assert_eq!(image.pixels, vec![255, 0, 0, 128, 0, 0, 255, 255]);
}

#[test]
fn sixteen_bit_png_is_rejected() {
    let bytes = encode_png(
        2,
        2,
        png::ColorType::Rgb,
        png::BitDepth::Sixteen,
        &[0u8; 2 * 2 * 6],
        None,
        None,
    );
    rejects(
        inspect(Image, &bytes),
        Code::UnsupportedFormat,
        "asset.sample_depth",
    );
}

#[test]
fn every_jpeg_orientation_sets_oriented_dimensions() {
    let base = jpeg_fixture("rgb-400x300.jpg");
    for orientation in 1..=8u32 {
        let info = inspect(Image, &with_orientation(&base, orientation)).unwrap();
        let expected = if orientation >= 5 {
            (300, 400)
        } else {
            (400, 300)
        };
        assert_eq!(
            (info.width, info.height),
            expected,
            "orientation {orientation}"
        );
        assert_eq!(
            info.kind,
            AssetKind::Jpeg {
                orientation: u8::try_from(orientation).unwrap()
            }
        );
    }
}

#[test]
fn jpeg_orientation_moves_pixels() {
    let base = jpeg_fixture("rgb-2x1.jpg");
    let is_red = |p: &[u8]| p[0] > 200 && p[2] < 60;
    let is_blue = |p: &[u8]| p[2] > 200 && p[0] < 60;
    let upright = decode_image_rgba(&base).unwrap();
    assert!(is_red(&upright.pixels[..4]) && is_blue(&upright.pixels[4..]));
    let six = decode_image_rgba(&with_orientation(&base, 6)).unwrap();
    assert_eq!((six.width, six.height), (1, 2));
    assert!(is_red(&six.pixels[..4]) && is_blue(&six.pixels[4..]));
    let eight = decode_image_rgba(&with_orientation(&base, 8)).unwrap();
    assert!(is_blue(&eight.pixels[..4]) && is_red(&eight.pixels[4..]));
    let two = decode_image_rgba(&with_orientation(&base, 2)).unwrap();
    assert!(is_blue(&two.pixels[..4]) && is_red(&two.pixels[4..]));
}

#[test]
fn malformed_orientation_is_rejected() {
    let base = jpeg_fixture("rgb-400x300.jpg");
    for orientation in [0u32, 9, 65535] {
        rejects(
            inspect(Image, &with_orientation(&base, orientation)),
            Code::UnsupportedFormat,
            "jpeg.orientation",
        );
    }
    let long = with_segment(&base, 0xE1, &exif_payload(&[(0x0112, 4, 1, 6)], &[]));
    rejects(
        inspect(Image, &long),
        Code::UnsupportedFormat,
        "jpeg.orientation",
    );
    let counted = with_segment(&base, 0xE1, &exif_payload(&[(0x0112, 3, 2, 6)], &[]));
    rejects(
        inspect(Image, &counted),
        Code::UnsupportedFormat,
        "jpeg.orientation",
    );
    let garbage = with_segment(&base, 0xE1, b"Exif\0\0XXXXXXXX");
    rejects(
        inspect(Image, &garbage),
        Code::UnsupportedFormat,
        "jpeg.exif_malformed",
    );
}

#[test]
fn missing_orientation_means_one() {
    let info = inspect(Image, &jpeg_fixture("rgb-400x300.jpg")).unwrap();
    assert_eq!((info.width, info.height), (400, 300));
}

#[test]
fn greyscale_and_progressive_jpeg_are_accepted() {
    assert!(inspect(Image, &jpeg_fixture("gray-16x8.jpg")).is_ok());
    assert!(inspect(Image, &jpeg_fixture("progressive-16x8.jpg")).is_ok());
    assert_eq!(
        decode_image_rgba(&jpeg_fixture("gray-16x8.jpg"))
            .unwrap()
            .pixels
            .len(),
        16 * 8 * 4
    );
}

#[test]
fn cmyk_jpeg_is_rejected() {
    rejects(
        inspect(Image, &jpeg_fixture("cmyk-16x8.jpg")),
        Code::UnsupportedFormat,
        "jpeg.cmyk",
    );
}

fn patch_sof(jpeg: &[u8], offset: usize, bytes: &[u8]) -> Vec<u8> {
    let mut out = jpeg.to_vec();
    let sof = out
        .windows(2)
        .position(|pair| pair[0] == 0xFF && (pair[1] == 0xC0 || pair[1] == 0xC2))
        .unwrap();
    // Marker (2) + length (2), then precision, height, width, components.
    out[sof + 4 + offset..sof + 4 + offset + bytes.len()].copy_from_slice(bytes);
    out
}

#[test]
fn twelve_bit_jpeg_is_rejected() {
    let jpeg = patch_sof(&jpeg_fixture("rgb-400x300.jpg"), 0, &[12]);
    rejects(
        inspect(Image, &jpeg),
        Code::UnsupportedFormat,
        "asset.sample_depth",
    );
}

#[test]
fn lossless_jpeg_is_rejected() {
    let mut jpeg = jpeg_fixture("rgb-400x300.jpg");
    let sof = jpeg
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC0])
        .unwrap();
    jpeg[sof + 1] = 0xC3;
    rejects(
        inspect(Image, &jpeg),
        Code::UnsupportedFormat,
        "jpeg.coding",
    );
}

// ------------------------------------------------ 3.4 APNG structure

#[test]
fn three_hundred_frames_are_accepted_and_301_rejected() {
    let info = inspect(Apng, &apng(2, 2, 300, (1, 100))).unwrap();
    assert_eq!(
        info.kind,
        AssetKind::Apng {
            frames: 300,
            plays: 0
        }
    );
    rejects(
        inspect(Apng, &apng(2, 2, 301, (1, 100))),
        Code::ResourceLimit,
        "apng.frames",
    );
}

#[test]
fn frame_rectangle_outside_canvas_is_rejected() {
    // Second fcTL: x_offset (bytes 12..16) moved so that x + width exceeds the canvas.
    let bytes = edit_chunk(&apng(4, 4, 2, (1, 10)), b"fcTL", 1, |data| {
        data[12..16].copy_from_slice(&1u32.to_be_bytes());
    });
    rejects(
        inspect(Apng, &bytes),
        Code::UnsupportedFormat,
        "apng.frame_rectangle",
    );
}

#[test]
fn frame_delay_limits() {
    assert!(inspect(Apng, &apng(2, 2, 2, (60, 1))).is_ok());
    rejects(
        inspect(Apng, &apng(2, 2, 2, (61, 1))),
        Code::ResourceLimit,
        "apng.frame_delay",
    );
    // A zero denominator means 100: 6000/100 s is exactly 60 s.
    assert!(inspect(Apng, &apng(2, 2, 1, (6000, 0))).is_ok());
    rejects(
        inspect(Apng, &apng(2, 2, 1, (6001, 0))),
        Code::ResourceLimit,
        "apng.frame_delay",
    );
}

#[test]
fn playthrough_limit_is_thirty_minutes() {
    assert!(inspect(Apng, &apng(2, 2, 30, (60, 1))).is_ok());
    rejects(
        inspect(Apng, &apng(2, 2, 31, (60, 1))),
        Code::ResourceLimit,
        "apng.playthrough",
    );
}

/// Sets the delay of the `nth` fcTL chunk.
fn set_delay(png: &[u8], nth: usize, numerator: u16, denominator: u16) -> Vec<u8> {
    edit_chunk(png, b"fcTL", nth, |data| {
        data[20..22].copy_from_slice(&numerator.to_be_bytes());
        data[22..24].copy_from_slice(&denominator.to_be_bytes());
    })
}

#[test]
fn playthrough_of_exactly_thirty_minutes_in_thirds_is_accepted() {
    // 29 x 60/1 + 1/3 + 179/3 = 1800 s exactly. Rounding each frame up to whole
    // nanoseconds would give 1800 s + 1 ns and reject it.
    let exact = set_delay(&set_delay(&apng(2, 2, 31, (60, 1)), 29, 1, 3), 30, 179, 3);
    assert!(inspect(Apng, &exact).is_ok());
    // 29 x 60/1 + 1/3 + 180/3 = 1800 1/3 s.
    let over = set_delay(&set_delay(&apng(2, 2, 31, (60, 1)), 29, 1, 3), 30, 180, 3);
    rejects(
        inspect(Apng, &over),
        Code::ResourceLimit,
        "apng.playthrough",
    );
}

#[test]
fn zero_delay_numerator_normalises_to_ten_ms() {
    let frame = |num, den| FrameControl {
        width: 1,
        height: 1,
        x_offset: 0,
        y_offset: 0,
        delay_num: num,
        delay_den: den,
        dispose_op: 0,
        blend_op: 0,
    };
    assert_eq!(asset::frame_delay(&frame(0, 0)), (1, 100));
    assert_eq!(asset::frame_delay(&frame(0, 7)), (1, 100));
    assert_eq!(asset::frame_delay(&frame(1, 0)), (1, 100));
    assert_eq!(asset::frame_delay(&frame(1, 3)), (1, 3));
}

#[test]
fn frame_count_mismatch_is_rejected() {
    let bytes = edit_chunk(&apng(2, 2, 2, (1, 10)), b"acTL", 0, |data| {
        data[0..4].copy_from_slice(&3u32.to_be_bytes());
    });
    rejects(
        inspect(Apng, &bytes),
        Code::UnsupportedFormat,
        "png.malformed",
    );
}

#[test]
fn sixteen_bit_apng_is_rejected() {
    let bytes = edit_chunk(&apng(2, 2, 1, (1, 10)), b"IHDR", 0, |data| data[8] = 16);
    rejects(
        inspect(Apng, &bytes),
        Code::UnsupportedFormat,
        "asset.sample_depth",
    );
}

// ------------------------------------------------ 3.5 colour signalling

#[test]
fn png_colour_signalling() {
    let base = rgba_png(2, 2);
    let gama = |value: u32| insert_after_ihdr(&base, b"gAMA", &value.to_be_bytes());
    let chrm = |values: [u32; 8]| {
        let data: Vec<u8> = values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect();
        insert_after_ihdr(&base, b"cHRM", &data)
    };
    // Accepted: untagged, sRGB, canonical gAMA, canonical cHRM, sRGB with both.
    assert!(inspect(Image, &base).is_ok());
    assert!(inspect(Image, &insert_after_ihdr(&base, b"sRGB", &[0])).is_ok());
    assert!(inspect(Image, &gama(45_455)).is_ok());
    let canonical = [
        31_270, 32_900, 64_000, 33_000, 30_000, 60_000, 15_000, 6_000,
    ];
    assert!(inspect(Image, &chrm(canonical)).is_ok());
    let all = insert_after_ihdr(
        &insert_after_ihdr(&gama(45_455), b"sRGB", &[1]),
        b"cHRM",
        &canonical
            .iter()
            .flat_map(|v: &u32| v.to_be_bytes())
            .collect::<Vec<u8>>(),
    );
    assert!(inspect(Image, &all).is_ok());
    // Rejected.
    rejects(
        inspect(Image, &gama(100_000)),
        Code::UnsupportedFormat,
        "colour.png_gama",
    );
    let mut wide = canonical;
    wide[2] = 70_000;
    rejects(
        inspect(Image, &chrm(wide)),
        Code::UnsupportedFormat,
        "colour.png_chrm",
    );
    rejects(
        inspect(Image, &insert_after_ihdr(&base, b"iCCP", b"profile\0\0x")),
        Code::UnsupportedFormat,
        "colour.png_iccp",
    );
    rejects(
        inspect(Image, &insert_after_ihdr(&base, b"cICP", &[9, 16, 0, 1])),
        Code::UnsupportedFormat,
        "colour.png_cicp",
    );
    rejects(
        inspect(
            Image,
            &insert_after_ihdr(&gama(45_455), b"gAMA", &45_455u32.to_be_bytes()),
        ),
        Code::UnsupportedFormat,
        "colour.png_conflict",
    );
    // The same rules apply to indexed and APNG layers.
    let indexed = insert_after_ihdr(&indexed_png(2, 2, 4, None), b"iCCP", b"p\0\0x");
    rejects(
        inspect(Indexed, &indexed),
        Code::UnsupportedFormat,
        "colour.png_iccp",
    );
    let animated = insert_after_ihdr(&apng(2, 2, 1, (1, 10)), b"gAMA", &1u32.to_be_bytes());
    rejects(
        inspect(Apng, &animated),
        Code::UnsupportedFormat,
        "colour.png_gama",
    );
}

#[test]
fn jpeg_colour_signalling() {
    let base = jpeg_fixture("rgb-400x300.jpg");
    let icc = with_segment(&base, 0xE2, b"ICC_PROFILE\0\x01\x01profile-bytes");
    rejects(
        inspect(Image, &icc),
        Code::UnsupportedFormat,
        "colour.jpeg_icc",
    );
    let srgb = with_segment(
        &base,
        0xE1,
        &exif_payload(&[(0x0112, 3, 1, 1)], &[(0xA001, 3, 1, 1)]),
    );
    assert!(inspect(Image, &srgb).is_ok());
    let uncalibrated = with_segment(&base, 0xE1, &exif_payload(&[], &[(0xA001, 3, 1, 0xFFFF)]));
    rejects(
        inspect(Image, &uncalibrated),
        Code::UnsupportedFormat,
        "colour.jpeg_exif_colour_space",
    );
}

// ------------------------------------------------ 3.6 header bombs

fn header_only_png(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    assemble(&[
        (*b"IHDR", ihdr),
        (*b"IDAT", vec![0x78, 0x9C]),
        (*b"IEND", vec![]),
    ])
}

#[test]
fn header_bomb_is_rejected_before_decoding() {
    // 100,000 x 10 would need 4 MB per frame; the scanner rejects it from IHDR alone,
    // before the deliberately broken IDAT is ever decompressed.
    for (width, height) in [(100_000, 10), (8193, 1), (1, 8193), (8192, 8192)] {
        for layer in [Image, Indexed, Apng] {
            rejects(
                inspect(layer, &header_only_png(width, height)),
                Code::ResourceLimit,
                "asset.dimensions",
            );
        }
    }
    let jpeg = patch_sof(&jpeg_fixture("rgb-400x300.jpg"), 3, &9000u16.to_be_bytes());
    rejects(
        inspect(Image, &jpeg),
        Code::ResourceLimit,
        "asset.dimensions",
    );
}
