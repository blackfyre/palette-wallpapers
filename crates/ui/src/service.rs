//! Session-bus connection, signal stream and call helpers shared by the applet and the library.
//!
//! One subscription connects to the user session bus, builds the validating contract client
//! and forwards the service's hints: owner changes of the bus name, `StateChanged` and
//! `ImportJobChanged`. Signals are hints only (handover §4.4): every one leads to a fresh
//! GetStatus or GetImportJob, never to a state change by itself.

use std::sync::Arc;

use cosmic::iced::Subscription;
use cosmic::iced::futures::{SinkExt, StreamExt, stream};
use ipc_contract::bus::BUS_NAME;
use ipc_contract::dbus::{self, CallError, Client};
use ipc_contract::error::{Error, ErrorCode};
use ipc_contract::ids::JobId;
use ui_state::snapshot::Unavailable;

/// A hint from the bus.
#[derive(Clone, Debug)]
pub enum Event {
    /// The client is ready; fetch the status.
    Ready(Handle),
    /// The session bus itself is unreachable; the service cannot be used.
    BusUnavailable,
    /// The service's bus name gained an owner (started or restarted).
    ServiceAppeared,
    /// The service's bus name lost its owner.
    ServiceVanished,
    /// The snapshot changed; fetch the status.
    StateChanged,
    /// An import job changed; fetch it.
    ImportJobChanged(JobId),
}

/// Shared client handle. Cloning shares the connection.
#[derive(Clone)]
pub struct Handle(pub Arc<Client>);

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Handle")
    }
}

/// A failed call, reduced to what the UI acts on. Cloneable for messages.
#[derive(Clone, Debug)]
pub enum Failure {
    /// The service is unusable for the given reason.
    Unavailable(Unavailable),
    /// The service reported a domain error.
    Service(Error),
}

impl Failure {
    /// The domain error code, if any.
    #[must_use]
    pub fn code(&self) -> Option<ErrorCode> {
        match self {
            Self::Service(e) => Some(e.code),
            Self::Unavailable(_) => None,
        }
    }
}

impl From<CallError> for Failure {
    fn from(e: CallError) -> Self {
        match e {
            CallError::Transport(_) => Self::Unavailable(Unavailable::NotReachable),
            CallError::Service(e) => Self::Service(e),
            CallError::ContractViolation(_) => Self::Unavailable(Unavailable::ContractViolation),
            CallError::IncompatibleVersion { service_major } => {
                Self::Unavailable(Unavailable::IncompatibleVersion { service_major })
            }
        }
    }
}

/// Result type of every call message.
pub type CallResult<T> = Result<T, Failure>;

/// Runs one contract call as a task and maps the result into a message.
pub fn call<T, M, F>(
    handle: &Handle,
    run: impl FnOnce(Arc<Client>) -> F + Send + 'static,
    to_message: impl FnOnce(CallResult<T>) -> M + Send + 'static,
) -> cosmic::app::Task<M>
where
    F: Future<Output = Result<T, CallError>> + Send + 'static,
    T: Send + 'static,
    M: Send + 'static,
{
    let client = handle.0.clone();
    cosmic::task::future(async move { to_message(run(client).await.map_err(Failure::from)) })
}

/// The bus subscription. It lives as long as the application.
pub fn subscription() -> Subscription<Event> {
    Subscription::run(events)
}

fn events() -> impl cosmic::iced::futures::Stream<Item = Event> {
    cosmic::iced::stream::channel(16, async |mut out| {
        let Ok(connection) = zbus::Connection::session().await else {
            let _ = out.send(Event::BusUnavailable).await;
            return;
        };
        let Ok(client) = Client::new(&connection).await else {
            let _ = out.send(Event::BusUnavailable).await;
            return;
        };
        let client = Arc::new(client);
        let owner = match zbus::fdo::DBusProxy::new(&connection).await {
            Ok(dbus) => dbus
                .receive_name_owner_changed_with_args(&[(0, BUS_NAME)])
                .await
                .ok(),
            Err(_) => None,
        };
        let state = client.proxy().receive_state_changed().await.ok();
        let jobs = client.proxy().receive_import_job_changed().await.ok();
        if out.send(Event::Ready(Handle(client))).await.is_err() {
            return;
        }

        let owner = owner.map(|s| {
            s.map(|signal| match signal.args() {
                Ok(args) if args.new_owner().is_some() => Event::ServiceAppeared,
                Ok(_) => Event::ServiceVanished,
                Err(_) => Event::StateChanged,
            })
            .boxed()
        });
        // Malformed signals are dropped; the next valid one, or the next poll, catches up.
        let state = state.map(|s| {
            s.filter_map(|signal| async move {
                dbus::state_changed_revision(&signal)
                    .ok()
                    .map(|_| Event::StateChanged)
            })
            .boxed()
        });
        let jobs = jobs.map(|s| {
            s.filter_map(|signal| async move {
                dbus::import_job_changed_id(&signal)
                    .ok()
                    .map(Event::ImportJobChanged)
            })
            .boxed()
        });
        let mut merged = stream::select_all([owner, state, jobs].into_iter().flatten());
        while let Some(event) = merged.next().await {
            if out.send(event).await.is_err() {
                return;
            }
        }
    })
}

/// Fresh random request ID for StartImport (handover §4.4 idempotency key).
///
/// # Errors
/// When the operating system's random source fails.
pub fn new_request_id() -> Result<ipc_contract::ids::RequestId, getrandom::Error> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(ipc_contract::ids::RequestId::from_random_bytes(bytes))
}
