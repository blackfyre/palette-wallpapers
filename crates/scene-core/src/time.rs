//! Effective scene time for one output (handover FR-03, G3).
//!
//! [`SceneClock`] never reads a clock itself. The caller passes `now`, a
//! [`Duration`] since any fixed origin of a monotonic clock (for example
//! `Instant::now() - origin`). A `now` earlier than a previous call is treated
//! as no elapsed time, so effective time never moves backwards, and wall-clock
//! changes cannot reach it.

use std::time::Duration;

/// Effective scene time in nanoseconds: elapsed animation time after pause,
/// suspension and speed adjustment. `u64` nanoseconds cover more than 500 years.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SceneTime(u64);

impl SceneTime {
    /// Phase zero: the poster.
    pub const ZERO: SceneTime = SceneTime(0);

    /// From nanoseconds.
    pub const fn from_nanos(nanos: u64) -> SceneTime {
        SceneTime(nanos)
    }

    /// From milliseconds, saturating.
    pub const fn from_millis(millis: u64) -> SceneTime {
        SceneTime(millis.saturating_mul(1_000_000))
    }

    /// Nanoseconds.
    pub const fn as_nanos(self) -> u64 {
        self.0
    }

    /// Whole milliseconds, rounded down.
    pub const fn as_millis(self) -> u64 {
        self.0 / 1_000_000
    }
}

/// Playback speed: 0.25× to 4× in 0.25× increments (handover FR-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Speed(u8);

impl Default for Speed {
    fn default() -> Self {
        Speed::NORMAL
    }
}

impl Speed {
    /// 1×, the default.
    pub const NORMAL: Speed = Speed(4);

    /// A speed of `quarters` × 0.25. Accepts 1 to 16.
    pub const fn from_quarters(quarters: u8) -> Option<Speed> {
        if quarters >= 1 && quarters <= 16 {
            Some(Speed(quarters))
        } else {
            None
        }
    }

    /// A speed given as a factor such as 1.5. Rejects anything that is not an
    /// exact multiple of 0.25 between 0.25 and 4.
    pub fn from_factor(factor: f64) -> Option<Speed> {
        let quarters = factor * 4.0;
        // Multiples of 0.25 are exact in binary floating point.
        if !quarters.is_finite() || quarters.fract() != 0.0 || !(1.0..=16.0).contains(&quarters) {
            return None;
        }
        // In range 1..=16 and integral, so the cast is exact.
        Speed::from_quarters(quarters as u8)
    }

    /// The speed in quarters: 4 means 1×.
    pub const fn quarters(self) -> u8 {
        self.0
    }

    /// The speed as a factor.
    pub fn factor(self) -> f64 {
        f64::from(self.0) / 4.0
    }
}

/// User playback mode (handover FR-03). Suspension is separate and never
/// changes the mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaybackMode {
    /// Time advances.
    Playing,
    /// Time is frozen at the last presented value.
    Paused,
    /// The t=0 poster is shown and time does not advance.
    Static,
}

/// The effective-time clock of one output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneClock {
    mode: PlaybackMode,
    speed: Speed,
    suspended: bool,
    /// Effective time at `anchor_now`, or the frozen time when not advancing.
    anchor_time: u64,
    /// Monotonic instant of the anchor; latest `now` seen while advancing.
    anchor_now: Duration,
    /// The last time returned by [`SceneClock::present`] since the anchor.
    presented: Option<u64>,
}

impl SceneClock {
    /// A clock for a newly assigned source, after a reconnect or after a
    /// service restart: it starts at t=0 in `mode`. A persisted paused mode
    /// therefore shows t=0 until resumed.
    pub fn new(mode: PlaybackMode, speed: Speed, now: Duration) -> SceneClock {
        SceneClock {
            mode,
            speed,
            suspended: false,
            anchor_time: 0,
            anchor_now: now,
            presented: None,
        }
    }

    /// The user playback mode.
    pub fn mode(&self) -> PlaybackMode {
        self.mode
    }

    /// The speed.
    pub fn speed(&self) -> Speed {
        self.speed
    }

    /// Whether the clock is suspended (sleep, lock or reliable visibility pause).
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// Whether time advances: playing and not suspended. A scheduler stops
    /// scheduling frames when this is false.
    pub fn is_advancing(&self) -> bool {
        self.mode == PlaybackMode::Playing && !self.suspended
    }

    /// Effective scene time at `now`.
    pub fn time(&self, now: Duration) -> SceneTime {
        if !self.is_advancing() {
            return SceneTime(self.anchor_time);
        }
        let elapsed = now.saturating_sub(self.anchor_now).as_nanos();
        let scaled = elapsed.saturating_mul(u128::from(self.speed.0)) / 4;
        let advanced = u64::try_from(scaled).unwrap_or(u64::MAX);
        SceneTime(self.anchor_time.saturating_add(advanced))
    }

    /// The time to present at `now`, recorded as the last presented time. It
    /// never decreases, even if `now` does.
    pub fn present(&mut self, now: Duration) -> SceneTime {
        let time = self.time(now).0.max(self.presented.unwrap_or(0));
        self.presented = Some(time);
        SceneTime(time)
    }

    /// Re-anchors at `now`, keeping the current phase.
    fn freeze(&mut self, now: Duration) {
        let time = self.time(now).0;
        self.anchor_time = time;
        self.anchor_now = self.anchor_now.max(now);
        self.presented = None;
    }

    /// Stops time at the last presented animation time, or at the time for
    /// `now` when nothing has been presented since the last anchor.
    fn stop_at_presented(&mut self, now: Duration) {
        let presented = self.presented.filter(|&time| time >= self.anchor_time);
        self.freeze(now);
        if let Some(time) = presented {
            self.anchor_time = time;
        }
    }

    /// Applies a playback mode and speed. Applying the current values again is
    /// idempotent and never resets the clock.
    ///
    /// - A speed change keeps the phase at `now` and alters only the rate after it.
    /// - Playing → paused freezes the last presented time (see
    ///   [`SceneClock::present`]); paused → playing resumes from the frozen
    ///   time without a jump.
    /// - Any mode → static resets to the t=0 poster; static → playing or
    ///   paused starts at t=0.
    pub fn apply(&mut self, mode: PlaybackMode, speed: Speed, now: Duration) {
        if mode == self.mode && speed == self.speed {
            return;
        }
        if mode == PlaybackMode::Paused && self.mode == PlaybackMode::Playing {
            self.stop_at_presented(now);
        } else {
            self.freeze(now);
        }
        self.speed = speed;
        if mode == self.mode {
            return;
        }
        if mode == PlaybackMode::Static || self.mode == PlaybackMode::Static {
            self.anchor_time = 0;
        }
        self.mode = mode;
    }

    /// Sets the playback mode, keeping the speed.
    pub fn set_mode(&mut self, mode: PlaybackMode, now: Duration) {
        self.apply(mode, self.speed, now);
    }

    /// Sets the speed, keeping the mode.
    pub fn set_speed(&mut self, speed: Speed, now: Duration) {
        self.apply(self.mode, speed, now);
    }

    /// Freezes time for suspend, sleep, lock or a reliable visibility pause.
    /// The playback mode is unchanged and no time accumulates until
    /// [`SceneClock::unsuspend`].
    pub fn suspend(&mut self, now: Duration) {
        if !self.suspended {
            if self.is_advancing() {
                self.stop_at_presented(now);
            }
            self.suspended = true;
        }
    }

    /// Ends a suspension and continues from the frozen phase.
    pub fn unsuspend(&mut self, now: Duration) {
        if self.suspended {
            self.suspended = false;
            self.anchor_now = self.anchor_now.max(now);
        }
    }

    /// Starts again at t=0 in the current mode: a genuinely different source.
    pub fn restart(&mut self, now: Duration) {
        self.anchor_time = 0;
        self.anchor_now = self.anchor_now.max(now);
        self.presented = None;
    }
}
