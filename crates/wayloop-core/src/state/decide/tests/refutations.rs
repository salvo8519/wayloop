//! The tests of `decide` for the refutation of an item (task T6b, fourth part, Tests first): the
//! cases of AC1 for the row I52, with its priority over the row of its outcome, and the clauses of
//! AC101 that a result of a step before `review` decides: the return to the step that checked the
//! refuted item, the attempt counted only when that step is `build`, I12 at the limits of R27, and
//! the refutations that R71 refuses. The clauses of AC101 on a result of `review` wait for the
//! votes of SPEC-0008 (Q73), which the guards of its outcome row I13 read.

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::state::{HoldReason, IssueState, RiskTier};

use super::super::super::config::LimitKey;
use super::super::super::transitions::{ResultOutcome, TransitionId};
use super::super::super::view::ItemState;
use super::super::decide;
use super::reports::{define, evidence, first_error, rejected, result, ruling};
use super::{
    ISSUE, Ledger, SESSION_A, accepted, at, issue_state, kinds, number, payload, selected,
};

/// The agent of the tests that checked an item, other than the agents of the dispatches.
pub(crate) const CHECKER: (&str, &str) = ("codex", "agent-5");

/// The item `item` checked at `step` by the agent `(executor, holder)`.
fn checked(ledger: &mut Ledger, item: &str, step: &str, kind: &str, by: (&str, &str)) {
    ledger.push(
        "checklist_item_checked",
        Some(ISSUE),
        Some(SESSION_A),
        None,
        &json!({"item": item, "step": step, "evidence": evidence(kind),
            "by": {"executor": by.0, "holder": by.1}}),
    );
}

/// The marks of a result that refutes `item`.
fn refuting(item: &str) -> Value {
    json!({"marks": [{"item": item, "mark": "refuted", "reason": "The test asserts nothing."}]})
}

/// The issue at `step`, with `limits`, not dispatched, with C1 checked by `by`: at `build`, a
/// `test` item of `development` checked at `build`; at a step before it, a `requirement` item of
/// `exploration` checked at `reanalysis`. A seed of the conformance as well,
/// so that a refutation that R71 admits is within the depth of its search.
pub(crate) fn with_c1(step: IssueStep, limits: &[(LimitKey, u64)], by: (&str, &str)) -> Ledger {
    let mut ledger = super::reports::at_step(step, RiskTier::Substantial, limits);
    let (phase, kind, target, at) = if step == IssueStep::Build {
        (
            "development",
            "test",
            json!({"test": {"file": "tests/entries.rs", "name": "records_an_entry"},
                "covers": ["SPEC-0003/R1/AC1"]}),
            "build",
        )
    } else {
        (
            "exploration",
            "requirement",
            json!({"requirement": "SPEC-0003/R1"}),
            "reanalysis",
        )
    };
    define(&mut ledger, &[(phase, kind, target)]);
    checked(&mut ledger, "C1", at, kind, by);
    ledger
}

/// The event of the dispatch of `step` in `ledger`, to `verifier` when given.
fn dispatch(ledger: &mut Ledger, step: IssueStep, verifier: Option<(&str, &str)>) -> Started {
    let input = super::step(ledger, step, verifier);
    accepted(ledger, &input).remove(0)
}

/// The event of a dispatch.
type Started = wayloop_schemas::event::Event<wayloop_schemas::event::EventPayload>;

/// The issue at `counter_review`, dispatched to the verifier `(codex, agent-9)`, with C1 checked
/// at `reanalysis` by `(claude, agent-1)`.
fn counter_review_with_c1() -> (Ledger, Started) {
    let mut ledger = with_c1(IssueStep::CounterReview, &[], ("claude", "agent-1"));
    let started = dispatch(
        &mut ledger,
        IssueStep::CounterReview,
        Some(("codex", "agent-9")),
    );
    (ledger, started)
}

/// The issue at `build` with `limits`, dispatched to `(claude, agent-1)`, with C1 checked at
/// `build` by `by`.
fn build_with_c1(limits: &[(LimitKey, u64)], by: (&str, &str)) -> (Ledger, Started) {
    let mut ledger = with_c1(IssueStep::Build, limits, by);
    let started = dispatch(&mut ledger, IssueStep::Build, None);
    (ledger, started)
}

#[test]
fn ac1_i52_a_refutation_selects_i52_before_the_row_of_its_outcome() {
    // AC1, R55: the same result without its refutation selects I7; with it, I52 alone.
    let (ledger, started) = counter_review_with_c1();
    let plain = result(
        &started,
        ResultOutcome::Completed,
        &json!({}),
        Some(json!([])),
    );
    assert_eq!(selected(&ledger, &plain), [TransitionId::I7]);
    let refutes = result(
        &started,
        ResultOutcome::Completed,
        &refuting("C1"),
        Some(json!([])),
    );
    assert_eq!(selected(&ledger, &refutes), [TransitionId::I52]);
    let raised = result(
        &started,
        ResultOutcome::QuestionRaised,
        &json!({"marks": refuting("C1")["marks"],
            "question": super::reports::question("broken_plan", None)}),
        Some(json!([])),
    );
    assert_eq!(selected(&ledger, &raised), [TransitionId::I52]);
    // The column Recorded of I52 opens no gate: the question of a result that refutes is not
    // asked, since the issue returns to the step that does the work again.
    let mut ledger = ledger;
    let events = accepted(&mut ledger, &raised);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "checklist_item_refuted",
            "step_completed"
        ]
    );
    assert_eq!(payload(&events[2])["outcome"], "changes_requested");
    assert!(ledger.state.issues[&number(ISSUE)].holds.is_empty());
}

#[test]
fn ac101_a_refutation_returns_the_issue_to_the_step_that_checked_the_item() {
    // AC101, R71, R80, R92: an item of `exploration` refuted at `counter_review` returns the issue
    // to `reanalysis`, the item reopened, the dispatch closed, no attempt counted; the rulings
    // follow the call, the refutation is the last group of the checklist events, and
    // `step_completed` records `changes_requested`.
    let mut ledger = with_c1(IssueStep::CounterReview, &[], ("claude", "agent-1"));
    // C2, an item of a later phase checked by `checklist`, reopened with the refuted item (R71).
    define(
        &mut ledger,
        &[(
            "analysis_and_planning",
            "requirement",
            json!({"requirement": "SPEC-0003/R1"}),
        )],
    );
    checked(
        &mut ledger,
        "C2",
        "checklist",
        "requirement",
        ("claude", "agent-1"),
    );
    let started = dispatch(
        &mut ledger,
        IssueStep::CounterReview,
        Some(("codex", "agent-9")),
    );
    let mut document = refuting("C1");
    document["rulings"] = json!([ruling("K1")]);
    let input = result(
        &started,
        ResultOutcome::Completed,
        &document,
        Some(json!([])),
    );
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "checklist_item_refuted",
            "step_completed"
        ]
    );
    let refuted = payload(&events[2]);
    assert_eq!(refuted["item"], "C1");
    assert_eq!(
        refuted["by"],
        json!({"executor": "codex", "holder": "agent-9"})
    );
    let completed = payload(&events[3]);
    assert_eq!(completed["step"], "counter_review");
    assert_eq!(completed["outcome"], "changes_requested");
    assert_eq!(completed["skipped"], json!([]));
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::Reanalysis)
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.items[0].state, ItemState::Open);
    assert_eq!(
        issue.items[1].state,
        ItemState::Open,
        "the later phase reopened"
    );
    assert_eq!(issue.attempt, 1);
    assert!(issue.stage.dispatch().is_none());
}

#[test]
fn ac101_a_refutation_of_an_item_checked_at_build_counts_an_attempt() {
    // AC101, R26, R71: source `checklist`, no failing check or item, and the note names the
    // refuted item; the issue is at `build` at the next attempt.
    let (mut ledger, started) = build_with_c1(&[], CHECKER);
    let input = result(&started, ResultOutcome::Completed, &refuting("C1"), None);
    assert_eq!(selected(&ledger, &input), [TransitionId::I52]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "checklist_item_refuted",
            "step_completed",
            "attempt_failed"
        ]
    );
    let failed = payload(&events[3]);
    assert_eq!(failed["attempt"], 1);
    assert_eq!(failed["source"], "checklist");
    assert_eq!(failed["failing_checks"], json!([]));
    assert_eq!(failed["passing_checks"], json!([]));
    assert_eq!(failed["failing_items"], json!([]));
    assert_eq!(
        failed["note"]["first_error"],
        "The item C1 was refuted; its reason is in checklist_item_refuted."
    );
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Build));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.attempt, 2);
    assert_eq!(issue.items[0].state, ItemState::Open);
}

#[test]
fn ac101_a_refutation_at_the_limit_of_the_attempts_takes_i12() {
    // AC101, R27, I12: the events of I52 up to `attempt_failed`, then the question
    // `repeated_failure` and the hold.
    let (mut ledger, started) = build_with_c1(&[(LimitKey::Attempts, 1)], CHECKER);
    let input = result(&started, ResultOutcome::Completed, &refuting("C1"), None);
    // The selection takes I52; its effects count an attempt at the limits, so I12 decides in
    // its place with I52 as its failing row (`Transition::fails_at_the_limits`).
    assert_eq!(selected(&ledger, &input), [TransitionId::I52]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "checklist_item_refuted",
            "step_completed",
            "attempt_failed",
            "gate_opened",
            "issue_blocked"
        ]
    );
    assert_eq!(payload(&events[3])["source"], "checklist");
    assert_eq!(
        payload(&events[4])["question"]["category"],
        "repeated_failure"
    );
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Build));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(issue.holds_reason(HoldReason::Question));
}

#[test]
fn ac101_a_refutation_that_r71_refuses_is_rejected_and_reopens_nothing() {
    // AC101, R71: a result of `build` by the agent that checked the item, a refutation of an
    // item that `verify` confirmed outside `review`, and of an open item, are each rejected with
    // `checklist_item_invalid` and the reason `state` at the item of the mark, once per mark.
    let (ledger, started) = build_with_c1(&[], ("claude", "agent-1"));
    let input = result(&started, ResultOutcome::Completed, &refuting("C1"), None);
    assert_eq!(selected(&ledger, &input), [TransitionId::I52]);
    let events = decide(&ledger.state, &input, &at()).events;
    assert_eq!(
        kinds(&events),
        ["executor_call_recorded", "result_rejected"]
    );
    assert_eq!(
        rejected(&events),
        [(
            "checklist_item_invalid".to_owned(),
            "state".to_owned(),
            "/marks/0/item".to_owned()
        )]
    );
    let (mut confirmed, started) = build_with_c1(&[], CHECKER);
    confirmed.push(
        "checklist_item_confirmed",
        Some(ISSUE),
        Some(SESSION_A),
        None,
        &json!({"item": "C1", "source": "engine", "head_sha": super::reports::sha('a')}),
    );
    let input = result(&started, ResultOutcome::Completed, &refuting("C1"), None);
    let mut ledger = confirmed;
    let events = accepted(&mut ledger, &input);
    assert_eq!(first_error(&events)["code"], "checklist_item_invalid");
    assert_eq!(first_error(&events)["pointer"], "/marks/0/item");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.items[0].state, ItemState::Confirmed);
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Build));
    assert_eq!(issue.attempt, 1);
}

/// The issue at `review`, not dispatched, with C1, a `requirement` item of
/// `analysis_and_planning` checked at `checklist` by `(claude, agent-1)`: a seed of the
/// conformance, so that a verifier of `review` refutes it with a question (I52 through I27).
pub(crate) fn review_with_c1() -> Ledger {
    let mut ledger = super::steps::at_review(RiskTier::Substantial, &[]);
    define(
        &mut ledger,
        &[(
            "analysis_and_planning",
            "requirement",
            json!({"requirement": "SPEC-0003/R1"}),
        )],
    );
    checked(
        &mut ledger,
        "C1",
        "checklist",
        "requirement",
        ("claude", "agent-1"),
    );
    ledger
}

/// The issue at `review`, dispatched to the verifier `(codex, agent-7)`, with C1 of
/// `analysis_and_planning` checked at `checklist`, C2 of `development` checked at `build` and C3,
/// a `requirement` item of `review`, checked by the work of `build`, all by `(claude, agent-1)`;
/// C1 and C3 are due at the dispatch (R70).
fn review_with_items() -> (Ledger, Started) {
    let mut ledger = super::steps::at_review(RiskTier::Substantial, &[]);
    let requirement = json!({"requirement": "SPEC-0003/R1"});
    define(
        &mut ledger,
        &[
            ("analysis_and_planning", "requirement", requirement.clone()),
            (
                "development",
                "test",
                json!({"test": {"file": "tests/entries.rs", "name": "records_an_entry"},
                    "covers": ["SPEC-0003/R1/AC1"]}),
            ),
            ("review", "requirement", requirement),
        ],
    );
    let agent = ("claude", "agent-1");
    checked(&mut ledger, "C1", "checklist", "requirement", agent);
    checked(&mut ledger, "C2", "build", "test", agent);
    checked(&mut ledger, "C3", "build", "requirement", agent);
    let started = super::reports::review_dispatched(&mut ledger);
    assert_eq!(payload(&started)["items_due"], json!(["C1", "C3"]));
    (ledger, started)
}

#[test]
fn ac101_a_question_of_review_that_refutes_returns_the_issue_to_checklist() {
    // AC101, R71: a result of `review` with the outcome `question_raised` is judged by the guards
    // of I27, which read no vote; refuting C1, checked at `checklist`, it returns the issue to
    // `checklist`: `verified_head` cleared, the verifiers of the review step forgotten, C1 and
    // every item of `development` and `review` reopened, no attempt counted, no gate opened.
    let (mut ledger, started) = review_with_items();
    let document = json!({"marks": [
            {"item": "C1", "mark": "refuted", "reason": "The plan misses a requirement."},
            {"item": "C3", "mark": "confirmed"}],
        "question": super::reports::question("broken_plan", None)});
    let input = result(&started, ResultOutcome::QuestionRaised, &document, None);
    assert_eq!(selected(&ledger, &input), [TransitionId::I52]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "checklist_item_confirmed",
            "checklist_item_refuted",
            "step_completed"
        ]
    );
    assert_eq!(payload(&events[3])["outcome"], "changes_requested");
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Checklist));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.verified_head, None);
    assert_eq!(issue.verifiers.len(), 0);
    assert!(issue.items.iter().all(|i| i.state == ItemState::Open));
    assert_eq!(issue.attempt, 1);
    assert!(issue.holds.is_empty());
}

#[test]
fn q73_a_completed_result_of_review_that_refutes_waits_for_the_votes() {
    // Q73: a completed result of `review` is judged by the guards of I13, which read the votes
    // that SPEC-0008 adds; until then it is refused as an internal error that names those guards,
    // never decided by a guess.
    let (ledger, started) = review_with_items();
    let document = json!({"marks": [
        {"item": "C1", "mark": "refuted", "reason": "The plan misses a requirement."},
        {"item": "C3", "mark": "confirmed"}]});
    let input = result(&started, ResultOutcome::Completed, &document, None);
    assert_eq!(selected(&ledger, &input), [TransitionId::I52]);
    let decision = decide(&ledger.state, &input, &at());
    assert_eq!(decision.events.len(), 0);
    let refusal = serde_json::to_value(&*decision.refusal.unwrap()).unwrap();
    assert_eq!(refusal["errors"][0]["reason"], "internal");
    let message = refusal["errors"][0]["message"].as_str().unwrap();
    assert!(message.contains("vote_missing"), "{message}");
    assert!(message.contains("SPEC-0008"), "{message}");
}

#[test]
fn r6_two_guards_of_one_code_give_its_errors_once() {
    // R6, R71: the guard of the items of the prefix and the guard of R71 share the code
    // `checklist_item_invalid`; `result_rejected` lists each entry once, in the order of the marks.
    let (mut ledger, started) = build_with_c1(&[], ("claude", "agent-1"));
    define(
        &mut ledger,
        &[("exploration", "file", json!({"path": "src/lib.rs"}))],
    );
    let document = json!({"marks": [
        {"item": "C1", "mark": "refuted", "reason": "The test asserts nothing."},
        {"item": "C2", "mark": "checked", "evidence": evidence("file")}]});
    let input = result(&started, ResultOutcome::Completed, &document, None);
    let events = decide(&ledger.state, &input, &at()).events;
    assert_eq!(
        rejected(&events),
        [
            (
                "checklist_item_invalid".to_owned(),
                "state".to_owned(),
                "/marks/0/item".to_owned()
            ),
            (
                "checklist_item_invalid".to_owned(),
                "state".to_owned(),
                "/marks/1/item".to_owned()
            ),
        ]
    );
}

#[test]
fn r56_the_invariants_hold_after_every_event_of_a_refutation() {
    // R56, AC56 (#528, review of pull request 536, R1): the invariants hold after every event
    // `apply` folds, also between `checklist_item_refuted` and the `step_completed` that returns
    // the issue, while `refuted` names the item.
    let (mut ledger, started) = counter_review_with_c1();
    let refutes = result(
        &started,
        ResultOutcome::Completed,
        &refuting("C1"),
        Some(json!([])),
    );
    let mut state = ledger.state.clone();
    let events = accepted(&mut ledger, &refutes);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "checklist_item_refuted",
            "step_completed"
        ]
    );
    for event in &events {
        state = super::super::super::apply::apply(state, event);
        assert_eq!(state.check_invariants(), Ok(()), "{}", event.kind.id());
    }
}
