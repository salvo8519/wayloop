//! The storage interface of the writer (SPEC-0003 R62, AC63; SPEC-0002 plan rule 7): every
//! operation of the writer on the files of section Storage goes through [`Storage`], so that a
//! test injects a failure or an interruption at any operation and at any byte of an append.
//!
//! Paths are relative to the folder `wayloop` of the git common directory, with `/` between
//! their segments, as `wayloop_core::ledger::layout` spells them. [`Files`] is the storage of the
//! file system.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::lock;
use crate::regular::{FinalLink, open_regular};

/// An operation of the storage, named in a failure (R62).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// Take the exclusive whole-file lock of the writer.
    Lock,
    /// List the names of a folder.
    List,
    /// Read a file from an offset.
    Read,
    /// Create a file, empty, or empty a file that exists.
    Create,
    /// Append bytes at the end of a file.
    Append,
    /// Flush a file, or a folder after a file was created or renamed in it, to stable storage.
    Flush,
    /// Cut a file to a length.
    Truncate,
    /// Rename a file over another.
    Rename,
}

impl Operation {
    /// The name of the operation, as an error names it.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::List => "list",
            Self::Read => "read",
            Self::Create => "create",
            Self::Append => "append",
            Self::Flush => "flush",
            Self::Truncate => "truncate",
            Self::Rename => "rename",
        }
    }
}

/// The operations of the writer on the files of the ledger (R62). Every method is one
/// operation; a failure leaves the files as the operation left them, and the writer stops.
pub trait Storage {
    /// The lock held; dropping it releases the lock.
    type Lock;

    /// Takes the exclusive whole-file lock of the operating system on `path`, created when it
    /// does not exist, waiting at most `timeout`; `None` when another writer held it all along.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn lock(&self, path: &str, timeout: Duration) -> io::Result<Option<Self::Lock>>;

    /// The names of the entries of the folder `folder`, in no order; empty when it does not
    /// exist.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn list(&self, folder: &str) -> io::Result<Vec<String>>;

    /// The bytes of `path` from the offset `from` to its end.
    ///
    /// # Errors
    ///
    /// The error of the file system, `NotFound` for a file that does not exist.
    fn read(&self, path: &str, from: u64) -> io::Result<Vec<u8>>;

    /// At most `limit` bytes of the derived file `path`, from its start, when it is a regular
    /// file, so that a file that grew or was replaced by a device is never read past what the
    /// caller compares (section Storage, R25).
    ///
    /// # Errors
    ///
    /// The error of the file system: `NotFound` for a file that does not exist,
    /// `InvalidInput` for a path that is not a regular file, and on Unix the refusal of a path
    /// whose last component is a symbolic link.
    fn read_derived(&self, path: &str, limit: u64) -> io::Result<Vec<u8>>;

    /// Creates `path` empty, or empties it when it exists, with the folders above it.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn create(&self, path: &str) -> io::Result<()>;

    /// Appends `bytes` at the end of `path`, which exists.
    ///
    /// # Errors
    ///
    /// The error of the file system; part of the bytes may be written.
    fn append(&self, path: &str, bytes: &[u8]) -> io::Result<()>;

    /// Flushes `path` to stable storage: `fsync` on Linux, `F_FULLFSYNC` on macOS,
    /// `FlushFileBuffers` on Windows (section One writer and concurrency).
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn flush(&self, path: &str) -> io::Result<()>;

    /// Flushes the folder `folder` after a file was created or renamed in it, on Linux and
    /// macOS; nothing on Windows, where the file system keeps the names with the files.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn flush_folder(&self, folder: &str) -> io::Result<()>;

    /// Cuts `path` to `length` bytes.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn truncate(&self, path: &str, length: u64) -> io::Result<()>;

    /// Renames `from` to `to`, replacing `to` when it exists, in one step.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn rename(&self, from: &str, to: &str) -> io::Result<()>;
}

/// The storage of the file system, under the folder `wayloop` of a git common directory.
#[derive(Debug, Clone)]
pub struct Files {
    root: PathBuf,
}

impl Files {
    /// The storage under `root`, the folder `wayloop` of the git common directory.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The folder under which the storage reads and writes.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `path`, relative to the root with `/` between its segments, on this platform.
    fn at(&self, path: &str) -> PathBuf {
        path.split('/')
            .filter(|segment| !segment.is_empty())
            .fold(self.root.clone(), |at, segment| at.join(segment))
    }

    /// The file `path`, open for writing without truncation.
    fn writable(&self, path: &str) -> io::Result<File> {
        OpenOptions::new().write(true).open(self.at(path))
    }
}

impl Storage for Files {
    type Lock = lock::Held;

    fn lock(&self, path: &str, timeout: Duration) -> io::Result<Option<lock::Held>> {
        let at = self.at(path);
        if let Some(folder) = at.parent() {
            fs::create_dir_all(folder)?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(at)?;
        lock::exclusive(file, timeout)
    }

    fn list(&self, folder: &str) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(self.at(folder)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut names = Vec::new();
        for entry in entries {
            // A name that is not UTF-8 is never a file of the layout.
            if let Ok(name) = entry?.file_name().into_string() {
                names.push(name);
            }
        }
        Ok(names)
    }

    fn read(&self, path: &str, from: u64) -> io::Result<Vec<u8>> {
        let mut file = File::open(self.at(path))?;
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn read_derived(&self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        let file = open_regular(&self.at(path), FinalLink::Refuse)?;
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn create(&self, path: &str) -> io::Result<()> {
        let at = self.at(path);
        if let Some(folder) = at.parent() {
            fs::create_dir_all(folder)?;
        }
        File::create(at).map(drop)
    }

    fn append(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        OpenOptions::new()
            .append(true)
            .open(self.at(path))?
            .write_all(bytes)
    }

    fn flush(&self, path: &str) -> io::Result<()> {
        // `sync_all` is `fsync` on Linux, `fcntl(F_FULLFSYNC)` on macOS and
        // `FlushFileBuffers` on Windows.
        self.writable(path)?.sync_all()
    }

    #[cfg(unix)]
    fn flush_folder(&self, folder: &str) -> io::Result<()> {
        File::open(self.at(folder))?.sync_all()
    }

    #[cfg(not(unix))]
    fn flush_folder(&self, _folder: &str) -> io::Result<()> {
        Ok(())
    }

    fn truncate(&self, path: &str, length: u64) -> io::Result<()> {
        self.writable(path)?.set_len(length)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        fs::rename(self.at(from), self.at(to))
    }
}
