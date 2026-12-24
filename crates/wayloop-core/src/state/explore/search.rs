//! The search of plan rule 10 (task T16): from the initial state of each configuration, every
//! action of the environment applied to every state reached, breadth first, each distinct state
//! expanded once, then seeded random walks; the properties after every step, and E4 and E5 on
//! the explored graph. A failure gives the shortest sequence that reaches it.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, HoldReason, RiskTier};

use super::super::invariants::Invariant;
use super::super::selection::Outcome;
use super::super::transitions::{
    Effect, GatePhase, InputKind, Source, TransitionId, counts_a_turn, row,
};
use super::super::view::{InputView, IssueView, ItemState, ItemView, PullRequestView};
use super::environment::{Action, World, actions};
use super::gates::gate_step;
use super::model::PERSON_GATES;
use super::properties::{
    Checked, Edge, Failure, checked_step, e2, e4, e5, excluded, last_event_applied, stuck,
};
use super::sessions::{Sessions, releases_checkouts};
use super::step::{Defect, model_of};
use crate::test_support::SplitMix64;

/// A configuration of plan rule 10: the effective set of person gates, the tier, the required
/// checks of the policy, the coverage units of the task and a security-sensitive path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Configuration {
    /// The position of the effective set in [`PERSON_GATES`].
    pub(crate) gates: usize,
    /// The tier.
    pub(crate) tier: RiskTier,
    /// The policy lists two required checks.
    pub(crate) checks: bool,
    /// The task has no coverage unit.
    pub(crate) no_coverage_unit: bool,
    /// A changed path is security-sensitive.
    pub(crate) security_sensitive: bool,
}

impl Configuration {
    /// Every configuration the model explores.
    pub(crate) fn all() -> Vec<Self> {
        let mut out = Vec::new();
        for gates in 0..PERSON_GATES.len() {
            for tier in [RiskTier::Small, RiskTier::Substantial] {
                for checks in [false, true] {
                    for no_coverage_unit in [false, true] {
                        for security_sensitive in [false, true] {
                            out.push(Self {
                                gates,
                                tier,
                                checks,
                                no_coverage_unit,
                                security_sensitive,
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// The initial world: an issue at `open`, ready, with the two declared items of plan rule 10
    /// open (a `requirement` item of `analysis_and_planning` and a `test` item of
    /// `development`; the `requirement` item of `review` is derived by I13), nothing pushed.
    pub(crate) fn initial(self) -> World {
        let item = |phase, kind| ItemView {
            phase,
            kind,
            state: ItemState::Open,
            checked_by: None,
            checked_at: None,
        };
        let view = IssueView {
            person_gates: PERSON_GATES[self.gates].clone(),
            tier: self.tier,
            review_skipped_by_tier: self.tier == RiskTier::Small,
            checks: if self.checks {
                vec![None, None]
            } else {
                Vec::new()
            },
            no_coverage_unit: self.no_coverage_unit,
            security_sensitive_change: self.security_sensitive,
            items: vec![
                item(CyclePhase::AnalysisAndPlanning, EvidenceKind::Requirement),
                item(CyclePhase::Development, EvidenceKind::Test),
            ],
            ..IssueView::default()
        };
        World {
            model: model_of(view),
            remote: None,
            ci_ran: std::collections::BTreeSet::new(),
            reported: [None; 2],
            sessions: None,
        }
    }

    /// The initial world with the two sessions of the model, neither started (task T16b).
    pub(crate) fn with_sessions(self) -> World {
        let mut world = self.initial();
        world.sessions = Some(Sessions::NONE);
        world
    }
}

/// A builder of the tests of the search and of its regressions: the initial world of
/// `configuration` at `step`, its pull request opened, verified and pushed at H1, after `change`.
pub(crate) fn at_h1(
    configuration: Configuration,
    step: wayloop_schemas::IssueStep,
    change: impl FnOnce(&mut World),
) -> World {
    let mut world = configuration.initial();
    let v = &mut world.model;
    v.state = wayloop_schemas::state::IssueState::Step(step);
    v.pull_request = Some(PullRequestView::opened_at(super::model::H1));
    v.verified_head = Some(super::model::H1);
    world.remote = Some(super::model::H1);
    change(&mut world);
    world
}

/// A successor of a world by one action.
pub(crate) struct Successor {
    /// The world reached.
    pub(crate) world: World,
    /// The row of the input, when one applied.
    pub(crate) row: Option<TransitionId>,
    /// A counter grew or a new external head was pushed (E5).
    pub(crate) growth: bool,
    /// The failures of the properties on the step.
    pub(crate) failures: Vec<Failure>,
    /// What the search counts: I39 selected by a check run, I22 from `merge`.
    pub(crate) hits: [bool; 2],
    /// The engine recorded an event: a row recorded one, or the input was recorded as
    /// `input_ignored` or held with `reconciliation_required` (invariant 8).
    pub(crate) recorded: bool,
}

/// The successors of `world` by `action`: one, or two when a counter of the issue grows below
/// its limit, since the model holds whether it reaches the limit, not its value. After each, the
/// checkout follows the issue, and invariants 6 and 8 are checked (task T16b).
pub(crate) fn successors(world: &World, action: &Action, defect: Defect) -> Vec<Successor> {
    let mut out = match action {
        Action::Push(head) => {
            let mut next = world.clone();
            next.remote = Some(*head);
            vec![plain(next, true)]
        }
        Action::Gate(input) => gate_successors(world, input, defect),
        Action::Input(on, input) => issue_successors(world, *on, input, defect),
        Action::Claim(slot, input) => {
            let claim = InputKind::Input(input.input);
            let mut out = issue_successors(world, claim, input, defect);
            for next in &mut out {
                if let Some(sessions) = next.world.sessions.as_mut()
                    && next.world.model.checked_out
                    && !world.model.checked_out
                {
                    sessions.holder = Some(*slot);
                }
            }
            out
        }
        Action::Session(slot, on, input) => session_successors(world, *slot, *on, input, defect),
    };
    for next in &mut out {
        settle(world, next);
    }
    out
}

/// After a step: the checkout of the sessions follows the issue, the sessions are put in their
/// canonical order, and invariants 6 and 8 are checked.
fn settle(before: &World, next: &mut Successor) {
    let checked_out = next.world.model.checked_out;
    if let Some(sessions) = next.world.sessions.as_mut() {
        if !checked_out {
            sessions.holder = None;
        }
        *sessions = sessions.canonical();
        if !sessions.checkout_of_an_open_session(checked_out) {
            next.failures.push(Failure {
                property: "E2",
                what: Invariant::CheckoutOfAnOpenSession.id().to_owned(),
            });
        }
    }
    let changed = next.world.model != before.model || next.world.sessions != before.sessions;
    next.failures
        .extend(last_event_applied(changed, next.recorded));
}

/// An approval or an answer on the pending gate beside the issue ([`gate_step`]): G2 resolves
/// the merge gate, which the model of the issue reads as approved (`merge_gate_passed`, not
/// `merge_gate_waived`); G4 resolves a question, and the answer is then the input of the issue
/// (I32); G6 records `input_ignored` for an input that fails their guards. With
/// [`Defect::Unrecorded`], the merge gate passes with nothing recorded.
fn gate_successors(world: &World, input: &InputView, defect: Defect) -> Vec<Successor> {
    let mut next = world.clone();
    if defect == Defect::Unrecorded && input.input == InputName::Approval {
        next.model.merge_gate_passed = input.actor_is_approver;
        return vec![plain(next, false)];
    }
    let on = InputKind::Input(input.input);
    let (phase, checked) = gate_step(GatePhase::Pending, on, &world.model, input, defect);
    let resolved = phase == GatePhase::Resolved;
    if resolved && input.input == InputName::Answer {
        let out = issue_successors(world, InputKind::HoldsInput, input, defect);
        return composed(out, &checked);
    }
    if resolved && input.decision_approve {
        next.model.merge_gate_passed = true;
        next.model.merge_gate_waived = false;
    }
    vec![from_step(next, &checked)]
}

/// The successor `next` of a step of a gate or of a session, with its row, its failures and
/// whether it recorded an event.
fn from_step(next: World, checked: &Checked) -> Successor {
    let mut reached = plain_with(next, false, checked.failures.clone());
    reached.row = checked.row();
    reached.recorded = checked.recorded();
    reached
}

/// The successors of the issue `out` after the step `first` of a gate or a session that the same
/// input took first: the failures of that step added, and its events among those recorded.
fn composed(mut out: Vec<Successor>, first: &Checked) -> Vec<Successor> {
    for reached in &mut out {
        reached.failures.extend(first.failures.iter().cloned());
        reached.recorded |= first.recorded();
    }
    out
}

/// The input `on` of the session of `slot`: its row on the session machine, then, when that row
/// releases the checkouts of the session and the session holds the checkout of the issue, the
/// same input on the issue (I30, I31). With [`Defect::LeaseKeepsCheckout`], the end of a lease
/// leaves the checkout held.
fn session_successors(
    world: &World,
    slot: usize,
    on: InputKind,
    input: &InputView,
    defect: Defect,
) -> Vec<Successor> {
    let Some(sessions) = world.sessions else {
        return Vec::new();
    };
    let source = sessions.source(slot, on);
    let checked = checked_step(source, on, &world.model, input, defect);
    let Some(step) = &checked.step else {
        return vec![from_step(world.clone(), &checked)];
    };
    let mut next = world.clone();
    if let (Source::Session(phase), Some(s)) = (step.state, next.sessions.as_mut()) {
        s.phases[slot] = phase;
    }
    let releases = sessions.holder == Some(slot)
        && row(step.row).is_some_and(releases_checkouts)
        && !(defect == Defect::LeaseKeepsCheckout && on == InputKind::LeaseEnded);
    if !releases {
        return vec![from_step(next, &checked)];
    }
    composed(issue_successors(&next, on, input, defect), &checked)
}

/// The successors of the issue by `input` taken as `on`.
fn issue_successors(
    world: &World,
    on: InputKind,
    input: &InputView,
    defect: Defect,
) -> Vec<Successor> {
    let source = world.source();
    let view = &world.model;
    let checked = checked_step(source, on, view, input, defect);
    let mut next = world.clone();
    if input.input == InputName::PullRequestChecksCompleted {
        next.ci_ran.extend(input.head);
    }
    if input.input == InputName::PullRequestSynchronized {
        next.reported[0] = input.head;
    }
    if input.input == InputName::BranchChangesObserved {
        next.reported[1] = input.head;
    }
    if checked.outcome == Outcome::Reconciliation {
        // R32: an observation that no row takes holds the issue for reconciliation, recorded as
        // `reconciliation_required`.
        next.model.holds.insert(HoldReason::ReconciliationRequired);
        let mut held = plain_with(next, false, checked.failures);
        held.recorded = true;
        return vec![held];
    }
    let Some(step) = checked.step else {
        return vec![from_step(next, &checked)];
    };
    let failures = checked.failures;
    let first = step.applied.first().map(|a| a.row.id);
    let hits = [
        first == Some(TransitionId::I39)
            && on == InputKind::Input(InputName::PullRequestChecksCompleted),
        first == Some(TransitionId::I22)
            && view.state
                == wayloop_schemas::state::IssueState::Step(wayloop_schemas::IssueStep::Merge),
    ];
    next.model = step.model;
    if first == Some(TransitionId::I44) && defect != Defect::NothingPushed {
        // The result of `pull_request` names the head of the remote branch after the step.
        next.remote = input.head;
    }
    let dispatched = step.applied.iter().any(|a| a.row.id == TransitionId::I3);
    let turn = dispatched && input.step.is_some_and(counts_a_turn);
    let review = dispatched && input.step == Some(wayloop_schemas::IssueStep::Review);
    let grows = turn || !step.counted.is_empty();
    let mut out = Vec::new();
    for reached in counters(&next, &step.counted, turn, review) {
        let mut f = failures.clone();
        f.extend(e2(&reached));
        out.push(Successor {
            world: reached,
            row: first,
            growth: grows,
            failures: f,
            hits,
            recorded: !step.records.is_empty(),
        });
    }
    out
}

/// A successor that applies no row.
fn plain(world: World, growth: bool) -> Successor {
    plain_with(world, growth, Vec::new())
}

/// A successor that applies no row, with the `failures` found on the way and E2 on `world`.
fn plain_with(world: World, growth: bool, mut failures: Vec<Failure>) -> Successor {
    failures.extend(e2(&world));
    Successor {
        world,
        row: None,
        growth,
        failures,
        hits: [false; 2],
        recorded: false,
    }
}

/// The worlds after the counters of the issue grow, by the effects `counted` of the table and
/// by a `turn`: below its limit a counter may stay below or reach it.
fn counters(next: &World, counted: &[Effect], turn: bool, review: bool) -> Vec<World> {
    let mut out = vec![next.clone()];
    let c = &next.model.counters;
    let mut flips: Vec<fn(&mut World)> = Vec::new();
    if counted.contains(&Effect::AttemptPlusOne) && !c.attempts_at_limit {
        flips.push(|w| w.model.counters.attempts_at_limit = true);
    }
    if counted.contains(&Effect::RetriesPlusOne) && !c.retries_at_limit {
        flips.push(|w| w.model.counters.retries_at_limit = true);
    }
    if counted.contains(&Effect::AgentQuestionsPlusOne) && !c.agent_questions_at_limit {
        flips.push(|w| w.model.counters.agent_questions_at_limit = true);
    }
    if turn && !c.turns_at_limit {
        flips.push(|w| w.model.counters.turns_at_limit = true);
    }
    // A dispatch of `review` counts against the verification reserve of its pass.
    if review && !c.review_reserve_at_limit {
        flips.push(|w| w.model.counters.review_reserve_at_limit = true);
    }
    for flip in flips {
        let mut more = Vec::new();
        for w in &out {
            let mut reached = w.clone();
            flip(&mut reached);
            more.push(reached);
        }
        out.extend(more);
    }
    out
}

/// What a search found.
#[derive(Debug, Default)]
pub(crate) struct Report {
    /// The distinct states reached.
    pub(crate) states: usize,
    /// The edges explored.
    pub(crate) edges: usize,
    /// Each failure with the shortest sequence of actions that reaches it, one per kind of
    /// failure.
    pub(crate) failures: BTreeMap<Failure, Vec<String>>,
    /// The states in which I39 is selected by a check run, and I22 applies from `merge`.
    pub(crate) hits: [usize; 2],
}

/// The search from `initial` breadth first to `depth`, with E4 and E5 on the graph.
pub(crate) fn explore(initial: World, depth: u32, defect: Defect) -> Report {
    let mut index: BTreeMap<World, usize> = BTreeMap::new();
    let mut states: Vec<World> = vec![initial.clone()];
    let mut parent: Vec<Option<(usize, String)>> = vec![None];
    let mut level: Vec<u32> = vec![0];
    let mut expanded: Vec<bool> = vec![false];
    let mut edges: Vec<Edge> = Vec::new();
    let mut report = Report::default();
    index.insert(initial, 0);
    let mut at = 0;
    while at < states.len() {
        if level[at] >= depth {
            at += 1;
            continue;
        }
        expanded[at] = true;
        let world = states[at].clone();
        for (position, action) in actions(&world, defect).into_iter().enumerate() {
            for next in successors(&world, &action, defect) {
                let to = if let Some(to) = index.get(&next.world) {
                    *to
                } else {
                    let to = states.len();
                    index.insert(next.world.clone(), to);
                    states.push(next.world.clone());
                    parent.push(Some((at, label(&action))));
                    level.push(level[at] + 1);
                    expanded.push(false);
                    to
                };
                for (i, hit) in next.hits.iter().enumerate() {
                    report.hits[i] += usize::from(*hit);
                }
                for f in next.failures {
                    report.failures.entry(f).or_insert_with(|| {
                        let mut path = sequence(&parent, at);
                        path.push(label(&action));
                        path
                    });
                }
                edges.push(Edge {
                    from: at,
                    to,
                    growth: next.growth,
                    excluded: excluded(next.row),
                    dispatch: !world.model.dispatch_open && states[to].model.dispatch_open,
                    action: position,
                    person: action.by_person(),
                    delivered: action.delivered(),
                    result: action.is_result(),
                });
            }
        }
        at += 1;
    }
    let lost: Vec<usize> = stuck(&states, &expanded, &edges, |e| !e.delivered);
    let restarted: Vec<usize> = stuck(&states, &expanded, &edges, |e| !e.result);
    for (property, found) in [
        ("E4", e4(&states, &expanded, &edges)),
        ("E4 lost webhook", lost),
        ("E4 restart", restarted),
    ] {
        for at in found {
            let f = Failure {
                property,
                what: format!("stuck at {:?}", states[at].model.state),
            };
            report
                .failures
                .entry(f)
                .or_insert_with(|| sequence(&parent, at));
        }
    }
    for part in e5(&states, &edges) {
        let first = part.iter().copied().min().unwrap_or(0);
        let cycle = cycle(&states, &edges, &part, first, defect);
        let f = Failure {
            property: "E5",
            what: format!(
                "a loop through {:?}",
                part.iter()
                    .map(|s| states[*s].model.state)
                    .collect::<std::collections::BTreeSet<_>>()
            ),
        };
        report.failures.entry(f).or_insert_with(|| {
            let mut path = sequence(&parent, first);
            path.push("then the loop:".to_owned());
            path.extend(cycle);
            path
        });
    }
    report.states = states.len();
    report.edges = edges.len();
    report
}

/// `walks` random walks of `length` actions from `initial`, from `seed`, with the properties of
/// one step. A step into `done` or `superseded` is checked and not taken, so that each walk makes
/// `length` steps.
pub(crate) fn walks(
    initial: &World,
    walks: usize,
    length: usize,
    seed: u64,
    defect: Defect,
) -> Report {
    let mut random = SplitMix64(seed);
    let mut report = Report::default();
    for _ in 0..walks {
        let mut world = initial.clone();
        let mut path: Vec<String> = Vec::new();
        for _ in 0..length {
            let all = actions(&world, defect);
            if all.is_empty() {
                break;
            }
            let action = &all[random.below(all.len() as u64)];
            if let Some(f) = redelivered(&world, action, defect) {
                report.failures.entry(f).or_insert_with(|| {
                    let mut p = path.clone();
                    p.push(label(action));
                    p
                });
            }
            let mut next = successors(&world, action, defect);
            if next.is_empty() {
                break;
            }
            let pick = random.below(next.len() as u64);
            let reached = next.swap_remove(pick);
            path.push(label(action));
            for (i, hit) in reached.hits.iter().enumerate() {
                report.hits[i] += usize::from(*hit);
            }
            for f in reached.failures {
                report.failures.entry(f).or_insert_with(|| path.clone());
            }
            report.edges += 1;
            // A terminal state is checked, not entered: the walk goes on from where it is, so
            // that it reaches the depth of its length.
            if reached.world.model.state.is_terminal() {
                path.pop();
                continue;
            }
            world = reached.world;
        }
    }
    report
}

/// The actions of a shortest cycle from `first` back to it inside `part`, without growth edges.
fn cycle(
    states: &[World],
    edges: &[Edge],
    part: &[usize],
    first: usize,
    defect: Defect,
) -> Vec<String> {
    let members: std::collections::BTreeSet<usize> = part.iter().copied().collect();
    let inside: Vec<&Edge> = edges
        .iter()
        .filter(|e| {
            !e.growth
                && !e.person
                && e.from != e.to
                && members.contains(&e.from)
                && members.contains(&e.to)
        })
        .collect();
    let mut back: BTreeMap<usize, &Edge> = BTreeMap::new();
    let mut queue = std::collections::VecDeque::from([first]);
    let mut seen = std::collections::BTreeSet::from([first]);
    while let Some(s) = queue.pop_front() {
        for e in inside.iter().filter(|e| e.from == s) {
            if e.to == first {
                let mut path = vec![*e];
                let mut here = s;
                while here != first {
                    let Some(prev) = back.get(&here) else { break };
                    path.push(prev);
                    here = prev.from;
                }
                path.reverse();
                return path
                    .iter()
                    .map(|e| {
                        let all = actions(&states[e.from], defect);
                        let name = all.get(e.action).map_or_else(String::new, label);
                        format!("{name} -> {:?}", states[e.to].model.state)
                    })
                    .collect();
            }
            if seen.insert(e.to) {
                back.insert(e.to, e);
                queue.push_back(e.to);
            }
        }
    }
    Vec::new()
}

/// An observation delivered twice (a duplicated webhook) carries an `external_id` already
/// recorded: I0 takes it and the world stays as it is (R33; #359, interruption (a)). A failure
/// when it does not.
fn redelivered(world: &World, action: &Action, defect: Defect) -> Option<Failure> {
    let Action::Input(on, input) = action else {
        return None;
    };
    if on.class() != Some(super::super::transitions::InputClass::Observation) {
        return None;
    }
    let mut again = input.clone();
    again.external_id_recorded = true;
    let next = successors(world, &Action::Input(*on, again), defect);
    let unchanged = next.len() == 1
        && next[0].row == Some(TransitionId::I0)
        && next[0].world.model == world.model;
    (!unchanged).then(|| Failure {
        property: "E1 duplicated webhook",
        what: format!("{} delivered twice changes the issue", on.id()),
    })
}

/// The actions from the initial state to state `at`.
fn sequence(parent: &[Option<(usize, String)>], at: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut here = at;
    while let Some(Some((from, action))) = parent.get(here) {
        out.push(action.clone());
        here = *from;
    }
    out.reverse();
    out
}

/// A short description of an action for a sequence.
fn label(action: &Action) -> String {
    match action {
        Action::Push(head) => format!("push {head:?}"),
        Action::Gate(input) => {
            format!(
                "{} on the gate {:?}, option {:?}, approver {}",
                input.input.id(),
                input.gate,
                input.option,
                input.actor_is_approver
            )
        }
        Action::Claim(slot, input) => {
            format!("claim by session {slot}, open {}", input.session_open)
        }
        Action::Session(slot, on, input) => {
            format!(
                "session {slot}: {} {} hand-over {}",
                on.id(),
                input.input.id(),
                input.handover_carried
            )
        }
        Action::Input(on, input) => {
            let mut text = on.id().to_owned();
            if *on != InputKind::Input(input.input) {
                let _ = write!(text, " ({})", input.input.id());
            }
            if let Some(head) = input.head {
                let _ = write!(text, " at {head:?}");
            }
            if let Some(hold) = input.hold {
                let _ = write!(text, " naming {}", hold.id());
            }
            if let Some(option) = input.option {
                let _ = write!(text, " {}", option.id());
            }
            if !input.checklist.answers.is_empty() {
                let _ = write!(text, " answers {:?}", input.checklist.answers);
            }
            if !input.verification_passed && input.input == InputName::VerificationResult {
                text.push_str(" failed");
            }
            if !input.schema_valid {
                text.push_str(" invalid");
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    // A test stops at the line that failed.
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use std::collections::BTreeSet;

    use wayloop_schemas::IssueStep;
    use wayloop_schemas::state::{HoldReason, IssueState};

    use super::super::super::transitions::SessionPhase;
    use super::super::super::view::ClosedPullRequest;
    use super::super::model::{H1, H2};
    use super::*;

    /// The world of the first configuration at `step`, checked out, after `change`.
    fn world_at(step: IssueStep, change: impl FnOnce(&mut World)) -> World {
        let mut world = Configuration::all()[0].initial();
        world.model.state = IssueState::Step(step);
        world.model.checked_out = true;
        for item in &mut world.model.items {
            item.checked_at = None;
        }
        change(&mut world);
        world
    }

    /// The properties that fail in `report`.
    fn failed(report: &Report) -> BTreeSet<&'static str> {
        report.failures.keys().map(|f| f.property).collect()
    }

    /// At `pull_request` with a dispatch open, the pull request recorded at H1 and the head
    /// `verify` passed, H2, pushed: a push observed at H2 selects I21.
    fn dispatched_with_a_push() -> World {
        at_h1(Configuration::all()[0], IssueStep::PullRequest, |w| {
            w.model.checked_out = true;
            w.model.dispatch_open = true;
            w.model.verified_head = Some(H2);
            w.remote = Some(H2);
        })
    }

    #[test]
    fn e1_fails_on_two_rows_selected_together() {
        let world = dispatched_with_a_push();
        assert!(!failed(&explore(world.clone(), 1, Defect::None)).contains("E1"));
        let planted = explore(world, 1, Defect::OverlappingSelectors);
        assert!(failed(&planted).contains("E1"), "{:?}", planted.failures);
    }

    #[test]
    fn e2_fails_on_an_unblock_that_keeps_the_closed_pull_request() {
        let world = world_at(IssueStep::Build, |w| {
            w.model.holds.insert(HoldReason::PullRequestClosed);
            w.model.closed_pull_request = Some(ClosedPullRequest {
                pull_request: PullRequestView::opened_at(H1),
                checks: Vec::new(),
            });
        });
        assert!(!failed(&explore(world.clone(), 1, Defect::None)).contains("E2"));
        let planted = explore(world, 1, Defect::KeepsClosedPullRequest);
        assert!(failed(&planted).contains("E2"), "{:?}", planted.failures);
    }

    #[test]
    fn e3_fails_on_a_merge_gate_opened_at_a_head_verify_never_checked() {
        // The pull request at H1, `verify` passed H2, which is not published: a green run at H1
        // selects I51; without its condition on `verified_head`, I16 opens the merge gate.
        let world = at_h1(Configuration::all()[0], IssueStep::PullRequest, |w| {
            w.model.verified_head = Some(H2);
            w.remote = None;
            w.model.items.clear();
        });
        assert!(!failed(&explore(world.clone(), 1, Defect::None)).contains("E3"));
        let planted = explore(world, 1, Defect::MergeAtAnyHead);
        assert!(failed(&planted).contains("E3"), "{:?}", planted.failures);
    }

    #[test]
    fn e9_fails_on_a_merge_gate_opened_with_an_item_open() {
        // The pull request at H1, verified at H1, after its `pull_request` step, with an item
        // checked and not confirmed: a green run at H1 selects I54, which keeps the issue at
        // `pull_request`; I16 in its place opens the merge gate.
        let world = at_h1(Configuration::all()[0], IssueStep::PullRequest, |w| {
            w.model.pull_request_pass_completed = true;
            if let Some(first) = w.model.items.first_mut() {
                first.state = ItemState::Checked;
            }
        });
        assert!(!failed(&explore(world.clone(), 1, Defect::None)).contains("E9"));
        let planted = explore(world, 1, Defect::MergeWithOpenItem);
        assert!(failed(&planted).contains("E9"), "{:?}", planted.failures);
    }

    /// Whether `report` fails invariant `invariant`.
    fn breaks(report: &Report, invariant: Invariant) -> bool {
        report
            .failures
            .keys()
            .any(|f| f.property == "E2" && f.what == invariant.id())
    }

    #[test]
    fn invariant_8_fails_on_a_merge_gate_passed_with_nothing_recorded() {
        // At `merge`, the gate pending: its approval is a step of G2, which records
        // `approval_recorded` and `gate_resolved`; passed with nothing recorded, the state
        // changes without an event, and the last event is not the one last applied.
        let world = at_h1(Configuration::all()[0], IssueStep::Merge, |w| {
            w.model.items.clear();
            w.model.changed_paths_at = Some(H1);
            // The gate opened by I16.
            w.model.merge_gate_opened = true;
        });
        let fine = explore(world.clone(), 1, Defect::None);
        assert!(
            !breaks(&fine, Invariant::LastEventApplied),
            "{:?}",
            fine.failures
        );
        let planted = explore(world, 1, Defect::Unrecorded);
        assert!(
            breaks(&planted, Invariant::LastEventApplied),
            "{:?}",
            planted.failures
        );
    }

    #[test]
    fn invariant_8_fails_on_an_answer_that_records_nothing_on_its_gate() {
        // At `build`, two questions held: an answer to one is G4 on its gate, then I32 on the
        // issue, which removes no hold and records nothing, since the other question still holds
        // it; the events are those of G4. With G4 recording nothing, the answer changes the
        // issue with no event.
        use super::super::super::view::HeldQuestion;
        use wayloop_schemas::state::QuestionCategory;
        let world = world_at(IssueStep::Build, |w| {
            w.model.holds.insert(HoldReason::Question);
            w.model.questions = BTreeSet::from([
                HeldQuestion::Of(QuestionCategory::Decision),
                HeldQuestion::Of(QuestionCategory::MethodologyChoice),
            ]);
        });
        let fine = explore(world.clone(), 1, Defect::None);
        assert!(
            !breaks(&fine, Invariant::LastEventApplied),
            "{:?}",
            fine.failures
        );
        let planted = explore(world, 1, Defect::SilentAnswer);
        assert!(
            breaks(&planted, Invariant::LastEventApplied),
            "{:?}",
            planted.failures
        );
    }

    #[test]
    fn invariant_6_fails_on_a_checkout_of_a_closed_session() {
        // At `build`, checked out by an open session: the end of its lease ends the session and
        // releases its checkout (S6, I31); kept, the checkout names a closed session.
        let mut world = world_at(IssueStep::Build, |_| {});
        world.sessions = Some(Sessions {
            phases: [SessionPhase::Open, SessionPhase::None],
            holder: Some(0),
        });
        let fine = explore(world.clone(), 1, Defect::None);
        assert!(
            !breaks(&fine, Invariant::CheckoutOfAnOpenSession),
            "{:?}",
            fine.failures
        );
        let planted = explore(world, 1, Defect::LeaseKeepsCheckout);
        assert!(
            breaks(&planted, Invariant::CheckoutOfAnOpenSession),
            "{:?}",
            planted.failures
        );
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "a search: uv run just explore")]
    fn e4_fails_on_a_wait_for_a_head_never_pushed() {
        // At `pull_request` with no pull request: when the step pushes nothing and no actor
        // pushes, no observation ever moves the issue (item (b)); with pushes it is not stuck.
        let world = world_at(IssueStep::PullRequest, |w| {
            w.model.checked_out = false;
            w.model.verified_head = Some(H1);
            w.model.items.clear();
        });
        let planted = explore(world.clone(), 10, Defect::NothingPushed);
        assert!(
            failed(&planted).contains("E4"),
            "{:?}",
            planted.failures.keys()
        );
        assert!(!failed(&explore(world, 6, Defect::None)).contains("E4"));
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "a search: uv run just explore")]
    fn e5_fails_on_a_return_to_verify_that_counts_nothing() {
        // A return to `verify` on the head a result of `pull_request` names, counting nothing,
        // loops `verify` and `pull_request` through a dispatch: the tier `small` with the paths
        // recorded at H1 skips `review`, so no turn grows. E5 finds it within depth 7: the row of
        // the checks that the planted return still chains (I16) opens the merge gate of the model
        // once, so the loop starts one pass later than with depth 6 before the merge gate was a
        // fact of its own (review of #515, 2.6 to 10.6 seconds in a release build); the table as
        // written has no loop through two states there.
        let world = at_h1(Configuration::all()[0], IssueStep::PullRequest, |w| {
            w.model.checked_out = true;
            w.model.changed_paths_at = Some(H1);
            w.model.items.clear();
        });
        let through_two = |report: &Report| {
            report
                .failures
                .keys()
                .any(|f| f.property == "E5" && f.what.contains(", "))
        };
        assert!(through_two(&explore(
            world.clone(),
            7,
            Defect::UncountedReturn
        )));
        assert!(!through_two(&explore(world, 7, Defect::None)));
    }

    /// The depth of the breadth-first search of each configuration (#359, decided by the
    /// maintainer on 2026-12-19).
    const DEPTH: u32 = 10;
    /// The random walks of each configuration, and the inputs of each walk (#359, decided by the
    /// maintainer on 2026-12-19).
    const WALKS: usize = 2_000;
    const WALK_LENGTH: usize = 400;
    /// The seed of the walks of configuration `i` is `SEED + i`.
    const SEED: u64 = 359;
    /// The random walks with the two sessions of each configuration, of [`WALK_LENGTH`] inputs
    /// each, from the seed `SEED + i` (task T16b): fewer than [`WALKS`], within the budget of
    /// plan rule 10, since the search breadth first with the sessions runs under one
    /// configuration of each effective set.
    const SESSION_WALKS: usize = 200;

    /// The search of plan rule 10 on the table as written, under every configuration of the
    /// effective set of person gates at `gates`: breadth first to [`DEPTH`], each state once,
    /// then [`WALKS`] walks of [`WALK_LENGTH`] inputs from a seed of the configuration; with the
    /// gate machine beside the issue and, for the two sessions of task T16b, [`SESSION_WALKS`]
    /// walks under every configuration and the search breadth first to [`DEPTH`] under the
    /// first configuration of the set (plan rule 10, Search: the fallback of #359). Checks that
    /// it finds only the failures of [`AWAITING`] and never reaches I39 by a check run nor I22
    /// from `merge`; a failure message names, for each failure, the configuration, the seed or
    /// the depth and the shortest sequence found. The core forbids printing (`lib.rs`), so the
    /// counts appear only in the messages; the time is the one Cargo reports.
    fn search_finds_only_the_awaited(gates: usize) {
        let mut found: BTreeMap<(&str, String), String> = BTreeMap::new();
        let mut hits = [0; 2];
        let mut states = 0;
        let mut with_sessions = 0;
        for (i, configuration) in Configuration::all().into_iter().enumerate() {
            if configuration.gates != gates {
                continue;
            }
            let seed = SEED + i as u64;
            let deep = explore(configuration.initial(), DEPTH, Defect::None);
            let walked = walks(
                &configuration.initial(),
                WALKS,
                WALK_LENGTH,
                seed,
                Defect::None,
            );
            // A floor against a search that collapses: 19,521 states at depth 10 on 2026-12-23
            // under the first configuration (19,009 on 2026-12-19, before T5 and T6).
            assert!(
                deep.states > 15_000,
                "configuration {i}: {} states",
                deep.states
            );
            states += deep.states;
            let sessions = configuration.with_sessions();
            let sessions_deep = (with_sessions == 0).then(|| {
                let report = explore(sessions.clone(), DEPTH, Defect::None);
                // 26,326 states at depth 10 under the first configuration on 2026-12-23.
                assert!(
                    report.states > 20_000,
                    "configuration {i} with sessions: {} states",
                    report.states
                );
                report
            });
            with_sessions += sessions_deep.as_ref().map_or(0, |r| r.states);
            let sessions_walked = walks(&sessions, SESSION_WALKS, WALK_LENGTH, seed, Defect::None);
            let mut reports = vec![
                (&deep, format!("breadth first to depth {DEPTH}")),
                (&walked, format!("walks from seed {seed}")),
                (
                    &sessions_walked,
                    format!("walks with sessions from seed {seed}"),
                ),
            ];
            if let Some(report) = &sessions_deep {
                reports.push((
                    report,
                    format!("breadth first with sessions to depth {DEPTH}"),
                ));
            }
            for (report, how) in reports {
                for (f, path) in &report.failures {
                    found
                        .entry((f.property, f.what.clone()))
                        .or_insert_with(|| {
                            format!("configuration {i}, {how}, depth {}: {path:?}", path.len())
                        });
                }
                for (h, n) in hits.iter_mut().zip(report.hits) {
                    *h += n;
                }
            }
        }
        let counts =
            format!("{states} states, {with_sessions} with sessions, hits of I39 and I22 {hits:?}");
        // 16 configurations of 19,009 states each on 2026-12-19.
        assert!(states > 240_000, "{counts}");
        // Every failure found is a counterexample reported to the maintainer; a new one, or one
        // that is gone, fails here.
        let awaiting: BTreeSet<(&str, String)> = AWAITING
            .iter()
            .map(|(p, w)| (*p, (*w).to_owned()))
            .collect();
        let new: Vec<String> = found
            .iter()
            .filter(|(key, _)| !awaiting.contains(*key))
            .map(|((p, w), at)| format!("{p} {w} ({at})"))
            .collect();
        let gone: Vec<&(&str, String)> = awaiting
            .iter()
            .filter(|key| !found.contains_key(*key))
            .collect();
        assert!(
            new.is_empty() && gone.is_empty(),
            "the counterexamples changed ({counts}): new {new:#?}, gone {gone:?}"
        );
        // No sequence within the budget reaches I39 by a check run under `moved_after_verify`,
        // nor I22 from `merge`: both kept as safety nets, counted here (#358, decided by the
        // maintainer on 2026-12-19); a hit fails, so that it is reported.
        assert_eq!(hits, [0, 0], "{counts}");
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "a search: uv run just explore")]
    fn the_search_under_the_default_effective_set_finds_only_the_awaited_counterexamples() {
        search_finds_only_the_awaited(0);
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "a search: uv run just explore")]
    fn the_search_under_the_other_effective_set_finds_only_the_awaited_counterexamples() {
        search_finds_only_the_awaited(1);
    }

    /// The counterexamples the searches above find on the table as written, each awaiting the
    /// maintainer: none since the decisions of 2026-12-19 (#359), the last of which counts an
    /// expired lease of a dispatch as a failed attempt.
    const AWAITING: &[(&str, &str)] = &[];
}
