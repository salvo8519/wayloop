//! The conversion of the state to its contract (T10b-2a): facts by value, the two forms, the
//! facts the contract cannot hold refused, and every document read back by its contract.

use serde_json::{Value, json};
use wayloop_schemas::contract::{Contract, PROJECTION, STATE};
use wayloop_schemas::event::checklist::AgentIdentity;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::state::document::{IssueDocument, MergeGateKind};
use wayloop_schemas::state::{EvidenceKind, GateKind, GateState, Resolution};
use wayloop_schemas::value::ToolName;

use super::super::decide::tests::pull_request::{commit, merge_gate_ref, pull_request_dispatched};
use super::super::decide::tests::refutations::review_with_c1;
use super::super::decide::tests::{ISSUE, number};
use super::super::model::{Gate, GateStanding, Issue, MergeGate, State};
use super::super::view::{Agent, Head};
use super::{full, projection};

/// The document of the issue of the tests in the full form of `state`.
fn issue_of(state: &State) -> IssueDocument {
    full(state)
        .unwrap()
        .issues
        .items()
        .iter()
        .find(|i| i.number == number(ISSUE))
        .cloned()
        .unwrap()
}

/// `document` read by the contract `registered` and written again: the contract accepts it as
/// it is, its lists in order and each key once.
fn reread(contract: &Contract, document: &Value) {
    let again = (contract.files[0].registered.reread)(document).unwrap();
    assert_eq!(&again, document);
}

#[test]
fn heads_are_written_as_their_commits() {
    let ledger = pull_request_dispatched(&['a', 'b'], 'b');
    let issue = issue_of(&ledger.state);
    let pr = issue.pull_request.unwrap();
    assert_eq!(pr.heads, [commit('a'), commit('b')]);
    assert_eq!(pr.head_sha, commit('b'));
    assert_eq!(issue.verified_head, Some(commit('b')));
}

#[test]
fn agents_are_written_as_their_identities_and_items_as_their_identifiers() {
    // `review_with_c1` checks C1 by the agent `(claude, agent-1)`.
    let ledger = review_with_c1();
    let issue = issue_of(&ledger.state);
    let item = &issue.checklist[0];
    assert_eq!(item.id.to_string(), "C1");
    let expected: AgentIdentity =
        serde_json::from_value(json!({"executor": "claude", "holder": "agent-1"})).unwrap();
    assert_eq!(item.checked_by, Some(expected));
}

#[test]
fn the_projection_states_the_sizes_and_the_last_event() {
    assert_eq!(projection(&State::default()).unwrap(), None);
    let ledger = pull_request_dispatched(&['a'], 'a');
    let state = &ledger.state;
    let last = state.last.clone().unwrap();
    let projected = projection(state).unwrap().unwrap();
    assert_eq!(projected.revision.sha256(), &last.hash);
    assert_eq!(projected.seq, last.seq);
    let counted = &projected.state.growing;
    assert_eq!(counted.input_hashes_count, state.commands.len() as u64);
    assert_eq!(counted.external_ids_count, state.external_ids.len() as u64);
    assert_eq!(counted.segment_count, state.segment.len() as u64);
}

#[test]
fn both_forms_are_read_back_by_their_contracts() {
    for state in [
        pull_request_dispatched(&['a', 'b'], 'b').state,
        review_with_c1().state,
    ] {
        reread(
            &STATE,
            &serde_json::to_value(full(&state).unwrap()).unwrap(),
        );
        let projected = projection(&state).unwrap().unwrap();
        reread(&PROJECTION, &serde_json::to_value(projected).unwrap());
    }
}

/// The message of the failure of the engine that `full` gives for `state`.
fn refused(state: &State) -> String {
    let report = full(state).unwrap_err();
    report.first().message().to_owned()
}

/// The issue of the tests in `state`, to break by hand.
fn issue_mut(state: &mut State) -> &mut Issue {
    state.issues.get_mut(&number(ISSUE)).unwrap()
}

/// A change that breaks a state by hand.
type Breaks = fn(&mut State);

#[test]
fn a_fact_the_contract_cannot_hold_is_a_failure_of_the_engine_that_names_it() {
    // #528, review of pull request 536, R5: each case gives its own message.
    let base = pull_request_dispatched(&['a'], 'a').state;
    let cases: [(&str, Breaks); 7] = [
        ("stays refuted", |s| {
            issue_mut(s).refuted.insert(0);
        }),
        ("checks of a head with no pull request", |s| {
            let issue = issue_mut(s);
            issue.pull_request = None;
            issue
                .checks
                .insert(ToolName::new("rust"), CheckConclusion::Success);
        }),
        ("items due with no open dispatch of review", |s| {
            issue_mut(s).items_due.insert(0);
        }),
        ("a head its issue never met", |s| {
            issue_mut(s).verified_head = Some(Head(99));
        }),
        ("an agent it never met", |s| {
            issue_mut(s).verifiers.insert(Agent(99));
        }),
        ("held under its own identifier", |s| {
            let item = s.plan.items.values().next().unwrap().clone();
            s.plan.items.insert("TASK-9999".to_owned(), item);
        }),
        (
            "an opened merge gate names a recorded gate of kind merge",
            |s| {
                issue_mut(s).merge_gate = MergeGate::Pending(merge_gate_ref());
            },
        ),
    ];
    for (expected, break_it) in cases {
        let mut state = base.clone();
        break_it(&mut state);
        let message = refused(&state);
        assert!(message.contains(expected), "{expected}: {message}");
    }
}

#[test]
fn a_checklist_whose_targets_do_not_match_its_items_is_refused() {
    let base = review_with_c1().state;
    let mut longer = base.clone();
    let target = issue_mut(&mut longer).item_targets[0].clone();
    issue_mut(&mut longer).item_targets.push(target);
    assert!(refused(&longer).contains("a target for each item"));
    let mut other_kind = base;
    issue_mut(&mut other_kind).item_targets[0].kind = EvidenceKind::File;
    assert!(refused(&other_kind).contains("another phase or kind"));
}

/// The state of the tests with the merge gate of the issue `merge_gate` and its gate, when it
/// has one, at `standing`.
fn with_merge_gate(merge_gate: MergeGate, standing: Option<GateStanding>) -> State {
    let mut state = pull_request_dispatched(&['a'], 'a').state;
    if let Some(standing) = standing {
        state.gates.insert(
            merge_gate_ref(),
            Gate {
                kind: GateKind::Merge,
                issue: Some(number(ISSUE)),
                question: None,
                standing,
                overlap: None,
            },
        );
    }
    issue_mut(&mut state).merge_gate = merge_gate;
    state
}

#[test]
fn a_gate_gives_its_resolution_exactly_when_resolved() {
    for (standing, gate_state, resolution) in [
        (GateStanding::Pending, GateState::Pending, None),
        (
            GateStanding::Resolved(Resolution::Rejected),
            GateState::Resolved,
            Some(Resolution::Rejected),
        ),
        (GateStanding::Withdrawn, GateState::Withdrawn, None),
    ] {
        let document = full(&with_merge_gate(MergeGate::None, Some(standing))).unwrap();
        let gate = &document.gates.0[&merge_gate_ref()];
        assert_eq!((gate.gate_state, gate.resolution), (gate_state, resolution));
    }
}

#[test]
fn a_merge_gate_is_opened_with_its_gate_or_waived_without_one() {
    let opened = with_merge_gate(
        MergeGate::Approved(merge_gate_ref()),
        Some(GateStanding::Resolved(Resolution::Approved)),
    );
    let gate = issue_of(&opened).merge_gate.unwrap();
    assert_eq!(
        (gate.kind, gate.gate),
        (MergeGateKind::Opened, Some(merge_gate_ref()))
    );
    let waived = issue_of(&with_merge_gate(MergeGate::Waived, None))
        .merge_gate
        .unwrap();
    assert_eq!((waived.kind, waived.gate), (MergeGateKind::Waived, None));
}

#[test]
fn a_gate_standing_is_read_back_from_its_contract_pair_and_a_broken_pair_from_none() {
    // #528, review of pull request 541: `from_contract` is the inverse of `gate_state` and
    // `resolution` for every standing, and refuses the three pairs the contract forbids.
    let standings = [
        GateStanding::Pending,
        GateStanding::Resolved(Resolution::Approved),
        GateStanding::Resolved(Resolution::Rejected),
        GateStanding::Resolved(Resolution::Answered),
        GateStanding::Withdrawn,
    ];
    for standing in standings {
        assert_eq!(
            GateStanding::from_contract(standing.gate_state(), standing.resolution()),
            Some(standing)
        );
    }
    for (state, resolution) in [
        (GateState::Pending, Some(Resolution::Approved)),
        (GateState::Withdrawn, Some(Resolution::Rejected)),
        (GateState::Resolved, None),
    ] {
        assert_eq!(GateStanding::from_contract(state, resolution), None);
    }
}
