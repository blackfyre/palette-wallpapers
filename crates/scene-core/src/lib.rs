//! Scene core: the scene manifest model and its validation (handover §3).
//!
//! This crate must stay free of Wayland, GUI and D-Bus dependencies
//! (handover §4.1). Manifests, image bytes and paths are hostile input
//! (handover §5): every check is bounded, and diagnostics never echo input text.

pub mod asset;
pub mod diag;
pub mod fsx;
pub mod jpeg_scan;
pub mod json;
pub mod manifest;
pub mod png_scan;
pub mod standalone;
pub mod validate;

pub use diag::{Code, Diagnostic, FieldPath};
pub use fsx::SceneDir;
pub use manifest::Manifest;
pub use standalone::{StandaloneScene, standalone_manifest};
pub use validate::{ValidatedScene, validate_manifest_bytes, validate_scene};
