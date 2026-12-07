//! Tests of the allocation of identifiers (SPEC-0001 T22: R23; AC32).

use wayloop_schemas::artifact::ArtifactKind;
use wayloop_schemas::artifact_id_format;

use super::Allocator;
use crate::schema::format;

/// The identifier the allocator built from `found` gives a new artifact of `kind`.
fn next(found: &[&str], kind: ArtifactKind) -> Option<String> {
    Allocator::new(found.iter().copied()).allocate(kind)
}

#[test]
fn ac32_the_next_task_follows_the_highest_of_the_default_branch_and_the_tracker() {
    // TASK-0007 is on the default branch, TASK-0009 in the tracker: one set for the allocator.
    let found = ["TASK-0007", "TASK-0009"];
    assert_eq!(
        next(&found, ArtifactKind::Task).as_deref(),
        Some("TASK-0010")
    );
}

#[test]
fn ac32_after_task_9999_the_next_is_task_10000() {
    assert_eq!(
        next(&["TASK-9999"], ArtifactKind::Task).as_deref(),
        Some("TASK-10000")
    );
}

#[test]
fn the_next_identifier_follows_the_highest_number_not_the_highest_text() {
    let cases: [(&[&str], &str); 8] = [
        (&["TASK-0000"], "TASK-0001"),
        (&["TASK-0001"], "TASK-0002"),
        (&["TASK-0999"], "TASK-1000"),
        (&["TASK-0099"], "TASK-0100"),
        (&["TASK-10000"], "TASK-10001"),
        // Numbers, not texts: TASK-10000 is above TASK-9999, in any order.
        (&["TASK-10000", "TASK-9999"], "TASK-10001"),
        (&["TASK-9999", "TASK-10000", "TASK-0003"], "TASK-10001"),
        // A gap is never filled: an identifier is never reused, also when its artifact was
        // removed.
        (&["TASK-0001", "TASK-0005"], "TASK-0006"),
    ];
    for (found, expected) in cases {
        assert_eq!(
            next(found, ArtifactKind::Task).as_deref(),
            Some(expected),
            "{found:?}"
        );
    }
}

#[test]
fn a_number_beyond_every_integer_type_is_incremented_as_text() {
    let highest = format!("TASK-{}", u64::MAX);
    let next_of_max = format!("TASK-{}", u128::from(u64::MAX) + 1);
    assert_eq!(
        next(&[&highest], ArtifactKind::Task),
        Some(next_of_max),
        "no overflow at the bound of u64"
    );
    let nines = format!("TASK-{}", "9".repeat(60));
    let power = format!("TASK-1{}", "0".repeat(60));
    assert_eq!(next(&[&nines], ArtifactKind::Task), Some(power));
}

#[test]
fn a_kind_with_no_identifier_yet_starts_at_its_first_number() {
    // Written out, not derived from the format, so that the test is independent of the code
    // that builds the identifiers. Milestones are numbered from M0 and a hand-over has no
    // allocator (SPEC-0001, Identifiers).
    let expected: [(ArtifactKind, Option<&str>); 10] = [
        (ArtifactKind::Brief, Some("BRIEF-0001")),
        (ArtifactKind::CouncilReport, Some("COUNCIL-0001")),
        (ArtifactKind::Gate, Some("GATE-0001")),
        (ArtifactKind::Milestone, Some("M0")),
        (ArtifactKind::Epic, Some("EPIC-0001")),
        (ArtifactKind::Story, Some("STORY-0001")),
        (ArtifactKind::Specification, Some("SPEC-0001")),
        (ArtifactKind::Change, Some("CHANGE-0001")),
        (ArtifactKind::Task, Some("TASK-0001")),
        (ArtifactKind::Handover, None),
    ];
    assert_eq!(
        expected.map(|(kind, _)| kind),
        ArtifactKind::ALL,
        "one row per kind, in the order of ArtifactKind::ALL"
    );
    for (kind, id) in expected {
        assert_eq!(next(&[], kind).as_deref(), id, "{kind}");
    }
}

#[test]
fn milestones_follow_the_highest_milestone() {
    let cases: [(&[&str], &str); 4] = [
        (&["M0"], "M1"),
        (&["M0", "M12", "M3"], "M13"),
        (&["M9"], "M10"),
        (&["M99", "M100"], "M101"),
    ];
    for (found, expected) in cases {
        assert_eq!(
            next(found, ArtifactKind::Milestone).as_deref(),
            Some(expected),
            "{found:?}"
        );
    }
}

#[test]
fn each_kind_counts_only_its_own_identifiers() {
    let found = [
        "BRIEF-0003",
        "COUNCIL-0002",
        "GATE-0011",
        "M4",
        "EPIC-0020",
        "STORY-0042",
        "SPEC-0009",
        "CHANGE-0012",
        "TASK-0107",
        "HANDOVER-270-3",
    ];
    let expected = [
        (ArtifactKind::Brief, "BRIEF-0004"),
        (ArtifactKind::CouncilReport, "COUNCIL-0003"),
        (ArtifactKind::Gate, "GATE-0012"),
        (ArtifactKind::Milestone, "M5"),
        (ArtifactKind::Epic, "EPIC-0021"),
        (ArtifactKind::Story, "STORY-0043"),
        (ArtifactKind::Specification, "SPEC-0010"),
        (ArtifactKind::Change, "CHANGE-0013"),
        (ArtifactKind::Task, "TASK-0108"),
    ];
    let mut allocator = Allocator::new(found);
    for (kind, id) in expected {
        assert_eq!(allocator.allocate(kind).as_deref(), Some(id), "{kind}");
    }
}

#[test]
fn identifiers_outside_their_form_are_not_counted() {
    // Refused by the schema of their type (R14), so a set that passed validation has none.
    let found = [
        "TASK-107",
        "TASK-00107",
        "TASK-0200 ",
        " TASK-0300",
        "task-0400",
        "TASK0500",
        "TASK-",
        "TASK-06a0",
        "TASK-\u{0661}\u{0662}\u{0663}\u{0664}",
        "M01",
        "M-1",
        "MILESTONE-7",
        "",
    ];
    assert_eq!(
        next(&found, ArtifactKind::Task).as_deref(),
        Some("TASK-0001")
    );
    assert_eq!(next(&found, ArtifactKind::Milestone).as_deref(), Some("M0"));
}

#[test]
fn a_hand_over_has_no_allocator() {
    // Its identifier is HANDOVER-<issue>-<k>, numbered within its issue (SPEC-0001,
    // Identifiers), not by the allocator.
    assert_eq!(next(&["HANDOVER-270-3"], ArtifactKind::Handover), None);
}

#[test]
fn successive_allocations_of_one_set_never_give_one_identifier_twice() {
    let mut allocator = Allocator::new(["TASK-0007", "STORY-9999"]);
    let tasks: Vec<Option<String>> = (0..3)
        .map(|_| allocator.allocate(ArtifactKind::Task))
        .collect();
    assert_eq!(
        tasks,
        [
            Some("TASK-0008".to_owned()),
            Some("TASK-0009".to_owned()),
            Some("TASK-0010".to_owned()),
        ]
    );
    assert_eq!(
        allocator.allocate(ArtifactKind::Story).as_deref(),
        Some("STORY-10000")
    );
    assert_eq!(
        allocator.allocate(ArtifactKind::Milestone).as_deref(),
        Some("M0")
    );
    assert_eq!(
        allocator.allocate(ArtifactKind::Milestone).as_deref(),
        Some("M1")
    );
}

#[test]
fn every_allocated_identifier_is_in_the_form_of_its_kind() {
    let found = ["TASK-9999", "M9", "SPEC-0099", "EPIC-99999"];
    let mut allocator = Allocator::new(found);
    for kind in ArtifactKind::ALL {
        for _ in 0..2 {
            if let Some(id) = allocator.allocate(kind) {
                assert!(
                    format::accepts(artifact_id_format(kind), &id),
                    "{kind}: {id}"
                );
            }
        }
    }
}

#[test]
fn the_allocator_owns_what_it_keeps() {
    // The set may be dropped once the allocator is built: it keeps the highest numbers only.
    let found: Vec<String> = vec!["TASK-0041".to_owned()];
    let mut allocator = Allocator::new(&found);
    drop(found);
    assert_eq!(
        allocator.allocate(ArtifactKind::Task).as_deref(),
        Some("TASK-0042")
    );
}
