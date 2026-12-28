//! The model of one issue (plan rule 10, Model; task T15): the finite values of each fact of
//! the views that a selector, a guard or a named condition reads, and the enumeration of every
//! model state of a pair of source state and input kind.
//!
//! A fact is a [`Dim`], with a small domain. Heads are abstract (`H1` to `H3`, the recorded head
//! always `H1`, which loses nothing since the conditions only compare heads); the policy lists two
//! required checks or none; each counter is below its limit or at it. The enumeration of a pair
//! varies only the facts that the clauses of its rows read ([`selector_reads`],
//! [`condition_reads`]), every other fact kept at a value under which every guard holds; a test
//! of the model keeps these declarations true by changing every other fact, and every field of
//! the views that no fact owns, at random.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::machine::{GateOverride, InputName};
use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::state::{
    AutonomyProfile, CyclePhase, EvidenceKind, GateKind, HoldReason, IssueState, QuestionCategory,
    RiskTier,
};

use super::super::checklist::checks_phase;
use super::super::conditions::ConditionId;
use super::super::guards::GuardId;
use super::super::profiles::{GateClass, effective_set};
use super::super::selectors::{Select, SelectorId};
use super::super::transitions::{Source, Transition};
use super::super::view::{
    Agent, Answer, AnswerOption, Head, InputView, IssueView, ItemState, ItemView, PullRequestView,
    QuestionView, Readiness, Tally,
};
use crate::test_support::SplitMix64;

/// The recorded head of every model state with a pull request.
pub(crate) const H1: Head = Head(1);
/// A second head.
pub(crate) const H2: Head = Head(2);
/// A third head.
pub(crate) const H3: Head = Head(3);

/// The conclusions a check of a run may report, absent first.
pub(crate) const CONCLUSIONS: [Option<CheckConclusion>; 5] = [
    None,
    Some(CheckConclusion::Success),
    Some(CheckConclusion::Failure),
    Some(CheckConclusion::TimedOut),
    Some(CheckConclusion::Cancelled),
];

/// The conclusions `checks` may hold for a required check: a `cancelled` run leaves the entry
/// of its check unchanged (R38), so `checks` never holds `cancelled`.
const HELD: [Option<CheckConclusion>; 4] = [
    None,
    Some(CheckConclusion::Success),
    Some(CheckConclusion::Failure),
    Some(CheckConclusion::TimedOut),
];

/// The pairs of [`HELD`] for the two required checks, each unordered pair once: the named
/// conditions read every required check alike (every one `success`, any one `failure` or
/// `timed_out`), so the order of the two checks changes no condition.
const PAIRS: [(usize, usize); 10] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (1, 1),
    (1, 2),
    (1, 3),
    (2, 2),
    (2, 3),
    (3, 3),
];

/// The category of a question that an agent raises and that R83 does not count in
/// `agent_questions`, nor holds to its threshold and limit (I27).
pub(crate) const UNCOUNTED_QUESTION: QuestionCategory = QuestionCategory::IrreversibleAction;

/// The categories of [`Dim::Raised`]: one that R83 counts, then one that it does not.
pub(crate) const RAISED: [QuestionCategory; 2] = [QuestionCategory::Decision, UNCOUNTED_QUESTION];

/// The agent of every result of the model.
pub(crate) const AGENT: Agent = Agent(1);
/// An agent other than [`AGENT`], which checked the items of the model.
pub(crate) const OTHER_AGENT: Agent = Agent(2);

wayloop_schemas::closed_enum! {
    /// A fact of the model, with its domain ([`Dim::size`]).
    pub(crate) enum Dim {
        /// A dispatch open, and a result citing it.
        Dispatch = "dispatch",
        /// The holds: none, `question`, `pull_request_closed` or `reconciliation_required`; an
        /// input of the table Holds names it.
        Holds = "holds",
        /// The pull request, its heads, `verified_head` and the head of the input.
        Heads = "heads",
        /// `head_pending` of the pull request.
        HeadPending = "head_pending",
        /// `pull_request_pass_completed`.
        PassCompleted = "pass_completed",
        /// The issue is checked out.
        CheckedOut = "checked_out",
        /// The required checks and their conclusions at the recorded head.
        Checks = "checks",
        /// A check run over the checks, for each required check a conclusion or none. No
        /// selector reads it apart from `checks`: the conditions read `checks` after the run, and
        /// [`Dim::Checks`] already takes every value that `checks` can hold after one; the test
        /// of the named conditions varies it.
        Run = "run",
        /// The check run reports a required check failed (R27, I20; decided by the maintainer on
        /// 2026-12-24), the one fact of the run that selectors read: two values, rather than the
        /// conclusions of [`Dim::Run`], since `checks` after the run is already varied by
        /// [`Dim::Checks`]; a run that reports a failure leaves `required_check_failed`
        /// holding, which [`possible`] keeps.
        RunFails = "run_fails",
        /// Turns at their limit.
        Turns = "turns",
        /// A failure reaches the limits of R27.
        Attempts = "attempts",
        /// Retries at their limit.
        Retries = "retries",
        /// Agent questions at their limit.
        AgentQuestions = "agent_questions",
        /// No coverage unit.
        Coverage = "coverage",
        /// The `branch_type` of the task is not a type of the recorded policy (I56; #529).
        BranchType = "branch_type",
        /// The effective set of person gates and the tier at the recorded head.
        MergeClass = "merge_class",
        /// The facts of R66 and R25 on the merge: a security-sensitive path, a rule waiver, and
        /// the head of the changed paths.
        MergeFacts = "merge_facts",
        /// The checklist: every item confirmed, one checked and not confirmed, or no item, as
        /// before the first result that declares one.
        Items = "items",
        /// The merge gate: none, pending, approved or waived ((p) of T7a, decided by the
        /// maintainer on 2026-12-23; none at `merge` after a withdrawal, review of #515).
        MergeGate = "merge_gate",
        /// The step a command requests: the current one or another.
        Step = "step",
        /// The `external_id` already recorded.
        ExternalId = "external_id",
        /// The observation inconsistent with a terminal state.
        Inconsistent = "inconsistent",
        /// The end of the lease reached.
        LeaseEnd = "lease_end",
        /// The pull request closes the issue.
        ClosesIssue = "closes_issue",
        /// The reopened pull request is the one kept.
        Reopens = "reopens",
        /// The verification passed.
        VerificationPassed = "verification_passed",
        /// A dispatch of `review` covered by the reserve.
        Reserve = "reserve",
        /// The last lens and the tally.
        Lens = "lens",
        /// An `issue_closed` caused by the closing pull request.
        ByPullRequest = "by_pull_request",
        /// The tier with the observed paths is `small`.
        TierSmall = "tier_small",
        /// The result refutes no item, the first, or the second.
        Refutes = "refutes",
        /// An unapproved status change (R79), a lane overlap (R85), neither or both.
        Conflict = "conflict",
        /// The input carries a hand-over.
        Handover = "handover",
        /// The decision `approve`.
        Decision = "decision",
        /// The state `changes_requested`.
        ChangesRequested = "changes_requested",
        /// The category of the question a result raises: `decision`, which R83 counts in
        /// `agent_questions`, or [`UNCOUNTED_QUESTION`], which it does not (I27). Set before
        /// [`Dim::Gate`], which sets the category of the question of a gate.
        Raised = "raised",
        /// The class of the gate the input concerns, and for a question its category.
        Gate = "gate",
        /// The actor is a recorded approver.
        Approver = "approver",
        /// The option of an answer: none, or one of every option (G4 reads whether it is one of
        /// the options of its question, [`AnswerOption::of`]).
        Option = "option",
        /// The subject guards and the conditions of G7 hold.
        Subject = "subject",
        /// The session the input concerns holds a checkout.
        SessionCheckout = "session_checkout",
    }
}

/// The gate classes the model knows, a merge of each tier the model reaches and a class of each
/// kind of question, of the floor and of an artifact.
pub(crate) const GATES: [GateClass; 7] = [
    GateClass::Merge(RiskTier::Small),
    GateClass::Merge(RiskTier::Substantial),
    GateClass::Question(QuestionCategory::RepeatedFailure),
    GateClass::Question(QuestionCategory::LaneOverlap),
    GateClass::Question(QuestionCategory::SecuritySensitiveAction),
    GateClass::Kind(GateKind::Configuration),
    GateClass::Kind(GateKind::Specification),
];

/// The tallies of a lens.
const TALLIES: [Tally; 3] = [Tally::Covered, Tally::NeedsValidation, Tally::Uncovered];

/// The effective sets of person gates of the model, computed once by the function of R60: those
/// of every policy that R52 accepts while the constant of R65 enables only `supervised`, which
/// waives at most the merge of the tier `small` (ADR 0029). A test keeps them equal to the
/// distinct effective sets of every pair of override lists that R65 accepts.
pub(crate) static PERSON_GATES: LazyLock<[BTreeSet<GateClass>; 2]> = LazyLock::new(|| {
    let [none, small] = accepted_overrides();
    [
        effective_set(AutonomyProfile::Supervised, &none, &[]),
        effective_set(AutonomyProfile::Supervised, &small, &[]),
    ]
});

/// The lists of `waived_gates` that the profile `supervised` accepts while R65 enables only it:
/// none, and the merge of the tier `small`.
fn accepted_overrides() -> [Vec<GateOverride>; 2] {
    [
        Vec::new(),
        vec![GateOverride {
            kind: GateKind::Merge,
            tiers: SortedSet::new(vec![RiskTier::Small]).ok(),
            categories: None,
        }],
    ]
}

impl Dim {
    /// The number of values of the fact.
    pub(crate) const fn size(self) -> usize {
        match self {
            Self::Items | Self::Refutes => 3,
            // No pull request: `verified_head` absent or H1, the input at no head, H1 or H2;
            // a pull request at H1: four sets of heads, four verified heads, four input heads.
            Self::Heads => 2 * 3 + 4 * 4 * 4,
            // No required check, or two with an unordered pair of conclusions.
            Self::Checks => 1 + PAIRS.len(),
            Self::Run => CONCLUSIONS.len() * CONCLUSIONS.len(),
            Self::Holds | Self::MergeClass | Self::Conflict | Self::MergeGate => 4,
            Self::MergeFacts => 2 * 2 * 3,
            Self::Lens => 2 * TALLIES.len(),
            Self::Gate => GATES.len(),
            Self::Option => 1 + AnswerOption::ALL.len(),
            Self::Dispatch
            | Self::RunFails
            | Self::HeadPending
            | Self::PassCompleted
            | Self::CheckedOut
            | Self::Turns
            | Self::Attempts
            | Self::Retries
            | Self::AgentQuestions
            | Self::Coverage
            | Self::BranchType
            | Self::Step
            | Self::ExternalId
            | Self::Inconsistent
            | Self::LeaseEnd
            | Self::ClosesIssue
            | Self::Reopens
            | Self::VerificationPassed
            | Self::Reserve
            | Self::ByPullRequest
            | Self::TierSmall
            | Self::Handover
            | Self::Decision
            | Self::ChangesRequested
            | Self::Approver
            | Self::Subject
            | Self::SessionCheckout => 2,
            Self::Raised => RAISED.len(),
        }
    }

    /// Sets the fact to its value `v`, below [`Dim::size`].
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per fact of the model, each a few lines"
    )]
    pub(crate) fn set(self, v: usize, issue: &mut IssueView, input: &mut InputView) {
        let on = v == 1;
        match self {
            Self::Dispatch => {
                issue.dispatch_open = on;
                input.dispatch_current = on;
            }
            Self::Holds => {
                // An input of the table Holds names the hold the issue has.
                input.hold = match v {
                    1 => Some(HoldReason::Question),
                    2 => Some(HoldReason::PullRequestClosed),
                    3 => Some(HoldReason::ReconciliationRequired),
                    _ => None,
                };
                issue.holds = input.hold.into_iter().collect();
            }
            Self::Heads => set_heads(v, issue, input),
            Self::HeadPending => {
                if let Some(pr) = issue.pull_request.as_mut() {
                    pr.head_pending = on;
                }
            }
            Self::PassCompleted => issue.pull_request_pass_completed = on,
            Self::CheckedOut => issue.checked_out = on,
            Self::Checks => {
                issue.checks = match v.checked_sub(1).and_then(|p| PAIRS.get(p)) {
                    Some((a, b)) => vec![HELD[*a], HELD[*b]],
                    None => Vec::new(),
                };
            }
            Self::Run => {
                input.run = vec![
                    CONCLUSIONS[v / CONCLUSIONS.len()],
                    CONCLUSIONS[v % CONCLUSIONS.len()],
                ];
            }
            Self::RunFails => input.run_reports_a_failure = on,
            Self::Turns => issue.counters.turns_at_limit = on,
            Self::Attempts => issue.counters.attempts_at_limit = on,
            Self::Retries => issue.counters.retries_at_limit = on,
            Self::AgentQuestions => issue.counters.agent_questions_at_limit = on,
            Self::Coverage => issue.no_coverage_unit = on,
            Self::BranchType => issue.branch_type_outside_policy = on,
            Self::MergeClass => {
                issue.person_gates.clone_from(&PERSON_GATES[v / 2]);
                issue.tier = if v.is_multiple_of(2) {
                    RiskTier::Small
                } else {
                    RiskTier::Substantial
                };
                // The changed paths of the model are of the tier of the issue, and the policy
                // skips `review` for no tier: only `small` skips it (R11).
                issue.review_skipped_by_tier = issue.tier == RiskTier::Small;
            }
            Self::MergeFacts => {
                issue.security_sensitive_change = v / 6 == 1;
                issue.unapproved_rule_waiver = (v / 3) % 2 == 1;
                issue.changed_paths_at = [None, Some(H1), Some(H2)][v % 3];
            }
            Self::Items => issue.items = if v == 2 { Vec::new() } else { items(on) },
            // No gate, as before `merge` and after a withdrawal at `merge` (I25); pending;
            // approved; waived (review of #515).
            Self::MergeGate => {
                issue.merge_gate_opened = v == 1 || v == 2;
                issue.merge_gate_passed = v >= 2;
                issue.merge_gate_waived = v == 3;
            }
            Self::Step => {
                input.step = if on {
                    Some(if issue.step() == Some(IssueStep::Review) {
                        IssueStep::Build
                    } else {
                        IssueStep::Review
                    })
                } else {
                    issue.step()
                };
            }
            Self::ExternalId => input.external_id_recorded = on,
            Self::Inconsistent => input.inconsistent_with_terminal_state = on,
            Self::LeaseEnd => input.lease_end_reached = on,
            Self::ClosesIssue => input.closes_issue = on,
            Self::Reopens => input.reopens_closed_pull_request = on,
            Self::VerificationPassed => input.verification_passed = on,
            Self::Reserve => input.covered_by_reserve = on,
            Self::Lens => {
                input.last_lens = v / TALLIES.len() == 1;
                input.tally = Some(TALLIES[v % TALLIES.len()]);
            }
            Self::ByPullRequest => input.by_pull_request = on,
            Self::TierSmall => input.tier_small = on,
            Self::Refutes => {
                // None, the first item (of `analysis_and_planning`) or the second (of
                // `development`, checked at `build`).
                input.checklist.answers = match v {
                    1 => vec![(0, Answer::Refute)],
                    2 => vec![(1, Answer::Refute)],
                    _ => Vec::new(),
                };
            }
            Self::Conflict => {
                input.status_change_unapproved = v & 1 == 1;
                input.lane_overlap = v & 2 == 2;
            }
            Self::Handover => input.handover_carried = on,
            Self::Decision => input.decision_approve = on,
            Self::ChangesRequested => input.changes_requested = on,
            Self::Raised => {
                if let Some(question) = input.question.as_mut() {
                    question.category = RAISED[v];
                }
            }
            Self::Gate => {
                let class = GATES[v];
                input.gate = Some(class);
                if let (GateClass::Question(category), Some(question)) =
                    (class, input.question.as_mut())
                {
                    question.category = category;
                }
            }
            Self::Approver => input.actor_is_approver = !on,
            Self::Option => input.option = v.checked_sub(1).map(|at| AnswerOption::ALL[at]),
            Self::Subject => {
                let hold = !on;
                input.subject_valid = hold;
                input.questions_answered = hold;
                input.proposal_matches = hold;
                input.change_applies = hold;
                input.configuration_changed = hold;
                input.waiver_conditions_hold = hold;
                input.counter_review_recorded = hold;
            }
            Self::SessionCheckout => input.session_holds_checkout = on,
        }
    }
}

/// The heads of the value `v` of [`Dim::Heads`]; `head_pending` is kept, since
/// [`Dim::HeadPending`] owns it.
fn set_heads(v: usize, issue: &mut IssueView, input: &mut InputView) {
    const HEADS: [Option<Head>; 4] = [None, Some(H1), Some(H2), Some(H3)];
    let pending = issue
        .pull_request
        .as_ref()
        .is_some_and(|pr| pr.head_pending);
    if v < 6 {
        issue.pull_request = None;
        issue.verified_head = HEADS[v / 3];
        input.head = HEADS[v % 3];
        return;
    }
    let v = v - 6;
    let mut heads = BTreeSet::new();
    let extra = v / 16;
    if extra & 1 != 0 {
        heads.insert(H2);
    }
    if extra & 2 != 0 {
        heads.insert(H3);
    }
    let mut pull_request = PullRequestView::opened_at(H1);
    pull_request.heads.extend(heads);
    pull_request.head_pending = pending;
    issue.pull_request = Some(pull_request);
    issue.verified_head = HEADS[(v / 4) % 4];
    input.head = HEADS[v % 4];
}

/// The three abstract items of plan rule 10 (E9): a `requirement` item of
/// `analysis_and_planning`, a `test` item of `development` and a derived `requirement` item of
/// `review`, each checked by the other agent; all confirmed, or the first checked only.
fn items(one_unconfirmed: bool) -> Vec<ItemView> {
    let item = |phase, kind| ItemView {
        phase,
        kind,
        state: ItemState::Confirmed,
        checked_by: Some(OTHER_AGENT),
        checked_at: None,
    };
    let mut items = vec![
        item(CyclePhase::AnalysisAndPlanning, EvidenceKind::Requirement),
        item(CyclePhase::Development, EvidenceKind::Test),
        item(CyclePhase::Review, EvidenceKind::Requirement),
    ];
    if one_unconfirmed && let Some(first) = items.first_mut() {
        first.state = ItemState::Checked;
    }
    items
}

/// The step whose result checked an item of `phase` of an issue at `state` in the model: the
/// latest step at or before `state` that checks the phase (table Cycle phases, column Items
/// checked by), every step for a terminal state, and for the derived items of `review` the step
/// `build`, whose work I13 checks them by (critic finding 17); none when no step at or before
/// `state` checks the phase, a state that R71 makes unreachable, since a refutation reopens
/// every item of the later phases.
pub(crate) fn checked_at(phase: CyclePhase, state: IssueState) -> Option<IssueStep> {
    IssueStep::ALL
        .iter()
        .rev()
        .copied()
        .filter(|step| IssueState::Step(*step) <= state)
        .find(|step| {
            checks_phase(*step, phase) || (phase == CyclePhase::Review && *step == IssueStep::Build)
        })
}

/// The facts a selector reads.
pub(crate) const fn selector_reads(selector: SelectorId) -> &'static [Dim] {
    match selector {
        SelectorId::ExternalIdRecorded => &[Dim::ExternalId],
        SelectorId::InconsistentWithTerminalState => &[Dim::Inconsistent],
        SelectorId::PullRequestRecorded
        | SelectorId::ObservedHeadIsVerified
        | SelectorId::ReviewAtVerifiedHead
        | SelectorId::ObservedAtRecordedHead
        | SelectorId::MergedAtRecordedHead
        | SelectorId::HeadNotInHeads
        | SelectorId::ResumesFromBase
        | SelectorId::WithoutPullRequest
        | SelectorId::ReopensAtANewHead => &[Dim::Heads],
        SelectorId::DispatchIsOpen => &[Dim::Dispatch],
        SelectorId::AtPullRequest
        | SelectorId::CounterReviewSkipped
        | SelectorId::AtMerge
        | SelectorId::AtBuildOrLater
        | SelectorId::NoUnitQuestionPending => &[],
        SelectorId::StatusChangeEntersHold => &[Dim::Conflict, Dim::Holds],
        SelectorId::Held | SelectorId::HeldPullRequestClosed | SelectorId::StatusChangeApproved => {
            &[Dim::Holds]
        }
        SelectorId::LeaseEndReached => &[Dim::LeaseEnd],
        SelectorId::PullRequestClosesIssue => &[Dim::ClosesIssue],
        SelectorId::UnlinkedEntersHold => &[Dim::ClosesIssue, Dim::Holds],
        SelectorId::ReopensClosedPullRequest => &[Dim::Reopens],
        SelectorId::TurnLimitReached => &[Dim::Step, Dim::Turns, Dim::Reserve],
        SelectorId::NoCoverageUnit => &[Dim::Coverage],
        SelectorId::BranchTypeOutsidePolicy => &[Dim::BranchType],
        SelectorId::VerificationPassed => &[Dim::VerificationPassed],
        SelectorId::AttemptLimitsReached => &[Dim::Attempts],
        SelectorId::RetriesExhausted => &[Dim::Retries],
        SelectorId::LensPendingOrAllCovered
        | SelectorId::LastLens
        | SelectorId::TallyUncovered
        | SelectorId::TallyNeedsValidation => &[Dim::Lens],
        SelectorId::CheckRunAtThePullRequest | SelectorId::AtPullRequestWithoutDispatch => {
            &[Dim::Heads, Dim::Dispatch]
        }
        SelectorId::NoFailureAtMerge => &[Dim::Heads, Dim::Checks, Dim::RunFails],
        SelectorId::RunReportsAFailure => &[Dim::RunFails],
        SelectorId::ChecksUndecidedOrStepPending => &[
            Dim::Heads,
            Dim::Checks,
            Dim::PassCompleted,
            Dim::CheckedOut,
            Dim::RunFails,
        ],
        SelectorId::PullRequestStepDone => &[Dim::PassCompleted, Dim::CheckedOut],
        SelectorId::MergeGateKept => &[Dim::MergeClass, Dim::MergeFacts, Dim::Checks, Dim::Heads],
        SelectorId::ItemsConfirmedOrDropped
        | SelectorId::ReviewRequirementsDefined
        | SelectorId::ReviewCommandsDefined => &[Dim::Items],
        SelectorId::MergeGateApprovedOrWaived | SelectorId::MergeGateToWithdraw => {
            &[Dim::MergeGate]
        }
        SelectorId::ClosedByPullRequest => &[Dim::ByPullRequest],
        // R72: the skip of `review` waits on the items that only `review` confirms (I48).
        SelectorId::TierSmall => &[Dim::TierSmall, Dim::Items],
        SelectorId::RefutesItem => &[Dim::Refutes],
        // The status hold is removed only by a head that carries no unapproved change (R79).
        SelectorId::StatusOrLaneConflict
        | SelectorId::StatusChangeUnapproved
        | SelectorId::StatusChangeHold => &[Dim::Conflict],
        SelectorId::RequiredChecksListed => &[Dim::Checks],
        SelectorId::ReviewRequested => &[Dim::Step],
        SelectorId::HandoverCarried => &[Dim::Handover],
        SelectorId::GuardsFail => &[
            Dim::Decision,
            Dim::Gate,
            Dim::Approver,
            Dim::Option,
            Dim::Subject,
            Dim::Heads,
            Dim::Checks,
        ],
        SelectorId::DecisionApprove => &[Dim::Decision],
        SelectorId::ChangesRequested => &[Dim::ChangesRequested],
        // The resolution of the gate of G5 is a fact of the gate machine (`gate_actions`), not
        // of the issue.
        SelectorId::QuestionGate | SelectorId::WithdrawableGate => &[Dim::Gate],
        // The category of a question of a gate is that of its class (`Dim::Gate`).
        SelectorId::QuestionCounted => &[Dim::Raised, Dim::Gate],
        SelectorId::GateClassWaived => &[Dim::Gate, Dim::MergeClass],
        SelectorId::SubjectGuardsHold => &[
            Dim::Gate,
            Dim::Subject,
            Dim::Option,
            Dim::Heads,
            Dim::Checks,
        ],
        SelectorId::CounterReviewRecorded => &[Dim::Gate, Dim::Subject],
        SelectorId::MergeWaivable => &[Dim::Gate, Dim::MergeFacts, Dim::Checks, Dim::Heads],
        // The clauses of the columns To and Recorded (task T5) below: the facts of the model
        // that the views hold beside the dimensions (`Extra`) are fixed by the base views.
        SelectorId::ReviewSkipped => &[Dim::MergeClass, Dim::MergeFacts, Dim::Heads, Dim::Items],
        SelectorId::GatePending => &[Dim::MergeGate, Dim::Holds],
        SelectorId::CheckedOut => &[Dim::CheckedOut],
        SelectorId::HeadPending => &[Dim::Heads, Dim::HeadPending],
        SelectorId::RefutedBeforeVerify | SelectorId::RefutedAtBuild => &[Dim::Refutes, Dim::Items],
        SelectorId::Rebuilds => &[Dim::Option],
        SelectorId::LaneOverlapAsked | SelectorId::LaneOverlapWaived => {
            &[Dim::Conflict, Dim::MergeClass]
        }
    }
}

/// The facts a named condition reads.
pub(crate) const fn condition_reads(condition: ConditionId) -> &'static [Dim] {
    match condition {
        ConditionId::NewHead
        | ConditionId::StaleHead
        | ConditionId::AtVerifiedHead
        | ConditionId::MovedAfterVerify
        | ConditionId::VerifiedHeadUnpublished => &[Dim::Heads],
        ConditionId::RequiredChecksGreen | ConditionId::RequiredCheckFailed => {
            &[Dim::Heads, Dim::Checks]
        }
        ConditionId::AwaitingRequiredChecks => &[
            Dim::Heads,
            Dim::HeadPending,
            Dim::PassCompleted,
            Dim::Checks,
            Dim::Dispatch,
        ],
    }
}

/// The facts a clause of a selection reads; a clause that names a row reads what that row's
/// clauses read.
fn clause_reads(clause: Select, out: &mut BTreeSet<Dim>) {
    match clause {
        Select::Is(s) | Select::Not(s) => out.extend(selector_reads(s)),
        Select::When(c) | Select::Unless(c) => out.extend(condition_reads(c)),
        Select::NotRow(id) => {
            if let Some(other) = super::super::transitions::row(id) {
                for c in other.selectors {
                    clause_reads(*c, out);
                }
            }
        }
        Select::ForInput(_, clauses) | Select::All(clauses) | Select::Any(clauses) => {
            for c in clauses {
                clause_reads(*c, out);
            }
        }
    }
}

/// The facts the clauses of `rows` read.
pub(crate) fn rows_read<'a>(rows: impl IntoIterator<Item = &'a Transition>) -> BTreeSet<Dim> {
    let mut out = BTreeSet::new();
    for r in rows {
        for clause in r.selectors {
            clause_reads(*clause, &mut out);
        }
    }
    out
}

/// The facts a guard reads, when the guard is not a single fact of the input that the model
/// sets true: the facts a negative case varies.
pub(crate) const fn guard_reads(guard: GuardId) -> &'static [Dim] {
    match guard {
        GuardId::NoHold => &[Dim::Holds],
        GuardId::StepIsCurrent => &[Dim::Step],
        GuardId::NoOpenDispatch => &[Dim::Dispatch],
        GuardId::PathsAtVerifiedHead => &[Dim::Step, Dim::MergeFacts, Dim::Heads],
        GuardId::VerifiedHeadNotPending => &[Dim::Heads, Dim::HeadPending],
        GuardId::VerifiedHeadNotStale | GuardId::NewHead | GuardId::ResultHeadIsVerified => {
            &[Dim::Heads]
        }
        GuardId::ChecksGreen => &[Dim::Heads, Dim::Checks],
        GuardId::ActorIsApprover => &[Dim::Approver],
        GuardId::OptionKnown => &[Dim::Option, Dim::Gate, Dim::Heads],
        GuardId::SubjectValid
        | GuardId::QuestionsAnswered
        | GuardId::ProposalMatches
        | GuardId::ChangeApplies
        | GuardId::ConfigurationChanged => &[Dim::Subject, Dim::Gate],
        GuardId::QuestionWithinLimit => &[Dim::AgentQuestions],
        GuardId::SessionHoldsCheckout | GuardId::SessionHoldsNoCheckout => &[Dim::SessionCheckout],
        GuardId::NotAwaitingExternal => &[
            Dim::Heads,
            Dim::HeadPending,
            Dim::PassCompleted,
            Dim::MergeFacts,
        ],
        GuardId::StepBudgetAvailable => &[Dim::Step, Dim::Reserve],
        GuardId::DispatchCurrent
        | GuardId::ContextFresh
        | GuardId::ChecklistItemsAdmitted
        | GuardId::ItemsDueAnswered
        | GuardId::ResultSchemaValid
        | GuardId::SessionOpen
        | GuardId::NotTerminal
        | GuardId::TaskApproved
        | GuardId::PlanApproved
        | GuardId::SpecificationsApproved
        | GuardId::DependenciesDone
        | GuardId::NoCheckout
        | GuardId::LaneFree
        | GuardId::InOneLane
        | GuardId::EntryChecklistComplete
        | GuardId::IssueBudgetAvailable
        | GuardId::SenderHoldsCheckout
        | GuardId::CounterReviewerIndependent
        | GuardId::LensExpected
        | GuardId::ReviewerIndependent
        | GuardId::CheckoutNamesMatch
        | GuardId::PhaseItemsChecked
        | GuardId::ObjectionsRuled
        | GuardId::CitedRequirementsListed
        | GuardId::ChecksReported
        | GuardId::ChecksExpected
        | GuardId::VerifiedItemsDue
        | GuardId::VotePerUnit
        | GuardId::VerdictCommitCurrent
        | GuardId::VerdictTreeClean
        | GuardId::QuestionValid
        | GuardId::QuestionAboveThreshold
        | GuardId::TransitionAllowed
        | GuardId::RefutationAdmitted
        | GuardId::SenderHoldsSession
        | GuardId::HandoverValid
        | GuardId::HandoverWithinBudget
        | GuardId::LateHandoverAllowed => &[],
    }
}

/// Whether a model state is one that the actors, the invariants and the rows that enter a state
/// allow (plan rule 10, Environment; section Invariants): every observation of a pull request or
/// of a branch, and every `verification_result`, names a head; a dispatch is open only in a
/// state from `claim` to `pull_request` (invariant 2); an issue at `done` or `superseded` has no
/// hold (invariant 4); an issue at `review`, `pull_request` or `merge` has `verified_head`, since
/// every row that enters them comes from `verify` (I10, which sets it), `review` (I13, I48) or
/// `merge` (I22), and only the rows that leave them for `verify` or an earlier step clear it
/// (I39, I43, I52; `review` added by #358 on 2026-12-19, found by the step of the effects); at `merge` a recorded pull request is at `verified_head`, since I16 and I17 enter
/// `merge` only under `at_verified_head` and every new head leaves it (I22, I39); an `answer`
/// concerns a question gate (table Inputs: "person, question gate, text"); and a
/// `session_end_requested` without a hand-over concerns no issue, since a session that holds a
/// checkout ends only with a hand-over (S3), so the issue machine sees only the one of I30; and an
/// `approval` that approves concerns its gate (G2), the issue machine taking only the rejection of
/// I19; at `pull_request` with a dispatch open the pull request has not moved after `verify`,
/// since with a dispatch open a head is recorded only at `verified_head` (I15, I21), any other
/// head leaves for `verify` (I39) and I26 restores a pull request as it was at its close; and an
/// item checked or confirmed was checked by a step at or before the current state,
/// since a refutation reopens every item of the later phases (R71).
pub(crate) fn possible(source: Source, issue: &IssueView, input: &InputView) -> bool {
    let names_a_head = names_a_head(input.input);
    let dispatch_allowed =
        matches!(issue.state, IssueState::Step(step) if step != IssueStep::Merge);
    let at = |step| issue.state == IssueState::Step(step);
    let verified_kept =
        !(at(IssueStep::Review) || at(IssueStep::PullRequest) || at(IssueStep::Merge))
            || issue.verified_head.is_some();
    let items_in_order = issue
        .items
        .iter()
        .all(|item| item.state == ItemState::Open || checked_at(item.phase, issue.state).is_some());
    let moved_while_dispatched = at(IssueStep::PullRequest)
        && issue.dispatch_open
        && ConditionId::MovedAfterVerify.holds(issue, input);
    let merge_at_verified = !at(IssueStep::Merge)
        || issue.pull_request.is_none()
        || issue.recorded_head() == issue.verified_head;
    (!names_a_head || input.head.is_some())
        && (!issue.dispatch_open || dispatch_allowed)
        && (!issue.state.is_terminal() || issue.holds.is_empty())
        && verified_kept
        && merge_at_verified
        && !moved_while_dispatched
        && items_in_order
        && (input.input != InputName::Answer
            || input.gate.is_none_or(|g| g.kind() == GateKind::Question))
        && !(matches!(source, Source::Issue(_))
            && ((input.input == InputName::SessionEndRequested && !input.handover_carried)
                || (input.input == InputName::Approval && input.decision_approve)))
        && run_fails_possible(issue, input)
}

/// [`Dim::RunFails`]: only a check run reports a failure, and one at the recorded head leaves a
/// required check failed in `checks` after it, which [`Dim::Checks`] holds; a run at another head
/// is applied to no conclusion that the selectors read.
fn run_fails_possible(issue: &IssueView, input: &InputView) -> bool {
    !input.run_reports_a_failure
        || (input.input == InputName::PullRequestChecksCompleted
            && (!issue
                .recorded_head()
                .is_some_and(|head| input.is_check_run_at(head))
                || ConditionId::RequiredCheckFailed.holds(issue, input)))
}

/// Whether every `input` names a head: every observation of a pull request or of a branch, and
/// every `verification_result`.
pub(crate) const fn names_a_head(input: InputName) -> bool {
    matches!(
        input,
        InputName::PullRequestOpened
            | InputName::PullRequestSynchronized
            | InputName::PullRequestChecksCompleted
            | InputName::PullRequestReviewSubmitted
            | InputName::PullRequestMerged
            | InputName::PullRequestReopened
            | InputName::BranchChangesObserved
            | InputName::VerificationResult
    )
}

/// The facts that [`possible`] reads for an input of `name` in `source`, which the enumeration
/// of a pair varies with those of its selection: the heads, for an input that names one and at
/// `review`, `pull_request` and `merge`, which keep `verified_head`; the gate, for an `answer`;
/// the hand-over and the decision, for the end of a session and an approval seen by an issue; the state of a review, so that
/// `changes_requested` is enumerated in every state, `merge` aside included.
pub(crate) fn possible_reads(source: Source, name: InputName) -> Vec<Dim> {
    let mut dims = Vec::new();
    let keeps_verified = matches!(
        source,
        Source::Issue(IssueState::Step(
            IssueStep::Review | IssueStep::PullRequest | IssueStep::Merge
        ))
    );
    if names_a_head(name) || keeps_verified {
        dims.push(Dim::Heads);
    }
    if name == InputName::Answer {
        dims.push(Dim::Gate);
    }
    if matches!(source, Source::Issue(_)) {
        if name == InputName::SessionEndRequested {
            dims.push(Dim::Handover);
        }
        if name == InputName::Approval {
            dims.push(Dim::Decision);
        }
        if name == InputName::PullRequestReviewSubmitted {
            dims.push(Dim::ChangesRequested);
        }
    }
    dims
}

/// The base issue of `source`: in that state, every guard of the issue holding; at `merge`, the
/// merge gate pending, as I16 opens it (review of #515), the other values of [`Dim::MergeGate`]
/// varied where a selector reads them; an issue at `build` for the source of a session or of a
/// gate, whose rows read no state of the issue.
pub(crate) fn base_issue(source: Source) -> IssueView {
    let state = match source {
        Source::Issue(state) => state,
        Source::Session(_) | Source::Gate(_) => IssueState::Step(IssueStep::Build),
    };
    IssueView {
        state,
        merge_gate_opened: state == IssueState::Step(IssueStep::Merge),
        ..IssueView::default()
    }
}

/// The base input of `name` on `issue`: every fact that a guard reads holding, the step of a
/// command or of a result the current step, a valid question of the category `decision`, and
/// for a gate a merge gate of the tier `small`.
pub(crate) fn base_input(name: InputName, source: Source, issue: &IssueView) -> InputView {
    let mut input = InputView::new(name);
    input.step = issue.step();
    input.agent = Some(AGENT);
    input.question = Some(QuestionView {
        category: QuestionCategory::Decision,
        valid: true,
        redo_turns_at_threshold: true,
    });
    if matches!(source, Source::Gate(_)) {
        input.gate = Some(GateClass::Merge(RiskTier::Small));
    }
    input.context_fresh = true;
    input.schema_valid = true;
    input.reports_every_check = true;
    input.names_only_dispatch_checks = true;
    input.names_only_items_due = true;
    input.checkout_names_match = true;
    input.objections_ruled = true;
    input.cited_requirements_listed = true;
    input.vote_per_unit = true;
    input.verdict_commit_current = true;
    input.verdict_tree_clean = true;
    input.session_open = true;
    input.sender_holds_checkout = true;
    input.verifier_independent = true;
    input.lens_expected = true;
    input.actor_is_approver = true;
    input.transition_allowed = true;
    input.sender_holds_session = true;
    input.session_holds_checkout = name != InputName::SessionEndRequested;
    input.handover_valid = true;
    input.handover_within_budget = true;
    input.late_handover_allowed = true;
    input.subject_valid = true;
    input.questions_answered = true;
    input.proposal_matches = true;
    input.change_applies = true;
    input.configuration_changed = true;
    input.waiver_conditions_hold = true;
    input.counter_review_recorded = true;
    input
}

/// Visits every model state of `dims` from the base views, in lexical order, each fact of
/// `dims` over its domain and the others as in the base, until `visit` returns true; returns
/// whether it did. The views are changed in place, one fact at a time, so that a pair with
/// millions of states clones nothing.
pub(crate) fn visit(
    dims: &[Dim],
    mut issue: IssueView,
    mut input: InputView,
    mut visit: impl FnMut(&IssueView, &InputView) -> bool,
) -> bool {
    let mut digits = vec![0_usize; dims.len()];
    for dim in dims {
        dim.set(0, &mut issue, &mut input);
    }
    let pending = dims.iter().position(|d| *d == Dim::HeadPending);
    loop {
        if visit(&issue, &input) {
            return true;
        }
        let mut i = 0;
        loop {
            let (Some(dim), Some(digit)) = (dims.get(i), digits.get_mut(i)) else {
                return false;
            };
            *digit += 1;
            if *digit < dim.size() {
                dim.set(*digit, &mut issue, &mut input);
                break;
            }
            *digit = 0;
            dim.set(0, &mut issue, &mut input);
            i += 1;
        }
        // `head_pending` hangs on the pull request that the heads set: set it again.
        if let Some(at) = pending {
            Dim::HeadPending.set(digits[at], &mut issue, &mut input);
        }
    }
}

/// Sets every field of the views that no fact of the model owns to a value drawn from
/// `random`: those that the base views fix (the category of a question, `items_due`, the
/// readiness, the budget, the facts of the guards), so that a test of what a predicate reads
/// changes them too. The facts are set after it, since [`Dim::Gate`] sets the category of the
/// question of a gate.
pub(crate) fn randomise_unowned(
    random: &mut SplitMix64,
    issue: &mut IssueView,
    input: &mut InputView,
) {
    let categories = QuestionCategory::ALL;
    let category = categories[random.below(categories.len() as u64)];
    let mut flip = || random.below(2) == 1;
    input.question = Some(QuestionView {
        category,
        valid: flip(),
        redo_turns_at_threshold: flip(),
    });
    issue.budget_available = flip();
    issue.readiness = Readiness {
        task_approved: flip(),
        plan_approved: flip(),
        specifications_approved: flip(),
        dependencies_done: flip(),
        lane_free: flip(),
        in_one_lane: flip(),
        entry_checklist_complete: flip(),
    };
    if flip() {
        issue.items_due.insert(0);
    } else {
        issue.items_due.clear();
    }
    input.schema_valid = flip();
    input.context_fresh = flip();
    input.verifier_independent = flip();
    input.lens_expected = flip();
    input.session_open = flip();
}
