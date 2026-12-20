//! Palette Wallpapers background service (OpenSpec change `add-background-service`).
//!
//! Session-scoped: one instance per session bus. It owns the library, imports, assignments and
//! persistence, and shows still wallpapers through the stock cosmic-bg configuration (issue
//! #34). Animated desktop playback is unavailable until G1 passes.

mod core;
mod diag;
mod library;
mod native;
mod outputs;
mod paths;
mod profiles;
mod service;
mod state;
mod util;

use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::StreamExt as _;
use ipc_contract::bus;
use tokio::sync::Mutex;

/// Output refresh and housekeeping period.
const TICK: Duration = Duration::from_secs(5);

/// Whether this session is COSMIC on Wayland, where cosmic-bg reads its configuration.
fn cosmic_session(get: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    let desktop = get("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let is_cosmic = desktop
        .to_string_lossy()
        .split(':')
        .any(|d| d.eq_ignore_ascii_case("COSMIC"));
    is_cosmic && get("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// The service never runs with effective UID 0 (spec `session-ownership`).
fn refuse(euid: rustix::process::Uid) -> bool {
    euid.is_root()
}

/// Takes the cooperative library writer lock (spec `session-ownership`). `None` when another
/// session holds it; this instance then runs read-only.
fn writer_lock(data: &Path) -> std::io::Result<Option<OwnedFd>> {
    use rustix::fs::{FlockOperation, Mode, OFlags, flock, open};
    let fd = open(
        data.join("writer.lock"),
        OFlags::CREATE | OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::from_raw_mode(0o600),
    )?;
    match flock(&fd, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(fd)),
        Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn main() -> std::process::ExitCode {
    if refuse(rustix::process::geteuid()) {
        diag::log("start.refused", &[("reason", "root")]);
        return std::process::ExitCode::from(2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--restore-native"] {
        return match restore_native() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(reason) => {
                diag::log("restore_native.failed", &[("reason", reason)]);
                std::process::ExitCode::FAILURE
            }
        };
    }
    if !args.is_empty() {
        eprintln!("usage: palette-wallpapers-service [--restore-native]");
        return std::process::ExitCode::from(2);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(_) => return std::process::ExitCode::FAILURE,
    };
    match runtime.block_on(run()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(code) => {
            diag::log("stop", &[("reason", code)]);
            std::process::ExitCode::FAILURE
        }
    }
}

/// Puts back every cosmic-bg key the service wrote (used by the uninstall script after the
/// service has stopped). Native edits made since the service's last write are kept.
fn restore_native() -> Result<(), &'static str> {
    let paths = paths::Paths::from_env(|k| std::env::var_os(k)).map_err(|_| "paths")?;
    paths.create_all().map_err(|_| "directories")?;
    let _lock = writer_lock(&paths.data)
        .map_err(|_| "lock")?
        .ok_or("busy")?;
    let store = state::Store::new(&paths.state_file, &paths.previous_file);
    let mut current = match store.load().map_err(|_| "state")? {
        state::Loaded::Valid(s) => *s,
        state::Loaded::Fresh => return Ok(()),
        state::Loaded::ReadOnly(_) => return Err("state"),
    };
    native::restore_all(&native::CosmicBg::user(), &mut current.native_snapshot)
        .map_err(|_| "native")?;
    store.commit(&current).map_err(|_| "commit")
}

async fn run() -> Result<(), &'static str> {
    let paths = paths::Paths::from_env(|k| std::env::var_os(k)).map_err(|_| "paths")?;
    paths.create_all().map_err(|_| "directories")?;
    let lock = writer_lock(&paths.data).map_err(|_| "lock")?;
    let native = cosmic_session(|k| std::env::var_os(k)).then(native::CosmicBg::user);
    let core = core::Core::open(
        paths,
        native,
        PathBuf::from("/sys/class/drm"),
        lock.is_some(),
    )
    .map_err(|_| "open")?;
    let core = Arc::new(Mutex::new(core));
    let conn_cell = Arc::new(OnceLock::new());
    let server = ipc_contract::dbus::Server::new(Arc::new(service::Service::new(
        core.clone(),
        conn_cell.clone(),
    )));
    let conn = zbus::connection::Builder::session()
        .serve_at(bus::OBJECT_PATH, server)
        .build()
        .await
        .map_err(|_| "bus")?;
    // Session-scoped identity: a second instance on the same bus exits cleanly.
    let flags = zbus::fdo::RequestNameFlags::DO_NOT_QUEUE;
    match conn.request_name_with_flags(bus::BUS_NAME, flags).await {
        Ok(
            zbus::fdo::RequestNameReply::PrimaryOwner | zbus::fdo::RequestNameReply::AlreadyOwner,
        ) => {}
        _ => {
            diag::log("start.duplicate", &[]);
            return Ok(());
        }
    }
    let _ = conn_cell.set(conn.clone());
    diag::log(
        "start",
        &[("writer", if lock.is_some() { "yes" } else { "no" })],
    );
    let events = core.lock().await.take_events();
    service::emit(&conn_cell, events).await;

    let dbus = zbus::fdo::DBusProxy::new(&conn).await.map_err(|_| "bus")?;
    let mut owners = dbus.receive_name_owner_changed().await.map_err(|_| "bus")?;
    let mut tick = tokio::time::interval(TICK);
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|_| "signal")?;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let events = {
                    let mut c = core.lock().await;
                    c.tick();
                    c.refresh_outputs();
                    c.take_events()
                };
                service::emit(&conn_cell, events).await;
            }
            Some(change) = owners.next() => {
                if let Ok(args) = change.args()
                    && args.new_owner().is_none()
                    && args.name().starts_with(':')
                {
                    core.lock().await.peer_gone(args.name());
                }
            }
            _ = term.recv() => break,
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    drop(lock);
    diag::log("stop", &[("reason", "signal")]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_detection() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).into())
            }
        };
        assert!(cosmic_session(env(&[
            ("XDG_CURRENT_DESKTOP", "COSMIC"),
            ("WAYLAND_DISPLAY", "wayland-1")
        ])));
        assert!(cosmic_session(env(&[
            ("XDG_CURRENT_DESKTOP", "pop:COSMIC"),
            ("WAYLAND_DISPLAY", "w")
        ])));
        assert!(!cosmic_session(env(&[
            ("XDG_CURRENT_DESKTOP", "GNOME"),
            ("WAYLAND_DISPLAY", "w")
        ])));
        assert!(!cosmic_session(env(&[("XDG_CURRENT_DESKTOP", "COSMIC")])));
    }

    #[test]
    fn root_is_refused() {
        assert!(refuse(rustix::process::Uid::ROOT));
        assert!(!refuse(rustix::process::Uid::from_raw(1000)));
    }

    #[test]
    fn writer_lock_is_exclusive() {
        let dir = std::env::temp_dir().join(format!("pw-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = writer_lock(&dir).unwrap();
        assert!(first.is_some());
        assert!(
            writer_lock(&dir).unwrap().is_none(),
            "second holder is refused"
        );
        drop(first);
        assert!(writer_lock(&dir).unwrap().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
