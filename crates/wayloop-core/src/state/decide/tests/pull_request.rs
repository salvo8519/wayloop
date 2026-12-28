//! The tests of `decide` for the observations of a pull request (task T7a, first part, Tests
//! first): the cases of AC1 for the rows I21, I23, I41, I42, I47, I49 and I51, `head_unchanged` on
//! each guard of I21, I22, I39, I41 and I43 for a `pull_request_synchronized` at the recorded head
//! with a new `external_id`, an observation that fails a guard of its row recorded as
//! `input_ignored` with the code of that guard and nothing else, a force-push back to an earlier
//! head recorded as a new head with the conclusions of its checks restored from `seen_checks`,
//! `verified_head_unpublished` sending a passing and a failing check run to I51, the clauses of
//! AC65 on I42, I47 and I51, and AC35 as a property test over decided sequences.

use std::collections::BTreeMap;

use proptest::prelude::*;
use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::event::{ActorKind, EventPayload};
use wayloop_schemas::hash::CommitSha;
use wayloop_schemas::state::{HoldReason, IssueState, RiskTier};
use wayloop_schemas::value::{ExternalId, ToolName};

use super::super::super::model::{Checks, ClosedPullRequest, PullRequest};
use super::super::super::transitions::TransitionId;
use super::super::super::view::Head;
use super::super::{Input, decide};
use super::reports::{at_step, sha};
use super::{
    BRANCH, ISSUE, Ledger, accepted, at, issue_state, kinds, number, observed_by_tracker, payload,
    refused_as_an_internal_error, selected, step, taken_by,
};

/// The number of the pull request of the tests.
const PULL_REQUEST: u64 = 31;

/// The commit of the head named `c` in the tests.
pub(crate) fn commit(c: char) -> CommitSha {
    CommitSha::parse(&sha(c)).unwrap()
}

/// The ledger at `to` with the required checks `docs` and `rust`, and the pull request recorded
/// with the heads `heads` in order, the last the recorded head.
pub(crate) fn with_pull_request(to: IssueStep, heads: &[char]) -> Ledger {
    with_pull_request_limited(to, heads, &[])
}

/// [`with_pull_request`] with `limits` given.
pub(crate) fn with_pull_request_limited(
    to: IssueStep,
    heads: &[char],
    limits: &[(super::super::super::config::LimitKey, u64)],
) -> Ledger {
    let mut ledger = at_step(to, RiskTier::Substantial, limits);
    if let Some(policy) = ledger.state.policy.as_mut() {
        policy.rules.required_checks =
            SortedSet::new(vec![ToolName::new("docs"), ToolName::new("rust")]).unwrap();
    }
    pull_request_at(&mut ledger, heads);
    ledger
}

/// Records the pull request of the tests on the issue with the heads `heads` in order, the last
/// the recorded head, each met now when the issue has not met it.
pub(crate) fn pull_request_at(ledger: &mut Ledger, heads: &[char]) {
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let heads: Vec<Head> = heads.iter().map(|c| issue.head_of(&commit(*c))).collect();
    issue.pull_request = Some(PullRequest {
        number: wayloop_schemas::value::PullRequestNumber::new(
            core::num::NonZeroU64::new(PULL_REQUEST).unwrap(),
        ),
        head: *heads.last().unwrap(),
        heads: heads.into_iter().collect(),
        head_pending: false,
        seen_checks: BTreeMap::new(),
    });
}

/// Closes the pull request of the issue of the tests without a merge, as I25 leaves it: the pull
/// request and its checks kept in `closed_pull_request`, and the hold `pull_request_closed`.
pub(crate) fn close_pull_request(ledger: &mut Ledger) {
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let pull_request = issue.pull_request.take().unwrap();
    issue.closed_pull_request = Some(ClosedPullRequest {
        pull_request,
        checks: std::mem::take(&mut issue.checks),
    });
    let _key = super::branch_changes::held(ledger, HoldReason::PullRequestClosed, None);
}

/// The merge gate of the issue of the tests, as the view holds it ((p) of T7a, decided by the
/// maintainer on 2026-12-23).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GateAt {
    /// Opened and pending.
    Pending,
    /// Opened and approved.
    Approved,
    /// Waived (I17), with no gate opened.
    Waived,
}

/// The gate of [`merge_gate_at`], as the hash of a `gate_opened` names it.
pub(crate) fn merge_gate_ref() -> wayloop_schemas::hash::GateRef {
    wayloop_schemas::hash::GateRef::new(wayloop_schemas::hash::Sha256::from_digest(&[9; 32]))
}

/// Gives the issue of the tests the merge gate `gate`: an opened gate kept in the state with its
/// reference, [`merge_gate_ref`], pending or approved, or a waiver with no gate. The one
/// realisation of a merge gate for the tests of `decide` and for the conformance.
pub(crate) fn merge_gate_at(state: &mut super::super::super::model::State, gate: GateAt) {
    use super::super::super::model::{Gate, GateStanding, MergeGate};
    let at = merge_gate_ref();
    let (merge_gate, opened) = match gate {
        GateAt::Pending => (MergeGate::Pending(at.clone()), Some(GateStanding::Pending)),
        GateAt::Approved => (
            MergeGate::Approved(at.clone()),
            Some(GateStanding::Resolved(
                wayloop_schemas::state::Resolution::Approved,
            )),
        ),
        GateAt::Waived => (MergeGate::Waived, None),
    };
    if let Some(issue) = state.issues.get_mut(&number(ISSUE)) {
        issue.merge_gate = merge_gate;
    }
    if let Some(gate_state) = opened {
        let _before = state.gates.insert(
            at,
            Gate {
                kind: wayloop_schemas::state::GateKind::Merge,
                issue: Some(number(ISSUE)),
                question: None,
                standing: gate_state,
                overlap: None,
            },
        );
    }
}

/// Sets `verified_head` of the issue to the head `c`, met now when the issue has not met it.
pub(crate) fn verified_at(ledger: &mut Ledger, c: char) {
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.verified_head = Some(issue.head_of(&commit(c)));
}

/// [`with_pull_request`] at `pull_request` with `verified_head` at `verified` and the step
/// `pull_request` dispatched.
pub(crate) fn pull_request_dispatched(heads: &[char], verified: char) -> Ledger {
    pull_request_dispatched_limited(heads, verified, &[])
}

/// [`pull_request_dispatched`] with `limits` given.
pub(crate) fn pull_request_dispatched_limited(
    heads: &[char],
    verified: char,
    limits: &[(super::super::super::config::LimitKey, u64)],
) -> Ledger {
    let mut ledger = with_pull_request_limited(IssueStep::PullRequest, heads, limits);
    verified_at(&mut ledger, verified);
    let dispatch = step(&mut ledger, IssueStep::PullRequest, None);
    accepted(&mut ledger, &dispatch);
    ledger
}

/// The observation `name` of the tracker carrying `payload`, with the external identifier `id`.
pub(crate) fn observation(name: InputName, id: &str, payload: EventPayload) -> Input {
    observed_by_tracker(name, id, Some(payload))
}

/// A `pull_request_synchronized` to the head `c`, from the head `from`.
pub(crate) fn synchronized(id: &str, c: char, from: char) -> Input {
    let payload = serde_json::from_value(json!({"number": PULL_REQUEST,
        "branch": BRANCH, "head_sha": sha(c), "previous_head_sha": sha(from)}))
    .unwrap();
    observation(
        InputName::PullRequestSynchronized,
        id,
        EventPayload::PullRequestSynchronized(payload),
    )
}

/// A `pull_request_closed` of the pull request of the tests at the head `c`.
pub(crate) fn closed_at(id: &str, c: char) -> Input {
    let payload = serde_json::from_value(json!({"number": PULL_REQUEST,
        "branch": BRANCH, "head_sha": sha(c),
        "closed_at": "2027-01-15T17:41:00Z", "occurrence": 1}))
    .unwrap();
    observation(
        InputName::PullRequestClosed,
        id,
        EventPayload::PullRequestClosed(payload),
    )
}

/// The payload of a `pull_request_reopened` of the pull request `number` on the branch of the
/// tests at the commit `head` (I26): the one form for the tests of `decide` and the conformance.
pub(crate) fn reopened_payload(number: u64, head: &str) -> Option<EventPayload> {
    serde_json::from_value(json!({"number": number, "branch": BRANCH, "head_sha": head,
        "reopened_at": "2027-01-15T17:42:00Z", "occurrence": 1}))
    .ok()
    .map(EventPayload::PullRequestReopened)
}

/// A `pull_request_reopened` of the pull request `number` at the head `c` (I26).
pub(crate) fn reopened_of(id: &str, number: u64, c: char) -> Input {
    observation(
        InputName::PullRequestReopened,
        id,
        reopened_payload(number, &sha(c)).unwrap(),
    )
}

/// A `pull_request_reopened` of the pull request of the tests at the head `c` (I26).
pub(crate) fn reopened_at(id: &str, c: char) -> Input {
    reopened_of(id, PULL_REQUEST, c)
}

/// A `pull_request_checks_completed` at the head `c` with the conclusions `checks`.
pub(crate) fn checks_at(id: &str, c: char, checks: &[(&str, &str)]) -> Input {
    let checks: Vec<Value> = checks
        .iter()
        .map(|(name, conclusion)| json!({"name": name, "conclusion": conclusion}))
        .collect();
    let payload = serde_json::from_value(json!({"number": PULL_REQUEST, "head_sha": sha(c),
        "suite": "ci", "checks": checks}))
    .unwrap();
    observation(
        InputName::PullRequestChecksCompleted,
        id,
        EventPayload::PullRequestChecksCompleted(payload),
    )
}

/// A `pull_request_review_submitted` at the head `c` asking for changes.
fn review_at(id: &str, c: char) -> Input {
    let payload = serde_json::from_value(json!({"number": PULL_REQUEST, "head_sha": sha(c),
        "reviewer": "maintainer", "state": "changes_requested"}))
    .unwrap();
    observation(
        InputName::PullRequestReviewSubmitted,
        id,
        EventPayload::PullRequestReviewSubmitted(payload),
    )
}

/// The pull request of the issue.
fn pull_request(ledger: &Ledger) -> PullRequest {
    ledger.state.issues[&number(ISSUE)]
        .pull_request
        .clone()
        .unwrap()
}

/// The head of the commit `c` in the issue.
pub(crate) fn head(ledger: &Ledger, c: char) -> Head {
    ledger.state.issues[&number(ISSUE)].head_index[&commit(c)]
}

/// The conclusions `(name, conclusion)` as the state holds them.
pub(crate) fn conclusions(checks: &[(&str, CheckConclusion)]) -> Checks {
    checks
        .iter()
        .map(|(name, c)| (ToolName::new(*name), *c))
        .collect()
}

/// The `input_ignored` that `events` are, alone: its code, pointer and `expected`.
fn ignored_alone(events: &[wayloop_schemas::event::Event<EventPayload>]) -> (String, Value, Value) {
    assert_eq!(kinds(events), ["input_ignored"]);
    let p = payload(&events[0]);
    (
        p["code"].as_str().unwrap().to_owned(),
        p["pointer"].clone(),
        p["expected"].clone(),
    )
}

#[test]
fn ac1_i21_a_synchronisation_at_the_verified_head_during_the_dispatch_records_it() {
    // I21: at `pull_request` with its dispatch open, the pushed `verified_head` H2 is recorded,
    // `head_pending` cleared, and the checks are applied when the dispatch closes (I44).
    let mut ledger = pull_request_dispatched(&['1'], '2');
    let input = synchronized("pull_request:31:sync:2", '2', '1');
    let events = taken_by(&mut ledger, &input, TransitionId::I21);
    assert_eq!(kinds(&events), ["pull_request_synchronized"]);
    assert_eq!(events[0].actor.id.as_str(), "tracker");
    let pr = pull_request(&ledger);
    assert_eq!(pr.head, head(&ledger, '2'));
    assert_eq!(
        pr.heads.as_slice(),
        [head(&ledger, '1'), head(&ledger, '2')]
    );
    assert!(!pr.head_pending);
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::PullRequest)
    );
}

#[test]
fn ac65_i41_a_synchronisation_at_build_after_a_failed_check_records_the_head_only() {
    // AC65, I41: at `build` after a failed required check (`head_pending`), H2 is recorded, the
    // issue stays at `build` with no hold, and `head_pending` is cleared.
    let mut ledger = with_pull_request(IssueStep::Build, &['1']);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.pull_request.as_mut().unwrap().head_pending = true;
    let attempt = issue.attempt;
    let input = synchronized("pull_request:31:sync:2", '2', '1');
    let events = taken_by(&mut ledger, &input, TransitionId::I41);
    assert_eq!(kinds(&events), ["pull_request_synchronized"]);
    let pr = pull_request(&ledger);
    assert_eq!(pr.head, head(&ledger, '2'));
    assert!(!pr.head_pending);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
    assert_eq!(issue.holds, BTreeMap::new());
    assert_eq!(issue.attempt, attempt);
}

/// The ledger of each row whose guard `head_unchanged` reads a `pull_request_synchronized`, with
/// the recorded head H1 (R37): I21 and I22 at `verified_head` H1, I39 and I43 with
/// `verified_head` H2, I41 at `build`.
fn at_each_row_of_head_unchanged() -> Vec<(TransitionId, Ledger)> {
    let i21 = pull_request_dispatched(&['1'], '1');
    let mut i22 = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut i22, '1');
    let mut i39 = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut i39, '2');
    let i41 = with_pull_request(IssueStep::Build, &['1']);
    let mut i43 = with_pull_request(IssueStep::Review, &['1']);
    verified_at(&mut i43, '2');
    vec![
        (TransitionId::I21, i21),
        (TransitionId::I22, i22),
        (TransitionId::I39, i39),
        (TransitionId::I41, i41),
        (TransitionId::I43, i43),
    ]
}

#[test]
fn r37_a_synchronisation_at_the_recorded_head_is_ignored_with_head_unchanged_on_each_row() {
    // R37, AC84 (its clause of `head_unchanged`): on each of I21, I22, I39, I41 and I43, a
    // `pull_request_synchronized` at the recorded head with a new `external_id` fails the guard
    // `head_unchanged` of its row and records `input_ignored` with that code and nothing else:
    // the recorded head in `expected`, at the head the payload names; only the identity of the
    // observation is recorded (R33).
    for (row, mut ledger) in at_each_row_of_head_unchanged() {
        let input = synchronized("pull_request:31:sync:again", '1', '0');
        assert_eq!(selected(&ledger, &input), [row], "{row:?}");
        let before = ledger.state.issues[&number(ISSUE)].clone();
        let events = accepted(&mut ledger, &input);
        let (code, pointer, expected) = ignored_alone(&events);
        assert_eq!(code, "head_unchanged", "{row:?}");
        assert_eq!(pointer, "/payload/head_sha", "{row:?}");
        assert_eq!(expected, json!([sha('1')]), "{row:?}");
        assert_eq!(events[0].actor.kind, ActorKind::Engine, "{row:?}");
        assert_eq!(ledger.state.issues[&number(ISSUE)], before, "{row:?}");
        assert!(
            ledger
                .state
                .external_ids
                .contains(&ExternalId::new("pull_request:31:sync:again"))
        );
    }
}

#[test]
fn ac38_i23_a_check_run_and_a_review_at_a_stale_head_are_ignored_with_head_stale() {
    // AC38, I23, R37: with `heads` H1, H2 and H2 recorded, a check run at H1 records its
    // `pull_request_checks_completed`, whose conclusions are kept in `seen_checks` at H1, then
    // `input_ignored` with `head_stale`; a review at H1 records only the `input_ignored`.
    let mut ledger = with_pull_request(IssueStep::Build, &['1', '2']);
    let run = checks_at("check:1", '1', &[("docs", "success"), ("rust", "failure")]);
    let events = taken_by(&mut ledger, &run, TransitionId::I23);
    assert_eq!(
        kinds(&events),
        ["pull_request_checks_completed", "input_ignored"]
    );
    let p = payload(&events[1]);
    assert_eq!(p["code"], "head_stale");
    assert_eq!(p["expected"], json!([sha('2')]));
    let h1 = head(&ledger, '1');
    assert_eq!(
        pull_request(&ledger).seen_checks[&h1],
        conclusions(&[
            ("docs", CheckConclusion::Success),
            ("rust", CheckConclusion::Failure)
        ])
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(
        issue.checks,
        Checks::new(),
        "the recorded head keeps its checks"
    );
    assert_eq!(issue.attempt, 1);
    let review = review_at("review:1", '1');
    assert_eq!(selected(&ledger, &review), [TransitionId::I23]);
    let (code, _, _) = ignored_alone(&accepted(&mut ledger, &review));
    assert_eq!(code, "head_stale");
}

#[test]
fn ac65_i42_a_check_run_at_build_updates_checks_only() {
    // AC65, I42, B3: a re-run of `rust` at the recorded head while the issue is at `build`,
    // passing or failing, changes only the conclusion of `rust`; no `attempt_failed`, no count
    // of R27 changes.
    for conclusion in ["success", "failure"] {
        let mut ledger = with_pull_request(IssueStep::Build, &['1']);
        let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
        issue.checks = conclusions(&[
            ("docs", CheckConclusion::Success),
            ("rust", CheckConclusion::Failure),
        ]);
        issue.failures.insert(ToolName::new("rust"), 1);
        let input = checks_at("check:2", '1', &[("rust", conclusion)]);
        let events = taken_by(&mut ledger, &input, TransitionId::I42);
        assert_eq!(kinds(&events), ["pull_request_checks_completed"]);
        let issue = &ledger.state.issues[&number(ISSUE)];
        let rust = if conclusion == "success" {
            CheckConclusion::Success
        } else {
            CheckConclusion::Failure
        };
        assert_eq!(
            issue.checks,
            conclusions(&[("docs", CheckConclusion::Success), ("rust", rust)])
        );
        assert_eq!(issue.attempt, 1);
        assert_eq!(issue.failures[&ToolName::new("rust")], 1);
        assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
    }
}

#[test]
fn ac65_i47_checks_at_a_head_not_yet_observed_are_kept_in_pending_checks() {
    // AC65, I47, B4: a run at H4, a head of the pull request not in `heads`, is kept in
    // `pending_checks` at H4 and changes nothing else.
    let mut ledger = with_pull_request(IssueStep::Build, &['1']);
    let input = checks_at("check:4", '4', &[("docs", "success")]);
    let events = taken_by(&mut ledger, &input, TransitionId::I47);
    assert_eq!(kinds(&events), ["pull_request_checks_completed"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(
        issue.pending_checks[&head(&ledger, '4')],
        conclusions(&[("docs", CheckConclusion::Success)])
    );
    assert_eq!(issue.checks, Checks::new());
    assert_eq!(pull_request(&ledger).heads.as_slice(), [head(&ledger, '1')]);
}

#[test]
fn ac1_i49_a_check_run_during_the_pull_request_dispatch_updates_checks() {
    // I49, Q20: with the dispatch of `pull_request` open, a run at the recorded head updates
    // `checks`; I44 applies them when the dispatch closes.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    let input = checks_at("check:1", '1', &[("docs", "success"), ("rust", "failure")]);
    let events = taken_by(&mut ledger, &input, TransitionId::I49);
    assert_eq!(kinds(&events), ["pull_request_checks_completed"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(
        issue.checks,
        conclusions(&[
            ("docs", CheckConclusion::Success),
            ("rust", CheckConclusion::Failure)
        ])
    );
    assert_eq!(issue.attempt, 1);
    assert!(issue.stage.dispatch().is_some());
}

#[test]
fn ac65_i51_a_run_with_a_cancelled_check_keeps_the_issue_at_pull_request() {
    // AC65, I51: with no dispatch, `docs` `success` and `rust` `cancelled` select neither I16,
    // I17, I20 nor I39: the run is recorded, `checks` holds `docs` `success` and no `rust`.
    let mut ledger = with_pull_request(IssueStep::PullRequest, &['1']);
    verified_at(&mut ledger, '1');
    let input = checks_at(
        "check:1",
        '1',
        &[("docs", "success"), ("rust", "cancelled")],
    );
    let events = taken_by(&mut ledger, &input, TransitionId::I51);
    assert_eq!(kinds(&events), ["pull_request_checks_completed"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(
        issue.checks,
        conclusions(&[("docs", CheckConclusion::Success)])
    );
    assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
}

#[test]
fn r38_while_verified_head_is_unpublished_a_passing_or_failing_run_only_updates_checks() {
    // R38, I51, AC84 (its clause of `verified_head` not in `heads`): recorded at H2 with
    // `verified_head` H3 not in `heads`, a run that makes every required check `success`, or one
    // `failure`, only updates `checks`: no attempt counted, no move, no gate, no
    // `attempt_failed`.
    for conclusion in ["success", "failure"] {
        let mut ledger = with_pull_request(IssueStep::PullRequest, &['1', '2']);
        verified_at(&mut ledger, '3');
        let input = checks_at("check:2", '2', &[("docs", "success"), ("rust", conclusion)]);
        assert_eq!(
            selected(&ledger, &input),
            [TransitionId::I51],
            "{conclusion}"
        );
        let events = accepted(&mut ledger, &input);
        assert_eq!(kinds(&events), ["pull_request_checks_completed"]);
        let issue = &ledger.state.issues[&number(ISSUE)];
        assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
        assert_eq!(issue.attempt, 1);
        assert!(!pull_request(&ledger).head_pending);
        assert_eq!(issue.checks.len(), 2);
    }
}

#[test]
fn r37_a_force_push_back_is_a_new_head_and_restores_its_checks_from_seen_checks() {
    // R37, final check 5 and 6: at `build`, every required check `success` at H1, a push of H2
    // (I41) keeps them in `seen_checks` at H1; a force-push back to H1 (I41 again) records H1 as
    // a new head, appended to `heads` again, with its conclusions restored into `checks`.
    let mut ledger = with_pull_request(IssueStep::Build, &['1']);
    let green = checks_at("check:1", '1', &[("docs", "success"), ("rust", "success")]);
    accepted(&mut ledger, &green);
    let forward = synchronized("sync:2", '2', '1');
    assert_eq!(selected(&ledger, &forward), [TransitionId::I41]);
    accepted(&mut ledger, &forward);
    assert_eq!(ledger.state.issues[&number(ISSUE)].checks, Checks::new());
    let back = synchronized("sync:1", '1', '2');
    let events = taken_by(&mut ledger, &back, TransitionId::I41);
    assert_eq!(kinds(&events), ["pull_request_synchronized"]);
    let (h1, h2) = (head(&ledger, '1'), head(&ledger, '2'));
    let pr = pull_request(&ledger);
    assert_eq!(pr.heads.as_slice(), [h1, h2, h1]);
    assert_eq!(pr.head, h1);
    assert_eq!(
        ledger.state.issues[&number(ISSUE)].checks,
        conclusions(&[
            ("docs", CheckConclusion::Success),
            ("rust", CheckConclusion::Success)
        ])
    );
}

#[test]
fn section_input_classes_a_payload_of_another_kind_is_a_defect_of_the_runtime() {
    // Section Input classes: the runtime builds the input, so a payload that is not that of the
    // event of its name is refused as an internal error and records nothing.
    let ledger = with_pull_request(IssueStep::Build, &['1']);
    let mut input = synchronized("sync:2", '2', '1');
    input.name = InputName::PullRequestChecksCompleted;
    refused_as_an_internal_error(&ledger, &input);
}

#[test]
fn section_input_classes_an_observation_without_its_payload_is_a_defect_of_the_runtime() {
    // A row that records the observed event needs its payload: one the runtime built without it
    // is refused as an internal error and records nothing.
    let ledger = with_pull_request(IssueStep::Build, &['1']);
    let mut input = checks_at("check:1", '1', &[("docs", "success")]);
    let full = decide(&ledger.state, &input, &at());
    assert!(full.refusal.is_none());
    input.payload = None;
    refused_as_an_internal_error(&ledger, &input);
    // A synchronisation without its payload names no head: it is not taken as one at the
    // recorded head and ignored with `head_unchanged`, which would record a defect of the
    // runtime as a fact (review of #515, item 1).
    let mut sync = synchronized("sync:2", '2', '1');
    sync.payload = None;
    refused_as_an_internal_error(&ledger, &sync);
}

#[test]
fn heads_keep_their_order_and_answer_membership_from_their_set() {
    // Review of #515, item 8: `heads` keeps every push in order, a head recorded again appended
    // again, and whether a head is in it is read from the set of its members.
    let heads: super::super::super::model::Heads =
        [Head(1), Head(2), Head(1)].into_iter().collect();
    assert_eq!(heads.as_slice(), [Head(1), Head(2), Head(1)]);
    assert_eq!(heads.members().len(), 2);
    assert!(heads.contains(Head(2)));
    assert!(!heads.contains(Head(3)));
}

/// The observations of the property test, by index: two synchronisations, three check runs and
/// a review, at the heads H1 and H2, each with its own external identifier.
fn delivered(index: usize) -> Input {
    match index {
        0 => synchronized("p:sync:2", '2', '1'),
        1 => synchronized("p:sync:1", '1', '2'),
        2 => checks_at(
            "p:check:1",
            '1',
            &[("docs", "success"), ("rust", "failure")],
        ),
        3 => checks_at("p:check:2", '2', &[("rust", "success")]),
        4 => checks_at("p:check:3", '3', &[("docs", "timed_out")]),
        _ => review_at("p:review:1", '1'),
    }
}

/// The state and the ledger after deciding and applying each input of `sequence` in order.
fn run(sequence: &[usize]) -> Ledger {
    let mut ledger = with_pull_request(IssueStep::Build, &['1']);
    for index in sequence {
        accepted(&mut ledger, &delivered(*index));
    }
    ledger
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    #[test]
    fn ac35_an_observation_delivered_k_times_equals_one_delivery(
        order in proptest::collection::vec(0..6_usize, 1..8),
        repeats in proptest::collection::vec(1..=5_usize, 8),
    ) {
        // AC35, R33: each observation of `order` delivered k times, k from 1 to 5, one after
        // another, gives the state and the ledger of one delivery of each (I0).
        let once = run(&order);
        let mut repeated = Vec::new();
        for (at, index) in order.iter().enumerate() {
            for _ in 0..repeats[at] {
                repeated.push(*index);
            }
        }
        let many = run(&repeated);
        prop_assert_eq!(&many.state, &once.state);
        prop_assert_eq!(many.events, once.events);
    }
}
