//! End-to-end contract tests over a private peer-to-peer D-Bus connection: generated
//! signatures against the committed snapshot, proxy/server agreement, argument validation
//! in the binding, envelopes and the client-side version gate.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use ipc_contract::dbus::{CallError, Client, Handler, Peer, Reply, Server, Wallpapers1Proxy};
use ipc_contract::requests::{
    Apply, ClearOverride, GetPoster, ListWallpapers, Remove, RestoreNative, SetPlayback,
    SetScaling, StartImport,
};
use ipc_contract::wire::{RevisionWire, TargetWire};
use ipc_contract::{
    Capabilities, EpochId, Error, ErrorCode, Fps, Frame, ImportKind, Job, JobId, JobState,
    Playback, PlaybackMode, PreviewId, Profile, ReferenceId, RequestId, Revision, Scaling, Sort,
    Source, SpeedMilli, Status, Target, WallpaperId, WallpaperPage, bus,
};

const EPOCH: &str = "11111111-1111-4111-8111-111111111111";
const REF: &str = "22222222-2222-4222-8222-222222222222";
const W: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const J: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const P: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";

fn revision(number: u64) -> Revision {
    Revision {
        epoch: EpochId::parse(EPOCH).unwrap(),
        number,
    }
}

/// Stub handler: fixed answers, counts mutations, reports a configurable API major.
#[derive(Default)]
struct Stub {
    api_major: AtomicU32,
    mutations: AtomicUsize,
    /// Extra outputs in GetStatus.
    outputs: Mutex<Vec<ipc_contract::Output>>,
    /// Return a broken Job (succeeded without a wallpaper ID).
    broken_job: AtomicBool,
    /// Revision returned by mutations; default `revision(2)`.
    mutation_result: Mutex<Option<Revision>>,
    /// Responses replaced by the binding.
    rejected: AtomicUsize,
}

impl Stub {
    fn mutated(&self) -> Reply<Revision> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        Ok(Ok(self
            .mutation_result
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| revision(2))))
    }
}

impl Handler for Stub {
    fn new_reference(&self) -> ReferenceId {
        ReferenceId::parse(REF).unwrap()
    }
    fn response_rejected(&self, _: &'static str, _: &ipc_contract::ArgError, _: &ReferenceId) {
        self.rejected.fetch_add(1, Ordering::SeqCst);
    }
    async fn get_status(&self, _: Peer) -> Reply<Status> {
        Ok(Ok(Status {
            api_major: self.api_major.load(Ordering::SeqCst),
            api_minor: 0,
            revision: revision(1),
            capabilities: Capabilities {
                native_integration: true,
                ..Capabilities::default()
            },
            default_profile: Profile {
                source: Source::Native,
                playback: Playback {
                    mode: PlaybackMode::Static,
                    speed_milli: SpeedMilli::NORMAL,
                    fps: Fps::new(30).unwrap(),
                },
                scaling: Scaling::Fill,
            },
            outputs: self.outputs.lock().unwrap().clone(),
            recents: vec![WallpaperId::parse(W).unwrap()],
            reduced_motion_enabled: None,
            service_error: None,
        }))
    }
    async fn list_wallpapers(&self, _: Peer, req: ListWallpapers) -> Reply<WallpaperPage> {
        Ok(Ok(WallpaperPage {
            entries: vec![],
            next_offset: None,
            revision: req.revision,
        }))
    }
    async fn get_poster(&self, _: Peer, req: GetPoster) -> Reply<Frame> {
        let (w, h) = (req.box_width, req.box_height);
        Ok(Ok(Frame {
            width: w,
            height: h,
            sequence: 0,
            rgba_bytes: vec![0; (w * h * 4) as usize],
        }))
    }
    async fn begin_preview(&self, _: Peer, _: WallpaperId) -> Reply<PreviewId> {
        Ok(Ok(PreviewId::parse(P).unwrap()))
    }
    async fn get_preview_frame(&self, _: Peer, _: PreviewId, after: u64) -> Reply<Option<Frame>> {
        Ok(Ok((after < 3).then(|| Frame {
            width: 1,
            height: 1,
            sequence: after + 1,
            rgba_bytes: vec![1; 4],
        })))
    }
    async fn end_preview(&self, _: Peer, _: PreviewId) -> Reply<()> {
        Ok(Ok(()))
    }
    async fn start_import(&self, _: Peer, _: StartImport) -> Reply<JobId> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        Ok(Ok(JobId::parse(J).unwrap()))
    }
    async fn get_import_job(&self, _: Peer, id: JobId) -> Reply<Job> {
        if self.broken_job.load(Ordering::SeqCst) {
            return Ok(Ok(Job {
                id,
                state: JobState::Succeeded,
                completed_bytes: 1,
                total_bytes: None,
                wallpaper_id: None,
                error: None,
            }));
        }
        Ok(Ok(Job {
            id,
            state: JobState::Staging,
            completed_bytes: 5,
            total_bytes: Some(10),
            wallpaper_id: None,
            error: None,
        }))
    }
    async fn cancel_import(&self, _: Peer, id: JobId) -> Reply<Job> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        Ok(Ok(Job {
            id,
            state: JobState::Cancelled,
            completed_bytes: 5,
            total_bytes: Some(10),
            wallpaper_id: None,
            error: None,
        }))
    }
    async fn apply(&self, _: Peer, req: Apply) -> Reply<Revision> {
        if req.expected_revision.number != 1 {
            return Ok(Err(Error::conflict(self.new_reference(), revision(1))));
        }
        self.mutated()
    }
    async fn set_playback(&self, _: Peer, _: SetPlayback) -> Reply<Revision> {
        self.mutated()
    }
    async fn set_scaling(&self, _: Peer, _: SetScaling) -> Reply<Revision> {
        self.mutated()
    }
    async fn clear_override(&self, _: Peer, _: ClearOverride) -> Reply<Revision> {
        self.mutated()
    }
    async fn restore_native(&self, _: Peer, _: RestoreNative) -> Reply<Revision> {
        self.mutated()
    }
    async fn remove(&self, _: Peer, _: Remove) -> Reply<Revision> {
        self.mutated()
    }
    async fn retry_target(&self, _: Peer, _: Target) -> Reply<()> {
        Ok(Ok(()))
    }
}

async fn pair(stub: Arc<Stub>) -> (zbus::Connection, zbus::Connection) {
    let (a, b) = UnixStream::pair().unwrap();
    let guid = zbus::Guid::generate();
    let server = zbus::connection::Builder::unix_stream(a)
        .server(guid)
        .p2p()
        .serve_at(bus::OBJECT_PATH, Server::new(stub))
        .build();
    let client = zbus::connection::Builder::unix_stream(b).p2p().build();
    let (server, client) = tokio::join!(server, client);
    (server.unwrap(), client.unwrap())
}

async fn proxy(conn: &zbus::Connection) -> Wallpapers1Proxy<'static> {
    // A peer-to-peer server ignores the destination; the default identity is used.
    Wallpapers1Proxy::new(conn).await.unwrap()
}

fn stub(major: u32) -> Arc<Stub> {
    let s = Stub::default();
    s.api_major.store(major, Ordering::SeqCst);
    Arc::new(s)
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')? + start;
    Some(&tag[start..end])
}

/// Reduces introspection XML of our interface to one line per method or signal:
/// `method Name(in sig, ...) -> (out sig)` / `signal Name(sig, ...)`.
fn summarise(xml: &str) -> String {
    let start = xml
        .find(&format!("<interface name=\"{}\">", bus::INTERFACE))
        .expect("interface present");
    let body = &xml[start..];
    let body = &body[..body.find("</interface>").unwrap()];
    let mut out = String::new();
    let mut current: Option<(String, Vec<String>, Vec<String>)> = None;
    for raw in body.split('<').skip(1) {
        let tag = raw.split('>').next().unwrap();
        if tag.starts_with("method ") || tag.starts_with("signal ") {
            current = Some((
                format!("{} {}", &tag[..6], attr(tag, "name").unwrap()),
                vec![],
                vec![],
            ));
        } else if tag.starts_with("arg ") {
            let c = current.as_mut().unwrap();
            let entry = format!(
                "{}: {}",
                attr(tag, "name").unwrap_or("_"),
                attr(tag, "type").unwrap()
            );
            if attr(tag, "direction") == Some("out") {
                c.2.push(entry);
            } else {
                c.1.push(entry);
            }
        } else if tag == "/method" || tag == "/signal" {
            let (head, ins, outs) = current.take().unwrap();
            out.push_str(&format!("{head}({})", ins.join(", ")));
            if head.starts_with("method") {
                out.push_str(&format!(" -> ({})", outs.join(", ")));
            }
            out.push('\n');
        }
    }
    out
}

#[tokio::test]
async fn signatures_match_snapshot() {
    let (_server, client) = pair(stub(1)).await;
    let introspect = zbus::fdo::IntrospectableProxy::builder(&client)
        .destination(bus::BUS_NAME)
        .path(bus::OBJECT_PATH)
        .build()
        .await
        .unwrap();
    let xml = introspect.introspect().await.unwrap();
    let actual = summarise(&xml);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/signatures.snapshot");
    if std::env::var_os("UPDATE_SIGNATURE_SNAPSHOT").is_some() {
        std::fs::write(path, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        actual, expected,
        "D-Bus signatures changed. A shape change needs a version decision (docs/ipc.md); \
         regenerate with UPDATE_SIGNATURE_SNAPSHOT=1 only after that decision."
    );
    assert_eq!(
        actual.lines().filter(|l| l.starts_with("method")).count(),
        16
    );
    assert_eq!(
        actual.lines().filter(|l| l.starts_with("signal")).count(),
        2
    );
}

#[tokio::test]
async fn bus_constants_match_macro_literals() {
    let (_server, client) = pair(stub(1)).await;
    let p = Wallpapers1Proxy::new(&client).await.unwrap();
    assert_eq!(p.inner().interface().as_str(), bus::INTERFACE);
    assert_eq!(p.inner().path().as_str(), bus::OBJECT_PATH);
    assert_eq!(p.inner().destination().as_str(), bus::BUS_NAME);
    assert!(bus::ERROR_PREFIX.starts_with(bus::INTERFACE));
}

#[tokio::test]
async fn every_method_round_trips_through_the_client() {
    let stub = stub(1);
    let (_server, conn) = pair(stub.clone()).await;
    let c = Client::from_proxy(proxy(&conn).await);
    let status = c.get_status().await.unwrap();
    assert_eq!(status.revision, revision(1));
    let w = WallpaperId::parse(W).unwrap();
    let page = c
        .list_wallpapers(&status.revision, Sort::TitleAsc, 0, 100)
        .await
        .unwrap();
    assert!(page.entries.is_empty());
    let poster = c.get_poster(&w, 640, 360).await.unwrap();
    assert_eq!(poster.rgba_bytes.len(), 921_600);
    let preview = c.begin_preview(&w).await.unwrap();
    assert_eq!(
        c.get_preview_frame(&preview, 0)
            .await
            .unwrap()
            .unwrap()
            .sequence,
        1
    );
    assert!(c.get_preview_frame(&preview, 3).await.unwrap().is_none());
    c.end_preview(&preview).await.unwrap();
    let job = c
        .start_import(
            &RequestId::parse(J).unwrap(),
            ImportKind::Folder,
            "/tmp/scene",
        )
        .await
        .unwrap();
    assert_eq!(
        c.get_import_job(&job).await.unwrap().state,
        JobState::Staging
    );
    assert_eq!(
        c.cancel_import(&job).await.unwrap().state,
        JobState::Cancelled
    );
    let r = revision(1);
    assert_eq!(
        c.apply(&r, Target::Default, &w, None).await.unwrap(),
        revision(2)
    );
    c.set_playback(&r, Target::Default, Some(PlaybackMode::Paused), None, None)
        .await
        .unwrap();
    c.set_scaling(&r, Target::Default, Scaling::IntegerFit)
        .await
        .unwrap();
    let out = ipc_contract::OutputId::parse(P).unwrap();
    c.clear_override(&r, &out, &[ipc_contract::Field::Fps])
        .await
        .unwrap();
    c.restore_native(&r, Target::Display(out)).await.unwrap();
    c.remove(&r, &w).await.unwrap();
    c.retry_target(Target::Default).await.unwrap();
    assert_eq!(stub.mutations.load(Ordering::SeqCst), 8);
}

#[tokio::test]
async fn stale_revision_returns_conflict_with_current_revision() {
    let (_server, conn) = pair(stub(1)).await;
    let c = Client::from_proxy(proxy(&conn).await);
    let err = c
        .apply(
            &revision(0),
            Target::Default,
            &WallpaperId::parse(W).unwrap(),
            None,
        )
        .await
        .unwrap_err();
    match err {
        CallError::Service(e) => {
            assert_eq!(e.code, ErrorCode::Conflict);
            assert_eq!(e.current_revision, Some(revision(1)));
        }
        other => panic!("{other:?}"),
    }
}

fn rev_w() -> RevisionWire {
    RevisionWire {
        epoch: EPOCH.into(),
        number: 1,
    }
}

fn default_target() -> TargetWire {
    TargetWire {
        kind: "default".into(),
        output_id: vec![],
    }
}

async fn expect_invalid<T: zbus::Type>(env: ipc_contract::Envelope<T>, field: &str) {
    let err = env.into_result().unwrap().err().expect("error envelope");
    let err = Error::try_from(err).unwrap();
    assert_eq!(err.code, ErrorCode::InvalidArgument);
    assert_eq!(err.field.unwrap().as_str(), field);
    assert_eq!(err.reference.as_str(), REF);
}

#[tokio::test]
async fn binding_rejects_invalid_arguments_without_calling_the_handler() {
    let stub = stub(1);
    let (_server, conn) = pair(stub.clone()).await;
    let p = proxy(&conn).await;
    expect_invalid(
        p.set_scaling(rev_w(), default_target(), "stretch")
            .await
            .unwrap(),
        "scaling",
    )
    .await;
    expect_invalid(
        p.list_wallpapers(rev_w(), "title-asc", 0, 101)
            .await
            .unwrap(),
        "limit",
    )
    .await;
    expect_invalid(p.get_poster(W, 641, 360).await.unwrap(), "box_width").await;
    expect_invalid(
        p.clear_override(rev_w(), P, vec!["fps".into(), "fps".into()])
            .await
            .unwrap(),
        "fields[1]",
    )
    .await;
    expect_invalid(
        p.set_playback(rev_w(), default_target(), vec![], vec![1000, 2000], vec![])
            .await
            .unwrap(),
        "speed_milli",
    )
    .await;
    expect_invalid(
        p.set_playback(rev_w(), default_target(), vec![], vec![], vec![])
            .await
            .unwrap(),
        "mode",
    )
    .await;
    let display_without_id = TargetWire {
        kind: "display".into(),
        output_id: vec![],
    };
    expect_invalid(
        p.restore_native(rev_w(), display_without_id).await.unwrap(),
        "target.output_id",
    )
    .await;
    let long = format!("/{}", "a".repeat(4096));
    expect_invalid(
        p.start_import(J, "file", &long).await.unwrap(),
        "local_path",
    )
    .await;
    expect_invalid(p.remove(rev_w(), "").await.unwrap(), "wallpaper_id").await;
    assert_eq!(stub.mutations.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn major_mismatch_blocks_mutations() {
    let stub = stub(2);
    let (_server, conn) = pair(stub.clone()).await;
    let c = Client::from_proxy(proxy(&conn).await);
    let err = c
        .apply(
            &revision(1),
            Target::Default,
            &WallpaperId::parse(W).unwrap(),
            None,
        )
        .await
        .unwrap_err();
    assert!(
        matches!(err, CallError::IncompatibleVersion { service_major: 2 }),
        "{err:?}"
    );
    let err = c
        .start_import(&RequestId::parse(J).unwrap(), ImportKind::File, "/x.png")
        .await
        .unwrap_err();
    assert!(matches!(err, CallError::IncompatibleVersion { .. }));
    assert_eq!(stub.mutations.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn disconnected_service_is_a_transport_error() {
    let (server, conn) = pair(stub(1)).await;
    let c = Client::from_proxy(proxy(&conn).await);
    drop(server);
    // Give the server side time to close the socket.
    tokio::task::yield_now().await;
    match c.get_status().await {
        Err(CallError::Transport(_)) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn io_failure_error_does_not_carry_the_path() {
    use zbus::wire::{LE, serialized::Context, to_bytes};
    let path = "/home/user/.local/share/palette-wallpapers/secret-artwork.png";
    let io = std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        format!("cannot open {path}"),
    );
    let err = Error::io_failure(ReferenceId::parse(REF).unwrap(), &io);
    assert_eq!(err.code, ErrorCode::IoFailure);
    let wire: ipc_contract::wire::ErrorWire = err.into();
    let bytes = to_bytes(Context::new(LE, 0), &wire).unwrap();
    let haystack = String::from_utf8_lossy(&bytes);
    assert!(!haystack.contains("/home/user"), "{haystack}");
    assert!(!haystack.contains("secret-artwork"));
    assert!(haystack.contains(REF));
}

#[test]
fn revision_round_trips_through_dbus_encoding() {
    use zbus::wire::{LE, serialized::Context, to_bytes};
    let r: RevisionWire = revision(u64::MAX).into();
    let bytes = to_bytes(Context::new(LE, 0), &r).unwrap();
    let (back, _): (RevisionWire, _) = bytes.deserialize().unwrap();
    assert_eq!(Revision::try_from(back).unwrap(), revision(u64::MAX));
    let conflict = Error::conflict(ReferenceId::parse(REF).unwrap(), revision(9));
    let wire: ipc_contract::wire::ErrorWire = conflict.clone().into();
    let bytes = to_bytes(Context::new(LE, 0), &wire).unwrap();
    let (back, _): (ipc_contract::wire::ErrorWire, _) = bytes.deserialize().unwrap();
    assert_eq!(Error::try_from(back).unwrap(), conflict);
}

fn edid_output(model: &str) -> ipc_contract::Output {
    let s = Stub::default();
    let profile = futures_status_profile(&s);
    ipc_contract::Output {
        id: ipc_contract::OutputId::parse(P).unwrap(),
        connector: "DP-1".into(),
        make: Some("DEL".into()),
        model: Some(model.into()),
        serial: Some("SECRET-SERIAL-123\n".into()),
        connected: true,
        overrides: ipc_contract::Overrides::default(),
        effective_profile: profile,
        presentation_state: ipc_contract::PresentationState::Native,
        error: None,
    }
}

fn futures_status_profile(_: &Stub) -> Profile {
    Profile {
        source: Source::Native,
        playback: Playback {
            mode: PlaybackMode::Static,
            speed_milli: SpeedMilli::NORMAL,
            fps: Fps::new(30).unwrap(),
        },
        scaling: Scaling::Fill,
    }
}

/// Review item 1: an EDID monitor name ends with a newline. The server normalises it, so the
/// client accepts the status and mutations still work.
#[tokio::test]
async fn edid_text_is_normalised_by_the_server() {
    let stub = stub(1);
    stub.outputs
        .lock()
        .unwrap()
        .push(edid_output("DELL U2720Q\n"));
    let (_server, conn) = pair(stub.clone()).await;
    let c = Client::from_proxy(proxy(&conn).await);
    let status = c.get_status().await.unwrap();
    assert_eq!(status.outputs[0].model.as_deref(), Some("DELL U2720Q"));
    assert_eq!(
        status.outputs[0].serial.as_deref(),
        Some("SECRET-SERIAL-123")
    );
    c.set_scaling(&revision(1), Target::Default, Scaling::Fit)
        .await
        .unwrap();
    assert_eq!(stub.rejected.load(Ordering::SeqCst), 0);
}

/// Review item 1: a response that breaks an invariant the server cannot normalise is replaced
/// by `Unavailable`, never sent as a contract violation.
#[tokio::test]
async fn invalid_handler_response_becomes_unavailable() {
    let stub = stub(1);
    stub.broken_job.store(true, Ordering::SeqCst);
    let (_server, conn) = pair(stub.clone()).await;
    let c = Client::from_proxy(proxy(&conn).await);
    match c.get_import_job(&JobId::parse(J).unwrap()).await {
        Err(CallError::Service(e)) => assert_eq!(e.code, ErrorCode::Unavailable),
        other => panic!("{other:?}"),
    }
    assert_eq!(stub.rejected.load(Ordering::SeqCst), 1);
}

/// Review item 2: the serial never appears in Debug output of a status.
#[tokio::test]
async fn status_debug_has_no_serial() {
    let stub = stub(1);
    stub.outputs.lock().unwrap().push(edid_output("M"));
    let (_server, conn) = pair(stub).await;
    let c = Client::from_proxy(proxy(&conn).await);
    let status = c.get_status().await.unwrap();
    assert!(!format!("{status:?}").contains("SECRET-SERIAL"));
}

/// Review nit 7: a mutation result with another epoch or a lower number is a violation.
#[tokio::test]
async fn mutation_result_must_keep_epoch_and_not_go_backwards() {
    let stub = stub(1);
    let (_server, conn) = pair(stub.clone()).await;
    let c = Client::from_proxy(proxy(&conn).await);
    let other_epoch = Revision {
        epoch: EpochId::parse(REF).unwrap(),
        number: 9,
    };
    *stub.mutation_result.lock().unwrap() = Some(other_epoch);
    let err = c
        .set_scaling(&revision(1), Target::Default, Scaling::Fit)
        .await
        .unwrap_err();
    assert!(matches!(err, CallError::ContractViolation(_)), "{err:?}");
    *stub.mutation_result.lock().unwrap() = Some(revision(0));
    let err = c
        .set_scaling(&revision(1), Target::Default, Scaling::Fit)
        .await
        .unwrap_err();
    assert!(matches!(err, CallError::ContractViolation(_)), "{err:?}");
    *stub.mutation_result.lock().unwrap() = Some(revision(1));
    assert_eq!(
        c.set_scaling(&revision(1), Target::Default, Scaling::Fit)
            .await
            .unwrap(),
        revision(1)
    );
}

/// Review nit 5: only Conflict may carry a revision.
#[test]
fn revision_only_on_conflict() {
    let wire = ipc_contract::wire::ErrorWire {
        code: "Busy".into(),
        field: vec![],
        reference: REF.into(),
        retryable: true,
        current_revision: vec![rev_w()],
    };
    assert_eq!(
        Error::try_from(wire.clone()).unwrap_err().field().as_str(),
        "current_revision"
    );
    let conflict = ipc_contract::wire::ErrorWire {
        code: "Conflict".into(),
        ..wire.clone()
    };
    assert!(Error::try_from(conflict).is_ok());
    let import_conflict = ipc_contract::wire::ErrorWire {
        code: "Conflict".into(),
        current_revision: vec![],
        ..wire
    };
    assert!(Error::try_from(import_conflict).is_ok());
}

/// Review nit 6: signal arguments are validated.
#[test]
fn signals_are_validated() {
    use ipc_contract::dbus::{
        ImportJobChanged, StateChanged, import_job_changed_id, state_changed_revision,
    };
    let msg = zbus::Message::signal(bus::OBJECT_PATH, bus::INTERFACE, "StateChanged")
        .build(&(RevisionWire {
            epoch: "not-a-uuid".into(),
            number: 1,
        },))
        .unwrap();
    let sig = StateChanged::from_message(msg).unwrap();
    assert!(state_changed_revision(&sig).is_err());
    let msg = zbus::Message::signal(bus::OBJECT_PATH, bus::INTERFACE, "StateChanged")
        .build(&(rev_w(),))
        .unwrap();
    assert_eq!(
        state_changed_revision(&StateChanged::from_message(msg).unwrap()).unwrap(),
        revision(1)
    );
    let msg = zbus::Message::signal(bus::OBJECT_PATH, bus::INTERFACE, "ImportJobChanged")
        .build(&("../../etc",))
        .unwrap();
    assert!(import_job_changed_id(&ImportJobChanged::from_message(msg).unwrap()).is_err());
}

/// A private session bus: `dbus-daemon` with a generated configuration.
struct PrivateBus {
    child: std::process::Child,
    address: String,
}

impl PrivateBus {
    fn start() -> Self {
        use std::io::{BufRead, BufReader};
        let mut child = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("dbus-daemon is required for the owner-change test");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        Self {
            child,
            address: line.trim().to_owned(),
        }
    }

    async fn connect(&self) -> zbus::Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }

    async fn serve(&self, stub: Arc<Stub>) -> zbus::Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .name(bus::BUS_NAME)
            .serve_at(bus::OBJECT_PATH, Server::new(stub))
            .build()
            .await
            .unwrap()
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Review item 4: after the service is replaced by one with another major, the client checks
/// the version again before its next mutation and the new service sees no mutation.
#[tokio::test]
async fn version_gate_follows_the_name_owner() {
    let bus = PrivateBus::start();
    let first = bus.serve(stub(1)).await;
    let conn = bus.connect().await;
    let c = Client::new(&conn).await.unwrap();
    c.get_status().await.unwrap();
    c.set_scaling(&revision(1), Target::Default, Scaling::Fit)
        .await
        .unwrap();
    drop(first);
    let second_stub = stub(2);
    // Wait until the old owner has released the name.
    let dbus = zbus::fdo::DBusProxy::new(&conn).await.unwrap();
    for _ in 0..100 {
        if dbus
            .get_name_owner(bus::BUS_NAME.try_into().unwrap())
            .await
            .is_err()
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let _second = bus.serve(second_stub.clone()).await;
    let err = c
        .set_scaling(&revision(1), Target::Default, Scaling::Fit)
        .await
        .unwrap_err();
    assert!(
        matches!(err, CallError::IncompatibleVersion { service_major: 2 }),
        "{err:?}"
    );
    assert_eq!(second_stub.mutations.load(Ordering::SeqCst), 0);
}
