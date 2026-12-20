//! Standalone image import manifests (handover §3.4).

mod common;

use std::ffi::OsStr;

use common::*;
use scene_core::manifest::{LayerType, Sampling};
use scene_core::standalone::FALLBACK_TITLE;
use scene_core::{Code, SceneDir, standalone_manifest, validate_scene};

/// Writes the generated manifest and the unchanged asset bytes, then validates the folder.
fn round_trip(scene: &scene_core::StandaloneScene, bytes: &[u8]) {
    let dir = TempDir::new();
    dir.write(
        "scene.json",
        serde_json::to_string(&scene.manifest).unwrap().as_bytes(),
    );
    dir.write(scene.asset_file, bytes);
    validate_scene(&SceneDir::open(dir.path()).unwrap()).expect("generated scene validates");
}

#[test]
fn jpeg_with_orientation_six() {
    let bytes = with_orientation(&jpeg_fixture("rgb-1920x1080.jpg"), 6);
    let scene = standalone_manifest(OsStr::new("Sunset over the bay.jpg"), &bytes).unwrap();
    let manifest = &scene.manifest;
    assert_eq!(
        (manifest.canvas.width, manifest.canvas.height),
        (1080, 1920)
    );
    assert_eq!(manifest.canvas.background, "#000000");
    assert_eq!(manifest.canvas.sampling, Sampling::Linear);
    assert_eq!(manifest.title, "Sunset over the bay");
    let layer = &manifest.layers[0];
    assert_eq!(layer.kind, LayerType::Image);
    assert_eq!((layer.x, layer.y, layer.opacity), (0, 0, 1.0));
    assert!(layer.cycles.is_none());
    assert_eq!(layer.file, scene.asset_file);
    round_trip(&scene, &bytes);
}

#[test]
fn indexed_png_becomes_a_static_nearest_image() {
    let bytes = indexed_png(32, 16, 16, None);
    let scene = standalone_manifest(OsStr::new("pixels.png"), &bytes).unwrap();
    assert_eq!(scene.manifest.layers[0].kind, LayerType::Image);
    assert_eq!(scene.manifest.canvas.sampling, Sampling::Nearest);
    assert!(scene.manifest.layers[0].cycles.is_none());
    assert_eq!(
        (scene.manifest.canvas.width, scene.manifest.canvas.height),
        (32, 16)
    );
    round_trip(&scene, &bytes);
}

#[test]
fn static_png_is_a_linear_image() {
    let bytes = rgba_png(20, 10);
    let scene = standalone_manifest(OsStr::new("photo.png"), &bytes).unwrap();
    assert_eq!(scene.manifest.layers[0].kind, LayerType::Image);
    assert_eq!(scene.manifest.canvas.sampling, Sampling::Linear);
    round_trip(&scene, &bytes);
}

#[test]
fn real_apng_becomes_an_apng_layer() {
    let bytes = apng(24, 12, 4, (1, 10));
    let scene = standalone_manifest(OsStr::new("ferry.apng"), &bytes).unwrap();
    assert_eq!(scene.manifest.layers[0].kind, LayerType::Apng);
    assert_eq!(scene.manifest.canvas.sampling, Sampling::Linear);
    assert_eq!(
        (scene.manifest.canvas.width, scene.manifest.canvas.height),
        (24, 12)
    );
    round_trip(&scene, &bytes);
}

#[test]
fn bounds_exceeded_fail_before_commit() {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&9000u32.to_be_bytes());
    ihdr.extend_from_slice(&10u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let bytes = assemble(&[(*b"IHDR", ihdr), (*b"IDAT", vec![]), (*b"IEND", vec![])]);
    let diagnostic = standalone_manifest(OsStr::new("huge.png"), &bytes).unwrap_err();
    assert_eq!(diagnostic.code, Code::ResourceLimit);
    assert_eq!(diagnostic.field_path.to_string(), "layers[0].file");
}

#[test]
fn unsupported_file_is_rejected() {
    let diagnostic = standalone_manifest(OsStr::new("anim.gif"), b"GIF89a").unwrap_err();
    assert_eq!(diagnostic.code, Code::UnsupportedFormat);
}

#[test]
fn empty_and_long_names() {
    let bytes = rgba_png(2, 2);
    let empty = standalone_manifest(OsStr::new(" .png"), &bytes).unwrap();
    assert_eq!(empty.manifest.title, FALLBACK_TITLE);
    let long =
        standalone_manifest(OsStr::new(&format!("{}.png", "w".repeat(300))), &bytes).unwrap();
    assert_eq!(long.manifest.title.chars().count(), 120);
    round_trip(&long, &bytes);
}
