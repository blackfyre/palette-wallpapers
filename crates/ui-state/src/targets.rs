//! The default/display target model shared by the applet and the library (FR-01, FR-02).
//!
//! The selected target is transient UI state and is never persisted (handover §4.4). Changing
//! it changes only what the UI presents. If the selected display disconnects, the selection
//! returns to the default target, and the display's stored overrides are left alone.

use ipc_contract::responses::{Output, Status};
use ipc_contract::values::{Overrides, Profile, Target};

/// Label of the default target in selectors.
pub const DEFAULT_LABEL: &str = "Default (all displays)";

/// One entry of a target selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetChoice {
    /// The target.
    pub target: Target,
    /// Visible label.
    pub label: String,
}

/// Human-readable display label: connector, then make and model when known. The serial is
/// never shown (handover §4.4).
#[must_use]
pub fn display_label(output: &Output) -> String {
    let hardware: Vec<&str> = [output.make.as_deref(), output.model.as_deref()]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
    if hardware.is_empty() {
        output.connector.clone()
    } else {
        format!("{} ({})", output.connector, hardware.join(" "))
    }
}

/// Label for any target, given the status that names its display.
#[must_use]
pub fn target_label(status: Option<&Status>, target: &Target) -> String {
    match target {
        Target::Default => DEFAULT_LABEL.to_owned(),
        Target::Display(id) => status
            .and_then(|s| s.outputs.iter().find(|o| &o.id == id))
            .map_or_else(|| "Disconnected display".to_owned(), display_label),
    }
}

/// Selector entries: the default target, then connected displays in service order.
#[must_use]
pub fn choices(status: &Status) -> Vec<TargetChoice> {
    std::iter::once(TargetChoice {
        target: Target::Default,
        label: DEFAULT_LABEL.to_owned(),
    })
    .chain(
        status
            .outputs
            .iter()
            .filter(|o| o.connected)
            .map(|o| TargetChoice {
                target: Target::Display(o.id.clone()),
                label: display_label(o),
            }),
    )
    .collect()
}

/// Retained profiles of known but disconnected displays (FR-02 settings view).
pub fn disconnected(status: &Status) -> impl Iterator<Item = &Output> {
    status.outputs.iter().filter(|o| !o.connected)
}

/// The output that a display target names, if the status lists it.
#[must_use]
pub fn output<'a>(status: &'a Status, target: &Target) -> Option<&'a Output> {
    match target {
        Target::Default => None,
        Target::Display(id) => status.outputs.iter().find(|o| &o.id == id),
    }
}

/// The profile to present for a target: the default profile for the default target, not an
/// arbitrary monitor's state (FR-01); the effective profile for a display.
#[must_use]
pub fn presented_profile<'a>(status: &'a Status, target: &Target) -> Option<&'a Profile> {
    match target {
        Target::Default => Some(&status.default_profile),
        Target::Display(_) => output(status, target).map(|o| &o.effective_profile),
    }
}

/// Explicit overrides of a display target; `None` for the default target.
#[must_use]
pub fn overrides<'a>(status: &'a Status, target: &Target) -> Option<&'a Overrides> {
    output(status, target).map(|o| &o.overrides)
}

/// Whether any display has an explicit override (shown as a note when editing the default).
#[must_use]
pub fn any_display_overrides(status: &Status) -> bool {
    status
        .outputs
        .iter()
        .any(|o| o.connected && !o.overrides.is_empty())
}

/// The selected target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    target: Target,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            target: Target::Default,
        }
    }
}

/// Result of reconciling the selection with a new status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reconciled {
    /// The selection is still valid.
    Kept,
    /// The selected display is gone or disconnected; the selection is now the default.
    FellBackToDefault,
}

impl Selection {
    /// Starts with a given target, for example the one passed by the applet.
    #[must_use]
    pub fn new(target: Target) -> Self {
        Self { target }
    }

    /// The selected target.
    #[must_use]
    pub fn target(&self) -> &Target {
        &self.target
    }

    /// Selects a target. Sends nothing to the service.
    pub fn select(&mut self, target: Target) {
        self.target = target;
    }

    /// Falls back to the default target if the selected display is no longer connected.
    pub fn reconcile(&mut self, status: &Status) -> Reconciled {
        let gone = match &self.target {
            Target::Default => false,
            Target::Display(_) => !output(status, &self.target).is_some_and(|o| o.connected),
        };
        if gone {
            self.target = Target::Default;
            Reconciled::FellBackToDefault
        } else {
            Reconciled::Kept
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{DISPLAY_A, DISPLAY_B, EPOCH_A, oid, status};
    use ipc_contract::values::{Fps, Scaling};

    #[test]
    fn choices_list_default_then_connected_displays() {
        let mut s = status(EPOCH_A, 1);
        s.outputs[1].connected = false;
        let c = choices(&s);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].target, Target::Default);
        assert_eq!(c[0].label, "Default (all displays)");
        assert_eq!(c[1].label, "DP-1 (Dell)");
        assert!(!c.iter().any(|c| c.label.contains("SERIAL")));
    }

    #[test]
    fn default_target_shows_default_profile_not_a_monitor() {
        let mut s = status(EPOCH_A, 1);
        s.outputs[0].overrides.scaling = Some(Scaling::Fit);
        crate::fixtures::resolve(&mut s);
        assert_eq!(
            presented_profile(&s, &Target::Default).unwrap().scaling,
            Scaling::Fill
        );
        let a = Target::Display(oid(DISPLAY_A));
        assert_eq!(presented_profile(&s, &a).unwrap().scaling, Scaling::Fit);
    }

    #[test]
    fn switching_target_changes_only_presentation() {
        let s = status(EPOCH_A, 1);
        let before = s.clone();
        let mut sel = Selection::default();
        sel.select(Target::Display(oid(DISPLAY_B)));
        assert_eq!(sel.reconcile(&s), Reconciled::Kept);
        assert_eq!(s, before);
    }

    #[test]
    fn unplugged_display_falls_back_and_keeps_overrides() {
        let mut s = status(EPOCH_A, 1);
        s.outputs[1].overrides.fps = Fps::new(10);
        let mut sel = Selection::new(Target::Display(oid(DISPLAY_B)));
        s.outputs[1].connected = false;
        assert_eq!(sel.reconcile(&s), Reconciled::FellBackToDefault);
        assert_eq!(sel.target(), &Target::Default);
        assert_eq!(s.outputs[1].overrides.fps, Fps::new(10));
        // A display missing from the status entirely also falls back.
        let mut sel = Selection::new(Target::Display(oid(DISPLAY_B)));
        s.outputs.truncate(1);
        assert_eq!(sel.reconcile(&s), Reconciled::FellBackToDefault);
    }
}
