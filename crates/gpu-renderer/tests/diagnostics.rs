//! Diagnostics counters for one output (task 6.1).

mod common;

use std::time::Duration;

use gpu_renderer::{
    Action, ContentTimeline, DEFAULT_BUDGETS, FrameCap, FrameOutcome, FrameScheduler, Ledger,
    OutputDiagnostics, OutputRenderer, PresentedKind,
};
use scene_core::{OutputGeometry, PlaybackMode, RenderTarget, ScalingMode, Speed};

use common::{gpu, starter};

const REFRESH: Duration = Duration::from_nanos(16_666_667);

fn target() -> RenderTarget {
    RenderTarget::Output {
        output: OutputGeometry {
            width: 640,
            height: 360,
        },
        mode: ScalingMode::Fit,
    }
}

#[test]
fn an_output_without_a_scene_reports_its_scheduler_and_the_ledger() {
    let ledger = Ledger::new(DEFAULT_BUDGETS);
    let out: OutputRenderer<&str> = OutputRenderer::new("DP-1", ledger);
    let mut scheduler = FrameScheduler::new(
        ContentTimeline::default(),
        PlaybackMode::Playing,
        Speed::NORMAL,
        FrameCap::Fps30,
        Duration::ZERO,
    );
    scheduler.poll(Duration::ZERO);
    let diagnostics = OutputDiagnostics::collect(&scheduler, &out);
    assert_eq!(diagnostics.output, "DP-1");
    assert_eq!(diagnostics.scheduler.refresh_frames, 1);
    assert_eq!(diagnostics.pending_frames, 1);
    assert_eq!(diagnostics.uploads, None);
    assert_eq!(diagnostics.render_latency.frames, 0);
    assert_eq!(diagnostics.ledger.asset_bytes, 0);
}

#[test]
fn rendered_frames_appear_in_the_diagnostics() {
    let Some(context) = gpu() else { return };
    let ledger = Ledger::new(DEFAULT_BUDGETS);
    let mut out = OutputRenderer::new("DP-1", ledger);
    let scene = starter("harbour-dusk");
    let content = ContentTimeline::of(&scene);
    out.assign(&context, "harbour", Ok(scene)).unwrap();
    let mut scheduler = FrameScheduler::new(
        content,
        PlaybackMode::Playing,
        Speed::NORMAL,
        FrameCap::Fps30,
        Duration::ZERO,
    );

    // Two seconds of virtual time; the compositor answers on the next refresh.
    let mut now = Duration::ZERO;
    let mut rendered = 0;
    while now < Duration::from_secs(2) {
        let decision = scheduler.poll(now);
        if let Action::Present { time, token, .. } = decision.action {
            let outcome = out.render(time, target(), PresentedKind::Playing);
            assert!(matches!(outcome, FrameOutcome::Rendered(_)));
            rendered += 1;
            scheduler.frame_done(token, now + REFRESH);
            now += REFRESH;
        } else {
            now = decision
                .wake
                .expect("an animated scene is always due again");
        }
    }

    let diagnostics = OutputDiagnostics::collect(&scheduler, &out);
    // A smooth cycle runs, so the scene is due at the 30 FPS cap.
    assert!((59..=61).contains(&rendered), "{rendered} frames");
    assert_eq!(diagnostics.scheduler.refresh_frames, 1);
    assert_eq!(diagnostics.scheduler.due_frames, rendered - 1);
    assert_eq!(diagnostics.scheduler.missed_deadlines, 0);
    assert_eq!(diagnostics.render_latency.frames, rendered);
    assert!(diagnostics.render_latency.max > Duration::ZERO);
    let uploads = diagnostics.uploads.unwrap();
    assert!(uploads.palette_uploads > 0);
    assert!(uploads.apng_frame_uploads > 0);
    assert!(diagnostics.ledger.asset_bytes > 0);
    assert!(diagnostics.ledger.render_target_bytes > 0);
}
