//! The views on which every selector, guard and named condition is evaluated (SPEC-0002 plan
//! rule 10; plan, Signatures): [`IssueView`], what one issue holds, and [`InputView`], what one
//! input carries. The explorer of the table (T16) and `decide` (T6a to T7c) read the same views,
//! so that one predicate serves both (plan rule 4).
//!
//! A view holds what the predicates read and nothing else. Heads are abstract: a [`Head`] names
//! a commit by the order in which the projection first meets it, since the named conditions only
//! compare heads and test whether one is in `heads` (plan rule 10, Model). A fact that compares
//! concrete values, such as an approver, a current dispatch or an independent verifier, is
//! computed by the projection once and read here as a boolean (plan, Signatures); the projection
//! of the state comes with T5 and that of an input with T6a.

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{
    CyclePhase, EvidenceKind, HoldReason, IssueState, QuestionCategory, RiskTier,
};
/// The state of an item of a checklist and the question a gate holds an issue with, contract
/// types of `wayloop-schemas` read by the views (#528, decided by the maintainer on 2026-12-26).
pub use wayloop_schemas::state::{HeldQuestion, ItemState};

use super::profiles::GateClass;

/// A head of the pull request of an issue: a commit, named by the order in which the projection
/// first meets it. Two heads are equal exactly when they name one commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Head(pub u32);

impl Head {
    /// Whether `a` names a head and it is `b`: the one comparison of two heads that the
    /// predicates make, so that two absent heads are never equal.
    #[must_use]
    pub fn same(a: Option<Self>, b: Option<Self>) -> bool {
        a.is_some() && a == b
    }
}

/// An agent `(executor, holder)`, named by the order in which the projection first meets it. Two
/// agents are equal exactly when both their executor and their holder are equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Agent(pub u32);

wayloop_schemas::closed_enum! {
    /// The option an answer chooses for a question that has fixed options (table Questions; the
    /// effects of table Holds): `retry` or `stop` for `repeated_failure`, `proceed`, `rebuild` or
    /// `wait` for `lane_overlap` (R85).
    pub enum AnswerOption {
        /// `attempt` set to 1, `failures` reset, the issue to `build`.
        Retry = "retry",
        /// The hold replaced with `stopped_by_person`.
        Stop = "stop",
        /// The paths and the lane of the question added to `accepted_overlaps`; no target.
        Proceed = "proceed",
        /// An attempt counted under R26, the issue to `build`, or I12 at the limits of R27.
        Rebuild = "rebuild",
        /// `awaited_lane` set, while the issue has no pull request; no target.
        Wait = "wait",
    }
}

impl AnswerOption {
    /// The options of a question of `category` asked of `issue` (table Holds, G4): `retry` and
    /// `stop` for `repeated_failure`; `proceed`, `rebuild` at `build` or a later state (#359,
    /// decided by the maintainer on 2026-12-19) and `wait` while the issue has no pull request
    /// for `lane_overlap` (R85); none for a category answered with free text.
    #[must_use]
    pub fn of(category: QuestionCategory, issue: &IssueView) -> Vec<Self> {
        match category {
            QuestionCategory::RepeatedFailure => vec![Self::Retry, Self::Stop],
            QuestionCategory::LaneOverlap => {
                let mut options = vec![Self::Proceed];
                if issue.state >= IssueState::Step(IssueStep::Build) {
                    options.push(Self::Rebuild);
                }
                if issue.without_pull_request() {
                    options.push(Self::Wait);
                }
                options
            }
            QuestionCategory::Decision
            | QuestionCategory::IrreversibleAction
            | QuestionCategory::SecuritySensitiveAction
            | QuestionCategory::OutsideWorktree
            | QuestionCategory::BrokenPlan
            | QuestionCategory::MethodologyChoice
            | QuestionCategory::NeedsValidation
            | QuestionCategory::InvalidTrackerBlock => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AnswerOption, ClosedPullRequest, IssueView, PullRequestView};
    use wayloop_schemas::IssueStep;
    use wayloop_schemas::state::{HoldReason, IssueState, QuestionCategory};

    #[test]
    fn the_options_a_waiver_reads_are_spelt_as_the_waived_resolutions() {
        // The contract of `gate_waived` reads the resolution of a waived `lane_overlap` from the
        // options of its question, which these options write (Q5 of #515, decided by the
        // maintainer on 2026-12-24): the two spellings stay one.
        use wayloop_schemas::state::WaivedResolution;
        assert_eq!(AnswerOption::Rebuild.id(), WaivedResolution::Rebuild.id());
        assert_eq!(AnswerOption::Wait.id(), WaivedResolution::Wait.id());
    }

    #[test]
    fn wait_is_not_an_option_while_a_closed_pull_request_is_kept() {
        // Found by task T16b (#514, 2026-12-23): R85 offers `wait` only while the issue has no
        // pull request, recorded or kept in `closed_pull_request`; the options read only the
        // pull request recorded, so `wait` was offered while the hold `pull_request_closed`
        // kept one.
        let mut issue = IssueView {
            state: IssueState::Step(IssueStep::Build),
            ..IssueView::default()
        };
        issue.holds.insert(HoldReason::PullRequestClosed);
        issue.closed_pull_request = Some(ClosedPullRequest {
            pull_request: PullRequestView::opened_at(super::Head(1)),
            checks: Vec::new(),
        });
        let options = AnswerOption::of(QuestionCategory::LaneOverlap, &issue);
        assert_eq!(options, [AnswerOption::Proceed, AnswerOption::Rebuild]);
        issue.closed_pull_request = None;
        let options = AnswerOption::of(QuestionCategory::LaneOverlap, &issue);
        assert!(options.contains(&AnswerOption::Wait));
    }
}

/// An item of the checklist of an issue, as the predicates read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ItemView {
    /// The cycle phase it belongs to (R68).
    pub phase: CyclePhase,
    /// The evidence it requires.
    pub kind: EvidenceKind,
    /// Its state.
    pub state: ItemState,
    /// The agent that checked it, while it is checked or confirmed; absent for an item that the
    /// engine checked.
    pub checked_by: Option<Agent>,
    /// The step whose result last checked it, which a refutation returns the issue to (R71,
    /// I52); kept when the item is reopened, and absent for an item never checked.
    pub checked_at: Option<IssueStep>,
}

/// The conclusions of the required checks at one head: for each required check of the recorded
/// policy, in its order, its conclusion, absent when no run reported it.
pub type Conclusions = Vec<Option<CheckConclusion>>;

/// The pull request of an issue.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PullRequestView {
    /// The recorded head.
    pub head: Head,
    /// The heads that a row recorded as the recorded head, as a set: the named conditions read
    /// only whether a head is in it (plan rule 10, Model). It holds `head` (invariant 10).
    pub heads: BTreeSet<Head>,
    /// `head_pending`: a failed required check asks for a new head (I20, Q23).
    pub head_pending: bool,
    /// `seen_checks`: for each head of `heads` other than the recorded head, the conclusions that
    /// `checks` held when it was last the recorded head, with the runs at it applied since (I23;
    /// section Machines and state, final check 5).
    pub seen_checks: BTreeMap<Head, Conclusions>,
}

impl PullRequestView {
    /// A pull request opened at `head`: `heads` holds that head only, no head pending, no
    /// conclusion seen at another head.
    #[must_use]
    pub fn opened_at(head: Head) -> Self {
        Self {
            head,
            heads: BTreeSet::from([head]),
            head_pending: false,
            seen_checks: BTreeMap::new(),
        }
    }
}

/// The pull request that I25 cleared, kept in `closed_pull_request` so that I26 restores it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClosedPullRequest {
    /// The pull request with its head, `heads`, `head_pending` and `seen_checks`.
    pub pull_request: PullRequestView,
    /// `checks` at its head.
    pub checks: Conclusions,
}

/// The facts of readiness (R19) that the plan and the lanes give, each a comparison of the
/// projection.
#[expect(
    clippy::struct_excessive_bools,
    reason = "a view is a set of facts, each one boolean read by one guard"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Readiness {
    /// The task is `approved` or `implementing`.
    pub task_approved: bool,
    /// The epic and the milestone are `approved` or `implementing`.
    pub plan_approved: bool,
    /// Every cited specification is `approved`, `implementing` or `done`.
    pub specifications_approved: bool,
    /// Every task of `depends_on` is `done`.
    pub dependencies_done: bool,
    /// No other issue occupies the lane of the issue, nor its awaited lane.
    pub lane_free: bool,
    /// The issue is in exactly one lane, its area an area of the recorded policy.
    pub in_one_lane: bool,
    /// The entry checklist of the task is complete (R73).
    pub entry_checklist_complete: bool,
}

#[cfg(test)]
impl Readiness {
    /// Every fact of readiness holds.
    pub const READY: Self = Self {
        task_approved: true,
        plan_approved: true,
        specifications_approved: true,
        dependencies_done: true,
        lane_free: true,
        in_one_lane: true,
        entry_checklist_complete: true,
    };
}

/// Where the counters of an issue stand against their limits: each below its limit or at it
/// (plan rule 10, Model).
#[expect(
    clippy::struct_excessive_bools,
    reason = "a view is a set of facts, each one boolean read by one selector or guard"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Counters {
    /// `turns` is at least `limits.turns_per_issue` (R28).
    pub turns_at_limit: bool,
    /// A failure now reaches the limits of R27.
    pub attempts_at_limit: bool,
    /// `retries` is at least `limits.executor_retries`, or, for a dispatch of `review` of the
    /// tier `contract`, the repetition of the panel is used (R8).
    pub retries_at_limit: bool,
    /// `agent_questions` is at least `limits.questions_per_issue` (R83).
    pub agent_questions_at_limit: bool,
    /// The dispatches of `review` of the current pass reach the verification reserve
    /// (`review_reserve`; section Limits and budgets, Units).
    pub review_reserve_at_limit: bool,
}

/// The view of one issue: what the selectors, guards and named conditions read of its state
/// (plan rule 10, Model).
#[expect(
    clippy::struct_excessive_bools,
    reason = "a view is a set of facts, each one boolean read by a predicate"
)]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct IssueView {
    /// `issue_state`.
    pub state: IssueState,
    /// The issue is checked out.
    pub checked_out: bool,
    /// A dispatch of the issue is open.
    pub dispatch_open: bool,
    /// The reasons of its holds.
    pub holds: BTreeSet<HoldReason>,
    /// The pull request, when one is recorded.
    pub pull_request: Option<PullRequestView>,
    /// `verified_head`.
    pub verified_head: Option<Head>,
    /// The head at which the changed paths are recorded, when they are.
    pub changed_paths_at: Option<Head>,
    /// For each required check of the recorded policy, in its order, its conclusion in `checks`
    /// at the recorded head, absent when no run reported it; empty when the policy lists no
    /// required check.
    pub checks: Conclusions,
    /// `pending_checks`: for each head of the pull request not yet observed, the conclusions of
    /// the runs recorded at it (I47).
    pub pending_checks: BTreeMap<Head, Conclusions>,
    /// `closed_pull_request` (I25, I26; invariant 9).
    pub closed_pull_request: Option<ClosedPullRequest>,
    /// `pull_request_pass_completed`.
    pub pull_request_pass_completed: bool,
    /// The checklist, in the order of the identifiers of its items.
    pub items: Vec<ItemView>,
    /// `items_due` of the open dispatch of `review`: positions in `items` (R70).
    pub items_due: BTreeSet<usize>,
    /// The effective set of person gates of the recorded policy (R60), computed once by
    /// [`effective_set`](super::profiles::effective_set).
    pub person_gates: BTreeSet<GateClass>,
    /// The tier computed at the recorded head (R25), which the merge waiver reads.
    pub tier: RiskTier,
    /// The tier of the issue, computed with the changed paths recorded, when any, skips
    /// `review`: it is `small` (R11, R25; the policy skips `review` for no tier, Q11). With
    /// the changed paths at `verified_head`, it is the tier of R25 for the skip of `review`: the
    /// selector that reads it (`review_skipped`) requires the paths at the head its result
    /// names, so the fact itself does not depend on whether paths are recorded, and recording
    /// paths that leave the tier as it is leaves it as it is (I50).
    pub review_skipped_by_tier: bool,
    /// A changed path at the recorded head matches a security-sensitive path of the recorded
    /// policy (R66).
    pub security_sensitive_change: bool,
    /// The pull request at the recorded head uses a rule waiver that no recorded approver gave
    /// (R66).
    pub unapproved_rule_waiver: bool,
    /// The merge gate of the issue is `approved` or waived.
    pub merge_gate_passed: bool,
    /// The merge gate of the issue is opened, pending or `approved`, and keeps the reference that
    /// a withdrawal names ([`MergeGate::opened`](super::model::MergeGate::opened)): none for a
    /// waived gate or no gate, as after a withdrawal at `merge` (I25).
    pub merge_gate_opened: bool,
    /// The merge gate of the issue is waived (I17), so that no `gate_withdrawn` names it ((p) of
    /// T7a, decided by the maintainer on 2026-12-23); it implies `merge_gate_passed`.
    pub merge_gate_waived: bool,
    /// The task has no coverage unit (I46).
    pub no_coverage_unit: bool,
    /// The type of the branch of the task, its `branch_type` or `feat`, is not a type of the
    /// recorded policy, so that its first claim derives no branch (I56; section Names of a
    /// checkout; #529).
    pub branch_type_outside_policy: bool,
    /// The questions that hold the issue, each once: the hold `question` is held exactly while
    /// one remains.
    pub questions: BTreeSet<HeldQuestion>,
    /// `no_unit_acknowledged`: an approver answered the question of I46 (R49).
    pub no_unit_acknowledged: bool,
    /// The hold `reconciliation_required` has the code `status_change_unapproved` (R79).
    pub status_change_hold: bool,
    /// `base_moved`: the default branch moved in the lane of the issue since its release without
    /// a pull request (R91).
    pub base_moved: bool,
    /// `awaited_lane` is set (R85, the answer `wait`).
    pub awaited_lane: bool,
    /// The tier of the issue skips `counter_review` (R25, I6).
    pub counter_review_skipped: bool,
    /// The counters against their limits.
    pub counters: Counters,
    /// No budget scope of the issue is exhausted (R29, R74).
    pub budget_available: bool,
    /// The facts of readiness from the plan and the lanes.
    pub readiness: Readiness,
}

#[cfg(test)]
impl Default for IssueView {
    /// An issue at `open`, planned and ready, with no pull request, no checklist and no hold,
    /// under the profile `supervised` without overrides.
    fn default() -> Self {
        Self {
            state: IssueState::Open,
            checked_out: false,
            dispatch_open: false,
            holds: BTreeSet::new(),
            pull_request: None,
            verified_head: None,
            changed_paths_at: None,
            checks: Vec::new(),
            pending_checks: BTreeMap::new(),
            closed_pull_request: None,
            pull_request_pass_completed: false,
            items: Vec::new(),
            items_due: BTreeSet::new(),
            person_gates: super::profiles::effective_set(
                wayloop_schemas::state::AutonomyProfile::Supervised,
                &[],
                &[],
            ),
            tier: RiskTier::Substantial,
            review_skipped_by_tier: false,
            security_sensitive_change: false,
            unapproved_rule_waiver: false,
            merge_gate_passed: false,
            merge_gate_opened: false,
            merge_gate_waived: false,
            no_coverage_unit: false,
            branch_type_outside_policy: false,
            questions: BTreeSet::new(),
            no_unit_acknowledged: false,
            status_change_hold: false,
            base_moved: false,
            awaited_lane: false,
            counter_review_skipped: false,
            counters: Counters::default(),
            budget_available: true,
            readiness: Readiness::READY,
        }
    }
}

impl IssueView {
    /// The recorded head, when a pull request is recorded.
    #[must_use]
    pub fn recorded_head(&self) -> Option<Head> {
        self.pull_request.as_ref().map(|pr| pr.head)
    }

    /// Whether `head` is in `heads`.
    #[must_use]
    pub fn in_heads(&self, head: Head) -> bool {
        self.pull_request
            .as_ref()
            .is_some_and(|pr| pr.heads.contains(&head))
    }

    /// Whether the issue has no pull request, recorded or kept in `closed_pull_request` (R85,
    /// R88): the one test that the selector `without_pull_request` and the option `wait` read.
    /// Limit: `pull_request_step_completed`, which R85 and R88 also read, is not a fact of the
    /// view yet. It differs from this test once the hold `pull_request_closed` of an issue whose
    /// step `pull_request` completed is removed, which clears `closed_pull_request`: the test then
    /// holds while R85 and R88 say the issue has a pull request. T16c (#516) adds the fact to the
    /// view and reads it here.
    #[must_use]
    pub const fn without_pull_request(&self) -> bool {
        self.pull_request.is_none() && self.closed_pull_request.is_none()
    }

    /// Whether the question of I46 holds the issue.
    #[must_use]
    pub fn no_unit_question_pending(&self) -> bool {
        self.questions.contains(&HeldQuestion::NoCoverageUnit)
    }

    /// The step of the current state, when it is a step.
    #[must_use]
    pub const fn step(&self) -> Option<IssueStep> {
        match self.state {
            IssueState::Step(step) => Some(step),
            IssueState::Open | IssueState::Done | IssueState::Superseded => None,
        }
    }
}

/// What a result does to an item of the checklist (R69 to R71).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Answer {
    /// Checks it, with the evidence of its kind.
    Check,
    /// Confirms it.
    Confirm,
    /// Refutes it.
    Refute,
}

/// An item that a result declares (R68).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Declared {
    /// Its cycle phase.
    pub phase: CyclePhase,
    /// Its evidence kind.
    pub kind: EvidenceKind,
    /// The task or the policy admits its target (R68).
    pub target_admitted: bool,
    /// The result checks it in the same result.
    pub checked: bool,
}

/// The checklist part of a result (section Issue transitions, the checklist events).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChecklistPart {
    /// The items it declares, in order.
    pub declared: Vec<Declared>,
    /// What it does to the items already declared: positions in [`IssueView::items`].
    pub answers: Vec<(usize, Answer)>,
    /// An entry has a form that the rules of section Checklists refuse and that the facts above
    /// do not hold: evidence of a form other than that of the kind of its item, or declared
    /// items that would bring the items agents declared above `ISSUE_ITEMS_MAX` (R92).
    pub malformed: bool,
}

/// A question raised by an agent (I27) or opened by the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuestionView {
    /// Its category.
    pub category: QuestionCategory,
    /// It has its context, its options with their cost and its recommendation (SPEC-0007 R1).
    pub valid: bool,
    /// `redo_turns` is at least `limits.question_min_redo_turns` (R83).
    pub redo_turns_at_threshold: bool,
}

/// What the tally of R9 gives, read after the vote of a lens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tally {
    /// Every unit `covered`.
    Covered,
    /// No unit `uncovered` and a unit `needs_validation`.
    NeedsValidation,
    /// A unit `uncovered`.
    Uncovered,
}

/// The view of one input: what the selectors, guards and named conditions read of it (plan
/// rule 10). Every fact is false, or absent, unless the input carries it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "a view is a set of facts, each one boolean read by a predicate"
)]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct InputView {
    /// The input of the table Inputs.
    pub input: InputName,
    /// The `external_id` of an observation is already recorded (R33).
    pub external_id_recorded: bool,
    /// The head the input names: the head an observation reports, the head a result verified
    /// or named.
    pub head: Option<Head>,
    /// For a check run, for each required check of the recorded policy, in its order, the
    /// conclusion the run reports for it, absent when it does not report it.
    pub run: Vec<Option<CheckConclusion>>,
    /// The check run reports a required check `failure` or `timed_out` (R27, I20; decided by the
    /// maintainer on 2026-12-24): read from `run` when it is set ([`InputView::set_run`]), and a
    /// fact of its own in the model of the explorer, which varies `checks` after the run instead
    /// of the run (plan rule 10).
    pub run_reports_a_failure: bool,
    /// The step a command requests, or the step of the dispatch of a result.
    pub step: Option<IssueStep>,
    /// The agent of a result.
    pub agent: Option<Agent>,
    /// The checklist part of a result.
    pub checklist: ChecklistPart,
    /// The question a result raises, or a gate asks.
    pub question: Option<QuestionView>,
    /// The class of the gate the input concerns; its kind is [`GateClass::kind`].
    pub gate: Option<GateClass>,
    /// The resolution of the gate the input concerns, once resolved: `true` approved, `false`
    /// rejected or answered (G2 to G4); none while it is not resolved. G5 withdraws a resolved
    /// gate only when it is an approved merge gate (review of #515).
    pub gate_resolved: Option<bool>,
    /// The result cites the open dispatch of its issue (R21).
    pub dispatch_current: bool,
    /// The context a result names is its dispatch (R84).
    pub context_fresh: bool,
    /// The result is valid against the schema of its step (R23).
    pub schema_valid: bool,
    /// Every check of the `verification_result` and every item that `verify` confirms passed.
    pub verification_passed: bool,
    /// The `verification_result` reports every check of `checks` and every item of `items_due`
    /// of its dispatch (R78, R96).
    pub reports_every_check: bool,
    /// The `verification_result` names no check that `checks` of its dispatch does not list
    /// (R96).
    pub names_only_dispatch_checks: bool,
    /// The `verification_result` names no item outside `items_due` of its dispatch, and each
    /// item of its kind (R96).
    pub names_only_items_due: bool,
    /// The failure of the input leaves one check failed on `limits.same_failure` consecutive
    /// attempts (R27): the other limit of R27 besides the attempt number, which depends on the
    /// checks the input reports. The model of the explorer folds both limits into its dimension
    /// of the attempts.
    pub same_failure_at_limit: bool,
    /// The result of `claim` reports the branch and the worktree of the checkout (I5).
    pub checkout_names_match: bool,
    /// Every objection of a result of `counter_review` is ruled (R24).
    pub objections_ruled: bool,
    /// The checklist names every cited requirement (R24).
    pub cited_requirements_listed: bool,
    /// One vote of the lens per coverage unit (R24).
    pub vote_per_unit: bool,
    /// The evidence of each verdict is produced on the head it judges (SPEC-0003 R17).
    pub verdict_commit_current: bool,
    /// The evidence of each verdict is produced on a clean working tree (SPEC-0003 R17).
    pub verdict_tree_clean: bool,
    /// The result is of the last lens of R49.
    pub last_lens: bool,
    /// The tally after the vote, for a result of a lens.
    pub tally: Option<Tally>,
    /// The session of a claim is open.
    pub session_open: bool,
    /// The sender holds the checkout of the issue.
    pub sender_holds_checkout: bool,
    /// The verifier of a request of `counter_review` or `review` is independent as R81 or R49
    /// requires.
    pub verifier_independent: bool,
    /// The lens of a request of `review` is the next lens R49 requires.
    pub lens_expected: bool,
    /// A dispatch of `review` is covered by the verification reserve (R29).
    pub covered_by_reserve: bool,
    /// The actor or the reviewer is a recorded approver (R14).
    pub actor_is_approver: bool,
    /// The transition of SPEC-0001 is allowed (I34).
    pub transition_allowed: bool,
    /// The sender is the holder of the session.
    pub sender_holds_session: bool,
    /// The session holds a checkout.
    pub session_holds_checkout: bool,
    /// The input carries a hand-over.
    pub handover_carried: bool,
    /// The hand-over is valid (SPEC-0001 R22).
    pub handover_valid: bool,
    /// The hand-over is within its budget (SPEC-0003 R12).
    pub handover_within_budget: bool,
    /// The late hand-over is allowed (S5).
    pub late_handover_allowed: bool,
    /// `now` is not earlier than the end of the lease of the session.
    pub lease_end_reached: bool,
    /// The observation is not consistent with the terminal state of the issue (I36).
    pub inconsistent_with_terminal_state: bool,
    /// The pull request is on the branch of the issue and its body closes it (SPEC-0001 R10).
    pub closes_issue: bool,
    /// The reopened pull request is the one kept in `closed_pull_request` (I26).
    pub reopens_closed_pull_request: bool,
    /// The `issue_closed` is caused by the closing pull request (I35, I45).
    pub by_pull_request: bool,
    /// The tier computed with the changed paths of the observation is `small` (I48).
    pub tier_small: bool,
    /// The status changes of the observation hold a person transition that R79 does not
    /// allow (I53).
    pub status_change_unapproved: bool,
    /// The paths of the observation overlap another active lane at a pair of lane and path not
    /// in `accepted_overlaps` (R85, I53). Both facts may hold, each with its hold (#358,
    /// decided by the maintainer on 2026-12-18).
    pub lane_overlap: bool,
    /// The reason of the hold that an input of the table Holds names (I32): the reason an
    /// `unblock_requested` names, the hold of the question an `answer` resolves; absent when it
    /// names none.
    pub hold: Option<HoldReason>,
    /// The approval approves its gate.
    pub decision_approve: bool,
    /// The review has the state `changes_requested`.
    pub changes_requested: bool,
    /// The option an answer chooses, for a question with fixed options.
    pub option: Option<AnswerOption>,
    /// The subject of the gate is valid (R15).
    pub subject_valid: bool,
    /// Every question of the council report is answered (R15).
    pub questions_answered: bool,
    /// The content carried matches the proposal of the gate (R15).
    pub proposal_matches: bool,
    /// The change of the roadmap applies to the current plan (R15).
    pub change_applies: bool,
    /// The proposal still differs from the recorded configuration (R15).
    pub configuration_changed: bool,
    /// For `specification`, no question is open, and for `brief` and `roadmap_change`, the
    /// origin and the limit of R67 hold (G7).
    pub waiver_conditions_hold: bool,
    /// For `specification`, `council_report` and `roadmap`, a `counter_review_recorded` of its
    /// subject at the content to be approved, by an agent other than its author, with no
    /// blocking finding (R82).
    pub counter_review_recorded: bool,
}

impl InputView {
    /// An input of `input` that carries nothing yet: every fact false or absent.
    #[must_use]
    pub const fn new(input: InputName) -> Self {
        Self {
            input,
            external_id_recorded: false,
            head: None,
            run: Vec::new(),
            run_reports_a_failure: false,
            step: None,
            agent: None,
            checklist: ChecklistPart {
                declared: Vec::new(),
                answers: Vec::new(),
                malformed: false,
            },
            question: None,
            gate: None,
            gate_resolved: None,
            dispatch_current: false,
            context_fresh: false,
            schema_valid: false,
            verification_passed: false,
            reports_every_check: false,
            names_only_dispatch_checks: false,
            names_only_items_due: false,
            same_failure_at_limit: false,
            checkout_names_match: false,
            objections_ruled: false,
            cited_requirements_listed: false,
            vote_per_unit: false,
            verdict_commit_current: false,
            verdict_tree_clean: false,
            last_lens: false,
            tally: None,
            session_open: false,
            sender_holds_checkout: false,
            verifier_independent: false,
            lens_expected: false,
            covered_by_reserve: false,
            actor_is_approver: false,
            transition_allowed: false,
            sender_holds_session: false,
            session_holds_checkout: false,
            handover_carried: false,
            handover_valid: false,
            handover_within_budget: false,
            late_handover_allowed: false,
            lease_end_reached: false,
            inconsistent_with_terminal_state: false,
            closes_issue: false,
            reopens_closed_pull_request: false,
            by_pull_request: false,
            tier_small: false,
            status_change_unapproved: false,
            lane_overlap: false,
            hold: None,
            decision_approve: false,
            changes_requested: false,
            option: None,
            subject_valid: false,
            questions_answered: false,
            proposal_matches: false,
            change_applies: false,
            configuration_changed: false,
            waiver_conditions_hold: false,
            counter_review_recorded: false,
        }
    }

    /// Sets the run of a check run and the fact that it reports a failure, from the one reading
    /// of a failed required check (`conditions::fails`).
    pub fn set_run(&mut self, run: Vec<Option<CheckConclusion>>) {
        self.run_reports_a_failure = run.iter().flatten().any(|c| super::conditions::fails(*c));
        self.run = run;
    }

    /// Whether the input is a check run at `head`.
    #[must_use]
    pub fn is_check_run_at(&self, head: Head) -> bool {
        self.input == InputName::PullRequestChecksCompleted && Head::same(self.head, Some(head))
    }
}

/// The projection of the state of an issue to its view (plan rule 10; task T5): the facts of the
/// cycle that the state holds in the form of the view are copied, and the facts that compare
/// concrete values (the conclusions of the required checks, the tier, the gates, the limits, the
/// plan and the lanes) are computed once here. The projection reads the state and changes
/// nothing.
impl super::model::State {
    /// The view of the issue `number`, when the state knows it.
    #[must_use]
    pub fn view(&self, number: wayloop_schemas::value::IssueNumber) -> Option<IssueView> {
        projection::view(self, number)
    }
}

/// The statuses of an artifact that is approved and not yet done (R19): of a task, an epic and a
/// milestone that readiness accepts.
pub(crate) const APPROVED: [wayloop_schemas::validate::Status; 2] = [
    wayloop_schemas::validate::Status::Approved,
    wayloop_schemas::validate::Status::Implementing,
];
/// The statuses of a cited specification that readiness accepts (R19).
pub(crate) const SPECIFIED: [wayloop_schemas::validate::Status; 3] = [
    wayloop_schemas::validate::Status::Approved,
    wayloop_schemas::validate::Status::Implementing,
    wayloop_schemas::validate::Status::Done,
];
/// The status of a dependency that readiness accepts (R19).
pub(crate) const DONE: [wayloop_schemas::validate::Status; 1] =
    [wayloop_schemas::validate::Status::Done];

/// The order of the lenses of `review` (R49).
pub(crate) const LENS_ORDER: [wayloop_schemas::event::values::Lens; 3] = [
    wayloop_schemas::event::values::Lens::Presence,
    wayloop_schemas::event::values::Lens::Behaviour,
    wayloop_schemas::event::values::Lens::Proof,
];

/// The lens of the one verifier of `review` of the tiers `substantial` and `small` (R11, R72):
/// `proof`, the last lens of the order.
const ONE_VERIFIER: &[wayloop_schemas::event::values::Lens] =
    LENS_ORDER.split_at(LENS_ORDER.len() - 1).1;

/// The lenses of `review` that R8 and R11 dispatch for `tier`, in the order of R49 (section Review
/// by risk tier): the panel of the three lenses for `contract`, the lens `proof` alone for
/// `substantial`, and for `small` the same as `substantial`, since `review` runs for `small` only
/// when R72 prevents its skip, and then as for `substantial`.
#[must_use]
pub(crate) const fn lenses(tier: RiskTier) -> &'static [wayloop_schemas::event::values::Lens] {
    match tier {
        RiskTier::Contract => &LENS_ORDER,
        RiskTier::Substantial | RiskTier::Small => ONE_VERIFIER,
    }
}

/// The lens that R49 expects of the next dispatch of `review` of an issue of `tier` after
/// `dispatched` lenses of the step; none once every lens of the tier is dispatched.
#[must_use]
pub(crate) fn expected_lens(
    tier: RiskTier,
    dispatched: usize,
) -> Option<wayloop_schemas::event::values::Lens> {
    lenses(tier).get(dispatched).copied()
}

/// The verification reserve of an issue of `tier`, in dispatches of `review` of one pass with its
/// retries (section Limits and budgets, Units): `lenses(tier) x (1 + limits.executor_retries)`
/// for `substantial`, and for `small`, which runs `review` only while R72 prevents its skip and
/// then reserves as `substantial`; `lenses(contract) + 1`, the repetition of the panel replacing
/// the retries (R8, Q12).
#[must_use]
pub(crate) fn review_reserve(tier: RiskTier, executor_retries: u64) -> u64 {
    let lenses = u64::try_from(lenses(tier).len()).unwrap_or(u64::MAX);
    match tier {
        RiskTier::Contract => lenses.saturating_add(1),
        RiskTier::Substantial | RiskTier::Small => {
            lenses.saturating_mul(executor_retries.saturating_add(1))
        }
    }
}

/// Whether a request of `requested` is a dispatch of `review` covered by the verification
/// reserve (R28, R29; section Limits and budgets, Units): the issue is at `review`, which it
/// reaches only after `build`, and the dispatches of the current pass have not reached the
/// reserve. The one rule, which the projection of an input and the explorer read.
#[must_use]
pub(crate) fn covered_by_reserve(
    requested: Option<IssueStep>,
    state: IssueState,
    reserve_at_limit: bool,
) -> bool {
    requested == Some(IssueStep::Review)
        && state == IssueState::Step(IssueStep::Review)
        && !reserve_at_limit
}

/// The executor steps of an issue other than `review`, whose agents may not verify a lens of it
/// (R49).
const OTHER_EXECUTOR_STEPS: [IssueStep; 4] = [
    IssueStep::Reanalysis,
    IssueStep::CounterReview,
    IssueStep::Checklist,
    IssueStep::Build,
];

/// The projection of an input to its view (plan rule 10; task T6a): the facts of the input that
/// the predicates of the rows I0 to I4 read, each computed here once from the input and the
/// state. `issue` is the issue of the input in `state`.
#[must_use]
pub fn project_input(
    state: &super::model::State,
    input: &super::decide::Input,
    issue: &super::model::Issue,
) -> InputView {
    let reading = super::report::Reading::of(state, input, issue);
    let verdict = input
        .result
        .as_ref()
        .and_then(|r| r.body.verification())
        .and_then(|result| super::verification::verdict(issue, result));
    project_input_with(state, input, issue, reading.as_ref(), verdict.as_ref())
}

/// [`project_input`] with the reading of a step report and the verdict of a verification already
/// built: `decide` builds them once and passes them to the errors of a rejection and to the
/// events of its row as well.
pub(crate) fn project_input_with(
    state: &super::model::State,
    input: &super::decide::Input,
    issue: &super::model::Issue,
    reading: Option<&super::report::Reading<'_>>,
    verdict: Option<&super::verification::Verdict>,
) -> InputView {
    let request = &input.request;
    let mut out = InputView::new(input.name);
    out.external_id_recorded = input
        .external_id
        .as_ref()
        .is_some_and(|id| state.external_ids.contains(id));
    out.step = request.step;
    out.session_open = input
        .session
        .as_ref()
        .and_then(|s| state.sessions.get(s))
        .is_some_and(|s| s.open);
    out.sender_holds_checkout = issue
        .stage
        .checkout()
        .is_some_and(|c| c.session.is_some() && c.session == input.session);
    let agent = request
        .verifier
        .as_ref()
        .and_then(|v| state.agent_index.get(v).copied());
    out.agent = agent;
    let ran = |step: IssueStep| {
        agent.is_some_and(|a| issue.ran.get(&step).is_some_and(|set| set.contains(&a)))
    };
    out.verifier_independent = request.verifier.is_some()
        && match request.step {
            Some(IssueStep::CounterReview) => !ran(IssueStep::Reanalysis),
            Some(IssueStep::Review) => {
                !OTHER_EXECUTOR_STEPS.iter().any(|s| ran(*s))
                    && !agent.is_some_and(|a| issue.verifiers.contains(&a))
            }
            Some(_) | None => true,
        };
    // R49: the next lens that R8 and R11 dispatch for the tier of the issue, one lens per verifier
    // dispatched in the current review step.
    let tier = input.issue.map(|n| tiers(state, n, issue).1);
    out.lens_expected = request.lens.is_some()
        && tier.and_then(|t| expected_lens(t, issue.lenses_completed)) == request.lens;
    // R28, R29, section Limits and budgets, Units: the dispatches of `review` of one pass, within
    // the reserve of the tier.
    out.covered_by_reserve = tier.is_some_and(|t| {
        covered_by_reserve(
            request.step,
            issue.state(),
            reserve_at_limit(state, issue, t),
        )
    });
    super::results::project(state, input, issue, (reading, verdict), &mut out);
    super::pull_request::project(state, input, issue, &mut out);
    out
}

/// The coverage of a task (R24, R97): its coverage units, the requirements it cites, and those
/// of them that have a planned unit, each as its text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Coverage {
    /// The planned units `<spec>/R<k>/AC<k>` of the requirements the task cites.
    pub units: BTreeSet<String>,
    /// The requirements `<spec>/R<k>` the task cites.
    pub requirements: BTreeSet<String>,
    /// The requirements among them that have a planned unit.
    pub with_units: BTreeSet<String>,
}

impl Coverage {
    /// The cited requirements without acceptance criteria, and so without a coverage unit, in
    /// code point order (R24).
    pub fn bare(&self) -> impl Iterator<Item = &String> {
        self.requirements.difference(&self.with_units)
    }
}

pub(super) use projection::{
    coverage, entry_checklist_missing, lane_occupied, lanes, occupies_lane, reserve_at_limit,
    skips_review, tier_with, tiers, view_of,
};

/// The computations of the projection.
mod projection {
    use std::collections::{BTreeMap, BTreeSet};

    use wayloop_schemas::IssueStep;
    use wayloop_schemas::event::machine::{BudgetKind, PlanItem, PolicyRules};
    use wayloop_schemas::event::values::SortedSet;
    use wayloop_schemas::state::{HoldReason, IssueState, ReconciliationCode, RiskTier};
    use wayloop_schemas::validate::Status;
    use wayloop_schemas::value::{IssueNumber, ProjectPath, ScopeId, ToolName};

    use super::super::model::{Checks, Issue, MergeGate, PullRequest, State};
    use super::super::profiles::effective_set;
    use super::{
        ClosedPullRequest, Conclusions, Counters, Head, HeldQuestion, IssueView, PullRequestView,
        Readiness,
    };

    use super::{APPROVED, DONE, SPECIFIED};

    /// The view of the issue `number` of `state`.
    pub(super) fn view(state: &State, number: IssueNumber) -> Option<IssueView> {
        Some(view_of(state, number, state.issues.get(&number)?))
    }

    /// The view of `issue`, the issue `number` of `state`, or an issue the state does not know.
    pub(in super::super) fn view_of(
        state: &State,
        number: IssueNumber,
        issue: &Issue,
    ) -> IssueView {
        let required = state.required_checks();
        let conclusions = |checks: &Checks| conclusions(&required, checks);
        let rules = state.policy.as_ref().map(|p| &p.rules);
        let task = state
            .plan
            .tasks
            .get(&number)
            .and_then(|id| state.plan.items.get(id));
        let (area_tier, tier) = tiers(state, number, issue);
        // R25: `small` skips `counter_review`, and so does a tier for which the policy lists
        // it, the only step a policy may skip (Q11).
        let skips_counter_review = |tier: RiskTier| {
            tier == RiskTier::Small
                || rules.is_some_and(|r| {
                    r.skips
                        .items()
                        .iter()
                        .any(|s| s.tier == tier && s.steps.contains(&IssueStep::CounterReview))
                })
        };
        let questions: BTreeSet<HeldQuestion> = issue
            .holds
            .keys()
            .filter(|(reason, _)| *reason == HoldReason::Question)
            .filter_map(|(_, gate)| gate.as_ref().and_then(|g| state.question_of(g)))
            .collect();
        IssueView {
            state: issue.state(),
            checked_out: issue.stage.checkout().is_some(),
            dispatch_open: issue.stage.dispatch().is_some(),
            holds: issue.holds.keys().map(|(reason, _)| *reason).collect(),
            pull_request: issue
                .pull_request
                .as_ref()
                .map(|pr| pull_request(pr, &conclusions)),
            verified_head: issue.verified_head,
            changed_paths_at: issue.changed_paths.as_ref().map(|c| c.head),
            checks: conclusions(&issue.checks),
            pending_checks: by_head(&issue.pending_checks, &conclusions),
            closed_pull_request: issue.closed_pull_request.as_ref().map(|closed| {
                ClosedPullRequest {
                    pull_request: pull_request(&closed.pull_request, &conclusions),
                    checks: conclusions(&closed.checks),
                }
            }),
            pull_request_pass_completed: issue.pull_request_pass_completed,
            items: issue.items.clone(),
            items_due: issue.items_due.clone(),
            person_gates: rules.map_or_else(BTreeSet::new, |r| {
                effective_set(
                    r.autonomy_profile,
                    r.waived_gates.items(),
                    r.kept_gates.items(),
                )
            }),
            tier,
            review_skipped_by_tier: skips_review(tier),
            security_sensitive_change: security_sensitive(rules, issue),
            // shortcut: no event records waiver labels, revisit with SPEC-0021 R13.
            unapproved_rule_waiver: false,
            merge_gate_passed: issue.merge_gate.passed(),
            merge_gate_opened: issue.merge_gate.opened().is_some(),
            merge_gate_waived: issue.merge_gate == MergeGate::Waived,
            no_coverage_unit: task.is_some_and(|t| !has_coverage_unit(state, t)),
            branch_type_outside_policy: branch_type_outside_policy(rules, task),
            questions,
            no_unit_acknowledged: issue.no_unit_acknowledged,
            status_change_hold: issue
                .holds
                .values()
                .any(|h| h.code == Some(ReconciliationCode::StatusChangeUnapproved)),
            base_moved: issue.base_moved,
            awaited_lane: issue.awaited_lane.is_some(),
            counter_review_skipped: skips_counter_review(area_tier),
            counters: counters(state, issue, tier),
            budget_available: budget_available(state, task),
            readiness: readiness(state, number, task),
        }
    }

    /// The conclusion of each required check, in the order of the policy, in `checks`.
    fn conclusions(required: &[ToolName], checks: &Checks) -> Conclusions {
        required
            .iter()
            .map(|name| checks.get(name).copied())
            .collect()
    }

    /// The conclusions of each head of `by_head`, in the form of the view.
    fn by_head(
        by_head: &BTreeMap<Head, Checks>,
        conclusions: &impl Fn(&Checks) -> Conclusions,
    ) -> BTreeMap<Head, Conclusions> {
        by_head
            .iter()
            .map(|(head, checks)| (*head, conclusions(checks)))
            .collect()
    }

    /// The pull request in the form of the view, `heads` as a set (plan rule 10, Model).
    fn pull_request(
        pr: &PullRequest,
        conclusions: &impl Fn(&Checks) -> Conclusions,
    ) -> PullRequestView {
        PullRequestView {
            head: pr.head,
            heads: pr.heads.members().clone(),
            head_pending: pr.head_pending,
            seen_checks: by_head(&pr.seen_checks, conclusions),
        }
    }

    /// The tier of the area of the task of the issue `number` and the tier of the issue (section
    /// Risk tier), computed here once for the view of the issue and for the projection of an input.
    pub(in super::super) fn tiers(
        state: &State,
        number: IssueNumber,
        issue: &Issue,
    ) -> (RiskTier, RiskTier) {
        let area = area_of(state, number);
        let recorded = issue.changed_paths.iter().flat_map(|c| &c.paths);
        (area, changed_tier(rules_of(state), recorded, area))
    }

    /// Whether `tier` skips `review` (R11, R25): it is `small`. `review` follows the tier for
    /// every tier and the policy may skip only `counter_review` (Q11, decided by the maintainer
    /// on 2026-11-22), so no skip of the policy is read here. The one rule that the fact
    /// `review_skipped_by_tier` of an issue (I10) and the tier of the paths of an observation
    /// (I48) read; R72 is read by their selectors.
    pub(in super::super) fn skips_review(tier: RiskTier) -> bool {
        tier == RiskTier::Small
    }

    /// The tier of the issue `number` computed with the changed paths `paths` (R11, R25): the
    /// paths of an observation, before they are recorded (I48). The one rule of [`tiers`].
    pub(in super::super) fn tier_with(
        state: &State,
        number: IssueNumber,
        paths: &[ProjectPath],
    ) -> RiskTier {
        changed_tier(rules_of(state), paths, area_of(state, number))
    }

    /// The rules of the recorded policy.
    fn rules_of(state: &State) -> Option<&PolicyRules> {
        state.policy.as_ref().map(|p| &p.rules)
    }

    /// The tier of the area of the task of the issue `number` ([`area_tier`]).
    fn area_of(state: &State, number: IssueNumber) -> RiskTier {
        let task = state
            .plan
            .tasks
            .get(&number)
            .and_then(|id| state.plan.items.get(id));
        area_tier(rules_of(state), task)
    }

    /// The tier of the area of the task in the recorded policy; the highest tier while the area
    /// is not known, so that no gate is waived on a tier the policy does not give (the issue is
    /// not ready meanwhile, R73).
    fn area_tier(rules: Option<&PolicyRules>, task: Option<&PlanItem>) -> RiskTier {
        let area = task.and_then(|t| t.area.as_ref());
        rules
            .zip(area)
            .and_then(|(r, area)| r.areas.items().iter().find(|a| a.name == *area))
            .map_or(RiskTier::Contract, |a| a.tier)
    }

    /// The tier of an issue (section Risk tier): the highest of the tier of its area and the
    /// tiers of the changed paths `paths` at the head they are observed at, as `path_tiers` maps
    /// them, each pattern a prefix in M1 (section Ready work and lanes).
    fn changed_tier<'p>(
        rules: Option<&PolicyRules>,
        paths: impl IntoIterator<Item = &'p ProjectPath>,
        area: RiskTier,
    ) -> RiskTier {
        let Some(rules) = rules else {
            return area;
        };
        paths
            .into_iter()
            .flat_map(|path| {
                rules
                    .path_tiers
                    .iter()
                    .filter(|t| path.as_str().starts_with(t.pattern.as_str()))
                    .map(|t| t.tier)
            })
            .fold(area, Ord::max)
    }

    /// R66: a changed path at the recorded head matches a security-sensitive path of the
    /// recorded policy, a prefix in M1.
    fn security_sensitive(rules: Option<&PolicyRules>, issue: &Issue) -> bool {
        let (Some(rules), Some(changed)) = (rules, issue.changed_paths.as_ref()) else {
            return false;
        };
        let at_recorded = issue.pull_request.as_ref().map(|pr| pr.head) == Some(changed.head);
        at_recorded
            && changed.paths.iter().any(|path| {
                rules
                    .security_sensitive_paths
                    .items()
                    .iter()
                    .any(|prefix| path.as_str().starts_with(prefix.as_str()))
            })
    }

    /// I56: the type of the branch of the task, its `branch_type` or `feat` when it names none,
    /// is not a type of the recorded policy (section Names of a checkout; #529, decided by the
    /// maintainer on 2026-12-25 and 2026-12-26). An issue with no task or no recorded policy is
    /// refused at its claim, so it is not outside. The types are sorted, so the lookup is a
    /// binary search.
    fn branch_type_outside_policy(rules: Option<&PolicyRules>, task: Option<&PlanItem>) -> bool {
        let (Some(rules), Some(task)) = (rules, task) else {
            return false;
        };
        let kind = super::super::decide::branch_type_of(task);
        rules
            .types
            .items()
            .binary_search_by(|t| t.as_str().cmp(kind))
            .is_err()
    }

    /// Whether a coverage unit of a requirement the task cites is planned (I46, R73).
    fn has_coverage_unit(state: &State, task: &PlanItem) -> bool {
        !coverage(state, task).units.is_empty()
    }

    /// The coverage of `task` (R24, R97, I46, R73): the planned units `<spec>/R<k>/AC<k>` of
    /// the requirements it cites, every unit of a cited specification that names no
    /// requirement; the requirements `<spec>/R<k>` it cites, and those of the units of a
    /// specification cited whole; and among them those without a planned unit, the
    /// requirements without acceptance criteria. Linear in the units of the cited
    /// specifications: each unit is read once.
    pub(in super::super) fn coverage(state: &State, task: &PlanItem) -> super::Coverage {
        let mut out = super::Coverage::default();
        for cited in task.specification.iter().flatten() {
            let spec = cited.spec.as_str();
            let explicit: BTreeSet<String> = cited
                .requirements
                .iter()
                .map(|r| crate::schema::format::requirement_ref(spec, r.as_str()))
                .collect();
            let planned = state.plan.units.get(&cited.spec);
            for unit in planned.into_iter().flat_map(SortedSet::items) {
                let requirement = unit.requirement();
                if explicit.is_empty() || explicit.contains(requirement) {
                    out.units.insert(unit.as_str().to_owned());
                    out.requirements.insert(requirement.to_owned());
                    out.with_units.insert(requirement.to_owned());
                }
            }
            out.requirements.extend(explicit);
        }
        out
    }

    /// Where the counters of the issue stand against the recorded limits; at their limit while
    /// no limit is recorded. `attempts_at_limit` reads the failed attempt number of R27; the
    /// consecutive failures of a check depend on the checks an input reports, which the
    /// projection of the input compares (T6a).
    fn counters(state: &State, issue: &Issue, tier: RiskTier) -> Counters {
        let Some(limits) = state.settings.as_ref().map(|s| &s.limits) else {
            return Counters {
                turns_at_limit: true,
                attempts_at_limit: true,
                retries_at_limit: true,
                agent_questions_at_limit: true,
                review_reserve_at_limit: true,
            };
        };
        Counters {
            turns_at_limit: issue.turns >= limits.turns_per_issue.get().get(),
            attempts_at_limit: issue.attempt >= limits.attempts.get().get(),
            retries_at_limit: issue.retries >= limits.executor_retries.get(),
            agent_questions_at_limit: issue.agent_questions >= limits.questions_per_issue.get(),
            review_reserve_at_limit: reserve_at_limit(state, issue, tier),
        }
    }

    /// Whether the dispatches of `review` of the current pass of `issue`, of `tier`, reach the
    /// verification reserve under the recorded limits; at it while no limit is recorded.
    pub(in super::super) fn reserve_at_limit(state: &State, issue: &Issue, tier: RiskTier) -> bool {
        state.settings.as_ref().is_none_or(|s| {
            issue.review_dispatches >= super::review_reserve(tier, s.limits.executor_retries.get())
        })
    }

    /// No budget scope of the issue is exhausted: its own, its sprint and its milestone (R29,
    /// R74).
    fn budget_available(state: &State, task: Option<&PlanItem>) -> bool {
        let exhausted =
            |kind: BudgetKind, id: &str| state.exhausted.contains(&(kind, ScopeId::new(id)));
        let own = task.is_some_and(|t| exhausted(BudgetKind::Issue, t.id.as_str()));
        let sprint = state
            .plan
            .sprint
            .as_ref()
            .is_some_and(|s| exhausted(BudgetKind::Sprint, s.id.as_str()));
        let milestone = task
            .and_then(|t| t.milestone.as_ref())
            .is_some_and(|m| exhausted(BudgetKind::Milestone, m.as_str()));
        !(own || sprint || milestone)
    }

    /// Whether the artifact `id` of the plan has one of `statuses`.
    fn status_in(state: &State, id: &str, statuses: &[Status]) -> bool {
        state
            .plan
            .items
            .get(id)
            .is_some_and(|item| statuses.contains(&item.status))
    }

    /// The facts of readiness of the issue from the plan, the lanes of the sprint and the
    /// recorded policy (table Readiness, R19, R73).
    fn readiness(state: &State, number: IssueNumber, task: Option<&PlanItem>) -> Readiness {
        let Some(task) = task else {
            return Readiness {
                task_approved: false,
                plan_approved: false,
                specifications_approved: false,
                dependencies_done: false,
                lane_free: false,
                in_one_lane: false,
                entry_checklist_complete: false,
            };
        };
        let epic = task
            .epic
            .as_ref()
            .map(wayloop_schemas::value::EpicId::as_str);
        let milestone = task
            .milestone
            .as_ref()
            .map(wayloop_schemas::value::MilestoneId::as_str);
        let specifications_approved = task
            .specification
            .iter()
            .flatten()
            .all(|cited| status_in(state, cited.spec.as_str(), &SPECIFIED));
        let all = lanes(state);
        let lanes: Vec<_> = all
            .iter()
            .filter(|lane| lane.issues.contains(&number))
            .collect();
        let area_known = state
            .policy
            .as_ref()
            .zip(task.area.as_ref())
            .is_some_and(|(p, area)| p.rules.areas.items().iter().any(|a| a.name == *area));
        let free = |lane: &wayloop_schemas::event::machine::Lane| {
            !lane_occupied(state, lane, Some(number))
        };
        // R85: the lane an answer `wait` awaits is free too.
        let awaited = state
            .issues
            .get(&number)
            .and_then(|i| i.awaited_lane.as_ref());
        let awaited_free =
            awaited.is_none_or(|name| all.iter().filter(|lane| lane.name == *name).all(free));
        // An issue in no lane is reported by `not_in_lane` alone, never as busy.
        let lane_free = lanes.iter().all(|lane| free(lane)) && awaited_free;
        Readiness {
            task_approved: APPROVED.contains(&task.status),
            plan_approved: epic.is_none_or(|e| status_in(state, e, &APPROVED))
                && milestone.is_none_or(|m| status_in(state, m, &APPROVED)),
            specifications_approved,
            dependencies_done: task
                .depends_on
                .iter()
                .flatten()
                .all(|d| status_in(state, d.as_str(), &DONE)),
            lane_free,
            in_one_lane: lanes.len() == 1 && area_known,
            entry_checklist_complete: entry_checklist_missing(state, task).is_empty(),
        }
    }

    /// The members of the entry checklist of `task` that are missing (R73), in the order of
    /// the code `entry_checklist_incomplete`: `requirements` when the task cites no requirement,
    /// `coverage_planned` when no coverage unit of a cited requirement is planned, `depends_on`
    /// when the task declares no dependencies. The approval of the cited specifications and the
    /// area are reported by their own conditions (R73).
    pub(in super::super) fn entry_checklist_missing(
        state: &State,
        task: &PlanItem,
    ) -> Vec<&'static str> {
        let cites = task
            .specification
            .iter()
            .flatten()
            .any(|cited| !cited.requirements.is_empty());
        let mut missing = Vec::new();
        if !cites {
            missing.push("requirements");
        }
        if !has_coverage_unit(state, task) {
            missing.push("coverage_planned");
        }
        if task.depends_on.is_none() {
            missing.push("depends_on");
        }
        missing
    }

    /// The lanes of the plan (section Ready work and lanes): the lanes of the active sprint, or,
    /// with no active sprint, one lane per area of the recorded policy, named after the area,
    /// with its paths and the issues whose task names it (Q5, decided by the maintainer on
    /// 2026-11-17), so that an issue is ready without a sprint. The one source of the lanes that
    /// readiness, R85, R89 and invariant 5 read.
    pub(in super::super) fn lanes(state: &State) -> Vec<wayloop_schemas::event::machine::Lane> {
        if let Some(sprint) = &state.plan.sprint {
            return sprint.lanes.clone();
        }
        let Some(policy) = state.policy.as_ref() else {
            return Vec::new();
        };
        policy
            .rules
            .areas
            .items()
            .iter()
            .map(|area| wayloop_schemas::event::machine::Lane {
                name: ToolName::new(area.name.as_str()),
                paths: area.paths.clone(),
                issues: state
                    .plan
                    .tasks
                    .iter()
                    .filter(|(_, id)| {
                        state
                            .plan
                            .items
                            .get(*id)
                            .is_some_and(|t| t.area.as_ref() == Some(&area.name))
                    })
                    .map(|(n, _)| *n)
                    .collect(),
            })
            .collect()
    }

    /// Whether an issue of `lane` other than `except` occupies it (section Ready work and lanes):
    /// the one test of an occupied lane, which readiness and R89 read.
    pub(in super::super) fn lane_occupied(
        state: &State,
        lane: &wayloop_schemas::event::machine::Lane,
        except: Option<IssueNumber>,
    ) -> bool {
        lane.issues
            .iter()
            .filter(|other| Some(**other) != except)
            .any(|other| state.issues.get(other).is_some_and(occupies_lane))
    }

    /// Whether `issue` occupies its lane (section Ready work and lanes): in a state from `claim`
    /// to `merge`, while it is checked out, while a pull request of it is recorded or kept, or
    /// once `pull_request_step_completed` is true, unless `lane_yielded` is set (R89).
    pub(in super::super) fn occupies_lane(issue: &Issue) -> bool {
        let active = matches!(issue.state(), IssueState::Step(_));
        active
            && !issue.lane_yielded
            && (issue.stage.checkout().is_some()
                || issue.pull_request.is_some()
                || issue.closed_pull_request.is_some()
                || issue.pull_request_step_completed)
    }
}
