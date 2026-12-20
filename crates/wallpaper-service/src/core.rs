//! The single-writer core: owns durable state and serialises every mutation (design "Actor-style
//! core"). The D-Bus handler holds it behind one async mutex; blocking work (import staging,
//! poster rendering) runs outside the lock and re-enters only to commit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ipc_contract::{
    AssetType, Availability, Capabilities, EpochId, Error, ErrorCode, FieldPath, ImportKind, Job,
    JobId, JobState, Output, OutputId, PresentationState, Profile, ReferenceId, RequestId,
    Revision, Sort, Source, Status, Target, Wallpaper, WallpaperId, WallpaperPage,
};

use crate::library::{self, ImportFail, Picture, Progress, Staged};
use crate::native::{self, CosmicBg, Desired, SnapshotFile, Still, Want};
use crate::outputs::{self, Connected, Detected};
use crate::paths::Paths;
use crate::profiles::{self, OutputView};
use crate::state::{
    CommitError, Entry, Inflight, Loaded, MAX_ENTRIES, MAX_LIBRARY_BYTES, MAX_RECEIPTS, NativeKey,
    RECEIPT_TTL_SECS, Receipt, State, Store,
};
use crate::util;
use scene_core::{SceneRenderer, SceneTime};

/// Import processing deadline (handover §4.4).
pub const IMPORT_DEADLINE: Duration = Duration::from_secs(120);
/// Poster cache budget (handover §4.4).
pub const POSTER_CACHE_BYTES: usize = 128 * 1024 * 1024;
/// Preview sessions service-wide and per peer (handover §4.4, issue #13).
pub const MAX_PREVIEWS: usize = 2;
/// Idle preview expiry.
pub const PREVIEW_IDLE: Duration = Duration::from_secs(30);

/// Something the handler must signal after releasing the core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The global revision changed.
    State(Revision),
    /// An import job changed meaningfully.
    Job(JobId),
}

/// Why the service runs without writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOnly {
    /// The state file is newer or invalid; native mode, file untouched.
    State,
    /// Another session holds the library writer lock.
    Lock,
}

struct RunningJob {
    id: JobId,
    request_id: RequestId,
    fingerprint: String,
    progress: Arc<Progress>,
}

struct Preview {
    peer: String,
    wallpaper: String,
    renderer: Option<Arc<std::sync::Mutex<SceneRenderer>>>,
    animated: bool,
    started: Instant,
    last: Option<(u64, Arc<Picture>)>,
    last_access: Instant,
}

/// Preview frame rate (handover §4.4).
pub const PREVIEW_FPS: u64 = 15;

/// What GetPreviewFrame needs.
pub enum PreviewStep {
    /// No newer frame than the caller has.
    Unchanged,
    /// The latest frame, already rendered.
    Ready(u64, Arc<Picture>),
    /// Render frame `sequence` at time `t`, then store it with [`Core::store_preview_frame`].
    Render {
        /// Frame sequence.
        sequence: u64,
        /// Scene time.
        t: SceneTime,
        /// Renderer.
        renderer: Arc<std::sync::Mutex<SceneRenderer>>,
    },
}

/// The core.
pub struct Core {
    paths: Paths,
    store: Store,
    state: State,
    read_only: Option<ReadOnly>,
    epoch: EpochId,
    revision: u64,
    native: Option<CosmicBg>,
    /// Holds the cooperative writer lock.
    writer: bool,
    /// Prior cosmic-bg key contents; `None` when the snapshot file is unreadable, which stops
    /// every native write.
    snapshot: Option<Vec<NativeKey>>,
    snapshot_file: SnapshotFile,
    drm_dir: PathBuf,
    connected: Vec<Connected>,
    presentation: HashMap<String, (PresentationState, Option<Error>)>,
    job: Option<RunningJob>,
    posters: PosterCache,
    previews: HashMap<String, Preview>,
    /// Entries whose managed bytes failed validation since start-up (spec "Availability").
    invalid: std::collections::HashSet<String>,
    events: Vec<Event>,
}

fn new_id() -> String {
    WallpaperId::from_random_bytes(util::random_bytes()).into_string()
}

fn reference() -> ReferenceId {
    ReferenceId::from_random_bytes(util::random_bytes())
}

fn err(code: ErrorCode) -> Error {
    Error::new(code, reference())
}

/// Result of a core call: contract error or value.
pub type CoreResult<T> = Result<T, Error>;

struct ConnectedView<'a>(&'a [Connected]);

impl OutputView for ConnectedView<'_> {
    fn is_connected(&self, id: &str) -> bool {
        self.0.iter().any(|c| c.id == id)
    }
}

/// Fingerprint of an import input: SHA-256 of kind, NUL and the exact path (handover §4.5).
#[must_use]
pub fn fingerprint(kind: ImportKind, path: &str) -> String {
    let mut data = kind.as_str().as_bytes().to_vec();
    data.push(0);
    data.extend_from_slice(path.as_bytes());
    util::hex(&util::sha256(&data))
}

impl Core {
    /// Opens the core: creates directories, loads state, recovers interrupted work.
    ///
    /// # Errors
    /// Directory creation failure.
    pub fn open(
        paths: Paths,
        native: Option<CosmicBg>,
        drm_dir: PathBuf,
        writer: bool,
    ) -> std::io::Result<Self> {
        paths.create_all()?;
        let store = Store::new(&paths.state_file, &paths.previous_file);
        let (state, mut read_only) = match store.load() {
            Ok(Loaded::Fresh) => (State::default(), None),
            Ok(Loaded::Valid(s)) => (*s, None),
            Ok(Loaded::ReadOnly(reason)) => {
                crate::diag::log("state.read_only", &[("reason", reason)]);
                (State::default(), Some(ReadOnly::State))
            }
            Err(e) => {
                crate::diag::log("state.unreadable", &[("kind", &format!("{:?}", e.kind()))]);
                (State::default(), Some(ReadOnly::State))
            }
        };
        if read_only.is_none() && !writer {
            read_only = Some(ReadOnly::Lock);
        }
        let snapshot_file = SnapshotFile::new(&paths.snapshot_file);
        let snapshot = match snapshot_file.load() {
            Ok(keys) => Some(keys),
            Err(_) => {
                crate::diag::log("native.snapshot_unreadable", &[]);
                None
            }
        };
        if writer {
            remove_stale_temp_files(&paths.config);
        }
        let mut core = Self {
            paths,
            store,
            state,
            read_only,
            epoch: EpochId::from_random_bytes(util::random_bytes()),
            revision: 1,
            native,
            writer,
            snapshot,
            snapshot_file,
            drm_dir,
            connected: Vec::new(),
            presentation: HashMap::new(),
            job: None,
            posters: PosterCache::new(POSTER_CACHE_BYTES),
            previews: HashMap::new(),
            invalid: std::collections::HashSet::new(),
            events: Vec::new(),
        };
        if core.read_only.is_none() {
            core.recover();
        }
        core.refresh_outputs();
        core.present();
        Ok(core)
    }

    fn writable(&self) -> CoreResult<()> {
        match self.read_only {
            None => Ok(()),
            Some(ReadOnly::Lock) => Err(err(ErrorCode::Busy).with_retryable(true)),
            Some(ReadOnly::State) => Err(err(ErrorCode::Unavailable)),
        }
    }

    /// Startup recovery (spec `service-persistence`): interrupted job → failed receipt, staging
    /// cleaned, unknown library directories quarantined, pending deletions retried, receipts pruned.
    fn recover(&mut self) {
        let mut next = self.state.clone();
        if let Some(inflight) = next.inflight.take() {
            next.receipts.push(Receipt {
                fingerprint: inflight.fingerprint,
                request_id: inflight.request_id,
                job_id: inflight.job_id,
                state: JobState::Failed.as_str().into(),
                wallpaper_id: None,
                error_code: Some(ErrorCode::IoFailure.as_str().into()),
                reference: Some(reference().into_string()),
                completed_bytes: 0,
                total_bytes: None,
                completed_at: util::unix_now(),
            });
        }
        clear_dir(&self.paths.staging);
        if let Ok(dir) = std::fs::read_dir(&self.paths.library) {
            for item in dir.flatten() {
                let name = item.file_name();
                // Only app-owned entries: real directories named like a wallpaper ID. Unknown
                // files, links and other names stay untouched (spec "Unknown file in data
                // directory").
                let app_owned = name.to_str().is_some_and(|n| WallpaperId::parse(n).is_ok())
                    && std::fs::symlink_metadata(item.path()).is_ok_and(|m| m.file_type().is_dir());
                if !app_owned {
                    continue;
                }
                let known = name
                    .to_str()
                    .is_some_and(|n| next.library.iter().any(|e| e.id == n));
                let pending = name
                    .to_str()
                    .is_some_and(|n| next.pending_cleanup.iter().any(|p| p == n));
                if !known && !pending {
                    // User artwork is never deleted automatically: move it aside.
                    let target = self.paths.orphans.join(&name);
                    if std::fs::rename(item.path(), &target).is_ok() {
                        crate::diag::log("library.orphan_quarantined", &[]);
                    }
                }
            }
        }
        next.pending_cleanup.retain(|id| {
            let path = self.paths.library.join(id);
            !(std::fs::remove_dir_all(&path).is_ok() || !path.exists())
        });
        prune_receipts(&mut next, util::unix_now());
        if next != self.state {
            let _ = self.commit(next);
        }
    }

    fn commit(&mut self, next: State) -> CoreResult<()> {
        match self.store.commit(&next) {
            Ok(()) => {
                self.state = next;
                Ok(())
            }
            Err(CommitError::NotWritten(e)) => Err(Error::io_failure(reference(), &e)),
            Err(CommitError::Uncertain(e)) => {
                if self.store.verify(&next) {
                    self.state = next;
                }
                Err(Error::io_failure(reference(), &e))
            }
        }
    }

    fn bump(&mut self) -> Revision {
        self.revision += 1;
        let r = self.current();
        self.events.push(Event::State(r.clone()));
        r
    }

    /// Current revision.
    #[must_use]
    pub fn current(&self) -> Revision {
        Revision {
            epoch: self.epoch.clone(),
            number: self.revision,
        }
    }

    /// Takes the events produced since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn check_revision(&self, expected: &Revision) -> CoreResult<()> {
        if *expected == self.current() {
            Ok(())
        } else {
            Err(Error::conflict(reference(), self.current()))
        }
    }

    /// Re-reads outputs; bumps the revision when anything changed (issue #5).
    pub fn refresh_outputs(&mut self) {
        let detected: Vec<Detected> = outputs::discover(&self.drm_dir);
        let mut next = self.state.clone();
        let matched = outputs::reconcile(&mut next, &detected, new_id);
        let connected_changed = matched.connected != self.connected;
        self.connected = matched.connected;
        if matched.changed && self.read_only.is_none() {
            let _ = self.commit(next);
        }
        if connected_changed || matched.changed {
            self.present();
            self.bump();
        }
    }

    // ----- presentation -------------------------------------------------------------------

    fn still_for(
        &self,
        source: &Source,
        scaling: ipc_contract::Scaling,
    ) -> Result<Option<Still>, ErrorCode> {
        let Source::Managed(id) = source else {
            return Ok(None);
        };
        let entry = self.state.entry(id.as_str()).ok_or(ErrorCode::NotFound)?;
        if self.availability(entry) != Availability::Available {
            return Err(ErrorCode::MissingAsset);
        }
        let still = entry.native_still.as_ref().ok_or(ErrorCode::Unavailable)?;
        Ok(Some(Still {
            path: self.paths.library.join(&entry.id).join(&still.file),
            scaling,
            background: still.background,
        }))
    }

    fn default_profile(&self) -> Profile {
        self.state
            .default_profile
            .to_profile()
            .unwrap_or_else(|_| crate::state::initial_profile())
    }

    fn effective(&self, output_id: &str) -> (Profile, ipc_contract::Overrides) {
        let rec = self.state.outputs.iter().find(|o| o.id == output_id);
        let overrides = rec
            .and_then(|r| r.overrides.to_overrides().ok())
            .unwrap_or_default();
        (overrides.resolve(&self.default_profile()), overrides)
    }

    /// Presents the durable selection through the native adapter and records per-output
    /// presentation. Failure after commit is reported as degraded, never rolled back.
    fn present(&mut self) {
        self.presentation.clear();
        let default = self.default_profile();
        let mut failures: HashMap<String, ErrorCode> = HashMap::new();
        let default_still = match self.still_for(&default.source, default.scaling) {
            Ok(s) => s,
            Err(code) => {
                failures.insert(String::new(), code);
                None
            }
        };
        let mut wants = Vec::new();
        for c in &self.connected {
            let (profile, overrides) = self.effective(&c.id);
            let want = match &overrides.source {
                None => Want::Inherit,
                Some(Source::Native) => Want::Native,
                Some(source) => match self.still_for(source, profile.scaling) {
                    Ok(Some(s)) => Want::Managed(s),
                    Ok(None) => Want::Native,
                    Err(code) => {
                        failures.insert(c.id.clone(), code);
                        Want::Native
                    }
                },
            };
            // A display that inherits a different scaling than the default needs its own key.
            let want = match (&want, &default_still) {
                (Want::Inherit, Some(s)) if profile.scaling != default.scaling => {
                    Want::Managed(Still {
                        scaling: profile.scaling,
                        ..s.clone()
                    })
                }
                _ => want,
            };
            wants.push((c.detected.connector.clone(), want));
        }
        let desired = Desired {
            default: default_still,
            outputs: wants,
        };
        // Read-only native mode (newer or invalid state): the desktop goes back to native.
        let desired = match self.read_only {
            Some(ReadOnly::State) => Desired {
                default: None,
                outputs: desired
                    .outputs
                    .into_iter()
                    .map(|(c, _)| (c, Want::Inherit))
                    .collect(),
            },
            _ => desired,
        };
        let may_write = self.writer && self.read_only != Some(ReadOnly::Lock);
        let native_result = match (&self.native, self.snapshot.as_mut()) {
            (Some(bg), Some(snapshot)) if may_write => {
                let file = &self.snapshot_file;
                native::apply(bg, snapshot, &desired, |s| file.save(s)).map_err(|e| match e.0 {
                    std::io::ErrorKind::Unsupported => ErrorCode::Unavailable,
                    _ => ErrorCode::IoFailure,
                })
            }
            _ => Err(ErrorCode::Unavailable),
        };
        for c in &self.connected {
            let (profile, _) = self.effective(&c.id);
            let state = match (
                &profile.source,
                failures.get(&c.id).or_else(|| failures.get("")),
                &native_result,
            ) {
                (Source::Native, _, _) => (PresentationState::Native, None),
                (Source::Managed(_), Some(code), _) => {
                    (PresentationState::Degraded, Some(err(*code)))
                }
                (Source::Managed(_), None, Ok(())) => (PresentationState::Static, None),
                // Post-commit failure: degraded, native fallback, durable selection unchanged.
                (Source::Managed(_), None, Err(code)) => {
                    (PresentationState::Degraded, Some(err(*code)))
                }
            };
            self.presentation.insert(c.id.clone(), state);
        }
        if let Err(code) = native_result
            && self.native.is_some()
            && self.read_only.is_none()
        {
            crate::diag::log("native.apply_failed", &[("code", code.as_str())]);
        }
    }

    // ----- status and listing --------------------------------------------------------------

    /// GetStatus.
    #[must_use]
    pub fn status(&self) -> Status {
        let default_profile = self.default_profile();
        let mut outputs = Vec::new();
        for c in &self.connected {
            let (effective_profile, overrides) = self.effective(&c.id);
            let (presentation_state, error) = self
                .presentation
                .get(&c.id)
                .cloned()
                .unwrap_or((PresentationState::Native, None));
            outputs.push(Output {
                id: OutputId::parse(&c.id).expect("service-made ID"),
                connector: c.detected.connector.clone(),
                make: c.detected.make.clone(),
                model: c.detected.model.clone(),
                serial: c.detected.serial.clone(),
                connected: true,
                overrides,
                effective_profile,
                presentation_state,
                error,
            });
        }
        for rec in &self.state.outputs {
            if self.connected.iter().any(|c| c.id == rec.id) {
                continue;
            }
            let (effective_profile, overrides) = self.effective(&rec.id);
            let Ok(id) = OutputId::parse(&rec.id) else {
                continue;
            };
            outputs.push(Output {
                id,
                connector: rec.connector.clone(),
                make: rec.make.clone(),
                model: rec.model.clone(),
                serial: rec.serial.clone(),
                connected: false,
                overrides,
                effective_profile,
                presentation_state: PresentationState::Native,
                error: None,
            });
        }
        Status {
            api_major: ipc_contract::API_MAJOR,
            api_minor: ipc_contract::API_MINOR,
            revision: self.current(),
            capabilities: Capabilities {
                native_integration: self.native.is_some() && self.read_only.is_none(),
                gpu_animation: false,
                animated_preview: true,
                visibility_notifications: false,
                reduced_motion_signal: false,
            },
            default_profile,
            outputs,
            recents: self
                .state
                .recents
                .iter()
                .filter_map(|r| WallpaperId::parse(r).ok())
                .collect(),
            reduced_motion_enabled: None,
            service_error: self.read_only.map(|r| match r {
                ReadOnly::Lock => err(ErrorCode::Busy).with_retryable(true),
                ReadOnly::State => err(ErrorCode::Unavailable),
            }),
        }
    }

    fn wallpaper(&self, e: &Entry) -> Wallpaper {
        Wallpaper {
            id: WallpaperId::parse(&e.id).expect("validated state"),
            title: e.title.clone(),
            author: e.author.clone(),
            license: e.license.clone(),
            source: e.source.clone(),
            asset_types: e
                .asset_types
                .iter()
                .filter_map(|t| AssetType::parse(t))
                .collect(),
            availability: self.availability(e),
            encoded_bytes: e.encoded_bytes,
        }
    }

    /// ListWallpapers: title in code-point order, then ID; descending reverses the title only.
    ///
    /// # Errors
    /// `Conflict` for a stale revision.
    pub fn list(&self, req: &ipc_contract::requests::ListWallpapers) -> CoreResult<WallpaperPage> {
        self.check_revision(&req.revision)?;
        let mut entries: Vec<&Entry> = self.state.library.iter().collect();
        entries.sort_by(|a, b| {
            let by_title = a.title.cmp(&b.title);
            let by_title = if req.sort == Sort::TitleDesc {
                by_title.reverse()
            } else {
                by_title
            };
            by_title.then_with(|| a.id.cmp(&b.id))
        });
        let start = (req.offset as usize).min(entries.len());
        let end = (start + req.limit as usize).min(entries.len());
        Ok(WallpaperPage {
            entries: entries[start..end]
                .iter()
                .map(|e| self.wallpaper(e))
                .collect(),
            next_offset: (end < entries.len()).then(|| u32::try_from(end).unwrap_or(u32::MAX)),
            revision: self.current(),
        })
    }

    fn availability(&self, entry: &Entry) -> Availability {
        match library::availability(&self.paths.library, entry) {
            Availability::Available if self.invalid.contains(&entry.id) => Availability::Invalid,
            a => a,
        }
    }

    /// Records that an entry's managed bytes no longer validate. It stays unavailable until it
    /// is removed and imported again.
    pub fn mark_invalid(&mut self, id: &WallpaperId) {
        if self.state.entry(id.as_str()).is_some() && self.invalid.insert(id.as_str().to_owned()) {
            crate::diag::log("library.entry_invalid", &[]);
            self.bump();
        }
    }

    /// Directory of an entry that may be rendered, for posters and previews.
    ///
    /// # Errors
    /// `NotFound` or `Unavailable`.
    pub fn renderable(&self, id: &WallpaperId) -> CoreResult<PathBuf> {
        let entry = self
            .state
            .entry(id.as_str())
            .ok_or_else(|| err(ErrorCode::NotFound))?;
        if self.availability(entry) != Availability::Available {
            return Err(err(ErrorCode::Unavailable));
        }
        Ok(self.paths.library.join(&entry.id))
    }

    /// Cached poster.
    pub fn cached_poster(&mut self, id: &WallpaperId, w: u32, h: u32) -> Option<Arc<Picture>> {
        self.posters.get(&(id.as_str().to_owned(), w, h))
    }

    /// Stores a rendered poster.
    pub fn store_poster(&mut self, id: &WallpaperId, w: u32, h: u32, p: Arc<Picture>) {
        self.posters.put((id.as_str().to_owned(), w, h), p);
    }

    // ----- mutations ------------------------------------------------------------------------

    fn mutate(
        &mut self,
        expected: &Revision,
        target: Option<&Target>,
        f: impl FnOnce(&mut State, &ConnectedView<'_>) -> Result<bool, ErrorCode>,
    ) -> CoreResult<Revision> {
        self.writable()?;
        self.check_revision(expected)?;
        if let Some(Target::Display(id)) = target
            && let Some(c) = self.connected.iter().find(|c| c.id == id.as_str())
            && !c.persistent
        {
            // Persistence capacity exhausted: the display uses the default (spec output-identity).
            return Err(err(ErrorCode::ResourceLimit));
        }
        let mut next = self.state.clone();
        let changed = f(&mut next, &ConnectedView(&self.connected)).map_err(err)?;
        if !changed {
            return Ok(self.current());
        }
        self.commit(next)?;
        self.present();
        Ok(self.bump())
    }

    /// Apply. Prepares (re-verifies the managed files, checks it can be shown natively) before
    /// commit; failure keeps every previous profile.
    ///
    /// # Errors
    /// Contract errors.
    pub fn apply(&mut self, req: &ipc_contract::requests::Apply) -> CoreResult<Revision> {
        self.writable()?;
        self.check_revision(&req.expected_revision)?;
        let entry = self
            .state
            .entry(req.wallpaper_id.as_str())
            .ok_or_else(|| err(ErrorCode::NotFound))?;
        let dir = self.paths.library.join(&entry.id);
        if self.availability(entry) != Availability::Available {
            return Err(err(ErrorCode::Unavailable));
        }
        if entry.native_still.is_none() || self.native.is_none() {
            // Animated presentation needs the G1-gated renderer (issue #34).
            return Err(err(ErrorCode::Unavailable));
        }
        let scene = scene_core::fsx::SceneDir::open(&dir)
            .map_err(|e| Error::io_failure(reference(), &e))?;
        if scene_core::validate::validate_scene(&scene).is_err() {
            self.mark_invalid(&req.wallpaper_id);
            return Err(err(ErrorCode::Unavailable));
        }
        let id = req.wallpaper_id.clone();
        let patch = req.patch;
        let target = req.target.clone();
        self.mutate(&req.expected_revision, Some(&req.target), move |s, view| {
            profiles::apply(s, view, &target, &id, patch)
        })
    }

    /// SetPlayback.
    ///
    /// # Errors
    /// Contract errors.
    pub fn set_playback(
        &mut self,
        req: &ipc_contract::requests::SetPlayback,
    ) -> CoreResult<Revision> {
        let (mode, speed, fps, target) = (req.mode, req.speed_milli, req.fps, req.target.clone());
        self.mutate(&req.expected_revision, Some(&req.target), move |s, _| {
            profiles::set_playback(s, &target, mode, speed, fps)
        })
    }

    /// SetScaling.
    ///
    /// # Errors
    /// Contract errors.
    pub fn set_scaling(
        &mut self,
        req: &ipc_contract::requests::SetScaling,
    ) -> CoreResult<Revision> {
        let (scaling, target) = (req.scaling, req.target.clone());
        self.mutate(&req.expected_revision, Some(&req.target), move |s, _| {
            profiles::set_scaling(s, &target, scaling)
        })
    }

    /// ClearOverride.
    ///
    /// # Errors
    /// Contract errors.
    pub fn clear_override(
        &mut self,
        req: &ipc_contract::requests::ClearOverride,
    ) -> CoreResult<Revision> {
        let id = req.display_id.as_str().to_owned();
        let fields = req.fields.clone();
        self.mutate(&req.expected_revision, None, move |s, view| {
            profiles::clear_override(s, view, &id, &fields)
        })
    }

    /// RestoreNative.
    ///
    /// # Errors
    /// Contract errors.
    pub fn restore_native(
        &mut self,
        req: &ipc_contract::requests::RestoreNative,
    ) -> CoreResult<Revision> {
        let target = req.target.clone();
        self.mutate(&req.expected_revision, None, move |s, _| {
            profiles::restore_native(s, &target)
        })
    }

    /// Remove: one durable transaction, then the managed copy is deleted (retried at start-up).
    ///
    /// # Errors
    /// Contract errors.
    pub fn remove(&mut self, req: &ipc_contract::requests::Remove) -> CoreResult<Revision> {
        let id = req.wallpaper_id.clone();
        let revision = self.mutate(&req.expected_revision, None, move |s, _| {
            profiles::remove(s, &id).map(|()| true)
        })?;
        self.posters.forget(req.wallpaper_id.as_str());
        self.previews
            .retain(|_, p| p.wallpaper != req.wallpaper_id.as_str());
        let path = self.paths.library.join(req.wallpaper_id.as_str());
        if std::fs::remove_dir_all(&path).is_ok() || !path.exists() {
            let mut next = self.state.clone();
            next.pending_cleanup
                .retain(|p| p != req.wallpaper_id.as_str());
            let _ = self.commit(next);
        }
        Ok(revision)
    }

    /// RetryTarget: one bounded re-preparation without durable changes.
    ///
    /// # Errors
    /// `NotFound` for an unknown display.
    pub fn retry_target(&mut self, target: &Target) -> CoreResult<()> {
        if let Target::Display(id) = target
            && !self.connected.iter().any(|c| c.id == id.as_str())
            && !self.state.outputs.iter().any(|o| o.id == id.as_str())
        {
            return Err(err(ErrorCode::NotFound));
        }
        let before = self.presentation.clone();
        self.present();
        if before != self.presentation {
            self.bump();
        }
        Ok(())
    }

    // ----- import ---------------------------------------------------------------------------

    /// StartImport: idempotent by request ID; one job at a time.
    ///
    /// # Errors
    /// `Busy`, `Conflict`, `ResourceLimit`, I/O failures.
    pub fn start_import(
        &mut self,
        req: &ipc_contract::requests::StartImport,
    ) -> CoreResult<StartedImport> {
        self.writable()?;
        let fp = fingerprint(req.kind, &req.local_path);
        prune_receipts(&mut self.state, util::unix_now());
        if let Some(job) = &self.job
            && job.request_id == req.request_id
        {
            return if job.fingerprint == fp {
                Ok(StartedImport::Existing(job.id.clone()))
            } else {
                Err(err(ErrorCode::Conflict))
            };
        }
        if let Some(r) = self
            .state
            .receipts
            .iter()
            .find(|r| r.request_id == req.request_id.as_str())
        {
            return if r.fingerprint == fp {
                Ok(StartedImport::Existing(
                    JobId::parse(&r.job_id).map_err(|_| err(ErrorCode::IoFailure))?,
                ))
            } else {
                Err(err(ErrorCode::Conflict))
            };
        }
        if self.job.is_some() {
            return Err(err(ErrorCode::Busy).with_retryable(true));
        }
        let total: u64 = self.state.library.iter().map(|e| e.encoded_bytes).sum();
        if self.state.library.len() >= MAX_ENTRIES || total >= MAX_LIBRARY_BYTES {
            return Err(err(ErrorCode::ResourceLimit));
        }
        if free_bytes(&self.paths.staging)
            .is_some_and(|free| free < scene_core::validate::MAX_PACKAGE_BYTES * 2)
        {
            return Err(err(ErrorCode::ResourceLimit));
        }
        let job_id = JobId::from_random_bytes(util::random_bytes());
        let mut next = self.state.clone();
        next.inflight = Some(Inflight {
            fingerprint: fp.clone(),
            request_id: req.request_id.as_str().into(),
            job_id: job_id.as_str().into(),
        });
        self.commit(next)?;
        let progress = Arc::new(Progress::default());
        self.job = Some(RunningJob {
            id: job_id.clone(),
            request_id: req.request_id.clone(),
            fingerprint: fp,
            progress: progress.clone(),
        });
        self.events.push(Event::Job(job_id.clone()));
        Ok(StartedImport::New(ImportWork {
            job_id,
            kind: req.kind,
            source: PathBuf::from(&req.local_path),
            staging: self
                .paths
                .staging
                .join(self.job.as_ref().expect("set").id.as_str()),
            progress,
            deadline: Instant::now() + IMPORT_DEADLINE,
        }))
    }

    /// Finishes the running import with the worker's outcome: commit or terminal receipt.
    pub fn finish_import(&mut self, job_id: &JobId, outcome: Result<Staged, ImportFail>) {
        let Some(job) = self.job.take_if(|j| j.id == *job_id) else {
            // A job that already ended (deadline) finishing late: drop its staged copy.
            if let Ok(staged) = outcome {
                let _ = std::fs::remove_dir_all(&staged.dir);
            }
            return;
        };
        // CancelImport and this commit both run under the core lock, so a cancel accepted
        // before the commit starts always wins (spec "Cancel during validation").
        let outcome = match outcome {
            Ok(staged)
                if job
                    .progress
                    .cancel
                    .load(std::sync::atomic::Ordering::SeqCst) =>
            {
                let _ = std::fs::remove_dir_all(&staged.dir);
                Err(ImportFail {
                    code: ErrorCode::Cancelled,
                    field: None,
                })
            }
            other => other,
        };
        job.progress.stage.store(
            library::stage::COMMITTING,
            std::sync::atomic::Ordering::SeqCst,
        );
        let completed = job
            .progress
            .completed
            .load(std::sync::atomic::Ordering::SeqCst);
        let total = match job.progress.total.load(std::sync::atomic::Ordering::SeqCst) {
            0 => None,
            t => Some(t),
        };
        let mut receipt = Receipt {
            fingerprint: job.fingerprint.clone(),
            request_id: job.request_id.as_str().into(),
            job_id: job.id.as_str().into(),
            state: JobState::Failed.as_str().into(),
            wallpaper_id: None,
            error_code: None,
            reference: None,
            completed_bytes: completed,
            total_bytes: total,
            completed_at: util::unix_now(),
        };
        let mut next = self.state.clone();
        next.inflight = None;
        match outcome {
            Ok(staged) => {
                let total_after: u64 = next.library.iter().map(|e| e.encoded_bytes).sum::<u64>()
                    + staged.entry.encoded_bytes;
                if next.library.len() >= MAX_ENTRIES || total_after > MAX_LIBRARY_BYTES {
                    let _ = std::fs::remove_dir_all(&staged.dir);
                    receipt.error_code = Some(ErrorCode::ResourceLimit.as_str().into());
                } else {
                    let id = new_id();
                    match library::commit_dir(&staged.dir, &self.paths.library, &id) {
                        Ok(_) => {
                            let mut entry = staged.entry;
                            entry.id.clone_from(&id);
                            next.library.push(entry);
                            receipt.state = JobState::Succeeded.as_str().into();
                            receipt.wallpaper_id = Some(id);
                        }
                        Err(e) => {
                            let _ = std::fs::remove_dir_all(&staged.dir);
                            receipt.error_code =
                                Some(Error::io_failure(reference(), &e).code.as_str().into());
                        }
                    }
                }
            }
            Err(fail) => {
                if fail.code == ErrorCode::Cancelled {
                    receipt.state = JobState::Cancelled.as_str().into();
                }
                receipt.error_code = Some(fail.code.as_str().into());
                // Field paths come from the scene core and hold no manifest text.
                receipt.reference = fail.field;
                crate::diag::log("import.failed", &[("code", fail.code.as_str())]);
            }
        }
        if receipt.state != JobState::Succeeded.as_str() && receipt.reference.is_none() {
            receipt.reference = Some(String::new());
        }
        next.receipts.push(receipt.clone());
        prune_receipts(&mut next, util::unix_now());
        let committed = self.commit(next);
        if committed.is_err() && receipt.state == JobState::Succeeded.as_str() {
            // The entry is not durable: its directory is an orphan for the next start-up.
            crate::diag::log("import.commit_failed", &[]);
            self.receipt_fallback(receipt);
        }
        self.events.push(Event::Job(job.id));
        if committed.is_ok() {
            self.bump();
        }
    }

    fn receipt_fallback(&mut self, mut receipt: Receipt) {
        receipt.state = JobState::Failed.as_str().into();
        receipt.wallpaper_id = None;
        receipt.error_code = Some(ErrorCode::IoFailure.as_str().into());
        self.state.receipts.push(receipt);
    }

    /// Ends a running import that passed its deadline while the worker is blocked (for
    /// example on a stalled mount). The worker stops at its next check; a late result is
    /// discarded and its staging removed.
    pub fn expire_import(&mut self, job_id: &JobId) {
        if let Some(job) = self.job.as_ref().filter(|j| j.id == *job_id) {
            job.progress
                .cancel
                .store(true, std::sync::atomic::Ordering::SeqCst);
            self.finish_import(
                job_id,
                Err(ImportFail {
                    code: ErrorCode::Timeout,
                    field: None,
                }),
            );
        }
    }

    /// GetImportJob.
    ///
    /// # Errors
    /// `NotFound`.
    pub fn job(&self, id: &JobId) -> CoreResult<Job> {
        if let Some(job) = self.job.as_ref().filter(|j| j.id == *id) {
            let p = &job.progress;
            let state = match p.stage.load(std::sync::atomic::Ordering::SeqCst) {
                library::stage::QUEUED => JobState::Queued,
                library::stage::STAGING => JobState::Staging,
                library::stage::VALIDATING => JobState::Validating,
                _ => JobState::Committing,
            };
            let completed = p.completed.load(std::sync::atomic::Ordering::SeqCst);
            let total = match p.total.load(std::sync::atomic::Ordering::SeqCst) {
                0 => None,
                t => Some(t.max(completed)),
            };
            return Ok(Job {
                id: id.clone(),
                state,
                completed_bytes: completed,
                total_bytes: total,
                wallpaper_id: None,
                error: None,
            });
        }
        let r = self
            .state
            .receipts
            .iter()
            .find(|r| r.job_id == id.as_str())
            .ok_or_else(|| err(ErrorCode::NotFound))?;
        Ok(receipt_job(r))
    }

    /// CancelImport: idempotent until committing, `Conflict` once too late.
    ///
    /// # Errors
    /// `NotFound`, `Conflict`.
    pub fn cancel_import(&mut self, id: &JobId) -> CoreResult<Job> {
        if let Some(job) = self.job.as_ref().filter(|j| j.id == *id) {
            if job.progress.stage.load(std::sync::atomic::Ordering::SeqCst)
                >= library::stage::COMMITTING
            {
                return Err(err(ErrorCode::Conflict));
            }
            job.progress
                .cancel
                .store(true, std::sync::atomic::Ordering::SeqCst);
            return self.job(id);
        }
        let r = self
            .state
            .receipts
            .iter()
            .find(|r| r.job_id == id.as_str())
            .ok_or_else(|| err(ErrorCode::NotFound))?;
        if r.state == JobState::Cancelled.as_str() {
            Ok(receipt_job(r))
        } else {
            Err(err(ErrorCode::Conflict))
        }
    }

    // ----- previews -------------------------------------------------------------------------

    fn sweep_previews(&mut self, now: Instant) {
        self.previews
            .retain(|_, p| now.duration_since(p.last_access) < PREVIEW_IDLE);
    }

    /// BeginPreview: one session per peer (a new one replaces the peer's old one), two
    /// service-wide (issue #13). The caller loads the renderer and stores it with
    /// [`Core::set_preview_renderer`].
    ///
    /// # Errors
    /// `NotFound`, `Unavailable`, `Busy`.
    pub fn begin_preview(
        &mut self,
        peer: &str,
        id: &WallpaperId,
    ) -> CoreResult<(ipc_contract::PreviewId, PathBuf)> {
        self.sweep_previews(Instant::now());
        let dir = self.renderable(id)?;
        let animated = self
            .state
            .entry(id.as_str())
            .is_some_and(library::is_animated);
        self.previews.retain(|_, p| p.peer != peer);
        if self.previews.len() >= MAX_PREVIEWS {
            return Err(err(ErrorCode::Busy).with_retryable(true));
        }
        let pid = ipc_contract::PreviewId::from_random_bytes(util::random_bytes());
        let now = Instant::now();
        self.previews.insert(
            pid.as_str().to_owned(),
            Preview {
                peer: peer.to_owned(),
                wallpaper: id.as_str().to_owned(),
                renderer: None,
                animated,
                started: now,
                last: None,
                last_access: now,
            },
        );
        Ok((pid, dir))
    }

    /// Stores the loaded renderer of a session.
    pub fn set_preview_renderer(&mut self, pid: &ipc_contract::PreviewId, renderer: SceneRenderer) {
        if let Some(p) = self.previews.get_mut(pid.as_str()) {
            p.renderer = Some(Arc::new(std::sync::Mutex::new(renderer)));
            p.started = Instant::now();
        }
    }

    /// GetPreviewFrame, step one: latest frame only, 15 FPS, `Unchanged` when the caller already
    /// has the newest sequence. A still scene has one frame, sequence 1.
    ///
    /// # Errors
    /// `NotFound` for an unknown, expired or foreign session.
    pub fn preview_frame(
        &mut self,
        peer: &str,
        pid: &ipc_contract::PreviewId,
        after: u64,
    ) -> CoreResult<PreviewStep> {
        let now = Instant::now();
        self.sweep_previews(now);
        let p = self
            .previews
            .get_mut(pid.as_str())
            .filter(|p| p.peer == peer)
            .ok_or_else(|| err(ErrorCode::NotFound))?;
        p.last_access = now;
        let renderer = p
            .renderer
            .clone()
            .ok_or_else(|| err(ErrorCode::Unavailable).with_retryable(true))?;
        let (sequence, t) = if p.animated {
            let elapsed = now.duration_since(p.started);
            let index = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX) * PREVIEW_FPS / 1000;
            (
                index + 1,
                SceneTime::from_millis(index * 1000 / PREVIEW_FPS),
            )
        } else {
            (1, SceneTime::ZERO)
        };
        if sequence <= after {
            return Ok(PreviewStep::Unchanged);
        }
        if let Some((seq, pic)) = &p.last
            && *seq == sequence
        {
            return Ok(PreviewStep::Ready(*seq, pic.clone()));
        }
        Ok(PreviewStep::Render {
            sequence,
            t,
            renderer,
        })
    }

    /// GetPreviewFrame, step two: keeps the rendered frame as the latest.
    pub fn store_preview_frame(
        &mut self,
        pid: &ipc_contract::PreviewId,
        sequence: u64,
        picture: Arc<Picture>,
    ) {
        if let Some(p) = self.previews.get_mut(pid.as_str())
            && p.last.as_ref().is_none_or(|(s, _)| *s < sequence)
        {
            p.last = Some((sequence, picture));
        }
    }

    /// EndPreview.
    ///
    /// # Errors
    /// `NotFound`.
    pub fn end_preview(&mut self, peer: &str, pid: &ipc_contract::PreviewId) -> CoreResult<()> {
        match self.previews.get(pid.as_str()) {
            Some(p) if p.peer == peer => {
                self.previews.remove(pid.as_str());
                Ok(())
            }
            _ => Err(err(ErrorCode::NotFound)),
        }
    }

    /// A bus peer disappeared: drop its sessions.
    pub fn peer_gone(&mut self, peer: &str) {
        self.previews.retain(|_, p| p.peer != peer);
    }

    /// Periodic housekeeping: preview expiry.
    pub fn tick(&mut self) {
        self.sweep_previews(Instant::now());
    }
}

/// Outcome of StartImport.
pub enum StartedImport {
    /// Same request ID and input: the existing job.
    Existing(JobId),
    /// A new job; the caller runs the work.
    New(ImportWork),
}

/// Work for the blocking import worker.
pub struct ImportWork {
    /// Job ID.
    pub job_id: JobId,
    kind: ImportKind,
    source: PathBuf,
    staging: PathBuf,
    progress: Arc<Progress>,
    deadline: Instant,
}

impl ImportWork {
    /// Processing deadline.
    #[must_use]
    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    /// Runs the staging and validation (blocking).
    pub fn run(self) -> (JobId, Result<Staged, ImportFail>) {
        let r = library::stage_import(
            self.kind,
            &self.source,
            &self.staging,
            &self.progress,
            self.deadline,
        );
        (self.job_id, r)
    }
}

fn receipt_job(r: &Receipt) -> Job {
    let state = JobState::parse(&r.state).unwrap_or(JobState::Failed);
    let error = r.error_code.as_ref().map(|code| {
        let mut e = err(ErrorCode::parse(code).unwrap_or(ErrorCode::IoFailure));
        if let Some(field) = r.reference.as_deref().and_then(FieldPath::parse) {
            e = e.with_field(field);
        }
        e
    });
    Job {
        id: JobId::parse(&r.job_id).expect("validated state"),
        state,
        completed_bytes: r.completed_bytes.min(r.total_bytes.unwrap_or(u64::MAX)),
        total_bytes: r.total_bytes,
        wallpaper_id: r
            .wallpaper_id
            .as_deref()
            .and_then(|w| WallpaperId::parse(w).ok()),
        error: if state == JobState::Succeeded {
            None
        } else {
            error
        },
    }
}

fn prune_receipts(state: &mut State, now: u64) {
    state
        .receipts
        .retain(|r| now.saturating_sub(r.completed_at) < RECEIPT_TTL_SECS);
    let excess = state.receipts.len().saturating_sub(MAX_RECEIPTS);
    state.receipts.drain(..excess);
}

/// Removes temporary files left by an interrupted state or snapshot write.
fn remove_stale_temp_files(dir: &Path) {
    let Ok(items) = std::fs::read_dir(dir) else {
        return;
    };
    for item in items.flatten() {
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        let ours = [".state.", ".prev.", ".native-snapshot."]
            .iter()
            .any(|p| name.starts_with(p));
        if ours
            && name.ends_with(".tmp")
            && std::fs::symlink_metadata(item.path()).is_ok_and(|m| m.file_type().is_file())
        {
            let _ = std::fs::remove_file(item.path());
        }
    }
}

fn clear_dir(dir: &Path) {
    if let Ok(items) = std::fs::read_dir(dir) {
        for item in items.flatten() {
            let _ =
                std::fs::remove_dir_all(item.path()).or_else(|_| std::fs::remove_file(item.path()));
        }
    }
}

fn free_bytes(dir: &Path) -> Option<u64> {
    let s = rustix::fs::statvfs(dir).ok()?;
    Some(s.f_bavail.saturating_mul(s.f_frsize))
}

/// In-memory LRU of rendered posters within a byte budget (handover §4.4). Deleting it only
/// costs regeneration.
pub struct PosterCache {
    budget: usize,
    used: usize,
    tick: u64,
    items: HashMap<(String, u32, u32), (Arc<Picture>, u64)>,
}

impl PosterCache {
    /// Empty cache.
    #[must_use]
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            used: 0,
            tick: 0,
            items: HashMap::new(),
        }
    }

    fn get(&mut self, key: &(String, u32, u32)) -> Option<Arc<Picture>> {
        self.tick += 1;
        let tick = self.tick;
        self.items.get_mut(key).map(|(p, t)| {
            *t = tick;
            p.clone()
        })
    }

    fn put(&mut self, key: (String, u32, u32), p: Arc<Picture>) {
        let size = p.rgba.len();
        if size > self.budget {
            return;
        }
        if let Some((old, _)) = self.items.remove(&key) {
            self.used -= old.rgba.len();
        }
        while self.used + size > self.budget {
            let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((old, _)) = self.items.remove(&oldest) {
                self.used -= old.rgba.len();
            }
        }
        self.tick += 1;
        self.used += size;
        self.items.insert(key, (p, self.tick));
    }

    fn forget(&mut self, id: &str) {
        let keys: Vec<_> = self.items.keys().filter(|k| k.0 == id).cloned().collect();
        for k in keys {
            if let Some((old, _)) = self.items.remove(&k) {
                self.used -= old.rgba.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::png_rgb;
    use ipc_contract::requests::{Apply, ListWallpapers, Remove, RestoreNative, StartImport};

    struct Env {
        root: PathBuf,
    }
    impl Drop for Env {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
    impl Env {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().join(format!("pw-core-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("drm/card1-DP-1")).unwrap();
            std::fs::write(root.join("drm/card1-DP-1/status"), "connected\n").unwrap();
            std::fs::create_dir_all(root.join("src")).unwrap();
            Self { root }
        }
        fn paths(&self) -> Paths {
            Paths::under(
                &self.root.join("data"),
                &self.root.join("config"),
                &self.root.join("cache"),
                &self.root.join("run"),
            )
        }
        fn open(&self) -> Core {
            Core::open(
                self.paths(),
                Some(CosmicBg::at(&self.root.join("xdg"))),
                self.root.join("drm"),
                true,
            )
            .unwrap()
        }
        fn bg_all(&self) -> Option<String> {
            CosmicBg::at(&self.root.join("xdg"))
                .read_raw("com.system76.CosmicBackground.Dark", "all")
                .unwrap()
        }
        fn source(&self, name: &str, bytes: &[u8]) -> String {
            let p = self.root.join("src").join(name);
            std::fs::write(&p, bytes).unwrap();
            p.to_str().unwrap().to_owned()
        }
    }

    fn request(n: u8) -> RequestId {
        RequestId::from_random_bytes([n; 16])
    }

    fn import(core: &mut Core, n: u8, path: &str) -> Job {
        let req = StartImport {
            request_id: request(n),
            kind: ImportKind::File,
            local_path: path.into(),
        };
        let StartedImport::New(work) = core.start_import(&req).unwrap() else {
            panic!("new job")
        };
        let (id, outcome) = work.run();
        core.finish_import(&id, outcome);
        core.job(&id).unwrap()
    }

    fn apply(core: &mut Core, target: Target, id: &WallpaperId) -> CoreResult<Revision> {
        let req = Apply {
            expected_revision: core.current(),
            target,
            wallpaper_id: id.clone(),
            patch: None,
        };
        core.apply(&req)
    }

    fn list(core: &Core, sort: Sort) -> Vec<Wallpaper> {
        core.list(&ListWallpapers {
            revision: core.current(),
            sort,
            offset: 0,
            limit: 100,
        })
        .unwrap()
        .entries
    }

    #[test]
    fn import_apply_and_restore_native_end_to_end() {
        let env = Env::new("e2e");
        let mut core = env.open();
        let path = env.source("Red.png", &png_rgb(8, 4, [255, 0, 0]));
        let job = import(&mut core, 1, &path);
        assert_eq!(job.state, JobState::Succeeded);
        let id = job.wallpaper_id.unwrap();
        assert_eq!(list(&core, Sort::TitleAsc)[0].title, "Red");
        assert!(
            std::fs::read(&path).unwrap() == png_rgb(8, 4, [255, 0, 0]),
            "original unchanged"
        );

        let before = env.bg_all();
        let r1 = apply(&mut core, Target::Default, &id).unwrap();
        assert!(
            env.bg_all().unwrap().contains(id.as_str()),
            "cosmic-bg points at the managed copy"
        );
        let status = core.status();
        assert_eq!(
            status.outputs[0].presentation_state,
            PresentationState::Static
        );
        assert_eq!(status.recents, vec![id.clone()]);
        assert_eq!(
            apply(&mut core, Target::Default, &id).unwrap(),
            r1,
            "repeat Apply changes nothing"
        );

        let stale = Revision {
            number: r1.number - 1,
            ..r1.clone()
        };
        let conflict = core
            .apply(&Apply {
                expected_revision: stale,
                target: Target::Default,
                wallpaper_id: id.clone(),
                patch: None,
            })
            .unwrap_err();
        assert_eq!(conflict.code, ErrorCode::Conflict);
        assert_eq!(conflict.current_revision, Some(r1.clone()));

        core.restore_native(&RestoreNative {
            expected_revision: core.current(),
            target: Target::Default,
        })
        .unwrap();
        assert_eq!(env.bg_all(), before);
        assert_eq!(
            core.status().outputs[0].presentation_state,
            PresentationState::Native
        );
    }

    #[test]
    fn state_survives_restart_and_inflight_import_becomes_failed() {
        let env = Env::new("restart");
        let mut core = env.open();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [1, 2, 3])),
        )
        .wallpaper_id
        .unwrap();
        let req = StartImport {
            request_id: request(2),
            kind: ImportKind::File,
            local_path: env.source("b.png", &png_rgb(2, 2, [0, 0, 0])),
        };
        let StartedImport::New(work) = core.start_import(&req).unwrap() else {
            panic!()
        };
        std::fs::create_dir_all(env.paths().staging.join(work.job_id.as_str())).unwrap();
        let job_id = work.job_id.clone();
        drop(core); // Crash while staging.

        let mut core = env.open();
        assert_eq!(list(&core, Sort::TitleAsc).len(), 1);
        assert_eq!(list(&core, Sort::TitleAsc)[0].id, id);
        let job = core.job(&job_id).unwrap();
        assert_eq!(job.state, JobState::Failed, "never resumes by itself");
        assert!(
            std::fs::read_dir(env.paths().staging)
                .unwrap()
                .next()
                .is_none(),
            "staging cleaned"
        );
        // Lost response: the same request ID and input return the same job.
        let StartedImport::Existing(again) = core.start_import(&req).unwrap() else {
            panic!()
        };
        assert_eq!(again, job_id);
    }

    #[test]
    fn orphan_directory_is_quarantined_not_deleted() {
        let env = Env::new("orphan");
        drop(env.open());
        let lib = env.paths().library;
        let orphan = lib.join("44444444-4444-4444-8444-444444444444");
        std::fs::create_dir_all(&orphan).unwrap();
        std::fs::write(orphan.join("art.png"), b"user art").unwrap();
        // Review of PR 40, S6: unknown names and plain files are not app-owned.
        std::fs::create_dir_all(lib.join("stray")).unwrap();
        std::fs::write(lib.join("notes.txt"), b"mine").unwrap();
        drop(env.open());
        assert!(!orphan.exists());
        assert_eq!(
            std::fs::read(
                env.paths()
                    .orphans
                    .join("44444444-4444-4444-8444-444444444444/art.png")
            )
            .unwrap(),
            b"user art"
        );
        assert!(lib.join("stray").is_dir(), "unknown directory untouched");
        assert_eq!(
            std::fs::read(lib.join("notes.txt")).unwrap(),
            b"mine",
            "unknown file untouched"
        );
    }

    #[test]
    fn cancel_accepted_after_validation_wins_over_the_commit() {
        // Review of PR 40, S1.
        let env = Env::new("cancel-late");
        let mut core = env.open();
        let req = StartImport {
            request_id: request(1),
            kind: ImportKind::File,
            local_path: env.source("a.png", &png_rgb(2, 2, [1, 1, 1])),
        };
        let StartedImport::New(work) = core.start_import(&req).unwrap() else {
            panic!()
        };
        let (id, outcome) = work.run();
        assert!(outcome.is_ok(), "validated");
        let accepted = core.cancel_import(&id).unwrap();
        assert!(!accepted.state.is_terminal());
        core.finish_import(&id, outcome);
        assert_eq!(core.job(&id).unwrap().state, JobState::Cancelled);
        assert!(list(&core, Sort::TitleAsc).is_empty(), "no entry");
        assert!(
            std::fs::read_dir(env.paths().staging)
                .unwrap()
                .next()
                .is_none(),
            "staging cleaned"
        );
    }

    #[test]
    fn expired_import_frees_the_job_slot() {
        // Review of PR 40, S5: the deadline holds even while the worker is blocked.
        let env = Env::new("expire");
        let mut core = env.open();
        let a = env.source("a.png", &png_rgb(1, 1, [0, 0, 0]));
        let req = StartImport {
            request_id: request(1),
            kind: ImportKind::File,
            local_path: a.clone(),
        };
        let StartedImport::New(work) = core.start_import(&req).unwrap() else {
            panic!()
        };
        core.expire_import(&work.job_id);
        let job = core.job(&work.job_id).unwrap();
        assert_eq!(job.state, JobState::Failed);
        assert_eq!(job.error.unwrap().code, ErrorCode::Timeout);
        let next = StartImport {
            request_id: request(2),
            kind: ImportKind::File,
            local_path: a,
        };
        assert!(core.start_import(&next).is_ok(), "not Busy any more");
        // The blocked worker finishing late changes nothing.
        let (id, outcome) = work.run();
        core.finish_import(&id, outcome);
        assert_eq!(
            core.job(&id).unwrap().error.unwrap().code,
            ErrorCode::Timeout
        );
    }

    #[test]
    fn corrupt_state_restores_native_from_its_own_snapshot() {
        // Review of PR 40, S2.
        let env = Env::new("corrupt-state");
        let mut core = env.open();
        let before = env.bg_all();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [9, 9, 9])),
        )
        .wallpaper_id
        .unwrap();
        apply(&mut core, Target::Default, &id).unwrap();
        assert_ne!(env.bg_all(), before);
        drop(core);
        std::fs::write(env.paths().state_file, b"{ not json").unwrap();
        let core = env.open();
        assert!(core.status().service_error.is_some(), "read-only");
        assert_eq!(env.bg_all(), before, "read-only native mode shows native");
        assert_eq!(
            std::fs::read(env.paths().state_file).unwrap(),
            b"{ not json",
            "file untouched"
        );
        assert!(
            SnapshotFile::new(&env.paths().snapshot_file)
                .load()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn newer_state_runs_read_only_and_leaves_the_file() {
        let env = Env::new("newer");
        drop(env.open());
        let file = env.paths().state_file;
        std::fs::write(&file, br#"{"schema_version": 99}"#).unwrap();
        let mut core = env.open();
        let status = core.status();
        assert!(status.service_error.is_some());
        assert!(!status.capabilities.native_integration);
        let e = core
            .restore_native(&RestoreNative {
                expected_revision: core.current(),
                target: Target::Default,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Unavailable);
        assert_eq!(std::fs::read(&file).unwrap(), br#"{"schema_version": 99}"#);
    }

    #[test]
    fn writer_lock_held_elsewhere_gives_busy() {
        let env = Env::new("lock");
        let mut core = Core::open(env.paths(), None, env.root.join("drm"), false).unwrap();
        let req = StartImport {
            request_id: request(1),
            kind: ImportKind::File,
            local_path: env.source("a.png", &png_rgb(1, 1, [0, 0, 0])),
        };
        assert_eq!(core.start_import(&req).err().unwrap().code, ErrorCode::Busy);
    }

    #[test]
    fn import_busy_conflict_and_invalid() {
        let env = Env::new("busy");
        let mut core = env.open();
        let a = env.source("a.png", &png_rgb(1, 1, [0, 0, 0]));
        let req = StartImport {
            request_id: request(1),
            kind: ImportKind::File,
            local_path: a.clone(),
        };
        let StartedImport::New(work) = core.start_import(&req).unwrap() else {
            panic!()
        };
        let other = StartImport {
            request_id: request(2),
            kind: ImportKind::File,
            local_path: a.clone(),
        };
        assert_eq!(
            core.start_import(&other).err().unwrap().code,
            ErrorCode::Busy
        );
        let reused = StartImport {
            request_id: request(1),
            kind: ImportKind::File,
            local_path: format!("{a}x"),
        };
        assert_eq!(
            core.start_import(&reused).err().unwrap().code,
            ErrorCode::Conflict
        );
        let (id, outcome) = work.run();
        core.finish_import(&id, outcome);
        assert_eq!(
            core.cancel_import(&id).unwrap_err().code,
            ErrorCode::Conflict,
            "too late"
        );

        let bad = import(
            &mut core,
            3,
            &env.source("bad.png", b"\x89PNG\r\n\x1a\nnope"),
        );
        assert_eq!(bad.state, JobState::Failed);
        assert!(bad.error.is_some());
        assert_eq!(
            list(&core, Sort::TitleAsc).len(),
            1,
            "an invalid import never appears"
        );
    }

    #[test]
    fn library_full_fails_before_staging() {
        let env = Env::new("full");
        let mut core = env.open();
        let template = core.state.clone();
        let mut next = template;
        for n in 0..MAX_ENTRIES {
            let mut e = Entry {
                id: format!("00000000-0000-4000-8000-{n:012}"),
                title: "t".into(),
                author: None,
                license: None,
                source: None,
                asset_types: vec!["image".into()],
                encoded_bytes: 1,
                files: vec![],
                native_still: None,
            };
            e.files.push(crate::state::FileRec {
                path: "scene.json".into(),
                size: 1,
            });
            next.library.push(e);
        }
        core.commit(next).unwrap();
        let req = StartImport {
            request_id: request(1),
            kind: ImportKind::File,
            local_path: env.source("a.png", &png_rgb(1, 1, [0, 0, 0])),
        };
        assert_eq!(
            core.start_import(&req).err().unwrap().code,
            ErrorCode::ResourceLimit
        );
    }

    #[test]
    fn remove_the_default_wallpaper_resets_to_native() {
        let env = Env::new("remove");
        let mut core = env.open();
        let before = env.bg_all();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [9, 9, 9])),
        )
        .wallpaper_id
        .unwrap();
        apply(&mut core, Target::Default, &id).unwrap();
        core.remove(&Remove {
            expected_revision: core.current(),
            wallpaper_id: id.clone(),
        })
        .unwrap();
        let status = core.status();
        assert_eq!(status.default_profile.source, Source::Native);
        assert!(status.recents.is_empty());
        assert!(!env.paths().library.join(id.as_str()).exists());
        assert_eq!(env.bg_all(), before);
        let e = core
            .remove(&Remove {
                expected_revision: core.current(),
                wallpaper_id: id,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
    }

    #[test]
    fn missing_files_keep_the_assignment_and_report_degraded() {
        let env = Env::new("missing");
        let mut core = env.open();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [9, 9, 9])),
        )
        .wallpaper_id
        .unwrap();
        apply(&mut core, Target::Default, &id).unwrap();
        drop(core);
        std::fs::remove_file(env.paths().library.join(id.as_str()).join("image.png")).unwrap();
        let mut core = env.open();
        let status = core.status();
        assert_eq!(
            status.default_profile.source,
            Source::Managed(id.clone()),
            "assignment kept"
        );
        assert_eq!(
            status.outputs[0].presentation_state,
            PresentationState::Degraded
        );
        assert_eq!(
            list(&core, Sort::TitleAsc)[0].availability,
            Availability::Missing
        );
        assert_eq!(
            apply(&mut core, Target::Default, &id).unwrap_err().code,
            ErrorCode::Unavailable
        );
        core.retry_target(&Target::Default).unwrap();
    }

    #[test]
    fn animated_wallpaper_cannot_be_applied_natively() {
        let env = Env::new("animated");
        let mut core = env.open();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [0, 0, 0])),
        )
        .wallpaper_id
        .unwrap();
        let mut next = core.state.clone();
        next.library[0].native_still = None;
        core.commit(next).unwrap();
        let before = core.current();
        assert_eq!(
            apply(&mut core, Target::Default, &id).unwrap_err().code,
            ErrorCode::Unavailable
        );
        assert_eq!(core.current(), before, "previous profiles kept");
    }

    #[test]
    fn listing_ties_and_stale_revision() {
        let env = Env::new("list");
        let mut core = env.open();
        import(
            &mut core,
            1,
            &env.source("Same.png", &png_rgb(1, 1, [0, 0, 0])),
        );
        import(
            &mut core,
            2,
            &env.source("Same.jpg.png", &png_rgb(1, 1, [0, 0, 0])),
        );
        let mut next = core.state.clone();
        for e in &mut next.library {
            e.title = "Same".into();
        }
        core.commit(next).unwrap();
        let asc = list(&core, Sort::TitleAsc);
        let desc = list(&core, Sort::TitleDesc);
        assert!(asc[0].id.as_str() < asc[1].id.as_str());
        assert_eq!(
            asc.iter().map(|w| &w.id).collect::<Vec<_>>(),
            desc.iter().map(|w| &w.id).collect::<Vec<_>>()
        );
        let stale = Revision {
            number: 0,
            ..core.current()
        };
        let e = core
            .list(&ListWallpapers {
                revision: stale,
                sort: Sort::TitleAsc,
                offset: 0,
                limit: 1,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Conflict);
        let page = core
            .list(&ListWallpapers {
                revision: core.current(),
                sort: Sort::TitleAsc,
                offset: 0,
                limit: 1,
            })
            .unwrap();
        assert_eq!(page.next_offset, Some(1));
    }

    #[test]
    fn preview_limits_and_isolation() {
        let env = Env::new("preview");
        let mut core = env.open();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [0, 0, 0])),
        )
        .wallpaper_id
        .unwrap();
        let (p1, _) = core.begin_preview(":1.1", &id).unwrap();
        let (p2, _) = core.begin_preview(":1.2", &id).unwrap();
        assert_eq!(
            core.begin_preview(":1.3", &id).unwrap_err().code,
            ErrorCode::Busy,
            "third peer"
        );
        assert_eq!(
            core.preview_frame(":1.2", &p1, 0).err().unwrap().code,
            ErrorCode::NotFound,
            "other peer"
        );
        let (p1b, _) = core.begin_preview(":1.1", &id).unwrap();
        assert_eq!(
            core.preview_frame(":1.1", &p1, 0).err().unwrap().code,
            ErrorCode::NotFound,
            "replaced"
        );
        assert_eq!(
            core.preview_frame(":1.1", &p1b, 0).err().unwrap().code,
            ErrorCode::Unavailable,
            "not loaded yet"
        );
        core.set_preview_renderer(
            &p1b,
            library::load_renderer(&core.renderable(&id).unwrap()).unwrap(),
        );
        let PreviewStep::Render {
            sequence,
            t,
            renderer,
        } = core.preview_frame(":1.1", &p1b, 0).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            (sequence, t),
            (1, SceneTime::ZERO),
            "a still scene has one frame"
        );
        let pic = Arc::new(library::render_fit(
            &mut renderer.lock().unwrap(),
            t,
            640,
            360,
        ));
        core.store_preview_frame(&p1b, sequence, pic);
        assert!(matches!(
            core.preview_frame(":1.1", &p1b, 0).unwrap(),
            PreviewStep::Ready(1, _)
        ));
        assert!(
            matches!(
                core.preview_frame(":1.1", &p1b, 1).unwrap(),
                PreviewStep::Unchanged
            ),
            "unchanged frame"
        );
        core.peer_gone(":1.2");
        assert_eq!(
            core.preview_frame(":1.2", &p2, 0).err().unwrap().code,
            ErrorCode::NotFound
        );
        core.previews.get_mut(p1b.as_str()).unwrap().last_access =
            Instant::now().checked_sub(PREVIEW_IDLE).unwrap();
        core.tick();
        assert_eq!(
            core.preview_frame(":1.1", &p1b, 0).err().unwrap().code,
            ErrorCode::NotFound,
            "idle expiry"
        );
    }

    #[test]
    fn starter_scene_imports_and_previews_animate() {
        let env = Env::new("starter");
        let mut core = env.open();
        let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenes/starter/lagoon-light");
        let req = StartImport {
            request_id: request(1),
            kind: ImportKind::Folder,
            local_path: scene.to_str().unwrap().into(),
        };
        let StartedImport::New(work) = core.start_import(&req).unwrap() else {
            panic!()
        };
        let (job, outcome) = work.run();
        core.finish_import(&job, outcome);
        let id = core.job(&job).unwrap().wallpaper_id.expect("imported");
        assert_eq!(
            list(&core, Sort::TitleAsc)[0].asset_types,
            vec![AssetType::Indexed]
        );
        assert_eq!(
            apply(&mut core, Target::Default, &id).unwrap_err().code,
            ErrorCode::Unavailable,
            "animated needs G1"
        );

        let (pid, dir) = core.begin_preview(":1.9", &id).unwrap();
        core.set_preview_renderer(&pid, library::load_renderer(&dir).unwrap());
        let render =
            |core: &mut Core, after: u64| match core.preview_frame(":1.9", &pid, after).unwrap() {
                PreviewStep::Render {
                    sequence,
                    t,
                    renderer,
                } => {
                    let pic = library::render_fit(&mut renderer.lock().unwrap(), t, 640, 360);
                    (sequence, pic)
                }
                _ => panic!("a new frame"),
            };
        let (s1, f1) = render(&mut core, 0);
        assert_eq!((f1.width, f1.height), (640, 360));
        core.previews.get_mut(pid.as_str()).unwrap().started -= Duration::from_millis(900);
        let (s2, f2) = render(&mut core, s1);
        assert!(s2 > s1);
        assert_ne!(f1.rgba, f2.rgba, "palette cycling moves the picture");
    }

    #[test]
    fn corrupt_managed_file_reports_invalid_and_is_not_applied() {
        let env = Env::new("corrupt");
        let mut core = env.open();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [9, 9, 9])),
        )
        .wallpaper_id
        .unwrap();
        let file = env.paths().library.join(id.as_str()).join("image.png");
        let mut bytes = std::fs::read(&file).unwrap();
        let last = bytes.len() - 5;
        bytes[last] ^= 0xff; // Same size, broken IEND CRC.
        std::fs::write(&file, bytes).unwrap();
        assert_eq!(
            apply(&mut core, Target::Default, &id).unwrap_err().code,
            ErrorCode::Unavailable
        );
        assert_eq!(
            list(&core, Sort::TitleAsc)[0].availability,
            Availability::Invalid
        );
        assert_eq!(core.status().default_profile.source, Source::Native);
    }

    #[test]
    fn native_write_failure_after_commit_is_degraded_and_keeps_the_selection() {
        use std::os::unix::fs::PermissionsExt;
        let env = Env::new("degraded");
        let mut core = env.open();
        let id = import(
            &mut core,
            1,
            &env.source("a.png", &png_rgb(2, 2, [9, 9, 9])),
        )
        .wallpaper_id
        .unwrap();
        let dir = env
            .root
            .join("xdg/cosmic/com.system76.CosmicBackground.Dark/v1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let revision = apply(&mut core, Target::Default, &id);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(revision.is_ok(), "the durable change is committed");
        let status = core.status();
        assert_eq!(status.default_profile.source, Source::Managed(id.clone()));
        assert_eq!(
            status.outputs[0].presentation_state,
            PresentationState::Degraded
        );
        assert!(status.outputs[0].error.is_some());
        drop(core);
        let core = env.open();
        assert_eq!(
            core.status().outputs[0].presentation_state,
            PresentationState::Static,
            "recovers on restart"
        );
    }

    #[test]
    fn receipts_expire_after_seven_days_and_are_bounded() {
        let mut s = State::default();
        let receipt = |n: u64, at: u64| Receipt {
            fingerprint: "f".repeat(64),
            request_id: format!("00000000-0000-4000-8000-{n:012}"),
            job_id: format!("00000000-0000-4000-8000-{n:012}"),
            state: "failed".into(),
            wallpaper_id: None,
            error_code: Some("IoFailure".into()),
            reference: None,
            completed_bytes: 0,
            total_bytes: None,
            completed_at: at,
        };
        let now = 10 * RECEIPT_TTL_SECS;
        s.receipts.push(receipt(0, now - RECEIPT_TTL_SECS));
        for n in 1..=300 {
            s.receipts.push(receipt(n, now - 1));
        }
        prune_receipts(&mut s, now);
        assert_eq!(s.receipts.len(), MAX_RECEIPTS);
        assert!(
            s.receipts.iter().all(|r| r.completed_at == now - 1),
            "expired one dropped"
        );
        assert_eq!(
            s.receipts.last().unwrap().request_id,
            receipt(300, 0).request_id,
            "newest kept"
        );
    }

    #[test]
    fn poster_cache_evicts_least_recently_used() {
        let pic = |n: usize| {
            Arc::new(Picture {
                width: 1,
                height: 1,
                rgba: vec![0; n],
            })
        };
        let mut cache = PosterCache::new(10);
        cache.put(("a".into(), 1, 1), pic(4));
        cache.put(("b".into(), 1, 1), pic(4));
        assert!(cache.get(&("a".into(), 1, 1)).is_some());
        cache.put(("c".into(), 1, 1), pic(4));
        assert!(
            cache.get(&("b".into(), 1, 1)).is_none(),
            "least recently used evicted"
        );
        assert!(cache.get(&("a".into(), 1, 1)).is_some());
        assert!(cache.used <= 10);
        cache.forget("a");
        assert!(
            cache.get(&("a".into(), 1, 1)).is_none(),
            "regenerated on next request"
        );
    }

    #[test]
    fn fingerprint_depends_on_kind_and_exact_path() {
        assert_ne!(
            fingerprint(ImportKind::File, "/a"),
            fingerprint(ImportKind::Folder, "/a")
        );
        assert_ne!(
            fingerprint(ImportKind::File, "/a"),
            fingerprint(ImportKind::File, "/a/")
        );
        assert_eq!(fingerprint(ImportKind::File, "/a").len(), 64);
    }
}
