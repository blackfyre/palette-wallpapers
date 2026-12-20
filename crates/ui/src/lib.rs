//! COSMIC panel applet and library window (OpenSpec changes `add-panel-applet` and
//! `add-library-window`).
//!
//! Both are thin clients of the background service over the v1 D-Bus contract. They never
//! render a wallpaper surface and never touch `cosmic-bg`; the service owns playback and the
//! native configuration. State logic lives in the `ui-state` crate; this crate draws it with
//! native libcosmic widgets and runs the calls.

pub mod applet;
pub mod launch;
pub mod library;
pub mod poster;
pub mod service;
pub mod widgets;

/// Application ID of the library window. Placeholder until the application ID is decided
/// (GitHub issue #17); it follows the contract's placeholder bus name.
pub const LIBRARY_APP_ID: &str = "io.github.blackfyre.PaletteWallpapers";

/// Application ID of the panel applet. Placeholder, see [`LIBRARY_APP_ID`].
pub const APPLET_APP_ID: &str = "io.github.blackfyre.PaletteWallpapers.Applet";
