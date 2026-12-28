//! The transition table of the slice (SPEC-0002 R54; plan rule 1; task T14): one constant
//! table, [`TRANSITIONS`], one row per transition of the tables Issue transitions, Session
//! transitions and Gate transitions, in that order. Each row holds its identifier, its source
//! states, its input, the selectors that choose it among the rows of one source state and
//! input, its guards in the order of the column Guard, the named conditions it cites, its
//! targets with their effects, and the events it records in the order of the column Recorded,
//! with the rows it chains (R54). `decide` takes the row, evaluates its guards and applies its
//! effects, and never encodes a transition of its own.
//!
//! The rows are the specification as written. A column that names several outcomes holds them
//! all: `to` lists every target a row can reach and `records` every event and chained row, each
//! as the column writes it, in order. Which of them applies is held by the table too, as a clause
//! of the selection evaluated by the predicates of task T15: a target under a clause
//! ([`Target::When`]), an effect ([`Effect::If`]) and a record ([`Record::If`],
//! [`Record::IfReached`]), and `issue_unblocked` under the one rule of R31 ([`unblocks`]), so
//! that `decide`, `apply` and the model of the explorer read one table and restate no clause
//! (#358, review of the step of the effects, 2026-12-19; task T5). The project transitions are outside the slice ([`LAST_PROJECT_ROW`]) and the retired row
//! I40 is absent from the table ([`RETIRED`]); a retired row keeps its number, which is never
//! reused (decided by the maintainer on 2026-11-28, final check 6).

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::{
    ChecklistItemChecked, ChecklistItemConfirmed, ChecklistItemsDefined,
};
use wayloop_schemas::event::kinds::{
    CheckoutAcquired, CheckoutReleased, CoverageVerdict, ExecutorCallRecorded, HandoverRecorded,
    LeaseRenewed, PullRequestChecksCompleted, PullRequestClosed, PullRequestMerged,
    PullRequestOpened, PullRequestReopened, PullRequestReviewSubmitted, PullRequestSynchronized,
    ResultRejected, RulingRecorded, SessionEnded, SessionStarted,
};
use wayloop_schemas::event::machine::{
    ApprovalRecorded, ArtifactStatusChanged, AttemptFailed, BranchChangesObserved, GateBypassed,
    GateOpened, GateResolved, GateWaived, GateWithdrawn, HoldRemoved, InputIgnored, InputName,
    IssueBlocked, IssueDone, IssueUnblocked, QuestionAnswered, ReconciliationRequired,
    StepCompleted, StepFailed, StepRetried, StepStarted,
};
use wayloop_schemas::event::{EventKind, Payload};
use wayloop_schemas::state::{EvidenceKind, GateKind, HoldReason, IssueState, QuestionCategory};

use super::conditions::ConditionId;
use super::guards::{GuardId, HOLDS_TABLE, READY, subject_guards};
use super::profiles::GateClass;
use super::selectors::{Select, SelectorId};
use super::view::{InputView, IssueView};

wayloop_schemas::closed_enum! {
    /// The identifier of a row of the table (R54): `I<k>`, `S<k>` or `G<k>`. A retired row keeps
    /// its number and has no identifier here.
    pub enum TransitionId {
        /// Any observation whose `external_id` is recorded.
        I0 = "I0",
        /// The first claim.
        I1 = "I1",
        /// A later claim.
        I2 = "I2",
        /// A dispatch of the current step.
        I3 = "I3",
        /// The limit of turns reached.
        I4 = "I4",
        /// The result of `claim`.
        I5 = "I5",
        /// The result of `reanalysis`.
        I6 = "I6",
        /// The result of `counter_review`.
        I7 = "I7",
        /// The result of `checklist`.
        I8 = "I8",
        /// The result of `build`.
        I9 = "I9",
        /// A passing verification.
        I10 = "I10",
        /// A failed verification within the limits.
        I11 = "I11",
        /// A failure that reaches the limits of R27.
        I12 = "I12",
        /// A vote of a lens.
        I13 = "I13",
        /// The last lens with a unit `uncovered`.
        I14 = "I14",
        /// The pull request opened.
        I15 = "I15",
        /// The checks green and the merge gate kept.
        I16 = "I16",
        /// The checks green and the merge gate waived.
        I17 = "I17",
        /// The merge after the gate.
        I18 = "I18",
        /// The merge gate rejected.
        I19 = "I19",
        /// A required check failed.
        I20 = "I20",
        /// The head pushed by the open step.
        I21 = "I21",
        /// `verified_head` pushed outside a step.
        I22 = "I22",
        /// A check run or a review at a stale head.
        I23 = "I23",
        /// A merge that bypassed the gate.
        I24 = "I24",
        /// The pull request closed.
        I25 = "I25",
        /// The pull request reopened.
        I26 = "I26",
        /// A question raised by an agent.
        I27 = "I27",
        /// A failure of the step within the retries.
        I28 = "I28",
        /// A failure of the step beyond the retries.
        I29 = "I29",
        /// The end of a session with a hand-over, for each issue.
        I30 = "I30",
        /// The end of a lease, for each issue.
        I31 = "I31",
        /// The removal of a hold.
        I32 = "I32",
        /// A stop by a person.
        I33 = "I33",
        /// The task superseded.
        I34 = "I34",
        /// The issue closed without its merge.
        I35 = "I35",
        /// An observation of a finished issue.
        I36 = "I36",
        /// An invalid block of the tracker.
        I37 = "I37",
        /// The last lens with a unit `needs_validation`.
        I38 = "I38",
        /// A head other than `verified_head`, back to `verify`.
        I39 = "I39",
        /// A new head before the pull request.
        I41 = "I41",
        /// A check run outside `pull_request`.
        I42 = "I42",
        /// The branch moved during `review`.
        I43 = "I43",
        /// The result of `pull_request`.
        I44 = "I44",
        /// The issue closed by its pull request.
        I45 = "I45",
        /// A review without a coverage unit.
        I46 = "I46",
        /// A check run at a head not yet observed.
        I47 = "I47",
        /// The changed paths at `verified_head` of the tier `small`.
        I48 = "I48",
        /// A check run while the step `pull_request` runs.
        I49 = "I49",
        /// The changed paths recorded.
        I50 = "I50",
        /// A check run that decides nothing yet.
        I51 = "I51",
        /// A result that refutes an item.
        I52 = "I52",
        /// A status change or a lane overlap of the changed paths.
        I53 = "I53",
        /// The checks green while an item is not confirmed.
        I54 = "I54",
        /// A push at `pull_request` before the pull request is observed, deferred.
        I55 = "I55",
        /// The first claim of a task whose `branch_type` the recorded policy does not hold.
        I56 = "I56",
        /// The start of a session.
        S1 = "S1",
        /// The end of a session with a hand-over.
        S2 = "S2",
        /// The end of a session without a hand-over.
        S3 = "S3",
        /// The renewal of a lease.
        S4 = "S4",
        /// A late hand-over.
        S5 = "S5",
        /// The end of a lease.
        S6 = "S6",
        /// A gate opened.
        G1 = "G1",
        /// A gate approved.
        G2 = "G2",
        /// A gate rejected.
        G3 = "G3",
        /// A question answered.
        G4 = "G4",
        /// A gate withdrawn.
        G5 = "G5",
        /// An approval or an answer that fails its guards.
        G6 = "G6",
        /// A gate waived under the policy.
        G7 = "G7",
    }
}

/// The retired rows of the tables of SPEC-0002: absent from the table, their numbers never
/// reused.
pub const RETIRED: &[&str] = &["I40"];

/// The number of the last project transition, `P17`: the project transitions `P1` to `P17` are
/// absent from the table, outside the slice until R45 to R48 are built (plan rule 10, Table).
pub const LAST_PROJECT_ROW: u32 = 17;

wayloop_schemas::closed_enum! {
    /// The state of a session (section Sessions): `none` before `session_started`.
    pub enum SessionPhase {
        /// No session yet.
        None = "none",
        /// Open.
        Open = "open",
        /// Ended.
        Ended = "ended",
        /// Ended as `abandoned`, at the end of its lease.
        Abandoned = "abandoned",
    }
}

wayloop_schemas::closed_enum! {
    /// The state of a gate (section Gates and approval states): `none` before `gate_opened`,
    /// and after a waiver, which opens no gate.
    pub enum GatePhase {
        /// No gate.
        None = "none",
        /// Pending.
        Pending = "pending",
        /// Resolved.
        Resolved = "resolved",
        /// Withdrawn.
        Withdrawn = "withdrawn",
    }
}

/// A source state of a row: of an issue, a session or a gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// An `issue_state`.
    Issue(IssueState),
    /// A state of a session.
    Session(SessionPhase),
    /// A state of a gate.
    Gate(GatePhase),
}

/// The outcomes of a `step_result` that a step accepts (R18) and a row takes: `completed` for
/// every step but `verify`, `question_raised` for an executor step (I27). Any other outcome is
/// [`InputKind::Refused`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultOutcome {
    /// The outcome `completed`.
    Completed,
    /// The outcome `question_raised`.
    QuestionRaised,
}

impl ResultOutcome {
    /// Every outcome a row takes, in the order of the table.
    pub const ALL: [Self; 2] = [Self::Completed, Self::QuestionRaised];

    /// The outcome of `step_completed` that it is.
    #[must_use]
    pub const fn outcome(self) -> wayloop_schemas::event::machine::StepOutcome {
        match self {
            Self::Completed => wayloop_schemas::event::machine::StepOutcome::Completed,
            Self::QuestionRaised => wayloop_schemas::event::machine::StepOutcome::QuestionRaised,
        }
    }
}

/// A result input of the table Inputs that a step may refuse (R18): the input of
/// [`InputKind::Refused`]. `executor_failure` is no result a step accepts or refuses, so it has
/// no variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultInput {
    /// A `step_result`.
    StepResult,
    /// A `verification_result`.
    VerificationResult,
}

impl ResultInput {
    /// Every result input, in the order of the table Inputs.
    pub const ALL: [Self; 2] = [Self::StepResult, Self::VerificationResult];

    /// The refused result that a result named `input` is when its step does not take it or it
    /// fails a guard: a `verification_result`, or a `step_result` for every other result
    /// (I28, I29). The one mapping, which `decide`, the selection and the explorer read.
    #[must_use]
    pub fn of(input: InputName) -> Self {
        if input == InputName::VerificationResult {
            Self::VerificationResult
        } else {
            Self::StepResult
        }
    }

    /// The input of the table Inputs.
    #[must_use]
    pub const fn input(self) -> InputName {
        match self {
            Self::StepResult => InputName::StepResult,
            Self::VerificationResult => InputName::VerificationResult,
        }
    }
}

/// The input of a row: an input of the table Inputs, or a trigger that is no input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    /// An input of the table Inputs, other than `step_result`.
    Input(InputName),
    /// A `step_result` with the outcomes the row takes.
    StepResult(ResultOutcome),
    /// A result of the input, `step_result` or `verification_result`, of a kind or an outcome
    /// the step of its dispatch does not accept (`result_kind_mismatch`, R18), invalid, or
    /// failing a guard of the row of its outcome: taken by I28 and I29 only
    /// (#357, decided by the maintainer on 2026-12-06, review of #435, on the orchestrator's
    /// recommendation under the maintainer's authorization of that day).
    Refused(ResultInput),
    /// Any observation (I0, I36).
    AnyObservation,
    /// Due: the lease of the session ended (`due_events`; S6, I31).
    LeaseEnded,
    /// A subject reaches an approval state (G1, G7).
    ApprovalState,
    /// A trigger of a withdrawal (G5).
    WithdrawalTrigger,
    /// A failure that ends an attempt under R26 (I12).
    AttemptEnded,
    /// An input of the table Holds for a reason of the issue (I32).
    HoldsInput,
    /// Applied at once, or chained by another row (I39, I54).
    Chained,
}

impl InputKind {
    /// The class of the input (R4): the class of an input of the table Inputs, `result` for a
    /// `step_result` taken or refused, `observation` for any observation; none for a trigger
    /// that is no input.
    #[must_use]
    pub const fn class(self) -> Option<InputClass> {
        match self {
            Self::Input(input) => Some(class(input)),
            Self::StepResult(_) | Self::Refused(_) => Some(InputClass::Result),
            Self::AnyObservation => Some(InputClass::Observation),
            Self::LeaseEnded
            | Self::ApprovalState
            | Self::WithdrawalTrigger
            | Self::AttemptEnded
            | Self::HoldsInput
            | Self::Chained => None,
        }
    }

    /// The name of the input in the specification: the input of the table Inputs, or the name
    /// of the trigger.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Input(input) => input.id(),
            Self::Refused(result) => result.input().id(),
            Self::StepResult(_) => InputName::StepResult.id(),
            Self::AnyObservation => "any_observation",
            Self::LeaseEnded => "lease_ended",
            Self::ApprovalState => "approval_state",
            Self::WithdrawalTrigger => "withdrawal_trigger",
            Self::AttemptEnded => "attempt_ended",
            Self::HoldsInput => "holds_input",
            Self::Chained => "chained",
        }
    }
}

/// The guards that every result row has before its own (section Issue transitions, the
/// introduction of the table): written once, prepended to the guards of the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefix {
    /// No guard before those of the row.
    None,
    /// A result row: the dispatch current (R21) only; a result of a kind or an outcome that its
    /// step does not accept is recorded by I28 or I29
    /// ([`RuleId::ResultKindMismatch`](super::guards::RuleId::ResultKindMismatch); #357, decided
    /// by the maintainer on 2026-12-06, review of #435).
    Result,
    /// A result row of an executor step (I6 to I9, I13, I14, I27, I38, I52): those of a result,
    /// then the context of the dispatch (R84), the items admitted (R68, R71) and, for a dispatch
    /// of `review`, every item due answered (R70).
    ExecutorResult,
}

impl Prefix {
    /// The guards of the prefix, in their order.
    #[must_use]
    pub const fn guards(self) -> &'static [GuardId] {
        match self {
            Self::None => &[],
            Self::Result => &[GuardId::DispatchCurrent],
            Self::ExecutorResult => &[
                GuardId::DispatchCurrent,
                GuardId::ContextFresh,
                GuardId::ChecklistItemsAdmitted,
                GuardId::ItemsDueAnswered,
            ],
        }
    }
}

/// A guard of a row, as its column Guard writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    /// A named guard.
    Check(GuardId),
    /// The guards of another row ("The guards of I3", "As S2").
    OfRow(TransitionId),
    /// The guards of the failing row (I12).
    OfFailingRow,
    /// The guards of the row of the outcome of the result, the guard on the items excepted
    /// (I52).
    OfOutcomeRowExceptItems,
    /// The guards of readiness (R19), [`super::guards::READY`].
    Ready,
    /// The guards of the removal of a hold, as the table Holds says (I32),
    /// [`super::guards::HOLDS_TABLE`].
    HoldsTable,
    /// A guard that applies to one input of the row only.
    ForInput(InputKind, GuardId),
    /// The subject guards of the kind of the gate (R15), [`super::guards::subject_guards`].
    Subject,
}

/// A target of a row: the state it leaves the issue, the session or the gate in. A row whose
/// column To names several targets holds each; the first [`Target::When`] whose clause holds on
/// the views before the row is the one taken, and otherwise its one other target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The state does not change.
    Same,
    /// An `issue_state`.
    Issue(IssueState),
    /// The `issue_state`, when the clause holds: the target that the column To writes under a
    /// condition ("`checklist` when the tier skips it", I6).
    When(Select, IssueState),
    /// The step that checked the earliest refuted item (I52).
    RefutedStep,
    /// The target of the table Holds, computed at the removal (I32), after the effects of the
    /// row.
    HoldsTarget,
    /// The state of the row that the observation selects without the selector of this row
    /// (I53).
    SelectedRow,
    /// A state of a session.
    Session(SessionPhase),
    /// A state of a gate.
    Gate(GatePhase),
}

/// An effect of a row on the state of its issue, its session or its gate, as its column To
/// writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The issue is checked out.
    CheckedOut,
    /// The issue is no longer checked out.
    Released,
    /// A dispatch is opened.
    DispatchOpened,
    /// The dispatch is closed by its own result.
    DispatchClosed,
    /// The dispatch is closed by another input and kept in `cancelled_dispatches` (R75).
    DispatchCancelled,
    /// A hold of the reason is entered; a hold `question` is entered by [`Effect::Question`],
    /// which names its question.
    Hold(HoldReason),
    /// The hold `question` is entered with the question of [`Asked`] (table Questions; a hold is
    /// keyed by its gate, so each question is held apart).
    Question(Asked),
    /// The hold `reconciliation_required` is entered with the code `status_change_unapproved`
    /// (R79, I53), which a later observation removes (I43, I48, I50) and whose removal by a
    /// person records the approval of the changes (I32).
    StatusChangeHeld,
    /// The hold of the reason is removed, with the code of a hold `reconciliation_required`.
    HoldRemoved(HoldReason),
    /// The question of I46 withdrawn (`review_left`), and the hold `question` removed when no
    /// other question remains (I43, I48).
    NoUnitQuestionWithdrawn,
    /// The hold that the input names is removed (I26, I32).
    NamedHoldRemoved,
    /// Every hold is cleared.
    HoldsCleared,
    /// `attempt` plus one.
    AttemptPlusOne,
    /// `retries` plus one.
    RetriesPlusOne,
    /// `agent_questions` plus one.
    AgentQuestionsPlusOne,
    /// `items_due` of the dispatch of `review` set (R70).
    ItemsDueSet,
    /// The counts of the passing checks reset in `failures` (R27).
    FailuresReset,
    /// The counts of the failing checks plus one in `failures`; a check the run does not report
    /// keeps its count (R27; #505, decided by the maintainer on 2026-12-22).
    FailuresCounted,
    /// The head of the pull request recorded, `checks` set for it as `seen_checks` says.
    HeadRecorded,
    /// `head_pending` set.
    HeadPending,
    /// `head_pending` cleared.
    HeadPendingCleared,
    /// `checks` updated by the run (R38). In a row that also records the head (I39), applied
    /// after [`Effect::HeadRecorded`]: the head first, as `seen_checks` says, then the run.
    ChecksUpdated,
    /// The conclusions kept in `pending_checks`.
    PendingChecksKept,
    /// The conclusions kept in `seen_checks` at their head (I23).
    SeenChecksKept,
    /// `verified_head` set.
    VerifiedHeadSet,
    /// `verified_head` cleared.
    VerifiedHeadCleared,
    /// The merge gate opened and pending (I16), which a withdrawal names (review of #515).
    MergeGateOpened,
    /// The merge gate waived (I17), which no `gate_withdrawn` names ((p) of T7a).
    MergeGateWaived,
    /// The merge gate cleared at `merge` by the close of the pull request (I25), a pending or an
    /// approved gate only. Every move out of `merge` clears the merge gate by the one rule of
    /// `Cycle::enter`, not by an effect of its row (Q8 of #515, decided by the maintainer on
    /// 2026-12-26).
    MergeGateCleared,
    /// The pull request recorded.
    PullRequestRecorded,
    /// The pull request cleared and kept in `closed_pull_request`.
    PullRequestClosedKept,
    /// `closed_pull_request` restored as the pull request.
    ClosedPullRequestRestored,
    /// `closed_pull_request` dropped.
    ClosedPullRequestDropped,
    /// `pull_request_step_completed` set.
    PullRequestStepCompleted,
    /// `pull_request_pass_completed` set.
    PullRequestPassCompleted,
    /// `pull_request_pass_completed` cleared when the issue moves to `pull_request`.
    PullRequestPassCleared,
    /// `changed_paths` recorded with their head.
    ChangedPathsRecorded,
    /// The items of R71 reopened (I52).
    ItemsReopened,
    /// The review step abandoned and `panel_repeated` cleared (I52).
    ReviewAbandoned,
    /// The resumption of R91 (I2): `verified_head` cleared and the items of `development` and
    /// `review` reopened, under the clause of the row.
    BaseResumed,
    /// `base_moved` cleared (I2).
    BaseMovedCleared,
    /// `awaited_lane` cleared by the `checkout_acquired` of a claim (I1, I2; section Machines and
    /// state, field `awaited_lane`).
    AwaitedLaneCleared,
    /// The derived items of the phase `review` of the kind confirmed, defined first while the
    /// checklist holds none of that kind (section Checklists, Later passes): the `requirement`
    /// items at the last lens (I13), the `command` items when the checks are green (I16, I17).
    ReviewItemsConfirmed(EvidenceKind),
    /// `attempt` set to 1 and `failures` reset (table Holds: the answer `retry`, the removal of
    /// `stopped_by_policy`).
    AttemptsReset,
    /// `retries` and the repetition of the panel reset (table Holds: the removal of
    /// `executor_failure`, R23).
    RetriesReset,
    /// `turns` below their limit, which the `limits_set` that removes the hold `turn_limit`
    /// raised above them (table Holds, R28).
    TurnsBelowLimit,
    /// `awaited_lane` set to the lane of the question (table Holds: the answer `wait`, R85).
    AwaitedLaneSet,
    /// The pairs of the lane and of each path of the question added to `accepted_overlaps`
    /// (table Holds: the answer `proceed`, R85; #48, decided by the maintainer on 2026-12-19).
    OverlapsAccepted,
    /// `no_unit_acknowledged` set (table Holds: the answer to the question of I46, R49).
    NoUnitAcknowledged,
    /// The lease of the session extended (S4).
    LeaseExtended,
    /// The effects apply to one input of the row only, as its column To writes "for a
    /// `<input>`," (I39, I43), or as a rule of one input says (R38 for a check run; the field
    /// `changed_paths` for `branch_changes_observed`).
    ForInput(InputKind, &'static [Effect]),
    /// The effects of the column To, or of another column, written under a condition of the
    /// selection, which `decide` evaluates as it evaluates a selector: the hold of an unlinked
    /// pull request (I15), under the same clause as the records it goes with.
    If(Select, &'static [Effect]),
}

/// The question of a hold `question` that a row enters (table Questions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// A question of the category, opened by the engine (I12, I37, I38, I53).
    Category(QuestionCategory),
    /// The question that the result raises, of the category it names (I27).
    RaisedByTheResult,
    /// The question of I46, that the task has no coverage unit.
    NoCoverageUnit,
}

/// An entry of the column Recorded: an event, or the events of another row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// An event of the kind.
    Event(EventKind),
    /// The checklist events of the result (section Issue transitions).
    ChecklistEvents,
    /// The checklist events of another row (I17).
    ChecklistEventsOf(TransitionId),
    /// The events of the failing row up to the event of the kind, that event included (I12).
    FailingRowThrough(EventKind),
    /// The events of the row that the observation selects, other than its observed event (I53).
    SelectedRow,
    /// The events of the row of a moved head, other than its observed event (I26).
    MovedHeadRow,
    /// The events of the resolution of a waived question (G7, I53).
    ResolutionEvents,
    /// The events of the row of the approval of the kind (G7).
    ApprovalRow,
    /// The events of another row, chained: its effects applied and its events recorded except
    /// its own observed event.
    Chain(TransitionId),
    /// The events of the one row of these that the state selects, chained.
    ChainOneOf(&'static [TransitionId]),
    /// The observed event (I39, I43).
    ObservedEvent,
    /// The artifact transitions of R43.
    ArtifactTransitions,
    /// The records of the column Recorded written under a condition of the selection, which
    /// `decide` evaluates as it evaluates a selector, on the views before the row (I15).
    If(Select, &'static [Record]),
    /// The records written under a condition of the state that the input has reached where the
    /// column Recorded names them, after the effects of the row and of the rows recorded before
    /// them: the row of the checks of I26 "at `pull_request` with no dispatch", after the row of
    /// a moved head and the move of R49.
    IfReached(Select, &'static [Record]),
    /// The move of R49 at the removal of the last hold (table Holds, I26, I32), which reaches
    /// `pull_request` whatever the target of the row: while
    /// `no_unit_acknowledged` is set and the issue is at `review` with no hold left,
    /// `step_completed` of `review`, the issue to `pull_request` and
    /// `pull_request_pass_completed` cleared.
    MoveOfR49,
    /// The records of the column Recorded for one input of the row only, as [`Effect::ForInput`]
    /// for the effects: `result_rejected` for a refused result and `step_retried` for an
    /// `executor_failure` (I28, I29).
    ForInput(InputKind, &'static [Record]),
}

/// Every entry of `records`, those under a clause or an input included, in order: the one
/// traversal of a column Recorded.
#[must_use]
pub fn records_flat(records: &'static [Record]) -> Vec<&'static Record> {
    let mut out = Vec::new();
    for r in records {
        out.push(r);
        if let Record::If(_, inner) | Record::IfReached(_, inner) | Record::ForInput(_, inner) = r {
            out.extend(records_flat(inner));
        }
    }
    out
}

/// Every effect of `effects`, those under a clause or an input included, in order: the one
/// traversal of the effects of a column To.
#[must_use]
pub fn effects_flat(effects: &[Effect]) -> Vec<Effect> {
    let mut out = Vec::new();
    for e in effects {
        out.push(*e);
        if let Effect::If(_, inner) | Effect::ForInput(_, inner) = e {
            out.extend(effects_flat(inner));
        }
    }
    out
}

impl Effect {
    /// The hold the effect enters, if it enters one.
    #[must_use]
    pub const fn entered_hold(self) -> Option<HoldReason> {
        match self {
            Self::Hold(reason) => Some(reason),
            Self::Question(_) => Some(HoldReason::Question),
            Self::StatusChangeHeld => Some(HoldReason::ReconciliationRequired),
            Self::CheckedOut
            | Self::Released
            | Self::DispatchOpened
            | Self::DispatchClosed
            | Self::DispatchCancelled
            | Self::HoldRemoved(_)
            | Self::NoUnitQuestionWithdrawn
            | Self::NamedHoldRemoved
            | Self::HoldsCleared
            | Self::AttemptPlusOne
            | Self::RetriesPlusOne
            | Self::AgentQuestionsPlusOne
            | Self::ItemsDueSet
            | Self::FailuresReset
            | Self::FailuresCounted
            | Self::HeadRecorded
            | Self::HeadPending
            | Self::HeadPendingCleared
            | Self::ChecksUpdated
            | Self::PendingChecksKept
            | Self::SeenChecksKept
            | Self::VerifiedHeadSet
            | Self::VerifiedHeadCleared
            | Self::MergeGateOpened
            | Self::MergeGateWaived
            | Self::MergeGateCleared
            | Self::PullRequestRecorded
            | Self::PullRequestClosedKept
            | Self::ClosedPullRequestRestored
            | Self::ClosedPullRequestDropped
            | Self::PullRequestStepCompleted
            | Self::PullRequestPassCompleted
            | Self::PullRequestPassCleared
            | Self::ChangedPathsRecorded
            | Self::ItemsReopened
            | Self::ReviewAbandoned
            | Self::BaseResumed
            | Self::BaseMovedCleared
            | Self::AwaitedLaneCleared
            | Self::ReviewItemsConfirmed(_)
            | Self::AttemptsReset
            | Self::RetriesReset
            | Self::TurnsBelowLimit
            | Self::AwaitedLaneSet
            | Self::OverlapsAccepted
            | Self::NoUnitAcknowledged
            | Self::LeaseExtended
            | Self::ForInput(..)
            | Self::If(..) => None,
        }
    }
}

/// R31: whether a row records `issue_unblocked`, which the rows that list it record last, by the
/// row of the input and never by a row it chains, when the input removed the last hold of the
/// issue: the issue held one before the input (`held_before`) and holds none now (`held`). The one
/// rule of every row that lists the event, read by `decide` and by the model of the explorer.
#[must_use]
pub const fn unblocks(chained: bool, held_before: bool, held: bool) -> bool {
    !chained && held_before && !held
}

/// The rows whose `step_completed` records the outcome `changes_requested`, an outcome that only
/// the engine records (section Input classes, `step_result`; the column Recorded of I14 and I52):
/// the result asks for the work again, and the issue returns to the step that does it.
pub const CHANGES_REQUESTED: [TransitionId; 2] = [TransitionId::I14, TransitionId::I52];

/// The rows a row is evaluated before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    /// No priority.
    None,
    /// Every other row (I0, R33).
    All,
    /// These rows, of the same source state and input.
    Rows(&'static [TransitionId]),
}

/// A row of the table (R54).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    /// Its identifier.
    pub id: TransitionId,
    /// Its source states, as in the column From.
    pub from: &'static [Source],
    /// Its inputs, as in the column Input.
    pub input: &'static [InputKind],
    /// The guards every result row has before its own.
    pub prefix: Prefix,
    /// The clauses that choose it among the rows of one source state and input; no code
    /// (R55).
    pub selectors: &'static [Select],
    /// Its own guards, in the order of the column Guard; each with one code (R55).
    pub guards: &'static [Guard],
    /// The named conditions the row names, in any of its columns (section Named conditions,
    /// column Cited by).
    pub conditions: &'static [ConditionId],
    /// Its targets, as in the column To.
    pub to: &'static [Target],
    /// Its effects, as in the column To.
    pub effects: &'static [Effect],
    /// The events it records and the rows it chains, in the order of the column Recorded.
    pub records: &'static [Record],
    /// The rows it is evaluated before.
    pub before: Before,
}

impl Transition {
    /// Every guard of the row, the prefix first, in order; a guard of another row is named by
    /// its reference.
    pub fn guards(&self) -> impl Iterator<Item = Guard> + '_ {
        self.prefix
            .guards()
            .iter()
            .map(|guard| Guard::Check(*guard))
            .chain(self.guards.iter().copied())
    }

    /// Every clause of the columns To and Recorded of the row, each once: those of its targets,
    /// its effects and its records, at any depth.
    #[must_use]
    pub fn clauses(&self) -> Vec<Select> {
        let targets = self.to.iter().filter_map(|t| match t {
            Target::When(c, _) => Some(*c),
            Target::Same
            | Target::Issue(_)
            | Target::RefutedStep
            | Target::HoldsTarget
            | Target::SelectedRow
            | Target::Session(_)
            | Target::Gate(_) => None,
        });
        let effects = effects_flat(self.effects).into_iter().filter_map(|e| {
            if let Effect::If(c, _) = e {
                Some(c)
            } else {
                None
            }
        });
        let records = records_flat(self.records).into_iter().filter_map(|r| {
            if let Record::If(c, _) | Record::IfReached(c, _) = r {
                Some(*c)
            } else {
                None
            }
        });
        let mut out: Vec<Select> = Vec::new();
        for c in targets.chain(effects).chain(records) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    /// The rows that this row is evaluated before (column Guard): for I53, the rows of which it
    /// applies the one that the observation selects without its conflict.
    #[must_use]
    pub const fn evaluated_before(&self) -> &'static [TransitionId] {
        match self.before {
            Before::Rows(rows) => rows,
            Before::None | Before::All => &[],
        }
    }

    /// The issue state that the column To of the row reaches for `input` taken as `on` in
    /// `source`, read on the views before the row: the state of the first target whose clause
    /// holds, otherwise its one other target, the source for [`Target::Same`]; none for a target
    /// that the effects of the row compute (I32, I52, I53) or of another machine.
    #[must_use]
    pub fn reached(
        &self,
        source: Source,
        on: InputKind,
        issue: &IssueView,
        input: &InputView,
    ) -> Option<IssueState> {
        let Source::Issue(from) = source else {
            return None;
        };
        let when = self.to.iter().find_map(|t| match t {
            Target::When(clause, state) if clause.holds(source, on, issue, input) => Some(*state),
            Target::When(..)
            | Target::Same
            | Target::Issue(_)
            | Target::RefutedStep
            | Target::HoldsTarget
            | Target::SelectedRow
            | Target::Session(_)
            | Target::Gate(_) => None,
        });
        when.or_else(|| {
            self.to.iter().find_map(|t| match t {
                Target::Issue(state) => Some(*state),
                Target::Same => Some(from),
                Target::When(..)
                | Target::RefutedStep
                | Target::HoldsTarget
                | Target::SelectedRow
                | Target::Session(_)
                | Target::Gate(_) => None,
            })
        })
    }

    /// Whether the effects of the row count an attempt for `input` taken as `on` in `source`:
    /// [`Effect::AttemptPlusOne`], at its top or under the clauses and inputs that hold.
    #[must_use]
    pub fn counts_attempt(
        &self,
        source: Source,
        on: InputKind,
        issue: &IssueView,
        input: &InputView,
    ) -> bool {
        fn walk(
            effects: &[Effect],
            source: Source,
            on: InputKind,
            issue: &IssueView,
            input: &InputView,
        ) -> bool {
            effects.iter().any(|e| {
                if let Effect::ForInput(kind, inner) = e {
                    *kind == on && walk(inner, source, on, issue, input)
                } else if let Effect::If(clause, inner) = e {
                    clause.holds(source, on, issue, input) && walk(inner, source, on, issue, input)
                } else {
                    *e == Effect::AttemptPlusOne
                }
            })
        }
        walk(self.effects, source, on, issue, input)
    }

    /// R27, I12: whether the row, taken for `input` as `on` in `source`, is decided by I12 with
    /// itself as the failing row: it counts an attempt and the limits of R27 are reached.
    #[must_use]
    pub fn fails_at_the_limits(
        &self,
        source: Source,
        on: InputKind,
        issue: &IssueView,
        input: &InputView,
    ) -> bool {
        self.id != TransitionId::I12
            && SelectorId::AttemptLimitsReached.holds(issue, input)
            && self.counts_attempt(source, on, issue, input)
    }

    /// Whether the row takes `on`: its column Input names it, or names any observation and
    /// `on` is one.
    #[must_use]
    pub fn takes(&self, on: InputKind) -> bool {
        self.input.contains(&on)
            || (matches!(on.class(), Some(InputClass::Observation))
                && self.input.contains(&InputKind::AnyObservation))
    }

    /// The guards the row evaluates for an input, the prefix first, in the order of the column
    /// Guard, each reference resolved in `at` (R6). A guard of one input applies to that input
    /// only.
    #[must_use]
    pub fn resolved_guards(&self, at: &GuardContext<'_>) -> Vec<GuardId> {
        let mut out: Vec<GuardId> = self.prefix.guards().to_vec();
        for guard in self.guards {
            guard.resolve(at, &mut out);
        }
        out
    }

    /// The guards of the row that fail for `issue` and `input`, references resolved in `at`, in
    /// the order of the column Guard: the one evaluation of the guards of a row.
    #[must_use]
    pub fn failing_guards(
        &self,
        at: &GuardContext<'_>,
        issue: &IssueView,
        input: &InputView,
    ) -> Vec<GuardId> {
        self.resolved_guards(at)
            .into_iter()
            .filter(|guard| !guard.holds(issue, input))
            .collect()
    }
}

/// The rows whose guards G6 evaluates: an approval or an answer that fails the guards of G2,
/// G3 or G4 is recorded by G6 (the row G6, "failing G2 to G4"), so G6 is taken before them.
pub const EVALUATED_BY_G6: &[TransitionId] =
    &[TransitionId::G2, TransitionId::G3, TransitionId::G4];

impl<'a> GuardContext<'a> {
    /// The context of `input` taken as `on`, with the failing row of I12 and the row of the
    /// outcome of I52 when there are.
    #[must_use]
    pub fn of(
        on: InputKind,
        input: &InputView,
        failing: Option<&'a Transition>,
        outcome: Option<&'a Transition>,
    ) -> Self {
        Self {
            on,
            gate: input.gate.map(GateClass::kind),
            failing,
            outcome,
        }
    }
}

/// What the references of the column Guard resolve to for one input (R6).
#[derive(Debug, Clone, Copy)]
pub struct GuardContext<'a> {
    /// The input kind the row takes.
    pub on: InputKind,
    /// The kind of the gate of a gate row, whose subject guards apply (R15).
    pub gate: Option<GateKind>,
    /// The failing row of I12.
    pub failing: Option<&'a Transition>,
    /// The row of the outcome of the result of I52.
    pub outcome: Option<&'a Transition>,
}

impl Guard {
    /// Appends to `out` the guards this entry of the column Guard names, in order, in `at`.
    fn resolve(self, at: &GuardContext<'_>, out: &mut Vec<GuardId>) {
        match self {
            Self::Check(guard) => out.push(guard),
            Self::OfRow(id) => {
                if let Some(other) = row(id) {
                    for guard in other.guards {
                        guard.resolve(at, out);
                    }
                }
            }
            Self::OfFailingRow => {
                if let Some(failing) = at.failing {
                    out.extend(failing.resolved_guards(at));
                }
            }
            Self::OfOutcomeRowExceptItems => {
                if let Some(outcome) = at.outcome {
                    let mut own = Vec::new();
                    for guard in outcome.guards {
                        guard.resolve(at, &mut own);
                    }
                    out.extend(
                        own.into_iter()
                            .filter(|guard| *guard != GuardId::PhaseItemsChecked),
                    );
                }
            }
            Self::Ready => out.extend_from_slice(READY),
            Self::HoldsTable => out.extend_from_slice(HOLDS_TABLE),
            Self::ForInput(on, guard) => {
                if on == at.on {
                    out.push(guard);
                }
            }
            Self::Subject => {
                if let Some(kind) = at.gate {
                    out.extend_from_slice(subject_guards(kind));
                }
            }
        }
    }
}

/// The class of an input (R4, section Input classes; the column Class of the table Inputs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputClass {
    /// A command: refused when it does not fit the state.
    Command,
    /// A result of a dispatch.
    Result,
    /// An observation: never refused for its state (R32).
    Observation,
}

/// The class of `input`, the column Class of the table Inputs.
#[must_use]
pub const fn class(input: InputName) -> InputClass {
    match input {
        InputName::RunStartRequested
        | InputName::SessionStartRequested
        | InputName::ClaimRequested
        | InputName::StepRequested
        | InputName::ProjectStepRequested
        | InputName::LeaseRenewalRequested
        | InputName::SessionEndRequested
        | InputName::HandoverSubmitted
        | InputName::SpecificationSubmitted => InputClass::Command,
        InputName::StepResult
        | InputName::VerificationResult
        | InputName::ExecutorFailure
        | InputName::CouncilReport
        | InputName::PlanProposal
        | InputName::RoadmapChangeProposal
        | InputName::CounterReviewReport => InputClass::Result,
        InputName::PlanObserved
        | InputName::BranchChangesObserved
        | InputName::BriefSubmitted
        | InputName::Approval
        | InputName::Answer
        | InputName::UnblockRequested
        | InputName::StopRequested
        | InputName::StatusChangeRequested
        | InputName::PullRequestOpened
        | InputName::PullRequestSynchronized
        | InputName::PullRequestChecksCompleted
        | InputName::PullRequestReviewSubmitted
        | InputName::PullRequestMerged
        | InputName::PullRequestClosed
        | InputName::PullRequestReopened
        | InputName::IssueClosed
        | InputName::IssueReopened
        | InputName::DefaultBranchPushed
        | InputName::TrackerBlockInvalid => InputClass::Observation,
    }
}

/// Whether starting `step` counts a turn: an executor step (table Issue states, column Turn).
#[must_use]
pub fn counts_a_turn(step: IssueStep) -> bool {
    EXECUTOR_STEPS.contains(&from(step))
}

/// The row of `id`.
#[must_use]
pub fn row(id: TransitionId) -> Option<&'static Transition> {
    TRANSITIONS.iter().find(|row| row.id == id)
}

/// The kind of the event of the payload `P`.
macro_rules! ev {
    ($payload:ty) => {
        Record::Event(<$payload as Payload>::KIND)
    };
}

/// A kind of the catalogue of SPEC-0003 that the table records and that 0.1.0 does not register
/// yet: each is replaced by the kind of its payload when its contract is added (SPEC-0003 R65),
/// and a test of the core keeps each one out of the registry until then.
pub mod pending {
    use wayloop_schemas::event::EventKind;

    /// The issue cycle ended by a superseded task (I34, R40).
    pub const ISSUE_SUPERSEDED: EventKind = EventKind::new("issue_superseded");
    /// A covered unit with a cited file that a merge changed (I18, I24, R51).
    pub const COVERAGE_STALE: EventKind = EventKind::new("coverage_stale");
    /// A merge or a push touched the lane of a released issue (I18, I24, R91; task T7b).
    pub const ISSUE_BASE_MOVED: EventKind = EventKind::new("issue_base_moved");
    /// Every kind of this module.
    pub const ALL: [EventKind; 3] = [ISSUE_SUPERSEDED, COVERAGE_STALE, ISSUE_BASE_MOVED];
}

/// An issue state of a step.
pub(crate) const fn at(step: IssueStep) -> IssueState {
    IssueState::Step(step)
}

/// The source state of a step.
const fn from(step: IssueStep) -> Source {
    Source::Issue(at(step))
}

/// The target state of a step.
const fn to(step: IssueStep) -> Target {
    Target::Issue(at(step))
}

const OPEN: Source = Source::Issue(IssueState::Open);
const CLAIM: Source = from(IssueStep::Claim);
const REANALYSIS: Source = from(IssueStep::Reanalysis);
const COUNTER_REVIEW: Source = from(IssueStep::CounterReview);
const CHECKLIST: Source = from(IssueStep::Checklist);
const BUILD: Source = from(IssueStep::Build);
const VERIFY: Source = from(IssueStep::Verify);
const REVIEW: Source = from(IssueStep::Review);
const PULL_REQUEST: Source = from(IssueStep::PullRequest);
const MERGE: Source = from(IssueStep::Merge);
const DONE: Source = Source::Issue(IssueState::Done);
const SUPERSEDED: Source = Source::Issue(IssueState::Superseded);

/// The number of issue states.
const STATES: usize = IssueState::ALL.len();

/// Every issue state as a source, in the order of [`IssueState::ALL`].
#[expect(
    clippy::indexing_slicing,
    reason = "evaluated when compiled: an index out of bounds does not compile"
)]
const fn every_state() -> [Source; STATES] {
    let mut all = [OPEN; STATES];
    let mut i = 0;
    while i < STATES {
        all[i] = Source::Issue(IssueState::ALL[i]);
        i += 1;
    }
    all
}

/// The number of non-terminal issue states, read from [`IssueState::is_terminal`]; the
/// assertion below keeps the terminal states last, so `N` is the start of `ANY`.
#[expect(
    clippy::indexing_slicing,
    reason = "evaluated when compiled: an index out of bounds does not compile"
)]
const NON_TERMINAL: usize = {
    let mut count = 0;
    let mut i = 0;
    while i < STATES {
        if !IssueState::ALL[i].is_terminal() {
            assert!(
                i == count,
                "a terminal issue state comes before a non-terminal one"
            );
            count += 1;
        }
        i += 1;
    }
    count
};

/// Any state, in the order of the cycle.
const ANY: &[Source] = &every_state();
/// `N`: any non-terminal state.
const N: &[Source] = ANY.split_at(NON_TERMINAL).0;
/// `N` except `open`, the first state.
const N_EXCEPT_OPEN: &[Source] = N.split_at(1).1;
/// `X`: any state from `claim` to `pull_request`, `N` without `open` and `merge`, the last.
const X: &[Source] = N_EXCEPT_OPEN.split_at(N_EXCEPT_OPEN.len() - 1).0;
/// `N` other than `pull_request` (I42).
const N_EXCEPT_PULL_REQUEST: &[Source] = &[
    OPEN,
    CLAIM,
    REANALYSIS,
    COUNTER_REVIEW,
    CHECKLIST,
    BUILD,
    VERIFY,
    REVIEW,
    MERGE,
];

/// The executor steps: the steps whose start counts a turn (table Issue states).
const EXECUTOR_STEPS: &[Source] = &[REANALYSIS, COUNTER_REVIEW, CHECKLIST, BUILD, REVIEW];

const SAME: &[Target] = &[Target::Same];

const SESSION_OPEN: Source = Source::Session(SessionPhase::Open);
const GATE_PENDING: Source = Source::Gate(GatePhase::Pending);
/// G5: a resolved gate, an approved merge gate.
const GATE_RESOLVED: Source = Source::Gate(GatePhase::Resolved);

/// The empty row: the defaults of every row of the table, each overridden by the rows that set
/// it.
const ROW: Transition = Transition {
    id: TransitionId::I0,
    from: &[],
    input: &[],
    prefix: Prefix::None,
    selectors: &[],
    guards: &[],
    conditions: &[],
    to: SAME,
    effects: &[],
    records: &[],
    before: Before::None,
};

/// The row of a `pull_request_synchronized` that records a new head and changes nothing else
/// (I21, I41): the guard, the effects and the event they share, written once.
const RECORDS_A_NEW_HEAD: Transition = Transition {
    guards: &[Guard::Check(GuardId::NewHead)],
    conditions: &[ConditionId::NewHead],
    effects: &[Effect::HeadRecorded, Effect::HeadPendingCleared],
    records: &[ev!(PullRequestSynchronized)],
    ..ROW
};

/// The row of the result `completed` of an executor step that moves the issue to the next step
/// (I6 to I9): its input, its prefix, its effect and its events, written once.
const COMPLETES_AN_EXECUTOR_STEP: Transition = Transition {
    input: &[InputKind::StepResult(ResultOutcome::Completed)],
    prefix: Prefix::ExecutorResult,
    effects: &[Effect::DispatchClosed],
    records: &[
        ev!(ExecutorCallRecorded),
        ev!(RulingRecorded),
        Record::ChecklistEvents,
        ev!(StepCompleted),
    ],
    ..ROW
};

/// A `step_result` its step does not accept (I28, I29).
const REFUSED_STEP_RESULT: InputKind = InputKind::Refused(ResultInput::StepResult);
/// A `verification_result` its step does not accept (I28, I29).
const REFUSED_VERIFICATION_RESULT: InputKind = InputKind::Refused(ResultInput::VerificationResult);
/// An executor failure (I28, I29).
const EXECUTOR_FAILURE: InputKind = InputKind::Input(InputName::ExecutorFailure);

/// The record of a refused result: `result_rejected` (I28, I29). A named constant, since nested
/// slices of `Record` cannot be built inside the table on the minimum supported Rust version.
const REJECTED: &[Record] = &[ev!(ResultRejected)];

/// The record of an executor failure within the retries: `step_retried` (I28, R23).
const RETRIED: &[Record] = &[ev!(StepRetried)];

/// The row that records a refused result or an executor failure (I28, I29): its sources, its
/// inputs and its prefix, written once.
const REJECTS_A_RESULT: Transition = Transition {
    from: X,
    input: &[
        REFUSED_STEP_RESULT,
        REFUSED_VERIFICATION_RESULT,
        EXECUTOR_FAILURE,
    ],
    prefix: Prefix::Result,
    ..ROW
};

use ConditionId as C;
use GuardId as G;
use InputName as In;
use SelectorId as Sel;
use TransitionId as T;

/// The row of a run of the required checks at `pull_request` that moves the issue to `merge`
/// (I16, I17): its source, its input and its target, written once.
const MOVES_TO_MERGE_ON_THE_CHECKS: Transition = Transition {
    from: &[PULL_REQUEST],
    input: &[InputKind::Input(In::PullRequestChecksCompleted)],
    to: &[to(IssueStep::Merge)],
    ..ROW
};

/// The rows I12, I16, I17, I20 and I54, one of which the checks select (I15, I22, I44).
const ROW_OF_THE_CHECKS: &[TransitionId] = &[T::I12, T::I16, T::I17, T::I20, T::I54];

/// The clause under which I15 names a pull request that does not close its issue
/// (`reconciliation_required` with `pull_request_unlinked`).
const UNLINKED: Select = Select::Not(SelectorId::PullRequestClosesIssue);

/// The clause under which I15 enters the hold of a pull request that does not close its issue
/// and records its `issue_blocked`: the issue is not held with `reconciliation_required` yet
/// ((cc) of T7a, #515, decided by the maintainer on 2026-12-28): one clause for its effect and
/// its record.
const UNLINKED_ENTERS: Select = Select::Is(SelectorId::UnlinkedEntersHold);

/// The clause under which I15 chains the row of the checks: the pull request closes its issue.
const LINKED: Select = Select::Is(SelectorId::PullRequestClosesIssue);

/// The effect I15 applies when the pull request does not close its issue: the hold
/// `reconciliation_required`, entered only by an issue not held with it yet, under the same
/// clauses as its `issue_blocked`, nested as its record is ([`UNLINKED_RECORDS`]): the hold
/// under `unlinked_enters_hold` alone would be entered in a case where its `issue_blocked`,
/// under `not:pull_request_closes_issue` first, is not recorded (review of #552). Named
/// constants, for the minimum supported Rust version.
const UNLINKED_HOLD: &[Effect] = &[Effect::If(
    UNLINKED_ENTERS,
    &[Effect::Hold(HoldReason::ReconciliationRequired)],
)];

/// The events I15 records when the pull request does not close its issue: its
/// `reconciliation_required`, `issue_blocked` when it enters the hold, the hold it removed, and no
/// chained row. A named constant, since nested slices of `Record` cannot be built inside the
/// table on the minimum supported Rust version.
const UNLINKED_RECORDS: &[Record] = &[
    ev!(ReconciliationRequired),
    Record::If(UNLINKED_ENTERS, BLOCKED),
    ev!(HoldRemoved),
];

/// The events I15 records when the pull request closes its issue: the row of the checks it
/// selects, then `hold_removed` and `issue_unblocked`.
const LINKED_RECORDS: &[Record] = &[
    Record::ChainOneOf(ROW_OF_THE_CHECKS),
    ev!(HoldRemoved),
    ev!(IssueUnblocked),
];

// The clauses of the columns To and Recorded (#358, review of the step of the effects,
// 2026-12-19; task T5), each named once and cited by the rows that write it. The records under
// a clause are named constants, since nested slices of `Record` cannot be built inside the table
// on the minimum supported Rust version.

/// I10: `verify` skips `review` (R25, R72).
const REVIEW_SKIPPED: Select = Select::Is(SelectorId::ReviewSkipped);
/// I12, the answer `retry`, the removal of `stopped_by_policy` and of `pull_request_closed`: the
/// issue is at `build` or a later state, never moved forward (#359).
pub(crate) const AT_BUILD_OR_LATER: Select = Select::Is(SelectorId::AtBuildOrLater);
/// I4: the issue has no pull request, so the hold releases its checkout (R88).
const WITHOUT_PULL_REQUEST: Select = Select::Is(SelectorId::WithoutPullRequest);
/// I4 with no pull request: the release of R88 (a named constant for the minimum supported Rust
/// version).
const RELEASED_BY_R88: &[Effect] = &[Effect::Released];
/// I4 with no pull request: `checkout_released` (`held`) and the task back to `approved` (R88).
const RELEASE_OF_R88: &[Record] = &[ev!(CheckoutReleased), Record::ArtifactTransitions];
/// I2: the resumption of R91 applies (`base_moved`, released without a pull request, at `build`
/// or later).
const RESUMES: Select = Select::Is(SelectorId::ResumesFromBase);
/// I13: the result is of the last lens, which moves the issue to `pull_request`.
const LAST_LENS: Select = Select::Is(SelectorId::LastLens);
/// I27: `agent_questions` plus one only for the categories that R83 counts.
const QUESTION_COUNTED: Select = Select::Is(SelectorId::QuestionCounted);
/// I16, I17: the recorded policy lists a required check.
const CHECKS_LISTED: Select = Select::Is(SelectorId::RequiredChecksListed);
/// I15, I26: the issue is at `merge`.
const AT_MERGE: Select = Select::Is(SelectorId::AtMerge);
/// I20, I22, I25, I39: the merge gate is pending or approved, an opened gate to withdraw.
const MERGE_GATE_TO_WITHDRAW: Select = Select::Is(SelectorId::MergeGateToWithdraw);
/// I24, I34: a gate of the issue is pending.
const A_GATE_PENDING: Select = Select::Is(SelectorId::GatePending);
/// I24, I25, I34, I44: the issue is checked out.
const CHECKED_OUT: Select = Select::Is(SelectorId::CheckedOut);
/// I43, I48: the question of I46 is pending.
const NO_UNIT_QUESTION: Select = Select::Is(SelectorId::NoUnitQuestionPending);
/// I43, I48, I50: the hold `reconciliation_required` has the code `status_change_unapproved`.
const STATUS_CHANGE_HOLD: Select = Select::Is(SelectorId::StatusChangeHold);
/// I31: the expired lease closes a dispatch.
const DISPATCH_OPEN: Select = Select::Is(SelectorId::DispatchIsOpen);
/// I52: the refuted item was checked by `build`.
const REFUTED_AT_BUILD: Select = Select::Is(SelectorId::RefutedAtBuild);
/// I32: the answer `rebuild` to a question `lane_overlap`.
const REBUILDS: Select = Select::Is(SelectorId::Rebuilds);
/// I53: an unapproved status change (R79).
const STATUS_CHANGE: Select = Select::Is(SelectorId::StatusChangeUnapproved);
/// I53: an unapproved status change of an issue not yet held with `reconciliation_required`,
/// which enters that hold (R79; (y) and (aa) of T7a).
const STATUS_CHANGE_ENTERS: Select = Select::Is(SelectorId::StatusChangeEntersHold);
/// I53: a lane overlap whose question is asked (R85).
const OVERLAP_ASKED: Select = Select::Is(SelectorId::LaneOverlapAsked);

/// The record of the items of a lens, defined once for I13 and I16 (a constant, not a nested
/// borrow, so that the minimum supported Rust version evaluates it at compile time).
const ITEMS_DEFINED: &[Record] = &[ev!(ChecklistItemsDefined)];
/// I13 at the last lens: `checklist_items_defined` while no `requirement` item of `review` is
/// defined, then the check and the confirmation of those items.
const REVIEW_REQUIREMENTS: &[Record] = &[
    Record::If(
        Select::Not(SelectorId::ReviewRequirementsDefined),
        ITEMS_DEFINED,
    ),
    ev!(ChecklistItemChecked),
    ev!(ChecklistItemConfirmed),
];
/// I16 with a required check: `checklist_items_defined` while no `command` item of `review` is
/// defined, then the check and the confirmation of those items.
const REVIEW_COMMANDS: &[Record] = &[
    Record::If(
        Select::Not(SelectorId::ReviewCommandsDefined),
        ITEMS_DEFINED,
    ),
    ev!(ChecklistItemChecked),
    ev!(ChecklistItemConfirmed),
];
/// `pull_request_review_submitted`, when it is the input (I19).
const REVIEW_SUBMITTED: &[Record] = &[ev!(PullRequestReviewSubmitted)];
/// `pull_request_checks_completed`, for a check run (I23).
const CHECK_RUN: &[Record] = &[ev!(PullRequestChecksCompleted)];
/// `approval_recorded` with the status changes of the hold it removes (I32, R79).
const APPROVED: &[Record] = &[ev!(ApprovalRecorded)];
/// `reconciliation_required` (`status_change_unapproved`) (I53).
const RECONCILIATION: &[Record] = &[ev!(ReconciliationRequired)];
/// `gate_opened` (`lane_overlap`) (I53).
const OPENED: &[Record] = &[ev!(GateOpened)];
/// `issue_blocked`, once (I53).
const BLOCKED: &[Record] = &[ev!(IssueBlocked)];
/// `gate_waived` and the events of its resolution (I53, R85).
const WAIVED_OVERLAP: &[Record] = &[ev!(GateWaived), Record::ResolutionEvents];
/// `gate_withdrawn`, under the clause of the row that records it.
const WITHDRAWN: &[Record] = &[ev!(GateWithdrawn)];
/// `checkout_released`, if checked out (I24, I25, I34, I44).
const RELEASED: &[Record] = &[ev!(CheckoutReleased)];
/// `attempt_failed`, under the clause of the row that counts the attempt (I31, I32, I52).
const FAILED: &[Record] = &[ev!(AttemptFailed)];
/// I44: the row of the checks, only with no head pending.
const CHECKS_WITHOUT_HEAD_PENDING: &[Record] = &[Record::If(
    Select::Not(SelectorId::HeadPending),
    &[Record::ChainOneOf(ROW_OF_THE_CHECKS)],
)];
/// I26: the row that the restored pull request and its checks select.
const ROW_OF_THE_REOPENED_CHECKS: &[Record] = &[Record::ChainOneOf(&[
    T::I12,
    T::I16,
    T::I17,
    T::I20,
    T::I39,
    T::I51,
    T::I54,
])];
/// I53: the clause of `issue_blocked`, recorded for each hold that the input enters (#358,
/// decided by the maintainer on 2026-12-18; one for each hold, (v) of T7a, #515, decided by the
/// maintainer on 2026-12-28).
pub(crate) const ENTERS_A_HOLD: Select = Select::Any(&[STATUS_CHANGE_ENTERS, OVERLAP_ASKED]);

/// The transition table of the slice: the rows of the tables Issue transitions, Session
/// transitions and Gate transitions of SPEC-0002, in that order (R54).
pub const TRANSITIONS: &[Transition] = &[
    Transition {
        id: T::I0,
        from: ANY,
        input: &[InputKind::AnyObservation],
        selectors: &[Select::Is(Sel::ExternalIdRecorded)],
        before: Before::All,
        ..ROW
    },
    Transition {
        id: T::I1,
        from: &[OPEN],
        input: &[InputKind::Input(In::ClaimRequested)],
        selectors: &[Select::NotRow(T::I56)],
        guards: &[Guard::Check(G::SessionOpen), Guard::Ready],
        to: &[to(IssueStep::Claim)],
        effects: &[Effect::CheckedOut, Effect::AwaitedLaneCleared],
        records: &[ev!(CheckoutAcquired), Record::ArtifactTransitions],
        ..ROW
    },
    Transition {
        id: T::I2,
        from: N_EXCEPT_OPEN,
        input: &[InputKind::Input(In::ClaimRequested)],
        guards: &[Guard::OfRow(T::I1)],
        to: &[Target::Same, Target::When(RESUMES, at(IssueStep::Build))],
        effects: &[
            Effect::CheckedOut,
            Effect::If(RESUMES, &[Effect::BaseResumed]),
            Effect::BaseMovedCleared,
            Effect::AwaitedLaneCleared,
        ],
        // "Task to `implementing` if `approved`": the artifact transitions of R43 at a later
        // claim, none when the task is already `implementing` (#48, T6a: the conformance test
        // found the event recorded for a task that has no transition).
        records: &[ev!(CheckoutAcquired), Record::ArtifactTransitions],
        ..ROW
    },
    Transition {
        id: T::I3,
        from: X,
        input: &[InputKind::Input(In::StepRequested)],
        selectors: &[Select::NotRow(T::I4), Select::NotRow(T::I46)],
        guards: &[
            Guard::Check(G::SenderHoldsCheckout),
            Guard::Check(G::StepIsCurrent),
            Guard::Check(G::NoOpenDispatch),
            Guard::Check(G::NoHold),
            Guard::Check(G::CounterReviewerIndependent),
            Guard::Check(G::LensExpected),
            Guard::Check(G::ReviewerIndependent),
            Guard::Check(G::PathsAtVerifiedHead),
            Guard::Check(G::StepBudgetAvailable),
        ],
        effects: &[
            Effect::DispatchOpened,
            Effect::If(
                Select::Is(SelectorId::ReviewRequested),
                &[Effect::ItemsDueSet],
            ),
        ],
        records: &[ev!(StepStarted)],
        ..ROW
    },
    Transition {
        id: T::I4,
        from: X,
        input: &[InputKind::Input(In::StepRequested)],
        selectors: &[Select::Is(Sel::TurnLimitReached), Select::NotRow(T::I46)],
        guards: &[Guard::OfRow(T::I3)],
        effects: &[
            Effect::Hold(HoldReason::TurnLimit),
            Effect::If(WITHOUT_PULL_REQUEST, RELEASED_BY_R88),
        ],
        // The release of R88 at the hold, with no pull request (AC31; #48, decided by the
        // orchestrator on 2026-12-19, pending the maintainer's approval of the pull request).
        records: &[
            ev!(IssueBlocked),
            Record::If(WITHOUT_PULL_REQUEST, RELEASE_OF_R88),
        ],
        ..ROW
    },
    Transition {
        id: T::I5,
        from: &[CLAIM],
        input: &[InputKind::StepResult(ResultOutcome::Completed)],
        prefix: Prefix::Result,
        // `result_schema`: the one rule for every result (R23; #48, decided by the maintainer
        // on 2026-12-21).
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::CheckoutNamesMatch),
        ],
        to: &[to(IssueStep::Reanalysis)],
        effects: &[Effect::DispatchClosed],
        records: &[ev!(StepCompleted)],
        ..ROW
    },
    Transition {
        id: T::I6,
        from: &[REANALYSIS],
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::PhaseItemsChecked),
        ],
        to: &[
            to(IssueStep::CounterReview),
            Target::When(
                Select::Is(SelectorId::CounterReviewSkipped),
                at(IssueStep::Checklist),
            ),
        ],
        ..COMPLETES_AN_EXECUTOR_STEP
    },
    Transition {
        id: T::I7,
        from: &[COUNTER_REVIEW],
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::ObjectionsRuled),
        ],
        to: &[to(IssueStep::Checklist)],
        ..COMPLETES_AN_EXECUTOR_STEP
    },
    Transition {
        id: T::I8,
        from: &[CHECKLIST],
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::CitedRequirementsListed),
            Guard::Check(G::PhaseItemsChecked),
        ],
        to: &[to(IssueStep::Build)],
        ..COMPLETES_AN_EXECUTOR_STEP
    },
    Transition {
        id: T::I9,
        from: &[BUILD],
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::PhaseItemsChecked),
        ],
        to: &[to(IssueStep::Verify)],
        ..COMPLETES_AN_EXECUTOR_STEP
    },
    Transition {
        id: T::I10,
        from: &[VERIFY],
        input: &[InputKind::Input(In::VerificationResult)],
        prefix: Prefix::Result,
        selectors: &[Select::Is(Sel::VerificationPassed)],
        // `result_schema`: the one rule for every result, read for I10 and I11 (R23; #48,
        // decided by the maintainer on 2026-12-21, read by the orchestrator on 2026-12-22).
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::VerifiedHeadNotStale),
            Guard::Check(G::VerifiedHeadNotPending),
            Guard::Check(G::ChecksReported),
            Guard::Check(G::ChecksExpected),
            Guard::Check(G::VerifiedItemsDue),
        ],
        conditions: &[C::StaleHead, C::MovedAfterVerify],
        to: &[
            Target::When(REVIEW_SKIPPED, at(IssueStep::PullRequest)),
            to(IssueStep::Review),
        ],
        effects: &[
            Effect::DispatchClosed,
            Effect::VerifiedHeadSet,
            Effect::If(REVIEW_SKIPPED, &[Effect::PullRequestPassCleared]),
            Effect::FailuresReset,
        ],
        records: &[
            ev!(ChecklistItemConfirmed),
            ev!(StepCompleted),
            Record::Chain(T::I39),
        ],
        ..ROW
    },
    Transition {
        id: T::I11,
        from: &[VERIFY],
        input: &[InputKind::Input(In::VerificationResult)],
        prefix: Prefix::Result,
        selectors: &[
            Select::Not(Sel::VerificationPassed),
            Select::Not(Sel::AttemptLimitsReached),
        ],
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::ChecksExpected),
            Guard::Check(G::VerifiedItemsDue),
        ],
        to: &[to(IssueStep::Build)],
        effects: &[
            Effect::DispatchClosed,
            Effect::AttemptPlusOne,
            Effect::FailuresReset,
            Effect::FailuresCounted,
        ],
        records: &[ev!(AttemptFailed)],
        ..ROW
    },
    Transition {
        id: T::I12,
        from: N,
        input: &[InputKind::AttemptEnded],
        selectors: &[Select::Is(Sel::AttemptLimitsReached)],
        guards: &[Guard::OfFailingRow],
        conditions: &[C::VerifiedHeadUnpublished, C::RequiredCheckFailed],
        to: &[
            Target::When(AT_BUILD_OR_LATER, at(IssueStep::Build)),
            Target::Same,
        ],
        effects: &[Effect::Question(Asked::Category(
            QuestionCategory::RepeatedFailure,
        ))],
        records: &[
            Record::FailingRowThrough(<AttemptFailed as Payload>::KIND),
            ev!(GateOpened),
            ev!(IssueBlocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I13,
        from: &[REVIEW],
        input: &[InputKind::StepResult(ResultOutcome::Completed)],
        prefix: Prefix::ExecutorResult,
        selectors: &[Select::Is(Sel::LensPendingOrAllCovered)],
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::VotePerUnit),
            Guard::Check(G::VerdictCommitCurrent),
            Guard::Check(G::VerdictTreeClean),
        ],
        conditions: &[C::MovedAfterVerify],
        to: &[
            to(IssueStep::Review),
            Target::When(LAST_LENS, at(IssueStep::PullRequest)),
        ],
        effects: &[
            Effect::DispatchClosed,
            Effect::If(
                LAST_LENS,
                &[
                    Effect::PullRequestPassCleared,
                    Effect::ReviewItemsConfirmed(EvidenceKind::Requirement),
                ],
            ),
        ],
        records: &[
            ev!(ExecutorCallRecorded),
            ev!(RulingRecorded),
            Record::ChecklistEvents,
            ev!(CoverageVerdict),
            Record::If(LAST_LENS, REVIEW_REQUIREMENTS),
            ev!(StepCompleted),
            Record::Chain(T::I39),
        ],
        ..ROW
    },
    Transition {
        id: T::I14,
        from: &[REVIEW],
        input: &[InputKind::StepResult(ResultOutcome::Completed)],
        prefix: Prefix::ExecutorResult,
        selectors: &[
            Select::Is(Sel::LastLens),
            Select::Is(Sel::TallyUncovered),
            Select::Not(Sel::AttemptLimitsReached),
        ],
        guards: &[Guard::OfRow(T::I13)],
        to: &[to(IssueStep::Build)],
        effects: &[Effect::DispatchClosed, Effect::AttemptPlusOne],
        records: &[
            ev!(ExecutorCallRecorded),
            ev!(RulingRecorded),
            Record::ChecklistEvents,
            ev!(CoverageVerdict),
            ev!(StepCompleted),
            ev!(AttemptFailed),
        ],
        ..ROW
    },
    Transition {
        id: T::I15,
        from: &[PULL_REQUEST, MERGE],
        input: &[InputKind::Input(In::PullRequestOpened)],
        selectors: &[
            Select::Not(Sel::PullRequestRecorded),
            Select::Is(Sel::ObservedHeadIsVerified),
        ],
        to: &[
            Target::Same,
            Target::When(AT_MERGE, at(IssueStep::PullRequest)),
        ],
        effects: &[
            Effect::PullRequestRecorded,
            Effect::HeadRecorded,
            Effect::If(UNLINKED, UNLINKED_HOLD),
            Effect::HoldRemoved(HoldReason::PullRequestClosed),
            Effect::ClosedPullRequestDropped,
        ],
        records: &[
            ev!(PullRequestOpened),
            Record::If(UNLINKED, UNLINKED_RECORDS),
            Record::If(LINKED, LINKED_RECORDS),
        ],
        ..ROW
    },
    Transition {
        id: T::I16,
        selectors: &[
            Select::Is(Sel::CheckRunAtThePullRequest),
            Select::When(C::RequiredChecksGreen),
            Select::When(C::AtVerifiedHead),
            Select::Is(Sel::MergeGateKept),
            Select::Is(Sel::ItemsConfirmedOrDropped),
            Select::Is(Sel::PullRequestStepDone),
        ],
        conditions: &[
            C::AtVerifiedHead,
            C::MovedAfterVerify,
            C::VerifiedHeadUnpublished,
            C::RequiredChecksGreen,
        ],
        effects: &[
            Effect::ChecksUpdated,
            Effect::If(
                CHECKS_LISTED,
                &[Effect::ReviewItemsConfirmed(EvidenceKind::Command)],
            ),
            Effect::MergeGateOpened,
        ],
        records: &[
            ev!(PullRequestChecksCompleted),
            Record::If(CHECKS_LISTED, REVIEW_COMMANDS),
            ev!(GateOpened),
        ],
        ..MOVES_TO_MERGE_ON_THE_CHECKS
    },
    Transition {
        id: T::I17,
        selectors: &[
            Select::Is(Sel::CheckRunAtThePullRequest),
            Select::When(C::RequiredChecksGreen),
            Select::When(C::AtVerifiedHead),
            Select::Not(Sel::MergeGateKept),
            Select::Is(Sel::ItemsConfirmedOrDropped),
            Select::Is(Sel::PullRequestStepDone),
        ],
        conditions: &[C::AtVerifiedHead, C::RequiredChecksGreen],
        // The merge gate is waived only while the policy lists a required check (R78), so the
        // condition of the checklist events of I16 always holds here.
        effects: &[
            Effect::ChecksUpdated,
            Effect::ReviewItemsConfirmed(EvidenceKind::Command),
            Effect::MergeGateWaived,
        ],
        records: &[
            ev!(PullRequestChecksCompleted),
            Record::ChecklistEventsOf(T::I16),
            ev!(GateWaived),
        ],
        ..MOVES_TO_MERGE_ON_THE_CHECKS
    },
    Transition {
        id: T::I18,
        from: &[MERGE],
        input: &[InputKind::Input(In::PullRequestMerged)],
        selectors: &[
            Select::Is(Sel::MergeGateApprovedOrWaived),
            Select::Is(Sel::MergedAtRecordedHead),
        ],
        to: &[Target::Issue(IssueState::Done)],
        effects: &[Effect::HoldsCleared, Effect::ClosedPullRequestDropped],
        records: &[
            ev!(PullRequestMerged),
            ev!(IssueDone),
            ev!(ArtifactStatusChanged),
            Record::ArtifactTransitions,
            ev!(ArtifactStatusChanged),
            Record::Event(pending::COVERAGE_STALE),
            Record::Event(pending::ISSUE_BASE_MOVED),
        ],
        ..ROW
    },
    Transition {
        id: T::I19,
        from: &[MERGE],
        input: &[
            InputKind::Input(In::Approval),
            InputKind::Input(In::PullRequestReviewSubmitted),
        ],
        selectors: &[
            Select::ForInput(
                InputKind::Input(In::Approval),
                &[Select::Not(Sel::DecisionApprove)],
            ),
            Select::ForInput(
                InputKind::Input(In::PullRequestReviewSubmitted),
                &[
                    Select::Is(Sel::ChangesRequested),
                    Select::Is(Sel::ObservedAtRecordedHead),
                ],
            ),
            Select::Not(Sel::AttemptLimitsReached),
        ],
        guards: &[Guard::Check(G::ActorIsApprover)],
        to: &[to(IssueStep::Build)],
        effects: &[Effect::AttemptPlusOne],
        records: &[
            Record::ForInput(
                InputKind::Input(In::PullRequestReviewSubmitted),
                REVIEW_SUBMITTED,
            ),
            ev!(ApprovalRecorded),
            ev!(GateResolved),
            ev!(AttemptFailed),
        ],
        ..ROW
    },
    Transition {
        id: T::I20,
        from: &[PULL_REQUEST, MERGE],
        input: &[InputKind::Input(In::PullRequestChecksCompleted)],
        selectors: &[
            Select::Is(Sel::CheckRunAtThePullRequest),
            Select::When(C::RequiredCheckFailed),
            Select::Is(Sel::RunReportsAFailure),
            Select::Unless(C::VerifiedHeadUnpublished),
            Select::Not(Sel::AttemptLimitsReached),
        ],
        conditions: &[C::VerifiedHeadUnpublished, C::RequiredCheckFailed],
        to: &[to(IssueStep::Build)],
        effects: &[
            Effect::ChecksUpdated,
            Effect::AttemptPlusOne,
            Effect::HeadPending,
            Effect::FailuresReset,
            Effect::FailuresCounted,
        ],
        records: &[
            ev!(PullRequestChecksCompleted),
            Record::If(MERGE_GATE_TO_WITHDRAW, WITHDRAWN),
            ev!(AttemptFailed),
        ],
        ..ROW
    },
    Transition {
        id: T::I21,
        from: &[PULL_REQUEST],
        input: &[InputKind::Input(In::PullRequestSynchronized)],
        selectors: &[
            Select::Is(Sel::DispatchIsOpen),
            Select::Is(Sel::PullRequestRecorded),
            Select::Is(Sel::ObservedHeadIsVerified),
        ],
        ..RECORDS_A_NEW_HEAD
    },
    Transition {
        id: T::I22,
        from: &[PULL_REQUEST, MERGE],
        input: &[InputKind::Input(In::PullRequestSynchronized)],
        selectors: &[
            Select::Not(Sel::DispatchIsOpen),
            Select::Is(Sel::ObservedHeadIsVerified),
            Select::Is(Sel::PullRequestRecorded),
        ],
        to: &[to(IssueStep::PullRequest)],
        records: &[
            ev!(PullRequestSynchronized),
            Record::If(MERGE_GATE_TO_WITHDRAW, WITHDRAWN),
            Record::ChainOneOf(ROW_OF_THE_CHECKS),
        ],
        ..RECORDS_A_NEW_HEAD
    },
    Transition {
        id: T::I23,
        from: N,
        input: &[
            InputKind::Input(In::PullRequestChecksCompleted),
            InputKind::Input(In::PullRequestReviewSubmitted),
        ],
        selectors: &[
            Select::Is(Sel::PullRequestRecorded),
            Select::When(C::StaleHead),
        ],
        conditions: &[C::StaleHead],
        effects: &[Effect::SeenChecksKept],
        records: &[
            Record::ForInput(InputKind::Input(In::PullRequestChecksCompleted), CHECK_RUN),
            ev!(InputIgnored),
        ],
        ..ROW
    },
    Transition {
        id: T::I24,
        from: N,
        input: &[InputKind::Input(In::PullRequestMerged)],
        selectors: &[Select::NotRow(T::I18)],
        to: &[Target::Issue(IssueState::Done)],
        effects: &[
            Effect::HoldsCleared,
            Effect::ClosedPullRequestDropped,
            Effect::Released,
            Effect::DispatchCancelled,
        ],
        records: &[
            ev!(PullRequestMerged),
            ev!(IssueDone),
            ev!(GateBypassed),
            Record::If(A_GATE_PENDING, WITHDRAWN),
            Record::If(CHECKED_OUT, RELEASED),
            ev!(ReconciliationRequired),
            ev!(ArtifactStatusChanged),
            Record::Event(pending::COVERAGE_STALE),
            Record::Event(pending::ISSUE_BASE_MOVED),
        ],
        ..ROW
    },
    Transition {
        id: T::I25,
        from: N,
        input: &[InputKind::Input(In::PullRequestClosed)],
        selectors: &[Select::Is(Sel::PullRequestRecorded)],
        effects: &[
            Effect::PullRequestClosedKept,
            Effect::Hold(HoldReason::PullRequestClosed),
            Effect::Released,
            Effect::If(MERGE_GATE_TO_WITHDRAW, &[Effect::MergeGateCleared]),
        ],
        records: &[
            ev!(PullRequestClosed),
            Record::If(MERGE_GATE_TO_WITHDRAW, WITHDRAWN),
            Record::If(CHECKED_OUT, RELEASED),
            ev!(IssueBlocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I26,
        from: N,
        input: &[InputKind::Input(In::PullRequestReopened)],
        selectors: &[
            Select::Is(Sel::HeldPullRequestClosed),
            Select::Is(Sel::ReopensClosedPullRequest),
        ],
        conditions: &[C::NewHead],
        to: &[
            Target::When(
                Select::All(&[AT_MERGE, Select::Not(SelectorId::ReopensAtANewHead)]),
                at(IssueStep::PullRequest),
            ),
            Target::Same,
        ],
        effects: &[
            Effect::ClosedPullRequestRestored,
            Effect::ClosedPullRequestDropped,
            Effect::HoldRemoved(HoldReason::PullRequestClosed),
        ],
        records: &[
            ev!(PullRequestReopened),
            Record::MovedHeadRow,
            Record::MoveOfR49,
            Record::IfReached(
                Select::Is(SelectorId::AtPullRequestWithoutDispatch),
                ROW_OF_THE_REOPENED_CHECKS,
            ),
            ev!(HoldRemoved),
            ev!(IssueUnblocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I27,
        from: EXECUTOR_STEPS,
        input: &[InputKind::StepResult(ResultOutcome::QuestionRaised)],
        prefix: Prefix::ExecutorResult,
        selectors: &[Select::Is(Sel::DispatchIsOpen)],
        // `result_schema` first: the one rule for every result (R23; #48, decided by the
        // maintainer on 2026-12-21 for I5), read for I27 (#48, reading confirmed by the
        // orchestrator on 2026-12-22), so that a question that fails the frame of its result
        // (R95) is rejected with `result_schema` alone.
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::QuestionValid),
            Guard::Check(G::QuestionAboveThreshold),
            Guard::Check(G::QuestionWithinLimit),
        ],
        effects: &[
            Effect::DispatchClosed,
            Effect::Question(Asked::RaisedByTheResult),
            Effect::If(QUESTION_COUNTED, &[Effect::AgentQuestionsPlusOne]),
        ],
        records: &[
            ev!(ExecutorCallRecorded),
            ev!(RulingRecorded),
            Record::ChecklistEvents,
            ev!(StepCompleted),
            ev!(GateOpened),
            ev!(IssueBlocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I28,
        selectors: &[
            Select::Is(Sel::DispatchIsOpen),
            Select::Not(Sel::RetriesExhausted),
        ],
        effects: &[Effect::DispatchClosed, Effect::RetriesPlusOne],
        records: &[
            ev!(ExecutorCallRecorded),
            Record::ForInput(REFUSED_STEP_RESULT, REJECTED),
            Record::ForInput(REFUSED_VERIFICATION_RESULT, REJECTED),
            Record::ForInput(EXECUTOR_FAILURE, RETRIED),
        ],
        ..REJECTS_A_RESULT
    },
    Transition {
        id: T::I29,
        selectors: &[
            Select::Is(Sel::DispatchIsOpen),
            Select::Is(Sel::RetriesExhausted),
        ],
        effects: &[
            Effect::DispatchClosed,
            Effect::Hold(HoldReason::ExecutorFailure),
        ],
        records: &[
            ev!(ExecutorCallRecorded),
            Record::ForInput(REFUSED_STEP_RESULT, REJECTED),
            Record::ForInput(REFUSED_VERIFICATION_RESULT, REJECTED),
            ev!(StepFailed),
            ev!(IssueBlocked),
        ],
        ..REJECTS_A_RESULT
    },
    Transition {
        id: T::I30,
        from: N,
        input: &[InputKind::Input(In::SessionEndRequested)],
        selectors: &[Select::Is(Sel::HandoverCarried)],
        guards: &[Guard::OfRow(T::S2)],
        effects: &[Effect::Released],
        records: &[Record::Chain(T::S2)],
        ..ROW
    },
    Transition {
        id: T::I31,
        from: N,
        input: &[InputKind::LeaseEnded],
        selectors: &[Select::Is(Sel::LeaseEndReached)],
        effects: &[
            Effect::Released,
            Effect::DispatchCancelled,
            Effect::If(DISPATCH_OPEN, &[Effect::AttemptPlusOne]),
        ],
        records: &[
            ev!(CheckoutReleased),
            Record::If(DISPATCH_OPEN, FAILED),
            ev!(ArtifactStatusChanged),
        ],
        ..ROW
    },
    Transition {
        id: T::I32,
        from: N,
        input: &[InputKind::HoldsInput],
        selectors: &[Select::Is(Sel::Held)],
        guards: &[Guard::HoldsTable],
        // `pull_request` is reached by the move of R49 that the row records
        // ([`Record::MoveOfR49`]), never as the target of the row.
        to: &[Target::HoldsTarget],
        effects: &[
            Effect::NamedHoldRemoved,
            Effect::If(REBUILDS, &[Effect::AttemptPlusOne]),
        ],
        records: &[
            Record::If(Select::Is(SelectorId::StatusChangeApproved), APPROVED),
            Record::If(REBUILDS, FAILED),
            Record::MoveOfR49,
            Record::Chain(T::I39),
            ev!(HoldRemoved),
            ev!(IssueUnblocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I33,
        from: N,
        input: &[InputKind::Input(In::StopRequested)],
        guards: &[Guard::Check(G::ActorIsApprover)],
        effects: &[
            Effect::Hold(HoldReason::StoppedByPerson),
            Effect::DispatchCancelled,
        ],
        records: &[ev!(IssueBlocked)],
        ..ROW
    },
    Transition {
        id: T::I34,
        from: N,
        input: &[InputKind::Input(In::StatusChangeRequested)],
        guards: &[
            Guard::Check(G::TransitionAllowed),
            Guard::Check(G::ActorIsApprover),
        ],
        to: &[Target::Issue(IssueState::Superseded)],
        effects: &[
            Effect::DispatchCancelled,
            Effect::HoldsCleared,
            Effect::ClosedPullRequestDropped,
            Effect::Released,
        ],
        records: &[
            Record::Event(pending::ISSUE_SUPERSEDED),
            Record::If(CHECKED_OUT, RELEASED),
            Record::If(A_GATE_PENDING, WITHDRAWN),
        ],
        ..ROW
    },
    Transition {
        id: T::I35,
        from: N,
        input: &[InputKind::Input(In::IssueClosed)],
        selectors: &[Select::Not(Sel::ClosedByPullRequest)],
        effects: &[Effect::Hold(HoldReason::ReconciliationRequired)],
        records: &[ev!(ReconciliationRequired), ev!(IssueBlocked)],
        ..ROW
    },
    Transition {
        id: T::I36,
        from: &[DONE, SUPERSEDED],
        input: &[InputKind::AnyObservation],
        selectors: &[Select::Is(Sel::InconsistentWithTerminalState)],
        records: &[ev!(ReconciliationRequired)],
        ..ROW
    },
    Transition {
        id: T::I37,
        from: N,
        input: &[InputKind::Input(In::TrackerBlockInvalid)],
        effects: &[Effect::Question(Asked::Category(
            QuestionCategory::InvalidTrackerBlock,
        ))],
        records: &[ev!(GateOpened), ev!(IssueBlocked)],
        ..ROW
    },
    Transition {
        id: T::I38,
        from: &[REVIEW],
        input: &[InputKind::StepResult(ResultOutcome::Completed)],
        prefix: Prefix::ExecutorResult,
        selectors: &[
            Select::Is(Sel::LastLens),
            Select::Is(Sel::TallyNeedsValidation),
        ],
        guards: &[Guard::OfRow(T::I13)],
        effects: &[
            Effect::DispatchClosed,
            Effect::Question(Asked::Category(QuestionCategory::NeedsValidation)),
        ],
        records: &[
            ev!(ExecutorCallRecorded),
            ev!(RulingRecorded),
            Record::ChecklistEvents,
            ev!(CoverageVerdict),
            ev!(StepCompleted),
            ev!(GateOpened),
            ev!(IssueBlocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I39,
        from: &[PULL_REQUEST, MERGE],
        input: &[
            InputKind::Input(In::PullRequestOpened),
            InputKind::Input(In::PullRequestSynchronized),
            InputKind::Input(In::PullRequestChecksCompleted),
            InputKind::Chained,
        ],
        selectors: &[
            Select::ForInput(
                InputKind::Input(In::PullRequestOpened),
                &[Select::Not(Sel::ObservedHeadIsVerified)],
            ),
            Select::ForInput(
                InputKind::Input(In::PullRequestSynchronized),
                &[Select::Not(Sel::ObservedHeadIsVerified)],
            ),
            Select::ForInput(
                InputKind::Input(In::PullRequestChecksCompleted),
                &[
                    Select::Is(Sel::AtPullRequest),
                    Select::Is(Sel::CheckRunAtThePullRequest),
                    Select::When(C::MovedAfterVerify),
                    Select::When(C::RequiredChecksGreen),
                    Select::Unless(C::VerifiedHeadUnpublished),
                ],
            ),
            Select::ForInput(InputKind::Chained, &[Select::When(C::MovedAfterVerify)]),
        ],
        guards: &[Guard::ForInput(
            InputKind::Input(In::PullRequestSynchronized),
            G::NewHead,
        )],
        conditions: &[
            C::NewHead,
            C::MovedAfterVerify,
            C::VerifiedHeadUnpublished,
            C::RequiredChecksGreen,
        ],
        to: &[to(IssueStep::Verify)],
        effects: &[
            Effect::PullRequestRecorded,
            Effect::HeadRecorded,
            Effect::DispatchCancelled,
            Effect::VerifiedHeadCleared,
            Effect::ForInput(
                InputKind::Input(In::PullRequestOpened),
                &[
                    Effect::HoldRemoved(HoldReason::PullRequestClosed),
                    Effect::ClosedPullRequestDropped,
                ],
            ),
            Effect::ForInput(
                InputKind::Input(In::PullRequestChecksCompleted),
                &[Effect::ChecksUpdated],
            ),
        ],
        records: &[
            Record::ObservedEvent,
            Record::If(MERGE_GATE_TO_WITHDRAW, WITHDRAWN),
            ev!(HoldRemoved),
            ev!(IssueUnblocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I41,
        from: &[REANALYSIS, COUNTER_REVIEW, CHECKLIST, BUILD, VERIFY, REVIEW],
        input: &[InputKind::Input(In::PullRequestSynchronized)],
        selectors: &[
            Select::Is(Sel::PullRequestRecorded),
            Select::Is(Sel::ReviewAtVerifiedHead),
        ],
        ..RECORDS_A_NEW_HEAD
    },
    Transition {
        id: T::I42,
        from: N_EXCEPT_PULL_REQUEST,
        input: &[InputKind::Input(In::PullRequestChecksCompleted)],
        selectors: &[
            Select::Is(Sel::PullRequestRecorded),
            Select::Is(Sel::ObservedAtRecordedHead),
            Select::Is(Sel::NoFailureAtMerge),
        ],
        conditions: &[C::RequiredCheckFailed],
        effects: &[Effect::ChecksUpdated],
        records: &[ev!(PullRequestChecksCompleted)],
        ..ROW
    },
    Transition {
        id: T::I43,
        from: &[REVIEW],
        input: &[
            InputKind::Input(In::BranchChangesObserved),
            InputKind::Input(In::PullRequestSynchronized),
        ],
        selectors: &[Select::Not(Sel::ObservedHeadIsVerified)],
        guards: &[Guard::ForInput(
            InputKind::Input(In::PullRequestSynchronized),
            G::NewHead,
        )],
        conditions: &[C::NewHead],
        to: &[to(IssueStep::Verify)],
        effects: &[
            Effect::DispatchCancelled,
            Effect::VerifiedHeadCleared,
            Effect::If(NO_UNIT_QUESTION, &[Effect::NoUnitQuestionWithdrawn]),
            Effect::ForInput(
                InputKind::Input(In::BranchChangesObserved),
                &[
                    Effect::If(
                        STATUS_CHANGE_HOLD,
                        &[Effect::HoldRemoved(HoldReason::ReconciliationRequired)],
                    ),
                    Effect::ChangedPathsRecorded,
                ],
            ),
            Effect::ForInput(
                InputKind::Input(In::PullRequestSynchronized),
                &[Effect::HeadRecorded, Effect::HeadPendingCleared],
            ),
        ],
        records: &[
            Record::ObservedEvent,
            Record::If(NO_UNIT_QUESTION, WITHDRAWN),
            ev!(HoldRemoved),
            ev!(IssueUnblocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I44,
        from: &[PULL_REQUEST],
        input: &[InputKind::StepResult(ResultOutcome::Completed)],
        prefix: Prefix::Result,
        selectors: &[Select::Is(Sel::DispatchIsOpen)],
        guards: &[
            Guard::Check(G::ResultSchemaValid),
            Guard::Check(G::ResultHeadIsVerified),
        ],
        conditions: &[C::AtVerifiedHead, C::MovedAfterVerify],
        effects: &[
            Effect::DispatchClosed,
            Effect::Released,
            Effect::PullRequestStepCompleted,
            Effect::PullRequestPassCompleted,
        ],
        records: &[
            ev!(StepCompleted),
            Record::If(CHECKED_OUT, RELEASED),
            Record::If(Select::When(C::AtVerifiedHead), CHECKS_WITHOUT_HEAD_PENDING),
            Record::Chain(T::I39),
        ],
        ..ROW
    },
    Transition {
        id: T::I45,
        from: N,
        input: &[InputKind::Input(In::IssueClosed)],
        selectors: &[Select::Is(Sel::ClosedByPullRequest)],
        records: &[ev!(InputIgnored)],
        ..ROW
    },
    Transition {
        id: T::I46,
        from: &[REVIEW],
        input: &[InputKind::Input(In::StepRequested)],
        selectors: &[Select::Is(Sel::NoCoverageUnit)],
        guards: &[Guard::OfRow(T::I3)],
        effects: &[Effect::Question(Asked::NoCoverageUnit)],
        records: &[ev!(GateOpened), ev!(IssueBlocked)],
        before: Before::Rows(&[T::I4]),
        ..ROW
    },
    Transition {
        id: T::I47,
        from: N,
        input: &[InputKind::Input(In::PullRequestChecksCompleted)],
        selectors: &[
            Select::Is(Sel::PullRequestRecorded),
            Select::Is(Sel::HeadNotInHeads),
        ],
        effects: &[Effect::PendingChecksKept],
        records: &[ev!(PullRequestChecksCompleted)],
        ..ROW
    },
    Transition {
        id: T::I48,
        from: &[REVIEW],
        input: &[InputKind::Input(In::BranchChangesObserved)],
        selectors: &[
            Select::Not(Sel::DispatchIsOpen),
            Select::Is(Sel::ObservedHeadIsVerified),
            Select::Is(Sel::TierSmall),
        ],
        conditions: &[C::MovedAfterVerify],
        to: &[to(IssueStep::PullRequest)],
        effects: &[
            Effect::ChangedPathsRecorded,
            Effect::PullRequestPassCleared,
            Effect::If(
                STATUS_CHANGE_HOLD,
                &[Effect::HoldRemoved(HoldReason::ReconciliationRequired)],
            ),
            Effect::If(NO_UNIT_QUESTION, &[Effect::NoUnitQuestionWithdrawn]),
        ],
        records: &[
            ev!(BranchChangesObserved),
            ev!(StepCompleted),
            Record::If(NO_UNIT_QUESTION, WITHDRAWN),
            Record::Chain(T::I39),
            ev!(HoldRemoved),
            ev!(IssueUnblocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I49,
        from: &[PULL_REQUEST],
        input: &[InputKind::Input(In::PullRequestChecksCompleted)],
        selectors: &[
            Select::Is(Sel::DispatchIsOpen),
            Select::Is(Sel::PullRequestRecorded),
            Select::Is(Sel::ObservedAtRecordedHead),
        ],
        effects: &[Effect::ChecksUpdated],
        records: &[ev!(PullRequestChecksCompleted)],
        ..ROW
    },
    Transition {
        id: T::I50,
        from: N,
        input: &[InputKind::Input(In::BranchChangesObserved)],
        selectors: &[Select::NotRow(T::I43), Select::NotRow(T::I48)],
        effects: &[
            Effect::ChangedPathsRecorded,
            Effect::If(
                STATUS_CHANGE_HOLD,
                &[Effect::HoldRemoved(HoldReason::ReconciliationRequired)],
            ),
        ],
        records: &[
            ev!(BranchChangesObserved),
            ev!(HoldRemoved),
            ev!(IssueUnblocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I51,
        from: &[PULL_REQUEST],
        input: &[InputKind::Input(In::PullRequestChecksCompleted)],
        selectors: &[
            Select::Is(Sel::CheckRunAtThePullRequest),
            Select::Is(Sel::ChecksUndecidedOrStepPending),
        ],
        conditions: &[
            C::AtVerifiedHead,
            C::VerifiedHeadUnpublished,
            C::RequiredChecksGreen,
            C::RequiredCheckFailed,
        ],
        effects: &[Effect::ChecksUpdated],
        records: &[ev!(PullRequestChecksCompleted)],
        ..ROW
    },
    Transition {
        id: T::I52,
        from: &[COUNTER_REVIEW, CHECKLIST, BUILD, REVIEW],
        input: &[
            InputKind::StepResult(ResultOutcome::Completed),
            InputKind::StepResult(ResultOutcome::QuestionRaised),
        ],
        prefix: Prefix::ExecutorResult,
        selectors: &[
            Select::Is(Sel::DispatchIsOpen),
            Select::Is(Sel::RefutesItem),
        ],
        guards: &[
            Guard::OfOutcomeRowExceptItems,
            Guard::Check(G::RefutationAdmitted),
        ],
        to: &[Target::RefutedStep],
        effects: &[
            Effect::DispatchClosed,
            Effect::If(
                Select::Is(SelectorId::RefutedBeforeVerify),
                &[Effect::VerifiedHeadCleared],
            ),
            Effect::ItemsReopened,
            Effect::ReviewAbandoned,
            Effect::If(REFUTED_AT_BUILD, &[Effect::AttemptPlusOne]),
        ],
        records: &[
            ev!(ExecutorCallRecorded),
            ev!(RulingRecorded),
            Record::ChecklistEvents,
            ev!(StepCompleted),
            Record::If(REFUTED_AT_BUILD, FAILED),
        ],
        before: Before::Rows(&[T::I7, T::I8, T::I9, T::I13, T::I14, T::I27, T::I38]),
        ..ROW
    },
    Transition {
        id: T::I53,
        from: N,
        input: &[InputKind::Input(In::BranchChangesObserved)],
        selectors: &[Select::Is(Sel::StatusOrLaneConflict)],
        to: &[Target::SelectedRow],
        effects: &[
            Effect::ChangedPathsRecorded,
            Effect::If(STATUS_CHANGE_ENTERS, &[Effect::StatusChangeHeld]),
            Effect::If(
                OVERLAP_ASKED,
                &[Effect::Question(Asked::Category(
                    QuestionCategory::LaneOverlap,
                ))],
            ),
        ],
        records: &[
            ev!(BranchChangesObserved),
            Record::SelectedRow,
            Record::If(STATUS_CHANGE, RECONCILIATION),
            Record::If(OVERLAP_ASKED, OPENED),
            Record::If(ENTERS_A_HOLD, BLOCKED),
            Record::If(Select::Is(SelectorId::LaneOverlapWaived), WAIVED_OVERLAP),
            ev!(HoldRemoved),
            ev!(IssueUnblocked),
        ],
        before: Before::Rows(&[T::I43, T::I48, T::I50]),
        ..ROW
    },
    Transition {
        id: T::I54,
        from: &[PULL_REQUEST],
        input: &[
            InputKind::Input(In::PullRequestChecksCompleted),
            InputKind::Chained,
        ],
        selectors: &[
            Select::Is(Sel::CheckRunAtThePullRequest),
            Select::When(C::RequiredChecksGreen),
            Select::When(C::AtVerifiedHead),
            Select::Not(Sel::ItemsConfirmedOrDropped),
            Select::Is(Sel::PullRequestStepDone),
        ],
        conditions: &[C::AtVerifiedHead, C::RequiredChecksGreen],
        effects: &[
            Effect::ForInput(
                InputKind::Input(In::PullRequestChecksCompleted),
                &[Effect::ChecksUpdated],
            ),
            Effect::Hold(HoldReason::ReconciliationRequired),
        ],
        records: &[
            ev!(PullRequestChecksCompleted),
            ev!(ReconciliationRequired),
            ev!(IssueBlocked),
        ],
        ..ROW
    },
    Transition {
        id: T::I55,
        from: &[PULL_REQUEST],
        input: &[InputKind::Input(In::PullRequestSynchronized)],
        selectors: &[Select::Not(Sel::PullRequestRecorded)],
        records: &[ev!(PullRequestSynchronized)],
        before: Before::Rows(&[T::I39]),
        ..ROW
    },
    // Section Names of a checkout (#529, decided by the maintainer on 2026-12-26): the first
    // claim of a task whose `branch_type` the recorded policy does not hold derives no branch and
    // never falls back to `feat`; the issue is held at `open`, not checked out.
    Transition {
        id: T::I56,
        from: &[OPEN],
        input: &[InputKind::Input(In::ClaimRequested)],
        selectors: &[Select::Is(Sel::BranchTypeOutsidePolicy)],
        guards: &[Guard::OfRow(T::I1)],
        effects: &[Effect::Hold(HoldReason::BranchTypeOutsidePolicy)],
        records: &[ev!(IssueBlocked)],
        ..ROW
    },
    Transition {
        id: T::S1,
        from: &[Source::Session(SessionPhase::None)],
        input: &[InputKind::Input(In::SessionStartRequested)],
        to: &[Target::Session(SessionPhase::Open)],
        records: &[ev!(SessionStarted)],
        ..ROW
    },
    Transition {
        id: T::S2,
        from: &[SESSION_OPEN],
        input: &[InputKind::Input(In::SessionEndRequested)],
        selectors: &[Select::Is(Sel::HandoverCarried)],
        guards: &[
            Guard::Check(G::SenderHoldsSession),
            Guard::Check(G::SessionHoldsCheckout),
            Guard::Check(G::HandoverValid),
            Guard::Check(G::HandoverWithinBudget),
        ],
        to: &[Target::Session(SessionPhase::Ended)],
        effects: &[Effect::Released],
        records: &[
            ev!(HandoverRecorded),
            ev!(RulingRecorded),
            ev!(CheckoutReleased),
            ev!(SessionEnded),
        ],
        ..ROW
    },
    Transition {
        id: T::S3,
        from: &[SESSION_OPEN],
        input: &[InputKind::Input(In::SessionEndRequested)],
        selectors: &[Select::Not(Sel::HandoverCarried)],
        guards: &[
            Guard::Check(G::SenderHoldsSession),
            Guard::Check(G::SessionHoldsNoCheckout),
        ],
        to: &[Target::Session(SessionPhase::Ended)],
        records: &[ev!(SessionEnded)],
        ..ROW
    },
    Transition {
        id: T::S4,
        from: &[SESSION_OPEN],
        input: &[InputKind::Input(In::LeaseRenewalRequested)],
        guards: &[
            Guard::Check(G::SenderHoldsSession),
            Guard::Check(G::SessionHoldsCheckout),
        ],
        to: &[Target::Session(SessionPhase::Open)],
        effects: &[Effect::LeaseExtended],
        records: &[ev!(LeaseRenewed)],
        ..ROW
    },
    Transition {
        id: T::S5,
        from: &[Source::Session(SessionPhase::Abandoned), SESSION_OPEN],
        input: &[InputKind::Input(In::HandoverSubmitted)],
        guards: &[
            Guard::Check(G::LateHandoverAllowed),
            Guard::Check(G::HandoverValid),
            Guard::Check(G::HandoverWithinBudget),
        ],
        records: &[ev!(ExecutorCallRecorded), ev!(HandoverRecorded)],
        ..ROW
    },
    Transition {
        id: T::S6,
        from: &[SESSION_OPEN],
        input: &[InputKind::LeaseEnded],
        selectors: &[Select::Is(Sel::LeaseEndReached)],
        to: &[Target::Session(SessionPhase::Abandoned)],
        records: &[Record::Chain(T::I31), ev!(SessionEnded)],
        ..ROW
    },
    Transition {
        id: T::G1,
        from: &[Source::Gate(GatePhase::None)],
        input: &[InputKind::ApprovalState],
        selectors: &[Select::NotRow(T::G7)],
        to: &[Target::Gate(GatePhase::Pending)],
        records: &[ev!(GateOpened)],
        ..ROW
    },
    Transition {
        id: T::G2,
        from: &[GATE_PENDING],
        input: &[InputKind::Input(In::Approval)],
        selectors: &[Select::Is(Sel::DecisionApprove)],
        guards: &[Guard::Check(G::ActorIsApprover), Guard::Subject],
        to: &[Target::Gate(GatePhase::Resolved)],
        records: &[
            ev!(ApprovalRecorded),
            ev!(GateResolved),
            ev!(ArtifactStatusChanged),
        ],
        ..ROW
    },
    Transition {
        id: T::G3,
        from: &[GATE_PENDING],
        input: &[InputKind::Input(In::Approval)],
        selectors: &[Select::Not(Sel::DecisionApprove)],
        guards: &[Guard::Check(G::ActorIsApprover)],
        to: &[Target::Gate(GatePhase::Resolved)],
        records: &[
            ev!(ApprovalRecorded),
            ev!(GateResolved),
            ev!(ArtifactStatusChanged),
        ],
        ..ROW
    },
    Transition {
        id: T::G4,
        from: &[GATE_PENDING],
        input: &[InputKind::Input(In::Answer)],
        selectors: &[Select::Is(Sel::QuestionGate)],
        guards: &[
            Guard::Check(G::ActorIsApprover),
            Guard::Check(G::OptionKnown),
        ],
        to: &[Target::Gate(GatePhase::Resolved)],
        records: &[ev!(QuestionAnswered), ev!(GateResolved)],
        ..ROW
    },
    Transition {
        id: T::G5,
        // A merge gate is also withdrawn once approved ((p) of T7a, decided by the maintainer on
        // 2026-12-23), never a rejected gate or an answered question (review of #515).
        from: &[GATE_PENDING, GATE_RESOLVED],
        input: &[InputKind::WithdrawalTrigger],
        selectors: &[Select::Is(Sel::WithdrawableGate)],
        to: &[Target::Gate(GatePhase::Withdrawn)],
        records: &[
            ev!(GateWithdrawn),
            ev!(ArtifactStatusChanged),
            ev!(GateOpened),
        ],
        ..ROW
    },
    Transition {
        id: T::G6,
        from: &[GATE_PENDING],
        input: &[InputKind::Input(In::Approval), InputKind::Input(In::Answer)],
        selectors: &[Select::Is(Sel::GuardsFail)],
        to: &[Target::Gate(GatePhase::Pending)],
        records: &[ev!(InputIgnored)],
        ..ROW
    },
    Transition {
        id: T::G7,
        from: &[Source::Gate(GatePhase::None)],
        input: &[InputKind::ApprovalState],
        selectors: &[
            Select::Is(Sel::GateClassWaived),
            Select::Is(Sel::SubjectGuardsHold),
            Select::Is(Sel::CounterReviewRecorded),
            Select::Is(Sel::MergeWaivable),
        ],
        to: &[Target::Gate(GatePhase::None)],
        records: &[
            ev!(GateWaived),
            Record::ResolutionEvents,
            Record::ApprovalRow,
        ],
        ..ROW
    },
];
