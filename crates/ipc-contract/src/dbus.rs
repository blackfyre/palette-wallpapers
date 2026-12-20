//! D-Bus binding of contract v1: the service-side interface, the generated proxy and a typed
//! client.
//!
//! The service implements [`Handler`] with validated requests and typed results and serves
//! [`Server`]. [`Server`] decodes and validates every argument with [`crate::requests`]; a
//! failure returns an `InvalidArgument` envelope and the handler is never called. Clients use
//! [`Client`], which validates every response and refuses mutations until it has seen a
//! compatible API major.

use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;

use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::error::ErrorCode;
use crate::error::{ArgError, Error};
use crate::ids::{JobId, PreviewId, ReferenceId, RequestId, WallpaperId};
use crate::requests::{
    self, Apply, ClearOverride, GetPoster, ListWallpapers, Remove, RestoreNative, SetPlayback,
    SetScaling, StartImport,
};
use crate::responses::{Job, Output, Status, Wallpaper, WallpaperPage};
use crate::values::{
    Field, Fps, ImportKind, PlaybackMode, ProfilePatch, Revision, Scaling, Sort, SpeedMilli,
    Target, opt,
};
use crate::wire::{
    Envelope, ErrorWire, Frame, JobWire, Opt, ProfilePatchWire, RevisionWire, StatusWire,
    TargetWire, Unit, WallpaperPageWire,
};
use crate::{API_MAJOR, bus};

/// Namespaced D-Bus transport errors. These are not domain errors: a client maps them, and
/// any connection failure, to "service unavailable".
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.blackfyre.PaletteWallpapers1.Error")]
pub enum TransportError {
    /// A zbus error.
    #[zbus(error)]
    ZBus(zbus::Error),
    /// The service core is not running (shutting down or failed).
    ServiceUnavailable,
}

/// A handler result: a transport failure, or a domain result.
pub type Reply<T> = Result<Result<T, Error>, TransportError>;

/// The calling bus peer: its unique connection name, when the bus provides one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Peer(pub Option<String>);

impl Peer {
    fn from_header(header: &Header<'_>) -> Self {
        Self(header.sender().map(|s| s.as_str().to_owned()))
    }
}

/// Service-side behaviour behind the interface. Every request is already validated.
pub trait Handler: Send + Sync + 'static {
    /// A fresh diagnostics reference for an error raised by the binding.
    fn new_reference(&self) -> ReferenceId;
    /// Called when a handler response breaks the contract and is replaced by `Unavailable`
    /// under `reference`. The service records it in local diagnostics.
    fn response_rejected(&self, method: &'static str, field: &ArgError, reference: &ReferenceId) {
        let _ = (method, field, reference);
    }
    /// GetStatus.
    fn get_status(&self, peer: Peer) -> impl Future<Output = Reply<Status>> + Send;
    /// ListWallpapers.
    fn list_wallpapers(
        &self,
        peer: Peer,
        req: ListWallpapers,
    ) -> impl Future<Output = Reply<WallpaperPage>> + Send;
    /// GetPoster.
    fn get_poster(&self, peer: Peer, req: GetPoster) -> impl Future<Output = Reply<Frame>> + Send;
    /// BeginPreview.
    fn begin_preview(
        &self,
        peer: Peer,
        id: WallpaperId,
    ) -> impl Future<Output = Reply<PreviewId>> + Send;
    /// GetPreviewFrame.
    fn get_preview_frame(
        &self,
        peer: Peer,
        id: PreviewId,
        after_sequence: u64,
    ) -> impl Future<Output = Reply<Option<Frame>>> + Send;
    /// EndPreview.
    fn end_preview(&self, peer: Peer, id: PreviewId) -> impl Future<Output = Reply<()>> + Send;
    /// StartImport.
    fn start_import(
        &self,
        peer: Peer,
        req: StartImport,
    ) -> impl Future<Output = Reply<JobId>> + Send;
    /// GetImportJob.
    fn get_import_job(&self, peer: Peer, id: JobId) -> impl Future<Output = Reply<Job>> + Send;
    /// CancelImport.
    fn cancel_import(&self, peer: Peer, id: JobId) -> impl Future<Output = Reply<Job>> + Send;
    /// Apply.
    fn apply(&self, peer: Peer, req: Apply) -> impl Future<Output = Reply<Revision>> + Send;
    /// SetPlayback.
    fn set_playback(
        &self,
        peer: Peer,
        req: SetPlayback,
    ) -> impl Future<Output = Reply<Revision>> + Send;
    /// SetScaling.
    fn set_scaling(
        &self,
        peer: Peer,
        req: SetScaling,
    ) -> impl Future<Output = Reply<Revision>> + Send;
    /// ClearOverride.
    fn clear_override(
        &self,
        peer: Peer,
        req: ClearOverride,
    ) -> impl Future<Output = Reply<Revision>> + Send;
    /// RestoreNative.
    fn restore_native(
        &self,
        peer: Peer,
        req: RestoreNative,
    ) -> impl Future<Output = Reply<Revision>> + Send;
    /// Remove.
    fn remove(&self, peer: Peer, req: Remove) -> impl Future<Output = Reply<Revision>> + Send;
    /// RetryTarget.
    fn retry_target(&self, peer: Peer, target: Target) -> impl Future<Output = Reply<()>> + Send;
}

/// The interface object served at [`bus::OBJECT_PATH`].
pub struct Server<H> {
    handler: Arc<H>,
}

impl<H> Server<H> {
    /// Wraps a handler.
    pub fn new(handler: Arc<H>) -> Self {
        Self { handler }
    }
}

fn finish<D, W: zbus::Type>(
    handler: &impl Handler,
    validated: Result<D, ArgError>,
) -> Result<D, Envelope<W>> {
    validated
        .map_err(|arg| Envelope::failure(Error::invalid_argument(handler.new_reference(), arg)))
}

/// Converts a handler reply to the wire and checks it with the client-side rules. A value that
/// still breaks the contract is replaced by `Unavailable`, so the service never sends a
/// response that its clients would reject as a contract violation.
fn respond<H: Handler, T, W: zbus::Type>(
    handler: &H,
    method: &'static str,
    reply: Reply<T>,
    to_wire: impl FnOnce(T) -> W,
    check: impl FnOnce(&W) -> Result<(), ArgError>,
) -> Result<Envelope<W>, TransportError> {
    let rejected = |arg: ArgError| {
        let reference = handler.new_reference();
        handler.response_rejected(method, &arg, &reference);
        Envelope::failure(Error::new(ErrorCode::Unavailable, reference))
    };
    match reply? {
        Ok(value) => {
            let wire = to_wire(value);
            Ok(match check(&wire) {
                Ok(()) => Envelope::success(wire),
                Err(arg) => rejected(arg),
            })
        }
        Err(error) => {
            let wire = ErrorWire::from(error);
            Ok(match Error::try_from(wire.clone()) {
                Ok(_) => Envelope {
                    ok: Vec::new(),
                    err: vec![wire],
                },
                Err(arg) => rejected(arg.within("err")),
            })
        }
    }
}

#[allow(clippy::unnecessary_wraps)]
fn no_check<W>(_: &W) -> Result<(), ArgError> {
    Ok(())
}

fn job_check(w: &JobWire) -> Result<(), ArgError> {
    Job::try_from(w.clone()).map(|_| ())
}

macro_rules! validate {
    ($handler:expr, $expr:expr) => {
        match finish($handler, $expr) {
            Ok(v) => v,
            Err(envelope) => return Ok(envelope),
        }
    };
}

#[zbus::interface(name = "io.github.blackfyre.PaletteWallpapers1")]
impl<H: Handler> Server<H> {
    async fn get_status(
        &self,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Envelope<StatusWire>, TransportError> {
        let h = &*self.handler;
        let reply = h.get_status(Peer::from_header(&header)).await.map(|r| {
            r.map(|mut status| {
                status.outputs.iter_mut().for_each(Output::normalise);
                status
            })
        });
        respond(h, "GetStatus", reply, StatusWire::from, |w| {
            Status::try_from(w.clone()).map(|_| ())
        })
    }

    async fn list_wallpapers(
        &self,
        #[zbus(header)] header: Header<'_>,
        revision: RevisionWire,
        sort: String,
        offset: u32,
        limit: u32,
    ) -> Result<Envelope<WallpaperPageWire>, TransportError> {
        let h = &*self.handler;
        let req = validate!(h, ListWallpapers::from_wire(revision, &sort, offset, limit));
        let (offset, limit, revision) = (req.offset, req.limit, req.revision.clone());
        let reply = h
            .list_wallpapers(Peer::from_header(&header), req)
            .await
            .map(|r| {
                r.map(|mut page| {
                    page.entries.iter_mut().for_each(Wallpaper::normalise);
                    page
                })
            });
        respond(h, "ListWallpapers", reply, WallpaperPageWire::from, |w| {
            WallpaperPage::try_from(w.clone())?.check_against(offset, limit, &revision)
        })
    }

    async fn get_poster(
        &self,
        #[zbus(header)] header: Header<'_>,
        id: String,
        box_width: u32,
        box_height: u32,
    ) -> Result<Envelope<Frame>, TransportError> {
        let h = &*self.handler;
        let req = validate!(h, GetPoster::from_wire(&id, box_width, box_height));
        let reply = h.get_poster(Peer::from_header(&header), req).await;
        respond(
            h,
            "GetPoster",
            reply,
            |f| f,
            |f: &Frame| f.check_poster(box_width, box_height),
        )
    }

    async fn begin_preview(
        &self,
        #[zbus(header)] header: Header<'_>,
        id: String,
    ) -> Result<Envelope<String>, TransportError> {
        let h = &*self.handler;
        let id = validate!(h, requests::wallpaper_id(&id, "id"));
        let reply = h.begin_preview(Peer::from_header(&header), id).await;
        respond(h, "BeginPreview", reply, PreviewId::into_string, no_check)
    }

    async fn get_preview_frame(
        &self,
        #[zbus(header)] header: Header<'_>,
        preview_id: String,
        after_sequence: u64,
    ) -> Result<Envelope<Opt<Frame>>, TransportError> {
        let h = &*self.handler;
        let id = validate!(h, requests::preview_id(&preview_id));
        let reply = h
            .get_preview_frame(Peer::from_header(&header), id, after_sequence)
            .await;
        respond(h, "GetPreviewFrame", reply, opt, |o: &Opt<Frame>| {
            match o.as_slice() {
                [] => Ok(()),
                [f] => f.check_preview(after_sequence),
                _ => Err(ArgError::at("ok")),
            }
        })
    }

    async fn end_preview(
        &self,
        #[zbus(header)] header: Header<'_>,
        preview_id: String,
    ) -> Result<Envelope<Unit>, TransportError> {
        let h = &*self.handler;
        let id = validate!(h, requests::preview_id(&preview_id));
        let reply = h.end_preview(Peer::from_header(&header), id).await;
        respond(h, "EndPreview", reply, |()| true, no_check)
    }

    async fn start_import(
        &self,
        #[zbus(header)] header: Header<'_>,
        request_id: String,
        kind: String,
        local_path: String,
    ) -> Result<Envelope<String>, TransportError> {
        let h = &*self.handler;
        let req = validate!(h, StartImport::from_wire(&request_id, &kind, &local_path));
        let reply = h.start_import(Peer::from_header(&header), req).await;
        respond(h, "StartImport", reply, JobId::into_string, no_check)
    }

    async fn get_import_job(
        &self,
        #[zbus(header)] header: Header<'_>,
        job_id: String,
    ) -> Result<Envelope<JobWire>, TransportError> {
        let h = &*self.handler;
        let id = validate!(h, requests::job_id(&job_id));
        let reply = h.get_import_job(Peer::from_header(&header), id).await;
        respond(h, "GetImportJob", reply, JobWire::from, job_check)
    }

    async fn cancel_import(
        &self,
        #[zbus(header)] header: Header<'_>,
        job_id: String,
    ) -> Result<Envelope<JobWire>, TransportError> {
        let h = &*self.handler;
        let id = validate!(h, requests::job_id(&job_id));
        let reply = h.cancel_import(Peer::from_header(&header), id).await;
        respond(h, "CancelImport", reply, JobWire::from, job_check)
    }

    async fn apply(
        &self,
        #[zbus(header)] header: Header<'_>,
        expected_revision: RevisionWire,
        target: TargetWire,
        wallpaper_id: String,
        patch: Opt<ProfilePatchWire>,
    ) -> Result<Envelope<RevisionWire>, TransportError> {
        let h = &*self.handler;
        let req = validate!(
            h,
            Apply::from_wire(expected_revision, target, &wallpaper_id, patch)
        );
        let reply = h.apply(Peer::from_header(&header), req).await;
        respond(h, "Apply", reply, RevisionWire::from, no_check)
    }

    async fn set_playback(
        &self,
        #[zbus(header)] header: Header<'_>,
        expected_revision: RevisionWire,
        target: TargetWire,
        mode: Opt<String>,
        speed_milli: Opt<u32>,
        fps: Opt<u32>,
    ) -> Result<Envelope<RevisionWire>, TransportError> {
        let h = &*self.handler;
        let req = validate!(
            h,
            SetPlayback::from_wire(expected_revision, target, mode, speed_milli, fps)
        );
        let reply = h.set_playback(Peer::from_header(&header), req).await;
        respond(h, "SetPlayback", reply, RevisionWire::from, no_check)
    }

    async fn set_scaling(
        &self,
        #[zbus(header)] header: Header<'_>,
        expected_revision: RevisionWire,
        target: TargetWire,
        scaling: String,
    ) -> Result<Envelope<RevisionWire>, TransportError> {
        let h = &*self.handler;
        let req = validate!(
            h,
            SetScaling::from_wire(expected_revision, target, &scaling)
        );
        let reply = h.set_scaling(Peer::from_header(&header), req).await;
        respond(h, "SetScaling", reply, RevisionWire::from, no_check)
    }

    async fn clear_override(
        &self,
        #[zbus(header)] header: Header<'_>,
        expected_revision: RevisionWire,
        display_id: String,
        fields: Vec<String>,
    ) -> Result<Envelope<RevisionWire>, TransportError> {
        let h = &*self.handler;
        let req = validate!(
            h,
            ClearOverride::from_wire(expected_revision, &display_id, &fields)
        );
        let reply = h.clear_override(Peer::from_header(&header), req).await;
        respond(h, "ClearOverride", reply, RevisionWire::from, no_check)
    }

    async fn restore_native(
        &self,
        #[zbus(header)] header: Header<'_>,
        expected_revision: RevisionWire,
        target: TargetWire,
    ) -> Result<Envelope<RevisionWire>, TransportError> {
        let h = &*self.handler;
        let req = validate!(h, RestoreNative::from_wire(expected_revision, target));
        let reply = h.restore_native(Peer::from_header(&header), req).await;
        respond(h, "RestoreNative", reply, RevisionWire::from, no_check)
    }

    async fn remove(
        &self,
        #[zbus(header)] header: Header<'_>,
        expected_revision: RevisionWire,
        wallpaper_id: String,
    ) -> Result<Envelope<RevisionWire>, TransportError> {
        let h = &*self.handler;
        let req = validate!(h, Remove::from_wire(expected_revision, &wallpaper_id));
        let reply = h.remove(Peer::from_header(&header), req).await;
        respond(h, "Remove", reply, RevisionWire::from, no_check)
    }

    async fn retry_target(
        &self,
        #[zbus(header)] header: Header<'_>,
        target: TargetWire,
    ) -> Result<Envelope<Unit>, TransportError> {
        let h = &*self.handler;
        let target = validate!(h, requests::target_arg(target));
        let reply = h.retry_target(Peer::from_header(&header), target).await;
        respond(h, "RetryTarget", reply, |()| true, no_check)
    }

    /// StateChanged(revision): a meaningful snapshot change. A hint; not exactly-once.
    #[zbus(signal)]
    async fn state_changed(emitter: &SignalEmitter<'_>, revision: RevisionWire)
    -> zbus::Result<()>;

    /// ImportJobChanged(job_id): fetch the job state. A hint; not exactly-once.
    #[zbus(signal)]
    async fn import_job_changed(emitter: &SignalEmitter<'_>, job_id: String) -> zbus::Result<()>;
}

/// Emits StateChanged from [`bus::OBJECT_PATH`] on `connection`.
///
/// # Errors
/// A zbus error when the signal cannot be sent.
pub async fn emit_state_changed(
    connection: &zbus::Connection,
    revision: Revision,
) -> zbus::Result<()> {
    connection
        .emit_signal(
            None::<&str>,
            bus::OBJECT_PATH,
            bus::INTERFACE,
            "StateChanged",
            &(RevisionWire::from(revision),),
        )
        .await
}

/// Emits ImportJobChanged from [`bus::OBJECT_PATH`] on `connection`.
///
/// # Errors
/// A zbus error when the signal cannot be sent.
pub async fn emit_import_job_changed(
    connection: &zbus::Connection,
    job_id: JobId,
) -> zbus::Result<()> {
    connection
        .emit_signal(
            None::<&str>,
            bus::OBJECT_PATH,
            bus::INTERFACE,
            "ImportJobChanged",
            &(job_id.into_string(),),
        )
        .await
}

/// Generated client proxy. Prefer [`Client`], which validates responses.
#[zbus::proxy(
    interface = "io.github.blackfyre.PaletteWallpapers1",
    default_service = "io.github.blackfyre.PaletteWallpapers1",
    default_path = "/io/github/blackfyre/PaletteWallpapers1"
)]
pub trait Wallpapers1 {
    fn get_status(&self) -> zbus::Result<Envelope<StatusWire>>;
    fn list_wallpapers(
        &self,
        revision: RevisionWire,
        sort: &str,
        offset: u32,
        limit: u32,
    ) -> zbus::Result<Envelope<WallpaperPageWire>>;
    fn get_poster(
        &self,
        id: &str,
        box_width: u32,
        box_height: u32,
    ) -> zbus::Result<Envelope<Frame>>;
    fn begin_preview(&self, id: &str) -> zbus::Result<Envelope<String>>;
    fn get_preview_frame(
        &self,
        preview_id: &str,
        after_sequence: u64,
    ) -> zbus::Result<Envelope<Opt<Frame>>>;
    fn end_preview(&self, preview_id: &str) -> zbus::Result<Envelope<Unit>>;
    fn start_import(
        &self,
        request_id: &str,
        kind: &str,
        local_path: &str,
    ) -> zbus::Result<Envelope<String>>;
    fn get_import_job(&self, job_id: &str) -> zbus::Result<Envelope<JobWire>>;
    fn cancel_import(&self, job_id: &str) -> zbus::Result<Envelope<JobWire>>;
    fn apply(
        &self,
        expected_revision: RevisionWire,
        target: TargetWire,
        wallpaper_id: &str,
        patch: Opt<ProfilePatchWire>,
    ) -> zbus::Result<Envelope<RevisionWire>>;
    fn set_playback(
        &self,
        expected_revision: RevisionWire,
        target: TargetWire,
        mode: Opt<String>,
        speed_milli: Opt<u32>,
        fps: Opt<u32>,
    ) -> zbus::Result<Envelope<RevisionWire>>;
    fn set_scaling(
        &self,
        expected_revision: RevisionWire,
        target: TargetWire,
        scaling: &str,
    ) -> zbus::Result<Envelope<RevisionWire>>;
    fn clear_override(
        &self,
        expected_revision: RevisionWire,
        display_id: &str,
        fields: Vec<String>,
    ) -> zbus::Result<Envelope<RevisionWire>>;
    fn restore_native(
        &self,
        expected_revision: RevisionWire,
        target: TargetWire,
    ) -> zbus::Result<Envelope<RevisionWire>>;
    fn remove(
        &self,
        expected_revision: RevisionWire,
        wallpaper_id: &str,
    ) -> zbus::Result<Envelope<RevisionWire>>;
    fn retry_target(&self, target: TargetWire) -> zbus::Result<Envelope<Unit>>;

    #[zbus(signal)]
    fn state_changed(&self, revision: RevisionWire) -> zbus::Result<()>;
    #[zbus(signal)]
    fn import_job_changed(&self, job_id: String) -> zbus::Result<()>;
}

/// A failed client call.
#[derive(Debug)]
pub enum CallError {
    /// Connection or D-Bus failure, including the namespaced transport errors. Show the
    /// service as unavailable.
    Transport(zbus::Error),
    /// The service reported a domain error.
    Service(Error),
    /// The response broke the contract (both or neither envelope parts, or an invariant).
    ContractViolation(ArgError),
    /// The service reports another API major; no mutation was invoked.
    IncompatibleVersion {
        /// Major version reported by the service.
        service_major: u32,
    },
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(e) => write!(f, "service unavailable: {e}"),
            Self::Service(e) => write!(f, "service error: {e}"),
            Self::ContractViolation(e) => write!(f, "contract violation: {e}"),
            Self::IncompatibleVersion { service_major } => {
                write!(f, "service API major {service_major} is not {API_MAJOR}")
            }
        }
    }
}

impl std::error::Error for CallError {}

impl From<zbus::Error> for CallError {
    fn from(e: zbus::Error) -> Self {
        Self::Transport(e)
    }
}

fn decode<W: zbus::Type, T>(
    envelope: Envelope<W>,
    convert: impl FnOnce(W) -> Result<T, ArgError>,
) -> Result<T, CallError> {
    match envelope
        .into_result()
        .map_err(CallError::ContractViolation)?
    {
        Ok(w) => convert(w).map_err(CallError::ContractViolation),
        Err(e) => Err(error_from_wire(e)),
    }
}

fn error_from_wire(e: ErrorWire) -> CallError {
    match Error::try_from(e) {
        Ok(e) => CallError::Service(e),
        Err(arg) => CallError::ContractViolation(arg.within("err")),
    }
}

/// Who answered the last version check: the unique name owning the service name, no owner
/// (the next call activates a new instance), or no bus (a peer-to-peer connection, whose peer
/// cannot change).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Owner {
    Unique(String),
    Unowned,
    NoBus,
}

/// Typed, validating client.
///
/// The version gate: the client invokes no mutation until `GetStatus` has reported a
/// compatible API major **from the current owner of the service name**. Before each mutation
/// it asks the bus for the name owner; when the owner differs from the one that was checked
/// (the service restarted or was replaced), it calls `GetStatus` again first. On a
/// peer-to-peer connection there is no bus and the peer cannot change. A small window remains
/// between the owner check and the mutation call; the interface suffix rule (a new major uses
/// a new interface name) covers it. Call [`Client::reset`] after reconnecting.
pub struct Client {
    proxy: Wallpapers1Proxy<'static>,
    verified: Mutex<Option<Owner>>,
}

impl Client {
    /// Builds a client on `connection` with the default bus identity.
    ///
    /// # Errors
    /// A zbus error when the proxy cannot be built.
    pub async fn new(connection: &zbus::Connection) -> zbus::Result<Self> {
        Ok(Self::from_proxy(Wallpapers1Proxy::new(connection).await?))
    }

    /// Wraps an existing proxy (for example one built for a peer-to-peer connection).
    #[must_use]
    pub fn from_proxy(proxy: Wallpapers1Proxy<'static>) -> Self {
        Self {
            proxy,
            verified: Mutex::new(None),
        }
    }

    /// The underlying proxy, for signal streams. Validate signal arguments with
    /// [`state_changed_revision`] and [`import_job_changed_id`].
    #[must_use]
    pub fn proxy(&self) -> &Wallpapers1Proxy<'static> {
        &self.proxy
    }

    /// Forgets the version check. Required after reconnecting to the bus.
    pub fn reset(&self) {
        *self
            .verified
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    fn set_verified(&self, owner: Option<Owner>) {
        *self
            .verified
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = owner;
    }

    fn verified(&self) -> Option<Owner> {
        self.verified
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    async fn owner(&self) -> Owner {
        let inner = self.proxy.inner();
        let Ok(dbus) = zbus::fdo::DBusProxy::new(inner.connection()).await else {
            return Owner::NoBus;
        };
        match dbus.get_name_owner(inner.destination().clone()).await {
            Ok(name) => Owner::Unique(name.to_string()),
            Err(zbus::fdo::Error::NameHasNoOwner(_)) => Owner::Unowned,
            Err(_) => Owner::NoBus,
        }
    }

    /// GetStatus. Records the version check for the current name owner; a major mismatch
    /// returns [`CallError::IncompatibleVersion`] and blocks later mutations.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn get_status(&self) -> Result<Status, CallError> {
        let owner = self.owner().await;
        let status = decode(self.proxy.get_status().await?, Status::try_from)?;
        if !crate::is_compatible_major(status.api_major) {
            self.set_verified(None);
            return Err(CallError::IncompatibleVersion {
                service_major: status.api_major,
            });
        }
        self.set_verified(Some(owner));
        Ok(status)
    }

    async fn ensure_compatible(&self) -> Result<(), CallError> {
        let owner = self.owner().await;
        if owner != Owner::Unowned && self.verified().as_ref() == Some(&owner) {
            return Ok(());
        }
        self.get_status().await.map(|_| ())
    }

    async fn mutation(
        &self,
        expected: &Revision,
        env: Envelope<RevisionWire>,
    ) -> Result<Revision, CallError> {
        let revision = decode(env, Revision::try_from)?;
        check_mutation_revision(expected, &revision).map_err(CallError::ContractViolation)?;
        Ok(revision)
    }

    /// ListWallpapers. Checks page invariants against the request.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn list_wallpapers(
        &self,
        revision: &Revision,
        sort: Sort,
        offset: u32,
        limit: u32,
    ) -> Result<WallpaperPage, CallError> {
        let env = self
            .proxy
            .list_wallpapers(revision.clone().into(), sort.as_str(), offset, limit)
            .await?;
        let page = decode(env, WallpaperPage::try_from)?;
        page.check_against(offset, limit, revision)
            .map_err(CallError::ContractViolation)?;
        Ok(page)
    }

    /// GetPoster. Checks frame invariants against the box.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn get_poster(
        &self,
        id: &WallpaperId,
        box_width: u32,
        box_height: u32,
    ) -> Result<Frame, CallError> {
        let env = self
            .proxy
            .get_poster(id.as_str(), box_width, box_height)
            .await?;
        decode(env, |f: Frame| {
            f.check_poster(box_width, box_height).map(|()| f)
        })
    }

    /// BeginPreview.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn begin_preview(&self, id: &WallpaperId) -> Result<PreviewId, CallError> {
        decode(self.proxy.begin_preview(id.as_str()).await?, |s: String| {
            requests::preview_id(&s)
        })
    }

    /// GetPreviewFrame. `None` when unchanged or not ready.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn get_preview_frame(
        &self,
        id: &PreviewId,
        after_sequence: u64,
    ) -> Result<Option<Frame>, CallError> {
        let env = self
            .proxy
            .get_preview_frame(id.as_str(), after_sequence)
            .await?;
        decode(env, |o: Opt<Frame>| {
            let frame = crate::values::optional(o, "ok")?;
            if let Some(f) = &frame {
                f.check_preview(after_sequence)?;
            }
            Ok(frame)
        })
    }

    /// EndPreview.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn end_preview(&self, id: &PreviewId) -> Result<(), CallError> {
        decode(self.proxy.end_preview(id.as_str()).await?, unit)
    }

    /// StartImport. `local_path` must be absolute UTF-8 from the native picker.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn start_import(
        &self,
        request_id: &RequestId,
        kind: ImportKind,
        local_path: &str,
    ) -> Result<JobId, CallError> {
        self.ensure_compatible().await?;
        let env = self
            .proxy
            .start_import(request_id.as_str(), kind.as_str(), local_path)
            .await?;
        decode(env, |s: String| requests::job_id(&s))
    }

    /// GetImportJob.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn get_import_job(&self, id: &JobId) -> Result<Job, CallError> {
        decode(self.proxy.get_import_job(id.as_str()).await?, Job::try_from)
    }

    /// CancelImport.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn cancel_import(&self, id: &JobId) -> Result<Job, CallError> {
        self.ensure_compatible().await?;
        decode(self.proxy.cancel_import(id.as_str()).await?, Job::try_from)
    }

    /// Apply.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn apply(
        &self,
        expected: &Revision,
        target: Target,
        wallpaper_id: &WallpaperId,
        patch: Option<ProfilePatch>,
    ) -> Result<Revision, CallError> {
        self.ensure_compatible().await?;
        let env = self
            .proxy
            .apply(
                expected.clone().into(),
                target.into(),
                wallpaper_id.as_str(),
                opt(patch.map(Into::into)),
            )
            .await?;
        self.mutation(expected, env).await
    }

    /// SetPlayback. At least one field must be `Some`.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn set_playback(
        &self,
        expected: &Revision,
        target: Target,
        mode: Option<PlaybackMode>,
        speed_milli: Option<SpeedMilli>,
        fps: Option<Fps>,
    ) -> Result<Revision, CallError> {
        self.ensure_compatible().await?;
        let env = self
            .proxy
            .set_playback(
                expected.clone().into(),
                target.into(),
                opt(mode.map(|m| m.as_str().to_owned())),
                opt(speed_milli.map(SpeedMilli::get)),
                opt(fps.map(Fps::get)),
            )
            .await?;
        self.mutation(expected, env).await
    }

    /// SetScaling.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn set_scaling(
        &self,
        expected: &Revision,
        target: Target,
        scaling: Scaling,
    ) -> Result<Revision, CallError> {
        self.ensure_compatible().await?;
        let env = self
            .proxy
            .set_scaling(expected.clone().into(), target.into(), scaling.as_str())
            .await?;
        self.mutation(expected, env).await
    }

    /// ClearOverride.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn clear_override(
        &self,
        expected: &Revision,
        display_id: &crate::OutputId,
        fields: &[Field],
    ) -> Result<Revision, CallError> {
        self.ensure_compatible().await?;
        let fields = fields.iter().map(|f| f.as_str().to_owned()).collect();
        let env = self
            .proxy
            .clear_override(expected.clone().into(), display_id.as_str(), fields)
            .await?;
        self.mutation(expected, env).await
    }

    /// RestoreNative.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn restore_native(
        &self,
        expected: &Revision,
        target: Target,
    ) -> Result<Revision, CallError> {
        self.ensure_compatible().await?;
        let env = self
            .proxy
            .restore_native(expected.clone().into(), target.into())
            .await?;
        self.mutation(expected, env).await
    }

    /// Remove.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn remove(
        &self,
        expected: &Revision,
        wallpaper_id: &WallpaperId,
    ) -> Result<Revision, CallError> {
        self.ensure_compatible().await?;
        let env = self
            .proxy
            .remove(expected.clone().into(), wallpaper_id.as_str())
            .await?;
        self.mutation(expected, env).await
    }

    /// RetryTarget.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn retry_target(&self, target: Target) -> Result<(), CallError> {
        self.ensure_compatible().await?;
        decode(self.proxy.retry_target(target.into()).await?, unit)
    }
}

/// A mutation result keeps the expected epoch and never goes backwards (a no-change Apply
/// returns the expected revision itself).
///
/// # Errors
/// [`ArgError`] at `revision`.
pub fn check_mutation_revision(expected: &Revision, returned: &Revision) -> Result<(), ArgError> {
    if returned.epoch != expected.epoch || returned.number < expected.number {
        return Err(ArgError::at("revision"));
    }
    Ok(())
}

/// Validates a StateChanged signal.
///
/// # Errors
/// [`ArgError`] when the signal body is malformed or the revision is invalid.
pub fn state_changed_revision(signal: &StateChanged) -> Result<Revision, ArgError> {
    let args = signal.args().map_err(|_| ArgError::at("revision"))?;
    Revision::try_from(args.revision().clone()).map_err(|e| e.within("revision"))
}

/// Validates an ImportJobChanged signal.
///
/// # Errors
/// [`ArgError`] when the signal body is malformed or the job ID is invalid.
pub fn import_job_changed_id(signal: &ImportJobChanged) -> Result<JobId, ArgError> {
    let args = signal.args().map_err(|_| ArgError::at("job_id"))?;
    requests::job_id(args.job_id())
}

fn unit(value: Unit) -> Result<(), ArgError> {
    if value {
        Ok(())
    } else {
        Err(ArgError::at("ok"))
    }
}
