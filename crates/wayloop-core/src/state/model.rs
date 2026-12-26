//! The state of the engine (SPEC-0002 section Machines and state; plan rule 3; task T5): a
//! projection of the ledger that only [`apply`](super::apply::apply) changes, one event at a time
//! (R1, R2).
//!
//! The data of an issue hangs on its stage ([`Stage`]): a checkout only while the issue is open or
//! at a step from `claim` to `pull_request`, a dispatch only at such a step and at most one, and
//! the holds keyed by `(reason, gate)`, so that invariants 1 to 3 of section Invariants hold by
//! construction; [`State::check_invariants`] checks the others (R56). An event that would attach
//! data a stage cannot hold, such as a checkout of an issue at `done`, records what the stage
//! holds and leaves the rest: `apply` never refuses (R57), and the loader guarantees that only the
//! events of `decide` reach it.
//!
//! The facts of the cycle of an issue that the rules of [`rules`](super::rules) change are held
//! in the form of the views ([`IssueView`](super::view::IssueView)): a head is a [`Head`], the
//! index of its commit in the heads the issue met ([`Issue::head_of`]), an agent an [`Agent`], the
//! index of its identity in [`State::agents`], and the checklist a list of [`ItemView`] at the
//! position of the number of each identifier. The rules are written once over the trait
//! [`Cycle`], which the view and [`Issue`] implement, and the projection
//! ([`State::view`]) copies these facts rather than rebuilding them.

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::checklist::{AgentIdentity, ItemId, ItemTarget};
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::machine::{BudgetKind, PlanItem, Settings, Sprint};
use wayloop_schemas::event::values::{Lens, SortedSet};
use wayloop_schemas::hash::{CommitSha, DispatchRef, GateRef, Sha256};
use wayloop_schemas::state::{
    GateKind, GateState, HoldReason, IssueState, QuestionCategory, ReconciliationCode, Resolution,
};
use wayloop_schemas::tokens::ProviderTokens;
use wayloop_schemas::value::{
    CoverageUnit, ExternalId, HandoverId, IssueNumber, ProjectPath, PullRequestNumber, ScopeId,
    SessionId, SpecId, ToolName,
};

use super::conditions::replaces;
use super::rules::{Cycle, Runs, cycle_fields};
use super::view::{Agent, Head, HeldQuestion, ItemView};

/// The events each command caused, by the `input_hash` of the command and the session of its
/// events, none for a command without a session (SPEC-0003 R52).
pub type Commands = BTreeMap<(Sha256, Option<SessionId>), Caused>;

/// The recorded policy, a session, the lane and the overlapping paths of a question
/// `lane_overlap`, the checkout of an issue and its wait for checks: the types of the contract of
/// the state, which the core holds as they are written, one type for each (#528, decided by the
/// maintainer on 2026-12-26).
pub use wayloop_schemas::state::document::{
    CheckoutDocument as Checkout, ChecksWaitDocument as ChecksWait, OverlapDocument as Overlap,
    PolicyDocument as Policy, SessionDocument as Session,
};

/// The conclusions of the checks at one head, by check name, each the latest after every run is
/// applied (field `checks` of `pull_request`; R38).
pub type Checks = BTreeMap<ToolName, CheckConclusion>;

impl Runs for Checks {
    fn after(&self, run: &Self) -> Self {
        let mut held = self.clone();
        for (name, conclusion) in run {
            if replaces(*conclusion) {
                held.insert(name.clone(), *conclusion);
            }
        }
        held
    }
}

/// The last event applied, `(seq, hash)` (R1; invariant 8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastEvent {
    /// Its position in the ledger.
    pub seq: Seq,
    /// Its hash.
    pub hash: Sha256,
}

/// The `seq` of the first and of the last event that one command caused (SPEC-0003 R52).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caused {
    /// The first event.
    pub first: Seq,
    /// The last event.
    pub last: Seq,
}

/// The plan as last observed (`plan_observed`): its items by identifier and the active sprint.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The items, by the text of their identifier; an item observed again replaces the one
    /// held.
    pub items: BTreeMap<String, PlanItem>,
    /// The task of each issue, by the issue the task names.
    pub tasks: BTreeMap<IssueNumber, String>,
    /// The active sprint, when one is observed.
    pub sprint: Option<Sprint>,
    /// The coverage units planned for each specification (`coverage_planned`).
    pub units: BTreeMap<SpecId, SortedSet<CoverageUnit>>,
}

/// The state of a gate and, once resolved, its resolution (section Gates and approval states):
/// the `gate_state` and `resolution` of the contract, held as one value so that a resolution
/// exists exactly for a resolved gate (#528, decided by the maintainer on 2026-12-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateStanding {
    /// Opened and not yet resolved or withdrawn.
    Pending,
    /// Resolved by a person, with the resolution its `gate_resolved` records.
    Resolved(Resolution),
    /// Withdrawn by the engine.
    Withdrawn,
}

impl GateStanding {
    /// `gate_state`.
    #[must_use]
    pub const fn gate_state(self) -> GateState {
        match self {
            Self::Pending => GateState::Pending,
            Self::Resolved(_) => GateState::Resolved,
            Self::Withdrawn => GateState::Withdrawn,
        }
    }

    /// `resolution`, for a resolved gate only.
    #[must_use]
    pub const fn resolution(self) -> Option<Resolution> {
        match self {
            Self::Resolved(resolution) => Some(resolution),
            Self::Pending | Self::Withdrawn => None,
        }
    }
    /// The standing of a gate whose contract gives `gate_state` and `resolution`, the inverse of
    /// [`GateStanding::gate_state`] and [`GateStanding::resolution`]; none when the pair breaks
    /// the rule that a resolution is given exactly for a resolved gate.
    #[must_use]
    pub const fn from_contract(state: GateState, resolution: Option<Resolution>) -> Option<Self> {
        match (state, resolution) {
            (GateState::Pending, None) => Some(Self::Pending),
            (GateState::Resolved, Some(resolution)) => Some(Self::Resolved(resolution)),
            (GateState::Withdrawn, None) => Some(Self::Withdrawn),
            (GateState::Pending | GateState::Withdrawn, Some(_)) | (GateState::Resolved, None) => {
                None
            }
        }
    }
}

/// A gate opened by `gate_opened`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// Its kind.
    pub kind: GateKind,
    /// The issue of the header of its event, when it names one.
    pub issue: Option<IssueNumber>,
    /// The question it asks, for a gate of kind `question`: the question of I46 apart (field
    /// `no_unit_acknowledged`).
    pub question: Option<HeldQuestion>,
    /// Its state and resolution.
    pub standing: GateStanding,
    /// The lane and the paths of a question `lane_overlap` (R85).
    pub overlap: Option<Overlap>,
}

/// The open dispatch of an issue: its `step_started` event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatch {
    /// The hash of its `step_started` event.
    pub at: DispatchRef,
    /// Its step.
    pub step: IssueStep,
    /// Its lens, for `review`.
    pub lens: Option<Lens>,
    /// Its session.
    pub session: Option<SessionId>,
    /// Its agent `(executor, holder)`: the verifier it names, or its executor and the holder of
    /// its session (R49, R81), which the checklist events of its result name as `by` (R92).
    pub agent: Option<AgentIdentity>,
    /// For a dispatch of `verify`, what its result reports (R96): the lists of its
    /// `step_started`; none for a dispatch of another step.
    pub verify: Option<VerifyLists>,
}

/// What a dispatch of `verify` asks its result to report (R78, R96; #426, decided by the
/// maintainer on 2026-12-21, Q67 and Q68): the lists of its `step_started`, which its result is
/// judged against, whatever the policy becomes during the dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyLists {
    /// `checks`: the checks of `verify_checks` of the recorded policy when the dispatch started.
    pub checks: SortedSet<ToolName>,
    /// `items_due`: the items of the kind `file` or `test` checked and not yet confirmed.
    pub items_due: SortedSet<ItemId>,
}

/// Where an issue is in its cycle, with the data each stage may hold (plan rule 3): a checkout
/// only while it is open or at a step before `merge`, a dispatch only at such a step, never at
/// `merge`, `done` or `superseded`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// `open`.
    Open {
        /// The checkout, when the issue is checked out.
        checkout: Option<Checkout>,
    },
    /// A step from `claim` to `pull_request`; never `merge`, which is [`Stage::Merge`].
    Step {
        /// The step.
        step: IssueStep,
        /// The checkout, when the issue is checked out.
        checkout: Option<Checkout>,
        /// The open dispatch, at most one.
        dispatch: Option<Dispatch>,
    },
    /// `merge`.
    Merge,
    /// `done`.
    Done,
    /// `superseded`.
    Superseded,
}

impl Stage {
    /// The stage of `state`, keeping the checkout and the dispatch of `self` where the new stage
    /// may hold them.
    #[must_use]
    pub fn moved_to(self, state: IssueState) -> Self {
        let (checkout, dispatch) = self.into_parts();
        match state {
            IssueState::Open => Self::Open { checkout },
            IssueState::Step(IssueStep::Merge) => Self::Merge,
            IssueState::Step(step) => Self::Step {
                step,
                checkout,
                dispatch,
            },
            IssueState::Done => Self::Done,
            IssueState::Superseded => Self::Superseded,
        }
    }

    /// The checkout and the dispatch the stage holds.
    fn into_parts(self) -> (Option<Checkout>, Option<Dispatch>) {
        match self {
            Self::Open { checkout } => (checkout, None),
            Self::Step {
                checkout, dispatch, ..
            } => (checkout, dispatch),
            Self::Merge | Self::Done | Self::Superseded => (None, None),
        }
    }

    /// `issue_state`.
    #[must_use]
    pub const fn state(&self) -> IssueState {
        match self {
            Self::Open { .. } => IssueState::Open,
            Self::Step { step, .. } => IssueState::Step(*step),
            Self::Merge => IssueState::Step(IssueStep::Merge),
            Self::Done => IssueState::Done,
            Self::Superseded => IssueState::Superseded,
        }
    }

    /// The checkout, when the issue is checked out.
    #[must_use]
    pub const fn checkout(&self) -> Option<&Checkout> {
        match self {
            Self::Open { checkout } | Self::Step { checkout, .. } => checkout.as_ref(),
            Self::Merge | Self::Done | Self::Superseded => None,
        }
    }

    /// The open dispatch.
    #[must_use]
    pub const fn dispatch(&self) -> Option<&Dispatch> {
        match self {
            Self::Step { dispatch, .. } => dispatch.as_ref(),
            Self::Open { .. } | Self::Merge | Self::Done | Self::Superseded => None,
        }
    }

    /// Sets the checkout where the stage may hold one; returns whether it could.
    pub fn set_checkout(&mut self, to: Option<Checkout>) -> bool {
        match self {
            Self::Open { checkout } | Self::Step { checkout, .. } => {
                *checkout = to;
                true
            }
            Self::Merge | Self::Done | Self::Superseded => to.is_none(),
        }
    }

    /// Takes the open dispatch, closing it.
    pub fn take_dispatch(&mut self) -> Option<Dispatch> {
        match self {
            Self::Step { dispatch, .. } => dispatch.take(),
            Self::Open { .. } | Self::Merge | Self::Done | Self::Superseded => None,
        }
    }

    /// Opens `to` as the dispatch where the stage may hold one; returns whether it could.
    pub fn set_dispatch(&mut self, to: Dispatch) -> bool {
        match self {
            Self::Step { dispatch, .. } => {
                *dispatch = Some(to);
                true
            }
            Self::Open { .. } | Self::Merge | Self::Done | Self::Superseded => false,
        }
    }
}

/// The key of a hold: its reason and, for a hold `question`, its gate (plan rule 3; invariant 3).
pub type HoldKey = (HoldReason, Option<GateRef>);

/// A hold of an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    /// The code of a hold `reconciliation_required`, from the `reconciliation_required` that
    /// preceded its `issue_blocked`.
    pub code: Option<ReconciliationCode>,
}

/// The pull request of an issue (field `pull_request`; final check 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// Its number on the tracker.
    pub number: PullRequestNumber,
    /// `head_sha`, the recorded head.
    pub head: Head,
    /// `heads`: every head that a row recorded as the recorded head, in order, a head recorded
    /// again appended again; the recorded head is the last entry (invariant 10).
    pub heads: Heads,
    /// `head_pending`.
    pub head_pending: bool,
    /// `seen_checks`: for each head of `heads` other than the recorded head, the conclusions
    /// that `checks` held when it was last the recorded head, with the runs at it since.
    pub seen_checks: BTreeMap<Head, Checks>,
}

/// The heads of a pull request (field `heads`): their order, a head recorded again appended
/// again, and the set of its members, kept with the order so that whether a head is in `heads`
/// is one lookup, logarithmic in the distinct heads, never a scan of every push.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heads {
    /// The heads in the order they were recorded.
    order: Vec<Head>,
    /// The distinct heads of `order`.
    members: BTreeSet<Head>,
}

impl Heads {
    /// Appends `head`, the new recorded head.
    pub fn push(&mut self, head: Head) {
        self.order.push(head);
        self.members.insert(head);
    }

    /// Whether `head` is in `heads`.
    #[must_use]
    pub fn contains(&self, head: Head) -> bool {
        self.members.contains(&head)
    }

    /// The heads in the order they were recorded.
    #[must_use]
    pub fn as_slice(&self) -> &[Head] {
        &self.order
    }

    /// The distinct heads, in their order as heads.
    #[must_use]
    pub const fn members(&self) -> &BTreeSet<Head> {
        &self.members
    }
}

impl FromIterator<Head> for Heads {
    fn from_iter<I: IntoIterator<Item = Head>>(iter: I) -> Self {
        let mut heads = Self::default();
        for head in iter {
            heads.push(head);
        }
        heads
    }
}

/// The pull request that I25 cleared, kept so that I26 restores it (invariant 9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedPullRequest {
    /// The pull request.
    pub pull_request: PullRequest,
    /// `checks` at its head.
    pub checks: Checks,
}

/// The changed paths of the latest `branch_changes_observed` of the branch of an issue, and the
/// head they were observed at; the parts of one observation are joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedPaths {
    /// The head.
    pub head: Head,
    /// The paths, every part so far.
    pub paths: BTreeSet<ProjectPath>,
}

/// The state of the merge gate of an issue, which the merge of I18 reads. An opened gate keeps
/// its reference while it is pending or approved, so that a new head or a failed required check
/// withdraws it with `gate_withdrawn` (I20, I22, I39); a waived gate has no `gate_opened`, so it
/// has nothing to withdraw ((p) of T7a, decided by the maintainer on 2026-12-23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeGate {
    /// No merge gate is opened or waived.
    None,
    /// Opened and pending.
    Pending(GateRef),
    /// Opened and approved.
    Approved(GateRef),
    /// Waived (I17).
    Waived,
}

impl MergeGate {
    /// The merge gate is approved or waived, which the merge of I18 needs.
    #[must_use]
    pub const fn passed(&self) -> bool {
        matches!(self, Self::Approved(_) | Self::Waived)
    }

    /// The opened gate, pending or approved, that a withdrawal names; none for a waived gate or
    /// no gate.
    #[must_use]
    pub const fn opened(&self) -> Option<&GateRef> {
        match self {
            Self::Pending(at) | Self::Approved(at) => Some(at),
            Self::None | Self::Waived => None,
        }
    }
}

/// The state of one issue (section Machines and state, the table of the fields of an issue).
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields of the specification, each one fact of the issue"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// `issue_state` with the checkout and the dispatch its stage may hold.
    pub stage: Stage,
    /// `holds`, keyed by `(reason, gate)`.
    pub holds: BTreeMap<HoldKey, Hold>,
    /// The code of the latest `reconciliation_required` of the issue, which its next
    /// `issue_blocked` of that reason holds.
    pub reconciliation: Option<ReconciliationCode>,
    /// `closed_pull_request`.
    pub closed_pull_request: Option<ClosedPullRequest>,
    /// `turns`.
    pub turns: u64,
    /// `attempt`, from 1.
    pub attempt: u64,
    /// `failures`: for each check name, the consecutive attempts on which it failed.
    pub failures: BTreeMap<ToolName, u64>,
    /// `retries`.
    pub retries: u64,
    /// `panel_repeated`.
    pub panel_repeated: bool,
    /// `verifiers`: the agents of the lenses dispatched in the current review step, and those of
    /// `build` and `counter_review`.
    pub verifiers: BTreeSet<Agent>,
    /// The lenses of the current review step whose result completed, in the order of R49: the
    /// next dispatch of `review` is of the lens that follows them (R8, R11, R49). A lens whose
    /// dispatch failed or whose result was rejected is not counted, so that its repetition is of
    /// the same lens (R8, Q12). Cleared in one place, the implementation of
    /// [`Cycle::set_state`] for `Issue`, whenever the state of the
    /// issue changes: a move of a row, the return of a refutation (I52) or the resumption of R91
    /// (I2).
    pub lenses_completed: usize,
    /// The dispatches of `review` of the current pass, which the verification reserve bounds
    /// (section Limits and budgets, Units). Cleared with `lenses_completed`, in the same place,
    /// so that a later pass of `review` has a reserve of its own.
    pub review_dispatches: u64,
    /// `pull_request`.
    pub pull_request: Option<PullRequest>,
    /// `checks` of `pull_request`: the conclusions at the recorded head.
    pub checks: Checks,
    /// `pending_checks`.
    pub pending_checks: BTreeMap<Head, Checks>,
    /// `changed_paths`.
    pub changed_paths: Option<ChangedPaths>,
    /// `verified_head`.
    pub verified_head: Option<Head>,
    /// `pull_request_step_completed`.
    pub pull_request_step_completed: bool,
    /// `pull_request_pass_completed`.
    pub pull_request_pass_completed: bool,
    /// `checklist`, at the position of the number of each identifier, `C<k>` at `k - 1`.
    pub items: Vec<ItemView>,
    /// The target of each item of the checklist, at the position of its item: the check of a
    /// `command` item (R87), the `covers` of a `test` item and the target of a `requirement`
    /// item, which the coverage of the task reads (R24, R97).
    pub item_targets: Vec<ItemTarget>,
    /// The items refuted by the result being applied, by position, until its `step_completed`
    /// returns the issue (I52).
    pub refuted: BTreeSet<usize>,
    /// `items_due` of the open dispatch of `review`: positions in `items`.
    pub items_due: BTreeSet<usize>,
    /// `cancelled_dispatches`, each with its session (R75).
    pub cancelled_dispatches: BTreeMap<DispatchRef, Option<SessionId>>,
    /// `lane_yielded` (R89).
    pub lane_yielded: bool,
    /// `accepted_overlaps`: the pairs of a lane and a path accepted by the answer `proceed`
    /// (R85).
    pub accepted_overlaps: BTreeSet<(ToolName, ProjectPath)>,
    /// `awaited_lane`: the lane of a question `lane_overlap` answered `wait`, until the next
    /// checkout of the issue (R85).
    pub awaited_lane: Option<ToolName>,
    /// `base_moved` (R91).
    pub base_moved: bool,
    /// `checks_wait` (R38).
    pub checks_wait: Option<ChecksWait>,
    /// `agent_questions` (R83).
    pub agent_questions: u64,
    /// `no_unit_acknowledged` (R49).
    pub no_unit_acknowledged: bool,
    /// The merge gate of the issue.
    pub merge_gate: MergeGate,
    /// The provider tokens of the executor calls of the issue (R74).
    pub provider_tokens: ProviderTokens,
    /// The commit of each head the issue met, at the index of its [`Head`].
    pub shas: Vec<CommitSha>,
    /// The head of each commit of [`Issue::shas`], the lookup built once.
    pub head_index: BTreeMap<CommitSha, Head>,
    /// The agents that ran a dispatch of each executor step of the issue, in every pass (R49,
    /// R81).
    pub ran: BTreeMap<IssueStep, BTreeSet<Agent>>,
    /// The branch and the worktree derived at the first claim, which later claims reuse (R20;
    /// section Names of a checkout).
    pub names: Option<(ToolName, ToolName)>,
    /// The latest hand-over recorded for the issue, which its next claim names in `resumed_from`
    /// (I2).
    pub latest_handover: Option<HandoverId>,
}

impl Default for Issue {
    /// An issue at `open`, not checked out, with no hold, no pull request and no checklist, at
    /// its first attempt.
    fn default() -> Self {
        Self {
            stage: Stage::Open { checkout: None },
            holds: BTreeMap::new(),
            reconciliation: None,
            closed_pull_request: None,
            turns: 0,
            attempt: 1,
            failures: BTreeMap::new(),
            retries: 0,
            panel_repeated: false,
            verifiers: BTreeSet::new(),
            lenses_completed: 0,
            review_dispatches: 0,
            ran: BTreeMap::new(),
            names: None,
            latest_handover: None,
            pull_request: None,
            checks: Checks::new(),
            pending_checks: BTreeMap::new(),
            changed_paths: None,
            verified_head: None,
            pull_request_step_completed: false,
            pull_request_pass_completed: false,
            items: Vec::new(),
            item_targets: Vec::new(),
            refuted: BTreeSet::new(),
            items_due: BTreeSet::new(),
            cancelled_dispatches: BTreeMap::new(),
            lane_yielded: false,
            accepted_overlaps: BTreeSet::new(),
            awaited_lane: None,
            base_moved: false,
            checks_wait: None,
            agent_questions: 0,
            no_unit_acknowledged: false,
            merge_gate: MergeGate::None,
            provider_tokens: ProviderTokens::new(0),
            shas: Vec::new(),
            head_index: BTreeMap::new(),
        }
    }
}

impl Issue {
    /// Closes the open dispatch and returns it; `items_due`, which belongs to the open dispatch
    /// of `review` (R70), is cleared with it.
    pub fn close_dispatch(&mut self) -> Option<Dispatch> {
        self.items_due.clear();
        self.stage.take_dispatch()
    }

    /// `issue_state`.
    #[must_use]
    pub const fn state(&self) -> IssueState {
        self.stage.state()
    }

    /// The head that the issue would meet next: the index after the last commit it met, which
    /// no recorded fact names yet. The one definition of a fresh head of the issue.
    #[must_use]
    pub fn next_head(&self) -> Head {
        Head(u32::try_from(self.shas.len()).unwrap_or(u32::MAX))
    }

    /// The head of `sha`, met now when the issue has not met it before: the index of the commit
    /// in the order in which the issue first meets it, the one lookup of a commit.
    pub fn head_of(&mut self, sha: &CommitSha) -> Head {
        if let Some(head) = self.head_index.get(sha) {
            return *head;
        }
        let head = self.next_head();
        self.shas.push(sha.clone());
        self.head_index.insert(sha.clone(), head);
        head
    }

    /// The head that `sha` is for the issue, without meeting it: the head it met, or the next head
    /// it would meet ([`Issue::next_head`]). The one reading of the head an input names, for a
    /// result and for an observation alike.
    #[must_use]
    pub fn head_named(&self, sha: &CommitSha) -> Head {
        self.head_index
            .get(sha)
            .copied()
            .unwrap_or_else(|| self.next_head())
    }

    /// The commit of `head`, the inverse of [`Issue::head_of`]; none for a head the issue has not
    /// met.
    #[must_use]
    pub fn sha_of(&self, head: Head) -> Option<&CommitSha> {
        self.shas.get(usize::try_from(head.0).ok()?)
    }

    /// Whether an item stays refuted: `refuted` holds the items of the result being applied
    /// until its `step_completed` returns the issue (I52), so it is empty once a decision is
    /// complete, and the contract of the state leaves it out. The one predicate of that rule,
    /// which the conversion to the contract checks (#528, review of pull request 536). It is not
    /// an invariant of R56, which holds after every event, between those two included.
    #[must_use]
    pub fn refutation_pending(&self) -> bool {
        !self.refuted.is_empty()
    }

    /// Whether the issue holds a hold of `reason`.
    #[must_use]
    pub fn holds_reason(&self, reason: HoldReason) -> bool {
        self.holds.keys().any(|(r, _)| *r == reason)
    }

    /// Removes every hold of `reason`; returns whether one was held.
    pub fn remove_holds(&mut self, reason: HoldReason) -> bool {
        let before = self.holds.len();
        self.holds.retain(|(r, _), _| *r != reason);
        before != self.holds.len()
    }
}

impl Cycle for Issue {
    type Checks = Checks;

    fn state(&self) -> IssueState {
        self.stage.state()
    }

    fn set_state(&mut self, state: IssueState) {
        if state != self.state() {
            // A new review step, or a later pass of `review` (R49; section Limits and budgets,
            // Units).
            self.lenses_completed = 0;
            self.review_dispatches = 0;
        }
        let held = std::mem::replace(&mut self.stage, Stage::Done);
        self.stage = held.moved_to(state);
    }

    cycle_fields!();

    fn clear_merge_gate(&mut self) {
        self.merge_gate = MergeGate::None;
    }

    fn recorded_head(&self) -> Option<Head> {
        self.pull_request.as_ref().map(|pr| pr.head)
    }

    fn no_checks(&self) -> Checks {
        Checks::new()
    }

    /// The state records a pull request only with its number (`pull_request_opened`), so a head
    /// is recorded only on a recorded pull request.
    fn move_head(&mut self, head: Head) {
        if let Some(pr) = self.pull_request.as_mut() {
            pr.head = head;
            pr.heads.push(head);
        }
    }
}

/// The state of the engine: the recorded configuration, the plan, the sessions, the gates, the
/// issues, the identities of the recorded observations and commands, and the last event (section
/// Machines and state).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// The last event applied (R1; invariant 8).
    pub last: Option<LastEvent>,
    /// The hash of each event of the current segment, with its `seq` (section Revisions).
    pub segment: BTreeMap<Sha256, Seq>,
    /// The recorded approvers, limits and budgets (`limits_set`).
    pub settings: Option<Settings>,
    /// The recorded policy (`policy_set`).
    pub policy: Option<Policy>,
    /// The plan as last observed.
    pub plan: Plan,
    /// The sessions.
    pub sessions: BTreeMap<SessionId, Session>,
    /// The gates, by the hash of their `gate_opened`.
    pub gates: BTreeMap<GateRef, Gate>,
    /// The issues.
    pub issues: BTreeMap<IssueNumber, Issue>,
    /// The recorded `external_id` values; it grows with the ledger (counter-review item 63).
    pub external_ids: BTreeSet<ExternalId>,
    /// The events each command caused, by the `input_hash` of the command and the session of
    /// its events, none for a command without a session (SPEC-0003 R52): one command sent by two
    /// sessions has one entry in each.
    pub commands: Commands,
    /// The budget scopes exhausted, as the pair of their kind and their identifier.
    pub exhausted: BTreeSet<(BudgetKind, ScopeId)>,
    /// `unassigned_provider_tokens`: the provider tokens recorded with no budget scope; always
    /// present, 0 when none is unassigned (final check 2).
    pub unassigned_provider_tokens: ProviderTokens,
    /// The identity of each agent the state met, at the index of its [`Agent`].
    pub agents: Vec<AgentIdentity>,
    /// The agent of each identity of [`State::agents`], the lookup built once.
    pub agent_index: BTreeMap<AgentIdentity, Agent>,
    /// The `seq` of the last event whose header names each issue: the subject of a command of
    /// that issue (section Revisions).
    pub issue_touched: BTreeMap<IssueNumber, Seq>,
    /// The `seq` of the last event that touched the project (section Revisions, table Subjects of
    /// commands).
    pub project_touched: Option<Seq>,
    /// The `seq` of the last `checkout_acquired`, `checkout_released` or `session_ended` of each
    /// session (section Revisions).
    pub session_touched: BTreeMap<SessionId, Seq>,
}

impl State {
    /// The agent of `identity`, met now when the state has not met it before: the index of
    /// the identity in the order in which the state first meets it, the one lookup of an agent.
    pub fn agent_of(&mut self, identity: &AgentIdentity) -> Agent {
        if let Some(agent) = self.agent_index.get(identity) {
            return *agent;
        }
        let agent = Agent(u32::try_from(self.agents.len()).unwrap_or(u32::MAX));
        self.agents.push(identity.clone());
        self.agent_index.insert(identity.clone(), agent);
        agent
    }

    /// The required checks of the recorded policy, in its order; none without a policy.
    #[must_use]
    pub fn required_checks(&self) -> Vec<ToolName> {
        self.policy
            .as_ref()
            .map(|p| p.rules.required_checks.items().to_vec())
            .unwrap_or_default()
    }

    /// The question a gate asks, when it is a question gate of the state.
    #[must_use]
    pub fn question_of(&self, gate: &GateRef) -> Option<HeldQuestion> {
        self.gates.get(gate).and_then(|g| g.question)
    }

    /// Whether a gate that names `issue` is pending.
    #[must_use]
    pub fn gate_pending(&self, issue: IssueNumber) -> bool {
        self.gates
            .values()
            .any(|g| g.issue == Some(issue) && g.standing == GateStanding::Pending)
    }

    /// The category of a held question, when it has one.
    #[must_use]
    pub const fn category(question: HeldQuestion) -> Option<QuestionCategory> {
        match question {
            HeldQuestion::Of(category) => Some(category),
            HeldQuestion::NoCoverageUnit => None,
        }
    }
}
