//! Removal confirmation (FR-02 Remove, handover §2.4 "Remove assigned asset").
//!
//! The confirmation names every assignment that references the wallpaper explicitly: the
//! default source and each display's source override, connected or retained. Those fall back
//! to the COSMIC background. Displays that only inherit follow the default. The confirmation
//! keeps the revision it was built from; Remove sends that revision, and a Conflict leads to a
//! refreshed confirmation with the current assignments.

use ipc_contract::ids::WallpaperId;
use ipc_contract::responses::Status;
use ipc_contract::values::{Revision, Source};

use crate::targets;

/// A confirmation to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmation {
    /// Wallpaper to remove.
    pub wallpaper: WallpaperId,
    /// Revision the confirmation was built from.
    pub revision: Revision,
    /// Assignments that will use the COSMIC background, as labels.
    pub affected: Vec<String>,
    /// Full confirmation text.
    pub text: String,
}

/// Labels of the assignments that reference `id` explicitly.
#[must_use]
pub fn affected(status: &Status, id: &WallpaperId) -> Vec<String> {
    let managed = Source::Managed(id.clone());
    let mut labels = Vec::new();
    if status.default_profile.source == managed {
        labels.push(targets::DEFAULT_LABEL.to_owned());
    }
    for output in &status.outputs {
        if output.overrides.source.as_ref() == Some(&managed) {
            let mut label = targets::display_label(output);
            if !output.connected {
                label.push_str(", disconnected");
            }
            labels.push(label);
        }
    }
    labels
}

/// Builds the confirmation for `id` titled `title` from the current status.
#[must_use]
pub fn confirm(status: &Status, id: &WallpaperId, title: &str) -> Confirmation {
    let affected = affected(status, id);
    let text = if affected.is_empty() {
        format!("Remove “{title}” from the library? The original files are not changed.")
    } else {
        format!(
            "Remove “{title}” from the library? These assignments will use the COSMIC background: {}. The original files are not changed.",
            affected.join("; ")
        )
    };
    Confirmation {
        wallpaper: id.clone(),
        revision: status.revision.clone(),
        affected,
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{EPOCH_A, FOREST, HARBOUR, status, wid};

    #[test]
    fn active_entry_names_default_and_display_b() {
        let mut s = status(EPOCH_A, 3);
        s.default_profile.source = Source::Managed(wid(HARBOUR));
        s.outputs[1].overrides.source = Some(Source::Managed(wid(HARBOUR)));
        crate::fixtures::resolve(&mut s);
        let c = confirm(&s, &wid(HARBOUR), "Harbour at night");
        assert_eq!(c.affected, ["Default (all displays)", "HDMI-A-1 (Dell)"]);
        assert!(c.text.contains("will use the COSMIC background"));
        assert_eq!(c.revision.number, 3);
        // Display A inherits from the default and is not named separately.
        assert!(!c.text.contains("DP-1"));
    }

    #[test]
    fn retained_disconnected_override_is_named() {
        let mut s = status(EPOCH_A, 1);
        s.outputs[0].connected = false;
        s.outputs[0].overrides.source = Some(Source::Managed(wid(FOREST)));
        assert_eq!(affected(&s, &wid(FOREST)), ["DP-1 (Dell), disconnected"]);
    }

    #[test]
    fn conflict_rebuilds_with_current_assignments() {
        let mut s = status(EPOCH_A, 1);
        let first = confirm(&s, &wid(HARBOUR), "Harbour");
        assert!(first.affected.is_empty());
        // Another client assigned it meanwhile; Remove returned Conflict and the status was
        // refreshed.
        s.revision.number = 2;
        s.outputs[0].overrides.source = Some(Source::Managed(wid(HARBOUR)));
        let second = confirm(&s, &wid(HARBOUR), "Harbour");
        assert_eq!(second.affected, ["DP-1 (Dell)"]);
        assert_eq!(second.revision.number, 2);
    }
}
