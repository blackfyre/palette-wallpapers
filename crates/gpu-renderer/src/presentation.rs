//! The presentation state model per output (handover §4.3; G6, G7).
//!
//! The presentation state says what the output actually shows. It is kept
//! apart from the requested profile (what the user committed) and from the
//! effective settings (mode and speed after resolution). A durable
//! configuration is never reported as a displayed frame: after an assignment
//! the state is `Preparing` until a frame of it has been presented.

/// What an output shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PresentationState {
    /// The native wallpaper; this renderer does not own the output.
    Native,
    /// A new assignment is being prepared; nothing of it is shown yet.
    Preparing,
    /// Animated frames are being presented.
    Rendering,
    /// A frame is shown and time is frozen by the user.
    Paused,
    /// The t=0 poster is shown.
    Static,
    /// Presentation is suspended: sleep, lock or a hidden surface.
    Suspended,
    /// A failure: the poster or native fallback shows.
    Degraded,
    /// GPU animation is unavailable on this system: native static rendering.
    Unavailable,
}

/// The kind of frame that was presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentedKind {
    /// An animated frame while playing.
    Playing,
    /// A frame with time frozen by the user.
    Paused,
    /// The t=0 poster in static mode.
    Static,
}

/// The presentation model of one output. `P` is the requested profile type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presentation<P> {
    state: PresentationState,
    requested: Option<P>,
    /// The state to return to when a suspension ends.
    before_suspend: Option<PresentationState>,
    presented_frames: u64,
}

impl<P> Default for Presentation<P> {
    fn default() -> Self {
        Presentation::new()
    }
}

impl<P> Presentation<P> {
    /// A native output with no requested profile.
    pub fn new() -> Presentation<P> {
        Presentation {
            state: PresentationState::Native,
            requested: None,
            before_suspend: None,
            presented_frames: 0,
        }
    }

    /// The presentation state.
    pub fn state(&self) -> PresentationState {
        self.state
    }

    /// The requested profile, independent of what is shown.
    pub fn requested(&self) -> Option<&P> {
        self.requested.as_ref()
    }

    /// Frames presented since creation.
    pub fn presented_frames(&self) -> u64 {
        self.presented_frames
    }

    /// The output returns to the native wallpaper; the request is cleared.
    pub fn native(&mut self) {
        self.state = PresentationState::Native;
        self.requested = None;
        self.before_suspend = None;
    }

    /// GPU animation is unavailable. The requested profile is kept.
    pub fn unavailable(&mut self) {
        self.state = PresentationState::Unavailable;
        self.before_suspend = None;
    }

    /// A new assignment was prepared successfully and committed: it is now
    /// the requested profile, but nothing of it is shown until
    /// [`Presentation::presented`].
    pub fn committed(&mut self, profile: P) {
        self.requested = Some(profile);
        if self.state != PresentationState::Unavailable {
            self.state = PresentationState::Preparing;
        }
        self.before_suspend = None;
    }

    /// A frame of the requested profile was presented.
    pub fn presented(&mut self, kind: PresentedKind) {
        if self.requested.is_none() || self.state == PresentationState::Unavailable {
            return;
        }
        self.presented_frames += 1;
        self.before_suspend = None;
        self.state = match kind {
            PresentedKind::Playing => PresentationState::Rendering,
            PresentedKind::Paused => PresentationState::Paused,
            PresentedKind::Static => PresentationState::Static,
        };
    }

    /// Presentation failed after the assignment was committed, or the device
    /// was lost: the fallback shows and the requested profile is kept.
    pub fn failed(&mut self) {
        if self.requested.is_some() && self.state != PresentationState::Unavailable {
            self.state = PresentationState::Degraded;
            self.before_suspend = None;
        }
    }

    /// Presentation is suspended (sleep, lock, hidden surface).
    pub fn suspend(&mut self) {
        match self.state {
            PresentationState::Rendering
            | PresentationState::Paused
            | PresentationState::Static
            | PresentationState::Preparing => {
                self.before_suspend = Some(self.state);
                self.state = PresentationState::Suspended;
            }
            _ => {}
        }
    }

    /// The suspension ended. The previous state returns until the next frame
    /// says otherwise.
    pub fn resume(&mut self) {
        if self.state == PresentationState::Suspended {
            self.state = self
                .before_suspend
                .take()
                .unwrap_or(PresentationState::Preparing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_committed_assignment_is_not_reported_as_displayed() {
        let mut model = Presentation::new();
        model.committed("dusk");
        assert_eq!(model.state(), PresentationState::Preparing);
        assert_eq!(model.presented_frames(), 0);
        model.presented(PresentedKind::Playing);
        assert_eq!(model.state(), PresentationState::Rendering);
    }

    #[test]
    fn presentation_failure_after_commit_degrades_and_keeps_the_request() {
        let mut model = Presentation::new();
        model.committed("dusk");
        model.failed();
        assert_eq!(model.state(), PresentationState::Degraded);
        assert_eq!(model.requested(), Some(&"dusk"));
        // A later frame recovers.
        model.presented(PresentedKind::Playing);
        assert_eq!(model.state(), PresentationState::Rendering);
    }

    #[test]
    fn suspension_returns_to_the_previous_state() {
        let mut model = Presentation::new();
        model.committed("dusk");
        model.presented(PresentedKind::Paused);
        model.suspend();
        assert_eq!(model.state(), PresentationState::Suspended);
        model.resume();
        assert_eq!(model.state(), PresentationState::Paused);
    }

    #[test]
    fn unavailable_gpu_keeps_the_request_and_ignores_frames() {
        let mut model = Presentation::new();
        model.unavailable();
        model.committed("dusk");
        assert_eq!(model.state(), PresentationState::Unavailable);
        model.presented(PresentedKind::Playing);
        model.failed();
        assert_eq!(model.state(), PresentationState::Unavailable);
        assert_eq!(model.requested(), Some(&"dusk"));
    }

    #[test]
    fn native_clears_the_request() {
        let mut model = Presentation::new();
        model.committed("dusk");
        model.presented(PresentedKind::Static);
        assert_eq!(model.state(), PresentationState::Static);
        model.native();
        assert_eq!(model.state(), PresentationState::Native);
        assert_eq!(model.requested(), None);
        // Frames without a request are not counted.
        model.presented(PresentedKind::Playing);
        assert_eq!(model.state(), PresentationState::Native);
    }
}
