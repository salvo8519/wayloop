//! Wayloop schemas: the Rust types of the contracts (ADR 0009, ADR 0028).
//!
//! The JSON schemas under `schemas/` are the contract of the engine. They are generated from
//! the types of this crate and committed as snapshots (ADR 0030), so that the core, the runtime
//! and every adapter read and write the same shapes.
//!
//! The crate is pure: it performs no I/O and holds no decision logic, because `wayloop-core`
//! is built on it. It depends only on the crates of its reviewed allowlist, checked by
//! `scripts/check_core_io.py`; I/O of the standard library in its source is refused by the
//! Clippy lints forbidden below, with the paths listed in the `clippy.toml` of the workspace.
//! It holds the error report of ADR 0009 C3 and the envelope of C1, generic over the data of a
//! command, with the exit codes of C7; the artifacts of SPEC-0001 built on one common type
//! ([`artifact`]), with the steps of the issue cycle that the hand-over records ([`IssueStep`]);
//! the inputs pull request and commit ([`input`]); the input and the data of the command
//! `validate` ([`validate`]) and of the other commands ([`commands`]); the configuration of a
//! project and its layers ([`config`]); the change a dry run lists ([`planned`]); and the value
//! forms they share, one type each ([`value`]), with numbers read by value ([`number`]); the
//! digests ([`hash`]), the time of the ledger ([`time`]) and the two units of tokens
//! ([`tokens`]); the header of the ledger events ([`event`]) and the contract enums of the state
//! machine ([`state`]). Every
//! contract type derives its JSON Schema; [`contract`] generates it inside the subset that the
//! core interprets, with the named formats of [`Format`] (ADR 0030). Closed enums and static
//! identifiers are written once with the macros of [`ident`], text and number forms with the
//! macros of [`value`].

// I/O is refused by the compiler: these lints read the clippy.toml of the workspace, and
// forbid, unlike deny, cannot be lifted by an inner allow. `scripts/check_core_io.py` keeps
// them here.
#![forbid(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::dbg_macro,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]

pub mod artifact;
pub mod commands;
pub mod config;
pub mod contract;
mod cycle;
mod envelope;
mod error;
pub mod event;
#[cfg(any(test, feature = "examples"))]
pub mod examples;
#[cfg(test)]
mod fixtures;
mod format;
pub mod hash;
pub mod ident;
pub mod input;
pub mod number;
pub mod planned;
pub mod result;
pub mod state;
pub mod time;
pub mod tokens;
pub mod validate;
pub mod value;

pub use cycle::IssueStep;
pub use envelope::{
    CLOCK_BEHIND, Check, DefaultApplied, DefaultReason, Diagnostics, ENVELOPE_VERSION, ENVIRONMENT,
    Envelope, ExitCode, INPUT_UNREADABLE, INTERNAL_ERROR, LEDGER_LOCKED, LEDGER_MISSING, Meta,
    NotDone, NotDoneReason, Outcome, STORAGE_FAILED, USAGE,
};
pub use error::{
    BROKEN_CHAIN, BrokenLine, CHECK_UNEXPECTED, CHECKLIST_CONFIRMATION_MISSING,
    CHECKLIST_ITEM_INVALID, CHECKLIST_ITEMS_UNCHECKED, CHECKS_INCOMPLETE, CONTEXT_NOT_FRESH,
    CheckoutHolder, Code, ENTRY_CHECKLIST_INCOMPLETE, EVENT_KIND_UNKNOWN, EVENT_SCHEMA,
    EVENT_TOO_LARGE, EVENT_VERSION_UNKNOWN, Error, ErrorReport, Found, FoundCode, HEAD_UNCHANGED,
    KeptErrors, LEDGER_CHAIN_BROKEN, LEDGER_FORMAT_UNKNOWN, LEDGER_GENESIS, LEDGER_HASH_MISMATCH,
    LEDGER_LINE_MALFORMED, LEDGER_SEQUENCE_GAP, LEDGER_TIME_ORDER, MinimumEngineVersion, Pointer,
    QUESTION_BELOW_THRESHOLD, QUESTION_LIMIT, RESULT_HEAD_MISMATCH, Reason, Related, Source,
    UNSUPPORTED, VERIFY_CHECKS_EMPTY,
};
pub use format::{
    ARTIFACT_ID_FORMATS, CURRENCY_CHARS, Format, POLICY_NAME_MAX_CHARS, UUID_CHARS,
    artifact_id_format,
};
