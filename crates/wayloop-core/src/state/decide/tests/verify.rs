//! The tests of `decide` for the results of `verify` and the limits of R27 (task T6b, third
//! part, Tests first): the cases of AC1 for the rows I10, I11 and I12, with the exclusivity of
//! their selectors, AC28, AC29, AC30 (its question), AC128 and AC108 (its clause of
//! `checks_incomplete`), the guards of R96 (`check_unexpected`, `checklist_item_invalid`), the
//! guards of R37 on I10 (`result_head_mismatch`), and the counts of R27.

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::{Event, EventPayload};
use wayloop_schemas::hash::DispatchRef;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, HoldReason, IssueState, RiskTier};
use wayloop_schemas::value::ToolName;

use super::super::super::config::LimitKey;
use super::super::super::model::PullRequest;
use super::super::super::results::Body;
use super::super::super::transitions::TransitionId;
use super::super::super::view::{ItemState, ItemView};
use super::reports::{at_step, first_error, rejected as rejected_events, sha};
use super::steps::{call, result_of};
use super::{
    ISSUE, Ledger, accepted, issue_state, kinds, number, payload, selected, step, taken_by,
};

/// A `verification_result` that verified `head`, with the conclusions `checks` `(name,
/// conclusion)` and the entries `items`.
pub(crate) fn verification(head: &str, checks: &[(&str, &str)], items: &[Value]) -> Body {
    let checks: Vec<Value> = checks
        .iter()
        .map(|(name, conclusion)| json!({"name": name, "conclusion": conclusion}))
        .collect();
    Body::Verification(Box::new(
        serde_json::from_value(json!({"schema_version": 1, "head_sha": head,
            "checks": checks, "items": items}))
        .unwrap(),
    ))
}

/// The entry of the `file` item `id`.
fn file(id: &str, present: bool) -> Value {
    json!({"item": id, "kind": "file", "present": present})
}

/// The entry of the `test` item `id` with its four facts.
fn test(id: &str, head: bool, base: bool, at_red: &str, at_head: &str) -> Value {
    json!({"item": id, "kind": "test", "red_commit_ancestor_of_head": head,
        "red_commit_ancestor_of_base": base, "at_red_commit": at_red, "at_head": at_head})
}

/// The entry of the `test` item `id` that confirms it (R96).
fn passing_test(id: &str) -> Value {
    test(id, true, false, "failed", "passed")
}

/// The ledger at `verify` with `limits` given and three items of `development` checked by
/// `build`: C1 `file`, C2 `test` and C3 `command` on the check `rust` of `verify_checks`.
pub(crate) fn at_verify(limits: &[(LimitKey, u64)]) -> Ledger {
    let mut ledger = at_step(IssueStep::Verify, RiskTier::Substantial, limits);
    let item = |kind| ItemView {
        phase: CyclePhase::Development,
        kind,
        state: ItemState::Checked,
        checked_by: None,
        checked_at: Some(IssueStep::Build),
    };
    let target = |member: Value| {
        let mut t = json!({"phase": "development"});
        for (key, value) in member.as_object().unwrap() {
            t[key] = value.clone();
        }
        serde_json::from_value(t).unwrap()
    };
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.items = vec![
        item(EvidenceKind::File),
        item(EvidenceKind::Test),
        item(EvidenceKind::Command),
    ];
    issue.item_targets = vec![
        target(json!({"kind": "file", "path": "src/lib.rs"})),
        target(json!({"kind": "test", "test": {"file": "tests/entries.rs",
            "name": "records_an_entry"}, "covers": ["0003/R1/AC1"]})),
        target(json!({"kind": "command", "check": "rust"})),
    ];
    ledger
}

/// [`at_verify`] with the dispatch of `verify` started, and its event.
fn verify_dispatched(limits: &[(LimitKey, u64)]) -> (Ledger, Event<EventPayload>) {
    let mut ledger = at_verify(limits);
    let input = step(&mut ledger, IssueStep::Verify, None);
    let started = accepted(&mut ledger, &input).remove(0);
    (ledger, started)
}

/// The recorded policy of `ledger` with the `verify_checks` `docs` and `rust`.
pub(crate) fn docs_and_rust(ledger: &mut Ledger) {
    if let Some(policy) = ledger.state.policy.as_mut() {
        policy.rules.verify_checks = wayloop_schemas::event::values::SortedSet::new(vec![
            ToolName::new("docs"),
            ToolName::new("rust"),
        ])
        .unwrap();
    }
}

/// The `verification_result` of the dispatch `started` carrying `body`, with no executor call.
fn verified(started: &Event<EventPayload>, body: Body) -> super::super::Input {
    result_of(
        DispatchRef::new(started.hash.clone()),
        InputName::VerificationResult,
        body,
        None,
    )
}

/// A passing result of the fixture: every check and every item due reported, passing.
fn passing() -> Body {
    verification(
        &sha('a'),
        &[("rust", "success")],
        &[file("C1", true), passing_test("C2")],
    )
}

/// A result of the fixture whose check `rust` fails, every item due reported passing.
fn failing() -> Body {
    verification(
        &sha('a'),
        &[("rust", "failure")],
        &[file("C1", true), passing_test("C2")],
    )
}

/// The errors of the `result_rejected` among `events`, as `(code, reason, pointer)`, each with
/// its `expected`.
fn rejected(events: &[Event<EventPayload>]) -> Vec<(String, String, String, Value)> {
    let found = rejected_events(events);
    let Some(record) = events.iter().find(|e| e.kind.id() == "result_rejected") else {
        return Vec::new();
    };
    let errors = payload(record)["errors"].clone();
    found
        .into_iter()
        .enumerate()
        .map(|(i, (code, reason, pointer))| (code, reason, pointer, errors[i]["expected"].clone()))
        .collect()
}

#[test]
fn ac1_a_verification_selects_exactly_one_of_i10_i11_and_i12() {
    // AC1, R55: a passing result selects I10, a failing one I11 below the limits of R27 and I12
    // at them; a passing result at the limits is no failure and still selects I10.
    let (ledger, started) = verify_dispatched(&[]);
    assert_eq!(
        selected(&ledger, &verified(&started, passing())),
        [TransitionId::I10]
    );
    assert_eq!(
        selected(&ledger, &verified(&started, failing())),
        [TransitionId::I11]
    );
    let (ledger, started) = verify_dispatched(&[(LimitKey::Attempts, 1)]);
    assert_eq!(
        selected(&ledger, &verified(&started, failing())),
        [TransitionId::I12]
    );
    assert_eq!(
        selected(&ledger, &verified(&started, passing())),
        [TransitionId::I10]
    );
}

#[test]
fn ac128_a_passing_verification_confirms_its_items_and_moves_to_review() {
    // AC1 (I10), R70, R96: the engine confirms each item the result confirms, by identifier,
    // with the head verified, then completes `verify` with that head; the tier `substantial`
    // does not skip `review`. A red commit whose test target did not build counts as `failed`
    // (Q69), so the test item is confirmed.
    let (mut ledger, started) = verify_dispatched(&[]);
    let events = accepted(&mut ledger, &verified(&started, passing()));
    assert_eq!(
        kinds(&events),
        [
            "checklist_item_confirmed",
            "checklist_item_confirmed",
            "checklist_item_confirmed",
            "step_completed"
        ]
    );
    for (event, id) in events.iter().zip(["C1", "C2", "C3"]) {
        let confirmed = payload(event);
        assert_eq!(confirmed["item"], id);
        assert_eq!(confirmed["source"], "engine");
        assert_eq!(confirmed["head_sha"], sha('a'));
        assert_eq!(event.actor.id.as_str(), "wayloop");
    }
    let completed = payload(&events[3]);
    assert_eq!(completed["step"], "verify");
    assert_eq!(completed["head_sha"], sha('a'));
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Review));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert!(issue.items.iter().all(|i| i.state == ItemState::Confirmed));
    assert_eq!(
        issue.verified_head.and_then(|h| issue.sha_of(h)),
        Some(&wayloop_schemas::hash::CommitSha::parse(&sha('a')).unwrap())
    );
}

#[test]
fn ac28_a_failing_verification_records_attempt_failed_and_returns_to_build() {
    // AC28, R26, R96: the failing checks and the failing items, the `command` item of the failing
    // check included, a note from the one generator of the core (Q75), the attempt plus one.
    let (mut ledger, started) = verify_dispatched(&[]);
    let events = accepted(&mut ledger, &verified(&started, failing()));
    assert_eq!(kinds(&events), ["attempt_failed"]);
    let failed = payload(&events[0]);
    assert_eq!(failed["attempt"], 1);
    assert_eq!(failed["source"], "verification");
    assert_eq!(failed["failing_checks"], json!(["rust"]));
    assert_eq!(failed["passing_checks"], json!([]));
    assert_eq!(failed["failing_items"], json!(["C3"]));
    assert_eq!(
        failed["note"]["first_error"],
        "The check rust did not pass."
    );
    assert!(failed.get("uncovered_units").is_none());
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Build));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.attempt, 2);
    assert_eq!(issue.stage.dispatch(), None);
    assert_eq!(issue.failures.get(&ToolName::new("rust")), Some(&1));
}

#[test]
fn ac128_the_facts_of_a_test_item_decide_its_outcome() {
    // AC128, R96: a red commit that is an ancestor of the base, or a test not found at the head,
    // fails the item; the result fails and I11 names it. The first error the runtime supplies
    // is the one the note carries (Q75).
    for entry in [
        test("C2", true, true, "failed", "passed"),
        test("C2", true, false, "failed", "not_found"),
    ] {
        let (mut ledger, started) = verify_dispatched(&[]);
        let mut body = verification(
            &sha('a'),
            &[("rust", "success")],
            &[file("C1", true), entry],
        );
        if let Body::Verification(result) = &mut body {
            result.first_error = Some(wayloop_schemas::value::Text::new("not found: entries"));
        }
        let input = verified(&started, body);
        let events = taken_by(&mut ledger, &input, TransitionId::I11);
        let failed = payload(&events[0]);
        assert_eq!(failed["failing_checks"], json!([]));
        assert_eq!(failed["failing_items"], json!(["C2"]));
        assert_eq!(failed["note"]["first_error"], "not found: entries");
    }
}

#[test]
fn ac108_ac128_a_passing_verification_that_omits_an_item_due_is_incomplete() {
    // R78, R96, AC128: a passing result that omits C2 is rejected with `checks_incomplete`
    // (`missing`), naming what it omits; a failing result that omits C2 applies I11 (Q70).
    let (mut ledger, started) = verify_dispatched(&[]);
    let omits = verification(&sha('a'), &[("rust", "success")], &[file("C1", true)]);
    let events = accepted(&mut ledger, &verified(&started, omits));
    assert_eq!(kinds(&events), ["result_rejected"]);
    assert_eq!(
        rejected(&events),
        [(
            "checks_incomplete".to_owned(),
            "missing".to_owned(),
            String::new(),
            json!(["C2"])
        )]
    );
    let (ledger, started) = verify_dispatched(&[]);
    let fails = verification(&sha('a'), &[("rust", "failure")], &[file("C1", true)]);
    assert_eq!(
        selected(&ledger, &verified(&started, fails)),
        [TransitionId::I11]
    );
    // A passing result that omits the check of its dispatch is incomplete as well.
    let (mut ledger, started) = verify_dispatched(&[]);
    let no_check = verification(&sha('a'), &[], &[file("C1", true), passing_test("C2")]);
    let events = accepted(&mut ledger, &verified(&started, no_check));
    assert_eq!(rejected(&events)[0].3, json!(["rust"]));
}

#[test]
fn ac128_a_check_the_policy_adds_during_the_dispatch_is_not_due() {
    // AC128, R78, Q68: the result is judged against the checks of its dispatch, not those of the
    // policy recorded after it started.
    let (mut ledger, started) = verify_dispatched(&[]);
    docs_and_rust(&mut ledger);
    let input = verified(&started, passing());
    let events = taken_by(&mut ledger, &input, TransitionId::I10);
    assert_eq!(events.last().map(|e| e.kind.id()), Some("step_completed"));
}

#[test]
fn ac128_a_check_or_an_item_outside_the_dispatch_is_refused_passing_or_failing() {
    // R96, Q74: `check_unexpected` (`enum`, the checks of the dispatch in `expected`) for a
    // check the dispatch does not list, whether the result passes or fails, and
    // `checklist_item_invalid` for an item outside `items_due` (`state`) or of another kind
    // (`enum`, the kind of the item in `expected`), one error per entry.
    for conclusion in ["success", "failure"] {
        let (mut ledger, started) = verify_dispatched(&[]);
        let body = verification(
            &sha('a'),
            &[("docs", "success"), ("rust", conclusion)],
            &[file("C1", true), passing_test("C2")],
        );
        let events = accepted(&mut ledger, &verified(&started, body));
        assert_eq!(kinds(&events), ["result_rejected"], "{conclusion}");
        assert_eq!(
            rejected(&events),
            [(
                "check_unexpected".to_owned(),
                "enum".to_owned(),
                "/checks/0/name".to_owned(),
                json!(["rust"])
            )]
        );
    }
    let (mut ledger, started) = verify_dispatched(&[]);
    let body = verification(
        &sha('a'),
        &[("rust", "success")],
        &[file("C1", true), file("C2", true), file("C3", true)],
    );
    let events = accepted(&mut ledger, &verified(&started, body));
    assert_eq!(
        rejected(&events),
        [
            (
                "checklist_item_invalid".to_owned(),
                "enum".to_owned(),
                "/items/1/kind".to_owned(),
                json!(["test"])
            ),
            (
                "checklist_item_invalid".to_owned(),
                "state".to_owned(),
                "/items/2/item".to_owned(),
                Value::Null
            ),
        ]
    );
}

#[test]
fn r37_a_verification_of_a_stale_or_pending_head_is_rejected_with_result_head_mismatch() {
    // I10, R37, Q23: a head of the pull request other than the recorded head, and the recorded
    // head while a new head is pending, are refused; `found` is the head named.
    for (named, pending) in [('a', false), ('b', true)] {
        let (mut ledger, started) = verify_dispatched(&[]);
        let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
        let old = issue.head_of(&wayloop_schemas::hash::CommitSha::parse(&sha('a')).unwrap());
        let new = issue.head_of(&wayloop_schemas::hash::CommitSha::parse(&sha('b')).unwrap());
        issue.pull_request = Some(PullRequest {
            number: wayloop_schemas::value::PullRequestNumber::new(
                core::num::NonZeroU64::MIN.saturating_add(30),
            ),
            head: new,
            heads: [old, new].into_iter().collect(),
            head_pending: pending,
            seen_checks: std::collections::BTreeMap::new(),
        });
        let body = verification(
            &sha(named),
            &[("rust", "success")],
            &[file("C1", true), passing_test("C2")],
        );
        let events = accepted(&mut ledger, &verified(&started, body));
        let errors = rejected(&events);
        assert_eq!(errors[0].0, "result_head_mismatch", "{named}");
        assert_eq!(errors[0].1, "state");
        assert_eq!(errors[0].2, "/head_sha");
        assert_eq!(first_error(&events)["found"], sha(named));
    }
}

#[test]
fn ac29_ac30_at_the_limits_of_r27_the_failure_opens_repeated_failure_and_holds() {
    // AC29, AC30, R27, I12: at `limits.attempts`, and on the same check failed on
    // `limits.same_failure` consecutive attempts, the failure records `attempt_failed`, opens the
    // question `repeated_failure` with the options `retry` and `stop`, and holds the issue at
    // `build`.
    let (attempts, started_a) = verify_dispatched(&[(LimitKey::Attempts, 1)]);
    let (mut same, started_s) = verify_dispatched(&[(LimitKey::SameFailure, 2)]);
    same.state
        .issues
        .get_mut(&number(ISSUE))
        .unwrap()
        .failures
        .insert(ToolName::new("rust"), 1);
    for (mut ledger, started) in [(attempts, started_a), (same, started_s)] {
        let input = verified(&started, failing());
        let events = taken_by(&mut ledger, &input, TransitionId::I12);
        assert_eq!(
            kinds(&events),
            ["attempt_failed", "gate_opened", "issue_blocked"]
        );
        let question = &payload(&events[1])["question"];
        assert_eq!(question["category"], "repeated_failure");
        assert_eq!(question["options"], json!(["retry", "stop"]));
        assert!(question.get("recommendation").is_none());
        assert_eq!(payload(&events[2])["reason"], "question");
        assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Build));
        let issue = &ledger.state.issues[&number(ISSUE)];
        assert!(issue.holds_reason(HoldReason::Question));
    }
}

#[test]
fn r27_a_verification_resets_the_counts_of_its_passing_checks_only() {
    // R27: a passing check resets its count; a check the verification does not run, a required
    // check of the pull request, keeps it; a failing check adds one.
    let (mut ledger, started) = verify_dispatched(&[(LimitKey::SameFailure, 5)]);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.failures.insert(ToolName::new("rust"), 2);
    issue.failures.insert(ToolName::new("docs"), 1);
    let _events = accepted(&mut ledger, &verified(&started, passing()));
    let failures = &ledger.state.issues[&number(ISSUE)].failures;
    assert_eq!(failures.get(&ToolName::new("rust")), None);
    assert_eq!(failures.get(&ToolName::new("docs")), Some(&1));
    let (mut ledger, started) = verify_dispatched(&[(LimitKey::SameFailure, 5)]);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.failures.insert(ToolName::new("rust"), 2);
    issue.failures.insert(ToolName::new("docs"), 1);
    let _events = accepted(&mut ledger, &verified(&started, failing()));
    let failures = &ledger.state.issues[&number(ISSUE)].failures;
    assert_eq!(failures.get(&ToolName::new("rust")), Some(&3));
    assert_eq!(failures.get(&ToolName::new("docs")), Some(&1));
}

#[test]
fn i5_r23_a_verification_that_carries_an_executor_call_fails_its_schema_at_call() {
    // `verify` is an engine step: its result carries no executor call (the rule of I5 for every
    // engine step), refused with `result_schema` at `/call`.
    let (mut ledger, started) = verify_dispatched(&[]);
    let input = result_of(
        DispatchRef::new(started.hash.clone()),
        InputName::VerificationResult,
        passing(),
        Some(call("verify")),
    );
    // A result that fails its schema reports no fact, so it does not pass: I11 is selected, and
    // its first guard rejects it (I10 and I11 read `result_schema` first).
    let events = taken_by(&mut ledger, &input, TransitionId::I11);
    assert_eq!(
        kinds(&events),
        ["executor_call_recorded", "result_rejected"]
    );
    let errors = rejected(&events);
    assert_eq!(
        (
            errors[0].0.as_str(),
            errors[0].1.as_str(),
            errors[0].2.as_str()
        ),
        ("result_schema", "conflict", "/call")
    );
}

#[test]
fn r27_of_two_checks_the_passing_one_resets_the_failing_one_counts_and_an_omitted_one_keeps() {
    // R27, I11: with `verify_checks` `docs` and `rust`, counted 1 and 2, a verification where
    // `docs` fails adds one to its count; `rust` passing resets its count, and `rust` not reported
    // keeps it, with no passing check named (#505, decided by the maintainer on 2026-12-22).
    for (runs, passing, rust) in [
        (
            &[("docs", "failure"), ("rust", "success")][..],
            json!(["rust"]),
            None,
        ),
        (&[("docs", "failure")][..], json!([]), Some(2)),
    ] {
        let mut ledger = at_verify(&[(LimitKey::SameFailure, 5)]);
        docs_and_rust(&mut ledger);
        let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
        issue.failures.insert(ToolName::new("docs"), 1);
        issue.failures.insert(ToolName::new("rust"), 2);
        let input = step(&mut ledger, IssueStep::Verify, None);
        let started = accepted(&mut ledger, &input).remove(0);
        let body = verification(&sha('a'), runs, &[file("C1", true), passing_test("C2")]);
        let events = accepted(&mut ledger, &verified(&started, body));
        assert_eq!(kinds(&events), ["attempt_failed"]);
        assert_eq!(payload(&events[0])["failing_checks"], json!(["docs"]));
        assert_eq!(payload(&events[0])["passing_checks"], passing);
        let failures = &ledger.state.issues[&number(ISSUE)].failures;
        assert_eq!(failures.get(&ToolName::new("docs")), Some(&2));
        assert_eq!(failures.get(&ToolName::new("rust")).copied(), rust);
    }
}

#[test]
fn r96_the_errors_of_unexpected_checks_are_bounded_and_copy_the_dispatch_checks_once() {
    // R96, AGENTS.md (linear work on untrusted input): at most RESULT_ERRORS_MAX errors, the
    // others counted in `errors_omitted`; the checks of the dispatch only in the first error.
    use wayloop_schemas::event::kinds::RESULT_ERRORS_MAX;
    let (mut ledger, started) = verify_dispatched(&[]);
    let names: Vec<String> = (0..RESULT_ERRORS_MAX + 5)
        .map(|i| format!("extra-{i:03}"))
        .collect();
    let mut checks: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "success")).collect();
    checks.push(("rust", "success"));
    let body = verification(&sha('a'), &checks, &[file("C1", true), passing_test("C2")]);
    let events = accepted(&mut ledger, &verified(&started, body));
    let errors = rejected(&events);
    assert_eq!(errors.len(), RESULT_ERRORS_MAX);
    assert_eq!(errors[0].3, json!(["rust"]));
    assert_eq!(errors[1].3, Value::Null);
    assert_eq!(errors[1].2, "/checks/1/name");
    let found = events
        .iter()
        .find(|e| e.kind.id() == "result_rejected")
        .unwrap();
    assert_eq!(payload(found)["errors_omitted"], 5);
}

/// [`at_verify`] under the `verify_checks` `docs` and `rust`, with its `command` item C3 on the
/// check `docs` (AC121).
fn c3_on_docs() -> Ledger {
    let mut ledger = at_verify(&[]);
    docs_and_rust(&mut ledger);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.item_targets[2].check = Some(ToolName::new("docs"));
    ledger
}

/// Records a `policy_set` whose `verify_checks` are `rust` alone, every other rule unchanged, as
/// an approved revision (R87); its revision.
fn docs_removed(ledger: &mut Ledger) -> Value {
    let mut set = ledger
        .events
        .iter()
        .find(|e| e.kind.id() == "policy_set")
        .map(payload)
        .unwrap();
    set["rules"]["verify_checks"] = json!(["rust"]);
    set["policy_revision"] = json!(wayloop_schemas::hash::Sha256::from_digest(&[5; 32]));
    let cause = ledger.command();
    let _set = ledger.push("policy_set", None, None, Some(&cause), &set);
    set["policy_revision"].clone()
}

/// The state of the item `C<k>` at position `at` of the issue.
fn item_state(ledger: &Ledger, at: usize) -> ItemState {
    ledger.state.issues[&number(ISSUE)].items[at].state
}

#[test]
fn ac121_a_check_removed_from_the_policy_drops_its_item_and_the_next_verification_omits_it() {
    // AC121 (its second clause), R87, R78: C3 on the check `docs`, and a `policy_set` that
    // removes `docs` from `verify_checks`: C3 is dropped, the next dispatch of `verify` lists
    // `rust` alone, and its passing result that does not report `docs` applies I10 with C3 left
    // dropped, neither confirmed nor reopened.
    let mut ledger = c3_on_docs();
    let _revision = docs_removed(&mut ledger);
    assert_eq!(item_state(&ledger, 2), ItemState::Dropped);
    let input = step(&mut ledger, IssueStep::Verify, None);
    let started = accepted(&mut ledger, &input).remove(0);
    assert_eq!(payload(&started)["checks"], json!(["rust"]));
    assert_eq!(payload(&started)["items_due"], json!(["C1", "C2"]));
    let events = taken_by(
        &mut ledger,
        &verified(&started, passing()),
        TransitionId::I10,
    );
    let confirmed: Vec<Value> = events
        .iter()
        .filter(|e| e.kind.id() == "checklist_item_confirmed")
        .map(|e| payload(e)["item"].clone())
        .collect();
    assert_eq!(confirmed, [json!("C1"), json!("C2")]);
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Review));
    assert_eq!(item_state(&ledger, 2), ItemState::Dropped);
}

#[test]
fn r78_a_check_removed_during_the_dispatch_is_still_reported_and_its_item_stays_dropped() {
    // R78 (#426, decided by the maintainer on 2026-12-21), R87: a check removed from
    // `verify_checks` after the dispatch drops its `command` item while the dispatch still lists
    // the check, so a passing result must still report it (`checks_incomplete` otherwise); one
    // that reports it applies I10 and confirms nothing of the dropped item.
    let mut ledger = c3_on_docs();
    let input = step(&mut ledger, IssueStep::Verify, None);
    let started = accepted(&mut ledger, &input).remove(0);
    let _revision = docs_removed(&mut ledger);
    assert_eq!(item_state(&ledger, 2), ItemState::Dropped);
    let items = [file("C1", true), passing_test("C2")];
    let without_docs = verification(&sha('a'), &[("rust", "success")], &items);
    let decision = super::super::decide(
        &ledger.state,
        &verified(&started, without_docs),
        &super::at(),
    );
    assert_eq!(rejected(&decision.events)[0].0, "checks_incomplete");
    assert_eq!(rejected(&decision.events)[0].3, json!(["docs"]));
    let with_docs = verification(
        &sha('a'),
        &[("docs", "success"), ("rust", "success")],
        &items,
    );
    let events = taken_by(
        &mut ledger,
        &verified(&started, with_docs),
        TransitionId::I10,
    );
    assert!(
        events
            .iter()
            .all(|e| e.kind.id() != "checklist_item_confirmed" || payload(e)["item"] != "C3")
    );
    assert_eq!(item_state(&ledger, 2), ItemState::Dropped);
}
