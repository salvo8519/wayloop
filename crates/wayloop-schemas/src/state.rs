//! The contract enums of the state machine of SPEC-0002 that reach a contract (ADR 0030 G1):
//! the enums of the plan of SPEC-0002, section Contracts, in the events and, later, in the
//! outputs of `wayloop next` and `wayloop status` (SPEC-0004).
//!
//! Two of them are built from others, so that no value is written twice (counter-review item 66
//! of SPEC-0002):
//!
//! - [`IssueState`] is the state of the issue cycle: `open`, then the steps of [`IssueStep`] in
//!   order, then the terminal `done` and `superseded`. The values, the order and the meanings of
//!   the steps come from [`IssueStep::ALL`].
//! - [`StopReason`] holds each value of [`QuestionCategory`], each value of [`HoldReason`] other
//!   than `question`, and its own values, [`OwnStopReason`] (SPEC-0002, Stop reasons).

use crate::IssueStep;

pub mod document;

/// The rest of a closed enum built from other enums, from its `ALL`, `id()` and `meaning()`
/// written by hand and the doc macro `$doc` of its schema: `IDS`, the spellings in the order of
/// `ALL`; what every closed enum has ([`__ident_common!`](crate::__ident_common!)); and, as for a
/// [`contract_enum!`](crate::contract_enum!), `Serialize` as its spelling, `Deserialize` that
/// refuses any other text, and the schema of its documented values.
macro_rules! composed_enum {
    ($name:ident, $count:expr, $doc:expr) => {
        impl $name {
            /// The spelling of every value, in the order of [`ALL`](Self::ALL).
            #[expect(
                clippy::indexing_slicing,
                reason = "evaluated when compiled: an index out of bounds does not compile"
            )]
            const IDS: [&'static str; $count] = {
                let mut ids = [""; $count];
                let mut i = 0;
                while i < $count {
                    ids[i] = Self::ALL[i].id();
                    i += 1;
                }
                ids
            };
        }

        crate::__ident_common!($name, &$name::IDS);
        crate::__serialize_id!($name);
        crate::__deserialize_id!($name, &$name::IDS);
        crate::__json_schema!(
            $name,
            crate::ident::enum_schema($doc, &$name::ALL.map(|value| (value.id(), value.meaning())))
        );
    };
}

/// The meaning of `open`, a state of [`IssueState`] that is not a step (SPEC-0002, Issue cycle).
macro_rules! open_meaning {
    () => {
        "Planned, never claimed."
    };
}

/// The meaning of `done`, a state of [`IssueState`] that is not a step.
macro_rules! done_meaning {
    () => {
        "Closing pull request merged; terminal."
    };
}

/// The meaning of `superseded`, a state of [`IssueState`] that is not a step.
macro_rules! superseded_meaning {
    () => {
        "Task superseded; terminal."
    };
}

/// The number of values of [`IssueState`]: the steps and the three other states.
const ISSUE_STATE_COUNT: usize = IssueStep::ALL.len() + 3;

/// The doc comment of [`IssueState`], the description of its schema.
macro_rules! issue_state_doc {
    () => {
        "The state of the issue cycle of one issue, `issue_state` (SPEC-0002, Issue cycle): \
         `open`, then each step of the cycle in order, from `claim` to `merge`, then the terminal \
         `done` or `superseded`. It is not the status of the task artifact; `blocked` is not a \
         value, since an issue is blocked while its set of holds is not empty."
    };
}

#[doc = issue_state_doc!()]
///
/// Ordered as the cycle: `open` first, the steps in the order of [`IssueStep`], then `done` and
/// `superseded`. It serialises as its identifier, the identifier of the step for a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IssueState {
    #[doc = open_meaning!()]
    Open,
    /// At a step of the cycle, from `claim` to `merge`.
    Step(IssueStep),
    #[doc = done_meaning!()]
    Done,
    #[doc = superseded_meaning!()]
    Superseded,
}

impl IssueState {
    /// Every value, in the order of the cycle.
    #[expect(
        clippy::indexing_slicing,
        reason = "evaluated when compiled: an index out of bounds does not compile"
    )]
    pub const ALL: [Self; ISSUE_STATE_COUNT] = {
        let mut all = [Self::Open; ISSUE_STATE_COUNT];
        let mut i = 0;
        while i < IssueStep::ALL.len() {
            all[i + 1] = Self::Step(IssueStep::ALL[i]);
            i += 1;
        }
        all[ISSUE_STATE_COUNT - 2] = Self::Done;
        all[ISSUE_STATE_COUNT - 1] = Self::Superseded;
        all
    };

    /// The spelling of the value: the identifier of its step for a step.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Step(step) => step.id(),
            Self::Done => "done",
            Self::Superseded => "superseded",
        }
    }

    /// The meaning of the value, its doc comment: the meaning of its step for a step.
    #[must_use]
    pub const fn meaning(self) -> &'static str {
        match self {
            Self::Open => concat!(open_meaning!(), "\n"),
            Self::Step(step) => step.meaning(),
            Self::Done => concat!(done_meaning!(), "\n"),
            Self::Superseded => concat!(superseded_meaning!(), "\n"),
        }
    }

    /// Whether the state is terminal: `done` or `superseded`.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Superseded)
    }
}

composed_enum!(IssueState, ISSUE_STATE_COUNT, issue_state_doc!());

crate::contract_enum! {
    /// Why an issue is held, `hold_reason` (SPEC-0002, Holds): an issue is blocked while its
    /// set of holds is not empty, and keeps its state. It serialises as its identifier.
    pub enum HoldReason {
        /// A question gate of the issue is pending; removed by its answer (G4) or by the
        /// withdrawal of its gate.
        Question = "question",
        /// The issue used every turn of `limits.turns_per_issue` (R28).
        TurnLimit = "turn_limit",
        /// The executor failed beyond its retries (I29).
        ExecutorFailure = "executor_failure",
        /// The pull request of the issue was closed without a merge (I25).
        PullRequestClosed = "pull_request_closed",
        /// An observation is not consistent with the state of the issue (R32).
        ReconciliationRequired = "reconciliation_required",
        /// A person stopped the issue (I33, or the answer `stop`).
        StoppedByPerson = "stopped_by_person",
        /// A question `repeated_failure` was waived with the resolution `stop` (G7, R62);
        /// removed by an approver, with the effect of the answer `retry`.
        StoppedByPolicy = "stopped_by_policy",
        /// A question `invalid_tracker_block` that names the issue was waived with the
        /// resolution `no_answer` (G7, R62); removed by a later valid `plan_observed` of the
        /// item or by an approver.
        AwaitingValidBlock = "awaiting_valid_block",
        /// At the first claim of the issue, the type of the branch of its task, its
        /// `branch_type` or `feat` when it names none, was not a type of the recorded policy, so
        /// no branch was derived (SPEC-0002, Names of a checkout); removed by a later
        /// `plan_observed` in which that type is a type of the policy, or by a `policy_set`
        /// whose types hold it, never by a person (#529, decided by the maintainer on
        /// 2026-12-26).
        BranchTypeOutsidePolicy = "branch_type_outside_policy",
    }
}

crate::contract_enum! {
    /// The autonomy profile of the recorded policy, `autonomy_profile` (SPEC-0002, Autonomy
    /// profiles, R60; ADR 0032 D1), from the narrowest to the widest: a move to a later value
    /// loosens the policy, a move to an earlier one tightens it. It serialises as its
    /// identifier.
    pub enum AutonomyProfile {
        /// Every gate class is a person gate, unless an override waives it.
        Supervised = "supervised",
        /// A person gate where the loop needs a decision it cannot take from evidence: the
        /// questions, and the merge of the tier `contract`; the other gate classes are waived.
        Critical = "critical",
        /// Every gate class outside the floor (R61) is waived.
        Delegated = "delegated",
    }
}

crate::contract_enum! {
    /// The fixed resolution of a waived question, `waived_resolution` (SPEC-0002 R62, table
    /// Resolution of a waived question), recorded in `gate_waived`, the one of the category of
    /// the question (table Questions), taken for `lane_overlap` from the options of the question
    /// (Q5 of #515, decided by the maintainer on 2026-12-24). It serialises as its identifier.
    pub enum WaivedResolution {
        /// The recommendation of the question reaches the next brief; for `decision`,
        /// `methodology_choice`, `broken_plan` and `outside_worktree`.
        RecommendationTaken = "recommendation_taken",
        /// The issue is held with `stopped_by_policy`; for `repeated_failure`.
        Stop = "stop",
        /// The tally is read as `uncovered` and the issue returns to `build`; for
        /// `needs_validation` raised by a tally (I38).
        Uncovered = "uncovered",
        /// No answer: an issue that the block names is held with `awaiting_valid_block`; for
        /// `invalid_tracker_block`.
        NoAnswer = "no_answer",
        /// As the answer `rebuild`: the attempt fails with the source `lane_overlap` and the
        /// issue returns to `build`; for `lane_overlap` when its question offers `rebuild`, at
        /// `build` or a later state (R85; #376).
        Rebuild = "rebuild",
        /// As the answer `wait`: no hold, `awaited_lane` set and the issue released under R88;
        /// for `lane_overlap` when its question offers `wait` and not `rebuild`, before `build`
        /// and without a pull request (R62; #514, decided by the maintainer on 2026-12-23).
        Wait = "wait",
    }
}

crate::contract_enum! {
    /// The category of a question, `question_category` (SPEC-0002, Questions). It serialises
    /// as its identifier.
    pub enum QuestionCategory {
        /// A decision the agent cannot take alone; the answer reaches the next brief.
        Decision = "decision",
        /// An action that cannot be undone.
        IrreversibleAction = "irreversible_action",
        /// An action that touches security.
        SecuritySensitiveAction = "security_sensitive_action",
        /// Work outside the worktree of the issue.
        OutsideWorktree = "outside_worktree",
        /// The plan cannot be followed as written.
        BrokenPlan = "broken_plan",
        /// A choice of methodology.
        MethodologyChoice = "methodology_choice",
        /// The engine saw the same failure repeat (R27); answered `retry` or `stop`.
        RepeatedFailure = "repeated_failure",
        /// The engine needs a fact validated by a person (R49, I38, I46).
        NeedsValidation = "needs_validation",
        /// A structured block of the tracker does not validate (SPEC-0005 R3).
        InvalidTrackerBlock = "invalid_tracker_block",
        /// The engine saw changed paths of the issue overlap another active lane at paths not
        /// accepted for the issue (R85; #376); answered `proceed`, `rebuild` or, while the issue
        /// has no pull request, `wait`.
        LaneOverlap = "lane_overlap",
    }
}

impl QuestionCategory {
    /// The fixed resolution of a waived question of the category (SPEC-0002 R62, table
    /// Questions, column Under a waiver), the one table that the contract of `gate_waived` and
    /// the engine read; `None` for a category of the floor (R61), `security_sensitive_action`
    /// and `irreversible_action`, which is never waived. For `needs_validation` it is the
    /// resolution of a question raised by a tally (I38); the question of I46 is in the floor,
    /// which the engine, not the category, tells apart.
    ///
    /// For `lane_overlap`, whose options depend on the state of the issue (G4, R85), the
    /// resolution is an option of its question that `offered` accepts: `rebuild` when offered,
    /// else `wait` when offered, else `None`, and the gate then opens as a person gate (G1), as
    /// for `recommendation_taken` without a recommendation (Q4 and Q5 of #515, decided by the
    /// maintainer on 2026-12-24). `offered` decides nothing for another category.
    #[must_use]
    pub fn waived_resolution(
        self,
        offered: impl Fn(WaivedResolution) -> bool,
    ) -> Option<WaivedResolution> {
        match self {
            Self::Decision | Self::OutsideWorktree | Self::BrokenPlan | Self::MethodologyChoice => {
                Some(WaivedResolution::RecommendationTaken)
            }
            Self::RepeatedFailure => Some(WaivedResolution::Stop),
            Self::NeedsValidation => Some(WaivedResolution::Uncovered),
            Self::InvalidTrackerBlock => Some(WaivedResolution::NoAnswer),
            Self::LaneOverlap => [WaivedResolution::Rebuild, WaivedResolution::Wait]
                .into_iter()
                .find(|resolution| offered(*resolution)),
            Self::IrreversibleAction | Self::SecuritySensitiveAction => None,
        }
    }

    /// Whether a question of the category declares `redo_turns`, the turns a wrong choice would
    /// cost to redo, which the threshold and the limit of R83 read: `decision` and
    /// `methodology_choice`, and no other category (SPEC-0002 R83, table Questions; #376). These
    /// are also the categories that R83 counts in `agent_questions` (I27).
    #[must_use]
    pub const fn takes_redo_turns(self) -> bool {
        match self {
            Self::Decision | Self::MethodologyChoice => true,
            Self::IrreversibleAction
            | Self::SecuritySensitiveAction
            | Self::OutsideWorktree
            | Self::BrokenPlan
            | Self::RepeatedFailure
            | Self::NeedsValidation
            | Self::InvalidTrackerBlock
            | Self::LaneOverlap => false,
        }
    }

    /// Whether an agent may raise a question of the category in the result of an executor step:
    /// the categories of the table Questions raised by an agent, and no category that only the
    /// engine raises (SPEC-0002 R95, table Questions; #426, decided by the maintainer on
    /// 2026-12-21, Q65). The schema of the question of a result lists these categories only.
    #[must_use]
    pub const fn raised_by_agent(self) -> bool {
        match self {
            Self::Decision
            | Self::IrreversibleAction
            | Self::SecuritySensitiveAction
            | Self::OutsideWorktree
            | Self::BrokenPlan
            | Self::MethodologyChoice => true,
            Self::RepeatedFailure
            | Self::NeedsValidation
            | Self::InvalidTrackerBlock
            | Self::LaneOverlap => false,
        }
    }
}

crate::contract_enum! {
    /// A phase of the issue cycle that holds the items of a checklist, `cycle_phase` (SPEC-0002,
    /// Checklists, R68; #376): a view of the issue states, not a state, in the order of the
    /// cycle. It is not the `phase` of the project. It serialises as its identifier.
    pub enum CyclePhase {
        /// The state `reanalysis`; its items are checked by the result of `reanalysis`.
        Exploration = "exploration",
        /// The states `counter_review` and `checklist`; their items are checked by the results
        /// of those steps.
        AnalysisAndPlanning = "analysis_and_planning",
        /// The states `build` and `verify`; their items are checked by the result of `build`.
        Development = "development",
        /// The states `review`, `pull_request` and `merge`; their items are derived by the
        /// engine.
        Review = "review",
    }
}

crate::contract_enum! {
    /// The kind of the evidence an item of a checklist requires, `evidence_kind` (SPEC-0002,
    /// Checklists, table Evidence kinds; #376). It serialises as its identifier.
    pub enum EvidenceKind {
        /// A check of `verify_checks` passes, or for the phase `review` a check of
        /// `required_checks`; checked with the head it was checked at, confirmed by the engine.
        Command = "command",
        /// A path of the project is present; checked with the head it was checked at, confirmed
        /// by the engine. It proves the presence of the path only, never its content.
        File = "file",
        /// A test, by its file and its name, was written first: checked with `red_commit`, a
        /// commit of the branch at which it exists and fails, confirmed by the engine.
        Test = "test",
        /// A requirement `<spec>/R<k>` or a coverage unit cited by the task is met: checked with
        /// citations, confirmed by a verifier of `review`, or for the phase `review` by the
        /// engine at the tally.
        Requirement = "requirement",
    }
}

crate::contract_enum! {
    /// The state of an item of a checklist, `item_state` (SPEC-0002, Checklists, R87). It
    /// serialises as its identifier.
    pub enum ItemState {
        /// Declared and not checked, or reopened (R71).
        Open = "open",
        /// Checked by the step that did its work (R69).
        Checked = "checked",
        /// Confirmed (R70).
        Confirmed = "confirmed",
        /// Dropped with the check that was its target (R87); counts as confirmed.
        Dropped = "dropped",
    }
}

crate::contract_enum! {
    /// The kind of a gate, a pending decision of a person, `gate_kind` (SPEC-0002, Gates and
    /// approval states). It serialises as its identifier.
    pub enum GateKind {
        /// A submitted brief awaits approval (P1).
        Brief = "brief",
        /// A council report awaits approval (P4).
        CouncilReport = "council_report",
        /// A plan proposal awaits approval (P6).
        Roadmap = "roadmap",
        /// A reconciliation proposal awaits approval (P12).
        RoadmapChange = "roadmap_change",
        /// A specification awaits approval, by the merge that sets it to `Approved`.
        Specification = "specification",
        /// An issue at `merge` awaits the approval of its merge (I16).
        Merge = "merge",
        /// A run started with a wider configuration (R45).
        Configuration = "configuration",
        /// A question awaits its answer.
        Question = "question",
    }
}

impl GateKind {
    /// Whether a gate of the kind always names its subject in the member `subject` of its
    /// events: an artifact, or the configuration. A `merge` gate never does, its subject being
    /// the issue of the header; a `question` names an artifact when it asks about one, and is
    /// otherwise about the issue of the header (SPEC-0002, Events; #356, decided by the
    /// maintainer on 2026-11-28).
    #[must_use]
    pub const fn names_subject(self) -> bool {
        match self {
            Self::Brief
            | Self::CouncilReport
            | Self::Roadmap
            | Self::RoadmapChange
            | Self::Specification
            | Self::Configuration => true,
            Self::Merge | Self::Question => false,
        }
    }

    /// Whether a profile may waive a gate of the kind (SPEC-0002 R60, R61): every kind but
    /// `configuration`, which is in the floor under every profile and every override. A kind
    /// that is waivable may still hold classes of the floor, such as a question of the category
    /// `security_sensitive_action` ([`QuestionCategory::waived_resolution`]).
    #[must_use]
    pub const fn waivable(self) -> bool {
        match self {
            Self::Brief
            | Self::CouncilReport
            | Self::Roadmap
            | Self::RoadmapChange
            | Self::Specification
            | Self::Merge
            | Self::Question => true,
            Self::Configuration => false,
        }
    }

    /// Whether the profile `critical` keeps the gate class of the kind as a person gate, for a
    /// merge gate of the risk tier `tier` (SPEC-0002, table Profiles, column `critical`; R63):
    /// every question, the merge of the tier `contract` and the floor kind `configuration`; no
    /// other class. The mark `critical` of `gate_waived` is this value, whatever the profile in
    /// force. `tier` is read only for `merge`; a merge gate without a tier is not kept.
    #[must_use]
    pub const fn kept_by_critical(self, tier: Option<RiskTier>) -> bool {
        match self {
            Self::Question | Self::Configuration => true,
            Self::Merge => matches!(tier, Some(RiskTier::Contract)),
            Self::Brief
            | Self::CouncilReport
            | Self::Roadmap
            | Self::RoadmapChange
            | Self::Specification => false,
        }
    }
}

crate::contract_enum! {
    /// The state of a gate, `gate_state` (SPEC-0002, Gates and approval states). It serialises
    /// as its identifier.
    pub enum GateState {
        /// Opened and not yet decided.
        Pending = "pending",
        /// Decided by a recorded approver, with its resolution.
        Resolved = "resolved",
        /// Withdrawn by the engine on its trigger (G5).
        Withdrawn = "withdrawn",
    }
}

crate::contract_enum! {
    /// How a resolved gate was decided, `resolution` (SPEC-0002, Gates and approval states). It
    /// serialises as its identifier.
    pub enum Resolution {
        /// Approved by a recorded approver (G2).
        Approved = "approved",
        /// Rejected by a recorded approver (G3).
        Rejected = "rejected",
        /// A question answered by a recorded approver (G4).
        Answered = "answered",
    }
}

crate::contract_enum! {
    /// The inconsistency an observation shows, `reconciliation_code` (SPEC-0002, Reconciliation
    /// codes): it names what was found, it is not a refusal and not a constant of `Code`. It
    /// serialises as its identifier.
    pub enum ReconciliationCode {
        /// The issue was closed, not by its closing pull request (I35).
        IssueClosedWithoutMerge = "issue_closed_without_merge",
        /// A `done` or `superseded` issue was reopened (I36).
        IssueReopened = "issue_reopened",
        /// The closing pull request merged without an approved or waived merge gate, or at a
        /// head other than the recorded head, which no gate approved (I24).
        MergedWithoutApproval = "merged_without_approval",
        /// A pull request of a `done` or `superseded` issue merged (P13, I36).
        MergedAfterEnd = "merged_after_end",
        /// The tracker shows a status that is neither the current nor the previous status of
        /// the ledger.
        StatusConflict = "status_conflict",
        /// The pull request of the branch of the issue does not close the issue (I15).
        PullRequestUnlinked = "pull_request_unlinked",
        /// An issue is listed in two lanes of the sprint.
        IssueInTwoLanes = "issue_in_two_lanes",
        /// Any other observation without a fact transition (R32, I36).
        ObservationInconsistent = "observation_inconsistent",
        /// A head of the branch of the issue changes the status of an artifact by a person
        /// transition that no approval and no waiver of the ledger allows (I53, R79; #376).
        StatusChangeUnapproved = "status_change_unapproved",
        /// The required checks of the issue are green at `verified_head` while an item of its
        /// checklist is neither confirmed nor dropped (I54, R70; #376).
        ChecklistUnconfirmed = "checklist_unconfirmed",
        /// A pull request was recorded for an issue that is not checked out while another issue
        /// occupies its lane; the issue yields the lane, and the code names the issue that
        /// occupies it (R89; #376).
        LaneOccupied = "lane_occupied",
        /// The required checks of the pull request of the issue did not complete within twice
        /// `limits.checks_wait_minutes`, after one `pull_request_checks_requested`; no hold is
        /// added (R38; #376).
        PullRequestChecksOverdue = "pull_request_checks_overdue",
    }
}

crate::contract_enum! {
    /// The kind of an action that `next_steps` proposes to the runtime, `action_kind` (SPEC-0002,
    /// The functions of the core). It serialises as its identifier.
    pub enum ActionKind {
        /// Run the next step of an issue.
        RunStep = "run_step",
        /// Merge the pull request of an issue.
        Merge = "merge",
        /// Run the council on a brief.
        RunCouncil = "run_council",
        /// Generate the plan from an approved council report.
        GeneratePlan = "generate_plan",
        /// Reconcile the plan with the tracker.
        Reconcile = "reconcile",
        /// Claim a ready issue.
        Claim = "claim",
        /// Cancel a dispatch that an input other than its own result closed, until the runtime
        /// acknowledges it (R75; #376).
        Cancel = "cancel",
    }
}

crate::contract_enum! {
    /// The risk tier of a change, `risk_tier` (SPEC-0002, Risk tier), in rising order of risk;
    /// computed by the engine at every decision that uses it, never reported by an agent. It
    /// serialises as its identifier.
    pub enum RiskTier {
        /// The lowest risk.
        Small = "small",
        /// A risk above `small`.
        Substantial = "substantial",
        /// The highest risk: a change of a contract.
        Contract = "contract",
    }
}

crate::contract_enum! {
    /// The integrity of the ledger that the loader gives to `next_steps`, `integrity`
    /// (SPEC-0002 R5; SPEC-0003 R4, R49). It serialises as its identifier.
    pub enum Integrity {
        /// The chain of the ledger verified.
        Valid = "valid",
        /// The chain of the ledger is broken, or an event breaks its contract (SPEC-0003 R4,
        /// R8; #441, decided by the maintainer on 2026-12-06, review of #442).
        Broken = "broken",
        /// A derived file or a publication is ahead of the chain (SPEC-0003 R49).
        Regressed = "regressed",
        /// The ledger holds a well-formed kind, schema version or format that this engine does
        /// not know: a newer engine is needed to read it, not a recovery; the loop stops with
        /// `ledger_unsupported` (SPEC-0003 R22, R23; #441, decided by the maintainer on
        /// 2026-12-06, review of #442). An event that breaks its contract is damage, `broken`.
        Unsupported = "unsupported",
    }
}

crate::contract_enum! {
    /// The phase of the project, `phase` (SPEC-0002, Project phase, R47): a function of the
    /// statuses of the artifacts, never stored. The rows are evaluated in the order of the
    /// values; the first that holds gives the phase. An open brief is an approved brief, not
    /// superseded, for which no milestone generated from one of its council reports is
    /// `approved`, `implementing` or `done`. It serialises as its identifier.
    pub enum Phase {
        /// At least one milestone is `approved` or `implementing`.
        Delivery = "delivery",
        /// An open brief has an `approved` council report.
        Planning = "planning",
        /// A brief is open.
        Council = "council",
        /// At least one milestone is `done`.
        Complete = "complete",
        /// Otherwise.
        Intake = "intake",
    }
}

crate::closed_enum! {
    /// The values of [`StopReason`] that are neither a question category nor a hold reason
    /// (SPEC-0002, Stop reasons).
    pub enum OwnStopReason {
        /// A gate other than a question is pending.
        ApprovalRequired = "approval_required",
        /// A token budget of a scope is exhausted (R29).
        BudgetExhausted = "budget_exhausted",
        /// The verification reserve, in invocations, is exhausted (SPEC-0006 R10).
        VerificationReserveExhausted = "verification_reserve_exhausted",
        /// A council report or a plan was rejected; a new run or a new brief is awaited (R12).
        RejectedAwaitingInput = "rejected_awaiting_input",
        /// The account of the runtime is a recorded approver (R46).
        EngineAccountIsApprover = "engine_account_is_approver",
        /// No `run_started` is recorded (R46).
        RunNotStarted = "run_not_started",
        /// The issue waits for its required checks (R38).
        AwaitingChecks = "awaiting_checks",
        /// A reconciliation belongs to no milestone while no sprint is active.
        NoActiveSprint = "no_active_sprint",
        /// The ledger is broken or regressed; no action is proposed (R42).
        LedgerBroken = "ledger_broken",
        /// The ledger holds a kind, a version or a format that this engine does not know; no
        /// action is proposed, and the engine must be upgraded to read it (R42; SPEC-0003 R22,
        /// R23; #441, decided by the maintainer on 2026-12-06, review of #442).
        LedgerUnsupported = "ledger_unsupported",
        /// An approver paused the whole loop (R77; #376).
        LoopPaused = "loop_paused",
        /// No identity that the runtime can dispatch is admissible as the verifier of
        /// `counter_review` or `review` of the issue; it names the issue and the step (R86;
        /// #376).
        IndependentAgentUnavailable = "independent_agent_unavailable",
    }
}

/// A [`HoldReason`] other than `question`: the hold reasons that are stop reasons, since a
/// pending question stops with its category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HeldStop(HoldReason);

impl HeldStop {
    /// The stop of an issue held with `reason`; `None` for `question`, which stops with the
    /// category of its question.
    #[must_use]
    pub const fn new(reason: HoldReason) -> Option<Self> {
        if matches!(reason, HoldReason::Question) {
            None
        } else {
            Some(Self(reason))
        }
    }

    /// The hold reason.
    #[must_use]
    pub const fn reason(self) -> HoldReason {
        self.0
    }
}

/// The number of values of [`StopReason`].
const STOP_REASON_COUNT: usize =
    QuestionCategory::ALL.len() + HoldReason::ALL.len() - 1 + OwnStopReason::ALL.len();

/// The doc comment of [`StopReason`], the description of its schema.
macro_rules! stop_reason_doc {
    () => {
        "Why the project or an issue cannot progress without a person, a check run or a new \
         budget, `stop_reason` (SPEC-0002 R42, Stop reasons): each value of `question_category`, \
         for a pending question; each value of `hold_reason` other than `question`, for a held \
         issue; and the reasons of its own."
    };
}

#[doc = stop_reason_doc!()]
///
/// Ordered as the specification lists its sources: the values of [`QuestionCategory`] in their
/// order, then those of [`HoldReason`] other than `question` in their order, then the values of
/// [`OwnStopReason`] in their order. It serialises as its identifier, that of the category or of
/// the hold reason for those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StopReason {
    /// A question of this category is pending.
    Question(QuestionCategory),
    /// The issue is held with this reason.
    Hold(HeldStop),
    /// A reason of its own.
    Own(OwnStopReason),
}

impl StopReason {
    /// Every value, in the order of the type.
    #[expect(
        clippy::indexing_slicing,
        reason = "evaluated when compiled: an index out of bounds does not compile"
    )]
    pub const ALL: [Self; STOP_REASON_COUNT] = {
        let mut all = [Self::Own(OwnStopReason::LedgerBroken); STOP_REASON_COUNT];
        let mut n = 0;
        let mut i = 0;
        while i < QuestionCategory::ALL.len() {
            all[n] = Self::Question(QuestionCategory::ALL[i]);
            n += 1;
            i += 1;
        }
        i = 0;
        while i < HoldReason::ALL.len() {
            if let Some(held) = HeldStop::new(HoldReason::ALL[i]) {
                all[n] = Self::Hold(held);
                n += 1;
            }
            i += 1;
        }
        i = 0;
        while i < OwnStopReason::ALL.len() {
            all[n] = Self::Own(OwnStopReason::ALL[i]);
            n += 1;
            i += 1;
        }
        all
    };

    /// The spelling of the value: that of the category or of the hold reason for those.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Question(category) => category.id(),
            Self::Hold(held) => held.reason().id(),
            Self::Own(own) => own.id(),
        }
    }

    /// The meaning of the value: that of the category or of the hold reason for those.
    #[must_use]
    pub const fn meaning(self) -> &'static str {
        match self {
            Self::Question(category) => category.meaning(),
            Self::Hold(held) => held.reason().meaning(),
            Self::Own(own) => own.meaning(),
        }
    }
}

composed_enum!(StopReason, STOP_REASON_COUNT, stop_reason_doc!());

/// The number of values of [`HeldQuestion`].
const HELD_QUESTION_COUNT: usize = QuestionCategory::ALL.len() + 1;

/// The spelling of [`HeldQuestion::NoCoverageUnit`].
const NO_COVERAGE_UNIT: &str = "no_coverage_unit";

/// The doc comment of [`HeldQuestion`], the description of its schema.
macro_rules! held_question_doc {
    () => {
        "The question a gate of kind `question` asks while it holds an issue, `held_question` \
         (SPEC-0002, Machines and state, field `holds`): each value of `question_category`, and \
         `no_coverage_unit`, the question of I46, which `gate_opened` records with the category \
         `needs_validation` and the state holds apart, since a move out of `review` withdraws it \
         and its answer sets `no_unit_acknowledged` (R49)."
    };
}

#[doc = held_question_doc!()]
///
/// Ordered as the values of [`QuestionCategory`] in their order, then `no_coverage_unit`. It
/// serialises as its identifier, that of the category for a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HeldQuestion {
    /// A question of the category, raised by an agent (I27) or opened by the engine (I12, I37,
    /// I38, I53).
    Of(QuestionCategory),
    /// The question of I46, that the task has no coverage unit.
    NoCoverageUnit,
}

impl HeldQuestion {
    /// Every value, in the order of the type.
    #[expect(
        clippy::indexing_slicing,
        reason = "evaluated when compiled: an index out of bounds does not compile"
    )]
    pub const ALL: [Self; HELD_QUESTION_COUNT] = {
        let mut all = [Self::NoCoverageUnit; HELD_QUESTION_COUNT];
        let mut i = 0;
        while i < QuestionCategory::ALL.len() {
            all[i] = Self::Of(QuestionCategory::ALL[i]);
            i += 1;
        }
        all
    };

    /// The spelling of the value: that of the category for a category.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Of(category) => category.id(),
            Self::NoCoverageUnit => NO_COVERAGE_UNIT,
        }
    }

    /// The meaning of the value: that of the category for a category.
    #[must_use]
    pub const fn meaning(self) -> &'static str {
        match self {
            Self::Of(category) => category.meaning(),
            Self::NoCoverageUnit => {
                "The question of I46: the task has no coverage unit planned; recorded by \
                 `gate_opened` with the category `needs_validation`."
            }
        }
    }
}

composed_enum!(HeldQuestion, HELD_QUESTION_COUNT, held_question_doc!());

crate::contract_enum! {
    /// A step of the project, outside the cycle of an issue, `project_step` (SPEC-0002, input
    /// `project_step_requested`): it runs on a brief, a council report or a reconciliation. It
    /// serialises as its identifier.
    pub enum ProjectStep {
        /// The council runs on an approved brief (P3).
        Council = "council",
        /// The plan is generated from an approved council report (P3).
        Plan = "plan",
        /// The plan is reconciled with the tracker (P12).
        Reconcile = "reconcile",
    }
}

/// The number of values of [`Step`].
const STEP_COUNT: usize = IssueStep::ALL.len() + ProjectStep::ALL.len();

/// The doc comment of [`Step`], the description of its schema.
macro_rules! step_doc {
    () => {
        "A step that an executor runs, `step`: a step of the issue cycle, from `claim` to \
         `merge`, or a step of the project, `council`, `plan` or `reconcile` (SPEC-0002, Issue \
         cycle and Inputs)."
    };
}

#[doc = step_doc!()]
///
/// Ordered as its sources: the steps of [`IssueStep`] in their order, then those of
/// [`ProjectStep`]. It serialises as the identifier of its step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Step {
    /// A step of the cycle of an issue.
    Issue(IssueStep),
    /// A step of the project.
    Project(ProjectStep),
}

impl Step {
    /// Every value, in the order of the type.
    #[expect(
        clippy::indexing_slicing,
        reason = "evaluated when compiled: an index out of bounds does not compile"
    )]
    pub const ALL: [Self; STEP_COUNT] = {
        let mut all = [Self::Issue(IssueStep::Claim); STEP_COUNT];
        let mut i = 0;
        while i < IssueStep::ALL.len() {
            all[i] = Self::Issue(IssueStep::ALL[i]);
            i += 1;
        }
        let mut j = 0;
        while j < ProjectStep::ALL.len() {
            all[i + j] = Self::Project(ProjectStep::ALL[j]);
            j += 1;
        }
        all
    };

    /// The spelling of the value, that of its step.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Issue(step) => step.id(),
            Self::Project(step) => step.id(),
        }
    }

    /// The meaning of the value, that of its step.
    #[must_use]
    pub const fn meaning(self) -> &'static str {
        match self {
            Self::Issue(step) => step.meaning(),
            Self::Project(step) => step.meaning(),
        }
    }
}

composed_enum!(Step, STEP_COUNT, step_doc!());

#[cfg(test)]
mod tests {
    use super::{
        ActionKind, AutonomyProfile, CyclePhase, EvidenceKind, GateKind, GateState, HeldQuestion,
        HeldStop, HoldReason, Integrity, IssueState, ItemState, OwnStopReason, Phase, ProjectStep,
        QuestionCategory, ReconciliationCode, Resolution, RiskTier, Step, StopReason,
        WaivedResolution,
    };
    use crate::IssueStep;
    use schemars::JsonSchema;
    use serde_json::json;

    #[test]
    fn issue_state_is_open_the_steps_in_order_then_done_and_superseded() {
        let expected: Vec<IssueState> = core::iter::once(IssueState::Open)
            .chain(IssueStep::ALL.into_iter().map(IssueState::Step))
            .chain([IssueState::Done, IssueState::Superseded])
            .collect();
        assert_eq!(IssueState::ALL.to_vec(), expected);
        let ids: Vec<&str> = IssueState::ALL.iter().map(|s| s.id()).collect();
        assert_eq!(
            ids,
            [
                "open",
                "claim",
                "reanalysis",
                "counter_review",
                "checklist",
                "build",
                "verify",
                "review",
                "pull_request",
                "merge",
                "done",
                "superseded",
            ]
        );
        assert!(IssueState::ALL.windows(2).all(|w| w[0] < w[1]));
        let terminal: Vec<IssueState> = IssueState::ALL
            .into_iter()
            .filter(|s| s.is_terminal())
            .collect();
        assert_eq!(terminal, [IssueState::Done, IssueState::Superseded]);
    }

    #[test]
    fn the_steps_and_their_meanings_come_from_issue_step() {
        // One source: every step of the cycle is a state, with the meaning of the step.
        for step in IssueStep::ALL {
            let state = IssueState::Step(step);
            assert_eq!(state.id(), step.id());
            assert_eq!(state.meaning(), step.meaning());
            assert_eq!(IssueState::from_id(step.id()), Some(state));
        }
        assert_eq!(IssueState::from_id("blocked"), None);
    }

    #[test]
    fn issue_state_serialises_as_its_identifier_and_reads_only_its_values() {
        for state in IssueState::ALL {
            let written = serde_json::to_value(state).unwrap();
            assert_eq!(written, json!(state.id()));
            assert_eq!(state.to_string(), state.id());
            assert_eq!(
                serde_json::from_value::<IssueState>(written).unwrap(),
                state
            );
        }
        let refused = serde_json::from_value::<IssueState>(json!("blocked")).unwrap_err();
        assert!(refused.to_string().contains("superseded"), "{refused}");
    }

    #[test]
    fn the_schema_of_issue_state_lists_every_value_with_its_meaning() {
        let mut generator = schemars::SchemaGenerator::default();
        let schema = IssueState::json_schema(&mut generator).to_value();
        let choices = schema["oneOf"].as_array().unwrap();
        let listed: Vec<(&str, &str)> = choices
            .iter()
            .map(|c| {
                (
                    c["const"].as_str().unwrap(),
                    c["description"].as_str().unwrap(),
                )
            })
            .collect();
        let expected: Vec<(&str, &str)> = IssueState::ALL
            .iter()
            .map(|s| (s.id(), s.meaning()))
            .collect();
        assert_eq!(listed, expected);
        for (_, meaning) in listed {
            assert_ne!(meaning.trim(), "");
        }
    }

    /// The spellings of the values of `ALL`, in order.
    fn ids<T: Copy + core::fmt::Display>(all: &[T]) -> Vec<String> {
        all.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn each_enum_has_the_values_of_its_specification_in_order() {
        // SPEC-0002, Holds; Questions; Gates and approval states; Reconciliation codes; The
        // functions of the core; Risk tier; SPEC-0003 R4, R49.
        assert_eq!(
            ids(&HoldReason::ALL),
            [
                "question",
                "turn_limit",
                "executor_failure",
                "pull_request_closed",
                "reconciliation_required",
                "stopped_by_person",
                "stopped_by_policy",
                "awaiting_valid_block",
                "branch_type_outside_policy",
            ]
        );
        assert_eq!(
            ids(&QuestionCategory::ALL),
            [
                "decision",
                "irreversible_action",
                "security_sensitive_action",
                "outside_worktree",
                "broken_plan",
                "methodology_choice",
                "repeated_failure",
                "needs_validation",
                "invalid_tracker_block",
                "lane_overlap",
            ]
        );
        assert_eq!(
            ids(&GateKind::ALL),
            [
                "brief",
                "council_report",
                "roadmap",
                "roadmap_change",
                "specification",
                "merge",
                "configuration",
                "question",
            ]
        );
        assert_eq!(ids(&GateState::ALL), ["pending", "resolved", "withdrawn"]);
        assert_eq!(ids(&Resolution::ALL), ["approved", "rejected", "answered"]);
        assert_eq!(
            ids(&ReconciliationCode::ALL),
            [
                "issue_closed_without_merge",
                "issue_reopened",
                "merged_without_approval",
                "merged_after_end",
                "status_conflict",
                "pull_request_unlinked",
                "issue_in_two_lanes",
                "observation_inconsistent",
                "status_change_unapproved",
                "checklist_unconfirmed",
                "lane_occupied",
                "pull_request_checks_overdue",
            ]
        );
        assert_eq!(
            ids(&ActionKind::ALL),
            [
                "run_step",
                "merge",
                "run_council",
                "generate_plan",
                "reconcile",
                "claim",
                "cancel",
            ]
        );
        // In rising order of risk.
        assert_eq!(ids(&RiskTier::ALL), ["small", "substantial", "contract"]);
        assert!(
            RiskTier::Small < RiskTier::Substantial && RiskTier::Substantial < RiskTier::Contract
        );
        let integrity = ["valid", "broken", "regressed", "unsupported"];
        assert_eq!(ids(&Integrity::ALL), integrity);
        // SPEC-0002, Project phase: in the order the rows are evaluated.
        assert_eq!(
            ids(&Phase::ALL),
            ["delivery", "planning", "council", "complete", "intake"]
        );
        // SPEC-0002, Autonomy profiles: from the narrowest profile to the widest (R60).
        assert_eq!(
            ids(&AutonomyProfile::ALL),
            ["supervised", "critical", "delegated"]
        );
        assert!(
            AutonomyProfile::Supervised < AutonomyProfile::Critical
                && AutonomyProfile::Critical < AutonomyProfile::Delegated
        );
    }

    #[test]
    fn the_waived_resolutions_are_those_of_r62_in_order() {
        // SPEC-0002 R62, table Resolution of a waived question; `wait` for `lane_overlap` (#514,
        // decided by the maintainer on 2026-12-23).
        let expected = [
            "recommendation_taken",
            "stop",
            "uncovered",
            "no_answer",
            "rebuild",
            "wait",
        ];
        assert_eq!(ids(&WaivedResolution::ALL), expected);
    }

    #[test]
    fn the_cycle_phases_and_the_evidence_kinds_are_those_of_the_checklists() {
        // SPEC-0002, Checklists: the cycle phases in the order of the cycle, and the evidence
        // kinds of the table Evidence kinds (#376).
        assert_eq!(
            ids(&CyclePhase::ALL),
            [
                "exploration",
                "analysis_and_planning",
                "development",
                "review"
            ]
        );
        assert_eq!(
            ids(&EvidenceKind::ALL),
            ["command", "file", "test", "requirement"]
        );
    }

    #[test]
    fn redo_turns_belong_to_the_questions_of_decision_and_methodology_choice() {
        // SPEC-0002 R83, table Questions: `redo_turns` is a member of those two categories only.
        let asked: Vec<&str> = QuestionCategory::ALL
            .into_iter()
            .filter(|c| c.takes_redo_turns())
            .map(QuestionCategory::id)
            .collect();
        assert_eq!(asked, ["decision", "methodology_choice"]);
    }

    #[test]
    fn the_holds_of_a_waived_question_are_stop_reasons_of_their_own() {
        // SPEC-0002, Stop reasons: a hold that a waived question leaves reports the stop reason
        // of its hold reason, as every hold does (R62; #372).
        for reason in [HoldReason::StoppedByPolicy, HoldReason::AwaitingValidBlock] {
            let held = HeldStop::new(reason).unwrap();
            assert_eq!(
                StopReason::from_id(reason.id()),
                Some(StopReason::Hold(held))
            );
        }
    }

    #[test]
    fn each_category_has_the_waived_resolution_of_r62_and_the_floor_none() {
        // An independent copy of SPEC-0002 R62 and the table Questions, column Under a waiver:
        // the table of the type must equal it, category by category, every option offered.
        let expected = [
            ("decision", Some("recommendation_taken")),
            ("irreversible_action", None),
            ("security_sensitive_action", None),
            ("outside_worktree", Some("recommendation_taken")),
            ("broken_plan", Some("recommendation_taken")),
            ("methodology_choice", Some("recommendation_taken")),
            ("repeated_failure", Some("stop")),
            ("needs_validation", Some("uncovered")),
            ("invalid_tracker_block", Some("no_answer")),
            ("lane_overlap", Some("rebuild")),
        ];
        let table: Vec<(&str, Option<&str>)> = QuestionCategory::ALL
            .into_iter()
            .map(|c| {
                (
                    c.id(),
                    c.waived_resolution(|_| true).map(WaivedResolution::id),
                )
            })
            .collect();
        assert_eq!(table, expected);
        // `lane_overlap` takes its resolution from the options of its question: `rebuild` when
        // offered, else `wait` when offered, else none, and its gate is then a person gate
        // (Q4 and Q5 of #515, decided by the maintainer on 2026-12-24).
        let overlap = |offered: &[WaivedResolution]| {
            QuestionCategory::LaneOverlap
                .waived_resolution(|r| offered.contains(&r))
                .map(WaivedResolution::id)
        };
        assert_eq!(overlap(&[WaivedResolution::Wait]), Some("wait"));
        assert_eq!(overlap(&[WaivedResolution::Rebuild]), Some("rebuild"));
        assert_eq!(overlap(&[]), None);
        // The options of the other categories decide nothing.
        assert_eq!(
            QuestionCategory::RepeatedFailure
                .waived_resolution(|_| false)
                .map(WaivedResolution::id),
            Some("stop")
        );
    }

    #[test]
    fn critical_marks_exactly_the_gate_classes_that_the_profile_critical_keeps() {
        // An independent copy of the table Profiles of SPEC-0002, column `critical` (R63): the
        // questions and the merge of the tier `contract` are person gates, every other class is
        // waived; `configuration` is in the floor and never waived.
        let kept = |kind: GateKind, tier: Option<RiskTier>| match kind.id() {
            "question" | "configuration" => true,
            "merge" => tier.map(RiskTier::id) == Some("contract"),
            _ => false,
        };
        for kind in GateKind::ALL {
            for tier in core::iter::once(None).chain(RiskTier::ALL.map(Some)) {
                assert_eq!(
                    kind.kept_by_critical(tier),
                    kept(kind, tier),
                    "{kind} {tier:?}"
                );
            }
        }
        let waivable: Vec<GateKind> = GateKind::ALL
            .into_iter()
            .filter(|kind| kind.waivable())
            .collect();
        assert_eq!(
            ids(&waivable),
            [
                "brief",
                "council_report",
                "roadmap",
                "roadmap_change",
                "specification",
                "merge",
                "question"
            ]
        );
    }

    #[test]
    fn stop_reason_holds_the_categories_the_holds_but_question_and_its_own_values() {
        let expected: Vec<StopReason> = QuestionCategory::ALL
            .into_iter()
            .map(StopReason::Question)
            .chain(
                HoldReason::ALL
                    .into_iter()
                    .filter_map(HeldStop::new)
                    .map(StopReason::Hold),
            )
            .chain(OwnStopReason::ALL.into_iter().map(StopReason::Own))
            .collect();
        assert_eq!(StopReason::ALL.to_vec(), expected);
        assert!(StopReason::ALL.windows(2).all(|w| w[0] < w[1]));
        // A pending question stops with its category, never with the hold `question`.
        assert_eq!(HeldStop::new(HoldReason::Question), None);
        assert_eq!(StopReason::from_id("question"), None);
        let held = HeldStop::new(HoldReason::TurnLimit).unwrap();
        assert_eq!(held.reason(), HoldReason::TurnLimit);
        assert_eq!(
            StopReason::from_id("turn_limit"),
            Some(StopReason::Hold(held))
        );
        // SPEC-0002 AC41: every value is a `snake_case` identifier.
        for stop in StopReason::ALL {
            let id = stop.id();
            assert!(
                id.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "{id}"
            );
            assert_ne!(stop.meaning().trim(), "", "{id}");
        }
        let own = ids(&OwnStopReason::ALL);
        assert_eq!(
            own,
            [
                "approval_required",
                "budget_exhausted",
                "verification_reserve_exhausted",
                "rejected_awaiting_input",
                "engine_account_is_approver",
                "run_not_started",
                "awaiting_checks",
                "no_active_sprint",
                "ledger_broken",
                "ledger_unsupported",
                "loop_paused",
                "independent_agent_unavailable",
            ]
        );
    }

    #[test]
    fn stop_reason_serialises_as_its_identifier_with_the_meaning_of_its_source() {
        for stop in StopReason::ALL {
            let written = serde_json::to_value(stop).unwrap();
            assert_eq!(written, json!(stop.id()));
            assert_eq!(serde_json::from_value::<StopReason>(written).unwrap(), stop);
        }
        let category = StopReason::Question(QuestionCategory::RepeatedFailure);
        assert_eq!(
            category.meaning(),
            QuestionCategory::RepeatedFailure.meaning()
        );
        assert!(serde_json::from_value::<StopReason>(json!("question")).is_err());
        let mut generator = schemars::SchemaGenerator::default();
        let schema = StopReason::json_schema(&mut generator).to_value();
        let listed: Vec<&str> = schema["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|choice| choice["const"].as_str().unwrap())
            .collect();
        let expected: Vec<&str> = StopReason::ALL.iter().map(|s| s.id()).collect();
        assert_eq!(listed, expected);
    }

    #[test]
    fn held_question_holds_every_category_then_no_coverage_unit_disjoint_from_them() {
        // #528, contract audit of 2026-12-26, finding 15: the question of I46 is held as
        // `no_coverage_unit`, which is not the spelling of a category.
        let expected: Vec<HeldQuestion> = QuestionCategory::ALL
            .into_iter()
            .map(HeldQuestion::Of)
            .chain([HeldQuestion::NoCoverageUnit])
            .collect();
        assert_eq!(HeldQuestion::ALL.to_vec(), expected);
        assert!(HeldQuestion::ALL.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(QuestionCategory::from_id("no_coverage_unit"), None);
        let spellings: std::collections::BTreeSet<&str> =
            HeldQuestion::ALL.iter().map(|q| q.id()).collect();
        assert_eq!(spellings.len(), HeldQuestion::ALL.len());
        for held in HeldQuestion::ALL {
            let written = serde_json::to_value(held).unwrap();
            assert_eq!(written, json!(held.id()));
            assert_eq!(
                serde_json::from_value::<HeldQuestion>(written).unwrap(),
                held
            );
            assert_ne!(held.meaning().trim(), "", "{}", held.id());
        }
    }

    #[test]
    fn item_state_has_the_values_of_section_checklists_in_order() {
        assert_eq!(
            ids(&ItemState::ALL),
            ["open", "checked", "confirmed", "dropped"]
        );
    }

    #[test]
    fn a_step_is_a_step_of_the_cycle_or_of_the_project_from_one_source() {
        let expected: Vec<Step> = IssueStep::ALL
            .into_iter()
            .map(Step::Issue)
            .chain(ProjectStep::ALL.into_iter().map(Step::Project))
            .collect();
        assert_eq!(Step::ALL.to_vec(), expected);
        for step in Step::ALL {
            let written = serde_json::to_value(step).unwrap();
            assert_eq!(written, json!(step.id()));
            assert_eq!(serde_json::from_value::<Step>(written).unwrap(), step);
        }
        assert_eq!(
            Step::from_id("pull_request"),
            Some(Step::Issue(IssueStep::PullRequest))
        );
        assert_eq!(
            Step::from_id("council"),
            Some(Step::Project(ProjectStep::Council))
        );
        assert_eq!(Step::from_id("open"), None);
        let mut generator = schemars::SchemaGenerator::default();
        let schema = Step::json_schema(&mut generator).to_value();
        assert_eq!(schema["oneOf"].as_array().unwrap().len(), Step::ALL.len());
    }
}
