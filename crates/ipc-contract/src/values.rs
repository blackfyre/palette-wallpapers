//! Validated value types (handover §4.4). Convert from [`crate::wire`] with `TryFrom`; every
//! bound and closed value set is checked there. Convert back with `From`.

use crate::error::{ArgError, closed_enum};
use crate::ids::{EpochId, OutputId, WallpaperId};
use crate::wire::{
    Opt, OverridesWire, PlaybackWire, ProfilePatchWire, ProfileWire, RevisionWire, SourceWire,
    TargetWire,
};

/// Decodes the Optional encoding. More than one element is rejected.
///
/// # Errors
/// [`ArgError`] at `field` when the array has two or more elements.
pub fn optional<T>(value: Opt<T>, field: &str) -> Result<Option<T>, ArgError> {
    if value.len() > 1 {
        return Err(ArgError::at(field));
    }
    Ok(value.into_iter().next())
}

pub(crate) fn opt<T>(value: Option<T>) -> Opt<T> {
    value.into_iter().collect()
}

pub(crate) fn parse_id<T>(
    value: &str,
    field: &str,
    parse: fn(&str) -> Result<T, crate::ids::InvalidId>,
) -> Result<T, ArgError> {
    parse(value).map_err(|_| ArgError::at(field))
}

closed_enum!(
    /// Playback mode.
    PlaybackMode { Playing => "playing", Paused => "paused", Static => "static" }
);
closed_enum!(
    /// Scaling.
    Scaling { Fit => "fit", Fill => "fill", Centre => "centre", IntegerFit => "integer-fit" }
);
closed_enum!(
    /// A profile field that a display can override.
    Field {
        Source => "source",
        Mode => "mode",
        SpeedMilli => "speed_milli",
        Fps => "fps",
        Scaling => "scaling",
    }
);
closed_enum!(
    /// Actual presentation state of an output.
    PresentationState {
        Native => "native",
        Preparing => "preparing",
        Rendering => "rendering",
        Paused => "paused",
        Static => "static",
        Suspended => "suspended",
        Degraded => "degraded",
        Unavailable => "unavailable",
    }
);
closed_enum!(
    /// Asset type present in a wallpaper.
    AssetType { Image => "image", Indexed => "indexed", Apng => "apng" }
);
closed_enum!(
    /// Availability of a library entry.
    Availability {
        Available => "available",
        Missing => "missing",
        Invalid => "invalid",
        ResourceUnavailable => "resource-unavailable",
    }
);
closed_enum!(
    /// Import job state. Interrupted jobs report `failed` (issue #3); `queued` covers the
    /// interval between acceptance and staging (issue #4).
    JobState {
        Queued => "queued",
        Staging => "staging",
        Validating => "validating",
        Committing => "committing",
        Succeeded => "succeeded",
        Failed => "failed",
        Cancelled => "cancelled",
    }
);
closed_enum!(
    /// ListWallpapers sort order.
    Sort { TitleAsc => "title-asc", TitleDesc => "title-desc" }
);
closed_enum!(
    /// StartImport input kind.
    ImportKind { File => "file", Folder => "folder" }
);
closed_enum!(
    /// Target kind on the wire.
    TargetKind { Default => "default", Display => "display" }
);
closed_enum!(
    /// Source kind on the wire.
    SourceKind { Native => "native", Managed => "managed" }
);

impl JobState {
    /// Whether the job has finished.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

fn parse_enum<T>(value: &str, field: &str, parse: fn(&str) -> Option<T>) -> Result<T, ArgError> {
    parse(value).ok_or_else(|| ArgError::at(field))
}

/// Optimistic-concurrency revision: a per-process epoch and a counter.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Revision {
    /// New on every service process start.
    pub epoch: EpochId,
    /// Incremented on every committed durable or material state change.
    pub number: u64,
}

impl From<Revision> for RevisionWire {
    fn from(r: Revision) -> Self {
        Self {
            epoch: r.epoch.into_string(),
            number: r.number,
        }
    }
}

impl TryFrom<RevisionWire> for Revision {
    type Error = ArgError;
    fn try_from(w: RevisionWire) -> Result<Self, ArgError> {
        Ok(Self {
            epoch: parse_id(&w.epoch, "epoch", EpochId::parse)?,
            number: w.number,
        })
    }
}

/// Assignment target.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// The default profile.
    Default,
    /// One display by persistent output ID.
    Display(OutputId),
}

impl From<Target> for TargetWire {
    fn from(t: Target) -> Self {
        match t {
            Target::Default => Self {
                kind: TargetKind::Default.as_str().to_owned(),
                output_id: Vec::new(),
            },
            Target::Display(id) => Self {
                kind: TargetKind::Display.as_str().to_owned(),
                output_id: vec![id.into_string()],
            },
        }
    }
}

impl TryFrom<TargetWire> for Target {
    type Error = ArgError;
    fn try_from(w: TargetWire) -> Result<Self, ArgError> {
        let kind = parse_enum(&w.kind, "kind", TargetKind::parse)?;
        let output_id = optional(w.output_id, "output_id")?;
        match (kind, output_id) {
            (TargetKind::Default, None) => Ok(Self::Default),
            (TargetKind::Display, Some(id)) => {
                Ok(Self::Display(parse_id(&id, "output_id", OutputId::parse)?))
            }
            _ => Err(ArgError::at("output_id")),
        }
    }
}

/// Wallpaper source.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// The native COSMIC wallpaper.
    Native,
    /// A managed library entry.
    Managed(WallpaperId),
}

impl From<Source> for SourceWire {
    fn from(s: Source) -> Self {
        match s {
            Source::Native => Self {
                kind: SourceKind::Native.as_str().to_owned(),
                wallpaper_id: Vec::new(),
            },
            Source::Managed(id) => Self {
                kind: SourceKind::Managed.as_str().to_owned(),
                wallpaper_id: vec![id.into_string()],
            },
        }
    }
}

impl TryFrom<SourceWire> for Source {
    type Error = ArgError;
    fn try_from(w: SourceWire) -> Result<Self, ArgError> {
        let kind = parse_enum(&w.kind, "kind", SourceKind::parse)?;
        match (kind, optional(w.wallpaper_id, "wallpaper_id")?) {
            (SourceKind::Native, None) => Ok(Self::Native),
            (SourceKind::Managed, Some(id)) => Ok(Self::Managed(parse_id(
                &id,
                "wallpaper_id",
                WallpaperId::parse,
            )?)),
            _ => Err(ArgError::at("wallpaper_id")),
        }
    }
}

/// Playback speed in thousandths: 250–4000 in steps of 250.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpeedMilli(u32);

impl SpeedMilli {
    /// Lowest speed.
    pub const MIN: u32 = 250;
    /// Highest speed.
    pub const MAX: u32 = 4000;
    /// Step.
    pub const STEP: u32 = 250;
    /// Normal speed (1×).
    pub const NORMAL: Self = Self(1000);

    /// Validates a speed.
    #[must_use]
    pub fn new(value: u32) -> Option<Self> {
        ((Self::MIN..=Self::MAX).contains(&value) && value.is_multiple_of(Self::STEP))
            .then_some(Self(value))
    }

    /// The value in thousandths.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Frame-rate cap: 5, 10, 15, 30 or 60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fps(u32);

impl Fps {
    /// Permitted values.
    pub const VALUES: [u32; 5] = [5, 10, 15, 30, 60];

    /// Validates a frame rate.
    #[must_use]
    pub fn new(value: u32) -> Option<Self> {
        Self::VALUES.contains(&value).then_some(Self(value))
    }

    /// The value in frames per second.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Playback settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Playback {
    /// Mode.
    pub mode: PlaybackMode,
    /// Speed.
    pub speed_milli: SpeedMilli,
    /// Frame-rate cap.
    pub fps: Fps,
}

impl From<Playback> for PlaybackWire {
    fn from(p: Playback) -> Self {
        Self {
            mode: p.mode.as_str().to_owned(),
            speed_milli: p.speed_milli.get(),
            fps: p.fps.get(),
        }
    }
}

impl TryFrom<PlaybackWire> for Playback {
    type Error = ArgError;
    fn try_from(w: PlaybackWire) -> Result<Self, ArgError> {
        Ok(Self {
            mode: parse_enum(&w.mode, "mode", PlaybackMode::parse)?,
            speed_milli: SpeedMilli::new(w.speed_milli)
                .ok_or_else(|| ArgError::at("speed_milli"))?,
            fps: Fps::new(w.fps).ok_or_else(|| ArgError::at("fps"))?,
        })
    }
}

/// A complete profile.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Profile {
    /// Source.
    pub source: Source,
    /// Playback.
    pub playback: Playback,
    /// Scaling.
    pub scaling: Scaling,
}

impl From<Profile> for ProfileWire {
    fn from(p: Profile) -> Self {
        Self {
            source: p.source.into(),
            playback: p.playback.into(),
            scaling: p.scaling.as_str().to_owned(),
        }
    }
}

impl TryFrom<ProfileWire> for Profile {
    type Error = ArgError;
    fn try_from(w: ProfileWire) -> Result<Self, ArgError> {
        Ok(Self {
            source: Source::try_from(w.source).map_err(|e| e.within("source"))?,
            playback: Playback::try_from(w.playback).map_err(|e| e.within("playback"))?,
            scaling: parse_enum(&w.scaling, "scaling", Scaling::parse)?,
        })
    }
}

/// Explicit per-display overrides; `None` inherits from the default profile.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Overrides {
    /// Source.
    pub source: Option<Source>,
    /// Mode.
    pub mode: Option<PlaybackMode>,
    /// Speed.
    pub speed_milli: Option<SpeedMilli>,
    /// Frame-rate cap.
    pub fps: Option<Fps>,
    /// Scaling.
    pub scaling: Option<Scaling>,
}

impl Overrides {
    /// Whether no field is overridden.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Resolves against a default profile, field by field.
    #[must_use]
    pub fn resolve(&self, default: &Profile) -> Profile {
        Profile {
            source: self
                .source
                .clone()
                .unwrap_or_else(|| default.source.clone()),
            playback: Playback {
                mode: self.mode.unwrap_or(default.playback.mode),
                speed_milli: self.speed_milli.unwrap_or(default.playback.speed_milli),
                fps: self.fps.unwrap_or(default.playback.fps),
            },
            scaling: self.scaling.unwrap_or(default.scaling),
        }
    }
}

impl From<Overrides> for OverridesWire {
    fn from(o: Overrides) -> Self {
        Self {
            source: opt(o.source.map(Into::into)),
            mode: opt(o.mode.map(|m| m.as_str().to_owned())),
            speed_milli: opt(o.speed_milli.map(SpeedMilli::get)),
            fps: opt(o.fps.map(Fps::get)),
            scaling: opt(o.scaling.map(|s| s.as_str().to_owned())),
        }
    }
}

impl TryFrom<OverridesWire> for Overrides {
    type Error = ArgError;
    fn try_from(w: OverridesWire) -> Result<Self, ArgError> {
        Ok(Self {
            source: optional(w.source, "source")?
                .map(|s| Source::try_from(s).map_err(|e| e.within("source")))
                .transpose()?,
            mode: optional(w.mode, "mode")?
                .map(|m| parse_enum(&m, "mode", PlaybackMode::parse))
                .transpose()?,
            speed_milli: optional(w.speed_milli, "speed_milli")?
                .map(|v| SpeedMilli::new(v).ok_or_else(|| ArgError::at("speed_milli")))
                .transpose()?,
            fps: optional(w.fps, "fps")?
                .map(|v| Fps::new(v).ok_or_else(|| ArgError::at("fps")))
                .transpose()?,
            scaling: optional(w.scaling, "scaling")?
                .map(|s| parse_enum(&s, "scaling", Scaling::parse))
                .transpose()?,
        })
    }
}

/// A non-empty set of non-source fields to set. Absent fields stay unchanged; a patch never
/// clears a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProfilePatch {
    mode: Option<PlaybackMode>,
    speed_milli: Option<SpeedMilli>,
    fps: Option<Fps>,
    scaling: Option<Scaling>,
}

impl ProfilePatch {
    /// Builds a patch; `None` when no field is present.
    #[must_use]
    pub fn new(
        mode: Option<PlaybackMode>,
        speed_milli: Option<SpeedMilli>,
        fps: Option<Fps>,
        scaling: Option<Scaling>,
    ) -> Option<Self> {
        let patch = Self {
            mode,
            speed_milli,
            fps,
            scaling,
        };
        (mode.is_some() || speed_milli.is_some() || fps.is_some() || scaling.is_some())
            .then_some(patch)
    }

    /// Mode to set.
    #[must_use]
    pub fn mode(&self) -> Option<PlaybackMode> {
        self.mode
    }
    /// Speed to set.
    #[must_use]
    pub fn speed_milli(&self) -> Option<SpeedMilli> {
        self.speed_milli
    }
    /// Frame-rate cap to set.
    #[must_use]
    pub fn fps(&self) -> Option<Fps> {
        self.fps
    }
    /// Scaling to set.
    #[must_use]
    pub fn scaling(&self) -> Option<Scaling> {
        self.scaling
    }
}

impl From<ProfilePatch> for ProfilePatchWire {
    fn from(p: ProfilePatch) -> Self {
        Self {
            mode: opt(p.mode.map(|m| m.as_str().to_owned())),
            speed_milli: opt(p.speed_milli.map(SpeedMilli::get)),
            fps: opt(p.fps.map(Fps::get)),
            scaling: opt(p.scaling.map(|s| s.as_str().to_owned())),
        }
    }
}

impl TryFrom<ProfilePatchWire> for ProfilePatch {
    type Error = ArgError;
    fn try_from(w: ProfilePatchWire) -> Result<Self, ArgError> {
        let mode = optional(w.mode, "mode")?
            .map(|m| parse_enum(&m, "mode", PlaybackMode::parse))
            .transpose()?;
        let speed_milli = optional(w.speed_milli, "speed_milli")?
            .map(|v| SpeedMilli::new(v).ok_or_else(|| ArgError::at("speed_milli")))
            .transpose()?;
        let fps = optional(w.fps, "fps")?
            .map(|v| Fps::new(v).ok_or_else(|| ArgError::at("fps")))
            .transpose()?;
        let scaling = optional(w.scaling, "scaling")?
            .map(|s| parse_enum(&s, "scaling", Scaling::parse))
            .transpose()?;
        Self::new(mode, speed_milli, fps, scaling).ok_or_else(|| ArgError::at("patch"))
    }
}

/// Bounded text: `min..=max` Unicode code points, no control characters.
pub(crate) fn bounded_text(
    value: &str,
    min: usize,
    max: usize,
    field: &str,
) -> Result<(), ArgError> {
    let count = value.chars().count();
    if count < min || count > max || value.chars().any(char::is_control) {
        return Err(ArgError::at(field));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

    #[test]
    fn speed_bounds() {
        for ok in [250, 500, 1000, 3750, 4000] {
            assert!(SpeedMilli::new(ok).is_some(), "{ok}");
        }
        for bad in [0, 249, 251, 4250, 4001, 1100, u32::MAX] {
            assert!(SpeedMilli::new(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn fps_bounds() {
        for ok in [5, 10, 15, 30, 60] {
            assert!(Fps::new(ok).is_some());
        }
        for bad in [0, 1, 24, 25, 59, 120] {
            assert!(Fps::new(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn playback_rejects_speed_4250_and_fps_24() {
        let w = PlaybackWire {
            mode: "playing".into(),
            speed_milli: 4250,
            fps: 30,
        };
        assert_eq!(
            Playback::try_from(w).unwrap_err().field().as_str(),
            "speed_milli"
        );
        let w = PlaybackWire {
            mode: "playing".into(),
            speed_milli: 1000,
            fps: 24,
        };
        assert_eq!(Playback::try_from(w).unwrap_err().field().as_str(), "fps");
        let w = PlaybackWire {
            mode: "looping".into(),
            speed_milli: 1000,
            fps: 30,
        };
        assert_eq!(Playback::try_from(w).unwrap_err().field().as_str(), "mode");
    }

    #[test]
    fn every_enum_rejects_unknown_and_round_trips() {
        fn check<T: Copy + PartialEq + std::fmt::Debug>(
            all: &[T],
            as_str: fn(T) -> &'static str,
            parse: fn(&str) -> Option<T>,
        ) {
            for &v in all {
                assert_eq!(parse(as_str(v)), Some(v));
                assert_eq!(parse(&as_str(v).to_uppercase()), None);
            }
            assert_eq!(parse(""), None);
            assert_eq!(parse("unknown"), None);
        }
        check(PlaybackMode::ALL, PlaybackMode::as_str, PlaybackMode::parse);
        check(Scaling::ALL, Scaling::as_str, Scaling::parse);
        check(Field::ALL, Field::as_str, Field::parse);
        check(
            PresentationState::ALL,
            PresentationState::as_str,
            PresentationState::parse,
        );
        check(AssetType::ALL, AssetType::as_str, AssetType::parse);
        check(Availability::ALL, Availability::as_str, Availability::parse);
        check(JobState::ALL, JobState::as_str, JobState::parse);
        check(Sort::ALL, Sort::as_str, Sort::parse);
        check(ImportKind::ALL, ImportKind::as_str, ImportKind::parse);
        check(TargetKind::ALL, TargetKind::as_str, TargetKind::parse);
        check(SourceKind::ALL, SourceKind::as_str, SourceKind::parse);
        assert_eq!(Scaling::parse("stretch"), None);
        assert_eq!(Scaling::parse("center"), None);
    }

    #[test]
    fn target_rules() {
        let display_without_id = TargetWire {
            kind: "display".into(),
            output_id: vec![],
        };
        assert_eq!(
            Target::try_from(display_without_id)
                .unwrap_err()
                .field()
                .as_str(),
            "output_id"
        );
        let default_with_id = TargetWire {
            kind: "default".into(),
            output_id: vec![W.into()],
        };
        assert!(Target::try_from(default_with_id).is_err());
        let two = TargetWire {
            kind: "display".into(),
            output_id: vec![W.into(), W.into()],
        };
        assert!(Target::try_from(two).is_err());
        let ok = TargetWire {
            kind: "display".into(),
            output_id: vec![W.into()],
        };
        let t = Target::try_from(ok.clone()).unwrap();
        assert_eq!(TargetWire::from(t), ok);
    }

    #[test]
    fn source_rules() {
        let native_with_id = SourceWire {
            kind: "native".into(),
            wallpaper_id: vec![W.into()],
        };
        assert!(Source::try_from(native_with_id).is_err());
        let managed_without = SourceWire {
            kind: "managed".into(),
            wallpaper_id: vec![],
        };
        assert!(Source::try_from(managed_without).is_err());
        let bad_id = SourceWire {
            kind: "managed".into(),
            wallpaper_id: vec!["x".into()],
        };
        assert!(Source::try_from(bad_id).is_err());
    }

    #[test]
    fn overrides_optional_with_two_elements_rejected() {
        let w = OverridesWire {
            fps: vec![5, 10],
            ..OverridesWire::default()
        };
        assert_eq!(Overrides::try_from(w).unwrap_err().field().as_str(), "fps");
    }

    #[test]
    fn overrides_resolve_field_by_field() {
        let default = Profile {
            source: Source::Native,
            playback: Playback {
                mode: PlaybackMode::Playing,
                speed_milli: SpeedMilli::NORMAL,
                fps: Fps::new(30).unwrap(),
            },
            scaling: Scaling::Fill,
        };
        let o = Overrides {
            fps: Fps::new(10),
            scaling: Some(Scaling::Fit),
            ..Overrides::default()
        };
        let p = o.resolve(&default);
        assert_eq!(p.playback.fps.get(), 10);
        assert_eq!(p.playback.mode, PlaybackMode::Playing);
        assert_eq!(p.scaling, Scaling::Fit);
        assert_eq!(p.source, Source::Native);
    }

    #[test]
    fn empty_patch_rejected() {
        assert_eq!(
            ProfilePatch::try_from(ProfilePatchWire::default())
                .unwrap_err()
                .field()
                .as_str(),
            "patch"
        );
        let one = ProfilePatchWire {
            scaling: vec!["integer-fit".into()],
            ..Default::default()
        };
        assert_eq!(
            ProfilePatch::try_from(one).unwrap().scaling(),
            Some(Scaling::IntegerFit)
        );
    }

    #[test]
    fn nested_error_paths() {
        let w = ProfileWire {
            source: SourceWire {
                kind: "managed".into(),
                wallpaper_id: vec![],
            },
            playback: PlaybackWire {
                mode: "playing".into(),
                speed_milli: 1000,
                fps: 30,
            },
            scaling: "fit".into(),
        };
        assert_eq!(
            Profile::try_from(w).unwrap_err().field().as_str(),
            "source.wallpaper_id"
        );
    }
}
