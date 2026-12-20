//! Import job tracking (FR-02, handover §4.4 StartImport/GetImportJob/CancelImport).
//!
//! The window never reads or validates the chosen files: the path is data for the service.
//! One import runs at a time. Cancel is offered until the job reaches `committing`. A
//! succeeded job selects the new entry without applying it; a failed job shows a diagnostic
//! by code.

use ipc_contract::error::Error;
use ipc_contract::ids::{JobId, RequestId, WallpaperId};
use ipc_contract::responses::Job;
use ipc_contract::values::{ImportKind, JobState};

use crate::errors;

/// Interval for polling an active job (contract allows at most 4 Hz).
pub const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// A StartImport call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartCall {
    /// Idempotency key; a retry after a lost reply reuses it.
    pub request: RequestId,
    /// File or folder.
    pub kind: ImportKind,
    /// Local path from the native picker.
    pub path: String,
}

/// How an import ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Select this new entry; do not apply it.
    Imported(WallpaperId),
    /// Show this diagnostic.
    Failed(String),
    /// The user cancelled.
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Submitting(StartCall),
    Running(Job),
}

/// Import state.
#[derive(Clone, Debug)]
pub struct Import {
    phase: Phase,
    last: Option<Outcome>,
}

impl Default for Import {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            last: None,
        }
    }
}

impl Import {
    /// Whether an import is submitting or running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Last terminal outcome, for the header feedback.
    #[must_use]
    pub fn last_outcome(&self) -> Option<&Outcome> {
        self.last.as_ref()
    }

    /// Clears the last outcome after the user dismissed it.
    pub fn dismiss(&mut self) {
        self.last = None;
    }

    /// The running job, if any.
    #[must_use]
    pub fn job(&self) -> Option<&Job> {
        match &self.phase {
            Phase::Running(job) => Some(job),
            Phase::Idle | Phase::Submitting(_) => None,
        }
    }

    /// Progress as a fraction when the total is known.
    #[must_use]
    pub fn progress(&self) -> Option<f32> {
        let job = self.job()?;
        let total = job.total_bytes.filter(|t| *t > 0)?;
        #[allow(clippy::cast_precision_loss)]
        Some((job.completed_bytes.min(total) as f32) / (total as f32))
    }

    /// Visible state text.
    #[must_use]
    pub fn state_label(&self) -> Option<&'static str> {
        match &self.phase {
            Phase::Idle => None,
            Phase::Submitting(_) => Some("Starting import…"),
            Phase::Running(job) => Some(match job.state {
                JobState::Queued => "Waiting to import…",
                JobState::Staging => "Copying files…",
                JobState::Validating => "Checking the wallpaper…",
                JobState::Committing => "Adding to the library…",
                JobState::Succeeded => "Imported",
                JobState::Failed => "Import failed",
                JobState::Cancelled => "Import cancelled",
            }),
        }
    }

    /// Whether Cancel may be offered: before `committing`.
    #[must_use]
    pub fn can_cancel(&self) -> bool {
        matches!(
            &self.phase,
            Phase::Running(job) if matches!(job.state, JobState::Queued | JobState::Staging | JobState::Validating)
        )
    }

    /// Starts an import. `request` must be a fresh random ID. Returns `None` while another
    /// import is in progress or when not connected.
    pub fn start(
        &mut self,
        connected: bool,
        request: RequestId,
        kind: ImportKind,
        path: String,
    ) -> Option<StartCall> {
        if !connected || self.is_busy() {
            return None;
        }
        let call = StartCall {
            request,
            kind,
            path,
        };
        self.last = None;
        self.phase = Phase::Submitting(call.clone());
        Some(call)
    }

    /// StartImport replied with a job ID.
    pub fn on_started(&mut self, job: JobId) {
        if matches!(self.phase, Phase::Submitting(_)) {
            self.phase = Phase::Running(Job {
                id: job,
                state: JobState::Queued,
                completed_bytes: 0,
                total_bytes: None,
                wallpaper_id: None,
                error: None,
            });
        }
    }

    /// StartImport failed.
    pub fn on_start_failed(&mut self, error: &Error) {
        if matches!(self.phase, Phase::Submitting(_)) {
            self.phase = Phase::Idle;
            self.last = Some(Outcome::Failed(errors::describe(error)));
        }
    }

    /// The call that is being submitted, so a lost reply can be retried with the same
    /// request ID.
    #[must_use]
    pub fn submitting(&self) -> Option<&StartCall> {
        match &self.phase {
            Phase::Submitting(call) => Some(call),
            Phase::Idle | Phase::Running(_) => None,
        }
    }

    /// The ID to poll or cancel.
    #[must_use]
    pub fn job_id(&self) -> Option<&JobId> {
        self.job().map(|j| &j.id)
    }

    /// GetImportJob or CancelImport replied. Returns the outcome when the job is terminal.
    pub fn on_job(&mut self, job: Job) -> Option<Outcome> {
        if self.job_id() != Some(&job.id) {
            return None;
        }
        if !job.state.is_terminal() {
            self.phase = Phase::Running(job);
            return None;
        }
        let outcome = match (job.state, job.wallpaper_id, job.error) {
            (JobState::Succeeded, Some(id), _) => Outcome::Imported(id),
            (JobState::Cancelled, _, _) => Outcome::Cancelled,
            (_, _, Some(error)) => Outcome::Failed(errors::describe(&error)),
            _ => Outcome::Failed("The import did not finish.".to_owned()),
        };
        self.phase = Phase::Idle;
        self.last = Some(outcome.clone());
        Some(outcome)
    }

    /// The connection was lost while a job ran. The service keeps the job; on reconnect the
    /// GUI polls the same ID again, so only the submit phase is reset here.
    pub fn on_disconnect(&mut self) {
        if let Phase::Submitting(_) = self.phase {
            self.phase = Phase::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{HARBOUR, error, wid};
    use ipc_contract::error::ErrorCode;

    const R: &str = "c0000000-0000-4000-8000-00000000000c";
    const J: &str = "d0000000-0000-4000-8000-00000000000d";

    fn job(state: JobState) -> Job {
        Job {
            id: JobId::parse(J).unwrap(),
            state,
            completed_bytes: 50,
            total_bytes: Some(100),
            wallpaper_id: None,
            error: None,
        }
    }

    fn running() -> Import {
        let mut i = Import::default();
        i.start(
            true,
            RequestId::parse(R).unwrap(),
            ImportKind::Folder,
            "/home/u/scene".into(),
        )
        .unwrap();
        i.on_started(JobId::parse(J).unwrap());
        i
    }

    #[test]
    fn success_selects_without_applying() {
        let mut i = running();
        assert!(i.on_job(job(JobState::Validating)).is_none());
        assert_eq!(i.progress(), Some(0.5));
        let mut done = job(JobState::Succeeded);
        done.wallpaper_id = Some(wid(HARBOUR));
        assert_eq!(i.on_job(done), Some(Outcome::Imported(wid(HARBOUR))));
        assert!(!i.is_busy());
    }

    #[test]
    fn failure_shows_coded_diagnostic() {
        let mut i = running();
        let mut failed = job(JobState::Failed);
        failed.error = Some(error(ErrorCode::InvalidManifest));
        let Some(Outcome::Failed(text)) = i.on_job(failed) else {
            panic!()
        };
        assert!(text.starts_with("The scene manifest is not valid."));
    }

    #[test]
    fn cancel_is_offered_only_before_committing() {
        let mut i = running();
        i.on_job(job(JobState::Staging));
        assert!(i.can_cancel());
        i.on_job(job(JobState::Committing));
        assert!(!i.can_cancel());
        assert_eq!(i.on_job(job(JobState::Cancelled)), Some(Outcome::Cancelled));
    }

    #[test]
    fn one_import_at_a_time_and_only_while_connected() {
        let mut i = Import::default();
        assert!(
            i.start(
                false,
                RequestId::parse(R).unwrap(),
                ImportKind::File,
                "/a.png".into()
            )
            .is_none()
        );
        let mut i = running();
        assert!(
            i.start(
                true,
                RequestId::parse(R).unwrap(),
                ImportKind::File,
                "/a.png".into()
            )
            .is_none()
        );
    }

    #[test]
    fn busy_start_is_reported() {
        let mut i = Import::default();
        i.start(
            true,
            RequestId::parse(R).unwrap(),
            ImportKind::File,
            "/a.png".into(),
        );
        i.on_start_failed(&error(ErrorCode::Busy));
        assert!(!i.is_busy());
        assert!(matches!(i.last_outcome(), Some(Outcome::Failed(t)) if t.contains("busy")));
    }
}
