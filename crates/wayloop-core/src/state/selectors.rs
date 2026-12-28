//! The selectors of the transition table (R55, plan rule 4): named conditions that choose
//! between rows of one source state and input, and never refuse, so they have no code. A
//! selector is either written "Selector:" in the column Guard of its row, or is a condition that
//! the columns From and Input name to pick the row: the presence of the pull request and of the
//! dispatch, a hold, or the head an observation names. Each is one predicate on the views of an
//! issue and of an input, [`SelectorId::holds`] (task T15); [`selects`] evaluates the clauses of
//! a row.
//!
//! The same predicates choose what a row does where its columns To and Recorded write a clause:
//! the target among those of its column To ([`Target::When`](super::transitions::Target::When)),
//! an effect (`Effect::If`) and a record (`Record::If`), each evaluated on the views before the
//! row, as the selection is (#358, review of the step of the effects, 2026-12-19; task T5).

use wayloop_schemas::IssueStep;
use wayloop_schemas::state::{EvidenceKind, GateKind, HoldReason, IssueState, QuestionCategory};

use super::checklist;
use super::conditions::{self, ConditionId};
use super::holds;
use super::profiles::{FLOOR, GateClass};
use super::transitions::{
    EVALUATED_BY_G6, GatePhase, GuardContext, InputKind, Source, Transition, TransitionId,
    counts_a_turn, row,
};
use super::view::{AnswerOption, Head, InputView, IssueView, Tally};

wayloop_schemas::closed_enum! {
    /// A selector: a named predicate without a code.
    pub enum SelectorId {
        /// The `external_id` of the observation is already recorded (R33, I0).
        ExternalIdRecorded = "external_id_recorded",
        /// The observation is not consistent with the terminal state of the issue, `done` or
        /// `superseded` (I36).
        InconsistentWithTerminalState = "inconsistent_with_terminal_state",
        /// A pull request is recorded for the issue.
        PullRequestRecorded = "pull_request_recorded",
        /// A dispatch of the issue is open.
        DispatchIsOpen = "dispatch_is_open",
        /// The issue is at `pull_request` (I39, for a check run).
        AtPullRequest = "at_pull_request",
        /// The issue holds at least one hold.
        Held = "held",
        /// `now` is not earlier than the end of the lease of the session (S6, I31)
        /// (#357, decided by the maintainer on 2026-12-06, review of #435).
        LeaseEndReached = "lease_end_reached",
        /// The branch of the pull request is the branch of the issue and its body closes the
        /// issue (SPEC-0001 R10; I15).
        PullRequestClosesIssue = "pull_request_closes_issue",
        /// The issue holds the hold `pull_request_closed`.
        HeldPullRequestClosed = "held_pull_request_closed",
        /// The reopened pull request is the one kept in `closed_pull_request` (I26).
        ReopensClosedPullRequest = "reopens_closed_pull_request",
        /// An executor step, turns at least `limits.turns_per_issue`, and not a dispatch of
        /// `review` covered by the verification reserve (R28, I4).
        TurnLimitReached = "turn_limit_reached",
        /// The task has no coverage unit (I46).
        NoCoverageUnit = "no_coverage_unit",
        /// The type of the branch of the task, its `branch_type` or `feat` when it names none,
        /// is not a type of the recorded policy (I56; section Names of a checkout; #529, decided
        /// by the maintainer on 2026-12-26).
        BranchTypeOutsidePolicy = "branch_type_outside_policy",
        /// Every check of the `verification_result` and every item that `verify` confirms passed
        /// (I10, I11; R70).
        VerificationPassed = "verification_passed",
        /// The limits of R27 are reached by the failure.
        AttemptLimitsReached = "attempt_limits_reached",
        /// The retries of the open step reached `limits.executor_retries`, or, for a dispatch of
        /// `review` of the tier `contract`, the repetition of the panel is used (R8, I28, I29).
        RetriesExhausted = "retries_exhausted",
        /// A lens of R49 has not voted yet, or the tally of R9 gives `covered` for every unit
        /// (I13).
        LensPendingOrAllCovered = "lens_pending_or_all_covered",
        /// The result is of the last lens of R49 (I14, I38).
        LastLens = "last_lens",
        /// The tally gives a unit `uncovered` (I14).
        TallyUncovered = "tally_uncovered",
        /// The tally gives no unit `uncovered` and a unit `needs_validation` (I38).
        TallyNeedsValidation = "tally_needs_validation",
        /// The head the observation names is `verified_head`.
        ObservedHeadIsVerified = "observed_head_is_verified",
        /// Outside `review`, always; at `review`, the head the observation names is
        /// `verified_head`, otherwise I43 (I41).
        ReviewAtVerifiedHead = "review_at_verified_head",
        /// The check run names the recorded head.
        ObservedAtRecordedHead = "observed_at_recorded_head",
        /// A pull request is recorded, no dispatch is open, and the check run names the recorded
        /// head: the conditions of the columns From and Input shared by I16, I17, I20, I51 and
        /// I54, and by the chaining of the row of the checks (I15, I22, I26, I44).
        CheckRunAtThePullRequest = "check_run_at_the_pull_request",
        /// The check run names a head of the pull request not in `heads` (I47).
        HeadNotInHeads = "head_not_in_heads",
        /// Not at `merge`, or at `merge` while `required_check_failed` does not hold or the run
        /// reports no failure (I42; the last, R27, decided by the maintainer on 2026-12-24).
        NoFailureAtMerge = "no_failure_at_merge",
        /// The merge gate class of the issue is a person gate: its tier at the recorded head is
        /// in the effective set (R60), a changed path is security-sensitive or a rule waiver
        /// that no recorded approver gave is used (R66), the changed paths at the recorded head
        /// are not recorded (R25), or the recorded policy lists no required check (R78).
        MergeGateKept = "merge_gate_kept",
        /// Every item of the checklist other than the `command` items of the phase `review` is
        /// confirmed or dropped (R70, R87).
        ItemsConfirmedOrDropped = "items_confirmed_or_dropped",
        /// Neither `required_checks_green` nor `required_check_failed` holds, or
        /// `verified_head_unpublished` holds, or the checks are green at `verified_head` while the
        /// `pull_request` step has not completed or the issue is checked out (I51; the last,
        /// #359, decided by the maintainer on 2026-12-19), or `required_check_failed` holds while
        /// the run reports no failure (R27, decided by the maintainer on 2026-12-24).
        ChecksUndecidedOrStepPending = "checks_undecided_or_step_pending",
        /// The check run reports a required check `failure` or `timed_out` (R27, I20): a run that
        /// reports no failure starts no attempt, since an earlier failure was counted when it
        /// arrived (decided by the maintainer on 2026-12-24).
        RunReportsAFailure = "run_reports_a_failure",
        /// The `pull_request` step has completed and the issue is not checked out: the merge gate
        /// opens only after that step (I16, I17, I54; #359, decided by the maintainer on
        /// 2026-12-19).
        PullRequestStepDone = "pull_request_step_done",
        /// The merge gate is `approved` or waived (I18).
        MergeGateApprovedOrWaived = "merge_gate_approved_or_waived",
        /// The `head_sha` of the merge equals the recorded head (I18).
        MergedAtRecordedHead = "merged_at_recorded_head",
        /// The `issue_closed` is marked as caused by the closing pull request (I35, I45).
        ClosedByPullRequest = "closed_by_pull_request",
        /// The tier computed with the changed paths of the observation is `small`, and R72
        /// allows the skip of `review` (R11, R25; section Checklists, Skips; I48).
        TierSmall = "tier_small",
        /// The result refutes at least one item (R71, I52).
        RefutesItem = "refutes_item",
        /// The status changes of the observation hold a person transition that R79 does not
        /// allow, or its paths overlap another active lane at a pair not in `accepted_overlaps`
        /// (R85, I53).
        StatusOrLaneConflict = "status_or_lane_conflict",
        /// The input carries a hand-over (S2, S3).
        HandoverCarried = "handover_carried",
        /// The approval or the answer fails the guards of G2 to G4 (G6).
        GuardsFail = "guards_fail",
        /// The approval approves its gate, decision `approve` (G2, G3, I19).
        DecisionApprove = "decision_approve",
        /// The review has the state `changes_requested` (I19).
        ChangesRequested = "changes_requested",
        /// The gate is of the kind `question` (G4).
        QuestionGate = "question_gate",
        /// The question the result raises is of a category that R83 counts in
        /// `agent_questions`, `decision` or `methodology_choice` (I27).
        QuestionCounted = "question_counted",
        /// The gate class of the subject is not in the effective set of person gates (R60) and
        /// outside the floor (R61) (G7).
        GateClassWaived = "gate_class_waived",
        /// The subject guards of the kind hold (R15), for `specification` also no open question,
        /// and for `brief` and `roadmap_change` the origin and the limit of R67 (G7).
        SubjectGuardsHold = "subject_guards_hold",
        /// For `specification`, `council_report` and `roadmap`, a `counter_review_recorded` of
        /// the subject at the content to be approved, by an agent other than its author, with no
        /// blocking finding (R82, G7).
        CounterReviewRecorded = "counter_review_recorded",
        /// For `merge`, the tier computed at the recorded head, no changed path
        /// security-sensitive, no rule waiver that no recorded approver gave (R66), and at least
        /// one required check in the recorded policy (R78) (G7).
        MergeWaivable = "merge_waivable",
        /// The resumption of R91 applies to a claim: `base_moved` is set, the issue is released
        /// without a pull request, recorded or kept in `closed_pull_request`, and it is at
        /// `build` or a later state (I2).
        ResumesFromBase = "resumes_from_base",
        /// The issue has no pull request, recorded or kept in `closed_pull_request` (R88, I4),
        /// `IssueView::without_pull_request`, with its limit on `pull_request_step_completed`.
        WithoutPullRequest = "without_pull_request",
        /// The tier of the issue skips `counter_review` (R25, I6).
        CounterReviewSkipped = "counter_review_skipped",
        /// `verify` moves the issue to `pull_request`: the changed paths are recorded at the head
        /// it verified, the tier computed with them skips `review`, by the policy or as `small`
        /// (R25, R11), and R72 allows the skip (I10).
        ReviewSkipped = "review_skipped",
        /// The issue is at `merge` (I15, I20, I26).
        AtMerge = "at_merge",
        /// The issue is at `build` or a later state (I12, the answer `retry` and the hold
        /// `stopped_by_policy` of the table Holds, R91).
        AtBuildOrLater = "at_build_or_later",
        /// The recorded policy lists at least one required check: I16 and I17 record the checklist
        /// events of the `command` items of `review`, one per required check (R70).
        RequiredChecksListed = "required_checks_listed",
        /// The checklist holds a `requirement` item of the phase `review`: I13 defines the derived
        /// items of that kind at the first row only (section Checklists, Later passes).
        ReviewRequirementsDefined = "review_requirements_defined",
        /// The checklist holds a `command` item of the phase `review`: I16 and I17 define the
        /// derived items of that kind at the first row only (section Checklists, Later passes).
        ReviewCommandsDefined = "review_commands_defined",
        /// The merge gate has an opened gate to withdraw: the issue is at `merge` and its gate is
        /// opened, pending or `approved`; not waived, which has no `gate_opened`, nor withdrawn
        /// already (I20, I22, I39; (p) of T7a, decided by the maintainer on 2026-12-23; I25, R16
        /// and R36, reading confirmed by the orchestrator on 2026-12-24).
        MergeGateToWithdraw = "merge_gate_to_withdraw",
        /// The gate the input concerns can be withdrawn: not resolved, or an approved merge gate
        /// (G5; (p) of T7a, decided by the maintainer on 2026-12-23; review of #515).
        WithdrawableGate = "withdrawable_gate",
        /// A gate of the issue is pending: the merge gate, or the question of a hold `question`
        /// (I24, I34).
        GatePending = "gate_pending",
        /// The issue is checked out (I24, I25, I34, I44 release it).
        CheckedOut = "checked_out",
        /// The `head_sha` of a `pull_request_reopened` differs from the head of the pull request
        /// kept in `closed_pull_request`: `new_head` against the restored pull request (I26).
        ReopensAtANewHead = "reopens_at_a_new_head",
        /// The issue is at `pull_request`, a pull request is recorded and no dispatch is open: the
        /// row of the checks decides it (I26).
        AtPullRequestWithoutDispatch = "at_pull_request_without_dispatch",
        /// `head_pending` of the recorded pull request is true (I44).
        HeadPending = "head_pending",
        /// The question of I46 holds the issue (I43, I48).
        NoUnitQuestionPending = "no_unit_question_pending",
        /// The hold `reconciliation_required` of the issue has the code
        /// `status_change_unapproved`, and the observation carries no unapproved status change:
        /// the head no longer holds one, so the row removes the hold (R79; I43, I48, I50).
        StatusChangeHold = "status_change_hold",
        /// The observation carries an unapproved status change and the issue is not held with
        /// `reconciliation_required`: the row enters that hold. An issue already held with it,
        /// of any code, keeps its hold and its code, and the change is only named (R79, I53;
        /// (y) and (aa) of T7a, #515, decided by the maintainer on 2026-12-28).
        StatusChangeEntersHold = "status_change_enters_hold",
        /// The pull request does not close its issue and the issue is not held with
        /// `reconciliation_required`: I15 enters that hold. An issue already held with it, of any
        /// code, keeps its hold and its code, and the pull request is only named, by the rule of
        /// `status_change_enters_hold` (SPEC-0001 R10, I15; (cc) of T7a, #515, decided by the
        /// maintainer on 2026-12-28).
        UnlinkedEntersHold = "unlinked_enters_hold",
        /// The result refutes an item checked by a step before `verify` (R71, I52).
        RefutedBeforeVerify = "refuted_before_verify",
        /// The result refutes an item checked by `build`, which counts an attempt under R26
        /// (I52).
        RefutedAtBuild = "refuted_at_build",
        /// The input answers with `rebuild`, an option that only a question `lane_overlap` offers
        /// (G4; R85; I32).
        Rebuilds = "rebuilds",
        /// The input removes the hold `reconciliation_required` with the code
        /// `status_change_unapproved`, which records the approval of the changes it names (R79;
        /// I32).
        StatusChangeApproved = "status_change_approved",
        /// The status changes of the observation hold a person transition that R79 does not
        /// allow (I53).
        StatusChangeUnapproved = "status_change_unapproved",
        /// The paths of the observation overlap another active lane, and the class of the
        /// question `lane_overlap` is a person gate: the engine asks it (R85, I53).
        LaneOverlapAsked = "lane_overlap_asked",
        /// The paths of the observation overlap another active lane, and the class of the
        /// question `lane_overlap` is waived (R85, G7, I53).
        LaneOverlapWaived = "lane_overlap_waived",
        /// The command requests a dispatch of `review`, which sets its `items_due` (R70, I3).
        ReviewRequested = "review_requested",
    }
}

impl SelectorId {
    /// The named conditions the selector reads (section Named conditions).
    #[must_use]
    pub const fn conditions(self) -> &'static [ConditionId] {
        match self {
            Self::NoFailureAtMerge => &[ConditionId::RequiredCheckFailed],
            Self::ChecksUndecidedOrStepPending => &[
                ConditionId::RequiredChecksGreen,
                ConditionId::RequiredCheckFailed,
                ConditionId::VerifiedHeadUnpublished,
                ConditionId::AtVerifiedHead,
            ],
            Self::ExternalIdRecorded
            | Self::PullRequestStepDone
            | Self::InconsistentWithTerminalState
            | Self::PullRequestRecorded
            | Self::DispatchIsOpen
            | Self::AtPullRequest
            | Self::Held
            | Self::HeldPullRequestClosed
            | Self::LeaseEndReached
            | Self::PullRequestClosesIssue
            | Self::ReopensClosedPullRequest
            | Self::TurnLimitReached
            | Self::NoCoverageUnit
            | Self::BranchTypeOutsidePolicy
            | Self::VerificationPassed
            | Self::AttemptLimitsReached
            | Self::RetriesExhausted
            | Self::LensPendingOrAllCovered
            | Self::LastLens
            | Self::TallyUncovered
            | Self::TallyNeedsValidation
            | Self::ObservedHeadIsVerified
            | Self::ReviewAtVerifiedHead
            | Self::ObservedAtRecordedHead
            | Self::CheckRunAtThePullRequest
            | Self::HeadNotInHeads
            | Self::RunReportsAFailure
            | Self::MergeGateKept
            | Self::ItemsConfirmedOrDropped
            | Self::MergeGateApprovedOrWaived
            | Self::MergedAtRecordedHead
            | Self::ClosedByPullRequest
            | Self::TierSmall
            | Self::RefutesItem
            | Self::StatusOrLaneConflict
            | Self::HandoverCarried
            | Self::GuardsFail
            | Self::DecisionApprove
            | Self::ChangesRequested
            | Self::QuestionGate
            | Self::QuestionCounted
            | Self::GateClassWaived
            | Self::SubjectGuardsHold
            | Self::CounterReviewRecorded
            | Self::MergeWaivable
            | Self::ResumesFromBase
            | Self::WithoutPullRequest
            | Self::CounterReviewSkipped
            | Self::ReviewSkipped
            | Self::AtMerge
            | Self::AtBuildOrLater
            | Self::RequiredChecksListed
            | Self::ReviewRequirementsDefined
            | Self::ReviewCommandsDefined
            | Self::MergeGateToWithdraw
            | Self::WithdrawableGate
            | Self::GatePending
            | Self::CheckedOut
            | Self::ReopensAtANewHead
            | Self::AtPullRequestWithoutDispatch
            | Self::HeadPending
            | Self::NoUnitQuestionPending
            | Self::StatusChangeHold
            | Self::StatusChangeEntersHold
            | Self::UnlinkedEntersHold
            | Self::RefutedBeforeVerify
            | Self::RefutedAtBuild
            | Self::Rebuilds
            | Self::StatusChangeApproved
            | Self::StatusChangeUnapproved
            | Self::LaneOverlapAsked
            | Self::LaneOverlapWaived
            | Self::ReviewRequested => &[],
        }
    }
}

impl SelectorId {
    /// Whether the selector holds for `issue` and `input` (R55, plan rule 4). A selector that
    /// reads a named condition calls it ([`SelectorId::conditions`]).
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per selector of the table, each a few lines"
    )]
    pub fn holds(self, issue: &IssueView, input: &InputView) -> bool {
        let condition = |c: ConditionId| c.holds(issue, input);
        let observed_at_recorded = Head::same(input.head, issue.recorded_head());
        let observed_at_verified = Head::same(input.head, issue.verified_head);
        match self {
            Self::ExternalIdRecorded => input.external_id_recorded,
            Self::InconsistentWithTerminalState => input.inconsistent_with_terminal_state,
            Self::PullRequestRecorded => issue.pull_request.is_some(),
            Self::DispatchIsOpen => issue.dispatch_open,
            Self::AtPullRequest => issue.state == IssueState::Step(IssueStep::PullRequest),
            Self::Held => !issue.holds.is_empty(),
            Self::LeaseEndReached => input.lease_end_reached,
            Self::PullRequestClosesIssue => input.closes_issue,
            Self::HeldPullRequestClosed => issue.holds.contains(&HoldReason::PullRequestClosed),
            Self::ReopensClosedPullRequest => input.reopens_closed_pull_request,
            Self::TurnLimitReached => input.step.is_some_and(|step| {
                counts_a_turn(step)
                    && issue.counters.turns_at_limit
                    && !(step == IssueStep::Review && input.covered_by_reserve)
            }),
            Self::NoCoverageUnit => issue.no_coverage_unit,
            Self::BranchTypeOutsidePolicy => issue.branch_type_outside_policy,
            Self::VerificationPassed => input.verification_passed,
            // R27: the failed attempt number at its limit, or one check failed on
            // `limits.same_failure` consecutive attempts by this failure.
            Self::AttemptLimitsReached => {
                issue.counters.attempts_at_limit || input.same_failure_at_limit
            }
            Self::RetriesExhausted => issue.counters.retries_at_limit,
            Self::LensPendingOrAllCovered => {
                !input.last_lens || input.tally == Some(Tally::Covered)
            }
            Self::LastLens => input.last_lens,
            Self::TallyUncovered => input.tally == Some(Tally::Uncovered),
            Self::TallyNeedsValidation => input.tally == Some(Tally::NeedsValidation),
            Self::ObservedHeadIsVerified => observed_at_verified,
            Self::ReviewAtVerifiedHead => {
                issue.state != IssueState::Step(IssueStep::Review) || observed_at_verified
            }
            Self::ObservedAtRecordedHead | Self::MergedAtRecordedHead => observed_at_recorded,
            Self::CheckRunAtThePullRequest => {
                issue.pull_request.is_some() && !issue.dispatch_open && observed_at_recorded
            }
            Self::HeadNotInHeads => {
                issue.pull_request.is_some() && input.head.is_some_and(|h| !issue.in_heads(h))
            }
            Self::NoFailureAtMerge => {
                issue.state != IssueState::Step(IssueStep::Merge)
                    || !condition(ConditionId::RequiredCheckFailed)
                    || !run_reports_a_failure(input)
            }
            Self::MergeGateKept => {
                !(class_waived(issue, GateClass::Merge(issue.tier)) && merge_waivable(issue))
            }
            Self::ItemsConfirmedOrDropped => checklist::confirmed_or_dropped(issue),
            Self::ChecksUndecidedOrStepPending => {
                (!condition(ConditionId::RequiredChecksGreen)
                    && !condition(ConditionId::RequiredCheckFailed))
                    || condition(ConditionId::VerifiedHeadUnpublished)
                    || (condition(ConditionId::RequiredChecksGreen)
                        && condition(ConditionId::AtVerifiedHead)
                        && !pull_request_step_done(issue))
                    || (condition(ConditionId::RequiredCheckFailed)
                        && !run_reports_a_failure(input))
            }
            Self::RunReportsAFailure => run_reports_a_failure(input),
            Self::PullRequestStepDone => pull_request_step_done(issue),
            Self::MergeGateApprovedOrWaived => issue.merge_gate_passed,
            Self::ClosedByPullRequest => input.by_pull_request,
            Self::TierSmall => input.tier_small && checklist::review_skip_allowed(issue),
            Self::RefutesItem => checklist::refutes_an_item(input),
            Self::StatusOrLaneConflict => input.status_change_unapproved || input.lane_overlap,
            Self::HandoverCarried => input.handover_carried,
            Self::GuardsFail => guards_fail(issue, input),
            Self::DecisionApprove => input.decision_approve,
            Self::ChangesRequested => input.changes_requested,
            Self::QuestionGate => input.gate.is_some_and(|g| g.kind() == GateKind::Question),
            Self::QuestionCounted => input
                .question
                .is_some_and(|q| q.category.takes_redo_turns()),
            Self::GateClassWaived => input.gate.is_some_and(|g| class_waived(issue, g)),
            Self::SubjectGuardsHold => input.gate.map(GateClass::kind).is_some_and(|kind| {
                super::guards::subject_guards(kind)
                    .iter()
                    .all(|guard| guard.holds(issue, input))
                    && (!matches!(
                        kind,
                        GateKind::Specification | GateKind::Brief | GateKind::RoadmapChange
                    ) || input.waiver_conditions_hold)
            }),
            Self::CounterReviewRecorded => input.gate.map(GateClass::kind).is_some_and(|kind| {
                !matches!(
                    kind,
                    GateKind::Specification | GateKind::CouncilReport | GateKind::Roadmap
                ) || input.counter_review_recorded
            }),
            Self::MergeWaivable => input
                .gate
                .is_some_and(|gate| gate.kind() != GateKind::Merge || merge_waivable(issue)),
            Self::ResumesFromBase => {
                issue.base_moved
                    && Self::WithoutPullRequest.holds(issue, input)
                    && at_build_or_later(issue)
            }
            Self::WithoutPullRequest => issue.without_pull_request(),
            Self::CounterReviewSkipped => issue.counter_review_skipped,
            // R25: the tier at the head that `verify` passed, from the changed paths recorded
            // there, skips `review`, by the policy or as `small`, and R72 allows it.
            Self::ReviewSkipped => {
                issue.review_skipped_by_tier
                    && Head::same(issue.changed_paths_at, input.head)
                    && checklist::review_skip_allowed(issue)
            }
            Self::AtMerge => issue.state == IssueState::Step(IssueStep::Merge),
            Self::AtBuildOrLater => at_build_or_later(issue),
            Self::RequiredChecksListed => required_checks_listed(issue),
            Self::ReviewRequirementsDefined => {
                checklist::review_items_defined(issue, EvidenceKind::Requirement)
            }
            Self::ReviewCommandsDefined => {
                checklist::review_items_defined(issue, EvidenceKind::Command)
            }
            Self::WithdrawableGate => input.gate_resolved.is_none_or(|approved| {
                approved && input.gate.is_some_and(|g| g.kind() == GateKind::Merge)
            }),
            Self::MergeGateToWithdraw => {
                issue.state == IssueState::Step(IssueStep::Merge) && issue.merge_gate_opened
            }
            Self::GatePending => {
                merge_gate_pending(issue) || issue.holds.contains(&HoldReason::Question)
            }
            Self::CheckedOut => issue.checked_out,
            Self::ReopensAtANewHead => issue.closed_pull_request.as_ref().is_some_and(|closed| {
                conditions::differs_from(input.head, Some(closed.pull_request.head))
            }),
            Self::AtPullRequestWithoutDispatch => {
                issue.state == IssueState::Step(IssueStep::PullRequest)
                    && issue.pull_request.is_some()
                    && !issue.dispatch_open
            }
            Self::HeadPending => issue
                .pull_request
                .as_ref()
                .is_some_and(|pr| pr.head_pending),
            Self::NoUnitQuestionPending => issue.no_unit_question_pending(),
            Self::StatusChangeHold => issue.status_change_hold && !input.status_change_unapproved,
            Self::StatusChangeEntersHold => {
                enters_reconciliation_hold(issue, input.status_change_unapproved)
            }
            Self::UnlinkedEntersHold => enters_reconciliation_hold(issue, !input.closes_issue),
            Self::RefutedBeforeVerify => checklist::refuted_step(issue, input)
                .is_some_and(|step| IssueState::Step(step) < IssueState::Step(IssueStep::Verify)),
            Self::RefutedAtBuild => checklist::refuted_step(issue, input) == Some(IssueStep::Build),
            Self::Rebuilds => input.option == Some(AnswerOption::Rebuild),
            Self::StatusChangeApproved => {
                issue.status_change_hold
                    && holds::removed_by(issue, input).contains(&HoldReason::ReconciliationRequired)
            }
            Self::StatusChangeUnapproved => input.status_change_unapproved,
            Self::LaneOverlapAsked => input.lane_overlap && !lane_overlap_waived(issue),
            Self::LaneOverlapWaived => input.lane_overlap && lane_overlap_waived(issue),
            Self::ReviewRequested => input.step == Some(IssueStep::Review),
        }
    }
}

/// Whether a cause of `reconciliation_required` enters that hold: the cause holds and the issue
/// is not held with it yet. A hold is keyed by its reason, so an issue already held with
/// `reconciliation_required`, of any code, enters no second hold, records no `issue_blocked` and
/// keeps the code of the hold held; the cause is only named by its `reconciliation_required`. The
/// one rule of R79 and I15 ((y) and (cc) of T7a, #515, decided by the maintainer on 2026-12-28).
fn enters_reconciliation_hold(issue: &IssueView, cause: bool) -> bool {
    cause && !issue.holds.contains(&HoldReason::ReconciliationRequired)
}

/// Whether the recorded policy lists a required check (R78).
fn required_checks_listed(issue: &IssueView) -> bool {
    !issue.checks.is_empty()
}

/// Whether the issue is at `build` or a later state: the one rule of the returns to `build` that
/// never move an issue forward (I12, the answer `retry`, R91; #359, decided by the maintainer on
/// 2026-12-19).
fn at_build_or_later(issue: &IssueView) -> bool {
    issue.state >= IssueState::Step(IssueStep::Build)
}

/// R27: the check run reports a required check failed (`failure`, `timed_out`), by the one
/// reading of a failed required check.
const fn run_reports_a_failure(input: &InputView) -> bool {
    input.run_reports_a_failure
}

/// Whether the merge gate of the issue is pending: at `merge`, opened and neither `approved` nor
/// waived; no gate after a withdrawal at `merge` (I25) is not pending (review of #515).
fn merge_gate_pending(issue: &IssueView) -> bool {
    issue.state == IssueState::Step(IssueStep::Merge)
        && issue.merge_gate_opened
        && !issue.merge_gate_passed
}

/// Whether the class of the question `lane_overlap` is waived for the issue (R85, G7).
fn lane_overlap_waived(issue: &IssueView) -> bool {
    class_waived(issue, GateClass::Question(QuestionCategory::LaneOverlap))
}

/// Whether `class` is waived for the issue: outside the floor (R61) and outside the effective
/// set of person gates of the recorded policy (R60).
fn class_waived(issue: &IssueView, class: GateClass) -> bool {
    !FLOOR.contains(&class) && !issue.person_gates.contains(&class)
}

/// The facts of the issue under which its merge gate may be waived, beside its class (R25,
/// R61, R66, R78): the changed paths at the recorded head are recorded, none is
/// security-sensitive, no rule waiver that no recorded approver gave is used, and the recorded
/// policy lists at least one required check.
fn merge_waivable(issue: &IssueView) -> bool {
    Head::same(issue.changed_paths_at, issue.recorded_head()) && !merge_in_floor(issue)
}

/// Whether the merge gate of the issue is in the floor of R61 by the facts of the issue, beside
/// its class: a security-sensitive changed path, a rule waiver that no recorded approver gave
/// (R66), or a recorded policy that lists no required check (R78). The one test of the floor of
/// a merge, which G7 reads through [`merge_waivable`] and property E6 of the explorer reads on
/// every waiver (plan rule 10).
pub(crate) fn merge_in_floor(issue: &IssueView) -> bool {
    issue.security_sensitive_change
        || issue.unapproved_rule_waiver
        || !required_checks_listed(issue)
}

/// G6: the approval or the answer fails a guard of the row of G2 to G4 that its other clauses
/// select ([`EVALUATED_BY_G6`]): the decision `approve` takes G2, `reject` G3, an answer to a
/// question G4.
fn guards_fail(issue: &IssueView, input: &InputView) -> bool {
    let source = Source::Gate(GatePhase::Pending);
    let on = InputKind::Input(input.input);
    EVALUATED_BY_G6
        .iter()
        .filter_map(|id| row(*id))
        .filter(|gate_row| selects(gate_row, source, on, issue, input))
        .any(|gate_row| {
            !gate_row
                .failing_guards(&GuardContext::of(on, input, None, None), issue, input)
                .is_empty()
        })
}

/// Whether the clauses of `row` select it for the pair `(source, on)`: the row takes that
/// source state and that input, and each clause of its column Guard marked "Selector" holds
/// (R55). A clause "not I4" holds when that row is not selected for the same pair.
#[must_use]
pub fn selects(
    candidate: &Transition,
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> bool {
    candidate.from.contains(&source)
        && candidate.takes(on)
        && candidate
            .selectors
            .iter()
            .all(|clause| clause.holds(source, on, issue, input))
}

/// One clause of the selection of a row: a selector or a named condition that holds or does
/// not, or the selection of another row that does not apply ("not I4").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Select {
    /// The selector holds.
    Is(SelectorId),
    /// The selector does not hold.
    Not(SelectorId),
    /// The named condition holds.
    When(ConditionId),
    /// The named condition does not hold.
    Unless(ConditionId),
    /// The other row is not selected.
    NotRow(TransitionId),
    /// The clauses apply to one input of the row only.
    ForInput(InputKind, &'static [Select]),
    /// Every clause holds.
    All(&'static [Select]),
    /// At least one clause holds.
    Any(&'static [Select]),
}

/// Whether the `pull_request` step of the issue has completed and the issue is not checked
/// out (I44 sets `pull_request_pass_completed` and releases the checkout).
fn pull_request_step_done(issue: &IssueView) -> bool {
    issue.pull_request_pass_completed && !issue.checked_out
}

impl Select {
    /// The named condition the clause reads, when it reads one.
    #[must_use]
    pub const fn condition(self) -> Option<ConditionId> {
        match self {
            Self::When(condition) | Self::Unless(condition) => Some(condition),
            Self::Is(_)
            | Self::Not(_)
            | Self::NotRow(_)
            | Self::ForInput(..)
            | Self::All(_)
            | Self::Any(_) => None,
        }
    }
}

impl Select {
    /// Whether the clause holds for the pair `(source, on)`, `issue` and `input`: a clause of
    /// one input holds for any other input.
    #[must_use]
    pub fn holds(
        self,
        source: Source,
        on: InputKind,
        issue: &IssueView,
        input: &InputView,
    ) -> bool {
        match self {
            Self::Is(selector) => selector.holds(issue, input),
            Self::Not(selector) => !selector.holds(issue, input),
            Self::When(condition) => condition.holds(issue, input),
            Self::Unless(condition) => !condition.holds(issue, input),
            Self::NotRow(id) => {
                !row(id).is_some_and(|other| selects(other, source, on, issue, input))
            }
            Self::ForInput(only, clauses) => {
                only != on
                    || clauses
                        .iter()
                        .all(|clause| clause.holds(source, on, issue, input))
            }
            Self::All(clauses) => clauses
                .iter()
                .all(|clause| clause.holds(source, on, issue, input)),
            Self::Any(clauses) => clauses
                .iter()
                .any(|clause| clause.holds(source, on, issue, input)),
        }
    }
}
