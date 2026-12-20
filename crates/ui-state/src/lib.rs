//! Client-side state shared by the panel applet and the library window.
//!
//! The service is authoritative (handover §4.1, FR-01, FR-02). This crate holds only the last
//! confirmed snapshot, transient UI selections, drafts and in-flight request bookkeeping. Every
//! type here is a plain state machine: it takes confirmed service data or user intent and
//! returns what to show or which call to make. The GUI crates execute the calls, so these
//! modules are tested without a bus, a window or a runtime.

pub mod draft;
pub mod errors;
pub mod gallery;
pub mod import;
pub mod pending;
pub mod popup;
pub mod preview;
pub mod removal;
pub mod settle;
pub mod snapshot;
pub mod targets;

#[cfg(test)]
pub(crate) mod fixtures;
