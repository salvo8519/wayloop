//! Tests of the statuses stage (SPEC-0001 T15: R5, R13, R19; AC8 first half, AC28).

// The helpers take JSON values by value so that a test reads as the document it builds.
#![allow(clippy::needless_pass_by_value)]

use serde_json::{Value, json};
use wayloop_schemas::NotDoneReason;
use wayloop_schemas::examples::{specification, task};
use wayloop_schemas::validate::{DocumentEntry, Status};

use super::base_statuses;
use crate::Reason;
use crate::artifacts::tests::{entry, found, linked, passed_with, read_input, validate, with};
use crate::artifacts::{Validation, checks, codes};

/// Validates `documents`, with the targets of their links, against `base`; each target of a
/// link is on the base in its own status, so that it gives no error of this stage.
fn against(documents: Vec<Value>, base: Value) -> Validation {
    let given = documents.len();
    let entries = linked(documents);
    let mut base = base.as_array().unwrap().clone();
    base.extend(entries[given..].iter().filter_map(|e| {
        let document = &e["document"];
        let status = document.get("status")?;
        Some(json!({"id": document["id"], "status": status}))
    }));
    validate(&read_input(json!({"documents": entries, "base": base})))
}

/// The task of the examples in `status`.
fn task_in(status: &str) -> Value {
    with(task(), "status", json!(status))
}

#[test]
fn ac8_a_task_moved_from_draft_to_done_is_refused_with_the_statuses_it_may_reach() {
    let validation = against(
        vec![entry(task_in("done"))],
        json!([{"id": "TASK-0001", "status": "draft"}]),
    );
    assert_eq!(
        found(&validation.errors),
        [(codes::TRANSITION_REFUSED, "/status".into(), Reason::State)]
    );
    let error = &validation.errors[0];
    assert_eq!(error.document(), Some(0));
    assert_eq!(
        error.expected(),
        Some(&json!(["approved", "superseded"]).as_array().unwrap()[..])
    );
    assert_eq!(error.fix(), None);
}

#[test]
fn a_change_any_actor_may_take_and_an_unchanged_status_pass() {
    // A claim of the engine and an approval of a person are both changes the table holds.
    for (from, to) in [("approved", "implementing"), ("draft", "approved")] {
        let validation = against(
            vec![entry(task_in(to))],
            json!([{"id": "TASK-0001", "status": from}]),
        );
        passed_with(&validation, &["statuses"]);
    }
    // A done task stays done.
    let validation = against(
        vec![entry(task_in("done"))],
        json!([{"id": "TASK-0001", "status": "done"}]),
    );
    passed_with(&validation, &["statuses"]);
}

#[test]
fn nothing_leaves_a_terminal_status() {
    let validation = against(
        vec![entry(task_in("approved"))],
        json!([{"id": "TASK-0001", "status": "done"}]),
    );
    assert_eq!(
        found(&validation.errors),
        [(codes::TRANSITION_REFUSED, "/status".into(), Reason::State)]
    );
    assert_eq!(validation.errors[0].expected(), Some(&[][..]));
}

#[test]
fn ac28_a_new_task_in_implementing_is_refused_and_a_new_surveyed_specification_passes() {
    // Neither is on the default branch: the base holds the targets of their links only.
    let validation = against(vec![entry(task())], json!([]));
    assert_eq!(
        found(&validation.errors),
        [(codes::INITIAL_STATUS, "/status".into(), Reason::State)]
    );
    assert_eq!(
        validation.errors[0].expected(),
        Some(&json!(["draft"]).as_array().unwrap()[..])
    );
    let surveyed = with(specification(), "status", json!("surveyed"));
    let validation = against(vec![entry(surveyed)], json!([]));
    passed_with(&validation, &["statuses"]);
}

#[test]
fn without_base_the_check_is_listed_as_not_done_for_its_absent_input() {
    let validation = validate(&read_input(
        json!({"documents": linked(vec![entry(task())])}),
    ));
    passed_with(&validation, &[]);
    let not_done: Vec<(&str, NotDoneReason)> = validation
        .not_done
        .iter()
        .map(|n| (n.check().id(), n.reason()))
        .collect();
    assert!(
        not_done.contains(&(checks::STATUSES.id(), NotDoneReason::InputAbsent)),
        "{not_done:?}"
    );
    assert!(validation.checks.iter().all(|c| *c != checks::STATUSES));
}

#[test]
fn the_check_runs_after_parts_and_its_errors_come_before_the_titles() {
    // A new task in `implementing` with a final full stop in its title: the status first.
    let titled = with(task(), "title", json!("Record a time entry."));
    let validation = against(vec![entry(titled)], json!([]));
    assert_eq!(
        found(&validation.errors),
        [
            (codes::INITIAL_STATUS, "/status".into(), Reason::State),
            (codes::TITLE_FORMAT, "/title".into(), Reason::Syntax),
        ]
    );
    let ids: Vec<&str> = validation.checks.iter().map(crate::Check::id).collect();
    let parts = ids.iter().position(|c| *c == "parts").unwrap();
    assert_eq!(ids.get(parts + 1), Some(&"statuses"));
}

#[test]
fn a_document_refused_by_its_schema_and_a_hand_over_record_are_not_read() {
    // A status the type does not have is an error of the schema alone (AC8, second half).
    let brief = with(
        crate::artifacts::tests::brief(),
        "status",
        json!("implementing"),
    );
    let validation = against(vec![entry(brief)], json!([]));
    assert_eq!(
        found(&validation.errors),
        [(codes::ARTIFACT_SCHEMA, "/status".into(), Reason::Enum)]
    );
    // The hand-over record of the examples has no status and is not on the base.
    let validation = against(
        vec![entry(wayloop_schemas::examples::handover())],
        json!([]),
    );
    assert_eq!(validation.errors, []);
}

#[test]
fn the_statuses_of_the_base_are_read_from_documents_and_markdown_and_kept_only_when_agreed() {
    let document = |value: Value| -> DocumentEntry {
        serde_json::from_value(json!({"format": "document", "document": value})).unwrap()
    };
    let markdown: DocumentEntry = serde_json::from_value(json!({
        "format": "markdown",
        "text": crate::artifacts::markdown::tests::EXAMPLE,
        "origin": {"file": "specs/0001-time-entries/spec.md"}
    }))
    .unwrap();
    let unreadable: DocumentEntry = serde_json::from_value(json!({
        "format": "unreadable", "error": {"line": 1, "message": "bad"},
        "origin": {"file": "plan/items/TASK-0002.yaml"}
    }))
    .unwrap();
    let base = base_statuses(vec![
        document(task_in("approved")),
        unreadable,
        markdown,
        // A second carrier of TASK-0001 that disagrees, a second carrier of TASK-0002 that
        // agrees, a status outside the enum, no identifier.
        document(task_in("done")),
        document(with(task(), "id", json!("TASK-0002"))),
        document(with(task(), "id", json!("TASK-0002"))),
        document(with(
            with(task(), "id", json!("TASK-0003")),
            "status",
            json!("open"),
        )),
        document(json!({"kind": "task", "status": "draft"})),
    ]);
    let read: Vec<(&str, Status)> = base.iter().map(|b| (b.id.as_str(), b.status)).collect();
    assert_eq!(
        read,
        [
            // TASK-0001 is dropped: its carriers disagree, so the base says nothing of it.
            // `| Status | Implementing |` of the Markdown example.
            ("SPEC-0001", Status::Implementing),
            ("TASK-0002", Status::Implementing),
        ]
    );
}

#[test]
fn an_identifier_given_twice_in_base_is_refused_as_a_command_input() {
    // The base would give two statuses to one artifact: the engine does not choose one.
    let input = json!({"documents": [], "base": [
        {"id": "TASK-0001", "status": "draft"},
        {"id": "TASK-0002", "status": "draft"},
        {"id": "TASK-0001", "status": "draft"},
    ]});
    let errors = crate::artifacts::input::rules(&input);
    assert_eq!(
        found(&errors),
        [(crate::COMMAND_INPUT, "/base/2/id".into(), Reason::Duplicate)]
    );
    let pointers: Vec<&str> = errors[0]
        .pointers()
        .unwrap()
        .iter()
        .map(crate::Pointer::as_str)
        .collect();
    assert_eq!(pointers, ["/base/0/id", "/base/2/id"]);
}
