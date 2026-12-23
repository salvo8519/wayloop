//! The properties of plan rule 10 (task T16), each a named predicate: E1 to E3 and E9 on one
//! step, E4 and E5 on the explored graph.
//!
//! - E1: one row, one refusal or one recorded rejection for each pair of state and input.
//! - E2: the invariants of one issue of section Invariants on the model, the predicates of the
//!   core that `check_invariants` also reads (`invariants::of_issue`: 1, 2, 4, 9 to 12), and the
//!   narrowing of the model states (`possible`). Invariant 3 holds by construction (the holds
//!   are a set); 6 and 8 are checked on the two sessions and on the events of each step (below);
//!   5 needs two issues in one lane, which the model does not hold (AC56 checks it on the state,
//!   T16c is to explore it); the counts of invariant 7 are abstract in the model (below or at
//!   their limit).
//! - E3 and E9: no merge gate opened or waived and no merge of I18 at a recorded head other than
//!   `verified_head`, or while an item is neither confirmed nor dropped.
//! - E4: no stuck state; E5: no unbounded loop.
//! - E6 (task T16b): no `gate_waived` of a gate class of the floor (R61), and no
//!   `approval_recorded`, `question_answered` or `gate_resolved` without a recorded approver as
//!   actor, on every step of the issue and of the gate machine beside it.
//! - Invariants 6 and 8 (task T16b), on the two sessions of the model and on the events a step
//!   records.

use std::collections::BTreeSet;

use wayloop_schemas::event::Payload;
use wayloop_schemas::event::machine::{
    ApprovalRecorded, GateResolved, GateWaived, InputName, QuestionAnswered,
};
use wayloop_schemas::state::{HoldReason, IssueState, QuestionCategory};

use super::super::checklist::confirmed_or_dropped;
use super::super::conditions::ConditionId;
use super::super::invariants::{Invariant, of_issue};
use super::super::profiles::{FLOOR, GateClass};
use super::super::selection::{Outcome, outcome, select};
use super::super::selectors::merge_in_floor;
use super::super::transitions::{InputKind, ResultInput, Source, TransitionId};
use super::super::view::{InputView, IssueView};
use super::environment::World;
use super::model::possible;
use super::step::{Defect, Step, check, step_planted};

/// A property that failed, with its name and what it found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Failure {
    /// E1 to E5, E9, or the oracle of T15 on the step.
    pub(crate) property: &'static str,
    /// What failed.
    pub(crate) what: String,
}

/// A failure of `property`.
fn failure(property: &'static str, what: impl Into<String>) -> Failure {
    Failure {
        property,
        what: what.into(),
    }
}

/// E1: the outcome of an input is one row, one refusal, one recorded rejection, an ignored or
/// held observation; never two rows and never none for a command or a result that a row names.
pub(crate) fn e1(outcome: &Outcome) -> Option<Failure> {
    match outcome {
        Outcome::Ambiguous(rows) => Some(failure("E1", format!("two rows: {rows:?}"))),
        Outcome::Unselected => Some(failure("E1", "no row for a pair the table lists")),
        Outcome::Row(_)
        | Outcome::Refused(_)
        | Outcome::Rejected { .. }
        | Outcome::Ignored(_)
        | Outcome::Reconciliation
        | Outcome::NotApplicable => None,
    }
}

/// E2: the invariants of one issue and the narrowing of the model, on a world reached. The
/// invariants are the predicates of the core ([`of_issue`]), which `check_invariants` reads on
/// the projection of the state (task T5): each invariant written once.
pub(crate) fn e2(world: &World) -> Vec<Failure> {
    let v = &world.model;
    let mut out: Vec<Failure> = of_issue(v)
        .into_iter()
        .map(|invariant| {
            let property = if invariant == Invariant::ItemsConfirmedAtMerge {
                "E9"
            } else {
                "E2"
            };
            failure(property, invariant.id())
        })
        .collect();
    let neutral = InputView::new(InputName::IssueClosed);
    if !possible(world.source(), v, &neutral) {
        out.push(failure(
            "E2",
            "a state that the narrowing of the model leaves out",
        ));
    }
    out
}

/// E3 and E9 on a step from `before`: no `gate_opened` of kind `merge` (I16), no `gate_waived`
/// (I17) and no merge of I18 at a recorded head other than `verified_head`, or while an item is
/// neither confirmed nor dropped; and the oracle of T15 on the step.
pub(crate) fn on_step(before: &IssueView, found: &Step) -> Vec<Failure> {
    let mut out: Vec<Failure> = check(found)
        .into_iter()
        .map(|p| failure("T15", p))
        .collect();
    let gates = [TransitionId::I16, TransitionId::I17, TransitionId::I18];
    for a in &found.applied {
        if !gates.contains(&a.row.id) {
            continue;
        }
        let view = if a.row.id == TransitionId::I18 {
            before
        } else {
            &found.model
        };
        let neutral = InputView::new(InputName::IssueClosed);
        if !ConditionId::AtVerifiedHead.holds(view, &neutral) {
            out.push(failure(
                "E3",
                format!("{:?} at a head other than verified_head", a.row.id),
            ));
        }
        if !confirmed_or_dropped(before) {
            out.push(failure(
                "E9",
                format!("{:?} with an item not confirmed", a.row.id),
            ));
        }
    }
    out
}

/// E6 on a step of `input` from the issue `before`: every `gate_waived` the step records waives a
/// class outside the floor of R61, the class of the gate (G7) or of the row that waives it in
/// place of opening its gate (I17, I53), the merge of an issue whose facts put it in the floor
/// (R66, R78) included; and every `approval_recorded`, `question_answered` and `gate_resolved`
/// has a recorded approver as actor. A `gate_waived` of a row the model does not map to a class
/// fails too, so that a new waiving row is mapped before it is explored.
pub(crate) fn e6(before: &IssueView, input: &InputView, found: &Step) -> Vec<Failure> {
    let waived = <GateWaived as Payload>::KIND;
    let by_a_person = [
        <ApprovalRecorded as Payload>::KIND,
        <GateResolved as Payload>::KIND,
        <QuestionAnswered as Payload>::KIND,
    ];
    let mut out = Vec::new();
    for leaf in &found.records {
        let Some(event) = &leaf.event else {
            continue;
        };
        if *event == waived {
            match waived_class(leaf.from, before, input) {
                None => out.push(failure(
                    "E6",
                    format!("{:?} records gate_waived of no class", leaf.from),
                )),
                Some(class) if in_the_floor(class, before) => out.push(failure(
                    "E6",
                    format!("{:?} waives {class:?}, of the floor", leaf.from),
                )),
                Some(_) => {}
            }
        }
        if by_a_person.contains(event) && !input.actor_is_approver {
            out.push(failure(
                "E6",
                format!("{:?} records {event:?} without an approver", leaf.from),
            ));
        }
    }
    out
}

/// The class that row `from` waives when it records `gate_waived`: the class of the gate for G7,
/// the merge of the tier of the issue for I17 (R25), the question `lane_overlap` for I53 (R85).
fn waived_class(from: TransitionId, before: &IssueView, input: &InputView) -> Option<GateClass> {
    if from == TransitionId::G7 {
        input.gate
    } else if from == TransitionId::I17 {
        Some(GateClass::Merge(before.tier))
    } else if from == TransitionId::I53 {
        Some(GateClass::Question(QuestionCategory::LaneOverlap))
    } else {
        None
    }
}

/// Whether `class` is a person gate in every profile for the issue: a class of the floor, or a
/// merge whose facts put it in the floor.
fn in_the_floor(class: GateClass, issue: &IssueView) -> bool {
    FLOOR.contains(&class) || (matches!(class, GateClass::Merge(_)) && merge_in_floor(issue))
}

/// Invariant 8 on the model: a step that changes what the engine holds records at least one
/// event, so that the last event of the state is the one last applied (the ledger written only by
/// the engine, and the state its fold).
pub(crate) fn last_event_applied(changed: bool, recorded: bool) -> Option<Failure> {
    (changed && !recorded).then(|| failure("E2", Invariant::LastEventApplied.id()))
}

/// An input of a machine of the model checked on one step: its outcome, its step when a row
/// applies, and the failures of E1, of the oracle of T15 and of E6 on it. The one evaluation of
/// an input that the issue, the gate and the sessions of the model share.
pub(crate) struct Checked {
    /// The outcome of the selection.
    pub(crate) outcome: Outcome,
    /// The step, when a row applies.
    pub(crate) step: Option<Step>,
    /// The failures found on the step.
    pub(crate) failures: Vec<Failure>,
}

impl Checked {
    /// Whether the engine records an event for the input: a row recorded one, or the input is
    /// recorded as `input_ignored` (invariant 8).
    pub(crate) fn recorded(&self) -> bool {
        self.step.as_ref().map_or_else(
            || matches!(self.outcome, Outcome::Ignored(_)),
            |s| !s.records.is_empty(),
        )
    }

    /// The row the input applies, when one does.
    pub(crate) fn row(&self) -> Option<TransitionId> {
        self.step.as_ref().map(|s| s.row)
    }
}

/// `input` taken as `on` on `view` in `source`, with the defect planted: the selection and its
/// outcome (E1), a result the step rejects taken by I28 or I29, then the step of its row with the
/// oracle of T15 and E6 on it. With [`Defect::SilentAnswer`], G4 records nothing, after the
/// oracle of T15, so that only invariant 8 sees it.
pub(crate) fn checked_step(
    source: Source,
    on: InputKind,
    view: &IssueView,
    input: &InputView,
    defect: Defect,
) -> Checked {
    let chosen = select(source, on, view, input);
    let mut found = outcome(&chosen, source, on, view, input);
    if defect == Defect::OverlappingSelectors && found == Outcome::Row(TransitionId::I21) {
        found = Outcome::Ambiguous(vec![TransitionId::I21, TransitionId::I22]);
    }
    let mut failures: Vec<Failure> = e1(&found).into_iter().collect();
    let kind = if matches!(found, Outcome::Rejected { .. }) {
        InputKind::Refused(ResultInput::of(input.input))
    } else {
        on
    };
    let mut step = step_planted(source, kind, view, input, defect);
    if let Some(taken) = step.as_mut() {
        failures.extend(on_step(view, taken));
        failures.extend(e6(view, input, taken));
        if defect == Defect::SilentAnswer && taken.row == TransitionId::G4 {
            taken.records.clear();
        }
    }
    Checked {
        outcome: found,
        step,
        failures,
    }
}

/// An edge of the explored graph.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the facts of an edge that E4 and E5 read, each one boolean"
)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    /// The state it leaves.
    pub(crate) from: usize,
    /// The state it reaches.
    pub(crate) to: usize,
    /// A counter grew (turns, attempts, retries, agent questions) or a new external head was
    /// pushed.
    pub(crate) growth: bool,
    /// The row of the input is I24, I34 or I36, which E4 does not count.
    pub(crate) excluded: bool,
    /// It opens a dispatch.
    pub(crate) dispatch: bool,
    /// A person produced its action: an approval, an answer, an unblock, a stop or a change of
    /// status.
    pub(crate) person: bool,
    /// Its action is an observation that the tracker or the CI delivers (a webhook), not one of
    /// what a person does.
    pub(crate) delivered: bool,
    /// Its action is a result of the open dispatch.
    pub(crate) result: bool,
    /// The position of its action among the actions of the state it leaves.
    pub(crate) action: usize,
}

/// E4: the expanded non-terminal states from which no sequence of inputs, through rows other
/// than I24, I34 and I36, reaches another `issue_state` or a state without one of their holds.
/// A state that reaches one not expanded (the depth of the search) is not judged.
pub(crate) fn e4(states: &[World], expanded: &[bool], edges: &[Edge]) -> Vec<usize> {
    stuck(states, expanded, edges, |_| true)
}

/// E4 when an interruption takes some actions away: the states with no way out by the
/// actions `kept` leaves, which a person, a lease expiry or a reconciliation must provide.
/// Without the deliveries of the tracker and the CI, a lost webhook; without the results, the
/// engine restarted in the middle of a step (#359, decided by the maintainer on 2026-12-19).
pub(crate) fn stuck(
    states: &[World],
    expanded: &[bool],
    edges: &[Edge],
    kept: impl Fn(&Edge) -> bool,
) -> Vec<usize> {
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); states.len()];
    for e in edges.iter().filter(|e| !e.excluded && kept(e)) {
        next[e.from].push(e.to);
    }
    let parts = components(&next);
    let mut part_of = vec![0; states.len()];
    for (p, part) in parts.iter().enumerate() {
        for s in part {
            part_of[*s] = p;
        }
    }
    // Tarjan gives the components in reverse topological order: the successors of a component
    // come before it, so one pass folds what each reaches.
    let mut reach: Vec<(BTreeSet<IssueState>, Option<BTreeSet<HoldReason>>, bool)> =
        Vec::with_capacity(parts.len());
    for part in &parts {
        let mut issue_states = BTreeSet::new();
        let mut holds: Option<BTreeSet<HoldReason>> = None;
        let mut open = false;
        for s in part {
            let v = &states[*s].model;
            issue_states.insert(v.state);
            holds = Some(match holds {
                None => v.holds.clone(),
                Some(h) => h.intersection(&v.holds).copied().collect(),
            });
            open |= !expanded[*s];
            for t in &next[*s] {
                let q = part_of[*t];
                if q == reach.len() {
                    continue;
                }
                let (st, h, o) = &reach[q];
                issue_states.extend(st.iter().copied());
                if let (Some(mine), Some(theirs)) = (holds.as_mut(), h) {
                    *mine = mine.intersection(theirs).copied().collect();
                }
                open |= *o;
            }
        }
        reach.push((issue_states, holds, open));
    }
    (0..states.len())
        .filter(|s| {
            let v = &states[*s].model;
            let (issue_states, holds, open) = &reach[part_of[*s]];
            expanded[*s]
                && !v.state.is_terminal()
                && !open
                && issue_states.len() == 1
                && holds.as_ref().is_some_and(|h| v.holds.is_subset(h))
        })
        .collect()
}

/// E5: the strongly connected parts of the graph without its growth edges, its self-loops and
/// the actions of a person, that pass through two issue states or more, or through a dispatch;
/// each as its states. A cycle that needs an action of a person at every turn does not count:
/// only the engine, the agents and the external actors (CI, tracker) drive a loop (#359, decided
/// by the maintainer on 2026-12-19).
pub(crate) fn e5(states: &[World], edges: &[Edge]) -> Vec<Vec<usize>> {
    let kept: Vec<&Edge> = edges
        .iter()
        .filter(|e| !e.growth && !e.person && e.from != e.to)
        .collect();
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); states.len()];
    for e in &kept {
        next[e.from].push(e.to);
    }
    let mut loops = Vec::new();
    for part in components(&next) {
        if part.len() < 2 {
            continue;
        }
        let members: BTreeSet<usize> = part.iter().copied().collect();
        let issue_states: BTreeSet<IssueState> =
            part.iter().map(|s| states[*s].model.state).collect();
        let dispatch = kept
            .iter()
            .any(|e| e.dispatch && members.contains(&e.from) && members.contains(&e.to));
        if issue_states.len() > 1 || dispatch {
            loops.push(part);
        }
    }
    loops
}

/// The strongly connected components of the graph `next` (Tarjan, iterative).
fn components(next: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = next.len();
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut out = Vec::new();
    let mut counter = 0;
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        let mut work: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some((v, i)) = work.pop() {
            if i == 0 {
                index[v] = counter;
                low[v] = counter;
                counter += 1;
                stack.push(v);
                on_stack[v] = true;
            }
            if let Some(&w) = next[v].get(i) {
                work.push((v, i + 1));
                if index[w] == usize::MAX {
                    work.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[v]);
            }
            if low[v] == index[v] {
                let mut part = Vec::new();
                while let Some(w) = stack.pop() {
                    on_stack[w] = false;
                    part.push(w);
                    if w == v {
                        break;
                    }
                }
                out.push(part);
            }
        }
    }
    out
}

/// Whether the row of a step is one that E4 does not count: I24, I34 or I36.
pub(crate) const fn excluded(row: Option<TransitionId>) -> bool {
    matches!(
        row,
        Some(TransitionId::I24 | TransitionId::I34 | TransitionId::I36)
    )
}
