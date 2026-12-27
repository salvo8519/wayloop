//! The exclusive whole-file lock of the writer (SPEC-0003 R18, section One writer and
//! concurrency): `flock` on Linux and macOS, `LockFileEx` on Windows, which the operating system
//! releases when the process ends, so that a crash never leaves a stale lock. Record locks of
//! `fcntl` are not used: a process loses them when it closes any descriptor of the file.
//!
//! The lock is `File::try_lock` of the standard library, `flock` on Unix and `LockFileEx` on
//! Windows, stable since Rust 1.89, the minimum supported version of the workspace (#50, decided
//! by the maintainer on 2026-12-20): no crate and no unsafe code.

use std::fs::{File, TryLockError};
use std::io;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// The lock of the writer, held while the value lives; the file is closed, and the lock
/// released, when it is dropped.
#[derive(Debug)]
pub struct Held {
    _file: File,
}

/// Takes the exclusive lock of `file`, waiting at most `timeout`; `None` when another process
/// held it all along.
///
/// A free lock is taken at once. Otherwise a thread waits in the blocking call of the operating
/// system, which hands the lock to a waiter when its holder releases it, so that a writer that
/// writes again at once cannot keep another waiting past its timeout, as a waiter that tries
/// again after a pause can be kept (#528, found on Windows by SPEC-0003 AC13). When the timeout
/// passes first, the thread keeps waiting; the lock it takes then is released at once, since
/// nobody receives it.
///
/// # Errors
///
/// The error of the operating system.
pub fn exclusive(file: File, timeout: Duration) -> io::Result<Option<Held>> {
    if try_lock(&file)? {
        return Ok(Some(Held { _file: file }));
    }
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("wayloop-ledger-lock".to_owned())
        .spawn(move || {
            let taken = file.lock().map(|()| Held { _file: file });
            // A send after the timeout fails, and dropping the lock releases it.
            drop(sender.send(taken));
        })?;
    match receiver.recv_timeout(timeout) {
        Ok(taken) => taken.map(Some),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => Err(io::Error::other(
            "the thread that waited for the lock of the ledger ended without it",
        )),
    }
}

/// Whether the exclusive lock of `file` is taken now; `false` when another holds it.
fn try_lock(file: &File) -> io::Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}
