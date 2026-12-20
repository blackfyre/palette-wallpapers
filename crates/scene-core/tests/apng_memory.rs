//! Prepared-memory budget for APNG layers (handover §3.1: bounds are enforced
//! before allocation). This file holds one test so that the process peak RSS
//! it measures is not shared with other tests.

mod common;

use std::collections::BTreeMap;

use common::{TestFrame, apng_from_streams, transparent_stream};
use scene_core::manifest::parse_manifest;
use scene_core::{Code, RenderLimits, SceneRenderer};

/// Peak resident set size of this process in KiB, from /proc/self/status.
fn peak_rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn apng_over_budget_is_rejected_before_its_frames_are_decoded() {
    // 100 full-canvas 1024 × 1024 frames: 400 MiB decoded from a small file.
    let (width, height) = (1024, 1024);
    let stream = transparent_stream(width, height);
    let frames: Vec<(TestFrame, Vec<u8>)> = (0..100)
        .map(|_| {
            let frame = TestFrame {
                x: 0,
                y: 0,
                width,
                height,
                delay: (1, 10),
                dispose: png::DisposeOp::None,
                blend: png::BlendOp::Source,
                rgba: Vec::new(),
            };
            (frame, stream.clone())
        })
        .collect();
    let bytes = apng_from_streams(width, height, false, &frames);
    assert!(bytes.len() < 2 * 1024 * 1024);
    let manifest = parse_manifest(
        br##"{"version": 1, "title": "Big", "canvas": {"width": 1024, "height": 1024,
            "background": "#000000", "sampling": "linear"},
            "layers": [{"id": "a", "type": "apng", "file": "a.png", "x": 0, "y": 0, "opacity": 1}]}"##,
    )
    .unwrap();
    let files = BTreeMap::from([("a.png".to_owned(), bytes)]);
    let limits = RenderLimits {
        memory_bytes: 64 * 1024 * 1024,
        ..RenderLimits::default()
    };

    let before = peak_rss_kib();
    let error = SceneRenderer::from_files(&manifest, &files, limits).unwrap_err();
    let growth_mib = peak_rss_kib().saturating_sub(before) / 1024;

    assert_eq!(error[0].code, Code::ResourceLimit);
    assert_eq!(error[0].message_key, "render.memory");
    assert!(
        growth_mib < 64,
        "peak RSS grew by {growth_mib} MiB before the budget was enforced"
    );
}
