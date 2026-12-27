//! The guards of the transition table and the named rules of SPEC-0002 (R55, plan rule 4): every
//! guard is one named predicate with exactly one code of the table Errors, and every code of
//! that table with the severity `refusal` or `recorded` is produced by a guard or by a rule named
//! here. A selector chooses a row and has no code ([`selectors`](super::selectors)).
//!
//! Each guard is one predicate on the views of an issue and of an input, [`GuardId::holds`]
//! (task T15); this module also names its code, and the named condition it reads when it reads
//! one, which the predicate calls rather than restates.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{GateKind, IssueState};
use wayloop_schemas::{
    CHECK_UNEXPECTED, CHECKLIST_CONFIRMATION_MISSING, CHECKLIST_ITEM_INVALID,
    CHECKLIST_ITEMS_UNCHECKED, CHECKS_INCOMPLETE, CONTEXT_NOT_FRESH, ENTRY_CHECKLIST_INCOMPLETE,
    HEAD_UNCHANGED, QUESTION_BELOW_THRESHOLD, QUESTION_LIMIT, RESULT_HEAD_MISMATCH,
    VERIFY_CHECKS_EMPTY,
};

use super::checklist;
use super::codes;
use super::conditions::ConditionId;
use super::transitions::TransitionId;
use super::view::{AnswerOption, Head, InputView, IssueView};
use crate::Code;
use crate::artifacts::codes::{HANDOVER_INPUT, TRANSITION_REFUSED};

wayloop_schemas::closed_enum! {
    /// A guard of a row of the transition table: a named predicate with one code (R55).
    pub enum GuardId {
        /// The result answers the open dispatch of its issue (R21).
        DispatchCurrent = "dispatch_current",
        /// The context the result names is its dispatch (R84).
        ContextFresh = "context_fresh",
        /// Every item that the checklist part of the result declares, checks or confirms is one
        /// that section Checklists admits (R68 to R70); its refutations are
        /// [`GuardId::RefutationAdmitted`] (R71).
        ChecklistItemsAdmitted = "checklist_items_admitted",
        /// For a result of a dispatch of `review`, every item of `items_due` of its dispatch is
        /// answered (R70).
        ItemsDueAnswered = "items_due_answered",
        /// The result is valid against the schema of its step (R23).
        ResultSchemaValid = "result_schema_valid",
        /// The session of the claim is open (I1, I2).
        SessionOpen = "session_open",
        /// Ready (R19): the issue is not in a terminal state.
        NotTerminal = "not_terminal",
        /// Ready (R19): the issue does not wait for a person or the tracker.
        NotAwaitingExternal = "not_awaiting_external",
        /// Ready (R19): the task is `approved` or `implementing`.
        TaskApproved = "task_approved",
        /// Ready (R19): the epic and the milestone are `approved` or `implementing`.
        PlanApproved = "plan_approved",
        /// Ready (R19): every cited specification is `approved`, `implementing` or `done`.
        SpecificationsApproved = "specifications_approved",
        /// Ready (R19): every task in `depends_on` is `done`.
        DependenciesDone = "dependencies_done",
        /// No hold (R19, I3).
        NoHold = "no_hold",
        /// Ready (R19): no checkout.
        NoCheckout = "no_checkout",
        /// Ready (R19): no other issue occupies the lane of the issue, nor its awaited lane.
        LaneFree = "lane_free",
        /// Ready (R19): the issue is in exactly one lane, its area an area of the policy.
        InOneLane = "in_one_lane",
        /// Ready (R19, R73): the entry checklist of the task is complete.
        EntryChecklistComplete = "entry_checklist_complete",
        /// Ready (R19, R74): no budget scope of the issue is exhausted.
        IssueBudgetAvailable = "issue_budget_available",
        /// The sender holds the checkout of the issue (I3).
        SenderHoldsCheckout = "sender_holds_checkout",
        /// The step requested is the current state of the issue (I3).
        StepIsCurrent = "step_is_current",
        /// No dispatch of the issue is open (I3).
        NoOpenDispatch = "no_open_dispatch",
        /// For `counter_review`, its verifier is no agent that ran `reanalysis` of the issue
        /// (R81).
        CounterReviewerIndependent = "counter_reviewer_independent",
        /// For `review`, the lens is the next lens R49 requires.
        LensExpected = "lens_expected",
        /// For `review`, the verifier ran no other executor step of the issue and is not the
        /// verifier of an earlier lens of the step (R49).
        ReviewerIndependent = "reviewer_independent",
        /// For `review`, the head of `changed_paths` equals `verified_head` (I3).
        PathsAtVerifiedHead = "paths_at_verified_head",
        /// No budget scope of the issue is exhausted, except for a dispatch of `review` covered
        /// by the verification reserve (R29).
        StepBudgetAvailable = "step_budget_available",
        /// The result of `claim` reports the branch and worktree names of the checkout (I5).
        CheckoutNamesMatch = "checkout_names_match",
        /// Every item of the cycle phase that the step leaves is checked (R69), the phase read
        /// from the map of the cycle phases.
        PhaseItemsChecked = "phase_items_checked",
        /// Every objection is ruled (R24, I7).
        ObjectionsRuled = "objections_ruled",
        /// The checklist names every cited requirement (R24, I8).
        CitedRequirementsListed = "cited_requirements_listed",
        /// `stale_head(h)` does not hold for the head `h` the result verified (I10).
        VerifiedHeadNotStale = "verified_head_not_stale",
        /// While `head_pending` is true, the head the result verified is not the recorded head
        /// (I10, Q23).
        VerifiedHeadNotPending = "verified_head_not_pending",
        /// The result reports every check of `checks` and every item of `items_due` of its
        /// dispatch (R78, R96, I10).
        ChecksReported = "checks_reported",
        /// The `verification_result` names no check that `checks` of its dispatch does not
        /// list, passing or failing (R96, I10, I11).
        ChecksExpected = "checks_expected",
        /// The `verification_result` names no item outside `items_due` of its dispatch, and each
        /// item of its kind, passing or failing (R96, I10, I11).
        VerifiedItemsDue = "verified_items_due",
        /// One vote of the lens per coverage unit (R24, I13).
        VotePerUnit = "vote_per_unit",
        /// The evidence of each verdict is produced on the head it judges (SPEC-0003 R17).
        VerdictCommitCurrent = "verdict_commit_current",
        /// The evidence of each verdict is produced on a clean working tree (SPEC-0003 R17).
        VerdictTreeClean = "verdict_tree_clean",
        /// The actor or the reviewer is a recorded approver (R14).
        ActorIsApprover = "actor_is_approver",
        /// `new_head` holds for the head observed (R37).
        NewHead = "new_head",
        /// The question is valid: context, options with cost, recommendation (SPEC-0007 R1).
        QuestionValid = "question_valid",
        /// For `decision` and `methodology_choice`, `redo_turns` is at least
        /// `limits.question_min_redo_turns` (R83).
        QuestionAboveThreshold = "question_above_threshold",
        /// For `decision` and `methodology_choice`, `agent_questions` is below
        /// `limits.questions_per_issue` (R83).
        QuestionWithinLimit = "question_within_limit",
        /// The transition of SPEC-0001 is allowed (I34).
        TransitionAllowed = "transition_allowed",
        /// Unless `moved_after_verify` holds, the head the result of `pull_request` names equals
        /// `verified_head` (I44).
        ResultHeadIsVerified = "result_head_is_verified",
        /// Each refuted item was checked by another agent and, when confirmed, the result is of a
        /// dispatch of `review` (R71, I52).
        RefutationAdmitted = "refutation_admitted",
        /// The sender is the holder of the session (S2 to S4).
        SenderHoldsSession = "sender_holds_session",
        /// The session holds a checkout (S2, S4).
        SessionHoldsCheckout = "session_holds_checkout",
        /// The session holds no checkout, since a session that holds one ends only with a
        /// hand-over (S3).
        SessionHoldsNoCheckout = "session_holds_no_checkout",
        /// The hand-over is valid (SPEC-0001 R22).
        HandoverValid = "handover_valid",
        /// The hand-over is within its budget (SPEC-0003 R12).
        HandoverWithinBudget = "handover_within_budget",
        /// The late hand-over is allowed: the lease of the session ended or its checkout of the
        /// issue was released with `held`, no other session has claimed the issue since, and no
        /// hand-over of the issue is recorded since (S5).
        LateHandoverAllowed = "late_handover_allowed",
        /// The answer to a question `repeated_failure` or `lane_overlap` is one of its options
        /// (G4).
        OptionKnown = "option_known",
        /// Subject guard (R15): the subject is valid.
        SubjectValid = "subject_valid",
        /// Subject guard (R15): every question of the council report is answered.
        QuestionsAnswered = "questions_answered",
        /// Subject guard (R15): the content carried matches the proposal of the gate.
        ProposalMatches = "proposal_matches",
        /// Subject guard (R15): the change applies to the current plan.
        ChangeApplies = "change_applies",
        /// Subject guard (R15): `required_checks_green` holds.
        ChecksGreen = "checks_green",
        /// Subject guard (R15): the proposal still differs from the recorded configuration.
        ConfigurationChanged = "configuration_changed",
    }
}

impl GuardId {
    /// The one code of the guard, a code of the table Errors (R55). An error of a code with a
    /// shape of `found` is built from its [`FoundCode`](wayloop_schemas::FoundCode) constant in
    /// [`codes`], never from this [`Code`], so that `decide` (T15) sets `found` in
    /// its shape (AC44, AC45).
    #[must_use]
    pub fn code(self) -> Code {
        match self {
            Self::DispatchCurrent => codes::DISPATCH_STALE,
            Self::ContextFresh => CONTEXT_NOT_FRESH,
            Self::ChecklistItemsAdmitted | Self::RefutationAdmitted | Self::VerifiedItemsDue => {
                CHECKLIST_ITEM_INVALID.code().clone()
            }
            Self::ItemsDueAnswered => CHECKLIST_CONFIRMATION_MISSING,
            Self::ResultSchemaValid => codes::RESULT_SCHEMA,
            Self::SessionOpen => codes::SESSION_NOT_OPEN,
            Self::NotTerminal => codes::TRANSITION_NOT_ALLOWED,
            Self::NotAwaitingExternal => codes::AWAITING_EXTERNAL,
            Self::TaskApproved => codes::TASK_NOT_APPROVED,
            Self::PlanApproved => codes::PLAN_NOT_APPROVED,
            Self::SpecificationsApproved => codes::SPECIFICATION_NOT_APPROVED,
            Self::DependenciesDone => codes::DEPENDENCY_NOT_DONE,
            Self::NoHold => codes::ISSUE_ON_HOLD,
            Self::NoCheckout => codes::CHECKOUT_HELD.code().clone(),
            Self::LaneFree => codes::LANE_BUSY.code().clone(),
            Self::InOneLane => codes::NOT_IN_LANE,
            Self::EntryChecklistComplete => ENTRY_CHECKLIST_INCOMPLETE,
            Self::IssueBudgetAvailable | Self::StepBudgetAvailable => codes::BUDGET_EXHAUSTED,
            Self::SenderHoldsCheckout
            | Self::SenderHoldsSession
            | Self::SessionHoldsCheckout
            | Self::LateHandoverAllowed => codes::CHECKOUT_NOT_HELD.code().clone(),
            Self::StepIsCurrent => codes::STEP_MISMATCH,
            Self::NoOpenDispatch => codes::DISPATCH_OPEN.code().clone(),
            Self::CounterReviewerIndependent | Self::ReviewerIndependent => {
                codes::VERIFIER_NOT_INDEPENDENT
            }
            Self::LensExpected => codes::LENS_NOT_EXPECTED,
            Self::PathsAtVerifiedHead => codes::HEAD_NOT_OBSERVED,
            Self::CheckoutNamesMatch => codes::CHECKOUT_MISMATCH,
            Self::PhaseItemsChecked => CHECKLIST_ITEMS_UNCHECKED,
            Self::ObjectionsRuled => codes::OBJECTION_UNRULED,
            Self::CitedRequirementsListed => codes::CHECKLIST_INCOMPLETE,
            Self::VerifiedHeadNotStale
            | Self::VerifiedHeadNotPending
            | Self::ResultHeadIsVerified => RESULT_HEAD_MISMATCH.code().clone(),
            Self::ChecksReported => CHECKS_INCOMPLETE,
            Self::ChecksExpected => CHECK_UNEXPECTED,
            Self::VotePerUnit => codes::VOTE_MISSING,
            Self::VerdictCommitCurrent => codes::VERDICT_COMMIT_STALE,
            Self::VerdictTreeClean => codes::VERDICT_TREE_DIRTY,
            Self::ActorIsApprover => codes::ACTOR_NOT_AUTHORISED,
            Self::NewHead => HEAD_UNCHANGED,
            Self::QuestionValid => codes::QUESTION_INVALID,
            Self::QuestionAboveThreshold => QUESTION_BELOW_THRESHOLD.code().clone(),
            Self::QuestionWithinLimit => QUESTION_LIMIT.code().clone(),
            Self::TransitionAllowed => TRANSITION_REFUSED,
            Self::SessionHoldsNoCheckout | Self::HandoverValid => HANDOVER_INPUT,
            Self::HandoverWithinBudget => codes::HANDOVER_BUDGET.code().clone(),
            Self::OptionKnown => codes::OPTION_UNKNOWN,
            Self::SubjectValid => codes::SUBJECT_INVALID,
            Self::QuestionsAnswered => codes::QUESTION_UNANSWERED,
            Self::ProposalMatches => codes::PROPOSAL_HASH_MISMATCH,
            Self::ChangeApplies => codes::PLAN_CHANGED,
            Self::ChecksGreen => codes::CHECKS_NOT_GREEN,
            Self::ConfigurationChanged => codes::CONFIGURATION_UNCHANGED,
        }
    }

    /// The named condition the guard reads, when it reads one (section Named conditions).
    #[must_use]
    pub const fn condition(self) -> Option<ConditionId> {
        match self {
            Self::NewHead => Some(ConditionId::NewHead),
            Self::VerifiedHeadNotStale => Some(ConditionId::StaleHead),
            Self::ResultHeadIsVerified => Some(ConditionId::MovedAfterVerify),
            Self::ChecksGreen => Some(ConditionId::RequiredChecksGreen),
            Self::DispatchCurrent
            | Self::ContextFresh
            | Self::ChecklistItemsAdmitted
            | Self::ItemsDueAnswered
            | Self::ResultSchemaValid
            | Self::SessionOpen
            | Self::NotTerminal
            | Self::NotAwaitingExternal
            | Self::TaskApproved
            | Self::PlanApproved
            | Self::SpecificationsApproved
            | Self::DependenciesDone
            | Self::NoHold
            | Self::NoCheckout
            | Self::LaneFree
            | Self::InOneLane
            | Self::EntryChecklistComplete
            | Self::IssueBudgetAvailable
            | Self::SenderHoldsCheckout
            | Self::StepIsCurrent
            | Self::NoOpenDispatch
            | Self::CounterReviewerIndependent
            | Self::LensExpected
            | Self::ReviewerIndependent
            | Self::PathsAtVerifiedHead
            | Self::StepBudgetAvailable
            | Self::CheckoutNamesMatch
            | Self::PhaseItemsChecked
            | Self::ObjectionsRuled
            | Self::CitedRequirementsListed
            | Self::VerifiedHeadNotPending
            | Self::ChecksReported
            | Self::ChecksExpected
            | Self::VerifiedItemsDue
            | Self::VotePerUnit
            | Self::VerdictCommitCurrent
            | Self::VerdictTreeClean
            | Self::ActorIsApprover
            | Self::QuestionValid
            | Self::QuestionAboveThreshold
            | Self::QuestionWithinLimit
            | Self::TransitionAllowed
            | Self::RefutationAdmitted
            | Self::SenderHoldsSession
            | Self::SessionHoldsCheckout
            | Self::SessionHoldsNoCheckout
            | Self::HandoverValid
            | Self::HandoverWithinBudget
            | Self::LateHandoverAllowed
            | Self::OptionKnown
            | Self::SubjectValid
            | Self::QuestionsAnswered
            | Self::ProposalMatches
            | Self::ChangeApplies
            | Self::ConfigurationChanged => None,
        }
    }
}

impl GuardId {
    /// Whether the guard holds for `issue` and `input` (R55, plan rule 4). A guard that names a
    /// step (`counter_review`, `review`) or a category holds for any other step or category. A
    /// guard that reads a named condition calls it ([`GuardId::condition`]).
    #[must_use]
    pub fn holds(self, issue: &IssueView, input: &InputView) -> bool {
        let condition = |c: ConditionId| c.holds(issue, input);
        let requests = |step: IssueStep| input.step == Some(step);
        let limited_question = || {
            input
                .question
                .is_some_and(|q| q.category.takes_redo_turns())
        };
        match self {
            Self::DispatchCurrent => input.dispatch_current,
            Self::ContextFresh => input.context_fresh,
            Self::ChecklistItemsAdmitted => checklist::items_admitted(issue, input),
            Self::ItemsDueAnswered => checklist::items_due_answered(issue, input),
            Self::ResultSchemaValid => input.schema_valid,
            Self::SessionOpen => input.session_open,
            Self::NotTerminal => !issue.state.is_terminal(),
            Self::NotAwaitingExternal => !awaiting_external(issue),
            Self::TaskApproved => issue.readiness.task_approved,
            Self::PlanApproved => issue.readiness.plan_approved,
            Self::SpecificationsApproved => issue.readiness.specifications_approved,
            Self::DependenciesDone => issue.readiness.dependencies_done,
            Self::NoHold => issue.holds.is_empty(),
            Self::NoCheckout => !issue.checked_out,
            Self::LaneFree => issue.readiness.lane_free,
            Self::InOneLane => issue.readiness.in_one_lane,
            Self::EntryChecklistComplete => issue.readiness.entry_checklist_complete,
            Self::IssueBudgetAvailable => issue.budget_available,
            Self::SenderHoldsCheckout => input.sender_holds_checkout,
            Self::StepIsCurrent => input.step.is_some() && input.step == issue.step(),
            Self::NoOpenDispatch => !issue.dispatch_open,
            Self::CounterReviewerIndependent => {
                !requests(IssueStep::CounterReview) || input.verifier_independent
            }
            Self::LensExpected => !requests(IssueStep::Review) || input.lens_expected,
            Self::ReviewerIndependent => !requests(IssueStep::Review) || input.verifier_independent,
            Self::PathsAtVerifiedHead => {
                !requests(IssueStep::Review) || paths_at_verified_head(issue)
            }
            Self::StepBudgetAvailable => {
                issue.budget_available || (requests(IssueStep::Review) && input.covered_by_reserve)
            }
            Self::CheckoutNamesMatch => input.checkout_names_match,
            Self::PhaseItemsChecked => checklist::phase_items_checked(issue, input),
            Self::ObjectionsRuled => input.objections_ruled,
            Self::CitedRequirementsListed => input.cited_requirements_listed,
            Self::VerifiedHeadNotStale => !condition(ConditionId::StaleHead),
            Self::VerifiedHeadNotPending => !issue
                .pull_request
                .as_ref()
                .is_some_and(|pr| pr.head_pending && Head::same(input.head, Some(pr.head))),
            Self::ChecksReported => input.reports_every_check,
            Self::ChecksExpected => input.names_only_dispatch_checks,
            Self::VerifiedItemsDue => input.names_only_items_due,
            Self::VotePerUnit => input.vote_per_unit,
            Self::VerdictCommitCurrent => input.verdict_commit_current,
            Self::VerdictTreeClean => input.verdict_tree_clean,
            Self::ActorIsApprover => input.actor_is_approver,
            Self::NewHead => condition(ConditionId::NewHead),
            Self::QuestionValid => input.question.is_some_and(|q| q.valid),
            Self::QuestionAboveThreshold => {
                !limited_question() || input.question.is_some_and(|q| q.redo_turns_at_threshold)
            }
            Self::QuestionWithinLimit => {
                !limited_question() || !issue.counters.agent_questions_at_limit
            }
            Self::TransitionAllowed => input.transition_allowed,
            Self::ResultHeadIsVerified => {
                condition(ConditionId::MovedAfterVerify)
                    || Head::same(input.head, issue.verified_head)
            }
            Self::RefutationAdmitted => checklist::refutations_admitted(issue, input),
            Self::SenderHoldsSession => input.sender_holds_session,
            Self::SessionHoldsCheckout => input.session_holds_checkout,
            Self::SessionHoldsNoCheckout => !input.session_holds_checkout,
            Self::HandoverValid => input.handover_valid,
            Self::HandoverWithinBudget => input.handover_within_budget,
            Self::LateHandoverAllowed => input.late_handover_allowed,
            // Only an answer chooses an option: a waiver takes the resolution of R62 (G7).
            Self::OptionKnown => {
                input.input != InputName::Answer
                    || input.question.is_none_or(|q| {
                        let options = AnswerOption::of(q.category, issue);
                        options.is_empty() || input.option.is_some_and(|o| options.contains(&o))
                    })
            }
            Self::SubjectValid => input.subject_valid,
            Self::QuestionsAnswered => input.questions_answered,
            Self::ProposalMatches => input.proposal_matches,
            Self::ChangeApplies => input.change_applies,
            Self::ChecksGreen => condition(ConditionId::RequiredChecksGreen),
            Self::ConfigurationChanged => input.configuration_changed,
        }
    }
}

/// Readiness (R19, section Ready work and lanes, the first row of its table): an issue at
/// `merge`, at `pull_request` while `pull_request_pass_completed` is set and no new head is
/// awaited after a failed check (`head_pending`), or at `review` before the changed paths at
/// `verified_head` are observed, waits for a person or the tracker, not for an agent.
fn awaiting_external(issue: &IssueView) -> bool {
    match issue.state {
        IssueState::Step(IssueStep::Merge) => true,
        IssueState::Step(IssueStep::PullRequest) => {
            issue.pull_request_pass_completed
                && !issue
                    .pull_request
                    .as_ref()
                    .is_some_and(|pr| pr.head_pending)
        }
        IssueState::Step(IssueStep::Review) => !paths_at_verified_head(issue),
        IssueState::Step(_) | IssueState::Open | IssueState::Done | IssueState::Superseded => false,
    }
}

/// The changed paths are recorded at `verified_head` (I3, R49).
fn paths_at_verified_head(issue: &IssueView) -> bool {
    Head::same(issue.changed_paths_at, issue.verified_head)
}

/// The guards of level 1 (R6): the state checks of a transition, `transition_not_allowed` and
/// `step_mismatch`, the first failure of which stops the evaluation; every other guard is of
/// level 2, and every failure of level 2 is reported in one pass.
pub const LEVEL_ONE: &[GuardId] = &[GuardId::NotTerminal, GuardId::StepIsCurrent];

/// The guards of readiness (R19), in the order of the table of section Ready work and lanes:
/// the guard "ready" of I1 and I2.
pub const READY: &[GuardId] = &[
    GuardId::NotAwaitingExternal,
    GuardId::NotTerminal,
    GuardId::TaskApproved,
    GuardId::PlanApproved,
    GuardId::SpecificationsApproved,
    GuardId::DependenciesDone,
    GuardId::NoHold,
    GuardId::NoCheckout,
    GuardId::LaneFree,
    GuardId::InOneLane,
    GuardId::EntryChecklistComplete,
    GuardId::IssueBudgetAvailable,
];

/// The guards of the removal of a hold by a person, an input of the table Holds (I32): the
/// actor is a recorded approver (R14), and an answer to a question keeps the guards of G4, its
/// option one of the options of its question. They apply to a removal by a person only, not to a
/// removal by `plan_observed` or by `limits_set`.
pub const HOLDS_TABLE: &[GuardId] = &[GuardId::ActorIsApprover, GuardId::OptionKnown];

/// The subject guards checked on approval, by gate kind: the column of the table Approval states
/// (R15), which G2 evaluates for the kind of its gate and G7 reads as its selector. A question
/// is resolved by an answer, not an approval: its guard is that of G4.
#[must_use]
pub const fn subject_guards(kind: GateKind) -> &'static [GuardId] {
    match kind {
        GateKind::Brief | GateKind::Specification => &[GuardId::SubjectValid],
        GateKind::CouncilReport => &[GuardId::QuestionsAnswered],
        GateKind::Roadmap => &[GuardId::SubjectValid, GuardId::ProposalMatches],
        GateKind::RoadmapChange => &[GuardId::ChangeApplies, GuardId::ProposalMatches],
        GateKind::Merge => &[GuardId::ChecksGreen],
        GateKind::Configuration => &[GuardId::ConfigurationChanged],
        GateKind::Question => &[GuardId::OptionKnown],
    }
}

/// A named rule of SPEC-0002 that produces a code of the table Errors outside the guards of
/// the rows (R55): a check of the input class, of the configuration or of the revision, the
/// refusal of a pair absent from the table, or a code that a row records as its effect. A rule is
/// named by its code: it has no spelling of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RuleId {
    /// The class of the input and its fields (R4).
    InputClass,
    /// A configuration without an approver (R45, R53).
    ApproversEmpty,
    /// A list of approvers with a repeated handle (R44, R53).
    ApproverDuplicate,
    /// A limit below its minimum (R53).
    LimitRange,
    /// A pair of source state and input kind absent from the table (R18).
    PairAbsent,
    /// A policy whose areas overlap (R19, section Ready work and lanes).
    AreaPathsOverlap,
    /// A list of the policy that holds one entry twice (R52; #537).
    PolicyEntryDuplicate,
    /// An override with a member its kind does not take (R52; #545).
    OverrideMemberUnexpected,
    /// A policy that skips a step other than `counter_review` (R52).
    SkipNotAllowed,
    /// A policy with a profile or waiver that R65 does not enable (R52, R65).
    WaiverNotAllowed,
    /// A policy that removes a protection of the floor (R52, R61).
    FloorNotWaivable,
    /// A policy whose two lists of overrides name one class (R52).
    OverrideConflict,
    /// A policy that keeps a lower tier of `merge` while it waives a higher one (R52).
    MergeGatesUnordered,
    /// A policy without `verify_checks` (R78, R52, R53).
    VerifyChecksEmpty,
    /// A policy whose `types` hold no type (R52, R53; #529).
    PolicyTypesEmpty,
    /// A configuration without a budget it requires (R53).
    BudgetMissing,
    /// A project name absent or not a slug (R53, section Names of a checkout).
    ProjectNameInvalid,
    /// A project step that no rule applies to (P3).
    ProjectStepNotApplicable,
    /// A reconciliation outside every milestone while no sprint is active (P12).
    NoActiveSprint,
    /// A check run or a review at a stale head, recorded by I23 (R37).
    HeadStale,
    /// An observation that changes nothing (section Input classes, I45).
    NoEffect,
    /// A command at a revision other than the current one (R41).
    RevisionStale,
    /// A result of a kind or an outcome that the step of its dispatch does not accept, recorded
    /// by I28 or I29 with `result_rejected` (R18) (#357, decided by the maintainer on
    /// 2026-12-06, review of #435).
    ResultKindMismatch,
}

/// The rows of the issue machine that record `input_ignored`, each with the rule whose code it
/// carries, as their column Recorded names it: I23 with `head_stale` (R37) and I45 with
/// `no_effect`.
pub const IGNORED_BY_ROW: [(RuleId, TransitionId); 2] = [
    (RuleId::HeadStale, TransitionId::I23),
    (RuleId::NoEffect, TransitionId::I45),
];

impl RuleId {
    /// Every rule, in the order of declaration.
    pub const ALL: &'static [Self] = &[
        Self::InputClass,
        Self::ApproversEmpty,
        Self::ApproverDuplicate,
        Self::LimitRange,
        Self::PairAbsent,
        Self::AreaPathsOverlap,
        Self::PolicyEntryDuplicate,
        Self::OverrideMemberUnexpected,
        Self::SkipNotAllowed,
        Self::WaiverNotAllowed,
        Self::FloorNotWaivable,
        Self::OverrideConflict,
        Self::MergeGatesUnordered,
        Self::VerifyChecksEmpty,
        Self::PolicyTypesEmpty,
        Self::BudgetMissing,
        Self::ProjectNameInvalid,
        Self::ProjectStepNotApplicable,
        Self::NoActiveSprint,
        Self::HeadStale,
        Self::NoEffect,
        Self::RevisionStale,
        Self::ResultKindMismatch,
    ];

    /// The one code of the rule. An error of a code with a shape of `found` is built from its
    /// [`FoundCode`](wayloop_schemas::FoundCode) constant in [`codes`], as for a
    /// guard (AC44, AC45).
    #[must_use]
    pub fn code(self) -> Code {
        match self {
            Self::InputClass => codes::INPUT_CLASS,
            Self::ApproversEmpty => codes::APPROVERS_EMPTY,
            Self::ApproverDuplicate => codes::APPROVER_DUPLICATE,
            Self::LimitRange => codes::LIMIT_RANGE.code().clone(),
            Self::PairAbsent => codes::TRANSITION_NOT_ALLOWED,
            Self::AreaPathsOverlap => codes::AREA_PATHS_OVERLAP,
            Self::PolicyEntryDuplicate => codes::POLICY_ENTRY_DUPLICATE,
            Self::OverrideMemberUnexpected => codes::POLICY_OVERRIDE_MEMBER_UNEXPECTED,
            Self::SkipNotAllowed => codes::POLICY_SKIP_NOT_ALLOWED,
            Self::WaiverNotAllowed => codes::POLICY_WAIVER_NOT_ALLOWED,
            Self::FloorNotWaivable => codes::POLICY_FLOOR_NOT_WAIVABLE,
            Self::OverrideConflict => codes::POLICY_OVERRIDE_CONFLICT,
            Self::MergeGatesUnordered => codes::POLICY_MERGE_GATES_UNORDERED,
            Self::VerifyChecksEmpty => VERIFY_CHECKS_EMPTY,
            Self::PolicyTypesEmpty => codes::POLICY_TYPES_EMPTY,
            Self::BudgetMissing => codes::BUDGET_MISSING,
            Self::ProjectNameInvalid => codes::PROJECT_NAME_INVALID,
            Self::ProjectStepNotApplicable => codes::PROJECT_STEP_NOT_APPLICABLE,
            Self::NoActiveSprint => codes::NO_ACTIVE_SPRINT,
            Self::HeadStale => codes::HEAD_STALE,
            Self::NoEffect => codes::NO_EFFECT,
            Self::RevisionStale => codes::REVISION_STALE,
            Self::ResultKindMismatch => codes::RESULT_KIND_MISMATCH,
        }
    }

    /// The code of the `input_ignored` that the row `row` records, by the rule that names it in
    /// [`IGNORED_BY_ROW`]; none for a row that records none.
    #[must_use]
    pub fn ignored_code(row: TransitionId) -> Option<Code> {
        IGNORED_BY_ROW
            .iter()
            .find(|(_, by)| *by == row)
            .map(|(rule, _)| rule.code())
    }

    /// The named condition the rule reads, when it reads one.
    #[must_use]
    pub const fn condition(self) -> Option<ConditionId> {
        match self {
            Self::HeadStale => Some(ConditionId::StaleHead),
            Self::InputClass
            | Self::ApproversEmpty
            | Self::ApproverDuplicate
            | Self::LimitRange
            | Self::PairAbsent
            | Self::AreaPathsOverlap
            | Self::PolicyEntryDuplicate
            | Self::OverrideMemberUnexpected
            | Self::SkipNotAllowed
            | Self::WaiverNotAllowed
            | Self::FloorNotWaivable
            | Self::OverrideConflict
            | Self::MergeGatesUnordered
            | Self::VerifyChecksEmpty
            | Self::PolicyTypesEmpty
            | Self::BudgetMissing
            | Self::ProjectNameInvalid
            | Self::ProjectStepNotApplicable
            | Self::NoActiveSprint
            | Self::NoEffect
            | Self::ResultKindMismatch
            | Self::RevisionStale => None,
        }
    }
}

/// A rule is written as its code: it has no spelling of its own.
impl core::fmt::Display for RuleId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.code().id())
    }
}
