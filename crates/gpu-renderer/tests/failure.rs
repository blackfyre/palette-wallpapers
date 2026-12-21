//! Budgets and failure handling (tasks 3.1 to 3.3; G6, G7).

mod common;

use std::collections::BTreeMap;

use gpu_renderer::{
    AssignError, Budgets, DEFAULT_BUDGETS, Fallback, FrameOutcome, GpuBackend, GpuError, Ledger,
    LimitExceeded, OutputRenderer, PresentationState, PresentedKind, ProbeOptions,
    RecoveryDecision, RecoveryTrigger, asset_bytes, intermediate_bytes, output_bytes,
};
use scene_core::{
    OutputGeometry, RenderLimits, RenderTarget, ScalingMode, SceneRenderer, SceneTime,
};

use common::{gpu, starter};

const PLAYING: PresentedKind = PresentedKind::Playing;

fn output(width: u32, height: u32) -> RenderTarget {
    RenderTarget::Output {
        output: OutputGeometry { width, height },
        mode: ScalingMode::Fit,
    }
}

fn rendered(outcome: FrameOutcome) -> bool {
    matches!(outcome, FrameOutcome::Rendered(_))
}

#[test]
fn asset_estimates_count_cpu_and_gpu_bytes_by_format() {
    let lagoon = starter("lagoon-light");
    // One 320 × 180 index texture and one 256-entry f32 palette on the GPU.
    assert_eq!(
        asset_bytes(&lagoon),
        lagoon.prepared_bytes() + 320 * 180 + 256 * 16
    );
    assert_eq!(intermediate_bytes(320, 180), 320 * 180 * 16);
    assert_eq!(output_bytes(3440, 1440, 3), 3440 * 1440 * 4 * 3);
}

#[test]
fn an_oversized_scene_is_refused_before_the_assignment_changes() {
    let Some(context) = gpu() else { return };
    let harbour = asset_bytes(&starter("harbour-dusk"));
    let lagoon = asset_bytes(&starter("lagoon-light"));
    assert!(lagoon < harbour);
    // A per-scene budget that fits the lagoon but not the harbour.
    let ledger = Ledger::new(Budgets {
        per_scene_assets: harbour - 1,
        ..DEFAULT_BUDGETS
    });
    let mut out = OutputRenderer::new("DP-1", ledger.clone());
    out.assign(&context, "lagoon", Ok(starter("lagoon-light")))
        .unwrap();
    let held = ledger.snapshot();
    let refused = out.assign(&context, "harbour", Ok(starter("harbour-dusk")));
    assert!(matches!(
        refused,
        Err(AssignError::Gpu(GpuError::ResourceLimit(
            LimitExceeded::PerScene { .. }
        )))
    ));
    // Nothing changed: same charges, same request, the lagoon still renders.
    assert_eq!(ledger.snapshot().asset_bytes, held.asset_bytes);
    assert_eq!(out.presentation().requested(), Some(&"lagoon"));
    assert!(rendered(out.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    assert_eq!(out.presentation().state(), PresentationState::Rendering);
}

#[test]
fn another_active_scene_is_never_evicted() {
    let Some(context) = gpu() else { return };
    let harbour = asset_bytes(&starter("harbour-dusk"));
    // The aggregate budget holds one harbour scene, not two.
    let ledger = Ledger::new(Budgets {
        aggregate_assets: harbour + harbour / 2,
        ..DEFAULT_BUDGETS
    });
    let mut first = OutputRenderer::new("DP-1", ledger.clone());
    let mut second = OutputRenderer::new("DP-2", ledger.clone());
    first
        .assign(&context, "harbour", Ok(starter("harbour-dusk")))
        .unwrap();
    let refused = second.assign(&context, "harbour", Ok(starter("harbour-dusk")));
    assert!(matches!(
        refused,
        Err(AssignError::Gpu(GpuError::ResourceLimit(
            LimitExceeded::Aggregate { .. }
        )))
    ));
    assert_eq!(ledger.snapshot().evictions, 0);
    assert!(rendered(first.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    assert_eq!(second.presentation().state(), PresentationState::Native);
}

#[test]
fn a_failed_preparation_keeps_the_previous_scene_rendering() {
    let Some(context) = gpu() else { return };
    let mut out = OutputRenderer::new("DP-1", Ledger::new(DEFAULT_BUDGETS));
    out.assign(&context, "lagoon", Ok(starter("lagoon-light")))
        .unwrap();
    assert!(rendered(out.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    // A decode error: the asset bytes are not a PNG.
    let manifest = starter_manifest("lagoon-light");
    let files = BTreeMap::from([("lagoon.png".to_owned(), b"not a png".to_vec())]);
    let broken = SceneRenderer::from_files(&manifest, &files, RenderLimits::default());
    assert!(broken.is_err());
    assert!(matches!(
        out.assign(&context, "broken", broken),
        Err(AssignError::Scene(_))
    ));
    assert_eq!(out.presentation().requested(), Some(&"lagoon"));
    assert!(rendered(out.render(
        SceneTime::from_millis(55),
        output(640, 360),
        PLAYING
    )));
}

fn starter_manifest(name: &str) -> scene_core::Manifest {
    let path = common::repository()
        .join("scenes/starter")
        .join(name)
        .join("scene.json");
    scene_core::validate_manifest_bytes(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn output_reconfiguration_beyond_the_render_target_budget_degrades_only_that_output() {
    let Some(context) = gpu() else { return };
    // Room for the composite target and a 640 × 360 output, not a 3440 × 1440 one.
    let budget = intermediate_bytes(320, 180) + output_bytes(640, 360, 1);
    let ledger = Ledger::new(Budgets {
        render_targets: budget,
        ..DEFAULT_BUDGETS
    });
    let mut out = OutputRenderer::new("DP-1", ledger.clone());
    out.assign(&context, "lagoon", Ok(starter("lagoon-light")))
        .unwrap();
    assert!(rendered(out.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    assert_eq!(ledger.snapshot().render_target_bytes, budget);
    let outcome = out.render(SceneTime::ZERO, output(3440, 1440), PLAYING);
    assert!(matches!(
        outcome,
        FrameOutcome::Fallback(Fallback::ResourceLimit(GpuError::ResourceLimit(
            LimitExceeded::RenderTargets { .. }
        )))
    ));
    // The requested profile is kept, the old output buffer is released.
    assert_eq!(out.presentation().state(), PresentationState::Degraded);
    assert_eq!(out.presentation().requested(), Some(&"lagoon"));
    assert_eq!(
        ledger.snapshot().render_target_bytes,
        intermediate_bytes(320, 180)
    );
    // Back to a size that fits: rendering resumes.
    assert!(rendered(out.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    assert_eq!(out.presentation().state(), PresentationState::Rendering);
}

#[test]
fn injected_device_loss_degrades_and_recovers_once() {
    let Some(context) = gpu() else { return };
    let ledger = Ledger::new(DEFAULT_BUDGETS);
    let mut out = OutputRenderer::new("DP-1", ledger.clone());
    out.assign(&context, "harbour", Ok(starter("harbour-dusk")))
        .unwrap();
    assert!(rendered(out.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    let prepared = starter("harbour-dusk").prepared_bytes();

    context.simulate_device_loss();
    let outcome = out.render(SceneTime::from_millis(33), output(640, 360), PLAYING);
    assert_eq!(
        outcome,
        FrameOutcome::Fallback(Fallback::DeviceLost {
            decision: RecoveryDecision::Attempt
        })
    );
    assert_eq!(out.presentation().state(), PresentationState::Degraded);
    assert_eq!(out.presentation().requested(), Some(&"harbour"));
    // GPU resources are released; only the CPU-side scene stays charged.
    let snapshot = ledger.snapshot();
    assert_eq!(snapshot.render_target_bytes, 0);
    assert_eq!(snapshot.asset_bytes, prepared);
    // The poster fallback renders on the CPU.
    let poster = out.poster(output(640, 360)).unwrap();
    assert_eq!((poster.width, poster.height), (640, 360));
    // A frame before the attempt runs still reports the granted attempt.
    assert_eq!(
        out.render(SceneTime::from_millis(50), output(640, 360), PLAYING),
        FrameOutcome::Fallback(Fallback::DeviceLost {
            decision: RecoveryDecision::Attempt
        })
    );

    // The one recovery attempt, on a freshly probed device.
    let backend = GpuBackend::probe(ProbeOptions::default());
    let fresh = backend.context().unwrap().clone();
    out.recover(&fresh).unwrap();
    assert!(rendered(out.render(
        SceneTime::from_millis(66),
        output(640, 360),
        PLAYING
    )));
    assert_eq!(out.presentation().state(), PresentationState::Rendering);

    // Lost again: no further automatic recovery.
    fresh.simulate_device_loss();
    assert_eq!(
        out.render(SceneTime::from_millis(99), output(640, 360), PLAYING),
        FrameOutcome::Fallback(Fallback::DeviceLost {
            decision: RecoveryDecision::StayDegraded
        })
    );
    assert_eq!(
        out.render(SceneTime::from_millis(132), output(640, 360), PLAYING),
        FrameOutcome::Fallback(Fallback::DeviceLost {
            decision: RecoveryDecision::StayDegraded
        })
    );
    assert_eq!(out.recovery().attempts(), 1);
    // An explicit Retry grants one attempt.
    assert_eq!(
        out.trigger(RecoveryTrigger::Retry),
        RecoveryDecision::Attempt
    );
    let backend = GpuBackend::probe(ProbeOptions::default());
    out.recover(backend.context().unwrap()).unwrap();
    assert!(rendered(out.render(
        SceneTime::from_millis(165),
        output(640, 360),
        PLAYING
    )));
}

#[test]
fn a_new_assignment_after_a_failed_recovery_is_healthy() {
    let Some(context) = gpu() else { return };
    let mut out = OutputRenderer::new("DP-1", Ledger::new(DEFAULT_BUDGETS));
    out.assign(&context, "harbour", Ok(starter("harbour-dusk")))
        .unwrap();
    context.simulate_device_loss();
    assert_eq!(
        out.render(SceneTime::ZERO, output(640, 360), PLAYING),
        FrameOutcome::Fallback(Fallback::DeviceLost {
            decision: RecoveryDecision::Attempt
        })
    );
    // The attempt fails on the same lost device.
    assert!(out.recover(&context).is_err());
    assert!(out.recovery().is_degraded());

    let backend = GpuBackend::probe(ProbeOptions::default());
    let fresh = backend.context().unwrap().clone();
    out.assign(&fresh, "lagoon", Ok(starter("lagoon-light")))
        .unwrap();
    assert!(rendered(out.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    assert!(!out.recovery().is_degraded());
    assert_eq!(
        out.trigger(RecoveryTrigger::OutputChange),
        RecoveryDecision::Healthy
    );
}

#[test]
fn presentation_failure_after_commit_reports_degraded() {
    let Some(context) = gpu() else { return };
    let mut out = OutputRenderer::new("DP-1", Ledger::new(DEFAULT_BUDGETS));
    out.assign(&context, "lagoon", Ok(starter("lagoon-light")))
        .unwrap();
    // Committed, but no frame yet: not reported as displayed.
    assert_eq!(out.presentation().state(), PresentationState::Preparing);
    assert!(rendered(out.render(
        SceneTime::ZERO,
        output(640, 360),
        PLAYING
    )));
    out.presentation_failed();
    assert_eq!(out.presentation().state(), PresentationState::Degraded);
    assert_eq!(out.presentation().requested(), Some(&"lagoon"));
}
