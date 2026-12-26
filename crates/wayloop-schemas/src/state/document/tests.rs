//! The contract of the state (T10b-2a): both forms stay in the rules of the contracts as
//! documents as recorded, and the rules a schema cannot state are kept by the types.

use serde_json::json;

use super::{Counted, Deadlines, Full, IssueTouched, Projection, StateDocument};
use crate::contract::{Direction, MAX_OBJECT_LEVELS, Problem, schema_as_recorded, schema_for};
use crate::event::values::SortedSet;

#[test]
fn both_forms_are_contracts_as_recorded_and_deeper_than_c4() {
    for direction in [Direction::Input, Direction::Output] {
        schema_as_recorded::<Projection>(direction).unwrap();
        schema_as_recorded::<StateDocument<Full>>(direction).unwrap();
        // The state keeps the depth of the ledger, which the four levels of C4 refuse: the
        // exemption is needed, not a convenience.
        assert_eq!(
            schema_for::<Projection>(direction).unwrap_err().problem,
            Problem::TooDeep(MAX_OBJECT_LEVELS)
        );
    }
}

#[test]
fn the_projection_holds_the_sizes_and_the_snapshot_form_the_collections() {
    let counted = serde_json::to_value(Counted::default()).unwrap();
    assert_eq!(
        counted,
        json!({"input_hashes_count": 0, "external_ids_count": 0, "segment_count": 0})
    );
    let full = serde_json::to_value(Full::default()).unwrap();
    assert_eq!(full, json!({"input_hashes": [], "external_ids": []}));
}

#[test]
fn deadlines_stop_at_two() {
    assert_eq!(Deadlines::new(2).map(Deadlines::get), Some(2));
    assert_eq!(Deadlines::new(3), None);
    assert!(serde_json::from_value::<Deadlines>(json!(3)).is_err());
    assert_eq!(
        serde_json::from_value::<Deadlines>(json!(1)).unwrap().get(),
        1
    );
}

#[test]
fn issues_are_ordered_by_number_not_by_text() {
    let nine = json!({"issue": 9, "seq": 1});
    let ten = json!({"issue": 10, "seq": 2});
    assert!(serde_json::from_value::<SortedSet<IssueTouched>>(json!([nine, ten])).is_ok());
    assert!(serde_json::from_value::<SortedSet<IssueTouched>>(json!([ten, nine])).is_err());
}

#[test]
fn the_rules_the_schema_cannot_state_are_one_predicate_each() {
    // #528, review of pull request 536, R4: the writer and the reader share these checks.
    let gate: super::GateDocument = serde_json::from_value(json!({
        "kind": "merge", "gate_state": "pending", "resolution": "approved"
    }))
    .unwrap();
    let exactly = Err("a gate gives its resolution exactly when its gate_state is resolved");
    assert_eq!(gate.check(), exactly);
    let resolved: super::GateDocument =
        serde_json::from_value(json!({"kind": "merge", "gate_state": "resolved"})).unwrap();
    assert_eq!(resolved.check(), exactly);

    let gates = super::KeyedMap::default();
    let waived: super::MergeGateDocument =
        serde_json::from_value(json!({"kind": "waived", "gate": format!("{:064x}", 1)})).unwrap();
    assert_eq!(
        waived.check(&gates),
        Err("a waived merge gate names no gate")
    );
    let opened: super::MergeGateDocument =
        serde_json::from_value(json!({"kind": "opened", "gate": format!("{:064x}", 1)})).unwrap();
    assert_eq!(
        opened.check(&gates),
        Err("an opened merge gate names a recorded gate of kind merge")
    );

    let at = format!("{:064x}", 2);
    let build: super::DispatchDocument =
        serde_json::from_value(json!({"at": at, "step": "build", "items_due": ["C1"]})).unwrap();
    assert_eq!(
        build.check(1),
        Err("a dispatch gives items_due only for review and verify")
    );
    let review: super::DispatchDocument = serde_json::from_value(
        json!({"at": at, "step": "review", "items_due": [], "checks": ["rust"]}),
    )
    .unwrap();
    assert_eq!(
        review.check(1),
        Err("a dispatch gives checks only for verify")
    );
    let verify: super::DispatchDocument = serde_json::from_value(
        json!({"at": at, "step": "verify", "items_due": ["C1"], "checks": ["rust"]}),
    )
    .unwrap();
    assert_eq!(verify.check(1), Ok(()));
}

#[test]
fn a_dispatch_of_review_or_verify_gives_its_lists_and_names_items_of_the_checklist() {
    // #528, review of pull request 541, B2 and S4: a dispatch of review always gives its items
    // due; one of verify gives both lists or neither; every item due, of review or of verify,
    // is an item of the checklist.
    let at = format!("{:064x}", 2);
    let dispatch = |value: serde_json::Value| -> super::DispatchDocument {
        serde_json::from_value(value).unwrap()
    };
    let review = dispatch(json!({"at": at, "step": "review"}));
    assert_eq!(
        review.check(1),
        Err("a dispatch of review gives its items due")
    );
    let verify = dispatch(json!({"at": at, "step": "verify", "checks": ["rust"]}));
    assert_eq!(
        verify.check(1),
        Err("a dispatch of verify gives both its lists or neither")
    );
    let neither = dispatch(json!({"at": at, "step": "verify"}));
    assert_eq!(neither.check(1), Ok(()));
    for beyond in [
        dispatch(json!({"at": at, "step": "review", "items_due": ["C2"]})),
        dispatch(json!({"at": at, "step": "verify", "items_due": ["C2"], "checks": ["rust"]})),
    ] {
        assert_eq!(
            beyond.check(1),
            Err("an item due names an item of the checklist"),
            "{:?}",
            beyond.step
        );
        assert_eq!(beyond.check(2), Ok(()), "{:?}", beyond.step);
    }
}

#[test]
fn a_checklist_starts_at_c1_and_a_plan_item_is_held_under_its_identifier() {
    let mut issue = json!({
        "number": 12, "issue_state": "open", "holds": [], "turns": 0, "attempt": 1,
        "failures": {}, "retries": 0, "panel_repeated": false, "verifiers": [],
        "lenses_completed": 0, "review_dispatches": 0, "ran": [], "pending_checks": {},
        "pull_request_step_completed": false, "pull_request_pass_completed": false,
        "checklist": [{"id": "C2", "state": "open",
            "target": {"phase": "development", "kind": "file", "path": "src/a.rs"}}],
        "cancelled_dispatches": [], "lane_yielded": false, "accepted_overlaps": [],
        "base_moved": false, "agent_questions": 0, "no_unit_acknowledged": false,
        "provider_tokens": 0
    });
    let gates = super::KeyedMap::default();
    let misnumbered: super::IssueDocument = serde_json::from_value(issue.clone()).unwrap();
    assert_eq!(
        misnumbered.check(&gates),
        Err("the item at the position k of a checklist is C<k>")
    );
    issue["checklist"][0]["id"] = json!("C1");
    let numbered: super::IssueDocument = serde_json::from_value(issue).unwrap();
    assert_eq!(numbered.check(&gates), Ok(()));

    let elsewhere: super::PlanDocument = serde_json::from_value(json!({
        "items": {"M2": {"id": "M1", "status": "approved", "type": "milestone"}}, "units": {}
    }))
    .unwrap();
    assert_eq!(
        elsewhere.check(),
        Err("an item of the plan is held under its own identifier")
    );
}
