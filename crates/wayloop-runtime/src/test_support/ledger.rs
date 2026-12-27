//! A storage of the ledger in memory for the tests (SPEC-0003 R62, AC48, AC63 to AC65): it
//! records every call, and fails at a chosen operation or stops an append after a chosen number
//! of bytes, after which every operation fails, as if the process had died, until the test
//! starts a new process with [`Memory::revive`].

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::{Map, Value};
use wayloop_core::ledger::verify::EventSchemas;

use crate::ledger::{Operation, Storage};

/// The bytes of the example `name` of SPEC-0003, `specs/0003-ledger/examples/<name>`, read when
/// the test runs: a crate embeds no file outside its folder (ADR 0030).
///
/// # Panics
///
/// When the example cannot be read: a test stops there.
#[must_use]
#[expect(
    clippy::unwrap_used,
    reason = "a helper of tests stops at the line that failed"
)]
pub fn example(name: &str) -> Vec<u8> {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/0003-ledger/examples")
        .join(name);
    std::fs::read(examples).unwrap()
}

/// The schemas of the event kinds, loaded once for every test of a binary.
///
/// # Panics
///
/// When a schema does not load: a test stops there.
#[must_use]
#[expect(
    clippy::unwrap_used,
    reason = "a helper of tests stops at the line that failed"
)]
pub fn schemas() -> &'static EventSchemas {
    static SCHEMAS: OnceLock<EventSchemas> = OnceLock::new();
    SCHEMAS.get_or_init(|| EventSchemas::load().unwrap())
}

/// The members of `value`, an object, for the drafts of the tests.
///
/// # Panics
///
/// When `value` is not an object: a test stops there.
#[must_use]
#[expect(
    clippy::panic,
    reason = "a helper of tests stops at the line that failed"
)]
pub fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(members) => members,
        other => panic!("not an object: {other}"),
    }
}

/// The fault a test injects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The operation of this index, from 0 since the last revival, fails before it does
    /// anything.
    Fail(usize),
    /// The operation of this index, from 0 since the last revival, fails before it does
    /// anything, and the process goes on: the operations after it succeed, as when the file
    /// system refuses one operation (a full disk freed at once, a file locked for a moment).
    Refuse(usize),
    /// The append of this index, from 0 since the last revival, writes only its first
    /// `bytes` bytes, then fails.
    Cut {
        /// The index of the operation, an append.
        at: usize,
        /// The bytes it writes.
        bytes: usize,
    },
}

#[derive(Debug, Default)]
struct Shared {
    files: BTreeMap<String, Vec<u8>>,
    locked: bool,
    calls: Vec<(Operation, String)>,
    fault: Option<Fault>,
    count: usize,
    dead: bool,
}

/// The files of a ledger in memory, shared by every clone, as the files of one clone are shared
/// by its processes.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    shared: Arc<Mutex<Shared>>,
}

/// The lock of [`Memory`], released when dropped.
#[derive(Debug)]
pub struct MemoryLock {
    shared: Arc<Mutex<Shared>>,
}

impl Drop for MemoryLock {
    fn drop(&mut self) {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .locked = false;
    }
}

/// The error of an injected fault.
fn injected() -> io::Error {
    io::Error::other("fault injected by the test")
}

fn not_found(path: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("no file {path}"))
}

impl Memory {
    /// An empty storage.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes `bytes` as the file `path`, outside the writer, for the set-up of a test.
    pub fn put(&self, path: &str, bytes: &[u8]) {
        self.shared().files.insert(path.to_owned(), bytes.to_vec());
    }

    /// The bytes of the file `path`, when it exists.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.shared().files.get(path).cloned()
    }

    /// Every file, by its path.
    #[must_use]
    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        self.shared().files.clone()
    }

    /// Every call made, in order, with its path.
    #[must_use]
    pub fn calls(&self) -> Vec<(Operation, String)> {
        self.shared().calls.clone()
    }

    /// The operations made since the last revival.
    #[must_use]
    pub fn count(&self) -> usize {
        self.shared().count
    }

    /// Injects `fault`, counted from the next operation.
    pub fn inject(&self, fault: Fault) {
        let mut shared = self.shared();
        shared.fault = Some(fault);
        shared.count = 0;
    }

    /// Whether the injected fault happened.
    #[must_use]
    pub fn died(&self) -> bool {
        self.shared().dead
    }

    /// A new process: no fault, the count from 0 and the lock free.
    pub fn revive(&self) {
        let mut shared = self.shared();
        shared.fault = None;
        shared.count = 0;
        shared.dead = false;
        shared.locked = false;
    }

    /// Records the call of `operation` on `path` and decides whether it fails; for an append,
    /// the bytes it may write.
    fn call(&self, operation: Operation, path: &str, length: usize) -> io::Result<usize> {
        let mut shared = self.shared();
        shared.calls.push((operation, path.to_owned()));
        if shared.dead {
            return Err(injected());
        }
        let index = shared.count;
        shared.count = index.saturating_add(1);
        match shared.fault {
            Some(Fault::Fail(at)) if at == index => {
                shared.dead = true;
                Err(injected())
            }
            Some(Fault::Refuse(at)) if at == index => Err(injected()),
            Some(Fault::Cut { at, bytes }) if at == index && operation == Operation::Append => {
                shared.dead = true;
                Ok(bytes.min(length))
            }
            _ => Ok(length),
        }
    }
}

impl Storage for Memory {
    type Lock = MemoryLock;

    fn lock(&self, path: &str, timeout: Duration) -> io::Result<Option<MemoryLock>> {
        let _ = timeout;
        self.call(Operation::Lock, path, 0)?;
        let mut shared = self.shared();
        shared.files.entry(path.to_owned()).or_default();
        if shared.locked {
            return Ok(None);
        }
        shared.locked = true;
        Ok(Some(MemoryLock {
            shared: Arc::clone(&self.shared),
        }))
    }

    fn list(&self, folder: &str) -> io::Result<Vec<String>> {
        self.call(Operation::List, folder, 0)?;
        let prefix = format!("{folder}/");
        Ok(self
            .shared()
            .files
            .keys()
            .filter_map(|path| path.strip_prefix(&prefix))
            .filter(|name| !name.contains('/'))
            .map(str::to_owned)
            .collect())
    }

    fn read(&self, path: &str, from: u64) -> io::Result<Vec<u8>> {
        self.call(Operation::Read, path, 0)?;
        let shared = self.shared();
        let bytes = shared.files.get(path).ok_or_else(|| not_found(path))?;
        let from = usize::try_from(from).unwrap_or(usize::MAX);
        Ok(bytes.get(from..).unwrap_or_default().to_vec())
    }

    fn read_derived(&self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        self.call(Operation::Read, path, 0)?;
        let shared = self.shared();
        let bytes = shared.files.get(path).ok_or_else(|| not_found(path))?;
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        Ok(bytes.get(..limit).unwrap_or(bytes).to_vec())
    }

    fn create(&self, path: &str) -> io::Result<()> {
        self.call(Operation::Create, path, 0)?;
        self.shared().files.insert(path.to_owned(), Vec::new());
        Ok(())
    }

    fn append(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let written = self.call(Operation::Append, path, bytes.len())?;
        let mut shared = self.shared();
        let file = shared.files.get_mut(path).ok_or_else(|| not_found(path))?;
        file.extend_from_slice(bytes.get(..written).unwrap_or_default());
        drop(shared);
        if written < bytes.len() || self.died() {
            return Err(injected());
        }
        Ok(())
    }

    fn flush(&self, path: &str) -> io::Result<()> {
        self.call(Operation::Flush, path, 0).map(drop)
    }

    fn flush_folder(&self, folder: &str) -> io::Result<()> {
        self.call(Operation::Flush, folder, 0).map(drop)
    }

    fn truncate(&self, path: &str, length: u64) -> io::Result<()> {
        self.call(Operation::Truncate, path, 0)?;
        let mut shared = self.shared();
        let file = shared.files.get_mut(path).ok_or_else(|| not_found(path))?;
        file.truncate(usize::try_from(length).unwrap_or(usize::MAX));
        Ok(())
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.call(Operation::Rename, to, 0)?;
        let mut shared = self.shared();
        let bytes = shared.files.remove(from).ok_or_else(|| not_found(from))?;
        shared.files.insert(to.to_owned(), bytes);
        Ok(())
    }
}
