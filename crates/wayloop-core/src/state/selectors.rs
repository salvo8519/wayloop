//! The selectors of the transition table (R55, plan rule 4): named conditions that choose
//! between rows of one source state and input, and never refuse, so they have no code. A
//! selector is either written "Selector:" in the column Guard of its row, or is a condition that
//! the columns From and Input name to pick the row: the presence of the pull request and of the
//! dispatch, a hold, or the head an observation names. The predicates come with task T15.

use super::conditions::ConditionId;
use super::transitions::{InputKind, TransitionId};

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
        /// Not at `merge`, or at `merge` while `required_check_failed` does not hold (I42).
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
        /// `verified_head_unpublished` holds (I51).
        ChecksUndecidedOrUnpublished = "checks_undecided_or_unpublished",
        /// The merge gate is `approved` or waived (I18).
        MergeGateApprovedOrWaived = "merge_gate_approved_or_waived",
        /// The `head_sha` of the merge equals the recorded head (I18).
        MergedAtRecordedHead = "merged_at_recorded_head",
        /// The `issue_closed` is marked as caused by the closing pull request (I35, I45).
        ClosedByPullRequest = "closed_by_pull_request",
        /// The tier computed with the changed paths is `small` (R11, R25, I48).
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
    }
}

impl SelectorId {
    /// The named conditions the selector reads (section Named conditions).
    #[must_use]
    pub const fn conditions(self) -> &'static [ConditionId] {
        match self {
            Self::NoFailureAtMerge => &[ConditionId::RequiredCheckFailed],
            Self::ChecksUndecidedOrUnpublished => &[
                ConditionId::RequiredChecksGreen,
                ConditionId::RequiredCheckFailed,
                ConditionId::VerifiedHeadUnpublished,
            ],
            Self::ExternalIdRecorded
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
            | Self::GateClassWaived
            | Self::SubjectGuardsHold
            | Self::CounterReviewRecorded
            | Self::MergeWaivable => &[],
        }
    }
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
}

impl Select {
    /// The named condition the clause reads, when it reads one.
    #[must_use]
    pub const fn condition(self) -> Option<ConditionId> {
        match self {
            Self::When(condition) | Self::Unless(condition) => Some(condition),
            Self::Is(_) | Self::Not(_) | Self::NotRow(_) | Self::ForInput(..) => None,
        }
    }
}
