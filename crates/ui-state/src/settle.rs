//! Settled slider values (FR-01: "update the service on a settled selection rather than
//! issuing an unbounded stream of calls").
//!
//! A pointer drag sends one value on release. Keyboard steps have no release event, so a
//! value also settles when no change arrives for a short idle period; the GUI schedules a
//! timer for each change and reports it back with the change's generation. A stale timer is
//! ignored, so ten quick changes followed by a release produce exactly one call.

use std::time::Duration;

/// Idle period after which an unreleased value counts as settled.
pub const SETTLE_AFTER: Duration = Duration::from_millis(400);

/// Speed slider positions: 0.25× to 4× in 0.25× steps (FR-03), as thousandths.
pub const SPEED_MIN: u32 = 250;
/// Highest speed in thousandths.
pub const SPEED_MAX: u32 = 4000;
/// Step in thousandths.
pub const SPEED_STEP: u32 = 250;

/// Visible speed value, for example `1×`, `0.25×`, `2.5×`.
#[must_use]
pub fn speed_label(speed_milli: u32) -> String {
    let whole = speed_milli / 1000;
    let frac = speed_milli % 1000;
    if frac == 0 {
        format!("{whole}×")
    } else {
        let digits = format!("{frac:03}");
        format!("{whole}.{}×", digits.trim_end_matches('0'))
    }
}

/// Snaps a raw slider value to the nearest permitted speed.
#[must_use]
pub fn snap_speed(raw: u32) -> u32 {
    let clamped = raw.clamp(SPEED_MIN, SPEED_MAX);
    (clamped + SPEED_STEP / 2) / SPEED_STEP * SPEED_STEP
}

/// One settling slider.
#[derive(Clone, Debug, Default)]
pub struct Settle {
    local: Option<u32>,
    generation: u64,
}

impl Settle {
    /// The value to show: the local value during interaction, otherwise the confirmed one.
    #[must_use]
    pub fn shown(&self, confirmed: u32) -> u32 {
        self.local.unwrap_or(confirmed)
    }

    /// Records a change. Returns the generation for the idle timer.
    pub fn change(&mut self, value: u32) -> u64 {
        self.local = Some(value);
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    /// Pointer released: the value to send, if it differs from the confirmed value.
    pub fn release(&mut self, confirmed: u32) -> Option<u32> {
        self.take(confirmed)
    }

    /// Idle timer fired for `generation`: the value to send if no later change arrived.
    pub fn idle(&mut self, generation: u64, confirmed: u32) -> Option<u32> {
        if generation != self.generation {
            return None;
        }
        self.take(confirmed)
    }

    /// Drops the local value, for example when the target changes or the call failed.
    pub fn reset(&mut self) {
        self.local = None;
        self.generation = self.generation.wrapping_add(1);
    }

    fn take(&mut self, confirmed: u32) -> Option<u32> {
        let value = self.local.take()?;
        // Invalidate any outstanding timer for the value just taken.
        self.generation = self.generation.wrapping_add(1);
        (value != confirmed).then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_across_ten_positions_sends_one_value() {
        let mut s = Settle::default();
        let mut sent = Vec::new();
        let mut timers = Vec::new();
        for step in 1..=10 {
            timers.push(s.change(1000 + step * 250));
        }
        sent.extend(s.release(1000));
        // Every timer scheduled during the drag fires after the release.
        for g in timers {
            sent.extend(s.idle(g, 1000));
        }
        assert_eq!(sent, vec![3500]);
    }

    #[test]
    fn keyboard_steps_settle_after_idle() {
        let mut s = Settle::default();
        let g1 = s.change(1250);
        let g2 = s.change(1500);
        assert_eq!(s.shown(1000), 1500);
        assert_eq!(s.idle(g1, 1000), None);
        assert_eq!(s.idle(g2, 1000), Some(1500));
        assert_eq!(s.shown(1000), 1000);
    }

    #[test]
    fn returning_to_confirmed_value_sends_nothing() {
        let mut s = Settle::default();
        s.change(2000);
        s.change(1000);
        assert_eq!(s.release(1000), None);
    }

    #[test]
    fn labels_and_snapping() {
        assert_eq!(speed_label(1000), "1×");
        assert_eq!(speed_label(250), "0.25×");
        assert_eq!(speed_label(2500), "2.5×");
        assert_eq!(speed_label(4000), "4×");
        assert_eq!(snap_speed(0), 250);
        assert_eq!(snap_speed(1120), 1000);
        assert_eq!(snap_speed(1130), 1250);
        assert_eq!(snap_speed(9999), 4000);
    }
}
