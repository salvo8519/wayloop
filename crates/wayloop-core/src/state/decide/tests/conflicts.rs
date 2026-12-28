//! The tests of `decide` for the conflicts of the changed paths of a head (task T7a, pull
//! request 3d of #515, Tests first): the cases of AC1 for the row I53 with the row it applies
//! (I43, I48 or I50), AC109 (R79: a status change that no approval of the ledger allows holds the
//! issue with `reconciliation_required`), AC115 (R85: a changed path that overlaps another lane
//! that an issue occupies asks the question `lane_overlap`), and the observations that are not
//! decided yet, each refused as a failure of the engine (questions (v) to (y) of T7a).

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::{ActorKind, Event, EventPayload};
use wayloop_schemas::state::{HoldReason, IssueState, ReconciliationCode, RiskTier};
use wayloop_schemas::value::{ProjectPath, ToolName};

use super::super::super::model::{Gate, GateStanding, Hold};
use super::super::super::rules::Cycle;
use super::super::super::transitions::TransitionId;
use super::super::Input;
use super::branch_changes::{assert_not_decided_yet, changes_at, changes_part, waiting_for_paths};
use super::reports::{at_step, sha};
use super::steps::at_review;
use super::{ISSUE, Ledger, accepted, issue_state, kinds, number, payload, selected};

/// The issue of the lane `docs` of [`beside_the_lane_docs`].
const OTHER: u64 = 13;

/// Gives `ledger` an active sprint with the lanes `core` (`src/`, the issue of the tests) and
/// `docs` (`docs/`, the issue 13), the issue 13 at `build` with its step `pull_request` once
/// completed when `occupied`, so that it occupies its lane. The one realisation of another lane
/// for the tests of `decide` and for the conformance.
pub(crate) fn beside_the_lane_docs(ledger: &mut Ledger, occupied: bool) {
    ledger.state.plan.sprint = Some(
        serde_json::from_value(json!({"id": "S01", "lanes": [
            {"name": "core", "paths": ["src/"], "issues": [ISSUE]},
            {"name": "docs", "paths": ["docs/"], "issues": [OTHER]}]}))
        .unwrap(),
    );
    if occupied {
        let other = ledger.state.issues.entry(number(OTHER)).or_default();
        other.enter(IssueState::Step(IssueStep::Build));
        other.pull_request_step_completed = true;
    }
}

/// [`beside_the_lane_docs`] with a third lane, `site` (`site/`), that the issue 13 occupies too:
/// two other occupied lanes.
pub(crate) fn beside_two_lanes(ledger: &mut Ledger) {
    beside_the_lane_docs(ledger, true);
    let sprint = ledger.state.plan.sprint.as_mut().unwrap();
    sprint.lanes.push(
        serde_json::from_value(json!({"name": "site", "paths": ["site/"], "issues": [OTHER]}))
            .unwrap(),
    );
}

/// A `branch_changes_observed` at the head `c`, with the `external_id` of that head, whose paths
/// are `src/lib.rs` and whose status changes are `changes`.
fn with_status(c: char, changes: &Value) -> Input {
    changes_part(
        &format!("branch:feat:status:{c}"),
        &sha(c),
        (1, 1),
        &["src/lib.rs"],
        changes,
    )
}

/// The change of `SPEC-0007` from `draft` to `approved`, a person transition (AC109).
fn approves_spec_7() -> Value {
    json!([{"artifact": "SPEC-0007", "from": "draft", "to": "approved"}])
}

/// Adds the specification `SPEC-0007` to the plan of `ledger`, in `status`.
fn with_spec_7(ledger: &mut Ledger, status: &str) {
    let item = serde_json::from_value(
        json!({"id": "SPEC-0007", "status": status, "type": "specification"}),
    )
    .unwrap();
    let _before = ledger.state.plan.items.insert("SPEC-0007".to_owned(), item);
}

/// The questions of the `gate_opened` events among `events`, in order, each checked against the
/// `issue_blocked` of the hold `question` that names its gate.
fn questions(events: &[Event<EventPayload>]) -> Vec<Value> {
    let blocked: Vec<Value> = events
        .iter()
        .filter(|e| e.kind.id() == "issue_blocked")
        .map(payload)
        .filter(|p| p["reason"] == "question")
        .collect();
    let opened: Vec<&Event<EventPayload>> = events
        .iter()
        .filter(|e| e.kind.id() == "gate_opened")
        .collect();
    assert_eq!(opened.len(), blocked.len());
    opened
        .iter()
        .zip(&blocked)
        .map(|(event, blocked)| {
            assert_eq!(event.actor.kind, ActorKind::Engine);
            assert_eq!(blocked["gate"], json!(event.hash));
            let opened = payload(event);
            assert_eq!(opened["kind"], "question");
            opened["question"].clone()
        })
        .collect()
}

/// The events of `input`, which the row I53 takes.
fn taken_by_i53(ledger: &mut Ledger, input: &Input) -> Vec<Event<EventPayload>> {
    assert_eq!(selected(ledger, input), [TransitionId::I53]);
    accepted(ledger, input)
}

/// The one question that `events` ask.
fn asked(events: &[Event<EventPayload>]) -> Value {
    let mut all = questions(events);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn ac115_a_changed_path_in_another_occupied_lane_asks_the_question_lane_overlap() {
    // AC115, R85, I53: the issue at `verify` changes `docs/x.md`, a path of the lane `docs` that
    // the issue 13 occupies: the paths are recorded (I50, the row the observation selects), and
    // the issue is held with a question `lane_overlap` that names the path and the lane, with
    // the options `proceed`, `rebuild` and `wait`.
    let mut ledger = at_step(IssueStep::Verify, RiskTier::Substantial, &[]);
    beside_the_lane_docs(&mut ledger, true);
    let input = changes_at("branch:feat:a:1", 'a', &["docs/x.md", "src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I53]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["branch_changes_observed", "gate_opened", "issue_blocked"]
    );
    let question = asked(&events);
    assert_eq!(question["category"], "lane_overlap");
    assert_eq!(question["lane"], "docs");
    assert_eq!(question["paths"], json!(["docs/x.md"]));
    assert_eq!(question["options"], json!(["proceed", "rebuild", "wait"]));
    assert_eq!(question.get("recommendation"), None);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(issue.changed_paths.as_ref().unwrap().paths.len(), 2);
    let (reason, gate) = issue.holds.keys().next().unwrap();
    assert_eq!(*reason, HoldReason::Question);
    let overlap = ledger.state.gates[gate.as_ref().unwrap()]
        .overlap
        .clone()
        .unwrap();
    assert_eq!(overlap.lane, ToolName::new("docs"));
    assert_eq!(overlap.paths, [ProjectPath::new("docs/x.md")]);
}

#[test]
fn ac115_no_question_is_raised_while_no_issue_occupies_the_other_lane() {
    // AC115, R85: with no issue of the lane `docs` in a state from `claim` to `merge`, the same
    // paths are recorded by I50 and no question is raised.
    let mut ledger = at_step(IssueStep::Verify, RiskTier::Substantial, &[]);
    beside_the_lane_docs(&mut ledger, false);
    let input = changes_at("branch:feat:a:1", 'a', &["docs/x.md", "src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I50]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
}

#[test]
fn r85_a_pair_of_lane_and_path_accepted_for_the_issue_is_not_asked_again() {
    // R85, AC119 (its clause of `proceed`): the paths of a lane that an approver accepted with
    // `proceed` are in `accepted_overlaps`, and R85 does not ask again for them; another path of
    // that lane is asked alone.
    let mut ledger = at_step(IssueStep::Verify, RiskTier::Substantial, &[]);
    beside_the_lane_docs(&mut ledger, true);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let _new = issue
        .accepted_overlaps
        .insert((ToolName::new("docs"), ProjectPath::new("docs/x.md")));
    let accepted_path = changes_at("branch:feat:a:1", 'a', &["docs/x.md"]);
    assert_eq!(selected(&ledger, &accepted_path), [TransitionId::I50]);
    let other = changes_at("branch:feat:b:1", 'b', &["docs/x.md", "docs/y.md"]);
    assert_eq!(selected(&ledger, &other), [TransitionId::I53]);
    let events = accepted(&mut ledger, &other);
    assert_eq!(asked(&events)["paths"], json!(["docs/y.md"]));
}

#[test]
fn r85_the_options_of_the_question_follow_the_state_the_issue_is_in() {
    // R85, G4 (#359): before `build` the question offers `proceed` and `wait`, never `rebuild`,
    // which would move the issue forward.
    let mut ledger = at_step(IssueStep::Checklist, RiskTier::Substantial, &[]);
    beside_the_lane_docs(&mut ledger, true);
    let events = accepted(
        &mut ledger,
        &changes_at("branch:feat:a:1", 'a', &["docs/x.md"]),
    );
    assert_eq!(asked(&events)["options"], json!(["proceed", "wait"]));
}

#[test]
fn ac1_i53_applies_i43_then_asks_at_the_state_the_issue_reaches() {
    // I53 with I43: at `review`, the paths of a head other than `verified_head` return the
    // issue to `verify` (the row the observation selects without the conflict), then the
    // question is asked there, held at `verify`.
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    beside_the_lane_docs(&mut ledger, true);
    let input = changes_at("branch:feat:b:1", 'b', &["docs/x.md"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I53]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["branch_changes_observed", "gate_opened", "issue_blocked"]
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(issue.verified_head, None);
}

#[test]
fn ac1_i53_applies_i48_then_asks_at_pull_request() {
    // I53 with I48: the paths at `verified_head` of the tier `small` skip `review`, with the
    // events of I48 other than its observed event, then the question is asked at
    // `pull_request`.
    let mut ledger = waiting_for_paths(RiskTier::Small);
    beside_the_lane_docs(&mut ledger, true);
    let input = changes_at("branch:feat:a:1", 'a', &["docs/x.md"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I53]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "branch_changes_observed",
            "step_completed",
            "gate_opened",
            "issue_blocked"
        ]
    );
    assert_eq!(
        asked(&events)["options"],
        json!(["proceed", "rebuild", "wait"])
    );
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::PullRequest)
    );
}

#[test]
fn ac109_a_status_change_that_no_approval_allows_holds_the_issue() {
    // AC109, R79, I53: at `review`, the paths at `verified_head` carry `SPEC-0007` from `draft`
    // to `approved`, a person transition, with no gate of the specification pending: the paths
    // are recorded, `reconciliation_required` with `status_change_unapproved` names
    // `SPEC-0007`, and the issue is held with `reconciliation_required`.
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    let events = taken_by_i53(&mut ledger, &with_status('a', &approves_spec_7()));
    assert_eq!(
        kinds(&events),
        [
            "branch_changes_observed",
            "reconciliation_required",
            "issue_blocked"
        ]
    );
    let required = payload(&events[1]);
    assert_eq!(required["subject"], "SPEC-0007");
    assert_eq!(required["code"], "status_change_unapproved");
    assert_eq!(events[1].actor.kind, ActorKind::Engine);
    assert_eq!(payload(&events[2])["reason"], "reconciliation_required");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Review));
    assert!(issue.changed_paths.is_some());
    assert_eq!(
        issue.holds[&(HoldReason::ReconciliationRequired, None)],
        Hold {
            code: Some(ReconciliationCode::StatusChangeUnapproved)
        }
    );
}

#[test]
fn ac109_a_status_that_the_ledger_records_and_an_engine_transition_add_no_hold() {
    // AC109, R79: a status that the ledger already records for the artifact, given by an
    // approval, adds no hold; an engine transition of SPEC-0001, such as a task to
    // `implementing`, is not compared.
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    let held = with_status('a', &approves_spec_7());
    assert_eq!(selected(&ledger, &held), [TransitionId::I53]);
    // The gate of the specification approved by a recorded approver: the ledger records the
    // status with `artifact_status_changed`.
    let opened = ledger.push(
        "gate_opened",
        None,
        None,
        None,
        &json!({"kind": "specification", "subject": "SPEC-0007"}),
    );
    for (kind, body) in [
        (
            "approval_recorded",
            json!({"approves": "gate", "gate": opened.hash, "decision": "approve",
                "by": "@maintainer"}),
        ),
        (
            "gate_resolved",
            json!({"gate": opened.hash, "resolution": "approved", "by": "@maintainer"}),
        ),
        (
            "artifact_status_changed",
            json!({"artifact": "SPEC-0007", "from": "draft", "to": "approved",
                "by": "@maintainer"}),
        ),
    ] {
        ledger.push(kind, None, None, None, &body);
    }
    let recorded = with_status('a', &approves_spec_7());
    assert_eq!(selected(&ledger, &recorded), [TransitionId::I50]);
    let engine = json!([{"artifact": "TASK-0002", "from": "approved", "to": "implementing"}]);
    let input = with_status('a', &engine);
    assert_eq!(selected(&ledger, &input), [TransitionId::I50]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
}

#[test]
fn r79_each_unapproved_status_change_is_named_by_its_own_reconciliation() {
    // R79: every status change that no approval allows is named, one `reconciliation_required`
    // for each artifact, in the order of the observation, and the hold is entered once.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    let changes = json!([
        {"artifact": "SPEC-0003", "from": "approved", "to": "superseded"},
        {"artifact": "SPEC-0007", "from": "draft", "to": "approved"}]);
    let events = accepted(&mut ledger, &with_status('a', &changes));
    assert_eq!(
        kinds(&events),
        [
            "branch_changes_observed",
            "reconciliation_required",
            "reconciliation_required",
            "issue_blocked"
        ]
    );
    assert_eq!(payload(&events[1])["subject"], "SPEC-0003");
    assert_eq!(payload(&events[2])["subject"], "SPEC-0007");
}

#[test]
fn aa_a_later_head_with_the_same_unapproved_change_names_it_and_enters_no_hold() {
    // R79 ((aa) of T7a; #515, decided by the maintainer on 2026-12-28): the issue is already
    // held for the unapproved change and a later head still carries it: the change is named
    // again by `reconciliation_required`, with no new `issue_blocked` and no `hold_removed`,
    // and the hold stays with its code.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    accepted(&mut ledger, &with_status('a', &approves_spec_7()));
    let before = ledger.state.issues[&number(ISSUE)].holds.clone();
    let events = accepted(&mut ledger, &with_status('b', &approves_spec_7()));
    assert_eq!(
        kinds(&events),
        ["branch_changes_observed", "reconciliation_required"]
    );
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds, before);
    assert_eq!(before.len(), 1);
}

#[test]
fn r79_r85_a_later_head_removes_the_status_hold_while_the_overlap_is_asked() {
    // I53, R79, R31: the head carries no status change any longer, so the row the observation
    // selects (I50) removes the hold of the unapproved status change, with `hold_removed` after
    // the events of the question; the question holds the issue, so no `issue_unblocked`.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    accepted(&mut ledger, &with_status('a', &approves_spec_7()));
    beside_the_lane_docs(&mut ledger, true);
    let input = changes_at("branch:feat:b:1", 'b', &["docs/x.md"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I53]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "branch_changes_observed",
            "gate_opened",
            "issue_blocked",
            "hold_removed"
        ]
    );
    assert_eq!(payload(&events[3])["reason"], "reconciliation_required");
    assert_eq!(payload(&events[3])["issue_state"], "build");
    let holds = &ledger.state.issues[&number(ISSUE)].holds;
    assert_eq!(
        holds.keys().map(|(reason, _)| *reason).collect::<Vec<_>>(),
        [HoldReason::Question]
    );
}

#[test]
fn x_a_specification_approved_while_a_specification_gate_is_pending_is_not_decided_yet() {
    // AC109, R79 (Q49): a specification changed to `approved` while its gate of kind
    // `specification` is pending adds no hold. The state keeps no subject of a gate, so whether
    // the pending gate is the gate of that specification is not known (question (x) of T7a):
    // the observation is refused as a failure of the engine, never held nor passed by a guess.
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    let gate =
        wayloop_schemas::hash::GateRef::new(wayloop_schemas::hash::Sha256::from_digest(&[5; 32]));
    let _before = ledger.state.gates.insert(
        gate,
        Gate {
            kind: wayloop_schemas::state::GateKind::Specification,
            issue: None,
            question: None,
            standing: GateStanding::Pending,
            overlap: None,
        },
    );
    assert_not_decided_yet(&ledger, &with_status('a', &approves_spec_7()), "(x) of T7a");
}

#[test]
fn x_a_status_change_of_an_artifact_the_plan_does_not_hold_is_not_decided_yet() {
    // R79: the plan holds neither the type nor the recorded status of `SPEC-0007`, so its
    // change cannot be compared with the ledger (question (x) of T7a).
    let ledger = at_review(RiskTier::Substantial, &[]);
    assert_not_decided_yet(&ledger, &with_status('a', &approves_spec_7()), "(x) of T7a");
}

#[test]
fn v_an_observation_that_r79_and_r85_both_hold_enters_both_holds_each_with_its_event() {
    // I53, both facts ((v) of T7a; #515, decided by the maintainer on 2026-12-28): both holds
    // are entered, each with its reason, and `issue_blocked` is recorded for each hold entered:
    // the reconciliation first, then the question with its gate.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    beside_the_lane_docs(&mut ledger, true);
    let input = changes_part(
        "branch:feat:a:1",
        &sha('a'),
        (1, 1),
        &["docs/x.md"],
        &approves_spec_7(),
    );
    assert_eq!(selected(&ledger, &input), [TransitionId::I53]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "branch_changes_observed",
            "reconciliation_required",
            "gate_opened",
            "issue_blocked",
            "issue_blocked"
        ]
    );
    let first = payload(&events[3]);
    assert_eq!(first["reason"], "reconciliation_required");
    assert_eq!(first.get("gate"), None);
    assert_eq!(asked(&events)["lane"], "docs");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.holds.len(), 2);
    assert_eq!(
        issue.holds[&(HoldReason::ReconciliationRequired, None)],
        Hold {
            code: Some(ReconciliationCode::StatusChangeUnapproved)
        }
    );
}

#[test]
fn w_changed_paths_that_overlap_two_occupied_lanes_ask_one_question_for_each_lane() {
    // R85 ((w) of T7a; #515, decided by the maintainer on 2026-12-28): one question
    // `lane_overlap` for each occupied lane that the paths overlap, in the order of the lanes,
    // each with its gate and its `issue_blocked`, so that each lane is answered on its own.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    beside_two_lanes(&mut ledger);
    let input = changes_at("branch:feat:a:1", 'a', &["docs/x.md", "site/index.html"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I53]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "branch_changes_observed",
            "gate_opened",
            "gate_opened",
            "issue_blocked",
            "issue_blocked"
        ]
    );
    let all = questions(&events);
    assert_eq!(all[0]["lane"], "docs");
    assert_eq!(all[0]["paths"], json!(["docs/x.md"]));
    assert_eq!(all[1]["lane"], "site");
    assert_eq!(all[1]["paths"], json!(["site/index.html"]));
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds.len(), 2);
}

#[test]
fn y_a_status_change_beside_a_reconciliation_of_another_code_is_named_without_a_second_hold() {
    // R79 ((y) of T7a; #515, decided by the maintainer on 2026-12-28): the issue is already
    // held with `reconciliation_required` of another code: the unapproved change is named by
    // its `reconciliation_required`, no second hold is entered and the code of the hold held
    // is not replaced, so that only a person removes it.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    with_spec_7(&mut ledger, "draft");
    let held = Hold {
        code: Some(ReconciliationCode::ObservationInconsistent),
    };
    // The hold of R32, as its events record it: `reconciliation_required` with its code, then
    // `issue_blocked`.
    for (kind, body) in [
        (
            "reconciliation_required",
            json!({"code": "observation_inconsistent"}),
        ),
        (
            "issue_blocked",
            json!({"reason": "reconciliation_required"}),
        ),
    ] {
        ledger.push(kind, Some(ISSUE), None, None, &body);
    }
    let key = (HoldReason::ReconciliationRequired, None);
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds[&key], held);
    let events = taken_by_i53(&mut ledger, &with_status('a', &approves_spec_7()));
    assert_eq!(
        kinds(&events),
        ["branch_changes_observed", "reconciliation_required"]
    );
    assert_eq!(payload(&events[1])["subject"], "SPEC-0007");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.holds.len(), 1);
    assert_eq!(issue.holds[&key], held);
    // A later head without the change removes nothing: the hold is not of the code of R79.
    let later = changes_at("branch:feat:b:1", 'b', &["src/lib.rs"]);
    let events = accepted(&mut ledger, &later);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds[&key], held);
}

#[test]
fn bb_an_overlap_already_asked_for_the_same_lane_and_paths_is_not_asked_again() {
    // R85 ((bb) of T7a; #515, decided by the maintainer on 2026-12-28): while a question
    // `lane_overlap` of the issue is pending for a lane and its paths, a later head with the
    // same overlap asks no second question (I50 records its paths); a head whose paths in that
    // lane differ asks a new one.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    beside_the_lane_docs(&mut ledger, true);
    accepted(
        &mut ledger,
        &changes_at("branch:feat:a:1", 'a', &["docs/x.md"]),
    );
    let same = changes_at("branch:feat:b:1", 'b', &["docs/x.md", "src/lib.rs"]);
    assert_eq!(selected(&ledger, &same), [TransitionId::I50]);
    let events = accepted(&mut ledger, &same);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds.len(), 1);
    let other = changes_at("branch:feat:c:1", 'c', &["docs/x.md", "docs/y.md"]);
    assert_eq!(selected(&ledger, &other), [TransitionId::I53]);
    let events = accepted(&mut ledger, &other);
    assert_eq!(asked(&events)["paths"], json!(["docs/x.md", "docs/y.md"]));
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds.len(), 2);
}

#[test]
fn ac119_the_question_of_an_issue_with_a_pull_request_never_offers_wait() {
    // R85, G4, AC119 (the options its answers choose among): `wait` is offered only while the
    // issue has no pull request. With one recorded, the question offers `proceed` and `rebuild`
    // at `build` or a later state, and `proceed` alone before `build`.
    for (step, options) in [
        (IssueStep::Verify, json!(["proceed", "rebuild"])),
        (IssueStep::Checklist, json!(["proceed"])),
    ] {
        let mut ledger = at_step(step, RiskTier::Substantial, &[]);
        super::pull_request::pull_request_at(&mut ledger, &['a']);
        beside_the_lane_docs(&mut ledger, true);
        let events = accepted(
            &mut ledger,
            &changes_at("branch:feat:a:1", 'a', &["docs/x.md"]),
        );
        assert_eq!(asked(&events)["options"], options, "{step:?}");
    }
}

#[test]
fn z_a_waived_lane_overlap_is_not_decided_before_its_resolutions_are_built() {
    // R62, G7 (#514, decided by the maintainer on 2026-12-23): under a profile that waives the
    // question `lane_overlap`, I53 records `gate_waived` and the events of its resolution,
    // `rebuild` at `build` or a later state and `wait` before `build`. The table does not hold
    // those effects yet (question (z) of T7a), and R65 enables no profile that waives the class:
    // the observation is refused as a failure of the engine and records nothing.
    for step in [IssueStep::Checklist, IssueStep::Build] {
        let mut ledger = at_step(step, RiskTier::Substantial, &[]);
        beside_the_lane_docs(&mut ledger, true);
        if let Some(policy) = ledger.state.policy.as_mut() {
            policy.rules.autonomy_profile = wayloop_schemas::state::AutonomyProfile::Delegated;
        }
        let input = changes_at("branch:feat:a:1", 'a', &["docs/x.md"]);
        assert_eq!(selected(&ledger, &input), [TransitionId::I53], "{step:?}");
        assert_not_decided_yet(&ledger, &input, "(z) of T7a");
    }
}
