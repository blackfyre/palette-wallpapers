//! Durable state (handover §4.5): the schema, semantic validation and the atomic store.
//!
//! The state file is authoritative for library membership. It holds no animation phase and
//! no revision epoch. Writes follow the commit contract: exclusive same-directory temporary
//! file, validate, flush, keep the previous validated file, atomic rename, directory sync, and
//! only then acknowledge.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ipc_contract::wire::{OverridesWire, PlaybackWire, ProfileWire, SourceWire};
use ipc_contract::{
    AssetType, Fps, OutputId, Overrides, Playback, PlaybackMode, Profile, Scaling, Source,
    SpeedMilli, WallpaperId,
};
use serde::{Deserialize, Serialize};

use crate::util::{self, sync_dir, write_new_synced};

/// Supported state schema.
pub const SCHEMA_VERSION: u32 = 1;
/// Library entry limit (handover §3.1).
pub const MAX_ENTRIES: usize = 1000;
/// Library encoded-size limit: 2 GiB.
pub const MAX_LIBRARY_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Retained disconnected profiles with overrides.
pub const MAX_RETAINED_OUTPUTS: usize = 64;
/// Receipts kept at most.
pub const MAX_RECEIPTS: usize = 256;
/// Receipt retention: 7 days.
pub const RECEIPT_TTL_SECS: u64 = 7 * 24 * 3600;
/// Bounded list of directories whose deletion failed.
pub const MAX_PENDING_CLEANUP: usize = 1000;

/// The durable state document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// Always [`SCHEMA_VERSION`] after load.
    pub schema_version: u32,
    /// Library membership and validated metadata.
    pub library: Vec<Entry>,
    /// Default profile.
    pub default_profile: ProfileRec,
    /// Known outputs: identity mapping and explicit overrides.
    pub outputs: Vec<OutputRec>,
    /// At most three distinct wallpaper IDs, newest first.
    pub recents: Vec<String>,
    /// Bounded import receipts.
    pub receipts: Vec<Receipt>,
    /// Durable in-flight import marker.
    pub inflight: Option<Inflight>,
    /// Removed entries whose directories still await deletion.
    pub pending_cleanup: Vec<String>,
    /// Interim native adapter (issue #34): prior cosmic-bg values to restore.
    pub native_snapshot: Vec<NativeKey>,
}

/// One library entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Wallpaper ID; also the managed directory name.
    pub id: String,
    /// Title, 1–120 code points.
    pub title: String,
    /// Author.
    pub author: Option<String>,
    /// Licence.
    pub license: Option<String>,
    /// Source attribution.
    pub source: Option<String>,
    /// Distinct asset types.
    pub asset_types: Vec<String>,
    /// Encoded bytes of all files.
    pub encoded_bytes: u64,
    /// Files in the managed directory (relative), with their sizes, `scene.json` first.
    pub files: Vec<FileRec>,
    /// Whether the scene is a single still layer that cosmic-bg can show natively.
    pub native_still: Option<NativeStill>,
}

/// One managed file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRec {
    /// Relative path inside the entry directory.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
}

/// The file cosmic-bg can show for a still scene, and the canvas background for `fit`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeStill {
    /// Relative path of the image file.
    pub file: String,
    /// Canvas background, RGB.
    pub background: [u8; 3],
}

/// A stored profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileRec {
    /// `native` or a wallpaper ID.
    pub source: SourceRec,
    /// Playback mode.
    pub mode: String,
    /// Speed.
    pub speed_milli: u32,
    /// Frame cap.
    pub fps: u32,
    /// Scaling.
    pub scaling: String,
}

/// A stored source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRec {
    /// `native` or `managed`.
    pub kind: String,
    /// Present only for managed.
    pub wallpaper_id: Option<String>,
}

/// Stored overrides; absent = inherit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverridesRec {
    /// Source.
    pub source: Option<SourceRec>,
    /// Mode.
    pub mode: Option<String>,
    /// Speed.
    pub speed_milli: Option<u32>,
    /// Frame cap.
    pub fps: Option<u32>,
    /// Scaling.
    pub scaling: Option<String>,
}

/// A known output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputRec {
    /// Persistent output ID.
    pub id: String,
    /// Last connector name.
    pub connector: String,
    /// Make.
    pub make: Option<String>,
    /// Model.
    pub model: Option<String>,
    /// Serial; never logged or exported.
    pub serial: Option<String>,
    /// Explicit overrides.
    pub overrides: OverridesRec,
}

/// A terminal import receipt. The external path is not stored, only its fingerprint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// SHA-256 of kind and exact path, hexadecimal.
    pub fingerprint: String,
    /// Client request ID.
    pub request_id: String,
    /// Job ID.
    pub job_id: String,
    /// `succeeded`, `failed` or `cancelled`.
    pub state: String,
    /// New entry for a success.
    pub wallpaper_id: Option<String>,
    /// Error code for a failure or cancellation.
    pub error_code: Option<String>,
    /// Diagnostics reference for a failure.
    pub reference: Option<String>,
    /// Bytes copied.
    pub completed_bytes: u64,
    /// Total bytes when known.
    pub total_bytes: Option<u64>,
    /// Completion time, Unix seconds.
    pub completed_at: u64,
}

/// An import accepted but not finished.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inflight {
    /// Fingerprint.
    pub fingerprint: String,
    /// Request ID.
    pub request_id: String,
    /// Job ID; also the staging directory name.
    pub job_id: String,
}

/// One cosmic-bg key as it was before the service first wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeKey {
    /// cosmic-config name, such as `com.system76.CosmicBackground.Dark`.
    pub config: String,
    /// Key, such as `all` or `output.DP-1`.
    pub key: String,
    /// Previous file content; `None` when the key did not exist.
    pub previous: Option<String>,
    /// File content the service last wrote; `None` until the write is confirmed. A restore
    /// leaves the key alone when its current content differs, because native settings changed
    /// it since (spec `wallpaper-profiles`, "Native settings stay authoritative").
    pub written: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            library: Vec::new(),
            default_profile: ProfileRec::from_profile(&initial_profile()),
            outputs: Vec::new(),
            recents: Vec::new(),
            receipts: Vec::new(),
            inflight: None,
            pending_cleanup: Vec::new(),
            native_snapshot: Vec::new(),
        }
    }
}

/// Initial default profile: native, playing, 1×, 30 FPS, fill (handover §2.4).
#[must_use]
pub fn initial_profile() -> Profile {
    Profile {
        source: Source::Native,
        playback: Playback {
            mode: PlaybackMode::Playing,
            speed_milli: SpeedMilli::NORMAL,
            fps: Fps::new(30).expect("30 is permitted"),
        },
        scaling: Scaling::Fill,
    }
}

impl SourceRec {
    /// From the domain type.
    #[must_use]
    pub fn from_source(s: &Source) -> Self {
        let w = SourceWire::from(s.clone());
        Self {
            kind: w.kind,
            wallpaper_id: w.wallpaper_id.into_iter().next(),
        }
    }
}

impl ProfileRec {
    /// From the domain type.
    #[must_use]
    pub fn from_profile(p: &Profile) -> Self {
        Self {
            source: SourceRec::from_source(&p.source),
            mode: p.playback.mode.as_str().to_owned(),
            speed_milli: p.playback.speed_milli.get(),
            fps: p.playback.fps.get(),
            scaling: p.scaling.as_str().to_owned(),
        }
    }

    /// To the domain type.
    ///
    /// # Errors
    /// When the record is invalid.
    pub fn to_profile(&self) -> Result<Profile, String> {
        Profile::try_from(ProfileWire {
            source: SourceWire {
                kind: self.source.kind.clone(),
                wallpaper_id: self.source.wallpaper_id.clone().into_iter().collect(),
            },
            playback: PlaybackWire {
                mode: self.mode.clone(),
                speed_milli: self.speed_milli,
                fps: self.fps,
            },
            scaling: self.scaling.clone(),
        })
        .map_err(|e| e.to_string())
    }
}

impl OverridesRec {
    /// From the domain type.
    #[must_use]
    pub fn from_overrides(o: &Overrides) -> Self {
        Self {
            source: o.source.as_ref().map(SourceRec::from_source),
            mode: o.mode.map(|m| m.as_str().to_owned()),
            speed_milli: o.speed_milli.map(SpeedMilli::get),
            fps: o.fps.map(Fps::get),
            scaling: o.scaling.map(|s| s.as_str().to_owned()),
        }
    }

    /// To the domain type.
    ///
    /// # Errors
    /// When the record is invalid.
    pub fn to_overrides(&self) -> Result<Overrides, String> {
        Overrides::try_from(OverridesWire {
            source: self
                .source
                .iter()
                .map(|s| SourceWire {
                    kind: s.kind.clone(),
                    wallpaper_id: s.wallpaper_id.clone().into_iter().collect(),
                })
                .collect(),
            mode: self.mode.clone().into_iter().collect(),
            speed_milli: self.speed_milli.into_iter().collect(),
            fps: self.fps.into_iter().collect(),
            scaling: self.scaling.clone().into_iter().collect(),
        })
        .map_err(|e| e.to_string())
    }
}

impl State {
    /// Semantic validation before adopting a state (handover §4.5).
    ///
    /// # Errors
    /// A short reason; never a path or user text.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err("schema_version".into());
        }
        if self.library.len() > MAX_ENTRIES {
            return Err("library.size".into());
        }
        let mut ids = HashSet::new();
        for e in &self.library {
            WallpaperId::parse(&e.id).map_err(|_| "library.id")?;
            if !ids.insert(e.id.as_str()) {
                return Err("library.duplicate".into());
            }
            let count = e.title.chars().count();
            if count == 0 || count > 120 {
                return Err("library.title".into());
            }
            if e.asset_types.is_empty()
                || e.asset_types.iter().any(|a| AssetType::parse(a).is_none())
            {
                return Err("library.asset_types".into());
            }
            if e.files.is_empty()
                || e.files
                    .iter()
                    .any(|f| scene_core::manifest::check_path_syntax(&f.path).is_err())
            {
                return Err("library.files".into());
            }
            if let Some(n) = &e.native_still
                && !e.files.iter().any(|f| f.path == n.file)
            {
                return Err("library.native_still".into());
            }
        }
        let known = |id: &str| ids.contains(id);
        let default = self.default_profile.to_profile()?;
        if let Source::Managed(id) = &default.source
            && !known(id.as_str())
        {
            return Err("default_profile.source".into());
        }
        let mut out_ids = HashSet::new();
        for o in &self.outputs {
            OutputId::parse(&o.id).map_err(|_| "outputs.id")?;
            if !out_ids.insert(o.id.as_str()) {
                return Err("outputs.duplicate".into());
            }
            let ov = o.overrides.to_overrides()?;
            if let Some(Source::Managed(id)) = &ov.source
                && !known(id.as_str())
            {
                return Err("outputs.source".into());
            }
        }
        if self.recents.len() > 3 {
            return Err("recents.size".into());
        }
        let mut seen = HashSet::new();
        for r in &self.recents {
            if !known(r) || !seen.insert(r) {
                return Err("recents.entry".into());
            }
        }
        if self.receipts.len() > MAX_RECEIPTS {
            return Err("receipts.size".into());
        }
        for c in &self.pending_cleanup {
            WallpaperId::parse(c).map_err(|_| "pending_cleanup")?;
        }
        if self.pending_cleanup.len() > MAX_PENDING_CLEANUP {
            return Err("pending_cleanup.size".into());
        }
        Ok(())
    }

    /// The entry with `id`.
    #[must_use]
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.library.iter().find(|e| e.id == id)
    }
}

/// Outcome of loading.
#[derive(Debug)]
pub enum Loaded {
    /// No state file: first start.
    Fresh,
    /// A valid state.
    Valid(Box<State>),
    /// Newer or invalid state: run read-only in native mode, file untouched.
    ReadOnly(&'static str),
}

/// Parses and validates state bytes. Duplicate keys and unknown fields are rejected.
///
/// # Errors
/// A short reason.
pub fn parse(bytes: &[u8]) -> Result<State, &'static str> {
    // Check the version first so that a newer schema is reported as such.
    #[derive(Deserialize)]
    struct Version {
        schema_version: u32,
    }
    let v: Version = serde_json::from_slice(bytes).map_err(|_| "invalid")?;
    if v.schema_version > SCHEMA_VERSION {
        return Err("newer");
    }
    if v.schema_version < SCHEMA_VERSION {
        // No older schema exists; forward-only migrations go here when one does.
        return Err("unsupported");
    }
    let state: State = serde_json::from_slice(bytes).map_err(|_| "invalid")?;
    state.validate().map_err(|_| "invalid")?;
    Ok(state)
}

/// Failure points that tests can inject (disk full, sync failure).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Writing the temporary file fails (for example ENOSPC).
    Write,
    /// The directory sync after the rename fails.
    DirSync,
}

/// Why a commit was not acknowledged.
#[derive(Debug)]
pub enum CommitError {
    /// Nothing changed on disk; the previous state is intact.
    NotWritten(io::Error),
    /// The rename happened but durability is uncertain; the caller reloads and verifies.
    Uncertain(io::Error),
}

/// The state store.
#[derive(Debug)]
pub struct Store {
    file: PathBuf,
    previous: PathBuf,
    dir: PathBuf,
    /// Test-only fault injection.
    pub fault: Option<Fault>,
}

impl Store {
    /// A store for `file`, keeping the previous snapshot in `previous` (same directory).
    #[must_use]
    pub fn new(file: &Path, previous: &Path) -> Self {
        Self {
            file: file.to_path_buf(),
            previous: previous.to_path_buf(),
            dir: file
                .parent()
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf),
            fault: None,
        }
    }

    /// Loads the state.
    ///
    /// # Errors
    /// I/O errors other than a missing file.
    pub fn load(&self) -> io::Result<Loaded> {
        match fs::read(&self.file) {
            Ok(bytes) => Ok(match parse(&bytes) {
                Ok(s) => Loaded::Valid(Box::new(s)),
                Err(reason) => Loaded::ReadOnly(reason),
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // A crash between moving the old file aside and renaming the new one cannot
                // happen (we copy, not move), but an operator may have deleted the file.
                Ok(Loaded::Fresh)
            }
            Err(e) => Err(e),
        }
    }

    /// Commits `state` durably.
    ///
    /// # Errors
    /// [`CommitError`]; on `NotWritten` the previous state is intact.
    pub fn commit(&self, state: &State) -> Result<(), CommitError> {
        let bytes = serde_json::to_vec_pretty(state)
            .map_err(|e| CommitError::NotWritten(io::Error::other(e)))?;
        // Validate exactly what will be written.
        parse(&bytes).map_err(|r| CommitError::NotWritten(io::Error::other(r)))?;
        let tmp = self
            .dir
            .join(format!(".state.{}.tmp", util::hex(&util::random_bytes())));
        let write = || -> io::Result<()> {
            if self.fault == Some(Fault::Write) {
                return Err(io::Error::from_raw_os_error(28)); // ENOSPC
            }
            write_new_synced(&tmp, &bytes)
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(CommitError::NotWritten(e));
        }
        // Keep the previous validated state for diagnostics and recovery.
        if let Ok(old) = fs::read(&self.file)
            && parse(&old).is_ok()
        {
            let prev_tmp = self
                .dir
                .join(format!(".prev.{}.tmp", util::hex(&util::random_bytes())));
            if write_new_synced(&prev_tmp, &old).is_ok() {
                let _ = fs::rename(&prev_tmp, &self.previous);
            } else {
                let _ = fs::remove_file(&prev_tmp);
            }
        }
        if let Err(e) = fs::rename(&tmp, &self.file) {
            let _ = fs::remove_file(&tmp);
            return Err(CommitError::NotWritten(e));
        }
        let synced = if self.fault == Some(Fault::DirSync) {
            Err(io::Error::from_raw_os_error(5)) // EIO
        } else {
            sync_dir(&self.dir)
        };
        synced.map_err(CommitError::Uncertain)
    }

    /// After an uncertain commit: reload and check whether `expected` is on disk.
    #[must_use]
    pub fn verify(&self, expected: &State) -> bool {
        matches!(self.load(), Ok(Loaded::Valid(s)) if *s == *expected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("pw-state-{}", util::hex(&util::random_bytes())));
        util::private_dir(&d).unwrap();
        d
    }

    #[test]
    fn fresh_then_commit_then_load() {
        let d = tmpdir();
        let store = Store::new(&d.join("state.json"), &d.join("prev.json"));
        assert!(matches!(store.load().unwrap(), Loaded::Fresh));
        let s = State::default();
        store.commit(&s).unwrap();
        assert!(matches!(store.load().unwrap(), Loaded::Valid(ref x) if **x == s));
        let mut s2 = s.clone();
        s2.default_profile.fps = 60;
        store.commit(&s2).unwrap();
        // The previous snapshot holds the first state.
        assert_eq!(parse(&fs::read(d.join("prev.json")).unwrap()).unwrap(), s);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn disk_full_keeps_previous_state_and_reports_failure() {
        let d = tmpdir();
        let mut store = Store::new(&d.join("state.json"), &d.join("prev.json"));
        let s = State::default();
        store.commit(&s).unwrap();
        store.fault = Some(Fault::Write);
        let mut s2 = s.clone();
        s2.default_profile.fps = 60;
        assert!(matches!(store.commit(&s2), Err(CommitError::NotWritten(_))));
        store.fault = None;
        assert!(matches!(store.load().unwrap(), Loaded::Valid(ref x) if **x == s));
        // No temporary files are left behind.
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn sync_failure_is_uncertain_and_verifiable() {
        let d = tmpdir();
        let mut store = Store::new(&d.join("state.json"), &d.join("prev.json"));
        store.fault = Some(Fault::DirSync);
        let s = State::default();
        assert!(matches!(store.commit(&s), Err(CommitError::Uncertain(_))));
        assert!(store.verify(&s));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn newer_and_corrupt_state_are_read_only_and_untouched() {
        let d = tmpdir();
        let file = d.join("state.json");
        let store = Store::new(&file, &d.join("prev.json"));
        let mut v = serde_json::to_value(State::default()).unwrap();
        v["schema_version"] = 2.into();
        let newer = serde_json::to_vec(&v).unwrap();
        fs::write(&file, &newer).unwrap();
        assert!(matches!(store.load().unwrap(), Loaded::ReadOnly("newer")));
        assert_eq!(fs::read(&file).unwrap(), newer);
        fs::write(&file, b"{\"schema_version\":1,").unwrap();
        assert!(matches!(store.load().unwrap(), Loaded::ReadOnly("invalid")));
        // Duplicate key.
        let dup = br#"{"schema_version":1,"schema_version":1}"#;
        fs::write(&file, dup).unwrap();
        assert!(matches!(store.load().unwrap(), Loaded::ReadOnly(_)));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn semantic_validation_rejects_dangling_references() {
        let mut s = State::default();
        s.recents
            .push("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".into());
        assert!(s.validate().is_err());
        let mut s = State::default();
        s.default_profile.source = SourceRec {
            kind: "managed".into(),
            wallpaper_id: Some("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".into()),
        };
        assert!(s.validate().is_err());
    }
}
