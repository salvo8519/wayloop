//! The tests of `decide` for the reopening of a closed pull request (task T7a, the row I26, moved
//! to T7a by the maintainer on 2026-12-24; Tests first): the cases of AC1 for I26 at the head it
//! was closed at and at a new head, the rows it chains (the row of a moved head, the move of R49,
//! the row of the checks), AC84 (its clauses of a reopen), AC85 (its clauses of a reopen: the
//! issue stays where I43 or I9 left it; a reopen at a new head at `merge` decided by I39), and a
//! reopen that I26 does not take, held for reconciliation under R32, which T7b builds.

use std::collections::BTreeMap;

use serde_json::json;
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::{ActorKind, EventPayload};
use wayloop_schemas::state::{AutonomyProfile, HoldReason, IssueState, RiskTier};

use super::super::super::model::MergeGate;
use super::super::super::selection::Outcome;
use super::super::super::transitions::TransitionId;
use super::super::decide;
use super::branch_changes::{
    at_review_with_pull_request, changes_at, held, no_unit_question_asked,
};
use super::merge_checks::{awaiting_checks, green, under};
use super::pull_request::{
    GateAt, closed_at, conclusions, head, merge_gate_at, pull_request_at, reopened_at, reopened_of,
    verified_at, with_pull_request,
};
use super::{
    ISSUE, Ledger, accepted, at, issue_state, kinds, number, payload, recorded_observation,
    refused_as_an_internal_error, selected, taken_by,
};

/// The issue of the tests.
fn issue(ledger: &Ledger) -> &super::super::super::model::Issue {
    &ledger.state.issues[&number(ISSUE)]
}

/// Closes the pull request of the tests at the head `c` through `decide` (I25).
fn closed(ledger: &mut Ledger, c: char) {
    let events = taken_by(ledger, &closed_at("closed", c), TransitionId::I25);
    assert_eq!(events[0].kind.id(), "pull_request_closed");
}

/// The ledger at `merge` with every required check `success` at the head `1`, `verify` passed
/// there and the merge gate opened (I16), under `profile`.
fn at_merge_green(profile: AutonomyProfile) -> Ledger {
    let mut ledger = awaiting_checks();
    under(&mut ledger, profile);
    let _run = accepted(&mut ledger, &green("run:1"));
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Merge));
    ledger
}

#[test]
fn ac84_i26_at_pull_request_restores_the_pull_request_as_it_was_closed() {
    // AC84, I26: at `pull_request`, held with `pull_request_closed` after its step completed, the
    // reopen at the head of the close restores the pull request with its head, `heads`, `checks`,
    // `seen_checks` and `head_pending`, keeps `pull_request_pass_completed`, removes the hold and
    // `closed_pull_request`; the checks recorded decide nothing yet (I51, chained with no event).
    let mut ledger = awaiting_checks();
    let before = issue(&ledger).clone();
    closed(&mut ledger, '1');
    let input = reopened_at("reopened", '1');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        ["pull_request_reopened", "hold_removed", "issue_unblocked"]
    );
    assert_eq!(events[0].actor.kind, ActorKind::Tracker);
    assert_eq!(payload(&events[1])["reason"], "pull_request_closed");
    assert_eq!(payload(&events[1])["issue_state"], "pull_request");
    assert_eq!(payload(&events[2])["resumed_at"], "pull_request");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert_eq!(i.pull_request, before.pull_request);
    assert_eq!(i.checks, before.checks);
    assert!(i.pull_request_pass_completed);
    assert!(i.closed_pull_request.is_none());
    assert_eq!(i.holds, BTreeMap::new());
}

#[test]
fn ac84_i26_at_merge_returns_to_pull_request_and_decides_the_restored_checks() {
    // AC84, I26 then I16 or I17: at `merge` with every required check `success` at
    // `verified_head` when the pull request was closed (I25 withdrew the gate), the reopen at the
    // same head returns the issue to `pull_request`, where the restored checks select I16 (the
    // gate opened again) under `supervised`, or I17 (the gate waived) under `delegated`; the
    // `command` items of `review` are checked and confirmed again without being defined again.
    for (profile, gate, row) in [
        (
            AutonomyProfile::Supervised,
            "gate_opened",
            TransitionId::I16,
        ),
        (AutonomyProfile::Delegated, "gate_waived", TransitionId::I17),
    ] {
        let mut ledger = at_merge_green(profile);
        closed(&mut ledger, '1');
        let input = reopened_at("reopened", '1');
        let events = taken_by(&mut ledger, &input, TransitionId::I26);
        assert_eq!(
            kinds(&events),
            [
                "pull_request_reopened",
                "checklist_item_checked",
                "checklist_item_checked",
                "checklist_item_confirmed",
                "checklist_item_confirmed",
                gate,
                "hold_removed",
                "issue_unblocked"
            ],
            "{row:?}"
        );
        assert_eq!(payload(&events[6])["issue_state"], "merge", "{row:?}");
        assert_eq!(payload(&events[7])["resumed_at"], "merge", "{row:?}");
        let i = issue(&ledger);
        assert_eq!(i.state(), IssueState::Step(IssueStep::Merge), "{row:?}");
        let waived = row == TransitionId::I17;
        assert_eq!(i.merge_gate == MergeGate::Waived, waived, "{row:?}");
    }
}

#[test]
fn ac85_i26_at_a_new_head_at_merge_is_decided_by_i39() {
    // AC85 (its clause of a reopen at H2), I26 then I39: at `merge` with every required check
    // `success` at H1 = `verified_head`, the pull request closed, H2 pushed and the pull request
    // reopened at H2: H2 recorded, the issue at `verify` by I39 with `verified_head` cleared, no
    // merge gate opened, and `issue_unblocked` last with `resumed_at` `verify`.
    let mut ledger = at_merge_green(AutonomyProfile::Supervised);
    closed(&mut ledger, '1');
    let input = reopened_at("reopened", '2');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        ["pull_request_reopened", "hold_removed", "issue_unblocked"]
    );
    assert_eq!(payload(&events[1])["issue_state"], "verify");
    assert_eq!(payload(&events[2])["resumed_at"], "verify");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.verified_head, None);
    assert_eq!(i.merge_gate, MergeGate::None);
    let pr = i.pull_request.as_ref().unwrap();
    assert_eq!(pr.head, head(&ledger, '2'));
    assert!(pr.heads.contains(head(&ledger, '1')));
}

#[test]
fn i26_at_merge_a_reopen_at_a_new_head_withdraws_a_merge_gate_kept_by_the_state() {
    // I26 then I39 at `merge`: the gate that the state keeps opened at the reopen (a state that
    // I25 never leaves, built by hand) is withdrawn by the row of the moved head with
    // `head_changed`, after `pull_request_reopened` and before the holds.
    let mut ledger = with_pull_request(IssueStep::Merge, &['1']);
    verified_at(&mut ledger, '1');
    super::pull_request::close_pull_request(&mut ledger);
    merge_gate_at(&mut ledger.state, GateAt::Pending);
    let input = reopened_at("reopened", '2');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_reopened",
            "gate_withdrawn",
            "hold_removed",
            "issue_unblocked"
        ]
    );
    assert_eq!(payload(&events[1])["reason"], "head_changed");
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Verify));
}

#[test]
fn ac85_i26_after_i43_keeps_the_issue_at_verify() {
    // AC85 (its first clause, the reopen): at `review` held with `pull_request_closed`, the
    // changed paths of a head other than `verified_head` move the issue to `verify` (I43) and
    // keep the hold; the reopen at that head then leaves the issue at `verify`, records the head
    // and `issue_unblocked` with `resumed_at` `verify`.
    let mut ledger = at_review_with_pull_request(RiskTier::Substantial);
    closed(&mut ledger, 'a');
    let _moved = taken_by(
        &mut ledger,
        &changes_at("branch:feat:b:1", 'b', &["src/lib.rs"]),
        TransitionId::I43,
    );
    assert!(issue(&ledger).holds_reason(HoldReason::PullRequestClosed));
    let input = reopened_at("reopened", 'b');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        ["pull_request_reopened", "hold_removed", "issue_unblocked"]
    );
    assert_eq!(payload(&events[2])["resumed_at"], "verify");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.pull_request.as_ref().unwrap().head, head(&ledger, 'b'));
}

#[test]
fn ac85_i26_after_i9_keeps_the_issue_at_verify() {
    // AC85 (its second clause): at `build` with its dispatch open when the hold
    // `pull_request_closed` is entered, the dispatch completes (I9) and the pull request is then
    // reopened: the issue stays at `verify` and is not sent back to `build`.
    let (mut ledger, started) =
        super::reports::dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    pull_request_at(&mut ledger, &['1']);
    closed(&mut ledger, '1');
    let done = super::reports::result(
        &started,
        super::super::super::transitions::ResultOutcome::Completed,
        &json!({}),
        None,
    );
    let _built = taken_by(&mut ledger, &done, TransitionId::I9);
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Verify));
    let input = reopened_at("reopened", '1');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        ["pull_request_reopened", "hold_removed", "issue_unblocked"]
    );
    assert_eq!(payload(&events[2])["resumed_at"], "verify");
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Verify));
}

#[test]
fn i26_at_the_verified_head_chains_one_row_of_the_checks_only() {
    // I26 (#358, decided by the maintainer on 2026-12-18): the reopen at a new head that is the
    // verified head selects I22, which chains I54 for an item not confirmed; I26 chains no second
    // row of the checks, so `reconciliation_required` is recorded once and no `issue_unblocked`,
    // since the hold of I54 remains.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '2');
    {
        let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
        i.pull_request_pass_completed = true;
        i.pull_request_step_completed = true;
        i.stage.set_checkout(None);
        let h2 = i.head_of(&super::pull_request::commit('2'));
        i.pending_checks.insert(
            h2,
            conclusions(&[
                ("docs", CheckConclusion::Success),
                ("rust", CheckConclusion::Success),
            ]),
        );
    }
    super::merge_checks::with_item(
        &mut ledger,
        wayloop_schemas::state::CyclePhase::Development,
        wayloop_schemas::state::EvidenceKind::Test,
        super::super::super::view::ItemState::Checked,
    );
    super::pull_request::close_pull_request(&mut ledger);
    let input = reopened_at("reopened", '2');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_reopened",
            "reconciliation_required",
            "issue_blocked",
            "hold_removed"
        ]
    );
    assert_eq!(payload(&events[1])["code"], "checklist_unconfirmed");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(i.holds_reason(HoldReason::ReconciliationRequired));
    assert!(!i.holds_reason(HoldReason::PullRequestClosed));
}

#[test]
fn ac84_i26_with_no_unit_acknowledged_moves_review_to_pull_request() {
    // AC84 (its clause of R49), I26, R49: at `review` with `no_unit_acknowledged` set and
    // `pull_request_closed` its last hold, the reopen records `step_completed` of `review` by the
    // engine, moves the issue to `pull_request` and clears `pull_request_pass_completed`.
    let mut ledger = at_review_with_pull_request(RiskTier::Substantial);
    closed(&mut ledger, 'a');
    {
        let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
        i.no_unit_acknowledged = true;
        i.pull_request_pass_completed = true;
    }
    let input = reopened_at("reopened", 'a');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_reopened",
            "step_completed",
            "hold_removed",
            "issue_unblocked"
        ]
    );
    assert_eq!(events[1].actor.kind, ActorKind::Engine);
    assert_eq!(
        payload(&events[1]),
        json!({"step": "review", "outcome": "completed", "skipped": []})
    );
    assert_eq!(payload(&events[2])["issue_state"], "pull_request");
    assert_eq!(payload(&events[3])["resumed_at"], "pull_request");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(!i.pull_request_pass_completed);
}

#[test]
fn ac78_i26_with_another_hold_left_keeps_review() {
    // AC78 (N-S2), R31, R49: with `no_unit_acknowledged` set and the hold `stopped_by_person`
    // left after the reopen, the issue stays at `review` with no `step_completed`, the hold of
    // the close removed and no `issue_unblocked`.
    let mut ledger = at_review_with_pull_request(RiskTier::Substantial);
    closed(&mut ledger, 'a');
    ledger
        .state
        .issues
        .get_mut(&number(ISSUE))
        .unwrap()
        .no_unit_acknowledged = true;
    let _key = held(&mut ledger, HoldReason::StoppedByPerson, None);
    let input = reopened_at("reopened", 'a');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(kinds(&events), ["pull_request_reopened", "hold_removed"]);
    assert_eq!(payload(&events[1])["reason"], "pull_request_closed");
    assert_eq!(payload(&events[1])["issue_state"], "review");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Review));
    assert!(i.holds_reason(HoldReason::StoppedByPerson));
}

#[test]
fn ac78_i26_at_a_new_head_withdraws_the_question_of_i46_by_i43() {
    // AC78, I26 then I43, R31: at `review` held with `pull_request_closed` and the question of
    // I46, the reopen at a head other than `verified_head` is decided by I43: the question
    // withdrawn with `review_left`, both holds removed with `hold_removed` at `verify`, and
    // `issue_unblocked` last.
    let mut ledger = at_review_with_pull_request(RiskTier::Substantial);
    let opened = no_unit_question_asked(&mut ledger);
    closed(&mut ledger, 'a');
    let input = reopened_at("reopened", 'b');
    let events = taken_by(&mut ledger, &input, TransitionId::I26);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_reopened",
            "gate_withdrawn",
            "hold_removed",
            "hold_removed",
            "issue_unblocked"
        ]
    );
    assert_eq!(payload(&events[1])["reason"], "review_left");
    assert_eq!(payload(&events[1])["gate"], json!(opened.hash));
    for removed in &events[2..4] {
        assert_eq!(payload(removed)["issue_state"], "verify");
    }
    assert_eq!(payload(&events[4])["resumed_at"], "verify");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.holds, BTreeMap::new());
    assert!(!ledger.state.gate_pending(number(ISSUE)));
}

#[test]
fn r32_a_reopen_that_i26_does_not_take_is_held_for_reconciliation_by_t7b() {
    // R32 (field `closed_pull_request`): a reopen of another pull request, or of an issue that is
    // not held with `pull_request_closed`, is taken by no row; the reconciliation of R32 is built
    // by T7b, so `decide` refuses it as a failure of the engine that says so, never a guess.
    let mut other = with_pull_request(IssueStep::PullRequest, &['1']);
    super::pull_request::close_pull_request(&mut other);
    let not_held = with_pull_request(IssueStep::PullRequest, &['1']);
    for (ledger, input) in [
        (&other, reopened_of("reopened", 99, '1')),
        (&not_held, reopened_at("reopened", '1')),
    ] {
        assert_eq!(selected(ledger, &input), []);
        let issue = &ledger.state.issues[&number(ISSUE)];
        let view = super::super::super::view::view_of(&ledger.state, number(ISSUE), issue);
        let input_view = super::super::super::view::project_input(&ledger.state, &input, issue);
        let found = super::super::super::selection::outcome(
            &[],
            super::super::super::transitions::Source::Issue(view.state),
            super::super::super::results::kind_of(&input),
            &view,
            &input_view,
        );
        assert_eq!(found, Outcome::Reconciliation);
        let message = refused_as_an_internal_error(ledger, &input);
        assert!(message.contains("Reconciliation"), "{message}");
    }
}

#[test]
fn i0_a_reopen_already_recorded_records_nothing_new() {
    // I0: a reopen whose `external_id` is already recorded is the redelivery of an observation,
    // decided by I0 whatever the state.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    super::pull_request::close_pull_request(&mut ledger);
    let input =
        recorded_observation(wayloop_schemas::event::machine::InputName::PullRequestReopened);
    let decision = decide(&ledger.state, &input, &at());
    assert!(decision.refusal.is_none());
    assert!(
        decision
            .events
            .iter()
            .all(|e| !matches!(e.payload, EventPayload::PullRequestReopened(_)))
    );
}
