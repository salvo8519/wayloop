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
/// A free lock is taken at once, and a wait of no time ends there. Otherwise a thread waits in
/// the blocking call of the operating system, `flock` or `LockFileEx`, and the caller waits for
/// it at most `timeout`, plus the start of the thread. The system wakes a blocked waiter when the
/// lock is released, where a waiter that tries again after a pause can miss every release of a
/// writer that writes again at once, as SPEC-0003 AC13 showed on Windows (#528); which waiting
/// process takes the lock next is the choice of the system, with no promise of arrival order.
///
/// Known limit: a wait that expires leaves its thread blocked in the system until the lock is
/// released; the thread then takes the lock and releases it at once, since nobody receives it.
/// Each expired wait costs one such thread, which ends at the next release.
///
/// # Errors
///
/// The error of the operating system.
pub fn exclusive(file: File, timeout: Duration) -> io::Result<Option<Held>> {
    if try_lock(&file)? {
        return Ok(Some(Held { _file: file }));
    }
    if timeout.is_zero() {
        return Ok(None);
    }
    #[cfg(test)]
    WAITS.with(|waits| waits.set(waits.get().saturating_add(1)));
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

#[cfg(test)]
std::thread_local! {
    /// The waits of the calling thread that started a thread, for the tests of the timeout.
    static WAITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether the exclusive lock of `file` is taken now; `false` when another holds it.
fn try_lock(file: &File) -> io::Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::disallowed_methods,
        clippy::disallowed_types
    )]

    use std::fs::{File, OpenOptions};
    use std::time::{Duration, Instant};

    use super::{WAITS, exclusive, try_lock};
    use crate::test_support::TempProject;

    /// A new handle on the lock file of `project`, as a second process opens it.
    fn handle(project: &TempProject) -> File {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(project.root().join("ledger.lock"))
            .unwrap()
    }

    #[test]
    fn a_waiter_takes_the_lock_when_its_holder_releases_it_within_the_timeout() {
        let project = TempProject::new("lock-handover", &[]);
        let held = exclusive(handle(&project), Duration::ZERO)
            .unwrap()
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        let taken = exclusive(handle(&project), Duration::from_secs(10)).unwrap();
        assert!(taken.is_some());
        release.join().unwrap();
    }

    #[test]
    fn a_lock_held_all_along_gives_none_within_the_timeout_and_the_late_waiter_releases_it() {
        let project = TempProject::new("lock-timeout", &[]);
        let held = exclusive(handle(&project), Duration::ZERO)
            .unwrap()
            .unwrap();
        let timeout = Duration::from_millis(200);
        let start = Instant::now();
        assert!(exclusive(handle(&project), timeout).unwrap().is_none());
        assert!(start.elapsed() < timeout + Duration::from_secs(2));
        // The thread of the expired wait takes the lock once it is released, and releases it at
        // once, since nobody receives it.
        drop(held);
        let third = handle(&project);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !try_lock(&third).unwrap() {
            assert!(
                Instant::now() < deadline,
                "the lock was kept after the timeout"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_wait_of_no_time_gives_none_at_once_and_leaves_no_waiting_thread() {
        let project = TempProject::new("lock-zero", &[]);
        let held = exclusive(handle(&project), Duration::ZERO)
            .unwrap()
            .unwrap();
        let before = WAITS.with(std::cell::Cell::get);
        assert!(
            exclusive(handle(&project), Duration::ZERO)
                .unwrap()
                .is_none()
        );
        assert_eq!(WAITS.with(std::cell::Cell::get), before);
        drop(held);
        // Nothing waits for the lock, so it is free as soon as its holder releases it.
        assert!(try_lock(&handle(&project)).unwrap());
    }
}
