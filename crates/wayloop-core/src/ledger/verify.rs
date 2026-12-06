//! Verification of the lines of a ledger (SPEC-0003, Hashing rule and Integrity; R4, R8, R22,
//! R23, R57 to R60).
//!
//! The lines are checked in the order of the hashing rule, and verification stops at the first
//! line that fails, with every error of that line: (1) a line ends with a line feed, and the
//! last line of the last segment without one is a torn tail, ignored; (2) its size is within the
//! line limit, checked before it is parsed; (3) it is UTF-8, parses as JSON, holds only numbers
//! whose value is an integer and equals its canonical form; (4) its `hash` is correct; (5) its
//! `seq` is one more than the previous, and the first event is the only genesis event; (6) its
//! `prev_hash` is the `hash` of the previous line; (7) its `recorded_at` is not earlier than that
//! of the previous line; (8) its kind and version are known, and it validates against the
//! schema of its kind and reads into its type. The genesis event gives the format of the
//! ledger, which the engine must know (R23), and its line limit, which every later line keeps.
//!
//! Each line is read once, the search for its line feed is bounded by the line limit, and the
//! schemas of the kinds are loaded once into [`EventSchemas`] and shared, so the work is linear
//! in the size of the ledger. Earlier versions of a kind and their migration (R8) come with the
//! first kind at version 2; every kind this engine registers is at version 1.

use core::convert::Infallible;
use core::num::NonZeroU64;

use serde_json::{Map, Value};

use wayloop_schemas::contract::{ContractFile, EVENTS};
use wayloop_schemas::event::kinds::{
    Canonicalization, HashAlgorithm, LINE_LIMIT_MIN_BYTES, LedgerCreated, MinEngineVersionRaised,
};
use wayloop_schemas::event::{Payload, Seq, refusal_reason};
use wayloop_schemas::hash::{Revision, Sha256};
use wayloop_schemas::number::integer;
use wayloop_schemas::state::Integrity;
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{CommonDirPath, EngineVersion, Line};
use wayloop_schemas::{FoundCode, KeptErrors, MinimumEngineVersion};

use super::encode::{Last, event_hash, genesis_prev_hash, refused_numbers};
use super::{
    BROKEN_CHAIN, BrokenLine, EVENT_KIND_UNKNOWN, EVENT_SCHEMA, EVENT_VERSION_UNKNOWN,
    FORMAT_VERSION, LEDGER_CHAIN_BROKEN, LEDGER_FORMAT_UNKNOWN, LEDGER_GENESIS,
    LEDGER_HASH_MISMATCH, LEDGER_LINE_MALFORMED, LEDGER_SEQUENCE_GAP, LEDGER_TIME_ORDER,
    line_limit, member,
};
use crate::canonical::canonical_json;
use crate::schema::{Schema, contract_schema};
use crate::{Error, ErrorReport, Pointer, Reason, Source};

/// The schema of every kind this engine registers, loaded once, in the order of the contracts of
/// the events, with the file that reads a document back into its type. It is built once and
/// shared by every [`Chain`].
#[derive(Debug, Clone)]
pub struct EventSchemas {
    schemas: Vec<(Schema, ContractFile)>,
}

impl EventSchemas {
    /// Loads the schema of the current version of every registered kind.
    ///
    /// # Errors
    ///
    /// A failure of the engine when a contract has no file or its schema does not load.
    pub fn load() -> Result<Self, Box<Error>> {
        let schemas = EVENTS
            .iter()
            .map(|contract| {
                let failed = |why: String| {
                    Box::new(Error::internal(format!(
                        "The schema of the event kind {} cannot be loaded: {why}.",
                        contract.name
                    )))
                };
                let file = *contract
                    .files
                    .first()
                    .ok_or_else(|| failed("it has no file".to_owned()))?;
                let schema = contract_schema(file.registered, file.direction)
                    .map_err(|fault| failed(fault.to_string()))?;
                let schema = Schema::load(&schema).map_err(|fault| failed(fault.to_string()))?;
                Ok((schema, file))
            })
            .collect::<Result<_, Box<Error>>>()?;
        Ok(Self { schemas })
    }
}

/// The last line of the last segment, written without its line feed: a torn tail, which every
/// reader ignores and only the writer repairs (SPEC-0003 R20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TornTail {
    /// The line of the torn tail in its segment, from 1.
    pub line: Line,
    /// The offset of its first byte in the segment, where the writer truncates it.
    pub offset: usize,
    /// The `seq` the line would have had, which names its file in the quarantine.
    pub seq: Seq,
}

/// Why verification stopped: the errors of the first line that failed, and the integrity of
/// the ledger they give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    report: ErrorReport,
    integrity: Integrity,
}

impl Stopped {
    /// The stop for `report`: `broken` when one of its errors has a code of [`BROKEN_CHAIN`],
    /// `unsupported` otherwise.
    fn new(report: ErrorReport) -> Box<Self> {
        let broken = report
            .errors()
            .any(|error| BROKEN_CHAIN.iter().any(|code| code.code() == error.code()));
        let integrity = if broken {
            Integrity::Broken
        } else {
            Integrity::Unsupported
        };
        Box::new(Self { report, integrity })
    }

    /// Every error of the line that failed, in the order of the checks.
    #[must_use]
    pub const fn report(&self) -> &ErrorReport {
        &self.report
    }

    /// The integrity of the ledger: `broken` when an error of the line has the effect "Broken
    /// chain" of the table Integrity of SPEC-0003 (R4), which a person recovers (R34);
    /// `unsupported` when loading stopped on a kind, a version or a format the engine does not
    /// know, or on an event that breaks its contract (R8, R22, R23), which a newer engine reads
    /// (#441, decided by the maintainer on 2026-12-06, review of #442). Every append is refused
    /// in both cases ([`Chain::refuses_appends`]).
    #[must_use]
    pub const fn integrity(&self) -> Integrity {
        self.integrity
    }
}

/// The format of a ledger, read from its genesis event (SPEC-0003 R23).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LedgerFormat {
    /// The most bytes of a line, its final line feed included.
    line_limit: u64,
}

/// The chain of a ledger as far as it is verified: its format, its last valid event and the
/// minimum engine version it records. Its segments are given in order with
/// [`Chain::segment`], so that the `seq` and the chain continue from one segment to the next.
#[derive(Debug, Clone)]
pub struct Chain<'s> {
    schemas: &'s EventSchemas,
    format: Option<LedgerFormat>,
    last: Option<Last>,
    recorded_at: Option<Timestamp>,
    min_engine_version: Option<EngineVersion>,
    stopped: Option<Integrity>,
}

/// The place of a line: its segment and its line in it, from 1.
struct Place<'a> {
    segment: &'a CommonDirPath,
    line: Line,
}

impl Place<'_> {
    /// The `source` of an error of the line (SPEC-0003, Contracts of the ledger).
    fn source(&self) -> Source {
        Source::Ledger {
            ledger: self.segment.clone(),
            line: self.line,
        }
    }
}

/// A parsed line, with what the checks of steps (4) to (8) read from it, read once.
struct Parsed<'a> {
    event: &'a Value,
    members: &'a Map<String, Value>,
    recorded_at: Option<Timestamp>,
}

impl<'s> Chain<'s> {
    /// A chain with no event verified yet, whose events are checked against `schemas`: its
    /// first line must be the genesis event.
    #[must_use]
    pub const fn new(schemas: &'s EventSchemas) -> Self {
        Self {
            schemas,
            format: None,
            last: None,
            recorded_at: None,
            min_engine_version: None,
            stopped: None,
        }
    }

    /// The last valid event: its `seq` and its `hash`, the revision of the ledger; `None` while
    /// no event is valid.
    #[must_use]
    pub const fn last(&self) -> Option<&Last> {
        self.last.as_ref()
    }

    /// The minimum engine version the ledger records: that of the last
    /// `min_engine_version_raised`, or of the genesis event when there is none (SPEC-0003 R22);
    /// `None` before the genesis event.
    #[must_use]
    pub const fn min_engine_version(&self) -> Option<&EngineVersion> {
        self.min_engine_version.as_ref()
    }

    /// Whether every append is refused: verification stopped at a line, whatever its code
    /// (SPEC-0003 R4, R8, R22, R23).
    #[must_use]
    pub const fn refuses_appends(&self) -> bool {
        self.stopped.is_some()
    }

    /// Verifies `bytes`, the segment at `segment`, after the segments already verified; `last`
    /// tells whether it is the last segment of the ledger, whose last line may be a torn tail.
    ///
    /// # Errors
    ///
    /// The [`Stopped`] of the first line that fails, with every error of that line and its
    /// `source` `{ledger, line}`; the chain then refuses appends, and a later call stops at once
    /// with a failure of the engine.
    pub fn segment(
        &mut self,
        segment: &CommonDirPath,
        bytes: &[u8],
        last: bool,
    ) -> Result<Option<TornTail>, Box<Stopped>> {
        if let Some(integrity) = self.stopped {
            return Err(Box::new(Stopped {
                report: ErrorReport::single(Error::internal(
                    "The verification of the ledger stopped at an earlier line.",
                )),
                integrity,
            }));
        }
        let outcome = self.lines(segment, bytes, last);
        self.stopped = outcome.as_ref().err().map(|stopped| stopped.integrity);
        outcome
    }

    /// The lines of a segment, in order. The search for the line feed of a line looks at no
    /// more bytes than the line limit: a line feed further on would end a line over the limit.
    fn lines(
        &mut self,
        segment: &CommonDirPath,
        bytes: &[u8],
        last: bool,
    ) -> Result<Option<TornTail>, Box<Stopped>> {
        let mut offset = 0;
        let mut number = NonZeroU64::MIN;
        while offset < bytes.len() {
            let rest = bytes.get(offset..).unwrap_or_default();
            let place = Place {
                segment,
                line: Line::new(number),
            };
            // (1) and (2): the line feed, within the line limit, before the line is parsed.
            let limit = line_limit(self.format.map(|format| format.line_limit));
            let window = usize::try_from(limit).unwrap_or(usize::MAX);
            let searched = rest.get(..window).unwrap_or(rest);
            let Some(end) = searched.iter().position(|byte| *byte == b'\n') else {
                if rest.len() >= window {
                    let message = format!(
                        "The line takes more than the line limit of {limit} bytes, its line \
                         feed included; it is not read."
                    );
                    return Err(self.malformed(&place, &message, Reason::Length, None));
                }
                if last {
                    return Ok(Some(TornTail {
                        line: place.line,
                        offset,
                        seq: self.next_seq(),
                    }));
                }
                let message = "The line ends without a line feed, and it is not the last line \
                               of the last segment.";
                return Err(self.malformed(&place, message, Reason::Syntax, None));
            };
            self.line(&place, searched.get(..end).unwrap_or_default())?;
            offset = offset.saturating_add(end).saturating_add(1);
            number = number.saturating_add(1);
        }
        Ok(None)
    }

    /// The `seq` of the next event: one more than the last valid one, 0 for the genesis event.
    fn next_seq(&self) -> Seq {
        self.last
            .as_ref()
            .map_or(Seq::new(0), |last| last.next_seq().unwrap_or(last.seq))
    }

    /// The revision of the last valid event, the third member of the `found` of a broken line.
    fn revision(&self) -> Option<Revision> {
        self.last.as_ref().map(Last::revision)
    }

    /// The stop for one error of [`LEDGER_LINE_MALFORMED`] at the root of the line at `place`.
    fn malformed(
        &self,
        place: &Place<'_>,
        message: &str,
        reason: Reason,
        event: Option<&Value>,
    ) -> Box<Stopped> {
        let error = self.broken_error(
            &LEDGER_LINE_MALFORMED,
            message,
            Pointer::root(),
            reason,
            event,
        );
        Stopped::new(ErrorReport::single(error.with_location(place.source())))
    }

    /// An error of a code of a broken chain, with its `found`: the scalar of `event` at
    /// `pointer`, the `seq` of `event` and the revision of the last valid event.
    fn broken_error(
        &self,
        code: &FoundCode<BrokenLine>,
        message: &str,
        pointer: Pointer,
        reason: Reason,
        event: Option<&Value>,
    ) -> Error {
        let value = event.and_then(|event| event.pointer(pointer.as_str()));
        let seq = event
            .and_then(|event| event.get(member::SEQ))
            .and_then(Value::as_u64)
            .map(Seq::new);
        let found = BrokenLine::new(value, seq, self.revision());
        code.error(message, pointer, reason, &found)
    }

    /// Verifies one line, `text` without its line feed and within the line limit, and makes
    /// its event the last valid one.
    fn line(&mut self, place: &Place<'_>, text: &[u8]) -> Result<(), Box<Stopped>> {
        // (3) UTF-8, JSON, integers and the canonical form.
        let event: Value = match serde_json::from_slice(text) {
            Ok(event) => event,
            Err(error) => {
                let message = format!("The line is not UTF-8 JSON: {error}.");
                return Err(self.malformed(place, &message, Reason::Syntax, None));
            }
        };
        // A number whose value is not an integer, every one of them, in a list of its own; an
        // integer beyond the safe range is refused by the schema of step (8).
        let mut fractions = KeptErrors::default();
        refused_numbers(&event, |pointer, reason, _| {
            if reason == Reason::Type {
                let Ok(()) = fractions.push_with(|| {
                    let error = self.broken_error(
                        &LEDGER_LINE_MALFORMED,
                        "The line holds a number whose value is not an integer.",
                        pointer.clone(),
                        Reason::Type,
                        Some(&event),
                    );
                    Ok::<_, Infallible>(error.with_location(place.source()))
                });
            }
        });
        if let Some(report) = fractions.into_report() {
            return Err(Stopped::new(report));
        }
        let Some(members) = event.as_object() else {
            let message = "The line does not hold an event, a JSON object.";
            return Err(self.malformed(place, message, Reason::Syntax, None));
        };
        if canonical_json(&event).as_bytes() != text {
            let message = "The line is not the canonical JSON of its event (RFC 8785).";
            return Err(self.malformed(place, message, Reason::Syntax, Some(&event)));
        }
        // (4) to (8): every error of the line, in the order of the hashing rule.
        let parsed = Parsed {
            event: &event,
            members,
            recorded_at: text_of(members, member::RECORDED_AT).and_then(Timestamp::parse),
        };
        let hash = event_hash(members);
        let mut errors = KeptErrors::default();
        let (format, schema_errors) = {
            let mut push = |error: Error| errors.push(error.with_location(place.source()));
            self.check_hash(&mut push, &parsed, &hash);
            self.check_seq(&mut push, &parsed);
            let genesis = self.check_genesis(&mut push, &parsed);
            self.check_prev_hash(&mut push, &parsed);
            self.check_time(&mut push, &parsed);
            let format = if genesis {
                genesis_format(members).map_err(|error| push(*error)).ok()
            } else {
                None
            };
            // The minimum a genesis event records is its own (R22).
            let own = payload_text(members, member::MIN_ENGINE_VERSION).map(EngineVersion::new);
            let minimum = if genesis {
                own.as_ref()
            } else {
                self.min_engine_version.as_ref()
            };
            (format, self.check_kind(&mut push, &parsed, minimum))
        };
        let (kept, counted) = schema_errors.into_parts();
        for error in kept {
            errors.push(error.with_location(place.source()));
        }
        let counted_all = errors.omit(counted);
        debug_assert!(counted_all, "the errors counted follow a full list");
        if let Some(report) = errors.into_report() {
            return Err(Stopped::new(report));
        }
        self.keep(&parsed, format, hash);
        Ok(())
    }

    /// Step (4): the stored `hash` is the hash of the event, `hash` (R58).
    fn check_hash(&self, push: &mut impl FnMut(Error), parsed: &Parsed<'_>, hash: &Sha256) {
        if text_of(parsed.members, member::HASH) != Some(hash.as_str()) {
            push(
                self.broken_error(
                    &LEDGER_HASH_MISMATCH,
                    "The stored hash is not the hash of the event.",
                    Pointer::root().join(member::HASH),
                    Reason::Conflict,
                    Some(parsed.event),
                )
                .with_expected([hash.as_str()]),
            );
        }
    }

    /// Step (5) for `seq`: one more than that of the previous event, 0 for the first (R60).
    fn check_seq(&self, push: &mut impl FnMut(Error), parsed: &Parsed<'_>) {
        let seq = self.next_seq();
        if parsed.members.get(member::SEQ).and_then(Value::as_u64) != Some(seq.get()) {
            push(
                self.broken_error(
                    &LEDGER_SEQUENCE_GAP,
                    "The sequence number is not one more than that of the previous event.",
                    Pointer::root().join(member::SEQ),
                    Reason::Range,
                    Some(parsed.event),
                )
                .with_expected([seq.get()]),
            );
        }
    }

    /// Step (5) for the genesis event (R57): the first event is the genesis event, and no other
    /// is. Whether the line is the genesis event of the ledger.
    fn check_genesis(&self, push: &mut impl FnMut(Error), parsed: &Parsed<'_>) -> bool {
        let genesis = LedgerCreated::KIND;
        let is_genesis = text_of(parsed.members, member::KIND) == Some(genesis.id());
        let kind = Pointer::root().join(member::KIND);
        match (self.last.is_none(), is_genesis) {
            (true, true) => return true,
            (true, false) => push(
                self.broken_error(
                    &LEDGER_GENESIS,
                    "The first event of a ledger is its genesis event.",
                    kind,
                    Reason::Missing,
                    Some(parsed.event),
                )
                .with_expected([genesis.id()]),
            ),
            (false, true) => push(self.broken_error(
                &LEDGER_GENESIS,
                "A ledger holds one genesis event, its first.",
                kind,
                Reason::Conflict,
                Some(parsed.event),
            )),
            (false, false) => {}
        }
        false
    }

    /// Step (6): `prev_hash` is the hash of the previous event, 64 zeros for the first (R2).
    fn check_prev_hash(&self, push: &mut impl FnMut(Error), parsed: &Parsed<'_>) {
        let previous = self
            .last
            .as_ref()
            .map_or_else(genesis_prev_hash, |last| last.hash.clone());
        if text_of(parsed.members, member::PREV_HASH) != Some(previous.as_str()) {
            push(
                self.broken_error(
                    &LEDGER_CHAIN_BROKEN,
                    "The previous hash is not the hash of the previous event.",
                    Pointer::root().join(member::PREV_HASH),
                    Reason::Conflict,
                    Some(parsed.event),
                )
                .with_expected([previous.as_str()]),
            );
        }
    }

    /// Step (7): `recorded_at` is not earlier than that of the previous event (R27). A time
    /// that is not a `Timestamp` is refused by the schema in step (8).
    fn check_time(&self, push: &mut impl FnMut(Error), parsed: &Parsed<'_>) {
        let earlier = match (&self.recorded_at, &parsed.recorded_at) {
            (Some(before), Some(now)) => now < before,
            _ => false,
        };
        if earlier {
            push(self.broken_error(
                &LEDGER_TIME_ORDER,
                "The event was recorded earlier than the previous event.",
                Pointer::root().join(member::RECORDED_AT),
                Reason::Range,
                Some(parsed.event),
            ));
        }
    }

    /// Step (8) (R22, R8): the kind is registered and its version known, else loading stops
    /// with the known values in `expected` and `minimum`, the minimum engine version, in
    /// `found` when the ledger records one; then the errors of the event against the schema of its kind, the first ones
    /// kept and the others counted, or, when the schema accepts it, the refusal of its type.
    fn check_kind(
        &self,
        push: &mut impl FnMut(Error),
        parsed: &Parsed<'_>,
        minimum: Option<&EngineVersion>,
    ) -> KeptErrors {
        let unknown = |code: &FoundCode<MinimumEngineVersion>, message: String, pointer, reason| {
            match minimum {
                Some(minimum) => code.error(
                    message,
                    pointer,
                    reason,
                    &MinimumEngineVersion {
                        min_engine_version: minimum.clone(),
                    },
                ),
                None => Error::new(code.code().clone(), message, pointer, reason),
            }
        };
        let index = text_of(parsed.members, member::KIND).and_then(|kind| {
            EVENTS
                .binary_search_by(|contract| contract.name.cmp(kind))
                .ok()
        });
        let registered =
            index.and_then(|index| Some((EVENTS.get(index)?, self.schemas.schemas.get(index)?)));
        let Some((contract, (schema, file))) = registered else {
            let message = "The kind of the event is not registered by this engine; a newer \
                           engine reads it."
                .to_owned();
            push(
                unknown(
                    &EVENT_KIND_UNKNOWN,
                    message,
                    Pointer::root().join(member::KIND),
                    Reason::Enum,
                )
                .with_expected(EVENTS.iter().map(|contract| contract.name)),
            );
            return KeptErrors::default();
        };
        let current = contract.version.get();
        let version = parsed.members.get(member::SCHEMA_VERSION).and_then(integer);
        if version != Some(i128::from(current)) {
            let message = format!(
                "The version of the schema of {} is not known to this engine; a newer engine \
                 reads it.",
                contract.name
            );
            push(
                unknown(
                    &EVENT_VERSION_UNKNOWN,
                    message,
                    Pointer::root().join(member::SCHEMA_VERSION),
                    Reason::Enum,
                )
                .with_expected([current]),
            );
            return KeptErrors::default();
        }
        let errors = schema.validate(parsed.event, EVENT_SCHEMA);
        if !errors.is_empty() {
            return errors;
        }
        let mut errors = KeptErrors::default();
        if let Err(refused) = (file.registered.reread)(parsed.event) {
            let message = refused.to_string();
            errors.push(match refusal_reason(&message) {
                Some(reason) => Error::new(EVENT_SCHEMA, message, Pointer::root(), reason),
                None => Error::internal(format!(
                    "The schema of {} accepts an event that its type refuses: {message}.",
                    contract.name
                )),
            });
        }
        errors
    }

    /// Makes the event of a verified line the last valid one, with `format`, the format of a
    /// genesis event, and the minimum engine version it gives.
    fn keep(&mut self, parsed: &Parsed<'_>, format: Option<LedgerFormat>, hash: Sha256) {
        let seq = self.next_seq();
        let version = payload_text(parsed.members, member::MIN_ENGINE_VERSION);
        if format.is_some() {
            self.format = format;
            self.min_engine_version = version.map(EngineVersion::new);
        } else if text_of(parsed.members, member::KIND) == Some(MinEngineVersionRaised::KIND.id()) {
            self.min_engine_version = version.map(EngineVersion::new);
        }
        self.recorded_at.clone_from(&parsed.recorded_at);
        self.last = Some(Last { seq, hash });
    }
}

/// The text of the member `name` of `members`, when it is a string.
fn text_of<'a>(members: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    members.get(name).and_then(Value::as_str)
}

/// The text of the member `name` of the payload of `members`, when it is a string.
fn payload_text<'a>(members: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    members
        .get(member::PAYLOAD)
        .and_then(|payload| payload.get(name))
        .and_then(Value::as_str)
}

/// The format of the ledger whose genesis event has `members` (R23): a format version, a hash
/// algorithm and a canonical form the engine knows, and a line limit of at least
/// [`LINE_LIMIT_MIN_BYTES`].
fn genesis_format(members: &Map<String, Value>) -> Result<LedgerFormat, Box<Error>> {
    let payload = members.get(member::PAYLOAD);
    let get = |name: &str| payload.and_then(|payload| payload.get(name));
    let unknown = |name: &str, message: String| {
        let pointer = Pointer::root().join(member::PAYLOAD).join(name);
        Error::new(LEDGER_FORMAT_UNKNOWN, message, pointer, Reason::Enum)
    };
    if get(member::FORMAT_VERSION).and_then(integer) != Some(i128::from(FORMAT_VERSION)) {
        let message = "The format version of the ledger is not known to this engine.".to_owned();
        return Err(Box::new(
            unknown(member::FORMAT_VERSION, message).with_expected([FORMAT_VERSION]),
        ));
    }
    let id = |name: &str| get(name).and_then(Value::as_str);
    if id(member::HASH_ALGORITHM).is_none_or(|id| HashAlgorithm::from_id(id).is_none()) {
        let message = "The hash algorithm of the ledger is not known to this engine.".to_owned();
        return Err(Box::new(
            unknown(member::HASH_ALGORITHM, message)
                .with_expected(HashAlgorithm::ALL.iter().map(|a| a.id())),
        ));
    }
    if id(member::CANONICALIZATION).is_none_or(|id| Canonicalization::from_id(id).is_none()) {
        let message = "The canonical form of the ledger is not known to this engine.".to_owned();
        return Err(Box::new(
            unknown(member::CANONICALIZATION, message)
                .with_expected(Canonicalization::ALL.iter().map(|c| c.id())),
        ));
    }
    let line_limit = get(member::LINE_LIMIT_BYTES)
        .and_then(Value::as_u64)
        .filter(|limit| *limit >= LINE_LIMIT_MIN_BYTES);
    let Some(line_limit) = line_limit else {
        let message = format!(
            "The line limit of the ledger is not an integer of at least {LINE_LIMIT_MIN_BYTES} \
             bytes."
        );
        return Err(Box::new(unknown(member::LINE_LIMIT_BYTES, message)));
    };
    Ok(LedgerFormat { line_limit })
}
