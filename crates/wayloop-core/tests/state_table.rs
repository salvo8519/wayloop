//! The transition table of the core equals the tables of SPEC-0002 (task T14: AC54, AC55; R54,
//! R55; plan rules 1, 4 and 10, Table).
//!
//! A test of the core reads no file outside its crate, so the specification reaches this test as
//! `state_table.txt`, a copy of its tables in a fixed text form that
//! `tests/process/test_state_table.py` keeps equal to `spec.md`. This test renders the table of
//! the core in the same form and compares it with the copy, line by line, each line named by
//! the identifier of its row: a row added, removed or changed on one side fails with that
//! identifier (AC54). It also checks the map of guards and codes both ways (AC55), the named
//! conditions and the places that cite them, the retired row I40 and the project rows outside
//! the slice, and the data of the profiles and of the checklists.

// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};

use wayloop_core::state::checklist::{CYCLE_PHASES, CheckedBy, confirmation};
use wayloop_core::state::conditions::ConditionId;
use wayloop_core::state::guards::{GuardId, READY, RuleId, subject_guards};
use wayloop_core::state::profiles::{Decision, FLOOR, GateClass, NOT_HELD, PROFILES, decision};
use wayloop_core::state::transitions::{
    ABSENT, Effect, Guard, InputKind, OUTSIDE, RETIRED, Record, Source, TRANSITIONS, Target,
    TransitionId, pending, row,
};
use wayloop_schemas::contract::EVENTS;
use wayloop_schemas::state::{AutonomyProfile, CyclePhase, EvidenceKind, GateKind};

/// The copy of the tables of the specification.
const COPY: &str = include_str!("state_table.txt");

/// The lines of the copy, by their key: the first two words of a line.
fn copy() -> BTreeMap<String, String> {
    let mut lines = BTreeMap::new();
    for line in COPY
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        assert!(lines.insert(key(line), line.to_owned()).is_none(), "{line}");
    }
    lines
}

/// The key of a line: its first two words.
fn key(line: &str) -> String {
    let head = line.split(" | ").next().unwrap();
    head.split(' ').take(2).collect::<Vec<_>>().join(" ")
}

/// The lines of the copy whose key starts with `kind`.
fn copy_of(kind: &str) -> BTreeMap<String, String> {
    copy()
        .into_iter()
        .filter(|(key, _)| key.split(' ').next() == Some(kind))
        .collect()
}

/// `words` sorted, each once, joined by spaces; `-` when there is none.
fn set(words: impl IntoIterator<Item = String>) -> String {
    let words: BTreeSet<String> = words.into_iter().collect();
    if words.is_empty() {
        return "-".to_owned();
    }
    words.into_iter().collect::<Vec<_>>().join(" ")
}

/// `words` in order, joined by spaces; `-` when there is none.
fn list(words: impl IntoIterator<Item = String>) -> String {
    let words: Vec<String> = words.into_iter().collect();
    if words.is_empty() {
        return "-".to_owned();
    }
    words.join(" ")
}

fn source(source: Source) -> String {
    match source {
        Source::Issue(state) => state.id().to_owned(),
        Source::Session(phase) => format!("session:{phase}"),
        Source::Gate(phase) => format!("gate:{phase}"),
    }
}

fn target(target: Target) -> String {
    match target {
        Target::Same => "same".to_owned(),
        Target::Issue(state) => state.id().to_owned(),
        Target::RefutedStep => "refuted_step".to_owned(),
        Target::HoldsTarget => "holds_target".to_owned(),
        Target::SelectedRow => "selected_row".to_owned(),
        Target::Session(phase) => format!("session:{phase}"),
        Target::Gate(phase) => format!("gate:{phase}"),
    }
}

fn record(record: &Record) -> String {
    match record {
        Record::Event(kind) => kind.id().to_owned(),
        Record::ChecklistEvents => "checklist_events".to_owned(),
        Record::ChecklistEventsOf(row) => format!("checklist_events_of:{row}"),
        Record::FailingRowThrough(kind) => format!("failing_row_through:{}", kind.id()),
        Record::SelectedRow => "selected_row".to_owned(),
        Record::MovedHeadRow => "moved_head_row".to_owned(),
        Record::ResolutionEvents => "resolution_events".to_owned(),
        Record::ApprovalRow => "approval_row".to_owned(),
        Record::Chain(row) => format!("chain:{row}"),
        Record::ChainOneOf(rows) => {
            let rows: Vec<&str> = rows.iter().map(|row| row.id()).collect();
            format!("chain:{}", rows.join("|"))
        }
        Record::ObservedEvent => "observed_event".to_owned(),
        Record::ArtifactTransitions => "artifact_transitions".to_owned(),
    }
}

/// The line of a row of the table, in the form of the copy.
fn render(id: TransitionId) -> String {
    let row = row(id).unwrap();
    let holds = row.effects.iter().filter_map(|effect| match effect {
        Effect::Hold(reason) => Some(reason.id().to_owned()),
        _ => None,
    });
    let attempt = row.effects.contains(&Effect::AttemptPlusOne);
    [
        format!("row {id}"),
        format!("from {}", set(row.from.iter().map(|s| source(*s)))),
        format!(
            "input {}",
            set(row.input.iter().map(|i| InputKind::id(*i).to_owned()))
        ),
        format!("to {}", set(row.to.iter().map(|t| target(*t)))),
        format!("holds {}", set(holds)),
        format!("attempt {}", if attempt { "yes" } else { "no" }),
        format!("records {}", list(row.records.iter().map(record))),
    ]
    .join(" | ")
}

#[test]
fn every_row_equals_its_row_in_the_specification() {
    // AC54: the same identifier, source states, inputs, targets and recorded events in the same
    // order, and the holds and the attempt of the column To.
    let expected = copy_of("row");
    let found: BTreeMap<String, String> = TransitionId::ALL
        .iter()
        .map(|id| (format!("row {id}"), render(*id)))
        .collect();
    let mut differences = Vec::new();
    for name in expected.keys().chain(found.keys()).collect::<BTreeSet<_>>() {
        if expected.get(name) != found.get(name) {
            differences.push(format!(
                "{name}:\n  spec: {:?}\n  core: {:?}",
                expected.get(name),
                found.get(name)
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn every_identifier_has_one_row_in_the_order_of_the_tables() {
    let ids: Vec<TransitionId> = TRANSITIONS.iter().map(|row| row.id).collect();
    assert_eq!(ids, TransitionId::ALL);
}

#[test]
fn the_retired_row_and_the_project_rows_are_absent_and_never_chained() {
    // The retired row I40 keeps its number and is absent; no row chains it. P1 to P17 are named
    // as absent until R45 to R48 are built (plan rule 10, Table).
    let outside = copy()["outside P1"].clone();
    let projects: Vec<&str> = ABSENT
        .iter()
        .filter(|(_, why)| *why == OUTSIDE)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(outside, format!("outside {}", projects.join(" ")));
    assert_eq!(ABSENT[0], ("I40", RETIRED));
    for (id, _) in ABSENT {
        assert!(TransitionId::ALL.iter().all(|t| t.id() != *id), "{id}");
    }
    for row in TRANSITIONS {
        for record in row.records {
            let chained: &[TransitionId] = match record {
                Record::Chain(id) | Record::ChecklistEventsOf(id) => std::slice::from_ref(id),
                Record::ChainOneOf(ids) => ids,
                _ => &[],
            };
            // Every chained row is a row of the table, so I40 and the project rows are never
            // chained.
            for id in chained {
                assert!(TRANSITIONS.iter().any(|r| r.id == *id), "{}: {id}", row.id);
            }
        }
    }
}

#[test]
fn every_row_a_row_names_is_a_row_of_the_table() {
    for row in TRANSITIONS {
        for guard in row.guards {
            if let Guard::OfRow(id) = guard {
                assert!(TRANSITIONS.iter().any(|r| r.id == *id), "{}", row.id);
                assert_ne!(*id, row.id);
            }
        }
    }
}

/// The codes of section Errors of the copy, each with its severities.
fn errors() -> BTreeMap<String, BTreeSet<String>> {
    copy_of("code")
        .into_iter()
        .map(|(key, line)| {
            let code = key.split(' ').nth(1).unwrap().to_owned();
            let severities = line.split(" | ").nth(1).unwrap();
            (code, severities.split(' ').map(str::to_owned).collect())
        })
        .collect()
}

#[test]
fn every_guard_names_one_code_of_the_table_errors() {
    // AC55: one code per guard, by its type; that code is a code of the table.
    let errors = errors();
    for guard in GuardId::ALL {
        let code = guard.code();
        assert!(errors.contains_key(code.id()), "{guard}: {code}");
    }
    for rule in RuleId::ALL {
        let code = rule.code();
        assert!(errors.contains_key(code.id()), "{rule}: {code}");
    }
}

#[test]
fn every_refused_or_recorded_code_is_produced_by_a_guard_or_a_rule() {
    // AC55: every code with the severity `refusal` or `recorded` is named by a guard or a named
    // rule. A selector has no code: its type has none.
    let produced: BTreeSet<String> = GuardId::ALL
        .iter()
        .map(|g| g.code().id().to_owned())
        .chain(RuleId::ALL.iter().map(|r| r.code().id().to_owned()))
        .collect();
    for (code, severities) in errors() {
        if severities.contains("refusal") || severities.contains("recorded") {
            assert!(produced.contains(&code), "{code} is produced by nothing");
        }
    }
}

#[test]
fn result_head_mismatch_is_the_code_of_the_guards_of_i10_and_i44_only() {
    let mut rows = BTreeSet::new();
    for row in TRANSITIONS {
        for guard in row.guards() {
            if let Guard::Check(guard) = guard {
                if guard.code().id() == "result_head_mismatch" {
                    rows.insert(row.id);
                }
            }
        }
    }
    assert_eq!(rows, BTreeSet::from([TransitionId::I10, TransitionId::I44]));
}

#[test]
fn every_guard_is_used_by_a_row_by_readiness_or_by_the_subject_guards() {
    let mut used: BTreeSet<GuardId> = READY.iter().copied().collect();
    for kind in GateKind::ALL {
        used.extend(subject_guards(kind));
    }
    for row in TRANSITIONS {
        for guard in row.guards() {
            if let Guard::Check(guard) = guard {
                used.insert(guard);
            }
        }
    }
    let all: BTreeSet<GuardId> = GuardId::ALL.iter().copied().collect();
    assert_eq!(used, all);
}

/// The order of a row identifier: its table, then its number.
fn order(id: TransitionId) -> (char, u32) {
    let (table, number) = id.id().split_at(1);
    (table.chars().next().unwrap(), number.parse().unwrap())
}

#[test]
fn each_named_condition_is_cited_by_exactly_the_places_of_its_column_cited_by() {
    // The rows that name a condition, the codes of the guards and rules that read it, and the
    // places outside the tables, equal the column Cited by of section Named conditions.
    let expected = copy_of("condition");
    for condition in ConditionId::ALL {
        let mut rows: Vec<TransitionId> = TRANSITIONS
            .iter()
            .filter(|row| row.conditions.contains(condition))
            .map(|row| row.id)
            .collect();
        rows.sort_by_key(|id| order(*id));
        let codes = GuardId::ALL
            .iter()
            .filter(|g| g.condition() == Some(*condition))
            .map(|g| g.code().id().to_owned())
            .chain(
                RuleId::ALL
                    .iter()
                    .filter(|r| r.condition() == Some(*condition))
                    .map(|r| r.code().id().to_owned()),
            );
        let elsewhere = condition.cited_elsewhere();
        let line = [
            format!("condition {condition}"),
            format!("rows {}", list(rows.iter().map(|id| id.id().to_owned()))),
            format!("errors {}", set(codes)),
            format!(
                "elsewhere {}",
                if elsewhere.is_empty() {
                    "-".to_owned()
                } else {
                    elsewhere.join("; ")
                }
            ),
        ]
        .join(" | ");
        assert_eq!(
            Some(&line),
            expected.get(&format!("condition {condition}")),
            "{condition}"
        );
    }
    assert_eq!(expected.len(), ConditionId::ALL.len());
}

#[test]
fn a_row_names_every_condition_its_selectors_and_guards_read() {
    for row in TRANSITIONS {
        let read =
            row.selectors
                .iter()
                .filter_map(|s| s.condition())
                .chain(row.guards().filter_map(|g| match g {
                    Guard::Check(guard) => guard.condition(),
                    _ => None,
                }));
        for condition in read {
            assert!(
                row.conditions.contains(&condition),
                "{}: {condition}",
                row.id
            );
        }
    }
}

#[test]
fn the_kinds_not_yet_registered_are_kinds_no_contract_holds() {
    // Each pending kind is replaced by the kind of its payload when its contract is added.
    for kind in pending::ALL {
        assert!(
            EVENTS.iter().all(|contract| contract.name != kind.id()),
            "{kind} is registered: use the kind of its payload"
        );
    }
}

fn class(class: GateClass) -> String {
    match class {
        GateClass::Kind(kind) => kind.id().to_owned(),
        GateClass::Merge(tier) => format!("merge:{tier}"),
        GateClass::Question(category) => format!("question:{category}"),
        GateClass::NoCoverageUnit => "question:needs_validation (no coverage unit)".to_owned(),
    }
}

fn decided(decision: Decision) -> &'static str {
    match decision {
        Decision::PersonGate => "person_gate",
        Decision::Waived => "waived",
        Decision::WaivedCritical => "waived_critical",
    }
}

#[test]
fn the_table_profiles_equals_its_table_in_the_specification() {
    let held: BTreeSet<&str> = NOT_HELD.iter().map(|(name, _)| *name).collect();
    let expected: Vec<String> = copy()
        .into_values()
        .filter(|line| line.starts_with("profile "))
        .filter(|line| {
            let classes = line.strip_prefix("profile ").unwrap().split(" | ").next();
            !held.contains(classes.unwrap())
        })
        .collect();
    let found: Vec<String> = PROFILES
        .iter()
        .map(|row| {
            let classes: Vec<String> = row.classes.iter().map(|c| class(*c)).collect();
            let decisions: Vec<&str> = row.decisions.iter().map(|d| decided(*d)).collect();
            format!("profile {} | {}", classes.join(" "), decisions.join(" "))
        })
        .collect();
    let expected: BTreeSet<String> = expected.into_iter().collect();
    let found: BTreeSet<String> = found.into_iter().collect();
    assert_eq!(found, expected);
}

#[test]
fn the_floor_is_a_person_gate_in_every_profile_and_no_row_holds_it() {
    for class in FLOOR {
        assert!(PROFILES.iter().all(|row| !row.classes.contains(class)));
        for profile in AutonomyProfile::ALL {
            assert_eq!(decision(*class, profile), Some(Decision::PersonGate));
        }
    }
    let small = GateClass::Merge(wayloop_schemas::state::RiskTier::Small);
    assert_eq!(
        decision(small, AutonomyProfile::Supervised),
        Some(Decision::PersonGate)
    );
    assert_eq!(
        decision(small, AutonomyProfile::Critical),
        Some(Decision::Waived)
    );
}

#[test]
fn the_cycle_phases_and_the_evidence_kinds_equal_their_tables() {
    let expected = copy();
    for row in CYCLE_PHASES {
        let checked = match row.checked_by {
            CheckedBy::Results(steps) => list(steps.iter().map(|s| s.id().to_owned())),
            CheckedBy::Engine => "engine".to_owned(),
        };
        let line = [
            format!("phase {}", row.phase),
            format!(
                "states {}",
                list(row.states.iter().map(|s| s.id().to_owned()))
            ),
            format!(
                "left {}",
                list(row.left_at.iter().map(|t| t.id().to_owned()))
            ),
            format!("checked {checked}"),
        ]
        .join(" | ");
        assert_eq!(Some(&line), expected.get(&format!("phase {}", row.phase)));
    }
    assert_eq!(copy_of("phase").len(), CYCLE_PHASES.len());
    for kind in EvidenceKind::ALL {
        let render = |phase| match confirmation(kind, phase) {
            None => "-".to_owned(),
            Some(c) => {
                let who = match c.source {
                    wayloop_schemas::event::checklist::ConfirmationSource::Engine => "engine",
                    wayloop_schemas::event::checklist::ConfirmationSource::Agent => "agent",
                };
                let rows: Vec<&str> = c.at.iter().map(|t| t.id()).collect();
                [who, &rows.join(" ")].join(" ").trim().to_owned()
            }
        };
        let line = format!(
            "evidence {kind} | outside {} | review {}",
            render(CyclePhase::Development),
            render(CyclePhase::Review)
        );
        assert_eq!(
            Some(&line),
            expected.get(&format!("evidence {kind}")),
            "{kind}"
        );
        // The confirmation outside `review` is the same in every phase that holds the kind.
        assert_eq!(
            confirmation(kind, CyclePhase::Exploration),
            confirmation(kind, CyclePhase::Development)
        );
    }
}
