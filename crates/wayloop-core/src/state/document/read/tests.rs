//! The reader of the contract of the state (task T10b-2b, Tests first): a state written and read
//! again gives the same document; `decide` does not depend on the order in which the core met
//! commits and agents (decision A, SPEC-0003 section Replay and snapshots); and the reader keeps
//! the rules of the contract that its schema cannot state.

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::Seq;
use wayloop_schemas::hash::Revision;
use wayloop_schemas::state::document::{Full, StateDocument};

use super::super::super::apply::apply;
use super::super::super::decide::tests::pull_request::{
    checks_at, closed_at, pull_request_dispatched, synchronized,
};
use super::super::super::decide::tests::refutations::review_with_c1;
use super::super::super::decide::tests::{
    ISSUE, Ledger, SESSION_A, at, claim, number, ready, step,
};
use super::super::super::decide::{Input, decide};
use super::super::super::model::State;
use super::super::full;
use super::{Numbering, read, read_numbered};
use crate::test_support::SplitMix64;

/// The `seq` and the revision of the last event of `state`.
fn last_of(state: &State) -> (Seq, Revision) {
    let last = state.last.clone().unwrap();
    (last.seq, Revision::new(last.hash))
}

/// `state` written and read again with its agents and heads numbered in descending order, the
/// map of the events of the segment restored from `state`, since a snapshot leaves it out
/// (SPEC-0003 R31; decision F).
fn round_trip(state: &State) -> State {
    let (seq, revision) = last_of(state);
    let document = full(state).unwrap();
    let mut read = read_numbered(&document, seq, &revision, Numbering::Descending).unwrap();
    read.segment.clone_from(&state.segment);
    read
}

/// The states of the tests: before a claim, at `pull_request` with two heads and a checklist
/// checked by an agent at `review`.
fn states() -> Vec<State> {
    vec![
        ready().state,
        pull_request_dispatched(&['a', 'b'], 'b').state,
        review_with_c1().state,
    ]
}

#[test]
fn a_state_written_and_read_again_gives_the_same_document() {
    // Decision A, first clause: state, document, state and document again are identical.
    for state in states() {
        let document = full(&state).unwrap();
        let (seq, revision) = last_of(&state);
        let again = read(&document, seq, &revision).unwrap();
        assert_eq!(full(&again).unwrap(), document);
        assert_eq!(again.last, state.last);
        assert_eq!(
            again.segment.len(),
            0,
            "a snapshot holds no map of the segment"
        );
    }
}

/// The inputs a walk may send at `ledger`: a claim, a request of every step with and without a
/// verifier, and observations of the pull request of the tests.
fn inputs(ledger: &mut Ledger, n: u64) -> Vec<Input> {
    let mut out = vec![claim(ledger, SESSION_A)];
    for s in IssueStep::ALL {
        out.push(step(ledger, s, None));
        out.push(step(ledger, s, Some(("codex", "agent-7"))));
    }
    out.push(checks_at(
        &format!("checks-{n}"),
        'b',
        &[("rust", "success")],
    ));
    out.push(checks_at(
        &format!("failed-{n}"),
        'b',
        &[("rust", "failure")],
    ));
    out.push(synchronized(&format!("sync-{n}"), 'c', 'b'));
    out.push(closed_at(&format!("closed-{n}"), 'b'));
    out
}

#[test]
fn decide_gives_the_same_decision_on_a_state_read_again_whatever_the_order_of_its_indices() {
    // Decision A, second clause: the state is read again with its commits and agents numbered
    // in descending order, not in the order the core met them, so a decision that depended on
    // that order would differ here. Seeded walks of random inputs from each state of the tests; every accepted input is
    // applied, and the decisions on the state and on the state read again are compared at each
    // step.
    let (mut accepted, mut renumbered) = (0, 0);
    for seed in 0..8_u64 {
        for start in [
            ready(),
            pull_request_dispatched(&['a', 'b'], 'b'),
            review_with_c1(),
        ] {
            let mut ledger = start;
            let mut random = SplitMix64(seed);
            for n in 0..12 {
                let pool = inputs(&mut ledger, n);
                let input = &pool[random.below(pool.len() as u64)];
                let read_again = round_trip(&ledger.state);
                if read_again.agents != ledger.state.agents
                    || read_again
                        .issues
                        .iter()
                        .any(|(n, i)| ledger.state.issues.get(n).is_some_and(|o| o.shas != i.shas))
                {
                    renumbered += 1;
                }
                let decision = decide(&ledger.state, input, &at());
                assert_eq!(
                    decide(&read_again, input, &at()),
                    decision,
                    "seed {seed}, step {n}: {:?}",
                    input.name
                );
                if decision.refusal.is_none() {
                    accepted += 1;
                    for event in &decision.events {
                        ledger.state = apply(ledger.state.clone(), event);
                        ledger.events.push(event.clone());
                    }
                }
            }
        }
    }
    // The walks accept inputs and meet states whose indices the reader numbers otherwise, so
    // that the comparison is not vacuous.
    assert!(accepted > 10, "{accepted} inputs accepted");
    assert!(renumbered > 10, "{renumbered} states renumbered");
}

/// The document of `state` as JSON, changed by `change`, read again.
fn read_changed(state: &State, change: impl FnOnce(&mut Value)) -> String {
    let mut value = serde_json::to_value(full(state).unwrap()).unwrap();
    change(&mut value);
    let document: StateDocument<Full> = serde_json::from_value(value).unwrap();
    let (seq, revision) = last_of(state);
    let report = read(&document, seq, &revision).unwrap_err();
    report.first().message().to_owned()
}

/// The index of the issue of the tests in the list `issues` of a document.
fn issue_index(document: &Value) -> usize {
    document["issues"]
        .as_array()
        .unwrap()
        .iter()
        .position(|i| i["number"] == json!(ISSUE))
        .unwrap()
}

#[test]
fn the_reader_refuses_a_document_that_breaks_a_rule_of_its_contract() {
    // tasks.md, T10b-2b: each rule the schema cannot state, refused with its own message.
    let at_pull_request = pull_request_dispatched(&['a', 'b'], 'b').state;
    let message = read_changed(&at_pull_request, |d| {
        let i = issue_index(d);
        d["issues"][i]["dispatch"]["items_due"] = json!(["C1"]);
    });
    assert!(
        message.contains("items_due only for review and verify"),
        "{message}"
    );
    let message = read_changed(&at_pull_request, |d| {
        let i = issue_index(d);
        d["issues"][i]["issue_state"] = json!("done");
    });
    assert!(message.contains("holds no checkout"), "{message}");
    let message = read_changed(&at_pull_request, |d| {
        let i = issue_index(d);
        d["issues"][i]["merge_gate"] = json!({"kind": "waived", "gate": format!("{:064x}", 9)});
    });
    assert!(
        message.contains("a waived merge gate names no gate"),
        "{message}"
    );
    let message = read_changed(&at_pull_request, |d| {
        let items = d["plan"]["items"].as_object_mut().unwrap();
        let task = items["TASK-0001"].clone();
        let mut other = task.clone();
        other["id"] = json!("TASK-0002");
        items.insert("TASK-0002".to_owned(), other);
    });
    assert!(message.contains("named by two tasks"), "{message}");
    let message = read_changed(&review_with_c1().state, |d| {
        let i = issue_index(d);
        d["issues"][i]["checklist"][0]["id"] = json!("C2");
    });
    assert!(message.contains("is C<k>"), "{message}");
    let _ = number(ISSUE);
}
