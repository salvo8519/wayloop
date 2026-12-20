//! The ledger as the writer knows it (SPEC-0003 R18, R20; section One writer and concurrency):
//! the chain verified so far and the state folded from it, extended with the lines appended
//! since, by any process, and the repair of a torn tail.
//!
//! The runtime reads the bytes and gives them here; the core verifies each line with
//! [`Chain`], reads its event and applies it to the state, so that the state of the writer is
//! always the fold of the verified events and nothing else (SPEC-0002 R1, R2). Each line is
//! parsed once and the work is linear in the size of what is given.

use core::num::NonZeroU64;

use serde_json::{Map, Value};

use wayloop_schemas::event::kinds::TornTailDiscarded;
use wayloop_schemas::event::values::ByteCount;
use wayloop_schemas::event::{Event, EventPayload, Payload, Seq};
use wayloop_schemas::hash::Sha256;
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{CommonDirPath, Line, SchemaVersion};

use super::encode::genesis_prev_hash;
use super::layout;
use super::verify::{Chain, EventSchemas, Stopped, TornTail};
use super::{LEDGER_TORN_TAIL, member};
use crate::sha256::sha256;
use crate::state::config::engine_actor;
use crate::state::model::State;
use crate::{Error, ErrorReport, Pointer, Reason};

/// The verified chain of a ledger and the state folded from its events.
#[derive(Debug, Clone)]
pub struct Loaded<'s> {
    chain: Chain<'s>,
    state: State,
    failed: Option<Box<Stopped>>,
}

impl<'s> Loaded<'s> {
    /// A ledger of which nothing is read yet, whose events are checked against `schemas`.
    #[must_use]
    pub fn new(schemas: &'s EventSchemas) -> Self {
        Self {
            chain: Chain::new(schemas),
            state: State::default(),
            failed: None,
        }
    }

    /// The chain as far as it is verified.
    #[must_use]
    pub const fn chain(&self) -> &Chain<'s> {
        &self.chain
    }

    /// The state folded from every verified event.
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }

    /// The `seq` of the next event: 0 for the genesis event.
    #[must_use]
    pub fn next_seq(&self) -> Option<Seq> {
        match self.chain.last() {
            None => Some(Seq::new(0)),
            Some(last) => last.next_seq(),
        }
    }

    /// Verifies `bytes`, the part of the segment `segment` after the lines already read, whose
    /// first line is the line `first` of the segment, and folds each verified event into the
    /// state; `last` tells whether the segment is the last one, whose last line may be torn.
    ///
    /// # Errors
    ///
    /// The [`Stopped`] of the first line that fails (R4, R8, R22, R23, R57 to R60), which every
    /// later call returns again, with the same report and integrity.
    pub fn segment(
        &mut self,
        segment: &CommonDirPath,
        bytes: &[u8],
        last: bool,
        first: Line,
    ) -> Result<Option<TornTail>, Box<Stopped>> {
        if let Some(failed) = &self.failed {
            return Err(failed.clone());
        }
        let mut unread: Option<String> = None;
        let state = &mut self.state;
        let outcome = self
            .chain
            .segment_from(segment, bytes, last, first, &mut |event| {
                if unread.is_some() {
                    return;
                }
                match EventPayload::read(event) {
                    Ok(event) => state.apply(&event),
                    Err(error) => unread = Some(error.to_string()),
                }
            });
        let outcome = match unread {
            Some(error) => Err(Stopped::internal(&format!(
                "A verified event cannot be read into its type: {error}."
            ))),
            None => outcome,
        };
        // The first stop is kept and given again: the chain, once stopped, answers a later call
        // with a failure of the engine, while the writer that reads again must report the line
        // that broke the ledger and its integrity at every write.
        if let Err(stopped) = &outcome {
            self.failed = Some(stopped.clone());
        }
        outcome
    }

    /// Checks `bytes`, whole lines about to be appended to the segment `segment` from its line
    /// `first`, as a reader will read them, without changing the ledger: the chain after them and
    /// their events, which [`Loaded::adopt`] makes part of the ledger once they are written and
    /// flushed. Each line is verified and read once, here (R1, R59).
    ///
    /// # Errors
    ///
    /// The [`Stopped`] of the first line that fails, or a failure of the engine for a line
    /// without its line feed or an event that cannot be read into its type.
    pub fn check(
        &self,
        segment: &CommonDirPath,
        bytes: &[u8],
        first: Line,
    ) -> Result<Checked<'s>, Box<Stopped>> {
        if let Some(failed) = &self.failed {
            return Err(failed.clone());
        }
        let mut chain = self.chain.clone();
        let mut events = Vec::new();
        let mut unread: Option<String> = None;
        let torn =
            chain.segment_from(
                segment,
                bytes,
                true,
                first,
                &mut |event| match EventPayload::read(event) {
                    Ok(event) => events.push(event),
                    Err(error) => unread = unread.take().or(Some(error.to_string())),
                },
            )?;
        if let Some(error) = unread {
            return Err(Stopped::internal(&format!(
                "A verified event cannot be read into its type: {error}."
            )));
        }
        if torn.is_some() {
            return Err(Stopped::internal("A line to append has no line feed."));
        }
        Ok(Checked { chain, events })
    }

    /// Makes the lines of `checked`, now written and flushed, part of the ledger: their chain,
    /// and their events folded into the state, without verifying them again.
    pub fn adopt(&mut self, checked: Checked<'s>) {
        self.chain = checked.chain;
        for event in &checked.events {
            self.state.apply(event);
        }
    }
}

/// Lines checked by [`Loaded::check`] before they are appended: the chain after them and their
/// events.
#[derive(Debug, Clone)]
pub struct Checked<'s> {
    chain: Chain<'s>,
    events: Vec<Event<EventPayload>>,
}

/// The repair of a torn tail (R20): the file of the quarantine that keeps its bytes, the draft
/// of the `torn_tail_discarded` that records it, and the warning to report.
#[derive(Debug, Clone, PartialEq)]
pub struct Repair {
    /// The path of the file of the quarantine, relative to [`layout::ROOT`].
    pub file: String,
    /// The draft of the event, without `seq`, `prev_hash` and `hash`.
    pub draft: Map<String, Value>,
    /// The warning `ledger_torn_tail`.
    pub warning: Error,
}

/// The repair of the torn tail `torn`, whose bytes are `bytes`, recorded at `at` (R20): the
/// bytes go to `quarantine/torn-<seq>-<sha256>.bin`, named by the `seq` the line would have had,
/// and a `torn_tail_discarded` records their size, their hash and that file.
///
/// # Errors
///
/// A failure of the engine when the event cannot be written.
pub fn repair(torn: &TornTail, bytes: &[u8], at: &Timestamp) -> Result<Repair, Box<ErrorReport>> {
    let sha = Sha256::from_digest(&sha256(bytes));
    let file = layout::torn(torn.seq, &sha);
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let payload = TornTailDiscarded {
        bytes: ByteCount::new(size),
        sha256: sha,
        file: layout::common_dir_path(&file),
    };
    let draft = draft_of(&payload, at)?;
    let message = format!(
        "The last line of the ledger, {size} bytes, had no line feed: a write was interrupted. \
         Its bytes are kept in {} and the ledger goes on from the line before it.",
        layout::common_dir_path(&file).as_str()
    );
    let warning = Error::new(LEDGER_TORN_TAIL, message, Pointer::root(), Reason::Syntax);
    Ok(Repair {
        file,
        draft,
        warning,
    })
}

/// The draft of an event of the engine of `payload`, of no session, no issue and no cause,
/// recorded at `at`, without the members that finishing writes.
fn draft_of<P: Payload + serde::Serialize>(
    payload: &P,
    at: &Timestamp,
) -> Result<Map<String, Value>, Box<ErrorReport>> {
    let version = NonZeroU64::from(P::CONTRACT.version);
    let event = Event {
        seq: Seq::new(0),
        kind: P::KIND,
        schema_version: SchemaVersion::new(version),
        recorded_at: at.clone(),
        actor: engine_actor(),
        session: None,
        issue: None,
        cause: None,
        payload,
        prev_hash: genesis_prev_hash(),
        hash: genesis_prev_hash(),
    };
    match serde_json::to_value(event) {
        Ok(Value::Object(mut members)) => {
            for name in [member::SEQ, member::PREV_HASH, member::HASH] {
                members.remove(name);
            }
            Ok(members)
        }
        Ok(_) | Err(_) => Err(Box::new(ErrorReport::single(Error::internal(format!(
            "The engine cannot write an event of the kind {}.",
            P::KIND.id()
        ))))),
    }
}

#[cfg(test)]
mod tests;
