//! Frame-callback gating and a pausable scene clock for one managed surface.
//!
//! The G1 candidates present from a 30 fps timer. A timer alone keeps drawing
//! while the surface cannot be seen, for example behind the lock screen (G1
//! finding F10). [`Pacer`] adds two rules on top of the timer:
//!
//! - A frame is presented only after the compositor answered the previous
//!   frame's `wl_surface.frame` callback.
//! - When that answer takes longer than `hidden_after`, the surface counts as
//!   hidden: no new frames, and the scene clock stops. The surface then only
//!   commits empty frame requests ("probes") to learn when it is shown again.
//!   A probe answered within `hidden_after` makes the surface visible again,
//!   and the scene clock resumes from the value at which it stopped.
//!
//! Why this detects the lock on COSMIC 1.12 (cosmic-comp tag epoch-1.12.0,
//! smithay 8a270232): while the session is locked, cosmic-comp renders a
//! layer surface only if it has show-on-lock set, and the candidates unset it
//! on managed outputs. A surface that is not rendered loses its primary
//! scan-out output, and `send_frames` then answers its frame callbacks only
//! when they are overdue, at most once per 995 ms (`THROTTLE` in
//! `src/state.rs`). A visible surface is answered on the next refresh. The
//! same applies to a surface that is completely covered, for example by a
//! fullscreen window, so playback also pauses then.

use std::time::{Duration, Instant};

/// Longest wait for a frame callback on a visible surface. A visible surface is
/// answered within one refresh cycle; a hidden one after at least 995 ms.
pub const HIDDEN_AFTER: Duration = Duration::from_millis(250);

/// What the surface should do on the next timer tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Render and present a new frame.
    Present,
    /// Hidden: commit an empty frame request, present nothing.
    Probe,
    /// A committed frame request is still unanswered.
    Wait,
}

/// A visibility change reported by [`Pacer::frame_done`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Hidden,
    Visible,
}

#[derive(Debug, Clone)]
pub struct Pacer {
    origin: Instant,
    hidden_after: Duration,
    /// A frame callback object exists and has not fired yet.
    requested: bool,
    /// When the commit carrying that request was sent.
    committed_at: Option<Instant>,
    /// The scene clock stopped at this instant.
    hidden_since: Option<Instant>,
    /// Total time the scene clock was stopped before `hidden_since`.
    paused: Duration,
}

impl Pacer {
    /// `origin` is scene time zero.
    pub fn new(origin: Instant, hidden_after: Duration) -> Self {
        Pacer {
            origin,
            hidden_after,
            requested: false,
            committed_at: None,
            hidden_since: None,
            paused: Duration::ZERO,
        }
    }

    pub fn action(&self) -> Action {
        if self.committed_at.is_some() {
            Action::Wait
        } else if self.hidden_since.is_some() {
            Action::Probe
        } else {
            Action::Present
        }
    }

    /// Whether a new `wl_surface.frame` request is needed before the next
    /// commit. False while an earlier request has not fired yet, for example
    /// after a render that did not commit.
    pub fn needs_request(&self) -> bool {
        !self.requested
    }

    /// A `wl_surface.frame` request was made.
    pub fn requested(&mut self) {
        self.requested = true;
    }

    /// A commit carrying the frame request was sent at `now`.
    pub fn committed(&mut self, now: Instant) {
        if self.requested {
            self.committed_at = Some(now);
        }
    }

    /// The frame callback fired at `now`.
    pub fn frame_done(&mut self, now: Instant) -> Option<Change> {
        if !self.requested {
            return None;
        }
        self.requested = false;
        let committed_at = self.committed_at.take()?;
        if now.saturating_duration_since(committed_at) > self.hidden_after {
            if self.hidden_since.is_none() {
                // Stop the clock where scene_time() froze it while waiting.
                self.hidden_since = Some(committed_at + self.hidden_after);
                return Some(Change::Hidden);
            }
        } else if let Some(since) = self.hidden_since.take() {
            self.paused += now.saturating_duration_since(since);
            return Some(Change::Visible);
        }
        None
    }

    /// Whether the surface counts as hidden at `now`, including an unanswered
    /// request that is already overdue.
    pub fn is_hidden(&self, now: Instant) -> bool {
        self.frozen_at(now).is_some()
    }

    fn frozen_at(&self, now: Instant) -> Option<Instant> {
        self.hidden_since.or_else(|| {
            self.committed_at
                .map(|t| t + self.hidden_after)
                .filter(|&deadline| now > deadline)
        })
    }

    /// Scene time at `now`. It does not advance while the surface is hidden, so
    /// nothing is replayed and the phase does not jump when it is shown again.
    pub fn scene_time(&self, now: Instant) -> Duration {
        self.frozen_at(now)
            .unwrap_or(now)
            .saturating_duration_since(self.origin)
            .saturating_sub(self.paused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// Presents one frame at `at` and answers it `answer_after` later.
    fn present(p: &mut Pacer, at: Instant, answer_after: Duration) -> Option<Change> {
        assert_eq!(p.action(), Action::Present);
        assert!(p.needs_request());
        p.requested();
        p.committed(at);
        assert_eq!(p.action(), Action::Wait);
        p.frame_done(at + answer_after)
    }

    #[test]
    fn visible_surface_presents_after_each_callback() {
        let t0 = Instant::now();
        let mut p = Pacer::new(t0, HIDDEN_AFTER);
        for i in 0..90u32 {
            let at = t0 + 33 * MS * i;
            assert_eq!(present(&mut p, at, 17 * MS), None);
            assert!(!p.is_hidden(at + 17 * MS));
            assert_eq!(p.scene_time(at), 33 * MS * i);
        }
    }

    #[test]
    fn lock_stops_frames_and_freezes_scene_time() {
        let t0 = Instant::now();
        let mut p = Pacer::new(t0, HIDDEN_AFTER);
        // Visible for 1 s.
        let mut t = t0;
        while t < t0 + 1000 * MS {
            present(&mut p, t, 16 * MS);
            t += 33 * MS;
        }
        // The session locks: the next callback is withheld for 995 ms.
        let last = t;
        p.requested();
        p.committed(last);
        let frozen = p.scene_time(last + HIDDEN_AFTER);
        assert_eq!(p.action(), Action::Wait);
        assert_eq!(p.scene_time(last + 900 * MS), frozen);
        assert!(p.is_hidden(last + 900 * MS));
        assert_eq!(p.frame_done(last + 995 * MS), Some(Change::Hidden));

        // Locked for 60 s: only empty probes, answered once per 995 ms.
        let mut presents = 0;
        let mut probes = 0;
        let mut now = last + 995 * MS;
        let unlock = now + 60_000 * MS;
        while now < unlock {
            match p.action() {
                Action::Present => presents += 1,
                Action::Probe => {
                    probes += 1;
                    if p.needs_request() {
                        p.requested();
                    }
                    p.committed(now);
                }
                Action::Wait => {}
            }
            assert_eq!(p.scene_time(now), frozen);
            now += 33 * MS;
            if p.action() == Action::Wait && now >= p.committed_at.unwrap() + 995 * MS {
                assert_eq!(p.frame_done(now), None);
            }
        }
        assert_eq!(presents, 0);
        assert!((55..=62).contains(&probes), "probes: {probes}");

        // Unlock: every request is answered on the next refresh. A probe that
        // was committed long before the unlock still counts as hidden, so the
        // second answer at the latest makes the surface visible.
        let mut shown = now;
        let mut change = None;
        for _ in 0..2 {
            if p.action() == Action::Probe {
                p.requested();
                p.committed(shown);
            }
            shown += 16 * MS;
            change = p.frame_done(shown);
            if change.is_some() {
                break;
            }
        }
        assert_eq!(change, Some(Change::Visible));
        assert_eq!(p.action(), Action::Present);
        // No catch-up: scene time continues from the frozen value.
        assert_eq!(p.scene_time(shown), frozen);
        assert_eq!(p.scene_time(shown + 33 * MS), frozen + 33 * MS);
    }

    #[test]
    fn scene_time_never_goes_back_while_a_callback_is_overdue() {
        let t0 = Instant::now();
        let mut p = Pacer::new(t0, HIDDEN_AFTER);
        p.requested();
        p.committed(t0 + 100 * MS);
        let mut prev = Duration::ZERO;
        for ms in (0..2000).step_by(5) {
            let s = p.scene_time(t0 + ms * MS);
            assert!(s >= prev);
            prev = s;
        }
        assert_eq!(p.frame_done(t0 + 1095 * MS), Some(Change::Hidden));
        assert_eq!(p.scene_time(t0 + 3000 * MS), prev);
    }

    #[test]
    fn stray_or_uncommitted_callbacks_change_nothing() {
        let t0 = Instant::now();
        let mut p = Pacer::new(t0, HIDDEN_AFTER);
        // A callback that this pacer did not request (cosmic-bg's own).
        assert_eq!(p.frame_done(t0), None);
        assert_eq!(p.action(), Action::Present);
        // A request whose render did not commit stays the only request.
        p.requested();
        assert!(!p.needs_request());
        assert_eq!(p.action(), Action::Present);
        // It fires with someone else's commit: no visibility change.
        assert_eq!(p.frame_done(t0 + 5000 * MS), None);
        assert!(p.needs_request());
        assert!(!p.is_hidden(t0 + 5000 * MS));
    }
}
