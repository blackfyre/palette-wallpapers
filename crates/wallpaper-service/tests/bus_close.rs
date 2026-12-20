//! Issue #42: the service stops and releases the writer lock when its session bus closes.
//!
//! Runs the real binary on a private `dbus-daemon` with temporary XDG directories, closes the
//! bus under it, and checks that it exits with a stop event and that the next instance on a
//! new bus is the writer again.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const SERVICE: &str = env!("CARGO_BIN_EXE_palette-wallpapers-service");
const DEADLINE: Duration = Duration::from_secs(20);

/// A temporary directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pw-bus-close-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A child process killed on drop, so a failing assertion leaves nothing running.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts a private session bus and returns it with its address.
fn bus(dir: &Path) -> (Guard, String) {
    let socket_dir = dir.join("bus");
    std::fs::create_dir_all(&socket_dir).unwrap();
    let mut child = Command::new("dbus-daemon")
        // The distribution's session configuration, listening on a private socket.
        .arg("--session")
        .arg(format!("--address=unix:dir={}", socket_dir.display()))
        .args(["--nofork", "--print-address"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("dbus-daemon is required for this test");
    let mut address = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    (Guard(child), address.trim().to_owned())
}

/// Starts the service on `address` with XDG directories under `dir`, and returns it once it
/// has logged its start line.
fn service(dir: &Path, address: &str) -> (Guard, String, mpsc::Receiver<String>) {
    let runtime = dir.join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();
    std::fs::set_permissions(
        &runtime,
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .unwrap();
    let mut child = Command::new(SERVICE)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("DBUS_SESSION_BUS_ADDRESS", address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = lines(child.stderr.take().unwrap());
    let start = lines
        .recv_timeout(DEADLINE)
        .expect("the service logs a start line");
    (Guard(child), start, lines)
}

fn lines(stderr: ChildStderr) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let mut reader = BufReader::new(stderr);
        loop {
            text.clear();
            match reader.read_line(&mut text) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(text.trim_end().to_owned()).is_err() {
                        break;
                    }
                }
            }
        }
        // Drain anything left so the child never blocks on a full pipe.
        let _ = reader.read_to_end(&mut Vec::new());
    });
    rx
}

#[test]
fn service_stops_and_releases_the_lock_when_its_bus_closes() {
    let dir = TempDir::new();

    let (bus_a, address_a) = bus(&dir.0);
    let (mut svc, start, lines) = service(&dir.0, &address_a);
    assert_eq!(start, "palette-wallpapers event=start writer=yes");

    // Close the bus under the service.
    drop(bus_a);

    let begun = Instant::now();
    let status = loop {
        if let Some(status) = svc.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            begun.elapsed() < DEADLINE,
            "the service is still running after its bus closed"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "exit status {status}");
    let rest: Vec<String> = lines.try_iter().collect();
    assert!(
        rest.iter()
            .any(|l| l == "palette-wallpapers event=stop reason=bus"),
        "no stop event in {rest:?}"
    );

    // The lock is free: a new instance on a new bus, same runtime directory, is the writer.
    let (_bus_b, address_b) = bus(&dir.0.join("b"));
    let (_svc_b, start_b, _) = service(&dir.0, &address_b);
    assert_eq!(start_b, "palette-wallpapers event=start writer=yes");
}
