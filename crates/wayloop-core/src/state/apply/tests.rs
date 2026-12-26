//! The tests of `apply`, the state and its invariants (task T5, Tests first): the invariants on
//! states built by hand (AC56), `apply` of every kind on the initial state, on an unknown issue
//! and on sequences with an event removed or repeated (AC57), the rule of `seen_checks` and the
//! growth of `heads`, and the projection of the states a cycle reaches (plan rule 10).

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::{Event, EventPayload};
use wayloop_schemas::state::{HoldReason, IssueState};
use wayloop_schemas::value::{IssueNumber, ToolName};

use super::super::explore::model::possible;
use super::super::invariants::{Broken, Invariant};
use super::super::model::{Checkout, Dispatch, Hold, Issue, MergeGate, Stage, State};
use super::super::rules::Cycle;
use super::super::transitions::Source;
use super::super::view::{Head, InputView, ItemState, ItemView};
use super::apply;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::hash::DispatchRef;

/// The issue of the tests.
const ISSUE: u64 = 12;

/// Three commits of the branch of the issue.
const A: &str = "3f1c2a9b7d4e5f60718293a4b5c6d7e8f9012345";
const B: &str = "9a8b7c6d5e4f30211203f4e5d6c7b8a9f0e1d2c3";
const C: &str = "c0ffee1234567890abcdef1234567890abcdef12";

/// A hash of 64 lower-case hexadecimal digits, distinct for each `n`.
fn hash(n: u64) -> String {
    format!("{n:064x}")
}

/// The commit `text`.
fn sha(text: &str) -> wayloop_schemas::hash::CommitSha {
    wayloop_schemas::hash::CommitSha::parse(text).unwrap()
}

/// The issue number of the tests.
fn issue_number() -> IssueNumber {
    serde_json::from_value(json!(ISSUE)).unwrap()
}

/// An event of `kind` with `payload`, at `seq`, about the issue of the tests when `issue`,
/// caused by `cause` (a member of the header or `null`), read through the closed enum.
fn event(seq: u64, kind: &str, issue: bool, cause: &Value, payload: &Value) -> Event<EventPayload> {
    try_event(seq, kind, issue, cause, payload).unwrap_or_else(|error| panic!("{kind}: {error}"))
}

/// [`event`], or the error of reading it: a kind about one issue is refused without one.
fn try_event(
    seq: u64,
    kind: &str,
    issue: bool,
    cause: &Value,
    payload: &Value,
) -> Result<Event<EventPayload>, serde_json::Error> {
    let mut e = json!({
        "seq": seq, "kind": kind, "schema_version": 1, "recorded_at": "2027-01-15T17:42:00Z",
        "actor": {"kind": "engine", "id": "wayloop"}, "session": "session-5b0c7a1e-2027-01-15-01",
        "payload": payload, "prev_hash": hash(seq), "hash": hash(seq + 1)
    });
    if issue {
        e["issue"] = json!(ISSUE);
    }
    if let Value::Object(members) = cause {
        for (k, v) in members {
            e[k] = v.clone();
        }
    }
    EventPayload::read(&e)
}

/// A cause of the class result.
fn result() -> Value {
    json!({"dispatch": hash(999)})
}

/// A cause of the class command.
fn command() -> Value {
    json!({"input_hash": hash(998)})
}

/// A cause of the class observation, distinct for each `n`.
fn observed(n: u64) -> Value {
    json!({"external_id": format!("observation:{n}")})
}

/// The note of a failed attempt.
fn note() -> Value {
    json!({"tried": "t", "failed": "f", "first_error": "e", "next": "n"})
}

/// One payload of every kind this version registers, with the cause its rows give it.
#[expect(clippy::too_many_lines, reason = "one sample per kind of the registry")]
fn every_kind() -> Vec<(&'static str, Value, Value)> {
    let none = Value::Null;
    vec![
        (
            "approval_recorded",
            command(),
            json!({"approves": "gate", "gate": hash(5), "decision": "approve", "by": "@salvo8519"}),
        ),
        (
            "artifact_status_changed",
            none.clone(),
            json!({"artifact": "TASK-0001", "from": "approved", "to": "implementing"}),
        ),
        (
            "attempt_failed",
            result(),
            json!({"attempt": 1, "source": "verification", "failing_checks": ["rust"], "passing_checks": [], "failing_items": [], "note": note()}),
        ),
        (
            "branch_changes_observed",
            observed(1),
            json!({"branch": "feat/12-x", "head_sha": A, "part": 1, "parts": 1, "paths": ["src/lib.rs"], "status_changes": []}),
        ),
        (
            "budget_exhausted",
            none.clone(),
            json!({"scope": {"kind": "sprint", "id": "S01"}, "budget": 10, "provider_tokens": 10}),
        ),
        (
            "budget_restored",
            none.clone(),
            json!({"scope": {"kind": "sprint", "id": "S01"}, "budget": 20, "provider_tokens": 10}),
        ),
        (
            "checklist_item_checked",
            result(),
            json!({"item": "C1", "step": "build", "by": {"executor": "fake", "holder": "agent-1"}, "evidence": {"form": "head_sha", "head_sha": A}}),
        ),
        (
            "checklist_item_confirmed",
            result(),
            json!({"item": "C1", "source": "engine", "head_sha": A}),
        ),
        (
            "checklist_item_refuted",
            result(),
            json!({"item": "C1", "by": {"executor": "fake", "holder": "agent-2"}, "reason": "Wrong."}),
        ),
        (
            "checklist_items_defined",
            result(),
            json!({"items": [{"id": "C1", "phase": "development", "kind": "command", "check": "rust"}]}),
        ),
        (
            "checkout_acquired",
            command(),
            json!({"holder": "agent-1", "executor": "fake", "branch": "feat/12-x", "worktree": "wayloop-12"}),
        ),
        (
            "checkout_released",
            none.clone(),
            json!({"holder": "agent-1", "reason": "lease_expired", "lease_ended_at": "2027-01-15T17:40:00Z"}),
        ),
        (
            "coverage_planned",
            none.clone(),
            json!({"specification": "SPEC-0001", "units": ["SPEC-0001/R1/AC1"]}),
        ),
        (
            "coverage_verdict",
            result(),
            json!({"unit": "SPEC-0001/R1/AC1", "lens": "proof", "verdict": "covered", "commit": A, "dirty": false, "citations": [{"role": "test", "file": "tests/a.rs", "line": 1, "end_line": 2}]}),
        ),
        (
            "executor_call_recorded",
            result(),
            json!({"role": "implementer", "executor": "fake", "model": "m", "effort": "high", "step": "build", "phase": "delivery", "model_turns": 1, "tokens_in": 10, "tokens_out": 5, "duration_ms": 1, "cost_source": "none"}),
        ),
        ("gate_bypassed", observed(2), json!({"merge_commit": C})),
        ("gate_opened", none.clone(), json!({"kind": "merge"})),
        (
            "gate_resolved",
            observed(3),
            json!({"gate": hash(5), "resolution": "approved", "by": "@salvo8519"}),
        ),
        (
            "gate_waived",
            none.clone(),
            json!({"kind": "merge", "tier": "small", "profile": "supervised", "critical": false, "policy_revision": hash(7), "policy_approved_by": "@salvo8519"}),
        ),
        (
            "gate_withdrawn",
            none.clone(),
            json!({"gate": hash(5), "reason": "head_changed"}),
        ),
        (
            "handover_recorded",
            command(),
            json!({"record": {"branch": "feat/12-x", "executor": "fake", "files_touched": [], "holder": "agent-1", "id": "HANDOVER-12-1", "issue": ISSUE, "kind": "handover", "next_step": "Go on.", "not_done": [], "open_questions": [], "recorded_at": "2027-01-15T13:42:00Z", "rulings": [], "schema_version": 1, "session": "session-5b0c7a1e-2027-01-15-01", "step": "build", "task": "TASK-0001", "tokens": 10}}),
        ),
        (
            "hold_removed",
            Value::Null,
            json!({"reason": "turn_limit", "issue_state": "build"}),
        ),
        (
            "input_ignored",
            observed(4),
            json!({"input": "pull_request_synchronized", "code": "head_unchanged"}),
        ),
        (
            "issue_blocked",
            none.clone(),
            json!({"reason": "turn_limit"}),
        ),
        (
            "issue_done",
            none.clone(),
            json!({"pull_request": 31, "merge_commit": C}),
        ),
        (
            "issue_unblocked",
            none.clone(),
            json!({"resumed_at": "build"}),
        ),
        ("lease_renewed", command(), json!({})),
        (
            "ledger_created",
            command(),
            json!({"canonicalization": "rfc8785", "format_version": 1, "hash_algorithm": "sha256", "ledger_id": "5b0c7a1e-3d4f-4e8a-9b2c-6d1e0f3a7b54", "line_limit_bytes": 65536, "min_engine_version": "0.1.0"}),
        ),
        ("limits_set", command(), limits()),
        (
            "min_engine_version_raised",
            none.clone(),
            json!({"min_engine_version": "0.2.0", "kind": "issue_done", "schema_version": 1}),
        ),
        ("plan_observed", observed(5), plan()),
        ("policy_set", command(), policy(&[])),
        (
            "pull_request_checks_completed",
            observed(6),
            json!({"number": 31, "head_sha": A, "suite": "1", "checks": [{"name": "rust", "conclusion": "success"}]}),
        ),
        (
            "pull_request_closed",
            observed(7),
            json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "closed_at": "2027-01-15T17:41:00Z", "occurrence": 1}),
        ),
        (
            "pull_request_merged",
            observed(8),
            json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "merge_commit": C, "merged_at": "2027-01-15T17:41:00Z", "merged_by": "@salvo8519"}),
        ),
        (
            "pull_request_opened",
            observed(9),
            json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "title": "feat(core): x", "closing_issues": [12]}),
        ),
        (
            "pull_request_reopened",
            observed(10),
            json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "reopened_at": "2027-01-15T17:41:00Z", "occurrence": 1}),
        ),
        (
            "pull_request_review_submitted",
            observed(11),
            json!({"number": 31, "head_sha": A, "reviewer": "@salvo8519", "state": "approved"}),
        ),
        (
            "pull_request_synchronized",
            observed(12),
            json!({"number": 31, "branch": "feat/12-x", "head_sha": B, "previous_head_sha": A}),
        ),
        (
            "question_answered",
            observed(13),
            json!({"gate": hash(5), "text": "Retry.", "option": "retry", "by": "@salvo8519"}),
        ),
        (
            "reconciliation_required",
            none.clone(),
            json!({"code": "lane_occupied"}),
        ),
        (
            "result_rejected",
            result(),
            json!({"step": "build", "errors": [], "errors_omitted": 0}),
        ),
        (
            "ruling_recorded",
            result(),
            json!({"decision": "D.", "reason": "R.", "cost_if_wrong": "C."}),
        ),
        ("session_ended", command(), json!({"outcome": "completed"})),
        (
            "session_started",
            command(),
            json!({"holder": "agent-1", "executor": "fake", "mode": "unattended"}),
        ),
        (
            "step_completed",
            result(),
            json!({"step": "verify", "outcome": "completed", "skipped": [], "head_sha": A}),
        ),
        (
            "step_failed",
            result(),
            json!({"step": "build", "cause": "error", "retries": 2}),
        ),
        (
            "step_retried",
            result(),
            json!({"step": "build", "error": "timeout", "retries": 1}),
        ),
        (
            "step_started",
            command(),
            json!({"step": "build", "turn": true, "attempt": 1}),
        ),
        (
            "torn_tail_discarded",
            none,
            json!({"bytes": 3, "file": "wayloop/ledger/000000000000.jsonl", "sha256": hash(3)}),
        ),
    ]
}

/// A `limits_set` payload.
fn limits() -> Value {
    json!({"approved_by": "@salvo8519", "approvers": ["@salvo8519"],
        "budgets": {"council": 1_000_000, "issue": 2_000_000, "milestone": 10_000_000, "planning": 500_000, "sprint": 3_000_000},
        "ledger_budgets": {"handover": 1200, "issue": 2000, "milestone": 4000, "session": 1500},
        "limits": {"attempts": 3, "checks_wait_minutes": 60, "executor_retries": 2, "lease_minutes": 120,
            "question_min_redo_turns": 3, "questions_per_issue": 3, "same_failure": 2, "turns_per_issue": 20,
            "waived_roadmap_changes": 3}})
}

/// A `policy_set` payload with one required check, `rust`, and the skips `skips`.
fn policy(skips: &[Value]) -> Value {
    json!({"approved_by": "@salvo8519", "areas": [{"name": "core", "paths": ["src/"], "tier": "substantial"}],
        "autonomy_profile": "supervised", "kept_gates": [], "path_tiers": [{"pattern": "docs/", "tier": "small"}],
        "policy_revision": hash(77), "project_name": "wayloop", "required_checks": ["rust"],
        "security_sensitive_paths": ["wayloop.toml"], "skips": skips, "verify_checks": ["rust"],
        "waived_gates": []})
}

/// A `plan_observed` payload with the task of the issue of the tests.
fn plan() -> Value {
    json!({"items": [{"id": "M1", "status": "approved", "type": "milestone"},
        {"area": "core", "id": "EPIC-0001", "milestone": "M1", "status": "approved", "type": "epic"},
        {"area": "core", "depends_on": [], "epic": "EPIC-0001", "id": "TASK-0001", "issue": ISSUE,
         "milestone": "M1", "title": "Record a time entry", "specification": [{"requirements": ["R1"], "spec": "SPEC-0001"}],
         "status": "approved", "type": "task"}],
        "part": 1, "parts": 1, "plan_sha256": hash(66)})
}

/// The events of `script`, numbered from 0, each about the issue of the tests unless its kind
/// is one of the configuration or the session.
fn numbered(script: &[(&str, Value, Value)]) -> Vec<Event<EventPayload>> {
    let no_issue = [
        "limits_set",
        "policy_set",
        "plan_observed",
        "session_started",
        "session_ended",
        "ledger_created",
        "coverage_planned",
    ];
    script
        .iter()
        .zip(0..)
        .map(|((kind, cause, payload), seq)| {
            event(seq, kind, !no_issue.contains(kind), cause, payload)
        })
        .collect()
}

/// The state after `events`.
fn folded(events: &[Event<EventPayload>]) -> State {
    events.iter().fold(State::default(), apply)
}

/// The issue of the tests in `state`.
fn issue(state: &State) -> &Issue {
    &state.issues[&issue_number()]
}

/// The configuration, the plan, a session and a checkout: the issue at `claim`.
fn claimed() -> Vec<(&'static str, Value, Value)> {
    vec![
        ("limits_set", command(), limits()),
        ("policy_set", command(), policy(&[])),
        (
            "coverage_planned",
            Value::Null,
            json!({"specification": "SPEC-0001", "units": ["SPEC-0001/R1/AC1"]}),
        ),
        ("plan_observed", observed(100), plan()),
        (
            "session_started",
            command(),
            json!({"holder": "agent-1", "executor": "fake", "mode": "unattended"}),
        ),
        (
            "checkout_acquired",
            command(),
            json!({"holder": "agent-1", "executor": "fake", "branch": "feat/12-x", "worktree": "wayloop-12"}),
        ),
    ]
}

/// The dispatch and the result of `step`, completed, `skipped` after it, with `head` for
/// `verify` and `pull_request`.
fn step(
    step: &str,
    skipped: &[&str],
    head: Option<&str>,
    lens: Option<&str>,
) -> Vec<(&'static str, Value, Value)> {
    let mut started = json!({"step": step, "turn": true, "attempt": 1});
    if let Some(lens) = lens {
        started["lens"] = json!(lens);
        started["verifier"] = json!({"executor": "fake", "holder": "agent-2"});
    }
    let mut completed = json!({"step": step, "outcome": "completed", "skipped": skipped});
    if let Some(head) = head {
        completed["head_sha"] = json!(head);
    }
    vec![
        ("step_started", command(), started),
        ("step_completed", result(), completed),
    ]
}

/// A cycle that `decide` would record, from the configuration to `done`: every step completed,
/// `verify` at the head `A`, the changed paths observed there, one lens of `review`, the pull
/// request opened at `A`, its required check green, the merge gate opened and approved, the
/// merge (I1, I3, I5 to I10, I13, I15, I16, G2, I18).
fn cycle() -> Vec<(&'static str, Value, Value)> {
    let mut script = claimed();
    for s in [
        "claim",
        "reanalysis",
        "counter_review",
        "checklist",
        "build",
    ] {
        script.extend(step(s, &[], None, None));
    }
    script.extend(step("verify", &[], Some(A), None));
    script.push(("branch_changes_observed", observed(101), json!({"branch": "feat/12-x", "head_sha": A, "part": 1, "parts": 1, "paths": ["src/lib.rs"], "status_changes": []})));
    script.extend(step("review", &[], None, Some("proof")));
    script.push((
        "step_started",
        command(),
        json!({"step": "pull_request", "turn": true, "attempt": 1}),
    ));
    script.push((
        "pull_request_opened",
        observed(102),
        json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "title": "feat(core): x", "closing_issues": [12]}),
    ));
    script.push((
        "step_completed",
        result(),
        json!({"step": "pull_request", "outcome": "completed", "skipped": [], "head_sha": A}),
    ));
    script.push((
        "checkout_released",
        Value::Null,
        json!({"holder": "agent-1", "reason": "awaiting_checks"}),
    ));
    script.push(("pull_request_checks_completed", observed(103), json!({"number": 31, "head_sha": A, "suite": "1", "checks": [{"name": "rust", "conclusion": "success"}]})));
    script.push(("gate_opened", Value::Null, json!({"kind": "merge"})));
    script.push((
        "gate_resolved",
        observed(104),
        json!({"gate": hash(0), "resolution": "approved", "by": "@salvo8519"}),
    ));
    script.push(("pull_request_merged", observed(105), json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "merge_commit": C, "merged_at": "2027-01-15T17:41:00Z", "merged_by": "@salvo8519"})));
    script.push((
        "issue_done",
        Value::Null,
        json!({"pull_request": 31, "merge_commit": C}),
    ));
    script.push(("session_ended", command(), json!({"outcome": "completed"})));
    script
}

/// The events of [`cycle`], the gate approved by the hash of its own `gate_opened`.
fn cycle_events() -> Vec<Event<EventPayload>> {
    let script = cycle();
    let opened = script
        .iter()
        .position(|(k, _, _)| *k == "gate_opened")
        .unwrap() as u64;
    let mut script = script;
    if let Some(resolved) = script.iter_mut().find(|(k, _, _)| *k == "gate_resolved") {
        resolved.2["gate"] = json!(hash(opened + 1));
    }
    numbered(&script)
}

#[test]
fn apply_of_every_kind_on_the_initial_state_returns_a_state() {
    // AC57: every kind, on the initial state, for an issue the state does not know and for no
    // issue, returns a state and never panics; the samples cover every kind of the registry.
    let samples = every_kind();
    let mut kinds: Vec<&str> = samples.iter().map(|(k, _, _)| *k).collect();
    kinds.sort_unstable();
    let registered: Vec<String> = EventPayload::KINDS
        .iter()
        .map(|k| k.id().to_owned())
        .collect();
    assert_eq!(kinds, registered);
    for (kind, cause, payload) in &samples {
        assert!(try_event(0, kind, true, cause, payload).is_ok(), "{kind}");
        for about_issue in [true, false] {
            let Ok(e) = try_event(0, kind, about_issue, cause, payload) else {
                continue;
            };
            let state = apply(State::default(), &e);
            assert_eq!(state.last.as_ref().map(|l| l.seq), Some(e.seq), "{kind}");
        }
    }
}

#[test]
fn every_kind_applies_at_every_state_of_the_cycle_without_panic() {
    // AC57: whatever the state an event meets, `apply` returns a state.
    let events = cycle_events();
    let samples = every_kind();
    for at in 0..=events.len() {
        let state = folded(&events[..at]);
        for (kind, cause, payload) in &samples {
            let e = event(at as u64, kind, true, cause, payload);
            let _ = apply(state.clone(), &e);
        }
    }
}

#[test]
fn the_release_of_an_absent_checkout_and_an_unknown_issue_change_no_other_issue() {
    // R57: a release of a checkout that is absent is a fact like any other.
    let released = event(
        0,
        "checkout_released",
        true,
        &Value::Null,
        &json!({"holder": "agent-1", "reason": "handed_over"}),
    );
    let state = apply(State::default(), &released);
    assert_eq!(issue(&state).stage, Stage::Open { checkout: None });
    assert_eq!(state.issues.len(), 1);
    state.check_invariants().unwrap();
}

#[test]
fn a_cycle_reaches_done_with_every_invariant_after_each_event() {
    // AC56: the invariants hold after each event of a sequence that `decide` records, and the
    // projection of every state reached is a model state of the enumeration of T15 (plan rule
    // 10, Model).
    let events = cycle_events();
    let mut state = State::default();
    let mut states = Vec::new();
    for e in &events {
        state = apply(state, e);
        state
            .check_invariants()
            .unwrap_or_else(|b| panic!("{:?}: {b:?}", e.kind));
        if let Some(view) = state.view(issue_number()) {
            let source = Source::Issue(view.state);
            assert!(
                possible(source, &view, &InputView::new(InputName::IssueClosed)),
                "{:?}: {view:?}",
                e.kind
            );
            states.push(view.state);
        }
    }
    let step = |s| IssueState::Step(s);
    for expected in [
        step(IssueStep::Claim),
        step(IssueStep::Reanalysis),
        step(IssueStep::CounterReview),
        step(IssueStep::Checklist),
        step(IssueStep::Build),
        step(IssueStep::Verify),
        step(IssueStep::Review),
        step(IssueStep::PullRequest),
        step(IssueStep::Merge),
        IssueState::Done,
    ] {
        assert!(
            states.contains(&expected),
            "{expected:?} never reached: {states:?}"
        );
    }
    let done = issue(&state);
    assert_eq!(done.state(), IssueState::Done);
    assert!(done.holds.is_empty());
    assert_eq!(done.turns, 8);
}

#[test]
fn a_sequence_with_an_event_removed_or_repeated_still_applies() {
    // AC57: the same sequence with one event removed or repeated returns a state, never a
    // panic; only the loader guarantees that each event is applied once.
    let events = cycle_events();
    for at in 0..events.len() {
        let mut removed = events.clone();
        removed.remove(at);
        let _ = folded(&removed);
        let mut repeated = events.clone();
        repeated.insert(at, events[at].clone());
        let _ = folded(&repeated);
    }
}

/// The issue with a pull request opened at `A` and a session, at `pull_request` with no
/// dispatch: the events up to the `checkout_released` of [`cycle`].
fn at_pull_request() -> Vec<(&'static str, Value, Value)> {
    let script = cycle();
    let end = script
        .iter()
        .position(|(k, _, _)| *k == "checkout_released")
        .unwrap();
    script[..=end].to_vec()
}

/// A check run of `rust` at `head` with `conclusion`.
fn run(n: u64, head: &str, conclusion: &str) -> (&'static str, Value, Value) {
    (
        "pull_request_checks_completed",
        observed(200 + n),
        json!({"number": 31, "head_sha": head, "suite": n.to_string(), "checks": [{"name": "rust", "conclusion": conclusion}]}),
    )
}

/// A push observed on the pull request, from `from` to `to`.
fn sync(n: u64, from: &str, to: &str) -> (&'static str, Value, Value) {
    (
        "pull_request_synchronized",
        observed(300 + n),
        json!({"number": 31, "branch": "feat/12-x", "head_sha": to, "previous_head_sha": from}),
    )
}

/// The conclusion of `rust` in `checks`.
fn rust(checks: &super::super::model::Checks) -> Option<CheckConclusion> {
    checks.get(&ToolName::new("rust")).copied()
}

#[test]
fn a_force_push_back_restores_the_conclusions_kept_for_the_returning_head() {
    // Final check 5: `checks` kept in `seen_checks` at the head it replaces, then taken back
    // when that head returns, so that no issue waits for checks a CI will not run again.
    let mut script = at_pull_request();
    script.push(run(1, A, "success"));
    script.push(sync(1, A, B));
    script.push(sync(2, B, A));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    let pr = i.pull_request.as_ref().unwrap();
    let (a, b) = (i.head_index[&sha(A)], i.head_index[&sha(B)]);
    assert_eq!(pr.heads.as_slice(), [a, b, a]);
    assert_eq!(pr.head, a);
    assert_eq!(rust(&i.checks), Some(CheckConclusion::Success));
    assert!(pr.seen_checks.contains_key(&b) && !pr.seen_checks.contains_key(&a));
    state.check_invariants().unwrap();
}

#[test]
fn a_check_run_at_a_stale_head_is_kept_in_seen_checks_at_that_head() {
    // I23 (final check 6): the run at a head of `heads` other than the recorded head is applied
    // to `seen_checks` at that head, and the recorded checks do not change.
    let mut script = at_pull_request();
    script.push(sync(1, A, B));
    script.push(run(1, A, "failure"));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    let a = i.head_index[&sha(A)];
    let pr = i.pull_request.as_ref().unwrap();
    assert_eq!(rust(&pr.seen_checks[&a]), Some(CheckConclusion::Failure));
    assert_eq!(rust(&i.checks), None);
}

#[test]
fn a_sync_at_the_recorded_head_appends_nothing_and_a_cancelled_run_changes_nothing() {
    // `head_unchanged`: nothing appended; R38: a `cancelled` conclusion leaves the entry.
    let mut script = at_pull_request();
    script.push(run(1, A, "success"));
    script.push(sync(1, B, A));
    script.push(run(2, A, "cancelled"));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    assert_eq!(i.pull_request.as_ref().unwrap().heads.as_slice().len(), 1);
    assert_eq!(rust(&i.checks), Some(CheckConclusion::Success));
}

#[test]
fn the_runs_at_a_head_not_yet_observed_are_applied_when_it_is_recorded() {
    // I47 then the rule of `seen_checks`: the conclusions of `pending_checks` at the head are
    // applied over the checks it gets, and its entry is removed.
    let mut script = at_pull_request();
    script.push(run(1, B, "success"));
    script.push(sync(1, A, B));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    assert_eq!(rust(&i.checks), Some(CheckConclusion::Success));
    assert!(i.pending_checks.is_empty());
}

#[test]
fn heads_grow_by_one_entry_per_recorded_head_and_seen_checks_by_distinct_heads() {
    // The growth is linear in the observed heads: one entry of `heads` per recorded head, at
    // most one entry of `seen_checks` per distinct head.
    let mut script = at_pull_request();
    let pushes: usize = 60;
    for n in 0..pushes as u64 {
        let (from, to) = if n % 2 == 0 { (A, B) } else { (B, A) };
        script.push(run(n, from, "success"));
        script.push(sync(n, from, to));
    }
    let state = folded(&numbered(&script));
    let pr = issue(&state).pull_request.clone().unwrap();
    assert_eq!(pr.heads.as_slice().len(), 1 + pushes);
    assert!(pr.seen_checks.len() <= 2);
    assert_eq!(issue(&state).shas.len(), 2);
    state.check_invariants().unwrap();
}

#[test]
fn a_push_after_verify_at_pull_request_runs_the_shared_move_of_i39() {
    // Section The functions of the core: at `pull_request` with no dispatch, `head_pending`
    // false and `moved_after_verify`, the issue returns to `verify` with `verified_head`
    // cleared, written once after every event.
    let mut script = at_pull_request();
    script.push(sync(1, A, B));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.verified_head, None);
    state.check_invariants().unwrap();
}

#[test]
fn a_pull_request_closed_then_reopened_at_a_new_head_is_restored_with_its_head_recorded() {
    // I25 then I26: the pull request kept in `closed_pull_request` with its hold (invariant 9),
    // restored by the reopen, which records its new head by the rule of `seen_checks`.
    let mut script = at_pull_request();
    script.push(run(1, A, "success"));
    script.push(("pull_request_closed", observed(400), json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "closed_at": "2027-01-15T17:41:00Z", "occurrence": 1})));
    script.push((
        "issue_blocked",
        Value::Null,
        json!({"reason": "pull_request_closed"}),
    ));
    let closed = folded(&numbered(&script));
    let i = issue(&closed);
    assert!(i.pull_request.is_none() && i.closed_pull_request.is_some());
    closed.check_invariants().unwrap();
    script.push(("pull_request_reopened", observed(401), json!({"number": 31, "branch": "feat/12-x", "head_sha": B, "reopened_at": "2027-01-15T17:42:00Z", "occurrence": 1})));
    let reopened = folded(&numbered(&script));
    let i = issue(&reopened);
    let pr = i.pull_request.as_ref().unwrap();
    assert_eq!(pr.heads.as_slice().len(), 2);
    assert!(i.closed_pull_request.is_none() && !i.holds_reason(HoldReason::PullRequestClosed));
    assert_eq!(
        rust(&pr.seen_checks[&pr.heads.as_slice()[0]]),
        Some(CheckConclusion::Success)
    );
}

#[test]
fn the_projection_computes_the_skip_of_review_from_the_changed_paths_and_the_skips() {
    // R25: the tier from the area and the changed paths at the head they are recorded at, as
    // `path_tiers` maps them; `small` skips `review` (R11), and the policy skips
    // `counter_review` for a tier it lists.
    let changes = |path: &str| {
        (
            "branch_changes_observed",
            observed(500),
            json!({"branch": "feat/12-x", "head_sha": A, "part": 1, "parts": 1, "paths": [path], "status_changes": []}),
        )
    };
    let mut script = claimed();
    script.push(changes("src/lib.rs"));
    let view = folded(&numbered(&script)).view(issue_number()).unwrap();
    assert!(!view.review_skipped_by_tier && !view.counter_review_skipped);
    let mut small = claimed();
    small[1] = ("policy_set", command(), {
        let mut p = policy(&[json!({"tier": "substantial", "steps": ["counter_review"]})]);
        p["areas"][0]["tier"] = json!("small");
        p
    });
    small.push(changes("docs/a.md"));
    let view = folded(&numbered(&small)).view(issue_number()).unwrap();
    assert!(view.review_skipped_by_tier, "{view:?}");
    assert!(view.counter_review_skipped);
    let mut skipped = claimed();
    skipped[1] = (
        "policy_set",
        command(),
        policy(&[json!({"tier": "substantial", "steps": ["counter_review"]})]),
    );
    let view = folded(&numbered(&skipped)).view(issue_number()).unwrap();
    assert!(view.counter_review_skipped && !view.review_skipped_by_tier);
}

/// A state with the issue of the tests in `issue` and nothing else.
fn with(issue: Issue) -> State {
    let mut state = State::default();
    state.issues.insert(issue_number(), issue);
    state
}

/// The invariants `state` breaks.
fn broken(state: &State) -> Vec<Invariant> {
    state
        .check_invariants()
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|Broken { invariant, .. }| invariant)
        .collect()
}

/// A checkout of no session.
fn checkout() -> Checkout {
    Checkout {
        holder: wayloop_schemas::value::ActorId::new("agent-1"),
        session: None,
        executor: wayloop_schemas::value::ExecutorName::new("fake"),
        branch: ToolName::new("feat/12-x"),
        worktree: ToolName::new("wayloop-12"),
    }
}

#[test]
fn check_invariants_refuses_each_invariant_of_an_issue_broken_by_hand() {
    // R56, AC56: each invariant, broken by a state built by hand, is refused by its name; the
    // invariants of one issue by the predicates the explorer reads (E2).
    let merge_with_dispatch = Issue {
        stage: Stage::Step {
            step: IssueStep::Merge,
            checkout: None,
            dispatch: Some(Dispatch {
                at: DispatchRef::new(wayloop_schemas::hash::Sha256::from_digest(&[1; 32])),
                step: IssueStep::Merge,
                lens: None,
                session: None,
                agent: None,
                verify: None,
            }),
        },
        ..Issue::default()
    };
    let b = broken(&with(merge_with_dispatch));
    assert!(
        b.contains(&Invariant::NoCheckoutAfterPullRequest)
            && b.contains(&Invariant::DispatchInAStep),
        "{b:?}"
    );

    let mut held_at_the_end = Issue {
        stage: Stage::Done,
        ..Issue::default()
    };
    held_at_the_end
        .holds
        .insert((HoldReason::TurnLimit, None), Hold { code: None });
    assert!(broken(&with(held_at_the_end)).contains(&Invariant::NothingHeldAtTheEnd));

    let orphan = Issue {
        stage: Stage::Open {
            checkout: Some(checkout()),
        },
        ..Issue::default()
    };
    assert!(broken(&with(orphan)).contains(&Invariant::CheckoutOfAnOpenSession));

    let zero = Issue {
        attempt: 0,
        ..Issue::default()
    };
    assert!(broken(&with(zero)).contains(&Invariant::AttemptFromOne));

    let mut unheld = folded(&numbered(&at_pull_request()));
    if let Some(i) = unheld.issues.get_mut(&issue_number()) {
        let pull_request = i.pull_request.take().unwrap();
        i.closed_pull_request = Some(super::super::model::ClosedPullRequest {
            pull_request,
            checks: super::super::model::Checks::new(),
        });
    }
    assert!(broken(&unheld).contains(&Invariant::ClosedPullRequestHeld));

    let mut not_last = folded(&numbered(&at_pull_request()));
    if let Some(pr) = not_last
        .issues
        .get_mut(&issue_number())
        .and_then(|i| i.pull_request.as_mut())
    {
        pr.heads.push(Head(9));
    }
    assert!(broken(&not_last).contains(&Invariant::RecordedHeadLast));

    let item = ItemView {
        phase: wayloop_schemas::state::CyclePhase::Development,
        kind: wayloop_schemas::state::EvidenceKind::Command,
        state: ItemState::Open,
        checked_by: None,
        checked_at: None,
    };
    let open_at_merge = Issue {
        stage: Stage::Merge,
        items: vec![item],
        ..Issue::default()
    };
    assert!(broken(&with(open_at_merge)).contains(&Invariant::ItemsConfirmedAtMerge));

    let confirmed_unchecked = Issue {
        items: vec![ItemView {
            state: ItemState::Confirmed,
            ..item
        }],
        ..Issue::default()
    };
    assert!(broken(&with(confirmed_unchecked)).contains(&Invariant::ItemCheckedBeforeConfirmed));

    let mut question = Issue::default();
    question
        .holds
        .insert((HoldReason::Question, None), Hold { code: None });
    assert!(broken(&with(question)).contains(&Invariant::QuestionHeld));
}

#[test]
fn check_invariants_refuses_each_invariant_of_the_state_broken_by_hand() {
    // R56, AC56: invariants 5 and 8 on the state, and invariant 3 by construction.
    let mut lanes = folded(&numbered(&claimed()));
    lanes.plan.sprint = serde_json::from_value(
        json!({"id": "S01", "lanes": [{"name": "core", "paths": ["src/"], "issues": [12, 13]}]}),
    )
    .unwrap();
    let mut other = issue(&lanes).clone();
    other.stage.set_checkout(Some(Checkout {
        worktree: ToolName::new("wayloop-13"),
        ..issue(&lanes).stage.checkout().unwrap().clone()
    }));
    lanes
        .issues
        .insert(serde_json::from_value(json!(13)).unwrap(), other);
    assert!(broken(&lanes).contains(&Invariant::OneIssuePerLane));

    let mut last = folded(&numbered(&claimed()));
    last.segment.clear();
    assert!(broken(&last).contains(&Invariant::LastEventApplied));

    // Invariant 3 holds by construction: the holds are a map keyed by `(reason, gate)`.
    let mut twice = Issue::default();
    twice
        .holds
        .insert((HoldReason::TurnLimit, None), Hold { code: None });
    twice
        .holds
        .insert((HoldReason::TurnLimit, None), Hold { code: None });
    assert_eq!(twice.holds.len(), 1);
}

#[test]
fn the_rule_of_seen_checks_is_one_function_for_the_view_and_the_state() {
    // Final check 5: `Cycle::record_head` is the one rule; the view and the state give the
    // same checks after the same heads, in their own forms.
    let mut state = folded(&numbered(&at_pull_request()));
    let mut view = state.view(issue_number()).unwrap();
    let i = state.issues.get_mut(&issue_number()).unwrap();
    let b = i.head_of(&sha(B));
    i.record_head(b);
    view.record_head(b);
    assert_eq!(
        state.view(issue_number()).unwrap().pull_request,
        view.pull_request
    );
    assert_eq!(state.view(issue_number()).unwrap().checks, view.checks);
}

/// The events of [`cycle`] up to the `gate_opened` of the merge gate: the issue at `merge`.
fn at_merge() -> Vec<(&'static str, Value, Value)> {
    let script = cycle();
    let end = script
        .iter()
        .position(|(k, _, _)| *k == "gate_opened")
        .unwrap();
    script[..=end].to_vec()
}

/// The `seq` of the `gate_opened` of [`at_merge`], whose hash names the gate.
fn merge_gate(script: &[(&str, Value, Value)]) -> String {
    hash(
        script
            .iter()
            .position(|(k, _, _)| *k == "gate_opened")
            .unwrap() as u64
            + 1,
    )
}

#[test]
fn a_new_head_at_merge_under_a_waived_gate_returns_to_verify_and_clears_the_gate() {
    // I39, the second gap of `apply` found in T7a: at `merge` with the merge gate passed (waived,
    // so that no `gate_withdrawn` returns the issue to `pull_request`), a new head other than
    // `verified_head` returns the issue to `verify` with `verified_head` cleared; the gate passed
    // for the earlier head no longer holds (decided by the orchestrator on 2026-12-24).
    let mut script = at_merge();
    script.push(sync(1, A, B));
    let events = numbered(&script);
    let (last, before) = events.split_last().unwrap();
    let mut state = folded(before);
    state.issues.get_mut(&issue_number()).unwrap().merge_gate = MergeGate::Waived;
    let state = apply(state, last);
    let i = issue(&state);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Verify));
    assert_eq!(i.verified_head, None);
    assert_eq!(i.merge_gate, MergeGate::None);
}

#[test]
fn a_merge_gate_withdrawn_for_a_new_head_returns_to_pull_request_and_for_a_close_keeps_merge() {
    // I22, I39: `head_changed` returns the issue at `merge` to `pull_request`; I25 keeps the
    // state, with the pull request kept and its hold.
    let mut moved = at_merge();
    let gate = merge_gate(&moved);
    moved.push(sync(1, A, B));
    moved.push((
        "gate_withdrawn",
        Value::Null,
        json!({"gate": gate, "reason": "head_changed"}),
    ));
    let state = folded(&numbered(&moved));
    // The head is not `verified_head`: the shared move of I39 then takes the issue to `verify`.
    assert_eq!(issue(&state).state(), IssueState::Step(IssueStep::Verify));
    let mut closed = at_merge();
    closed.push(("pull_request_closed", observed(400), json!({"number": 31, "branch": "feat/12-x", "head_sha": A, "closed_at": "2027-01-15T17:41:00Z", "occurrence": 1})));
    closed.push((
        "gate_withdrawn",
        Value::Null,
        json!({"gate": gate, "reason": "pull_request_closed"}),
    ));
    closed.push((
        "issue_blocked",
        Value::Null,
        json!({"reason": "pull_request_closed"}),
    ));
    let state = folded(&numbered(&closed));
    assert_eq!(issue(&state).state(), IssueState::Step(IssueStep::Merge));
    state.check_invariants().unwrap();
}

#[test]
fn the_wait_for_checks_starts_with_the_pass_and_ends_with_the_checks() {
    // Field `checks_wait` (R38): present exactly while `awaiting_required_checks` holds and the
    // issue has no hold.
    let state = folded(&numbered(&at_pull_request()));
    assert!(issue(&state).checks_wait.is_some());
    let state = folded(&numbered(&at_merge()));
    assert!(issue(&state).checks_wait.is_none());
}

#[test]
fn a_dispatch_open_at_a_merge_outside_the_engine_is_cancelled() {
    // I24, R75: the dispatch open when the issue ends is kept in `cancelled_dispatches`.
    let mut script = claimed();
    script.push((
        "step_started",
        command(),
        json!({"step": "claim", "turn": true, "attempt": 1}),
    ));
    script.push((
        "issue_done",
        Value::Null,
        json!({"pull_request": 31, "merge_commit": C}),
    ));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    assert_eq!(i.state(), IssueState::Done);
    assert_eq!(i.cancelled_dispatches.len(), 1);
}

#[test]
fn a_yielding_issue_gets_its_lane_back_once_no_issue_occupies_it() {
    // R89: `lane_yielded` set by the reconciliation `lane_occupied` while another issue occupies
    // the lane, and cleared once no issue occupies it, at the event that frees the lane.
    let lanes = json!({"items": [], "part": 1, "parts": 1, "plan_sha256": hash(67),
        "sprint": {"id": "S01", "lanes": [{"name": "core", "paths": ["src/"], "issues": [ISSUE, 13]}]}});
    let mut script = claimed();
    script.push(("plan_observed", observed(600), lanes));
    let other: IssueNumber = serde_json::from_value(json!(13)).unwrap();
    let mut events = numbered(&script);
    // The issue of the tests holds the lane; issue 13 records a pull request and yields.
    let mut yielded = event(
        events.len() as u64,
        "reconciliation_required",
        true,
        &Value::Null,
        &json!({"code": "lane_occupied"}),
    );
    yielded.issue = Some(other);
    events.push(yielded);
    let state = folded(&events);
    assert!(state.issues[&other].lane_yielded);
    events.push(event(
        events.len() as u64,
        "checkout_released",
        true,
        &Value::Null,
        &json!({"holder": "agent-1", "reason": "held"}),
    ));
    let state = folded(&events);
    assert!(!state.issues[&other].lane_yielded);
    state.check_invariants().unwrap();
}

#[test]
fn each_hold_removed_is_removed_by_its_event_while_other_holds_remain() {
    // R31 (#48, decided by the maintainer on 2026-12-19): the removal of one hold of two is
    // recorded by `hold_removed`, with its effects (table Holds) and the state of the issue after
    // the input; `issue_unblocked` follows only the last.
    let mut script = claimed();
    script.push((
        "issue_blocked",
        Value::Null,
        json!({"reason": "executor_failure"}),
    ));
    script.push((
        "issue_blocked",
        Value::Null,
        json!({"reason": "stopped_by_person"}),
    ));
    script.push((
        "hold_removed",
        observed(700),
        json!({"reason": "executor_failure", "issue_state": "claim"}),
    ));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    assert!(!i.holds_reason(HoldReason::ExecutorFailure));
    assert!(i.holds_reason(HoldReason::StoppedByPerson));
    assert_eq!(i.retries, 0);
    script.push((
        "hold_removed",
        observed(701),
        json!({"reason": "stopped_by_person", "issue_state": "claim"}),
    ));
    script.push((
        "issue_unblocked",
        observed(701),
        json!({"resumed_at": "claim"}),
    ));
    let state = folded(&numbered(&script));
    assert!(issue(&state).holds.is_empty());
    state.check_invariants().unwrap();
}

/// The issue held by a question `lane_overlap` on the lane `lane-b` and the path `src/b.rs`, then
/// answered with `option`.
fn overlap_answered(option: &str) -> State {
    let mut script = claimed();
    let opened = script.len() as u64;
    script.push((
        "gate_opened",
        Value::Null,
        json!({"kind": "question", "question": {"category": "lane_overlap", "text": "Overlap.",
            "options": ["proceed", "rebuild", "wait"], "lane": "lane-b", "paths": ["src/b.rs"]}}),
    ));
    script.push((
        "issue_blocked",
        Value::Null,
        json!({"reason": "question", "gate": hash(opened + 1)}),
    ));
    script.push((
        "question_answered",
        observed(800),
        json!({"gate": hash(opened + 1), "text": "Go.", "option": option, "by": "@salvo8519"}),
    ));
    script.push((
        "hold_removed",
        observed(800),
        json!({"reason": "question", "gate": hash(opened + 1), "issue_state": "claim"}),
    ));
    script.push((
        "issue_unblocked",
        observed(800),
        json!({"resumed_at": "claim"}),
    ));
    folded(&numbered(&script))
}

#[test]
fn the_answers_to_a_lane_overlap_set_the_accepted_overlaps_or_the_awaited_lane() {
    // R85 (#48, decided by the maintainer on 2026-12-19): `proceed` adds the pairs of the lane
    // and of each path of the question to `accepted_overlaps`; `wait` sets `awaited_lane`, which
    // the next checkout clears.
    let proceed = overlap_answered("proceed");
    let i = issue(&proceed);
    assert_eq!(
        i.accepted_overlaps.iter().collect::<Vec<_>>(),
        [&(
            ToolName::new("lane-b"),
            serde_json::from_value(json!("src/b.rs")).unwrap()
        )]
    );
    assert_eq!(i.awaited_lane, None);
    let wait = overlap_answered("wait");
    assert_eq!(issue(&wait).awaited_lane, Some(ToolName::new("lane-b")));
    assert!(wait.view(issue_number()).unwrap().awaited_lane);
    wait.check_invariants().unwrap();
    let again = apply(
        wait,
        &event(
            99,
            "checkout_acquired",
            true,
            &command(),
            &json!({"holder": "agent-1", "executor": "fake", "branch": "feat/12-x", "worktree": "wayloop-12"}),
        ),
    );
    assert_eq!(issue(&again).awaited_lane, None);
}

#[test]
fn a_resolved_question_gate_leaves_its_hold_until_its_hold_removed() {
    // R31 (#48, decided by the maintainer on 2026-12-19): `hold_removed` is the one source of a
    // removal; neither `gate_resolved` nor `issue_unblocked` removes a hold.
    let mut script = claimed();
    let opened = script.len() as u64;
    script.push(("gate_opened", Value::Null, json!({"kind": "question", "question": {"category": "decision", "redo_turns": 3, "text": "Which?", "options": ["A."]}})));
    script.push((
        "issue_blocked",
        Value::Null,
        json!({"reason": "question", "gate": hash(opened + 1)}),
    ));
    script.push((
        "gate_resolved",
        observed(900),
        json!({"gate": hash(opened + 1), "resolution": "answered", "by": "@salvo8519"}),
    ));
    let resolved = folded(&numbered(&script));
    assert!(issue(&resolved).holds_reason(HoldReason::Question));
    resolved.check_invariants().unwrap();
    let mut unblocked = script.clone();
    unblocked.push((
        "issue_unblocked",
        observed(900),
        json!({"resumed_at": "claim"}),
    ));
    assert!(issue(&folded(&numbered(&unblocked))).holds_reason(HoldReason::Question));
    script.push((
        "hold_removed",
        observed(900),
        json!({"reason": "question", "gate": hash(opened + 1), "issue_state": "claim"}),
    ));
    let removed = folded(&numbered(&script));
    assert!(issue(&removed).holds.is_empty());
}

#[test]
fn the_answer_to_the_question_of_i46_leaves_the_issue_at_pull_request() {
    // R31 with R49 (#48, reading fixed on 2026-12-19): `issue_state` of `hold_removed` is the
    // final state of the input, after the move of R49; the issue stays at `pull_request` and no
    // item reopens.
    let mut script = cycle();
    let end = script
        .iter()
        .position(|(k, _, p)| *k == "step_started" && p["step"] == "review")
        .unwrap();
    script.truncate(end);
    let opened = script.len() as u64;
    script.push(("gate_opened", command(), json!({"kind": "question", "question": {"category": "needs_validation", "text": "No unit.", "options": []}})));
    script.push((
        "issue_blocked",
        Value::Null,
        json!({"reason": "question", "gate": hash(opened + 1)}),
    ));
    script.push(("checklist_items_defined", result(), json!({"items": [{"id": "C1", "phase": "development", "kind": "command", "check": "rust"}]})));
    script.push(("checklist_item_checked", result(), json!({"item": "C1", "step": "build", "by": {"executor": "fake", "holder": "agent-1"}, "evidence": {"form": "head_sha", "head_sha": A}})));
    script.push((
        "checklist_item_confirmed",
        result(),
        json!({"item": "C1", "source": "engine", "head_sha": A}),
    ));
    script.push((
        "question_answered",
        observed(950),
        json!({"gate": hash(opened + 1), "text": "Go on.", "by": "@salvo8519"}),
    ));
    script.push((
        "step_completed",
        observed(950),
        json!({"step": "review", "outcome": "completed", "skipped": []}),
    ));
    script.push((
        "hold_removed",
        observed(950),
        json!({"reason": "question", "gate": hash(opened + 1), "issue_state": "pull_request"}),
    ));
    script.push((
        "issue_unblocked",
        observed(950),
        json!({"resumed_at": "pull_request"}),
    ));
    let state = folded(&numbered(&script));
    let i = issue(&state);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(i.holds.is_empty());
    assert_eq!(i.items[0].state, ItemState::Confirmed);
    state.check_invariants().unwrap();
}

#[test]
fn a_lease_renewal_is_not_entered_in_the_map_of_commands() {
    // SPEC-0003 R52: every heartbeat repeats the `input_hash` of a renewal, which is never a
    // retry; the map keeps the commands that a retry finds.
    let renewal = json!({"input_hash": hash(7)});
    let mut state = State::default();
    for seq in 0..3 {
        state.apply(&event(seq, "lease_renewed", true, &renewal, &json!({})));
    }
    assert_eq!(state.commands.len(), 0, "{:?}", state.commands);
    let ended = json!({"input_hash": hash(8)});
    state.apply(&event(
        3,
        "session_ended",
        false,
        &ended,
        &json!({"outcome": "completed"}),
    ));
    assert_eq!(state.commands.len(), 1);
}

#[test]
fn r27_a_failed_verification_keeps_the_count_of_a_check_it_omits() {
    // R27 (#505, decided by the maintainer on 2026-12-22): of the checks of the dispatch, the
    // failing `docs` counts one more, the passing `unit` resets, and `rust`, which the
    // verification did not report, keeps its count.
    let mut script = claimed();
    for s in [
        "claim",
        "reanalysis",
        "counter_review",
        "checklist",
        "build",
    ] {
        script.extend(step(s, &[], None, None));
    }
    script.push((
        "step_started",
        command(),
        json!({"step": "verify", "turn": true, "attempt": 1, "items_due": [], "checks": ["docs", "rust", "unit"]}),
    ));
    let mut state = folded(&numbered(&script));
    let failures = &mut state.issues.get_mut(&issue_number()).unwrap().failures;
    for (name, count) in [("docs", 1), ("rust", 2), ("unit", 1)] {
        let _before = failures.insert(ToolName::new(name), count);
    }
    let failed = event(
        u64::try_from(script.len()).unwrap(),
        "attempt_failed",
        true,
        &result(),
        &json!({"attempt": 1, "source": "verification", "failing_checks": ["docs"],
            "passing_checks": ["unit"], "failing_items": [], "note": note()}),
    );
    let state = apply(state, &failed);
    let failures = &issue(&state).failures;
    assert_eq!(failures.get(&ToolName::new("docs")), Some(&2));
    assert_eq!(failures.get(&ToolName::new("rust")), Some(&2));
    assert_eq!(failures.get(&ToolName::new("unit")), None);
    assert_eq!(issue(&state).state(), IssueState::Step(IssueStep::Build));
}

/// A `plan_observed` of the task of the tests with its issue `task_issue`, and the milestone `M1`
/// with the issue 30.
fn plan_with(task_issue: Option<u64>) -> Value {
    let mut task = json!({"area": "core", "depends_on": [], "epic": "EPIC-0001", "id": "TASK-0001",
        "milestone": "M1", "title": "Record a time entry",
        "specification": [{"requirements": ["R1"], "spec": "SPEC-0001"}],
        "status": "approved", "type": "task"});
    if let Some(n) = task_issue {
        task["issue"] = json!(n);
    }
    json!({"items": [{"id": "M1", "issue": 30, "status": "approved", "type": "milestone"},
        {"area": "core", "id": "EPIC-0001", "milestone": "M1", "status": "approved", "type": "epic"},
        task],
        "part": 1, "parts": 1, "plan_sha256": hash(66)})
}

/// The map from issue to task of the plan in `state`, as pairs.
fn tasks_of(state: &State) -> Vec<(u64, String)> {
    state
        .plan
        .tasks
        .iter()
        .map(|(n, id)| (n.get().get(), id.clone()))
        .collect()
}

#[test]
fn h_the_plan_maps_only_task_items_to_their_issue() {
    // SPEC-0002 section Machines and state (#528, decided by the maintainer on 2026-12-26): the
    // milestone with an issue is not a task of that issue.
    let state = folded(&numbered(&[(
        "plan_observed",
        observed(1),
        plan_with(Some(ISSUE)),
    )]));
    assert_eq!(tasks_of(&state), [(ISSUE, "TASK-0001".to_owned())]);
}

#[test]
fn h_a_task_observed_again_with_another_issue_or_none_drops_its_former_entry() {
    let moved = folded(&numbered(&[
        ("plan_observed", observed(1), plan_with(Some(ISSUE))),
        ("plan_observed", observed(2), plan_with(Some(13))),
    ]));
    assert_eq!(tasks_of(&moved), [(13, "TASK-0001".to_owned())]);
    let dropped = folded(&numbered(&[
        ("plan_observed", observed(1), plan_with(Some(ISSUE))),
        ("plan_observed", observed(2), plan_with(None)),
    ]));
    assert_eq!(tasks_of(&dropped).len(), 0);
}

#[test]
fn d_a_resolved_gate_keeps_the_resolution_its_event_records() {
    // SPEC-0002 section Gates and approval states (#528, decided by the maintainer on 2026-12-26):
    // a rejected gate and an answered question stay distinct in the state.
    use super::super::model::GateStanding;
    use wayloop_schemas::state::{GateState, Resolution};
    for resolution in Resolution::ALL {
        let state = folded(&numbered(&[
            ("gate_opened", Value::Null, json!({"kind": "merge"})),
            (
                "gate_resolved",
                observed(1),
                json!({"gate": hash(1), "resolution": resolution.id(), "by": "@salvo8519"}),
            ),
        ]));
        let gate = state.gates.values().next().unwrap();
        assert_eq!(gate.standing, GateStanding::Resolved(resolution));
        assert_eq!(gate.standing.gate_state(), GateState::Resolved);
        assert_eq!(gate.standing.resolution(), Some(resolution));
    }
}

#[test]
fn check_invariants_refuses_a_refutation_left_after_a_complete_decision() {
    // #528, contract audit of 2026-12-26, finding 5: `refuted` holds the items of the result
    // being applied, until its `step_completed` returns the issue; after a complete decision it
    // is empty, and the contract of the state leaves it out.
    let mut state = folded(&numbered(&claimed()));
    state
        .issues
        .get_mut(&issue_number())
        .unwrap()
        .refuted
        .insert(0);
    let broken = state.check_invariants().unwrap_err();
    assert!(broken.contains(&Broken {
        invariant: Invariant::NoRefutationPending,
        issue: Some(issue_number()),
    }));
}

#[test]
fn only_a_task_item_opens_an_issue_cycle() {
    // SPEC-0002 section Machines and state (#528, decided by the maintainer on 2026-12-26): the
    // milestone with the issue 30 opens no issue cycle; the task with the issue of the tests does.
    let state = folded(&numbered(&[(
        "plan_observed",
        observed(1),
        plan_with(Some(ISSUE)),
    )]));
    let numbers: Vec<u64> = state.issues.keys().map(|n| n.get().get()).collect();
    assert_eq!(numbers, [ISSUE]);
}

/// A `plan_observed` of the tasks `tasks`, each its identifier and the issue it names.
fn tasks_plan(tasks: &[(&str, Option<u64>)]) -> Value {
    let items: Vec<Value> = tasks
        .iter()
        .map(|(id, issue)| {
            let mut task = json!({"area": "core", "depends_on": [], "epic": "EPIC-0001",
                "id": id, "milestone": "M1", "title": "Record a time entry",
                "specification": [{"requirements": ["R1"], "spec": "SPEC-0001"}],
                "status": "approved", "type": "task"});
            if let Some(n) = issue {
                task["issue"] = json!(n);
            }
            task
        })
        .collect();
    json!({"items": items, "part": 1, "parts": 1, "plan_sha256": hash(66)})
}

#[test]
fn s3_an_issue_keeps_the_task_that_named_it_first_until_that_task_leaves_it() {
    // SPEC-0002 section Machines and state (#528, proposed by the orchestrator on 2026-12-26): a
    // second task that names a held issue does not take it, whatever its place in the plan; it
    // takes it at the observation where the first task no longer names the issue.
    let held = folded(&numbered(&[
        (
            "plan_observed",
            observed(1),
            tasks_plan(&[("TASK-0001", Some(ISSUE))]),
        ),
        (
            "plan_observed",
            observed(2),
            tasks_plan(&[("TASK-0002", Some(ISSUE)), ("TASK-0001", Some(ISSUE))]),
        ),
    ]));
    assert_eq!(tasks_of(&held), [(ISSUE, "TASK-0001".to_owned())]);
    let held_after = folded(&numbered(&[
        (
            "plan_observed",
            observed(1),
            tasks_plan(&[("TASK-0001", Some(ISSUE))]),
        ),
        (
            "plan_observed",
            observed(2),
            tasks_plan(&[("TASK-0001", Some(ISSUE)), ("TASK-0002", Some(ISSUE))]),
        ),
    ]));
    assert_eq!(tasks_of(&held_after), [(ISSUE, "TASK-0001".to_owned())]);
    let moved = folded(&numbered(&[
        (
            "plan_observed",
            observed(1),
            tasks_plan(&[("TASK-0001", Some(ISSUE))]),
        ),
        (
            "plan_observed",
            observed(2),
            tasks_plan(&[("TASK-0002", Some(ISSUE)), ("TASK-0001", None)]),
        ),
    ]));
    assert_eq!(tasks_of(&moved), [(ISSUE, "TASK-0002".to_owned())]);
}
