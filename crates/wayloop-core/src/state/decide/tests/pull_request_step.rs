//! The tests of `decide` for the result of the step `pull_request` (task T7a, second part, Tests
//! first): the cases of AC1 for I44, AC68 (its clauses of the result of the step), AC84 (its
//! clauses of `result_head_mismatch` for I44, of a result naming no head, and of the close of
//! the dispatch at another recorded head), R35 (`checkout_released` with `awaiting_checks`), and
//! the row of the checks that I44 chains at `verified_head` without `head_pending` (I12, I20; I16,
//! I17 and I54 come with the third part).

use serde_json::json;
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::{Event, EventPayload};
use wayloop_schemas::state::{HoldReason, IssueState};

use super::super::super::config::LimitKey;
use super::super::super::model::Checks;
use super::super::super::results::Body;
use super::super::super::transitions::TransitionId;
use super::super::{Input, decide};
use super::pull_request::{conclusions, pull_request_dispatched, pull_request_dispatched_limited};
use super::reports::{first_error, sha};
use super::steps::{invalid, result_of};
use super::{ISSUE, Ledger, accepted, at, kinds, number, payload, selected};

/// The result of the open dispatch of `pull_request` naming the head `c`.
fn result_at(ledger: &Ledger, c: char) -> Input {
    let body = Body::PullRequest(Box::new(
        serde_json::from_value(json!({"schema_version": 1, "number": 31, "head_sha": sha(c)}))
            .unwrap(),
    ));
    result_of(open_dispatch(ledger), InputName::StepResult, body, None)
}

/// The open dispatch of the issue.
fn open_dispatch(ledger: &Ledger) -> wayloop_schemas::hash::DispatchRef {
    ledger.state.issues[&number(ISSUE)]
        .stage
        .dispatch()
        .unwrap()
        .at
        .clone()
}

/// Sets `checks` of the issue to `checks`.
fn with_checks(ledger: &mut Ledger, checks: Checks) {
    ledger.state.issues.get_mut(&number(ISSUE)).unwrap().checks = checks;
}

/// The issue of the tests.
fn issue(ledger: &Ledger) -> &super::super::super::model::Issue {
    &ledger.state.issues[&number(ISSUE)]
}

#[test]
fn ac1_i44_the_result_at_the_verified_head_releases_the_checkout_awaiting_checks() {
    // I44, R35: at `verified_head` H1, no conclusion yet: `step_completed` with the head the
    // result names, `checkout_released` with `awaiting_checks`, no row of the checks; the issue
    // stays at `pull_request`, its step and its pass completed.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    let input = result_at(&ledger, '1');
    assert_eq!(selected(&ledger, &input), [TransitionId::I44]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["step_completed", "checkout_released"]);
    assert_eq!(payload(&events[0])["head_sha"], sha('1'));
    assert_eq!(payload(&events[0])["step"], "pull_request");
    assert_eq!(payload(&events[1])["reason"], "awaiting_checks");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(i.stage.dispatch().is_none());
    assert!(i.stage.checkout().is_none());
    assert!(i.pull_request_step_completed && i.pull_request_pass_completed);
}

#[test]
fn ac1_i44_chains_i20_for_a_failed_required_check_recorded_at_the_verified_head() {
    // I44, I20 chained: `rust` failed at H1 during the dispatch (I49); at its close the row of
    // the checks is I20, recorded without its observed event: `attempt_failed` naming `rust`, the
    // issue at `build` with `head_pending`.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    with_checks(
        &mut ledger,
        conclusions(&[
            (
                "docs",
                wayloop_schemas::event::kinds::CheckConclusion::Success,
            ),
            (
                "rust",
                wayloop_schemas::event::kinds::CheckConclusion::Failure,
            ),
        ]),
    );
    let input = result_at(&ledger, '1');
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["step_completed", "checkout_released", "attempt_failed"]
    );
    let failed = payload(&events[2]);
    assert_eq!(failed["source"], "pull_request_checks");
    // The conclusions recorded during the dispatch are read as the run of the chained row
    // (decided by the maintainer on 2026-12-24): `rust` counts, `docs` resets.
    assert_eq!(failed["failing_checks"], json!(["rust"]));
    assert_eq!(failed["passing_checks"], json!(["docs"]));
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Build));
    assert!(i.pull_request.as_ref().unwrap().head_pending);
}

/// [`pull_request_dispatched_limited`] at H1 with `rust` failed during the dispatch and its count
/// `count`.
fn failed_during_the_dispatch(limits: &[(LimitKey, u64)], count: u64) -> Ledger {
    let mut ledger = pull_request_dispatched_limited(&['1'], '1', limits);
    with_checks(
        &mut ledger,
        conclusions(&[(
            "rust",
            wayloop_schemas::event::kinds::CheckConclusion::Failure,
        )]),
    );
    let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    i.failures
        .insert(wayloop_schemas::value::ToolName::new("rust"), count);
    ledger
}

#[test]
fn ac74_i44_chains_i12_when_the_same_check_reaches_its_limit() {
    // R27, review of #515 item 1: the row of the checks chained at the close reads the limit of
    // R27 on the same check from the counts of the state: with `limits.same_failure` 2 and `rust`
    // failed once, its failure recorded during the dispatch takes I12 in place of I20.
    let mut ledger = failed_during_the_dispatch(&[(LimitKey::SameFailure, 2)], 1);
    let input = result_at(&ledger, '1');
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "step_completed",
            "checkout_released",
            "attempt_failed",
            "gate_opened",
            "issue_blocked"
        ]
    );
    assert!(issue(&ledger).holds_reason(HoldReason::Question));
}

#[test]
fn ac29_i44_chains_i12_at_the_attempt_limit() {
    // R27: at `limits.attempts`, the failure recorded during the dispatch takes I12 at the close.
    let mut ledger = failed_during_the_dispatch(&[(LimitKey::SameFailure, 5)], 0);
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
    let input = result_at(&ledger, '1');
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events)[2..],
        ["attempt_failed", "gate_opened", "issue_blocked"]
    );
}

#[test]
fn r37_i44_a_mismatch_with_no_verified_head_is_an_incoherent_state() {
    // Review of #515, item 4: `result_head_mismatch` is built against the verified head the
    // issue met; with none recorded the state is incoherent, refused as an internal error that
    // says so, and nothing is recorded.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    ledger
        .state
        .issues
        .get_mut(&number(ISSUE))
        .unwrap()
        .verified_head = None;
    let decision = decide(&ledger.state, &result_at(&ledger, '1'), &at());
    assert_eq!(decision.events, Vec::new());
    let refusal = serde_json::to_value(&*decision.refusal.unwrap()).unwrap();
    assert_eq!(refusal["errors"][0]["code"], "internal_error");
    let message = refusal["errors"][0]["message"].as_str().unwrap();
    assert!(message.contains("incoherent"), "{message}");
}

#[test]
fn ac1_i44_with_every_check_green_waits_for_the_merge_gate_rows() {
    // I16 and I17, which green checks select at the close, come with the third part of T7a: the
    // result is refused as an internal error naming the row, and nothing is recorded.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    with_checks(
        &mut ledger,
        conclusions(&[
            (
                "docs",
                wayloop_schemas::event::kinds::CheckConclusion::Success,
            ),
            (
                "rust",
                wayloop_schemas::event::kinds::CheckConclusion::Success,
            ),
        ]),
    );
    let decision = decide(&ledger.state, &result_at(&ledger, '1'), &at());
    assert_eq!(decision.events, Vec::new());
    let refusal = serde_json::to_value(&*decision.refusal.unwrap()).unwrap();
    assert_eq!(refusal["errors"][0]["code"], "internal_error");
    let message = refusal["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("I16") || message.contains("I17"),
        "{message}"
    );
}

#[test]
fn ac68_i44_with_head_pending_applies_no_row_of_the_checks() {
    // AC68, B5: while `head_pending` is true, the close applies no row of the checks, even with a
    // failed check recorded; the issue waits at `pull_request`.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    with_checks(
        &mut ledger,
        conclusions(&[(
            "rust",
            wayloop_schemas::event::kinds::CheckConclusion::Failure,
        )]),
    );
    let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    i.pull_request.as_mut().unwrap().head_pending = true;
    let input = result_at(&ledger, '1');
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["step_completed", "checkout_released"]);
    assert_eq!(
        issue(&ledger).state(),
        IssueState::Step(IssueStep::PullRequest)
    );
}

#[test]
fn ac84_i44_at_a_moved_head_the_shared_move_of_i39_returns_to_verify() {
    // AC84, final check 2: recorded at H3 while `verify` passed at H2, which is in `heads`
    // (`moved_after_verify`): the close of the dispatch takes the shared move of I39, which
    // records nothing beyond the events of I44; the issue at `verify`, `verified_head` cleared,
    // no attempt counted.
    let mut ledger = pull_request_dispatched(&['2', '3'], '2');
    let input = result_at(&ledger, '3');
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["step_completed", "checkout_released"]);
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.verified_head, None);
    assert_eq!(i.attempt, 1);
}

/// The `result_rejected` among `events` and its first error.
fn rejected(events: &[Event<EventPayload>]) -> serde_json::Value {
    assert!(
        kinds(events).contains(&"result_rejected"),
        "{:?}",
        kinds(events)
    );
    first_error(events)
}

#[test]
fn ac84_i44_a_result_naming_another_head_is_rejected_until_executor_failure() {
    // AC84, R37: recorded at H2 with `verified_head` H3 not in `heads`, a result naming H2 is
    // rejected with `result_head_mismatch`, `verified_head` in `expected` and the head named in
    // `found`, at `/head_sha`; the retries grow, and at `limits.executor_retries` the next one
    // fails the step and holds the issue with `executor_failure`, with no move to `verify`.
    let mut ledger =
        pull_request_dispatched_limited(&['2'], '3', &[(LimitKey::ExecutorRetries, 1)]);
    let input = result_at(&ledger, '2');
    let events = accepted(&mut ledger, &input);
    let error = rejected(&events);
    assert_eq!(error["code"], "result_head_mismatch");
    assert_eq!(error["pointer"], "/head_sha");
    assert_eq!(error["expected"], json!([sha('3')]));
    assert_eq!(error["found"], sha('2'));
    assert_eq!(issue(&ledger).retries, 1);
    let again = super::step(&mut ledger, IssueStep::PullRequest, None);
    accepted(&mut ledger, &again);
    let input = result_at(&ledger, '2');
    let events = accepted(&mut ledger, &input);
    assert!(
        kinds(&events).contains(&"step_failed"),
        "{:?}",
        kinds(&events)
    );
    let i = issue(&ledger);
    assert!(i.holds_reason(HoldReason::ExecutorFailure));
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
}

#[test]
fn ac84_i44_a_result_naming_no_head_is_rejected_with_result_schema() {
    // AC84, T2b: the head is required by the schema of the result.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    let input = result_of(
        open_dispatch(&ledger),
        InputName::StepResult,
        invalid(),
        None,
    );
    let events = accepted(&mut ledger, &input);
    assert_eq!(rejected(&events)["code"], "result_schema");
}
