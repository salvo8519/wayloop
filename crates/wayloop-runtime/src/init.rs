//! The command `init` in the runtime (SPEC-0001 T20, #5): what the runtime finds before the
//! core decides, and the application of the plan the core decides (ADR 0006).
//!
//! [`found`] reports, for each file of the structure of the core
//! (`wayloop_core::init::structure`), whether it exists, with the SHA-256 of its bytes when it is
//! a regular file reached without a symbolic link and within the bound of a stored file; and
//! whether a ledger exists, loading and verifying it, so that a broken or unsupported ledger is
//! reported with its own code (#5, decided by the maintainer on 2026-12-22). [`apply`] writes the
//! files of the plan and the genesis events of a new ledger. Neither decides anything: which
//! files to write, and what, is the core's.
//!
//! No write leaves the root of the project or goes through a symbolic link: the paths of the
//! structure are relative and fixed by the core; each folder on the way is created one level at a
//! time and must then be a folder that is not a link; each file is created only when nothing
//! exists at its path, a dangling link included (`create_new`, `O_EXCL` on Unix), so that an
//! existing file is never written.
//!
//! Known limit: a folder is checked, then the next level or the file is created by its path. A
//! process that runs at the same time and replaces a checked folder by a symbolic link between
//! the check and the creation can make that creation go through the link; the standard library
//! has no creation relative to an open folder (`openat`) that would close the window. An
//! existing file is still never overwritten, since `create_new` refuses any path that exists.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use wayloop_core::artifacts::locations::MAX_FILE_BYTES;
use wayloop_core::init::{Plan, structure, write_failed};
use wayloop_core::ledger::layout;
use wayloop_core::ledger::verify::EventSchemas;
use wayloop_core::sha256::sha256;
use wayloop_core::{ErrorReport, time};
use wayloop_schemas::commands::{FoundFile, LedgerFound};
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::ProjectPath;

use crate::ledger::loader::load;
use crate::ledger::writer::{Created, Genesis, Options, create};
use crate::ledger::{Failure, Storage};
use crate::regular::{FinalLink, open_regular};

/// What the runtime found before `init` is decided.
#[derive(Debug)]
pub struct Found {
    /// The files of the structure that exist, in the order of the structure.
    pub files: Vec<FoundFile>,
    /// Whether a ledger exists.
    pub ledger: LedgerFound,
    /// The report of a ledger that exists and that its loader cannot load: broken, unsupported,
    /// locked, or whose storage failed. The command line reports it in place of the data of a
    /// run the core accepted; its errors of a broken or unsupported ledger are located at a line
    /// of the ledger, which gives them exit code 3 (SPEC-0004 R23, R40 class 7; #500).
    pub refused: Option<ErrorReport>,
    /// The name of the folder at the root of the project, when the platform gives one as text.
    pub root_name: Option<String>,
}

/// What exists of the structure under `root`, the root of the project, and of the ledger in
/// `storage`, whose events are checked against `schemas`.
#[must_use]
pub fn found<S: Storage>(root: &Path, storage: &S, schemas: &EventSchemas) -> Found {
    let files = structure()
        .iter()
        .filter_map(|file| found_file(root, &file.path))
        .collect();
    let (ledger, refused) = match storage.list(layout::LEDGER) {
        Ok(names) if !names.iter().any(|n| layout::segment_seq(n).is_some()) => {
            (LedgerFound::Absent, None)
        }
        Ok(_) => match load(storage, schemas) {
            Ok(_) => (LedgerFound::Present, None),
            Err(failure) => (LedgerFound::Present, Some(failure.report())),
        },
        Err(error) => {
            let failure = Failure::Storage {
                operation: crate::ledger::Operation::List,
                path: layout::LEDGER.to_owned(),
                error,
            };
            (LedgerFound::Present, Some(failure.report()))
        }
    };
    let root_name = fs::canonicalize(root)
        .ok()
        .and_then(|at| at.file_name().and_then(|n| n.to_str()).map(str::to_owned));
    Found {
        files,
        ledger,
        refused,
        root_name,
    }
}

/// The platform path of `path`, a path of the project, under `root`.
fn under(root: &Path, segments: &[&str]) -> PathBuf {
    segments
        .iter()
        .fold(root.to_path_buf(), |at, segment| at.join(segment))
}

/// The file at `path` under `root` as found: none when it or a folder on its way does not exist;
/// without a hash when a folder on its way is a link or not a folder, when it is not a regular
/// file reached without a link, when it is larger than [`MAX_FILE_BYTES`], or when it cannot be
/// read. Each component is looked at once, without following a link, and at most
/// [`MAX_FILE_BYTES`] bytes plus one are read.
fn found_file(root: &Path, path: &ProjectPath) -> Option<FoundFile> {
    let unhashed = || FoundFile {
        path: path.clone(),
        sha256: None,
    };
    let segments: Vec<&str> = path.as_str().split('/').collect();
    let (_, folders) = segments.split_last()?;
    for depth in 1..=folders.len() {
        let at = under(root, segments.get(..depth)?);
        match fs::symlink_metadata(&at) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(_) => return Some(unhashed()),
            Ok(meta) if !meta.is_dir() || meta.file_type().is_symlink() => {
                return Some(unhashed());
            }
            Ok(_) => {}
        }
    }
    let at = under(root, &segments);
    match fs::symlink_metadata(&at) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => return Some(unhashed()),
        Ok(meta) if !meta.is_file() => return Some(unhashed()),
        Ok(_) => {}
    }
    let limit = u64::try_from(MAX_FILE_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut bytes = Vec::new();
    let read = open_regular(&at, FinalLink::Refuse)
        .and_then(|file| file.take(limit).read_to_end(&mut bytes));
    match read {
        Ok(length) if length <= MAX_FILE_BYTES => Some(FoundFile {
            path: path.clone(),
            sha256: Some(Sha256::from_digest(&sha256(&bytes))),
        }),
        Ok(_) | Err(_) => Some(unhashed()),
    }
}

/// Writes the plan of a run of `init` that the core decided: the guide project file, or the files
/// to create under `root`, in their order, then the genesis events of a new ledger in
/// `storage`, through the one writer.
///
/// # Errors
///
/// The report of the first operation that failed, `storage_failed`, or of the writer of the
/// ledger: what was written before stays, and a second run completes it, since an identical
/// file is left as it is.
pub fn apply<S: Storage>(
    root: &Path,
    plan: &Plan,
    storage: &S,
    schemas: &EventSchemas,
) -> Result<Genesis, Box<ErrorReport>> {
    let guide = plan.guide.iter().map(|g| (&g.path, g.content.as_str()));
    let files = plan.create.iter().map(|f| (&f.path, f.content));
    for (path, content) in guide.chain(files) {
        write_new(root, path, content).map_err(|(operation, error)| {
            Box::new(ErrorReport::single(write_failed(
                operation,
                path,
                &error.to_string(),
            )))
        })?;
    }
    if !plan.creates_ledger() {
        return Ok(Genesis {
            created: Created::Exists,
            warnings: Vec::new(),
        });
    }
    let timeout = Options::default().lock_timeout;
    create(storage, schemas, plan.genesis.clone(), timeout)
        .map_err(|failure| Box::new(failure.report()))
}

/// Creates the file at `path` under `root` with `content`: its folders one level at a time, each a folder that is not a
/// link once created or found, then the file itself, only when nothing exists at its path, and
/// flushes it. The operation that failed, with its error. The known limit of the module holds
/// here: between the check of a folder and the creation below it, a concurrent process may
/// replace the folder.
fn write_new(
    root: &Path,
    path: &ProjectPath,
    content: &str,
) -> Result<(), (&'static str, io::Error)> {
    let segments: Vec<&str> = path.as_str().split('/').collect();
    let folders = segments.len().saturating_sub(1);
    for depth in 1..=folders {
        let at = under(root, segments.get(..depth).unwrap_or_default());
        match fs::create_dir(&at) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(("create_dir", error)),
        }
        let meta = fs::symlink_metadata(&at).map_err(|e| ("create_dir", e))?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            let error = io::Error::new(
                io::ErrorKind::InvalidInput,
                "a folder on the way is a symbolic link or not a folder",
            );
            return Err(("create_dir", error));
        }
    }
    let at = under(root, &segments);
    let mut written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&at)
        .map_err(|e| ("create", e))?;
    written
        .write_all(content.as_bytes())
        .map_err(|e| ("write", e))?;
    written.sync_all().map_err(|e| ("flush", e))
}

/// The seconds since `1970-01-01T00:00:00Z` that the clock of the platform gives; none before.
#[must_use]
pub fn unix_seconds() -> Option<u64> {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.ok().map(|d| d.as_secs())
}

/// The time of the clock of the platform, in the form of a timestamp; none before 1970 or past
/// the last instant of the form.
#[must_use]
pub fn now() -> Option<Timestamp> {
    time::from_unix_seconds(unix_seconds()?)
}

/// Sixteen random bytes for the identifier of a new ledger (`wayloop_core::init::ledger_id`):
/// read from the random device of the operating system on Unix; elsewhere, from the random keys
/// of the standard library, which the operating system seeds, mixed with the clock and the
/// process. The identifier needs to be unique, not secret.
///
/// # Errors
///
/// The error of the random device on Unix.
pub fn random_bytes() -> io::Result<[u8; 16]> {
    let mut bytes = [0_u8; 16];
    #[cfg(unix)]
    {
        fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    }
    // Not covered by the tests, which run on Linux: the branch has no decision, only the
    // mixing of the random keys of the standard library, and a ledger identifier needs to be
    // unique, not secret.
    #[cfg(not(unix))]
    {
        use std::hash::{BuildHasher, Hasher};
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let (chunks, _) = bytes.as_chunks_mut::<8>();
        for (half, chunk) in chunks.iter_mut().enumerate() {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u128(nanos);
            hasher.write_u32(std::process::id());
            hasher.write_usize(half);
            chunk.copy_from_slice(&hasher.finish().to_le_bytes());
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests;
