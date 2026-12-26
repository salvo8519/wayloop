//! The tests of `decide` for a failed required check (task T7a, second part, Tests first): the
//! cases of AC1 for I20 and for I12 in its place at the limits of R27, AC65 (its clause of a
//! failed check), AC38 (its clause of `timed_out`), AC74, and the counts of R27 of a check run:
//! a required check the run reported `success` resets its count, a failing one counts one more,
//! and a check the run does not report, or reports `cancelled`, keeps its count (#505 and note
//! (j) of T6b, the same meaning as for `verification`, decided by the maintainer on 2026-12-23);
//! a check counts only when the run reports it failing, and a run that reports no failure starts
//! no attempt (decided by the maintainer on 2026-12-24).

use std::collections::BTreeMap;

use serde_json::Value;
use wayloop_schemas::IssueStep;
use wayloop_schemas::state::{HoldReason, IssueState};
use wayloop_schemas::value::ToolName;

use super::super::super::config::LimitKey;
use super::super::super::model::{GateStanding, MergeGate, State};
use super::super::super::transitions::{TransitionId, row};
use super::super::is_built;
use super::pull_request::{
    GateAt, checks_at, merge_gate_at, merge_gate_ref, verified_at, with_pull_request,
    with_pull_request_limited,
};
use super::{ISSUE, Ledger, accepted, kinds, number, payload, selected};

/// The issue of the tests at `pull_request` with no dispatch, recorded and verified at H1, the
/// counts of R27 `counts` given.
fn failing_at_pull_request(limits: &[(LimitKey, u64)], counts: &[(&str, u64)]) -> Ledger {
    let mut ledger = with_pull_request_limited(IssueStep::PullRequest, &['1'], limits);
    verified_at(&mut ledger, '1');
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    for (name, count) in counts {
        issue.failures.insert(ToolName::new(*name), *count);
    }
    ledger
}

/// The counts of R27 of the issue.
fn counts(state: &State) -> BTreeMap<String, u64> {
    state.issues[&number(ISSUE)]
        .failures
        .iter()
        .map(|(k, v)| (k.as_str().to_owned(), *v))
        .collect()
}

/// The payload of the `attempt_failed` among `events`.
fn failed(events: &[wayloop_schemas::event::Event<wayloop_schemas::event::EventPayload>]) -> Value {
    payload(
        events
            .iter()
            .find(|e| e.kind.id() == "attempt_failed")
            .unwrap(),
    )
}

#[test]
fn ac1_i20_a_failed_required_check_returns_the_issue_to_build_with_its_counts() {
    // I20, AC65, R27: `rust` failed and `docs` `success` at the recorded head, at `pull_request`
    // with no dispatch: the run, then `attempt_failed` (`pull_request_checks`) naming `rust` as
    // failing and `docs` as passing; the issue at `build`, the attempt plus one, `head_pending`
    // set, the count of `docs` reset and that of `rust` plus one.
    let mut ledger =
        failing_at_pull_request(&[(LimitKey::SameFailure, 5)], &[("docs", 2), ("rust", 1)]);
    let input = rust_failed();
    assert_eq!(selected(&ledger, &input), [TransitionId::I20]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["pull_request_checks_completed", "attempt_failed"]
    );
    let p = failed(&events);
    assert_eq!(p["source"], "pull_request_checks");
    assert_eq!(p["failing_checks"], serde_json::json!(["rust"]));
    assert_eq!(p["passing_checks"], serde_json::json!(["docs"]));
    assert_eq!(p["failing_items"], serde_json::json!([]));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
    assert_eq!(issue.attempt, 2);
    assert!(issue.pull_request.as_ref().unwrap().head_pending);
    assert_eq!(
        counts(&ledger.state),
        BTreeMap::from([("rust".to_owned(), 2)])
    );
}

#[test]
fn ac38_r27_timed_out_is_failed_and_a_cancelled_or_omitted_check_keeps_its_count() {
    // R38: `timed_out` is failed; R27: a check the run reports `cancelled` is ignored, as one it
    // does not report, so its count stays; no check passed, so none is reset.
    let mut ledger = failing_at_pull_request(&[(LimitKey::SameFailure, 5)], &[("docs", 1)]);
    let input = checks_at(
        "check:1",
        '1',
        &[("docs", "cancelled"), ("rust", "timed_out")],
    );
    assert_eq!(selected(&ledger, &input), [TransitionId::I20]);
    let events = accepted(&mut ledger, &input);
    let p = failed(&events);
    assert_eq!(p["failing_checks"], serde_json::json!(["rust"]));
    assert_eq!(p["passing_checks"], serde_json::json!([]));
    assert_eq!(
        counts(&ledger.state),
        BTreeMap::from([("docs".to_owned(), 1), ("rust".to_owned(), 1)])
    );
}

#[test]
fn r27_a_check_failed_earlier_and_not_reported_now_starts_no_attempt() {
    // R27, I51 (decided by the maintainer on 2026-12-24): `rust` failed at the recorded head in
    // an earlier run, counted when it arrived; a run that reports `docs` `success` and not
    // `rust` starts no attempt and changes no count: the run is recorded alone and the issue
    // stays at `pull_request`.
    let mut ledger = failing_at_pull_request(&[(LimitKey::SameFailure, 5)], &[("rust", 1)]);
    ledger.state.issues.get_mut(&number(ISSUE)).unwrap().checks =
        super::pull_request::conclusions(&[(
            "rust",
            wayloop_schemas::event::kinds::CheckConclusion::Failure,
        )]);
    let input = checks_at("check:2", '1', &[("docs", "success")]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I51]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["pull_request_checks_completed"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.attempt, 1);
    assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
    assert_eq!(
        counts(&ledger.state),
        BTreeMap::from([("rust".to_owned(), 1)])
    );
}

#[test]
fn ac74_the_same_check_failed_at_its_limit_opens_repeated_failure() {
    // AC74, R27, I12: with `limits.same_failure` 2 and `rust` failed once, a second failure of
    // `rust` as a required check takes I12 in place of I20: the run, `attempt_failed`, the
    // question `repeated_failure` and its hold, the issue at `build`.
    let mut ledger = failing_at_pull_request(&[(LimitKey::SameFailure, 2)], &[("rust", 1)]);
    let input = rust_failed();
    assert_eq!(selected(&ledger, &input), [TransitionId::I12]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_checks_completed",
            "attempt_failed",
            "gate_opened",
            "issue_blocked"
        ]
    );
    assert_eq!(
        payload(&events[2])["question"]["category"],
        "repeated_failure"
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(issue.holds_reason(HoldReason::Question));
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
    assert_eq!(counts(&ledger.state)["rust"], 2);
}

#[test]
fn ac29_a_failed_check_run_at_the_attempt_limit_takes_i12() {
    // R27, I12: at `limits.attempts`, a failed required check takes I12 for I20.
    let mut ledger = failing_at_pull_request(&[], &[]);
    at_the_attempt_limit(&mut ledger);
    let input = rust_failed();
    assert_eq!(selected(&ledger, &input), [TransitionId::I12]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events)[1], "attempt_failed");
    assert_eq!(kinds(&events).last(), Some(&"issue_blocked"));
}

/// The run at H1 that reports `docs` `success` and `rust` failed.
fn rust_failed() -> super::super::Input {
    checks_at("check:1", '1', &[("docs", "success"), ("rust", "failure")])
}

/// Sets the attempt of the issue of the tests at `limits.attempts`.
fn at_the_attempt_limit(ledger: &mut Ledger) {
    let limit = ledger
        .state
        .settings
        .as_ref()
        .unwrap()
        .limits
        .attempts
        .get()
        .get();
    ledger.state.issues.get_mut(&number(ISSUE)).unwrap().attempt = limit;
}

/// The issue of the tests at `merge`, recorded and verified at H1, with the merge gate `gate`.
fn at_merge_with(gate: GateAt) -> Ledger {
    let mut ledger = with_pull_request(IssueStep::Merge, &['1']);
    verified_at(&mut ledger, '1');
    merge_gate_at(&mut ledger.state, gate);
    ledger
}

#[test]
fn ac65_a_failed_check_at_merge_withdraws_a_pending_or_an_approved_merge_gate() {
    // AC65, I20 at `merge`, (p) of T7a (decided by the maintainer on 2026-12-23): the gate
    // withdrawn with `checks_failed`, named by its reference, then `attempt_failed`, and the
    // issue at `build` with no merge gate.
    for gate in [GateAt::Pending, GateAt::Approved] {
        let mut ledger = at_merge_with(gate);
        let input = rust_failed();
        assert_eq!(selected(&ledger, &input), [TransitionId::I20], "{gate:?}");
        let events = accepted(&mut ledger, &input);
        assert_eq!(
            kinds(&events),
            [
                "pull_request_checks_completed",
                "gate_withdrawn",
                "attempt_failed"
            ],
            "{gate:?}"
        );
        assert_eq!(
            payload(&events[1])["gate"],
            serde_json::to_value(merge_gate_ref()).unwrap()
        );
        assert_eq!(payload(&events[1])["reason"], "checks_failed");
        let issue = &ledger.state.issues[&number(ISSUE)];
        assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
        assert_eq!(issue.merge_gate, MergeGate::None);
        assert_eq!(
            ledger.state.gates[&merge_gate_ref()].standing,
            GateStanding::Withdrawn
        );
    }
}

#[test]
fn p_a_failed_check_at_merge_under_a_waived_gate_withdraws_nothing() {
    // (p) of T7a: a waived gate has no `gate_opened` to withdraw; the move to `build` clears it.
    let mut ledger = at_merge_with(GateAt::Waived);
    let input = rust_failed();
    assert_eq!(selected(&ledger, &input), [TransitionId::I20]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["pull_request_checks_completed", "attempt_failed"]
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
    assert_eq!(issue.merge_gate, MergeGate::None);
}

#[test]
fn ac29_a_failed_check_at_merge_at_the_attempt_limit_withdraws_the_gate_then_holds() {
    // R27, I12 in place of I20 at `merge`: the events of I20 through `attempt_failed`, the
    // withdrawal included, then the question `repeated_failure`.
    let mut ledger = at_merge_with(GateAt::Approved);
    at_the_attempt_limit(&mut ledger);
    let input = rust_failed();
    assert_eq!(selected(&ledger, &input), [TransitionId::I12]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        &kinds(&events)[..3],
        [
            "pull_request_checks_completed",
            "gate_withdrawn",
            "attempt_failed"
        ]
    );
    assert_eq!(kinds(&events).last(), Some(&"issue_blocked"));
    assert_eq!(
        ledger.state.issues[&number(ISSUE)].merge_gate,
        MergeGate::None
    );
}

#[test]
fn a_row_is_built_only_with_its_failing_row() {
    assert!(is_built(TransitionId::I12, row(TransitionId::I20)));
    assert!(is_built(TransitionId::I12, row(TransitionId::I11)));
    assert!(is_built(TransitionId::I20, None));
    assert!(!is_built(TransitionId::I12, row(TransitionId::I14)));
}
