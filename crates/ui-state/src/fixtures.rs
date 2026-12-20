//! Concrete contract values for unit tests.

use ipc_contract::error::{Error, ErrorCode};
use ipc_contract::ids::{EpochId, OutputId, ReferenceId, WallpaperId};
use ipc_contract::responses::{Output, Status, Wallpaper};
use ipc_contract::values::{
    AssetType, Availability, Fps, Overrides, Playback, PlaybackMode, PresentationState, Profile,
    Revision, Scaling, Source, SpeedMilli,
};
use ipc_contract::wire::Capabilities;

pub const EPOCH_A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
pub const EPOCH_B: &str = "bbbbbbbb-0000-4000-8000-000000000002";
pub const HARBOUR: &str = "11111111-0000-4000-8000-000000000001";
pub const FOREST: &str = "22222222-0000-4000-8000-000000000002";
pub const SNOW: &str = "33333333-0000-4000-8000-000000000003";
pub const NEON: &str = "44444444-0000-4000-8000-000000000004";
pub const DISPLAY_A: &str = "a0000000-0000-4000-8000-00000000000a";
pub const DISPLAY_B: &str = "b0000000-0000-4000-8000-00000000000b";
pub const REFERENCE: &str = "eeeeeeee-0000-4000-8000-00000000000e";

pub fn wid(s: &str) -> WallpaperId {
    WallpaperId::parse(s).unwrap()
}

pub fn oid(s: &str) -> OutputId {
    OutputId::parse(s).unwrap()
}

pub fn revision(epoch: &str, number: u64) -> Revision {
    Revision {
        epoch: EpochId::parse(epoch).unwrap(),
        number,
    }
}

pub fn profile(source: Source, mode: PlaybackMode) -> Profile {
    Profile {
        source,
        playback: Playback {
            mode,
            speed_milli: SpeedMilli::NORMAL,
            fps: Fps::new(30).unwrap(),
        },
        scaling: Scaling::Fill,
    }
}

pub fn output(
    id: &str,
    connector: &str,
    connected: bool,
    overrides: Overrides,
    default: &Profile,
) -> Output {
    Output {
        id: oid(id),
        connector: connector.to_owned(),
        make: Some("Dell".to_owned()),
        model: None,
        serial: Some("SERIAL-NOT-SHOWN".to_owned()),
        connected,
        effective_profile: overrides.resolve(default),
        overrides,
        presentation_state: PresentationState::Native,
        error: None,
    }
}

/// A status with a native default, displays A (DP-1) and B (HDMI-A-1) connected, no recents.
pub fn status(epoch: &str, number: u64) -> Status {
    let default_profile = profile(Source::Native, PlaybackMode::Playing);
    Status {
        api_major: 1,
        api_minor: 0,
        revision: revision(epoch, number),
        capabilities: Capabilities {
            native_integration: true,
            gpu_animation: false,
            animated_preview: true,
            visibility_notifications: false,
            reduced_motion_signal: false,
        },
        outputs: vec![
            output(
                DISPLAY_A,
                "DP-1",
                true,
                Overrides::default(),
                &default_profile,
            ),
            output(
                DISPLAY_B,
                "HDMI-A-1",
                true,
                Overrides::default(),
                &default_profile,
            ),
        ],
        default_profile,
        recents: Vec::new(),
        reduced_motion_enabled: None,
        service_error: None,
    }
}

/// Recomputes every output's effective profile after a test edits the default or overrides.
pub fn resolve(status: &mut Status) {
    for o in &mut status.outputs {
        o.effective_profile = o.overrides.resolve(&status.default_profile);
    }
}

pub fn wallpaper(id: &str, title: &str) -> Wallpaper {
    Wallpaper {
        id: wid(id),
        title: title.to_owned(),
        author: None,
        license: None,
        source: None,
        asset_types: vec![AssetType::Indexed],
        availability: Availability::Available,
        encoded_bytes: 1024,
    }
}

pub fn error(code: ErrorCode) -> Error {
    Error::new(code, ReferenceId::parse(REFERENCE).unwrap())
}
