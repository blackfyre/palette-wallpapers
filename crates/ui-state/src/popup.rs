//! What the applet popup presents (FR-01), derived from the confirmed snapshot only.
//!
//! The popup reading order is fixed by the GUI: header, current wallpaper with play/pause,
//! display, animation speed, frame limit, recents, Manage wallpapers. This module decides the
//! content and the enabled state of each region, so the states are tested without a window.

use ipc_contract::ids::WallpaperId;
use ipc_contract::responses::{Status, Wallpaper};
use ipc_contract::values::{PlaybackMode, Source, Target};

use crate::errors;
use crate::pending::Pending;
use crate::preview;
use crate::snapshot::{Connection, Snapshot};
use crate::targets;

/// Title shown for a native source without a backend-supplied title (FR-01).
pub const NATIVE_TITLE: &str = "COSMIC background";

/// Note shown while desktop animation is unavailable (G1 has not passed; handover §6).
pub const DESKTOP_ANIMATION_UNAVAILABLE: &str =
    "Animated wallpapers cannot play on the desktop yet. Still images are applied natively.";

/// Note shown when editing the default while displays keep their own values (FR-01 wireframe).
pub const OVERRIDES_RETAINED: &str = "Individual display overrides retained";

/// Presented playback state of the current wallpaper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState {
    /// The native COSMIC background; animation controls are disabled.
    Native,
    /// Confirmed playing.
    Playing,
    /// Confirmed paused.
    Paused,
    /// Static mode: the poster at t=0.
    Static,
    /// A still image: it has nothing to animate, so playback controls do not apply.
    Still,
}

/// The play/pause icon button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayButton {
    /// Symbolic icon name.
    pub icon: &'static str,
    /// Accessible name and tooltip.
    pub label: String,
    /// The mode that activating the button requests.
    pub requests: PlaybackMode,
    /// Whether it can be activated now.
    pub enabled: bool,
}

/// One recent wallpaper button: an explicit application action (FR-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentButton {
    /// Wallpaper to apply.
    pub id: WallpaperId,
    /// Visible title.
    pub title: String,
    /// Accessible label and tooltip naming the wallpaper and the target.
    pub label: String,
}

/// The current wallpaper region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Current {
    /// Managed wallpaper, for the poster; `None` for native.
    pub wallpaper: Option<WallpaperId>,
    /// Visible title.
    pub title: String,
    /// Presented playback state.
    pub state: PlayState,
    /// State label, for example "Static".
    pub state_label: Option<&'static str>,
}

/// The whole popup content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PopupView {
    /// Inline unavailable message; the GUI pairs it with Retry.
    pub unavailable: Option<&'static str>,
    /// No confirmed snapshot yet: show a placeholder and disable dependent controls.
    pub loading: bool,
    /// Current wallpaper, when a snapshot exists.
    pub current: Option<Current>,
    /// Play/pause button, absent for native and static.
    pub play: Option<PlayButton>,
    /// Confirmed speed in thousandths.
    pub speed_milli: u32,
    /// Confirmed frame cap.
    pub fps: u32,
    /// Speed and frame-limit controls enabled.
    pub animation_controls: bool,
    /// Up to three recents, newest first; empty means the row is omitted.
    pub recents: Vec<RecentButton>,
    /// Recents and other assignments enabled.
    pub can_assign: bool,
    /// Note under the display selector.
    pub overrides_note: Option<&'static str>,
    /// Capability note.
    pub capability_note: Option<&'static str>,
    /// Reduced-motion note when the platform reports the preference as enabled.
    pub reduced_motion_note: Option<&'static str>,
}

/// Builds the popup content for `target`. `entry_of` returns the library entry when it is
/// listed; an unlisted current wallpaper is presented by its confirmed playback mode.
#[must_use]
pub fn build<'t>(
    snapshot: &Snapshot,
    target: &Target,
    pending: &Pending,
    entry_of: impl Fn(&WallpaperId) -> Option<&'t Wallpaper>,
) -> PopupView {
    let title_of = |id: &WallpaperId| entry_of(id).map(|w| w.title.as_str());
    let unavailable = match snapshot.connection() {
        Connection::Unavailable(reason) => Some(errors::unavailable(reason)),
        Connection::Connecting | Connection::Connected => None,
    };
    let Some(status) = snapshot.status() else {
        return PopupView {
            unavailable,
            loading: unavailable.is_none(),
            current: None,
            play: None,
            speed_milli: 1000,
            fps: 30,
            animation_controls: false,
            recents: Vec::new(),
            can_assign: false,
            overrides_note: None,
            capability_note: None,
            reduced_motion_note: None,
        };
    };
    let live = snapshot.can_mutate() && !pending.is_pending(target);
    let profile = targets::presented_profile(status, target).unwrap_or(&status.default_profile);
    let target_label = targets::target_label(Some(status), target);

    let (wallpaper, title) = match &profile.source {
        Source::Native => (None, NATIVE_TITLE.to_owned()),
        Source::Managed(id) => (
            Some(id.clone()),
            title_of(id).unwrap_or("Wallpaper").to_owned(),
        ),
    };
    let still = match &profile.source {
        Source::Managed(id) => entry_of(id).is_some_and(|w| !preview::has_animation(w)),
        Source::Native => false,
    };
    let state = match (&profile.source, profile.playback.mode) {
        (Source::Native, _) => PlayState::Native,
        (Source::Managed(_), _) if still => PlayState::Still,
        (Source::Managed(_), PlaybackMode::Playing) => PlayState::Playing,
        (Source::Managed(_), PlaybackMode::Paused) => PlayState::Paused,
        (Source::Managed(_), PlaybackMode::Static) => PlayState::Static,
    };
    let play = match state {
        PlayState::Playing => Some(PlayButton {
            icon: "media-playback-pause-symbolic",
            label: format!("Pause animation on {target_label}"),
            requests: PlaybackMode::Paused,
            enabled: live,
        }),
        PlayState::Paused => Some(PlayButton {
            icon: "media-playback-start-symbolic",
            label: format!("Resume animation on {target_label}"),
            requests: PlaybackMode::Playing,
            enabled: live,
        }),
        PlayState::Native | PlayState::Static | PlayState::Still => None,
    };
    let recents = recents(status, &target_label, &title_of);
    PopupView {
        unavailable,
        loading: false,
        current: Some(Current {
            wallpaper,
            title,
            state,
            state_label: match state {
                PlayState::Static => Some("Static"),
                PlayState::Paused => Some("Paused"),
                PlayState::Native | PlayState::Playing | PlayState::Still => None,
            },
        }),
        play,
        speed_milli: profile.playback.speed_milli.get(),
        fps: profile.playback.fps.get(),
        animation_controls: live && matches!(state, PlayState::Playing | PlayState::Paused),
        recents,
        can_assign: live,
        overrides_note: (*target == Target::Default && targets::any_display_overrides(status))
            .then_some(OVERRIDES_RETAINED),
        capability_note: (!status.capabilities.gpu_animation)
            .then_some(DESKTOP_ANIMATION_UNAVAILABLE),
        reduced_motion_note: (status.reduced_motion_enabled == Some(true))
            .then_some("Reduced motion is on: wallpapers show a still poster."),
    }
}

fn recents<'t>(
    status: &Status,
    target_label: &str,
    title_of: &impl Fn(&WallpaperId) -> Option<&'t str>,
) -> Vec<RecentButton> {
    let mut seen: Vec<&WallpaperId> = Vec::new();
    status
        .recents
        .iter()
        .filter(|id| {
            let fresh = !seen.contains(id);
            seen.push(id);
            fresh
        })
        .take(3)
        .map(|id| {
            let title = title_of(id).unwrap_or("Wallpaper").to_owned();
            RecentButton {
                id: id.clone(),
                label: format!("Apply {title} to {target_label}"),
                title,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{DISPLAY_B, EPOCH_A, FOREST, HARBOUR, oid, status, wallpaper, wid};
    use crate::pending::Scope;
    use crate::snapshot::Unavailable;
    use ipc_contract::values::AssetType;

    /// Harbour is animated (indexed), Forest is a still image.
    static LIBRARY: std::sync::LazyLock<Vec<Wallpaper>> = std::sync::LazyLock::new(|| {
        let mut forest = wallpaper(FOREST, "Forest");
        forest.asset_types = vec![AssetType::Image];
        vec![wallpaper(HARBOUR, "Harbour at night"), forest]
    });

    fn titles(id: &WallpaperId) -> Option<&'static Wallpaper> {
        LIBRARY.iter().find(|w| &w.id == id)
    }

    fn connected() -> Snapshot {
        let mut s = Snapshot::default();
        s.accept(status(EPOCH_A, 1));
        s
    }

    #[test]
    fn loading_without_snapshot_disables_everything() {
        let v = build(
            &Snapshot::default(),
            &Target::Default,
            &Pending::default(),
            titles,
        );
        assert!(v.loading);
        assert!(v.current.is_none());
        assert!(!v.can_assign && !v.animation_controls);
    }

    #[test]
    fn native_default_shows_cosmic_background_and_disables_animation() {
        let v = build(&connected(), &Target::Default, &Pending::default(), titles);
        let c = v.current.unwrap();
        assert_eq!(c.title, "COSMIC background");
        assert_eq!(c.state, PlayState::Native);
        assert!(v.play.is_none());
        assert!(!v.animation_controls);
        assert!(v.can_assign);
    }

    #[test]
    fn empty_library_omits_recents_row() {
        let v = build(&connected(), &Target::Default, &Pending::default(), titles);
        assert!(v.recents.is_empty());
    }

    #[test]
    fn paused_shows_play_with_resume_label() {
        let mut st = status(EPOCH_A, 1);
        st.default_profile.source = Source::Managed(wid(HARBOUR));
        st.default_profile.playback.mode = PlaybackMode::Paused;
        let mut s = Snapshot::default();
        s.accept(st);
        let v = build(&s, &Target::Default, &Pending::default(), titles);
        let play = v.play.unwrap();
        assert_eq!(play.icon, "media-playback-start-symbolic");
        assert_eq!(play.label, "Resume animation on Default (all displays)");
        assert_eq!(play.requests, PlaybackMode::Playing);
        assert_eq!(v.current.unwrap().title, "Harbour at night");
        assert!(v.animation_controls);
    }

    #[test]
    fn still_image_has_no_playback_controls_whatever_its_mode() {
        let mut st = status(EPOCH_A, 1);
        st.default_profile.source = Source::Managed(wid(FOREST));
        st.default_profile.playback.mode = PlaybackMode::Playing;
        let mut s = Snapshot::default();
        s.accept(st);
        let v = build(&s, &Target::Default, &Pending::default(), titles);
        let current = v.current.unwrap();
        assert_eq!(current.state, PlayState::Still);
        assert_eq!(current.state_label, None);
        assert!(v.play.is_none());
        assert!(!v.animation_controls);
        assert!(v.can_assign);
    }

    #[test]
    fn unlisted_current_wallpaper_keeps_its_confirmed_mode() {
        let mut st = status(EPOCH_A, 1);
        st.default_profile.source = Source::Managed(wid(crate::fixtures::SNOW));
        st.default_profile.playback.mode = PlaybackMode::Playing;
        let mut s = Snapshot::default();
        s.accept(st);
        let v = build(&s, &Target::Default, &Pending::default(), titles);
        assert_eq!(v.current.unwrap().state, PlayState::Playing);
        assert!(v.animation_controls);
    }

    #[test]
    fn static_mode_shows_label_and_disables_animation_controls() {
        let mut st = status(EPOCH_A, 1);
        st.default_profile.source = Source::Managed(wid(HARBOUR));
        st.default_profile.playback.mode = PlaybackMode::Static;
        let mut s = Snapshot::default();
        s.accept(st);
        let v = build(&s, &Target::Default, &Pending::default(), titles);
        assert_eq!(v.current.unwrap().state_label, Some("Static"));
        assert!(v.play.is_none());
        assert!(!v.animation_controls);
    }

    #[test]
    fn recents_name_wallpaper_and_target() {
        let mut st = status(EPOCH_A, 1);
        st.recents = vec![wid(FOREST), wid(HARBOUR)];
        let mut s = Snapshot::default();
        s.accept(st);
        let b = Target::Display(oid(DISPLAY_B));
        let v = build(&s, &b, &Pending::default(), titles);
        assert_eq!(v.recents.len(), 2);
        assert_eq!(v.recents[0].label, "Apply Forest to HDMI-A-1 (Dell)");
        assert_eq!(v.recents[1].title, "Harbour at night");
    }

    #[test]
    fn unavailable_keeps_last_view_and_disables_actions() {
        let mut s = connected();
        s.lose(Unavailable::NotReachable);
        let v = build(&s, &Target::Default, &Pending::default(), titles);
        assert_eq!(v.unavailable, Some("The wallpaper service is not running."));
        assert!(v.current.is_some());
        assert!(!v.can_assign);
        // Never claims success: no enabled control.
        assert!(v.play.is_none_or(|p| !p.enabled));
    }

    #[test]
    fn pending_target_blocks_conflicting_actions_only_there() {
        let mut st = status(EPOCH_A, 1);
        st.default_profile.source = Source::Managed(wid(HARBOUR));
        let mut s = Snapshot::default();
        s.accept(st);
        let mut p = Pending::default();
        p.begin(Scope::Target(Target::Default));
        let v = build(&s, &Target::Default, &p, titles);
        assert!(!v.can_assign && !v.play.unwrap().enabled);
        let v = build(&s, &Target::Display(oid(DISPLAY_B)), &p, titles);
        assert!(v.can_assign);
    }

    #[test]
    fn capability_note_while_desktop_animation_unavailable() {
        let v = build(&connected(), &Target::Default, &Pending::default(), titles);
        assert_eq!(v.capability_note, Some(DESKTOP_ANIMATION_UNAVAILABLE));
    }
}
