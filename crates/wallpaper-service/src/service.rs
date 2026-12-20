//! The contract handler over the core.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ipc_contract::dbus::{Handler, Peer, Reply};
use ipc_contract::requests::{
    Apply, ClearOverride, GetPoster, ListWallpapers, Remove, RestoreNative, SetPlayback,
    SetScaling, StartImport,
};
use ipc_contract::{
    Error, ErrorCode, Frame, Job, JobId, PreviewId, ReferenceId, Revision, Status, Target,
    WallpaperId, WallpaperPage,
};
use tokio::sync::Mutex;

use crate::core::{Core, Event, PreviewStep, StartedImport};
use crate::library::{self, Picture};
use crate::util;

/// Preview frame box (handover §4.4).
const PREVIEW_BOX: (u32, u32) = scene_core::PREVIEW_BOX;

/// The D-Bus handler.
pub struct Service {
    core: Arc<Mutex<Core>>,
    conn: Arc<OnceLock<zbus::Connection>>,
    /// One poster render at a time: each may prepare up to the scene-core memory budget.
    posters: tokio::sync::Semaphore,
}

impl Service {
    /// A handler over `core`; signals go to `conn` once it is set.
    #[must_use]
    pub fn new(core: Arc<Mutex<Core>>, conn: Arc<OnceLock<zbus::Connection>>) -> Self {
        Self {
            core,
            conn,
            posters: tokio::sync::Semaphore::new(1),
        }
    }
}

fn reference() -> ReferenceId {
    ReferenceId::from_random_bytes(util::random_bytes())
}

/// Emits the core's pending events.
pub async fn emit(conn: &OnceLock<zbus::Connection>, events: Vec<Event>) {
    let Some(conn) = conn.get() else { return };
    for e in events {
        let r = match e {
            Event::State(r) => ipc_contract::dbus::emit_state_changed(conn, r).await,
            Event::Job(j) => ipc_contract::dbus::emit_import_job_changed(conn, j).await,
        };
        if r.is_err() {
            crate::diag::log("signal.failed", &[]);
        }
    }
}

fn peer_name(peer: &Peer) -> String {
    peer.0.clone().unwrap_or_default()
}

fn frame(p: &Picture, sequence: u64) -> Frame {
    Frame {
        width: p.width,
        height: p.height,
        sequence,
        rgba_bytes: p.rgba.clone(),
    }
}

async fn render(dir: std::path::PathBuf, w: u32, h: u32) -> Result<Arc<Picture>, Error> {
    match tokio::task::spawn_blocking(move || library::render_poster(&dir, w, h)).await {
        Ok(Ok(p)) => Ok(Arc::new(p)),
        Ok(Err(fail)) => Err(Error::new(ErrorCode::Unavailable, reference())
            .with_retryable(fail.code == ErrorCode::IoFailure)),
        Err(_) => Err(Error::new(ErrorCode::RendererFailure, reference())),
    }
}

impl Service {
    async fn with<T>(&self, f: impl FnOnce(&mut Core) -> Result<T, Error>) -> Reply<T> {
        let (result, events) = {
            let mut core = self.core.lock().await;
            let r = f(&mut core);
            (r, core.take_events())
        };
        emit(&self.conn, events).await;
        Ok(result)
    }

    async fn run_import(
        core: Arc<Mutex<Core>>,
        conn: Arc<OnceLock<zbus::Connection>>,
        work: crate::core::ImportWork,
    ) {
        let job_id = work.job_id.clone();
        let progress_view = {
            // Poll the shared progress for stage changes while the worker runs.
            let core = core.clone();
            let conn = conn.clone();
            let job_id = job_id.clone();
            tokio::spawn(async move {
                let mut last = None;
                loop {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let state = core.lock().await.job(&job_id).ok().map(|j| j.state);
                    match state {
                        Some(s) if s.is_terminal() => break,
                        None => break,
                        s if s != last => {
                            last = s;
                            emit(&conn, vec![Event::Job(job_id.clone())]).await;
                        }
                        _ => {}
                    }
                }
            })
        };
        let deadline = work.deadline();
        let task = tokio::task::spawn_blocking(move || work.run());
        let events = supervise(&core, &job_id, deadline, task).await;
        progress_view.abort();
        emit(&conn, events).await;
    }
}

type ImportTask = tokio::task::JoinHandle<(JobId, Result<library::Staged, library::ImportFail>)>;

/// Waits for the import worker, but never past its deadline: a worker blocked in a read (for
/// example on a stalled mount) cannot keep the service `Busy`. The job then ends with `Timeout`.
/// The dropped handle detaches the worker; the cancel flag stops it at its next check, it
/// removes its own staging on that error, and start-up clears anything left.
async fn supervise(
    core: &Arc<Mutex<Core>>,
    job_id: &JobId,
    deadline: std::time::Instant,
    task: ImportTask,
) -> Vec<Event> {
    let at = tokio::time::Instant::from_std(deadline);
    match tokio::time::timeout_at(at, task).await {
        Ok(joined) => {
            let (id, outcome) = joined.unwrap_or_else(|_| {
                (
                    job_id.clone(),
                    Err(library::ImportFail {
                        code: ErrorCode::IoFailure,
                        field: None,
                    }),
                )
            });
            let mut c = core.lock().await;
            c.finish_import(&id, outcome);
            c.take_events()
        }
        Err(_elapsed) => {
            crate::diag::log("import.deadline", &[]);
            let mut c = core.lock().await;
            c.expire_import(job_id);
            c.take_events()
        }
    }
}

impl Service {}

impl Handler for Service {
    fn new_reference(&self) -> ReferenceId {
        reference()
    }

    fn response_rejected(
        &self,
        method: &'static str,
        _field: &ipc_contract::ArgError,
        _reference: &ReferenceId,
    ) {
        crate::diag::log("response.rejected", &[("method", method)]);
    }

    async fn get_status(&self, _peer: Peer) -> Reply<Status> {
        self.with(|c| Ok(c.status())).await
    }

    async fn list_wallpapers(&self, _peer: Peer, req: ListWallpapers) -> Reply<WallpaperPage> {
        self.with(|c| c.list(&req)).await
    }

    async fn get_poster(&self, _peer: Peer, req: GetPoster) -> Reply<Frame> {
        let dir = {
            let mut c = self.core.lock().await;
            if let Some(p) = c.cached_poster(&req.id, req.box_width, req.box_height) {
                return Ok(Ok(frame(&p, 0)));
            }
            match c.renderable(&req.id) {
                Ok(d) => d,
                Err(e) => return Ok(Err(e)),
            }
        };
        let Ok(_permit) = self.posters.acquire().await else {
            return Ok(Err(Error::new(ErrorCode::Unavailable, reference())));
        };
        if let Some(p) =
            self.core
                .lock()
                .await
                .cached_poster(&req.id, req.box_width, req.box_height)
        {
            return Ok(Ok(frame(&p, 0)));
        }
        match render(dir, req.box_width, req.box_height).await {
            Ok(p) => {
                self.core.lock().await.store_poster(
                    &req.id,
                    req.box_width,
                    req.box_height,
                    p.clone(),
                );
                Ok(Ok(frame(&p, 0)))
            }
            Err(e) => Ok(Err(e)),
        }
    }

    async fn begin_preview(&self, peer: Peer, id: WallpaperId) -> Reply<PreviewId> {
        let (pid, dir) = match self.core.lock().await.begin_preview(&peer_name(&peer), &id) {
            Ok(v) => v,
            Err(e) => return Ok(Err(e)),
        };
        match tokio::task::spawn_blocking(move || library::load_renderer(&dir)).await {
            Ok(Ok(renderer)) => {
                self.core.lock().await.set_preview_renderer(&pid, renderer);
                Ok(Ok(pid))
            }
            other => {
                let _ = self.core.lock().await.end_preview(&peer_name(&peer), &pid);
                let code = match other {
                    Ok(Err(fail)) if fail.code == ErrorCode::ResourceLimit => {
                        ErrorCode::ResourceLimit
                    }
                    _ => ErrorCode::Unavailable,
                };
                Ok(Err(Error::new(code, reference())))
            }
        }
    }

    async fn get_preview_frame(
        &self,
        peer: Peer,
        id: PreviewId,
        after_sequence: u64,
    ) -> Reply<Option<Frame>> {
        let step = self
            .core
            .lock()
            .await
            .preview_frame(&peer_name(&peer), &id, after_sequence);
        match step {
            Err(e) => Ok(Err(e)),
            Ok(PreviewStep::Unchanged) => Ok(Ok(None)),
            Ok(PreviewStep::Ready(sequence, p)) => Ok(Ok(Some(frame(&p, sequence)))),
            Ok(PreviewStep::Render {
                sequence,
                t,
                renderer,
            }) => {
                let rendered = tokio::task::spawn_blocking(move || {
                    let mut r = renderer.lock().map_err(|_| ())?;
                    Ok::<_, ()>(Arc::new(library::render_fit(
                        &mut r,
                        t,
                        PREVIEW_BOX.0,
                        PREVIEW_BOX.1,
                    )))
                })
                .await;
                match rendered {
                    Ok(Ok(p)) => {
                        self.core
                            .lock()
                            .await
                            .store_preview_frame(&id, sequence, p.clone());
                        Ok(Ok(Some(frame(&p, sequence))))
                    }
                    _ => Ok(Err(Error::new(ErrorCode::RendererFailure, reference()))),
                }
            }
        }
    }

    async fn end_preview(&self, peer: Peer, id: PreviewId) -> Reply<()> {
        self.with(|c| c.end_preview(&peer_name(&peer), &id)).await
    }

    async fn start_import(&self, _peer: Peer, req: StartImport) -> Reply<JobId> {
        let (started, events) = {
            let mut c = self.core.lock().await;
            let r = c.start_import(&req);
            (r, c.take_events())
        };
        emit(&self.conn, events).await;
        match started {
            Ok(StartedImport::Existing(id)) => Ok(Ok(id)),
            Ok(StartedImport::New(work)) => {
                let id = work.job_id.clone();
                tokio::spawn(Self::run_import(self.core.clone(), self.conn.clone(), work));
                Ok(Ok(id))
            }
            Err(e) => Ok(Err(e)),
        }
    }

    async fn get_import_job(&self, _peer: Peer, id: JobId) -> Reply<Job> {
        self.with(|c| c.job(&id)).await
    }

    async fn cancel_import(&self, _peer: Peer, id: JobId) -> Reply<Job> {
        self.with(|c| c.cancel_import(&id)).await
    }

    async fn apply(&self, _peer: Peer, req: Apply) -> Reply<Revision> {
        self.with(|c| c.apply(&req)).await
    }

    async fn set_playback(&self, _peer: Peer, req: SetPlayback) -> Reply<Revision> {
        self.with(|c| c.set_playback(&req)).await
    }

    async fn set_scaling(&self, _peer: Peer, req: SetScaling) -> Reply<Revision> {
        self.with(|c| c.set_scaling(&req)).await
    }

    async fn clear_override(&self, _peer: Peer, req: ClearOverride) -> Reply<Revision> {
        self.with(|c| c.clear_override(&req)).await
    }

    async fn restore_native(&self, _peer: Peer, req: RestoreNative) -> Reply<Revision> {
        self.with(|c| c.restore_native(&req)).await
    }

    async fn remove(&self, _peer: Peer, req: Remove) -> Reply<Revision> {
        self.with(|c| c.remove(&req)).await
    }

    async fn retry_target(&self, _peer: Peer, target: Target) -> Reply<()> {
        self.with(|c| c.retry_target(&target)).await
    }
}

#[cfg(test)]
mod tests {
    //! The service over a peer-to-peer D-Bus connection, end to end through the contract client.

    use super::*;
    use crate::library::fixtures::png_rgb;
    use crate::native::CosmicBg;
    use crate::paths::Paths;
    use ipc_contract::dbus::{Client, Server, Wallpapers1Proxy};
    use ipc_contract::{ImportKind, JobState, RequestId, Sort, bus};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;

    struct Env(PathBuf);
    impl Drop for Env {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn import_list_poster_preview_and_apply_over_dbus() {
        let root = std::env::temp_dir().join(format!("pw-bus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let env = Env(root.clone());
        std::fs::create_dir_all(root.join("drm/card0-eDP-1")).unwrap();
        std::fs::write(root.join("drm/card0-eDP-1/status"), "connected\n").unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let png = root.join("src/Blue Hour.png");
        std::fs::write(&png, png_rgb(64, 36, [0, 0, 200])).unwrap();

        let paths = Paths::under(
            &root.join("data"),
            &root.join("config"),
            &root.join("cache"),
            &root.join("run"),
        );
        let core = Core::open(
            paths,
            Some(CosmicBg::at(&root.join("xdg"))),
            root.join("drm"),
            true,
        )
        .unwrap();
        let core = Arc::new(Mutex::new(core));
        let cell = Arc::new(OnceLock::new());
        let service = Arc::new(Service::new(core, cell.clone()));

        let (a, b) = UnixStream::pair().unwrap();
        let server = zbus::connection::Builder::unix_stream(a)
            .server(zbus::Guid::generate())
            .p2p()
            .serve_at(bus::OBJECT_PATH, Server::new(service))
            .build();
        let client = zbus::connection::Builder::unix_stream(b).p2p().build();
        let (server, client) = tokio::join!(server, client);
        let server = server.unwrap();
        let _ = cell.set(server);
        let client = Client::from_proxy(Wallpapers1Proxy::new(&client.unwrap()).await.unwrap());

        let status = client.get_status().await.unwrap();
        assert_eq!(status.outputs.len(), 1);
        assert!(status.capabilities.native_integration);
        assert!(!status.capabilities.gpu_animation);

        let job = client
            .start_import(
                &RequestId::from_random_bytes([7; 16]),
                ImportKind::File,
                png.to_str().unwrap(),
            )
            .await
            .unwrap();
        let mut done = None;
        for _ in 0..200 {
            let j = client.get_import_job(&job).await.unwrap();
            if j.state.is_terminal() {
                done = Some(j);
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let done = done.expect("import finishes");
        assert_eq!(done.state, JobState::Succeeded);
        let id = done.wallpaper_id.unwrap();

        let status = client.get_status().await.unwrap();
        let page = client
            .list_wallpapers(&status.revision, Sort::TitleAsc, 0, 10)
            .await
            .unwrap();
        assert_eq!(page.entries[0].title, "Blue Hour");

        let poster = client.get_poster(&id, 320, 180).await.unwrap();
        assert_eq!(
            (poster.width, poster.height, poster.sequence),
            (320, 180, 0)
        );
        assert_eq!(&poster.rgba_bytes[..4], &[0, 0, 200, 255]);

        let preview = client.begin_preview(&id).await.unwrap();
        let first = client
            .get_preview_frame(&preview, 0)
            .await
            .unwrap()
            .expect("a frame");
        assert_eq!((first.width, first.height), (640, 360));
        assert!(
            client
                .get_preview_frame(&preview, first.sequence)
                .await
                .unwrap()
                .is_none()
        );
        client.end_preview(&preview).await.unwrap();

        let revision = client
            .apply(&status.revision, Target::Default, &id, None)
            .await
            .unwrap();
        assert!(revision.number > status.revision.number);
        let after = client.get_status().await.unwrap();
        assert_eq!(
            after.outputs[0].presentation_state,
            ipc_contract::PresentationState::Static
        );
        drop(env);
    }

    #[tokio::test]
    async fn a_blocked_import_ends_at_its_deadline() {
        // Review of PR 40, S5: a worker stuck in a read must not keep imports Busy.
        let root = std::env::temp_dir().join(format!("pw-deadline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _env = Env(root.clone());
        std::fs::create_dir_all(root.join("drm")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let png = root.join("src/a.png");
        std::fs::write(&png, png_rgb(1, 1, [0, 0, 0])).unwrap();
        let paths = Paths::under(
            &root.join("data"),
            &root.join("config"),
            &root.join("cache"),
            &root.join("run"),
        );
        let core = Arc::new(Mutex::new(
            Core::open(paths, None, root.join("drm"), true).unwrap(),
        ));
        let req = ipc_contract::requests::StartImport {
            request_id: RequestId::from_random_bytes([3; 16]),
            kind: ImportKind::File,
            local_path: png.to_str().unwrap().into(),
        };
        let StartedImport::New(work) = core.lock().await.start_import(&req).unwrap() else {
            panic!()
        };
        let job = work.job_id.clone();
        let task = tokio::task::spawn_blocking(move || {
            std::thread::sleep(Duration::from_secs(2)); // A stalled mount.
            work.run()
        });
        let started = std::time::Instant::now();
        supervise(&core, &job, started + Duration::from_millis(100), task).await;
        assert!(started.elapsed() < Duration::from_secs(1));
        let j = core.lock().await.job(&job).unwrap();
        assert_eq!(j.state, JobState::Failed);
        assert_eq!(j.error.unwrap().code, ErrorCode::Timeout);
    }
}
