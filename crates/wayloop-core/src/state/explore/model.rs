//! The model of one issue (plan rule 10, Model; task T15): the finite values of each fact of
//! the views that a selector, a guard or a named condition reads, and the enumeration of every
//! model state of a pair of source state and input kind.
//!
//! A fact is a [`Dim`], with a small domain. Heads are abstract (`H1` to `H3`, the recorded head
//! always `H1`, which loses nothing since the conditions only compare heads); each required
//! check is `absent`, `success`, `failure`, `timed_out` or `cancelled`, and the policy lists two
//! required checks or none; each counter is below its limit or at it. The enumeration of a pair
//! varies only the facts that the clauses of its rows read ([`selector_reads`],
//! [`condition_reads`]), every other fact kept at a value under which every guard holds; a test
//! of the model keeps these declarations true by changing every other fact at random.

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

use super::super::conditions::ConditionId;
use super::super::guards::GuardId;
use super::super::profiles::{GateClass, effective_set};
use super::super::selectors::{Select, SelectorId};
use super::super::transitions::{GatePhase, SessionPhase, Source, Transition};
use super::super::view::{
    Agent, Answer, GateView, Head, InputView, IssueView, ItemState, ItemView, PullRequestView,
    QuestionView, Tally,
};

/// The recorded head of every model state with a pull request.
pub(crate) const H1: Head = Head(1);
/// A second head.
pub(crate) const H2: Head = Head(2);
/// A third head.
pub(crate) const H3: Head = Head(3);

/// The conclusions a required check may hold, absent first.
pub(crate) const CONCLUSIONS: [Option<CheckConclusion>; 5] = [
    None,
    Some(CheckConclusion::Success),
    Some(CheckConclusion::Failure),
    Some(CheckConclusion::TimedOut),
    Some(CheckConclusion::Cancelled),
];

/// The agent of every result of the model, and the other agent that checked an item.
pub(crate) const AGENT: Agent = Agent(1);
/// An agent other than [`AGENT`].
pub(crate) const OTHER_AGENT: Agent = Agent(2);

/// A fact of the model, with its domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Dim {
    /// A dispatch open, and a result citing it.
    Dispatch,
    /// The holds: none, `question`, `pull_request_closed`.
    Holds,
    /// The pull request, its heads, `verified_head` and the head of the input.
    Heads,
    /// `head_pending` of the pull request.
    HeadPending,
    /// The required checks and their conclusions at the recorded head.
    Checks,
    /// A check run over the checks, for each required check a conclusion or none. No selector
    /// reads it apart from `checks`: the conditions read `checks` after the run, and
    /// [`Dim::Checks`] already takes every value that `checks` can hold after one; the test of
    /// the named conditions varies it.
    Run,
    /// Turns at their limit.
    Turns,
    /// A failure reaches the limits of R27.
    Attempts,
    /// Retries at their limit.
    Retries,
    /// Agent questions at their limit.
    AgentQuestions,
    /// No coverage unit.
    Coverage,
    /// The effective set of person gates and the tier at the recorded head.
    MergeClass,
    /// The facts of R66 and R25 on the merge: a security-sensitive path, a rule waiver, and the
    /// head of the changed paths.
    MergeFacts,
    /// The checklist: every item confirmed, or one checked and not confirmed.
    Items,
    /// The merge gate approved or waived.
    MergeGate,
    /// The step a command requests: the current one or another.
    Step,
    /// The `external_id` already recorded.
    ExternalId,
    /// The observation inconsistent with a terminal state.
    Inconsistent,
    /// The end of the lease reached.
    LeaseEnd,
    /// The pull request closes the issue.
    ClosesIssue,
    /// The reopened pull request is the one kept.
    Reopens,
    /// The verification passed.
    VerificationPassed,
    /// A dispatch of `review` covered by the reserve.
    Reserve,
    /// The last lens and the tally.
    Lens,
    /// An `issue_closed` caused by the closing pull request.
    ByPullRequest,
    /// The tier with the observed paths is `small`.
    TierSmall,
    /// The result refutes an item.
    Refutes,
    /// A status change or a lane overlap (R79, R85).
    Conflict,
    /// The input carries a hand-over.
    Handover,
    /// The decision `approve`.
    Decision,
    /// The state `changes_requested`.
    ChangesRequested,
    /// The gate the input concerns.
    Gate,
    /// The actor is a recorded approver.
    Approver,
    /// The answer is an option.
    OptionKnown,
    /// The subject guards and the conditions of G7 hold.
    Subject,
    /// The session the input concerns holds a checkout.
    SessionCheckout,
}

/// The gates the model knows: a class and its kind each.
const GATES: [(GateKind, GateClass); 6] = [
    (GateKind::Merge, GateClass::Merge(RiskTier::Small)),
    (GateKind::Merge, GateClass::Merge(RiskTier::Substantial)),
    (
        GateKind::Question,
        GateClass::Question(QuestionCategory::RepeatedFailure),
    ),
    (
        GateKind::Question,
        GateClass::Question(QuestionCategory::SecuritySensitiveAction),
    ),
    (
        GateKind::Configuration,
        GateClass::Kind(GateKind::Configuration),
    ),
    (
        GateKind::Specification,
        GateClass::Kind(GateKind::Specification),
    ),
];

/// The effective sets of person gates of the model: `supervised`, and `supervised` waiving the
/// merge of the tier `small` (ADR 0029), computed once by the function of R60.
static PERSON_GATES: LazyLock<[BTreeSet<GateClass>; 2]> = LazyLock::new(|| {
    let small = GateOverride {
        kind: GateKind::Merge,
        tiers: SortedSet::new(vec![RiskTier::Small]).ok(),
        categories: None,
    };
    [
        effective_set(AutonomyProfile::Supervised, &[], &[]),
        effective_set(AutonomyProfile::Supervised, &[small], &[]),
    ]
});

/// The tallies of a lens.
const TALLIES: [Tally; 3] = [Tally::Covered, Tally::NeedsValidation, Tally::Uncovered];

impl Dim {
    /// The number of values of the fact.
    pub(crate) const fn size(self) -> usize {
        match self {
            Self::Holds => 3,
            // No pull request: `verified_head` absent or H1, the input at no head, H1 or H2;
            // a pull request at H1: four sets of heads, four verified heads, four input heads.
            Self::Heads => 2 * 3 + 4 * 4 * 4,
            // No required check, or two with five conclusions each.
            Self::Checks => 1 + 5 * 5,
            Self::Run => 5 * 5,
            Self::MergeClass => 4,
            Self::MergeFacts => 2 * 2 * 3,
            Self::Lens => 2 * 3,
            Self::Gate => GATES.len(),
            Self::Dispatch
            | Self::HeadPending
            | Self::Turns
            | Self::Attempts
            | Self::Retries
            | Self::AgentQuestions
            | Self::Coverage
            | Self::Items
            | Self::MergeGate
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
            | Self::Refutes
            | Self::Conflict
            | Self::Handover
            | Self::Decision
            | Self::ChangesRequested
            | Self::Approver
            | Self::OptionKnown
            | Self::Subject
            | Self::SessionCheckout => 2,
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
                issue.holds = match v {
                    1 => BTreeSet::from([HoldReason::Question]),
                    2 => BTreeSet::from([HoldReason::PullRequestClosed]),
                    _ => BTreeSet::new(),
                };
            }
            Self::Heads => set_heads(v, issue, input),
            Self::HeadPending => {
                if let Some(pr) = issue.pull_request.as_mut() {
                    pr.head_pending = on;
                }
            }
            Self::Checks => {
                issue.checks = if v == 0 {
                    Vec::new()
                } else {
                    let v = v - 1;
                    vec![CONCLUSIONS[v / 5], CONCLUSIONS[v % 5]]
                };
            }
            Self::Run => input.run = vec![CONCLUSIONS[v / 5], CONCLUSIONS[v % 5]],
            Self::Turns => issue.counters.turns_at_limit = on,
            Self::Attempts => issue.counters.attempts_at_limit = on,
            Self::Retries => issue.counters.retries_at_limit = on,
            Self::AgentQuestions => issue.counters.agent_questions_at_limit = on,
            Self::Coverage => issue.no_coverage_unit = on,
            Self::MergeClass => {
                issue.person_gates.clone_from(&PERSON_GATES[v / 2]);
                issue.tier = if v % 2 == 0 {
                    RiskTier::Small
                } else {
                    RiskTier::Substantial
                };
            }
            Self::MergeFacts => {
                issue.security_sensitive_change = v / 6 == 1;
                issue.unapproved_rule_waiver = (v / 3) % 2 == 1;
                issue.changed_paths_at = [None, Some(H1), Some(H2)][v % 3];
            }
            Self::Items => issue.items = items(on),
            Self::MergeGate => issue.merge_gate_passed = on,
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
                input.last_lens = v / 3 == 1;
                input.tally = Some(TALLIES[v % 3]);
            }
            Self::ByPullRequest => input.by_pull_request = on,
            Self::TierSmall => input.tier_small = on,
            Self::Refutes => {
                input.checklist.answers = if on {
                    vec![(0, Answer::Refute)]
                } else {
                    Vec::new()
                };
            }
            Self::Conflict => input.status_or_lane_conflict = on,
            Self::Handover => input.handover_carried = on,
            Self::Decision => input.decision_approve = on,
            Self::ChangesRequested => input.changes_requested = on,
            Self::Gate => {
                let (kind, class) = GATES[v];
                let phase = input.gate.map_or(GatePhase::None, |g| g.phase);
                input.gate = Some(GateView { phase, kind, class });
            }
            Self::Approver => input.actor_is_approver = !on,
            Self::OptionKnown => input.option_known = !on,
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

/// The heads of the value `v` of [`Dim::Heads`].
fn set_heads(v: usize, issue: &mut IssueView, input: &mut InputView) {
    const HEADS: [Option<Head>; 4] = [None, Some(H1), Some(H2), Some(H3)];
    if v < 6 {
        issue.pull_request = None;
        issue.verified_head = HEADS[v / 3];
        input.head = HEADS[v % 3];
        return;
    }
    let v = v - 6;
    let mut heads = BTreeSet::from([H1]);
    let extra = v / 16;
    if extra & 1 != 0 {
        heads.insert(H2);
    }
    if extra & 2 != 0 {
        heads.insert(H3);
    }
    issue.pull_request = Some(PullRequestView {
        head: H1,
        heads,
        head_pending: false,
    });
    issue.verified_head = HEADS[(v / 4) % 4];
    input.head = HEADS[v % 4];
}

/// The three abstract items of plan rule 10 (E9): a `requirement` item of
/// `analysis_and_planning`, a `test` item of `development` and a derived `requirement` item of
/// `review`, each checked by the other agent; all confirmed, or the first checked only.
fn items(one_unconfirmed: bool) -> Vec<ItemView> {
    let item = |phase, kind, step| ItemView {
        phase,
        kind,
        state: ItemState::Confirmed,
        checked_at: Some(step),
        checked_by: Some(OTHER_AGENT),
    };
    let mut items = vec![
        item(
            CyclePhase::AnalysisAndPlanning,
            EvidenceKind::Requirement,
            IssueStep::Checklist,
        ),
        item(
            CyclePhase::Development,
            EvidenceKind::Test,
            IssueStep::Build,
        ),
        item(
            CyclePhase::Review,
            EvidenceKind::Requirement,
            IssueStep::Build,
        ),
    ];
    if one_unconfirmed {
        if let Some(first) = items.first_mut() {
            first.state = ItemState::Checked;
        }
    }
    items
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
        | SelectorId::HeadNotInHeads => &[Dim::Heads],
        SelectorId::DispatchIsOpen => &[Dim::Dispatch],
        SelectorId::AtPullRequest => &[],
        SelectorId::Held | SelectorId::HeldPullRequestClosed => &[Dim::Holds],
        SelectorId::LeaseEndReached => &[Dim::LeaseEnd],
        SelectorId::PullRequestClosesIssue => &[Dim::ClosesIssue],
        SelectorId::ReopensClosedPullRequest => &[Dim::Reopens],
        SelectorId::TurnLimitReached => &[Dim::Step, Dim::Turns, Dim::Reserve],
        SelectorId::NoCoverageUnit => &[Dim::Coverage],
        SelectorId::VerificationPassed => &[Dim::VerificationPassed],
        SelectorId::AttemptLimitsReached => &[Dim::Attempts],
        SelectorId::RetriesExhausted => &[Dim::Retries],
        SelectorId::LensPendingOrAllCovered
        | SelectorId::LastLens
        | SelectorId::TallyUncovered
        | SelectorId::TallyNeedsValidation => &[Dim::Lens],
        SelectorId::CheckRunAtThePullRequest => &[Dim::Heads, Dim::Dispatch],
        SelectorId::NoFailureAtMerge | SelectorId::ChecksUndecidedOrUnpublished => {
            &[Dim::Heads, Dim::Checks]
        }
        SelectorId::MergeGateKept => &[Dim::MergeClass, Dim::MergeFacts, Dim::Checks, Dim::Heads],
        SelectorId::ItemsConfirmedOrDropped => &[Dim::Items],
        SelectorId::MergeGateApprovedOrWaived => &[Dim::MergeGate],
        SelectorId::ClosedByPullRequest => &[Dim::ByPullRequest],
        SelectorId::TierSmall => &[Dim::TierSmall],
        SelectorId::RefutesItem => &[Dim::Refutes],
        SelectorId::StatusOrLaneConflict => &[Dim::Conflict],
        SelectorId::HandoverCarried => &[Dim::Handover],
        SelectorId::GuardsFail => &[
            Dim::Decision,
            Dim::Gate,
            Dim::Approver,
            Dim::OptionKnown,
            Dim::Subject,
            Dim::Heads,
            Dim::Checks,
        ],
        SelectorId::DecisionApprove => &[Dim::Decision],
        SelectorId::ChangesRequested => &[Dim::ChangesRequested],
        SelectorId::QuestionGate => &[Dim::Gate],
        SelectorId::GateClassWaived => &[Dim::Gate, Dim::MergeClass],
        SelectorId::SubjectGuardsHold => &[
            Dim::Gate,
            Dim::Subject,
            Dim::OptionKnown,
            Dim::Heads,
            Dim::Checks,
        ],
        SelectorId::CounterReviewRecorded => &[Dim::Gate, Dim::Subject],
        SelectorId::MergeWaivable => &[Dim::Gate, Dim::MergeFacts, Dim::Checks, Dim::Heads],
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
        ConditionId::AwaitingRequiredChecks => {
            &[Dim::Heads, Dim::HeadPending, Dim::Checks, Dim::Dispatch]
        }
    }
}

/// The facts a clause of a selection reads; a clause that names a row reads what that row's
/// clauses read.
pub(crate) fn clause_reads(clause: Select, out: &mut BTreeSet<Dim>) {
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
        Select::ForInput(_, clauses) => {
            for c in clauses {
                clause_reads(*c, out);
            }
        }
    }
}

/// The facts the selection of `rows` reads: the clauses of each row, and the guards of G2 to G4
/// that G6 evaluates.
pub(crate) fn rows_read<'a>(rows: impl IntoIterator<Item = &'a Transition>) -> BTreeSet<Dim> {
    let mut out = BTreeSet::new();
    for r in rows {
        for clause in r.selectors {
            clause_reads(*clause, &mut out);
        }
        if r.selectors
            .contains(&Select::Not(SelectorId::AttemptLimitsReached))
        {
            out.insert(Dim::Attempts);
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
        GuardId::OptionKnown => &[Dim::OptionKnown, Dim::Gate],
        GuardId::SubjectValid
        | GuardId::QuestionsAnswered
        | GuardId::ProposalMatches
        | GuardId::ChangeApplies
        | GuardId::ConfigurationChanged => &[Dim::Subject, Dim::Gate],
        GuardId::QuestionWithinLimit => &[Dim::AgentQuestions],
        GuardId::SessionHoldsCheckout | GuardId::SessionHoldsNoCheckout => &[Dim::SessionCheckout],
        GuardId::NotAwaitingExternal => &[Dim::Heads, Dim::HeadPending, Dim::MergeFacts],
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

/// The base issue of the source `source`: in that state, checked out, every guard of the issue
/// holding; for a session or a gate, an issue at `build`.
pub(crate) fn base_issue(source: Source) -> IssueView {
    let state = match source {
        Source::Issue(state) => state,
        Source::Session(_) | Source::Gate(_) => IssueState::Step(IssueStep::Build),
    };
    IssueView {
        state,
        checked_out: false,
        ..IssueView::default()
    }
}

/// The base input of `name` for the source `source`: every fact that a guard reads holding,
/// the step of a command or a result the current step, the gate or the session in its phase.
pub(crate) fn base_input(name: InputName, source: Source, issue: &IssueView) -> InputView {
    let mut input = InputView::new(name);
    input.step = issue.step();
    input.agent = Some(AGENT);
    input.question = Some(QuestionView {
        category: QuestionCategory::Decision,
        valid: true,
        redo_turns_at_threshold: true,
    });
    input.session = match source {
        Source::Session(phase) => phase,
        Source::Issue(_) | Source::Gate(_) => SessionPhase::Open,
    };
    if let Source::Gate(phase) = source {
        input.gate = Some(GateView {
            phase,
            kind: GateKind::Merge,
            class: GateClass::Merge(RiskTier::Small),
        });
    }
    input.context_fresh = true;
    input.schema_valid = true;
    input.reports_every_check = true;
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
    input.session_holds_checkout = !matches!(name, InputName::SessionEndRequested);
    input.handover_valid = true;
    input.handover_within_budget = true;
    input.late_handover_allowed = true;
    input.option_known = true;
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
        if let Some(at) = dims.iter().position(|d| *d == Dim::HeadPending) {
            Dim::HeadPending.set(digits[at], &mut issue, &mut input);
        }
    }
}

/// Every model state of `dims`, cloned: for the tests that keep a state.
pub(crate) fn states(
    dims: &[Dim],
    issue: &IssueView,
    input: &InputView,
) -> Vec<(IssueView, InputView)> {
    let mut all = Vec::new();
    visit(dims, issue.clone(), input.clone(), |i, n| {
        all.push((i.clone(), n.clone()));
        false
    });
    all
}

/// The values of every fact of the model, from a seeded walk: a random model state.
pub(crate) fn random_state(
    random: &mut crate::test_support::SplitMix64,
    issue: &mut IssueView,
    input: &mut InputView,
) {
    for dim in ALL_DIMS {
        let size = u64::try_from(dim.size()).unwrap_or(1);
        dim.set(random.below(size), issue, input);
    }
}

/// Every fact of the model.
pub(crate) const ALL_DIMS: &[Dim] = &[
    Dim::Dispatch,
    Dim::Holds,
    Dim::Heads,
    Dim::HeadPending,
    Dim::Checks,
    Dim::Run,
    Dim::Turns,
    Dim::Attempts,
    Dim::Retries,
    Dim::AgentQuestions,
    Dim::Coverage,
    Dim::MergeClass,
    Dim::MergeFacts,
    Dim::Items,
    Dim::MergeGate,
    Dim::Step,
    Dim::ExternalId,
    Dim::Inconsistent,
    Dim::LeaseEnd,
    Dim::ClosesIssue,
    Dim::Reopens,
    Dim::VerificationPassed,
    Dim::Reserve,
    Dim::Lens,
    Dim::ByPullRequest,
    Dim::TierSmall,
    Dim::Refutes,
    Dim::Conflict,
    Dim::Handover,
    Dim::Decision,
    Dim::ChangesRequested,
    Dim::Gate,
    Dim::Approver,
    Dim::OptionKnown,
    Dim::Subject,
    Dim::SessionCheckout,
];
