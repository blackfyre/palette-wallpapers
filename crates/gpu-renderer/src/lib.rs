//! GPU renderer for scenes (handover §4.3; gates G4, G6).
//!
//! - [`GpuBackend::probe`] selects a hardware adapter once and publishes
//!   [`Capabilities`]; without one, `gpu_animation` is false and outputs stay
//!   native static.
//! - [`GpuScene`] holds a prepared scene on the device and renders it
//!   offscreen into an ordinary sRGB colour buffer that matches the
//!   `scene-core` CPU reference renderer.
//! - [`Ledger`] enforces the prepared-asset and render-target budgets before
//!   GPU resources are allocated.
//! - [`OutputRenderer`] replaces an output's scene only after the new one is
//!   prepared, handles device loss with one bounded recovery
//!   ([`RecoveryPolicy`]) and reports the [`PresentationState`].
//! - [`FrameScheduler`] decides when one output presents: at due content
//!   changes, within the frame cap and output readiness, and never while the
//!   output is idle, hidden or locked.
//! - [`OutputDiagnostics`] collects one output's counters: uploads, scheduled
//!   and due frames, missed deadlines, render latency and the memory ledger.
//!
//! Nothing in this crate draws on a desktop. The output adapter that presents
//! frames waits for G1 (`docs/g1/decision.md`).

mod block;
mod context;
pub mod diagnostics;
pub mod ledger;
pub mod output;
pub mod presentation;
mod probe;
pub mod recovery;
mod scene;
pub mod schedule;
mod shader;
pub mod uploads;

pub use context::{GpuContext, OUTPUT_FORMAT};
pub use diagnostics::{OutputDiagnostics, RenderLatency};
pub use ledger::{Budgets, DEFAULT_BUDGETS, Ledger, LimitExceeded, Owner};
pub use output::{AssignError, Fallback, FrameOutcome, OutputRenderer};
pub use presentation::{Presentation, PresentationState, PresentedKind};
pub use probe::{AdapterSummary, Capabilities, GpuBackend, InitError, ProbeOptions};
pub use recovery::{RecoveryDecision, RecoveryPolicy, RecoveryTrigger};
pub use scene::{
    GpuError, GpuScene, PrepareFailure, RenderedFrame, asset_bytes, intermediate_bytes,
    output_bytes,
};
pub use schedule::{
    Action, ContentTimeline, Decision, FrameCap, FrameScheduler, FrameToken, HIDDEN_AFTER, Hold,
    MAX_PENDING_FRAMES, SchedulerCounters,
};
pub use uploads::{UploadCounters, UploadPlan};
