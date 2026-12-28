//! The envelope of every command result (ADR 0009 C1, with its amendments of 2026-11-19 and
//! 2026-11-20) and the exit codes of C7.
//!
//! The types are contract types: they live in this crate, the core fills them and re-exports
//! them. [`Envelope<D>`] is generic over `D`, the data type of one command, and every other
//! part of it is defined once here or in the error report (ADR 0030 G1). The envelope is
//! `{command, data | error, diagnostics {warnings, not_done, checks}, meta {engine_version,
//! envelope_version, command_version, input_hash, dry_run, defaults_applied, revision?}}`, where
//! `revision` is written only by a command that reads state (SPEC-0004 R12). A result that
//! succeeded has `data` and no `error`; a refused or failed one, and one stopped because the
//! channel was not used as documented or could not read the input, has `error`, the
//! [`ErrorReport`], and no `data` (SPEC-0004 R18). A failure is told apart from a refusal by the
//! reason `internal` of its errors (C3, amended on 2026-11-20) and by its exit code: 5 for a
//! failure, 1 for a refusal; a usage error and an unreadable input by their codes, [`USAGE`] and
//! [`INPUT_UNREADABLE`], and their exit codes 2 and 3 (SPEC-0004, Errors). Lists are always
//! written, `[]` when empty (C2). Every identifier is a stable `snake_case` value, and clients
//! accept values they do not know (C5). Nothing in the envelope depends on the machine or the
//! moment: it has no field for a clock time, a host name or an absolute path (SPEC-0004 R15), and
//! the values the engine writes in it come from the input, the command and the engine version
//! only.

use core::num::NonZeroU32;
use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::contract::rules;
use crate::error::DOCUMENT_INDEX;
use crate::hash::{Revision, Sha256};
use crate::{Code, Error, ErrorReport, Pointer, Reason, Source};

/// The channel was not used as documented, for example a command line its adapter does not
/// understand: reason `syntax`, exit code 2 (SPEC-0004, Errors). A code of the envelope, not of
/// one command: the exit code of an envelope depends on it.
pub const USAGE: Code = Code::new("usage");

/// The channel could not read the input from the environment, for example a file that does not
/// exist (reason `missing`) or cannot be read (reason `state`): exit code 3 (SPEC-0004, Errors).
/// A code of the envelope, not of one command: the exit code of an envelope depends on it.
pub const INPUT_UNREADABLE: Code = Code::new("input_unreadable");

/// A command that reads or writes the ledger and finds none under `<git common dir>/wayloop/`,
/// with the reason `missing` (SPEC-0003 R63, Errors): exit code 3.
pub const LEDGER_MISSING: Code = Code::new("ledger_missing");

/// A writer that waited longer than `lock_timeout_seconds` for the lock of the ledger, with the
/// reason `state` (SPEC-0003 R18, Errors): exit code 3.
pub const LEDGER_LOCKED: Code = Code::new("ledger_locked");

/// An operation of the storage of the ledger (SPEC-0003 R62: lock, list, read, create, append,
/// flush, truncate, rename) that the file system refused, with the reason `state`; what was not
/// flushed is not acknowledged: exit code 3 (#50, decided by the maintainer on 2026-12-20).
pub const STORAGE_FAILED: Code = Code::new("storage_failed");

/// A write whose given time is earlier than the last event of the ledger by more than the lease
/// of a session, with the reason `range` (SPEC-0003 R27, Errors): the clock of the writer is
/// wrong, exit code 3 (SPEC-0004, Errors).
pub const CLOCK_BEHIND: Code = Code::new("clock_behind");

/// The codes that are always an error of the environment, the one table of exit code 3 (ADR 0009
/// C7): the input could not be read, or the ledger is missing, locked, its storage failed or the
/// clock given to its writer is behind it. A code of this table is never a refusal of the input.
/// `ledger_storage_unsupported` (SPEC-0003 R51, exit code 3) joins it when R51 is built. A code
/// outside this table has exit code 3 only on an error whose source is a line of the ledger,
/// which only the verifier of the ledger sets (SPEC-0004 R23, R40 class 7; #500, decided by the
/// maintainer on 2026-12-22).
pub const ENVIRONMENT: [&Code; 5] = [
    &INPUT_UNREADABLE,
    &LEDGER_MISSING,
    &LEDGER_LOCKED,
    &STORAGE_FAILED,
    &CLOCK_BEHIND,
];

/// The engine could not compute the result; the input may be valid. Its errors have the reason
/// `internal` and the command exits with code 5 (ADR 0009 C3, C7). A code of the envelope, not
/// of one command, built by [`Error::internal`].
pub const INTERNAL_ERROR: Code = Code::new("internal_error");

/// Version of the shape of the envelope, written in `meta.envelope_version`. It changes only
/// with a breaking change of the envelope itself (ADR 0009 C5).
pub const ENVELOPE_VERSION: NonZeroU32 = NonZeroU32::MIN;

/// Exit codes of the command line (ADR 0009 C7). An exit code is a number by contract, never
/// spelt: [`ExitCode::code`] is the one source of each number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExitCode {
    /// 0: the command succeeded.
    Success,
    /// 1: the input was refused.
    InputError,
    /// 2: the command line was not understood.
    UsageError,
    /// 3: the environment failed: a file, the network or an output stream.
    EnvironmentError,
    /// 4: the loop stopped at a gate and waits for a person.
    StoppedAtGate,
    /// 5: a computation or internal error of the engine.
    InternalError,
}

impl ExitCode {
    /// All exit codes, in the order of C7.
    pub const ALL: [ExitCode; 6] = [
        ExitCode::Success,
        ExitCode::InputError,
        ExitCode::UsageError,
        ExitCode::EnvironmentError,
        ExitCode::StoppedAtGate,
        ExitCode::InternalError,
    ];

    /// The number the process exits with.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            ExitCode::Success => 0,
            ExitCode::InputError => 1,
            ExitCode::UsageError => 2,
            ExitCode::EnvironmentError => 3,
            ExitCode::StoppedAtGate => 4,
            ExitCode::InternalError => 5,
        }
    }
}

crate::static_id! {
    /// Why the engine applied a default: a stable `snake_case` identifier, the field `reason` of an
    /// entry of `meta.defaults_applied`. Each value is a constant of the core, documented with the
    /// command that applies it; it is not a reason of C3. It serialises as its identifier.
    pub struct DefaultReason;
}

/// A default the engine applied on behalf of the caller (ADR 0009 C2): an entry of
/// `meta.defaults_applied`, `{pointer, value, reason, message, document}`. `message` and
/// `document` are optional and left out of the serialised form when not given. The value
/// applied is never null: null means not given (C2). `document` has the meaning it has in an
/// error (ADR 0009, amended on 2026-11-25).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DefaultApplied {
    /// RFC 6901 pointer to where the default applies: into the document given by `document`
    /// for a default of a document, from the root of the input otherwise. With the reason
    /// `current_command_version`, the pointer `""` designates the context of the command, its
    /// version, which has no place in the input. With the reason `engine_default`, a pointer
    /// into a section of the configuration names the key of the effective configuration that
    /// the command read, whichever layer gave the section, not a member of the input: `/policy`
    /// for `wayloop validate` and `wayloop init`, and `/limits`, `/budgets` and `/ledger_budgets`
    /// for `wayloop init` (SPEC-0002 R53). One case is open: the default `feat` of a first claim at
    /// `/branch_type`, which points into no input, since the input of a claim holds no task
    /// (#539).
    pointer: Pointer,
    /// The value applied.
    #[serde(deserialize_with = "not_null")]
    #[schemars(with = "Value")]
    value: Value,
    /// Stable `snake_case` identifier of why the default applies, documented with the command
    /// that applies it.
    reason: DefaultReason,
    /// Why the default applies, for a person; absent when not given.
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    /// The document the default belongs to: see [`DOCUMENT_INDEX`].
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(description = DOCUMENT_INDEX)]
    document: Option<u64>,
}

/// Reads a value and refuses null, which means not given (ADR 0009 C2).
fn not_null<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Value, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Err(D::Error::custom("the value applied is null")),
        value => Ok(value),
    }
}

impl DefaultApplied {
    /// The default `value` applied at `pointer` of the input, for `reason`; `None` when `value`
    /// is null, which means not given (ADR 0009 C2): a default is a value.
    #[must_use]
    pub fn new(pointer: Pointer, value: impl Into<Value>, reason: DefaultReason) -> Option<Self> {
        let value = value.into();
        (!value.is_null()).then_some(Self {
            pointer,
            value,
            reason,
            message: None,
            document: None,
        })
    }

    /// The entry of the document at `index`, from 0, of the input array `documents`: its
    /// `pointer` is then relative to that document, as for an error (SPEC-0004 R2).
    #[must_use]
    pub const fn with_document(mut self, index: u64) -> Self {
        self.document = Some(index);
        self
    }

    /// The index of the document the default belongs to; `None` for a default of the input
    /// itself.
    #[must_use]
    pub const fn document(&self) -> Option<u64> {
        self.document
    }

    /// The entry with a `message` for a person.
    #[must_use]
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Where in the input the default applies.
    #[must_use]
    pub const fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    /// The value applied.
    #[must_use]
    pub const fn value(&self) -> &Value {
        &self.value
    }

    /// Why the default applies.
    #[must_use]
    pub const fn reason(&self) -> &DefaultReason {
        &self.reason
    }

    /// Why the default applies, for a person; `None` when not given.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }
}

crate::static_id! {
    /// A check of the engine: a stable `snake_case` identifier, written in `diagnostics.checks`
    /// and in `diagnostics.not_done`. Each value is a constant of the core, documented with the
    /// command that runs it. It serialises as its identifier.
    pub struct Check;
}

crate::contract_enum! {
    /// Why a check was not run: the field `reason` of an entry of `diagnostics.not_done`. It
    /// serialises as its identifier; clients accept values they do not know (C5).
    pub enum NotDoneReason {
        /// The part of the engine that runs the check is not built yet.
        NotBuilt = "not_built",
        /// The input the check needs was not given, for example the base revision of a status
        /// check.
        InputAbsent = "input_absent",
    }
}

/// A check the engine did not run, and why: an entry of `diagnostics.not_done`,
/// `{check, reason}`.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct NotDone {
    /// Identifier of the check, documented with the command that runs it.
    check: Check,
    /// Why the check was not run.
    reason: NotDoneReason,
}

impl NotDone {
    /// The `check` not run, for `reason`.
    #[must_use]
    pub const fn new(check: Check, reason: NotDoneReason) -> Self {
        Self { check, reason }
    }

    /// The check not run.
    #[must_use]
    pub const fn check(&self) -> &Check {
        &self.check
    }

    /// Why it was not run.
    #[must_use]
    pub const fn reason(&self) -> NotDoneReason {
        self.reason
    }
}

/// What the result of a command is: its data, of type `D`, a refusal of the input, or an
/// internal error. It is built only through its constructors, which refuse what the contract
/// does not define, so that every outcome is written in a form its reader accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome<D>(Kind<D>);

/// The three outcomes, private so that each is built through its check.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind<D> {
    Success(D),
    Refused(ErrorReport),
    Failed(ErrorReport),
    Unusable(ErrorReport),
    Environment(ErrorReport),
}

/// Whether `error` is a failure of the engine rather than a refusal of the input.
fn is_internal(error: &Error) -> bool {
    error.reason() == Reason::Internal
}

/// Whether `error` stops the command before or outside its decision: a usage error or an error
/// of the environment; a code of the table [`ENVIRONMENT`] is never a failure of the engine.
fn is_stop(error: &Error) -> bool {
    *error.code() == USAGE || ENVIRONMENT.contains(&error.code()) || of_environment(error)
}

/// Whether `error` is an error of the environment, exit code 3: not a failure of the engine,
/// and its code is in the table [`ENVIRONMENT`] or its source is a line of the ledger, which
/// only the verifier of the ledger sets (SPEC-0004 R23, R40 class 7; #500, decided by the maintainer on 2026-12-22). Both are
/// written in the envelope, so that every channel reads the exit code from the envelope alone.
fn of_environment(error: &Error) -> bool {
    !is_internal(error)
        && (ENVIRONMENT.contains(&error.code())
            || matches!(error.location(), Some(Source::Ledger { .. })))
}

/// Whether every error of `report` has the code `code`.
fn all_coded(report: &ErrorReport, code: &Code) -> bool {
    report.errors().all(|e| e.code() == code)
}

impl<D: Serialize> Outcome<D> {
    /// The command ran and `data` is its result: exit code 0. `None` when `data` is written as
    /// null, which means not given (ADR 0009 C2), or has no JSON form, such as a map whose keys
    /// are not strings: `data` is then not a result a client can read.
    #[must_use]
    pub fn success(data: D) -> Option<Self> {
        serde_json::to_value(&data)
            .ok()
            .filter(|written| !written.is_null())
            .map(|_| Self(Kind::Success(data)))
    }
}

impl<D> Outcome<D> {
    /// The input was refused, with every error found in one pass: exit code 1. `None` when an
    /// error of `report` has the reason [`Reason::Internal`], which is a failure.
    #[must_use]
    pub fn refused(report: ErrorReport) -> Option<Self> {
        let other = report.errors().any(|e| is_internal(e) || is_stop(e));
        (!other).then(|| Self(Kind::Refused(report)))
    }

    /// The channel was not used as documented: exit code 2. `None` unless every error of
    /// `report` has the code [`USAGE`].
    #[must_use]
    pub fn unusable(report: ErrorReport) -> Option<Self> {
        all_coded(&report, &USAGE).then(|| Self(Kind::Unusable(report)))
    }

    /// The environment stopped the command: the channel could not read the input, the ledger
    /// is missing, locked, broken or unsupported, its storage failed or the clock of its writer
    /// is behind it: exit code 3. `None` unless every error of `report` has a code of
    /// [`ENVIRONMENT`] or a source of kind ledger.
    #[must_use]
    pub fn environment(report: ErrorReport) -> Option<Self> {
        let all = report.errors().all(of_environment);
        all.then(|| Self(Kind::Environment(report)))
    }

    /// The engine could not compute the result: exit code 5. `None` unless every error of
    /// `report` has the reason [`Reason::Internal`] (ADR 0009 C3, as amended on 2026-11-20).
    #[must_use]
    pub fn failed(report: ErrorReport) -> Option<Self> {
        let all_internal = report.errors().all(|e| is_internal(e) && !is_stop(e));
        all_internal.then(|| Self(Kind::Failed(report)))
    }

    /// The outcome that `report` tells, the one rule of the exit code of a report (SPEC-0004
    /// R23): a usage error when every error has the code [`USAGE`], an error of the environment
    /// when every error has a code of [`ENVIRONMENT`] or a source of kind ledger, a failure when
    /// every error has the reason `internal`, a refusal when none of these holds for any error;
    /// `None` for a report that mixes them, which the contract does not define. The engine and
    /// the reader of an envelope both use it, so that a channel reads the exit code from the
    /// envelope alone.
    #[must_use]
    pub fn of_report(report: ErrorReport) -> Option<Self> {
        if all_coded(&report, &USAGE) {
            Self::unusable(report)
        } else if report.errors().all(of_environment) {
            Self::environment(report)
        } else if report.errors().all(is_internal) {
            Self::failed(report)
        } else {
            Self::refused(report)
        }
    }

    /// A failure of the engine with the one error [`Error::internal`] of `message`: exit code
    /// 5. Always an outcome, for a caller that must give one when no other can be built.
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self(Kind::Failed(ErrorReport::single(Error::internal(message))))
    }

    /// The same outcome with its data, if any, turned by `f`; a report is kept as it is.
    #[must_use]
    pub fn map<E>(self, f: impl FnOnce(D) -> E) -> Outcome<E> {
        Outcome(match self.0 {
            Kind::Success(data) => Kind::Success(f(data)),
            Kind::Refused(report) => Kind::Refused(report),
            Kind::Failed(report) => Kind::Failed(report),
            Kind::Unusable(report) => Kind::Unusable(report),
            Kind::Environment(report) => Kind::Environment(report),
        })
    }

    /// The data of a success; `None` for a refusal or a failure.
    #[must_use]
    pub const fn data(&self) -> Option<&D> {
        match &self.0 {
            Kind::Success(data) => Some(data),
            Kind::Refused(_) | Kind::Failed(_) | Kind::Unusable(_) | Kind::Environment(_) => None,
        }
    }

    /// The error report of a refusal or a failure; `None` for a success.
    #[must_use]
    pub const fn report(&self) -> Option<&ErrorReport> {
        match &self.0 {
            Kind::Success(_) => None,
            Kind::Refused(report)
            | Kind::Failed(report)
            | Kind::Unusable(report)
            | Kind::Environment(report) => Some(report),
        }
    }

    /// The exit code of the outcome (ADR 0009 C7): 0 for a success, 1 for a refused input, 2 for
    /// a usage error, 3 for an unreadable input, 5 for an internal error. The command line exits
    /// with it and never maps outcomes itself.
    #[must_use]
    pub const fn exit_code(&self) -> ExitCode {
        match self.0 {
            Kind::Success(_) => ExitCode::Success,
            Kind::Refused(_) => ExitCode::InputError,
            Kind::Unusable(_) => ExitCode::UsageError,
            Kind::Environment(_) => ExitCode::EnvironmentError,
            Kind::Failed(_) => ExitCode::InternalError,
        }
    }
}

/// The field `diagnostics`: what the engine reports beside the result. All three lists are
/// always written, `[]` when empty.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Diagnostics {
    /// Warnings, in the shape of an error; the input is not refused for them.
    warnings: Vec<Error>,
    /// Checks the engine did not run, each with its reason.
    not_done: Vec<NotDone>,
    /// Identifiers of the checks the engine ran, documented with the command that runs them.
    checks: Vec<Check>,
}

impl Diagnostics {
    /// Diagnostics with the `warnings` found (each in the shape of an error), the checks
    /// `not_done` with their reason, and the `checks` run, each list in the order given.
    #[must_use]
    pub fn new(warnings: Vec<Error>, not_done: Vec<NotDone>, checks: Vec<Check>) -> Self {
        Self {
            warnings,
            not_done,
            checks,
        }
    }

    /// Warnings, in the shape of an error; the input is not refused for them.
    #[must_use]
    pub fn warnings(&self) -> &[Error] {
        &self.warnings
    }

    /// Checks the engine did not run, each with its reason.
    #[must_use]
    pub fn not_done(&self) -> &[NotDone] {
        &self.not_done
    }

    /// Checks the engine ran.
    #[must_use]
    pub fn checks(&self) -> &[Check] {
        &self.checks
    }
}

/// The field `meta`: how the result was produced; nothing in it depends on the machine or the
/// moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Meta {
    /// Version of the engine that produced the result.
    engine_version: String,
    /// Version of the shape of the envelope, from 1.
    envelope_version: NonZeroU32,
    /// Version of the input and output schemas of the command, from 1.
    command_version: NonZeroU32,
    /// SHA-256, in lower-case hexadecimal, of the canonical JSON (RFC 8785) of the input.
    input_hash: Sha256,
    /// Whether the command only reported the changes it would make.
    dry_run: bool,
    /// Every default the engine applied, in order (ADR 0009 C2); `[]` when none.
    defaults_applied: Vec<DefaultApplied>,
    /// The revision of the ledger the result read: the hash of its latest event, or of the last
    /// valid event while the chain is broken or the ledger regressed (ADR 0009 C6; SPEC-0004
    /// R12, SPEC-0003 R33). Absent for a command that reads no state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revision: Option<Revision>,
}

impl Meta {
    /// The meta of a result of the engine `engine_version`, for version `command_version` of
    /// the command, on the input of hash `input_hash`, with the defaults applied in order. The
    /// envelope version is [`ENVELOPE_VERSION`].
    #[must_use]
    pub fn new(
        engine_version: impl Into<String>,
        command_version: NonZeroU32,
        input_hash: Sha256,
        dry_run: bool,
        defaults_applied: Vec<DefaultApplied>,
    ) -> Self {
        Self {
            engine_version: engine_version.into(),
            envelope_version: ENVELOPE_VERSION,
            command_version,
            input_hash,
            dry_run,
            defaults_applied,
            revision: None,
        }
    }

    /// The meta with `revision`, the revision of the ledger the result read (SPEC-0004 R12): set
    /// by a command that reads state, never by another.
    #[must_use]
    pub fn with_revision(mut self, revision: Revision) -> Self {
        self.revision = Some(revision);
        self
    }

    /// Version of the engine that produced the result.
    #[must_use]
    pub fn engine_version(&self) -> &str {
        &self.engine_version
    }

    /// Version of the shape of the envelope.
    #[must_use]
    pub const fn envelope_version(&self) -> NonZeroU32 {
        self.envelope_version
    }

    /// Version of the input and output schemas of the command.
    #[must_use]
    pub const fn command_version(&self) -> NonZeroU32 {
        self.command_version
    }

    /// Hash of the canonical input.
    #[must_use]
    pub const fn input_hash(&self) -> &Sha256 {
        &self.input_hash
    }

    /// Whether the command only reported the changes it would make.
    #[must_use]
    pub const fn dry_run(&self) -> bool {
        self.dry_run
    }

    /// Every default applied, in order.
    #[must_use]
    pub fn defaults_applied(&self) -> &[DefaultApplied] {
        &self.defaults_applied
    }

    /// The revision of the ledger the result read; none for a command that reads no state.
    #[must_use]
    pub const fn revision(&self) -> Option<&Revision> {
        self.revision.as_ref()
    }
}

/// The result of one command, on every channel (ADR 0009 C1, ADR 0028), where `D` is the type
/// of the data of that command.
///
/// It serialises as `{command, data | error, diagnostics, meta}`: a success has `data` and no
/// `error`; a refusal or a failure has `error` and no `data` (SPEC-0004 R18). It is read
/// through the same members, and a document with both or neither is refused, as is a report
/// that mixes the reason `internal` with others. Its schema requires `error` when `data` is
/// absent; the subset of the core has no negation, so only the type refuses both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope<D> {
    command: String,
    outcome: Outcome<D>,
    diagnostics: Diagnostics,
    meta: Meta,
}

impl<D> Envelope<D> {
    /// The envelope of `command`, its identifier, with its outcome, diagnostics and meta.
    #[must_use]
    pub fn new(
        command: impl Into<String>,
        outcome: Outcome<D>,
        diagnostics: Diagnostics,
        meta: Meta,
    ) -> Self {
        Self {
            command: command.into(),
            outcome,
            diagnostics,
            meta,
        }
    }

    /// Identifier of the command.
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }

    /// The data, the refusal or the internal error.
    #[must_use]
    pub const fn outcome(&self) -> &Outcome<D> {
        &self.outcome
    }

    /// What the engine reports beside the result.
    #[must_use]
    pub const fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// How the result was produced.
    #[must_use]
    pub const fn meta(&self) -> &Meta {
        &self.meta
    }

    /// The exit code of its outcome: [`Outcome::exit_code`].
    #[must_use]
    pub const fn exit_code(&self) -> ExitCode {
        self.outcome.exit_code()
    }
}

impl<D: Serialize> Serialize for Envelope<D> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(4))?;
        map.serialize_entry("command", &self.command)?;
        match &self.outcome.0 {
            Kind::Success(data) => map.serialize_entry("data", data)?,
            Kind::Refused(report)
            | Kind::Failed(report)
            | Kind::Unusable(report)
            | Kind::Environment(report) => {
                map.serialize_entry("error", report)?;
            }
        }
        map.serialize_entry("diagnostics", &self.diagnostics)?;
        map.serialize_entry("meta", &self.meta)?;
        map.end()
    }
}

/// The result of one command (ADR 0009 C1): its `data` when it succeeded (exit code 0), or the
/// `error` report when its input was refused (exit code 1), the channel was not used as
/// documented (code `usage`, exit code 2), the environment stopped it (exit code 3: every
/// error has a code of the table of the environment, `input_unreadable`, `ledger_missing`,
/// `ledger_locked`, `storage_failed` or `clock_behind`, or a `source` of kind `ledger`, a line
/// of a ledger its loader refused) or the engine failed to compute it (exit code 5); what the
/// engine reports beside the result; and how the result was produced. A failure is told apart
/// from a refusal by the reason `internal` of its errors. Exactly one
/// of `data` and `error` is given; the schema checks only that `error` is given when `data` is
/// absent.
// The schema of `Envelope<D>`, in the shape its serialiser writes, and the form it is read
// from. The subset of the core has no negation, so the schema cannot refuse both members; the
// type does. The name of the schema is `Envelope` whatever `D`: each schema holds one envelope.
#[derive(Deserialize, JsonSchema)]
#[schemars(rename = "Envelope", transform = error_without_data)]
struct EnvelopeForm<D> {
    /// Identifier of the command.
    command: String,
    /// The result of the command; absent when the command did not succeed.
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<D>,
    /// Every error found in one pass; absent when the command succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ErrorReport>,
    /// What the engine reports beside the result.
    diagnostics: Diagnostics,
    /// How the result was produced.
    meta: Meta,
}

/// `error` is required when `data` is absent.
fn error_without_data(schema: &mut Schema) {
    rules::require_if_absent(schema, "data", &["error"]);
}

impl<D: JsonSchema> JsonSchema for Envelope<D> {
    fn schema_name() -> Cow<'static, str> {
        EnvelopeForm::<D>::schema_name()
    }

    fn schema_id() -> Cow<'static, str> {
        EnvelopeForm::<D>::schema_id()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        EnvelopeForm::<D>::json_schema(generator)
    }
}

/// Reads an envelope and refuses one with both `data` and `error` or neither, data that the
/// type writes as null, or a report that mixes the reason `internal` with others: what
/// [`Outcome`] refuses at construction. The outcome is read with [`Outcome::of_report`], the
/// rule the engine applies, so that an envelope read back has the exit code it was written with.
impl<'de, D: Deserialize<'de> + Serialize> Deserialize<'de> for Envelope<D> {
    fn deserialize<De: Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
        let form = EnvelopeForm::<D>::deserialize(deserializer)?;
        let outcome = match (form.data, form.error) {
            (Some(data), None) => Outcome::success(data).ok_or_else(|| {
                De::Error::custom("the data of a success is written as null or not at all")
            })?,
            (None, Some(report)) => Outcome::of_report(report).ok_or_else(|| {
                De::Error::custom(
                    "the errors of a report all have the reason `internal`, or none has",
                )
            })?,
            _ => {
                return Err(De::Error::custom(
                    "an envelope has exactly one of `data` and `error`",
                ));
            }
        };
        Ok(Self {
            command: form.command,
            outcome,
            diagnostics: form.diagnostics,
            meta: form.meta,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Check, DefaultApplied, DefaultReason, Diagnostics, ENVELOPE_VERSION, ENVIRONMENT, Envelope,
        EnvelopeForm, ExitCode, INTERNAL_ERROR, Meta, NotDone, NotDoneReason, Outcome,
    };
    use crate::fixtures::{Counted, INVALID_INPUT, at, unknown_then_missing};
    use crate::hash::Sha256;
    use crate::value::{CommonDirPath, Line};
    use crate::{Code, Error, ErrorReport, Pointer, Reason, Source};
    use core::num::{NonZeroU32, NonZeroU64};
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};

    const SCHEMA: Check = Check::new("schema");
    const LINKS: Check = Check::new("links");
    const PROJECT_LANGUAGE: DefaultReason = DefaultReason::new("project_language");

    fn hash() -> Sha256 {
        Sha256::from_digest(&[0xab; 32])
    }

    fn meta() -> Meta {
        Meta::new("0.0.0", NonZeroU32::new(2).unwrap(), hash(), false, vec![])
    }

    fn refusal() -> ErrorReport {
        let (first, second) = unknown_then_missing();
        ErrorReport::from_errors([first, second]).unwrap()
    }

    fn failure() -> ErrorReport {
        ErrorReport::single(Error::internal("The engine could not compute the result."))
    }

    fn success(data: Value) -> Outcome<Value> {
        Outcome::success(data).unwrap()
    }

    fn refused() -> Outcome<Value> {
        Outcome::refused(refusal()).unwrap()
    }

    fn failed() -> Outcome<Value> {
        Outcome::failed(failure()).unwrap()
    }

    fn envelope(outcome: Outcome<Value>) -> Envelope<Value> {
        Envelope::new("validate", outcome, Diagnostics::default(), meta())
    }

    /// The text of `value` exactly as serialised: the order of the fields is checked too.
    fn text(value: &impl serde::Serialize) -> String {
        serde_json::to_string(value).unwrap()
    }

    fn empty_diagnostics_and_meta() -> String {
        format!(
            concat!(
                r#""diagnostics":{{"warnings":[],"not_done":[],"checks":[]}},"#,
                r#""meta":{{"engine_version":"0.0.0","envelope_version":1,"command_version":2,"#,
                r#""input_hash":"{}","dry_run":false,"defaults_applied":[]}}"#
            ),
            hash().as_str()
        )
    }

    #[test]
    fn exit_codes_are_those_of_adr_0009_c7() {
        let codes: Vec<u8> = ExitCode::ALL.iter().map(|c| c.code()).collect();
        assert_eq!(codes, [0, 1, 2, 3, 4, 5]);
    }

    /// A report of one error of `code`.
    fn coded(code: &'static str, reason: Reason) -> ErrorReport {
        ErrorReport::single(Error::new(
            Code::new(code),
            "Stopped.",
            Pointer::root(),
            reason,
        ))
    }

    #[test]
    fn the_codes_of_the_environment_exit_with_code_3() {
        // SPEC-0003, Errors: a ledger that is missing or locked, and a failure of the storage
        // (#50, decided by the maintainer on 2026-12-20), are errors of the environment; so is a
        // clock behind the ledger (SPEC-0004, Errors; #500).
        for (code, reason) in [
            ("input_unreadable", Reason::Missing),
            ("ledger_missing", Reason::Missing),
            ("ledger_locked", Reason::State),
            ("storage_failed", Reason::State),
            ("clock_behind", Reason::Range),
        ] {
            let report = coded(code, reason);
            let outcome: Outcome<Value> = Outcome::environment(report.clone()).unwrap();
            assert_eq!(outcome.exit_code(), ExitCode::EnvironmentError, "{code}");
            assert_eq!(
                Outcome::<Value>::of_report(report.clone()).map(|o| o.exit_code()),
                Some(ExitCode::EnvironmentError),
                "{code}"
            );
            assert_eq!(Outcome::<Value>::refused(report), None, "{code}");
        }
        assert_eq!(ENVIRONMENT.len(), 5);
    }

    /// `report` with every error located at a line of a segment of the ledger, as the verifier
    /// of the ledger locates its errors.
    fn on_a_ledger_line(report: &ErrorReport) -> ErrorReport {
        let source = Source::Ledger {
            ledger: CommonDirPath::new("wayloop/ledger/000000000000.jsonl"),
            line: Line::new(NonZeroU64::MIN),
        };
        let located = report
            .errors()
            .map(|e| e.clone().with_location(source.clone()));
        ErrorReport::from_errors(located).unwrap()
    }

    #[test]
    fn a_refusal_located_in_the_ledger_exits_with_code_3_on_every_channel() {
        // SPEC-0004 R23 (#500, decided by the maintainer on 2026-12-22): a refusal exits with 3
        // when each of its errors has a code of ENVIRONMENT or a source of kind ledger, so that
        // the exit code is read from the envelope alone, written and read back.
        for (code, reason) in [
            ("ledger_line_malformed", Reason::Syntax),
            ("ledger_format_unknown", Reason::Enum),
            ("event_schema", Reason::UnknownField),
        ] {
            let report = on_a_ledger_line(&coded(code, reason));
            let outcome = Outcome::<Value>::of_report(report.clone()).unwrap();
            assert_eq!(outcome.exit_code(), ExitCode::EnvironmentError, "{code}");
            assert_eq!(outcome.report(), Some(&report));
            assert_eq!(Outcome::<Value>::refused(report.clone()), None, "{code}");
            let written = serde_json::to_value(envelope(outcome)).unwrap();
            let read: Envelope<Value> = serde_json::from_value(written).unwrap();
            assert_eq!(read.exit_code(), ExitCode::EnvironmentError, "{code}");
            // The same code without a source of kind ledger is a refusal, exit code 1.
            let input = Outcome::<Value>::of_report(coded(code, reason)).unwrap();
            assert_eq!(input.exit_code(), ExitCode::InputError, "{code}");
        }
        // A report that mixes a line of the ledger with a refusal of the input tells no outcome.
        let mixed = on_a_ledger_line(&coded("event_schema", Reason::Type))
            .errors()
            .chain(refusal().errors())
            .cloned()
            .collect::<Vec<_>>();
        let mixed = ErrorReport::from_errors(mixed).unwrap();
        assert_eq!(Outcome::<Value>::of_report(mixed), None);
        // A failure of the engine on a line of the ledger stays a failure.
        let failed = Outcome::<Value>::of_report(on_a_ledger_line(&failure())).unwrap();
        assert_eq!(failed.exit_code(), ExitCode::InternalError);
    }

    #[test]
    fn a_usage_error_and_an_unreadable_input_have_their_outcomes_and_exit_codes() {
        // SPEC-0004, Errors: the codes `usage` and `input_unreadable` tell them apart.
        let usage = coded("usage", Reason::Syntax);
        let unreadable = coded("input_unreadable", Reason::Missing);
        let unusable: Outcome<Value> = Outcome::unusable(usage.clone()).unwrap();
        assert_eq!(unusable.exit_code(), ExitCode::UsageError);
        assert_eq!(unusable.report(), Some(&usage));
        assert_eq!(unusable.data(), None);
        let environment: Outcome<Value> = Outcome::environment(unreadable.clone()).unwrap();
        assert_eq!(environment.exit_code(), ExitCode::EnvironmentError);
        // Each constructor takes only its own code; a refusal and a failure take neither.
        assert!(Outcome::<Value>::unusable(unreadable.clone()).is_none());
        assert!(Outcome::<Value>::environment(usage.clone()).is_none());
        assert!(Outcome::<Value>::unusable(refusal()).is_none());
        for stop in [&usage, &unreadable] {
            assert!(Outcome::<Value>::refused(stop.clone()).is_none(), "{stop}");
            let internal = ErrorReport::single(Error::new(
                stop.first().code().clone(),
                "Broken.",
                Pointer::root(),
                Reason::Internal,
            ));
            assert!(Outcome::<Value>::failed(internal).is_none(), "{stop}");
        }
        // Read back from its JSON, each keeps its outcome and its exit code.
        for (outcome, code) in [(unusable, 2), (environment, 3)] {
            let written = serde_json::to_value(envelope(outcome)).unwrap();
            let read: Envelope<Value> = serde_json::from_value(written).unwrap();
            assert_eq!(read.exit_code().code(), code);
        }
        // An internal outcome is always a failure; map keeps the outcome.
        let internal: Outcome<Value> = Outcome::internal("Broken.");
        assert_eq!(internal.exit_code(), ExitCode::InternalError);
        let error = internal.report().unwrap().first();
        assert_eq!(
            (error.code(), error.reason(), error.pointer()),
            (&INTERNAL_ERROR, Reason::Internal, &Pointer::root())
        );
        assert_eq!(
            success(json!(1)).map(|v| v.to_string()).data(),
            Some(&"1".to_owned())
        );
        assert_eq!(
            refused().map(|v| v.to_string()).exit_code(),
            ExitCode::InputError
        );
    }

    #[test]
    fn success_refusal_and_internal_error_exit_with_0_1_and_5() {
        assert_eq!(envelope(success(json!({}))).exit_code().code(), 0);
        assert_eq!(envelope(refused()).exit_code().code(), 1);
        assert_eq!(envelope(failed()).exit_code().code(), 5);
    }

    #[test]
    fn the_input_hash_is_lower_case_hexadecimal() {
        let mut digest = [0u8; 32];
        for (i, byte) in digest.iter_mut().enumerate() {
            *byte = u8::try_from(i * 8).unwrap();
        }
        let hash = Sha256::from_digest(&digest);
        assert_eq!(
            hash.as_str(),
            "0008101820283038404850586068707880889098a0a8b0b8c0c8d0d8e0e8f0f8"
        );
        assert_eq!(text(&hash), format!("\"{}\"", hash.as_str()));
    }

    #[test]
    fn a_success_has_data_and_no_error() {
        assert_eq!(
            text(&envelope(success(json!({"documents": []})))),
            format!(
                r#"{{"command":"validate","data":{{"documents":[]}},{}}}"#,
                empty_diagnostics_and_meta()
            )
        );
    }

    #[test]
    fn a_refusal_has_the_error_report_and_no_data() {
        // SPEC-0004 R18, ADR 0009 C1 as amended on 2026-11-19.
        assert_eq!(
            text(&envelope(refused())),
            format!(
                r#"{{"command":"validate","error":{},{}}}"#,
                text(&refusal()),
                empty_diagnostics_and_meta()
            )
        );
    }

    #[test]
    fn an_internal_error_has_the_error_report_with_reason_internal_and_no_data() {
        // SPEC-0004 R18, ADR 0009 C3 as amended on 2026-11-20.
        let written = text(&envelope(failed()));
        assert_eq!(
            written,
            format!(
                r#"{{"command":"validate","error":{},{}}}"#,
                text(&failure()),
                empty_diagnostics_and_meta()
            )
        );
        assert!(written.contains(r#""reason":"internal""#));
    }

    #[test]
    fn meta_holds_the_fields_of_c1_and_nothing_of_the_machine_or_the_moment() {
        let meta = Meta::new(
            "0.1.0",
            NonZeroU32::new(3).unwrap(),
            hash(),
            true,
            vec![
                DefaultApplied::new(at("/language"), "en", PROJECT_LANGUAGE)
                    .unwrap()
                    .with_message("The language of the project applies."),
                DefaultApplied::new(
                    at("/policy"),
                    json!({}),
                    DefaultReason::new("default_policy"),
                )
                .unwrap(),
            ],
        );
        assert_eq!(meta.envelope_version(), ENVELOPE_VERSION);
        assert_eq!(ENVELOPE_VERSION.get(), 1);
        assert_eq!(
            text(&meta),
            format!(
                concat!(
                    r#"{{"engine_version":"0.1.0","envelope_version":1,"command_version":3,"#,
                    r#""input_hash":"{}","dry_run":true,"defaults_applied":["#,
                    r#"{{"pointer":"/language","value":"en","reason":"project_language","#,
                    r#""message":"The language of the project applies."}},"#,
                    r#"{{"pointer":"/policy","value":{{}},"reason":"default_policy"}}]}}"#
                ),
                hash().as_str()
            )
        );
    }

    #[test]
    fn the_revision_is_written_last_and_only_when_a_command_read_state() {
        // SPEC-0004 R12: `meta.revision` is optional and additive, absent for a command that
        // reads no state, and read back from the text it is written to.
        let without = meta();
        assert_eq!(without.revision(), None);
        assert!(!text(&without).contains("revision"));
        let revision = crate::hash::Revision::new(Sha256::from_digest(&[7; 32]));
        let with = meta().with_revision(revision.clone());
        assert_eq!(with.revision(), Some(&revision));
        let written = text(&with);
        assert!(
            written.ends_with(&format!(
                r#""defaults_applied":[],"revision":"{}"}}"#,
                revision.as_str()
            )),
            "{written}"
        );
        let read: Meta = serde_json::from_str(&written).unwrap();
        assert_eq!(read, with);
        let read: Meta = serde_json::from_str(&text(&without)).unwrap();
        assert_eq!(read, without);
    }

    #[test]
    fn a_default_reason_is_an_identifier_and_its_message_is_optional() {
        let applied = DefaultApplied::new(at("/a"), 1, PROJECT_LANGUAGE).unwrap();
        assert_eq!(applied.pointer(), &at("/a"));
        assert_eq!(applied.value(), &json!(1));
        assert_eq!(applied.reason(), &PROJECT_LANGUAGE);
        assert_eq!(applied.reason().id(), "project_language");
        assert_eq!(PROJECT_LANGUAGE.to_string(), "project_language");
        assert_eq!(applied.message(), None);
        let applied = applied.with_message("Why.");
        assert_eq!(applied.message(), Some("Why."));
    }

    #[test]
    fn not_done_reasons_are_documented_snake_case_identifiers() {
        let ids: Vec<&str> = NotDoneReason::ALL.iter().map(|r| r.id()).collect();
        assert_eq!(ids, ["not_built", "input_absent"]);
        for reason in NotDoneReason::ALL {
            assert_eq!(text(&reason), format!("\"{}\"", reason.id()));
            assert_eq!(reason.to_string(), reason.id());
        }
    }

    #[test]
    fn diagnostics_write_every_list_even_when_empty() {
        assert_eq!(
            text(&Diagnostics::default()),
            r#"{"warnings":[],"not_done":[],"checks":[]}"#
        );
        let warning = Error::new(INVALID_INPUT, "Old ADR.", at("/related/0"), Reason::State);
        let skipped = NotDone::new(LINKS, NotDoneReason::InputAbsent);
        let diagnostics =
            Diagnostics::new(vec![warning.clone()], vec![skipped.clone()], vec![SCHEMA]);
        assert_eq!(diagnostics.warnings(), core::slice::from_ref(&warning));
        assert_eq!(diagnostics.not_done(), core::slice::from_ref(&skipped));
        assert_eq!(skipped.check(), &LINKS);
        assert_eq!(skipped.reason(), NotDoneReason::InputAbsent);
        assert_eq!(diagnostics.checks(), [SCHEMA]);
        assert_eq!(SCHEMA.id(), "schema");
        assert_eq!(SCHEMA.to_string(), "schema");
        assert_eq!(
            text(&diagnostics),
            format!(
                r#"{{"warnings":[{}],"not_done":[{{"check":"links","reason":"input_absent"}}],"checks":["schema"]}}"#,
                text(&warning)
            )
        );
    }

    #[test]
    fn the_accessors_return_what_was_given() {
        let meta = meta();
        assert_eq!(meta.engine_version(), "0.0.0");
        assert_eq!(meta.command_version().get(), 2);
        assert_eq!(meta.input_hash(), &hash());
        assert!(!meta.dry_run());
        assert_eq!(meta.defaults_applied(), []);
        // Values other than the defaults, so that an accessor returning a constant fails.
        let applied = DefaultApplied::new(at("/a"), 1, PROJECT_LANGUAGE).unwrap();
        let other = Meta::new(
            "0.0.0",
            NonZeroU32::MIN,
            hash(),
            true,
            vec![applied.clone()],
        );
        assert!(other.dry_run());
        assert_eq!(other.defaults_applied(), [applied]);
        let envelope = envelope(refused());
        assert_eq!(envelope.command(), "validate");
        assert_eq!(envelope.outcome(), &refused());
        assert_eq!(envelope.outcome().report(), Some(&refusal()));
        assert_eq!(envelope.diagnostics(), &Diagnostics::default());
        assert_eq!(envelope.meta(), &meta);
    }

    #[test]
    fn a_default_is_a_value_never_null() {
        // ADR 0009 C2: null means not given, and the schema of an entry refuses it.
        assert_eq!(
            DefaultApplied::new(at("/a"), serde_json::Value::Null, PROJECT_LANGUAGE),
            None
        );
        let read = serde_json::from_value::<DefaultApplied>(
            json!({"pointer": "/a", "value": null, "reason": "project_language"}),
        );
        assert!(read.unwrap_err().to_string().contains("null"));
    }

    #[test]
    fn identifiers_read_from_a_document_own_their_text() {
        let check: Check = serde_json::from_value(json!("links")).unwrap();
        assert_eq!(check, LINKS);
        assert_eq!(check.id(), "links");
        let reason: NotDoneReason = serde_json::from_value(json!("not_built")).unwrap();
        assert_eq!(reason, NotDoneReason::NotBuilt);
        assert!(serde_json::from_value::<NotDoneReason>(json!("later")).is_err());
    }

    #[test]
    fn the_envelope_of_each_data_type_has_its_own_schema_id_and_one_name() {
        // Two envelopes have two schema ids and one schema name.
        assert_eq!(
            Envelope::<Counted>::schema_id(),
            EnvelopeForm::<Counted>::schema_id()
        );
        assert_ne!(
            Envelope::<Counted>::schema_id(),
            Envelope::<Value>::schema_id()
        );
        assert_eq!(Envelope::<Counted>::schema_name(), "Envelope");
    }

    /// `written` read back as an envelope with data of type `D`.
    fn read<D: serde::de::DeserializeOwned + Serialize>(
        written: Value,
    ) -> Result<Envelope<D>, String> {
        serde_json::from_value(written).map_err(|e| e.to_string())
    }

    #[test]
    fn the_data_of_an_envelope_is_the_data_type_of_its_command() {
        let typed = Envelope::new(
            "validate",
            Outcome::success(Counted { documents: 3 }).unwrap(),
            Diagnostics::default(),
            meta(),
        );
        assert_eq!(
            text(&typed),
            format!(
                r#"{{"command":"validate","data":{{"documents":3}},{}}}"#,
                empty_diagnostics_and_meta()
            )
        );
        let written = serde_json::to_value(&typed).unwrap();
        assert_eq!(read::<Counted>(written.clone()).unwrap(), typed);
        // The same document read as the envelope of any data.
        assert_eq!(
            read::<Value>(written).unwrap().outcome().data(),
            Some(&json!({"documents": 3}))
        );
    }

    #[test]
    fn a_written_envelope_reads_back_as_itself() {
        let applied = DefaultApplied::new(at("/language"), "en", PROJECT_LANGUAGE)
            .unwrap()
            .with_message("The language of the project applies.");
        let diagnostics = Diagnostics::new(
            vec![Error::new(INVALID_INPUT, "Old.", at("/a"), Reason::State)],
            vec![NotDone::new(LINKS, NotDoneReason::NotBuilt)],
            vec![SCHEMA],
        );
        let meta = Meta::new("0.1.0", NonZeroU32::MIN, hash(), true, vec![applied]);
        for outcome in [success(json!({"documents": []})), refused(), failed()] {
            let envelope = Envelope::new("validate", outcome, diagnostics.clone(), meta.clone());
            let written = serde_json::to_value(&envelope).unwrap();
            assert_eq!(read::<Value>(written).unwrap(), envelope);
        }
    }

    #[test]
    fn an_envelope_with_both_data_and_error_or_neither_is_refused() {
        let success = serde_json::to_value(envelope(success(json!({})))).unwrap();
        let mut both = success.clone();
        both["error"] = serde_json::to_value(refusal()).unwrap();
        let mut neither = success.clone();
        neither.as_object_mut().unwrap().remove("data");
        // Null means not given (ADR 0009 C2).
        let mut null = success;
        null["data"] = Value::Null;
        for wrong in [both, neither, null] {
            let refused = read::<Value>(wrong.clone()).unwrap_err();
            assert!(
                refused.contains("exactly one of `data` and `error`"),
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_report_reads_as_a_failure_when_every_error_is_internal_and_a_refusal_when_none_is() {
        let failed = serde_json::to_value(envelope(failed())).unwrap();
        let read_back = read::<Value>(failed.clone()).unwrap();
        assert_eq!(read_back.exit_code(), ExitCode::InternalError);
        let refused = serde_json::to_value(envelope(refused())).unwrap();
        assert_eq!(
            read::<Value>(refused).unwrap().exit_code(),
            ExitCode::InputError
        );
        // A report that mixes `internal` with another reason: either reading would be a guess.
        for errors in [
            [failure().first().clone(), unknown_then_missing().0],
            [unknown_then_missing().0, failure().first().clone()],
        ] {
            let mixed = ErrorReport::from_errors(errors).unwrap();
            let mut written = failed.clone();
            written["error"] = serde_json::to_value(mixed).unwrap();
            let refused = read::<Value>(written).unwrap_err();
            assert!(refused.contains("reason `internal`"), "{refused}");
        }
    }

    #[test]
    fn a_refusal_holds_no_internal_error_and_a_failure_only_internal_errors() {
        let mixed = || {
            ErrorReport::from_errors([failure().first().clone(), unknown_then_missing().0]).unwrap()
        };
        assert_eq!(Outcome::<Value>::refused(failure()), None);
        assert_eq!(Outcome::<Value>::refused(mixed()), None);
        assert_eq!(Outcome::<Value>::failed(refusal()), None);
        assert_eq!(Outcome::<Value>::failed(mixed()), None);
        let refused = Outcome::<Value>::refused(refusal()).unwrap();
        assert_eq!(refused.report(), Some(&refusal()));
        assert_eq!(refused.data(), None);
        assert_eq!(refused.exit_code(), ExitCode::InputError);
        let failed = Outcome::<Value>::failed(failure()).unwrap();
        assert_eq!(failed.report(), Some(&failure()));
        assert_eq!(failed.data(), None);
        assert_eq!(failed.exit_code(), ExitCode::InternalError);
    }

    #[test]
    fn a_success_whose_data_is_null_or_cannot_be_written_is_refused() {
        // ADR 0009 C2: null means not given, so a success needs data that is a value.
        assert_eq!(Outcome::success(Value::Null), None);
        assert_eq!(Outcome::success(()), None);
        assert_eq!(Outcome::success(None::<u32>), None);
        // A map whose keys are not strings has no JSON form.
        let unwritable: std::collections::BTreeMap<(u8, u8), u8> = [((1, 2), 3)].into();
        assert_eq!(Outcome::success(unwritable), None);
        for data in [json!(0), json!(false), json!(""), json!([]), json!({})] {
            let success = Outcome::success(data.clone()).unwrap();
            assert_eq!(success.data(), Some(&data));
            assert_eq!(success.report(), None);
            assert_eq!(success.exit_code(), ExitCode::Success);
        }
        let some = Outcome::success(Some(3_u32)).unwrap();
        assert_eq!(some.data(), Some(&Some(3)));
    }

    /// Data that reads any value and writes null: a type the reader must refuse.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Forgetful;

    impl Serialize for Forgetful {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_unit()
        }
    }

    impl<'de> Deserialize<'de> for Forgetful {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            serde::de::IgnoredAny::deserialize(deserializer).map(|_| Self)
        }
    }

    #[test]
    fn data_that_writes_null_is_refused_by_the_reader() {
        let written = serde_json::to_value(envelope(success(json!([])))).unwrap();
        assert!(read::<Value>(written.clone()).is_ok());
        let refused = read::<Forgetful>(written).unwrap_err();
        assert!(refused.contains("null"), "{refused}");
    }
}
