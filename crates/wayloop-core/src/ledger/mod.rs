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
//! - [`layout`] spells the folders and files of the ledger under `<git common dir>/wayloop/`
//!   (R24, section Storage).
//! - [`load`] folds the verified events into the state as the writer reads them, and drafts the
//!   repair of a torn tail (R18, R20).
//! - [`projection`] renders the projection `state.yaml` as YAML text (R25, section Storage).
//! - [`retry`] answers a command already recorded (R52).
//! - [`clock`] decides the time an event is recorded at from the time given to the writer (R27).
//!
//! The codes of the ledger and the shape of their `found` are contract values of
//! `wayloop-schemas` (SPEC-0003, Errors; ADR 0030 G1), re-exported here; the runtime reads,
//! writes and flushes the files, and decides nothing (ADR 0006).

use core::num::NonZeroU64;

use wayloop_schemas::event::kinds::LINE_LIMIT_MIN_BYTES;
use wayloop_schemas::event::values::ByteLimit;
pub use wayloop_schemas::{
    BROKEN_CHAIN, BrokenLine, EVENT_KIND_UNKNOWN, EVENT_SCHEMA, EVENT_TOO_LARGE,
    EVENT_VERSION_UNKNOWN, LEDGER_CHAIN_BROKEN, LEDGER_FORMAT_UNKNOWN, LEDGER_GENESIS,
    LEDGER_HASH_MISMATCH, LEDGER_LINE_MALFORMED, LEDGER_SEQUENCE_GAP, LEDGER_TIME_ORDER,
    UNSUPPORTED,
};
/// The codes of the environment of the ledger, exit code 3, in the one table of exit codes of the
/// envelope (`wayloop_schemas::ENVIRONMENT`).
pub use wayloop_schemas::{CLOCK_BEHIND, LEDGER_LOCKED, LEDGER_MISSING, STORAGE_FAILED};
use wayloop_schemas::{Code, Error, Pointer, Reason};

pub mod checklist;
pub mod clock;
pub mod encode;
pub mod layout;
pub mod load;
pub mod projection;
pub mod retry;
pub mod verify;

/// The code of the warning of a torn tail repaired by the writer, with the reason `syntax`
/// (SPEC-0003 R20, Errors).
pub const LEDGER_TORN_TAIL: Code = Code::new("ledger_torn_tail");

/// The code of the warning of a projection `state.yaml` that differs from the projection of the
/// state, which the writer rewrites, with the reason `conflict` (SPEC-0003 R25, Errors).
pub const PROJECTION_MISMATCH: Code = Code::new("projection_mismatch");

/// The code of the warning of a projection `state.yaml` that could not be rewritten after the
/// events of a write were flushed, with the reason `state`: the write succeeds, since the ledger
/// is the source of truth, and the next append rebuilds the projection (SPEC-0003 R25; #528,
/// decided by the maintainer on 2026-12-27; code proposed by the orchestrator on 2026-12-27,
/// submitted to the maintainer with the merge).
pub const PROJECTION_NOT_CURRENT: Code = Code::new("projection_not_current");

/// The seconds a writer waits for the lock of the ledger before it fails with
/// [`LEDGER_LOCKED`], unless `lock_timeout_seconds` of `[ledger]` in `wayloop.toml` says
/// otherwise (SPEC-0003, Budgets).
pub const LOCK_TIMEOUT_SECONDS: u64 = 10;

/// The error of a command that finds no ledger (R63).
#[must_use]
pub fn missing() -> Error {
    Error::new(
        LEDGER_MISSING,
        "No ledger exists under the folder wayloop of the git common directory; `wayloop init` \
         creates it.",
        Pointer::root(),
        Reason::Missing,
    )
}

/// The error of an `operation` of the storage of the ledger on `path`, relative to the folder
/// `wayloop`, that the file system refused with `detail` (SPEC-0003 R62;
/// #50, decided by the maintainer on 2026-12-20).
#[must_use]
pub fn storage_failed(operation: &str, path: &str, detail: &str) -> Error {
    Error::new(
        STORAGE_FAILED,
        format!(
            "The storage of the ledger refused the operation {operation} on {}: {detail}. What \
             was not flushed is not recorded; run the command again once the cause is removed.",
            layout::common_dir_path(path).as_str()
        ),
        Pointer::root(),
        Reason::State,
    )
}

/// The error of a writer that waited `seconds` for the lock of the ledger (R18).
#[must_use]
pub fn locked(seconds: u64) -> Error {
    Error::new(
        LEDGER_LOCKED,
        format!(
            "Another writer held the lock of the ledger for more than {seconds} seconds, the \
             value of lock_timeout_seconds."
        ),
        Pointer::root(),
        Reason::State,
    )
}

/// The version of the format of the lines that this engine writes and reads: the
/// `format_version` of the genesis event (SPEC-0003 R23). A ledger of another version is
/// refused with [`LEDGER_FORMAT_UNKNOWN`].
pub const FORMAT_VERSION: u64 = 1;

/// The line limit of a ledger that this engine creates, in bytes, the final line feed included:
/// the `line_limit_bytes` that `wayloop init` writes in the genesis event (SPEC-0003 Q5, AC12),
/// 65,536 bytes. A ledger keeps the limit of its genesis event; this value is never read for a
/// ledger that exists, nor for the genesis event itself, which is measured against
/// `LINE_LIMIT_MIN_BYTES` ([`line_limit`]).
pub const LINE_LIMIT: ByteLimit = ByteLimit::new(NonZeroU64::MIN.saturating_add(65_535));

/// [`LINE_LIMIT`] as a number, for the genesis event that records it.
pub const LINE_LIMIT_BYTES: u64 = LINE_LIMIT.get().get();

/// The members of an event that finishing writes and verification reads, spelt as `Event`,
/// `LedgerCreated` and `MinEngineVersionRaised` of `wayloop-schemas` serialise them; a test of
/// this module keeps them equal to the members of serialised events.
pub mod member {
    pub use wayloop_schemas::contract::rules::{KIND, SCHEMA_VERSION};

    /// The position of the event in the ledger (SPEC-0003 R60).
    pub const SEQ: &str = "seq";
    /// When the writer recorded the event (SPEC-0003 R27).
    pub const RECORDED_AT: &str = "recorded_at";
    /// The payload of the kind.
    pub const PAYLOAD: &str = "payload";
    /// The hash of the previous event (SPEC-0003 R2).
    pub const PREV_HASH: &str = "prev_hash";
    /// The hash of the event (SPEC-0003 R58).
    pub const HASH: &str = "hash";
    /// The minimum engine version of `ledger_created` and `min_engine_version_raised` (R22).
    pub const MIN_ENGINE_VERSION: &str = "min_engine_version";
    /// The format version of `ledger_created` (R23).
    pub const FORMAT_VERSION: &str = "format_version";
    /// The hash algorithm of `ledger_created` (R23).
    pub const HASH_ALGORITHM: &str = "hash_algorithm";
    /// The canonical form of `ledger_created` (R23).
    pub const CANONICALIZATION: &str = "canonicalization";
    /// The line limit of `ledger_created` (R23, R59).
    pub const LINE_LIMIT_BYTES: &str = "line_limit_bytes";
}

/// The most bytes of a line, its final line feed included, given the line limit of the ledger,
/// `None` for the genesis event, whose own limit is not read yet: the genesis event is measured
/// against the least limit of any ledger, [`LINE_LIMIT_MIN_BYTES`]. One rule, which finishing
/// and verification both read (SPEC-0003, Hashing rule, step 2; #441, decided by the maintainer
/// on 2026-12-06, review of #442).
#[must_use]
pub fn line_limit(of_the_ledger: Option<u64>) -> u64 {
    of_the_ledger.unwrap_or(LINE_LIMIT_MIN_BYTES)
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU64;

    use serde_json::{Value, json};
    use wayloop_schemas::event::kinds::{LeaseRenewed, LedgerCreated, MinEngineVersionRaised};
    use wayloop_schemas::event::{Actor, ActorKind, Event, EventKind, Seq};
    use wayloop_schemas::hash::Sha256;
    use wayloop_schemas::time::Timestamp;
    use wayloop_schemas::value::{ActorId, SchemaVersion};

    use super::member;

    /// The names of the members of `value`, an object.
    fn names(value: &Value) -> Vec<String> {
        value.as_object().unwrap().keys().cloned().collect()
    }

    #[test]
    fn the_members_are_spelt_as_the_event_contracts_write_them() {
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
        let header = names(&serde_json::to_value(event).unwrap());
        for name in [
            member::SEQ,
            member::KIND,
            member::SCHEMA_VERSION,
            member::RECORDED_AT,
            member::PAYLOAD,
            member::PREV_HASH,
            member::HASH,
        ] {
            assert!(header.iter().any(|m| m == name), "{name} in {header:?}");
        }
        let genesis: LedgerCreated = serde_json::from_value(json!({
            "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54", "format_version": 1,
            "hash_algorithm": "sha256", "canonicalization": "rfc8785",
            "line_limit_bytes": 65536, "min_engine_version": "0.1.0"
        }))
        .unwrap();
        let mut members = vec![
            member::CANONICALIZATION,
            member::FORMAT_VERSION,
            member::HASH_ALGORITHM,
            "ledger_id",
            member::LINE_LIMIT_BYTES,
            member::MIN_ENGINE_VERSION,
        ];
        members.sort_unstable();
        assert_eq!(names(&serde_json::to_value(genesis).unwrap()), members);
        let raised: MinEngineVersionRaised = serde_json::from_value(json!({
            "min_engine_version": "0.3.0", "kind": "future_kind", "schema_version": 1
        }))
        .unwrap();
        let raised = names(&serde_json::to_value(raised).unwrap());
        assert!(raised.iter().any(|m| m == member::MIN_ENGINE_VERSION));
    }
}
