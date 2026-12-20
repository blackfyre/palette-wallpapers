//! Per-target Apply draft (FR-02 "Staged atomic Apply", handover §2.4).
//!
//! The detail pane's scaling and playback controls are a draft for the selected target. Apply
//! sends one call with the wallpaper and a patch of the edited fields only; with no edited
//! field the patch is absent, so only the source changes. A dirty draft is discarded on target
//! change only after the user confirms. A second Apply while one is in flight is refused.

use ipc_contract::ids::WallpaperId;
use ipc_contract::responses::Wallpaper;
use ipc_contract::values::{Availability, PlaybackMode, ProfilePatch, Scaling, Target};

/// One Apply call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyCall {
    /// Target.
    pub target: Target,
    /// Wallpaper to assign.
    pub wallpaper: WallpaperId,
    /// Edited fields; `None` changes only the source.
    pub patch: Option<ProfilePatch>,
}

/// Outcome of a target change request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetChange {
    /// No unsaved edits: the target changed.
    Changed,
    /// Unsaved edits: ask the user, then call [`Draft::confirm_target_change`] or
    /// [`Draft::cancel_target_change`].
    NeedsConfirmation(Target),
}

/// Draft state.
#[derive(Clone, Debug)]
pub struct Draft {
    target: Target,
    scaling: Option<Scaling>,
    mode: Option<PlaybackMode>,
    asked: Option<Target>,
    submitting: bool,
}

impl Draft {
    /// An empty draft for `target`.
    #[must_use]
    pub fn new(target: Target) -> Self {
        Self {
            target,
            scaling: None,
            mode: None,
            asked: None,
            submitting: false,
        }
    }

    /// The draft's target.
    #[must_use]
    pub fn target(&self) -> &Target {
        &self.target
    }

    /// Edited scaling, if any.
    #[must_use]
    pub fn scaling(&self) -> Option<Scaling> {
        self.scaling
    }

    /// Edited playback mode, if any.
    #[must_use]
    pub fn mode(&self) -> Option<PlaybackMode> {
        self.mode
    }

    /// Edits scaling. Choosing a value is an explicit edit even if it equals the current
    /// effective value (handover §2.4).
    pub fn set_scaling(&mut self, scaling: Scaling) {
        self.scaling = Some(scaling);
    }

    /// Edits the playback mode.
    pub fn set_mode(&mut self, mode: PlaybackMode) {
        self.mode = Some(mode);
    }

    /// Whether any field is edited.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.scaling.is_some() || self.mode.is_some()
    }

    /// Whether an Apply is in flight.
    #[must_use]
    pub fn is_submitting(&self) -> bool {
        self.submitting
    }

    /// The target awaiting confirmation, if any.
    #[must_use]
    pub fn pending_target_change(&self) -> Option<&Target> {
        self.asked.as_ref()
    }

    /// Requests a target change.
    pub fn request_target_change(&mut self, target: Target) -> TargetChange {
        if target == self.target {
            return TargetChange::Changed;
        }
        if self.is_dirty() {
            self.asked = Some(target.clone());
            return TargetChange::NeedsConfirmation(target);
        }
        *self = Self::new(target);
        TargetChange::Changed
    }

    /// The user confirmed discarding the draft. Returns the new target.
    pub fn confirm_target_change(&mut self) -> Option<Target> {
        let target = self.asked.take()?;
        *self = Self::new(target.clone());
        Some(target)
    }

    /// The user kept the draft.
    pub fn cancel_target_change(&mut self) {
        self.asked = None;
    }

    /// Discards the edits, for example when the selection changes to another wallpaper.
    pub fn reset(&mut self) {
        let target = self.target.clone();
        *self = Self::new(target);
    }

    /// Whether Apply is offered for an entry with `availability`: only an available entry,
    /// while connected, with no other action pending on the target and no Apply in flight.
    #[must_use]
    pub fn can_apply(&self, availability: Availability, connected: bool, pending: bool) -> bool {
        availability == Availability::Available && connected && !pending && !self.submitting
    }

    /// Whether Apply of `entry` is blocked because the desktop cannot play animated
    /// wallpapers yet (`gpu_animation` false, G1 not passed). Stills are applied natively.
    #[must_use]
    pub fn blocked_by_desktop(entry: &Wallpaper, gpu_animation: bool) -> bool {
        !gpu_animation && crate::preview::has_animation(entry)
    }

    /// Starts an Apply of `wallpaper`. Returns `None` while one is in flight (double
    /// submission guard).
    pub fn submit(&mut self, wallpaper: WallpaperId) -> Option<ApplyCall> {
        if self.submitting {
            return None;
        }
        self.submitting = true;
        Some(ApplyCall {
            target: self.target.clone(),
            wallpaper,
            patch: ProfilePatch::new(self.mode, None, None, self.scaling),
        })
    }

    /// The Apply finished. On success the draft is cleared, because the edited fields are now
    /// confirmed; on failure the draft stays for another attempt.
    pub fn finish(&mut self, success: bool) {
        self.submitting = false;
        if success {
            self.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{DISPLAY_B, HARBOUR, oid, wid};

    #[test]
    fn apply_is_offered_only_for_available_entries_when_idle() {
        let mut d = Draft::new(Target::Default);
        assert!(d.can_apply(Availability::Available, true, false));
        for unusable in [
            Availability::Missing,
            Availability::Invalid,
            Availability::ResourceUnavailable,
        ] {
            assert!(!d.can_apply(unusable, true, false));
        }
        assert!(!d.can_apply(Availability::Available, false, false));
        assert!(!d.can_apply(Availability::Available, true, true));
        d.submit(wid(HARBOUR));
        assert!(!d.can_apply(Availability::Available, true, false));
    }

    #[test]
    fn animated_entries_are_blocked_only_while_desktop_animation_is_unavailable() {
        let animated = crate::fixtures::wallpaper(HARBOUR, "Harbour");
        let mut still = crate::fixtures::wallpaper(HARBOUR, "Still");
        still.asset_types = vec![ipc_contract::values::AssetType::Image];
        assert!(Draft::blocked_by_desktop(&animated, false));
        assert!(!Draft::blocked_by_desktop(&animated, true));
        assert!(!Draft::blocked_by_desktop(&still, false));
    }

    #[test]
    fn apply_without_edits_changes_only_the_source() {
        let mut d = Draft::new(Target::Default);
        let call = d.submit(wid(HARBOUR)).unwrap();
        assert_eq!(call.patch, None);
        assert_eq!(call.target, Target::Default);
    }

    #[test]
    fn apply_with_edited_scaling_sends_only_scaling() {
        let mut d = Draft::new(Target::Default);
        d.set_scaling(Scaling::Fit);
        let patch = d.submit(wid(HARBOUR)).unwrap().patch.unwrap();
        assert_eq!(patch.scaling(), Some(Scaling::Fit));
        assert_eq!(
            (patch.mode(), patch.speed_milli(), patch.fps()),
            (None, None, None)
        );
    }

    #[test]
    fn double_submission_sends_once() {
        let mut d = Draft::new(Target::Default);
        assert!(d.submit(wid(HARBOUR)).is_some());
        assert!(d.submit(wid(HARBOUR)).is_none());
        d.finish(false);
        assert!(d.submit(wid(HARBOUR)).is_some());
    }

    #[test]
    fn dirty_draft_asks_before_target_change() {
        let b = Target::Display(oid(DISPLAY_B));
        let mut d = Draft::new(Target::Default);
        d.set_mode(PlaybackMode::Static);
        assert_eq!(
            d.request_target_change(b.clone()),
            TargetChange::NeedsConfirmation(b.clone())
        );
        assert_eq!(d.target(), &Target::Default);
        d.cancel_target_change();
        assert!(d.is_dirty());
        d.request_target_change(b.clone());
        assert_eq!(d.confirm_target_change(), Some(b.clone()));
        assert_eq!(d.target(), &b);
        assert!(!d.is_dirty());
    }

    #[test]
    fn clean_draft_changes_target_immediately() {
        let b = Target::Display(oid(DISPLAY_B));
        let mut d = Draft::new(Target::Default);
        assert_eq!(d.request_target_change(b.clone()), TargetChange::Changed);
        assert_eq!(d.target(), &b);
    }

    #[test]
    fn success_clears_edits_failure_keeps_them() {
        let mut d = Draft::new(Target::Default);
        d.set_scaling(Scaling::Centre);
        d.submit(wid(HARBOUR));
        d.finish(false);
        assert!(d.is_dirty());
        d.submit(wid(HARBOUR));
        d.finish(true);
        assert!(!d.is_dirty());
    }
}
