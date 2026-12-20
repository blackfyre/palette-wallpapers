//! Versioned v1 D-Bus contract shared by the background service, the panel applet and the
//! library window (handover §4.1, §4.4; OpenSpec change `add-ipc-contract`).
//!
//! Layers:
//! - [`wire`]: the exact D-Bus structs. Field order is the wire shape, pinned by the
//!   signature snapshot test (`tests/signatures.rs`).
//! - [`values`], [`responses`], [`requests`], [`error`]: validated types. Every closed value
//!   set and bound is checked when converting from the wire, so neither side duplicates
//!   validation.
//! - [`dbus`]: the interface binding for the service ([`dbus::Server`] over a
//!   [`dbus::Handler`]), the generated proxy and a typed [`dbus::Client`].
//!
//! This crate holds no service logic.

pub mod dbus;
pub mod envelope;
pub mod error;
pub mod ids;
pub mod requests;
pub mod responses;
pub mod values;
pub mod wire;

pub use error::{ArgError, Error, ErrorCode, FieldPath};
pub use ids::{EpochId, JobId, OutputId, PreviewId, ReferenceId, RequestId, WallpaperId};
pub use responses::{Job, Output, Status, Wallpaper, WallpaperPage};
pub use values::{
    AssetType, Availability, Field, Fps, ImportKind, JobState, Overrides, Playback, PlaybackMode,
    PresentationState, Profile, ProfilePatch, Revision, Scaling, Sort, Source, SpeedMilli, Target,
};
pub use wire::{Capabilities, Envelope, Frame};

/// API major version. A client rejects a service with another major before any mutation.
pub const API_MAJOR: u32 = 1;
/// API minor version. Compatible additions increment it without changing existing method
/// signatures or struct shapes.
pub const API_MINOR: u32 = 0;

/// Bus identity of the service.
///
/// **Placeholder: open release decision** (handover §4.4, §6.1; GitHub issue #17 "Decide the
/// application ID"). The bus name, interface name and object path all derive from the
/// application ID, which is not decided. `add-release-packaging` blocks a release until it is.
/// The `#[zbus::interface]` and `#[zbus::proxy]` attributes need string literals, so they
/// repeat these values; `tests/signatures.rs` checks that they match.
pub mod bus {
    /// Well-known bus name on the user session bus.
    pub const BUS_NAME: &str = "io.github.blackfyre.PaletteWallpapers1";
    /// Interface name (suffix 1 = API major 1).
    pub const INTERFACE: &str = "io.github.blackfyre.PaletteWallpapers1";
    /// Object path.
    pub const OBJECT_PATH: &str = "/io/github/blackfyre/PaletteWallpapers1";
    /// Prefix of the namespaced D-Bus transport errors.
    pub const ERROR_PREFIX: &str = "io.github.blackfyre.PaletteWallpapers1.Error";
}

/// Whether a service reporting `major` is compatible with this client.
#[must_use]
pub const fn is_compatible_major(major: u32) -> bool {
    major == API_MAJOR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn major_check() {
        assert!(is_compatible_major(1));
        assert!(!is_compatible_major(2));
        assert!(!is_compatible_major(0));
    }
}
