//! The model step of the effects (plan rule 10, Model; task T15): the state and the recorded
//! events that the row an input selects gives on the model of one issue, with the rows it chains,
//! and the check that each lands in the columns To and Recorded of its row.
//!
//! The step reads the table as `decide` and `apply` will (T6a to T7c): the row comes from the
//! selection of the core ([`select`] and [`outcome`]); a column that names several outcomes is resolved by the
//! clause the specification writes for it, a chained row is the one that the selection gives in
//! the state the issue has reached, and the move of I39 at once is the shared step of `apply`
//! (section The functions of the core). It is a test oracle, never shipped.
//!
//! What the model does not hold is recorded as a group, never guessed: the checklist events, the
//! artifact transitions, the events of the resolution of a gate and those of the row of an
//! approval are leaves without an event; an event written "for each" of a list the model does not
//! hold (a ruling, an accepted status change, a stale unit, a moved issue) is recorded once, and
//! one written for each of a list it holds (the required checks of I16 and I17) is recorded once
//! when the list has an entry and not at all when it is empty. The counters are where they stand
//! against their limits: the step reports the counter effects it applies ([`Step::counted`]),
//! and the search decides whether a limit is reached.
//!
//! The clauses the table does not hold yet: each is written in the specification at its row and
//! applied here, while the table holds the row without it (`Effect::If` and `Record::If` hold the
//! two of I15 only). Task T5 moves them into the table, and the facts they read into the views,
//! before `apply`. The events they make conditional are [`CONDITIONAL`].
//!
//! 1. R31: `issue_unblocked` only when the input removed the last hold, last, never by a chained
//!    row (every row that lists it).
//! 2. I2: `build`, with the resumption of R91, only for an issue released without a pull request
//!    whose base moved, at `build` or later.
//! 3. I6: `checklist` when the tier skips `counter_review` (R25).
//! 4. I10: `pull_request` when the tier skips `review`, the changed paths are recorded at the
//!    head it verified and R72 allows the skip.
//! 5. I13: `pull_request` at the last lens; the checklist events of the `review` items only then,
//!    and with I16 and I17 `checklist_items_defined` only while the checklist holds no item of the
//!    phase `review` of their kind (`review_items_defined`; #358, decided by the maintainer on
//!    2026-12-18, once per kind on 2026-12-19).
//! 6. I10, I13: `pull_request_pass_completed` cleared only on the move to `pull_request`.
//! 7. I15: `pull_request` from `merge`.
//! 8. I16, I17: the checklist events one per required check, none without one.
//! 9. I19: `pull_request_review_submitted` when it is the input.
//! 10. I20, I22, I24, I25, I34, I39: `gate_withdrawn` for a pending gate (I20 at `merge`; I25,
//!     #358, decided by the maintainer on 2026-12-18).
//! 11. I23: `pull_request_checks_completed` for a check run only.
//! 12. I24, I25, I34, I44: `checkout_released` if checked out.
//! 13. I26: the pull request restored, the row of a moved head, its own target, the move of R49
//!     with its `step_completed`, then the row of the checks when the row of the moved head
//!     chained none (#358, decided by the maintainer on 2026-12-18).
//! 14. I32: the hold the input names removed, or every hold a person may remove for an
//!     `unblock_requested` naming none, with the effect of the option of an answer (`retry`,
//!     `stop`, `proceed`, `rebuild`, `wait`, the question of I38 at `review`; #359), the target of
//!     the table Holds, the move of R49 with
//!     its `step_completed`, `approval_recorded` for the code `status_change_unapproved`; then the
//!     shared move of I39, which its row declares (#358, decided by the maintainer on 2026-12-18).
//! 15. I43, I48: the question of I46 withdrawn, with `gate_withdrawn` and its hold, only while it
//!     is pending (column Recorded).
//! 16. I43, I48, I50: the hold `reconciliation_required` removed only with the code
//!     `status_change_unapproved` (R79).
//! 17. I44: the row of the checks only at `verified_head` with no head pending; the move of I39
//!     under `moved_after_verify`.
//! 18. I46: the hold `question` it enters is the question of I46, which I43 and I48 withdraw.
//! 19. I31: `attempt_failed`, with an attempt toward the limits of R27 and I12 at them, only
//!     when the expired lease closes a dispatch (#359, decided by the maintainer on 2026-12-19).
//! 20. I52: the step that checked the earliest refuted item; `verified_head` cleared only for a
//!     step before `verify`; the items of R71 reopened; `attempt_failed` only for `build`; I12 in
//!     its place at the limits of R27.
//! 21. I53: the row that the observation selects without its conflict, then the holds and the
//!     events of R79 and R85, each by its fact, both when both hold, `issue_blocked` once (#358,
//!     decided by the maintainer on 2026-12-18).
//! 22. I12: `build` from `build` or a later state, otherwise the state the issue is in (#359,
//!     decided by the maintainer on 2026-12-19).
//! 23. I12, I27, I37, I38, I46, I53: the category of the question each holds the issue with
//!     ([`question_of`]), each category held once: the hold `question` is keyed by its gate.
//! 24. I32: the holds a person may remove with an `unblock_requested` naming none
//!     ([`PERSON_REMOVES`], the column "A person may remove it" of the table Holds, kept equal to
//!     it by `tests/process/test_state_table.py`).

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::{
    ChecklistItemChecked, ChecklistItemConfirmed, ChecklistItemsDefined,
};
use wayloop_schemas::event::kinds::{
    CheckConclusion, CheckoutReleased, PullRequestChecksCompleted, PullRequestOpened,
    PullRequestReviewSubmitted, PullRequestSynchronized,
};
use wayloop_schemas::event::machine::{
    ApprovalRecorded, AttemptFailed, BranchChangesObserved, GateOpened, GateWaived, GateWithdrawn,
    InputName, IssueBlocked, IssueUnblocked, ReconciliationRequired, StepCompleted,
};
use wayloop_schemas::event::{EventKind, Payload};
use wayloop_schemas::state::{
    CyclePhase, EvidenceKind, HoldReason, IssueState, QuestionCategory, RiskTier,
};

use super::super::checklist::{confirmation, phase_of, review_items_defined, review_skip_allowed};
use super::super::conditions::{ConditionId, after_run};
use super::super::profiles::GateClass;
use super::super::selection::{Outcome, Selected, outcome, select};
use super::super::transitions::{
    Before, Effect, InputKind, Record, Source, Target, Transition, TransitionId, row,
};
use super::super::view::{
    Answer, AnswerOption, Head, InputView, IssueView, ItemState, ItemView, PullRequestView,
};
use super::model::{H1, checked_at, opened_at};

/// The conclusions of the required checks at one head, one per check of the recorded policy.
type Conclusions = Vec<Option<CheckConclusion>>;

/// The events that a row records only under a clause the table does not hold yet (module
/// documentation): the completeness check of [`check`] does not require them. `issue_unblocked`
/// is conditional in every row (clause 1).
pub(crate) const CONDITIONAL: &[(TransitionId, EventKind)] = &[
    (TransitionId::I13, <ChecklistItemsDefined as Payload>::KIND),
    (TransitionId::I13, <ChecklistItemChecked as Payload>::KIND),
    (TransitionId::I13, <ChecklistItemConfirmed as Payload>::KIND),
    (TransitionId::I16, <ChecklistItemsDefined as Payload>::KIND),
    (TransitionId::I16, <ChecklistItemChecked as Payload>::KIND),
    (TransitionId::I16, <ChecklistItemConfirmed as Payload>::KIND),
    (
        TransitionId::I19,
        <PullRequestReviewSubmitted as Payload>::KIND,
    ),
    (TransitionId::I20, <GateWithdrawn as Payload>::KIND),
    (TransitionId::I22, <GateWithdrawn as Payload>::KIND),
    (TransitionId::I24, <GateWithdrawn as Payload>::KIND),
    (TransitionId::I25, <GateWithdrawn as Payload>::KIND),
    (TransitionId::I34, <GateWithdrawn as Payload>::KIND),
    (TransitionId::I39, <GateWithdrawn as Payload>::KIND),
    (
        TransitionId::I23,
        <PullRequestChecksCompleted as Payload>::KIND,
    ),
    (TransitionId::I24, <CheckoutReleased as Payload>::KIND),
    (TransitionId::I25, <CheckoutReleased as Payload>::KIND),
    (TransitionId::I34, <CheckoutReleased as Payload>::KIND),
    (TransitionId::I44, <CheckoutReleased as Payload>::KIND),
    (TransitionId::I26, <StepCompleted as Payload>::KIND),
    (TransitionId::I32, <StepCompleted as Payload>::KIND),
    (TransitionId::I32, <ApprovalRecorded as Payload>::KIND),
    (TransitionId::I31, <AttemptFailed as Payload>::KIND),
    (TransitionId::I32, <AttemptFailed as Payload>::KIND),
    (TransitionId::I43, <GateWithdrawn as Payload>::KIND),
    (TransitionId::I48, <GateWithdrawn as Payload>::KIND),
    (TransitionId::I52, <AttemptFailed as Payload>::KIND),
    (TransitionId::I53, <ReconciliationRequired as Payload>::KIND),
    (TransitionId::I53, <IssueBlocked as Payload>::KIND),
    (TransitionId::I53, <GateOpened as Payload>::KIND),
    (TransitionId::I53, <GateWaived as Payload>::KIND),
];

/// A pull request cleared by I25 and kept in `closed_pull_request`, with what I26 restores.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Closed {
    /// The pull request with its head, `heads` and `head_pending`.
    pub(crate) pull_request: PullRequestView,
    /// `checks` at its head.
    pub(crate) checks: Conclusions,
    /// `seen_checks`, a member of the pull request.
    pub(crate) seen_checks: BTreeMap<Head, Conclusions>,
}

/// The model of one issue that the step reads and changes: its view, and the fields of the state
/// that no predicate reads and that an effect or a later row of the same input does.
#[expect(
    clippy::struct_excessive_bools,
    reason = "a model is a set of facts, each one boolean read by one clause of the table"
)]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ModelIssue {
    /// What the predicates read.
    pub(crate) view: IssueView,
    /// `seen_checks` of the recorded pull request.
    pub(crate) seen_checks: BTreeMap<Head, Conclusions>,
    /// `pending_checks` (I47).
    pub(crate) pending_checks: BTreeMap<Head, Conclusions>,
    /// `closed_pull_request` (I25, I26).
    pub(crate) closed: Option<Closed>,
    /// `base_moved` (R91, I2).
    pub(crate) base_moved: bool,
    /// The tier skips `counter_review` (R25, I6).
    pub(crate) counter_review_skipped: bool,
    /// The question of I46 is pending: the hold `question` of the issue is the one I46 entered.
    pub(crate) no_unit_question_pending: bool,
    /// `no_unit_acknowledged` (R49).
    pub(crate) no_unit_acknowledged: bool,
    /// The hold `reconciliation_required` has the code `status_change_unapproved` (R79).
    pub(crate) status_change_hold: bool,
    /// The categories of the questions held, in order and each once, the question of I46 apart:
    /// the hold `question` is held while one remains or the question of I46 is pending (a hold
    /// is keyed by its gate).
    pub(crate) questions: Vec<QuestionCategory>,
    /// `awaited_lane` is set (R85, the answer `wait`).
    pub(crate) awaited_lane: bool,
    /// For each item of the checklist, the step whose result checked it (R71, I52); none for a
    /// state that [`possible`](super::model::possible) leaves out.
    pub(crate) item_steps: Vec<Option<IssueStep>>,
}

impl ModelIssue {
    /// The model of `view`, every other field at its initial value; a hold `pull_request_closed`
    /// keeps the recorded pull request, or one at the head `H1`, in `closed_pull_request`
    /// (invariant 9).
    pub(crate) fn from_view(view: IssueView) -> Self {
        let held_question = view.holds.contains(&HoldReason::Question);
        let item_steps = view
            .items
            .iter()
            .map(|i| checked_at(i.phase, view.state))
            .collect();
        let closed = view
            .holds
            .contains(&HoldReason::PullRequestClosed)
            .then(|| Closed {
                pull_request: view.pull_request.clone().unwrap_or_else(|| opened_at(H1)),
                checks: view.checks.clone(),
                seen_checks: BTreeMap::new(),
            });
        Self {
            view,
            seen_checks: BTreeMap::new(),
            pending_checks: BTreeMap::new(),
            closed,
            base_moved: false,
            counter_review_skipped: false,
            no_unit_question_pending: false,
            no_unit_acknowledged: false,
            status_change_hold: false,
            // A question held in a view: one of the category `decision`, unless the question of
            // I46 is set pending after.
            questions: if held_question {
                vec![QuestionCategory::Decision]
            } else {
                Vec::new()
            },
            awaited_lane: false,
            item_steps,
        }
    }

    /// Sets each fact of the model that the views do not hold as `on` says, as far as the state
    /// allows it: the question of I46 pending only at `review` while a hold `question` is held,
    /// `no_unit_acknowledged` only at `review` and not while that question is pending, the code
    /// `status_change_unapproved` only on a hold `reconciliation_required`.
    pub(crate) fn set_extras(&mut self, on: impl Fn(Extra) -> bool) {
        let at_review = self.view.state == IssueState::Step(IssueStep::Review);
        let held = |reason| self.view.holds.contains(&reason);
        self.no_unit_question_pending =
            on(Extra::NoUnitQuestionPending) && at_review && held(HoldReason::Question);
        self.no_unit_acknowledged =
            on(Extra::NoUnitAcknowledged) && at_review && !self.no_unit_question_pending;
        if self.no_unit_question_pending {
            self.questions.clear();
        }
        self.status_change_hold =
            on(Extra::StatusChangeHold) && held(HoldReason::ReconciliationRequired);
        if self.no_unit_question_pending || self.no_unit_acknowledged {
            self.view.no_coverage_unit = true;
        }
        self.view.checked_out |= on(Extra::CheckedOut);
        self.base_moved = on(Extra::BaseMoved);
        self.counter_review_skipped = on(Extra::CounterReviewSkipped);
    }
}

wayloop_schemas::closed_enum! {
    /// A fact of the model that the views do not hold, which the enumeration of the step sets
    /// all false, all true, and each alone.
    pub(crate) enum Extra {
        /// `base_moved`.
        BaseMoved = "base_moved",
        /// The tier skips `counter_review`.
        CounterReviewSkipped = "counter_review_skipped",
        /// The question of I46 is pending.
        NoUnitQuestionPending = "no_unit_question_pending",
        /// `no_unit_acknowledged`.
        NoUnitAcknowledged = "no_unit_acknowledged",
        /// The hold `reconciliation_required` has the code `status_change_unapproved`.
        StatusChangeHold = "status_change_hold",
        /// The issue is checked out, a fact of the view that no clause of a selection reads,
        /// set here so that the rows that release a checkout are seen with one.
        CheckedOut = "checked_out",
    }
}

/// An entry of the column Recorded that the step recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Leaf {
    /// The row whose column Recorded holds it.
    pub(crate) from: TransitionId,
    /// The entry, as the row holds it.
    pub(crate) record: &'static Record,
    /// The event it records; none for a group the model does not hold.
    pub(crate) event: Option<EventKind>,
}

/// A row the step applied, in the order of application.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Applied {
    /// The row.
    pub(crate) row: &'static Transition,
    /// The state of the machine before its target.
    pub(crate) before: Source,
    /// The state it left the machine in.
    pub(crate) after: Source,
    /// The row that chained it, none for the row of the input and for the shared move of I39.
    pub(crate) by: Option<TransitionId>,
    /// The observed event the row did not receive, for a chained row.
    pub(crate) unobserved: Option<InputName>,
}

/// What an input does to the model: its row, the final state, the events recorded and the rows
/// applied.
#[derive(Debug, Clone)]
pub(crate) struct Step {
    /// The row the input takes: I12 in place of I52 at the limits of R27.
    pub(crate) row: TransitionId,
    /// The state the machine ends in.
    pub(crate) state: Source,
    /// The entries recorded, in order.
    pub(crate) records: Vec<Leaf>,
    /// The rows applied, in order.
    pub(crate) applied: Vec<Applied>,
    /// The rows whose events are recorded without the row being applied: the failing row of
    /// I12, and the rows S2 and I31 that I30 and S6 chain for a session.
    pub(crate) contributing: Vec<TransitionId>,
    /// The model after the input.
    pub(crate) model: ModelIssue,
    /// What the step could not decide: a column whose clause selects no outcome or two.
    pub(crate) problems: Vec<String>,
    /// The condition of the shared move of I39 already held before the input, a state that the
    /// move itself makes unreachable.
    pub(crate) moved_before: bool,
    /// The holds of the issue before the input.
    pub(crate) holds_before: BTreeSet<HoldReason>,
    /// The counter effects the step applied, in order (`attempt`, `retries`,
    /// `agent_questions`); those of I31, I32 and I52 only under their clause.
    pub(crate) counted: Vec<Effect>,
}

/// A defect planted in the model step, so that a property of T16 is seen to fail on it before
/// the search runs on the table as written (plan rule 10, Properties; tasks T16, Tests first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Defect {
    /// No defect: the table as written.
    None,
    /// I21 and I22 both selected by a push at `verified_head` while a dispatch is open, as if
    /// I22 lacked its selector on the dispatch (E1).
    OverlappingSelectors,
    /// An unblock of `pull_request_closed` keeps `closed_pull_request` (E2, invariant 9).
    KeepsClosedPullRequest,
    /// I16 selected by a green check run without its condition on `verified_head` (E3).
    MergeAtAnyHead,
    /// I16 selected in place of I54, which holds the issue at `pull_request` while an item is
    /// neither confirmed nor dropped (E9, invariant 11).
    MergeWithOpenItem,
    /// I44 returns the issue to `verify` on the head its result names, which is no new external
    /// head, without counting anything (E5, item (c)).
    UncountedReturn,
    /// The `pull_request` step pushes nothing, no actor pushes outside the engine, and an
    /// expired lease counts no attempt, so the issue waits for an observation of a head never
    /// pushed with no way out (E4, item (b)).
    NothingPushed,
}

/// The step of `input` taken as `on` on `model` in `source`, when the input selects a row whose
/// guards hold; none otherwise.
pub(crate) fn step(
    source: Source,
    on: InputKind,
    model: &ModelIssue,
    input: &InputView,
) -> Option<Step> {
    step_planted(source, on, model, input, Defect::None)
}

/// [`step`] with a planted defect.
pub(crate) fn step_planted(
    source: Source,
    on: InputKind,
    model: &ModelIssue,
    input: &InputView,
    defect: Defect,
) -> Option<Step> {
    let mut chosen = select(source, on, &model.view, input);
    let Outcome::Row(mut id) = outcome(&chosen, source, on, &model.view, input) else {
        return None;
    };
    let planted_merge = match defect {
        Defect::MergeAtAnyHead => {
            matches!(id, TransitionId::I39 | TransitionId::I51)
                && on == InputKind::Input(InputName::PullRequestChecksCompleted)
                && ConditionId::RequiredChecksGreen.holds(&model.view, input)
        }
        Defect::MergeWithOpenItem => id == TransitionId::I54,
        Defect::None
        | Defect::OverlappingSelectors
        | Defect::KeepsClosedPullRequest
        | Defect::UncountedReturn
        | Defect::NothingPushed => false,
    };
    if planted_merge {
        chosen = row(TransitionId::I16)
            .map(|r| Selected {
                row: r,
                failing: None,
            })
            .into_iter()
            .collect();
        id = TransitionId::I16;
    }
    let selected = chosen.into_iter().find(|s| s.row.id == id)?;
    let mut run = Run {
        state: source,
        model: model.clone(),
        records: Vec::new(),
        applied: Vec::new(),
        contributing: Vec::new(),
        problems: Vec::new(),
        removed: false,
        defect,
        counted: Vec::new(),
    };
    let moved_before = run.shared_move_applies();
    let holds_before = model.view.holds.clone();
    let row = run.take(selected, on, input, None);
    if defect == Defect::UncountedReturn && row == TransitionId::I44 {
        run.record_head(input.head);
        run.model.view.verified_head = None;
        run.set_state(at(IssueStep::Verify));
    }
    run.shared_move(None);
    Some(Step {
        row,
        state: run.state,
        records: run.records,
        applied: run.applied,
        contributing: run.contributing,
        model: run.model,
        problems: run.problems,
        moved_before,
        holds_before,
        counted: run.counted,
    })
}

/// The kind of the event that records the observation `name`, for the observations that a row
/// records as its observed event (I39, I43) or that a chained row did not receive.
fn observed(name: InputName) -> Option<EventKind> {
    [
        (
            InputName::PullRequestOpened,
            <PullRequestOpened as Payload>::KIND,
        ),
        (
            InputName::PullRequestSynchronized,
            <PullRequestSynchronized as Payload>::KIND,
        ),
        (
            InputName::PullRequestChecksCompleted,
            <PullRequestChecksCompleted as Payload>::KIND,
        ),
        (
            InputName::PullRequestReviewSubmitted,
            <PullRequestReviewSubmitted as Payload>::KIND,
        ),
        (
            InputName::BranchChangesObserved,
            <BranchChangesObserved as Payload>::KIND,
        ),
    ]
    .into_iter()
    .find_map(|(input, kind)| (input == name).then_some(kind))
}

/// The event an entry records, when it is one event.
fn event_of(record: &Record) -> Option<EventKind> {
    if let Record::Event(kind) = record {
        Some(kind.clone())
    } else {
        None
    }
}

/// Whether `id` withdraws the question of I46 with `review_left`: I43 and I48 while it is pending
/// (clause 15), the one rule of the hold they remove and of the `gate_withdrawn` they record.
fn withdraws_no_unit_question(id: TransitionId, pre: Pre) -> bool {
    matches!(id, TransitionId::I43 | TransitionId::I48) && pre.no_unit_question_pending
}

/// The rows of which I53 applies the one that the observation selects without its conflict: the
/// rows it is evaluated before, read from the table.
fn selected_by_i53() -> &'static [TransitionId] {
    match row(TransitionId::I53).map(|r| r.before) {
        Some(Before::Rows(rows)) => rows,
        Some(Before::None | Before::All) | None => &[],
    }
}

/// Every entry of `records`, those under a clause included, in order.
fn flatten(records: &'static [Record]) -> Vec<&'static Record> {
    let mut out = Vec::new();
    for r in records {
        out.push(r);
        if let Record::If(_, inner) | Record::ForInput(_, inner) = r {
            out.extend(flatten(inner));
        }
    }
    out
}

/// Whether `source` is an issue state at `build` or later.
fn from_build(source: Source) -> bool {
    matches!(source, Source::Issue(s) if s >= IssueState::Step(IssueStep::Build))
}

/// The issue state of a step.
const fn at(step: IssueStep) -> Source {
    Source::Issue(IssueState::Step(step))
}

/// The facts read before a row applies its effects, which its conditional events cite.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the facts a row reads before its effects, each one boolean"
)]
#[derive(Debug, Clone, Copy)]
struct Pre {
    /// The state of the machine.
    source: Source,
    /// The issue is checked out.
    checked_out: bool,
    /// A merge gate is pending: the issue is at `merge` and its gate neither approved nor
    /// waived.
    merge_gate_pending: bool,
    /// A gate of the issue is pending: the merge gate, or the question of a hold `question`.
    gates_pending: bool,
    /// The question of I46 is pending.
    no_unit_question_pending: bool,
    /// A dispatch of the issue is open.
    dispatch_open: bool,
    /// The derived `requirement` items of `review` are defined ([`review_items_defined`]).
    review_requirements: bool,
    /// The derived `command` items of `review` are defined.
    review_commands: bool,
}

/// What the effects of a row read: the input, the facts before the row and its target.
struct Ctx<'a> {
    /// The input kind the row takes.
    on: InputKind,
    /// The input.
    input: &'a InputView,
    /// The facts before the row.
    pre: Pre,
    /// The state the row leaves the machine in.
    target: Source,
}

/// What the walk of the column Recorded of a row reads.
struct Pass<'a> {
    /// The failing row that I12 replaces.
    failing: Option<&'static Transition>,
    /// The input kind the row takes.
    on: InputKind,
    /// The input.
    input: &'a InputView,
    /// The facts before the row.
    pre: Pre,
    /// The row is chained.
    chained: bool,
}

/// The step in progress.
struct Run {
    /// The state of the machine.
    state: Source,
    /// The model.
    model: ModelIssue,
    /// The entries recorded.
    records: Vec<Leaf>,
    /// The rows applied.
    applied: Vec<Applied>,
    /// The rows whose events are recorded without being applied.
    contributing: Vec<TransitionId>,
    /// What the step could not decide.
    problems: Vec<String>,
    /// A hold was removed by the input (R31: `issue_unblocked` when the last one is).
    removed: bool,
    /// The defect planted in the step.
    defect: Defect,
    /// The counter effects applied.
    counted: Vec<Effect>,
}

impl Run {
    /// Whether the effect `attempt` plus one of row `id` applies: for I31 when the expired lease
    /// closes a dispatch (#359, decided by the maintainer on 2026-12-19), for I32 for the answer
    /// `rebuild`, for I52 when the refuted item returns the issue to `build`; always otherwise.
    fn counts_attempt(&self, id: TransitionId, input: &InputView, dispatch_open: bool) -> bool {
        if id == TransitionId::I31 {
            dispatch_open && self.defect != Defect::NothingPushed
        } else if id == TransitionId::I32 {
            rebuilds(input)
        } else if id == TransitionId::I52 {
            self.refuted_step(input) == Some(IssueStep::Build)
        } else {
            true
        }
    }

    /// The facts before a row.
    fn before(&self) -> Pre {
        let v = &self.model.view;
        let merge_gate_pending = self.state == at(IssueStep::Merge) && !v.merge_gate_passed;
        Pre {
            source: self.state,
            checked_out: v.checked_out,
            merge_gate_pending,
            gates_pending: merge_gate_pending || v.holds.contains(&HoldReason::Question),
            no_unit_question_pending: self.model.no_unit_question_pending,
            dispatch_open: v.dispatch_open,
            review_requirements: review_items_defined(v, EvidenceKind::Requirement),
            review_commands: review_items_defined(v, EvidenceKind::Command),
        }
    }

    /// Moves the machine to `state`, the view of the issue with it.
    fn set_state(&mut self, state: Source) {
        self.state = state;
        if let Source::Issue(s) = state {
            self.model.view.state = s;
            if s != IssueState::Step(IssueStep::Review) {
                self.model.no_unit_acknowledged = false;
            }
        }
    }

    /// Takes the row `selected` for `input` as `on`, chained by `by` when a row chains it: I12
    /// in place of I52 when the step of the refuted item is `build` and the limits of R27 are
    /// reached. Returns the row applied.
    fn take(
        &mut self,
        selected: Selected,
        on: InputKind,
        input: &InputView,
        by: Option<TransitionId>,
    ) -> TransitionId {
        let i12 = row(TransitionId::I12);
        if selected.row.id == TransitionId::I52 {
            let unnamed = input.checklist.answers.iter().any(|(at, a)| {
                *a == Answer::Refute && self.model.item_steps.get(*at).copied().flatten().is_none()
            });
            if unnamed {
                self.problems
                    .push("I52: a refuted item with no step that checked it".to_owned());
            }
        }
        if selected.row.id == TransitionId::I32 && rebuilds(input) {
            if let (true, Some(i12)) = (self.model.view.counters.attempts_at_limit, i12) {
                // At the limits of R27, I12 with I32 as its failing row (#359, decided by the
                // maintainer on 2026-12-19): the question answered, the question
                // `repeated_failure` held.
                if let Some(at) = self
                    .model
                    .questions
                    .iter()
                    .position(|q| *q == QuestionCategory::LaneOverlap)
                {
                    self.model.questions.remove(at);
                }
                self.apply(i12, Some(selected.row), on, input, by, by.is_some());
                return TransitionId::I12;
            }
        }
        let lease_at_limits = selected.row.id == TransitionId::I31
            && self.counts_attempt(TransitionId::I31, input, self.model.view.dispatch_open)
            && self.model.view.counters.attempts_at_limit;
        if let (true, Some(i12)) = (lease_at_limits, i12) {
            // An expired lease of a dispatch at the limits of R27: I12 with I31 its failing row
            // (#359, decided by the maintainer on 2026-12-19).
            self.apply(i12, Some(selected.row), on, input, by, by.is_some());
            return TransitionId::I12;
        }
        if let (TransitionId::I52, Some(i12)) = (selected.row.id, i12) {
            let to_build = self.refuted_step(input) == Some(IssueStep::Build);
            if to_build && self.model.view.counters.attempts_at_limit {
                self.apply(i12, Some(selected.row), on, input, by, by.is_some());
                return TransitionId::I12;
            }
        }
        let chained = by.is_some();
        self.apply(selected.row, selected.failing, on, input, by, chained);
        selected.row.id
    }

    /// Applies `r` for `input` as `on`: the checklist part of a result, the effects of its
    /// failing row first (I12), its own, its target, then its records with the rows they chain.
    /// A chained row, by `by` or as the shared move of I39, records neither the observed event
    /// it did not receive nor `issue_unblocked`, which the row of the input records last (R31).
    fn apply(
        &mut self,
        r: &'static Transition,
        failing: Option<&'static Transition>,
        on: InputKind,
        input: &InputView,
        by: Option<TransitionId>,
        chained: bool,
    ) {
        let pre = self.before();
        // The target is read from the state before the effects, which may clear what it reads
        // (`base_moved` for I2).
        let target = self.target(r, on, input, pre);
        let unobserved = by.and(observed(input.input).map(|_| input.input));
        let checklist = Record::ChecklistEvents;
        // I10 records `checklist_item_confirmed` for each item that a passing result confirms.
        if r.records.contains(&checklist)
            || r.id == TransitionId::I10
            || failing.is_some_and(|f| f.records.contains(&checklist))
        {
            self.checklist(input);
        }
        let ctx = Ctx {
            on,
            input,
            pre,
            target,
        };
        if let Some(f) = failing {
            self.contributing.push(f.id);
            self.effects(f, &ctx);
        }
        self.effects(r, &ctx);
        self.later_pass(r.id, pre.source, target);
        self.set_state(target);
        let at = self.applied.len();
        self.applied.push(Applied {
            row: r,
            before: pre.source,
            after: target,
            by,
            unobserved,
        });
        let pass = Pass {
            failing,
            on,
            input,
            pre,
            chained,
        };
        self.derive_review_items(r.id, target);
        if r.id == TransitionId::I26 {
            self.reopen(r, &pass, at);
        } else if r.id == TransitionId::I32 {
            self.holds_removed(r, &pass, at);
        } else {
            self.walk(r, r.records, &pass);
        }
        if r.id == TransitionId::I53 {
            if let Some(entry) = self.applied.get_mut(at) {
                entry.after = self.state;
            }
        }
    }

    /// The derived items of `review` that I13, I16 and I17 check and confirm, defined at the first
    /// of them (section Checklists, Later passes): a `requirement` item when I13 reaches
    /// `pull_request`, a `command` item when I16 or I17 runs under a policy with a required
    /// check, each one item of the model for the group.
    fn derive_review_items(&mut self, id: TransitionId, target: Source) {
        let kind = if id == TransitionId::I13 && target == at(IssueStep::PullRequest) {
            EvidenceKind::Requirement
        } else if matches!(id, TransitionId::I16 | TransitionId::I17)
            && !self.model.view.checks.is_empty()
        {
            EvidenceKind::Command
        } else {
            return;
        };
        let items = &mut self.model.view.items;
        if let Some(item) = items
            .iter_mut()
            .find(|i| i.phase == CyclePhase::Review && i.kind == kind)
        {
            item.state = ItemState::Confirmed;
        } else {
            items.push(ItemView {
                phase: CyclePhase::Review,
                kind,
                state: ItemState::Confirmed,
                checked_by: None,
            });
            self.model.item_steps.push(Some(IssueStep::Build));
        }
    }

    /// The later pass that a return starts (section Checklists, Later passes), applied by
    /// `apply` with no event of its own: a return to `build` from a later state reopens the items
    /// of `development` and `review` (I52 and I2 reopen theirs by their own effects); a return to
    /// `verify` without an attempt (I39, I43) sets the items that `verify` confirms back to
    /// `checked` and reopens those of `review`.
    fn later_pass(&mut self, id: TransitionId, before: Source, target: Source) {
        let returns = matches!((before, target), (Source::Issue(b), Source::Issue(t)) if t < b);
        if !returns || matches!(id, TransitionId::I2 | TransitionId::I52) {
            return;
        }
        if target == at(IssueStep::Build) {
            self.reopen_items(IssueStep::Build);
        } else if target == at(IssueStep::Verify) {
            for item in &mut self.model.view.items {
                let by_verify = confirmation(item.kind, item.phase)
                    .is_some_and(|c| c.at.contains(&TransitionId::I10));
                if item.state == ItemState::Dropped {
                    continue;
                }
                if item.phase == CyclePhase::Review {
                    item.state = ItemState::Open;
                    item.checked_by = None;
                } else if by_verify && item.state == ItemState::Confirmed {
                    item.state = ItemState::Checked;
                }
            }
        }
    }

    /// Reopens the items of R71 for a return to `to`: those of the phase of `to` checked at `to`
    /// or after it, and every item of the later phases (the phases in the order of the cycle).
    fn reopen_items(&mut self, to: IssueStep) {
        let Some(phase) = phase_of(to) else {
            self.problems.push(format!("{to:?}: no cycle phase"));
            return;
        };
        let items = self.model.view.items.iter_mut();
        for (item, by) in items.zip(&self.model.item_steps) {
            // A dropped item is never reopened (R87).
            if item.state == ItemState::Dropped {
                continue;
            }
            let reopens = item.phase > phase
                || (item.phase == phase
                    && by.is_none_or(|by| by >= to)
                    && item.state != ItemState::Open);
            if reopens {
                if by.is_none() && item.phase == phase {
                    self.problems.push(format!(
                        "{:?}: an item with no step that checked it",
                        item.phase
                    ));
                }
                item.state = ItemState::Open;
                item.checked_by = None;
            }
        }
    }

    /// The step that checked the earliest refuted item of `input`, in the order of the issue
    /// states (I52).
    fn refuted_step(&self, input: &InputView) -> Option<IssueStep> {
        input
            .checklist
            .answers
            .iter()
            .filter(|(_, answer)| *answer == Answer::Refute)
            .filter_map(|(at, _)| self.model.item_steps.get(*at).copied().flatten())
            .min()
    }

    /// The state `r` leaves the machine in, from its column To and the clause the specification
    /// writes for a column of several targets; I26, I32 and I53 set theirs as they apply.
    fn target(&mut self, r: &Transition, on: InputKind, input: &InputView, pre: Pre) -> Source {
        let same = pre.source;
        let id = r.id;
        let step = |taken: bool, yes: IssueStep, no: IssueStep| at(if taken { yes } else { no });
        if id == TransitionId::I2 {
            let v = &self.model.view;
            let released = v.pull_request.is_none() && self.model.closed.is_none();
            let built = from_build(same);
            if released && self.model.base_moved && built {
                at(IssueStep::Build)
            } else {
                same
            }
        } else if id == TransitionId::I6 {
            step(
                self.model.counter_review_skipped,
                IssueStep::Checklist,
                IssueStep::CounterReview,
            )
        } else if id == TransitionId::I10 {
            step(
                self.skips_review(input),
                IssueStep::PullRequest,
                IssueStep::Review,
            )
        } else if id == TransitionId::I13 {
            step(input.last_lens, IssueStep::PullRequest, IssueStep::Review)
        } else if id == TransitionId::I15 && same == at(IssueStep::Merge) {
            at(IssueStep::PullRequest)
        } else if id == TransitionId::I12 {
            // A step before `build` keeps the issue at its step (#359, decided by the maintainer
            // on 2026-12-19).
            if from_build(same) {
                at(IssueStep::Build)
            } else {
                same
            }
        } else if id == TransitionId::I52 {
            self.refuted_step(input).map_or(same, at)
        } else if matches!(
            id,
            TransitionId::I15 | TransitionId::I26 | TransitionId::I32 | TransitionId::I53
        ) {
            same
        } else if let [one] = r.to {
            resolve(*one, same).unwrap_or_else(|| {
                self.problems.push(format!(
                    "{id:?} {}: a target the row does not resolve",
                    on.id()
                ));
                same
            })
        } else {
            self.problems
                .push(format!("{id:?} {}: several targets", on.id()));
            same
        }
    }

    /// Whether `verify` moves the issue to `pull_request` (I10): the tier at the head it verified
    /// skips `review` (R25), the changed paths are recorded at that head, and R72 allows the
    /// skip.
    fn skips_review(&self, input: &InputView) -> bool {
        let v = &self.model.view;
        v.tier == RiskTier::Small
            && Head::same(v.changed_paths_at, input.head)
            && review_skip_allowed(v)
    }

    /// Applies the checklist part of a result: the items it declares, then what it does to the
    /// items already declared; a refutation is applied by I52 ([`Effect::ItemsReopened`]).
    fn checklist(&mut self, input: &InputView) {
        let step = self.model.view.step();
        for d in &input.checklist.declared {
            self.model.view.items.push(ItemView {
                phase: d.phase,
                kind: d.kind,
                state: if d.checked {
                    ItemState::Checked
                } else {
                    ItemState::Open
                },
                checked_by: d.checked.then_some(input.agent).flatten(),
            });
            self.model.item_steps.push(step.filter(|_| d.checked));
        }
        for (at, answer) in &input.checklist.answers {
            let (Some(item), Some(by)) = (
                self.model.view.items.get_mut(*at),
                self.model.item_steps.get_mut(*at),
            ) else {
                continue;
            };
            match answer {
                Answer::Check => {
                    item.state = ItemState::Checked;
                    item.checked_by = input.agent;
                    *by = step;
                }
                Answer::Confirm => item.state = ItemState::Confirmed,
                Answer::Refute => {}
            }
        }
    }

    /// Applies the effects of `r`.
    fn effects(&mut self, r: &Transition, ctx: &Ctx<'_>) {
        for effect in r.effects {
            self.effect(*effect, r, ctx);
        }
    }

    /// Holds a question of `category`: each category once, in order, since a second question of
    /// one category adds nothing that a predicate or a property reads and would keep the model
    /// states from closing.
    fn hold_question(&mut self, category: QuestionCategory) {
        if let Err(at) = self.model.questions.binary_search(&category) {
            self.model.questions.insert(at, category);
        }
    }

    /// Removes the hold `question` once no question is held: neither a question of
    /// [`ModelIssue::questions`] nor the question of I46.
    fn release_question(&mut self) {
        if self.model.questions.is_empty() && !self.model.no_unit_question_pending {
            self.remove_hold(HoldReason::Question);
        }
    }

    /// Removes the hold `reason`, noting that the input removed one.
    fn remove_hold(&mut self, reason: HoldReason) {
        if self.model.view.holds.remove(&reason) {
            self.removed = true;
        }
    }

    /// Applies one effect of `r`, under the clause its column To writes for it.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per effect of the table, each a few lines"
    )]
    fn effect(&mut self, effect: Effect, r: &Transition, ctx: &Ctx<'_>) {
        let (on, input, pre, target) = (ctx.on, ctx.input, ctx.pre, ctx.target);
        let id = r.id;
        let n = self.model.view.checks.len();
        let v = &mut self.model.view;
        match effect {
            Effect::CheckedOut => v.checked_out = true,
            Effect::Released => v.checked_out = false,
            Effect::DispatchOpened => v.dispatch_open = true,
            Effect::DispatchClosed | Effect::DispatchCancelled => {
                v.dispatch_open = false;
                v.items_due.clear();
            }
            // I53 enters its holds after the row it selects (R79, R85).
            Effect::Hold(_) if id == TransitionId::I53 => {}
            Effect::Hold(reason) => {
                v.holds.insert(reason);
                if reason == HoldReason::Question {
                    if id == TransitionId::I46 {
                        self.model.no_unit_question_pending = true;
                    } else if let Some(category) = question_of(id, input) {
                        self.hold_question(category);
                    } else {
                        self.problems
                            .push(format!("{id:?}: a question of no category"));
                    }
                }
            }
            Effect::HoldRemoved(HoldReason::Question) => {
                // I43 and I48 withdraw the question of I46 only, while it is pending.
                if withdraws_no_unit_question(id, pre) {
                    self.model.no_unit_question_pending = false;
                    self.release_question();
                }
            }
            Effect::HoldRemoved(HoldReason::ReconciliationRequired) => {
                if self.model.status_change_hold {
                    self.model.status_change_hold = false;
                    self.remove_hold(HoldReason::ReconciliationRequired);
                }
            }
            Effect::HoldRemoved(reason) => self.remove_hold(reason),
            Effect::NamedHoldRemoved => {
                if id == TransitionId::I26 {
                    self.remove_hold(HoldReason::PullRequestClosed);
                }
            }
            Effect::HoldsCleared => {
                v.holds.clear();
                self.model.questions.clear();
                self.model.no_unit_question_pending = false;
                self.model.status_change_hold = false;
            }
            // The counters stand where they are against their limits: the step reports the
            // effects it applied, and the search decides whether a limit is reached.
            Effect::AttemptPlusOne => {
                if self.counts_attempt(id, input, pre.dispatch_open) {
                    self.counted.push(effect);
                }
            }
            Effect::RetriesPlusOne | Effect::AgentQuestionsPlusOne => self.counted.push(effect),
            // No predicate and no row of one issue reads `pull_request_step_completed` in the
            // model (I31 records the task transition it guards as a group).
            Effect::FailuresReset
            | Effect::ReviewAbandoned
            | Effect::LeaseExtended
            | Effect::PullRequestStepCompleted => {}
            Effect::ItemsDueSet => {
                if input.step == Some(IssueStep::Review) {
                    v.items_due = v
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, i)| {
                            i.kind == EvidenceKind::Requirement && i.state == ItemState::Checked
                        })
                        .map(|(at, _)| at)
                        .collect();
                }
            }
            Effect::PullRequestRecorded => {
                if on == InputKind::Input(InputName::PullRequestOpened) {
                    v.pull_request = None;
                    self.model.seen_checks.clear();
                }
            }
            Effect::HeadRecorded => {
                // I26 records the head of the reopen through the row of the moved head.
                if on != InputKind::Chained && id != TransitionId::I26 {
                    self.record_head(input.head);
                }
            }
            Effect::HeadPending => {
                if let Some(pr) = v.pull_request.as_mut() {
                    pr.head_pending = true;
                }
            }
            Effect::HeadPendingCleared if id == TransitionId::I26 => {}
            Effect::HeadPendingCleared => {
                if let Some(pr) = v.pull_request.as_mut() {
                    pr.head_pending = false;
                }
            }
            Effect::ChecksUpdated => {
                if let Some(head) = v.recorded_head() {
                    if input.is_check_run_at(head) {
                        v.checks = after_run(&v.checks, &input.run).collect();
                    }
                }
            }
            Effect::PendingChecksKept | Effect::SeenChecksKept => {
                if let (Some(head), InputName::PullRequestChecksCompleted) =
                    (input.head, input.input)
                {
                    let kept = if effect == Effect::PendingChecksKept {
                        &mut self.model.pending_checks
                    } else {
                        &mut self.model.seen_checks
                    };
                    let held = kept.remove(&head).unwrap_or_else(|| vec![None; n]);
                    kept.insert(head, after_run(&held, &input.run).collect());
                }
            }
            Effect::VerifiedHeadSet => v.verified_head = input.head,
            Effect::VerifiedHeadCleared => {
                // I52 clears it only for a step before `verify`.
                let before_verify = id != TransitionId::I52
                    || matches!(target, Source::Issue(s) if s < IssueState::Step(IssueStep::Verify));
                if before_verify {
                    v.verified_head = None;
                }
            }
            Effect::PullRequestClosedKept => {
                if let Some(pull_request) = v.pull_request.take() {
                    self.model.closed = Some(Closed {
                        pull_request,
                        checks: std::mem::replace(&mut v.checks, vec![None; n]),
                        seen_checks: std::mem::take(&mut self.model.seen_checks),
                    });
                }
            }
            Effect::ClosedPullRequestRestored => {
                if let Some(closed) = self.model.closed.take() {
                    v.pull_request = Some(closed.pull_request);
                    v.checks = closed.checks;
                    self.model.seen_checks = closed.seen_checks;
                }
            }
            Effect::ClosedPullRequestDropped => self.model.closed = None,
            Effect::PullRequestPassCompleted => v.pull_request_pass_completed = true,
            Effect::PullRequestPassCleared => {
                // Cleared when the row moves the issue to `pull_request` (I10, I13, I48).
                if target == at(IssueStep::PullRequest) {
                    v.pull_request_pass_completed = false;
                }
            }
            Effect::ChangedPathsRecorded => v.changed_paths_at = input.head,
            Effect::ItemsReopened => {
                if let Some(to) = self.refuted_step(input) {
                    self.reopen_items(to);
                }
            }
            Effect::BaseResumed => {
                // The resumption of R91, as for a return to `build`, when I2 targets it.
                let released = v.pull_request.is_none() && self.model.closed.is_none();
                if released && self.model.base_moved && from_build(pre.source) {
                    v.verified_head = None;
                    self.reopen_items(IssueStep::Build);
                }
                self.model.base_moved = false;
            }
            Effect::ForInput(kind, effects) => {
                if kind == on {
                    for e in effects {
                        self.effect(*e, r, ctx);
                    }
                }
            }
            Effect::If(clause, effects) => {
                if clause.holds(pre.source, on, &self.model.view, input) {
                    for e in effects {
                        self.effect(*e, r, ctx);
                    }
                }
            }
        }
    }

    /// Records `head` as the head of the pull request, as the field `seen_checks` says: `checks`
    /// kept in `seen_checks` at the head it replaces, then `checks` the entry at `head`, or empty,
    /// with the runs of `pending_checks` at `head` applied over it. A pull request not recorded
    /// is recorded at `head`; the recorded head appends nothing.
    fn record_head(&mut self, head: Option<Head>) {
        let Some(head) = head else {
            return;
        };
        let n = self.model.view.checks.len();
        let v = &mut self.model.view;
        match v.pull_request.as_mut() {
            Some(pr) if pr.head == head => return,
            Some(pr) => {
                let replaced = std::mem::take(&mut v.checks);
                self.model.seen_checks.insert(pr.head, replaced);
                pr.head = head;
                pr.heads.insert(head);
            }
            None => {
                v.pull_request = Some(opened_at(head));
            }
        }
        let kept = self
            .model
            .seen_checks
            .remove(&head)
            .unwrap_or_else(|| vec![None; n]);
        let runs = self.model.pending_checks.remove(&head).unwrap_or_default();
        self.model.view.checks = after_run(&kept, &runs).collect();
    }

    /// Walks the entries `records` of `r`, recording each that applies and applying each row it
    /// chains.
    fn walk(&mut self, r: &'static Transition, records: &'static [Record], pass: &Pass<'_>) {
        let (on, input, pre) = (pass.on, pass.input, pass.pre);
        // The observed event that a chained row did not receive.
        let skip = if pass.chained {
            observed(input.input)
        } else {
            None
        };
        for record in records {
            match record {
                Record::Event(kind) => {
                    if skip.as_ref() != Some(kind) && self.keeps(r, kind, pass) {
                        self.leaf(r.id, record, Some(kind.clone()));
                    }
                }
                Record::ObservedEvent => {
                    if !pass.chained {
                        self.leaf(r.id, record, observed(input.input));
                    }
                }
                Record::ChecklistEvents
                | Record::ChecklistEventsOf(_)
                | Record::ArtifactTransitions
                | Record::ApprovalRow => self.leaf(r.id, record, None),
                Record::ResolutionEvents => {
                    if r.id != TransitionId::I53 || self.waived_overlap(input) {
                        self.leaf(r.id, record, None);
                    }
                }
                Record::FailingRowThrough(kind) => {
                    if let Some(f) = pass.failing {
                        let through = f
                            .records
                            .iter()
                            .position(|e| e == &Record::Event(kind.clone()))
                            .map_or(f.records.len(), |p| p + 1);
                        let (head, _) = f.records.split_at(through);
                        self.walk(f, head, pass);
                    }
                }
                Record::SelectedRow => self.selected_row(r, input),
                Record::MovedHeadRow => {}
                Record::Chain(TransitionId::I39) => self.shared_move(Some(r.id)),
                Record::Chain(other) => self.chain_events(*other),
                Record::ChainOneOf(rows) => {
                    // I44 chains the row of the checks only at `verified_head` with no head
                    // pending; the other rows whenever the checks select one.
                    let v = &self.model.view;
                    let applies = r.id != TransitionId::I44
                        || (ConditionId::AtVerifiedHead.holds(v, input)
                            && !v.pull_request.as_ref().is_some_and(|pr| pr.head_pending));
                    if applies {
                        self.chain_checks(rows, r.id);
                    }
                }
                Record::If(clause, inner) => {
                    if clause.holds(pre.source, on, &self.model.view, input) {
                        self.walk(r, inner, pass);
                    }
                }
                Record::ForInput(kind, inner) => {
                    if *kind == on {
                        self.walk(r, inner, pass);
                    }
                }
            }
        }
    }

    /// Records an entry.
    fn leaf(&mut self, from: TransitionId, record: &'static Record, event: Option<EventKind>) {
        self.records.push(Leaf {
            from,
            record,
            event,
        });
    }

    /// Whether the observation of I53 overlaps a lane and the class of its question is waived
    /// (R85, G7).
    fn waived_overlap(&self, input: &InputView) -> bool {
        input.lane_overlap
            && !self
                .model
                .view
                .person_gates
                .contains(&GateClass::Question(QuestionCategory::LaneOverlap))
    }

    /// Whether the event `kind` at `index` of the column Recorded of `r` is recorded, under the
    /// clause the column writes for it; a chained row records no `issue_unblocked`, which the
    /// row of the input records last (R31).
    fn keeps(&self, r: &Transition, kind: &EventKind, pass: &Pass<'_>) -> bool {
        let (on, input, pre) = (pass.on, pass.input, pass.pre);
        let v = &self.model.view;
        let id = r.id;
        if *kind == <IssueUnblocked as Payload>::KIND {
            return !pass.chained && self.removed && v.holds.is_empty();
        }
        if id == TransitionId::I53 {
            // R79 and R85 each with its hold, both when both hold; `issue_blocked` once when the
            // input enters a hold (#358, decided by the maintainer on 2026-12-18).
            let waived = self.waived_overlap(input);
            let question = input.lane_overlap && !waived;
            return if *kind == <ReconciliationRequired as Payload>::KIND {
                input.status_change_unapproved
            } else if *kind == <GateOpened as Payload>::KIND {
                question
            } else if *kind == <IssueBlocked as Payload>::KIND {
                input.status_change_unapproved || question
            } else if *kind == <GateWaived as Payload>::KIND {
                waived
            } else {
                true
            };
        }
        if *kind == <GateWithdrawn as Payload>::KIND {
            return if id == TransitionId::I20 {
                pre.source == at(IssueStep::Merge)
            } else if matches!(
                id,
                TransitionId::I22 | TransitionId::I25 | TransitionId::I39
            ) {
                pre.merge_gate_pending
            } else if matches!(id, TransitionId::I24 | TransitionId::I34) {
                pre.gates_pending
            } else if matches!(id, TransitionId::I43 | TransitionId::I48) {
                withdraws_no_unit_question(id, pre)
            } else {
                true
            };
        }
        if *kind == <CheckoutReleased as Payload>::KIND {
            return pre.checked_out
                || !matches!(
                    id,
                    TransitionId::I24 | TransitionId::I25 | TransitionId::I34 | TransitionId::I44
                );
        }
        if *kind == <PullRequestReviewSubmitted as Payload>::KIND && id == TransitionId::I19 {
            return on == InputKind::Input(InputName::PullRequestReviewSubmitted);
        }
        if *kind == <PullRequestChecksCompleted as Payload>::KIND && id == TransitionId::I23 {
            return input.input == InputName::PullRequestChecksCompleted;
        }
        let checklist_kind = [
            <ChecklistItemsDefined as Payload>::KIND,
            <ChecklistItemChecked as Payload>::KIND,
            <ChecklistItemConfirmed as Payload>::KIND,
        ]
        .contains(kind);
        let defines = *kind == <ChecklistItemsDefined as Payload>::KIND;
        let kind_defined = if id == TransitionId::I13 {
            pre.review_requirements
        } else {
            pre.review_commands
        };
        if defines && kind_defined {
            // Defined at the first row only (section Checklists, Later passes).
            return false;
        }
        if id == TransitionId::I16 && checklist_kind {
            return !v.checks.is_empty();
        }
        if id == TransitionId::I13
            && [
                <ChecklistItemsDefined as Payload>::KIND,
                <ChecklistItemChecked as Payload>::KIND,
                <ChecklistItemConfirmed as Payload>::KIND,
            ]
            .contains(kind)
        {
            return self.state == at(IssueStep::PullRequest);
        }
        if *kind == <AttemptFailed as Payload>::KIND
            && matches!(
                id,
                TransitionId::I31 | TransitionId::I32 | TransitionId::I52
            )
        {
            return self.counts_attempt(id, input, pre.dispatch_open);
        }
        if *kind == <ApprovalRecorded as Payload>::KIND && id == TransitionId::I32 {
            // Recorded by the removal of its hold (I32), never as a failing row of I12.
            return false;
        }
        true
    }

    /// Records the events of `other` that a row chains for a session (S2 for I30, I31 for S6),
    /// as its column Recorded writes them: those rows change no state of the model.
    fn chain_events(&mut self, other: TransitionId) {
        let Some(r) = row(other) else {
            return;
        };
        self.contributing.push(other);
        for record in r.records {
            self.leaf(other, record, event_of(record));
        }
    }

    /// The shared move of I39 at once, chained by `by` (section The functions of the core): at
    /// `pull_request` with no open dispatch, `head_pending` false and `moved_after_verify`.
    fn shared_move(&mut self, by: Option<TransitionId>) {
        if let (true, Some(i39)) = (self.shared_move_applies(), row(TransitionId::I39)) {
            let input = InputView::new(InputName::PlanObserved);
            self.apply(i39, None, InputKind::Chained, &input, by, true);
        }
    }

    /// Whether the condition of the shared move of I39 holds in the state reached.
    fn shared_move_applies(&self) -> bool {
        let v = &self.model.view;
        self.state == at(IssueStep::PullRequest)
            && !v.dispatch_open
            && v.pull_request.as_ref().is_some_and(|pr| !pr.head_pending)
            && ConditionId::MovedAfterVerify.holds(v, &InputView::new(InputName::PlanObserved))
    }

    /// The row of `rows` that the checks recorded at the recorded head select in the state the
    /// issue is in, chained by `by`: selected as a check run at that head that reports nothing,
    /// or as a chained row (I15, I22, I26, I44).
    fn chain_checks(&mut self, rows: &[TransitionId], by: TransitionId) {
        let v = &self.model.view;
        let mut run = InputView::new(InputName::PullRequestChecksCompleted);
        run.head = v.recorded_head();
        let mut found: Vec<(Selected, InputKind)> = Vec::new();
        for on in [
            InputKind::Input(InputName::PullRequestChecksCompleted),
            InputKind::Chained,
        ] {
            for s in select(self.state, on, v, &run) {
                if rows.contains(&s.row.id) && !found.iter().any(|(f, _)| f.row.id == s.row.id) {
                    found.push((s, on));
                }
            }
        }
        if let Some((s, on)) = self.one(by, found, |(s, _)| s.row.id) {
            self.take(s, on, &run, Some(by));
        }
    }

    /// The one element of `found`, which a clause of `by` selects: none when it selects none, and
    /// a problem of the step when it selects more than one, a defect of the selectors.
    fn one<T>(
        &mut self,
        by: TransitionId,
        found: Vec<T>,
        id: impl Fn(&T) -> TransitionId,
    ) -> Option<T> {
        if found.len() > 1 {
            let ids: Vec<TransitionId> = found.iter().map(id).collect();
            self.problems
                .push(format!("{by:?}: the clause selects {ids:?}"));
            return None;
        }
        found.into_iter().next()
    }

    /// I53: the row I43, I48 or I50 that the observation selects without the conflict, chained
    /// without its observed event, then the hold of R79, or the question of R85 unless its class
    /// is waived.
    fn selected_row(&mut self, r: &'static Transition, input: &InputView) {
        let on = InputKind::Input(InputName::BranchChangesObserved);
        let mut plain = input.clone();
        plain.status_change_unapproved = false;
        plain.lane_overlap = false;
        let chosen: Vec<Selected> = select(self.state, on, &self.model.view, &plain)
            .into_iter()
            .filter(|s| selected_by_i53().contains(&s.row.id))
            .collect();
        match self.one(r.id, chosen, |s| s.row.id) {
            Some(one) => {
                self.take(one, on, &plain, Some(r.id));
            }
            None => self
                .problems
                .push("I53: the observation selects no row".to_owned()),
        }
        if input.status_change_unapproved {
            self.model
                .view
                .holds
                .insert(HoldReason::ReconciliationRequired);
            self.model.status_change_hold = true;
        }
        if input.lane_overlap && !self.waived_overlap(input) {
            self.model.view.holds.insert(HoldReason::Question);
            self.hold_question(QuestionCategory::LaneOverlap);
        }
    }

    /// I26: the pull request restored, the row of a moved head chained, the hold removed, the
    /// state `pull_request` from `pull_request` or `merge`, the move of R49, then the row of the
    /// checks at `pull_request` with no dispatch, and `issue_unblocked` last.
    fn reopen(&mut self, r: &'static Transition, pass: &Pass<'_>, at_entry: usize) {
        let mut chained = false;
        for record in r.records {
            match record {
                Record::MovedHeadRow => {
                    chained = self.moved_head(r.id, pass.input);
                    let own = if matches!(
                        self.state,
                        Source::Issue(IssueState::Step(IssueStep::PullRequest | IssueStep::Merge))
                    ) {
                        at(IssueStep::PullRequest)
                    } else {
                        self.state
                    };
                    if let Some(entry) = self.applied.get_mut(at_entry) {
                        entry.before = self.state;
                        entry.after = own;
                    }
                    self.set_state(own);
                }
                Record::Event(kind) if *kind == <StepCompleted as Payload>::KIND => {
                    if self.no_unit_move() {
                        if let Some(entry) = self.applied.get_mut(at_entry) {
                            entry.after = self.state;
                        }
                        self.leaf(r.id, record, Some(kind.clone()));
                    }
                }
                Record::ChainOneOf(rows) => {
                    // Only when the row of the moved head chained none: one cause, one event
                    // (#358, decided by the maintainer on 2026-12-18).
                    let v = &self.model.view;
                    if !chained
                        && self.state == at(IssueStep::PullRequest)
                        && !v.dispatch_open
                        && v.pull_request.is_some()
                    {
                        self.chain_checks(rows, r.id);
                    }
                }
                Record::Event(_)
                | Record::ChecklistEvents
                | Record::ChecklistEventsOf(_)
                | Record::FailingRowThrough(_)
                | Record::SelectedRow
                | Record::ResolutionEvents
                | Record::ApprovalRow
                | Record::Chain(_)
                | Record::ObservedEvent
                | Record::ArtifactTransitions
                | Record::If(..)
                | Record::ForInput(..) => {
                    self.walk(r, std::slice::from_ref(record), pass);
                }
            }
        }
    }

    /// The row that a `pull_request_synchronized` at the head of the reopen selects in the state
    /// the issue is in, chained by I26 without its observed event, when `new_head` holds for
    /// that head against the restored pull request.
    /// Returns whether that row chained a row of its own.
    fn moved_head(&mut self, by: TransitionId, input: &InputView) -> bool {
        let mut push = input.clone();
        push.input = InputName::PullRequestSynchronized;
        if !ConditionId::NewHead.holds(&self.model.view, &push) {
            return false;
        }
        let sync = InputKind::Input(InputName::PullRequestSynchronized);
        let chosen = select(self.state, sync, &self.model.view, &push);
        if let Some(one) = self.one(by, chosen, |s| s.row.id) {
            let from = self.applied.len();
            let child = self.take(one, sync, &push, Some(by));
            return self
                .applied
                .iter()
                .skip(from + 1)
                .any(|a| a.by == Some(child));
        }
        self.record_head(push.head);
        if let Some(pr) = self.model.view.pull_request.as_mut() {
            pr.head_pending = false;
        }
        false
    }

    /// The move of R49 while `no_unit_acknowledged` is set: at `review` with no hold left, the
    /// issue moves to `pull_request`; returns whether it did.
    fn no_unit_move(&mut self) -> bool {
        let moves = self.model.no_unit_acknowledged
            && self.state == at(IssueStep::Review)
            && self.model.view.holds.is_empty();
        if moves {
            self.model.view.pull_request_pass_completed = false;
            self.set_state(at(IssueStep::PullRequest));
        }
        moves
    }

    /// Removes the hold `reason` that an input of the table Holds names, with its effects, and
    /// returns its target when it has one (table Holds, column Target at removal).
    fn remove_named(
        &mut self,
        reason: HoldReason,
        input: &InputView,
        approval: &mut bool,
    ) -> Option<Source> {
        match reason {
            HoldReason::PullRequestClosed => {
                self.remove_hold(reason);
                if self.defect != Defect::KeepsClosedPullRequest {
                    self.model.closed = None;
                }
                self.model.view.dispatch_open = false;
                Some(at(IssueStep::Build))
            }
            HoldReason::StoppedByPolicy => {
                self.remove_hold(reason);
                Some(self.retry())
            }
            HoldReason::ReconciliationRequired => {
                *approval = std::mem::take(&mut self.model.status_change_hold);
                self.remove_hold(reason);
                None
            }
            HoldReason::TurnLimit => {
                self.model.view.counters.turns_at_limit = false;
                self.remove_hold(reason);
                None
            }
            HoldReason::ExecutorFailure => {
                self.model.view.counters.retries_at_limit = false;
                self.remove_hold(reason);
                None
            }
            HoldReason::StoppedByPerson | HoldReason::AwaitingValidBlock => {
                self.remove_hold(reason);
                None
            }
            HoldReason::Question => self.answer(input),
        }
    }

    /// The effect of the answer `retry` (table Holds): the attempt reset, the issue to `build`
    /// from `build` or a later state, before it the step it is at restarted.
    fn retry(&mut self) -> Source {
        self.model.view.counters.attempts_at_limit = false;
        if from_build(self.state) {
            at(IssueStep::Build)
        } else {
            self.state
        }
    }

    /// The answer of `input` to a question held: the question of its category removed, with the
    /// effect of its option (table Holds), then the hold once no question remains.
    fn answer(&mut self, input: &InputView) -> Option<Source> {
        let category = input.question.map(|q| q.category);
        if self.model.no_unit_question_pending
            && category == Some(QuestionCategory::NeedsValidation)
        {
            // The question of I46: `no_unit_acknowledged`, no target (R49).
            self.model.no_unit_question_pending = false;
            self.model.no_unit_acknowledged = true;
            self.release_question();
            return None;
        }
        let Some(at_question) =
            category.and_then(|c| self.model.questions.iter().position(|q| *q == c))
        else {
            self.problems
                .push(format!("I32: an answer to {category:?}, which is not held"));
            return None;
        };
        self.model.questions.remove(at_question);
        let target = match (category, input.option) {
            (Some(QuestionCategory::RepeatedFailure), Some(AnswerOption::Retry)) => {
                Some(self.retry())
            }
            (Some(QuestionCategory::RepeatedFailure), Some(AnswerOption::Stop)) => {
                self.model.view.holds.insert(HoldReason::StoppedByPerson);
                None
            }
            (Some(QuestionCategory::LaneOverlap), Some(AnswerOption::Rebuild)) => {
                // An attempt under R26, recorded by I32 with `attempt_failed`; at the limits of
                // R27 I12 applies in its place ([`Run::take`]).
                Some(at(IssueStep::Build))
            }
            (Some(QuestionCategory::LaneOverlap), Some(AnswerOption::Wait)) => {
                self.model.awaited_lane = true;
                None
            }
            (Some(QuestionCategory::NeedsValidation), _) => {
                // The question of a tally (I38): `review` again from its first lens.
                (self.state == at(IssueStep::Review)).then_some(self.state)
            }
            _ => None,
        };
        self.release_question();
        target
    }

    /// I32: the hold the input names removed, with the target of the table Holds from the state
    /// at that moment; at the last hold, the move of R49 while `no_unit_acknowledged` is set,
    /// then the shared move of I39; `issue_unblocked` when no hold remains.
    fn holds_removed(&mut self, r: &'static Transition, pass: &Pass<'_>, at_entry: usize) {
        let input = pass.input;
        let held = |r: &HoldReason| self.model.view.holds.contains(r);
        let named: Vec<HoldReason> = match input.hold {
            Some(reason) if held(&reason) => vec![reason],
            // An `unblock_requested` that names no hold removes every hold that a person may
            // remove (R31, table Holds).
            None if input.input == InputName::UnblockRequested => {
                PERSON_REMOVES.iter().copied().filter(|r| held(r)).collect()
            }
            Some(_) | None => Vec::new(),
        };
        if named.is_empty() {
            self.problems
                .push("I32: the input names no hold of the issue".to_owned());
            return;
        }
        let mut approval = false;
        let mut target = self.state;
        for reason in named {
            if let Some(to) = self.remove_named(reason, input, &mut approval) {
                target = to;
            }
        }
        self.set_state(target);
        for record in r.records {
            if *record == Record::Chain(TransitionId::I39) {
                if let Some(entry) = self.applied.get_mut(at_entry) {
                    entry.after = self.state;
                }
                self.shared_move(Some(r.id));
                continue;
            }
            let Record::Event(kind) = record else {
                continue;
            };
            let keep = if *kind == <ApprovalRecorded as Payload>::KIND {
                approval
            } else if *kind == <StepCompleted as Payload>::KIND {
                self.no_unit_move()
            } else {
                self.keeps(r, kind, pass)
            };
            if keep {
                self.leaf(r.id, record, Some(kind.clone()));
            }
        }
    }
}

/// Whether `input` answers a question `lane_overlap` with `rebuild` (table Holds).
fn rebuilds(input: &InputView) -> bool {
    input.option == Some(AnswerOption::Rebuild)
        && input
            .question
            .is_some_and(|q| q.category == QuestionCategory::LaneOverlap)
}

/// The holds that a person may remove with `unblock_requested` (table Holds, the column "A
/// person may remove it"): every reason but `question` and `turn_limit`. A copy of that column
/// until T5 moves it into the table; `tests/process/test_state_table.py` keeps it equal.
pub(crate) const PERSON_REMOVES: [HoldReason; 6] = [
    HoldReason::ExecutorFailure,
    HoldReason::PullRequestClosed,
    HoldReason::ReconciliationRequired,
    HoldReason::StoppedByPerson,
    HoldReason::StoppedByPolicy,
    HoldReason::AwaitingValidBlock,
];

/// The category of the question that row `id` holds the issue with (table Questions): the
/// question of a result (I27), or the category the row names.
fn question_of(id: TransitionId, input: &InputView) -> Option<QuestionCategory> {
    if id == TransitionId::I27 {
        return input.question.map(|q| q.category);
    }
    [
        (TransitionId::I12, QuestionCategory::RepeatedFailure),
        (TransitionId::I37, QuestionCategory::InvalidTrackerBlock),
        (TransitionId::I38, QuestionCategory::NeedsValidation),
        (TransitionId::I53, QuestionCategory::LaneOverlap),
    ]
    .into_iter()
    .find_map(|(row, category)| (row == id).then_some(category))
}

/// The state a simple target gives from `same`; none for a target computed as the row applies.
const fn resolve(target: Target, same: Source) -> Option<Source> {
    match target {
        Target::Same => Some(same),
        Target::Issue(s) => Some(Source::Issue(s)),
        Target::Session(p) => Some(Source::Session(p)),
        Target::Gate(p) => Some(Source::Gate(p)),
        Target::RefutedStep | Target::HoldsTarget | Target::SelectedRow => None,
    }
}

/// The states the column To of `r` allows from `before`: a step from `reanalysis` to `before`
/// for the step of a refuted item (I52), `before` or `build` for the target of the table Holds
/// (I32), and the targets of I43, I48 and I50 for the row that I53 selects.
fn allowed(r: &Transition, before: Source) -> Vec<Source> {
    let mut out = Vec::new();
    for target in r.to {
        match *target {
            Target::RefutedStep => {
                if let Source::Issue(state) = before {
                    out.extend(
                        IssueStep::ALL
                            .iter()
                            .map(|s| IssueState::Step(*s))
                            .filter(|s| {
                                *s >= IssueState::Step(IssueStep::Reanalysis) && *s <= state
                            })
                            .map(Source::Issue),
                    );
                }
            }
            Target::HoldsTarget => out.extend([before, at(IssueStep::Build)]),
            Target::SelectedRow => {
                for id in selected_by_i53() {
                    if let Some(other) = row(*id) {
                        out.extend(allowed(other, before));
                    }
                }
            }
            simple @ (Target::Same | Target::Issue(_) | Target::Session(_) | Target::Gate(_)) => {
                out.extend(resolve(simple, before));
            }
        }
    }
    out
}

/// Whether `records` hold `target`, at their top or under a clause. Records are compared by
/// value: the table is a constant, so the address of an entry is not stable.
fn holds_record(records: &'static [Record], target: &Record) -> bool {
    flatten(records).into_iter().any(|r| r == target)
}

/// Whether the column Recorded of `parent` chains `child`.
fn chains(parent: &'static Transition, child: TransitionId) -> bool {
    flatten(parent.records).into_iter().any(|r| match r {
        Record::Chain(id) => *id == child,
        Record::ChainOneOf(ids) => ids.contains(&child),
        Record::SelectedRow => selected_by_i53().contains(&child),
        Record::MovedHeadRow => row(child).is_some_and(|c| {
            c.input
                .contains(&InputKind::Input(InputName::PullRequestSynchronized))
        }),
        Record::Event(_)
        | Record::ChecklistEvents
        | Record::ChecklistEventsOf(_)
        | Record::FailingRowThrough(_)
        | Record::ResolutionEvents
        | Record::ApprovalRow
        | Record::ObservedEvent
        | Record::ArtifactTransitions
        | Record::If(..)
        | Record::ForInput(..) => false,
    })
}

/// For each entry of [`CONDITIONAL`] whose row `found` applied, its position and whether the
/// row recorded its event, so that the enumeration sees each clause both ways.
pub(crate) fn conditional_outcomes(found: &Step) -> Vec<(usize, bool)> {
    let mut out = Vec::new();
    for a in &found.applied {
        for (at, (id, kind)) in CONDITIONAL.iter().enumerate() {
            if *id == a.row.id {
                let recorded = found
                    .records
                    .iter()
                    .any(|l| l.from == *id && l.event.as_ref() == Some(kind));
                out.push((at, recorded));
            }
        }
    }
    out
}

/// The completeness of the records of `found`: every row applied once records, in the order of
/// its column Recorded, every event of that column that no clause makes conditional
/// ([`CONDITIONAL`]), its observed event excepted when it is chained; and `issue_unblocked`, when
/// recorded, is the last event of the input (R31).
fn complete(found: &Step, problems: &mut Vec<String>) {
    let unblocked = <IssueUnblocked as Payload>::KIND;
    for (i, a) in found.applied.iter().enumerate() {
        let id = a.row.id;
        if found.applied.iter().filter(|b| b.row.id == id).count() > 1 {
            problems.push(format!("{id:?} applied twice"));
            continue;
        }
        let own: Vec<&Leaf> = found.records.iter().filter(|l| l.from == id).collect();
        let skipped = a.unobserved.and_then(observed);
        for record in a.row.records {
            let required = match record {
                Record::Event(kind) => {
                    *kind != unblocked
                        && skipped.as_ref() != Some(kind)
                        && !CONDITIONAL.iter().any(|(r, k)| *r == id && k == kind)
                }
                // The observed event of the row of the input; a chained row, the shared move of
                // I39 included, did not receive one.
                Record::ObservedEvent => i == 0,
                Record::ChecklistEvents | Record::ApprovalRow | Record::ArtifactTransitions => true,
                Record::ChecklistEventsOf(_)
                | Record::FailingRowThrough(_)
                | Record::SelectedRow
                | Record::MovedHeadRow
                | Record::ResolutionEvents
                | Record::Chain(_)
                | Record::ChainOneOf(_)
                | Record::If(..)
                | Record::ForInput(..) => false,
            };
            if required && !own.iter().any(|l| l.record == record) {
                problems.push(format!("{id:?} does not record {record:?}"));
            }
        }
        let mut at = 0;
        for leaf in &own {
            match a.row.records.iter().skip(at).position(|r| r == leaf.record) {
                Some(p) => at += p + 1,
                None if holds_record(a.row.records, leaf.record) => {
                    // Under a clause of the table (`Record::If`, `Record::ForInput`): ordered
                    // with its clause, which the walk follows.
                }
                None => problems.push(format!("{id:?} records out of the order of its column")),
            }
        }
    }
    let events: Vec<&EventKind> = found
        .records
        .iter()
        .filter_map(|l| l.event.as_ref())
        .collect();
    // R31, read from the holds and not from the step: an input that leaves none of the holds it
    // found records `issue_unblocked`, last, when a row it applied lists it.
    let lists = found.applied.iter().any(|a| {
        flatten(a.row.records)
            .into_iter()
            .any(|r| *r == Record::Event(unblocked.clone()))
    });
    let unheld = !found.holds_before.is_empty() && found.model.view.holds.is_empty();
    if unheld && lists && events.last().is_none_or(|k| **k != unblocked) {
        problems.push("the last hold removed without issue_unblocked last".to_owned());
    }
    if let Some(p) = events.iter().position(|k| **k == unblocked) {
        if p + 1 != events.len() {
            problems.push("issue_unblocked is not the last event".to_owned());
        }
    }
}

/// The problems of `found`: a state outside the column To of a row, a row applied that neither
/// the row of the input nor its chains name, an event outside the column Recorded of its row, an
/// observed event that a chained row records, and an event of a failing row after
/// `attempt_failed`.
pub(crate) fn check(found: &Step) -> Vec<String> {
    let mut problems = found.problems.clone();
    for (i, a) in found.applied.iter().enumerate() {
        if !allowed(a.row, a.before).contains(&a.after) {
            problems.push(format!(
                "{:?} from {:?} to {:?}",
                a.row.id, a.before, a.after
            ));
        }
        let first = i == 0 && a.row.id == found.row;
        let shared = i > 0 && a.row.id == TransitionId::I39 && a.by.is_none();
        if shared && !found.moved_before {
            // A row that can leave the issue at `pull_request` with no dispatch under
            // `moved_after_verify` declares the move in its column Recorded (I10, I13, I32, I44,
            // I48; #358, decided by the maintainer on 2026-12-18).
            problems.push(format!(
                "{:?} leads to the shared move of I39 without declaring it",
                found.row
            ));
        }
        let chained =
            a.by.and_then(row)
                .is_some_and(|parent| chains(parent, a.row.id));
        if !(first || shared || chained) {
            problems.push(format!("{:?} applied by {:?}", a.row.id, a.by));
        }
    }
    complete(found, &mut problems);
    for leaf in &found.records {
        let Some(r) = row(leaf.from) else {
            problems.push(format!("{:?}: no row", leaf.from));
            continue;
        };
        let applied: Vec<&Applied> = found
            .applied
            .iter()
            .filter(|a| a.row.id == leaf.from)
            .collect();
        if applied.is_empty() && !found.contributing.contains(&leaf.from) {
            problems.push(format!("{:?} records without being applied", leaf.from));
        }
        if !holds_record(r.records, leaf.record) {
            problems.push(format!(
                "{:?} records {:?} outside its column",
                leaf.from, leaf.record
            ));
        }
        if *leaf.record == Record::ObservedEvent {
            let taken = r
                .input
                .iter()
                .any(|k| matches!(k, InputKind::Input(name) if observed(*name) == leaf.event));
            if !taken || leaf.event.is_none() {
                problems.push(format!("{:?} observes {:?}", leaf.from, leaf.event));
            }
        }
        let unobserved = applied
            .iter()
            .filter_map(|a| a.unobserved.and_then(observed))
            .any(|kind| leaf.event.as_ref() == Some(&kind));
        if unobserved && applied.iter().all(|a| a.by.is_some()) {
            problems.push(format!(
                "{:?} chained records its observed event",
                leaf.from
            ));
        }
        if found.contributing.contains(&leaf.from) && applied.is_empty() {
            let through = found.applied.iter().find_map(|a| {
                a.row.records.iter().find_map(|rec| {
                    if let Record::FailingRowThrough(kind) = rec {
                        Some(kind.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(kind) = through {
                let limit = r
                    .records
                    .iter()
                    .position(|e| e == &Record::Event(kind.clone()));
                let position = r.records.iter().position(|e| e == leaf.record);
                if let (Some(limit), Some(position)) = (limit, position) {
                    if position > limit {
                        problems.push(format!("{:?} records past attempt_failed", leaf.from));
                    }
                }
            }
        }
    }
    problems
}
