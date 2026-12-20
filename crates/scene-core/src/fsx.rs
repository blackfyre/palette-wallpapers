//! Descriptor-relative, symlink-refusing file access inside a scene folder
//! (handover §5).
//!
//! Every component is opened relative to the previous directory descriptor with
//! `O_NOFOLLOW`, so no symlink is followed at any level. The final entry is
//! checked with `fstatat(AT_SYMLINK_NOFOLLOW)` before it is opened, so a FIFO or
//! device node is never opened for reading. After opening, `fstat` confirms that
//! the descriptor is the same regular file, which defeats a swap between the
//! check and the open.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;

use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, fstat, openat, statat};
use rustix::io::Errno;

/// An open scene folder. All asset access goes through this descriptor.
#[derive(Debug)]
pub struct SceneDir {
    fd: OwnedFd,
}

/// Why a file inside the scene folder could not be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// The entry does not exist.
    Missing,
    /// The entry or one of its parent components is a symlink, a special file or
    /// a directory where a regular file is required.
    NotRegular,
    /// The file is larger than the permitted size.
    TooLarge,
    /// The file changed while it was read, or another I/O error occurred.
    Unreadable,
}

/// A regular file opened inside the scene folder.
#[derive(Debug)]
pub struct RegularFile {
    file: File,
    size: u64,
}

impl RegularFile {
    /// The size reported by `fstat` when the file was opened.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Reads the whole file. Fails if it no longer has the size it had when opened.
    pub fn read_all(mut self) -> Result<Vec<u8>, OpenError> {
        let expected = usize::try_from(self.size).map_err(|_| OpenError::TooLarge)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(expected)
            .map_err(|_| OpenError::TooLarge)?;
        (&mut self.file)
            .take(self.size.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|_| OpenError::Unreadable)?;
        if bytes.len() != expected {
            return Err(OpenError::Unreadable);
        }
        Ok(bytes)
    }
}

impl SceneDir {
    /// Opens a scene folder given by the user. The folder path itself may be a
    /// symlink; nothing inside the folder may be.
    pub fn open(path: &Path) -> io::Result<Self> {
        let fd = openat(
            CWD,
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        Ok(SceneDir { fd })
    }

    /// Wraps an already-open directory descriptor, such as a service staging folder.
    pub fn from_fd(fd: OwnedFd) -> Self {
        SceneDir { fd }
    }

    /// Opens a regular file by a relative path whose syntax has already been
    /// checked, refusing symlinks at every level and special files.
    pub fn open_regular(&self, relative: &str) -> Result<RegularFile, OpenError> {
        let mut components = relative.split('/').peekable();
        let mut parent: Option<OwnedFd> = None;
        loop {
            let Some(component) = components.next() else {
                return Err(OpenError::Missing);
            };
            let dir = parent.as_ref().map_or(self.fd.as_fd(), AsFd::as_fd);
            if components.peek().is_some() {
                let next = openat(
                    dir,
                    component,
                    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                    Mode::empty(),
                )
                .map_err(map_errno)?;
                parent = Some(next);
                continue;
            }

            let before = statat(dir, component, AtFlags::SYMLINK_NOFOLLOW).map_err(map_errno)?;
            if FileType::from_raw_mode(before.st_mode) != FileType::RegularFile {
                return Err(OpenError::NotRegular);
            }
            // NONBLOCK keeps a FIFO swapped in after the check from blocking the open.
            let fd = openat(
                dir,
                component,
                OFlags::RDONLY
                    | OFlags::NOFOLLOW
                    | OFlags::NONBLOCK
                    | OFlags::CLOEXEC
                    | OFlags::NOCTTY,
                Mode::empty(),
            )
            .map_err(map_errno)?;
            let after = fstat(&fd).map_err(|_| OpenError::Unreadable)?;
            if FileType::from_raw_mode(after.st_mode) != FileType::RegularFile
                || after.st_dev != before.st_dev
                || after.st_ino != before.st_ino
            {
                return Err(OpenError::NotRegular);
            }
            let size = u64::try_from(after.st_size).map_err(|_| OpenError::Unreadable)?;
            return Ok(RegularFile {
                file: File::from(fd),
                size,
            });
        }
    }
}

fn map_errno(errno: Errno) -> OpenError {
    match errno {
        Errno::NOENT => OpenError::Missing,
        // ELOOP: a symlink met with O_NOFOLLOW. ENOTDIR: a non-directory parent.
        Errno::LOOP | Errno::NOTDIR => OpenError::NotRegular,
        _ => OpenError::Unreadable,
    }
}
