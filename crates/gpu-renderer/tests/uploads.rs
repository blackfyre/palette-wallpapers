//! Upload discipline (task 1.3; G6).
//!
//! The plan tests run everywhere: they drive the CPU scene through the same
//! upload plan that the GPU scene uses. The counter tests run on a GPU.

mod common;

use gpu_renderer::{GpuScene, UploadPlan};
use scene_core::{RenderTarget, SceneTime};

use common::{gpu, ledger, owner, starter, still_scene};

/// Ticks at 30 FPS for `seconds`.
fn ticks(seconds: u64) -> impl Iterator<Item = SceneTime> {
    (0..seconds * 30).map(|i| SceneTime::from_nanos(i * 1_000_000_000 / 30))
}

#[test]
fn a_palette_only_tick_plans_only_palette_uploads() {
    let mut scene = starter("lagoon-light");
    let mut plan = UploadPlan::new(&scene);
    let mut palette = 0;
    for t in ticks(5) {
        scene.advance(t);
        for upload in plan.plan(&scene) {
            assert!(matches!(
                upload,
                gpu_renderer::uploads::Upload::Palette { layer: 0 }
            ));
            palette += 1;
        }
    }
    // The smooth water cycle changes the palette on every tick.
    assert_eq!(palette, 150);
}

#[test]
fn an_unchanged_palette_is_not_uploaded_again() {
    let mut scene = starter("lagoon-light");
    let mut plan = UploadPlan::new(&scene);
    scene.advance(SceneTime::from_millis(55));
    assert_eq!(plan.plan(&scene).len(), 1);
    scene.advance(SceneTime::from_millis(55));
    assert!(plan.plan(&scene).is_empty());
}

#[test]
fn apng_frames_upload_only_at_frame_boundaries() {
    let mut scene = starter("drifting-lantern");
    let mut plan = UploadPlan::new(&scene);
    let mut uploads = 0;
    for t in ticks(4) {
        scene.advance(t);
        uploads += plan.plan(&scene).len();
    }
    // 24 frames of 1/12 s loop every 2 s: 48 frame changes in 4 s, 120 ticks.
    assert_eq!(uploads, 48);
}

#[test]
fn a_still_scene_plans_no_uploads_after_preparation() {
    let mut scene = still_scene();
    let mut plan = UploadPlan::new(&scene);
    for t in ticks(60) {
        scene.advance(t);
        assert!(plan.plan(&scene).is_empty());
    }
}

#[test]
fn still_scene_for_60_seconds_uploads_each_texture_once() {
    let Some(context) = gpu() else { return };
    let mut scene = GpuScene::prepare(context, still_scene(), &ledger(), owner()).unwrap();
    for t in ticks(60) {
        scene.render(t, RenderTarget::Native).unwrap();
    }
    let uploads = scene.uploads();
    assert_eq!(uploads.image_textures, 1);
    assert_eq!(uploads.image_data_uploads(), 1);
    assert_eq!(uploads.palette_uploads, 0);
}

#[test]
fn palette_only_ticks_upload_no_image_data_on_the_gpu() {
    let Some(context) = gpu() else { return };
    let mut scene =
        GpuScene::prepare(context, starter("lagoon-light"), &ledger(), owner()).unwrap();
    for t in ticks(5) {
        scene.render(t, RenderTarget::Native).unwrap();
    }
    let uploads = scene.uploads();
    assert_eq!(uploads.index_textures, 1);
    assert_eq!(uploads.image_data_uploads(), 1);
    assert_eq!(uploads.palette_uploads, 150);
    // Each palette upload is one 256-entry texture of 16-byte entries.
    let index_bytes = u64::from(scene.renderer().width()) * u64::from(scene.renderer().height());
    assert_eq!(uploads.bytes, index_bytes + 150 * 256 * 16);
}
