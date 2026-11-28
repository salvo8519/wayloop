//! Tests of the table of artifact transitions (SPEC-0002 T4: SPEC-0001 R13, Statuses and
//! transitions). That each status of a row is a status of its kind is checked when the table
//! compiles; the equality of the table with the lines of SPEC-0001 is checked by
//! `tests/process/test_artifact_transitions.py`.

use std::collections::BTreeSet;

use serde_json::json;
use wayloop_schemas::artifact::ArtifactKind;
use wayloop_schemas::event::ActorKind;
use wayloop_schemas::validate::Status;

use super::{INITIAL, TRANSITIONS, change, check, created, initial, reachable, targets};
use crate::artifacts::codes;
use crate::{Code, Error, Reason};

/// Asserts that `error` is a refusal `code` with the reason `state` at `/status` and the
/// statuses `expected`.
fn refused_at_status(error: &Error, code: &Code, expected: &[&str]) {
    assert_eq!(error.code(), code);
    assert_eq!(error.reason(), Reason::State);
    assert_eq!(error.pointer().as_str(), "/status");
    let expected: Vec<serde_json::Value> = expected.iter().map(|s| json!(s)).collect();
    assert_eq!(error.expected(), Some(&expected[..]));
}

#[test]
fn every_kind_with_statuses_has_rows_and_the_hand_over_record_has_none() {
    for kind in ArtifactKind::ALL {
        let rows = TRANSITIONS.iter().filter(|t| t.kind == kind).count();
        assert_eq!(rows > 0, kind != ArtifactKind::Handover, "{kind}");
    }
}

#[test]
fn each_row_changes_the_status_and_never_leaves_a_terminal_status() {
    let mut pairs = BTreeSet::new();
    for t in TRANSITIONS {
        assert_ne!(t.from, t.to, "{t:?}");
        assert!(!t.from.is_terminal(), "{t:?}");
        assert!(
            pairs.insert((t.kind, t.from, t.to)),
            "one row per kind, source and target: {t:?}"
        );
        let by: BTreeSet<_> = t.by.iter().collect();
        assert_eq!(by.len(), t.by.len(), "{t:?}");
        assert!(
            t.by.iter()
                .all(|a| matches!(a, ActorKind::Person | ActorKind::Engine)),
            "{t:?}"
        );
    }
}

#[test]
fn every_row_is_allowed_to_its_actors_and_refused_to_the_others() {
    for t in TRANSITIONS {
        for actor in ActorKind::ALL {
            let result = check(t.kind, t.from, t.to, actor);
            assert_eq!(result.is_ok(), t.by.contains(&actor), "{t:?} by {actor}");
        }
    }
}

#[test]
fn a_change_outside_the_table_is_refused_with_the_allowed_targets() {
    // The case of SPEC-0001 T15: a task from `draft` to `done`.
    let error = check(
        ArtifactKind::Task,
        Status::Draft,
        Status::Done,
        ActorKind::Person,
    )
    .unwrap_err();
    refused_at_status(
        &error,
        &codes::TRANSITION_REFUSED,
        &["approved", "superseded"],
    );
    assert_eq!(
        error.message(),
        "The actor person cannot move the task from `draft` to `done`; the statuses it may \
         reach are listed."
    );
}

#[test]
fn a_change_to_the_same_status_is_refused_with_the_targets() {
    let error = check(
        ArtifactKind::Task,
        Status::Approved,
        Status::Approved,
        ActorKind::Engine,
    )
    .unwrap_err();
    assert_eq!(*error.code(), codes::TRANSITION_REFUSED);
    assert_eq!(
        error.expected(),
        Some(&[json!("implementing"), json!("done")][..])
    );
}

#[test]
fn a_transition_of_the_engine_is_refused_to_a_person_and_the_reverse() {
    // Only the engine closes an epic (SPEC-0001, Epic); a person may only supersede it.
    let error = check(
        ArtifactKind::Epic,
        Status::Implementing,
        Status::Done,
        ActorKind::Person,
    )
    .unwrap_err();
    assert_eq!(error.expected(), Some(&[json!("superseded")][..]));
    // A person closes a milestone when its gate is met; the engine never does.
    let error = check(
        ArtifactKind::Milestone,
        Status::Implementing,
        Status::Done,
        ActorKind::Engine,
    )
    .unwrap_err();
    assert_eq!(error.expected(), Some(&[][..]));
    assert_eq!(
        error.message(),
        "The actor engine cannot move the milestone from `implementing` to any status."
    );
    // The engine supersedes a gate whose subject is superseded (SPEC-0002 G5); a task is
    // superseded only by a person, also when it is expanded (I34, #347).
    check(
        ArtifactKind::Gate,
        Status::Draft,
        Status::Superseded,
        ActorKind::Engine,
    )
    .unwrap();
    check(
        ArtifactKind::Task,
        Status::Approved,
        Status::Superseded,
        ActorKind::Person,
    )
    .unwrap();
    let error = check(
        ArtifactKind::Task,
        Status::Approved,
        Status::Superseded,
        ActorKind::Engine,
    )
    .unwrap_err();
    assert_eq!(
        error.expected(),
        Some(&[json!("implementing"), json!("done")][..])
    );
}

#[test]
fn nothing_leaves_a_terminal_status_and_a_status_of_another_type_has_no_target() {
    for kind in ArtifactKind::ALL {
        for from in Status::TERMINAL {
            for actor in ActorKind::ALL {
                assert_eq!(targets(kind, from, actor).count(), 0, "{kind} {from}");
                let error = check(kind, from, Status::Draft, actor).unwrap_err();
                assert_eq!(error.expected(), Some(&[][..]));
            }
        }
    }
    // A gate is never `approved`; a task is never `surveyed`.
    assert_eq!(
        targets(ArtifactKind::Gate, Status::Approved, ActorKind::Person).count(),
        0
    );
    assert_eq!(
        targets(ArtifactKind::Task, Status::Surveyed, ActorKind::Person).count(),
        0
    );
}

#[test]
fn the_amended_transitions_of_the_task_and_the_gate_are_held() {
    // Amended on 2026-11-25: a merge observed before any claim, and a lease that expires.
    let engine = |from, to| check(ArtifactKind::Task, from, to, ActorKind::Engine);
    engine(Status::Approved, Status::Done).unwrap();
    engine(Status::Implementing, Status::Approved).unwrap();
    // A person approves or rejects a gate on its issue; the engine records it (SPEC-0002 G2,
    // G3).
    let gate = |to, by| check(ArtifactKind::Gate, Status::Draft, to, by);
    gate(Status::Done, ActorKind::Person).unwrap();
    gate(Status::Superseded, ActorKind::Person).unwrap();
    let error = gate(Status::Done, ActorKind::Engine).unwrap_err();
    assert_eq!(error.expected(), Some(&[json!("superseded")][..]));
}

#[test]
fn a_document_change_is_checked_against_the_rows_of_every_actor() {
    // T15, AC8: a task from `draft` to `done` is refused, with the targets any actor may reach
    // from `draft`; `validate` sees a document change, not who made it (#6).
    let error = change(ArtifactKind::Task, Status::Draft, Status::Done).unwrap_err();
    refused_at_status(
        &error,
        &codes::TRANSITION_REFUSED,
        &["approved", "superseded"],
    );
    assert_eq!(
        error.message(),
        "The task cannot move from `draft` to `done`; the statuses it may reach are listed."
    );
    // Every row is allowed, whoever takes it: a claim of the engine and an approval of a person.
    for t in TRANSITIONS {
        change(t.kind, t.from, t.to).unwrap();
    }
    // An unchanged status is no change, also a terminal one.
    for kind in ArtifactKind::ALL {
        for status in Status::ALL {
            change(kind, status, status).unwrap();
        }
    }
    // From a terminal status, nothing is reachable.
    let error = change(ArtifactKind::Task, Status::Done, Status::Approved).unwrap_err();
    assert_eq!(error.expected(), Some(&[][..]));
    assert_eq!(
        error.message(),
        "The task cannot move from `done` to any status."
    );
}

#[test]
fn the_statuses_any_actor_may_reach_are_the_union_of_the_targets_of_each_actor() {
    for kind in ArtifactKind::ALL {
        for from in Status::ALL {
            let any: BTreeSet<Status> = reachable(kind, from).collect();
            let each: BTreeSet<Status> = ActorKind::ALL
                .iter()
                .flat_map(|actor| targets(kind, from, *actor))
                .collect();
            assert_eq!(any, each, "{kind} {from}");
            assert_eq!(reachable(kind, from).count(), any.len(), "{kind} {from}");
        }
    }
}

#[test]
fn the_initial_statuses_are_draft_and_surveyed_for_a_specification_and_none_for_a_hand_over() {
    // SPEC-0001, Statuses and transitions (R19); the equality with the table of the
    // specification is checked by `tests/process/test_artifact_transitions.py`.
    for kind in ArtifactKind::ALL {
        let expected: &[Status] = match kind {
            ArtifactKind::Handover => &[],
            ArtifactKind::Specification => &[Status::Draft, Status::Surveyed],
            _ => &[Status::Draft],
        };
        assert_eq!(initial(kind), expected, "{kind}");
    }
    let kinds: Vec<ArtifactKind> = INITIAL.iter().map(|i| i.kind).collect();
    let unique: BTreeSet<&ArtifactKind> = kinds.iter().collect();
    assert_eq!(unique.len(), kinds.len());
}

#[test]
fn an_artifact_created_outside_its_initial_statuses_is_refused_with_them() {
    // T15, AC28: a new task in `implementing` is refused with `draft` in `expected`; a new
    // specification in `surveyed` passes.
    let error = created(ArtifactKind::Task, Status::Implementing).unwrap_err();
    refused_at_status(&error, &codes::INITIAL_STATUS, &["draft"]);
    assert_eq!(
        error.message(),
        "A new task starts in an initial status of its type, not in `implementing`; the \
         initial statuses are listed."
    );
    created(ArtifactKind::Specification, Status::Surveyed).unwrap();
    created(ArtifactKind::Specification, Status::Draft).unwrap();
    let error = created(ArtifactKind::Specification, Status::Approved).unwrap_err();
    assert_eq!(
        error.expected(),
        Some(&[json!("draft"), json!("surveyed")][..])
    );
}
