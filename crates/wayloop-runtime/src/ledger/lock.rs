//! The exclusive whole-file lock of the writer (SPEC-0003 R18, section One writer and
//! concurrency): `flock` on Linux and macOS, `LockFileEx` on Windows, which the operating system
//! releases when the process ends, so that a crash never leaves a stale lock. Record locks of
//! `fcntl` are not used: a process loses them when it closes any descriptor of the file.
//!
//! The lock is `File::try_lock` of the standard library, stable since Rust 1.89, which is
//! `flock` on Unix and `LockFileEx` on Windows. The minimum supported Rust version of the
//! workspace is 1.85, so the build script enables it only on a compiler that has it; on an older
//! compiler the crate builds and the lock fails with [`io::ErrorKind::Unsupported`], and the
//! writer refuses to write (#50, question of the lock, open for the maintainer).

use std::fs::File;
use std::io;
use std::time::{Duration, Instant};

/// The lock of the writer, held while the value lives; the file is closed, and the lock
/// released, when it is dropped.
#[derive(Debug)]
pub struct Held {
    _file: File,
}

/// The longest pause between two attempts to take the lock.
const MOST_PAUSE: Duration = Duration::from_millis(50);

/// Takes the exclusive lock of `file`, trying again with growing pauses until `timeout` has
/// passed; `None` when another process held it all along.
///
/// # Errors
///
/// The error of the operating system, or `Unsupported` on a compiler without the lock.
pub fn exclusive(file: File, timeout: Duration) -> io::Result<Option<Held>> {
    let start = Instant::now();
    let mut pause = Duration::from_millis(1);
    loop {
        if try_lock(&file)? {
            return Ok(Some(Held { _file: file }));
        }
        let waited = start.elapsed();
        if waited >= timeout {
            return Ok(None);
        }
        std::thread::sleep(pause.min(timeout.saturating_sub(waited)));
        pause = pause.saturating_mul(2).min(MOST_PAUSE);
    }
}

/// Whether the exclusive lock of `file` is taken now; `false` when another holds it.
#[cfg(wayloop_file_lock)]
#[allow(
    clippy::incompatible_msrv,
    reason = "enabled by the build script only on a compiler that has File::try_lock (1.89)"
)]
fn try_lock(file: &File) -> io::Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(std::fs::TryLockError::WouldBlock) => Ok(false),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

/// Without the lock of the standard library, the writer cannot lock: it refuses to write.
#[cfg(not(wayloop_file_lock))]
fn try_lock(_file: &File) -> io::Result<bool> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "this build has no file lock: build Wayloop with Rust 1.89 or later",
    ))
}
