//! The tests of `decide` for the steps, their results and their retries (task T6b, Tests first):
//! the lenses that R8 and R11 require by tier, read by `lens_not_expected` (I3), and the
//! verification reserve of a dispatch of `review` (R28, R29, AC79), moved from T6a.

use serde_json::json;
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::AgentIdentity;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::values::Lens;
use wayloop_schemas::event::{Cause, Event, EventPayload};
use wayloop_schemas::hash::{CommitSha, DispatchRef};
use wayloop_schemas::state::{HoldReason, IssueState, RiskTier};
use wayloop_schemas::value::{ActorId, ExecutorName, ProjectPath};

use super::super::super::config::LimitKey;
use super::super::super::model::ChangedPaths;
use super::super::super::rules::Cycle;
use super::super::super::transitions::TransitionId;
use super::super::super::view::lenses;
use super::super::{Input, Request};
use super::{
    ISSUE, Ledger, SESSION_A, accepted, answer, claim, command, configuration, issue_state, items,
    kinds, ledger_of, number, payload, refusal, selected, step,
};

/// The ledger of an area of `tier` with the issue at `review`, its `reanalysis` dispatched and
/// completed (one turn), and `verified_head` at a commit whose changed paths are recorded, so
/// that a dispatch of `review` passes `head_not_observed`.
pub(crate) fn at_review(tier: RiskTier, limits: &[(LimitKey, u64)]) -> Ledger {
    let mut c = configuration(limits);
    c.policy.areas = vec![
        serde_json::from_value(json!({"name": "core", "paths": ["src/"], "tier": tier})).unwrap(),
    ];
    let mut ledger = ledger_of(&c, &items());
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    for s in [IssueStep::Claim, IssueStep::Reanalysis] {
        let input = step(&mut ledger, s, None);
        let started = accepted(&mut ledger, &input);
        answer(&mut ledger, SESSION_A, &started[0], "step_completed");
    }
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
