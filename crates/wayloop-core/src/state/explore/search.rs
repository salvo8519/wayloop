//! The search of plan rule 10 (task T16): from the initial state of each configuration, every
//! action of the environment applied to every state reached, breadth first, each distinct state
//! expanded once, then seeded random walks; the properties after every step, and E4 and E5 on
//! the explored graph. A failure gives the shortest sequence that reaches it.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, HoldReason, RiskTier};

use super::super::selection::{Outcome, outcome, select};
use super::super::transitions::{InputKind, ResultInput, TransitionId, counts_a_turn};
use super::super::view::{IssueView, ItemState, ItemView};
use super::environment::{Action, World, actions};
use super::model::PERSON_GATES;
use super::properties::{Edge, Failure, e1, e2, e4, e5, excluded, on_step, stuck};
use super::step::{Defect, ModelIssue, step_planted};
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
        };
        let view = IssueView {
            person_gates: PERSON_GATES[self.gates].clone(),
            tier: self.tier,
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
            model: ModelIssue::from_view(view),
            remote: None,
            ci_ran: std::collections::BTreeSet::new(),
            reported: [None; 2],
        }
    }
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
}

/// The successors of `world` by `action`: one, or two when a counter of the issue grows below
/// its limit, since the model holds whether it reaches the limit, not its value.
pub(crate) fn successors(world: &World, action: &Action, defect: Defect) -> Vec<Successor> {
    let (on, input) = match action {
        Action::Push(head) => {
            let mut next = world.clone();
            next.remote = Some(*head);
            return vec![plain(next, true)];
        }
        Action::ApproveMerge => {
            let mut next = world.clone();
            next.model.view.merge_gate_passed = true;
            return vec![plain(next, false)];
        }
        Action::Input(on, input) => (*on, input),
    };
    let source = world.source();
    let view = &world.model.view;
    let chosen = select(source, on, view, input);
    let mut found = outcome(&chosen, source, on, view, input);
    if defect == Defect::OverlappingSelectors && found == Outcome::Row(TransitionId::I21) {
        found = Outcome::Ambiguous(vec![TransitionId::I21, TransitionId::I22]);
    }
    let mut failures: Vec<Failure> = e1(&found).into_iter().collect();
    let refused = matches!(found, Outcome::Rejected { .. }).then(|| {
        if input.input == InputName::VerificationResult {
            InputKind::Refused(ResultInput::VerificationResult)
        } else {
            InputKind::Refused(ResultInput::StepResult)
        }
    });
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
    if found == Outcome::Reconciliation {
        // R32: an observation that no row takes holds the issue for reconciliation.
        next.model
            .view
            .holds
            .insert(HoldReason::ReconciliationRequired);
        failures.extend(e2(&next));
        return vec![Successor {
            world: next,
            row: None,
            growth: false,
            failures,
            hits: [false; 2],
        }];
    }
    let kind = refused.unwrap_or(on);
    let Some(step) = step_planted(source, kind, &world.model, input, defect) else {
        failures.extend(e2(&next));
        return vec![Successor {
            world: next,
            row: None,
            growth: false,
            failures,
            hits: [false; 2],
        }];
    };
    failures.extend(on_step(view, &step));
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
    let ids: Vec<TransitionId> = step.applied.iter().map(|a| a.row.id).collect();
    let grows = growth(world, &ids, input.step)
        && !(defect == Defect::NothingPushed && ids == [TransitionId::I31]);
    let lease =
        ids.contains(&TransitionId::I31) && view.dispatch_open && defect != Defect::NothingPushed;
    let mut out = Vec::new();
    for reached in counters(&next, &ids, input.step, lease) {
        let mut f = failures.clone();
        f.extend(e2(&reached));
        out.push(Successor {
            world: reached,
            row: first,
            growth: grows,
            failures: f,
            hits,
        });
    }
    out
}

/// A successor that applies no row.
fn plain(world: World, growth: bool) -> Successor {
    let failures = e2(&world);
    Successor {
        world,
        row: None,
        growth,
        failures,
        hits: [false; 2],
    }
}

/// Whether the rows `ids` grow a counter: a turn (an executor step started, I3), an attempt
/// (I11, I14, I19, I20, I52, and I31 when the lease closes a dispatch), a retry (I28) or an
/// agent question (I27).
fn growth(world: &World, ids: &[TransitionId], step: Option<wayloop_schemas::IssueStep>) -> bool {
    let lease = ids.contains(&TransitionId::I31) && world.model.view.dispatch_open;
    lease
        || ids.iter().any(|id| {
            matches!(
                id,
                TransitionId::I11
                    | TransitionId::I14
                    | TransitionId::I19
                    | TransitionId::I20
                    | TransitionId::I52
                    | TransitionId::I28
                    | TransitionId::I27
            ) || (*id == TransitionId::I3 && step.is_some_and(counts_a_turn))
        })
}

/// The worlds after a counter of the issue grows: below its limit it may stay below or reach it.
fn counters(
    next: &World,
    ids: &[TransitionId],
    step: Option<wayloop_schemas::IssueStep>,
    lease: bool,
) -> Vec<World> {
    let mut out = vec![next.clone()];
    let c = &next.model.view.counters;
    let mut flips: Vec<fn(&mut World)> = Vec::new();
    let attempt = ids.iter().any(|id| {
        matches!(
            id,
            TransitionId::I11
                | TransitionId::I14
                | TransitionId::I19
                | TransitionId::I20
                | TransitionId::I52
        )
    });
    if (attempt || lease) && !c.attempts_at_limit {
        flips.push(|w| w.model.view.counters.attempts_at_limit = true);
    }
    if ids.contains(&TransitionId::I28) && !c.retries_at_limit {
        flips.push(|w| w.model.view.counters.retries_at_limit = true);
    }
    if ids.contains(&TransitionId::I27) && !c.agent_questions_at_limit {
        flips.push(|w| w.model.view.counters.agent_questions_at_limit = true);
    }
    let turn = ids.contains(&TransitionId::I3) && step.is_some_and(counts_a_turn);
    if turn && !c.turns_at_limit {
        flips.push(|w| w.model.view.counters.turns_at_limit = true);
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
                    dispatch: !world.model.view.dispatch_open
                        && states[to].model.view.dispatch_open,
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
                what: format!("stuck at {:?}", states[at].model.view.state),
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
                    .map(|s| states[*s].model.view.state)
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

/// `walks` random walks of `length` actions from the initial world of `configuration`, from
/// `seed`, with the properties of one step. A step into `done` or `superseded` is checked and
/// not taken, so that each walk makes `length` steps.
pub(crate) fn walks(
    configuration: Configuration,
    walks: usize,
    length: usize,
    seed: u64,
    defect: Defect,
) -> Report {
    let mut random = SplitMix64(seed);
    let mut report = Report::default();
    for _ in 0..walks {
        let mut world = configuration.initial();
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
            if reached.world.model.view.state.is_terminal() {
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
                        format!("{name} -> {:?}", states[e.to].model.view.state)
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
        Action::ApproveMerge => "merge gate approved".to_owned(),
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

    use super::super::model::{H1, H2, opened_at};
    use super::super::step::Closed;
    use super::*;

    /// The world of the first configuration at `step`, checked out, after `change`.
    fn world_at(step: IssueStep, change: impl FnOnce(&mut World)) -> World {
        let mut world = Configuration::all()[0].initial();
        world.model.view.state = IssueState::Step(step);
        world.model.view.checked_out = true;
        world.model.item_steps = vec![None; world.model.view.items.len()];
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
        world_at(IssueStep::PullRequest, |w| {
            w.model.view.dispatch_open = true;
            w.model.view.pull_request = Some(opened_at(H1));
            w.model.view.verified_head = Some(H2);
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
            w.model.view.holds.insert(HoldReason::PullRequestClosed);
            w.model.closed = Some(Closed {
                pull_request: opened_at(H1),
                checks: Vec::new(),
                seen_checks: BTreeMap::new(),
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
        let world = world_at(IssueStep::PullRequest, |w| {
            w.model.view.checked_out = false;
            w.model.view.pull_request = Some(opened_at(H1));
            w.model.view.verified_head = Some(H2);
            w.model.view.items.clear();
            w.model.item_steps.clear();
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
        let world = world_at(IssueStep::PullRequest, |w| {
            w.model.view.checked_out = false;
            w.model.view.pull_request_pass_completed = true;
            w.model.view.pull_request = Some(opened_at(H1));
            w.model.view.verified_head = Some(H1);
            w.remote = Some(H1);
            if let Some(first) = w.model.view.items.first_mut() {
                first.state = ItemState::Checked;
            }
        });
        assert!(!failed(&explore(world.clone(), 1, Defect::None)).contains("E9"));
        let planted = explore(world, 1, Defect::MergeWithOpenItem);
        assert!(failed(&planted).contains("E9"), "{:?}", planted.failures);
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "a search: uv run just explore")]
    fn e4_fails_on_a_wait_for_a_head_never_pushed() {
        // At `pull_request` with no pull request: when the step pushes nothing and no actor
        // pushes, no observation ever moves the issue (item (b)); with pushes it is not stuck.
        let world = world_at(IssueStep::PullRequest, |w| {
            w.model.view.checked_out = false;
            w.model.view.verified_head = Some(H1);
            w.model.view.items.clear();
            w.model.item_steps.clear();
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
        // recorded at H1 skips `review`, so no turn grows. E5 finds it within depth 6; the table
        // as written has no loop through two states there.
        let world = world_at(IssueStep::PullRequest, |w| {
            w.model.view.pull_request = Some(opened_at(H1));
            w.model.view.verified_head = Some(H1);
            w.model.view.changed_paths_at = Some(H1);
            w.remote = Some(H1);
            w.model.view.items.clear();
            w.model.item_steps.clear();
        });
        let through_two = |report: &Report| {
            report
                .failures
                .keys()
                .any(|f| f.property == "E5" && f.what.contains(", "))
        };
        assert!(through_two(&explore(
            world.clone(),
            6,
            Defect::UncountedReturn
        )));
        assert!(!through_two(&explore(world, 6, Defect::None)));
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

    /// The search of plan rule 10 on the table as written, under every configuration of the
    /// effective set of person gates at `gates`: breadth first to [`DEPTH`], each state once,
    /// then [`WALKS`] walks of [`WALK_LENGTH`] inputs from a seed of the configuration. Checks
    /// that it finds only the failures of [`AWAITING`] and never reaches I39 by a check run nor
    /// I22 from `merge`; a failure message names, for each failure, the configuration, the seed
    /// or the depth and the shortest sequence found. The core forbids printing (`lib.rs`), so
    /// the counts appear only in the messages; the time is the one Cargo reports.
    fn search_finds_only_the_awaited(gates: usize) {
        let mut found: BTreeMap<(&str, String), String> = BTreeMap::new();
        let mut hits = [0; 2];
        let mut states = 0;
        for (i, configuration) in Configuration::all().into_iter().enumerate() {
            if configuration.gates != gates {
                continue;
            }
            let seed = SEED + i as u64;
            let deep = explore(configuration.initial(), DEPTH, Defect::None);
            let walked = walks(configuration, WALKS, WALK_LENGTH, seed, Defect::None);
            // A floor against a search that collapses: 16,725 states at depth 10 on 2026-12-19.
            assert!(
                deep.states > 15_000,
                "configuration {i}: {} states",
                deep.states
            );
            states += deep.states;
            for (report, how) in [
                (&deep, format!("breadth first to depth {DEPTH}")),
                (&walked, format!("walks from seed {seed}")),
            ] {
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
        let counts = format!("{states} states, hits of I39 and I22 {hits:?}");
        // 16 configurations of 16,725 states each on 2026-12-19.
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
