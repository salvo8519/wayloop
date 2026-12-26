//! The conversion of the state to its contract (T10b-2a): facts by value, the two forms, the
//! facts the contract cannot hold refused, and every document read back by its contract.

use serde_json::Value;
use wayloop_schemas::contract::{Contract, PROJECTION, STATE};
use wayloop_schemas::state::document::IssueDocument;

use super::super::decide::tests::pull_request::{commit, pull_request_dispatched};
use super::super::decide::tests::refutations::review_with_c1;
use super::super::decide::tests::{ISSUE, number};
use super::super::model::State;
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
    let ledger = review_with_c1();
    let issue = issue_of(&ledger.state);
    let item = &issue.checklist[0];
    assert_eq!(item.id.to_string(), "C1");
    let by = item.checked_by.clone().unwrap();
    assert!(ledger.state.agents.contains(&by));
    for agent in issue.verifiers.items() {
        assert!(ledger.state.agents.contains(agent));
    }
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

#[test]
fn a_fact_the_contract_cannot_hold_is_a_failure_of_the_engine() {
    let mut refuted = pull_request_dispatched(&['a'], 'a').state;
    refuted
        .issues
        .get_mut(&number(ISSUE))
        .unwrap()
        .refuted
        .insert(0);
    assert!(full(&refuted).is_err());

    let mut checks_alone = pull_request_dispatched(&['a'], 'a').state;
    let issue = checks_alone.issues.get_mut(&number(ISSUE)).unwrap();
    issue.pull_request = None;
    issue.checks.insert(
        wayloop_schemas::value::ToolName::new("rust"),
        wayloop_schemas::event::kinds::CheckConclusion::Success,
    );
    assert!(full(&checks_alone).is_err());
}
