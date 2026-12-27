//! The tests of `decide` for the observations of the branch of an issue (task T7a, pull request
//! 3c of #515, Tests first): the cases of AC1 for the rows I43, I48 and I50, the tier computed
//! with the paths of the observation (R11, R25) and the skip of `review` that R72 prevents, the
//! removal of the hold of an unapproved status change (R79) and of the question of I46 with
//! `review_left` (R31), the dispatch that I43 closes kept in `cancelled_dispatches` (R75), and
//! the observations that are not decided yet, each refused as a failure of the engine and never
//! decided by a guess: an observation in parts ((l) of T6b; (u) of T7a, answered: the member is
//! built in T7b, #515, decided by the maintainer on 2026-12-27), and one whose
//! status changes or whose lanes the selectors of I53 read (R79, R85).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::{ActorKind, EventPayload};
use wayloop_schemas::state::{HoldReason, IssueState, ReconciliationCode, RiskTier};
use wayloop_schemas::value::ProjectPath;

use super::super::super::model::{ChangedPaths, Hold};
use super::super::super::rules::Cycle;
use super::super::super::transitions::TransitionId;
use super::super::super::view::project_input;
use super::super::Input;
use super::pull_request::{head, observation, pull_request_at};
use super::reports::{at_step, sha};
use super::steps::at_review;
use super::{
    ISSUE, Ledger, accepted, issue_state, kinds, number, payload, refused_report, selected,
};

/// One part of a `branch_changes_observed` of the branch of the issue at the commit `head`: the
/// part `part` of `parts`, with the paths `paths` and the status changes `status_changes`. The
/// one payload of the observation for the tests of `decide` and for the conformance.
pub(crate) fn changes_part(
    id: &str,
    head: &impl serde::Serialize,
    (part, parts): (u64, u64),
    paths: &[&str],
    status_changes: &Value,
) -> Input {
    let payload = serde_json::from_value(json!({"branch": "feat/12-record-a-time-entry",
        "head_sha": head, "part": part, "parts": parts, "paths": paths,
        "status_changes": status_changes}))
    .unwrap();
    observation(
        InputName::BranchChangesObserved,
        id,
        EventPayload::BranchChangesObserved(payload),
    )
}

/// A `branch_changes_observed` of the branch of the issue at the head `c`, in one part, with the
/// paths `paths` and no status change.
pub(crate) fn changes_at(id: &str, c: char, paths: &[&str]) -> Input {
    changes_part(id, &sha(c), (1, 1), paths, &json!([]))
}

/// Holds the issue of the tests with the hold `reason`, with no gate, and the code `code`; the
/// key of the hold.
fn held(
    ledger: &mut Ledger,
    reason: HoldReason,
    code: Option<ReconciliationCode>,
) -> (HoldReason, Option<wayloop_schemas::hash::GateRef>) {
    let key = (reason, None);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let _before = issue.holds.insert(key.clone(), Hold { code });
    key
}

/// Holds the issue of the tests with `reconciliation_required` and the code `code`.
fn held_for_reconciliation(ledger: &mut Ledger, code: ReconciliationCode) {
    let _key = held(ledger, HoldReason::ReconciliationRequired, Some(code));
}

/// An item of the checklist of the phase `phase` and of the kind `kind`, in the state `state`,
/// checked at `build`.
fn item(
    phase: wayloop_schemas::state::CyclePhase,
    kind: wayloop_schemas::state::EvidenceKind,
    state: super::super::super::view::ItemState,
) -> super::super::super::view::ItemView {
    super::super::super::view::ItemView {
        phase,
        kind,
        state,
        checked_by: None,
        checked_at: Some(IssueStep::Build),
    }
}

/// The changed paths of the issue of the tests, as `(head, paths)`.
fn changed_paths(ledger: &Ledger) -> Option<ChangedPaths> {
    ledger.state.issues[&number(ISSUE)].changed_paths.clone()
}

/// The paths `paths` at the head of the commit `c`, as the state holds them.
fn paths_at(ledger: &Ledger, c: char, paths: &[&str]) -> ChangedPaths {
    ChangedPaths {
        head: head(ledger, c),
        paths: paths.iter().map(|p| ProjectPath::new(*p)).collect(),
    }
}

/// The code and the message of the refusal of `input`, which records nothing.
fn refused_alone(ledger: &Ledger, input: &Input) -> (String, String) {
    let decision = super::super::decide(&ledger.state, input, &super::at());
    assert_eq!(decision.events, Vec::new());
    let refusal = serde_json::to_value(&*refused_report(ledger, input)).unwrap();
    let text = |member: &str| refusal["errors"][0][member].as_str().unwrap().to_owned();
    (text("code"), text("message"))
}

/// Asserts that `input` is refused as a failure of the engine whose message holds `cause`, and
/// records nothing.
fn assert_not_decided_yet(ledger: &Ledger, input: &Input, cause: &str) {
    let (code, message) = refused_alone(ledger, input);
    assert_eq!(code, "internal_error");
    assert!(message.contains(cause), "{message}");
}

#[test]
fn ac1_i50_the_changed_paths_of_a_branch_are_recorded_with_their_head() {
    // I50: outside the cases of I43 and I48, the changed paths are recorded with their head and
    // nothing else changes; the observed event is by the actor of the observation.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    let before = ledger.state.issues[&number(ISSUE)].clone();
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs", "src/main.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I50]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    assert_eq!(events[0].actor.kind, ActorKind::Tracker);
    assert_eq!(payload(&events[0])["head_sha"], sha('a'));
    assert_eq!(
        changed_paths(&ledger),
        Some(paths_at(&ledger, 'a', &["src/lib.rs", "src/main.rs"]))
    );
    let after = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(after.state(), before.state());
    assert_eq!(after.holds, before.holds);
    assert_eq!(after.attempt, before.attempt);
    // A later observation replaces the paths and their head.
    let later = changes_at("branch:feat:b:1", 'b', &["docs/index.md"]);
    assert_eq!(selected(&ledger, &later), [TransitionId::I50]);
    accepted(&mut ledger, &later);
    assert_eq!(
        changed_paths(&ledger),
        Some(paths_at(&ledger, 'b', &["docs/index.md"]))
    );
}

#[test]
fn ac1_i50_removes_the_hold_of_an_unapproved_status_change() {
    // I50, R79, R31: a later head that holds no unapproved status change removes the hold
    // `reconciliation_required` of the code `status_change_unapproved`, with `hold_removed` at
    // the state the issue is in and `issue_unblocked` last, when it removed the last hold.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    held_for_reconciliation(&mut ledger, ReconciliationCode::StatusChangeUnapproved);
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I50]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["branch_changes_observed", "hold_removed", "issue_unblocked"]
    );
    let removed = payload(&events[1]);
    assert_eq!(removed["reason"], "reconciliation_required");
    assert_eq!(removed.get("gate"), None);
    assert_eq!(removed["issue_state"], "build");
    assert_eq!(events[1].actor.kind, ActorKind::Engine);
    assert_eq!(payload(&events[2])["resumed_at"], "build");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.holds, BTreeMap::new());
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
}

#[test]
fn r31_i50_records_no_issue_unblocked_while_another_hold_remains() {
    // R31: `issue_unblocked` is recorded only when the input removed the last hold.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    held_for_reconciliation(&mut ledger, ReconciliationCode::StatusChangeUnapproved);
    let stopped = held(&mut ledger, HoldReason::StoppedByPerson, None);
    let events = accepted(
        &mut ledger,
        &changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]),
    );
    assert_eq!(kinds(&events), ["branch_changes_observed", "hold_removed"]);
    let holds = &ledger.state.issues[&number(ISSUE)].holds;
    assert_eq!(holds.keys().collect::<Vec<_>>(), [&stopped]);
}

#[test]
fn r79_i50_keeps_a_hold_of_reconciliation_of_another_code() {
    // R79: only the hold of the code `status_change_unapproved` is removed by a later head; a
    // hold `reconciliation_required` of another code waits for a person.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    held_for_reconciliation(&mut ledger, ReconciliationCode::ObservationInconsistent);
    let before = ledger.state.issues[&number(ISSUE)].holds.clone();
    let events = accepted(
        &mut ledger,
        &changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]),
    );
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds, before);
}

/// The ledger of [`at_review`] with the paths under `docs/` of the tier `tier`.
fn at_review_with_docs(area: RiskTier, docs: RiskTier) -> Ledger {
    let mut ledger = at_review(area, &[]);
    if let Some(policy) = ledger.state.policy.as_mut() {
        policy.rules.path_tiers =
            vec![serde_json::from_value(json!({"pattern": "docs/", "tier": docs})).unwrap()];
    }
    ledger
}

#[test]
fn r25_the_tier_of_an_observation_is_computed_with_its_paths() {
    // R11, R25, I48: the tier is the highest of the tier of the area and of the tiers that
    // `path_tiers` gives the paths of the observation, never those recorded before it.
    let small = |ledger: &Ledger, paths: &[&str]| {
        let input = changes_at("branch:feat:a:1", 'a', paths);
        let issue = &ledger.state.issues[&number(ISSUE)];
        project_input(&ledger.state, &input, issue).tier_small
    };
    let ledger = at_review_with_docs(RiskTier::Small, RiskTier::Substantial);
    assert!(small(&ledger, &["src/lib.rs"]));
    assert!(!small(&ledger, &["docs/index.md", "src/lib.rs"]));
    // The paths recorded at `review` are under `src/`: only those of the observation count.
    let ledger = at_review_with_docs(RiskTier::Substantial, RiskTier::Small);
    assert!(!small(&ledger, &["docs/index.md"]));
    assert!(!small(&ledger, &["src/lib.rs"]));
}

#[test]
fn ac1_i50_at_review_at_the_verified_head_records_the_paths_of_a_tier_that_runs_review() {
    // I48, "otherwise I50": at `review` at `verified_head`, a tier other than `small` keeps the
    // issue at `review` with the changed paths recorded.
    for (area, docs, paths) in [
        (RiskTier::Substantial, RiskTier::Small, "src/lib.rs"),
        (RiskTier::Small, RiskTier::Contract, "docs/index.md"),
    ] {
        let mut ledger = at_review_with_docs(area, docs);
        let input = changes_at("branch:feat:a:2", 'a', &[paths]);
        assert_eq!(selected(&ledger, &input), [TransitionId::I50], "{area:?}");
        let events = accepted(&mut ledger, &input);
        assert_eq!(kinds(&events), ["branch_changes_observed"], "{area:?}");
        assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Review));
        assert_eq!(
            changed_paths(&ledger),
            Some(paths_at(&ledger, 'a', &[paths]))
        );
    }
}

#[test]
fn r72_i50_at_review_while_an_item_only_review_confirms_is_checked_and_not_confirmed() {
    // R11, R25, R72 (section Checklists, Skips: "The skip of `review` (I10, I48) waits on R72"):
    // the tier is `small`, and an item of the kind `requirement` is checked and not confirmed,
    // which only a verifier of `review` can confirm: the paths are recorded by I50 and `review`
    // runs.
    use super::super::super::view::ItemState;
    use wayloop_schemas::state::{CyclePhase, EvidenceKind};
    let mut ledger = at_review(RiskTier::Small, &[]);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.items.push(item(
        CyclePhase::Development,
        EvidenceKind::Requirement,
        ItemState::Checked,
    ));
    let input = changes_at("branch:feat:a:2", 'a', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I50]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Review));
}

#[test]
fn l_an_observation_in_parts_is_not_decided_before_the_state_keeps_its_parts() {
    // (l) of T6b (decided by the maintainer on 2026-12-23): the parts other than the last are
    // kept apart in the state and the last is selected with the paths of every part. The member
    // of the state that keeps them is a change of its contract, built in T7b ((u) of T7a,
    // answered: #515, decided by the maintainer on 2026-12-27): until then no part of an
    // observation in parts is decided, so that no tier reads half the paths
    // of a head; each is refused as a failure of the engine and records nothing.
    let ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    for part in [1, 2] {
        let input = changes_part(
            &format!("branch:feat:a:{part}"),
            &sha('a'),
            (part, 2),
            &["src/lib.rs"],
            &json!([]),
        );
        assert_not_decided_yet(&ledger, &input, "an observation in parts is not decided");
    }
}

#[test]
fn r79_an_observation_with_status_changes_is_not_decided_before_i53() {
    // R79: whether a status change is a person transition that no approval of the ledger allows
    // is read by the selector of I53 (pull request 3d of #515). Until then an observation that
    // carries a status change is refused as a failure of the engine: I50 would remove the hold
    // of an unapproved status change on a head that may hold one.
    let ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    let changes = json!([{"artifact": "SPEC-0003", "from": "draft", "to": "approved"}]);
    let input = changes_part(
        "branch:feat:a:1",
        &sha('a'),
        (1, 1),
        &["src/lib.rs"],
        &changes,
    );
    assert_not_decided_yet(&ledger, &input, "judged by the selector of I53 (R79)");
}

#[test]
fn r85_an_observation_beside_another_occupied_lane_is_not_decided_before_i53() {
    // R85: whether a changed path overlaps a path of another lane that an issue occupies is
    // read by the selector of I53 (pull request 3d of #515). Until then an observation of an
    // issue beside another occupied lane is refused as a failure of the engine; with no other
    // lane occupied, no overlap is possible and the observation is decided.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    ledger.state.plan.sprint = Some(
        serde_json::from_value(json!({"id": "S01", "lanes": [
            {"name": "core", "paths": ["src/"], "issues": [ISSUE]},
            {"name": "docs", "paths": ["docs/"], "issues": [13]}]}))
        .unwrap(),
    );
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]);
    let free = super::super::decide(&ledger.state, &input, &super::at());
    assert!(free.refusal.is_none(), "{:?}", free.refusal);
    // The issue 13 is checked out: it occupies the lane `docs`.
    let holder = ledger.state.issues[&number(ISSUE)]
        .stage
        .checkout()
        .cloned();
    let other = ledger.state.issues.get_mut(&number(13)).unwrap();
    other.enter(IssueState::Step(IssueStep::Build));
    other.stage.set_checkout(holder);
    assert_not_decided_yet(&ledger, &input, "judged by the selector of I53 (R85)");
}

/// The ledger of [`at_review`] with the pull request of the tests recorded at the head `a`, the
/// head that `verify` verified.
fn at_review_with_pull_request(tier: RiskTier) -> Ledger {
    let mut ledger = at_review(tier, &[]);
    pull_request_at(&mut ledger, &['a']);
    ledger
}

/// Asks the question of I46 of the issue at `review`, whose task lost its coverage units; the
/// `gate_opened` of the question.
fn no_unit_question_asked(ledger: &mut Ledger) -> wayloop_schemas::event::Event<EventPayload> {
    ledger.state.plan.units.clear();
    let opened = super::reports::review_dispatched(ledger);
    assert_eq!(opened.kind.id(), "gate_opened");
    opened
}

#[test]
fn ac66_i43_changed_paths_at_another_head_return_review_to_verify() {
    // AC66, I43, R75: at `review` with its dispatch open, the changed paths of a head other than
    // `verified_head` return the issue to `verify` with no attempt counted: the paths recorded
    // with their head, `verified_head` cleared, the dispatch closed and kept in
    // `cancelled_dispatches`.
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    let started = super::reports::review_dispatched(&mut ledger);
    assert_eq!(started.kind.id(), "step_started");
    let before = ledger.state.issues[&number(ISSUE)].clone();
    let dispatch = before.stage.dispatch().unwrap().at.clone();
    let input = changes_at("branch:feat:b:1", 'b', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I43]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    assert_eq!(events[0].actor.kind, ActorKind::Tracker);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(issue.verified_head, None);
    assert_eq!(issue.attempt, before.attempt);
    assert!(issue.stage.dispatch().is_none());
    assert!(issue.cancelled_dispatches.contains_key(&dispatch));
    assert_eq!(
        changed_paths(&ledger),
        Some(paths_at(&ledger, 'b', &["src/lib.rs"]))
    );
}

#[test]
fn later_passes_i43_sets_the_items_of_verify_back_to_checked_and_reopens_those_of_review() {
    // Section Checklists, Later passes: on a return to `verify` without an attempt (I43), the
    // items that `verify` confirms are back to `checked` and the items of `review` are open,
    // so that the next passing `verify` and the next tally confirm them at the new head.
    use super::super::super::view::ItemState;
    use wayloop_schemas::state::{CyclePhase, EvidenceKind};
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.items = vec![
        item(
            CyclePhase::Development,
            EvidenceKind::Test,
            ItemState::Confirmed,
        ),
        item(
            CyclePhase::Review,
            EvidenceKind::Requirement,
            ItemState::Confirmed,
        ),
    ];
    accepted(
        &mut ledger,
        &changes_at("branch:feat:b:1", 'b', &["src/lib.rs"]),
    );
    let states: Vec<ItemState> = ledger.state.issues[&number(ISSUE)]
        .items
        .iter()
        .map(|i| i.state)
        .collect();
    assert_eq!(states, [ItemState::Checked, ItemState::Open]);
}

#[test]
fn ac1_i43_a_synchronisation_at_another_head_returns_review_to_verify() {
    // I43, R37: at `review`, a `pull_request_synchronized` at a head other than `verified_head`
    // records the head, clears `head_pending` and returns the issue to `verify`; the changed
    // paths recorded stay those of the head they were observed at.
    let mut ledger = at_review_with_pull_request(RiskTier::Substantial);
    let paths = changed_paths(&ledger);
    let input = super::pull_request::synchronized("pull_request:31:sync:b", 'b', 'a');
    assert_eq!(selected(&ledger, &input), [TransitionId::I43]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["pull_request_synchronized"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(issue.verified_head, None);
    let pr = issue.pull_request.as_ref().unwrap();
    assert_eq!(pr.head, head(&ledger, 'b'));
    assert!(!pr.head_pending);
    assert_eq!(changed_paths(&ledger), paths);
}

#[test]
fn ac1_i43_withdraws_the_question_of_i46_with_review_left() {
    // I43, R31, G5: any move out of `review` withdraws the pending question of I46 with
    // `gate_withdrawn` (`review_left`), its hold removed with `hold_removed` at `verify`, the
    // final state of the input, and `issue_unblocked` last.
    for by_changes in [true, false] {
        let mut ledger = at_review_with_pull_request(RiskTier::Substantial);
        let opened = no_unit_question_asked(&mut ledger);
        let gate = json!(opened.hash);
        let input = if by_changes {
            changes_at("branch:feat:b:1", 'b', &["src/lib.rs"])
        } else {
            super::pull_request::synchronized("pull_request:31:sync:b", 'b', 'a')
        };
        assert_eq!(selected(&ledger, &input), [TransitionId::I43]);
        let events = accepted(&mut ledger, &input);
        assert_eq!(
            kinds(&events),
            [
                input.name.id(),
                "gate_withdrawn",
                "hold_removed",
                "issue_unblocked"
            ]
        );
        let withdrawn = payload(&events[1]);
        assert_eq!(withdrawn["reason"], "review_left");
        assert_eq!(withdrawn["gate"], gate);
        assert_eq!(events[1].actor.kind, ActorKind::Engine);
        let removed = payload(&events[2]);
        assert_eq!(removed["reason"], "question");
        assert_eq!(removed["gate"], gate);
        assert_eq!(removed["issue_state"], "verify");
        assert_eq!(payload(&events[3])["resumed_at"], "verify");
        let issue = &ledger.state.issues[&number(ISSUE)];
        assert_eq!(issue.holds, BTreeMap::new());
        assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
        assert!(!ledger.state.gate_pending(number(ISSUE)));
    }
}

#[test]
fn r79_i43_removes_the_hold_of_a_status_change_for_changed_paths_only() {
    // I43, R79: the changed paths of a later head remove the hold of an unapproved status
    // change; a `pull_request_synchronized` carries no status change and keeps it.
    let mut ledger = at_review_with_pull_request(RiskTier::Substantial);
    held_for_reconciliation(&mut ledger, ReconciliationCode::StatusChangeUnapproved);
    let mut synchronised = ledger.clone();
    let events = accepted(
        &mut ledger,
        &changes_at("branch:feat:b:1", 'b', &["src/lib.rs"]),
    );
    assert_eq!(
        kinds(&events),
        ["branch_changes_observed", "hold_removed", "issue_unblocked"]
    );
    assert_eq!(payload(&events[1])["reason"], "reconciliation_required");
    assert_eq!(payload(&events[1])["issue_state"], "verify");
    assert_eq!(payload(&events[2])["resumed_at"], "verify");
    assert_eq!(ledger.state.issues[&number(ISSUE)].holds, BTreeMap::new());
    let sync = super::pull_request::synchronized("pull_request:31:sync:b", 'b', 'a');
    let events = accepted(&mut synchronised, &sync);
    assert_eq!(kinds(&events), ["pull_request_synchronized"]);
    let issue = &synchronised.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
    assert!(
        issue
            .holds
            .contains_key(&(HoldReason::ReconciliationRequired, None))
    );
}

#[test]
fn ac85_i43_moves_an_issue_held_with_pull_request_closed_and_keeps_its_hold() {
    // AC85 (its first clause, R30): I43 applies to a held issue; an issue at `review` held with
    // `pull_request_closed` moves to `verify` and stays held, with no `hold_removed`. The
    // reopening that follows is I26.
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    let closed = held(&mut ledger, HoldReason::PullRequestClosed, None);
    let input = changes_at("branch:feat:b:1", 'b', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I43]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(issue.holds.keys().collect::<Vec<_>>(), [&closed]);
}

/// The events of I48 when it removes the last hold, a hold of an unapproved status change.
const SKIP_AND_UNBLOCK: [&str; 4] = [
    "branch_changes_observed",
    "step_completed",
    "hold_removed",
    "issue_unblocked",
];

/// The ledger of [`at_review`] of the tier `tier` while the changed paths at `verified_head`,
/// the head `a`, are not recorded yet: the state in which `review` waits for them (I3, Q17).
pub(crate) fn waiting_for_paths(tier: RiskTier) -> Ledger {
    let mut ledger = at_review(tier, &[]);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.changed_paths = None;
    ledger
}

#[test]
fn ac67_i48_the_paths_of_a_small_tier_at_the_verified_head_skip_review() {
    // AC67 (its second clause), I48, R11, R25, Q17: at `review` with no dispatch, the changed
    // paths at `verified_head`
    // give the tier `small`: the paths are recorded, the skip of `review` is recorded by the
    // engine as `step_completed` (`review`, `completed`, `skipped` `[review]`), and the issue
    // moves to `pull_request` with `pull_request_pass_completed` cleared.
    let mut ledger = waiting_for_paths(RiskTier::Small);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.pull_request_pass_completed = true;
    let attempt = issue.attempt;
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I48]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["branch_changes_observed", "step_completed"]
    );
    assert_eq!(events[0].actor.kind, ActorKind::Tracker);
    assert_eq!(events[1].actor.kind, ActorKind::Engine);
    assert_eq!(
        payload(&events[1]),
        json!({"step": "review", "outcome": "completed", "skipped": ["review"]})
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(!issue.pull_request_pass_completed);
    assert_eq!(issue.attempt, attempt);
    assert_eq!(issue.verified_head, Some(head(&ledger, 'a')));
    assert_eq!(
        changed_paths(&ledger),
        Some(paths_at(&ledger, 'a', &["src/lib.rs"]))
    );
}

#[test]
fn ac1_i48_withdraws_the_question_of_i46_with_review_left() {
    // I48, R31, G5: the skip of `review` is a move out of `review`, which withdraws the pending
    // question of I46 with `review_left`; its hold is removed at `pull_request`, the final
    // state, and `issue_unblocked` is last. The question is asked with the paths at
    // `verified_head` recorded (its guard `head_not_observed`); a later observation at that
    // head, of the tier `small`, skips `review`.
    let mut ledger = at_review(RiskTier::Small, &[]);
    let opened = no_unit_question_asked(&mut ledger);
    let gate = json!(opened.hash);
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I48]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "branch_changes_observed",
            "step_completed",
            "gate_withdrawn",
            "hold_removed",
            "issue_unblocked"
        ]
    );
    assert_eq!(payload(&events[2])["reason"], "review_left");
    assert_eq!(payload(&events[2])["gate"], gate);
    let removed = payload(&events[3]);
    assert_eq!(removed["reason"], "question");
    assert_eq!(removed["gate"], gate);
    assert_eq!(removed["issue_state"], "pull_request");
    assert_eq!(payload(&events[4])["resumed_at"], "pull_request");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.holds, BTreeMap::new());
    assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
}

#[test]
fn r79_i48_removes_the_hold_of_an_unapproved_status_change() {
    // I48, R79: the hold of an unapproved status change is removed as in I50, at the final
    // state `pull_request`.
    let mut ledger = waiting_for_paths(RiskTier::Small);
    held_for_reconciliation(&mut ledger, ReconciliationCode::StatusChangeUnapproved);
    let events = accepted(
        &mut ledger,
        &changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]),
    );
    assert_eq!(kinds(&events), SKIP_AND_UNBLOCK);
    assert_eq!(payload(&events[2])["reason"], "reconciliation_required");
    assert_eq!(payload(&events[2])["issue_state"], "pull_request");
    assert_eq!(payload(&events[3])["resumed_at"], "pull_request");
}

#[test]
fn ac1_i50_takes_the_paths_at_the_verified_head_while_review_is_dispatched() {
    // I48 needs no dispatch: while a dispatch of `review` is open, the paths at `verified_head`
    // are recorded by I50 and the dispatch stays open.
    let mut ledger = at_review(RiskTier::Small, &[]);
    let started = super::reports::review_dispatched(&mut ledger);
    assert_eq!(started.kind.id(), "step_started");
    let input = changes_at("branch:feat:a:2", 'a', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I50]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Review));
    assert!(issue.stage.dispatch().is_some());
}

#[test]
fn i48_under_moved_after_verify_ends_at_verify_by_the_shared_move_of_i39() {
    // I48, "then the shared move of I39" (section The functions of the core): the pull request
    // moved after `verify` (`verified_head` `a` in `heads`, the recorded head `b`), so the issue
    // that I48 moves to `pull_request` is returned to `verify` by the shared step of `apply`,
    // with no event beyond those of I48; a hold removed names `verify`, the final state (R31).
    let mut ledger = waiting_for_paths(RiskTier::Small);
    held_for_reconciliation(&mut ledger, ReconciliationCode::StatusChangeUnapproved);
    pull_request_at(&mut ledger, &['a', 'b']);
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I48]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), SKIP_AND_UNBLOCK);
    assert_eq!(payload(&events[2])["issue_state"], "verify");
    assert_eq!(payload(&events[3])["resumed_at"], "verify");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(issue.verified_head, None);
    assert_eq!(issue.holds, BTreeMap::new());
}

#[test]
fn ac67_the_paths_of_a_substantial_tier_at_the_verified_head_keep_review_to_run() {
    // AC67 (its third clause), R25: `review` waits for the changed paths at `verified_head`;
    // paths that give the tier `substantial` are recorded by I50, the issue stays at `review`,
    // and the step `review` can run: its `step_requested`, which `head_not_observed` refused
    // without the paths, is accepted. The proposal `run_step` itself is computed by
    // `next_steps` (T8), which reads the same guard.
    let mut ledger = waiting_for_paths(RiskTier::Substantial);
    assert_eq!(changed_paths(&ledger), None);
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I50]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["branch_changes_observed"]);
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Review));
    let started = super::reports::review_dispatched(&mut ledger);
    assert_eq!(started.kind.id(), "step_started");
    assert_eq!(payload(&started)["step"], "review");
}

#[test]
fn i0_a_recorded_observation_not_decided_yet_records_nothing() {
    // I0, R33: an observation whose `external_id` is recorded decides nothing and reads no
    // payload, so it is never refused as not decided yet: a redelivery that arrives once
    // another lane is occupied (R85) records nothing, as any redelivery.
    let mut ledger = at_step(IssueStep::Build, RiskTier::Substantial, &[]);
    let input = changes_at("branch:feat:a:1", 'a', &["src/lib.rs"]);
    accepted(&mut ledger, &input);
    ledger.state.plan.sprint = Some(
        serde_json::from_value(json!({"id": "S01", "lanes": [
            {"name": "core", "paths": ["src/"], "issues": [ISSUE]},
            {"name": "docs", "paths": ["docs/"], "issues": [13]}]}))
        .unwrap(),
    );
    let holder = ledger.state.issues[&number(ISSUE)]
        .stage
        .checkout()
        .cloned();
    let other = ledger.state.issues.get_mut(&number(13)).unwrap();
    other.enter(IssueState::Step(IssueStep::Build));
    other.stage.set_checkout(holder);
    assert_eq!(selected(&ledger, &input), [TransitionId::I0]);
    assert_eq!(accepted(&mut ledger, &input), Vec::new());
}
