//! GPU parity with the CPU reference renderer (tasks 2.1 and 2.2; G4, G11).
//!
//! Each starter package's checkpoints are rendered on the GPU and compared with
//! the golden PNGs, which are CPU reference renders, within each checkpoint's
//! recorded tolerance. Output geometries, including a rotated and fractionally
//! scaled output, are compared with the CPU reference directly.

mod common;

use std::collections::BTreeMap;
use std::fs;

use gpu_renderer::GpuScene;
use scene_core::geometry::Rect;
use scene_core::{
    Frame, OutputGeometry, PREVIEW_BOX, RenderTarget, ScalingMode, SceneTime, Transform,
};
use serde_json::Value;

use common::{PACKAGES, decode_golden, gpu, ledger, max_difference, owner, repository, starter};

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

#[test]
fn starter_checkpoints_match_their_goldens_on_the_gpu() {
    let Some(context) = gpu() else { return };
    let mut failures = Vec::new();
    for name in PACKAGES {
        let expected = repository().join("scenes/expected").join(name);
        let list: Value =
            serde_json::from_slice(&fs::read(expected.join("checkpoints.json")).unwrap()).unwrap();
        let mut scene =
            GpuScene::prepare(context.clone(), starter(name), &ledger(), owner()).unwrap();
        let mut renders: BTreeMap<String, Frame> = BTreeMap::new();
        for checkpoint in list["checkpoints"].as_array().unwrap() {
            let label = checkpoint["name"].as_str().unwrap().to_owned();
            let t = SceneTime::from_millis(checkpoint["t_ms"].as_u64().unwrap());
            let frame = scene
                .render_frame(t, target(checkpoint["target"].as_str().unwrap()))
                .unwrap();
            assert!(!frame.degraded, "{name}/{label} is degraded");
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
                let golden = decode_golden(&expected.join(checkpoint["file"].as_str().unwrap()));
                let tolerance = u8::try_from(checkpoint["tolerance"].as_u64().unwrap()).unwrap();
                match max_difference(&frame, &golden) {
                    None => failures.push(format!("{name}/{label}: size differs from golden")),
                    Some(worst) if worst > tolerance => failures.push(format!(
                        "{name}/{label}: largest difference {worst} exceeds tolerance {tolerance}"
                    )),
                    Some(_) => {}
                }
            }
            renders.insert(label, frame);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Renders `name` at `t` for `target` on the GPU and the CPU and returns the
/// largest per-channel difference.
fn compare(
    context: &std::sync::Arc<gpu_renderer::GpuContext>,
    name: &str,
    t: SceneTime,
    target: RenderTarget,
) -> u8 {
    let mut gpu_scene =
        GpuScene::prepare(context.clone(), starter(name), &ledger(), owner()).unwrap();
    let gpu = gpu_scene.render_frame(t, target).unwrap();
    let cpu = starter(name).render(t, target);
    max_difference(&gpu, &cpu)
        .unwrap_or_else(|| panic!("{name}: GPU and CPU frame sizes differ for {target:?}"))
}

/// The tolerance for direct GPU-CPU comparisons: one sRGB code, the largest
/// tolerance any starter checkpoint records. Contracted multiply-add on the GPU
/// can move a value across one quantisation threshold.
const TOLERANCE: u8 = 1;

#[test]
fn scaling_modes_on_an_ultrawide_output_match_the_cpu_reference() {
    let Some(context) = gpu() else { return };
    let output = OutputGeometry {
        width: 3440,
        height: 1440,
    };
    let t = SceneTime::from_millis(1_300);
    for mode in [
        ScalingMode::Fit,
        ScalingMode::Fill,
        ScalingMode::Centre,
        ScalingMode::IntegerFit,
    ] {
        for name in ["harbour-dusk", "lagoon-light"] {
            let worst = compare(&context, name, t, RenderTarget::Output { output, mode });
            assert!(
                worst <= TOLERANCE,
                "{name} {mode:?}: largest difference {worst}"
            );
        }
    }
}

#[test]
fn odd_margins_use_the_background() {
    let Some(context) = gpu() else { return };
    // 320 × 180 fitted into 643 × 360 leaves 3 columns: 1 left, 2 right.
    let output = OutputGeometry {
        width: 643,
        height: 360,
    };
    let target = RenderTarget::Output {
        output,
        mode: ScalingMode::Fit,
    };
    let mut scene =
        GpuScene::prepare(context.clone(), starter("lagoon-light"), &ledger(), owner()).unwrap();
    let frame = scene.render_frame(SceneTime::ZERO, target).unwrap();
    let pixel = |x: u32, y: u32| {
        let i = ((y * frame.width + x) * 4) as usize;
        [
            frame.rgba[i],
            frame.rgba[i + 1],
            frame.rgba[i + 2],
            frame.rgba[i + 3],
        ]
    };
    let background = [0x1C, 0x16, 0x44, 255];
    assert_eq!(pixel(0, 100), background);
    assert_ne!(pixel(1, 100), background);
    assert_eq!(pixel(641, 100), background);
    assert_eq!(pixel(642, 100), background);
    assert!(compare(&context, "lagoon-light", SceneTime::ZERO, target) <= TOLERANCE);
}

#[test]
fn rotated_output_at_scale_one_and_a_half_matches_its_geometry_fixture() {
    let Some(context) = gpu() else { return };
    // A 2400 × 1440 mode rotated by 90 degrees, logical 960 × 1600 at scale 1.5:
    // the transform and the scale are applied once, giving 1440 × 2400 physical pixels.
    let output = OutputGeometry::from_mode(2400, 1440, Transform::Rotate90);
    assert_eq!(output, OutputGeometry::from_logical(960, 1600, 180));
    assert_eq!(
        output,
        OutputGeometry {
            width: 1440,
            height: 2400
        }
    );
    let target = RenderTarget::Output {
        output,
        mode: ScalingMode::Fit,
    };
    let mut scene =
        GpuScene::prepare(context.clone(), starter("harbour-dusk"), &ledger(), owner()).unwrap();
    // Scale 1440 / 320 = 4.5: the destination is 1440 × 810, centred vertically.
    assert_eq!(
        scene.renderer().placement(target).dest,
        Rect {
            x: 0,
            y: 795,
            width: 1440,
            height: 810
        }
    );
    let frame = scene
        .render_frame(SceneTime::from_millis(1_500), target)
        .unwrap();
    assert_eq!((frame.width, frame.height), (1440, 2400));
    let worst = compare(
        &context,
        "harbour-dusk",
        SceneTime::from_millis(1_500),
        target,
    );
    assert!(worst <= TOLERANCE, "largest difference {worst}");
}

#[test]
fn sixteen_layers_of_every_kind_composite_in_one_pass() {
    let Some(context) = gpu() else { return };
    // The manifest maximum of 16 layers, cycling through every layer kind with
    // offsets that leave layers partly off the canvas and translucent.
    let folder = repository().join("scenes/starter/harbour-dusk");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(folder.join("scene.json")).unwrap()).unwrap();
    let base = manifest["layers"].as_array().unwrap().clone();
    let layers: Vec<serde_json::Value> = (0..16)
        .map(|index| {
            let mut layer = base[index % base.len()].clone();
            layer["id"] = format!("layer-{index}").into();
            layer["x"] = (i64::from(index as i32 * 23 % 97) - 40).into();
            layer["y"] = (i64::from(index as i32 * 41 % 89) - 30).into();
            layer["opacity"] = (0.4 + 0.035 * index as f64).into();
            layer
        })
        .collect();
    manifest["layers"] = layers.into();
    let manifest =
        scene_core::validate_manifest_bytes(&serde_json::to_vec(&manifest).unwrap()).unwrap();
    let files: BTreeMap<String, Vec<u8>> = ["sky.png", "hills.png", "water.png", "boat.png"]
        .into_iter()
        .map(|name| (name.to_owned(), fs::read(folder.join(name)).unwrap()))
        .collect();
    let load = || {
        scene_core::SceneRenderer::from_files(
            &manifest,
            &files,
            scene_core::RenderLimits::default(),
        )
        .unwrap()
    };
    let mut scene = GpuScene::prepare(context.clone(), load(), &ledger(), owner()).unwrap();
    let mut cpu = load();
    for t in [0, 1_300, 4_600] {
        let t = SceneTime::from_millis(t);
        let gpu = scene.render_frame(t, RenderTarget::Native).unwrap();
        let reference = cpu.render(t, RenderTarget::Native);
        let worst = max_difference(&gpu, &reference).unwrap();
        assert!(worst <= TOLERANCE, "{t:?}: largest difference {worst}");
    }
}
