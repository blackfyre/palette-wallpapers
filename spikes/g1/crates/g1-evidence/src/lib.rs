//! Structured G1 evidence log.
//!
//! Every spike binary writes one JSON object per line to
//! `$XDG_STATE_HOME/palette-wallpapers-g1/<component>-<unix-ms>-<pid>.jsonl`
//! (default `~/.local/state/palette-wallpapers-g1/`). The directory lives outside
//! the session and the compositor, so the evidence survives logouts and
//! compositor restarts. Each line is also mirrored to stderr with the prefix
//! `G1 `, so it reaches the user journal when stderr is connected to it.
//!
//! The module also reads the two spike control files under
//! `$XDG_CONFIG_HOME/palette-wallpapers-g1/`: `managed` (which outputs a
//! candidate renders) and `inject` (a one-shot fault injection).

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub use serde_json::{Value, json};

/// Largest control file that is read. Control files are hostile input.
const CONTROL_FILE_LIMIT: u64 = 4096;

pub struct Evidence {
    component: String,
    file: Mutex<Option<File>>,
    path: Option<PathBuf>,
    start: Instant,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn xdg_dir(var: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home().map(|h| h.join(fallback)))
}

/// `$XDG_STATE_HOME/palette-wallpapers-g1`, default `~/.local/state/palette-wallpapers-g1`.
pub fn state_dir() -> Option<PathBuf> {
    xdg_dir("XDG_STATE_HOME", ".local/state").map(|d| d.join("palette-wallpapers-g1"))
}

/// `$XDG_CONFIG_HOME/palette-wallpapers-g1`, default `~/.config/palette-wallpapers-g1`.
pub fn config_dir() -> Option<PathBuf> {
    xdg_dir("XDG_CONFIG_HOME", ".config").map(|d| d.join("palette-wallpapers-g1"))
}

/// Replace the home directory with `~`, so evidence holds no personal path.
pub fn redact(path: &str) -> String {
    match home() {
        Some(h) => {
            let h = h.to_string_lossy().into_owned();
            if !h.is_empty() && h != "/" {
                path.replace(&h, "~")
            } else {
                path.to_owned()
            }
        }
        None => path.to_owned(),
    }
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// `CLOCK_BOOTTIME` in milliseconds (includes suspend), read from `/proc/uptime`.
/// `Instant` uses `CLOCK_MONOTONIC`, which stops during suspend. Logging both
/// shows how long the machine was suspended.
fn boottime_ms() -> Option<u64> {
    let s = fs::read_to_string("/proc/uptime").ok()?;
    let secs: f64 = s.split_whitespace().next()?.parse().ok()?;
    Some((secs * 1000.0) as u64)
}

fn read_small(path: &Path) -> Option<String> {
    let f = File::open(path).ok()?;
    let mut s = String::new();
    f.take(CONTROL_FILE_LIMIT).read_to_string(&mut s).ok()?;
    Some(s)
}

impl Evidence {
    /// Open a new log for `component` and write the `start` record.
    /// If the state directory cannot be created, logging continues on stderr only.
    pub fn open(component: &str, extra: Value) -> Self {
        let path = state_dir().map(|dir| {
            dir.join(format!(
                "{component}-{}-{}.jsonl",
                unix_ms(),
                std::process::id()
            ))
        });
        let file = path.as_ref().and_then(|p| {
            let dir = p.parent()?;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .ok()?;
            OpenOptions::new()
                .create_new(true)
                .append(true)
                .mode(0o600)
                .open(p)
                .ok()
        });
        let ev = Evidence {
            component: component.to_owned(),
            path: if file.is_some() { path } else { None },
            file: Mutex::new(file),
            start: Instant::now(),
        };
        let exe = std::env::current_exe()
            .map(|p| redact(&p.to_string_lossy()))
            .unwrap_or_default();
        let args: Vec<String> = std::env::args().skip(1).map(|a| redact(&a)).collect();
        ev.event(
            "start",
            json!({
                "exe": exe,
                "args": args,
                "kernel": fs::read_to_string("/proc/sys/kernel/osrelease").map(|s| s.trim().to_owned()).unwrap_or_default(),
                "build_commit": option_env!("G1_BUILD_COMMIT").unwrap_or("unknown"),
                "log_file": ev.path.as_ref().map(|p| redact(&p.to_string_lossy())),
                "wayland_display": std::env::var("WAYLAND_DISPLAY").ok(),
                "extra": extra,
            }),
        );
        ev
    }

    pub fn component(&self) -> &str {
        &self.component
    }

    /// Append one record. Never panics: evidence must not change the behaviour under test.
    pub fn event(&self, event: &str, fields: Value) {
        let record = json!({
            "ts_ms": unix_ms(),
            "mono_ms": self.start.elapsed().as_millis() as u64,
            "boot_ms": boottime_ms(),
            "component": self.component,
            "pid": std::process::id(),
            "event": event,
            "data": fields,
        });
        let line = record.to_string();
        eprintln!("G1 {line}");
        if let Ok(mut guard) = self.file.lock()
            && let Some(f) = guard.as_mut()
        {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
    }
}

/// Outputs that a candidate renders in managed mode, from the `managed` control file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Managed {
    /// File absent or empty: every output is native.
    #[default]
    None,
    /// `all`: every output is managed.
    All,
    /// One output name per line.
    Names(Vec<String>),
}

impl Managed {
    pub fn parse(text: &str) -> Self {
        let names: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter(|l| l.len() <= 64 && l.chars().all(|c| c.is_ascii_graphic()))
            .map(str::to_owned)
            .collect();
        if names.iter().any(|n| n == "all") {
            Managed::All
        } else if names.is_empty() {
            Managed::None
        } else {
            Managed::Names(names)
        }
    }

    pub fn read() -> Self {
        config_dir()
            .and_then(|d| read_small(&d.join("managed")))
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn contains(&self, output: &str) -> bool {
        match self {
            Managed::None => false,
            Managed::All => true,
            Managed::Names(n) => n.iter().any(|x| x == output),
        }
    }
}

/// A one-shot fault injection read from the `inject` control file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Injection {
    Panic,
    DeviceLost,
    Exit0,
}

impl Injection {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "panic" => Some(Injection::Panic),
            "device-lost" => Some(Injection::DeviceLost),
            "exit0" => Some(Injection::Exit0),
            _ => None,
        }
    }

    /// Read and delete the inject file, so each injection fires once.
    pub fn take(ev: &Evidence) -> Option<Self> {
        let path = config_dir()?.join("inject");
        let text = read_small(&path)?;
        let _ = fs::remove_file(&path);
        let inj = Self::parse(&text);
        ev.event(
            "inject_read",
            json!({ "raw": text.trim().chars().take(32).collect::<String>(), "parsed": inj.map(|i| format!("{i:?}")) }),
        );
        inj
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_parse() {
        assert_eq!(Managed::parse(""), Managed::None);
        assert_eq!(Managed::parse("# comment\n\n"), Managed::None);
        assert_eq!(Managed::parse("DP-1\nall\n"), Managed::All);
        let m = Managed::parse(" DP-1 \nHDMI-A-1\nbad name\n");
        assert_eq!(
            m,
            Managed::Names(vec!["DP-1".into(), "HDMI-A-1".into()]),
            "names with spaces are rejected"
        );
        assert!(m.contains("DP-1"));
        assert!(!m.contains("DP-2"));
    }

    #[test]
    fn injection_parse() {
        assert_eq!(Injection::parse("panic\n"), Some(Injection::Panic));
        assert_eq!(Injection::parse("device-lost"), Some(Injection::DeviceLost));
        assert_eq!(Injection::parse("exit0"), Some(Injection::Exit0));
        assert_eq!(Injection::parse("rm -rf"), None);
    }
}
