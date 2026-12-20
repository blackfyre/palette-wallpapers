//! Golden expectations for the starter scene packages (handover §3.4; gates
//! G11, G3 and G4).
//!
//! Each package in `scenes/starter/<name>` has a `scenes/expected/<name>/checkpoints.json`
//! listing render checkpoints: a time, a target (`native` canvas 1:1 or the
//! 640 × 360 `preview` fit box) and one of: a golden PNG with a per-channel
//! tolerance; `equals`, an earlier checkpoint whose render must be identical;
//! or `differs_from`, an earlier checkpoint whose render must differ. The test loads each package through the validator and the CPU
//! reference renderer and compares.
//!
//! To regenerate the golden PNGs after an intended rendering change, run
//! `PALETTE_BLESS_GOLDENS=1 cargo test -p scene-core --test starter_scenes`
//! and review the image diff.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use scene_core::{
    Frame, PREVIEW_BOX, RenderTarget, SceneDir, SceneRenderer, SceneTime, validate_scene,
};

const PACKAGES: [&str; 3] = ["lagoon-light", "drifting-lantern", "harbour-dusk"];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn decode_golden(path: &Path) -> (u32, u32, Vec<u8>) {
    let bytes = fs::read(path).unwrap_or_else(|_| panic!("missing golden {}", path.display()));
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba, "{}", path.display());
    assert_eq!(info.bit_depth, png::BitDepth::Eight, "{}", path.display());
    buffer.truncate(info.buffer_size());
    (info.width, info.height, buffer)
}

fn encode_golden(path: &Path, frame: &Frame) {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, frame.width, frame.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&frame.rgba).unwrap();
    }
    fs::write(path, out).unwrap();
}

/// Compares a render with a golden image. Returns a description of the first
/// difference, or `None` when every channel is within `tolerance`.
fn compare(frame: &Frame, golden: &(u32, u32, Vec<u8>), tolerance: u8) -> Option<String> {
    if (frame.width, frame.height) != (golden.0, golden.1) {
        return Some(format!(
            "size {}×{} differs from golden {}×{}",
            frame.width, frame.height, golden.0, golden.1
        ));
    }
    let mut worst = 0u8;
    let mut first = None;
    for (index, (a, b)) in frame.rgba.iter().zip(&golden.2).enumerate() {
        let difference = a.abs_diff(*b);
        if difference > tolerance && first.is_none() {
            first = Some(index);
        }
        worst = worst.max(difference);
    }
    first.map(|index| {
        let pixel = index / 4;
        format!(
            "pixel ({}, {}) channel {} differs by more than {tolerance} (largest difference {worst})",
            pixel as u32 % frame.width,
            pixel as u32 / frame.width,
            index % 4
        )
    })
}

fn target(name: &str) -> RenderTarget {
    match name {
        "native" => RenderTarget::Native,
        "preview" => RenderTarget::Fit {
            width: PREVIEW_BOX.0,
            height: PREVIEW_BOX.1,
        },
        other => panic!("unknown target {other}"),
    }
}

fn check_package(name: &str) -> Vec<String> {
    let root = repository();
    let folder = root.join("scenes/starter").join(name);
    let expected = root.join("scenes/expected").join(name);
    let bless = std::env::var_os("PALETTE_BLESS_GOLDENS").is_some();
    let dir = SceneDir::open(&folder).unwrap();
    validate_scene(&dir).unwrap_or_else(|diagnostics| panic!("{name}: {diagnostics:?}"));
    let mut renderer = SceneRenderer::load(&dir).unwrap();
    let list: Value =
        serde_json::from_slice(&fs::read(expected.join("checkpoints.json")).unwrap()).unwrap();
    assert_eq!(list["scene"], name);
    let mut renders: BTreeMap<String, Frame> = BTreeMap::new();
    let mut failures = Vec::new();
    for checkpoint in list["checkpoints"].as_array().unwrap() {
        let label = checkpoint["name"].as_str().unwrap().to_owned();
        let t = SceneTime::from_millis(checkpoint["t_ms"].as_u64().unwrap());
        let frame = renderer.render(t, target(checkpoint["target"].as_str().unwrap()));
        assert!(!frame.degraded, "{name}/{label} is degraded");
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        if let Some(other) = checkpoint["differs_from"].as_str() {
            if renders.get(other).is_none_or(|earlier| *earlier == frame) {
                failures.push(format!("{name}/{label}: render equals checkpoint {other}"));
            }
        } else if let Some(other) = checkpoint["equals"].as_str() {
            if renders.get(other) != Some(&frame) {
                failures.push(format!(
                    "{name}/{label}: render differs from checkpoint {other}"
                ));
            }
        } else {
            let file = expected.join(checkpoint["file"].as_str().unwrap());
            let tolerance = u8::try_from(checkpoint["tolerance"].as_u64().unwrap()).unwrap();
            if bless {
                encode_golden(&file, &frame);
            } else if let Some(problem) = compare(&frame, &decode_golden(&file), tolerance) {
                failures.push(format!("{name}/{label}: {problem}"));
            }
        }
        renders.insert(label, frame);
    }
    failures
}

#[test]
fn starter_packages_match_their_goldens() {
    let failures: Vec<String> = PACKAGES
        .iter()
        .flat_map(|name| check_package(name))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_starter_package_has_provenance_and_licence() {
    for name in PACKAGES {
        let folder = repository().join("scenes/starter").join(name);
        let manifest: Value =
            serde_json::from_slice(&fs::read(folder.join("scene.json")).unwrap()).unwrap();
        assert_eq!(manifest["license"], "MIT", "{name}");
        assert!(
            manifest["source"]
                .as_str()
                .unwrap()
                .contains("generate-starter-scenes.py")
        );
        let provenance = fs::read_to_string(folder.join("PROVENANCE.md")).unwrap();
        assert!(provenance.contains("Licence: MIT"), "{name}");
        assert!(provenance.contains("original artwork"), "{name}");
    }
}

#[test]
fn a_deliberate_change_beyond_tolerance_is_detected() {
    let folder = repository().join("scenes/starter/lagoon-light");
    let golden = decode_golden(&repository().join("scenes/expected/lagoon-light/poster.png"));
    let mut renderer = SceneRenderer::load(&SceneDir::open(&folder).unwrap()).unwrap();
    let mut frame = renderer.poster(RenderTarget::Native);
    assert_eq!(compare(&frame, &golden, 0), None);
    frame.rgba[4 * 1000] ^= 0x02;
    assert!(compare(&frame, &golden, 1).is_some());
    frame.rgba[4 * 1000] ^= 0x03;
    // A difference of 1 is within a tolerance of 1 but not of 0.
    assert_eq!(compare(&frame, &golden, 1), None);
    assert!(compare(&frame, &golden, 0).is_some());
}

#[test]
fn starter_timing_checkpoints() {
    let load = |name: &str| {
        let folder = repository().join("scenes/starter").join(name);
        SceneRenderer::load(&SceneDir::open(&folder).unwrap()).unwrap()
    };
    // Lantern: infinite loop of exactly 2 s.
    let lantern = load("drifting-lantern");
    let timeline = lantern.apng_timeline(0).unwrap();
    assert_eq!(timeline.end_time(), None);
    assert_eq!(
        timeline.frame_time(1, 0),
        Some(SceneTime::from_millis(2_000))
    );
    // Harbour: the boat (layer 3) plays twice, 8 × 1/4 s each, then holds frame 7.
    let mut harbour = load("harbour-dusk");
    assert_eq!(
        harbour.apng_timeline(3).unwrap().end_time(),
        Some(SceneTime::from_millis(4_000))
    );
    harbour.render(SceneTime::from_millis(3_999), RenderTarget::Native);
    assert_eq!(harbour.apng_frame(3), Some(7));
    harbour.render(SceneTime::from_millis(86_400_000), RenderTarget::Native);
    assert_eq!(harbour.apng_frame(3), Some(7));
}
