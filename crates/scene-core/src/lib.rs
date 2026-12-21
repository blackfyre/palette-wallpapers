//! Scene core: the scene manifest model and its validation (handover §3),
//! effective scene time, palette and APNG evaluation, composition rules and the
//! deterministic CPU reference renderer. See [`render`] for the stable
//! rendering API used for posters and previews.
//!
//! This crate must stay free of Wayland, GUI and D-Bus dependencies
//! (handover §4.1). Manifests, image bytes and paths are hostile input
//! (handover §5): every check is bounded, and diagnostics never echo input text.

pub mod apng;
pub mod asset;
pub mod colour;
pub mod diag;
pub mod fsx;
pub mod geometry;
pub mod jpeg_scan;
pub mod json;
pub mod manifest;
pub mod palette;
pub mod png_scan;
pub mod render;
mod srgb_tables;
pub mod standalone;
pub mod time;
pub mod validate;

pub use diag::{Code, Diagnostic, FieldPath};
pub use fsx::SceneDir;
pub use geometry::{OutputGeometry, Placement, ScalingMode, Transform};
pub use manifest::Manifest;
pub use render::{
    Frame, LayerSource, LayerView, PREVIEW_BOX, RenderLimits, RenderTarget, SceneRenderer,
};
pub use standalone::{StandaloneScene, standalone_manifest};
pub use time::{PlaybackMode, SceneClock, SceneTime, Speed};
pub use validate::{ValidatedScene, validate_manifest_bytes, validate_scene};
