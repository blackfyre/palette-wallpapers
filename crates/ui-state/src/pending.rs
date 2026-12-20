//! Per-target pending flags (FR-01 interaction states).
//!
//! While a change for a target is in flight, conflicting actions for that target are refused,
//! which also prevents double submission. A library-wide operation such as Remove blocks every
//! target. Confirmed values change only when the service acknowledges.

use std::collections::HashSet;

use ipc_contract::values::Target;

/// What an in-flight operation affects.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    /// One target.
    Target(Target),
    /// Every target (Remove, import commit).
    Library,
}

/// The set of in-flight operations.
#[derive(Clone, Debug, Default)]
pub struct Pending {
    scopes: HashSet<Scope>,
}

impl Pending {
    /// Marks an operation as started. Returns `false`, and changes nothing, when a conflicting
    /// operation is already in flight; the caller must then not send the call.
    pub fn begin(&mut self, scope: Scope) -> bool {
        if self.blocks(&scope) {
            return false;
        }
        self.scopes.insert(scope);
        true
    }

    /// Marks an operation as finished, whatever its outcome.
    pub fn end(&mut self, scope: &Scope) {
        self.scopes.remove(scope);
    }

    /// Clears every flag, for example when the connection is lost and replies will not come.
    pub fn clear(&mut self) {
        self.scopes.clear();
    }

    /// Whether an action on `target` must wait.
    #[must_use]
    pub fn is_pending(&self, target: &Target) -> bool {
        self.blocks(&Scope::Target(target.clone()))
    }

    /// Whether anything is in flight.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.scopes.is_empty()
    }

    fn blocks(&self, scope: &Scope) -> bool {
        self.scopes.contains(&Scope::Library)
            || match scope {
                Scope::Library => !self.scopes.is_empty(),
                Scope::Target(_) => self.scopes.contains(scope),
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{DISPLAY_B, oid};

    #[test]
    fn second_action_on_same_target_is_refused() {
        let mut p = Pending::default();
        assert!(p.begin(Scope::Target(Target::Default)));
        assert!(!p.begin(Scope::Target(Target::Default)));
        assert!(p.is_pending(&Target::Default));
        // Another target is independent.
        let b = Target::Display(oid(DISPLAY_B));
        assert!(!p.is_pending(&b));
        assert!(p.begin(Scope::Target(b.clone())));
        p.end(&Scope::Target(Target::Default));
        assert!(!p.is_pending(&Target::Default));
        assert!(p.is_pending(&b));
    }

    #[test]
    fn library_scope_blocks_everything_and_waits_for_targets() {
        let mut p = Pending::default();
        assert!(p.begin(Scope::Target(Target::Default)));
        assert!(!p.begin(Scope::Library));
        p.clear();
        assert!(p.begin(Scope::Library));
        assert!(p.is_pending(&Target::Default));
        assert!(!p.begin(Scope::Target(Target::Default)));
    }
}
