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
//! `issue_unblocked` ([`unblocks`]). The step keeps no clause of its own (#358, review of the
//! step of the effects, 2026-12-19; task T5): it interprets each kind of entry of the table the
//! same way for every row. It is a test oracle, never shipped.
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
    BranchChangesObserved, InputName, IssueUnblocked, StepCompleted,
};
use wayloop_schemas::event::{EventKind, Payload};
use wayloop_schemas::state::{CyclePhase, EvidenceKind, HoldReason, IssueState, QuestionCategory};

use super::super::checklist::{confirmation, phase_of, refuted_step};
use super::super::conditions::{ConditionId, after_run};
use super::super::holds;
use super::super::selection::{Outcome, Selected, outcome, select};
use super::super::selectors::{Select, SelectorId};
use super::super::transitions::{
    Asked, Before, Effect, InputKind, Record, Source, Target, Transition, TransitionId, row,
    unblocks,
};
use super::super::view::{
    Answer, ClosedPullRequest, Head, HeldQuestion, InputView, IssueView, ItemState, ItemView,
};
use super::model::{H1, checked_at, opened_at};

/// The model of one issue that the step reads and changes: its view, which holds every fact of
/// the state that a predicate, a clause of the table or an effect reads.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ModelIssue {
    /// What the predicates read.
    pub(crate) view: IssueView,
}

impl ModelIssue {
    /// The model of `view`, every other field at its initial value; a hold `pull_request_closed`
    /// keeps the recorded pull request, or one at the head `H1`, in `closed_pull_request`
    /// (invariant 9).
    pub(crate) fn from_view(mut view: IssueView) -> Self {
        let state = view.state;
        for item in &mut view.items {
            item.checked_at = checked_at(item.phase, state);
        }
        view.closed_pull_request = view
            .holds
            .contains(&HoldReason::PullRequestClosed)
            .then(|| ClosedPullRequest {
                pull_request: view.pull_request.clone().unwrap_or_else(|| opened_at(H1)),
                checks: view.checks.clone(),
            });
        if let Some(pr) = view.pull_request.as_mut() {
            pr.seen_checks.clear();
        }
        view.pending_checks.clear();
        // A question held in a view: one of the category `decision`, unless the question of
        // I46 is set pending after.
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
        Self { view }
    }

    /// Sets each fact of the model that the views do not hold as `on` says, as far as the state
    /// allows it: the question of I46 pending only at `review` while a hold `question` is held,
    /// `no_unit_acknowledged` only at `review` and not while that question is pending, the code
    /// `status_change_unapproved` only on a hold `reconciliation_required`.
    pub(crate) fn set_extras(&mut self, on: impl Fn(Extra) -> bool) {
        let v = &mut self.view;
        let at_review = v.state == IssueState::Step(IssueStep::Review);
        let pending = on(Extra::NoUnitQuestionPending)
            && at_review
            && v.holds.contains(&HoldReason::Question);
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
    pub(crate) model: ModelIssue,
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
        defect,
        counted: Vec::new(),
        clauses: Vec::new(),
        held_before: !model.view.holds.is_empty(),
        checks_chained: false,
        holds_target: None,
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
        clauses: run.clauses,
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
        if let Record::If(_, inner) | Record::IfReached(_, inner) | Record::ForInput(_, inner) = r {
            out.extend(flatten(inner));
        }
    }
    out
}

/// Every effect of `effects`, those under a clause or an input included.
fn flatten_effects(effects: &'static [Effect]) -> Vec<Effect> {
    let mut out = Vec::new();
    for e in effects {
        out.push(*e);
        if let Effect::If(_, inner) | Effect::ForInput(_, inner) = e {
            out.extend(flatten_effects(inner));
        }
    }
    out
}

/// Whether the top-level entry `entry` of a column Recorded holds `target`, itself or under a
/// clause.
fn entry_holds(entry: &'static Record, target: &Record) -> bool {
    holds_record(std::slice::from_ref(entry), target)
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
    flatten_effects(r.effects)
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
    model: ModelIssue,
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
    /// The clauses evaluated.
    clauses: Vec<(TransitionId, Select, bool)>,
    /// The issue held a hold before the input (R31).
    held_before: bool,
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

    /// Whether the effects of `r` count an attempt for `input` as `on` in the state the issue is
    /// in: [`Effect::AttemptPlusOne`] under the clauses that hold.
    fn counts_attempt(&mut self, r: &Transition, on: InputKind, input: &InputView) -> bool {
        fn walk(
            run: &mut Run,
            id: TransitionId,
            effects: &[Effect],
            on: InputKind,
            input: &InputView,
            view: &IssueView,
            source: Source,
        ) -> bool {
            effects.iter().any(|e| {
                if let Effect::ForInput(kind, inner) = e {
                    *kind == on && walk(run, id, inner, on, input, view, source)
                } else if let Effect::If(clause, inner) = e {
                    run.clause(id, *clause, source, on, view, input, false)
                        && walk(run, id, inner, on, input, view, source)
                } else {
                    *e == Effect::AttemptPlusOne
                }
            })
        }
        let view = self.model.view.clone();
        walk(self, r.id, r.effects, on, input, &view, self.state)
    }

    /// Moves the machine to `state`, the view of the issue with it.
    fn set_state(&mut self, state: Source) {
        self.state = state;
        if let Source::Issue(s) = state {
            self.model.view.state = s;
            if s != IssueState::Step(IssueStep::Review) {
                self.model.view.no_unit_acknowledged = false;
            }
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
                        .view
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
        if let Some(i12) = row(TransitionId::I12) {
            if r.id != TransitionId::I12
                && self.model.view.counters.attempts_at_limit
                && self.counts_attempt(r, on, input)
            {
                self.apply(i12, Some(r), on, input, by, chained);
                return TransitionId::I12;
            }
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
            before: self.model.view.clone(),
        };
        let resolved = self.target(r, &ctx);
        let unobserved = by.and(observed(input.input).map(|_| input.input));
        if applies_checklist(r) || failing.is_some_and(applies_checklist) {
            self.checklist(input);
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
        if !reopens_by_itself(r) {
            self.later_pass(ctx.source, target);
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
        if after_selected {
            if let Some(entry) = self.applied.get_mut(at) {
                entry.after = self.state;
            }
        }
    }

    /// The later pass that a return starts (section Checklists, Later passes), applied by
    /// `apply` with no event of its own: a return to `build` from a later state reopens the items
    /// of `development` and `review`; a return to `verify` without an attempt (I39, I43) sets the
    /// items that `verify` confirms back to `checked` and reopens those of `review`.
    fn later_pass(&mut self, before: Source, target: Source) {
        let returns = matches!((before, target), (Source::Issue(b), Source::Issue(t)) if t < b);
        if !returns {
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
        for item in &mut self.model.view.items {
            let by = item.checked_at;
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

    /// The target of `r` from its column To, on the views before the row: the first
    /// [`Target::When`] whose clause holds, then a target computed as the row applies, then its
    /// one other target.
    fn target(&mut self, r: &Transition, ctx: &Ctx<'_>) -> Resolved {
        for t in r.to {
            if let Target::When(clause, state) = t {
                if self.before_row(*clause, ctx) {
                    return Resolved::State(Source::Issue(*state));
                }
            }
        }
        if r.to.contains(&Target::RefutedStep) {
            let step = refuted_step(&ctx.before, ctx.input);
            return Resolved::State(step.map_or(ctx.source, at));
        }
        // A plain target beside a computed one is reached by a record of the row: the move of
        // R49 of I32.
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
        let view = self.model.view.clone();
        for t in to {
            if let Target::When(clause, state) = t {
                if self.clause(ctx.id, *clause, self.state, ctx.on, &view, ctx.input, true) {
                    return Some(Source::Issue(*state));
                }
            }
        }
        to.iter().find_map(|t| resolve(*t, self.state))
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
                checked_at: step.filter(|_| d.checked),
            });
        }
        for (at, answer) in &input.checklist.answers {
            let Some(item) = self.model.view.items.get_mut(*at) else {
                continue;
            };
            match answer {
                Answer::Check => {
                    item.state = ItemState::Checked;
                    item.checked_by = input.agent;
                    item.checked_at = step;
                }
                Answer::Confirm => item.state = ItemState::Confirmed,
                Answer::Refute => {}
            }
        }
    }

    /// Applies `effects`, in order, each under the clauses of its row.
    fn effects(&mut self, effects: &'static [Effect], ctx: &Ctx<'_>) {
        for effect in effects {
            self.effect(*effect, ctx);
        }
    }

    /// Removes the hold `question` once no question is held.
    fn release_question(&mut self) {
        if self.model.view.questions.is_empty() {
            self.remove_hold(HoldReason::Question);
        }
    }

    /// Removes the hold `reason`, with the code of a hold `reconciliation_required`.
    fn remove_hold(&mut self, reason: HoldReason) {
        self.model.view.holds.remove(&reason);
        if reason == HoldReason::ReconciliationRequired {
            self.model.view.status_change_hold = false;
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
        let n = self.model.view.checks.len();
        let v = &mut self.model.view;
        match effect {
            // The next `checkout_acquired` clears `awaited_lane` (section Machines and state).
            Effect::CheckedOut => {
                v.checked_out = true;
                v.awaited_lane = false;
            }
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
                    let v = &mut self.model.view;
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
            // No predicate and no row of one issue reads these in the model.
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
                    self.reopen_items(to);
                }
            }
            Effect::BaseResumed => {
                v.verified_head = None;
                self.reopen_items(IssueStep::Build);
            }
            Effect::BaseMovedCleared => v.base_moved = false,
            Effect::ReviewItemsConfirmed(kind) => {
                if let Some(item) = v
                    .items
                    .iter_mut()
                    .find(|i| i.phase == CyclePhase::Review && i.kind == kind)
                {
                    item.state = ItemState::Confirmed;
                } else {
                    // Checked by the work of `build` (critic finding 17).
                    v.items.push(ItemView {
                        phase: CyclePhase::Review,
                        kind,
                        state: ItemState::Confirmed,
                        checked_by: None,
                        checked_at: Some(IssueStep::Build),
                    });
                }
            }
            Effect::AttemptsReset => v.counters.attempts_at_limit = false,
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
        let named = holds::removed_by(&self.model.view, input);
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
                let answered = holds::answered(&self.model.view, input);
                let Some(question) = answered.filter(|q| self.model.view.questions.remove(q))
                else {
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
                holds::row_of(reason).map_or(
                    holds::Removal {
                        effects: &[],
                        to: &[],
                    },
                    |r| r.removal,
                )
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
        let pr = match v.pull_request.as_mut() {
            Some(pr) if pr.head == head => return,
            Some(pr) => {
                let replaced = std::mem::take(&mut v.checks);
                pr.seen_checks.insert(pr.head, replaced);
                pr.head = head;
                pr.heads.insert(head);
                pr
            }
            None => v.pull_request.insert(opened_at(head)),
        };
        let kept = pr
            .seen_checks
            .remove(&head)
            .unwrap_or_else(|| vec![None; n]);
        let runs = v.pending_checks.remove(&head).unwrap_or_default();
        v.checks = after_run(&kept, &runs).collect();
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
                    let held = !self.model.view.holds.is_empty();
                    if *kind == <IssueUnblocked as Payload>::KIND
                        && !unblocks(pass.chained, self.held_before, held)
                    {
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
                            .position(|e| entry_holds(e, &event))
                            .map_or(f.records.len(), |p| p + 1);
                        let (head, _) = f.records.split_at(through);
                        self.walk(f, head, pass);
                    }
                }
                Record::SelectedRow => self.selected_row(r, ctx),
                Record::MovedHeadRow => self.moved_head(r.id, input),
                Record::MoveOfR49 => {
                    if self.no_unit_move() {
                        if let Some(entry) = self.applied.get_mut(pass.at) {
                            entry.after = self.state;
                        }
                        self.leaf(r.id, record, Some(<StepCompleted as Payload>::KIND));
                    }
                }
                Record::Chain(TransitionId::I39) => {
                    if let Some(entry) = self.applied.get_mut(pass.at) {
                        if r.to.contains(&Target::HoldsTarget) {
                            entry.after = self.state;
                        }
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
                    let view = self.model.view.clone();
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
        for record in flatten(r.records) {
            if !matches!(
                record,
                Record::If(..) | Record::IfReached(..) | Record::ForInput(..)
            ) {
                self.leaf(other, record, event_of(record));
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
    /// or as a chained row (I15, I22, I26, I44). The row of the checks is decided once per input.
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
        if !ConditionId::NewHead.holds(&self.model.view, &push) {
            return;
        }
        let sync = InputKind::Input(InputName::PullRequestSynchronized);
        let chosen = select(self.state, sync, &self.model.view, &push);
        if let Some(one) = self.one(by, chosen, |s| s.row.id) {
            self.take(one, sync, &push, Some(by));
            return;
        }
        self.record_head(push.head);
        if let Some(pr) = self.model.view.pull_request.as_mut() {
            pr.head_pending = false;
        }
    }

    /// The move of R49 while `no_unit_acknowledged` is set: at `review` with no hold left, the
    /// issue moves to `pull_request`; returns whether it did.
    fn no_unit_move(&mut self) -> bool {
        let moves = self.model.view.no_unit_acknowledged
            && self.state == at(IssueStep::Review)
            && self.model.view.holds.is_empty();
        if moves {
            self.model.view.pull_request_pass_completed = false;
            self.set_state(at(IssueStep::PullRequest));
        }
        moves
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
        | Record::MoveOfR49
        | Record::If(..)
        | Record::IfReached(..)
        | Record::ForInput(..) => false,
    })
}

/// Every clause of the columns To and Recorded of `r`: those of its targets, effects and records,
/// at any depth, each once.
pub(crate) fn row_clauses(r: &'static Transition) -> Vec<Select> {
    let mut out: Vec<Select> = Vec::new();
    let mut push = |c: Select| {
        if !out.contains(&c) {
            out.push(c);
        }
    };
    for t in r.to {
        if let Target::When(c, _) = t {
            push(*c);
        }
    }
    for e in flatten_effects(r.effects) {
        if let Effect::If(c, _) = e {
            push(c);
        }
    }
    for rec in flatten(r.records) {
        if let Record::If(c, _) | Record::IfReached(c, _) = rec {
            push(*c);
        }
    }
    out
}

/// The completeness of the records of `found`: every row applied once records, in the order of
/// its column Recorded, every event of that column written under no clause, its observed event
/// excepted when it is chained and `issue_unblocked` under R31; and `issue_unblocked`, when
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
                Record::Event(kind) => *kind != unblocked && skipped.as_ref() != Some(kind),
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
                let event = Record::Event(kind.clone());
                let limit = r.records.iter().position(|e| entry_holds(e, &event));
                let position = r.records.iter().position(|e| entry_holds(e, leaf.record));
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
