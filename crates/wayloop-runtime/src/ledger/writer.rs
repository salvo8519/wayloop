//! The one writer of the ledger (SPEC-0003 R1, R18 to R20, R27, R28, R52, R62, R63; SPEC-0002
//! R41, R59; section One writer and concurrency).
//!
//! For each write the writer takes the exclusive lock of `ledger.lock`, then, in this order:
//! reads, verifies and folds every line appended since its last known `seq`, by any process;
//! asks the core for the time of the events (R27); repairs a torn tail (R20); appends the events
//! due at that time (R28); answers a retried command from its recorded events (R52); checks the
//! expected revision of a command (R19, R41); appends the events of the input; and flushes each
//! append to stable storage before it acknowledges it; when the write appended an event, it
//! rewrites the projection `state.yaml` from the state, after it compared the stored file with
//! the projection of the state it read (R25). It releases the lock when the write ends,
//! and the operating system releases it when the process ends. Every file operation goes through
//! the [`Storage`] it is given (R62).
//!
//! The writer decides nothing (ADR 0006): every rule is a function of `wayloop-core`, and the
//! decision of the input is asked of the [`Engine`] it is given.

use std::time::Duration;

use core::num::NonZeroU64;

use serde_json::{Map, Value};

use wayloop_core::ledger::encode::{Finished, finish};
use wayloop_core::ledger::layout;
use wayloop_core::ledger::load::repair;
use wayloop_core::ledger::projection;
use wayloop_core::ledger::verify::{Chain, EventSchemas, TornTail};
use wayloop_core::ledger::{LINE_LIMIT, LOCK_TIMEOUT_SECONDS, clock, locked, missing, retry};
use wayloop_core::state::decide::Decision;
use wayloop_core::state::model::{Caused, State};
use wayloop_core::state::revision;
use wayloop_core::{Error, ErrorReport};
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::values::ByteLimit;
use wayloop_schemas::hash::{Revision, Sha256};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{IssueNumber, SessionId};

use super::Failure;
use super::loader::{Loader, Torn};
use super::storage::{Operation, Storage};

/// What the writer reads of a command that changes state, for the checks it makes under its
/// lock before the command is decided: the retry of R52 and the expected revision of R19.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The input of the command.
    pub name: InputName,
    /// The `input_hash` of the command.
    pub input_hash: Sha256,
    /// The issue the command names.
    pub issue: Option<IssueNumber>,
    /// The session of the command.
    pub session: Option<SessionId>,
    /// The revision the sender read.
    pub expected_revision: Option<Revision>,
}

/// The check of the expected revision of `command` under the lock (R19; SPEC-0002 R41, section
/// Revisions): the refusal `revision_stale` of a stale revision, none otherwise. It is the one
/// function of the core, [`revision::stale`], which the writer calls after the retry check of
/// R52 and before the command is decided, on the state that holds every event appended by any
/// process and the events due.
///
/// `decide` of the core calls the same function again as its first step, so that a decision
/// taken outside the writer (the explorer, the conformance tests) keeps the rule. The second call
/// finds the same answer on the same state and costs two lookups in maps built once; the writer
/// keeps its own call so that the order of SPEC-0003, One writer and concurrency (the retry, then
/// the revision, then the decision) is visible here and does not depend on the internals of
/// `decide` (#50, decided by the orchestrator on 2026-12-20).
fn stale(state: &State, command: &Command) -> Option<Error> {
    revision::stale(
        state,
        command.name,
        command.issue,
        command.session.as_ref(),
        command.expected_revision.as_ref(),
    )
}

/// The decisions of the core that the writer asks under its lock, for one input.
pub trait Engine {
    /// The command, when the input is one: the writer checks its retry and its revision before
    /// it asks for its decision; `None` for a result or an observation.
    fn command(&self) -> Option<&Command>;

    /// The drafts of the events due at `at` (R28; `due_events` of SPEC-0002), which the writer
    /// appends before the input is decided.
    ///
    /// # Errors
    ///
    /// A failure of the engine.
    fn due(
        &self,
        state: &State,
        at: &Timestamp,
    ) -> Result<Vec<Map<String, Value>>, Box<ErrorReport>>;

    /// The decision of the input on `state` at `at`: the drafts of its events, without `seq`,
    /// `prev_hash` and `hash`, which the writer finishes and appends, and its refusal. A refused
    /// input appends only the events it records anyway, the cost of a stale result (SPEC-0002
    /// R21; #48, decided by the maintainer on 2026-12-21).
    fn decide(&self, state: &State, at: &Timestamp) -> Decision<Map<String, Value>>;
}

/// The settings of a writer.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// How long the writer waits for the lock before it fails with `ledger_locked`
    /// (`lock_timeout_seconds`).
    pub lock_timeout: Duration,
}

impl Default for Options {
    /// The wait for the lock of `lock_timeout_seconds` when `wayloop.toml` does not set it
    /// (SPEC-0003, Budgets).
    fn default() -> Self {
        Self {
            lock_timeout: Duration::from_secs(LOCK_TIMEOUT_SECONDS),
        }
    }
}

/// The first and the last event of one append.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Appended {
    /// The first event appended.
    pub first: Seq,
    /// The last event appended.
    pub last: Seq,
}

/// What a write did with its input.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The events of the input were appended and acknowledged.
    Appended(Appended),
    /// The input was decided with no event.
    Unchanged,
    /// The command was already recorded: nothing was appended, and these are its events (R52).
    Retried(Caused),
    /// The input was refused: nothing of it was appended.
    Refused(Box<ErrorReport>),
    /// The input was refused after the events it records anyway were appended and
    /// acknowledged: the cost of a stale result (SPEC-0002 R21).
    RefusedAfter {
        /// The events appended.
        appended: Appended,
        /// The refusal of the input.
        refusal: Box<ErrorReport>,
    },
}

/// The result of a write: what it did with its input, the events due it appended before, and
/// its warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// What the write did with its input.
    pub outcome: Outcome,
    /// The events due appended before the input (R28), when there were any.
    pub due: Option<Appended>,
    /// The warnings of the write, such as `ledger_torn_tail`.
    pub warnings: Vec<Error>,
}

/// What the creation of a ledger did, and its warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct Genesis {
    /// Whether the genesis event was written.
    pub created: Created,
    /// The warnings of the creation: `projection_not_current` when the storage refused the
    /// projection of the events written (R25).
    pub warnings: Vec<Error>,
}

/// Whether the genesis event was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Created {
    /// The first segment now holds the genesis event.
    Created,
    /// A segment exists already: nothing was written.
    Exists,
}

/// The one writer of a ledger.
#[derive(Debug)]
pub struct Writer<'s, S: Storage> {
    storage: S,
    loader: Loader<'s>,
    options: Options,
    /// The projection of the write in progress: whether the stored file was compared, whether it
    /// differed, and whether an event was appended (R25).
    projection: Projected,
}

/// What a write did with the projection `state.yaml` (R25).
#[derive(Debug, Default, Clone, Copy)]
struct Projected {
    /// The stored file was compared with the projection of the state before the first append.
    compared: bool,
    /// The stored file differed from that projection.
    differed: bool,
    /// At least one append of the write was flushed.
    flushed: bool,
}

impl<'s, S: Storage> Writer<'s, S> {
    /// The writer of the ledger in `storage`, whose events are checked against `schemas`; it
    /// reads the ledger at its first write.
    #[must_use]
    pub fn new(storage: S, schemas: &'s EventSchemas, options: Options) -> Self {
        Self {
            storage,
            loader: Loader::new(schemas),
            options,
            projection: Projected::default(),
        }
    }

    /// The ledger as far as the writer has read and written it.
    #[must_use]
    pub const fn loader(&self) -> &Loader<'s> {
        &self.loader
    }

    /// The storage of the writer.
    #[must_use]
    pub const fn storage(&self) -> &S {
        &self.storage
    }

    /// Writes the input that `engine` decides, at the time `now` given by the clock of the
    /// runtime, under the lock of the ledger.
    ///
    /// # Errors
    ///
    /// [`Failure::Refused`] with `ledger_locked` or `ledger_missing`; [`Failure::Stopped`] when the
    /// ledger is broken or unsupported, which refuses every append (R4, R22, R23);
    /// [`Failure::Storage`] when an operation fails, after which the events not flushed are not
    /// acknowledged. A rewrite of the projection that the storage refuses after the events were
    /// flushed is not a failure: the write succeeds with the warning `projection_not_current`,
    /// and the next append rebuilds the file, reporting `projection_mismatch` only when the
    /// stored file differs (R25, AC22; #528, decided by the maintainer on 2026-12-27). A write
    /// that fails after one of its appends was flushed still rewrites the projection (#528,
    /// decided by the orchestrator on 2026-12-27).
    pub fn write(&mut self, now: &Timestamp, engine: &dyn Engine) -> Result<Written, Failure> {
        // A command that finds no ledger is refused before it takes the lock, which would
        // create the folder of the ledger (R63); under the lock the loader checks again.
        if self.loader.segment().is_none() {
            let names = self
                .storage
                .list(layout::LEDGER)
                .map_err(Failure::storage(Operation::List, layout::LEDGER))?;
            if !names.iter().any(|name| layout::segment_seq(name).is_some()) {
                return Err(Failure::refused(missing()));
            }
        }
        let _lock = hold(&self.storage, self.options.lock_timeout)?;
        self.projection = Projected::default();
        let written = self.write_locked(now, engine);
        if !self.projection.flushed {
            return written;
        }
        let state = self.loader.loaded().state();
        match written {
            Ok(mut written) => {
                if self.projection.differed {
                    written.warnings.push(projection::mismatch());
                }
                if let Some(warning) = rewrite(&self.storage, state)? {
                    written.warnings.push(warning);
                }
                Ok(written)
            }
            // A failure after an append was flushed: the projection still follows the events
            // flushed (R25; #528, decided by the orchestrator on 2026-12-27, review of #544, S6).
            // The failure is what the write reports; a rewrite that fails as well leaves a file
            // that the next append rebuilds.
            Err(failure) => {
                drop(rewrite(&self.storage, state));
                Err(failure)
            }
        }
    }

    /// The write of [`Writer::write`] under the lock, but the projection.
    fn write_locked(&mut self, now: &Timestamp, engine: &dyn Engine) -> Result<Written, Failure> {
        let mut warnings = Vec::new();
        let torn = self.loader.catch_up(&self.storage)?;
        let loaded = self.loader.loaded();
        let last_time = loaded.chain().recorded_at();
        let lease = clock::lease_minutes(loaded.state());
        let at = match clock::recorded_at(last_time, now, lease) {
            Ok(at) => at,
            Err(error) => return Ok(refused(ErrorReport::single(*error), None, warnings)),
        };
        match torn {
            Some(torn) => self.repair(&torn, &at, &mut warnings)?,
            None => self.pending_repair(&at, &mut warnings)?,
        }
        let due = match engine.due(self.loader.loaded().state(), &at) {
            Ok(drafts) if drafts.is_empty() => None,
            Ok(drafts) => match self.append(drafts)? {
                Ok(appended) => Some(appended),
                Err(report) => return Ok(refused(*report, None, warnings)),
            },
            Err(report) => return Ok(refused(*report, None, warnings)),
        };
        let state = self.loader.loaded().state();
        if let Some(command) = engine.command() {
            if let Some(caused) = retry::recorded(
                state,
                command.name,
                command.session.as_ref(),
                &command.input_hash,
            ) {
                return Ok(Written {
                    outcome: Outcome::Retried(caused),
                    due,
                    warnings,
                });
            }
            if let Some(stale) = stale(state, command) {
                return Ok(refused(ErrorReport::single(stale), due, warnings));
            }
        }
        let decision = engine.decide(state, &at);
        let outcome = match (decision.events.is_empty(), decision.refusal) {
            (true, None) => Outcome::Unchanged,
            (true, Some(refusal)) => Outcome::Refused(refusal),
            // An append the core refuses (a line it cannot finish) appends nothing, so its
            // refusal takes precedence over the refusal of the input: nothing of the input was
            // recorded, and the report says why.
            (false, refusal) => match (self.append(decision.events)?, refusal) {
                (Ok(appended), None) => Outcome::Appended(appended),
                (Ok(appended), Some(refusal)) => Outcome::RefusedAfter { appended, refusal },
                (Err(report), _) => Outcome::Refused(report),
            },
        };
        Ok(Written {
            outcome,
            due,
            warnings,
        })
    }

    /// Finishes `drafts` after the last event, checks their lines as a reader will, appends
    /// them to the last segment, flushes it, and folds them (R1, R18, R59). The refusal of the
    /// core when a draft cannot be finished; nothing is then appended.
    fn append(
        &mut self,
        drafts: Vec<Map<String, Value>>,
    ) -> Result<Result<Appended, Box<ErrorReport>>, Failure> {
        let chain = self.loader.loaded().chain();
        let limit = chain
            .line_limit()
            .and_then(NonZeroU64::new)
            .map(ByteLimit::new)
            .ok_or_else(|| {
                Failure::refused(Error::internal(
                    "The ledger has no genesis event to append after.",
                ))
            })?;
        let finished = match finish(drafts, chain.last(), limit) {
            Ok(finished) => finished,
            Err(report) => return Ok(Err(report)),
        };
        let (Some(first), Some(last)) = (finished.first(), finished.last()) else {
            return Err(Failure::refused(Error::internal("An append of no event.")));
        };
        let appended = Appended {
            first: first.last().seq,
            last: last.last().seq,
        };
        let lines: String = finished.iter().map(Finished::line).collect();
        // The lines are checked as a reader will read them before they are written, so that an
        // event its contract refuses never enters the ledger; once flushed they are adopted
        // without being verified again.
        let (segment, checked) = self.loader.check(lines.as_bytes())?;
        if !self.projection.compared {
            self.projection.differed = self.stored_differs()?;
            self.projection.compared = true;
        }
        self.storage
            .append(&segment, lines.as_bytes())
            .map_err(Failure::storage(Operation::Append, &segment))?;
        self.storage
            .flush(&segment)
            .map_err(Failure::storage(Operation::Flush, &segment))?;
        self.projection.flushed = true;
        self.loader.appended(lines.as_bytes(), checked);
        Ok(Ok(appended))
    }

    /// Whether the stored projection differs from the projection of the state read so far, the
    /// state that the writer which appended last projected (R25). The file is read up to one
    /// byte past the projection, so a file that grew is never read whole; a missing file differs
    /// from nothing and is written again without a warning (#528, decided by the maintainer on
    /// 2026-12-27); a path that is not a regular file, or a symbolic link on Unix, differs and
    /// is replaced by the rename.
    fn stored_differs(&self) -> Result<bool, Failure> {
        let expected = projected(self.loader.loaded().state())?;
        let limit = u64::try_from(expected.len())
            .unwrap_or(u64::MAX)
            .saturating_add(1);
        match self.storage.read_derived(layout::PROJECTION, limit) {
            Ok(stored) => Ok(stored != expected),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) if crate::regular::not_regular(&error) => Ok(true),
            Err(error) => Err(Failure::storage(Operation::Read, layout::PROJECTION)(error)),
        }
    }

    /// Repairs the torn tail `torn` at `at` (R20), in this order, each step flushed before the
    /// next: its bytes to the quarantine, the segment cut before it, and `torn_tail_discarded`
    /// appended; a crash at any point leaves the torn line or its quarantined copy.
    fn repair(
        &mut self,
        torn: &Torn,
        at: &Timestamp,
        warnings: &mut Vec<Error>,
    ) -> Result<(), Failure> {
        let fix = repair(&torn.tail, &torn.bytes, at).map_err(Failure::Refused)?;
        write_new(&self.storage, &fix.file, &torn.bytes)?;
        self.storage
            .flush_folder(layout::QUARANTINE)
            .map_err(Failure::storage(Operation::Flush, layout::QUARANTINE))?;
        self.storage
            .truncate(&torn.segment, torn.offset)
            .map_err(Failure::storage(Operation::Truncate, &torn.segment))?;
        self.storage
            .flush(&torn.segment)
            .map_err(Failure::storage(Operation::Flush, &torn.segment))?;
        self.record(fix.draft, fix.warning, warnings)
    }

    /// Records the repair of a torn tail that a crash interrupted after the segment was cut and
    /// before its event was appended: a file `torn-<seq>-<sha256>.bin` of the quarantine named
    /// by the `seq` of the next event and by the hash of its bytes (R20, AC65).
    fn pending_repair(&mut self, at: &Timestamp, warnings: &mut Vec<Error>) -> Result<(), Failure> {
        let Some(next) = self.loader.loaded().next_seq() else {
            return Ok(());
        };
        let names = self
            .storage
            .list(layout::QUARANTINE)
            .map_err(Failure::storage(Operation::List, layout::QUARANTINE))?;
        let Some(name) = names
            .into_iter()
            .find(|name| layout::torn_of(name).is_some_and(|(seq, _)| seq == next))
        else {
            return Ok(());
        };
        let file = format!("{}/{name}", layout::QUARANTINE);
        let bytes = self
            .storage
            .read(&file, 0)
            .map_err(Failure::storage(Operation::Read, &file))?;
        let tail = TornTail {
            line: self.loader.line(),
            offset: 0,
            seq: next,
        };
        let fix = repair(&tail, &bytes, at).map_err(Failure::Refused)?;
        // A file whose bytes do not match its name is not the copy of a torn tail.
        if fix.file != file {
            return Ok(());
        }
        self.record(fix.draft, fix.warning, warnings)
    }

    /// Appends the `torn_tail_discarded` of a repair and keeps its warning.
    fn record(
        &mut self,
        draft: Map<String, Value>,
        warning: Error,
        warnings: &mut Vec<Error>,
    ) -> Result<(), Failure> {
        self.append(vec![draft])?.map_err(Failure::Refused)?;
        warnings.push(warning);
        Ok(())
    }
}

/// Writes the events of `genesis`, drafts without `seq`, `prev_hash` and `hash` whose first is
/// the genesis event, as the first segment of the ledger in `storage`, under its lock (R57, R63):
/// to a temporary file, flushed and renamed to the first segment, so that neither a torn genesis
/// nor a ledger with the genesis event and without the configuration that `wayloop init`
/// records with it (SPEC-0002 R53) ever exists; then the projection `state.yaml` of those events
/// (R25). Nothing is written when a segment exists.
///
/// # Errors
///
/// [`Failure::Refused`] with `ledger_locked`, or with the refusal of an event;
/// [`Failure::Storage`] when an operation fails before the segment is in place, after which no
/// segment exists. A projection the storage refuses afterwards is the warning
/// `projection_not_current` of a ledger created.
pub fn create<S: Storage>(
    storage: &S,
    schemas: &EventSchemas,
    genesis: Vec<Map<String, Value>>,
    lock_timeout: Duration,
) -> Result<Genesis, Failure> {
    let _lock = hold(storage, lock_timeout)?;
    let names = storage
        .list(layout::LEDGER)
        .map_err(Failure::storage(Operation::List, layout::LEDGER))?;
    if names.iter().any(|name| layout::segment_seq(name).is_some()) {
        return Ok(Genesis {
            created: Created::Exists,
            warnings: Vec::new(),
        });
    }
    // The events of the genesis are measured against the least line limit of any ledger, which
    // the genesis event records; the limit given here is not read for them
    // (`wayloop_core::ledger::line_limit`).
    let finished = finish(genesis, None, LINE_LIMIT).map_err(Failure::Refused)?;
    let line: String = finished.iter().map(Finished::line).collect();
    let target = layout::segment(Seq::new(0));
    let mut chain = Chain::new(schemas);
    chain
        .segment(&layout::common_dir_path(&target), line.as_bytes(), true)
        .map_err(|stopped| Failure::refused(stopped.drafted()))?;
    replace(storage, &target, line.as_bytes())?;
    let loader = super::loader::load(storage, schemas)?;
    let warnings = rewrite(storage, loader.loaded().state())?
        .into_iter()
        .collect();
    Ok(Genesis {
        created: Created::Created,
        warnings,
    })
}

/// Rewrites the projection `state.yaml` from `state`, after its events were flushed (R25): the
/// warning `projection_not_current` when the storage refuses an operation, since the events are
/// recorded and the next append writes the file again (#528, decided by the maintainer on
/// 2026-12-27).
///
/// # Errors
///
/// [`Failure::Refused`] with a failure of the engine when the state has no projection.
fn rewrite<S: Storage>(storage: &S, state: &State) -> Result<Option<Error>, Failure> {
    match replace(storage, layout::PROJECTION, &projected(state)?) {
        Ok(()) => Ok(None),
        Err(Failure::Storage {
            operation,
            path,
            error,
        }) => {
            // Only the flush of the folder follows the rename: the file then holds the new
            // projection (#528, wording corrected after review on 2026-12-27).
            let renamed =
                operation == Operation::Flush && path != layout::temporary(layout::PROJECTION);
            Ok(Some(projection::not_current(
                operation.id(),
                &path,
                &error.to_string(),
                renamed,
            )))
        }
        Err(other) => Err(other),
    }
}

/// The bytes of the projection `state.yaml` of `state`, a state folded from at least the genesis
/// event (R25).
fn projected(state: &State) -> Result<Vec<u8>, Failure> {
    projection::text(state)
        .map_err(Failure::Refused)?
        .map(String::into_bytes)
        .ok_or_else(|| Failure::refused(Error::internal("A projection before the genesis event.")))
}

/// Writes `bytes` as the derived file `path` (section Storage): to a temporary file in the same
/// folder, flushed and renamed over `path`, so that a reader sees the old file or the new one.
///
/// # Errors
///
/// [`Failure::Storage`] when an operation fails; `path` is then unchanged.
pub fn replace<S: Storage>(storage: &S, path: &str, bytes: &[u8]) -> Result<(), Failure> {
    let temporary = layout::temporary(path);
    write_new(storage, &temporary, bytes)?;
    storage
        .rename(&temporary, path)
        .map_err(Failure::storage(Operation::Rename, path))?;
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    storage
        .flush_folder(folder)
        .map_err(Failure::storage(Operation::Flush, folder))
}

/// Writes `bytes` as the file `path`, created or emptied first, and flushes it; each operation
/// runs only when the one before it succeeded.
fn write_new<S: Storage>(storage: &S, path: &str, bytes: &[u8]) -> Result<(), Failure> {
    storage
        .create(path)
        .map_err(Failure::storage(Operation::Create, path))?;
    storage
        .append(path, bytes)
        .map_err(Failure::storage(Operation::Append, path))?;
    storage
        .flush(path)
        .map_err(Failure::storage(Operation::Flush, path))
}

/// The lock of the ledger in `storage`, waited for at most `timeout` (R18).
fn hold<S: Storage>(storage: &S, timeout: Duration) -> Result<S::Lock, Failure> {
    storage
        .lock(layout::LOCK, timeout)
        .map_err(Failure::storage(Operation::Lock, layout::LOCK))?
        .ok_or_else(|| Failure::refused(locked(whole_seconds(timeout))))
}

/// `timeout` in whole seconds, a fraction of a second rounded up, as `ledger_locked` names it.
fn whole_seconds(timeout: Duration) -> u64 {
    timeout
        .as_secs()
        .saturating_add(u64::from(timeout.subsec_nanos() > 0))
}

/// The write whose input is refused with `report`.
fn refused(report: ErrorReport, due: Option<Appended>, warnings: Vec<Error>) -> Written {
    Written {
        outcome: Outcome::Refused(Box::new(report)),
        due,
        warnings,
    }
}
