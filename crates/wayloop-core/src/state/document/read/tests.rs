//! The reader of the contract of the state (task T10b-2b, Tests first): a state written and read
//! again gives the same document; `decide` does not depend on the order in which the core met
//! commits and agents (decision A, SPEC-0003 section Replay and snapshots); and the reader
//! refuses each rule of the contract that its schema cannot state with its own message.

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
use super::super::super::decide::tests::{ISSUE, Ledger, SESSION_A, at, claim, ready, step};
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

/// The ledgers of the tests: before a claim, at `pull_request` with two heads, and a checklist
/// checked by an agent at `review`.
fn ledgers() -> [Ledger; 3] {
    [
        ready(),
        pull_request_dispatched(&['a', 'b'], 'b'),
        review_with_c1(),
    ]
}

#[test]
fn a_state_written_and_read_again_gives_the_same_document() {
    // Decision A, first clause: state, document, state and document again are identical.
    for ledger in ledgers() {
        let document = full(&ledger.state).unwrap();
        let (seq, revision) = last_of(&ledger.state);
        let again = read(&document, seq, &revision).unwrap();
        assert_eq!(full(&again).unwrap(), document);
        assert_eq!(again.last, ledger.state.last);
        assert!(
            again.segment.is_empty(),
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

/// Whether `read_again` numbers its agents or the heads of an issue otherwise than `state`.
fn renumbered(state: &State, read_again: &State) -> bool {
    read_again.agents != state.agents
        || read_again.issues.iter().any(|(number, issue)| {
            state
                .issues
                .get(number)
                .is_some_and(|original| original.shas != issue.shas)
        })
}

#[test]
fn decide_gives_the_same_decision_on_a_state_read_again_whatever_the_order_of_its_indices() {
    // Decision A, second clause: the state is read again with its commits and agents numbered
    // in descending order, not in the order the core met them, so a decision that depended on
    // that order would differ here. Seeded walks of random inputs from each ledger of the
    // tests; every accepted input is applied, and at each step the documents and the decisions
    // of the state and of the state read again are compared.
    let (mut accepted, mut renumbered_states) = (0, 0);
    for seed in 0..8_u64 {
        for mut ledger in ledgers() {
            let mut random = SplitMix64(seed);
            for walked in 0..12 {
                let pool = inputs(&mut ledger, walked);
                let input = &pool[random.below(u64::try_from(pool.len()).unwrap())];
                let read_again = round_trip(&ledger.state);
                assert_eq!(
                    full(&read_again).unwrap(),
                    full(&ledger.state).unwrap(),
                    "seed {seed}, step {walked}"
                );
                if renumbered(&ledger.state, &read_again) {
                    renumbered_states += 1;
                }
                let decision = decide(&ledger.state, input, &at());
                assert_eq!(
                    decide(&read_again, input, &at()),
                    decision,
                    "seed {seed}, step {walked}: {:?}",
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
    assert!(
        renumbered_states > 10,
        "{renumbered_states} states renumbered"
    );
}

/// The message of the refusal of the document of `state` changed by `change`.
fn read_changed(state: &State, change: impl FnOnce(&mut Value)) -> String {
    let mut value = serde_json::to_value(full(state).unwrap()).unwrap();
    change(&mut value);
    let document: StateDocument<Full> = serde_json::from_value(value).unwrap();
    let (seq, revision) = last_of(state);
    let report = read(&document, seq, &revision).unwrap_err();
    report.first().message().to_owned()
}

/// The issue of the tests in the document `document`.
fn issue_of(document: &mut Value) -> &mut Value {
    document["issues"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|i| i["number"] == json!(ISSUE))
        .unwrap()
}

/// A gate of kind `merge` added to `document` under the reference `at`, with `gate`.
fn merge_gate(document: &mut Value, at: &str, gate: Value) {
    document["gates"][at] = gate;
    issue_of(document)["merge_gate"] = json!({"kind": "opened", "gate": at});
}

/// A change of a document of the tests.
type Change = fn(&mut Value);

/// One change of the document at `pull_request` per rule of the contract, with the message
/// of its refusal (tasks.md, T10b-2b; review of pull request 541, B1).
fn rule_cases() -> [(&'static str, Change); 16] {
    [
        ("resolution exactly when its gate_state is resolved", |d| {
            d["gates"]["9".repeat(64)] = json!({"kind": "merge", "gate_state": "resolved"});
        }),
        (
            "an opened merge gate names a recorded gate of kind merge",
            |d| {
                issue_of(d)["merge_gate"] = json!({"kind": "opened", "gate": "9".repeat(64)});
            },
        ),
        (
            "an opened merge gate names a pending or an approved gate",
            |d| {
                let withdrawn = json!({"kind": "merge", "gate_state": "withdrawn"});
                merge_gate(d, &"9".repeat(64), withdrawn);
            },
        ),
        (
            "an opened merge gate names a pending or an approved gate",
            |d| {
                let rejected =
                    json!({"kind": "merge", "gate_state": "resolved", "resolution": "rejected"});
                merge_gate(d, &"9".repeat(64), rejected);
            },
        ),
        ("a waived merge gate names no gate", |d| {
            issue_of(d)["merge_gate"] = json!({"kind": "waived", "gate": "9".repeat(64)});
        }),
        ("a dispatch gives checks only for verify", |d| {
            issue_of(d)["dispatch"]["checks"] = json!(["rust"]);
        }),
        (
            "a dispatch gives items_due only for review and verify",
            |d| {
                issue_of(d)["dispatch"]["items_due"] = json!([]);
            },
        ),
        ("a dispatch of review gives its items due", |d| {
            issue_of(d)["dispatch"]["step"] = json!("review");
        }),
        (
            "a dispatch of verify gives both its lists or neither",
            |d| {
                let dispatch = &mut issue_of(d)["dispatch"];
                dispatch["step"] = json!("verify");
                dispatch["checks"] = json!(["rust"]);
            },
        ),
        ("an item due names an item of the checklist", |d| {
            let dispatch = &mut issue_of(d)["dispatch"];
            dispatch["step"] = json!("review");
            dispatch["items_due"] = json!(["C9"]);
        }),
        ("an item due names an item of the checklist", |d| {
            let dispatch = &mut issue_of(d)["dispatch"];
            dispatch["step"] = json!("verify");
            dispatch["checks"] = json!(["rust"]);
            dispatch["items_due"] = json!(["C9"]);
        }),
        ("a dispatch only at a step before merge", |d| {
            issue_of(d)["issue_state"] = json!("open");
        }),
        (
            "a checkout only while the issue is open or at a step before merge",
            |d| {
                issue_of(d)["issue_state"] = json!("done");
            },
        ),
        ("a dispatch only at a step before merge", |d| {
            let issue = issue_of(d);
            issue["issue_state"] = json!("merge");
            issue.as_object_mut().unwrap().remove("checkout");
        }),
        (
            "an item of the plan is held under its own identifier",
            |d| {
                let items = d["plan"]["items"].as_object_mut().unwrap();
                let task = items.remove("TASK-0001").unwrap();
                items.insert("TASK-0009".to_owned(), task);
            },
        ),
        ("named by two tasks", |d| {
            let items = d["plan"]["items"].as_object_mut().unwrap();
            let mut other = items["TASK-0001"].clone();
            other["id"] = json!("TASK-0002");
            items.insert("TASK-0002".to_owned(), other);
        }),
    ]
}

#[test]
fn the_reader_refuses_each_rule_of_the_contract_with_its_message() {
    // tasks.md, T10b-2b, and the review of pull request 541, B1: one case per rule.
    let at_pull_request = pull_request_dispatched(&['a', 'b'], 'b').state;
    for (expected, change) in rule_cases() {
        let message = read_changed(&at_pull_request, change);
        assert!(message.contains(expected), "{expected}: {message}");
    }
    let message = read_changed(&review_with_c1().state, |d| {
        issue_of(d)["checklist"][0]["id"] = json!("C2");
    });
    assert!(
        message.contains("the item at the position k of a checklist is C<k>"),
        "{message}"
    );
    for state in ["superseded", "done"] {
        let message = read_changed(&at_pull_request, |d| {
            let issue = issue_of(d);
            issue["issue_state"] = json!(state);
            issue.as_object_mut().unwrap().remove("checkout");
        });
        assert!(
            message.contains("a dispatch only at a step before merge"),
            "{state}: {message}"
        );
    }
}
