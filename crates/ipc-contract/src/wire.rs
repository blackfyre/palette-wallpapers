//! Wire shapes: the exact D-Bus structs of contract v1 (handover §4.4).
//!
//! Field order is the wire order and is pinned by the signature snapshot test. `Vec<T>` named
//! `optional`/`opt` in the handover is the Optional encoding: an array with zero or one element.
//! Closed value sets travel as strings. Nothing here validates; convert to the types in
//! [`crate::values`] with `TryFrom`, which rejects every out-of-contract value.
//!
//! Do not reorder, add or remove fields: that changes a struct shape and needs a major version.

use serde::{Deserialize, Serialize};
use zbus::Type;

/// Optional encoding: an array of zero or one element.
pub type Opt<T> = Vec<T>;

/// `Revision` = `(epoch, number)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct RevisionWire {
    pub epoch: String,
    pub number: u64,
}

/// `Target` = `(kind: default/display, output_id: Optional)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TargetWire {
    pub kind: String,
    pub output_id: Opt<String>,
}

/// `Source` = `(kind: native/managed, wallpaper_id: Optional)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SourceWire {
    pub kind: String,
    pub wallpaper_id: Opt<String>,
}

/// `Playback` = `(mode, speed_milli, fps)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PlaybackWire {
    pub mode: String,
    pub speed_milli: u32,
    pub fps: u32,
}

/// `Profile` = `(source, playback, scaling)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ProfileWire {
    pub source: SourceWire,
    pub playback: PlaybackWire,
    pub scaling: String,
}

/// `Overrides` = `(source, mode, speed_milli, fps, scaling)`, each Optional; absent = inherit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct OverridesWire {
    pub source: Opt<SourceWire>,
    pub mode: Opt<String>,
    pub speed_milli: Opt<u32>,
    pub fps: Opt<u32>,
    pub scaling: Opt<String>,
}

/// `ProfilePatch` = `(mode, speed_milli, fps, scaling)`, each Optional; present = set.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ProfilePatchWire {
    pub mode: Opt<String>,
    pub speed_milli: Opt<u32>,
    pub fps: Opt<u32>,
    pub scaling: Opt<String>,
}

/// `Capabilities`. Five booleans; no validation needed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Capabilities {
    pub native_integration: bool,
    pub gpu_animation: bool,
    pub animated_preview: bool,
    pub visibility_notifications: bool,
    pub reduced_motion_signal: bool,
}

/// `Error` = `(code, field: Optional, reference, retryable, current_revision: Optional)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ErrorWire {
    pub code: String,
    pub field: Opt<String>,
    pub reference: String,
    pub retryable: bool,
    pub current_revision: Opt<RevisionWire>,
}

/// Placeholder printed instead of a hardware serial in `Debug` output.
pub const REDACTED: &str = "<redacted>";

/// `Output`. `Debug` redacts the serial (handover §4.4: not logged or exported).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct OutputWire {
    pub id: String,
    pub connector: String,
    pub make: Opt<String>,
    pub model: Opt<String>,
    pub serial: Opt<String>,
    pub connected: bool,
    pub overrides: OverridesWire,
    pub effective_profile: ProfileWire,
    pub presentation_state: String,
    pub error: Opt<ErrorWire>,
}

impl std::fmt::Debug for OutputWire {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OutputWire")
            .field("id", &self.id)
            .field("connector", &self.connector)
            .field("make", &self.make)
            .field("model", &self.model)
            .field(
                "serial",
                &self.serial.iter().map(|_| REDACTED).collect::<Vec<_>>(),
            )
            .field("connected", &self.connected)
            .field("overrides", &self.overrides)
            .field("effective_profile", &self.effective_profile)
            .field("presentation_state", &self.presentation_state)
            .field("error", &self.error)
            .finish()
    }
}

/// `Status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct StatusWire {
    pub api_major: u32,
    pub api_minor: u32,
    pub revision: RevisionWire,
    pub capabilities: Capabilities,
    pub default_profile: ProfileWire,
    pub outputs: Vec<OutputWire>,
    pub recents: Vec<String>,
    pub reduced_motion_enabled: Opt<bool>,
    pub service_error: Opt<ErrorWire>,
}

/// `Wallpaper`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WallpaperWire {
    pub id: String,
    pub title: String,
    pub author: Opt<String>,
    pub license: Opt<String>,
    pub source: Opt<String>,
    pub asset_types: Vec<String>,
    pub availability: String,
    pub encoded_bytes: u64,
}

/// ListWallpapers result `(entries, next_offset: Optional, revision)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WallpaperPageWire {
    pub entries: Vec<WallpaperWire>,
    pub next_offset: Opt<u32>,
    pub revision: RevisionWire,
}

/// `Frame` = `(width, height, sequence, rgba_bytes)`. Also the validated type: see
/// [`crate::responses`] for its invariants.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub sequence: u64,
    pub rgba_bytes: Vec<u8>,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("sequence", &self.sequence)
            .field("rgba_bytes", &self.rgba_bytes.len())
            .finish()
    }
}

/// `Job`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct JobWire {
    pub id: String,
    pub state: String,
    pub completed_bytes: u64,
    pub total_bytes: Opt<u64>,
    pub wallpaper_id: Opt<String>,
    pub error: Opt<ErrorWire>,
}

/// Result envelope `(ok: Optional<T>, err: Optional<Error>)`; exactly one is present.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Envelope<T: Type> {
    pub ok: Opt<T>,
    pub err: Opt<ErrorWire>,
}

/// Success value of methods that return `()` in the handover. D-Bus has no empty struct, so
/// the envelope carries `ok: [true]`.
pub type Unit = bool;
