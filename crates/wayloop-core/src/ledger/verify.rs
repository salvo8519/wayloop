//! Verification of the lines of a ledger (SPEC-0003, Hashing rule and Integrity; R4, R22, R23,
//! R57 to R60).
//!
//! The lines are checked in the order of the hashing rule, and verification stops at the first
//! line that fails, with every error of that line: (1) a line ends with a line feed, and the
//! last line of the last segment without one is a torn tail, ignored; (2) its size is within the
//! line limit, checked before it is parsed; (3) it is UTF-8, parses as JSON, holds only numbers
//! whose value is an integer and equals its canonical form; (4) its `hash` is correct; (5) its
//! `seq` is one more than the previous, and the first event is the only genesis event; (6) its
//! `prev_hash` is the `hash` of the previous line; (7) its `recorded_at` is not earlier than that
//! of the previous line; (8) its kind and version are known. The genesis event gives the format
//! of the ledger, which the engine must know (R23), and its line limit, which every later line
//! keeps.
//!
//! Each line is read once and each scan is bounded by the line limit, so the work is linear in
//! the size of the ledger. The checks of a payload against the schema of its kind (R8) are not
//! made here: the loader makes them with the schema interpreter on the events that pass.

use core::num::NonZeroU64;

use serde_json::{Map, Value};

use wayloop_schemas::contract::{Contract, EVENTS};
use wayloop_schemas::event::kinds::{
    Canonicalization, HashAlgorithm, LINE_LIMIT_MIN_BYTES, LedgerCreated, MinEngineVersionRaised,
};
use wayloop_schemas::event::{Payload, Seq};
use wayloop_schemas::hash::{Revision, Sha256};
use wayloop_schemas::number::integer;
use wayloop_schemas::state::Integrity;
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{CommonDirPath, Line};
use wayloop_schemas::{FoundCode, KeptErrors};

use super::encode::{Last, event_hash, genesis_prev_hash};
use super::{
    BrokenLine, EVENT_KIND_UNKNOWN, EVENT_VERSION_UNKNOWN, FORMAT_VERSION, LEDGER_CHAIN_BROKEN,
    LEDGER_FORMAT_UNKNOWN, LEDGER_GENESIS, LEDGER_HASH_MISMATCH, LEDGER_LINE_MALFORMED,
    LEDGER_SEQUENCE_GAP, LEDGER_TIME_ORDER, member,
};
use crate::canonical::canonical_json;
use crate::{Code, Error, ErrorReport, Pointer, Reason, Source};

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

/// Why verification stopped: the errors of the first line that failed, and whether the chain is
/// broken, which a code of the table Integrity of SPEC-0003 tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    report: ErrorReport,
    broken: bool,
}

impl Stopped {
    /// Every error of the line that failed, in the order of the checks.
    #[must_use]
    pub const fn report(&self) -> &ErrorReport {
        &self.report
    }

    /// Whether an error of the line has the effect "Broken chain" of the table Integrity of
    /// SPEC-0003: every append is refused until a person recovers the ledger (R4, R34).
    #[must_use]
    pub const fn is_broken(&self) -> bool {
        self.broken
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chain {
    format: Option<LedgerFormat>,
    last: Option<Last>,
    recorded_at: Option<Timestamp>,
    min_engine_version: Option<String>,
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

impl Chain {
    /// A chain with no event verified yet: its first line must be the genesis event.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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
    pub fn min_engine_version(&self) -> Option<&str> {
        self.min_engine_version.as_deref()
    }

    /// Verifies `bytes`, the segment at `segment`, after the segments already verified; `last`
    /// tells whether it is the last segment of the ledger, whose last line may be a torn tail.
    ///
    /// # Errors
    ///
    /// The [`Stopped`] of the first line that fails, with every error of that line and its
    /// `source` `{ledger, line}`; the chain is then not used again, and a later call stops at
    /// once with a failure of the engine.
    pub fn segment(
        &mut self,
        segment: &CommonDirPath,
        bytes: &[u8],
        last: bool,
    ) -> Result<Option<TornTail>, Box<Stopped>> {
        if self.stopped {
            return Err(Box::new(Stopped {
                report: ErrorReport::single(Error::internal(
                    "The verification of the ledger stopped at an earlier line.",
                )),
                broken: false,
            }));
        }
        let outcome = self.lines(segment, bytes, last);
        self.stopped = outcome.is_err();
        outcome
    }

    /// The lines of a segment, in order.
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
            let Some(end) = rest.iter().position(|byte| *byte == b'\n') else {
                if last {
                    return Ok(Some(TornTail {
                        line: place.line,
                        offset,
                        seq: self.next_seq(),
                    }));
                }
                let message = "The line ends without a line feed, and it is not the last line \
                               of the last segment.";
                return Err(stopped(self.malformed(
                    &place,
                    message,
                    Reason::Syntax,
                    None,
                )));
            };
            self.line(&place, rest.get(..end).unwrap_or_default())?;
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

    /// The most bytes of a line: the limit of the genesis event, and for the genesis event
    /// itself, before its limit is read, the least limit of any ledger.
    fn line_limit(&self) -> u64 {
        self.format
            .map_or(LINE_LIMIT_MIN_BYTES, |format| format.line_limit)
    }

    /// An error of [`LEDGER_LINE_MALFORMED`] at the root of the line at `place`.
    fn malformed(
        &self,
        place: &Place<'_>,
        message: &str,
        reason: Reason,
        event: Option<&Value>,
    ) -> Vec<Error> {
        vec![
            self.broken_error(
                &LEDGER_LINE_MALFORMED,
                message,
                Pointer::root(),
                reason,
                event,
            )
            .with_location(place.source()),
        ]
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

    /// Verifies one line, `text` without its line feed, and makes its event the last valid one.
    fn line(&mut self, place: &Place<'_>, text: &[u8]) -> Result<(), Box<Stopped>> {
        // (2) The size, its line feed included, before the line is parsed.
        let limit = self.line_limit();
        let size = text.len().saturating_add(1);
        if u64::try_from(size).map_or(true, |size| size > limit) {
            let message = format!(
                "The line takes {size} bytes, more than the line limit of {limit} bytes; it is \
                 not read."
            );
            return Err(stopped(self.malformed(
                place,
                &message,
                Reason::Length,
                None,
            )));
        }
        // (3) UTF-8, JSON, integers and the canonical form.
        let event: Value = match serde_json::from_slice(text) {
            Ok(event) => event,
            Err(error) => {
                let message = format!("The line is not UTF-8 JSON: {error}.");
                return Err(stopped(self.malformed(
                    place,
                    &message,
                    Reason::Syntax,
                    None,
                )));
            }
        };
        let fractions: Vec<Error> = super::encode::integer_errors(&event)
            .kept()
            .iter()
            .filter(|error| error.reason() == Reason::Type)
            .map(|error| {
                self.broken_error(
                    &LEDGER_LINE_MALFORMED,
                    "The line holds a number whose value is not an integer.",
                    error.pointer().clone(),
                    Reason::Type,
                    Some(&event),
                )
                .with_location(place.source())
            })
            .collect();
        if !fractions.is_empty() {
            return Err(stopped(fractions));
        }
        let Some(members) = event.as_object() else {
            let message = "The line does not hold an event, a JSON object.";
            return Err(stopped(self.malformed(
                place,
                message,
                Reason::Syntax,
                None,
            )));
        };
        if canonical_json(&event).as_bytes() != text {
            let message = "The line is not the canonical JSON of its event (RFC 8785).";
            return Err(stopped(self.malformed(
                place,
                message,
                Reason::Syntax,
                Some(&event),
            )));
        }
        // (4) to (8): every error of the line.
        let mut errors = KeptErrors::default();
        let hash = event_hash(members);
        self.check_chain(&mut errors, &event, members, &hash);
        let genesis = self.check_genesis(&mut errors, &event, members);
        self.check_kind(&mut errors, members);
        if genesis {
            if let Err(error) = genesis_format(members) {
                errors.push(*error);
            }
        }
        let (kept, _) = errors.into_parts();
        if !kept.is_empty() {
            let kept = kept
                .into_iter()
                .map(|error| error.with_location(place.source()))
                .collect();
            return Err(stopped(kept));
        }
        self.keep(members, genesis, hash);
        Ok(())
    }

    /// Steps (4), (5) for `seq`, (6) and (7) of the hashing rule on the line `event`, whose
    /// computed hash is `hash`.
    fn check_chain(
        &self,
        errors: &mut KeptErrors,
        event: &Value,
        members: &Map<String, Value>,
        hash: &Sha256,
    ) {
        let text = |name: &str| members.get(name).and_then(Value::as_str);
        if text(member::HASH) != Some(hash.as_str()) {
            errors.push(
                self.broken_error(
                    &LEDGER_HASH_MISMATCH,
                    "The stored hash is not the hash of the event.",
                    Pointer::root().join(member::HASH),
                    Reason::Conflict,
                    Some(event),
                )
                .with_expected([hash.as_str()]),
            );
        }
        let seq = self.next_seq();
        if members.get(member::SEQ).and_then(Value::as_u64) != Some(seq.get()) {
            errors.push(
                self.broken_error(
                    &LEDGER_SEQUENCE_GAP,
                    "The sequence number is not one more than that of the previous event.",
                    Pointer::root().join(member::SEQ),
                    Reason::Range,
                    Some(event),
                )
                .with_expected([seq.get()]),
            );
        }
        let previous = self
            .last
            .as_ref()
            .map_or_else(genesis_prev_hash, |last| last.hash.clone());
        if text(member::PREV_HASH) != Some(previous.as_str()) {
            errors.push(
                self.broken_error(
                    &LEDGER_CHAIN_BROKEN,
                    "The previous hash is not the hash of the previous event.",
                    Pointer::root().join(member::PREV_HASH),
                    Reason::Conflict,
                    Some(event),
                )
                .with_expected([previous.as_str()]),
            );
        }
        let recorded_at = text(member::RECORDED_AT).and_then(Timestamp::parse);
        let earlier = match (&self.recorded_at, &recorded_at) {
            (Some(before), Some(now)) => now < before,
            _ => false,
        };
        if earlier {
            errors.push(self.broken_error(
                &LEDGER_TIME_ORDER,
                "The event was recorded earlier than the previous event.",
                Pointer::root().join(member::RECORDED_AT),
                Reason::Range,
                Some(event),
            ));
        }
    }

    /// Step (5) for the genesis event (R57): the first event is the genesis event, and no other
    /// is. Whether the line is the genesis event of the ledger.
    fn check_genesis(
        &self,
        errors: &mut KeptErrors,
        event: &Value,
        members: &Map<String, Value>,
    ) -> bool {
        let genesis = LedgerCreated::KIND;
        let is_genesis = members.get(member::KIND).and_then(Value::as_str) == Some(genesis.id());
        let kind = Pointer::root().join(member::KIND);
        match (self.last.is_none(), is_genesis) {
            (true, true) => return true,
            (true, false) => errors.push(
                self.broken_error(
                    &LEDGER_GENESIS,
                    "The first event of a ledger is its genesis event.",
                    kind,
                    Reason::Missing,
                    Some(event),
                )
                .with_expected([genesis.id()]),
            ),
            (false, true) => errors.push(self.broken_error(
                &LEDGER_GENESIS,
                "A ledger holds one genesis event, its first.",
                kind,
                Reason::Conflict,
                Some(event),
            )),
            (false, false) => {}
        }
        false
    }

    /// Step (8) (R22): the kind is registered and its version known, else loading stops with the
    /// known values in `expected` and the minimum engine version in the message.
    fn check_kind(&self, errors: &mut KeptErrors, members: &Map<String, Value>) {
        let minimum = self.min_engine_version.as_deref().unwrap_or("not recorded");
        let kind = members.get(member::KIND).and_then(Value::as_str);
        let Some(contract) = kind.and_then(registered) else {
            let message = format!(
                "The kind of the event is not registered by this engine; the ledger records the \
                 minimum engine version {minimum}."
            );
            errors.push(
                Error::new(
                    EVENT_KIND_UNKNOWN,
                    message,
                    Pointer::root().join(member::KIND),
                    Reason::Enum,
                )
                .with_expected(EVENTS.iter().map(|contract| contract.name)),
            );
            return;
        };
        let current = contract.version.get();
        let version = members.get(member::SCHEMA_VERSION).and_then(integer);
        if !version.is_some_and(|version| (1..=i128::from(current)).contains(&version)) {
            let message = format!(
                "The version of the schema of {} is not known to this engine; the ledger records \
                 the minimum engine version {minimum}.",
                contract.name
            );
            errors.push(
                Error::new(
                    EVENT_VERSION_UNKNOWN,
                    message,
                    Pointer::root().join(member::SCHEMA_VERSION),
                    Reason::Enum,
                )
                .with_expected(1..=current),
            );
        }
    }

    /// Makes the event of a verified line the last valid one, and reads the format or the
    /// minimum engine version it gives.
    fn keep(&mut self, members: &Map<String, Value>, genesis: bool, hash: Sha256) {
        let seq = self.next_seq();
        let payload = members.get(member::PAYLOAD);
        let version = payload
            .and_then(|payload| payload.get("min_engine_version"))
            .and_then(Value::as_str);
        let kind = members.get(member::KIND).and_then(Value::as_str);
        if genesis {
            self.format = genesis_format(members).ok();
            self.min_engine_version = version.map(str::to_owned);
        } else if kind == Some(MinEngineVersionRaised::KIND.id()) {
            self.min_engine_version = version.map(str::to_owned);
        }
        self.recorded_at = members
            .get(member::RECORDED_AT)
            .and_then(Value::as_str)
            .and_then(Timestamp::parse);
        self.last = Some(Last { seq, hash });
    }
}

/// The contract of the registered kind `kind`, found by halving: the contracts of the events
/// are in the byte order of their kinds.
fn registered(kind: &str) -> Option<&'static Contract> {
    EVENTS
        .binary_search_by(|contract| contract.name.cmp(kind))
        .ok()
        .and_then(|index| EVENTS.get(index))
}

/// The stop for `errors`, broken when one of them has the effect "Broken chain".
fn stopped(errors: Vec<Error>) -> Box<Stopped> {
    let broken = errors.iter().any(|error| is_broken_chain(error.code()));
    let report = ErrorReport::from_errors(errors).unwrap_or_else(|| {
        ErrorReport::single(Error::internal("A line stopped without an error."))
    });
    Box::new(Stopped { report, broken })
}

/// Whether `code` has the effect "Broken chain" in the table Integrity of SPEC-0003.
fn is_broken_chain(code: &Code) -> bool {
    [
        &LEDGER_LINE_MALFORMED,
        &LEDGER_HASH_MISMATCH,
        &LEDGER_SEQUENCE_GAP,
        &LEDGER_CHAIN_BROKEN,
        &LEDGER_GENESIS,
        &LEDGER_TIME_ORDER,
    ]
    .iter()
    .any(|broken| broken.code() == code)
}

/// The format of the ledger whose genesis event has `members` (R23): a format version, a hash
/// algorithm and a canonical form the engine knows, and a line limit of at least
/// [`LINE_LIMIT_MIN_BYTES`].
fn genesis_format(members: &Map<String, Value>) -> Result<LedgerFormat, Box<Error>> {
    let payload = members.get(member::PAYLOAD);
    let get = |name: &str| payload.and_then(|payload| payload.get(name));
    let unknown = |name: &str, expected: Vec<Value>, message: &str| {
        let pointer = Pointer::root().join(member::PAYLOAD).join(name);
        Box::new(
            Error::new(LEDGER_FORMAT_UNKNOWN, message, pointer, Reason::Enum)
                .with_expected(expected),
        )
    };
    if get("format_version").and_then(integer) != Some(i128::from(FORMAT_VERSION)) {
        return Err(unknown(
            "format_version",
            vec![FORMAT_VERSION.into()],
            "The format version of the ledger is not known to this engine.",
        ));
    }
    let text = |name: &str| get(name).and_then(Value::as_str);
    if text("hash_algorithm").is_none_or(|id| HashAlgorithm::from_id(id).is_none()) {
        return Err(unknown(
            "hash_algorithm",
            HashAlgorithm::ALL.iter().map(|a| a.id().into()).collect(),
            "The hash algorithm of the ledger is not known to this engine.",
        ));
    }
    if text("canonicalization").is_none_or(|id| Canonicalization::from_id(id).is_none()) {
        return Err(unknown(
            "canonicalization",
            Canonicalization::ALL
                .iter()
                .map(|c| c.id().into())
                .collect(),
            "The canonical form of the ledger is not known to this engine.",
        ));
    }
    let line_limit = get("line_limit_bytes")
        .and_then(Value::as_u64)
        .filter(|limit| *limit >= LINE_LIMIT_MIN_BYTES);
    let Some(line_limit) = line_limit else {
        return Err(unknown(
            "line_limit_bytes",
            Vec::new(),
            "The line limit of the ledger is not an integer of at least 4,096 bytes.",
        ));
    };
    Ok(LedgerFormat { line_limit })
}

/// The verification of a ledger of one segment, `bytes` at `segment`, which is its last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    chain: Chain,
    torn_tail: Option<TornTail>,
    stopped: Option<Stopped>,
}

impl Verified {
    /// The chain as far as it verified.
    #[must_use]
    pub const fn chain(&self) -> &Chain {
        &self.chain
    }

    /// The torn tail of the segment, ignored; `None` when its last line ends with a line feed.
    #[must_use]
    pub const fn torn_tail(&self) -> Option<&TornTail> {
        self.torn_tail.as_ref()
    }

    /// Why verification stopped; `None` when every line verified.
    #[must_use]
    pub const fn stopped(&self) -> Option<&Stopped> {
        self.stopped.as_ref()
    }

    /// The integrity of the ledger: `valid` when every line verified, `broken` when a line
    /// breaks the chain (R4); `None` when loading stopped on a value the engine does not know
    /// (R22, R23), for which the specification gives no integrity.
    #[must_use]
    pub fn integrity(&self) -> Option<Integrity> {
        match &self.stopped {
            None => Some(Integrity::Valid),
            Some(stopped) if stopped.broken => Some(Integrity::Broken),
            Some(_) => None,
        }
    }
}

/// Verifies a ledger of one segment, `bytes` at `segment`, the last segment of the ledger.
#[must_use]
pub fn verify(segment: &CommonDirPath, bytes: &[u8]) -> Verified {
    let mut chain = Chain::new();
    match chain.segment(segment, bytes, true) {
        Ok(torn_tail) => Verified {
            chain,
            torn_tail,
            stopped: None,
        },
        Err(stopped) => Verified {
            chain,
            torn_tail: None,
            stopped: Some(*stopped),
        },
    }
}
