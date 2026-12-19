//! The conformance of `decide` and `apply` to the explored model (plan rule 10, Conformance;
//! tasks T6a to T7c): on the sequences that the actors of the explorer produce, `decide` on the
//! state, then `apply` of its events, then the projection of the state equals the view that the
//! model step gives for the same input, and the events recorded are those of the model step.
//!
//! The search runs breadth first from seed states on the state of the engine, not on the model:
//! at each state reached, every action of the environment of the explorer ([`actions`]) is
//! realised as a concrete input and decided. An action whose row is not built yet ends its
//! sequence; the rows built so far are those of [`BUILT`](super::super::decide::BUILT), and the
//! tasks that follow extend the set. Two checks per action:
//!
//! - the realised input means what the action of the explorer means: the selection of the core
//!   gives the same outcome on the projection of the realised input as on the view of the action;
//! - for a row, `decide` then `apply` give the projection that the model step gives on the
//!   projection of the state before, and the events in the order of the model step; for a
//!   refusal, `decide` refuses with the codes of the selection, in order, and records nothing.
//!
//! The seeds are states that the rows of later tasks reach, recorded with the events those rows
//! record: an issue released after its claim (I2), and an issue at `counter_review` after its
//! `reanalysis`, below and at the limit of turns (I3, I4). Every observation of the environment is
//! also realised with an `external_id` already recorded (I0).

use std::collections::BTreeSet;

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::{Event, EventKind, EventPayload};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{ActorId, IssueNumber};

use super::super::apply::apply;
use super::super::config::LimitKey;
use super::super::decide::tests::{
    ISSUE, Ledger, SESSION_A, SESSION_B, at, at_counter_review, claim, command, number, ready,
    recorded_observation, release,
};
use super::super::decide::{BUILT, Input, Request, decide};
use super::super::model::State;
use super::super::selection::{Outcome, evaluate};
use super::super::transitions::{InputClass, InputKind, Record, Source, TransitionId};
use super::super::view::{IssueView, project_input, view_of};
use super::environment::{Action, World, actions};
use super::step::{Defect, step};
use crate::ErrorReport;

/// The decision under test: `decide`, or a decision with a planted defect.
type Decider = fn(&State, &Input, &Timestamp) -> Result<Vec<Event<EventPayload>>, Box<ErrorReport>>;

/// What the conformance search found.
#[derive(Debug, Default)]
struct Report {
    /// The distinct states of the engine expanded.
    states: usize,
    /// The actions decided and compared.
    checked: usize,
    /// The rows taken, each once.
    rows: BTreeSet<TransitionId>,
    /// The refusals compared.
    refusals: usize,
    /// The differences, each with the sequence of inputs that reaches it.
    failures: Vec<String>,
}

/// A seed: a ledger, and the session from which its commands are sent.
struct Seed {
    ledger: Ledger,
    session: &'static str,
}

/// The seeds of the search.
fn seeds() -> Vec<Seed> {
    let mut released = ready();
    let first = claim(&mut released, SESSION_A);
    for event in decide(&released.state, &first, &at()).unwrap_or_default() {
        released.state = apply(released.state.clone(), &event);
        released.events.push(event);
    }
    release(&mut released);
    released.session(SESSION_B, "agent-2", "codex");
    vec![
        Seed {
            ledger: ready(),
            session: SESSION_A,
        },
        Seed {
            ledger: released,
            session: SESSION_B,
        },
        Seed {
            ledger: at_counter_review(&[]),
            session: SESSION_A,
        },
        Seed {
            ledger: at_counter_review(&[(LimitKey::TurnsPerIssue, 1)]),
            session: SESSION_A,
        },
    ]
}

/// The concrete input of an action of the explorer in `ledger`, sent from `session`; none for an
/// action that the rows built so far do not take as an input of its own name.
fn realise(ledger: &mut Ledger, session: &str, action: &Action) -> Option<Input> {
    let Action::Input(InputKind::Input(name), view) = action else {
        return None;
    };
    match super::super::transitions::class(*name) {
        InputClass::Command if *name == InputName::ClaimRequested => Some(claim(ledger, session)),
        InputClass::Command if *name == InputName::StepRequested => {
            let verifier = match view.step {
                Some(IssueStep::CounterReview | IssueStep::Review) => {
                    Some(wayloop_schemas::event::checklist::AgentIdentity {
                        executor: wayloop_schemas::value::ExecutorName::new("codex"),
                        holder: ActorId::new("agent-9"),
                    })
                }
                Some(_) | None => None,
            };
            let request = Request {
                step: view.step,
                verifier,
                ..Request::default()
            };
            Some(command(ledger, *name, session, request))
        }
        InputClass::Command | InputClass::Result => None,
        InputClass::Observation => Some(recorded_observation(*name)),
    }
}

/// Whether the kinds `found` are the events of the model step `expected`, in order: an event
/// the model records once, and a group the model does not hold (the artifact transitions) as any
/// number of `artifact_status_changed`.
fn same_events(expected: &[super::step::Leaf], found: &[EventKind]) -> bool {
    let changed = EventKind::new("artifact_status_changed");
    let mut rest = found;
    for leaf in expected {
        match &leaf.event {
            Some(kind) => match rest.split_first() {
                Some((first, tail)) if first == kind => rest = tail,
                Some(_) | None => return false,
            },
            None if *leaf.record == Record::ArtifactTransitions => {
                while let Some((first, tail)) = rest.split_first() {
                    if *first != changed {
                        break;
                    }
                    rest = tail;
                }
            }
            None => return false,
        }
    }
    rest.is_empty()
}

/// The view `found` with the counters of `model` where the model step leaves them to the search
/// (plan rule 10, Model): a counter that the input grew, a turn of an executor step or a counter
/// effect of the row, may stand at its limit or below it; every other counter is compared.
fn counters_left_to_the_search(
    mut found: IssueView,
    model: &super::step::Step,
    input: &Input,
) -> IssueView {
    use super::super::transitions::{Effect, counts_a_turn};
    let turn = model.applied.iter().any(|a| a.row.id == TransitionId::I3)
        && input.request.step.is_some_and(counts_a_turn);
    let expected = model.model.counters;
    let c = &mut found.counters;
    if turn {
        c.turns_at_limit = expected.turns_at_limit;
    }
    if model.counted.contains(&Effect::AttemptPlusOne) {
        c.attempts_at_limit = expected.attempts_at_limit;
    }
    if model.counted.contains(&Effect::RetriesPlusOne) {
        c.retries_at_limit = expected.retries_at_limit;
    }
    if model.counted.contains(&Effect::AgentQuestionsPlusOne) {
        c.agent_questions_at_limit = expected.agent_questions_at_limit;
    }
    found
}

/// The counters of the issue that `decide` and `apply` grew otherwise than the model step counts
/// them: one turn for a dispatch of an executor step, one attempt, retry or question for each
/// counter effect of the row; none when they agree.
fn counters_grown(
    before: &super::super::model::Issue,
    after: &super::super::model::Issue,
    model: &super::step::Step,
    input: &Input,
) -> Option<String> {
    use super::super::transitions::{Effect, counts_a_turn};
    let turn = model.applied.iter().any(|a| a.row.id == TransitionId::I3)
        && input.request.step.is_some_and(counts_a_turn);
    let counted = |effect: Effect| u64::from(model.counted.contains(&effect));
    let expected = [
        ("turns", before.turns + u64::from(turn), after.turns),
        (
            "attempt",
            before.attempt + counted(Effect::AttemptPlusOne),
            after.attempt,
        ),
        (
            "retries",
            before.retries + counted(Effect::RetriesPlusOne),
            after.retries,
        ),
        (
            "agent_questions",
            before.agent_questions + counted(Effect::AgentQuestionsPlusOne),
            after.agent_questions,
        ),
    ];
    expected
        .iter()
        .find(|(_, want, got)| want != got)
        .map(|(name, want, got)| format!("{name} is {got}, the model counts {want}"))
}

/// The search of conformance from every seed, with `decider`, to `depth` inputs.
fn conform(decider: Decider, depth: usize) -> Report {
    let mut report = Report::default();
    let mut seen: BTreeSet<IssueView> = BTreeSet::new();
    for seed in seeds() {
        let mut frontier: Vec<(Ledger, Vec<String>)> = vec![(seed.ledger, Vec::new())];
        for _ in 0..depth {
            let mut next = Vec::new();
            for (mut ledger, path) in frontier {
                let n = number(ISSUE);
                let Some(view) = ledger.state.view(n) else {
                    continue;
                };
                if !seen.insert(view.clone()) {
                    continue;
                }
                report.states += 1;
                let world = World {
                    model: view.clone(),
                    remote: None,
                    ci_ran: BTreeSet::new(),
                    reported: [None; 2],
                };
                for action in actions(&world, Defect::None) {
                    let Some(input) = realise(&mut ledger, seed.session, &action) else {
                        continue;
                    };
                    let mut path = path.clone();
                    path.push(input.name.id().to_owned());
                    if let Some(reached) =
                        check(decider, &ledger, &input, &action, &mut report, &path)
                    {
                        next.push((reached, path));
                    }
                }
            }
            frontier = next;
        }
    }
    report
}

/// The two checks of one action in `ledger`; the ledger reached when a built row applied.
fn check(
    decider: Decider,
    ledger: &Ledger,
    input: &Input,
    action: &Action,
    report: &mut Report,
    path: &[String],
) -> Option<Ledger> {
    let n: IssueNumber = number(ISSUE);
    let issue = ledger.state.issues.get(&n)?.clone();
    let view = view_of(&ledger.state, n, &issue);
    let realised = project_input(&ledger.state, input, &issue);
    let source = Source::Issue(view.state);
    let on = InputKind::Input(input.name);
    let found = evaluate(source, on, &view, &realised);
    let Action::Input(_, explored) = action else {
        return None;
    };
    let mut explored = explored.clone();
    explored.external_id_recorded = realised.external_id_recorded;
    let meant = evaluate(source, on, &view, &explored);
    if found != meant {
        note(
            report,
            path,
            &format!("the realised input selects {found:?}, the action {meant:?}"),
        );
        return None;
    }
    match found {
        Outcome::Row(id) if BUILT.contains(&id) => {
            let Some(model) = step(source, on, &view, &realised) else {
                note(
                    report,
                    path,
                    &format!("the model step takes no row for {id:?}"),
                );
                return None;
            };
            let events = match decider(&ledger.state, input, &at()) {
                Ok(events) => events,
                Err(refusal) => {
                    note(
                        report,
                        path,
                        &format!("decide refused the row {id:?}: {refusal:?}"),
                    );
                    return None;
                }
            };
            report.checked += 1;
            report.rows.insert(id);
            let kinds: Vec<EventKind> = events.iter().map(|e| e.kind.clone()).collect();
            if !same_events(&model.records, &kinds) {
                note(
                    report,
                    path,
                    &format!("{id:?} recorded {kinds:?}, the model {:?}", model.records),
                );
            }
            let state = events.iter().fold(ledger.state.clone(), apply);
            if let Some(grown) = counters_grown(&issue, state.issues.get(&n)?, &model, input) {
                note(report, path, &format!("{id:?}: {grown}"));
            }
            let after = state.view(n)?;
            if counters_left_to_the_search(after, &model, input) != model.model {
                note(
                    report,
                    path,
                    &format!("{id:?}: the projection after apply differs from the model step"),
                );
            }
            let mut events_after = ledger.events.clone();
            events_after.extend(events);
            Some(Ledger {
                state,
                commands: ledger.commands,
                events: events_after,
            })
        }
        Outcome::Refused(codes)
            if super::super::transitions::class(input.name) == InputClass::Command =>
        {
            check_refusal(decider, ledger, input, &codes, report, path);
            None
        }
        Outcome::Row(_)
        | Outcome::Refused(_)
        | Outcome::Rejected { .. }
        | Outcome::Ignored(_)
        | Outcome::Reconciliation
        | Outcome::Unselected
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_) => None,
    }
}

/// The check of a command that the table refuses: `decide` refuses it with the codes of the
/// selection, in order.
fn check_refusal(
    decider: Decider,
    ledger: &Ledger,
    input: &Input,
    codes: &[crate::Code],
    report: &mut Report,
    path: &[String],
) {
    report.checked += 1;
    report.refusals += 1;
    match decider(&ledger.state, input, &at()) {
        Ok(_) => note(
            report,
            path,
            &format!("decide accepted an input the table refuses with {codes:?}"),
        ),
        Err(refusal) => {
            let given: Vec<_> = refusal.errors().map(|e| e.code().clone()).collect();
            if given != codes {
                note(
                    report,
                    path,
                    &format!("decide refused with {given:?}, the table with {codes:?}"),
                );
            }
        }
    }
}

/// Records the difference `what` with the sequence `path` that reaches it.
fn note(report: &mut Report, path: &[String], what: &str) {
    report.failures.push(format!("{what} after {path:?}"));
}

/// The depth of the search: deep enough for every built row from every seed.
const DEPTH: usize = 4;

#[test]
fn decide_and_apply_conform_to_the_model_on_the_explored_sequences() {
    let report = conform(decide, DEPTH);
    assert_eq!(report.failures, Vec::<String>::new());
    let built: BTreeSet<TransitionId> = BUILT.iter().copied().collect();
    assert_eq!(report.rows, built, "every built row is taken");
    assert!(report.refusals > 0);
    // The measure of the search, kept here so that a change of the coverage is seen: the
    // distinct states expanded, the inputs compared and the refusals among them.
    assert_eq!(
        (report.states, report.checked, report.refusals),
        (8, 47, 10)
    );
}

/// `decide` with a planted defect: the last event of a claim is not recorded.
fn drops_the_last_event(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Result<Vec<Event<EventPayload>>, Box<ErrorReport>> {
    let mut events = decide(state, input, at)?;
    if input.name == InputName::ClaimRequested {
        events.pop();
    }
    Ok(events)
}

#[test]
fn the_conformance_fails_on_a_planted_defect() {
    let report = conform(drops_the_last_event, DEPTH);
    assert!(!report.failures.is_empty());
}

#[test]
fn the_genesis_conforms_to_the_initial_world_of_the_explorer() {
    // The state after `genesis` of the default configuration, the plan and an open session: the
    // facts of the initial world that the configuration and the plan give, under the effective
    // set that the default of R53 records (the merge of the tier `small` waived).
    let ledger = ready();
    let Some(found) = ledger.state.view(number(ISSUE)) else {
        panic!("the plan lists the issue of the tests");
    };
    let gates = super::model::PERSON_GATES
        .iter()
        .position(|set| *set == found.person_gates);
    assert_eq!(
        gates,
        Some(1),
        "the default of R53 is a configuration of plan rule 10"
    );
    let initial = super::search::Configuration {
        gates: 1,
        tier: found.tier,
        checks: false,
        no_coverage_unit: false,
        security_sensitive: false,
    }
    .initial()
    .model;
    assert_eq!(found.state, initial.state);
    assert_eq!(found.checked_out, initial.checked_out);
    assert_eq!(found.dispatch_open, initial.dispatch_open);
    assert_eq!(found.holds, initial.holds);
    assert_eq!(found.counters, initial.counters);
    assert_eq!(found.readiness, initial.readiness);
    assert_eq!(found.budget_available, initial.budget_available);
    assert_eq!(found.no_coverage_unit, initial.no_coverage_unit);
}
