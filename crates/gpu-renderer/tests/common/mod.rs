//! Shared helpers for the gpu-renderer tests.
//!
//! GPU tests need a hardware adapter. Without one (CI has none) they print a
//! note and pass. Set `PALETTE_REQUIRE_GPU=1` to make a missing adapter a
//! failure, so that a local run on the target hardware cannot skip silently.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpu_renderer::{GpuBackend, GpuContext, Ledger, Owner, ProbeOptions};
use scene_core::{Frame, RenderLimits, SceneDir, SceneRenderer, standalone_manifest};

pub const PACKAGES: [&str; 3] = ["lagoon-light", "drifting-lantern", "harbour-dusk"];

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The GPU context, or `None` (with a note) when no hardware adapter exists.
pub fn gpu() -> Option<Arc<GpuContext>> {
    let backend = GpuBackend::probe(ProbeOptions::default());
    match backend.context() {
        Some(context) => Some(Arc::clone(context)),
        None => {
            let failure = backend.capabilities().failure;
            assert!(
                std::env::var_os("PALETTE_REQUIRE_GPU").is_none(),
                "PALETTE_REQUIRE_GPU is set but the GPU is unavailable: {failure:?}"
            );
            eprintln!("skipping GPU test: {failure:?}");
            None
        }
    }
}

pub fn starter(name: &str) -> SceneRenderer {
    let folder = repository().join("scenes/starter").join(name);
    SceneRenderer::load(&SceneDir::open(&folder).unwrap()).unwrap()
}

/// A one-layer still scene made from a starter image, as a standalone import makes it.
pub fn still_scene() -> SceneRenderer {
    let bytes = fs::read(repository().join("scenes/starter/harbour-dusk/sky.png")).unwrap();
    let scene = standalone_manifest("sky.png".as_ref(), &bytes).unwrap();
    let files = BTreeMap::from([(scene.asset_file.to_owned(), bytes)]);
    SceneRenderer::from_files(&scene.manifest, &files, RenderLimits::default()).unwrap()
}

pub fn decode_golden(path: &Path) -> Frame {
    let bytes = fs::read(path).unwrap_or_else(|_| panic!("missing golden {}", path.display()));
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    buffer.truncate(info.buffer_size());
    Frame {
        width: info.width,
        height: info.height,
        rgba: buffer,
        degraded: false,
    }
}

/// The largest per-channel difference, or `None` when the sizes differ.
pub fn max_difference(a: &Frame, b: &Frame) -> Option<u8> {
    if (a.width, a.height) != (b.width, b.height) || a.rgba.len() != b.rgba.len() {
        return None;
    }
    Some(
        a.rgba
            .iter()
            .zip(&b.rgba)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0),
    )
}

/// A ledger with the default budgets.
pub fn ledger() -> Ledger {
    Ledger::new(gpu_renderer::DEFAULT_BUDGETS)
}

pub fn owner() -> Owner {
    Owner("test".to_owned())
}
