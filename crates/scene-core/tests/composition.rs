//! APNG composition, layer compositing, poster, geometry and the CPU reference
//! renderer (handover §3.1, §3.3, FR-03; gates G4 and G5 geometry). Each test
//! names a scenario in `openspec/changes/add-scene-core-reference/specs/scene-composition/spec.md`
//! or `scene-timeline/spec.md`. Expected pixels are derived from the stated
//! formulas, independently of the renderer's code path.

mod common;

use std::collections::BTreeMap;

use png::{BlendOp, DisposeOp};
use serde_json::{Value, json};

use common::{
    TestFrame, apng_from_streams, build_apng, indexed_png_with, raw_apng, rgba_png_with,
    rgba_scanlines, zlib_stored,
};
use scene_core::apng::{Apng, ApngPlayer, ApngTimeline, ReconstructionLimits, decode_apng};
use scene_core::colour::{Linear, Premul, linear_to_srgb};
use scene_core::geometry::{OutputGeometry, Rect, ScalingMode, Transform, fit_size, place};
use scene_core::manifest::{Sampling, parse_manifest};
use scene_core::{RenderLimits, RenderTarget, SceneRenderer, SceneTime};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE_HALF: [u8; 4] = [0, 0, 255, 128];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

fn renderer(manifest: Value, files: Vec<(&str, Vec<u8>)>) -> SceneRenderer {
    let manifest = parse_manifest(manifest.to_string().as_bytes()).unwrap();
    let files: BTreeMap<String, Vec<u8>> = files
        .into_iter()
        .map(|(name, bytes)| (name.to_owned(), bytes))
        .collect();
    SceneRenderer::from_files(&manifest, &files, RenderLimits::default()).unwrap()
}

fn scene(width: u32, height: u32, background: &str, sampling: &str, layers: Value) -> Value {
    json!({
        "version": 1,
        "title": "Fixture",
        "canvas": {"width": width, "height": height, "background": background, "sampling": sampling},
        "layers": layers
    })
}

fn pixel(frame: &scene_core::Frame, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * frame.width + x) * 4) as usize;
    frame.rgba[at..at + 4].try_into().unwrap()
}

/// Expected output of premultiplied `top` over an opaque sRGB background.
fn expect_over(background: [u8; 3], top: Premul) -> [u8; 4] {
    let [r, g, b] = Linear::from_srgb(background).under(top).to_srgb();
    [r, g, b, 255]
}

fn limits(max_steps: u32, checkpoint_interval: u32) -> ReconstructionLimits {
    ReconstructionLimits {
        max_steps,
        checkpoint_interval,
        partial_work: true,
    }
}

fn player(bytes: &[u8], limits: ReconstructionLimits) -> ApngPlayer {
    ApngPlayer::new(decode_apng(bytes).unwrap(), limits).unwrap()
}

/// Presents frame `index` of the first playthrough.
fn show(player: &mut ApngPlayer, index: usize) -> bool {
    let t = player.timeline().frame_time(0, index).unwrap();
    player.present(t)
}

fn at(player: &ApngPlayer, x: usize, y: usize) -> Premul {
    player.canvas()[y * player.apng().width as usize + x]
}

// ---------------------------------------------------------------- APNG timing

#[test]
fn fractional_delays_sum_exactly() {
    let timeline = ApngTimeline::new(&[(1, 30); 300], 0);
    assert_eq!(timeline.units_per_second(), 30);
    assert_eq!(timeline.playthrough(), 300); // exactly 10 s
    assert_eq!(timeline.frame_start(299), Some(299)); // 299/30 s
    let start = timeline.frame_time(0, 299).unwrap();
    assert_eq!(start, SceneTime::from_nanos(9_966_666_667));
    assert_eq!(timeline.position(start).frame, 299);
    let before = SceneTime::from_nanos(start.as_nanos() - 1);
    assert_eq!(timeline.position(before).frame, 298);
    assert_eq!(
        timeline.frame_time(1, 0),
        Some(SceneTime::from_millis(10_000))
    );
    let next = timeline.position(SceneTime::from_millis(10_000));
    assert_eq!((next.frame, next.playthrough), (0, 1));
}

#[test]
fn zero_delays_are_normalised() {
    let mut frames = Vec::new();
    for delay in [(0, 0), (0, 7), (5, 0), (1, 3)] {
        let mut frame = TestFrame::solid((0, 0, 2, 2), RED, DisposeOp::None, BlendOp::Source);
        frame.delay = delay;
        frames.push(frame);
    }
    let apng = decode_apng(&build_apng(2, 2, 0, None, &frames)).unwrap();
    let delays: Vec<(u32, u32)> = apng.frames.iter().map(|frame| frame.delay).collect();
    assert_eq!(delays, [(1, 100), (1, 100), (5, 100), (1, 3)]);
    let timeline = ApngTimeline::new(&delays, 0);
    // 10 ms, 10 ms, 50 ms, then 1/3 s.
    assert_eq!(timeline.frame_time(0, 1), Some(SceneTime::from_millis(10)));
    assert_eq!(timeline.frame_time(0, 2), Some(SceneTime::from_millis(20)));
    assert_eq!(timeline.frame_time(0, 3), Some(SceneTime::from_millis(70)));
}

#[test]
fn coprime_denominators_fall_back_to_picoseconds() {
    let delays: Vec<(u32, u32)> = (0..8).map(|index| (1, 65_521 - index * 2)).collect();
    let timeline = ApngTimeline::new(&delays, 0);
    assert_eq!(timeline.units_per_second(), 1_000_000_000_000);
    // Error per frame is at most half a picosecond.
    let exact: f64 = delays
        .iter()
        .map(|&(n, d)| f64::from(n) / f64::from(d))
        .sum();
    let measured = timeline.playthrough() as f64 / 1e12;
    assert!((exact - measured).abs() < 1e-11);
}

#[test]
fn finite_loop_holds_last_frame_before_disposal() {
    let frames = [
        TestFrame::solid((0, 0, 4, 4), RED, DisposeOp::None, BlendOp::Source),
        // The last frame disposes to background; the held frame must still show it.
        TestFrame::solid((0, 0, 2, 2), GREEN, DisposeOp::Background, BlendOp::Source),
    ];
    let mut player = player(&build_apng(4, 4, 2, None, &frames), limits(64, 0));
    let end = player.timeline().end_time().unwrap();
    assert_eq!(end, SceneTime::from_millis(400));
    for t in [end, SceneTime::from_millis(3_600_000)] {
        assert!(player.present(t));
        let position = player.timeline().position(t);
        assert!(position.ended);
        assert_eq!(player.presented_frame(), 1);
        assert_eq!(at(&player, 0, 0), Premul::from_srgba(GREEN));
        assert_eq!(at(&player, 3, 3), Premul::from_srgba(RED));
    }
    // Just before the end the second playthrough is still running.
    let before = SceneTime::from_nanos(end.as_nanos() - 1);
    assert!(!player.timeline().position(before).ended);
}

#[test]
fn infinite_loop_keeps_cycling() {
    let frames = [
        TestFrame::solid((0, 0, 2, 2), RED, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((0, 0, 2, 2), GREEN, DisposeOp::None, BlendOp::Source),
    ];
    let mut player = player(&build_apng(2, 2, 0, None, &frames), limits(64, 0));
    assert_eq!(player.timeline().end_time(), None);
    let t = player.timeline().frame_time(1_000, 1).unwrap();
    assert!(player.present(t));
    assert_eq!(at(&player, 0, 0), Premul::from_srgba(GREEN));
    assert!(player.present(player.timeline().frame_time(1_001, 0).unwrap()));
    assert_eq!(at(&player, 0, 0), Premul::from_srgba(RED));
}

// ---------------------------------------------------------------- APNG composition

#[test]
fn partial_rectangle_with_over() {
    let frames = [
        TestFrame::solid((0, 0, 20, 20), RED, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((5, 5, 10, 10), BLUE_HALF, DisposeOp::None, BlendOp::Over),
    ];
    let mut player = player(&build_apng(20, 20, 0, None, &frames), limits(64, 0));
    assert!(show(&mut player, 1));
    let red = Premul::from_srgba(RED);
    assert_eq!(at(&player, 0, 0), red);
    assert_eq!(at(&player, 4, 10), red);
    assert_eq!(at(&player, 15, 15), red);
    assert_eq!(at(&player, 5, 5), Premul::from_srgba(BLUE_HALF).over(red));
    assert_eq!(at(&player, 14, 14), Premul::from_srgba(BLUE_HALF).over(red));
}

#[test]
fn source_blend_replaces_the_rectangle() {
    let frames = [
        TestFrame::solid((0, 0, 8, 8), RED, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((2, 2, 4, 4), BLUE_HALF, DisposeOp::None, BlendOp::Source),
    ];
    let mut player = player(&build_apng(8, 8, 0, None, &frames), limits(64, 0));
    assert!(show(&mut player, 1));
    assert_eq!(at(&player, 3, 3), Premul::from_srgba(BLUE_HALF));
    assert_eq!(at(&player, 1, 1), Premul::from_srgba(RED));
}

#[test]
fn background_disposal_clears_the_rectangle() {
    let frames = [
        TestFrame::solid((0, 0, 8, 8), RED, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((0, 0, 4, 4), GREEN, DisposeOp::Background, BlendOp::Source),
        TestFrame::solid((6, 6, 1, 1), GREEN, DisposeOp::None, BlendOp::Over),
    ];
    let mut player = player(&build_apng(8, 8, 0, None, &frames), limits(64, 0));
    assert!(show(&mut player, 1));
    assert_eq!(at(&player, 1, 1), Premul::from_srgba(GREEN));
    assert!(show(&mut player, 2));
    assert_eq!(at(&player, 1, 1), Premul::TRANSPARENT);
    assert_eq!(at(&player, 5, 5), Premul::from_srgba(RED));
    assert_eq!(at(&player, 6, 6), Premul::from_srgba(GREEN));
}

#[test]
fn previous_disposal_restores_the_rectangle() {
    let frames = [
        TestFrame::solid((0, 0, 8, 8), RED, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((0, 0, 4, 8), GREEN, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((2, 2, 4, 4), BLUE_HALF, DisposeOp::Previous, BlendOp::Over),
        TestFrame::solid((7, 7, 1, 1), YELLOW, DisposeOp::None, BlendOp::Source),
    ];
    let mut player = player(&build_apng(8, 8, 0, None, &frames), limits(64, 0));
    assert!(show(&mut player, 2));
    assert_eq!(
        at(&player, 2, 2),
        Premul::from_srgba(BLUE_HALF).over(Premul::from_srgba(GREEN))
    );
    assert!(show(&mut player, 3));
    // Frame 3's rectangle is elsewhere; frame 2's rectangle is back to the content before it.
    assert_eq!(at(&player, 2, 2), Premul::from_srgba(GREEN));
    assert_eq!(at(&player, 5, 5), Premul::from_srgba(RED));
    assert_eq!(at(&player, 7, 7), Premul::from_srgba(YELLOW));
}

#[test]
fn previous_on_first_frame_acts_as_background() {
    let frames = [
        TestFrame::solid((0, 0, 4, 4), RED, DisposeOp::Previous, BlendOp::Source),
        TestFrame::solid((0, 0, 1, 1), GREEN, DisposeOp::None, BlendOp::Over),
    ];
    let mut player = player(&build_apng(4, 4, 0, None, &frames), limits(64, 0));
    assert!(show(&mut player, 1));
    assert_eq!(at(&player, 0, 0), Premul::from_srgba(GREEN));
    assert_eq!(at(&player, 3, 3), Premul::TRANSPARENT);
}

#[test]
fn default_image_is_never_a_frame() {
    let frames = [
        TestFrame::solid((0, 0, 4, 4), RED, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((0, 0, 4, 4), GREEN, DisposeOp::None, BlendOp::Source),
    ];
    let bytes = build_apng(4, 4, 0, Some(YELLOW), &frames);
    let apng = decode_apng(&bytes).unwrap();
    assert_eq!(apng.frames.len(), 2);
    let mut player = ApngPlayer::new(apng, limits(64, 0)).unwrap();
    let yellow = Premul::from_srgba(YELLOW);
    for t in (0..1_000).step_by(25) {
        assert!(player.present(SceneTime::from_millis(t)));
        assert!(player.canvas().iter().all(|pixel| *pixel != yellow));
    }
    assert!(player.present(SceneTime::ZERO));
    assert_eq!(at(&player, 0, 0), Premul::from_srgba(RED));
}

#[test]
fn each_playthrough_starts_from_transparent() {
    // With a separate default image the first frame may be partial.
    let frames = [
        TestFrame::solid((0, 0, 2, 4), RED, DisposeOp::None, BlendOp::Source),
        TestFrame::solid((2, 0, 2, 4), GREEN, DisposeOp::None, BlendOp::Source),
    ];
    let mut player = player(&build_apng(4, 4, 0, Some(CLEAR), &frames), limits(64, 0));
    assert!(show(&mut player, 1));
    assert_eq!(at(&player, 3, 0), Premul::from_srgba(GREEN));
    let second_loop = player.timeline().frame_time(1, 0).unwrap();
    assert!(player.present(second_loop));
    assert_eq!(at(&player, 0, 0), Premul::from_srgba(RED));
    assert_eq!(at(&player, 3, 0), Premul::TRANSPARENT);
}

fn mixed_frames() -> Vec<TestFrame> {
    let ops = [
        (DisposeOp::None, BlendOp::Source),
        (DisposeOp::Previous, BlendOp::Over),
        (DisposeOp::Background, BlendOp::Over),
        (DisposeOp::None, BlendOp::Over),
        (DisposeOp::Previous, BlendOp::Source),
        (DisposeOp::None, BlendOp::Over),
        (DisposeOp::Background, BlendOp::Source),
        (DisposeOp::None, BlendOp::Over),
    ];
    ops.iter()
        .enumerate()
        .map(|(index, &(dispose, blend))| {
            let i = u32::try_from(index).unwrap();
            let rect = if index == 0 {
                (0, 0, 12, 12)
            } else {
                (i, (i * 3) % 7, 5, 4)
            };
            let level = u8::try_from(40 + index * 25).unwrap();
            TestFrame::solid(
                rect,
                [level, 255 - level, level / 2, 100 + level / 2],
                dispose,
                blend,
            )
        })
        .collect()
}

#[test]
fn jumping_over_five_frames_equals_sequential_composition() {
    let bytes = build_apng(12, 12, 0, None, &mixed_frames());
    let mut sequential = player(&bytes, limits(64, 0));
    for index in 1..=6 {
        assert!(show(&mut sequential, index));
    }
    let mut jumping = player(&bytes, limits(64, 0));
    assert!(show(&mut jumping, 1));
    assert!(show(&mut jumping, 6));
    assert_eq!(jumping.canvas(), sequential.canvas());
    // From a checkpoint, and backwards into the next playthrough, gives the same.
    let mut checkpointed = player(&bytes, limits(64, 2));
    assert!(show(&mut checkpointed, 7));
    assert!(show(&mut checkpointed, 6));
    assert_eq!(checkpointed.canvas(), sequential.canvas());
}

#[test]
fn reconstruction_over_budget_holds_the_last_valid_frame() {
    let bytes = build_apng(12, 12, 0, None, &mixed_frames());
    let mut reference = player(&bytes, limits(64, 0));
    assert!(show(&mut reference, 7));
    let mut limited = player(&bytes, limits(2, 0));
    assert!(show(&mut limited, 1));
    let held = limited.canvas().to_vec();
    assert!(!show(&mut limited, 7));
    assert!(limited.is_degraded());
    assert_eq!(limited.presented_frame(), 1);
    assert_eq!(limited.canvas(), held.as_slice());
    // Work continues within budget on later calls until the frame is reached.
    let mut calls = 0;
    while !show(&mut limited, 7) {
        calls += 1;
        assert!(calls < 10);
        assert_eq!(limited.canvas(), held.as_slice());
    }
    assert!(!limited.is_degraded());
    assert_eq!(limited.canvas(), reference.canvas());
}

#[test]
fn renderer_reports_degradation() {
    let bytes = build_apng(12, 12, 0, None, &mixed_frames());
    let manifest = parse_manifest(
        scene(
            12,
            12,
            "#000000",
            "nearest",
            json!([
                {"id": "a", "type": "apng", "file": "a.png", "x": 0, "y": 0, "opacity": 1}
            ]),
        )
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let files = BTreeMap::from([("a.png".to_owned(), bytes)]);
    let tight = RenderLimits {
        checkpoint_bytes: 0,
        max_compose_steps: 2,
        ..RenderLimits::default()
    };
    let mut renderer = SceneRenderer::from_files(&manifest, &files, tight).unwrap();
    assert!(!renderer.poster(RenderTarget::Native).degraded);
    let late = renderer.apng_timeline(0).unwrap().frame_time(0, 7).unwrap();
    let frame = renderer.render(late, RenderTarget::Native);
    assert!(frame.degraded);
    assert_eq!(renderer.apng_frame(0), Some(0));
}

#[test]
fn without_partial_work_every_frame_is_reached_in_one_presentation() {
    let bytes = build_apng(12, 12, 0, None, &mixed_frames());
    let mut reference = player(&bytes, limits(64, 0));
    assert!(show(&mut reference, 7));
    let no_work = ReconstructionLimits {
        partial_work: false,
        ..limits(2, 0)
    };
    let mut player = player(&bytes, no_work);
    assert!(show(&mut player, 7));
    assert!(!player.is_degraded());
    assert_eq!(player.canvas(), reference.canvas());
}

#[test]
fn player_rejects_inconsistent_frames() {
    let valid = || decode_apng(&build_apng(12, 12, 0, None, &mixed_frames()[..1])).unwrap();
    assert!(ApngPlayer::new(valid(), limits(64, 0)).is_some());
    let broken: [fn(&mut Apng); 5] = [
        |apng| apng.frames[0].pixels.truncate(4),
        |apng| apng.frames[0].x = 1,
        |apng| apng.frames[0].width = 0,
        |apng| apng.frames[0].delay = (0, 100),
        |apng| apng.frames.clear(),
    ];
    for (index, edit) in broken.iter().enumerate() {
        let mut apng = valid();
        edit(&mut apng);
        assert!(
            ApngPlayer::new(apng, limits(64, 0)).is_none(),
            "case {index}"
        );
    }
}

fn patterned(rect: (u32, u32, u32, u32), seed: u8, blend: BlendOp) -> TestFrame {
    let (_, _, width, height) = rect;
    let mut frame = TestFrame::solid(rect, CLEAR, DisposeOp::None, blend);
    frame.rgba = (0..width * height * 4)
        .map(|value| u8::try_from((value * 37 + u32::from(seed)) % 256).unwrap())
        .collect();
    frame
}

#[test]
fn interlaced_subframes_decode_like_non_interlaced_ones() {
    // A 3 × 5 subframe at (2, 1) exercises the full-image stride that png 0.18
    // uses for interlaced subframes (apng.rs).
    let frames = || {
        vec![
            patterned((0, 0, 7, 9), 1, BlendOp::Source),
            patterned((2, 1, 3, 5), 2, BlendOp::Over),
        ]
    };
    let interlaced = decode_apng(&raw_apng(7, 9, true, frames())).unwrap();
    let progressive = decode_apng(&raw_apng(7, 9, false, frames())).unwrap();
    assert_eq!(interlaced, progressive);
    for (decoded, source) in interlaced.frames.iter().zip(frames()) {
        assert_eq!(decoded.pixels, source.rgba);
    }
}

#[test]
fn a_4k_apng_with_two_frames_fits_the_default_budget() {
    let (width, height) = (3840, 2160);
    let full = TestFrame::solid(
        (0, 0, width, height),
        CLEAR,
        DisposeOp::None,
        BlendOp::Source,
    );
    let lines = rgba_scanlines(
        width,
        height,
        &vec![0; (width * height * 4) as usize],
        false,
    );
    let dot = TestFrame::solid((0, 0, 1, 1), RED, DisposeOp::None, BlendOp::Over);
    let dot_stream = zlib_stored(&rgba_scanlines(1, 1, &RED, false));
    let bytes = apng_from_streams(
        width,
        height,
        false,
        &[
            (
                TestFrame {
                    rgba: Vec::new(),
                    ..full
                },
                zlib_stored(&lines),
            ),
            (dot, dot_stream),
        ],
    );
    let mut renderer = renderer(
        scene(
            width,
            height,
            "#000000",
            "linear",
            json!([
                {"id": "a", "type": "apng", "file": "a.png", "x": 0, "y": 0, "opacity": 1}
            ]),
        ),
        vec![("a.png", bytes)],
    );
    // Frames (33 MB) plus one composed canvas (133 MB); no second canvas is charged.
    assert!(renderer.prepared_bytes() <= 256 * 1024 * 1024);
    let frame = renderer.poster(RenderTarget::Fit {
        width: 640,
        height: 360,
    });
    assert_eq!((frame.width, frame.height), (640, 360));
    let late = renderer.render(SceneTime::from_millis(150), RenderTarget::Native);
    assert_eq!(pixel(&late, 0, 0), RED);
}

// ---------------------------------------------------------------- layer compositing

#[test]
fn opacity_085_white_over_black() {
    let white = rgba_png_with(4, 4, &[255; 64]);
    let mut renderer = renderer(
        scene(
            4,
            4,
            "#000000",
            "nearest",
            json!([
                {"id": "w", "type": "image", "file": "w.png", "x": 0, "y": 0, "opacity": 0.85}
            ]),
        ),
        vec![("w.png", white)],
    );
    let frame = renderer.poster(RenderTarget::Native);
    let expected = linear_to_srgb(0.85);
    assert_eq!(expected, 237);
    assert_eq!(pixel(&frame, 2, 2), [expected, expected, expected, 255]);
}

#[test]
fn layer_partly_off_canvas_is_clipped() {
    // A 100-pixel red layer at x = -50 and a green 10 × 10 layer at 60, 0.
    let red = rgba_png_with(100, 10, &RED.repeat(1_000));
    let green = rgba_png_with(10, 10, &GREEN.repeat(100));
    let mut renderer = renderer(
        scene(
            100,
            10,
            "#0000FF",
            "nearest",
            json!([
                {"id": "r", "type": "image", "file": "r.png", "x": -50, "y": 0, "opacity": 1},
                {"id": "g", "type": "image", "file": "g.png", "x": 60, "y": 0, "opacity": 1}
            ]),
        ),
        vec![("r.png", red), ("g.png", green)],
    );
    let frame = renderer.poster(RenderTarget::Native);
    assert_eq!((frame.width, frame.height), (100, 10));
    assert_eq!(pixel(&frame, 0, 0), RED);
    assert_eq!(pixel(&frame, 49, 9), RED);
    assert_eq!(pixel(&frame, 50, 0), [0, 0, 255, 255]);
    assert_eq!(pixel(&frame, 65, 5), GREEN);
    assert_eq!(pixel(&frame, 99, 0), [0, 0, 255, 255]);
}

#[test]
fn translucent_apng_over_background_and_opacity() {
    let frames = [TestFrame::solid(
        (0, 0, 2, 2),
        BLUE_HALF,
        DisposeOp::None,
        BlendOp::Source,
    )];
    let mut renderer = renderer(
        scene(
            2,
            2,
            "#336699",
            "nearest",
            json!([
                {"id": "a", "type": "apng", "file": "a.png", "x": 0, "y": 0, "opacity": 0.5}
            ]),
        ),
        vec![("a.png", build_apng(2, 2, 0, None, &frames))],
    );
    let frame = renderer.poster(RenderTarget::Native);
    let top = Premul::from_srgba(BLUE_HALF).scale(0.5);
    assert_eq!(pixel(&frame, 1, 1), expect_over([0x33, 0x66, 0x99], top));
    assert!(frame.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
}

#[test]
fn linear_sampling_interpolates_colours_not_indices() {
    // Index 1 is red. Interpolating indices 0 and 2 would pass through red;
    // interpolating colours gives neutral greys only.
    let indexed = indexed_png_with(2, 1, &[0, 2], &[[0, 0, 0], [255, 0, 0], [255, 255, 255]]);
    let mut renderer = renderer(
        scene(
            2,
            1,
            "#000000",
            "linear",
            json!([
                {"id": "i", "type": "indexed", "file": "i.png", "x": 0, "y": 0, "opacity": 1,
                 "cycles": [{"first": 1, "last": 2, "step_ms": 1000, "direction": "forward", "interpolation": "step"}]}
            ]),
        ),
        vec![("i.png", indexed)],
    );
    let output = OutputGeometry {
        width: 8,
        height: 4,
    };
    let frame = renderer.poster(RenderTarget::Output {
        output,
        mode: ScalingMode::Fit,
    });
    let mut levels = Vec::new();
    for x in 0..8 {
        let [r, g, b, a] = pixel(&frame, x, 0);
        assert_eq!((r, a), (g, 255));
        assert_eq!(g, b);
        levels.push(r);
    }
    assert_eq!(levels.first(), Some(&0));
    assert_eq!(levels.last(), Some(&255));
    assert!(levels.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(levels.iter().any(|&level| level > 0 && level < 255));
}

#[test]
fn indexed_nearest_lookup_follows_the_cycle() {
    let indexed = indexed_png_with(3, 1, &[0, 1, 2], &[[255, 0, 0], [0, 255, 0], [0, 0, 255]]);
    let mut renderer = renderer(
        scene(
            3,
            1,
            "#000000",
            "nearest",
            json!([
                {"id": "i", "type": "indexed", "file": "i.png", "x": 0, "y": 0, "opacity": 1,
                 "cycles": [{"first": 0, "last": 2, "step_ms": 100, "direction": "forward", "interpolation": "step"}]}
            ]),
        ),
        vec![("i.png", indexed)],
    );
    let frame = renderer.render(SceneTime::from_millis(100), RenderTarget::Native);
    assert_eq!(
        [
            pixel(&frame, 0, 0),
            pixel(&frame, 1, 0),
            pixel(&frame, 2, 0)
        ],
        [[0, 0, 255, 255], RED, GREEN]
    );
}

// ---------------------------------------------------------------- hybrid, poster

fn hybrid() -> SceneRenderer {
    let indices: Vec<u8> = (0..64).map(|index| (index % 8) as u8).collect();
    let palette: Vec<[u8; 3]> = (0..8u8)
        .map(|level| [level * 30, 40, 200 - level * 20])
        .collect();
    let mut frames = Vec::new();
    for index in 0..3u8 {
        let mut frame = TestFrame::solid(
            (u32::from(index), 0, 2, 2),
            [250, 200, 0, 200],
            DisposeOp::Background,
            BlendOp::Source,
        );
        frame.delay = (1, 1);
        frames.push(frame);
    }
    // The first frame must cover the canvas when the default image is frame 0.
    frames[0] = TestFrame {
        delay: (1, 1),
        ..TestFrame::solid(
            (0, 0, 8, 8),
            [250, 200, 0, 200],
            DisposeOp::Background,
            BlendOp::Source,
        )
    };
    renderer(
        scene(
            8,
            8,
            "#101020",
            "nearest",
            json!([
                {"id": "water", "type": "indexed", "file": "w.png", "x": 0, "y": 0, "opacity": 1,
                 "cycles": [{"first": 0, "last": 7, "step_ms": 125, "direction": "forward", "interpolation": "smooth"}]},
                {"id": "boat", "type": "apng", "file": "b.png", "x": 0, "y": 2, "opacity": 0.85}
            ]),
        ),
        vec![
            ("w.png", indexed_png_with(8, 8, &indices, &palette)),
            ("b.png", build_apng(8, 8, 1, None, &frames)),
        ],
    )
}

#[test]
fn hybrid_apng_frames_change_only_at_their_own_boundaries() {
    let mut renderer = hybrid();
    let mut previous_frame = None;
    let mut previous_pixels = None;
    for t in (0..=3_000).step_by(125) {
        let frame = renderer.render(SceneTime::from_millis(t), RenderTarget::Native);
        let index = renderer.apng_frame(1).unwrap();
        if previous_frame.is_some() && t % 1_000 != 0 {
            assert_eq!(Some(index), previous_frame, "t = {t}");
        }
        // The palette changes every 125 ms, so the rendered pixels do too.
        assert_ne!(Some(frame.rgba.clone()), previous_pixels, "t = {t}");
        previous_frame = Some(index);
        previous_pixels = Some(frame.rgba);
    }
}

#[test]
fn palette_keeps_cycling_after_a_finite_apng_ends() {
    let mut renderer = hybrid();
    let end = renderer.apng_timeline(1).unwrap().end_time().unwrap();
    assert_eq!(end, SceneTime::from_millis(3_000));
    let a = renderer.render(SceneTime::from_millis(5_000), RenderTarget::Native);
    let b = renderer.render(SceneTime::from_millis(5_060), RenderTarget::Native);
    assert_eq!(renderer.apng_frame(1), Some(2));
    assert_ne!(a.rgba, b.rgba);
}

#[test]
fn poster_equals_render_at_zero() {
    let mut renderer = hybrid();
    let poster = renderer.poster(RenderTarget::Native);
    renderer.render(SceneTime::from_millis(2_345), RenderTarget::Native);
    assert_eq!(
        renderer.render(SceneTime::ZERO, RenderTarget::Native),
        poster
    );
    assert_eq!(renderer.poster(RenderTarget::Native), poster);
    // A fresh renderer gives the same poster.
    assert_eq!(hybrid().poster(RenderTarget::Native), poster);
}

// ---------------------------------------------------------------- geometry

fn ultrawide() -> OutputGeometry {
    OutputGeometry {
        width: 3440,
        height: 1440,
    }
}

fn rect(x: i64, y: i64, width: u64, height: u64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn scaling_table() {
    let cases = [
        // (scene, output, mode, scale, dest)
        (
            (640, 360),
            ultrawide(),
            ScalingMode::Fill,
            (3440, 640),
            rect(0, -248, 3440, 1935),
        ),
        (
            (640, 360),
            ultrawide(),
            ScalingMode::Fit,
            (1440, 360),
            rect(440, 0, 2560, 1440),
        ),
        (
            (640, 360),
            ultrawide(),
            ScalingMode::IntegerFit,
            (4, 1),
            rect(440, 0, 2560, 1440),
        ),
        (
            (640, 360),
            ultrawide(),
            ScalingMode::Centre,
            (1, 1),
            rect(1400, 540, 640, 360),
        ),
        (
            (4000, 2000),
            ultrawide(),
            ScalingMode::IntegerFit,
            (1, 1),
            rect(-280, -280, 4000, 2000),
        ),
        (
            (4000, 2000),
            ultrawide(),
            ScalingMode::Centre,
            (1, 1),
            rect(-280, -280, 4000, 2000),
        ),
        // 3 × 6 / 4 = 4.5 rounds up to 5; the odd margin row goes to the bottom.
        (
            (4, 3),
            OutputGeometry {
                width: 6,
                height: 10,
            },
            ScalingMode::Fit,
            (6, 4),
            rect(0, 2, 6, 5),
        ),
    ];
    for (index, ((sw, sh), output, mode, scale, dest)) in cases.into_iter().enumerate() {
        let placement = place(sw, sh, output, mode, Sampling::Linear);
        assert_eq!(placement.scale, scale, "case {index}");
        assert_eq!(placement.dest, dest, "case {index}");
        let expected_sampling = if mode == ScalingMode::IntegerFit {
            Sampling::Nearest
        } else {
            Sampling::Linear
        };
        assert_eq!(placement.sampling, expected_sampling, "case {index}");
    }
}

#[test]
fn odd_margin_puts_the_extra_column_right() {
    let placement = place(
        10,
        10,
        OutputGeometry {
            width: 13,
            height: 10,
        },
        ScalingMode::Fit,
        Sampling::Nearest,
    );
    assert_eq!(placement.dest, rect(1, 0, 10, 10));
    assert_eq!(placement.margins(), [rect(0, 0, 1, 10), rect(11, 0, 2, 10)]);
}

#[test]
fn renderer_fills_margins_with_background() {
    let red = rgba_png_with(10, 10, &RED.repeat(100));
    let mut renderer = renderer(
        scene(
            10,
            10,
            "#123456",
            "nearest",
            json!([
                {"id": "r", "type": "image", "file": "r.png", "x": 0, "y": 0, "opacity": 1}
            ]),
        ),
        vec![("r.png", red)],
    );
    let output = OutputGeometry {
        width: 13,
        height: 10,
    };
    let frame = renderer.poster(RenderTarget::Output {
        output,
        mode: ScalingMode::Fit,
    });
    let background = [0x12, 0x34, 0x56, 255];
    assert_eq!(pixel(&frame, 0, 5), background);
    assert_eq!(pixel(&frame, 1, 5), RED);
    assert_eq!(pixel(&frame, 10, 5), RED);
    assert_eq!(pixel(&frame, 11, 5), background);
    assert_eq!(pixel(&frame, 12, 5), background);
}

#[test]
fn fractional_scale_and_rotation_are_applied_once() {
    let from_mode = OutputGeometry::from_mode(2560, 1600, Transform::Rotate90);
    let from_logical = OutputGeometry::from_logical(1280, 2048, 150);
    assert_eq!(
        from_mode,
        OutputGeometry {
            width: 1600,
            height: 2560
        }
    );
    assert_eq!(from_logical, from_mode);
    let placement = place(640, 360, from_mode, ScalingMode::Fit, Sampling::Linear);
    assert_eq!(placement.dest, rect(0, 830, 1600, 900));
    // 1.25 × 1366 = 1707.5 rounds up once to 1708.
    assert_eq!(OutputGeometry::from_logical(1366, 768, 150).width, 1708);
}

#[test]
fn integer_fit_uses_nearest_even_for_linear_scenes() {
    let indexed = indexed_png_with(2, 1, &[0, 1], &[[0, 0, 0], [255, 255, 255]]);
    let mut renderer = renderer(
        scene(
            2,
            1,
            "#000000",
            "linear",
            json!([
                {"id": "i", "type": "image", "file": "i.png", "x": 0, "y": 0, "opacity": 1}
            ]),
        ),
        vec![("i.png", indexed)],
    );
    let output = OutputGeometry {
        width: 8,
        height: 2,
    };
    let frame = renderer.poster(RenderTarget::Output {
        output,
        mode: ScalingMode::IntegerFit,
    });
    let row: Vec<u8> = (0..8).map(|x| pixel(&frame, x, 0)[0]).collect();
    // Scale 2 (limited by height), 4 × 2 at x = 2: hard edges, no intermediate values.
    assert_eq!(row, [0, 0, 0, 0, 255, 255, 0, 0]);
}

#[test]
fn preview_fits_the_box_without_distortion() {
    assert_eq!(fit_size(3440, 1440, 640, 360), (640, 268));
    assert_eq!(fit_size(1440, 3440, 640, 360), (151, 360));
    assert_eq!(fit_size(8192, 1, 640, 360), (640, 1));
    assert_eq!(fit_size(320, 180, 640, 360), (640, 360));
    let wide = rgba_png_with(1720, 720, &[90; 1720 * 720 * 4]);
    let mut renderer = renderer(
        scene(
            1720,
            720,
            "#000000",
            "linear",
            json!([
                {"id": "w", "type": "image", "file": "w.png", "x": 0, "y": 0, "opacity": 1}
            ]),
        ),
        vec![("w.png", wide)],
    );
    let frame = renderer.poster(RenderTarget::Fit {
        width: 640,
        height: 360,
    });
    assert_eq!((frame.width, frame.height), (640, 268));
    assert_eq!(frame.rgba.len(), 640 * 268 * 4);
}
