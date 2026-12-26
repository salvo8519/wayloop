//! The contract of the state (SPEC-0002 section Machines and state; SPEC-0003 section Storage,
//! R25, R31): the state of the engine written by value, one type generic over the members that
//! grow with the ledger, from which two contracts are registered (#528, decided by the maintainer
//! on 2026-12-26):
//!
//! - [`Projection`], the file `state.yaml`: `{revision, seq, state}`, the state with the sizes of
//!   the growing members ([`Counted`]);
//! - [`StateDocument<Full>`], the state as a snapshot holds it: the growing members in full,
//!   but the map of the events of the segment, which `snapshot_taken` empties ([`Full`]). It is
//!   the member `state` of the snapshot file of SPEC-0003 R31, section Storage,
//!   `{schema_version, fold_version, engine_version, seq, revision, state}`: a reader of a
//!   snapshot takes the `seq` and the `revision` of the last event it includes from that file,
//!   as a reader of `state.yaml` takes them from [`Projection`].
//!
//! Facts are written by value, never by an index of the core: a head as its commit, an agent as
//! its identity `{executor, holder}`, a checklist item as its identifier `C<k>`. Lookups built
//! from other members and facts of one result are left out, and the last event is the `seq` and
//! `revision` of the document that holds the state. An optional member is left out, never
//! `null` (ADR 0009 C2). A map keyed by an identifier is a [`KeyedMap`]; a set, or a map keyed by
//! an issue number or by a pair, is a [`SortedSet`] of objects. Both contracts keep the depth of
//! the state as recorded (ADR 0009, amendment of 2026-12-06): they are registered `as_recorded`.

use std::borrow::Cow;
use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::IssueStep;
use crate::contract::rules;
use crate::event::Seq;
use crate::event::checklist::{AgentIdentity, ItemId, ItemTarget};
use crate::event::kinds::CheckConclusion;
use crate::event::machine::{BudgetScope, PlanItem, PolicyRules, Settings, Sprint};
use crate::event::values::{Lens, SortKey, SortedSet};
use crate::hash::{CommitSha, DispatchRef, GateRef, Revision, Sha256};
use crate::state::{
    GateKind, GateState, HeldQuestion, HoldReason, IssueState, ItemState, ReconciliationCode,
    Resolution,
};
use crate::time::Timestamp;
use crate::tokens::ProviderTokens;
use crate::value::{
    ActorId, ArtifactId, CoverageUnit, ExecutorName, ExternalId, HandoverId, IssueNumber,
    ProjectPath, PullRequestNumber, SessionId, SpecId, ToolName, TrackerHandle,
};

/// A map keyed by an identifier, its keys checked by the schema of `K` (`propertyNames`) and
/// its values by the schema of `V`; written as a JSON object. The description is that of the
/// member that holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KeyedMap<K: Ord, V>(pub BTreeMap<K, V>);

impl<K: Ord, V> Default for KeyedMap<K, V> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<K: Ord + JsonSchema, V: JsonSchema> JsonSchema for KeyedMap<K, V> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("KeyedMap_{}_{}", K::schema_name(), V::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        rules::map_without_description::<K, V>(generator)
    }
}

/// The conclusions of the checks at one head, by check name.
pub type Checks = KeyedMap<ToolName, CheckConclusion>;

/// The members of the state that grow with the ledger, in full: the form of a snapshot, which
/// leaves out the map of the events of the segment, emptied by `snapshot_taken`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Full {
    /// The events each command caused, one entry per pair of its `input_hash` and its session
    /// (SPEC-0003 R52), sorted by `input_hash` and then by session, an entry without a session
    /// first, each pair once. It grows with every command of the ledger.
    pub input_hashes: SortedSet<InputHash>,
    /// The recorded `external_id` values, sorted by code point, each once. It grows with every
    /// observation of the ledger (SPEC-0002, counter-review item 63).
    pub external_ids: SortedSet<ExternalId>,
}

/// The sizes of the members of the state that grow with the ledger: the form of the projection
/// (SPEC-0003 Q16, extended on 2026-12-26).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Counted {
    /// The number of entries of `input_hashes`, one per pair of an `input_hash` and a session.
    pub input_hashes_count: u64,
    /// The number of recorded `external_id` values.
    pub external_ids_count: u64,
    /// The number of events of the current segment, whose hashes the state keeps for the
    /// revisions of commands (SPEC-0002, Revisions).
    pub segment_count: u64,
}

/// The state of the engine by value (SPEC-0002 section Machines and state): the members that grow
/// with the ledger are given in full in the state of a snapshot, and as their sizes in the
/// projection `state.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StateDocument<G> {
    /// The members that grow with the ledger, in full or as their sizes.
    #[serde(flatten)]
    pub growing: G,
    /// The recorded approvers, limits and budgets of the latest `limits_set`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    /// The recorded policy of the latest `policy_set`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<PolicyDocument>,
    /// The plan as last observed.
    pub plan: PlanDocument,
    /// The sessions, by identifier. It grows with every session.
    pub sessions: KeyedMap<SessionId, SessionDocument>,
    /// The gates, by the hash of their `gate_opened`. It grows with every gate.
    pub gates: KeyedMap<GateRef, GateDocument>,
    /// The issues of the plan, sorted by issue number as a number, 9 before 10, each once. It
    /// grows with the plan.
    pub issues: SortedSet<IssueDocument>,
    /// The budget scopes exhausted, sorted by kind and then by identifier, by code point, each
    /// once.
    pub exhausted: SortedSet<BudgetScope>,
    /// The provider tokens recorded with no budget scope; 0 when none is unassigned.
    pub unassigned_provider_tokens: ProviderTokens,
    /// The `seq` of the last event whose header names each issue (SPEC-0002, Revisions), sorted
    /// by issue number as a number, each issue once. It grows with every issue an event names.
    pub issue_touched: SortedSet<IssueTouched>,
    /// The `seq` of the last event that touched the project (SPEC-0002, Revisions).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_touched: Option<Seq>,
    /// The `seq` of the last `checkout_acquired`, `checkout_released` or `session_ended` of
    /// each session (SPEC-0002, Revisions). It grows with every session.
    pub session_touched: KeyedMap<SessionId, Seq>,
}

/// The projection `state.yaml` (SPEC-0003 R25): the revision and the `seq` of the last event
/// folded, and the state with the sizes of the members that grow with the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Projection {
    /// The hash of the last event folded.
    pub revision: Revision,
    /// The `seq` of the last event folded.
    pub seq: Seq,
    /// The state after that event.
    pub state: StateDocument<Counted>,
}

/// The events one command caused (SPEC-0003 R52).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InputHash {
    /// The `input_hash` of the command.
    pub input_hash: Sha256,
    /// The session of its events; absent for a command without a session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    /// The `seq` of the first event it caused.
    pub first: Seq,
    /// The `seq` of the last event it caused.
    pub last: Seq,
}

/// Ordered by `input_hash`, then by session, a command without a session first.
impl SortKey for InputHash {
    type Key<'a> = (&'a str, Option<&'a str>);

    fn sort_key(&self) -> Self::Key<'_> {
        (
            self.input_hash.as_str(),
            self.session.as_ref().map(SessionId::as_str),
        )
    }
}

/// Budget scopes are ordered by kind, then by identifier.
impl SortKey for BudgetScope {
    type Key<'a> = (&'a str, &'a str);

    fn sort_key(&self) -> Self::Key<'_> {
        (self.kind.id(), self.id.as_str())
    }
}

/// Agents are ordered by executor, then by holder.
impl SortKey for AgentIdentity {
    type Key<'a> = (&'a str, &'a str);

    fn sort_key(&self) -> Self::Key<'_> {
        (self.executor.as_str(), self.holder.as_str())
    }
}

/// The recorded policy (`policy_set`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PolicyDocument {
    /// The SHA-256 of the canonical policy.
    pub revision: Sha256,
    /// Its rules.
    pub rules: PolicyRules,
    /// The tracker handle of its approver.
    pub approved_by: TrackerHandle,
}

/// The plan as last observed (`plan_observed`, `coverage_planned`). The task of each issue is
/// read from `items`, the items of kind `task` that name it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanDocument {
    /// The items, by identifier, each the latest observed. It grows with the plan.
    pub items: KeyedMap<ArtifactId, PlanItem>,
    /// The active sprint, when one is observed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sprint: Option<Sprint>,
    /// The coverage units planned for each specification (`coverage_planned`), each list sorted
    /// by code point, each unit once.
    pub units: KeyedMap<SpecId, SortedSet<CoverageUnit>>,
}

/// A session (SPEC-0002, Sessions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionDocument {
    /// Its holder.
    pub holder: ActorId,
    /// Its executor.
    pub executor: ExecutorName,
    /// Whether it is open: started and not ended.
    pub open: bool,
    /// The time of the latest event that extends its lease: its start or a renewal.
    pub lease_from: Timestamp,
}

/// A gate opened by `gate_opened` (SPEC-0002, Gates and approval states).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = gate_rules)]
pub struct GateDocument {
    /// Its kind.
    pub kind: GateKind,
    /// The issue the header of its event names; absent when it names none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssueNumber>,
    /// The question it holds an issue with, for a gate of kind `question`; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_question: Option<HeldQuestion>,
    /// Its state.
    pub gate_state: GateState,
    /// The resolution its `gate_resolved` records; given exactly when `gate_state` is
    /// `resolved`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<Resolution>,
    /// The lane and the paths of a question `lane_overlap` (R85); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlap: Option<OverlapDocument>,
}

/// The rule of a gate that its schema states: a resolved gate gives its resolution.
fn gate_rules(schema: &mut Schema) {
    rules::require_if_equals(
        schema,
        "gate_state",
        GateState::Resolved.id(),
        &["resolution"],
    );
}

/// The lane and the overlapping paths that a question `lane_overlap` names (R85).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OverlapDocument {
    /// The lane whose active work the changed paths overlap.
    pub lane: ToolName,
    /// The overlapping paths, in the order of the question.
    pub paths: Vec<ProjectPath>,
}

/// The `seq` of the last event whose header names an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueTouched {
    /// The issue.
    pub issue: IssueNumber,
    /// The `seq` of the last event that names it.
    pub seq: Seq,
}

/// Ordered by issue number.
impl SortKey for IssueTouched {
    type Key<'a> = <IssueNumber as SortKey>::Key<'a>;

    fn sort_key(&self) -> Self::Key<'_> {
        self.issue.sort_key()
    }
}

/// The state of one issue (SPEC-0002, Machines and state, the fields of an issue).
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields of the specification, each one fact of the issue"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueDocument {
    /// The number of the issue.
    pub number: IssueNumber,
    /// Where the issue is in its cycle: `open`, a step, `done` or `superseded`.
    pub issue_state: IssueState,
    /// The checkout, while the issue is checked out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkout: Option<CheckoutDocument>,
    /// The open dispatch, at most one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<DispatchDocument>,
    /// What keeps the issue from progressing, each a reason and, for a question, its gate;
    /// sorted by the spelling of the reason and then by gate, a hold without a gate first, each
    /// pair once. The issue is blocked while the list is not empty.
    pub holds: SortedSet<HoldDocument>,
    /// The code of the latest `reconciliation_required` of the issue, which its next
    /// `issue_blocked` of that reason holds; absent when none is pending.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reconciliation_code: Option<ReconciliationCode>,
    /// Executor steps started for the issue, a count.
    pub turns: u64,
    /// The number of the current attempt, from 1.
    pub attempt: u64,
    /// `failures`: for each check name, the consecutive attempts on which it failed.
    pub failures: KeyedMap<ToolName, u64>,
    /// Failures of the open step, executor failures and rejected results, a count; reset at
    /// every `step_completed` (R23).
    pub retries: u64,
    /// Whether the one repetition of the panel of the current review step is used (R8).
    pub panel_repeated: bool,
    /// The agents of the lenses dispatched in the current review step, and those of `build` and
    /// `counter_review`, sorted by executor and then by holder, by code point, each once.
    pub verifiers: SortedSet<AgentIdentity>,
    /// The lenses of the current review step whose result completed (R8, R11, R49).
    pub lenses_completed: u64,
    /// The dispatches of `review` of the current pass, which the verification reserve bounds.
    pub review_dispatches: u64,
    /// The agents that ran a dispatch of each executor step of the issue, in every pass (R49,
    /// R81), sorted by the spelling of the step, each step once. It grows with the steps run.
    pub ran: SortedSet<RanStep>,
    /// The open pull request of the issue, with the conclusions of the checks at its recorded
    /// head.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequestDocument>,
    /// The pull request that a closing cleared (I25), kept so that a reopening restores it (I26).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_pull_request: Option<PullRequestDocument>,
    /// For each head of the pull request not yet recorded, by commit, the conclusions of the
    /// check runs recorded at it (I47).
    pub pending_checks: KeyedMap<CommitSha, Checks>,
    /// The paths of the latest `branch_changes_observed` and the head they were observed at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_paths: Option<ChangedPathsDocument>,
    /// The head named by the latest passing `verification_result` (I10); absent before one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_head: Option<CommitSha>,
    /// Whether a `step_completed` of the step `pull_request` is recorded for the issue; never
    /// cleared (I44).
    pub pull_request_step_completed: bool,
    /// Whether the `pull_request` step of the current pass has completed (I44).
    pub pull_request_pass_completed: bool,
    /// The checklist of the issue, the items in the order of their identifiers, `C1` first, the
    /// item `C<k>` at the position `k`.
    pub checklist: Vec<ChecklistItemDocument>,
    /// The dispatches cancelled by `cancel`, each with its session (R75), sorted by dispatch,
    /// each once. It grows with every cancellation.
    pub cancelled_dispatches: SortedSet<CancelledDispatch>,
    /// Whether the issue yields its lane to another issue that occupied it first; while it is
    /// set the issue occupies no lane (R89).
    pub lane_yielded: bool,
    /// The pairs of a lane and a path accepted by the answer `proceed` (R85), sorted by lane and
    /// then by path, by code point, each pair once.
    pub accepted_overlaps: SortedSet<AcceptedOverlap>,
    /// `awaited_lane`: the lane of a question `lane_overlap` answered `wait`, until the next
    /// checkout of the issue (R85).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub awaited_lane: Option<ToolName>,
    /// Whether a merge or a push to the default branch touched the paths of the lane of the issue
    /// since its release without a pull request (R91).
    pub base_moved: bool,
    /// The wait for the required checks (R38); present while the issue awaits them and has no
    /// hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks_wait: Option<ChecksWaitDocument>,
    /// The questions of the categories `decision` and `methodology_choice` recorded for the
    /// issue, a count compared with `limits.questions_per_issue` (R83).
    pub agent_questions: u64,
    /// Whether an approver answered the question of I46, that the task has no coverage unit;
    /// cleared when the issue leaves `review` (R49).
    pub no_unit_acknowledged: bool,
    /// The merge gate of the issue; absent when none is opened or waived.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_gate: Option<MergeGateDocument>,
    /// The provider tokens of the executor calls of the issue (R74).
    pub provider_tokens: ProviderTokens,
    /// The branch and the worktree derived at the first claim, which later claims reuse (R20).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<NamesDocument>,
    /// The latest hand-over recorded for the issue, which its next claim names (I2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_handover: Option<HandoverId>,
}

/// Ordered by issue number.
impl SortKey for IssueDocument {
    type Key<'a> = <IssueNumber as SortKey>::Key<'a>;

    fn sort_key(&self) -> Self::Key<'_> {
        self.number.sort_key()
    }
}

/// The agents that ran a dispatch of one executor step of an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RanStep {
    /// The step.
    pub step: IssueStep,
    /// The agents, sorted by executor and then by holder, by code point, each once.
    pub agents: SortedSet<AgentIdentity>,
}

/// Ordered by the spelling of the step: a key of a map cannot be an enum in the subset of the
/// contracts, so the steps are a list keyed by step.
impl SortKey for RanStep {
    type Key<'a> = &'a str;

    fn sort_key(&self) -> &str {
        self.step.id()
    }
}

/// The checkout of an issue (`checkout_acquired`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckoutDocument {
    /// The holder of its session.
    pub holder: ActorId,
    /// Its session; absent for a checkout of no session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    /// The executor of its session.
    pub executor: ExecutorName,
    /// Its branch.
    pub branch: ToolName,
    /// Its worktree.
    pub worktree: ToolName,
}

/// The open dispatch of an issue: its `step_started` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DispatchDocument {
    /// The hash of its `step_started` event.
    pub at: DispatchRef,
    /// Its step.
    pub step: IssueStep,
    /// Its lens, for `review`; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<Lens>,
    /// Its session; absent for a dispatch of no session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    /// Its agent, which the checklist events of its result name as `by` (R92); absent when it
    /// has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentIdentity>,
    /// The items due: for `review`, those to confirm (R70), always given, empty when none is
    /// due; for `verify`, those its result reports (R96), given exactly with `checks`; absent for
    /// another step. Sorted by the number of their identifier, `C2` before `C10`, each once, and
    /// each an item of the checklist of the issue.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items_due: Option<SortedSet<ItemId>>,
    /// For `verify`, the checks of `verify_checks` when the dispatch started (R96), given exactly
    /// with `items_due`, sorted by code point, each once; absent for another step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<SortedSet<ToolName>>,
}

/// A hold of an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HoldDocument {
    /// Its reason.
    pub reason: HoldReason,
    /// The gate of a hold `question`; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
    /// The code of a hold `reconciliation_required`; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<ReconciliationCode>,
}

/// Ordered by the spelling of the reason, then by gate, a hold without a gate first.
impl SortKey for HoldDocument {
    type Key<'a> = (&'a str, Option<&'a str>);

    fn sort_key(&self) -> Self::Key<'_> {
        (self.reason.id(), self.gate.as_ref().map(GateRef::as_str))
    }
}

/// A pull request of an issue: open in `pull_request`, cleared by I25 in
/// `closed_pull_request` (final check 5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestDocument {
    /// Its number on the tracker.
    pub number: PullRequestNumber,
    /// The recorded head.
    pub head_sha: CommitSha,
    /// Every head a row recorded as the recorded head, in order, a head recorded again appended
    /// again; the last is `head_sha`. It grows with every push.
    pub heads: Vec<CommitSha>,
    /// Whether a failed required check asks for a new head that is not yet observed (I20).
    pub head_pending: bool,
    /// The conclusions of the checks at the recorded head.
    pub checks: Checks,
    /// For each head of `heads` other than the recorded head, the conclusions `checks` held
    /// when it was last the recorded head, with the runs at it since. It grows with the heads.
    pub seen_checks: KeyedMap<CommitSha, Checks>,
}

/// The changed paths of the latest `branch_changes_observed` of the branch of an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedPathsDocument {
    /// The head they were observed at.
    pub head_sha: CommitSha,
    /// The paths, every part so far, sorted by code point, each once.
    pub paths: SortedSet<ProjectPath>,
}

/// An item of the checklist of an issue (SPEC-0002, Checklists).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecklistItemDocument {
    /// Its identifier, `C<k>` at the position `k` of the checklist.
    pub id: ItemId,
    /// What it is about: its phase, its kind and its target, as its event defined it.
    pub target: ItemTarget,
    /// Its state.
    pub state: ItemState,
    /// The agent that checked it, while it is checked or confirmed; absent for an item that
    /// the engine checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_by: Option<AgentIdentity>,
    /// The step whose result last checked it; absent for an item never checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<IssueStep>,
}

/// A dispatch cancelled by `cancel` (R75).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CancelledDispatch {
    /// The dispatch.
    pub dispatch: DispatchRef,
    /// Its session; absent for a dispatch of no session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
}

/// Ordered by dispatch.
impl SortKey for CancelledDispatch {
    type Key<'a> = &'a str;

    fn sort_key(&self) -> &str {
        self.dispatch.as_str()
    }
}

/// A pair of a lane and a path accepted by the answer `proceed` (R85).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AcceptedOverlap {
    /// The lane.
    pub lane: ToolName,
    /// The path.
    pub path: ProjectPath,
}

/// Ordered by lane, then by path.
impl SortKey for AcceptedOverlap {
    type Key<'a> = (&'a str, &'a str);

    fn sort_key(&self) -> Self::Key<'_> {
        (self.lane.as_str(), self.path.as_str())
    }
}

/// The wait for the required checks of R38.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChecksWaitDocument {
    /// When the wait started.
    pub since: Timestamp,
    /// The deadlines raised.
    pub deadlines: Deadlines,
}

/// The deadlines of a wait for checks raised so far, from 0 to [`Deadlines::MAX`] (R38).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Deadlines(u8);

impl Deadlines {
    /// The most deadlines a wait raises.
    pub const MAX: u8 = 2;

    /// No deadline raised yet.
    pub const ZERO: Self = Self(0);

    /// One more deadline raised, never above [`Deadlines::MAX`].
    #[must_use]
    pub const fn raised(self) -> Self {
        if self.0 < Self::MAX {
            Self(self.0 + 1)
        } else {
            self
        }
    }

    /// `count` deadlines; `None` above [`Deadlines::MAX`].
    #[must_use]
    pub const fn new(count: u8) -> Option<Self> {
        if count <= Self::MAX {
            Some(Self(count))
        } else {
            None
        }
    }

    /// The count.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Serialize for Deadlines {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Deadlines {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let count = u8::deserialize(deserializer)?;
        Self::new(count).ok_or_else(|| {
            serde::de::Error::custom("the deadlines of a wait for checks are at most 2")
        })
    }
}

impl JsonSchema for Deadlines {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "Deadlines".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        schemars::json_schema!({
            "type": "integer",
            "minimum": 0,
            "maximum": Self::MAX,
        })
    }
}

crate::contract_enum! {
    /// How the merge gate of an issue stands, when one exists. It serialises as its
    /// identifier.
    pub enum MergeGateKind {
        /// A merge gate was opened by `gate_opened`; whether it is pending or approved is the
        /// `gate_state` of that gate.
        Opened = "opened",
        /// The merge gate was waived under the policy (I17); no `gate_opened` exists.
        Waived = "waived",
    }
}

/// The merge gate of an issue, which the merge of I18 reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(transform = merge_gate_rules)]
pub struct MergeGateDocument {
    /// Opened or waived.
    pub kind: MergeGateKind,
    /// The gate, by the hash of its `gate_opened`; given exactly for `opened`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<GateRef>,
}

/// The rule of a merge gate that its schema states: an opened gate names its gate.
fn merge_gate_rules(schema: &mut Schema) {
    rules::require_if_equals(schema, "kind", MergeGateKind::Opened.id(), &["gate"]);
}

/// The names of the checkout of an issue, derived at its first claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NamesDocument {
    /// The branch.
    pub branch: ToolName,
    /// The worktree.
    pub worktree: ToolName,
}

// Every number of an item identifier, a `u32`, is a position of a `usize`: the engine builds
// only for targets whose `usize` has at least 32 bits, so [`item_index`] never truncates.
const _: () = assert!(usize::BITS >= u32::BITS, "a usize holds every u32");

/// The position, from 0, of the item `id` in a checklist, `C<k>` at `k - 1`, whether or not
/// the checklist holds it. The one conversion of an identifier to a position, of which
/// [`item_position`] is the bounded form and [`item_at`] the inverse.
#[must_use]
pub const fn item_index(id: ItemId) -> usize {
    // From 1, so the subtraction never wraps; a `u32` fits a `usize` (asserted above).
    (id.number().get() - 1) as usize
}

/// The identifier `C<k>` of the item at the position `k - 1` of a checklist; none beyond the
/// numbers an identifier holds. The numbering of the checklist, of which [`item_index`] is the
/// inverse.
#[must_use]
pub fn item_at(position: usize) -> Option<ItemId> {
    u32::try_from(position)
        .ok()
        .and_then(|p| p.checked_add(1))
        .and_then(ItemId::from_number)
}

/// The position, from 0, of the item `id` in a checklist of `items` items, `C<k>` at `k - 1`;
/// none for an item the checklist does not hold. The inverse of the numbering of the checklist.
#[must_use]
pub fn item_position(id: ItemId, items: usize) -> Option<usize> {
    Some(item_index(id)).filter(|position| *position < items)
}

/// A rule of the contract of the state that its schema cannot state, broken by a document: the
/// writer of the core refuses to write it and the reader of a snapshot refuses to read it, one
/// predicate for both (#528, review of pull request 536).
pub type Broken = &'static str;

impl GateDocument {
    /// A gate gives its resolution exactly when it is resolved.
    ///
    /// # Errors
    ///
    /// The rule broken.
    pub fn check(&self) -> Result<(), Broken> {
        if self.resolution.is_some() == (self.gate_state == GateState::Resolved) {
            Ok(())
        } else {
            Err("a gate gives its resolution exactly when its gate_state is resolved")
        }
    }
}

impl MergeGateDocument {
    /// An opened merge gate names a gate of kind `merge` of `gates`, pending or approved, since
    /// a merge gate rejected or withdrawn is no longer the merge gate of its issue; a waived one
    /// names none.
    ///
    /// # Errors
    ///
    /// The rule broken.
    pub fn check(&self, gates: &KeyedMap<GateRef, GateDocument>) -> Result<(), Broken> {
        match (self.kind, &self.gate) {
            (MergeGateKind::Opened, Some(at)) => match gates.0.get(at) {
                Some(gate) if gate.kind == GateKind::Merge => {
                    let approved = gate.resolution == Some(Resolution::Approved);
                    if gate.gate_state == GateState::Pending || approved {
                        Ok(())
                    } else {
                        Err("an opened merge gate names a pending or an approved gate")
                    }
                }
                _ => Err("an opened merge gate names a recorded gate of kind merge"),
            },
            (MergeGateKind::Opened, None) => {
                Err("an opened merge gate names a recorded gate of kind merge")
            }
            (MergeGateKind::Waived, None) => Ok(()),
            (MergeGateKind::Waived, Some(_)) => Err("a waived merge gate names no gate"),
        }
    }
}

impl DispatchDocument {
    /// A dispatch of `review` gives its items due; one of `verify` gives both its lists or
    /// neither; no other step gives either list; and every item due is an item of a checklist of
    /// `items` items.
    ///
    /// # Errors
    ///
    /// The rule broken.
    pub fn check(&self, items: usize) -> Result<(), Broken> {
        match self.step {
            IssueStep::Review if self.items_due.is_none() => {
                return Err("a dispatch of review gives its items due");
            }
            IssueStep::Verify if self.items_due.is_some() != self.checks.is_some() => {
                return Err("a dispatch of verify gives both its lists or neither");
            }
            IssueStep::Review | IssueStep::Verify => {}
            _ if self.items_due.is_some() => {
                return Err("a dispatch gives items_due only for review and verify");
            }
            _ => {}
        }
        if self.checks.is_some() && self.step != IssueStep::Verify {
            return Err("a dispatch gives checks only for verify");
        }
        let mut due = self.items_due.iter().flat_map(SortedSet::items);
        if due.all(|id| item_position(*id, items).is_some()) {
            Ok(())
        } else {
            Err("an item due names an item of the checklist")
        }
    }
}

impl IssueDocument {
    /// The item at the position `k` of the checklist is `C<k>`; a checkout only while the issue
    /// is open or at a step before `merge`, and a dispatch only at such a step (invariants 1 and
    /// 2 of SPEC-0002); its dispatch keeps the rules of a dispatch, and its merge gate those of
    /// a merge gate.
    ///
    /// # Errors
    ///
    /// The rule broken.
    pub fn check(&self, gates: &KeyedMap<GateRef, GateDocument>) -> Result<(), Broken> {
        let numbered = self
            .checklist
            .iter()
            .enumerate()
            .all(|(position, item)| item_at(position) == Some(item.id));
        if !numbered {
            return Err("the item at the position k of a checklist is C<k>");
        }
        let before_merge =
            matches!(self.issue_state, IssueState::Step(step) if step != IssueStep::Merge);
        if self.checkout.is_some() && !(before_merge || self.issue_state == IssueState::Open) {
            return Err("a checkout only while the issue is open or at a step before merge");
        }
        if let Some(dispatch) = &self.dispatch {
            if !before_merge {
                return Err("a dispatch only at a step before merge");
            }
            dispatch.check(self.checklist.len())?;
        }
        if let Some(merge_gate) = &self.merge_gate {
            merge_gate.check(gates)?;
        }
        Ok(())
    }
}

impl PlanDocument {
    /// Each item of the plan is held under its own identifier.
    ///
    /// # Errors
    ///
    /// The rule broken.
    pub fn check(&self) -> Result<(), Broken> {
        if self.items.0.iter().all(|(key, item)| *key == item.id) {
            Ok(())
        } else {
            Err("an item of the plan is held under its own identifier")
        }
    }
}

impl<G> StateDocument<G> {
    /// Every rule of the contract of the state that its schema cannot state: those of the
    /// plan, of each gate and of each issue.
    ///
    /// # Errors
    ///
    /// The first rule broken.
    pub fn check(&self) -> Result<(), Broken> {
        self.plan.check()?;
        for gate in self.gates.0.values() {
            gate.check()?;
        }
        for issue in self.issues.items() {
            issue.check(&self.gates)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
