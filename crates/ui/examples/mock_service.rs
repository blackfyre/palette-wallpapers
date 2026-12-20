//! In-memory stand-in for the wallpaper service, for running the applet and the library window
//! during development and for screenshots.
//!
//! It serves the v1 contract with fixed fixture data and procedurally drawn posters. It
//! renders nothing on any display and writes no file. Run it on a private session bus, never
//! next to the real service:
//!
//! ```sh
//! dbus-run-session -- sh -c 'cargo run --example mock_service & sleep 1; cargo run --bin palette-wallpapers-library'
//! ```

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ipc_contract::bus::{BUS_NAME, OBJECT_PATH};
use ipc_contract::dbus::{
    Handler, Peer, Reply, Server, emit_import_job_changed, emit_state_changed,
};
use ipc_contract::error::{Error, ErrorCode};
use ipc_contract::ids::{EpochId, JobId, OutputId, PreviewId, ReferenceId, WallpaperId};
use ipc_contract::requests::{
    Apply, ClearOverride, GetPoster, ListWallpapers, Remove, RestoreNative, SetPlayback,
    SetScaling, StartImport,
};
use ipc_contract::responses::{Job, Output, Status, Wallpaper, WallpaperPage, fit_box};
use ipc_contract::values::{
    AssetType, Availability, Field, Fps, JobState, Overrides, Playback, PlaybackMode,
    PresentationState, Profile, Revision, Scaling, Sort, Source, SpeedMilli, Target,
};
use ipc_contract::wire::{Capabilities, Frame};

struct State {
    revision: Revision,
    default_profile: Profile,
    outputs: Vec<(OutputId, &'static str, bool, Overrides)>,
    library: Vec<(Wallpaper, [u8; 3])>,
    recents: Vec<WallpaperId>,
    previews: HashMap<PreviewId, (WallpaperId, u64)>,
    jobs: HashMap<JobId, Job>,
    counter: u8,
}

struct Mock {
    state: Mutex<State>,
    connection: OnceLock<zbus::Connection>,
}

fn id<T>(parse: fn(&str) -> Result<T, ipc_contract::ids::InvalidId>, n: u8) -> T {
    parse(&format!("{n:08x}-0000-4000-8000-{n:012x}")).expect("fixture id")
}

fn wallpaper(n: u8, title: &str, types: &[AssetType], availability: Availability) -> Wallpaper {
    Wallpaper {
        id: id(WallpaperId::parse, n),
        title: title.to_owned(),
        author: (n == 1).then(|| "Example Artist".to_owned()),
        license: (n == 1).then(|| "CC BY 4.0".to_owned()),
        source: None,
        asset_types: types.to_vec(),
        availability,
        encoded_bytes: 250_000,
    }
}

impl Mock {
    fn new() -> Self {
        let default_profile = Profile {
            source: Source::Native,
            playback: Playback {
                mode: PlaybackMode::Playing,
                speed_milli: SpeedMilli::NORMAL,
                fps: Fps::new(30).expect("fps"),
            },
            scaling: Scaling::Fill,
        };
        let library = vec![
            (
                wallpaper(
                    1,
                    "Harbour at night",
                    &[AssetType::Indexed, AssetType::Apng],
                    Availability::Available,
                ),
                [20, 40, 110],
            ),
            (
                wallpaper(2, "Forest", &[AssetType::Indexed], Availability::Available),
                [30, 110, 50],
            ),
            (
                wallpaper(3, "Snow", &[AssetType::Image], Availability::Available),
                [200, 210, 230],
            ),
            (
                wallpaper(4, "Neon", &[AssetType::Apng], Availability::Available),
                [170, 30, 150],
            ),
            (
                wallpaper(5, "Old sunset", &[AssetType::Image], Availability::Missing),
                [200, 90, 30],
            ),
        ];
        let harbour = library[0].0.id.clone();
        let forest = library[1].0.id.clone();
        let display_b_overrides = Overrides {
            source: Some(Source::Managed(forest.clone())),
            ..Overrides::default()
        };
        let retained = Overrides {
            fps: Fps::new(15),
            scaling: Some(Scaling::Fit),
            ..Overrides::default()
        };
        let mut state = State {
            revision: Revision {
                epoch: id(EpochId::parse, 0xee),
                number: 1,
            },
            default_profile,
            outputs: vec![
                (
                    id(OutputId::parse, 0xa1),
                    "DP-1",
                    true,
                    Overrides::default(),
                ),
                (
                    id(OutputId::parse, 0xb2),
                    "HDMI-A-1",
                    true,
                    display_b_overrides,
                ),
                (id(OutputId::parse, 0xc3), "DP-2", false, retained),
            ],
            library,
            recents: vec![forest, harbour.clone()],
            previews: HashMap::new(),
            jobs: HashMap::new(),
            counter: 0x40,
        };
        state.default_profile.source = Source::Managed(harbour);
        Self {
            state: Mutex::new(state),
            connection: OnceLock::new(),
        }
    }

    fn reference(&self) -> ReferenceId {
        let mut s = self.state.lock().expect("lock");
        s.counter = s.counter.wrapping_add(1);
        id(ReferenceId::parse, s.counter)
    }

    fn fail(&self, code: ErrorCode) -> Error {
        Error::new(code, self.reference())
    }

    fn status(&self) -> Status {
        let s = self.state.lock().expect("lock");
        Status {
            api_major: 1,
            api_minor: 0,
            revision: s.revision.clone(),
            capabilities: Capabilities {
                native_integration: true,
                gpu_animation: false,
                animated_preview: true,
                visibility_notifications: false,
                reduced_motion_signal: false,
            },
            default_profile: s.default_profile.clone(),
            outputs: s
                .outputs
                .iter()
                .map(|(oid, connector, connected, overrides)| {
                    let effective = overrides.resolve(&s.default_profile);
                    Output {
                        id: oid.clone(),
                        connector: (*connector).to_owned(),
                        make: Some("Dell".to_owned()),
                        model: Some("U2720Q".to_owned()),
                        serial: None,
                        connected: *connected,
                        overrides: overrides.clone(),
                        presentation_state: match &effective.source {
                            Source::Native => PresentationState::Native,
                            Source::Managed(_) => PresentationState::Static,
                        },
                        effective_profile: effective,
                        error: None,
                    }
                })
                .collect(),
            recents: s.recents.clone(),
            reduced_motion_enabled: None,
            service_error: None,
        }
    }

    /// Checks the revision, applies `change`, bumps the revision and signals.
    fn mutate(
        &self,
        expected: &Revision,
        change: impl FnOnce(&mut State) -> Result<(), ErrorCode>,
    ) -> Result<Revision, Error> {
        let result = {
            let mut s = self.state.lock().expect("lock");
            if *expected != s.revision {
                Err(Error::conflict(
                    id(ReferenceId::parse, 0x99),
                    s.revision.clone(),
                ))
            } else {
                match change(&mut s) {
                    Ok(()) => {
                        s.revision.number += 1;
                        Ok(s.revision.clone())
                    }
                    Err(code) => Err(Error::new(code, id(ReferenceId::parse, 0x98))),
                }
            }
        };
        if let Ok(rev) = &result {
            self.signal_state(rev.clone());
        }
        result
    }

    fn signal_state(&self, rev: Revision) {
        if let Some(c) = self.connection.get().cloned() {
            tokio::spawn(async move {
                let _ = emit_state_changed(&c, rev).await;
            });
        }
    }

    fn colour_of(&self, wid: &WallpaperId) -> Option<[u8; 3]> {
        let s = self.state.lock().expect("lock");
        s.library
            .iter()
            .find(|(w, _)| &w.id == wid)
            .map(|(_, c)| *c)
    }
}

fn overrides_for<'a>(
    s: &'a mut State,
    target: &Target,
) -> Result<Option<&'a mut Overrides>, ErrorCode> {
    match target {
        Target::Default => Ok(None),
        Target::Display(oid) => match s.outputs.iter_mut().find(|o| &o.0 == oid) {
            Some(o) if o.2 => Ok(Some(&mut o.3)),
            _ => Err(ErrorCode::UnsupportedOutput),
        },
    }
}

/// A 16:9 gradient poster with a horizon band; `phase` shifts the band (preview frames).
fn draw(colour: [u8; 3], box_w: u32, box_h: u32, phase: u64, sequence: u64) -> Frame {
    let (w, h) = fit_box(1920, 1080, box_w, box_h);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let t = y * 255 / h.max(1);
            let band =
                ((u64::from(x) * 8 / u64::from(w.max(1))) + phase).is_multiple_of(8) && y > h / 2;
            let k = |c: u8| -> u8 {
                let v = u32::from(c) * (255 - t) / 255 + t / 4;
                if band {
                    (v + 70).min(255) as u8
                } else {
                    v as u8
                }
            };
            rgba.extend_from_slice(&[k(colour[0]), k(colour[1]), k(colour[2]), 255]);
        }
    }
    Frame {
        width: w,
        height: h,
        sequence,
        rgba_bytes: rgba,
    }
}

impl Handler for Mock {
    fn new_reference(&self) -> ReferenceId {
        self.reference()
    }

    async fn get_status(&self, _peer: Peer) -> Reply<Status> {
        Ok(Ok(self.status()))
    }

    async fn list_wallpapers(&self, _peer: Peer, req: ListWallpapers) -> Reply<WallpaperPage> {
        let s = self.state.lock().expect("lock");
        if req.revision != s.revision {
            return Ok(Err(Error::conflict(
                id(ReferenceId::parse, 0x97),
                s.revision.clone(),
            )));
        }
        let mut entries: Vec<Wallpaper> = s.library.iter().map(|(w, _)| w.clone()).collect();
        entries.sort_by(|a, b| a.title.cmp(&b.title).then(a.id.cmp(&b.id)));
        if req.sort == Sort::TitleDesc {
            entries.sort_by(|a, b| b.title.cmp(&a.title).then(a.id.cmp(&b.id)));
        }
        let start = (req.offset as usize).min(entries.len());
        let end = (start + req.limit as usize).min(entries.len());
        let next = (end < entries.len()).then(|| u32::try_from(end).unwrap_or(u32::MAX));
        Ok(Ok(WallpaperPage {
            entries: entries[start..end].to_vec(),
            next_offset: next,
            revision: s.revision.clone(),
        }))
    }

    async fn get_poster(&self, _peer: Peer, req: GetPoster) -> Reply<Frame> {
        Ok(match self.colour_of(&req.id) {
            Some(c) => Ok(draw(c, req.box_width, req.box_height, 0, 0)),
            None => Err(self.fail(ErrorCode::NotFound)),
        })
    }

    async fn begin_preview(&self, _peer: Peer, wid: WallpaperId) -> Reply<PreviewId> {
        if self.colour_of(&wid).is_none() {
            return Ok(Err(self.fail(ErrorCode::NotFound)));
        }
        let mut s = self.state.lock().expect("lock");
        s.counter = s.counter.wrapping_add(1);
        let pid = id(PreviewId::parse, s.counter);
        s.previews.clear();
        s.previews.insert(pid.clone(), (wid, 0));
        Ok(Ok(pid))
    }

    async fn get_preview_frame(
        &self,
        _peer: Peer,
        pid: PreviewId,
        after: u64,
    ) -> Reply<Option<Frame>> {
        let entry = self.state.lock().expect("lock").previews.get(&pid).cloned();
        let Some((wid, _)) = entry else {
            return Ok(Err(self.fail(ErrorCode::NotFound)));
        };
        let colour = self.colour_of(&wid).unwrap_or([0, 0, 0]);
        let sequence = after + 1;
        Ok(Ok(Some(draw(colour, 640, 360, sequence / 3, sequence))))
    }

    async fn end_preview(&self, _peer: Peer, pid: PreviewId) -> Reply<()> {
        self.state.lock().expect("lock").previews.remove(&pid);
        Ok(Ok(()))
    }

    async fn start_import(&self, _peer: Peer, req: StartImport) -> Reply<JobId> {
        let job_id = {
            let mut s = self.state.lock().expect("lock");
            if s.jobs.values().any(|j| !j.state.is_terminal()) {
                return Ok(Err(Error::new(
                    ErrorCode::Busy,
                    id(ReferenceId::parse, 0x96),
                )));
            }
            s.counter = s.counter.wrapping_add(1);
            let job_id = id(JobId::parse, s.counter);
            s.jobs.insert(
                job_id.clone(),
                Job {
                    id: job_id.clone(),
                    state: JobState::Queued,
                    completed_bytes: 0,
                    total_bytes: Some(400_000),
                    wallpaper_id: None,
                    error: None,
                },
            );
            job_id
        };
        let title = std::path::Path::new(&req.local_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported")
            .to_owned();
        let me = MOCK.get().cloned().expect("mock");
        let jid = job_id.clone();
        tokio::spawn(async move {
            for (state, done) in [
                (JobState::Staging, 100_000),
                (JobState::Validating, 300_000),
                (JobState::Committing, 400_000),
            ] {
                tokio::time::sleep(Duration::from_millis(700)).await;
                {
                    let mut s = me.state.lock().expect("lock");
                    let Some(job) = s.jobs.get_mut(&jid) else {
                        return;
                    };
                    if job.state == JobState::Cancelled {
                        return;
                    }
                    job.state = state;
                    job.completed_bytes = done;
                }
                if let Some(c) = me.connection.get() {
                    let _ = emit_import_job_changed(c, jid.clone()).await;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            let rev = {
                let mut s = me.state.lock().expect("lock");
                s.counter = s.counter.wrapping_add(1);
                let n = s.counter;
                let wid = id(WallpaperId::parse, n);
                s.library.push((
                    Wallpaper {
                        id: wid.clone(),
                        title: title.clone(),
                        author: None,
                        license: None,
                        source: None,
                        asset_types: vec![AssetType::Image],
                        availability: Availability::Available,
                        encoded_bytes: 400_000,
                    },
                    [90, 90, 90],
                ));
                if let Some(job) = s.jobs.get_mut(&jid) {
                    job.state = JobState::Succeeded;
                    job.wallpaper_id = Some(wid);
                }
                s.revision.number += 1;
                s.revision.clone()
            };
            me.signal_state(rev);
            if let Some(c) = me.connection.get() {
                let _ = emit_import_job_changed(c, jid).await;
            }
        });
        Ok(Ok(job_id))
    }

    async fn get_import_job(&self, _peer: Peer, jid: JobId) -> Reply<Job> {
        let job = self.state.lock().expect("lock").jobs.get(&jid).cloned();
        Ok(job.ok_or_else(|| self.fail(ErrorCode::NotFound)))
    }

    async fn cancel_import(&self, _peer: Peer, jid: JobId) -> Reply<Job> {
        let mut s = self.state.lock().expect("lock");
        let Some(job) = s.jobs.get_mut(&jid) else {
            return Ok(Err(Error::new(
                ErrorCode::NotFound,
                id(ReferenceId::parse, 0x95),
            )));
        };
        match job.state {
            JobState::Queued | JobState::Staging | JobState::Validating => {
                job.state = JobState::Cancelled;
                Ok(Ok(job.clone()))
            }
            JobState::Cancelled => Ok(Ok(job.clone())),
            _ => Ok(Err(Error::new(
                ErrorCode::Conflict,
                id(ReferenceId::parse, 0x94),
            ))),
        }
    }

    async fn apply(&self, _peer: Peer, req: Apply) -> Reply<Revision> {
        Ok(self.mutate(&req.expected_revision, |s| {
            let available = s.library.iter().any(|(w, _)| {
                w.id == req.wallpaper_id && w.availability == Availability::Available
            });
            if !available {
                return Err(ErrorCode::MissingAsset);
            }
            let source = Source::Managed(req.wallpaper_id.clone());
            let patch = req.patch;
            match overrides_for(s, &req.target)? {
                Some(o) => {
                    o.source = Some(source);
                    if let Some(p) = patch {
                        o.mode = p.mode().or(o.mode);
                        o.scaling = p.scaling().or(o.scaling);
                        o.speed_milli = p.speed_milli().or(o.speed_milli);
                        o.fps = p.fps().or(o.fps);
                    }
                }
                None => {
                    s.default_profile.source = source;
                    if let Some(p) = patch {
                        let d = &mut s.default_profile;
                        d.playback.mode = p.mode().unwrap_or(d.playback.mode);
                        d.scaling = p.scaling().unwrap_or(d.scaling);
                    }
                }
            }
            s.recents.retain(|r| r != &req.wallpaper_id);
            s.recents.insert(0, req.wallpaper_id.clone());
            s.recents.truncate(3);
            Ok(())
        }))
    }

    async fn set_playback(&self, _peer: Peer, req: SetPlayback) -> Reply<Revision> {
        Ok(self.mutate(&req.expected_revision, |s| {
            match overrides_for(s, &req.target)? {
                Some(o) => {
                    o.mode = req.mode.or(o.mode);
                    o.speed_milli = req.speed_milli.or(o.speed_milli);
                    o.fps = req.fps.or(o.fps);
                }
                None => {
                    let p = &mut s.default_profile.playback;
                    p.mode = req.mode.unwrap_or(p.mode);
                    p.speed_milli = req.speed_milli.unwrap_or(p.speed_milli);
                    p.fps = req.fps.unwrap_or(p.fps);
                }
            }
            Ok(())
        }))
    }

    async fn set_scaling(&self, _peer: Peer, req: SetScaling) -> Reply<Revision> {
        Ok(self.mutate(&req.expected_revision, |s| {
            match overrides_for(s, &req.target)? {
                Some(o) => o.scaling = Some(req.scaling),
                None => s.default_profile.scaling = req.scaling,
            }
            Ok(())
        }))
    }

    async fn clear_override(&self, _peer: Peer, req: ClearOverride) -> Reply<Revision> {
        Ok(self.mutate(&req.expected_revision, |s| {
            let Some(o) = s.outputs.iter_mut().find(|o| o.0 == req.display_id) else {
                return Err(ErrorCode::NotFound);
            };
            for f in &req.fields {
                match f {
                    Field::Source => o.3.source = None,
                    Field::Mode => o.3.mode = None,
                    Field::SpeedMilli => o.3.speed_milli = None,
                    Field::Fps => o.3.fps = None,
                    Field::Scaling => o.3.scaling = None,
                }
            }
            let forget = !o.2 && o.3.is_empty();
            if forget {
                s.outputs.retain(|o| o.0 != req.display_id);
            }
            Ok(())
        }))
    }

    async fn restore_native(&self, _peer: Peer, req: RestoreNative) -> Reply<Revision> {
        Ok(self.mutate(&req.expected_revision, |s| {
            match overrides_for(s, &req.target)? {
                Some(o) => o.source = Some(Source::Native),
                None => s.default_profile.source = Source::Native,
            }
            Ok(())
        }))
    }

    async fn remove(&self, _peer: Peer, req: Remove) -> Reply<Revision> {
        Ok(self.mutate(&req.expected_revision, |s| {
            let before = s.library.len();
            s.library.retain(|(w, _)| w.id != req.wallpaper_id);
            if s.library.len() == before {
                return Err(ErrorCode::NotFound);
            }
            let gone = Source::Managed(req.wallpaper_id.clone());
            if s.default_profile.source == gone {
                s.default_profile.source = Source::Native;
            }
            for o in &mut s.outputs {
                if o.3.source.as_ref() == Some(&gone) {
                    o.3.source = Some(Source::Native);
                }
            }
            s.recents.retain(|r| r != &req.wallpaper_id);
            Ok(())
        }))
    }

    async fn retry_target(&self, _peer: Peer, _target: Target) -> Reply<()> {
        Ok(Ok(()))
    }
}

static MOCK: OnceLock<Arc<Mock>> = OnceLock::new();

#[tokio::main(flavor = "current_thread")]
async fn main() -> zbus::Result<()> {
    let mock = MOCK.get_or_init(|| Arc::new(Mock::new())).clone();
    let connection = zbus::connection::Builder::session()
        .name(BUS_NAME)
        .serve_at(OBJECT_PATH, Server::new(mock.clone()))
        .build()
        .await?;
    let _ = mock.connection.set(connection);
    println!("mock wallpaper service on {BUS_NAME}");
    std::future::pending::<()>().await;
    Ok(())
}
