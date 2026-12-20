//! The loader of the ledger (SPEC-0003 R18, R20, R24, R63): it lists the segments under the
//! folder `wayloop` of the git common directory, reads the bytes appended since its last read,
//! by any process, and gives them to the core, which verifies each line and folds its event.
//!
//! A reader ignores a torn tail (R20); the writer repairs it under its lock. Each byte of the
//! ledger is read once by a loader that lives across writes, so the work is linear in the size of
//! the ledger.

use core::num::NonZeroU64;

use wayloop_core::Error;
use wayloop_core::ledger::layout;
use wayloop_core::ledger::load::{Checked, Loaded};
use wayloop_core::ledger::missing;
use wayloop_core::ledger::verify::{EventSchemas, TornTail};
use wayloop_schemas::event::Seq;
use wayloop_schemas::value::Line;

use super::Failure;
use super::storage::{Operation, Storage};

/// A torn tail found at the end of the last segment, which the writer repairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Torn {
    /// The torn tail as the core found it.
    pub tail: TornTail,
    /// The path of its segment.
    pub segment: String,
    /// The offset of its first byte in the segment.
    pub offset: u64,
    /// Its bytes.
    pub bytes: Vec<u8>,
}

/// The ledger as far as it is read: the chain and the state of the core, and where reading
/// resumes.
#[derive(Debug, Clone)]
pub struct Loader<'s> {
    loaded: Loaded<'s>,
    /// The first `seq` of the segment read last; `None` before the first read.
    segment: Option<Seq>,
    /// The bytes of that segment read and verified.
    offset: u64,
    /// The number of the next line of that segment.
    line: NonZeroU64,
}

impl<'s> Loader<'s> {
    /// A loader that has read nothing, whose events are checked against `schemas`.
    #[must_use]
    pub fn new(schemas: &'s EventSchemas) -> Self {
        Self {
            loaded: Loaded::new(schemas),
            segment: None,
            offset: 0,
            line: NonZeroU64::MIN,
        }
    }

    /// The chain verified so far and the state folded from it.
    #[must_use]
    pub const fn loaded(&self) -> &Loaded<'s> {
        &self.loaded
    }

    /// The path of the segment read last, to which the writer appends; `None` before the first
    /// read.
    #[must_use]
    pub fn segment(&self) -> Option<String> {
        self.segment.map(layout::segment)
    }

    /// The number of the next line of the segment read last.
    #[must_use]
    pub fn line(&self) -> Line {
        Line::new(self.line)
    }

    /// Reads, verifies and folds every line appended since the last read, by any process, in
    /// the order of the segments; returns the torn tail of the last segment, when there is one,
    /// without reading past it.
    ///
    /// # Errors
    ///
    /// [`Failure::Refused`] with `ledger_missing` when no segment exists (R63);
    /// [`Failure::Stopped`] at the first line that fails; [`Failure::Storage`] when an operation
    /// fails.
    pub fn catch_up<S: Storage>(&mut self, storage: &S) -> Result<Option<Torn>, Failure> {
        let mut seqs: Vec<Seq> = storage
            .list(layout::LEDGER)
            .map_err(Failure::storage(Operation::List, layout::LEDGER))?
            .iter()
            .filter_map(|name| layout::segment_seq(name))
            .collect();
        seqs.sort_unstable();
        if seqs.is_empty() {
            return Err(Failure::refused(missing()));
        }
        let start = match self.segment {
            None => 0,
            Some(current) => seqs.binary_search(&current).map_err(|_| {
                Failure::refused(Error::internal(
                    "The segment the writer read last no longer exists.",
                ))
            })?,
        };
        let count = seqs.len();
        for (index, seq) in seqs.into_iter().enumerate().skip(start) {
            if self.segment != Some(seq) {
                self.segment = Some(seq);
                self.offset = 0;
                self.line = NonZeroU64::MIN;
            }
            let path = layout::segment(seq);
            let bytes = storage
                .read(&path, self.offset)
                .map_err(Failure::storage(Operation::Read, &path))?;
            let last = index.saturating_add(1) == count;
            let torn = self.verify(&path, &bytes, last)?;
            let read = torn.as_ref().map_or(bytes.len(), |tail| tail.offset);
            self.advance(bytes.get(..read).unwrap_or_default());
            if let Some(tail) = torn {
                return Ok(Some(Torn {
                    tail,
                    segment: path,
                    offset: self.offset,
                    bytes: bytes.get(read..).unwrap_or_default().to_vec(),
                }));
            }
        }
        Ok(None)
    }

    /// Checks `lines`, whole lines about to be appended to the segment read last, as a reader
    /// will read them, without changing the ledger (R59).
    ///
    /// # Errors
    ///
    /// [`Failure::Refused`] when no segment was read, or with a failure of the engine that names
    /// the first error of a line that fails, since the engine drafted it.
    pub(crate) fn check(&self, lines: &[u8]) -> Result<(String, Checked<'s>), Failure> {
        let path = self.segment().ok_or_else(|| {
            Failure::refused(Error::internal("No segment was read to append to."))
        })?;
        let checked = self
            .loaded
            .check(&layout::common_dir_path(&path), lines, Line::new(self.line))
            .map_err(|stopped| {
                let first = stopped.report().first();
                Failure::refused(Error::internal(format!(
                    "The engine drafted an event that a reader of the ledger refuses: {} at {}: \
                     {}",
                    first.code().id(),
                    first.pointer().as_str(),
                    first.message()
                )))
            })?;
        Ok((path, checked))
    }

    /// Makes `lines`, checked as `checked`, written to the segment read last and flushed, part
    /// of the ledger: each line is verified once, by [`Loader::check`].
    pub(crate) fn appended(&mut self, lines: &[u8], checked: Checked<'s>) {
        self.loaded.adopt(checked);
        self.advance(lines);
    }

    /// Verifies `bytes` of the segment `path` from the next line, folding each event.
    fn verify(
        &mut self,
        path: &str,
        bytes: &[u8],
        last: bool,
    ) -> Result<Option<TornTail>, Failure> {
        let segment = layout::common_dir_path(path);
        self.loaded
            .segment(&segment, bytes, last, Line::new(self.line))
            .map_err(Failure::Stopped)
    }

    /// Moves past `bytes`, whole lines of the segment read last.
    #[expect(
        clippy::naive_bytecount,
        reason = "one pass over bytes already read; no crate for counting is worth adding"
    )]
    fn advance(&mut self, bytes: &[u8]) {
        let lines = bytes.iter().filter(|byte| **byte == b'\n').count();
        let lines = u64::try_from(lines).unwrap_or(u64::MAX);
        let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.line = self.line.saturating_add(lines);
        self.offset = self.offset.saturating_add(length);
    }
}

/// Reads the whole ledger as a reader: a torn tail is ignored and left in place (R20).
///
/// # Errors
///
/// As [`Loader::catch_up`].
pub fn load<'s, S: Storage>(storage: &S, schemas: &'s EventSchemas) -> Result<Loader<'s>, Failure> {
    let mut loader = Loader::new(schemas);
    loader.catch_up(storage)?;
    Ok(loader)
}
