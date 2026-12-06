//! The ledger in the core (SPEC-0003): the lines of the ledger and their hash chain, and the
//! folds that compare an event with the events before it.
//!
//! - [`encode`] finishes the events to append: it numbers them, chains them, checks their
//!   numbers and their size, hashes them and writes their lines (SPEC-0003 R2, R29, R58 to R60;
//!   SPEC-0002 R1).
//! - [`verify`] checks the lines of a ledger in the order of the hashing rule, and stops at the
//!   first line that fails with every error of that line (R4, R22, R23, R57 to R60).
//! - [`checklist`] keeps the rules of SPEC-0003 R64, which a contract type cannot keep since a
//!   type reads one event; the loader reports its refusals with the code [`EVENT_SCHEMA`] and
//!   the reason `conflict`, as it reports a refusal of `Rules` of `wayloop-schemas`.
//!
//! The codes of the ledger are defined here once, with the shape of their `found` (SPEC-0003,
//! Errors); the runtime reads, writes and flushes the files, and decides nothing (ADR 0006).

use serde_json::{Map, Value};

use wayloop_schemas::event::Seq;
use wayloop_schemas::hash::Revision;
use wayloop_schemas::{Code, Found, FoundCode};

pub mod checklist;
pub mod encode;
pub mod verify;

/// The version of the format of the lines that this engine writes and reads: the
/// `format_version` of the genesis event (SPEC-0003 R23). A ledger of another version is
/// refused with [`LEDGER_FORMAT_UNKNOWN`].
pub const FORMAT_VERSION: u64 = 1;

/// The line limit of a ledger that this engine creates, in bytes, the final line feed included:
/// the `line_limit_bytes` that `wayloop init` writes in the genesis event (SPEC-0003 Q5, AC12).
/// A ledger keeps the limit of its genesis event; this value is never read for a ledger that
/// exists.
pub const LINE_LIMIT_BYTES: u64 = 65_536;

/// The members of the header of an event that finishing writes and verification reads, spelt as
/// `Event` of `wayloop-schemas` serialises them; a test of this module keeps them equal to the
/// members of a serialised event.
pub mod member {
    /// The position of the event in the ledger (SPEC-0003 R60).
    pub const SEQ: &str = "seq";
    /// The kind of the event (SPEC-0003 R22).
    pub const KIND: &str = "kind";
    /// The version of the schema of the kind (SPEC-0003 R22).
    pub const SCHEMA_VERSION: &str = "schema_version";
    /// When the writer recorded the event (SPEC-0003 R27).
    pub const RECORDED_AT: &str = "recorded_at";
    /// The payload of the kind.
    pub const PAYLOAD: &str = "payload";
    /// The hash of the previous event (SPEC-0003 R2).
    pub const PREV_HASH: &str = "prev_hash";
    /// The hash of the event (SPEC-0003 R58).
    pub const HASH: &str = "hash";
}

/// The code of an event to append that breaks its contract: here, a number whose value is not
/// an integer (reason `type`) or an integer beyond `SAFE_INTEGER` in magnitude (reason `range`),
/// at the pointer of the number (SPEC-0003 R29, Errors). It carries no `found`.
pub const EVENT_SCHEMA: Code = Code::new("event_schema");

/// The code of an event whose line would exceed the line limit of the ledger, with the reason
/// `length` (SPEC-0003 R59, Errors): `decide` records a result whose event would exceed it as
/// `result_rejected` and refuses a command. It carries no `found`.
pub const EVENT_TOO_LARGE: Code = Code::new("event_too_large");

/// The code of a stored line that is over the line limit (reason `length`, not parsed), that is
/// not UTF-8, not JSON or not canonical, or that ends without a line feed where a line feed is
/// required (reason `syntax`), or that holds a number whose value is not an integer (reason
/// `type`) (SPEC-0003 R59, R29, Integrity). The chain is broken.
pub const LEDGER_LINE_MALFORMED: FoundCode<BrokenLine> = FoundCode::new("ledger_line_malformed");

/// The code of a line whose stored `hash` is not the hash of the event, with the reason
/// `conflict` and the computed hash in `expected` (SPEC-0003 R58). The chain is broken.
pub const LEDGER_HASH_MISMATCH: FoundCode<BrokenLine> = FoundCode::new("ledger_hash_mismatch");

/// The code of a line whose `seq` is not one more than the `seq` of the line before it, with the
/// reason `range` and the expected `seq` in `expected` (SPEC-0003 R60). The chain is broken.
pub const LEDGER_SEQUENCE_GAP: FoundCode<BrokenLine> = FoundCode::new("ledger_sequence_gap");

/// The code of a line whose `prev_hash` is not the `hash` of the line before it, with the reason
/// `conflict` and that hash in `expected` (SPEC-0003 R2, R4). The chain is broken.
pub const LEDGER_CHAIN_BROKEN: FoundCode<BrokenLine> = FoundCode::new("ledger_chain_broken");

/// The code of a ledger whose first event is not the genesis event (reason `missing`, the kind
/// of the genesis event in `expected`) or that holds a second one (reason `conflict`)
/// (SPEC-0003 R57). The chain is broken.
pub const LEDGER_GENESIS: FoundCode<BrokenLine> = FoundCode::new("ledger_genesis");

/// The code of a line whose `recorded_at` is earlier than that of the line before it, with the
/// reason `range` (SPEC-0003 R27, Integrity). The chain is broken.
pub const LEDGER_TIME_ORDER: FoundCode<BrokenLine> = FoundCode::new("ledger_time_order");

/// The code of a genesis event whose format version, hash algorithm, canonical form or line
/// limit the engine does not know, with the reason `enum` and the known values in `expected`
/// (SPEC-0003 R23). Loading stops. It carries no `found`.
pub const LEDGER_FORMAT_UNKNOWN: Code = Code::new("ledger_format_unknown");

/// The code of an event of a kind the engine does not register, with the reason `enum` and the
/// registered kinds in `expected` (SPEC-0003 R22). Loading stops. It carries no `found`.
pub const EVENT_KIND_UNKNOWN: Code = Code::new("event_kind_unknown");

/// The code of an event of a version of its kind the engine does not know, with the reason
/// `enum` and the known versions in `expected` (SPEC-0003 R22). Loading stops. It carries no
/// `found`.
pub const EVENT_VERSION_UNKNOWN: Code = Code::new("event_version_unknown");

/// The `found` of every code whose effect is a broken chain (SPEC-0003 R4, Errors): the value
/// found at the pointer, a scalar, absent when the line does not parse or the value is not a
/// scalar; the `seq` of the line as stored, absent when it cannot be read; and the revision of
/// the last valid event, absent when no event before the line is valid.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrokenLine {
    value: Option<Value>,
    seq: Option<Seq>,
    revision: Option<Revision>,
}

impl BrokenLine {
    /// The shape with `value` when it is a scalar (a string, a number or a boolean), `seq` and
    /// `revision`.
    #[must_use]
    pub fn new(value: Option<&Value>, seq: Option<Seq>, revision: Option<Revision>) -> Self {
        let value = value
            .filter(|value| matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_)))
            .cloned();
        Self {
            value,
            seq,
            revision,
        }
    }
}

impl Found for BrokenLine {
    fn found(&self) -> Value {
        let mut found = Map::new();
        if let Some(value) = &self.value {
            found.insert("value".to_owned(), value.clone());
        }
        if let Some(seq) = self.seq {
            found.insert(member::SEQ.to_owned(), seq.get().into());
        }
        if let Some(revision) = &self.revision {
            found.insert("revision".to_owned(), revision.as_str().into());
        }
        Value::Object(found)
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU64;

    use serde_json::json;
    use wayloop_schemas::Found;
    use wayloop_schemas::event::kinds::LeaseRenewed;
    use wayloop_schemas::event::{Actor, ActorKind, Event, EventKind, Seq};
    use wayloop_schemas::hash::{Revision, Sha256};
    use wayloop_schemas::time::Timestamp;
    use wayloop_schemas::value::{ActorId, SchemaVersion};

    use super::{BrokenLine, member};

    #[test]
    fn the_members_of_the_header_are_spelt_as_the_event_contract_writes_them() {
        let event = Event {
            seq: Seq::new(3),
            kind: EventKind::new("lease_renewed"),
            schema_version: SchemaVersion::new(NonZeroU64::MIN),
            recorded_at: Timestamp::parse("2027-01-15T09:00:00Z").unwrap(),
            actor: Actor {
                kind: ActorKind::Engine,
                id: ActorId::new("wayloop"),
            },
            session: None,
            issue: None,
            cause: None,
            payload: LeaseRenewed {},
            prev_hash: Sha256::from_digest(&[0; 32]),
            hash: Sha256::from_digest(&[1; 32]),
        };
        let written = serde_json::to_value(event).unwrap();
        let members: Vec<&str> = written
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        for name in [
            member::SEQ,
            member::KIND,
            member::SCHEMA_VERSION,
            member::RECORDED_AT,
            member::PAYLOAD,
            member::PREV_HASH,
            member::HASH,
        ] {
            assert!(members.contains(&name), "{name} in {members:?}");
        }
    }

    #[test]
    fn the_found_of_a_broken_line_holds_a_scalar_and_leaves_out_what_is_absent() {
        let revision = Revision::new(Sha256::from_digest(&[2; 32]));
        let found = BrokenLine::new(
            Some(&json!("abc")),
            Some(Seq::new(4)),
            Some(revision.clone()),
        );
        assert_eq!(
            found.found(),
            json!({"value": "abc", "seq": 4, "revision": revision.as_str()})
        );
        assert_eq!(
            BrokenLine::new(Some(&json!({"a": 1})), None, None).found(),
            json!({})
        );
        assert_eq!(BrokenLine::new(None, None, None).found(), json!({}));
    }
}
