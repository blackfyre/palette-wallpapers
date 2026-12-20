//! Last confirmed service snapshot and connection state (handover §4.4, FR-01).
//!
//! The UI shows only what the service confirmed. A new epoch means the service restarted, so
//! every cache derived from the old epoch (gallery pages, posters, titles) is stale. A service
//! with another API major version is treated as unavailable, and no mutation is sent to it.

use ipc_contract::responses::Status;
use ipc_contract::values::Revision;

/// The API major version this client was built for.
pub const CLIENT_API_MAJOR: u32 = 1;

/// Why the service cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The service is not on the session bus, or a call failed at the transport level.
    NotReachable,
    /// The service speaks another API major version.
    IncompatibleVersion {
        /// The major version the service reported.
        service_major: u32,
    },
    /// The service returned a reply that breaks the contract.
    ContractViolation,
}

/// Connection state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    /// The first status request has not returned yet.
    Connecting,
    /// The last status request succeeded with a compatible major version.
    Connected,
    /// The service cannot be used.
    Unavailable(Unavailable),
}

/// What changed when a status was accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// First snapshot, or the service restarted: discard every cache of the old epoch.
    NewEpoch,
    /// Same epoch, newer revision: refresh revision-bound data such as gallery pages.
    NewRevision,
    /// Same revision as before.
    Unchanged,
    /// The service speaks another major version; the snapshot was discarded.
    Incompatible,
}

/// The last confirmed snapshot and the connection state.
#[derive(Clone, Debug)]
pub struct Snapshot {
    connection: Connection,
    status: Option<Status>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            connection: Connection::Connecting,
            status: None,
        }
    }
}

impl Snapshot {
    /// Accepts a status returned by GetStatus.
    pub fn accept(&mut self, status: Status) -> Accepted {
        if status.api_major != CLIENT_API_MAJOR {
            self.connection = Connection::Unavailable(Unavailable::IncompatibleVersion {
                service_major: status.api_major,
            });
            self.status = None;
            return Accepted::Incompatible;
        }
        let accepted = match &self.status {
            None => Accepted::NewEpoch,
            Some(old) if old.revision.epoch != status.revision.epoch => Accepted::NewEpoch,
            Some(old) if old.revision != status.revision => Accepted::NewRevision,
            Some(_) if self.connection != Connection::Connected => Accepted::NewRevision,
            Some(_) => Accepted::Unchanged,
        };
        self.connection = Connection::Connected;
        self.status = Some(status);
        accepted
    }

    /// Records that the service cannot be used. The last confirmed status stays visible,
    /// read-only, unless the reason makes it meaningless.
    pub fn lose(&mut self, reason: Unavailable) {
        if matches!(reason, Unavailable::IncompatibleVersion { .. }) {
            self.status = None;
        }
        self.connection = Connection::Unavailable(reason);
    }

    /// Marks a reconnect attempt (Retry, or the service reappearing on the bus).
    pub fn reconnecting(&mut self) {
        self.connection = Connection::Connecting;
    }

    /// Connection state.
    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Last confirmed status, if any.
    #[must_use]
    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    /// The revision to send as `expected_revision` with a mutation. `None` while the service
    /// cannot accept mutations: not connected, or no compatible snapshot yet.
    #[must_use]
    pub fn mutation_revision(&self) -> Option<&Revision> {
        match (&self.connection, &self.status) {
            (Connection::Connected, Some(status)) => Some(&status.revision),
            _ => None,
        }
    }

    /// Whether mutations may be sent.
    #[must_use]
    pub fn can_mutate(&self) -> bool {
        self.mutation_revision().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{EPOCH_A, EPOCH_B, status};

    #[test]
    fn first_status_is_a_new_epoch_and_enables_mutations() {
        let mut s = Snapshot::default();
        assert!(!s.can_mutate());
        assert_eq!(s.accept(status(EPOCH_A, 1)), Accepted::NewEpoch);
        assert_eq!(s.connection(), &Connection::Connected);
        assert_eq!(s.mutation_revision().unwrap().number, 1);
    }

    #[test]
    fn revision_and_epoch_changes_are_distinguished() {
        let mut s = Snapshot::default();
        s.accept(status(EPOCH_A, 1));
        assert_eq!(s.accept(status(EPOCH_A, 1)), Accepted::Unchanged);
        assert_eq!(s.accept(status(EPOCH_A, 2)), Accepted::NewRevision);
        assert_eq!(s.accept(status(EPOCH_B, 1)), Accepted::NewEpoch);
    }

    #[test]
    fn missed_signal_then_reconnect_discards_old_epoch() {
        let mut s = Snapshot::default();
        s.accept(status(EPOCH_A, 7));
        s.lose(Unavailable::NotReachable);
        // The old snapshot stays visible read-only, but no mutation may use it.
        assert!(s.status().is_some());
        assert!(!s.can_mutate());
        s.reconnecting();
        assert_eq!(s.accept(status(EPOCH_B, 1)), Accepted::NewEpoch);
        assert_eq!(s.status().unwrap().revision.number, 1);
    }

    #[test]
    fn same_revision_after_reconnect_still_refreshes() {
        let mut s = Snapshot::default();
        s.accept(status(EPOCH_A, 3));
        s.lose(Unavailable::NotReachable);
        assert_eq!(s.accept(status(EPOCH_A, 3)), Accepted::NewRevision);
    }

    #[test]
    fn major_mismatch_is_unavailable_and_blocks_mutations() {
        let mut s = Snapshot::default();
        s.accept(status(EPOCH_A, 1));
        let mut v2 = status(EPOCH_A, 2);
        v2.api_major = 2;
        assert_eq!(s.accept(v2), Accepted::Incompatible);
        assert_eq!(
            s.connection(),
            &Connection::Unavailable(Unavailable::IncompatibleVersion { service_major: 2 })
        );
        assert!(s.status().is_none());
        assert!(s.mutation_revision().is_none());
    }
}
