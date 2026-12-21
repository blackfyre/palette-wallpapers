//! Per-output diagnostics (task 6.1; G6).
//!
//! [`OutputDiagnostics::collect`] reads one output's counters at a point in
//! time: texture uploads, scheduled and due frames, missed deadlines, render
//! latency and the memory ledger. The values are measurements for the
//! handover §7 protocol, not conformance claims.

use std::time::Duration;

use crate::ledger::LedgerSnapshot;
use crate::output::OutputRenderer;
use crate::schedule::{FrameScheduler, SchedulerCounters};
use crate::uploads::UploadCounters;

/// CPU render latency: from a render request to the submission of its GPU
/// work, including palette and APNG evaluation and uploads. GPU completion is
/// not waited for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderLatency {
    /// Frames measured.
    pub frames: u64,
    /// The latency of the most recent frame.
    pub last: Duration,
    /// The largest latency.
    pub max: Duration,
    /// The sum of all latencies.
    pub total: Duration,
}

impl RenderLatency {
    /// Adds one measurement.
    pub fn record(&mut self, latency: Duration) {
        self.frames += 1;
        self.last = latency;
        self.max = self.max.max(latency);
        self.total = self.total.saturating_add(latency);
    }

    /// The mean latency, or `None` before the first frame.
    pub fn mean(&self) -> Option<Duration> {
        let frames = u32::try_from(self.frames).unwrap_or(u32::MAX);
        (frames > 0).then(|| self.total / frames)
    }
}

/// One output's diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputDiagnostics {
    /// The output name, for example `DP-1`.
    pub output: String,
    /// Scheduled and due frames, missed deadlines and probes.
    pub scheduler: SchedulerCounters,
    /// Frames waiting for a compositor answer.
    pub pending_frames: u32,
    /// Whether the output counts as hidden (locked or covered).
    pub hidden: bool,
    /// Uploads of the prepared GPU scene; `None` without one.
    pub uploads: Option<UploadCounters>,
    /// CPU render latency of this output.
    pub render_latency: RenderLatency,
    /// The process-wide memory ledger.
    pub ledger: LedgerSnapshot,
}

impl OutputDiagnostics {
    /// Reads the counters of one output's scheduler and renderer.
    pub fn collect<P>(
        scheduler: &FrameScheduler,
        renderer: &OutputRenderer<P>,
    ) -> OutputDiagnostics {
        OutputDiagnostics {
            output: renderer.name().to_owned(),
            scheduler: scheduler.counters(),
            pending_frames: scheduler.pending_frames(),
            hidden: scheduler.is_hidden(),
            uploads: renderer.scene().map(|scene| scene.uploads()),
            render_latency: renderer.render_latency(),
            ledger: renderer.ledger().snapshot(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_keeps_the_last_the_largest_and_the_mean() {
        let mut latency = RenderLatency::default();
        assert_eq!(latency.mean(), None);
        latency.record(Duration::from_millis(4));
        latency.record(Duration::from_millis(2));
        assert_eq!(latency.frames, 2);
        assert_eq!(latency.last, Duration::from_millis(2));
        assert_eq!(latency.max, Duration::from_millis(4));
        assert_eq!(latency.mean(), Some(Duration::from_millis(3)));
    }
}
