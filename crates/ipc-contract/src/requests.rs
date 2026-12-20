//! Validated method requests (handover §4.4 method table and argument bounds).
//!
//! The service decodes each method's wire arguments with these constructors; an `ArgError`
//! becomes `InvalidArgument` and nothing changes. Clients get the same checks for free, so UI
//! code never duplicates validation.

use crate::error::ArgError;
use crate::ids::{JobId, OutputId, PreviewId, RequestId, WallpaperId};
use crate::responses::{MAX_FRAME_HEIGHT, MAX_FRAME_WIDTH, MAX_PAGE_LIMIT};
use crate::values::{
    Field, Fps, ImportKind, PlaybackMode, ProfilePatch, Revision, Scaling, Sort, SpeedMilli,
    Target, optional, parse_id,
};
use crate::wire::{Opt, ProfilePatchWire, RevisionWire, TargetWire};

/// Maximum StartImport path length in UTF-8 bytes.
pub const MAX_IMPORT_PATH_BYTES: usize = 4096;

fn revision(w: RevisionWire, field: &str) -> Result<Revision, ArgError> {
    Revision::try_from(w).map_err(|e| e.within(field))
}

fn target(w: TargetWire) -> Result<Target, ArgError> {
    Target::try_from(w).map_err(|e| e.within("target"))
}

fn enum_arg<T>(value: &str, field: &str, parse: fn(&str) -> Option<T>) -> Result<T, ArgError> {
    parse(value).ok_or_else(|| ArgError::at(field))
}

/// ListWallpapers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListWallpapers {
    /// Revision the client paginates within.
    pub revision: Revision,
    /// Sort order.
    pub sort: Sort,
    /// Start offset.
    pub offset: u32,
    /// Page size, 1–100.
    pub limit: u32,
}

impl ListWallpapers {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for a bad revision, unknown sort or limit outside 1–100.
    pub fn from_wire(
        revision_w: RevisionWire,
        sort: &str,
        offset: u32,
        limit: u32,
    ) -> Result<Self, ArgError> {
        if !(1..=MAX_PAGE_LIMIT).contains(&limit) {
            return Err(ArgError::at("limit"));
        }
        Ok(Self {
            revision: revision(revision_w, "revision")?,
            sort: enum_arg(sort, "sort", Sort::parse)?,
            offset,
            limit,
        })
    }
}

/// GetPoster.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GetPoster {
    /// Entry.
    pub id: WallpaperId,
    /// Box width, 1–640.
    pub box_width: u32,
    /// Box height, 1–360.
    pub box_height: u32,
}

impl GetPoster {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for a bad ID or a box outside 1–640 × 1–360.
    pub fn from_wire(id: &str, box_width: u32, box_height: u32) -> Result<Self, ArgError> {
        if !(1..=MAX_FRAME_WIDTH).contains(&box_width) {
            return Err(ArgError::at("box_width"));
        }
        if !(1..=MAX_FRAME_HEIGHT).contains(&box_height) {
            return Err(ArgError::at("box_height"));
        }
        Ok(Self {
            id: parse_id(id, "id", WallpaperId::parse)?,
            box_width,
            box_height,
        })
    }
}

/// Parses a wallpaper ID argument.
///
/// # Errors
/// [`ArgError`] at `field`.
pub fn wallpaper_id(value: &str, field: &str) -> Result<WallpaperId, ArgError> {
    parse_id(value, field, WallpaperId::parse)
}

/// Parses a preview ID argument.
///
/// # Errors
/// [`ArgError`] at `preview_id`.
pub fn preview_id(value: &str) -> Result<PreviewId, ArgError> {
    parse_id(value, "preview_id", PreviewId::parse)
}

/// Parses a job ID argument.
///
/// # Errors
/// [`ArgError`] at `job_id`.
pub fn job_id(value: &str) -> Result<JobId, ArgError> {
    parse_id(value, "job_id", JobId::parse)
}

/// Parses a target argument.
///
/// # Errors
/// [`ArgError`] under `target`.
pub fn target_arg(value: TargetWire) -> Result<Target, ArgError> {
    target(value)
}

/// StartImport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartImport {
    /// Client request ID for idempotency.
    pub request_id: RequestId,
    /// File or folder.
    pub kind: ImportKind,
    /// Absolute local path from the native picker, 1–4096 UTF-8 bytes, no NUL. Data only.
    pub local_path: String,
}

impl StartImport {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for a bad request ID, unknown kind, or a path that is empty, relative,
    /// longer than 4096 bytes or contains NUL.
    pub fn from_wire(request_id: &str, kind: &str, local_path: &str) -> Result<Self, ArgError> {
        if local_path.is_empty()
            || local_path.len() > MAX_IMPORT_PATH_BYTES
            || !local_path.starts_with('/')
            || local_path.contains('\0')
        {
            return Err(ArgError::at("local_path"));
        }
        Ok(Self {
            request_id: parse_id(request_id, "request_id", RequestId::parse)?,
            kind: enum_arg(kind, "kind", ImportKind::parse)?,
            local_path: local_path.to_owned(),
        })
    }
}

/// Apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Apply {
    /// Expected revision.
    pub expected_revision: Revision,
    /// Target.
    pub target: Target,
    /// Entry to assign.
    pub wallpaper_id: WallpaperId,
    /// Non-source fields to set in the same mutation.
    pub patch: Option<ProfilePatch>,
}

impl Apply {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for any invalid argument, including an empty present patch.
    pub fn from_wire(
        expected: RevisionWire,
        target_w: TargetWire,
        wallpaper_id_w: &str,
        patch: Opt<ProfilePatchWire>,
    ) -> Result<Self, ArgError> {
        Ok(Self {
            expected_revision: revision(expected, "expected_revision")?,
            target: target(target_w)?,
            wallpaper_id: wallpaper_id(wallpaper_id_w, "wallpaper_id")?,
            patch: optional(patch, "patch")?
                .map(|p| ProfilePatch::try_from(p).map_err(|e| e.within("patch")))
                .transpose()?,
        })
    }
}

/// SetPlayback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetPlayback {
    /// Expected revision.
    pub expected_revision: Revision,
    /// Target.
    pub target: Target,
    /// Mode to set.
    pub mode: Option<PlaybackMode>,
    /// Speed to set.
    pub speed_milli: Option<SpeedMilli>,
    /// Frame-rate cap to set.
    pub fps: Option<Fps>,
}

impl SetPlayback {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for any invalid argument, or when no playback field is present.
    pub fn from_wire(
        expected: RevisionWire,
        target_w: TargetWire,
        mode: Opt<String>,
        speed_milli: Opt<u32>,
        fps: Opt<u32>,
    ) -> Result<Self, ArgError> {
        let mode = optional(mode, "mode")?
            .map(|m| enum_arg(&m, "mode", PlaybackMode::parse))
            .transpose()?;
        let speed_milli = optional(speed_milli, "speed_milli")?
            .map(|v| SpeedMilli::new(v).ok_or_else(|| ArgError::at("speed_milli")))
            .transpose()?;
        let fps = optional(fps, "fps")?
            .map(|v| Fps::new(v).ok_or_else(|| ArgError::at("fps")))
            .transpose()?;
        if mode.is_none() && speed_milli.is_none() && fps.is_none() {
            return Err(ArgError::at("mode"));
        }
        Ok(Self {
            expected_revision: revision(expected, "expected_revision")?,
            target: target(target_w)?,
            mode,
            speed_milli,
            fps,
        })
    }
}

/// SetScaling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetScaling {
    /// Expected revision.
    pub expected_revision: Revision,
    /// Target.
    pub target: Target,
    /// Scaling.
    pub scaling: Scaling,
}

impl SetScaling {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for any invalid argument, such as scaling `stretch`.
    pub fn from_wire(
        expected: RevisionWire,
        target_w: TargetWire,
        scaling: &str,
    ) -> Result<Self, ArgError> {
        Ok(Self {
            expected_revision: revision(expected, "expected_revision")?,
            target: target(target_w)?,
            scaling: enum_arg(scaling, "scaling", Scaling::parse)?,
        })
    }
}

/// ClearOverride.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearOverride {
    /// Expected revision.
    pub expected_revision: Revision,
    /// Display whose overrides are cleared.
    pub display_id: OutputId,
    /// Distinct fields, at least one.
    pub fields: Vec<Field>,
}

impl ClearOverride {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for an empty list, an unknown field or a duplicate.
    pub fn from_wire(
        expected: RevisionWire,
        display_id: &str,
        fields: &[String],
    ) -> Result<Self, ArgError> {
        if fields.is_empty() || fields.len() > Field::ALL.len() {
            return Err(ArgError::at("fields"));
        }
        let mut parsed = Vec::with_capacity(fields.len());
        for (index, f) in fields.iter().enumerate() {
            let path = format!("fields[{index}]");
            let f = enum_arg(f, &path, Field::parse)?;
            if parsed.contains(&f) {
                return Err(ArgError::at(&path));
            }
            parsed.push(f);
        }
        Ok(Self {
            expected_revision: revision(expected, "expected_revision")?,
            display_id: parse_id(display_id, "display_id", OutputId::parse)?,
            fields: parsed,
        })
    }
}

/// RestoreNative.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreNative {
    /// Expected revision.
    pub expected_revision: Revision,
    /// Target.
    pub target: Target,
}

impl RestoreNative {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for any invalid argument.
    pub fn from_wire(expected: RevisionWire, target_w: TargetWire) -> Result<Self, ArgError> {
        Ok(Self {
            expected_revision: revision(expected, "expected_revision")?,
            target: target(target_w)?,
        })
    }
}

/// Remove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remove {
    /// Expected revision.
    pub expected_revision: Revision,
    /// Entry to remove.
    pub wallpaper_id: WallpaperId,
}

impl Remove {
    /// Validates the arguments.
    ///
    /// # Errors
    /// [`ArgError`] for any invalid argument.
    pub fn from_wire(expected: RevisionWire, wallpaper_id_w: &str) -> Result<Self, ArgError> {
        Ok(Self {
            expected_revision: revision(expected, "expected_revision")?,
            wallpaper_id: wallpaper_id(wallpaper_id_w, "wallpaper_id")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: &str = "11111111-1111-4111-8111-111111111111";
    const W: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

    fn rev() -> RevisionWire {
        RevisionWire {
            epoch: E.into(),
            number: 1,
        }
    }
    fn default_target() -> TargetWire {
        TargetWire {
            kind: "default".into(),
            output_id: vec![],
        }
    }
    fn field_of<T: std::fmt::Debug>(r: Result<T, ArgError>) -> String {
        r.unwrap_err().field().as_str().to_owned()
    }

    #[test]
    fn list_limit_bounds() {
        assert_eq!(
            field_of(ListWallpapers::from_wire(rev(), "title-asc", 0, 101)),
            "limit"
        );
        assert_eq!(
            field_of(ListWallpapers::from_wire(rev(), "title-asc", 0, 0)),
            "limit"
        );
        assert!(ListWallpapers::from_wire(rev(), "title-desc", 0, 100).is_ok());
        assert!(ListWallpapers::from_wire(rev(), "title-asc", 0, 1).is_ok());
        assert_eq!(
            field_of(ListWallpapers::from_wire(rev(), "date", 0, 1)),
            "sort"
        );
    }

    #[test]
    fn poster_box_bounds() {
        assert!(GetPoster::from_wire(W, 640, 360).is_ok());
        assert!(GetPoster::from_wire(W, 1, 1).is_ok());
        assert_eq!(field_of(GetPoster::from_wire(W, 0, 1)), "box_width");
        assert_eq!(field_of(GetPoster::from_wire(W, 641, 1)), "box_width");
        assert_eq!(field_of(GetPoster::from_wire(W, 1, 0)), "box_height");
        assert_eq!(field_of(GetPoster::from_wire(W, 1, 361)), "box_height");
    }

    #[test]
    fn import_path_bounds() {
        let at_limit = format!("/{}", "a".repeat(MAX_IMPORT_PATH_BYTES - 1));
        assert!(StartImport::from_wire(W, "file", &at_limit).is_ok());
        let over = format!("/{}", "a".repeat(MAX_IMPORT_PATH_BYTES));
        assert_eq!(
            field_of(StartImport::from_wire(W, "file", &over)),
            "local_path"
        );
        // Multi-byte characters count in bytes, not code points.
        let multibyte = format!("/{}", "é".repeat(2048));
        assert_eq!(
            field_of(StartImport::from_wire(W, "file", &multibyte)),
            "local_path"
        );
        assert_eq!(
            field_of(StartImport::from_wire(W, "file", "")),
            "local_path"
        );
        assert_eq!(
            field_of(StartImport::from_wire(W, "file", "relative/x.png")),
            "local_path"
        );
        assert_eq!(
            field_of(StartImport::from_wire(W, "file", "/a\0b")),
            "local_path"
        );
        assert_eq!(field_of(StartImport::from_wire(W, "url", "/a")), "kind");
        assert_eq!(
            field_of(StartImport::from_wire("", "file", "/a")),
            "request_id"
        );
    }

    #[test]
    fn apply_rejects_empty_present_patch() {
        let r = Apply::from_wire(
            rev(),
            default_target(),
            W,
            vec![ProfilePatchWire::default()],
        );
        assert_eq!(field_of(r), "patch.patch");
        assert!(Apply::from_wire(rev(), default_target(), W, vec![]).is_ok());
    }

    #[test]
    fn set_playback_requires_a_field() {
        assert!(SetPlayback::from_wire(rev(), default_target(), vec![], vec![], vec![]).is_err());
        assert!(SetPlayback::from_wire(rev(), default_target(), vec![], vec![], vec![15]).is_ok());
        assert_eq!(
            field_of(SetPlayback::from_wire(
                rev(),
                default_target(),
                vec![],
                vec![4250],
                vec![]
            )),
            "speed_milli"
        );
    }

    #[test]
    fn set_scaling_rejects_stretch() {
        assert_eq!(
            field_of(SetScaling::from_wire(rev(), default_target(), "stretch")),
            "scaling"
        );
    }

    #[test]
    fn clear_override_fields() {
        let f = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(field_of(ClearOverride::from_wire(rev(), W, &[])), "fields");
        assert_eq!(
            field_of(ClearOverride::from_wire(rev(), W, &f(&["fps", "fps"]))),
            "fields[1]"
        );
        assert_eq!(
            field_of(ClearOverride::from_wire(rev(), W, &f(&["volume"]))),
            "fields[0]"
        );
        assert!(
            ClearOverride::from_wire(
                rev(),
                W,
                &f(&["source", "mode", "speed_milli", "fps", "scaling"])
            )
            .is_ok()
        );
    }

    #[test]
    fn bad_revision_and_target() {
        let bad = RevisionWire {
            epoch: "nope".into(),
            number: 0,
        };
        assert_eq!(
            field_of(Remove::from_wire(bad, W)),
            "expected_revision.epoch"
        );
        let t = TargetWire {
            kind: "display".into(),
            output_id: vec![],
        };
        assert_eq!(
            field_of(RestoreNative::from_wire(rev(), t)),
            "target.output_id"
        );
    }
}
