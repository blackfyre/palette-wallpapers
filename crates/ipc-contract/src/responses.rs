//! Validated response types and response invariants (handover §4.4).
//!
//! Clients convert every wire response with `TryFrom`; a failure is a contract violation,
//! not a service error. The fields are public, so a value built by the service can break an
//! invariant. [`crate::dbus::Server`] therefore normalises free text (see [`Output::normalise`]
//! and [`Wallpaper::normalise`]) and checks every response with the same `TryFrom` rules before
//! it sends it; a response that still fails is replaced by an `Unavailable` error.

use std::collections::HashSet;

use crate::error::{ArgError, Error};
use crate::ids::{JobId, OutputId, WallpaperId};
use crate::values::{
    AssetType, Availability, JobState, Overrides, PresentationState, Profile, Revision,
    bounded_text, opt, optional, parse_id,
};
use crate::wire::{
    Capabilities, ErrorWire, Frame, JobWire, OutputWire, StatusWire, WallpaperPageWire,
    WallpaperWire,
};

/// Output metadata strings (connector, make, model, serial): at most 120 code points.
pub const MAX_OUTPUT_METADATA_CHARS: usize = 120;
/// Title bound, as in the scene manifest.
pub const MAX_TITLE_CHARS: usize = 120;
/// Author bound, as in the scene manifest.
pub const MAX_AUTHOR_CHARS: usize = 120;
/// Licence bound, as in the scene manifest.
pub const MAX_LICENSE_CHARS: usize = 160;
/// Source bound, as in the scene manifest.
pub const MAX_SOURCE_CHARS: usize = 512;
/// Recents: at most three distinct IDs.
pub const MAX_RECENTS: usize = 3;
/// Poster and preview fit box.
pub const MAX_FRAME_WIDTH: u32 = 640;
/// Poster and preview fit box.
pub const MAX_FRAME_HEIGHT: u32 = 360;
/// Frame payload bound: 640 × 360 × 4.
pub const MAX_FRAME_BYTES: usize = 921_600;
/// ListWallpapers page size bounds.
pub const MAX_PAGE_LIMIT: u32 = 100;
/// Connected plus at most 64 retained disconnected outputs; this bounds the list itself.
pub const MAX_OUTPUTS: usize = 256;

fn error_opt(value: Vec<ErrorWire>, field: &str) -> Result<Option<Error>, ArgError> {
    optional(value, field)?
        .map(|e| Error::try_from(e).map_err(|x| x.within(field)))
        .transpose()
}

/// One output (display). `Debug` redacts the serial (handover §4.4: not logged or exported).
#[derive(Clone, PartialEq, Eq)]
pub struct Output {
    /// Persistent output ID.
    pub id: OutputId,
    /// Connector name, such as `DP-1`.
    pub connector: String,
    /// Make.
    pub make: Option<String>,
    /// Model.
    pub model: Option<String>,
    /// Serial. Never logged or exported.
    pub serial: Option<String>,
    /// Whether the output is connected now.
    pub connected: bool,
    /// Explicit overrides.
    pub overrides: Overrides,
    /// Effective resolved profile.
    pub effective_profile: Profile,
    /// Actual presentation state.
    pub presentation_state: PresentationState,
    /// Last safe error for this output.
    pub error: Option<Error>,
}

impl std::fmt::Debug for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Output")
            .field("id", &self.id)
            .field("connector", &self.connector)
            .field("make", &self.make)
            .field("model", &self.model)
            .field(
                "serial",
                &self.serial.as_ref().map(|_| crate::wire::REDACTED),
            )
            .field("connected", &self.connected)
            .field("overrides", &self.overrides)
            .field("effective_profile", &self.effective_profile)
            .field("presentation_state", &self.presentation_state)
            .field("error", &self.error)
            .finish()
    }
}

/// Normalises free text for a response: control characters become spaces, surrounding
/// whitespace is trimmed, and the result is cut to `max` code points. Empty becomes `None`.
#[must_use]
pub fn normalise_text(value: &str, max: usize) -> Option<String> {
    let cleaned: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed: String = cleaned.trim().chars().take(max).collect();
    let trimmed = trimmed.trim_end().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

impl Output {
    /// Normalises the metadata strings, which come from hardware (EDID) and may carry
    /// control characters or exceed 120 code points. An empty connector becomes `unknown`.
    pub fn normalise(&mut self) {
        let meta = |v: &Option<String>| {
            v.as_deref()
                .and_then(|s| normalise_text(s, MAX_OUTPUT_METADATA_CHARS))
        };
        self.connector = normalise_text(&self.connector, MAX_OUTPUT_METADATA_CHARS)
            .unwrap_or_else(|| "unknown".to_owned());
        self.make = meta(&self.make);
        self.model = meta(&self.model);
        self.serial = meta(&self.serial);
    }
}

impl From<Output> for OutputWire {
    fn from(o: Output) -> Self {
        Self {
            id: o.id.into_string(),
            connector: o.connector,
            make: opt(o.make),
            model: opt(o.model),
            serial: opt(o.serial),
            connected: o.connected,
            overrides: o.overrides.into(),
            effective_profile: o.effective_profile.into(),
            presentation_state: o.presentation_state.as_str().to_owned(),
            error: opt(o.error.map(Into::into)),
        }
    }
}

impl TryFrom<OutputWire> for Output {
    type Error = ArgError;
    fn try_from(w: OutputWire) -> Result<Self, ArgError> {
        let meta = |v: Vec<String>, field: &str| -> Result<Option<String>, ArgError> {
            let v = optional(v, field)?;
            if let Some(s) = &v {
                bounded_text(s, 0, MAX_OUTPUT_METADATA_CHARS, field)?;
            }
            Ok(v)
        };
        bounded_text(&w.connector, 1, MAX_OUTPUT_METADATA_CHARS, "connector")?;
        Ok(Self {
            id: parse_id(&w.id, "id", OutputId::parse)?,
            connector: w.connector,
            make: meta(w.make, "make")?,
            model: meta(w.model, "model")?,
            serial: meta(w.serial, "serial")?,
            connected: w.connected,
            overrides: Overrides::try_from(w.overrides).map_err(|e| e.within("overrides"))?,
            effective_profile: Profile::try_from(w.effective_profile)
                .map_err(|e| e.within("effective_profile"))?,
            presentation_state: PresentationState::parse(&w.presentation_state)
                .ok_or_else(|| ArgError::at("presentation_state"))?,
            error: error_opt(w.error, "error")?,
        })
    }
}

/// GetStatus snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// API major version.
    pub api_major: u32,
    /// API minor version.
    pub api_minor: u32,
    /// Current revision.
    pub revision: Revision,
    /// Capabilities.
    pub capabilities: Capabilities,
    /// Default profile.
    pub default_profile: Profile,
    /// Connected and retained disconnected outputs.
    pub outputs: Vec<Output>,
    /// At most three distinct recent wallpaper IDs, newest first.
    pub recents: Vec<WallpaperId>,
    /// Reduced-motion preference, when the platform reports it.
    pub reduced_motion_enabled: Option<bool>,
    /// Last safe service-level error.
    pub service_error: Option<Error>,
}

impl From<Status> for StatusWire {
    fn from(s: Status) -> Self {
        Self {
            api_major: s.api_major,
            api_minor: s.api_minor,
            revision: s.revision.into(),
            capabilities: s.capabilities,
            default_profile: s.default_profile.into(),
            outputs: s.outputs.into_iter().map(Into::into).collect(),
            recents: s
                .recents
                .into_iter()
                .map(WallpaperId::into_string)
                .collect(),
            reduced_motion_enabled: opt(s.reduced_motion_enabled),
            service_error: opt(s.service_error.map(Into::into)),
        }
    }
}

impl TryFrom<StatusWire> for Status {
    type Error = ArgError;
    fn try_from(w: StatusWire) -> Result<Self, ArgError> {
        if w.outputs.len() > MAX_OUTPUTS {
            return Err(ArgError::at("outputs"));
        }
        let mut outputs = Vec::with_capacity(w.outputs.len());
        let mut seen_outputs = HashSet::new();
        for (index, o) in w.outputs.into_iter().enumerate() {
            let o = Output::try_from(o).map_err(|e| e.within(&format!("outputs[{index}]")))?;
            if !seen_outputs.insert(o.id.clone()) {
                return Err(ArgError::at(&format!("outputs[{index}].id")));
            }
            outputs.push(o);
        }
        if w.recents.len() > MAX_RECENTS {
            return Err(ArgError::at("recents"));
        }
        let mut recents = Vec::with_capacity(w.recents.len());
        for (index, r) in w.recents.iter().enumerate() {
            let field = format!("recents[{index}]");
            let id = parse_id(r, &field, WallpaperId::parse)?;
            if recents.contains(&id) {
                return Err(ArgError::at(&field));
            }
            recents.push(id);
        }
        Ok(Self {
            api_major: w.api_major,
            api_minor: w.api_minor,
            revision: Revision::try_from(w.revision).map_err(|e| e.within("revision"))?,
            capabilities: w.capabilities,
            default_profile: Profile::try_from(w.default_profile)
                .map_err(|e| e.within("default_profile"))?,
            outputs,
            recents,
            reduced_motion_enabled: optional(w.reduced_motion_enabled, "reduced_motion_enabled")?,
            service_error: error_opt(w.service_error, "service_error")?,
        })
    }
}

/// A library entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wallpaper {
    /// ID.
    pub id: WallpaperId,
    /// Title, 1–120 code points.
    pub title: String,
    /// Author.
    pub author: Option<String>,
    /// Licence.
    pub license: Option<String>,
    /// Source attribution.
    pub source: Option<String>,
    /// Distinct asset types, at least one.
    pub asset_types: Vec<AssetType>,
    /// Availability.
    pub availability: Availability,
    /// Total encoded asset bytes.
    pub encoded_bytes: u64,
}

/// Title used when normalisation leaves a title empty (as in the standalone import, #8).
pub const UNTITLED: &str = "Untitled wallpaper";

impl Wallpaper {
    /// Normalises title, author, licence and source to their bounds.
    pub fn normalise(&mut self) {
        self.title =
            normalise_text(&self.title, MAX_TITLE_CHARS).unwrap_or_else(|| UNTITLED.to_owned());
        self.author = self
            .author
            .as_deref()
            .and_then(|s| normalise_text(s, MAX_AUTHOR_CHARS));
        self.license = self
            .license
            .as_deref()
            .and_then(|s| normalise_text(s, MAX_LICENSE_CHARS));
        self.source = self
            .source
            .as_deref()
            .and_then(|s| normalise_text(s, MAX_SOURCE_CHARS));
    }
}

impl From<Wallpaper> for WallpaperWire {
    fn from(w: Wallpaper) -> Self {
        Self {
            id: w.id.into_string(),
            title: w.title,
            author: opt(w.author),
            license: opt(w.license),
            source: opt(w.source),
            asset_types: w
                .asset_types
                .iter()
                .map(|a| a.as_str().to_owned())
                .collect(),
            availability: w.availability.as_str().to_owned(),
            encoded_bytes: w.encoded_bytes,
        }
    }
}

impl TryFrom<WallpaperWire> for Wallpaper {
    type Error = ArgError;
    fn try_from(w: WallpaperWire) -> Result<Self, ArgError> {
        let text = |v: Vec<String>, max: usize, field: &str| -> Result<Option<String>, ArgError> {
            let v = optional(v, field)?;
            if let Some(s) = &v {
                bounded_text(s, 1, max, field)?;
            }
            Ok(v)
        };
        bounded_text(&w.title, 1, MAX_TITLE_CHARS, "title")?;
        if w.asset_types.is_empty() || w.asset_types.len() > AssetType::ALL.len() {
            return Err(ArgError::at("asset_types"));
        }
        let mut asset_types = Vec::with_capacity(w.asset_types.len());
        for (index, a) in w.asset_types.iter().enumerate() {
            let field = format!("asset_types[{index}]");
            let a = AssetType::parse(a).ok_or_else(|| ArgError::at(&field))?;
            if asset_types.contains(&a) {
                return Err(ArgError::at(&field));
            }
            asset_types.push(a);
        }
        Ok(Self {
            id: parse_id(&w.id, "id", WallpaperId::parse)?,
            title: w.title,
            author: text(w.author, MAX_AUTHOR_CHARS, "author")?,
            license: text(w.license, MAX_LICENSE_CHARS, "license")?,
            source: text(w.source, MAX_SOURCE_CHARS, "source")?,
            asset_types,
            availability: Availability::parse(&w.availability)
                .ok_or_else(|| ArgError::at("availability"))?,
            encoded_bytes: w.encoded_bytes,
        })
    }
}

/// One ListWallpapers page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallpaperPage {
    /// Entries, at most the requested limit.
    pub entries: Vec<Wallpaper>,
    /// Offset of the next page, when more entries exist.
    pub next_offset: Option<u32>,
    /// Revision the page belongs to.
    pub revision: Revision,
}

impl From<WallpaperPage> for WallpaperPageWire {
    fn from(p: WallpaperPage) -> Self {
        Self {
            entries: p.entries.into_iter().map(Into::into).collect(),
            next_offset: opt(p.next_offset),
            revision: p.revision.into(),
        }
    }
}

impl TryFrom<WallpaperPageWire> for WallpaperPage {
    type Error = ArgError;
    fn try_from(w: WallpaperPageWire) -> Result<Self, ArgError> {
        if w.entries.len() > MAX_PAGE_LIMIT as usize {
            return Err(ArgError::at("entries"));
        }
        let entries = w
            .entries
            .into_iter()
            .enumerate()
            .map(|(i, e)| Wallpaper::try_from(e).map_err(|x| x.within(&format!("entries[{i}]"))))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            entries,
            next_offset: optional(w.next_offset, "next_offset")?,
            revision: Revision::try_from(w.revision).map_err(|e| e.within("revision"))?,
        })
    }
}

impl WallpaperPage {
    /// Checks the page against its request: size within `limit`, the next offset after this
    /// page, and the revision the client asked for.
    ///
    /// # Errors
    /// [`ArgError`] naming the violated field.
    pub fn check_against(
        &self,
        offset: u32,
        limit: u32,
        revision: &Revision,
    ) -> Result<(), ArgError> {
        if self.entries.len() > limit as usize {
            return Err(ArgError::at("entries"));
        }
        if let Some(next) = self.next_offset {
            let expected = u64::from(offset) + self.entries.len() as u64;
            if self.entries.is_empty() || u64::from(next) != expected {
                return Err(ArgError::at("next_offset"));
            }
        }
        if &self.revision != revision {
            return Err(ArgError::at("revision"));
        }
        Ok(())
    }
}

/// Import job status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// Job ID.
    pub id: JobId,
    /// State.
    pub state: JobState,
    /// Bytes copied so far.
    pub completed_bytes: u64,
    /// Total bytes, when known.
    pub total_bytes: Option<u64>,
    /// New entry, present only when succeeded.
    pub wallpaper_id: Option<WallpaperId>,
    /// Terminal error, present only when failed or cancelled.
    pub error: Option<Error>,
}

impl From<Job> for JobWire {
    fn from(j: Job) -> Self {
        Self {
            id: j.id.into_string(),
            state: j.state.as_str().to_owned(),
            completed_bytes: j.completed_bytes,
            total_bytes: opt(j.total_bytes),
            wallpaper_id: opt(j.wallpaper_id.map(WallpaperId::into_string)),
            error: opt(j.error.map(Into::into)),
        }
    }
}

impl TryFrom<JobWire> for Job {
    type Error = ArgError;
    fn try_from(w: JobWire) -> Result<Self, ArgError> {
        let state = JobState::parse(&w.state).ok_or_else(|| ArgError::at("state"))?;
        let total_bytes = optional(w.total_bytes, "total_bytes")?;
        if total_bytes.is_some_and(|t| w.completed_bytes > t) {
            return Err(ArgError::at("completed_bytes"));
        }
        let wallpaper_id = optional(w.wallpaper_id, "wallpaper_id")?
            .map(|id| parse_id(&id, "wallpaper_id", WallpaperId::parse))
            .transpose()?;
        if wallpaper_id.is_some() != (state == JobState::Succeeded) {
            return Err(ArgError::at("wallpaper_id"));
        }
        let error = error_opt(w.error, "error")?;
        if error.is_some() && !matches!(state, JobState::Failed | JobState::Cancelled) {
            return Err(ArgError::at("error"));
        }
        if state == JobState::Failed && error.is_none() {
            return Err(ArgError::at("error"));
        }
        Ok(Self {
            id: parse_id(&w.id, "id", JobId::parse)?,
            state,
            completed_bytes: w.completed_bytes,
            total_bytes,
            wallpaper_id,
            error,
        })
    }
}

/// Size a `src_w × src_h` image to fit a box without distortion, each side at least 1.
#[must_use]
pub fn fit_box(src_w: u32, src_h: u32, box_w: u32, box_h: u32) -> (u32, u32) {
    if src_w == 0 || src_h == 0 || box_w == 0 || box_h == 0 {
        return (1, 1);
    }
    let (sw, sh, bw, bh) = (
        u64::from(src_w),
        u64::from(src_h),
        u64::from(box_w),
        u64::from(box_h),
    );
    // Scale = min(bw/sw, bh/sh); compare cross products to avoid floating point.
    let (w, h) = if bw * sh <= bh * sw {
        (bw, (sh * bw / sw).max(1))
    } else {
        ((sw * bh / sh).max(1), bh)
    };
    (
        u32::try_from(w.min(bw)).unwrap_or(box_w),
        u32::try_from(h.min(bh)).unwrap_or(box_h),
    )
}

impl Frame {
    /// Common payload invariants: each side ≥ 1, within the box, exactly `w × h × 4` bytes,
    /// at most 921,600 bytes.
    ///
    /// # Errors
    /// [`ArgError`] at the violated field.
    pub fn check_payload(&self, box_width: u32, box_height: u32) -> Result<(), ArgError> {
        if self.width == 0 || self.width > box_width.min(MAX_FRAME_WIDTH) {
            return Err(ArgError::at("width"));
        }
        if self.height == 0 || self.height > box_height.min(MAX_FRAME_HEIGHT) {
            return Err(ArgError::at("height"));
        }
        let expected = self.width as usize * self.height as usize * 4;
        if self.rgba_bytes.len() != expected || expected > MAX_FRAME_BYTES {
            return Err(ArgError::at("rgba_bytes"));
        }
        Ok(())
    }

    /// GetPoster response invariants: payload invariants and sequence 0.
    ///
    /// # Errors
    /// [`ArgError`] at the violated field.
    pub fn check_poster(&self, box_width: u32, box_height: u32) -> Result<(), ArgError> {
        self.check_payload(box_width, box_height)?;
        if self.sequence != 0 {
            return Err(ArgError::at("sequence"));
        }
        Ok(())
    }

    /// GetPreviewFrame response invariants: payload within 640 × 360, sequence ≥ 1 and
    /// greater than `after_sequence`.
    ///
    /// # Errors
    /// [`ArgError`] at the violated field.
    pub fn check_preview(&self, after_sequence: u64) -> Result<(), ArgError> {
        self.check_payload(MAX_FRAME_WIDTH, MAX_FRAME_HEIGHT)?;
        if self.sequence == 0 || self.sequence <= after_sequence {
            return Err(ArgError::at("sequence"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{PlaybackWire, ProfileWire, RevisionWire, SourceWire};

    const E: &str = "11111111-1111-4111-8111-111111111111";
    const A: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    const B: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    const C: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    const D: &str = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";

    fn frame(w: u32, h: u32, len: usize, seq: u64) -> Frame {
        Frame {
            width: w,
            height: h,
            sequence: seq,
            rgba_bytes: vec![0; len],
        }
    }

    #[test]
    fn short_payload_fails() {
        let f = frame(640, 360, 921_599, 0);
        assert_eq!(
            f.check_poster(640, 360).unwrap_err().field().as_str(),
            "rgba_bytes"
        );
        assert!(frame(640, 360, 921_600, 0).check_poster(640, 360).is_ok());
    }

    #[test]
    fn frame_dimension_and_box_rules() {
        assert!(frame(0, 1, 0, 0).check_poster(640, 360).is_err());
        assert!(frame(641, 1, 641 * 4, 0).check_poster(640, 360).is_err());
        assert!(
            frame(320, 181, 320 * 181 * 4, 0)
                .check_poster(320, 180)
                .is_err()
        );
        assert!(
            frame(1, 1, 4, 1).check_poster(1, 1).is_err(),
            "poster sequence must be 0"
        );
    }

    #[test]
    fn preview_sequence_rules() {
        assert!(frame(2, 2, 16, 0).check_preview(0).is_err());
        assert!(frame(2, 2, 16, 5).check_preview(5).is_err());
        assert!(frame(2, 2, 16, 6).check_preview(5).is_ok());
    }

    #[test]
    fn fit_box_keeps_aspect() {
        assert_eq!(fit_box(3440, 1440, 640, 360), (640, 267));
        assert_eq!(fit_box(1080, 1920, 640, 360), (202, 360));
        assert_eq!(fit_box(10, 10, 640, 360), (360, 360));
        assert_eq!(fit_box(10_000, 1, 640, 360), (640, 1));
    }

    fn status(recents: Vec<String>) -> StatusWire {
        StatusWire {
            api_major: 1,
            api_minor: 0,
            revision: RevisionWire {
                epoch: E.into(),
                number: 3,
            },
            capabilities: Capabilities::default(),
            default_profile: ProfileWire {
                source: SourceWire {
                    kind: "native".into(),
                    wallpaper_id: vec![],
                },
                playback: PlaybackWire {
                    mode: "playing".into(),
                    speed_milli: 1000,
                    fps: 30,
                },
                scaling: "fill".into(),
            },
            outputs: vec![],
            recents,
            reduced_motion_enabled: vec![],
            service_error: vec![],
        }
    }

    #[test]
    fn recents_at_most_three_distinct() {
        assert!(Status::try_from(status(vec![A.into(), B.into(), C.into()])).is_ok());
        assert_eq!(
            Status::try_from(status(vec![A.into(), B.into(), C.into(), D.into()]))
                .unwrap_err()
                .field()
                .as_str(),
            "recents"
        );
        assert_eq!(
            Status::try_from(status(vec![A.into(), A.into()]))
                .unwrap_err()
                .field()
                .as_str(),
            "recents[1]"
        );
    }

    #[test]
    fn job_invariants() {
        let ok = JobWire {
            id: A.into(),
            state: "succeeded".into(),
            completed_bytes: 10,
            total_bytes: vec![10],
            wallpaper_id: vec![B.into()],
            error: vec![],
        };
        assert!(Job::try_from(ok.clone()).is_ok());
        let no_id = JobWire {
            wallpaper_id: vec![],
            ..ok.clone()
        };
        assert!(Job::try_from(no_id).is_err());
        let over = JobWire {
            completed_bytes: 11,
            ..ok.clone()
        };
        assert!(Job::try_from(over).is_err());
        let failed_without_error = JobWire {
            state: "failed".into(),
            wallpaper_id: vec![],
            ..ok.clone()
        };
        assert!(Job::try_from(failed_without_error).is_err());
        let interrupted = JobWire {
            state: "interrupted".into(),
            ..ok
        };
        assert!(Job::try_from(interrupted).is_err());
    }

    #[test]
    fn page_check() {
        let rev = Revision::try_from(RevisionWire {
            epoch: E.into(),
            number: 1,
        })
        .unwrap();
        let page = WallpaperPage {
            entries: vec![],
            next_offset: Some(5),
            revision: rev.clone(),
        };
        assert!(page.check_against(0, 10, &rev).is_err());
        let page = WallpaperPage {
            entries: vec![],
            next_offset: None,
            revision: rev.clone(),
        };
        assert!(page.check_against(0, 10, &rev).is_ok());
    }

    #[test]
    fn output_debug_redacts_serial() {
        let o = OutputWire {
            id: A.into(),
            connector: "DP-1".into(),
            make: vec!["DEL".into()],
            model: vec!["DELL U2720Q".into()],
            serial: vec!["SECRET-SERIAL-123".into()],
            connected: true,
            overrides: crate::wire::OverridesWire::default(),
            effective_profile: status(vec![]).default_profile,
            presentation_state: "native".into(),
            error: vec![],
        };
        assert!(!format!("{o:?}").contains("SECRET-SERIAL-123"));
        let domain = Output::try_from(o.clone()).unwrap();
        assert!(!format!("{domain:?}").contains("SECRET-SERIAL-123"));
        let mut s = status(vec![]);
        s.outputs.push(o);
        assert!(!format!("{s:?}").contains("SECRET-SERIAL-123"));
        let s = Status::try_from(s).unwrap();
        assert!(!format!("{s:?}").contains("SECRET-SERIAL-123"));
        assert!(format!("{s:?}").contains("DELL U2720Q"));
    }

    #[test]
    fn normalise_cleans_edid_text() {
        assert_eq!(
            normalise_text("DELL U2720Q\n", 120).as_deref(),
            Some("DELL U2720Q")
        );
        assert_eq!(normalise_text(" \n\t", 120), None);
        assert_eq!(
            normalise_text(&"x".repeat(200), 120)
                .unwrap()
                .chars()
                .count(),
            120
        );
        assert_eq!(normalise_text("a\u{7}b", 120).as_deref(), Some("a b"));
    }

    #[test]
    fn wallpaper_text_bounds() {
        let w = WallpaperWire {
            id: A.into(),
            title: "x".repeat(121),
            author: vec![],
            license: vec![],
            source: vec![],
            asset_types: vec!["image".into()],
            availability: "available".into(),
            encoded_bytes: 1,
        };
        assert_eq!(
            Wallpaper::try_from(w.clone()).unwrap_err().field().as_str(),
            "title"
        );
        let w2 = WallpaperWire {
            title: "é".repeat(120),
            ..w.clone()
        };
        assert!(Wallpaper::try_from(w2).is_ok());
        let w3 = WallpaperWire {
            title: "ok".into(),
            asset_types: vec!["image".into(), "image".into()],
            ..w
        };
        assert!(Wallpaper::try_from(w3).is_err());
    }
}
