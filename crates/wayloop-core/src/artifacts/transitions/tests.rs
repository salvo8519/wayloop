//! Tests of the table of artifact transitions (SPEC-0002 T4: SPEC-0001 R13, Statuses and
//! transitions). The equality of the table with the lines of SPEC-0001 is checked by
//! `tests/process/test_artifact_transitions.py`.

use std::collections::BTreeSet;

use serde_json::json;
use wayloop_schemas::artifact::{ArtifactKind, PlanItemStatus};
use wayloop_schemas::event::ActorKind;

use super::{TRANSITIONS, check, targets};
use crate::Reason;
use crate::artifacts::codes;

/// The spellings of the statuses `kind` has, from its contract enum.
fn statuses(kind: ArtifactKind) -> Vec<&'static str> {
    use wayloop_schemas::artifact::{
        BriefStatus, ChangeStatus, CouncilStatus, GateStatus, SpecificationStatus,
    };
    match kind {
        ArtifactKind::Brief => BriefStatus::ALL.iter().map(|s| s.id()).collect(),
        ArtifactKind::CouncilReport => CouncilStatus::ALL.iter().map(|s| s.id()).collect(),
        ArtifactKind::Gate => GateStatus::ALL.iter().map(|s| s.id()).collect(),
        ArtifactKind::Specification => SpecificationStatus::ALL.iter().map(|s| s.id()).collect(),
        ArtifactKind::Change => ChangeStatus::ALL.iter().map(|s| s.id()).collect(),
        ArtifactKind::Milestone | ArtifactKind::Epic | ArtifactKind::Story | ArtifactKind::Task => {
            PlanItemStatus::ALL.iter().map(|s| s.id()).collect()
        }
        ArtifactKind::Handover => Vec::new(),
    }
}

const TERMINAL: [&str; 2] = [PlanItemStatus::Done.id(), PlanItemStatus::Superseded.id()];

#[test]
fn every_kind_with_statuses_has_rows_and_the_hand_over_record_has_none() {
    for kind in ArtifactKind::ALL {
        let rows = TRANSITIONS.iter().filter(|t| t.kind == kind).count();
        assert_eq!(rows > 0, kind != ArtifactKind::Handover, "{kind}");
    }
}

#[test]
fn each_row_moves_between_two_statuses_of_its_kind_and_never_from_a_terminal_status() {
    let mut pairs = BTreeSet::new();
    for t in TRANSITIONS {
        let known = statuses(t.kind);
        assert!(known.contains(&t.from) && known.contains(&t.to), "{t:?}");
        assert_ne!(t.from, t.to, "{t:?}");
        assert!(!TERMINAL.contains(&t.from), "{t:?}");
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
    let error = check(ArtifactKind::Task, "draft", "done", ActorKind::Person).unwrap_err();
    assert_eq!(*error.code(), codes::TRANSITION_REFUSED);
    assert_eq!(error.reason(), Reason::State);
    assert_eq!(error.pointer().as_str(), "/status");
    assert_eq!(
        error.expected(),
        Some(&[json!("approved"), json!("superseded")][..])
    );
}

#[test]
fn a_transition_of_the_engine_is_refused_to_a_person_and_the_reverse() {
    // Only the engine closes an epic (SPEC-0001, Epic); a person may only supersede it.
    let error = check(
        ArtifactKind::Epic,
        "implementing",
        "done",
        ActorKind::Person,
    )
    .unwrap_err();
    assert_eq!(error.expected(), Some(&[json!("superseded")][..]));
    // A person closes a milestone when its gate is met; the engine never does.
    let error = check(
        ArtifactKind::Milestone,
        "implementing",
        "done",
        ActorKind::Engine,
    )
    .unwrap_err();
    assert_eq!(error.expected(), Some(&[][..]));
    // The engine supersedes a task it expands, and a gate whose subject is superseded.
    check(
        ArtifactKind::Task,
        "approved",
        "superseded",
        ActorKind::Engine,
    )
    .unwrap();
    check(ArtifactKind::Gate, "draft", "superseded", ActorKind::Engine).unwrap();
}

#[test]
fn nothing_leaves_a_terminal_status_and_an_unknown_status_has_no_target() {
    for kind in ArtifactKind::ALL {
        for from in TERMINAL.iter().chain(&["blocked", ""]) {
            for actor in ActorKind::ALL {
                assert_eq!(targets(kind, from, actor).count(), 0, "{kind} {from}");
                let error = check(kind, from, "draft", actor).unwrap_err();
                assert_eq!(error.expected(), Some(&[][..]));
            }
        }
    }
}

#[test]
fn the_amended_transitions_of_the_task_and_the_gate_are_held() {
    // Amended on 2026-11-25: a merge observed before any claim, and a lease that expires.
    check(ArtifactKind::Task, "approved", "done", ActorKind::Engine).unwrap();
    check(
        ArtifactKind::Task,
        "implementing",
        "approved",
        ActorKind::Engine,
    )
    .unwrap();
    // A person approves a gate on its issue; the engine records it (SPEC-0002 G2).
    check(ArtifactKind::Gate, "draft", "done", ActorKind::Person).unwrap();
    let error = check(ArtifactKind::Gate, "draft", "done", ActorKind::Engine).unwrap_err();
    assert_eq!(error.expected(), Some(&[json!("superseded")][..]));
}
