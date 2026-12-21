//! Interim native still adapter (issue #34, decision by the overseer pending G1).
//!
//! A still wallpaper is shown by writing the stock cosmic-bg configuration through
//! cosmic-config, the same keys and format COSMIC Settings writes, in the configuration of both
//! theme modes (dark and light), so that a mode switch neither shows a stale picture nor escapes
//! a restore. The service never starts, stops or replaces cosmic-bg. Before the first write to a
//! key the prior file content and mode are recorded durably in their own snapshot file, and
//! "restore native" puts them back. A key that is a symbolic link (a dotfile manager's) is never
//! written; the adapter refuses and the output reports degraded.
//! A key whose content changed since our last write was edited by native settings; the edit wins
//! (spec `wallpaper-profiles`, "Native settings stay authoritative"). Theme bundles are not
//! synchronised (limitation recorded in issue #34).

use std::path::PathBuf;

use cosmic_config::{Config, ConfigGet, ConfigSet};
use ipc_contract::Scaling;
use serde::{Deserialize, Serialize};

use crate::state::NativeKey;

/// cosmic-bg configuration version (cosmic-bg-config 1.12.0).
const BG_VERSION: u64 = 1;
/// Every mode configuration cosmic-bg 1.12.0 reads.
pub const CONFIGS: [&str; 2] = [
    "com.system76.CosmicBackground.Dark",
    "com.system76.CosmicBackground.Light",
];
const SAME_ON_ALL: &str = "same-on-all";
const BACKGROUNDS: &str = "backgrounds";
const ALL: &str = "all";
/// Upper bound when reading a key file.
const MAX_KEY_BYTES: u64 = 256 * 1024;

/// Mirror of cosmic-bg-config's `Entry` (1.12.0), field for field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    output: String,
    source: Source,
    #[serde(default)]
    filter_by_theme: bool,
    rotation_frequency: u64,
    #[serde(default = "default_transition")]
    transition_duration: u64,
    #[serde(default)]
    filter_method: FilterMethod,
    #[serde(default)]
    scaling_mode: ScalingMode,
    #[serde(default)]
    sampling_method: SamplingMethod,
}

const fn default_transition() -> u64 {
    500
}

impl Entry {
    /// A new entry with cosmic-bg-config 1.12.0 `Entry::new` defaults, as COSMIC Settings
    /// creates one. Used only when no existing entry parses.
    fn new(source: Source) -> Self {
        Self {
            output: String::new(),
            source,
            filter_by_theme: false,
            rotation_frequency: 900,
            transition_duration: default_transition(),
            filter_method: FilterMethod::default(),
            scaling_mode: ScalingMode::default(),
            sampling_method: SamplingMethod::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Source {
    Path(PathBuf),
    Color(Color),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Color {
    Single([f32; 3]),
    Gradient(Gradient),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Gradient {
    colors: Vec<[f32; 3]>,
    radius: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum FilterMethod {
    Nearest,
    Linear,
    #[default]
    Lanczos,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
enum ScalingMode {
    Fit([f32; 3]),
    Stretch,
    #[default]
    Zoom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum SamplingMethod {
    #[default]
    Alphanumeric,
    Random,
}

/// A still image the service wants cosmic-bg to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    /// Absolute path of the managed image file.
    pub path: PathBuf,
    /// Requested scaling.
    pub scaling: Scaling,
    /// Canvas background, used for letterboxing with `fit`.
    pub background: [u8; 3],
}

/// What one connected output wants.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// No source override: follows the default.
    Inherit,
    /// Explicit native source.
    Native,
    /// Explicit managed still.
    Managed(Still),
}

/// The desired native picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Desired {
    /// Default profile's still, or `None` for native.
    pub default: Option<Still>,
    /// Connected outputs by connector name.
    pub outputs: Vec<(String, Want)>,
}

/// Failure of a native configuration operation. Carries no path.
#[derive(Debug, PartialEq, Eq)]
pub struct NativeError(pub std::io::ErrorKind);

impl From<cosmic_config::Error> for NativeError {
    fn from(e: cosmic_config::Error) -> Self {
        match e {
            cosmic_config::Error::Io(io) => Self(io.kind()),
            _ => Self(std::io::ErrorKind::InvalidData),
        }
    }
}

impl From<std::io::Error> for NativeError {
    fn from(e: std::io::Error) -> Self {
        Self(e.kind())
    }
}

/// Access to the cosmic-bg configuration.
pub struct CosmicBg {
    /// `None` uses the user's XDG configuration; a path is a test root.
    root: Option<PathBuf>,
}

impl CosmicBg {
    /// The user's configuration.
    #[must_use]
    pub fn user() -> Self {
        Self { root: None }
    }

    /// A configuration under `root` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn at(root: &std::path::Path) -> Self {
        Self {
            root: Some(root.to_owned()),
        }
    }

    fn open(&self, name: &str, version: u64) -> Result<Config, NativeError> {
        Ok(match &self.root {
            None => Config::new(name, version)?,
            Some(root) => Config::with_custom_path(name, version, root.clone())?,
        })
    }

    fn key_path(&self, config: &str, key: &str) -> Result<PathBuf, NativeError> {
        let c = self.open(config, BG_VERSION)?;
        let dir = c
            .user_path()
            .ok_or(NativeError(std::io::ErrorKind::NotFound))?;
        Ok(dir.join(key))
    }

    /// Current raw content of a key, `None` when the file does not exist.
    ///
    /// # Errors
    /// I/O failure other than absence.
    pub fn read_raw(&self, config: &str, key: &str) -> Result<Option<String>, NativeError> {
        use std::io::Read;
        let path = self.key_path(config, key)?;
        match std::fs::File::open(&path) {
            Ok(f) => {
                let mut text = String::new();
                f.take(MAX_KEY_BYTES + 1).read_to_string(&mut text)?;
                if text.len() as u64 > MAX_KEY_BYTES {
                    // Never snapshot or restore a truncated key.
                    return Err(NativeError(std::io::ErrorKind::FileTooLarge));
                }
                Ok(Some(text))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The key file's permission bits, `None` when absent.
    /// `Err(Unsupported)` when the key is a symbolic link.
    fn key_mode(&self, config: &str, key: &str) -> Result<Option<u32>, NativeError> {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::symlink_metadata(self.key_path(config, key)?) {
            Ok(m) if m.file_type().is_symlink() => {
                Err(NativeError(std::io::ErrorKind::Unsupported))
            }
            Ok(m) => Ok(Some(m.permissions().mode() & 0o7777)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Writes raw content back with `mode`, or removes the key for `None`. Atomic replace.
    fn write_raw(
        &self,
        config: &str,
        key: &str,
        value: Option<&str>,
        mode: Option<u32>,
    ) -> Result<(), NativeError> {
        let path = self.key_path(config, key)?;
        match value {
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            },
            Some(text) => {
                let tmp = path.with_file_name(format!(".{key}.palette-wallpapers.tmp"));
                let _ = std::fs::remove_file(&tmp);
                let result = (|| {
                    use std::os::unix::fs::PermissionsExt;
                    let mut f = crate::util::create_exclusive(&tmp)?;
                    f.set_permissions(std::fs::Permissions::from_mode(mode.unwrap_or(0o644)))?;
                    std::io::Write::write_all(&mut f, text.as_bytes())?;
                    f.sync_all()?;
                    std::fs::rename(&tmp, &path)
                })();
                if result.is_err() {
                    let _ = std::fs::remove_file(&tmp);
                }
                Ok(result?)
            }
        }
    }

    fn get<T: serde::de::DeserializeOwned>(&self, config: &str, key: &str) -> Option<T> {
        self.open(config, BG_VERSION).ok()?.get::<T>(key).ok()
    }

    fn set<T: Serialize>(&self, config: &str, key: &str, value: &T) -> Result<(), NativeError> {
        Ok(self.open(config, BG_VERSION)?.set(key, value)?)
    }
}

/// One planned key operation.
#[derive(Clone, Debug, PartialEq)]
enum Op {
    SameOnAll(bool),
    Backgrounds(Vec<String>),
    Entry(Entry),
    Restore,
}

fn output_key(connector: &str) -> String {
    format!("output.{connector}")
}

fn rgb(c: [u8; 3]) -> [f32; 3] {
    c.map(|v| f32::from(v) / 255.0)
}

fn scaling_mode(still: &Still) -> ScalingMode {
    match still.scaling {
        Scaling::Fill => ScalingMode::Zoom,
        // cosmic-bg has no centre or integer fit; fit is the closest that shows the whole image.
        Scaling::Fit | Scaling::Centre | Scaling::IntegerFit => {
            ScalingMode::Fit(rgb(still.background))
        }
    }
}

/// The current entry of `key` (the user's, else the system default), `None` when absent or
/// unparseable. An unparseable key is reported, never silently treated as absent.
fn existing_entry(bg: &CosmicBg, config: &str, key: &str) -> Option<Entry> {
    match bg.open(config, BG_VERSION).ok()?.get::<Entry>(key) {
        Ok(e) => Some(e),
        Err(e) => {
            if e.is_err() {
                crate::diag::log("native.entry_unparsed", &[]);
            }
            None
        }
    }
}

/// Native (pre-service) content of a key: the snapshot when the service touched it, else current.
/// Builds the key plan for `desired`. Pure apart from reads.
fn plan(
    bg: &CosmicBg,
    snapshot: &[NativeKey],
    config: &str,
    desired: &Desired,
) -> Vec<(String, Op)> {
    let base = |key: &str, still: &Still| {
        // Change only what the still needs (output, source, scaling) and keep every other field
        // of the current entry: rotation_frequency, transition_duration, filter_method,
        // sampling_method and filter_by_theme (issue #50). Defaults apply only when neither this
        // key nor `all` parses; the raw prior content is in the snapshot either way.
        let mut e: Entry = existing_entry(bg, config, key)
            .or_else(|| existing_entry(bg, config, ALL))
            .unwrap_or_else(|| Entry::new(Source::Color(Color::Single([0.0; 3]))));
        e.output = key.strip_prefix("output.").unwrap_or(key).to_owned();
        e.source = Source::Path(still.path.clone());
        e.scaling_mode = scaling_mode(still);
        e
    };
    let per_output = desired.outputs.iter().any(|(_, w)| *w != Want::Inherit);
    let mut ops: Vec<(String, Op)> = Vec::new();
    if per_output {
        ops.push((SAME_ON_ALL.into(), Op::SameOnAll(false)));
        ops.push((
            ALL.into(),
            match &desired.default {
                Some(s) => Op::Entry(base(ALL, s)),
                None => Op::Restore,
            },
        ));
        let native_same: bool = native_get(bg, snapshot, config, SAME_ON_ALL).unwrap_or(true);
        let native_list: Vec<String> =
            native_get(bg, snapshot, config, BACKGROUNDS).unwrap_or_default();
        let mut list = native_list.clone();
        for (connector, want) in &desired.outputs {
            let key = output_key(connector);
            let effective = match want {
                Want::Inherit => desired.default.clone(),
                Want::Native => None,
                Want::Managed(s) => Some(s.clone()),
            };
            let op = match effective {
                Some(s) => Op::Entry(base(&key, &s)),
                None if !native_same && native_list.contains(connector) => Op::Restore,
                None => match native_get::<Entry>(bg, snapshot, config, ALL) {
                    Some(mut e) => {
                        e.output.clone_from(connector);
                        Op::Entry(e)
                    }
                    None => Op::Restore,
                },
            };
            ops.push((key, op));
            if !list.contains(connector) {
                list.push(connector.clone());
            }
        }
        ops.push((BACKGROUNDS.into(), Op::Backgrounds(list)));
    } else if let Some(s) = &desired.default {
        ops.push((SAME_ON_ALL.into(), Op::SameOnAll(true)));
        ops.push((ALL.into(), Op::Entry(base(ALL, s))));
    }
    // Every other key the service touched in this configuration goes back to native.
    for k in snapshot.iter().filter(|k| k.config == config) {
        if !ops.iter().any(|(key, _)| *key == k.key) {
            ops.push((k.key.clone(), Op::Restore));
        }
    }
    ops
}

/// Native value of a key, typed. Reads the snapshot text through a scratch config so the same
/// parser as cosmic-bg is used.
fn native_get<T: serde::de::DeserializeOwned>(
    bg: &CosmicBg,
    snapshot: &[NativeKey],
    config: &str,
    key: &str,
) -> Option<T> {
    match snapshot.iter().find(|k| k.config == config && k.key == key) {
        None => bg.get(config, key),
        Some(k) => {
            let text = k.previous.as_ref()?;
            let dir = Scratch(scratch_dir().ok()?);
            let scratch = Config::with_custom_path("scratch", 1, dir.0.clone()).ok()?;
            let path = scratch.user_path()?.join("value");
            std::fs::write(&path, text).ok()?;
            scratch.get_local::<T>("value").ok()
        }
    }
}

/// Removes the scratch directory on every return path.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir() -> std::io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!(
        "palette-wallpapers-scratch-{}",
        crate::util::hex(&crate::util::random_bytes()[..8])
    ));
    crate::util::private_dir(&dir)?;
    Ok(dir)
}

/// Applies `desired` to every mode configuration (dark and light). `snapshot` is the durable
/// record; `persist` is called with the updated record before any configuration write so a crash
/// cannot lose the prior values.
///
/// # Errors
/// The first failing write; keys written before it stay recorded. `Unsupported` when a key to
/// write is a symbolic link; nothing is written then.
pub fn apply(
    bg: &CosmicBg,
    snapshot: &mut Vec<NativeKey>,
    desired: &Desired,
    mut persist: impl FnMut(&[NativeKey]) -> Result<(), NativeError>,
) -> Result<(), NativeError> {
    let mut ops: Vec<(String, String, Op)> = Vec::new();
    for config in CONFIGS {
        for (key, op) in plan(bg, snapshot, config, desired) {
            ops.push((config.to_owned(), key, op));
        }
    }
    // Keys recorded for a configuration this version no longer manages go back too.
    for k in snapshot.iter() {
        if !ops
            .iter()
            .any(|(c, key, _)| *c == k.config && *key == k.key)
        {
            ops.push((k.config.clone(), k.key.clone(), Op::Restore));
        }
    }

    // 1. Refuse symbolic links, record prior values and modes durably for every key about to
    //    be written for the first time, and adopt native edits made since our last write.
    let mut dirty = false;
    for (config, key, op) in &ops {
        if *op == Op::Restore {
            continue;
        }
        let mode = bg.key_mode(config, key)?;
        let current = bg.read_raw(config, key)?;
        match snapshot
            .iter_mut()
            .find(|k| k.config == *config && k.key == *key)
        {
            None => {
                snapshot.push(NativeKey {
                    config: config.clone(),
                    key: key.clone(),
                    previous: current,
                    mode,
                    written: None,
                });
                dirty = true;
            }
            Some(k) if k.written.is_some() && k.written != current => {
                k.previous = current;
                k.mode = mode;
                k.written = None;
                dirty = true;
            }
            Some(_) => {}
        }
    }
    if dirty {
        persist(snapshot)?;
    }

    // 2. Write and restore.
    let mut result = Ok(());
    for (config, key, op) in &ops {
        let step = match op {
            Op::SameOnAll(v) => bg.set(config, key, v),
            Op::Backgrounds(list) => bg.set(config, key, list),
            Op::Entry(e) => bg.set(config, key, e),
            Op::Restore => restore_key(bg, snapshot, config, key),
        };
        if let Err(e) = step {
            result = Err(e);
            break;
        }
        if *op != Op::Restore
            && let Some(k) = snapshot
                .iter_mut()
                .find(|k| k.config == *config && k.key == *key)
        {
            k.written = bg.read_raw(config, key)?;
        }
    }
    persist(snapshot)?;
    result
}

fn restore_key(
    bg: &CosmicBg,
    snapshot: &mut Vec<NativeKey>,
    config: &str,
    key: &str,
) -> Result<(), NativeError> {
    let Some(pos) = snapshot
        .iter()
        .position(|k| k.config == config && k.key == key)
    else {
        return Ok(());
    };
    let k = &snapshot[pos];
    // A key that became a symbolic link since belongs to the user again: leave it.
    let linked = matches!(
        bg.key_mode(config, key),
        Err(NativeError(std::io::ErrorKind::Unsupported))
    );
    if !linked {
        let current = bg.read_raw(config, key)?;
        if k.written.is_none() || k.written == current {
            bg.write_raw(config, key, k.previous.as_deref(), k.mode)?;
        }
    }
    snapshot.remove(pos);
    Ok(())
}

/// Restores every key the service wrote, in every mode configuration.
///
/// # Errors
/// The first failing restore; restored keys are removed from the record.
pub fn restore_all(bg: &CosmicBg, snapshot: &mut Vec<NativeKey>) -> Result<(), NativeError> {
    while let Some(k) = snapshot.first().cloned() {
        restore_key(bg, snapshot, &k.config, &k.key)?;
    }
    Ok(())
}

/// Version of the snapshot file format.
const SNAPSHOT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotDoc {
    schema_version: u32,
    keys: Vec<NativeKey>,
}

/// The native snapshot's own durable file. It is separate from the state file, so a corrupt or
/// newer state never makes the prior cosmic-bg content unreachable (review of PR 40, S2).
pub struct SnapshotFile {
    path: PathBuf,
}

impl SnapshotFile {
    /// The snapshot at `path`.
    #[must_use]
    pub fn new(path: &std::path::Path) -> Self {
        Self {
            path: path.to_owned(),
        }
    }

    /// Loads the record; a missing file is an empty record.
    ///
    /// # Errors
    /// `InvalidData` for an unreadable, newer or malformed file.
    pub fn load(&self) -> Result<Vec<NativeKey>, NativeError> {
        let bytes = match std::fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let doc: SnapshotDoc = serde_json::from_slice(&bytes)
            .map_err(|_| NativeError(std::io::ErrorKind::InvalidData))?;
        if doc.schema_version != SNAPSHOT_VERSION {
            return Err(NativeError(std::io::ErrorKind::InvalidData));
        }
        Ok(doc.keys)
    }

    /// Writes the record atomically and durably (temporary file, fsync, rename, directory sync).
    ///
    /// # Errors
    /// Any I/O error; the previous file stays intact.
    pub fn save(&self, keys: &[NativeKey]) -> Result<(), NativeError> {
        let doc = SnapshotDoc {
            schema_version: SNAPSHOT_VERSION,
            keys: keys.to_vec(),
        };
        let bytes = serde_json::to_vec_pretty(&doc)
            .map_err(|_| NativeError(std::io::ErrorKind::InvalidData))?;
        let dir = self
            .path
            .parent()
            .map_or_else(|| PathBuf::from("."), std::path::Path::to_path_buf);
        let tmp = dir.join(format!(
            ".native-snapshot.{}.tmp",
            crate::util::hex(&crate::util::random_bytes())
        ));
        let result = crate::util::write_new_synced(&tmp, &bytes)
            .and_then(|()| std::fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result?;
        crate::util::sync_dir(&dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(tag: &str) -> Tmp {
        let dir = std::env::temp_dir().join(format!("pw-native-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }

    const DARK: &str = "com.system76.CosmicBackground.Dark";

    fn still(path: &str, scaling: Scaling) -> Still {
        Still {
            path: path.into(),
            scaling,
            background: [255, 0, 0],
        }
    }

    fn native_all(bg: &CosmicBg) {
        let entry = Entry {
            output: "all".into(),
            source: Source::Color(Color::Single([0.1, 0.2, 0.3])),
            filter_by_theme: true,
            rotation_frequency: 600,
            transition_duration: 500,
            filter_method: FilterMethod::Linear,
            scaling_mode: ScalingMode::Zoom,
            sampling_method: SamplingMethod::Alphanumeric,
        };
        bg.set(DARK, ALL, &entry).unwrap();
        bg.set(DARK, SAME_ON_ALL, &true).unwrap();
    }

    fn ok(_: &[NativeKey]) -> Result<(), NativeError> {
        Ok(())
    }

    #[test]
    fn default_still_then_restore_brings_back_native() {
        let t = tmp("default");
        let bg = CosmicBg::at(&t.0);
        native_all(&bg);
        let before = bg.read_raw(DARK, ALL).unwrap();
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fit)),
            outputs: vec![("DP-1".into(), Want::Inherit)],
        };
        apply(&bg, &mut snap, &desired, ok).unwrap();
        let e: Entry = bg.get(DARK, ALL).unwrap();
        assert_eq!(e.source, Source::Path("/lib/a.png".into()));
        assert_eq!(e.scaling_mode, ScalingMode::Fit([1.0, 0.0, 0.0]));
        assert_eq!(e.filter_method, FilterMethod::Linear, "other fields kept");
        assert_eq!(e.rotation_frequency, 600);
        assert!(snap.iter().any(|k| k.key == ALL && k.previous == before));

        let native = Desired {
            default: None,
            outputs: vec![("DP-1".into(), Want::Inherit)],
        };
        apply(&bg, &mut snap, &native, ok).unwrap();
        assert_eq!(bg.read_raw(DARK, ALL).unwrap(), before);
        assert!(snap.is_empty());
    }

    #[test]
    fn display_target_writes_output_key_and_restores_absent_keys() {
        let t = tmp("display");
        let bg = CosmicBg::at(&t.0);
        native_all(&bg);
        let mut snap = Vec::new();
        let desired = Desired {
            default: None,
            outputs: vec![
                (
                    "DP-1".into(),
                    Want::Managed(still("/lib/b.png", Scaling::Fill)),
                ),
                ("DP-2".into(), Want::Inherit),
            ],
        };
        apply(&bg, &mut snap, &desired, ok).unwrap();
        assert_eq!(bg.get::<bool>(DARK, SAME_ON_ALL), Some(false));
        let e: Entry = bg.get(DARK, "output.DP-1").unwrap();
        assert_eq!(e.output, "DP-1");
        assert_eq!(e.scaling_mode, ScalingMode::Zoom);
        let e2: Entry = bg.get(DARK, "output.DP-2").unwrap();
        assert_eq!(
            e2.source,
            Source::Color(Color::Single([0.1, 0.2, 0.3])),
            "inheriting display keeps native look"
        );
        let list: Vec<String> = bg.get(DARK, BACKGROUNDS).unwrap();
        assert_eq!(list, vec!["DP-1", "DP-2"]);

        restore_all(&bg, &mut snap).unwrap();
        assert_eq!(bg.read_raw(DARK, "output.DP-1").unwrap(), None);
        assert_eq!(bg.read_raw(DARK, BACKGROUNDS).unwrap(), None);
        assert_eq!(bg.get::<bool>(DARK, SAME_ON_ALL), Some(true));
    }

    #[test]
    fn native_edit_while_managed_wins_on_restore() {
        let t = tmp("edit");
        let bg = CosmicBg::at(&t.0);
        native_all(&bg);
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fill)),
            outputs: vec![],
        };
        apply(&bg, &mut snap, &desired, ok).unwrap();
        // The user picks a new colour in COSMIC Settings.
        let mut edited: Entry = bg.get(DARK, ALL).unwrap();
        edited.source = Source::Color(Color::Single([0.9, 0.9, 0.9]));
        bg.set(DARK, ALL, &edited).unwrap();
        let after_edit = bg.read_raw(DARK, ALL).unwrap();
        restore_all(&bg, &mut snap).unwrap();
        assert_eq!(
            bg.read_raw(DARK, ALL).unwrap(),
            after_edit,
            "not a stale snapshot"
        );
    }

    #[test]
    fn snapshot_is_persisted_before_the_first_write() {
        let t = tmp("persist");
        let bg = CosmicBg::at(&t.0);
        native_all(&bg);
        let before = bg.read_raw(DARK, ALL).unwrap();
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fill)),
            outputs: vec![],
        };
        let mut seen_at_first_persist = None;
        apply(&bg, &mut snap, &desired, |s| {
            if seen_at_first_persist.is_none() {
                seen_at_first_persist = Some((s.to_vec(), bg.read_raw(DARK, ALL).unwrap()));
            }
            Ok(())
        })
        .unwrap();
        let (recorded, disk) = seen_at_first_persist.unwrap();
        assert_eq!(disk, before, "configuration untouched at the first persist");
        assert!(
            recorded
                .iter()
                .any(|k| k.key == ALL && k.previous == before)
        );
    }

    const LIGHT: &str = "com.system76.CosmicBackground.Light";

    fn native_both(bg: &CosmicBg) {
        native_all(bg);
        let mut light: Entry = bg.get(DARK, ALL).unwrap();
        light.source = Source::Color(Color::Single([0.9, 0.9, 0.8]));
        bg.set(LIGHT, ALL, &light).unwrap();
    }

    #[test]
    fn both_modes_are_written_and_restored() {
        // Review of PR 40, B1: a mode switch must neither show a stale picture nor escape a
        // restore.
        let t = tmp("modes");
        let bg = CosmicBg::at(&t.0);
        native_both(&bg);
        let (dark, light) = (
            bg.read_raw(DARK, ALL).unwrap(),
            bg.read_raw(LIGHT, ALL).unwrap(),
        );
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fill)),
            outputs: vec![],
        };
        apply(&bg, &mut snap, &desired, ok).unwrap();
        for config in CONFIGS {
            let e: Entry = bg.get(config, ALL).unwrap();
            assert_eq!(e.source, Source::Path("/lib/a.png".into()), "{config}");
        }
        let native = Desired {
            default: None,
            outputs: vec![],
        };
        apply(&bg, &mut snap, &native, ok).unwrap();
        assert_eq!(bg.read_raw(DARK, ALL).unwrap(), dark);
        assert_eq!(bg.read_raw(LIGHT, ALL).unwrap(), light);
        assert!(snap.is_empty());
    }

    #[test]
    fn still_keeps_unrelated_entry_fields_in_both_modes() {
        // Issue #50: only output, source and scaling change.
        let t = tmp("keep");
        let bg = CosmicBg::at(&t.0);
        for config in CONFIGS {
            let entry = Entry {
                output: "all".into(),
                source: Source::Color(Color::Single([0.1, 0.2, 0.3])),
                filter_by_theme: true,
                rotation_frequency: 900,
                transition_duration: 700,
                filter_method: FilterMethod::Nearest,
                scaling_mode: ScalingMode::Stretch,
                sampling_method: SamplingMethod::Random,
            };
            bg.set(config, ALL, &entry).unwrap();
            bg.set(config, SAME_ON_ALL, &true).unwrap();
        }
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fill)),
            outputs: vec![(
                "DP-1".into(),
                Want::Managed(still("/lib/b.png", Scaling::Fit)),
            )],
        };
        apply(&bg, &mut snap, &desired, ok).unwrap();
        for config in CONFIGS {
            for (key, path, scaling) in [
                (ALL, "/lib/a.png", ScalingMode::Zoom),
                (
                    "output.DP-1",
                    "/lib/b.png",
                    ScalingMode::Fit([1.0, 0.0, 0.0]),
                ),
            ] {
                let e: Entry = bg.get(config, key).unwrap();
                let at = format!("{config} {key}");
                assert_eq!(e.source, Source::Path(path.into()), "{at}");
                assert_eq!(e.scaling_mode, scaling, "{at}");
                assert_eq!(e.rotation_frequency, 900, "{at}");
                assert_eq!(e.transition_duration, 700, "{at}");
                assert_eq!(e.filter_method, FilterMethod::Nearest, "{at}");
                assert_eq!(e.sampling_method, SamplingMethod::Random, "{at}");
                assert!(e.filter_by_theme, "{at}");
            }
        }
    }

    #[test]
    fn unparseable_key_gets_cosmic_defaults_and_restores_byte_identical() {
        let t = tmp("unparsed");
        let bg = CosmicBg::at(&t.0);
        native_both(&bg);
        let garbage = "(output: \"all\", source: Unknown(1))";
        for config in CONFIGS {
            std::fs::write(bg.key_path(config, ALL).unwrap(), garbage).unwrap();
        }
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fill)),
            outputs: vec![],
        };
        apply(&bg, &mut snap, &desired, ok).unwrap();
        for config in CONFIGS {
            let e: Entry = bg.get(config, ALL).unwrap();
            assert_eq!(e.rotation_frequency, 900, "cosmic-bg Entry::new, {config}");
            assert!(
                snap.iter().any(|k| k.config == config
                    && k.key == ALL
                    && k.previous.as_deref() == Some(garbage)),
                "raw prior content recorded, {config}"
            );
        }
        restore_all(&bg, &mut snap).unwrap();
        for config in CONFIGS {
            assert_eq!(
                bg.read_raw(config, ALL).unwrap().as_deref(),
                Some(garbage),
                "{config}"
            );
        }
    }

    #[test]
    fn symlinked_key_is_refused_and_left_intact() {
        // Review of PR 40, S4.
        let t = tmp("link");
        let bg = CosmicBg::at(&t.0);
        native_both(&bg);
        let key = bg.key_path(DARK, ALL).unwrap();
        let target = t.0.join("dotfiles-all");
        std::fs::rename(&key, &target).unwrap();
        std::os::unix::fs::symlink(&target, &key).unwrap();
        let light_before = bg.read_raw(LIGHT, ALL).unwrap();
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fill)),
            outputs: vec![],
        };
        let e = apply(&bg, &mut snap, &desired, ok).unwrap_err();
        assert_eq!(e.0, std::io::ErrorKind::Unsupported);
        assert!(
            std::fs::symlink_metadata(&key)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            bg.read_raw(LIGHT, ALL).unwrap(),
            light_before,
            "nothing written"
        );
    }

    #[test]
    fn restore_keeps_the_original_file_mode() {
        use std::os::unix::fs::PermissionsExt;
        let t = tmp("mode");
        let bg = CosmicBg::at(&t.0);
        native_both(&bg);
        let key = bg.key_path(DARK, ALL).unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o640)).unwrap();
        let mut snap = Vec::new();
        let desired = Desired {
            default: Some(still("/lib/a.png", Scaling::Fill)),
            outputs: vec![],
        };
        apply(&bg, &mut snap, &desired, ok).unwrap();
        restore_all(&bg, &mut snap).unwrap();
        let mode = std::fs::metadata(&key).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o640);
    }

    #[test]
    fn oversized_key_is_an_error_not_truncated() {
        let t = tmp("big");
        let bg = CosmicBg::at(&t.0);
        native_both(&bg);
        std::fs::write(
            bg.key_path(DARK, ALL).unwrap(),
            vec![b' '; MAX_KEY_BYTES as usize + 1],
        )
        .unwrap();
        assert_eq!(
            bg.read_raw(DARK, ALL).unwrap_err().0,
            std::io::ErrorKind::FileTooLarge
        );
    }

    #[test]
    fn snapshot_file_round_trip_and_invalid() {
        let t = tmp("snapfile");
        let file = SnapshotFile::new(&t.0.join("native-snapshot.json"));
        assert!(file.load().unwrap().is_empty(), "missing is empty");
        let keys = vec![NativeKey {
            config: DARK.into(),
            key: ALL.into(),
            previous: Some("x".into()),
            mode: Some(0o644),
            written: None,
        }];
        file.save(&keys).unwrap();
        assert_eq!(file.load().unwrap(), keys);
        std::fs::write(t.0.join("native-snapshot.json"), b"{").unwrap();
        assert_eq!(file.load().unwrap_err().0, std::io::ErrorKind::InvalidData);
    }
}
