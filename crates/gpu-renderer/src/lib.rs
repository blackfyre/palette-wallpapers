//! GPU renderer for scenes (handover §4.3; gates G4, G6).
//!
//! - [`GpuBackend::probe`] selects a hardware adapter once and publishes
//!   [`Capabilities`]; without one, `gpu_animation` is false and outputs stay
//!   native static.
//! - [`GpuScene`] holds a prepared scene on the device and renders it
//!   offscreen into an ordinary sRGB colour buffer that matches the
//!   `scene-core` CPU reference renderer.
//!
//! Nothing in this crate draws on a desktop. The output adapter that presents
//! frames waits for G1 (`docs/g1/decision.md`).

mod block;
mod context;
mod probe;
mod scene;
mod shader;
pub mod uploads;

pub use context::{GpuContext, OUTPUT_FORMAT};
pub use probe::{AdapterSummary, Capabilities, GpuBackend, InitError, ProbeOptions};
pub use scene::{GpuError, GpuScene, RenderedFrame};
pub use uploads::{UploadCounters, UploadPlan};
