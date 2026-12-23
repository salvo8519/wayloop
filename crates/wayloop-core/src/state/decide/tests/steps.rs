//! The tests of `decide` for the steps, their results and their retries (task T6b, Tests first):
//! the lenses that R8 and R11 require by tier, read by `lens_not_expected` (I3), and the
//! verification reserve of a dispatch of `review` (R28, R29, AC79), moved from T6a; the result of
//! `claim` (I5), the retries of a step (R23, I28, I29, AC25) and the refusals of a result (R18,
//! R21).

use serde_json::json;
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::AgentIdentity;
use wayloop_schemas::event::kinds::ExecutorCallRecorded;
use wayloop_schemas::event::machine::{ExecutorError, InputName};
use wayloop_schemas::event::values::Lens;
use wayloop_schemas::event::{Cause, Event, EventPayload};
use wayloop_schemas::hash::{CommitSha, DispatchRef};
use wayloop_schemas::state::{HoldReason, IssueState, RiskTier};
use wayloop_schemas::value::{ActorId, ExecutorName, ProjectPath, ToolName};

use super::super::super::apply::apply;
use super::super::super::config::LimitKey;
use super::super::super::model::ChangedPaths;
use super::super::super::results::{Body, Carried, Output};
use super::super::super::rules::Cycle;
use super::super::super::transitions::TransitionId;
use super::super::super::view::{lenses, review_reserve};
use super::super::{Input, Request, decide};
use super::{
    ISSUE, Ledger, SESSION_A, accepted, answer, at, claim, command, configuration, issue_state,
    items, kinds, ledger_of, number, payload, refusal, selected, step, through_reanalysis,
};

/// The ledger of an area of `tier` with the issue at `review`, its `reanalysis` dispatched and
/// completed (one turn), and `verified_head` at a commit whose changed paths are recorded, so
/// that a dispatch of `review` passes `head_not_observed`.
pub(crate) fn at_review(tier: RiskTier, limits: &[(LimitKey, u64)]) -> Ledger {
    let mut c = configuration(limits);
    c.policy.get_or_insert_default().areas = Some(vec![
        serde_json::from_value(json!({"name": "core", "paths": ["src/"], "tier": tier})).unwrap(),
    ]);
    let mut ledger = ledger_of(&c, &items());
    through_reanalysis(&mut ledger);
    let sha = CommitSha::parse(&"a".repeat(40)).unwrap();
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.enter(IssueState::Step(IssueStep::Review));
    let head = issue.head_of(&sha);
    issue.verified_head = Some(head);
    issue.changed_paths = Some(ChangedPaths {
        head,
        paths: [ProjectPath::new("src/lib.rs")].into(),
    });
    ledger
}

/// A request of `review` of the lens `lens` to the verifier `(codex, holder)`.
fn review(ledger: &mut Ledger, lens: Lens, holder: &str) -> Input {
    let request = Request {
        step: Some(IssueStep::Review),
        verifier: Some(AgentIdentity {
            executor: ExecutorName::new("codex"),
            holder: ActorId::new(holder),
        }),
        lens: Some(lens),
        ..Request::default()
    };
    command(ledger, InputName::StepRequested, SESSION_A, request)
}

/// The dispatch `started` of a lens of `review` completed, as its result records it.
fn lens_completed(ledger: &mut Ledger, started: &Event<EventPayload>) {
    let dispatch = Cause::Result {
        dispatch: DispatchRef::new(started.hash.clone()),
    };
    ledger.push(
        "step_completed",
        Some(ISSUE),
        Some(SESSION_A),
        Some(&dispatch),
        &json!({"step": "review", "outcome": "completed", "skipped": []}),
    );
}

#[test]
fn r8_r11_the_lenses_of_review_follow_the_tier() {
    assert_eq!(
        lenses(RiskTier::Contract),
        [Lens::Presence, Lens::Behaviour, Lens::Proof]
    );
    assert_eq!(lenses(RiskTier::Substantial), [Lens::Proof]);
    // `review` runs for `small` only when R72 prevents its skip, as for `substantial`.
    assert_eq!(lenses(RiskTier::Small), [Lens::Proof]);
}

#[test]
fn r11_a_substantial_review_dispatches_the_lens_proof_alone() {
    let mut ledger = at_review(RiskTier::Substantial, &[]);
    let presence = review(&mut ledger, Lens::Presence, "agent-7");
    let errors = refusal(&ledger, &presence);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "lens_not_expected");
    assert_eq!(errors[0]["pointer"], "/lens");
    assert_eq!(errors[0]["expected"], json!(["proof"]));
    let proof = review(&mut ledger, Lens::Proof, "agent-7");
    let events = accepted(&mut ledger, &proof);
    assert_eq!(kinds(&events), ["step_started"]);
    assert_eq!(payload(&events[0])["lens"], "proof");
}

#[test]
fn r8_a_contract_review_dispatches_the_three_lenses_in_order() {
    let mut ledger = at_review(RiskTier::Contract, &[]);
    let behaviour = review(&mut ledger, Lens::Behaviour, "agent-7");
    let errors = refusal(&ledger, &behaviour);
    assert_eq!(errors[0]["code"], "lens_not_expected");
    assert_eq!(errors[0]["expected"], json!(["presence"]));
    for (lens, holder) in [
        (Lens::Presence, "agent-7"),
        (Lens::Behaviour, "agent-8"),
        (Lens::Proof, "agent-9"),
    ] {
        let input = review(&mut ledger, lens, holder);
        let started = accepted(&mut ledger, &input);
        assert_eq!(payload(&started[0])["lens"], lens.id());
        lens_completed(&mut ledger, &started[0]);
    }
    // The result of the last lens moves the issue on (R49).
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::PullRequest)
    );
}

#[test]
fn r8_a_lens_whose_dispatch_failed_is_dispatched_again() {
    let mut ledger = at_review(RiskTier::Contract, &[]);
    let input = review(&mut ledger, Lens::Presence, "agent-7");
    let started = accepted(&mut ledger, &input);
    answer(&mut ledger, SESSION_A, &started[0], "step_retried");
    // The repetition of the panel is of the same lens (R8, Q12), to another verifier.
    let again = review(&mut ledger, Lens::Behaviour, "agent-8");
    let errors = refusal(&ledger, &again);
    assert_eq!(errors[0]["code"], "lens_not_expected");
    assert_eq!(errors[0]["expected"], json!(["presence"]));
}

#[test]
fn ac79_a_review_covered_by_the_reserve_starts_at_the_limit_of_turns() {
    let mut ledger = at_review(RiskTier::Substantial, &[(LimitKey::TurnsPerIssue, 1)]);
    assert_eq!(ledger.state.issues[&number(ISSUE)].turns, 1);
    let input = review(&mut ledger, Lens::Proof, "agent-7");
    assert_eq!(selected(&ledger, &input), [TransitionId::I3]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["step_started"]);
    assert_eq!(payload(&events[0])["turn"], true);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(!issue.holds.keys().any(|(r, _)| *r == HoldReason::TurnLimit));
    // Its turn is still counted (section Limits and budgets, Units).
    assert_eq!(issue.turns, 2);
}

#[test]
fn ac78_a_review_of_a_task_without_a_coverage_unit_asks_the_question_of_i46() {
    let mut ledger = at_review(RiskTier::Substantial, &[(LimitKey::TurnsPerIssue, 1)]);
    ledger.state.plan.units.clear();
    let input = review(&mut ledger, Lens::Proof, "agent-7");
    // I46 has priority over I4 (second counter-review check N-S1), and over I3.
    assert_eq!(selected(&ledger, &input), [TransitionId::I46]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["gate_opened", "issue_blocked"]);
    let opened = payload(&events[0]);
    assert_eq!(opened["kind"], "question");
    assert_eq!(opened["question"]["category"], "needs_validation");
    assert_eq!(opened["question"]["options"], json!([]));
    let text = opened["question"]["text"].as_str().unwrap();
    assert!(text.contains("SPEC-0003/R1") && text.contains("SPEC-0001/R2"));
    let blocked = payload(&events[1]);
    assert_eq!(blocked["reason"], "question");
    assert_eq!(blocked["gate"], json!(events[0].hash));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(issue.stage.dispatch().is_none());
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Review));
    assert!(issue.holds.keys().any(|(r, _)| *r == HoldReason::Question));
}

/// The record of an executor call of the step `step`.
pub(crate) fn call(step: &str) -> ExecutorCallRecorded {
    serde_json::from_value(
        json!({"role": "implementer", "executor": "claude", "model": "m",
        "effort": "high", "step": step, "phase": "delivery", "model_turns": 1, "tokens_in": 10,
        "tokens_out": 5, "duration_ms": 1, "cost_source": "none"}),
    )
    .unwrap()
}

/// The output of an executor as the runtime stored it.
fn output() -> Output {
    Output::Stored(
        serde_json::from_value(json!({"file": format!("wayloop/blobs/{:064x}", 9),
            "sha256": format!("{:064x}", 9)}))
        .unwrap(),
    )
}

/// The result `name` of the dispatch `started`, carrying `body` and the executor call `with`.
fn result(
    started: &Event<EventPayload>,
    name: InputName,
    body: Body,
    with: Option<ExecutorCallRecorded>,
) -> Input {
    result_of(DispatchRef::new(started.hash.clone()), name, body, with)
}

/// The result `name` of the dispatch `dispatch` of the issue of the tests, sent in the session A,
/// carrying `body`, the stored output unless it is a failure, and the executor call `with`.
pub(crate) fn result_of(
    dispatch: DispatchRef,
    name: InputName,
    body: Body,
    with: Option<ExecutorCallRecorded>,
) -> Input {
    Input {
        name,
        issue: Some(number(ISSUE)),
        actor: wayloop_schemas::event::Actor {
            kind: wayloop_schemas::event::ActorKind::Agent,
            id: ActorId::new("agent-1"),
        },
        session: Some(wayloop_schemas::value::SessionId::new(SESSION_A)),
        input_hash: None,
        expected_revision: None,
        dispatch: Some(dispatch),
        external_id: None,
        request: Request::default(),
        result: Some(Carried {
            output: (name != InputName::ExecutorFailure).then(output),
            call: with,
            body,
        }),
        payload: None,
    }
}

/// The ledger with the issue claimed and its step `claim` dispatched, `limits` given; the event
/// of the dispatch.
fn claim_dispatched(limits: &[(LimitKey, u64)]) -> (Ledger, Event<EventPayload>) {
    let mut ledger = ledger_of(&configuration(limits), &items());
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    let input = step(&mut ledger, IssueStep::Claim, None);
    let started = accepted(&mut ledger, &input).remove(0);
    (ledger, started)
}

/// The names of the checkout of the issue.
fn names(ledger: &Ledger) -> (ToolName, ToolName) {
    let checkout = ledger.state.issues[&number(ISSUE)]
        .stage
        .checkout()
        .unwrap()
        .clone();
    (checkout.branch, checkout.worktree)
}

#[test]
fn ac1_i5_a_result_of_claim_with_the_names_of_the_checkout_moves_to_reanalysis() {
    let (mut ledger, started) = claim_dispatched(&[]);
    let (branch, worktree) = names(&ledger);
    let input = result(
        &started,
        InputName::StepResult,
        Body::Claim { branch, worktree },
        None,
    );
    assert_eq!(selected(&ledger, &input), [TransitionId::I5]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["step_completed"]);
    assert_eq!(payload(&events[0])["step"], "claim");
    assert_eq!(payload(&events[0])["outcome"], "completed");
    assert!(payload(&events[0])["output"].is_object());
    assert_eq!(
        events[0].cause,
        Some(Cause::Result {
            dispatch: DispatchRef::new(started.hash.clone())
        })
    );
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::Reanalysis)
    );
    assert!(
        ledger.state.issues[&number(ISSUE)]
            .stage
            .dispatch()
            .is_none()
    );
}

#[test]
fn ac1_i5_a_result_of_claim_with_other_names_is_rejected_with_checkout_mismatch() {
    let (mut ledger, started) = claim_dispatched(&[]);
    let (branch, worktree) = names(&ledger);
    let input = result(
        &started,
        InputName::StepResult,
        Body::Claim {
            branch: ToolName::new("feat/12-another"),
            worktree: worktree.clone(),
        },
        None,
    );
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["result_rejected"]);
    let rejected = payload(&events[0]);
    assert_eq!(rejected["step"], "claim");
    assert_eq!(rejected["errors"][0]["code"], "checkout_mismatch");
    assert_eq!(rejected["errors"][0]["reason"], "conflict");
    assert_eq!(
        rejected["errors"][0]["expected"],
        json!([branch.as_str(), worktree.as_str()])
    );
    assert_eq!(rejected["errors_omitted"], 0);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.retries, 1);
    assert!(issue.stage.dispatch().is_none());
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Claim));
}

#[test]
fn ac25_three_timeouts_retry_twice_then_fail_the_step_and_hold_the_issue() {
    let (mut ledger, mut started) = claim_dispatched(&[(LimitKey::ExecutorRetries, 2)]);
    for retry in 1..=2 {
        let input = result(
            &started,
            InputName::ExecutorFailure,
            Body::Failure(ExecutorError::Timeout),
            Some(call("claim")),
        );
        assert_eq!(selected(&ledger, &input), [TransitionId::I28]);
        let events = accepted(&mut ledger, &input);
        assert_eq!(kinds(&events), ["executor_call_recorded", "step_retried"]);
        assert_eq!(payload(&events[1])["error"], "timeout");
        assert_eq!(payload(&events[1])["retries"], retry);
        let again = step(&mut ledger, IssueStep::Claim, None);
        started = accepted(&mut ledger, &again).remove(0);
    }
    let input = result(
        &started,
        InputName::ExecutorFailure,
        Body::Failure(ExecutorError::Timeout),
        None,
    );
    assert_eq!(selected(&ledger, &input), [TransitionId::I29]);
    let events = accepted(&mut ledger, &input);
    // No call is carried, so none is recorded ("when carried").
    assert_eq!(kinds(&events), ["step_failed", "issue_blocked"]);
    assert_eq!(payload(&events[0])["cause"], "timeout");
    assert_eq!(payload(&events[0])["retries"], 2);
    assert_eq!(payload(&events[1])["reason"], "executor_failure");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(issue.stage.dispatch().is_none());
    assert_eq!(issue.retries, 2);
    assert!(
        issue
            .holds
            .keys()
            .any(|(r, _)| *r == HoldReason::ExecutorFailure)
    );
}

/// An invalid result: the report of the schema interpreter under `result_schema`.
pub(crate) fn invalid() -> Body {
    let error = crate::Error::new(
        crate::state::codes::RESULT_SCHEMA,
        "The member branch is missing.",
        crate::Pointer::root().join("branch"),
        crate::Reason::Missing,
    );
    Body::Invalid(Box::new(crate::ErrorReport::single(error)))
}

/// The ledger with the issue at `reanalysis` after the result of `claim` (I5), and its step
/// `reanalysis` dispatched; the event of the dispatch.
fn reanalysis_dispatched(limits: &[(LimitKey, u64)]) -> (Ledger, Event<EventPayload>) {
    let (mut ledger, started) = claim_dispatched(limits);
    let (branch, worktree) = names(&ledger);
    let claimed = result(
        &started,
        InputName::StepResult,
        Body::Claim { branch, worktree },
        None,
    );
    accepted(&mut ledger, &claimed);
    let input = step(&mut ledger, IssueStep::Reanalysis, None);
    let started = accepted(&mut ledger, &input).remove(0);
    (ledger, started)
}

#[test]
fn ac25_a_result_that_fails_its_schema_is_rejected_with_result_schema_as_one_retry() {
    let (mut ledger, started) = reanalysis_dispatched(&[(LimitKey::ExecutorRetries, 1)]);
    let input = result(
        &started,
        InputName::StepResult,
        invalid(),
        Some(call("reanalysis")),
    );
    assert_eq!(selected(&ledger, &input), [TransitionId::I6]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["executor_call_recorded", "result_rejected"]
    );
    let rejected = payload(&events[1]);
    assert_eq!(rejected["errors"].as_array().unwrap().len(), 1);
    assert_eq!(rejected["errors"][0]["code"], "result_schema");
    assert_eq!(rejected["errors"][0]["reason"], "missing");
    assert_eq!(rejected["errors"][0]["pointer"], "/branch");
    assert_eq!(ledger.state.issues[&number(ISSUE)].retries, 1);
    // At the limit of the retries, the next rejection fails the step (I29).
    let again = step(&mut ledger, IssueStep::Reanalysis, None);
    let started = accepted(&mut ledger, &again).remove(0);
    let input = result(&started, InputName::StepResult, invalid(), None);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["result_rejected", "step_failed", "issue_blocked"]
    );
    assert_eq!(payload(&events[1])["cause"], "result_rejected");
    assert_eq!(payload(&events[1])["retries"], 1);
    // The reference count of `step_failed` (I29; SPEC-0003 AC16).
    assert_eq!(ledger.state.issues[&number(ISSUE)].retries, 1);
}

#[test]
fn r21_a_result_of_another_dispatch_is_refused_with_dispatch_stale() {
    let (ledger, started) = claim_dispatched(&[]);
    let (branch, worktree) = names(&ledger);
    let mut input = result(
        &started,
        InputName::StepResult,
        Body::Claim { branch, worktree },
        None,
    );
    input.dispatch = Some(DispatchRef::new(
        wayloop_schemas::hash::Sha256::from_digest(&[3; 32]),
    ));
    let before = ledger.state.clone();
    let errors = refusal(&ledger, &input);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"], "dispatch_stale");
    assert_eq!(errors[0]["reason"], "stale");
    assert_eq!(errors[0]["pointer"], "/dispatch");
    assert_eq!(errors[0]["expected"], json!([started.hash]));
    // A result that carries no call records nothing.
    assert_eq!(decide(&ledger.state, &input, &at()).events.len(), 0);
    assert_eq!(ledger.state, before);
}

#[test]
fn r21_a_stale_result_records_its_cost_with_its_refusal() {
    // One decision: the events of the cost and the refusal (#48, decided by the maintainer on
    // 2026-12-21).
    let (ledger, started) = claim_dispatched(&[]);
    let stale = DispatchRef::new(wayloop_schemas::hash::Sha256::from_digest(&[3; 32]));
    let input = result_of(
        stale.clone(),
        InputName::ExecutorFailure,
        Body::Failure(ExecutorError::Timeout),
        Some(call("claim")),
    );
    let decision = decide(&ledger.state, &input, &at());
    assert_eq!(kinds(&decision.events), ["executor_call_recorded"]);
    assert_eq!(
        decision.events[0].cause,
        Some(Cause::Result { dispatch: stale })
    );
    let refusal = serde_json::to_value(decision.refusal.as_deref().unwrap()).unwrap();
    assert_eq!(refusal["code"], "dispatch_stale");
    let after = decision.events.iter().fold(ledger.state.clone(), apply);
    let issue = &after.issues[&number(ISSUE)];
    // The tokens are charged to the issue, and the open dispatch is untouched.
    assert_eq!(issue.provider_tokens.get(), 15);
    assert_eq!(
        issue.stage.dispatch().map(|d| d.at.clone()),
        Some(DispatchRef::new(started.hash.clone()))
    );
    assert_eq!(issue.retries, 0);
}

#[test]
fn r18_a_result_its_step_does_not_accept_is_rejected_with_result_kind_mismatch() {
    let (mut ledger, started) = claim_dispatched(&[]);
    // A `verification_result` for the dispatch of `claim`, which takes `step_result` only: a
    // result of a kind its step does not accept, not a defect of the runtime (R18).
    let input = result(
        &started,
        InputName::VerificationResult,
        super::verify::verification(&super::reports::sha('a'), &[("rust", "success")], &[]),
        None,
    );
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["result_rejected"]);
    let error = &payload(&events[0])["errors"][0];
    assert_eq!(error["code"], "result_kind_mismatch");
    assert_eq!(error["reason"], "enum");
    assert_eq!(error["pointer"], "");
    assert_eq!(error["expected"], json!(["step_result"]));
}

#[test]
fn r23_a_result_of_claim_that_fails_its_schema_is_rejected_with_result_schema() {
    // I5 checks the schema of the result as every result row does (#48, decided by the
    // maintainer on 2026-12-21).
    let (mut ledger, started) = claim_dispatched(&[]);
    let input = result(&started, InputName::StepResult, invalid(), None);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["result_rejected"]);
    let rejected = payload(&events[0]);
    assert_eq!(rejected["errors"].as_array().unwrap().len(), 1);
    assert_eq!(rejected["errors"][0]["code"], "result_schema");
}

#[test]
fn r29_the_reserve_is_one_pass_of_review_with_its_retries() {
    // Section Limits and budgets, Units: lenses(tier) x (1 + limits.executor_retries) for
    // `substantial`, and for `small` while R72 prevents the skip; lenses(contract) + 1.
    assert_eq!(review_reserve(RiskTier::Substantial, 2), 3);
    assert_eq!(review_reserve(RiskTier::Small, 2), 3);
    assert_eq!(review_reserve(RiskTier::Substantial, 0), 1);
    assert_eq!(review_reserve(RiskTier::Contract, 2), 4);
}

/// A dispatch of `proof` to `holder` at the limit of turns: the row the selection chooses, and
/// for I3 the dispatch, failed at once so that the lens is dispatched again.
fn proof_at_the_limit(ledger: &mut Ledger, holder: &str) -> TransitionId {
    let input = review(ledger, Lens::Proof, holder);
    let chosen = selected(ledger, &input);
    assert_eq!(chosen.len(), 1);
    if chosen[0] == TransitionId::I3 {
        let started = accepted(ledger, &input).remove(0);
        answer(ledger, SESSION_A, &started, "step_retried");
    }
    chosen[0]
}

#[test]
fn r29_the_reserve_covers_one_pass_of_review_and_no_more() {
    // `substantial` with one retry: a reserve of two dispatches of `review`, at the limit of turns.
    let limits = [(LimitKey::TurnsPerIssue, 1), (LimitKey::ExecutorRetries, 1)];
    let mut ledger = at_review(RiskTier::Substantial, &limits);
    assert_eq!(proof_at_the_limit(&mut ledger, "agent-7"), TransitionId::I3);
    assert_eq!(proof_at_the_limit(&mut ledger, "agent-8"), TransitionId::I3);
    // Beyond the bound the dispatch is not covered: the turn limit holds the issue (I4).
    assert_eq!(proof_at_the_limit(&mut ledger, "agent-9"), TransitionId::I4);
    // A second pass of review, after a return to `verify`, has a reserve of its own.
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.enter(IssueState::Step(IssueStep::Verify));
    issue.enter(IssueState::Step(IssueStep::Review));
    assert_eq!(issue.review_dispatches, 0);
    assert_eq!(
        proof_at_the_limit(&mut ledger, "agent-10"),
        TransitionId::I3
    );
}

#[test]
fn r29_the_reserve_of_contract_is_its_panel_and_one_repetition() {
    let mut ledger = at_review(RiskTier::Contract, &[(LimitKey::TurnsPerIssue, 1)]);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.review_dispatches = 3;
    let input = review(&mut ledger, Lens::Presence, "agent-7");
    assert_eq!(selected(&ledger, &input), [TransitionId::I3]);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.review_dispatches = 4;
    let input = review(&mut ledger, Lens::Presence, "agent-7");
    assert_eq!(selected(&ledger, &input), [TransitionId::I4]);
}

/// The code, the reason and the pointer of the one error of the refusal of `input`, which records
/// nothing.
fn refused_shape(ledger: &Ledger, input: &Input) -> (String, String, String) {
    let decision = decide(&ledger.state, input, &at());
    assert!(decision.events.is_empty(), "{:?}", decision.events);
    let report = serde_json::to_value(decision.refusal.as_deref().unwrap()).unwrap();
    let errors = report["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1);
    let one = |m: &str| errors[0][m].as_str().unwrap().to_owned();
    (one("code"), one("reason"), one("pointer"))
}

/// A result whose form the runtime built wrong is a defect of the runtime, not output of the
/// model: an internal error, never `result_schema` (decided by the orchestrator on 2026-12-21).
fn internal() -> (String, String, String) {
    (
        "internal_error".to_owned(),
        "internal".to_owned(),
        String::new(),
    )
}

#[test]
fn r4_an_executor_failure_without_a_failure_is_an_internal_error() {
    let (ledger, started) = claim_dispatched(&[]);
    let (branch, worktree) = names(&ledger);
    let input = result(
        &started,
        InputName::ExecutorFailure,
        Body::Claim { branch, worktree },
        None,
    );
    assert_eq!(refused_shape(&ledger, &input), internal());
}

#[test]
fn r4_a_step_result_that_carries_a_failure_is_an_internal_error() {
    let (ledger, started) = claim_dispatched(&[]);
    let input = result(
        &started,
        InputName::StepResult,
        Body::Failure(ExecutorError::Error),
        None,
    );
    assert_eq!(refused_shape(&ledger, &input), internal());
}

#[test]
fn r4_a_result_with_no_stored_output_is_an_internal_error() {
    let (ledger, started) = claim_dispatched(&[]);
    let mut input = result(&started, InputName::StepResult, invalid(), None);
    if let Some(carried) = input.result.as_mut() {
        carried.output = None;
    }
    assert_eq!(refused_shape(&ledger, &input), internal());
}

#[test]
fn i5_a_result_of_claim_that_carries_a_call_fails_its_schema_at_call() {
    // `claim` is not an executor step, so its result carries no executor call: a schema failure
    // of the result, recorded with `result_schema` at `/call` as one retry (I5, R23; #48, reading
    // confirmed by the orchestrator on 2026-12-21).
    let (mut ledger, started) = claim_dispatched(&[]);
    let (branch, worktree) = names(&ledger);
    let input = result(
        &started,
        InputName::StepResult,
        Body::Claim { branch, worktree },
        Some(call("claim")),
    );
    assert_eq!(selected(&ledger, &input), [TransitionId::I5]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["executor_call_recorded", "result_rejected"]
    );
    let error = &payload(&events[1])["errors"][0];
    assert_eq!(error["code"], "result_schema");
    assert_eq!(error["reason"], "conflict");
    assert_eq!(error["pointer"], "/call");
    assert_eq!(ledger.state.issues[&number(ISSUE)].retries, 1);
}

#[test]
fn i5_a_stale_result_of_claim_with_a_call_keeps_dispatch_stale() {
    let (ledger, _) = claim_dispatched(&[]);
    let (branch, worktree) = names(&ledger);
    let stale = DispatchRef::new(wayloop_schemas::hash::Sha256::from_digest(&[3; 32]));
    let input = result_of(
        stale,
        InputName::StepResult,
        Body::Claim { branch, worktree },
        Some(call("claim")),
    );
    let decision = decide(&ledger.state, &input, &at());
    let refusal = serde_json::to_value(decision.refusal.as_deref().unwrap()).unwrap();
    assert_eq!(refusal["code"], "dispatch_stale");
}

#[test]
fn r49_the_resumption_of_r91_clears_the_counts_of_the_review_step() {
    // An issue at `review`, one lens completed and two dispatches of its pass, released without a
    // pull request while the base of its lane moved: the next claim resumes it at `build` (I2,
    // R91), and a later review step starts again from the first lens and a full reserve.
    let mut ledger = at_review(RiskTier::Contract, &[]);
    super::release(&mut ledger);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.lenses_completed = 1;
    issue.review_dispatches = 2;
    issue.base_moved = true;
    let again = claim(&mut ledger, SESSION_A);
    assert_eq!(selected(&ledger, &again), [TransitionId::I2]);
    accepted(&mut ledger, &again);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
    assert_eq!((issue.lenses_completed, issue.review_dispatches), (0, 0));
}
