//! The model step of the effects (plan rule 10, Model; task T15): the state and the recorded
//! events that the row an input selects gives on the model of one issue, with the rows it chains,
//! and the check that each lands in the columns To and Recorded of its row.
//!
//! The step reads the table as `decide` and `apply` will (T6a to T7c): the row comes from the
//! selection of the core ([`select`] and [`outcome`]), and every clause that chooses what a row
//! does is held by the table and evaluated by the predicates of the core: the target among those
//! of its column To ([`Target::When`]), an effect under a clause (`Effect::If`), a record under a
//! clause (`Record::If` on the views before the row, `Record::IfReached` on the state the input
//! has reached), the questions a row asks ([`Effect::Question`]), the table Holds with the
//! effects of the answers ([`holds`](super::super::holds)), and the rule of R31 for
//! `issue_unblocked` ([`unblocks`]). The rules that several rows apply are functions of the core
//! too: the move into a state, the field `seen_checks`, R71 and the later passes, the checklist
//! part, the derived items of `review`, the shared move of I39 and the move of R49
//! ([`rules`](super::super::rules)), and the replacement by I12 at the limits of R27
//! ([`Transition::fails_at_the_limits`]). The step keeps no clause and no rule of its own (#358,
//! review of the step of the effects, 2026-12-19; task T5): it interprets each kind of entry of
//! the table the same way for every row. It is a test oracle, never shipped.
//!
//! The interpretation, for every row: the checklist part of a result when the row records it;
//! the effects of the failing row of I12 first, then those of the row, in order; its target; the
//! later pass of a return (section Checklists, Later passes) unless the row reopens items by its
//! own effects; then its column Recorded, in order, with the rows it chains. A chained row records
//! neither the observed event it did not receive nor `issue_unblocked`. A row whose effects count
//! an attempt at the limits of R27 is replaced by I12 with it as its failing row. A row whose
//! target is the row the observation selects (I53) applies its effects after that row. The row
//! of the checks is decided once per input (I26; #358, decided by the maintainer on 2026-12-18).
//! After the input, the shared move of I39 (section The functions of the core).
//!
//! What the model does not hold is recorded as a group, never guessed: the checklist events, the
//! artifact transitions, the events of the resolution of a gate and those of the row of an
//! approval are leaves without an event; an event written "for each" of a list the model does not
//! hold (a ruling, an accepted status change, a stale unit, a moved issue) is recorded once, and
//! one written for each of a list it holds (the required checks of I16 and I17) is recorded once
//! when the list has an entry and not at all when it is empty. The counters are where they stand
//! against their limits: the step reports the counter effects it applies ([`Step::counted`]),
//! and the search decides whether a limit is reached.

use std::collections::BTreeSet;

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::{
    PullRequestChecksCompleted, PullRequestOpened, PullRequestReviewSubmitted,
    PullRequestSynchronized,
};
use wayloop_schemas::event::machine::{
    BranchChangesObserved, HoldRemoved, InputName, IssueUnblocked, StepCompleted,
};
use wayloop_schemas::event::{EventKind, Payload};
use wayloop_schemas::state::{EvidenceKind, HoldReason, IssueState, QuestionCategory};

use super::super::checklist::refuted_step;
use super::super::conditions::{ConditionId, after_run};
use super::super::holds;
use super::super::profiles::GateClass;
use super::super::rules::{Cycle, Gap};
use super::super::selection::{Outcome, Selected, outcome, select};
use super::super::selectors::{Select, SelectorId};
use super::super::transitions::{
    Asked, Effect, GatePhase, InputKind, Record, Source, Target, Transition, TransitionId,
    effects_flat, records_flat, row, unblocks,
};
use super::super::view::{
    Answer, ClosedPullRequest, Head, HeldQuestion, InputView, IssueView, ItemState, PullRequestView,
};
use super::model::{H1, checked_at};

/// The model of `view`: every fact that the views of the enumeration do not set at its initial
/// value; a hold `pull_request_closed` keeps the recorded pull request, or one at the head `H1`,
/// in `closed_pull_request` (invariant 9). The model of one issue is its view, which holds every
/// fact of the state that a predicate, a clause of the table or an effect reads.
pub(crate) fn model_of(mut view: IssueView) -> IssueView {
    let state = view.state;
    for item in &mut view.items {
        item.checked_at = checked_at(item.phase, state);
    }
    view.closed_pull_request = view
        .holds
        .contains(&HoldReason::PullRequestClosed)
        .then(|| ClosedPullRequest {
            pull_request: view
                .pull_request
                .clone()
                .unwrap_or_else(|| PullRequestView::opened_at(H1)),
            checks: view.checks.clone(),
        });
    if let Some(pr) = view.pull_request.as_mut() {
        pr.seen_checks.clear();
    }
    view.pending_checks.clear();
    // A question held in a view: one of the category `decision`, unless the question of I46 is
    // set pending after.
    view.questions = if view.holds.contains(&HoldReason::Question) {
        BTreeSet::from([HeldQuestion::Of(QuestionCategory::Decision)])
    } else {
        BTreeSet::new()
    };
    view.base_moved = false;
    view.counter_review_skipped = false;
    view.no_unit_acknowledged = false;
    view.status_change_hold = false;
    view.awaited_lane = false;
    view
}

/// Sets each fact of the model `v` that the enumeration varies apart (`Extra`) as `on` says, as
/// far as the state allows it: the question of I46 pending only at `review` while a hold
/// `question` is held, `no_unit_acknowledged` only at `review` and not while that question is
/// pending, the code `status_change_unapproved` only on a hold `reconciliation_required`.
pub(crate) fn set_extras(v: &mut IssueView, on: impl Fn(Extra) -> bool) {
    let at_review = v.state == IssueState::Step(IssueStep::Review);
    let pending =
        on(Extra::NoUnitQuestionPending) && at_review && v.holds.contains(&HoldReason::Question);
    if pending {
        v.questions = BTreeSet::from([HeldQuestion::NoCoverageUnit]);
    } else {
        v.questions.remove(&HeldQuestion::NoCoverageUnit);
    }
    v.no_unit_acknowledged = on(Extra::NoUnitAcknowledged) && at_review && !pending;
    v.status_change_hold =
        on(Extra::StatusChangeHold) && v.holds.contains(&HoldReason::ReconciliationRequired);
    if pending || v.no_unit_acknowledged {
        v.no_coverage_unit = true;
    }
    v.checked_out |= on(Extra::CheckedOut);
    v.base_moved = on(Extra::BaseMoved);
    v.counter_review_skipped = on(Extra::CounterReviewSkipped);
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
    /// The row the input takes: I12 in place of a row that counts an attempt at the limits of
    /// R27.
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
    pub(crate) model: IssueView,
    /// What the step could not decide: a column whose clause selects no outcome or two.
    pub(crate) problems: Vec<String>,
    /// The condition of the shared move of I39 already held before the input, a state that the
    /// move itself makes unreachable.
    pub(crate) moved_before: bool,
    /// The holds of the issue before the input.
    pub(crate) holds_before: BTreeSet<HoldReason>,
    /// The counter effects the step applied, in order (`attempt`, `retries`,
    /// `agent_questions`), each under the clauses of its row.
    pub(crate) counted: Vec<Effect>,
    /// The effects on the counts of R27 by check that the step applied, in order: the passing
    /// checks reset, the failing checks counted, every count reset by `AttemptsReset`. The model
    /// holds no check by name, so the conformance applies them to the checks the realised input
    /// reports (#505, decided by the orchestrator on 2026-12-23).
    pub(crate) recounted: Vec<Effect>,
    /// Each clause of the columns To and Recorded that the step evaluated, with its row and
    /// whether it held, so that the enumeration sees each clause both ways.
    pub(crate) clauses: Vec<(TransitionId, Select, bool)>,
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
    /// G7 selected for a question of the category `security_sensitive_action`, as if the waiver
    /// of a class ignored the floor of R61 (E6; task T16b).
    WaivesFloor,
    /// G7 selected for the merge of the tier `small` whatever the facts of the issue, as if the
    /// waiver of a merge ignored a security-sensitive changed path and the required checks of
    /// R66 and R78 (E6; task T16b).
    WaivesMergeInFloor,
    /// G4 resolves a question with nothing recorded (invariant 8; task T16b).
    SilentAnswer,
    /// The approval of the merge gate passes it with nothing recorded, as the model of T16 did
    /// before the gate machine stood beside the issue (invariant 8; task T16b).
    Unrecorded,
    /// The end of the lease of a session ends the session and leaves its checkout held, as if
    /// S6 chained no I31 (invariant 6; task T16b).
    LeaseKeepsCheckout,
    /// The engine withdraws a resolved gate that is no approved merge gate, a rejected gate or
    /// an answered question, which no row of the table takes (E1; review of #515).
    WithdrawsRejectedGate,
}

/// Whether the defect [`Defect::WaivesFloor`] or [`Defect::WaivesMergeInFloor`] takes G7 for
/// `input` taken as `on` in `source`.
fn waives_the_floor(defect: Defect, source: Source, on: InputKind, input: &InputView) -> bool {
    let planted = match defect {
        Defect::WaivesFloor => GateClass::Question(QuestionCategory::SecuritySensitiveAction),
        Defect::WaivesMergeInFloor => GateClass::Merge(wayloop_schemas::state::RiskTier::Small),
        Defect::None
        | Defect::OverlappingSelectors
        | Defect::KeepsClosedPullRequest
        | Defect::MergeAtAnyHead
        | Defect::MergeWithOpenItem
        | Defect::UncountedReturn
        | Defect::NothingPushed
        | Defect::Unrecorded
        | Defect::SilentAnswer
        | Defect::LeaseKeepsCheckout
        | Defect::WithdrawsRejectedGate => return false,
    };
    source == Source::Gate(GatePhase::None)
        && on == InputKind::ApprovalState
        && input.gate == Some(planted)
}

/// The step of `input` taken as `on` on `model` in `source`, when the input selects a row whose
/// guards hold; none otherwise.
pub(crate) fn step(
    source: Source,
    on: InputKind,
    model: &IssueView,
    input: &InputView,
) -> Option<Step> {
    step_planted(source, on, model, input, Defect::None)
}

/// [`step`] with a planted defect.
pub(crate) fn step_planted(
    source: Source,
    on: InputKind,
    model: &IssueView,
    input: &InputView,
    defect: Defect,
) -> Option<Step> {
    let planted_waiver = waives_the_floor(defect, source, on, input);
    let mut chosen = if planted_waiver {
        only(TransitionId::G7)
    } else {
        select(source, on, model, input)
    };
    let found = if planted_waiver {
        Outcome::Row(TransitionId::G7)
    } else {
        outcome(&chosen, source, on, model, input)
    };
    let Outcome::Row(mut id) = found else {
        return None;
    };
    let planted_merge = match defect {
        Defect::MergeAtAnyHead => {
            matches!(id, TransitionId::I39 | TransitionId::I51)
                && on == InputKind::Input(InputName::PullRequestChecksCompleted)
                && ConditionId::RequiredChecksGreen.holds(model, input)
        }
        Defect::MergeWithOpenItem => id == TransitionId::I54,
        Defect::None
        | Defect::OverlappingSelectors
        | Defect::KeepsClosedPullRequest
        | Defect::UncountedReturn
        | Defect::NothingPushed
        | Defect::WaivesFloor
        | Defect::WaivesMergeInFloor
        | Defect::Unrecorded
        | Defect::SilentAnswer
        | Defect::LeaseKeepsCheckout
        | Defect::WithdrawsRejectedGate => false,
    };
    if planted_merge {
        chosen = only(TransitionId::I16);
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
        defect,
        counted: Vec::new(),
        recounted: Vec::new(),
        clauses: Vec::new(),
        holds_before: model.holds.clone(),
        checks_chained: false,
        holds_target: None,
    };
    let moved_before = run.shared_move_applies();
    let row = run.take(selected, on, input, None);
    if defect == Defect::UncountedReturn && row == TransitionId::I44 {
        run.record_head(input.head);
        run.model.verified_head = None;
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
        holds_before: run.holds_before,
        counted: run.counted,
        recounted: run.recounted,
        clauses: run.clauses,
    })
}

/// The selection of the one row `id`, for a defect planted in the selection.
fn only(id: TransitionId) -> Vec<Selected> {
    row(id)
        .map(|r| Selected {
            row: r,
            failing: None,
        })
        .into_iter()
        .collect()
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

/// The rows of which I53 applies the one that the observation selects without its conflict: the
/// rows it is evaluated before, read from the table.
fn selected_by_i53() -> &'static [TransitionId] {
    row(TransitionId::I53).map_or(&[], Transition::evaluated_before)
}

/// Whether `r` applies the checklist part of its result: its column Recorded records the
/// checklist events, or `checklist_item_confirmed` for each item that the result confirms (I10).
fn applies_checklist(r: &Transition) -> bool {
    let confirmed =
        Record::Event(<wayloop_schemas::event::checklist::ChecklistItemConfirmed as Payload>::KIND);
    r.records.contains(&Record::ChecklistEvents) || r.records.contains(&confirmed)
}

/// Whether `r` reopens items by its own effects (I2, I52), so that no later pass applies.
fn reopens_by_itself(r: &'static Transition) -> bool {
    effects_flat(r.effects)
        .iter()
        .any(|e| matches!(e, Effect::ItemsReopened | Effect::BaseResumed))
}

/// The issue state of a step.
const fn at(step: IssueStep) -> Source {
    Source::Issue(IssueState::Step(step))
}

/// What the clauses of a row read: the input kind, the input, the state of the machine and the
/// view of the issue before the row.
struct Ctx<'a> {
    /// The row.
    id: TransitionId,
    /// The input kind the row takes.
    on: InputKind,
    /// The input.
    input: &'a InputView,
    /// The state of the machine before the row.
    source: Source,
    /// The view of the issue before the row.
    before: IssueView,
}

/// What the walk of the column Recorded of a row reads.
struct Pass<'a> {
    /// The failing row that I12 replaces.
    failing: Option<&'static Transition>,
    /// The clauses of the row.
    ctx: &'a Ctx<'a>,
    /// The row is chained.
    chained: bool,
    /// The position of the row in [`Run::applied`].
    at: usize,
}

/// A target of a column To, as the row resolves it.
enum Resolved {
    /// A state.
    State(Source),
    /// A state computed as the row applies: the target of the table Holds after its effects
    /// (I32), the state of the row the observation selects (I53).
    Later,
    /// No target: the state does not change.
    None,
}

/// The step in progress.
struct Run {
    /// The state of the machine.
    state: Source,
    /// The model.
    model: IssueView,
    /// The entries recorded.
    records: Vec<Leaf>,
    /// The rows applied.
    applied: Vec<Applied>,
    /// The rows whose events are recorded without being applied.
    contributing: Vec<TransitionId>,
    /// What the step could not decide.
    problems: Vec<String>,
    /// The defect planted in the step.
    defect: Defect,
    /// The counter effects applied.
    counted: Vec<Effect>,
    /// The effects on the counts of R27 by check applied.
    recounted: Vec<Effect>,
    /// The clauses evaluated.
    clauses: Vec<(TransitionId, Select, bool)>,
    /// The holds of the issue before the input (R31).
    holds_before: BTreeSet<HoldReason>,
    /// A row of the checks was chained by the input: it is decided once.
    checks_chained: bool,
    /// The target of the holds removed by the effect being applied (table Holds).
    holds_target: Option<Source>,
}

impl Run {
    /// Whether `clause` of row `id` holds on `view`, logged when `log` is set. The defect
    /// [`Defect::NothingPushed`] makes the expired lease of I31 close no dispatch.
    #[expect(
        clippy::too_many_arguments,
        reason = "a clause reads the pair, the views and the row it belongs to"
    )]
    fn clause(
        &mut self,
        id: TransitionId,
        clause: Select,
        source: Source,
        on: InputKind,
        view: &IssueView,
        input: &InputView,
        log: bool,
    ) -> bool {
        let planted = self.defect == Defect::NothingPushed
            && id == TransitionId::I31
            && clause == Select::Is(SelectorId::DispatchIsOpen);
        let held = !planted && clause.holds(source, on, view, input);
        if log {
            self.clauses.push((id, clause, held));
        }
        held
    }

    /// Whether `clause` holds on the views before the row of `ctx`, logged.
    fn before_row(&mut self, clause: Select, ctx: &Ctx<'_>) -> bool {
        self.clause(
            ctx.id,
            clause,
            ctx.source,
            ctx.on,
            &ctx.before,
            ctx.input,
            true,
        )
    }

    /// Moves the machine to `state`, the view of the issue with it.
    fn set_state(&mut self, state: Source) {
        self.state = state;
        if let Source::Issue(s) = state {
            self.model.enter(s);
        }
    }

    /// Takes the row `selected` for `input` as `on`, chained by `by` when a row chains it: I12
    /// in place of a row whose effects count an attempt at the limits of R27, with that row as
    /// its failing row. Returns the row applied.
    fn take(
        &mut self,
        selected: Selected,
        on: InputKind,
        input: &InputView,
        by: Option<TransitionId>,
    ) -> TransitionId {
        let chained = by.is_some();
        let r = selected.row;
        if r.to.contains(&Target::RefutedStep) {
            let unnamed = input.checklist.answers.iter().any(|(at, a)| {
                *a == Answer::Refute
                    && self
                        .model
                        .items
                        .get(*at)
                        .and_then(|i| i.checked_at)
                        .is_none()
            });
            if unnamed {
                self.problems.push(format!(
                    "{:?}: a refuted item with no step that checked it",
                    r.id
                ));
            }
        }
        // The defect planted in I31: its expired lease closes no dispatch.
        let mut view = self.model.clone();
        if self.defect == Defect::NothingPushed && r.id == TransitionId::I31 {
            view.dispatch_open = false;
        }
        if let Some(i12) = row(TransitionId::I12)
            && r.fails_at_the_limits(self.state, on, &view, input)
        {
            self.apply(i12, Some(r), on, input, by, chained);
            return TransitionId::I12;
        }
        self.apply(r, selected.failing, on, input, by, chained);
        r.id
    }

    /// Applies `r` for `input` as `on`: the checklist part of a result, the effects of its
    /// failing row first (I12), its own, its target, then its records with the rows they chain.
    fn apply(
        &mut self,
        r: &'static Transition,
        failing: Option<&'static Transition>,
        on: InputKind,
        input: &InputView,
        by: Option<TransitionId>,
        chained: bool,
    ) {
        let ctx = Ctx {
            id: r.id,
            on,
            input,
            source: self.state,
            before: self.model.clone(),
        };
        let resolved = self.target(r, &ctx);
        let unobserved = by.and(observed(input.input).map(|_| input.input));
        if applies_checklist(r) || failing.is_some_and(applies_checklist) {
            self.model.apply_checklist(input);
        }
        if let Some(f) = failing {
            self.contributing.push(f.id);
            let failing_ctx = Ctx {
                id: f.id,
                on,
                input,
                source: ctx.source,
                before: ctx.before.clone(),
            };
            self.effects(f.effects, &failing_ctx);
        }
        // A row whose target is the row the observation selects applies its effects after it.
        let after_selected = r.to.contains(&Target::SelectedRow);
        self.holds_target = None;
        if !after_selected {
            self.effects(r.effects, &ctx);
        }
        let target = match resolved {
            Resolved::State(s) => s,
            Resolved::Later => self.holds_target.take().unwrap_or(ctx.source),
            Resolved::None => ctx.source,
        };
        if let (false, Source::Issue(before), Source::Issue(after)) =
            (reopens_by_itself(r), ctx.source, target)
        {
            let gap = self.model.later_pass(before, after);
            self.gap(gap);
        }
        self.set_state(target);
        let at = self.applied.len();
        self.applied.push(Applied {
            row: r,
            before: ctx.source,
            after: target,
            by,
            unobserved,
        });
        let pass = Pass {
            failing,
            ctx: &ctx,
            chained,
            at,
        };
        self.walk(r, r.records, &pass);
        if after_selected && let Some(entry) = self.applied.get_mut(at) {
            entry.after = self.state;
        }
    }

    /// The target of `r` from its column To, on the views before the row: the first
    /// [`Target::When`] whose clause holds, then a target computed as the row applies, then its
    /// one other target.
    fn target(&mut self, r: &Transition, ctx: &Ctx<'_>) -> Resolved {
        for t in r.to {
            if let Target::When(clause, state) = t
                && self.before_row(*clause, ctx)
            {
                return Resolved::State(Source::Issue(*state));
            }
        }
        if r.to.contains(&Target::RefutedStep) {
            let step = refuted_step(&ctx.before, ctx.input);
            return Resolved::State(step.map_or(ctx.source, at));
        }
        if r.to.contains(&Target::HoldsTarget) || r.to.contains(&Target::SelectedRow) {
            return Resolved::Later;
        }
        let plain: Vec<Source> =
            r.to.iter()
                .filter_map(|t| resolve(*t, ctx.source))
                .collect();
        if let [one] = plain.as_slice() {
            Resolved::State(*one)
        } else {
            self.problems.push(format!(
                "{:?} {}: {} targets",
                r.id,
                ctx.on.id(),
                plain.len()
            ));
            Resolved::None
        }
    }

    /// The state of the targets `to` of a removal of the table Holds, from the state at the
    /// removal: none for an empty list.
    fn removal_target(&mut self, to: &[Target], ctx: &Ctx<'_>) -> Option<Source> {
        let view = self.model.clone();
        for t in to {
            if let Target::When(clause, state) = t
                && self.clause(ctx.id, *clause, self.state, ctx.on, &view, ctx.input, true)
            {
                return Some(Source::Issue(*state));
            }
        }
        to.iter().find_map(|t| resolve(*t, self.state))
    }

    /// Applies `effects`, in order, each under the clauses of its row.
    fn effects(&mut self, effects: &'static [Effect], ctx: &Ctx<'_>) {
        for effect in effects {
            self.effect(*effect, ctx);
        }
    }

    /// Removes the hold `question` once no question is held.
    fn release_question(&mut self) {
        if self.model.questions.is_empty() {
            self.remove_hold(HoldReason::Question);
        }
    }

    /// Removes the hold `reason`, with the code of a hold `reconciliation_required`.
    fn remove_hold(&mut self, reason: HoldReason) {
        self.model.holds.remove(&reason);
        if reason == HoldReason::ReconciliationRequired {
            self.model.status_change_hold = false;
        }
    }

    /// The question `asked` names for `input`.
    fn question(&mut self, asked: Asked, ctx: &Ctx<'_>) -> Option<HeldQuestion> {
        match asked {
            Asked::Category(category) => Some(HeldQuestion::Of(category)),
            Asked::NoCoverageUnit => Some(HeldQuestion::NoCoverageUnit),
            Asked::RaisedByTheResult => {
                let raised = ctx.input.question.map(|q| HeldQuestion::Of(q.category));
                if raised.is_none() {
                    self.problems
                        .push(format!("{:?}: a question of no category", ctx.id));
                }
                raised
            }
        }
    }

    /// Applies one effect of the row of `ctx`, its clauses evaluated on the views before the
    /// row.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per effect of the table, each a few lines"
    )]
    fn effect(&mut self, effect: Effect, ctx: &Ctx<'_>) {
        let input = ctx.input;
        let n = self.model.checks.len();
        let v = &mut self.model;
        match effect {
            Effect::CheckedOut => v.checked_out = true,
            Effect::Released => v.checked_out = false,
            Effect::DispatchOpened => v.dispatch_open = true,
            Effect::DispatchClosed | Effect::DispatchCancelled => {
                v.dispatch_open = false;
                v.items_due.clear();
            }
            Effect::Hold(reason) => {
                v.holds.insert(reason);
            }
            Effect::Question(asked) => {
                if let Some(question) = self.question(asked, ctx) {
                    let v = &mut self.model;
                    v.holds.insert(HoldReason::Question);
                    v.questions.insert(question);
                }
            }
            Effect::StatusChangeHeld => {
                v.holds.insert(HoldReason::ReconciliationRequired);
                v.status_change_hold = true;
            }
            Effect::HoldRemoved(reason) => {
                if reason == HoldReason::Question {
                    v.questions.clear();
                }
                self.remove_hold(reason);
            }
            Effect::NoUnitQuestionWithdrawn => {
                v.questions.remove(&HeldQuestion::NoCoverageUnit);
                self.release_question();
            }
            Effect::NamedHoldRemoved => self.remove_named(ctx),
            Effect::HoldsCleared => {
                v.holds.clear();
                v.questions.clear();
                v.status_change_hold = false;
            }
            // The counters stand where they are against their limits: the step reports the
            // effects it applied, and the search decides whether a limit is reached.
            Effect::AttemptPlusOne | Effect::RetriesPlusOne | Effect::AgentQuestionsPlusOne => {
                self.counted.push(effect);
            }
            // The counts by check are left to the conformance, which knows the checks (R27).
            Effect::FailuresReset | Effect::FailuresCounted => self.recounted.push(effect),
            // No predicate and no row of one issue reads these in the model.
            // The model holds no lane and no path: `accepted_overlaps` is a fact of the state.
            Effect::ReviewAbandoned
            | Effect::LeaseExtended
            | Effect::PullRequestStepCompleted
            | Effect::OverlapsAccepted => {}
            Effect::ItemsDueSet => {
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
            // The pull request of a `pull_request_opened`, recorded with its head.
            Effect::PullRequestRecorded => {
                if input.input == InputName::PullRequestOpened {
                    v.pull_request = None;
                }
            }
            Effect::HeadRecorded => self.record_head(input.head),
            Effect::HeadPending => {
                if let Some(pr) = v.pull_request.as_mut() {
                    pr.head_pending = true;
                }
            }
            Effect::HeadPendingCleared => {
                if let Some(pr) = v.pull_request.as_mut() {
                    pr.head_pending = false;
                }
            }
            Effect::ChecksUpdated => {
                if let Some(head) = v.recorded_head()
                    && input.is_check_run_at(head)
                {
                    v.checks = after_run(&v.checks, &input.run).collect();
                }
            }
            Effect::PendingChecksKept | Effect::SeenChecksKept => {
                if let (Some(head), InputName::PullRequestChecksCompleted) =
                    (input.head, input.input)
                {
                    let kept = if effect == Effect::PendingChecksKept {
                        Some(&mut v.pending_checks)
                    } else {
                        v.pull_request.as_mut().map(|pr| &mut pr.seen_checks)
                    };
                    if let Some(kept) = kept {
                        let held = kept.remove(&head).unwrap_or_else(|| vec![None; n]);
                        kept.insert(head, after_run(&held, &input.run).collect());
                    }
                }
            }
            Effect::VerifiedHeadSet => v.verified_head = input.head,
            Effect::VerifiedHeadCleared => v.verified_head = None,
            Effect::MergeGateOpened => {
                v.merge_gate_opened = true;
                v.merge_gate_passed = false;
                v.merge_gate_waived = false;
            }
            Effect::MergeGateWaived => {
                v.merge_gate_opened = false;
                v.merge_gate_passed = true;
                v.merge_gate_waived = true;
            }
            Effect::MergeGateCleared => {
                v.merge_gate_opened = false;
                v.merge_gate_passed = false;
                v.merge_gate_waived = false;
            }
            Effect::PullRequestClosedKept => {
                if let Some(pull_request) = v.pull_request.take() {
                    v.closed_pull_request = Some(ClosedPullRequest {
                        pull_request,
                        checks: std::mem::replace(&mut v.checks, vec![None; n]),
                    });
                }
            }
            Effect::ClosedPullRequestRestored => {
                if let Some(closed) = v.closed_pull_request.take() {
                    v.pull_request = Some(closed.pull_request);
                    v.checks = closed.checks;
                }
            }
            Effect::ClosedPullRequestDropped => v.closed_pull_request = None,
            Effect::PullRequestPassCompleted => v.pull_request_pass_completed = true,
            Effect::PullRequestPassCleared => v.pull_request_pass_completed = false,
            Effect::ChangedPathsRecorded => v.changed_paths_at = input.head,
            Effect::ItemsReopened => {
                if let Some(to) = refuted_step(v, input) {
                    let gap = v.reopen_items(to);
                    self.gap(gap);
                }
            }
            Effect::BaseResumed => {
                v.verified_head = None;
                let gap = v.reopen_items(IssueStep::Build);
                self.gap(gap);
            }
            Effect::BaseMovedCleared => v.base_moved = false,
            Effect::AwaitedLaneCleared => v.awaited_lane = false,
            // One `command` item for each required check (R70), one `requirement` item.
            Effect::ReviewItemsConfirmed(kind) => {
                let count = if kind == EvidenceKind::Command {
                    v.checks.len()
                } else {
                    1
                };
                v.confirm_review_items(kind, count);
            }
            Effect::AttemptsReset => {
                v.counters.attempts_at_limit = false;
                self.recounted.push(effect);
            }
            Effect::RetriesReset => v.counters.retries_at_limit = false,
            Effect::TurnsBelowLimit => v.counters.turns_at_limit = false,
            Effect::AwaitedLaneSet => v.awaited_lane = true,
            Effect::NoUnitAcknowledged => v.no_unit_acknowledged = true,
            Effect::ForInput(kind, effects) => {
                if kind == ctx.on {
                    self.effects(effects, ctx);
                }
            }
            Effect::If(clause, effects) => {
                if self.before_row(clause, ctx) {
                    self.effects(effects, ctx);
                }
            }
        }
    }

    /// Removes the holds that the input of `ctx` names (table Holds, I32), each with the effects
    /// of its removal or of the answer to its question, and keeps the target of the last that
    /// has one, computed at the removal.
    fn remove_named(&mut self, ctx: &Ctx<'_>) {
        let input = ctx.input;
        let named = holds::removed_by(&self.model, input);
        if named.is_empty() {
            self.problems.push(format!(
                "{:?}: the input names no hold of the issue",
                ctx.id
            ));
            return;
        }
        let mut target = None;
        for reason in named {
            let removal = if reason == HoldReason::Question {
                let answered = holds::answered(&self.model, input);
                let Some(question) = answered.filter(|q| self.model.questions.remove(q)) else {
                    let category = input.question.map(|q| q.category);
                    self.problems.push(format!(
                        "{:?}: an answer to {category:?}, which is not held",
                        ctx.id
                    ));
                    continue;
                };
                holds::answer(question, input.option)
            } else {
                self.remove_hold(reason);
                holds::removal(reason)
            };
            for effect in removal.effects {
                let kept = self.defect == Defect::KeepsClosedPullRequest
                    && reason == HoldReason::PullRequestClosed
                    && *effect == Effect::ClosedPullRequestDropped;
                if !kept {
                    self.effect(*effect, ctx);
                }
            }
            if reason == HoldReason::Question {
                self.release_question();
            }
            if let Some(to) = self.removal_target(removal.to, ctx) {
                target = Some(to);
            }
        }
        self.holds_target = target;
    }

    /// Records the head the input names as the head of the pull request (the field
    /// `seen_checks`), when it names one.
    fn record_head(&mut self, head: Option<Head>) {
        if let Some(head) = head {
            self.model.record_head(head);
        }
    }

    /// Reports a gap of a rule of the core as a problem of the step.
    fn gap(&mut self, gap: Result<(), Gap>) {
        if let Err(gap) = gap {
            self.problems.push(format!("{gap:?}"));
        }
    }

    /// Walks the entries `records` of `r`, recording each that applies and applying each row it
    /// chains.
    fn walk(&mut self, r: &'static Transition, records: &'static [Record], pass: &Pass<'_>) {
        let ctx = pass.ctx;
        let input = ctx.input;
        // The observed event that a chained row did not receive.
        let skip = if pass.chained {
            observed(input.input)
        } else {
            None
        };
        for record in records {
            match record {
                Record::Event(kind) => {
                    if skip.as_ref() == Some(kind) {
                        continue;
                    }
                    let held = !self.model.holds.is_empty();
                    if *kind == <IssueUnblocked as Payload>::KIND
                        && !unblocks(pass.chained, !self.holds_before.is_empty(), held)
                    {
                        continue;
                    }
                    if *kind == <HoldRemoved as Payload>::KIND {
                        // R31 (#48, decided by the maintainer on 2026-12-19): one event per hold
                        // the input removed, by the row of the input, never by a row it chains.
                        if !pass.chained {
                            let removed = self.holds_before.difference(&self.model.holds).count();
                            for _ in 0..removed {
                                self.leaf(r.id, record, Some(kind.clone()));
                            }
                        }
                        continue;
                    }
                    self.leaf(r.id, record, Some(kind.clone()));
                }
                Record::ObservedEvent => {
                    if !pass.chained {
                        self.leaf(r.id, record, observed(input.input));
                    }
                }
                Record::ChecklistEvents
                | Record::ChecklistEventsOf(_)
                | Record::ArtifactTransitions
                | Record::ApprovalRow
                | Record::ResolutionEvents => self.leaf(r.id, record, None),
                Record::FailingRowThrough(kind) => {
                    if let Some(f) = pass.failing {
                        let event = Record::Event(kind.clone());
                        let through = f
                            .records
                            .iter()
                            .position(|e| holds_record(std::slice::from_ref(e), &event))
                            .map_or(f.records.len(), |p| p + 1);
                        let (head, _) = f.records.split_at(through);
                        self.walk(f, head, pass);
                    }
                }
                Record::SelectedRow => self.selected_row(r, ctx),
                Record::MovedHeadRow => self.moved_head(r.id, input),
                Record::MoveOfR49 => {
                    if self.model.move_of_r49() {
                        self.state = Source::Issue(self.model.state);
                        if let Some(entry) = self.applied.get_mut(pass.at) {
                            entry.after = self.state;
                        }
                        self.leaf(r.id, record, Some(<StepCompleted as Payload>::KIND));
                    }
                }
                Record::Chain(TransitionId::I39) => {
                    if let Some(entry) = self.applied.get_mut(pass.at)
                        && r.to.contains(&Target::HoldsTarget)
                    {
                        entry.after = self.state;
                    }
                    self.shared_move(Some(r.id));
                }
                Record::Chain(other) => self.chain_events(*other),
                Record::ChainOneOf(rows) => {
                    if !self.checks_chained {
                        self.chain_checks(rows, r.id);
                    }
                }
                Record::If(clause, inner) => {
                    if self.before_row(*clause, ctx) {
                        self.walk(r, inner, pass);
                    }
                }
                Record::IfReached(clause, inner) => {
                    let view = self.model.clone();
                    if self.clause(ctx.id, *clause, self.state, ctx.on, &view, input, true) {
                        self.walk(r, inner, pass);
                    }
                }
                Record::ForInput(kind, inner) => {
                    if *kind == ctx.on {
                        self.walk(r, inner, pass);
                    }
                }
            }
        }
    }

    /// Records an entry.
    fn leaf(&mut self, from: TransitionId, record: &'static Record, event: Option<EventKind>) {
        // R23: every `step_completed` resets the retries of the step (#48, T6b: the conformance
        // of I5 found the model keeping them at their limit, where `apply` resets them).
        if event.as_ref() == Some(&<StepCompleted as Payload>::KIND) {
            self.model.counters.retries_at_limit = false;
        }
        self.records.push(Leaf {
            from,
            record,
            event,
        });
    }

    /// Records the events of `other` that a row chains for a session (S2 for I30, I31 for S6),
    /// as its column Recorded writes them, those under a clause included: those rows change no
    /// state of the model, which holds no issue of the session.
    fn chain_events(&mut self, other: TransitionId) {
        let Some(r) = row(other) else {
            return;
        };
        self.contributing.push(other);
        for record in records_flat(r.records) {
            if !matches!(
                record,
                Record::If(..) | Record::IfReached(..) | Record::ForInput(..)
            ) {
                let event = if let Record::Event(kind) = record {
                    Some(kind.clone())
                } else {
                    None
                };
                self.leaf(other, record, event);
            }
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

    /// Whether the shared move of I39 applies to the issue in the state reached.
    fn shared_move_applies(&self) -> bool {
        matches!(self.state, Source::Issue(_)) && self.model.shared_move_due()
    }

    /// The row of `rows` that the checks recorded at the recorded head select in the state the
    /// issue is in, chained by `by`: selected as a check run at that head that reports nothing,
    /// or as a chained row (I15, I22, I26, I44). The row of the checks is decided once per input.
    fn chain_checks(&mut self, rows: &[TransitionId], by: TransitionId) {
        // The limit of R27 on the same check is folded into the dimension of the attempts.
        let (run, found) =
            super::super::selection::checks_selection(self.state, &self.model, rows, false);
        if let Some((s, on)) = self.one(by, found, |(s, _)| s.row.id) {
            self.checks_chained = true;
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

    /// The row I43, I48 or I50 that the observation selects without the conflict, chained
    /// without its observed event, then the effects of the row of `ctx` (I53).
    fn selected_row(&mut self, r: &'static Transition, ctx: &Ctx<'_>) {
        let on = InputKind::Input(InputName::BranchChangesObserved);
        let mut plain = ctx.input.clone();
        plain.status_change_unapproved = false;
        plain.lane_overlap = false;
        let chosen: Vec<Selected> = select(self.state, on, &self.model, &plain)
            .into_iter()
            .filter(|s| selected_by_i53().contains(&s.row.id))
            .collect();
        // The row is selected on the view without the conflicts and applied on the input as it
        // is: its clause on the status hold reads whether the head still carries a change (R79).
        match self.one(r.id, chosen, |s| s.row.id) {
            Some(one) => {
                self.take(one, on, ctx.input, Some(r.id));
            }
            None => self
                .problems
                .push(format!("{:?}: the observation selects no row", r.id)),
        }
        self.effects(r.effects, ctx);
    }

    /// The row that a `pull_request_synchronized` at the head of the input selects in the state
    /// the issue is in, chained by `by` without its observed event, when `new_head` holds for
    /// that head against the pull request recorded; with no row, that head recorded as by it.
    fn moved_head(&mut self, by: TransitionId, input: &InputView) {
        let mut push = input.clone();
        push.input = InputName::PullRequestSynchronized;
        if !ConditionId::NewHead.holds(&self.model, &push) {
            return;
        }
        let sync = InputKind::Input(InputName::PullRequestSynchronized);
        let chosen = select(self.state, sync, &self.model, &push);
        if let Some(one) = self.one(by, chosen, |s| s.row.id) {
            self.take(one, sync, &push, Some(by));
            return;
        }
        self.record_head(push.head);
        if let Some(pr) = self.model.pull_request.as_mut() {
            pr.head_pending = false;
        }
    }
}

/// The state a simple target gives from `same`; none for a target computed as the row applies
/// or written under a clause.
const fn resolve(target: Target, same: Source) -> Option<Source> {
    match target {
        Target::Same => Some(same),
        Target::Issue(s) => Some(Source::Issue(s)),
        Target::Session(p) => Some(Source::Session(p)),
        Target::Gate(p) => Some(Source::Gate(p)),
        Target::When(..) | Target::RefutedStep | Target::HoldsTarget | Target::SelectedRow => None,
    }
}

/// The states the column To of `r` allows from `before`: a step from `reanalysis` to `before`
/// for the step of a refuted item (I52), `before` or `build` for the target of the table Holds
/// (I32), and the targets of I43, I48 and I50 for the row that I53 selects.
fn allowed(r: &'static Transition, before: Source) -> Vec<Source> {
    let mut out = Vec::new();
    // The move of R49 that a row records reaches `pull_request` (I26, I32; table Holds).
    if records_flat(r.records).contains(&&Record::MoveOfR49) {
        out.push(at(IssueStep::PullRequest));
    }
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
            Target::When(_, state) => out.push(Source::Issue(state)),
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
    records_flat(records).into_iter().any(|r| r == target)
}

/// Whether the column Recorded of `parent` chains `child`.
fn chains(parent: &'static Transition, child: TransitionId) -> bool {
    records_flat(parent.records).into_iter().any(|r| match r {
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
        | Record::MoveOfR49
        | Record::If(..)
        | Record::IfReached(..)
        | Record::ForInput(..) => false,
    })
}

/// The completeness of the records of `found`: every row applied once records, in the order of
/// its column Recorded, every event of that column written under no clause, its observed event
/// excepted when it is chained and `hold_removed` and `issue_unblocked` under R31; and
/// `issue_unblocked`, when
/// recorded, is the last event of the input (R31).
fn complete(found: &Step, problems: &mut Vec<String>) {
    let unblocked = <IssueUnblocked as Payload>::KIND;
    let removed = <HoldRemoved as Payload>::KIND;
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
                    *kind != unblocked && *kind != removed && skipped.as_ref() != Some(kind)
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
                | Record::MoveOfR49
                | Record::If(..)
                | Record::IfReached(..)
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
        records_flat(a.row.records)
            .into_iter()
            .any(|r| *r == Record::Event(unblocked.clone()))
    });
    let unheld = !found.holds_before.is_empty() && found.model.holds.is_empty();
    if unheld && lists && events.last().is_none_or(|k| **k != unblocked) {
        problems.push("the last hold removed without issue_unblocked last".to_owned());
    }
    if let Some(p) = events.iter().position(|k| **k == unblocked)
        && p + 1 != events.len()
    {
        problems.push("issue_unblocked is not the last event".to_owned());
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
                let event = Record::Event(kind.clone());
                let holds = |e: &'static Record, target: &Record| {
                    holds_record(std::slice::from_ref(e), target)
                };
                let limit = r.records.iter().position(|e| holds(e, &event));
                let position = r.records.iter().position(|e| holds(e, leaf.record));
                if let (Some(limit), Some(position)) = (limit, position)
                    && position > limit
                {
                    problems.push(format!("{:?} records past attempt_failed", leaf.from));
                }
            }
        }
    }
    problems
}
