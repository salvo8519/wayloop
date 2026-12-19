//! The properties of plan rule 10 (task T16), each a named predicate: E1 to E3 and E9 on one
//! step, E4 and E5 on the explored graph.
//!
//! - E1: one row, one refusal or one recorded rejection for each pair of state and input.
//! - E2: the invariants 1, 2, 4, 9, 10 and 11 of section Invariants on the model, and the
//!   narrowing of the model states (`possible`). Invariant 3 holds by construction (the holds
//!   are a set) and 12 by the model step (a reopened item is `open`); 5, 6 and 8 need two issues,
//!   two sessions and the ledger, which the model of one issue does not hold (AC20, AC56 check
//!   them on the state); the counts of invariant 7 are abstract in the model (below or at their
//!   limit).
//! - E3 and E9: no merge gate opened or waived and no merge of I18 at a recorded head other than
//!   `verified_head`, or while an item is neither confirmed nor dropped.
//! - E4: no stuck state; E5: no unbounded loop.

use std::collections::BTreeSet;

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{HoldReason, IssueState};

use super::super::checklist::confirmed_or_dropped;
use super::super::conditions::ConditionId;
use super::super::selection::Outcome;
use super::super::transitions::TransitionId;
use super::super::view::{InputView, IssueView};
use super::environment::World;
use super::model::possible;
use super::step::{Step, check};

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

/// E2: the invariants of one issue and the narrowing of the model, on a world reached.
pub(crate) fn e2(world: &World) -> Vec<Failure> {
    let m = &world.model;
    let v = &m.view;
    let mut out = Vec::new();
    let at = |step| v.state == IssueState::Step(step);
    let terminal = v.state.is_terminal();
    if (at(IssueStep::Merge) || terminal) && (v.checked_out || v.dispatch_open) {
        out.push(failure(
            "E2",
            "invariant 1: a checkout or a dispatch at merge or after",
        ));
    }
    if terminal && (!v.holds.is_empty() || !m.questions.is_empty()) {
        out.push(failure(
            "E2",
            "invariant 4: a hold or a pending gate after the end",
        ));
    }
    if m.closed.is_some() != v.holds.contains(&HoldReason::PullRequestClosed) {
        out.push(failure(
            "E2",
            "invariant 9: closed_pull_request without its hold, or the hold without it",
        ));
    }
    if let Some(pr) = &v.pull_request {
        if !pr.heads.contains(&pr.head) {
            out.push(failure(
                "E2",
                "invariant 10: the recorded head not in heads",
            ));
        }
    }
    let questions = !m.questions.is_empty() || m.no_unit_question_pending;
    if questions != v.holds.contains(&HoldReason::Question) {
        out.push(failure("E2", "the hold question without a question held"));
    }
    if at(IssueStep::Merge) && !confirmed_or_dropped(v) {
        out.push(failure(
            "E9",
            "invariant 11: an item not confirmed at merge",
        ));
    }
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
            &found.model.view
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
            let v = &states[*s].model.view;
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
            let v = &states[*s].model.view;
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
            part.iter().map(|s| states[*s].model.view.state).collect();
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
