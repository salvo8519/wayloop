//! The tests of `decide` for a new head of the pull request at `pull_request` (task T7a, second
//! part, Tests first): the cases of AC1 for I22 and I39 at `pull_request`, AC68 (its clause of a
//! pull request opened at another head), AC84 (its clause of a synchronisation at another head),
//! R75 (a dispatch closed by I39 kept in `cancelled_dispatches`, its late result refused with
//! `dispatch_stale`), R31 (the hold `pull_request_closed` removed with `hold_removed` and
//! `issue_unblocked`), and the first of the two gaps of `apply` found in T7a: a new head other than
//! `verified_head` returns the issue to `verify` also while `verified_head` is not in `heads`. The
//! second, at `merge` under a waived merge gate, is tested on `apply` (`apply/tests.rs`) and here
//! with I22 and I39 at `merge`, which withdraw a pending or an approved merge gate ((p) of T7a).

use std::collections::BTreeMap;

use serde_json::json;
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::EventPayload;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{HoldReason, IssueState};

use super::super::super::model::{ClosedPullRequest, Hold, MergeGate};
use super::super::super::results::Body;
use super::super::super::transitions::TransitionId;
use super::super::decide;
use super::pull_request::{
    GateAt, closed_at, conclusions, head, merge_gate_at, merge_gate_ref, observation,
    pull_request_dispatched, synchronized, verified_at, with_pull_request,
};
use super::reports::sha;
use super::steps::{call, result_of};
use super::{ISSUE, Ledger, accepted, at, kinds, number, payload, selected};

/// The issue of the tests.
fn issue(ledger: &Ledger) -> &super::super::super::model::Issue {
    &ledger.state.issues[&number(ISSUE)]
}

/// A `pull_request_opened` of the pull request 32 at the head `c`.
fn opened_at(id: &str, c: char) -> super::super::Input {
    let payload = serde_json::from_value(json!({"number": 32,
        "branch": "feat/12-record-a-time-entry", "head_sha": sha(c), "title": "Record a time entry",
        "closing_issues": [12]}))
    .unwrap();
    observation(
        InputName::PullRequestOpened,
        id,
        EventPayload::PullRequestOpened(payload),
    )
}

#[test]
fn ac1_i22_the_verified_head_pushed_by_the_step_is_recorded_at_pull_request() {
    // I22: with no dispatch, recorded at H1 and `verify` passed at H2, which the step pushed:
    // its synchronisation records H2 and, with no conclusion at H2, chains no row of the checks.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '2');
    let input = synchronized("sync:2", '2', '1');
    assert_eq!(selected(&ledger, &input), [TransitionId::I22]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["pull_request_synchronized"]);
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert_eq!(i.pull_request.as_ref().unwrap().head, head(&ledger, '2'));
}

#[test]
fn ac65_i22_chains_i20_for_a_failure_kept_in_pending_checks() {
    // AC65, I22, I47: a failure of `rust` at H2 kept in `pending_checks` before H2 was observed is
    // in `checks` once H2 is recorded, and the row of the checks it selects is I20, chained
    // without its observed event: the issue at `build`.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '2');
    let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let h2 = i.head_of(&super::pull_request::commit('2'));
    i.pending_checks
        .insert(h2, conclusions(&[("rust", CheckConclusion::Failure)]));
    let input = synchronized("sync:2", '2', '1');
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["pull_request_synchronized", "attempt_failed"]
    );
    assert_eq!(payload(&events[1])["failing_checks"], json!(["rust"]));
    assert_eq!(issue(&ledger).state(), IssueState::Step(IssueStep::Build));
}

#[test]
fn ac84_i39_a_synchronisation_at_another_head_returns_to_verify() {
    // I39, AC84: recorded at H1 with `verified_head` H1, a push of H2 outside the engine returns
    // the issue to `verify`, `verified_head` cleared, no attempt counted.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '1');
    let input = synchronized("sync:2", '2', '1');
    assert_eq!(selected(&ledger, &input), [TransitionId::I39]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["pull_request_synchronized"]);
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.verified_head, None);
    assert_eq!(i.attempt, 1);
}

#[test]
fn i39_a_head_other_than_an_unpublished_verified_head_returns_to_verify() {
    // The first gap of `apply` found in T7a: `verify` passed at H2, never pushed, and H3 is
    // observed. `moved_after_verify` does not hold, since H2 is not in `heads`, so no shared move
    // applies; I39 still returns the issue to `verify`, as its column To says.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '2');
    let input = synchronized("sync:3", '3', '1');
    assert_eq!(selected(&ledger, &input), [TransitionId::I39]);
    accepted(&mut ledger, &input);
    assert_eq!(issue(&ledger).state(), IssueState::Step(IssueStep::Verify));
}

#[test]
fn r75_i39_during_the_dispatch_cancels_it_and_keeps_it() {
    // I39, R75: the dispatch of `pull_request` open, a push of another head closes it and keeps
    // it in `cancelled_dispatches`, so that its late result is refused with `dispatch_stale`.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    let dispatch = issue(&ledger).stage.dispatch().unwrap().at.clone();
    let input = synchronized("sync:2", '2', '1');
    assert_eq!(selected(&ledger, &input), [TransitionId::I39]);
    accepted(&mut ledger, &input);
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert!(i.stage.dispatch().is_none());
    assert!(i.cancelled_dispatches.contains_key(&dispatch));
    // R21, AC105: the late result of the closed dispatch is refused with `dispatch_stale`, and
    // the call it carries is recorded as its cost, alone.
    let body = Body::PullRequest(Box::new(
        serde_json::from_value(json!({"schema_version": 1, "number": 31, "head_sha": sha('1')}))
            .unwrap(),
    ));
    let late = result_of(
        dispatch,
        InputName::StepResult,
        body,
        Some(call("pull_request")),
    );
    let decision = decide(&ledger.state, &late, &at());
    assert_eq!(kinds(&decision.events), ["executor_call_recorded"]);
    let refusal = serde_json::to_value(&*decision.refusal.unwrap()).unwrap();
    assert_eq!(refusal["errors"][0]["code"], "dispatch_stale");
}

#[test]
fn ac68_i39_a_pull_request_opened_at_another_head_returns_to_verify() {
    // AC68: with `verified_head` H1 and no pull request, a pull request opened at H2 is recorded
    // and the issue is at `verify`, no attempt counted.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '1');
    ledger
        .state
        .issues
        .get_mut(&number(ISSUE))
        .unwrap()
        .pull_request = None;
    let input = opened_at("opened:2", '2');
    assert_eq!(selected(&ledger, &input), [TransitionId::I39]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["pull_request_opened"]);
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.pull_request.as_ref().unwrap().head, head(&ledger, '2'));
}

#[test]
fn r31_i39_a_new_pull_request_removes_the_hold_of_the_closed_one() {
    // I39, R31, final check 3: held with `pull_request_closed`, its pull request kept in
    // `closed_pull_request`, a new pull request opened at another head removes that hold with
    // `closed_pull_request`: `hold_removed` with the final state `verify`, then `issue_unblocked`
    // since it was the last hold.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '1');
    let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let closed = i.pull_request.take().unwrap();
    i.closed_pull_request = Some(ClosedPullRequest {
        pull_request: closed,
        checks: BTreeMap::new(),
    });
    i.holds
        .insert((HoldReason::PullRequestClosed, None), Hold { code: None });
    let input = opened_at("opened:2", '2');
    assert_eq!(selected(&ledger, &input), [TransitionId::I39]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["pull_request_opened", "hold_removed", "issue_unblocked"]
    );
    assert_eq!(payload(&events[1])["reason"], "pull_request_closed");
    assert_eq!(payload(&events[1])["issue_state"], "verify");
    assert_eq!(payload(&events[2])["resumed_at"], "verify");
    let i = issue(&ledger);
    assert_eq!(i.holds, BTreeMap::new());
    assert!(i.closed_pull_request.is_none());
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
}

#[test]
fn p_a_new_head_at_merge_withdraws_a_pending_or_an_approved_merge_gate() {
    // (p) of T7a (decided by the maintainer on 2026-12-23), R37: at `merge` a new head other than
    // `verified_head` (I39) returns the issue to `verify`, and one at `verified_head` (I22, the
    // safety net of a recorded head other than `verified_head`) to `pull_request`; each records
    // `gate_withdrawn` (`head_changed`) for an opened gate, and none under a waiver. The merge
    // gate is cleared in every case.
    for gate in [GateAt::Pending, GateAt::Approved, GateAt::Waived] {
        for (c, row, to) in [
            ('1', TransitionId::I22, IssueStep::PullRequest),
            ('2', TransitionId::I39, IssueStep::Verify),
        ] {
            let mut ledger = with_pull_request(IssueStep::Merge, &['0']);
            verified_at(&mut ledger, '1');
            merge_gate_at(&mut ledger.state, gate);
            let input = synchronized("sync", c, '0');
            assert_eq!(selected(&ledger, &input), [row], "{gate:?}");
            let events = accepted(&mut ledger, &input);
            let withdrawn = gate != GateAt::Waived;
            let expected: &[&str] = if withdrawn {
                &["pull_request_synchronized", "gate_withdrawn"]
            } else {
                &["pull_request_synchronized"]
            };
            assert_eq!(kinds(&events), expected, "{gate:?} {row:?}");
            if withdrawn {
                assert_eq!(payload(&events[1])["reason"], "head_changed");
                assert_eq!(
                    payload(&events[1])["gate"],
                    serde_json::to_value(merge_gate_ref()).unwrap()
                );
            }
            let i = issue(&ledger);
            assert_eq!(i.state(), IssueState::Step(to), "{gate:?} {row:?}");
            assert_eq!(i.merge_gate, MergeGate::None, "{gate:?} {row:?}");
        }
    }
}

#[test]
fn r36_a_closed_pull_request_withdraws_a_pending_or_an_approved_merge_gate() {
    // R16, R36, I25 (reading confirmed by the orchestrator on 2026-12-24): the pull request
    // cleared and kept, `gate_withdrawn` (`pull_request_closed`) for a pending or an approved
    // merge gate, named by its reference, none under a waiver, the hold `pull_request_closed`;
    // the issue stays at `merge`, its opened gate cleared and a waived gate kept until the issue
    // leaves `merge`.
    for gate in [GateAt::Pending, GateAt::Approved, GateAt::Waived] {
        let mut ledger = with_pull_request(IssueStep::Merge, &['1']);
        verified_at(&mut ledger, '1');
        merge_gate_at(&mut ledger.state, gate);
        let input = closed_at("closed", '1');
        assert_eq!(selected(&ledger, &input), [TransitionId::I25], "{gate:?}");
        let events = accepted(&mut ledger, &input);
        let withdrawn = gate != GateAt::Waived;
        let mut expected = vec!["pull_request_closed"];
        if withdrawn {
            expected.push("gate_withdrawn");
        }
        // At `merge` the issue holds no checkout, released by I44 (R35).
        expected.push("issue_blocked");
        assert_eq!(kinds(&events), expected, "{gate:?}");
        if withdrawn {
            assert_eq!(payload(&events[1])["reason"], "pull_request_closed");
            assert_eq!(
                payload(&events[1])["gate"],
                serde_json::to_value(merge_gate_ref()).unwrap()
            );
        }
        let i = issue(&ledger);
        assert_eq!(i.state(), IssueState::Step(IssueStep::Merge), "{gate:?}");
        assert!(i.pull_request.is_none() && i.closed_pull_request.is_some());
        assert!(i.holds.contains_key(&(HoldReason::PullRequestClosed, None)));
        let kept = if withdrawn {
            MergeGate::None
        } else {
            MergeGate::Waived
        };
        assert_eq!(i.merge_gate, kept, "{gate:?}");
    }
}

#[test]
fn r36_a_closed_pull_request_releases_the_checkout_with_its_reason() {
    // I25 at `build`, checked out: the pull request kept, the checkout released with the reason
    // `pull_request_closed`, the hold; no merge gate to withdraw.
    let mut ledger = with_pull_request(IssueStep::Build, &['1']);
    assert!(issue(&ledger).stage.checkout().is_some());
    let input = closed_at("closed", '1');
    assert_eq!(selected(&ledger, &input), [TransitionId::I25]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["pull_request_closed", "checkout_released", "issue_blocked"]
    );
    assert_eq!(payload(&events[1])["reason"], "pull_request_closed");
    assert_eq!(payload(&events[2])["reason"], "pull_request_closed");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Build));
    assert!(i.stage.checkout().is_none());
}

#[test]
fn r36_a_new_pull_request_after_a_close_at_merge_withdraws_no_gate_again() {
    // I25 then I39 at `merge` (review of #515, item 1): the close withdraws the pending or the
    // approved merge gate and leaves the issue at `merge` with no gate; a pull request opened at
    // another head then returns the issue to `verify`, removes the hold with the closed pull
    // request and withdraws nothing, since no gate is opened.
    for gate in [GateAt::Pending, GateAt::Approved] {
        let mut ledger = with_pull_request(IssueStep::Merge, &['1']);
        verified_at(&mut ledger, '1');
        merge_gate_at(&mut ledger.state, gate);
        let _closed = accepted(&mut ledger, &closed_at("closed", '1'));
        assert_eq!(issue(&ledger).merge_gate, MergeGate::None, "{gate:?}");
        let input = opened_at("opened:2", '2');
        assert_eq!(selected(&ledger, &input), [TransitionId::I39], "{gate:?}");
        let events = accepted(&mut ledger, &input);
        assert_eq!(
            kinds(&events),
            ["pull_request_opened", "hold_removed", "issue_unblocked"],
            "{gate:?}"
        );
        let i = issue(&ledger);
        assert_eq!(i.state(), IssueState::Step(IssueStep::Verify), "{gate:?}");
        assert_eq!(i.merge_gate, MergeGate::None, "{gate:?}");
    }
}
