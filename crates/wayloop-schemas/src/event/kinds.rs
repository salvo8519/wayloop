//! The payloads of the kinds whose schema SPEC-0003 owns (section Payloads), version 1, for the
//! kinds that the slice of the plan of SPEC-0002 registers. Each is the `payload` of an
//! [`Event`](super::Event); the header carries the issue, the session, the actor and the cause,
//! and no payload repeats them. A member that is not given is left out, never written `null`,
//! and a list is written `[]` when empty (ADR 0009 C2).

use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};

use super::values::{
    ByteCount, ByteLimit, DurationMs, ExecutionMode, FormatVersion, Lens, Micros, ModelTurns,
    Occurrence, SortKey, SortedSet, StoredFile,
};
use super::{EventKind, Rules, of_an_issue, rule};
use crate::artifact::{Handover, RULINGS_MAX, Ruling};
use crate::contract::rules;
use crate::hash::{CommitSha, Sha256};
use crate::state::{Phase, Step};
use crate::time::Timestamp;
use crate::tokens::ProviderTokens;
use crate::value::{
    ActorId, CommonDirPath, CoverageUnit, Currency, EngineVersion, ErrorCount, ExecutorName,
    HandoverId, IssueNumber, LedgerId, Line, ProjectPath, PullRequestNumber, RoleName,
    SchemaVersion, SpecId, Text, ToolName, TrackerHandle,
};
use crate::{Code, Error, Pointer, Reason};

crate::contract_enum! {
    /// The hash algorithm of the chain of a ledger (SPEC-0003, Hashing rule). It serialises as
    /// its identifier.
    pub enum HashAlgorithm {
        /// SHA-256, written in lower-case hexadecimal.
        Sha256 = "sha256",
    }
}

crate::contract_enum! {
    /// The canonical form of the JSON of an event before it is hashed (SPEC-0003, Hashing
    /// rule). It serialises as its identifier.
    pub enum Canonicalization {
        /// The JSON Canonicalization Scheme of RFC 8785.
        Rfc8785 = "rfc8785",
    }
}

/// The fewest bytes of the line limit of a ledger (SPEC-0003, Payloads, `ledger_created`).
pub const LINE_LIMIT_MIN_BYTES: u64 = 4_096;

/// The ledger that a new ledger replaces (SPEC-0003 R23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PreviousLedger {
    /// The identity of the earlier ledger.
    pub ledger_id: LedgerId,
    /// The hash of the last event of the earlier ledger, 64 lower-case hexadecimal digits.
    pub last_hash: Sha256,
}

/// `ledger_created`: the genesis event of a ledger, at sequence 0 (SPEC-0003 R57, R23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = ledger_created_rules)]
pub struct LedgerCreated {
    /// The identity of the ledger, a UUID chosen at its creation.
    pub ledger_id: LedgerId,
    /// The version of the format of its lines, from 1; an engine refuses a version it does not
    /// know (R23).
    pub format_version: FormatVersion,
    /// The hash algorithm of its chain.
    pub hash_algorithm: HashAlgorithm,
    /// The canonical form of an event before it is hashed.
    pub canonicalization: Canonicalization,
    /// The most bytes of a line, its final line feed included, at least 4,096 (R59).
    pub line_limit_bytes: ByteLimit,
    /// The lowest version of the engine that reads the ledger, in Semantic Versioning (R22).
    pub min_engine_version: EngineVersion,
    /// The ledger this one replaces, when a change of the hashing rule, the canonical form, the
    /// line format or the line limit started a new one; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_ledger: Option<PreviousLedger>,
}

/// The rules of `ledger_created` the derive does not write: the least line limit.
fn ledger_created_rules(schema: &mut Schema) {
    rules::at_least(schema, "line_limit_bytes", LINE_LIMIT_MIN_BYTES);
}

/// `min_engine_version_raised`: the minimum version of the engine that reads the ledger rises,
/// before the first event of a kind or a version that needs it (SPEC-0003 R53, R22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MinEngineVersionRaised {
    /// The new lowest version of the engine that reads the ledger, in Semantic Versioning.
    pub min_engine_version: EngineVersion,
    /// The kind of the event that requires it.
    pub kind: EventKind,
    /// The version of the schema of that kind that requires it, from 1.
    pub schema_version: SchemaVersion,
}

/// `session_started`: a session is opened (SPEC-0003 R47).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionStarted {
    /// The holder of the session, the identifier of the agent that opened it.
    pub holder: ActorId,
    /// The executor of the session, as in the hand-over record.
    pub executor: ExecutorName,
    /// Whether a person attends the session.
    pub mode: ExecutionMode,
}

crate::contract_enum! {
    /// How a session ended, `outcome` (SPEC-0003, Payloads, `session_ended`). It serialises as
    /// its identifier.
    pub enum SessionOutcome {
        /// The holder ended the session with a hand-over (SPEC-0002 S2).
        HandedOver = "handed_over",
        /// The holder ended a session that held no checkout (SPEC-0002 S3).
        Completed = "completed",
        /// Its lease ended (R43).
        Abandoned = "abandoned",
    }
}

/// `session_ended`: a session is closed, with its outcome (SPEC-0003 R36, R43).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = session_ended_rules)]
pub struct SessionEnded {
    /// How the session ended.
    pub outcome: SessionOutcome,
    /// The hand-over the holder recorded; required when `outcome` is `handed_over`, absent
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handover: Option<HandoverId>,
}

impl Rules for SessionEnded {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.handover.is_none() || self.outcome == SessionOutcome::HandedOver,
            "handover is given only when outcome is handed_over",
        )
    }
}

/// The rules of `session_ended`: the hand-over of a session handed over.
fn session_ended_rules(schema: &mut Schema) {
    rules::require_if_equals(
        schema,
        "outcome",
        SessionOutcome::HandedOver.id(),
        &["handover"],
    );
}

/// `checkout_acquired`: an issue is claimed by a session (SPEC-0003 R10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckoutAcquired {
    /// The holder of the session that claims the issue.
    pub holder: ActorId,
    /// The executor of that session.
    pub executor: ExecutorName,
    /// The branch of the issue, as git names it.
    pub branch: ToolName,
    /// The name of the git worktree of the issue, `<project>-<issue>`; never a path.
    pub worktree: ToolName,
    /// The hand-over the session resumes from; absent when it resumes from none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_from: Option<HandoverId>,
}

/// `lease_renewed`: the heartbeat of the holding session; no member (SPEC-0003 R46).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = rules::no_members)]
pub struct LeaseRenewed {}

crate::contract_enum! {
    /// Why a checkout ended, `reason` (SPEC-0003, Payloads, `checkout_released`). It serialises
    /// as its identifier.
    pub enum ReleaseReason {
        /// The session ended with a hand-over.
        HandedOver = "handed_over",
        /// The result of the step `pull_request` closed its dispatch; the issue waits for its
        /// required checks (SPEC-0002 R35, I44).
        AwaitingChecks = "awaiting_checks",
        /// The pull request merged before the issue reached `merge` (SPEC-0002 I24).
        Merged = "merged",
        /// The pull request was closed without a merge (SPEC-0002 I25).
        PullRequestClosed = "pull_request_closed",
        /// The lease of the session ended (R11).
        LeaseExpired = "lease_expired",
        /// The issue is held, or awaits another lane, with no pull request, and frees its lane
        /// (SPEC-0002 R88; #376).
        Held = "held",
        /// The task was superseded.
        Superseded = "superseded",
    }
}

/// `checkout_released`: a checkout ended, with its reason (SPEC-0003 R11, R46).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = checkout_released_rules)]
pub struct CheckoutReleased {
    /// The holder of the checkout that ended.
    pub holder: ActorId,
    /// Why it ended.
    pub reason: ReleaseReason,
    /// When the lease ended, computed from recorded times and `limits.lease_minutes`, never
    /// from the clock (section Clock times); required when `reason` is `lease_expired`, absent
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease_ended_at: Option<Timestamp>,
}

impl Rules for CheckoutReleased {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.lease_ended_at.is_none() || self.reason == ReleaseReason::LeaseExpired,
            "lease_ended_at is given only when reason is lease_expired",
        )
    }
}

/// The rules of `checkout_released`: the end of the lease of an expired one.
fn checkout_released_rules(schema: &mut Schema) {
    rules::require_if_equals(
        schema,
        "reason",
        ReleaseReason::LeaseExpired.id(),
        &["lease_ended_at"],
    );
}

/// `handover_recorded`: the hand-over record of a session (SPEC-0003 R12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = handover_recorded_rules)]
pub struct HandoverRecorded {
    /// The hand-over record of SPEC-0001, whose `recorded_at` equals that of the event.
    pub record: Handover,
    /// `true` for a late hand-over, submitted after the lease of its session ended (R12,
    /// SPEC-0002 S5); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub late: Option<bool>,
}

/// The rules of `handover_recorded`: `late` is only ever `true`.
fn handover_recorded_rules(schema: &mut Schema) {
    rules::only_true(schema, "late");
}

/// `ruling_recorded`: a ruling of the agent, a decision it took, why, and what it costs if it is
/// wrong (SPEC-0003 R5; SPEC-0002 R80; #376). It is carried by a result of `reanalysis`,
/// `counter_review`, `checklist`, `build` or of a lens of `review`, or by a hand-over, and is
/// recorded in the order given, right after the `executor_call_recorded` of the result or the
/// `handover_recorded` of the hand-over; the header names the issue, always given, and the cause
/// names the dispatch of the result or the input of the hand-over, never an `external_id`. The
/// cause is a member of the header, which [`Rules`] does not read, so `decide` in the core keeps
/// that rule when it writes the event (SPEC-0003, Payloads; #393, decided by the maintainer on
/// 2026-11-30).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RulingRecorded {
    /// The ruling, as the hand-over record writes one: its `cost_if_wrong` is a text, never a
    /// count of turns (SPEC-0002 R83).
    #[serde(flatten)]
    pub ruling: Ruling,
}

impl Rules for RulingRecorded {
    fn check(&self, issue: Option<IssueNumber>) -> Result<(), &'static str> {
        of_an_issue(issue)
    }
}

/// The most issues that `closing_issues` of `pull_request_opened` holds: the reading of the
/// links of SPEC-0001 R10 stops at the second distinct issue, which is enough to tell that the
/// body closes more than one (Q1 of #515, decided by the maintainer on 2026-12-24).
pub const CLOSING_ISSUES_MAX: usize = 2;

/// `pull_request_opened`: the tracker reports a new pull request (SPEC-0003 R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestOpened {
    /// The number of the pull request.
    pub number: PullRequestNumber,
    /// Its head branch, as the tracker reports it.
    pub branch: ToolName,
    /// The commit at its head.
    pub head_sha: CommitSha,
    /// Its title.
    pub title: Text,
    /// The issues its body closes with a closing keyword, read as SPEC-0001 R10 reads the links
    /// of a body: sorted by number, each once, `[]` when it closes none, and, when it closes more
    /// than one, the first two distinct in the order of the body, where the reading stops; the
    /// body stays on the tracker, at `number`. The row I15 of SPEC-0002 reads it ((o) of T7a,
    /// decided by the maintainer on 2026-12-23; its form, Q1 of #515, decided by the maintainer
    /// on 2026-12-24).
    #[schemars(length(max = CLOSING_ISSUES_MAX))]
    pub closing_issues: SortedSet<IssueNumber>,
}

/// `pull_request_synchronized`: the head of a pull request changed (SPEC-0003 R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestSynchronized {
    /// The number of the pull request.
    pub number: PullRequestNumber,
    /// Its head branch.
    pub branch: ToolName,
    /// The commit at its new head.
    pub head_sha: CommitSha,
    /// The commit at its head before the change, never `head_sha`: a report of the recorded
    /// head changes nothing and is recorded as `input_ignored` (SPEC-0002, `head_unchanged`).
    pub previous_head_sha: CommitSha,
}

impl Rules for PullRequestSynchronized {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.head_sha != self.previous_head_sha,
            "head_sha differs from previous_head_sha",
        )
    }
}

crate::contract_enum! {
    /// How a check of one run ended, `conclusion` (SPEC-0003, Payloads). It serialises as its
    /// identifier.
    pub enum CheckConclusion {
        /// The check passed.
        Success = "success",
        /// The check failed.
        Failure = "failure",
        /// The check was cancelled before it ended.
        Cancelled = "cancelled",
        /// The check ran out of time.
        TimedOut = "timed_out",
    }
}

/// One check of a run of the checks, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckRun {
    /// The name of the check, as the tracker reports it.
    pub name: ToolName,
    /// How it ended.
    pub conclusion: CheckConclusion,
}

/// The checks of one run are ordered by name.
impl SortKey for CheckRun {
    type Key<'a> = &'a str;

    fn sort_key(&self) -> &str {
        self.name.as_str()
    }
}

/// `pull_request_checks_completed`: one run of the checks of a pull request ended (SPEC-0003
/// R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestChecksCompleted {
    /// The number of the pull request.
    pub number: PullRequestNumber,
    /// The commit the checks ran on.
    pub head_sha: CommitSha,
    /// The identifier that the tracker gives to this run of the checks.
    pub suite: ToolName,
    /// Every check of the run with its conclusion, sorted by name in code point order, each
    /// name once; a list out of order is refused (AC46).
    pub checks: SortedSet<CheckRun>,
}

crate::contract_enum! {
    /// The state of a submitted review, `state` (SPEC-0003, Payloads). It serialises as its
    /// identifier.
    pub enum ReviewState {
        /// The reviewer approved the pull request.
        Approved = "approved",
        /// The reviewer asked for changes.
        ChangesRequested = "changes_requested",
        /// The reviewer commented without a verdict.
        Commented = "commented",
    }
}

/// `pull_request_review_submitted`: a person reviewed a pull request (SPEC-0003 R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestReviewSubmitted {
    /// The number of the pull request.
    pub number: PullRequestNumber,
    /// The commit the review was submitted on.
    pub head_sha: CommitSha,
    /// The tracker handle of the reviewer.
    pub reviewer: TrackerHandle,
    /// The state of the review.
    pub state: ReviewState,
}

/// `pull_request_merged`: a pull request merged into the default branch (SPEC-0003 R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestMerged {
    /// The number of the pull request.
    pub number: PullRequestNumber,
    /// Its head branch.
    pub branch: ToolName,
    /// The commit at its head when it merged.
    pub head_sha: CommitSha,
    /// The merge commit on the default branch.
    pub merge_commit: CommitSha,
    /// When it merged, as the tracker reports it, in UTC.
    pub merged_at: Timestamp,
    /// The tracker handle of who merged it.
    pub merged_by: TrackerHandle,
}

/// `pull_request_closed`: a pull request was closed without a merge (SPEC-0003 R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestClosed {
    /// The number of the pull request.
    pub number: PullRequestNumber,
    /// Its head branch.
    pub branch: ToolName,
    /// The commit at its head when it was closed.
    pub head_sha: CommitSha,
    /// When it was closed, as the tracker reports it, in UTC.
    pub closed_at: Timestamp,
    /// The occurrence of this close on the pull request, from 1.
    pub occurrence: Occurrence,
}

/// `pull_request_reopened`: a closed pull request was reopened (SPEC-0003 R9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestReopened {
    /// The number of the pull request.
    pub number: PullRequestNumber,
    /// Its head branch.
    pub branch: ToolName,
    /// The commit at its head when it was reopened.
    pub head_sha: CommitSha,
    /// When it was reopened, as the tracker reports it, in UTC.
    pub reopened_at: Timestamp,
    /// The occurrence of this reopening on the pull request, from 1.
    pub occurrence: Occurrence,
}

crate::contract_enum! {
    /// Where the cost of an executor call comes from, `cost_source` (SPEC-0003 R45). It
    /// serialises as its identifier.
    pub enum CostSource {
        /// The provider reported the cost of the call.
        ProviderReported = "provider_reported",
        /// The cost was computed from the price table of the project.
        PriceTable = "price_table",
        /// No cost is known.
        None = "none",
    }
}

/// The cost of an executor call, in an integer amount of a currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Cost {
    /// The amount, in integer micro-units of `currency`.
    pub cost_micros: Micros,
    /// The ISO 4217 code of the currency.
    pub currency: Currency,
}

/// What the runtime knows of one executor call: the members of `executor_call_recorded` without
/// `step` and `phase`, which the engine sets, from the dispatch for a result and from the step of
/// the hand-over for the closing turn of a late hand-over (SPEC-0003 R45; SPEC-0002, the frame of
/// a result, and R90; #426, decided by the maintainer on 2026-12-21, Q73 and Q77). One type,
/// flattened into the record, so that the two never differ but by those members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = executor_call_rules)]
pub struct ExecutorCall {
    /// The role the executor played, for example `implementer`.
    pub role: RoleName,
    /// The executor that ran the call.
    pub executor: ExecutorName,
    /// The model, as the provider names it.
    pub model: ToolName,
    /// The effort asked of the model, as the executor names it, for example `high`.
    pub effort: ToolName,
    /// The turns of the model inside the call, a count; never the turns of an issue.
    pub model_turns: ModelTurns,
    /// The provider tokens of the input of the call.
    pub tokens_in: ProviderTokens,
    /// The provider tokens of the output of the call.
    pub tokens_out: ProviderTokens,
    /// How long the call ran, in milliseconds.
    pub duration_ms: DurationMs,
    /// Where the cost comes from.
    pub cost_source: CostSource,
    /// The cost of the call; required when `cost_source` is `provider_reported` or
    /// `price_table`, absent when it is `none`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
}

impl ExecutorCall {
    /// The rule of the call the schema cannot state: no cost from the source `none`.
    ///
    /// # Errors
    ///
    /// The rule, in words, when a cost is given with the source `none`.
    pub fn check(&self) -> Result<(), &'static str> {
        rule(
            self.cost.is_none() || self.cost_source != CostSource::None,
            "cost is absent when cost_source is none",
        )
    }
}

// What the runtime knows of the call, flattened, with the step and the phase that the engine
// sets; the rule of the cost comes with the flattened call, stated once.
/// `executor_call_recorded`: the cost of one executor call (SPEC-0003 R45).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExecutorCallRecorded {
    /// What the runtime knows of the call.
    #[serde(flatten)]
    pub call: ExecutorCall,
    /// The step the call ran.
    pub step: Step,
    /// The phase of the project when the call ran.
    pub phase: Phase,
}

impl Rules for ExecutorCallRecorded {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        self.call.check()
    }
}

/// The rules of `executor_call_recorded`: a cost from every source that gives one.
fn executor_call_rules(schema: &mut Schema) {
    rules::require_if_in(
        schema,
        "cost_source",
        &[
            CostSource::ProviderReported.id(),
            CostSource::PriceTable.id(),
        ],
        &["cost"],
    );
}

/// The most errors that a `result_rejected` lists; the others are counted (SPEC-0003,
/// Payloads).
pub const RESULT_ERRORS_MAX: usize = 20;

/// The most pointers that an error of a `result_rejected` lists in `pointers` (SPEC-0003,
/// Payloads): the objections without a ruling of `objection_unruled`, the only error that gives
/// them, are at most the objections of a result, bounded by [`RULINGS_MAX`] (SPEC-0002 R94), so
/// the bound is that constant, written once (#48, decided by the maintainer on 2026-12-22).
pub const REJECTED_POINTERS_MAX: usize = RULINGS_MAX;

/// One error of a rejected result: the code, the pointer into the output, the other pointers
/// involved, the reason, and the accepted and found values of the [`Error`] it is built from,
/// the only way to build one, so that each member keeps the meaning it has in the error report
/// (ADR 0009 C3; #356, decided by the maintainer on 2026-11-28; `pointers`, #48, decided by the
/// maintainer on 2026-12-22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RejectedError {
    /// The code of the error, for example `result_schema`.
    code: Code,
    /// RFC 6901 pointer into the output of the executor.
    pointer: Pointer,
    /// Pointers to the other values involved, into the same output as `pointer`, such as each
    /// objection without a ruling of `objection_unruled`; absent when none is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = REJECTED_POINTERS_MAX))]
    pointers: Option<Vec<Pointer>>,
    /// Why the output was refused there.
    reason: Reason,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(description = crate::error::EXPECTED)]
    expected: Option<Vec<serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(description = crate::error::FOUND)]
    found: Option<serde_json::Value>,
}

impl From<&Error> for RejectedError {
    fn from(error: &Error) -> Self {
        Self {
            code: error.code().clone(),
            pointer: error.pointer().clone(),
            pointers: error.pointers().map(<[Pointer]>::to_vec),
            reason: error.reason(),
            expected: error.expected().map(<[serde_json::Value]>::to_vec),
            found: error.found().cloned(),
        }
    }
}

/// `result_rejected`: an output of a model was refused (SPEC-0003 R21; SPEC-0002 R23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = result_rejected_rules)]
pub struct ResultRejected {
    /// The step of the dispatch the result answered.
    pub step: Step,
    /// The first errors of the result, at most 20, in the order of the checks.
    #[schemars(length(max = RESULT_ERRORS_MAX))]
    pub errors: Vec<RejectedError>,
    /// The number of further errors, not listed; above 0 only when `errors` lists 20.
    pub errors_omitted: ErrorCount,
    /// The output as stored; absent when it failed the secret check of SPEC-0020.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<StoredFile>,
    /// The code of SPEC-0020 by which the output was withheld; required when `output` is
    /// absent, absent when it is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_withheld: Option<Code>,
}

impl Rules for ResultRejected {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.output.is_none() || self.output_withheld.is_none(),
            "output_withheld is absent when output is given",
        )?;
        rule(
            self.errors_omitted.get() == 0 || self.errors.len() == RESULT_ERRORS_MAX,
            "errors_omitted is above 0 only when errors lists 20 errors",
        )
    }
}

/// The rules of `result_rejected`: an output that is not stored says why.
fn result_rejected_rules(schema: &mut Schema) {
    rules::require_if_absent(schema, "output", &["output_withheld"]);
}

/// `torn_tail_discarded`: the writer repaired a torn last line (SPEC-0003 R20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TornTailDiscarded {
    /// The size of the torn line, in bytes.
    pub bytes: ByteCount,
    /// SHA-256 of the bytes of the torn line.
    pub sha256: Sha256,
    /// Where its bytes are kept, in the quarantine, relative to the git common directory.
    pub file: CommonDirPath,
}

/// `coverage_planned`: the coverage units of an approved specification (SPEC-0003 R14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoveragePlanned {
    /// The specification approved.
    pub specification: SpecId,
    /// Its coverage units, sorted by code point, each once.
    pub units: SortedSet<CoverageUnit>,
}

crate::contract_enum! {
    /// The verdict of one vote on one coverage unit, as the engine counts it (SPEC-0003,
    /// Coverage and verification). It serialises as its identifier.
    pub enum Verdict {
        /// The unit is covered.
        Covered = "covered",
        /// The unit is not covered.
        Uncovered = "uncovered",
        /// A fact the repository cannot establish needs a person.
        NeedsValidation = "needs_validation",
    }
}

crate::contract_enum! {
    /// Why the engine counted a vote lower than the verifier gave it, `downgrade` (SPEC-0002
    /// R10). It serialises as its identifier.
    pub enum Downgrade {
        /// A claim of the vote had no citation, so the vote counts as `uncovered`.
        Uncited = "uncited",
    }
}

crate::contract_enum! {
    /// What a citation of evidence points at, `role`. It serialises as its identifier.
    pub enum CitationRole {
        /// Code that implements the unit.
        Code = "code",
        /// A test of the unit.
        Test = "test",
    }
}

/// A range of lines of a file that a vote cites as evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Citation {
    /// Whether the lines are code or a test.
    pub role: CitationRole,
    /// The file, relative to the root of the project.
    pub file: ProjectPath,
    /// The first line cited, from 1.
    pub line: Line,
    /// The last line cited, from 1, not before `line`.
    pub end_line: Line,
}

impl Citation {
    /// The rule of a citation: its last line is not before its first.
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        rule(
            self.end_line >= self.line,
            "the end_line of a citation is not before its line",
        )
    }
}

/// `coverage_verdict`: one vote on one coverage unit, with its evidence (SPEC-0003 R14, R15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = coverage_verdict_rules)]
pub struct CoverageVerdict {
    /// The coverage unit voted on.
    pub unit: CoverageUnit,
    /// The lens of the vote.
    pub lens: Lens,
    /// The verdict, as counted by the engine.
    pub verdict: Verdict,
    /// `uncited` when the engine counted the vote as `uncovered` because a claim had no
    /// citation; given only when `verdict` is `uncovered`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downgrade: Option<Downgrade>,
    /// The lines the vote cites, each with its last line not before its first; `[]` means
    /// none.
    pub citations: Vec<Citation>,
    /// The fact the repository cannot establish; required when `verdict` is
    /// `needs_validation`, absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing_fact: Option<Text>,
    /// The commit the verdict was produced on.
    pub commit: CommitSha,
    /// Whether the working tree had uncommitted changes.
    pub dirty: bool,
}

impl Rules for CoverageVerdict {
    fn check(&self, _: Option<IssueNumber>) -> Result<(), &'static str> {
        rule(
            self.downgrade.is_none() || self.verdict == Verdict::Uncovered,
            "downgrade is given only when verdict is uncovered",
        )?;
        rule(
            self.missing_fact.is_none() || self.verdict == Verdict::NeedsValidation,
            "missing_fact is given only when verdict is needs_validation",
        )?;
        self.citations.iter().try_for_each(Citation::check)
    }
}

/// The rules of `coverage_verdict`: the missing fact of a verdict that needs a person.
fn coverage_verdict_rules(schema: &mut Schema) {
    rules::require_if_equals(
        schema,
        "verdict",
        Verdict::NeedsValidation.id(),
        &["missing_fact"],
    );
}
