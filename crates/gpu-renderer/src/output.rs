//! One output's renderer: replace-after-preparation, budget refusals,
//! device-loss handling and the presentation state (handover §3.1, §4.3; G6, G7).
//!
//! - [`OutputRenderer::assign`] prepares the new scene while the old one keeps
//!   rendering. Only a successful preparation replaces it; a decode error or a
//!   `ResourceLimit` leaves the prior assignment and requested profile as they
//!   were. Both scenes are charged to the ledger while both exist, so another
//!   active scene's resources are never taken.
//! - A lost device releases the GPU resources at once and keeps the CPU-side
//!   scene as the poster fallback. [`RecoveryPolicy`] decides whether one
//!   recovery attempt may run; the caller runs it with a new probe.
//! - A render-target refusal after an output reconfiguration releases the
//!   output buffer and degrades the output; the requested profile is kept.

use std::sync::Arc;
use std::time::Instant;

use scene_core::{Diagnostic, Frame, RenderTarget, SceneRenderer, SceneTime};

use crate::context::GpuContext;
use crate::diagnostics::RenderLatency;
use crate::ledger::{Ledger, LimitExceeded, Owner, Pool, Reservation, Retention};
use crate::presentation::{Presentation, PresentedKind};
use crate::recovery::{RecoveryDecision, RecoveryPolicy, RecoveryTrigger};
use crate::scene::{GpuError, GpuScene, PrepareFailure, RenderedFrame};

/// Why an assignment was refused. The prior assignment is unchanged.
#[derive(Debug)]
pub enum AssignError {
    /// The scene could not be loaded or decoded.
    Scene(Vec<Diagnostic>),
    /// The GPU refused it: `ResourceLimit`, out of memory or a device error.
    Gpu(GpuError),
}

/// Why an output shows its fallback instead of a rendered frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fallback {
    /// Nothing is assigned.
    NoScene,
    /// The device was lost. `decision` says whether one recovery attempt may run.
    DeviceLost {
        /// The recovery decision at the time of the loss.
        decision: RecoveryDecision,
    },
    /// The output's render targets do not fit their budget or the adapter.
    ResourceLimit(GpuError),
}

/// The result of one render request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameOutcome {
    /// A frame is in the output texture.
    Rendered(RenderedFrame),
    /// The poster or native fallback should show.
    Fallback(Fallback),
}

struct Degraded {
    renderer: SceneRenderer,
    _charge: Option<Reservation>,
}

/// The renderer of one output. `P` is the requested profile type.
pub struct OutputRenderer<P> {
    name: String,
    ledger: Ledger,
    generation: u64,
    scene: Option<GpuScene>,
    degraded: Option<Degraded>,
    presentation: Presentation<P>,
    recovery: RecoveryPolicy,
    latency: RenderLatency,
}

impl<P> OutputRenderer<P> {
    /// A native output named `name` (for example `DP-1`) charging `ledger`.
    pub fn new(name: impl Into<String>, ledger: Ledger) -> OutputRenderer<P> {
        OutputRenderer {
            name: name.into(),
            ledger,
            generation: 0,
            scene: None,
            degraded: None,
            presentation: Presentation::new(),
            recovery: RecoveryPolicy::new(),
            latency: RenderLatency::default(),
        }
    }

    /// The output name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The ledger this output charges.
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// The CPU render latency of this output's rendered frames.
    pub fn render_latency(&self) -> RenderLatency {
        self.latency
    }

    /// The presentation model.
    pub fn presentation(&self) -> &Presentation<P> {
        &self.presentation
    }

    /// The recovery policy.
    pub fn recovery(&self) -> &RecoveryPolicy {
        &self.recovery
    }

    /// The prepared GPU scene, when the output has one.
    pub fn scene(&self) -> Option<&GpuScene> {
        self.scene.as_ref()
    }

    fn owner(&mut self) -> Owner {
        self.generation += 1;
        Owner(format!("{}#{}", self.name, self.generation))
    }

    /// Prepares `scene` and, only when that succeeds, replaces the current
    /// assignment and commits `profile` as the requested profile.
    pub fn assign(
        &mut self,
        context: &Arc<GpuContext>,
        profile: P,
        scene: Result<SceneRenderer, Vec<Diagnostic>>,
    ) -> Result<(), AssignError> {
        let renderer = scene.map_err(AssignError::Scene)?;
        let owner = self.owner();
        match GpuScene::prepare(Arc::clone(context), renderer, &self.ledger, owner) {
            Ok(prepared) => {
                // The old scene and any fallback are released only now. A
                // degraded output is healthy again.
                self.scene = Some(prepared);
                self.degraded = None;
                self.recovery.recovered();
                self.presentation.committed(profile);
                Ok(())
            }
            Err(PrepareFailure { error, .. }) => Err(AssignError::Gpu(error)),
        }
    }

    /// Renders the assigned scene at `t` for `target`. `kind` says what the
    /// frame is (playing, paused or static) for the presentation state.
    pub fn render(
        &mut self,
        t: SceneTime,
        target: RenderTarget,
        kind: PresentedKind,
    ) -> FrameOutcome {
        let Some(scene) = self.scene.as_mut() else {
            return FrameOutcome::Fallback(match self.degraded {
                Some(_) => Fallback::DeviceLost {
                    decision: self.recovery.decision(),
                },
                None => Fallback::NoScene,
            });
        };
        let started = Instant::now();
        match scene.render(t, target) {
            Ok(frame) => {
                self.latency.record(started.elapsed());
                self.presentation.presented(kind);
                FrameOutcome::Rendered(frame)
            }
            Err(GpuError::Device) => {
                let decision = self.device_lost();
                FrameOutcome::Fallback(Fallback::DeviceLost { decision })
            }
            Err(error) => {
                // A refused or failed output buffer: release it and degrade
                // this output only.
                scene.release_output();
                self.presentation.failed();
                FrameOutcome::Fallback(Fallback::ResourceLimit(error))
            }
        }
    }

    /// The output adapter could not present a rendered frame after the
    /// assignment was committed.
    pub fn presentation_failed(&mut self) {
        self.presentation.failed();
    }

    /// Releases the lost device's resources, keeps the CPU-side scene for the
    /// poster, and returns the recovery decision.
    fn device_lost(&mut self) -> RecoveryDecision {
        if let Some(scene) = self.scene.take() {
            let renderer = scene.into_renderer();
            // The GPU charge is released; the CPU scene stays charged.
            let owner = self.owner();
            let charge = self
                .ledger
                .reserve(
                    &owner,
                    Pool::Assets,
                    renderer.prepared_bytes(),
                    Retention::Retained,
                )
                .ok();
            self.degraded = Some(Degraded {
                renderer,
                _charge: charge,
            });
        }
        self.presentation.failed();
        self.recovery.lost()
    }

    /// The t=0 poster from the CPU-side scene while the output is degraded by
    /// a device loss.
    pub fn poster(&mut self, target: RenderTarget) -> Option<Frame> {
        self.degraded
            .as_mut()
            .map(|degraded| degraded.renderer.poster(target))
    }

    /// Runs one recovery attempt on `context`, a freshly probed device. Call
    /// only after a decision of [`RecoveryDecision::Attempt`].
    pub fn recover(&mut self, context: &Arc<GpuContext>) -> Result<(), GpuError> {
        let Some(degraded) = self.degraded.take() else {
            return Ok(());
        };
        let Degraded { renderer, _charge } = degraded;
        // Release the CPU-only charge; preparation charges the whole scene.
        drop(_charge);
        let owner = self.owner();
        match GpuScene::prepare(Arc::clone(context), renderer, &self.ledger, owner) {
            Ok(scene) => {
                self.scene = Some(scene);
                self.recovery.recovered();
                Ok(())
            }
            Err(PrepareFailure { error, renderer }) => {
                let owner = self.owner();
                let charge = self
                    .ledger
                    .reserve(
                        &owner,
                        Pool::Assets,
                        renderer.prepared_bytes(),
                        Retention::Retained,
                    )
                    .ok();
                self.degraded = Some(Degraded {
                    renderer,
                    _charge: charge,
                });
                self.recovery.attempt_failed();
                Err(error)
            }
        }
    }

    /// A device change, output change or explicit Retry. Returns whether one
    /// recovery attempt may run now.
    pub fn trigger(&mut self, trigger: RecoveryTrigger) -> RecoveryDecision {
        self.recovery.trigger(trigger)
    }

    /// Suspends presentation (sleep, lock or a hidden surface).
    pub fn suspend(&mut self) {
        self.presentation.suspend();
    }

    /// Ends a suspension.
    pub fn resume(&mut self) {
        self.presentation.resume();
    }
}

impl From<LimitExceeded> for AssignError {
    fn from(limit: LimitExceeded) -> Self {
        AssignError::Gpu(GpuError::ResourceLimit(limit))
    }
}
