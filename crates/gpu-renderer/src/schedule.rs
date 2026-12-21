//! Per-output frame scheduling (handover FR-03, §4.3; G6).
//!
//! [`FrameScheduler`] decides when one output presents. It owns the output's
//! [`SceneClock`] and never reads a clock itself: the caller passes `now`, a
//! [`Duration`] since a fixed origin of a monotonic clock.
//!
//! - **Due time.** A frame is due only when the content changes: at a stepped
//!   palette boundary, at an APNG frame boundary, or continuously while a
//!   smooth cycle runs. A configuration change, a new scene or the first frame
//!   asks for one fresh frame. Nothing else presents.
//! - **Frame cap.** Presents are at least one cap interval apart.
//! - **Readiness.** A frame is presented only after the compositor answered the
//!   previous frame's callback, so at most [`MAX_PENDING_FRAMES`] frame is
//!   pending. After a stall the scheduler presents the current time once and
//!   replays nothing.
//! - **Hidden and locked.** A callback that stays unanswered longer than the
//!   hidden threshold marks the output hidden: no frames, scene time stops,
//!   and only empty frame requests ("probes") are committed. A probe answered
//!   within the threshold shows the output again, and scene time continues
//!   from the frozen value. On COSMIC 1.12 this is how a locked session shows
//!   (G1 finding F10, the evidence in `spikes/g1/crates/g1-gpu/src/pacing.rs`).
//! - **Holds.** An unmapped, disconnected, sleeping or suspended output
//!   presents nothing and commits no probes; its scene time stops.
//! - **Reduced motion.** While a reliable reduced-motion signal is on, the
//!   output shows the t=0 poster once and keeps the playback mode and the
//!   frozen phase; animation continues from that phase when it turns off.
//!
//! Each output has its own scheduler, so outputs are isolated by construction.

use std::time::Duration;

use scene_core::apng::ApngTimeline;
use scene_core::manifest::{Cycle, Interpolation};
use scene_core::{LayerSource, PlaybackMode, SceneClock, SceneRenderer, SceneTime, Speed};

/// Frames that may wait for a compositor answer at once.
pub const MAX_PENDING_FRAMES: u32 = 1;

/// Default hidden threshold. A visible surface is answered within one refresh
/// cycle; cosmic-comp 1.12 answers a surface that it does not render at most
/// once per 995 ms.
pub const HIDDEN_AFTER: Duration = Duration::from_millis(250);

/// An output's frame cap (handover FR-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FrameCap {
    /// 5 FPS.
    Fps5,
    /// 10 FPS.
    Fps10,
    /// 15 FPS.
    Fps15,
    /// 30 FPS, the default.
    #[default]
    Fps30,
    /// 60 FPS.
    Fps60,
}

impl FrameCap {
    /// The cap for `fps`; only 5, 10, 15, 30 and 60 are valid.
    pub fn from_fps(fps: u32) -> Option<FrameCap> {
        match fps {
            5 => Some(FrameCap::Fps5),
            10 => Some(FrameCap::Fps10),
            15 => Some(FrameCap::Fps15),
            30 => Some(FrameCap::Fps30),
            60 => Some(FrameCap::Fps60),
            _ => None,
        }
    }

    /// Frames per second.
    pub fn fps(self) -> u32 {
        match self {
            FrameCap::Fps5 => 5,
            FrameCap::Fps10 => 10,
            FrameCap::Fps15 => 15,
            FrameCap::Fps30 => 30,
            FrameCap::Fps60 => 60,
        }
    }

    /// The shortest time between two presents, rounded up to whole nanoseconds.
    pub fn interval(self) -> Duration {
        Duration::from_nanos(1_000_000_000u64.div_ceil(u64::from(self.fps())))
    }
}

/// When a scene's content changes, independent of any output.
#[derive(Debug, Clone, Default)]
pub struct ContentTimeline {
    /// Step lengths of stepped cycles that can change, in nanoseconds.
    steps: Vec<u64>,
    /// Whether a smooth cycle that can change runs.
    smooth: bool,
    /// Timelines of APNG layers with more than one frame.
    apngs: Vec<ApngTimeline>,
}

impl ContentTimeline {
    /// The timeline of the cycles and APNG timelines given. A cycle of one
    /// entry and an APNG of one frame never change and are left out.
    pub fn new<'a>(
        cycles: impl IntoIterator<Item = &'a Cycle>,
        apngs: impl IntoIterator<Item = &'a ApngTimeline>,
    ) -> ContentTimeline {
        let mut timeline = ContentTimeline::default();
        for cycle in cycles {
            if cycle.last <= cycle.first || cycle.step_ms == 0 {
                continue;
            }
            match cycle.interpolation {
                Interpolation::Smooth => timeline.smooth = true,
                Interpolation::Step => timeline
                    .steps
                    .push(u64::from(cycle.step_ms).saturating_mul(1_000_000)),
            }
        }
        timeline.apngs = apngs
            .into_iter()
            .filter(|apng| apng.frame_start(1).is_some())
            .cloned()
            .collect();
        timeline
    }

    /// The timeline of a prepared scene.
    pub fn of(renderer: &SceneRenderer) -> ContentTimeline {
        let mut cycles = Vec::new();
        let mut apngs = Vec::new();
        for layer in renderer.layers() {
            match layer.source {
                LayerSource::Image(_) => {}
                LayerSource::Indexed { cycles: c, .. } => cycles.extend(c.iter()),
                LayerSource::Apng { timeline, .. } => apngs.push(timeline),
            }
        }
        ContentTimeline::new(cycles, apngs)
    }

    /// Whether the content never changes.
    pub fn is_static(&self) -> bool {
        !self.smooth && self.steps.is_empty() && self.apngs.is_empty()
    }

    /// The first scene time after `t` at which the content differs from the
    /// content at `t`, or `None` when it never changes again.
    pub fn next_change(&self, t: SceneTime) -> Option<SceneTime> {
        let nanos = t.as_nanos();
        if self.smooth {
            return Some(SceneTime::from_nanos(nanos.saturating_add(1)));
        }
        let steps = self
            .steps
            .iter()
            .map(|&step| (nanos / step).saturating_add(1).saturating_mul(step));
        let frames = self.apngs.iter().filter_map(|apng| {
            let position = apng.position(t);
            if position.ended {
                return None;
            }
            let next = match apng.frame_time(position.playthrough, position.frame + 1) {
                Some(next) => next,
                None => apng.frame_time(position.playthrough.saturating_add(1), 0)?,
            };
            // A finite animation holds its last frame from its end time.
            match apng.end_time() {
                Some(end) if next >= end => None,
                _ => Some(next.as_nanos()),
            }
        });
        steps
            .chain(frames)
            .filter(|&next| next > nanos)
            .min()
            .map(SceneTime::from_nanos)
    }
}

/// Identifies one committed frame request, so a late answer to an earlier
/// request is never taken for the current one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameToken(u64);

/// What the output should do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Render the scene at `time`, present it and request a frame callback.
    /// Report the answer with [`FrameScheduler::frame_done`] and `token`.
    Present {
        /// The scene time to render.
        time: SceneTime,
        /// The token of the frame request.
        token: FrameToken,
        /// Whether a due content change caused the frame, rather than a
        /// configuration change or the first frame.
        due: bool,
    },
    /// The output is hidden: commit an empty frame request and present
    /// nothing. Report the answer with [`FrameScheduler::frame_done`].
    Probe {
        /// The token of the frame request.
        token: FrameToken,
    },
    /// Nothing to do now.
    Idle,
}

/// The result of [`FrameScheduler::poll`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    /// What to do now.
    pub action: Action,
    /// When to poll again at the latest, unless an event arrives first. `None`
    /// means only an event (a frame callback or a signal) needs a poll. After
    /// a present this is the hidden deadline of its frame request.
    pub wake: Option<Duration>,
}

/// Why an output presents nothing, independent of its playback mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hold {
    /// The output's surface is temporarily unmapped.
    Unmapped,
    /// The output is disconnected.
    Disconnected,
    /// The system sleeps.
    Sleeping,
    /// Playback is suspended by the service.
    Suspended,
}

impl Hold {
    const ALL: [Hold; 4] = [
        Hold::Unmapped,
        Hold::Disconnected,
        Hold::Sleeping,
        Hold::Suspended,
    ];

    fn bit(self) -> u8 {
        match self {
            Hold::Unmapped => 1,
            Hold::Disconnected => 2,
            Hold::Sleeping => 4,
            Hold::Suspended => 8,
        }
    }
}

/// Scheduler counters for diagnostics (task 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SchedulerCounters {
    /// Due content changes the scheduler planned a frame for: each distinct
    /// due scene time. While content changes, this exceeds `due_frames` by at
    /// most one, the change still waiting.
    pub scheduled_frames: u64,
    /// Frames presented because a content change was due.
    pub due_frames: u64,
    /// Frames presented for a configuration change, a new scene, a reduced
    /// motion change or the first frame.
    pub refresh_frames: u64,
    /// Due frames presented more than one cap interval after their due time.
    /// A frame is due when its content changes or, if later, when the frame
    /// cap allows the next present.
    pub missed_deadlines: u64,
    /// The largest delay of a due frame after its due time.
    pub max_lateness: Duration,
    /// Empty frame requests committed while hidden.
    pub probes: u64,
    /// Times the output became hidden.
    pub hidden_transitions: u64,
    /// Frame requests that failed to present.
    pub failed_frames: u64,
}

#[derive(Debug, Clone, Copy)]
struct Pending {
    token: FrameToken,
    committed_at: Duration,
}

/// The scheduler of one output.
#[derive(Debug, Clone)]
pub struct FrameScheduler {
    clock: SceneClock,
    cap: FrameCap,
    content: ContentTimeline,
    hidden_after: Duration,
    holds: u8,
    hidden: bool,
    reduced_motion: bool,
    refresh: bool,
    pending: Option<Pending>,
    last_probe: Option<Duration>,
    next_token: u64,
    last_present: Option<Duration>,
    /// The scene time of the content on screen; `None` before the first frame.
    shown: Option<SceneTime>,
    scheduled: Option<SceneTime>,
    counters: SchedulerCounters,
}

impl FrameScheduler {
    /// A scheduler for a newly assigned scene with `content`, starting at t=0
    /// in `mode`. The first poll presents one frame.
    pub fn new(
        content: ContentTimeline,
        mode: PlaybackMode,
        speed: Speed,
        cap: FrameCap,
        now: Duration,
    ) -> FrameScheduler {
        FrameScheduler {
            clock: SceneClock::new(mode, speed, now),
            cap,
            content,
            hidden_after: HIDDEN_AFTER,
            holds: 0,
            hidden: false,
            reduced_motion: false,
            refresh: true,
            pending: None,
            last_probe: None,
            next_token: 0,
            last_present: None,
            shown: None,
            scheduled: None,
            counters: SchedulerCounters::default(),
        }
    }

    /// Sets the hidden threshold. It must lie above one refresh cycle and
    /// below the compositor's throttle for surfaces that it does not render.
    pub fn with_hidden_after(mut self, hidden_after: Duration) -> FrameScheduler {
        self.hidden_after = hidden_after;
        self
    }

    /// The output's scene clock.
    pub fn clock(&self) -> &SceneClock {
        &self.clock
    }

    /// The frame cap.
    pub fn cap(&self) -> FrameCap {
        self.cap
    }

    /// Whether the output counts as hidden (locked or covered).
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Frames waiting for a compositor answer: 0 or 1.
    pub fn pending_frames(&self) -> u32 {
        u32::from(self.pending.is_some())
    }

    /// The counters.
    pub fn counters(&self) -> SchedulerCounters {
        self.counters
    }

    /// Changes the frame cap. Takes effect from the next present.
    pub fn set_cap(&mut self, cap: FrameCap) {
        self.cap = cap;
    }

    /// Applies a playback mode and speed. A change asks for one fresh frame.
    pub fn set_playback(&mut self, mode: PlaybackMode, speed: Speed, now: Duration) {
        if mode != self.clock.mode() || speed != self.clock.speed() {
            self.clock.apply(mode, speed, now);
            self.refresh = true;
        }
    }

    /// Replaces the content after a new scene was prepared, keeping the clock.
    /// Asks for one fresh frame.
    pub fn set_content(&mut self, content: ContentTimeline) {
        self.content = content;
        self.refresh = true;
    }

    /// Starts again at t=0: a genuinely different source on this output.
    pub fn restart(&mut self, content: ContentTimeline, now: Duration) {
        self.clock.restart(now);
        self.content = content;
        self.shown = None;
        self.refresh = true;
    }

    /// The output changed (mode, scale, transform) or must be drawn again for
    /// another reason. Asks for one fresh frame.
    pub fn invalidate(&mut self) {
        self.refresh = true;
    }

    /// Turns a reliable reduced-motion signal on or off.
    pub fn set_reduced_motion(&mut self, on: bool, now: Duration) {
        if on != self.reduced_motion {
            self.reduced_motion = on;
            self.refresh = true;
            self.sync_clock(now);
        }
    }

    /// Sets or clears a hold. When the last hold clears, any unanswered frame
    /// request is forgotten and one fresh frame is asked for. An output that
    /// was hidden stays hidden until a probe is answered in time.
    pub fn set_hold(&mut self, hold: Hold, on: bool, now: Duration) {
        let before = self.holds;
        if on {
            self.holds |= hold.bit();
        } else {
            self.holds &= !hold.bit();
        }
        if before != 0 && self.holds == 0 {
            self.pending = None;
            self.last_probe = None;
            self.refresh = true;
        }
        self.sync_clock(now);
    }

    /// Whether `hold` is set.
    pub fn is_held(&self, hold: Hold) -> bool {
        self.holds & hold.bit() != 0
    }

    /// The holds that are set.
    pub fn holds(&self) -> impl Iterator<Item = Hold> + '_ {
        Hold::ALL.into_iter().filter(|hold| self.is_held(*hold))
    }

    /// The compositor answered the frame request `token` at `now`. An answer
    /// to an earlier request is ignored.
    pub fn frame_done(&mut self, token: FrameToken, now: Duration) {
        let Some(pending) = self.pending.filter(|pending| pending.token == token) else {
            return;
        };
        self.pending = None;
        let prompt = now.saturating_sub(pending.committed_at) <= self.hidden_after;
        if self.hidden {
            if prompt {
                self.hidden = false;
                self.sync_clock(now);
            }
        } else if !prompt {
            self.hide(pending.committed_at.saturating_add(self.hidden_after));
        }
    }

    /// The frame for `token` could not be rendered or presented, so no answer
    /// will come. The content is not presented again until it changes or
    /// [`FrameScheduler::invalidate`] asks for a fresh frame.
    pub fn frame_failed(&mut self, token: FrameToken) {
        if self.pending.is_some_and(|pending| pending.token == token) {
            self.pending = None;
            self.counters.failed_frames += 1;
        }
    }

    /// Decides what the output does at `now`.
    pub fn poll(&mut self, now: Duration) -> Decision {
        if self.holds != 0 {
            return idle(None);
        }
        if let Some(pending) = self.pending {
            let deadline = pending.committed_at.saturating_add(self.hidden_after);
            if !self.hidden && now > deadline {
                self.hide(deadline);
            }
            let wake = (!self.hidden).then(|| self.hidden_deadline(pending.committed_at));
            return idle(wake);
        }
        if self.hidden {
            // Probes are at least the hidden threshold apart, so a failed
            // probe cannot turn into a busy loop.
            let next_probe = self
                .last_probe
                .map(|last| last.saturating_add(self.hidden_after));
            if let Some(next) = next_probe.filter(|&next| now < next) {
                return idle(Some(next));
            }
            let token = self.commit(now);
            self.last_probe = Some(now);
            self.counters.probes += 1;
            return Decision {
                action: Action::Probe { token },
                wake: None,
            };
        }

        let poster = self.reduced_motion;
        let target = if poster {
            SceneTime::ZERO
        } else {
            self.clock.time(now)
        };
        let due = if poster || !self.clock.is_advancing() {
            None
        } else {
            self.shown.and_then(|shown| self.content.next_change(shown))
        };
        if let Some(due) = due.filter(|_| !self.refresh)
            && self.scheduled != Some(due)
        {
            self.scheduled = Some(due);
            self.counters.scheduled_frames += 1;
        }
        let content_due = due.filter(|&due| target >= due);
        let ready_at = self
            .last_present
            .map(|last| last.saturating_add(self.cap.interval()));

        if !self.refresh && content_due.is_none() {
            let wake = due.map(|due| {
                let at = now.saturating_add(self.wall(due.as_nanos() - target.as_nanos()));
                ready_at.map_or(at, |ready| at.max(ready))
            });
            return idle(wake);
        }
        if let Some(ready) = ready_at.filter(|&ready| now < ready) {
            return idle(Some(ready));
        }

        let time = if poster {
            SceneTime::ZERO
        } else {
            self.clock.present(now)
        };
        let token = self.commit(now);
        self.last_present = Some(now);
        self.shown = Some(time);
        let due_frame = !self.refresh;
        if due_frame {
            self.counters.due_frames += 1;
            if let Some(due) = content_due {
                // The frame was due when its content changed or, if later,
                // when the frame cap allowed it.
                let changed = now.saturating_sub(self.wall_floor(time.as_nanos() - due.as_nanos()));
                let due_at = ready_at.map_or(changed, |ready| changed.max(ready));
                let lateness = now.saturating_sub(due_at);
                self.counters.max_lateness = self.counters.max_lateness.max(lateness);
                if lateness > self.cap.interval() {
                    self.counters.missed_deadlines += 1;
                }
            }
        } else {
            self.counters.refresh_frames += 1;
        }
        self.refresh = false;
        Decision {
            action: Action::Present {
                time,
                token,
                due: due_frame,
            },
            // Poll again if the answer is late, to detect a hidden output.
            wake: Some(self.hidden_deadline(now)),
        }
    }

    /// The first instant at which an unanswered request committed at
    /// `committed_at` marks the output hidden.
    fn hidden_deadline(&self, committed_at: Duration) -> Duration {
        committed_at
            .saturating_add(self.hidden_after)
            .saturating_add(Duration::from_nanos(1))
    }

    fn commit(&mut self, now: Duration) -> FrameToken {
        let token = FrameToken(self.next_token);
        self.next_token += 1;
        self.pending = Some(Pending {
            token,
            committed_at: now,
        });
        token
    }

    fn hide(&mut self, at: Duration) {
        self.hidden = true;
        self.counters.hidden_transitions += 1;
        self.sync_clock(at);
    }

    /// Stops the clock while any reason to freeze time holds, and lets it run
    /// again when none does.
    fn sync_clock(&mut self, now: Duration) {
        let frozen = self.holds != 0 || self.hidden || self.reduced_motion;
        if frozen && !self.clock.is_suspended() {
            self.clock.suspend(now);
        } else if !frozen && self.clock.is_suspended() {
            self.clock.unsuspend(now);
        }
    }

    /// Wall time for `scene_nanos` of scene time at the clock's speed, rounded
    /// up, so the scene time has advanced by at least that much afterwards.
    fn wall(&self, scene_nanos: u64) -> Duration {
        let quarters = u128::from(self.clock.speed().quarters());
        let nanos = (u128::from(scene_nanos) * 4).div_ceil(quarters);
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }

    fn wall_floor(&self, scene_nanos: u64) -> Duration {
        let quarters = u128::from(self.clock.speed().quarters());
        let nanos = u128::from(scene_nanos) * 4 / quarters;
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }
}

fn idle(wake: Option<Duration>) -> Decision {
    Decision {
        action: Action::Idle,
        wake,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scene_core::manifest::Direction;

    fn cycle(first: u8, last: u8, step_ms: u32, interpolation: Interpolation) -> Cycle {
        Cycle {
            first,
            last,
            step_ms,
            direction: Direction::Forward,
            interpolation,
        }
    }

    #[test]
    fn only_the_five_caps_exist_and_thirty_is_the_default() {
        let valid: Vec<u32> = (0..=120)
            .filter_map(FrameCap::from_fps)
            .map(FrameCap::fps)
            .collect();
        assert_eq!(valid, [5, 10, 15, 30, 60]);
        assert_eq!(FrameCap::default(), FrameCap::Fps30);
        assert_eq!(FrameCap::Fps30.interval(), Duration::from_nanos(33_333_334));
    }

    #[test]
    fn stepped_cycles_change_at_their_boundaries() {
        let cycles = [
            cycle(0, 3, 400, Interpolation::Step),
            cycle(4, 7, 300, Interpolation::Step),
        ];
        let content = ContentTimeline::new(&cycles, []);
        let next = |ms| content.next_change(SceneTime::from_millis(ms)).unwrap();
        assert_eq!(next(0), SceneTime::from_millis(300));
        assert_eq!(next(300), SceneTime::from_millis(400));
        assert_eq!(next(400), SceneTime::from_millis(600));
        assert_eq!(next(1199), SceneTime::from_millis(1200));
    }

    #[test]
    fn single_entry_cycles_and_single_frame_apngs_never_change() {
        let cycles = [cycle(5, 5, 100, Interpolation::Smooth)];
        let still = ApngTimeline::new(&[(1, 10)], 0);
        let content = ContentTimeline::new(&cycles, [&still]);
        assert!(content.is_static());
        assert_eq!(content.next_change(SceneTime::ZERO), None);
    }

    #[test]
    fn apng_frames_change_at_their_boundaries_until_the_end() {
        // 100 ms, then 200 ms, played twice.
        let apng = ApngTimeline::new(&[(1, 10), (1, 5)], 2);
        let content = ContentTimeline::new([], [&apng]);
        let next = |ms| content.next_change(SceneTime::from_millis(ms));
        assert_eq!(next(0), Some(SceneTime::from_millis(100)));
        assert_eq!(next(100), Some(SceneTime::from_millis(300)));
        assert_eq!(next(300), Some(SceneTime::from_millis(400)));
        // The last frame of the last play holds from 400 ms on.
        assert_eq!(next(400), None);
        assert_eq!(next(900), None);
    }

    fn hidden_scheduler() -> (FrameScheduler, Duration) {
        let content = ContentTimeline::new(&[cycle(0, 3, 400, Interpolation::Smooth)], []);
        let mut scheduler = FrameScheduler::new(
            content,
            PlaybackMode::Playing,
            Speed::NORMAL,
            FrameCap::Fps30,
            Duration::ZERO,
        );
        let Action::Present { token, .. } = scheduler.poll(Duration::ZERO).action else {
            panic!("first frame");
        };
        // The answer comes late, as for a locked session.
        let now = Duration::from_millis(995);
        scheduler.frame_done(token, now);
        assert!(scheduler.is_hidden());
        (scheduler, now)
    }

    #[test]
    fn failed_probes_are_spaced_by_the_hidden_threshold() {
        let (mut scheduler, mut now) = hidden_scheduler();
        let mut probes = Vec::new();
        for _ in 0..1_000 {
            let decision = scheduler.poll(now);
            if let Action::Probe { token } = decision.action {
                probes.push(now);
                scheduler.frame_failed(token);
            }
            // Poll again at once, as a careless event loop might.
            now += Duration::from_millis(1);
        }
        assert!(probes.len() >= 3);
        for pair in probes.windows(2) {
            assert!(pair[1] - pair[0] >= HIDDEN_AFTER);
        }
    }

    #[test]
    fn an_unbounded_hidden_threshold_never_overflows() {
        let content = ContentTimeline::new(&[cycle(0, 3, 400, Interpolation::Smooth)], []);
        let mut scheduler = FrameScheduler::new(
            content,
            PlaybackMode::Playing,
            Speed::NORMAL,
            FrameCap::Fps30,
            Duration::from_secs(5),
        )
        .with_hidden_after(Duration::MAX);
        let decision = scheduler.poll(Duration::from_secs(5));
        assert_eq!(decision.wake, Some(Duration::MAX));
        assert_eq!(scheduler.poll(Duration::from_secs(6)).action, Action::Idle);
        assert!(!scheduler.is_hidden());
    }

    #[test]
    fn an_answer_to_an_old_request_is_ignored() {
        let content = ContentTimeline::new(&[cycle(0, 3, 400, Interpolation::Step)], []);
        let start = Duration::ZERO;
        let mut scheduler = FrameScheduler::new(
            content,
            PlaybackMode::Playing,
            Speed::NORMAL,
            FrameCap::Fps30,
            start,
        );
        let Action::Present { token: first, .. } = scheduler.poll(start).action else {
            panic!("first frame");
        };
        scheduler.set_hold(Hold::Unmapped, true, start);
        scheduler.set_hold(Hold::Unmapped, false, start);
        let later = Duration::from_millis(40);
        let Action::Present { token: second, .. } = scheduler.poll(later).action else {
            panic!("fresh frame after the hold");
        };
        scheduler.frame_done(first, later);
        assert_eq!(scheduler.pending_frames(), 1);
        scheduler.frame_done(second, later);
        assert_eq!(scheduler.pending_frames(), 0);
    }
}
