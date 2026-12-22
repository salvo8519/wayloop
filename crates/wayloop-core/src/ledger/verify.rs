//! Verification of the lines of a ledger (SPEC-0003, Hashing rule and Integrity; R4, R8, R22,
//! R23, R57 to R60).
//!
//! The lines are checked in the order of the hashing rule, and verification stops at the first
//! line that fails, with every error of that line: (1) a line ends with a line feed, and the
//! last line of the last segment without one is a torn tail, ignored; (2) its size is within the
//! line limit, checked before it is parsed; (3) it is UTF-8, parses as JSON, holds only numbers
//! whose value is an integer within `SAFE_INTEGER` in magnitude, the fractions reported first,
//! and equals its canonical form; (4) its `hash` is correct; (5) its `seq` is one more than the
//! previous, and the first event is the only genesis event; (6) its `prev_hash` is the `hash` of
//! the previous line; (7) its `recorded_at` is not earlier than that of the previous line; (8)
//! its kind is a string and its version an integer from 1, both known, and it validates against
//! the schema of its kind and reads into its type. The genesis event gives the format of the
//! ledger, which the engine must know (R23), and its line limit, which every later line keeps.
//! The format of a first line that names the genesis event is read right after it is parsed:
//! a format the engine does not know stops the line with `ledger_format_unknown` alone, before
//! the rule of numbers, the canonical form and steps (4) to (8), which belong to the format of
//! this engine (#441, decided by the maintainer on 2026-12-07, review of #442).
//!
//! The integrity of a ledger that stops is read from the codes of the line, from two lists of
//! `wayloop-schemas`: `broken` for a code of [`BROKEN_CHAIN`] or `event_schema`, a damaged line
//! that a person recovers; otherwise `unsupported` for a code of [`UNSUPPORTED`], a well-formed
//! value that a newer engine reads; otherwise none, a failure of the engine (#441, decided by
//! the maintainer on 2026-12-06, review of #442).
//!
//! Each line is read once, the search for its line feed is bounded by the line limit, and the
//! schemas of the kinds are loaded once into [`EventSchemas`] and shared, so the work is linear
//! in the size of the ledger. Earlier versions of a kind and their migration (R8) come with the
//! first kind at version 2; every kind this engine registers is at version 1.

use core::cmp::Ordering;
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
use wayloop_schemas::{Code, Format, FoundCode, KeptErrors, MinimumEngineVersion};

use super::encode::{Last, event_hash, genesis_prev_hash, refused_numbers};
use super::{
    BROKEN_CHAIN, BrokenLine, EVENT_KIND_UNKNOWN, EVENT_SCHEMA, EVENT_VERSION_UNKNOWN,
    FORMAT_VERSION, LEDGER_CHAIN_BROKEN, LEDGER_FORMAT_UNKNOWN, LEDGER_GENESIS,
    LEDGER_HASH_MISMATCH, LEDGER_LINE_MALFORMED, LEDGER_SEQUENCE_GAP, LEDGER_TIME_ORDER,
    UNSUPPORTED, line_limit, member,
};
use crate::canonical::canonical_json;
use crate::schema::format::accepts;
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
    integrity: Option<Integrity>,
}

impl Stopped {
    /// The stop for `report`: `broken` when one of its errors has a code of [`BROKEN_CHAIN`] or
    /// is `event_schema`; otherwise `unsupported` when one has a code of [`UNSUPPORTED`];
    /// otherwise none, a failure of the engine.
    fn new(report: ErrorReport) -> Box<Self> {
        let any =
            |listed: &dyn Fn(&Code) -> bool| report.errors().any(|error| listed(error.code()));
        let integrity = if any(&|code| {
            *code == EVENT_SCHEMA || BROKEN_CHAIN.iter().any(|broken| broken.code() == code)
        }) {
            Some(Integrity::Broken)
        } else if any(&|code| UNSUPPORTED.contains(&code)) {
            Some(Integrity::Unsupported)
        } else {
            None
        };
        Box::new(Self { report, integrity })
    }

    /// A failure of the engine with `message`, which has no integrity.
    pub(crate) fn internal(message: &str) -> Box<Self> {
        Box::new(Self {
            report: ErrorReport::single(Error::internal(message)),
            integrity: None,
        })
    }

    /// The failure of the engine for this stop on lines the engine drafted and has not written,
    /// such as the genesis events of a new ledger or the events of a command checked before they
    /// are appended: the engine refuses what it built itself, a defect of the engine (exit code
    /// 5), named by the code, the pointer and the message of the first error; never an error of
    /// the ledger, which would exit with 3 (SPEC-0004 R23; #500).
    #[must_use]
    pub fn drafted(&self) -> Error {
        let first = self.report.first();
        Error::internal(format!(
            "The engine drafted an event that a reader of the ledger refuses: {} at {}: {}",
            first.code().id(),
            first.pointer().as_str(),
            first.message()
        ))
    }

    /// Every error of the line that failed, in the order of the checks.
    #[must_use]
    pub const fn report(&self) -> &ErrorReport {
        &self.report
    }

    /// The integrity of the ledger: `broken` when an error of the line has the effect "Broken
    /// chain" of the table Integrity of SPEC-0003 (R4), an event that breaks its contract
    /// included (R8), which a person recovers (R34); `unsupported` when loading stopped on a
    /// well-formed kind, version or format the engine does not know (R22, R23), which a newer
    /// engine reads; `None` when the report holds only a failure of the engine, the reason
    /// `internal`, which the loader reports as such, exit code 5 (ADR 0009 C7), and never
    /// passes to `next_steps` (#441, decided by the maintainer on 2026-12-06, review of #442).
    /// Every append is refused in each case ([`Chain::refuses_appends`]).
    #[must_use]
    pub const fn integrity(&self) -> Option<Integrity> {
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
    stopped: bool,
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

/// What step (8) reads from the steps before it.
struct Header<'a> {
    /// The minimum engine version the ledger records before the line, the `found` of an
    /// unknown kind or version; `None` before the genesis event.
    minimum: Option<&'a EngineVersion>,
    /// Whether `ledger_genesis` already reported the `kind` of the line, so that a missing or
    /// ill-typed kind is reported once.
    kind_reported: bool,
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
            stopped: false,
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
        self.stopped
    }

    /// Verifies `bytes`, the segment at `segment`, after the segments already verified; `last`
    /// tells whether it is the last segment of the ledger, whose last line may be a torn tail.
    ///
    /// # Errors
    ///
    /// The [`Stopped`] of the first line that fails, with every error of that line and its
    /// `source` `{ledger, line}`; the chain then refuses appends, and a later call stops at once
    /// with a failure of the engine, which has no integrity.
    pub fn segment(
        &mut self,
        segment: &CommonDirPath,
        bytes: &[u8],
        last: bool,
    ) -> Result<Option<TornTail>, Box<Stopped>> {
        self.segment_from(
            segment,
            bytes,
            last,
            Line::new(NonZeroU64::MIN),
            &mut |_| {},
        )
    }

    /// Verifies `bytes`, the part of the segment at `segment` that follows the lines already
    /// verified, whose first line is the line `first` of the segment, as [`Chain::segment`]
    /// does, and calls `verified` with the event of each line once the line is verified, in
    /// order: the writer reads only what was appended since its last known `seq` (SPEC-0003
    /// R18), and folds each event as it is verified, without parsing a line twice. The offset of
    /// a torn tail is relative to `bytes`.
    ///
    /// # Errors
    ///
    /// As [`Chain::segment`].
    pub fn segment_from(
        &mut self,
        segment: &CommonDirPath,
        bytes: &[u8],
        last: bool,
        first: Line,
        verified: &mut dyn FnMut(&Value),
    ) -> Result<Option<TornTail>, Box<Stopped>> {
        if self.stopped {
            return Err(Stopped::internal(
                "The verification of the ledger stopped at an earlier line.",
            ));
        }
        let outcome = self.lines(segment, bytes, last, first, verified);
        self.stopped = outcome.is_err();
        outcome
    }

    /// The line limit of the ledger, read from its genesis event, its final line feed included;
    /// `None` before the genesis event (SPEC-0003 R23, R59).
    #[must_use]
    pub fn line_limit(&self) -> Option<u64> {
        self.format.map(|format| format.line_limit)
    }

    /// The `recorded_at` of the last valid event, from which the writer records the next one
    /// (SPEC-0003 R27); `None` before the genesis event.
    #[must_use]
    pub const fn recorded_at(&self) -> Option<&Timestamp> {
        self.recorded_at.as_ref()
    }

    /// The lines of a segment, in order. The search for the line feed of a line looks at no
    /// more bytes than the line limit: a line feed further on would end a line over the limit.
    fn lines(
        &mut self,
        segment: &CommonDirPath,
        bytes: &[u8],
        last: bool,
        first: Line,
        verified: &mut dyn FnMut(&Value),
    ) -> Result<Option<TornTail>, Box<Stopped>> {
        let mut offset = 0;
        let mut number = first.get();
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
            self.line(&place, searched.get(..end).unwrap_or_default(), verified)?;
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
    fn line(
        &mut self,
        place: &Place<'_>,
        text: &[u8],
        verified: &mut dyn FnMut(&Value),
    ) -> Result<(), Box<Stopped>> {
        // (3) UTF-8, JSON, integers and the canonical form.
        let event: Value = match serde_json::from_slice(text) {
            Ok(event) => event,
            Err(error) => {
                let message = format!("The line is not UTF-8 JSON: {error}.");
                return Err(self.malformed(place, &message, Reason::Syntax, None));
            }
        };
        // The format of a genesis event, read right after the line is parsed: a format the
        // engine does not know stops the line with `ledger_format_unknown` alone, before the
        // rule of numbers, the canonical form, the chain and the schema of its kind, which all
        // belong to the format of this engine (#441, decided by the maintainer on 2026-12-07,
        // review of #442).
        let format = match event.as_object() {
            Some(members) if self.last.is_none() && names_genesis(members) => {
                genesis_format(members).map_err(|error| {
                    Stopped::new(ErrorReport::single(error.with_location(place.source())))
                })?
            }
            _ => None,
        };
        // Every number refused by the rule of numbers (R29): the numbers whose value is not an
        // integer, then the integers beyond the safe range, each in a list of its own, so that
        // the integers never hide a fraction (#441, decided by the maintainer on 2026-12-06,
        // review of #442).
        let mut fractions = KeptErrors::default();
        let mut ranges = KeptErrors::default();
        refused_numbers(&event, |pointer, reason, message| {
            let list = if reason == Reason::Type {
                &mut fractions
            } else {
                &mut ranges
            };
            let Ok(()) = list.push_with(|| {
                let error = self.broken_error(
                    &LEDGER_LINE_MALFORMED,
                    message,
                    pointer.clone(),
                    reason,
                    Some(&event),
                );
                Ok::<_, Infallible>(error.with_location(place.source()))
            });
        });
        let (kept, counted) = ranges.into_parts();
        fractions.extend(kept);
        let counted_all = fractions.omit(counted);
        debug_assert!(counted_all, "the errors counted follow a full list");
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
        let schema_errors = {
            let mut push = |error: Error| errors.push(error.with_location(place.source()));
            self.check_hash(&mut push, &parsed, &hash);
            self.check_seq(&mut push, &parsed);
            let genesis = self.check_genesis(&mut push, &parsed);
            self.check_prev_hash(&mut push, &parsed);
            self.check_time(&mut push, &parsed);
            // The minimum a genesis event records is its own (R22), when it is a version.
            let own = payload_text(members, member::MIN_ENGINE_VERSION)
                .filter(|text| accepts(Format::SemanticVersion, text))
                .map(EngineVersion::new);
            let header = Header {
                minimum: if genesis {
                    own.as_ref()
                } else {
                    self.min_engine_version.as_ref()
                },
                // The first line names no genesis event: `ledger_genesis` already reported its
                // `kind`.
                kind_reported: self.last.is_none() && !genesis,
            };
            self.check_kind(&mut push, &parsed, &header)
        };
        let (kept, counted) = schema_errors.into_parts();
        for error in kept {
            errors.push(error.with_location(place.source()));
        }
        let counted_all = errors.omit(counted);
        debug_assert!(counted_all, "the errors counted follow a full list");
        if format.is_none() && self.last.is_none() && errors.is_empty() {
            let message =
                "The schema of the genesis event accepts an event whose format is not read.";
            errors.push(Error::internal(message).with_location(place.source()));
        }
        if let Some(report) = errors.into_report() {
            return Err(Stopped::new(report));
        }
        self.keep(&parsed, format, hash);
        verified(&event);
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
        let is_genesis = names_genesis(parsed.members);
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

    /// Step (8) (R22, R8): the kind is a string and the version an integer from 1, else
    /// `event_schema` with the reason `missing`, `type` or `range` (#441, decided by the
    /// maintainer on 2026-12-06, review of #442); the kind is registered and its version known,
    /// else loading stops with the known values in `expected` and the minimum engine version of
    /// `header`, when the ledger records one, in `found`; then, when `header` says so, the errors
    /// of the event against the schema of its kind, the first ones kept and the others counted,
    /// or, when the schema accepts it, the refusal of its type.
    fn check_kind(
        &self,
        push: &mut impl FnMut(Error),
        parsed: &Parsed<'_>,
        header: &Header<'_>,
    ) -> KeptErrors {
        let unknown = |code: &FoundCode<MinimumEngineVersion>, message: String, name: &str| {
            let pointer = Pointer::root().join(name);
            match header.minimum {
                Some(minimum) => code.error(
                    message,
                    pointer,
                    Reason::Enum,
                    &MinimumEngineVersion::new(minimum.clone()),
                ),
                None => Error::new(code.code().clone(), message, pointer, Reason::Enum),
            }
        };
        let (kind, version) = match well_formed_header(parsed.members, header.kind_reported) {
            Ok(header) => header,
            Err(error) => {
                if let Some(error) = error {
                    push(*error);
                }
                return KeptErrors::default();
            }
        };
        let index = EVENTS
            .binary_search_by(|contract| contract.name.cmp(kind))
            .ok();
        let registered =
            index.and_then(|index| Some((EVENTS.get(index)?, self.schemas.schemas.get(index)?)));
        let Some((contract, (schema, file))) = registered else {
            let message = "The kind of the event is not registered by this engine; a newer \
                           engine reads it."
                .to_owned();
            push(
                unknown(&EVENT_KIND_UNKNOWN, message, member::KIND)
                    .with_expected(EVENTS.iter().map(|contract| contract.name)),
            );
            return KeptErrors::default();
        };
        let current = contract.version.get();
        match version.cmp(&i128::from(current)) {
            Ordering::Greater => {
                let message = format!(
                    "The version of the schema of {} is not known to this engine; a newer \
                     engine reads it.",
                    contract.name
                );
                push(
                    unknown(&EVENT_VERSION_UNKNOWN, message, member::SCHEMA_VERSION)
                        .with_expected([current]),
                );
                return KeptErrors::default();
            }
            // An earlier version is migrated after its hash is checked (R8); until the first
            // migration exists, an earlier version is a failure of the engine, the reason
            // `internal` (#441, applying the decision of the maintainer of 2026-12-06, review
            // of #442).
            Ordering::Less => {
                push(Error::internal(format!(
                    "The version {version} of {} has no migration to its current version.",
                    contract.name
                )));
                return KeptErrors::default();
            }
            Ordering::Equal => {}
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

/// The first part of step (8): the `kind` of the event, a string, and its `schema_version`, an
/// integer from 1. A missing or ill-typed member, or a version below 1, is `event_schema` with
/// the reason `missing`, `type` or `range` (#441, decided by the maintainer on 2026-12-06,
/// review of #442); `Err(None)` when the kind is not a string and `kind_reported` says that an
/// earlier step reported it.
fn well_formed_header(
    members: &Map<String, Value>,
    kind_reported: bool,
) -> Result<(&str, i128), Option<Box<Error>>> {
    let damaged = |name: &str, reason, message: &str| {
        let pointer = Pointer::root().join(name);
        Some(Box::new(Error::new(EVENT_SCHEMA, message, pointer, reason)))
    };
    let kind = match members.get(member::KIND) {
        Some(Value::String(kind)) => kind,
        _ if kind_reported => return Err(None),
        None => {
            return Err(damaged(
                member::KIND,
                Reason::Missing,
                "The event has no kind.",
            ));
        }
        Some(_) => {
            let message = "The kind of the event is not a string.";
            return Err(damaged(member::KIND, Reason::Type, message));
        }
    };
    let name = member::SCHEMA_VERSION;
    match members.get(name).map(integer) {
        None => Err(damaged(
            name,
            Reason::Missing,
            "The event has no schema version.",
        )),
        Some(None) => {
            let message = "The schema version of the event is not an integer.";
            Err(damaged(name, Reason::Type, message))
        }
        Some(Some(version)) if version < 1 => {
            let message = "The schema version of the event is below 1.";
            Err(damaged(name, Reason::Range, message))
        }
        Some(Some(version)) => Ok((kind, version)),
    }
}

/// Whether the event of `members` is of the kind of the genesis event, `ledger_created`.
fn names_genesis(members: &Map<String, Value>) -> bool {
    text_of(members, member::KIND) == Some(LedgerCreated::KIND.id())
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
/// algorithm and a canonical form the engine knows, and its line limit. A well-formed value the
/// engine does not know is `ledger_format_unknown`, and nothing else of the line is then checked
/// (#441, decided by the maintainer on 2026-12-07, review of #442):
/// the format version is read first, and a format version that is an integer from 1 other than
/// [`FORMAT_VERSION`] is reported whatever the other values are; with the current format
/// version, a hash algorithm or a canonical form that is a string the engine does not know is
/// reported whatever the line limit is (#441, decided by the maintainer on 2026-12-06, on the
/// orchestrator's recommendation under the maintainer's authorization of that day). Otherwise a
/// value that is not well-formed (a format version that is not an integer from 1, an algorithm
/// or a form that is not a string, a line limit that is not an integer of at least
/// [`LINE_LIMIT_MIN_BYTES`]) gives `Ok(None)`: the event breaks its schema, which step (8)
/// reports as `event_schema` (#441, decided by the maintainer on 2026-12-06, review of #442).
fn genesis_format(members: &Map<String, Value>) -> Result<Option<LedgerFormat>, Box<Error>> {
    let payload = members.get(member::PAYLOAD);
    let get = |name: &str| payload.and_then(|payload| payload.get(name));
    let id = |name: &str| get(name).and_then(Value::as_str);
    let unknown = |name: &str, message: &str| {
        let pointer = Pointer::root().join(member::PAYLOAD).join(name);
        Error::new(LEDGER_FORMAT_UNKNOWN, message, pointer, Reason::Enum)
    };
    let Some(version) = get(member::FORMAT_VERSION)
        .and_then(integer)
        .filter(|version| *version >= 1)
    else {
        return Ok(None);
    };
    if version != i128::from(FORMAT_VERSION) {
        let message = "The format version of the ledger is not known to this engine.";
        let error = unknown(member::FORMAT_VERSION, message).with_expected([FORMAT_VERSION]);
        return Err(Box::new(error));
    }
    let algorithm = id(member::HASH_ALGORITHM);
    if algorithm.is_some_and(|algorithm| HashAlgorithm::from_id(algorithm).is_none()) {
        let message = "The hash algorithm of the ledger is not known to this engine.";
        let error = unknown(member::HASH_ALGORITHM, message)
            .with_expected(HashAlgorithm::ALL.iter().map(|a| a.id()));
        return Err(Box::new(error));
    }
    let canonicalization = id(member::CANONICALIZATION);
    if canonicalization.is_some_and(|form| Canonicalization::from_id(form).is_none()) {
        let message = "The canonical form of the ledger is not known to this engine.";
        let error = unknown(member::CANONICALIZATION, message)
            .with_expected(Canonicalization::ALL.iter().map(|c| c.id()));
        return Err(Box::new(error));
    }
    let line_limit = get(member::LINE_LIMIT_BYTES)
        .and_then(Value::as_u64)
        .filter(|limit| *limit >= LINE_LIMIT_MIN_BYTES);
    match (algorithm, canonicalization, line_limit) {
        (Some(_), Some(_), Some(line_limit)) => Ok(Some(LedgerFormat { line_limit })),
        _ => Ok(None),
    }
}
