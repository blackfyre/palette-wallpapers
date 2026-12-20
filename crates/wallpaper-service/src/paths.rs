//! XDG layout, resolved once at start-up (handover §4.5, ADR 0005).
//!
//! The directory name `palette-wallpapers` follows the working title; the application ID is an
//! open release decision (issue #17).

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use crate::util::private_dir;

/// Directory name under each XDG base directory.
pub const APP_DIR: &str = "palette-wallpapers";

/// Every path the service uses.
#[derive(Clone, Debug)]
pub struct Paths {
    /// Managed data root (`$XDG_DATA_HOME/palette-wallpapers`).
    pub data: PathBuf,
    /// Managed scenes, one directory per wallpaper ID.
    pub library: PathBuf,
    /// Private import staging, same filesystem as `library`.
    pub staging: PathBuf,
    /// Quarantine for unreferenced app-owned directories found at start-up.
    pub orphans: PathBuf,
    /// Config root holding the durable state file.
    pub config: PathBuf,
    /// Durable state file.
    pub state_file: PathBuf,
    /// Previous validated state snapshot.
    pub previous_file: PathBuf,
    /// Prior cosmic-bg key contents (issue #34), kept apart from the state so that restore can
    /// always reach them.
    pub snapshot_file: PathBuf,
    /// Cooperative writer lock (spec `session-ownership`: runtime directory).
    pub lock_file: PathBuf,
    /// Derived poster cache.
    pub posters: PathBuf,
    /// Runtime directory for the writer lock.
    pub runtime: PathBuf,
}

impl Paths {
    /// Resolves the layout from environment variables, with XDG defaults under `HOME`.
    ///
    /// # Errors
    /// When neither the XDG variable nor `HOME` is set, or `XDG_RUNTIME_DIR` is missing.
    pub fn from_env(get: impl Fn(&str) -> Option<OsString>) -> io::Result<Self> {
        let home = get("HOME").map(PathBuf::from);
        let base = |var: &str, fallback: &str| -> io::Result<PathBuf> {
            match get(var).map(PathBuf::from).filter(|p| p.is_absolute()) {
                Some(p) => Ok(p),
                None => home
                    .as_ref()
                    .filter(|h| h.is_absolute())
                    .map(|h| h.join(fallback))
                    .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no HOME")),
            }
        };
        let data = base("XDG_DATA_HOME", ".local/share")?.join(APP_DIR);
        let config = base("XDG_CONFIG_HOME", ".config")?.join(APP_DIR);
        let cache = base("XDG_CACHE_HOME", ".cache")?.join(APP_DIR);
        let runtime = get("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no XDG_RUNTIME_DIR"))?
            .join(APP_DIR);
        Ok(Self::under(
            &data,
            &config,
            &cache.join("posters"),
            &runtime,
        ))
    }

    /// Layout under explicit roots (tests).
    #[must_use]
    pub fn under(data: &Path, config: &Path, posters: &Path, runtime: &Path) -> Self {
        Self {
            library: data.join("library"),
            staging: data.join("staging"),
            orphans: data.join("orphans"),
            data: data.to_path_buf(),
            state_file: config.join("state.json"),
            previous_file: config.join("state.previous.json"),
            snapshot_file: config.join("native-snapshot.json"),
            lock_file: runtime.join("writer.lock"),
            config: config.to_path_buf(),
            posters: posters.to_path_buf(),
            runtime: runtime.to_path_buf(),
        }
    }

    /// Creates every directory with mode 0700.
    ///
    /// # Errors
    /// Any I/O error.
    pub fn create_all(&self) -> io::Result<()> {
        for dir in [
            &self.data,
            &self.library,
            &self.staging,
            &self.orphans,
            &self.config,
            &self.posters,
            &self.runtime,
        ] {
            private_dir(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn resolves_xdg_and_home_fallbacks() {
        let env = |k: &str| match k {
            "HOME" => Some("/home/u".into()),
            "XDG_CONFIG_HOME" => Some("/cfg".into()),
            "XDG_DATA_HOME" => Some("relative/ignored".into()),
            "XDG_RUNTIME_DIR" => Some("/run/user/1000".into()),
            _ => None,
        };
        let p = Paths::from_env(env).unwrap();
        assert_eq!(
            p.state_file,
            PathBuf::from("/cfg/palette-wallpapers/state.json")
        );
        assert_eq!(
            p.library,
            PathBuf::from("/home/u/.local/share/palette-wallpapers/library")
        );
        assert_eq!(
            p.posters,
            PathBuf::from("/home/u/.cache/palette-wallpapers/posters")
        );
        assert_eq!(
            p.runtime,
            PathBuf::from("/run/user/1000/palette-wallpapers")
        );
        assert!(Paths::from_env(|k| (k == "HOME").then(|| "/h".into())).is_err());
    }

    #[test]
    fn creates_private_directories() {
        let root = std::env::temp_dir().join(format!(
            "pw-paths-{}",
            crate::util::hex(&crate::util::random_bytes())
        ));
        let p = Paths::under(
            &root.join("d"),
            &root.join("c"),
            &root.join("p"),
            &root.join("r"),
        );
        p.create_all().unwrap();
        for d in [
            &p.data, &p.library, &p.staging, &p.config, &p.posters, &p.runtime,
        ] {
            assert_eq!(
                std::fs::metadata(d).unwrap().permissions().mode() & 0o777,
                0o700,
                "{d:?}"
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
