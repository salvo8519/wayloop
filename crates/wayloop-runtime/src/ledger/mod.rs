//! The ledger in the runtime (SPEC-0003 R18 to R20, R24, R62, R63; section One writer and
//! concurrency, section Storage): the storage interface through which every file operation
//! goes, the lock of the writer, the loader and the one writer.
//!
//! - [`storage`]: the operations of the writer on the files of the ledger, [`Storage`], and the
//!   storage of the file system, [`Files`] (R62).
//! - [`lock`]: the exclusive whole-file lock of the operating system (R18).
//! - [`loader`]: reads what was appended since the last read and gives it to the core, which
//!   verifies and folds it.
//! - [`writer`]: the one writer, the genesis event written by a rename, and the derived files
//!   replaced by a rename.
//!
//! Every rule is a function of `wayloop_core::ledger`; the runtime reads, writes, flushes and
//! locks (ADR 0006).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use wayloop_core::ErrorReport;
use wayloop_core::ledger::layout;
use wayloop_core::ledger::verify::Stopped;

pub mod loader;
pub mod lock;
pub mod storage;
pub mod writer;

pub use storage::{Files, Operation, Storage};

/// Why the ledger could not be read or written.
#[derive(Debug)]
pub enum Failure {
    /// A refusal with nothing done: `ledger_missing`, `ledger_locked`, or a failure of the
    /// engine.
    Refused(Box<ErrorReport>),
    /// The ledger is broken or unsupported at a line, or a failure of the engine stopped its
    /// reading: every append is refused (R4, R22, R23).
    Stopped(Box<Stopped>),
    /// An operation of the storage failed; what was not flushed is not acknowledged.
    Storage {
        /// The operation.
        operation: Operation,
        /// The path it worked on, relative to the folder `wayloop`.
        path: String,
        /// The error of the storage.
        error: io::Error,
    },
}

impl Failure {
    /// The failure of `operation` on `path`, for `map_err`.
    pub(crate) fn storage(operation: Operation, path: &str) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_owned();
        move |error| Self::Storage {
            operation,
            path,
            error,
        }
    }
}

/// The folder of the ledger of the clone that holds `worktree`: the folder `wayloop` of its git
/// common directory, shared by every worktree of the clone (R24).
///
/// # Errors
///
/// The error of git, or `NotFound` when `worktree` is not in a git repository.
pub fn root(worktree: &Path) -> io::Result<PathBuf> {
    let output = crate::project::git(worktree)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .stderr(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "git finds no repository for the worktree",
        ));
    }
    let common = String::from_utf8(output.stdout).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "git names a path that is not UTF-8",
        )
    })?;
    let common = common.trim_end_matches(['\n', '\r']);
    if common.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "git names an empty common directory",
        ));
    }
    Ok(Path::new(common).join(layout::ROOT))
}
