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
fn writer_lock(path: &Path) -> std::io::Result<Option<OwnedFd>> {
    use rustix::fs::{FlockOperation, Mode, OFlags, flock, open};
    let fd = open(
        path,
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
    let _lock = writer_lock(&paths.lock_file)
        .map_err(|_| "lock")?
        .ok_or("busy")?;
    // Only the snapshot file is read: a corrupt or newer state cannot block the restore.
    let file = native::SnapshotFile::new(&paths.snapshot_file);
    let mut keys = file.load().map_err(|_| "snapshot")?;
    let result = native::restore_all(&native::CosmicBg::user(), &mut keys);
    // Restored keys leave the record even when a later one fails.
    file.save(&keys).map_err(|_| "snapshot")?;
    result.map_err(|_| "native")
}

async fn run() -> Result<(), &'static str> {
    let paths = paths::Paths::from_env(|k| std::env::var_os(k)).map_err(|_| "paths")?;
    paths.create_all().map_err(|_| "directories")?;
    let lock = writer_lock(&paths.lock_file).map_err(|_| "lock")?;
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
    let events = core.lock().await.take_events();
    service::emit(&conn_cell, events).await;

    let dbus = zbus::fdo::DBusProxy::new(&conn).await.map_err(|_| "bus")?;
    let mut owners = dbus.receive_name_owner_changed().await.map_err(|_| "bus")?;
    let mut tick = tokio::time::interval(TICK);
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|_| "signal")?;
    // Logged once every subscription exists, so the line also means "ready".
    diag::log(
        "start",
        &[("writer", if lock.is_some() { "yes" } else { "no" })],
    );
    let reason = loop {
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
            change = owners.next() => match change {
                Some(change) => {
                    if let Ok(args) = change.args()
                        && args.new_owner().is_none()
                        && args.name().starts_with(':')
                    {
                        core.lock().await.peer_gone(args.name());
                    }
                }
                // The signal stream ends when the bus connection closes. The service is
                // session-scoped, so it stops and releases the writer lock (issue #42).
                None => break "bus",
            },
            _ = term.recv() => break "signal",
            _ = tokio::signal::ctrl_c() => break "signal",
        }
    };
    drop(lock);
    diag::log("stop", &[("reason", reason)]);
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
        let lock = dir.join("writer.lock");
        let first = writer_lock(&lock).unwrap();
        assert!(first.is_some());
        assert!(
            writer_lock(&lock).unwrap().is_none(),
            "second holder is refused"
        );
        drop(first);
        assert!(writer_lock(&lock).unwrap().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
