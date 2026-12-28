//! The tests of `decide` for a pull request opened at `verified_head` (task T7a, the row I15,
//! Tests first): the cases of AC1 for I15, linked and unlinked ((o) of T7a, decided by the
//! maintainer on 2026-12-23: the branch of the issue and `closing_issues` exactly the issue),
//! AC75 (its first clause: with no required check the merge gate opens), AC108 (its clause of
//! the merge gate under every profile), I15 at `merge` after a close, which removes the hold
//! `pull_request_closed` (R31), and an unlinked pull request of an issue already held for a
//! reconciliation ((cc) of T7a, #515, decided by the maintainer on 2026-12-28).

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::event::{ActorKind, Cause, Event, EventPayload};
use wayloop_schemas::state::{
    AutonomyProfile, HoldReason, IssueState, ReconciliationCode, RiskTier,
};
use wayloop_schemas::value::ToolName;

use super::super::super::model::Hold;
use super::super::super::rules::Cycle;
use super::super::super::transitions::TransitionId;
use super::super::Input;
use super::branch_changes::held_for_reconciliation;
use super::pull_request::{close_pull_request, observation, pull_request_at, verified_at};
use super::reports::{at_step, sha};
use super::{BRANCH, ISSUE, Ledger, accepted, issue_state, kinds, number, payload, selected};

/// The `pull_request_opened` of the pull request 32 at the head `c`, with the external identifier
/// `pull_request:32:opened`, on the branch `branch`, whose body closes the issues `closes`.
pub(crate) fn opened(c: char, branch: &str, closes: &[u64]) -> Input {
    let payload = serde_json::from_value(json!({"number": 32, "branch": branch,
        "head_sha": sha(c), "title": "Record a time entry", "closing_issues": closes}))
    .unwrap();
    observation(
        InputName::PullRequestOpened,
        "pull_request:32:opened",
        EventPayload::PullRequestOpened(payload),
    )
}

/// The ledger of an area of `tier` at `pull_request` with `verify` passed at the head `a`, the
/// step `pull_request` of the pass completed and its checkout released (I44), no pull request
/// recorded yet, and the required checks `required`.
pub(crate) fn verified_without_a_pull_request(tier: RiskTier, required: &[&str]) -> Ledger {
    let mut ledger = at_step(IssueStep::PullRequest, tier, &[]);
    verified_at(&mut ledger, 'a');
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.pull_request_pass_completed = true;
    issue.pull_request_step_completed = true;
    issue.stage.set_checkout(None);
    if let Some(policy) = ledger.state.policy.as_mut() {
        policy.rules.required_checks =
            SortedSet::new(required.iter().map(|c| ToolName::new(*c)).collect()).unwrap();
    }
    ledger
}

/// The payload of the one event of `kind` among `events`.
fn only(events: &[Event<EventPayload>], kind: &str) -> Value {
    let found: Vec<&Event<EventPayload>> = events.iter().filter(|e| e.kind.id() == kind).collect();
    assert_eq!(found.len(), 1, "{kind}: {:?}", kinds(events));
    payload(found[0])
}

#[test]
fn ac75_i15_with_no_required_check_opens_the_merge_gate() {
    // AC75 (its first clause), I15, R38: under a policy with no required check, a pull request
    // opened at `verified_head` that closes its issue is recorded, and the row of the checks it
    // chains (I16) moves the issue to `merge` and opens the merge gate.
    let mut ledger = verified_without_a_pull_request(RiskTier::Substantial, &[]);
    let input = opened('a', BRANCH, &[ISSUE]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I15]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(events[0].kind.id(), "pull_request_opened");
    assert_eq!(events[0].actor.kind, ActorKind::Tracker);
    assert_eq!(only(&events, "gate_opened")["kind"], "merge");
    assert!(!kinds(&events).contains(&"issue_blocked"));
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Merge));
    let pr = issue.pull_request.as_ref().unwrap();
    assert_eq!(pr.number.get().get(), 32);
    assert_eq!(pr.head, issue.verified_head.unwrap());
}

#[test]
fn ac108_i15_never_waives_the_merge_gate_without_a_required_check() {
    // AC108 (its clause of the merge gate), R78, R61: under each profile, with no required
    // check and an issue of the tier `small`, the pull request opened at `verified_head` records
    // `gate_opened` of kind `merge` and no `gate_waived`.
    for profile in [
        AutonomyProfile::Supervised,
        AutonomyProfile::Critical,
        AutonomyProfile::Delegated,
    ] {
        let mut ledger = verified_without_a_pull_request(RiskTier::Small, &[]);
        if let Some(policy) = ledger.state.policy.as_mut() {
            policy.rules.autonomy_profile = profile;
        }
        let events = accepted(&mut ledger, &opened('a', BRANCH, &[ISSUE]));
        assert_eq!(only(&events, "gate_opened")["kind"], "merge", "{profile:?}");
        assert!(!kinds(&events).contains(&"gate_waived"), "{profile:?}");
    }
}

#[test]
fn ac1_i15_records_the_pull_request_and_waits_for_its_required_checks() {
    // I15, R38, AC75 (its second clause, as far as the state: the wait for the checks; the stop
    // reason `awaiting_checks` is reported by `next_steps`, T8): with the required check `rust`
    // and no conclusion of it, the pull request is recorded, no row of the checks applies, and
    // the issue waits at `pull_request`.
    let mut ledger = verified_without_a_pull_request(RiskTier::Substantial, &["rust"]);
    let input = opened('a', BRANCH, &[ISSUE]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I15]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(kinds(&events), ["pull_request_opened"]);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(issue.pull_request.is_some());
    assert!(issue.holds.is_empty());
}

#[test]
fn ac1_i15_a_pull_request_that_does_not_close_its_issue_holds_it() {
    // I15, SPEC-0001 R10, (o) of T7a: the pull request must be on the branch of the issue and
    // its body must close exactly the issue. Otherwise it is recorded, the issue is held with
    // `reconciliation_required` (`pull_request_unlinked`), and no row of the checks is chained,
    // even with no required check.
    let on_its_branch = |closes: &str| {
        format!(
            "The pull request 32 on the branch {BRANCH} does not close this issue alone: its body \
             closes {closes}."
        )
    };
    for (branch, closes, detail) in [
        (BRANCH, vec![], on_its_branch("no issue")),
        (BRANCH, vec![ISSUE, 13], on_its_branch("#12, #13")),
        (BRANCH, vec![13], on_its_branch("#13")),
        (
            "feat/12-another-branch",
            vec![ISSUE],
            format!(
                "The pull request 32 is on the branch feat/12-another-branch, not on the branch \
                 of this issue, {BRANCH}; its body closes #12."
            ),
        ),
    ] {
        let mut ledger = verified_without_a_pull_request(RiskTier::Substantial, &[]);
        let input = opened('a', branch, &closes);
        assert_eq!(selected(&ledger, &input), [TransitionId::I15], "{closes:?}");
        let events = accepted(&mut ledger, &input);
        assert_eq!(
            kinds(&events),
            [
                "pull_request_opened",
                "reconciliation_required",
                "issue_blocked"
            ],
            "{branch} {closes:?}"
        );
        let required = payload(&events[1]);
        assert_eq!(required["code"], "pull_request_unlinked");
        assert_eq!(required["detail"], detail);
        assert_eq!(required.get("subject"), None);
        assert_eq!(events[1].actor.kind, ActorKind::Engine);
        assert_eq!(payload(&events[2])["reason"], "reconciliation_required");
        let issue = &ledger.state.issues[&number(ISSUE)];
        assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
        assert!(issue.pull_request.is_some());
        assert_eq!(
            issue.holds[&(HoldReason::ReconciliationRequired, None)],
            Hold {
                code: Some(ReconciliationCode::PullRequestUnlinked)
            }
        );
    }
}

/// The ledger at `merge` after the pull request of the tests was closed: held with
/// `pull_request_closed`, the pull request kept in `closed_pull_request`, `verify` passed at
/// the head `a`.
fn closed_at_merge() -> Ledger {
    let mut ledger = verified_without_a_pull_request(RiskTier::Substantial, &["rust"]);
    pull_request_at(&mut ledger, &['a']);
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    issue.enter(IssueState::Step(IssueStep::Merge));
    close_pull_request(&mut ledger);
    ledger
}

#[test]
fn r31_i15_at_merge_records_the_new_pull_request_and_removes_the_hold_of_the_close() {
    // I15 at `merge` (final check 4), R31: a new pull request at `verified_head` that closes the
    // issue is recorded, the issue returns to `pull_request`, `closed_pull_request` is dropped
    // and the hold `pull_request_closed` is removed with `hold_removed` and `issue_unblocked`
    // last, at the final state.
    let mut ledger = closed_at_merge();
    let input = opened('a', BRANCH, &[ISSUE]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I15]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["pull_request_opened", "hold_removed", "issue_unblocked"]
    );
    assert_eq!(payload(&events[1])["reason"], "pull_request_closed");
    assert_eq!(payload(&events[1])["issue_state"], "pull_request");
    assert_eq!(payload(&events[2])["resumed_at"], "pull_request");
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::PullRequest)
    );
    assert!(issue.closed_pull_request.is_none());
    assert!(issue.holds.is_empty());
    assert_eq!(issue.pull_request.as_ref().unwrap().number.get().get(), 32);
}

#[test]
fn r31_i15_unlinked_after_a_close_removes_the_hold_of_the_close_and_stays_held() {
    // I15: an unlinked pull request after a close records its hold, then `hold_removed` for the
    // hold `pull_request_closed` it removed, and nothing more: no `issue_unblocked`, since the
    // issue stays held (#357, decided by the maintainer on 2026-12-06).
    let mut ledger = closed_at_merge();
    let events = accepted(&mut ledger, &opened('a', BRANCH, &[]));
    assert_eq!(
        kinds(&events),
        [
            "pull_request_opened",
            "reconciliation_required",
            "issue_blocked",
            "hold_removed"
        ]
    );
    assert_eq!(payload(&events[3])["reason"], "pull_request_closed");
    let holds = &ledger.state.issues[&number(ISSUE)].holds;
    assert_eq!(
        holds.keys().map(|(r, _)| *r).collect::<Vec<_>>(),
        [HoldReason::ReconciliationRequired]
    );
}

/// `ledger` with its issue also held with `reconciliation_required` of the code
/// `status_change_unapproved`, as I53 leaves it (R79).
fn held_for_a_status_change(mut ledger: Ledger) -> Ledger {
    held_for_reconciliation(&mut ledger, ReconciliationCode::StatusChangeUnapproved);
    ledger
}

/// Asserts that the issue of the tests holds only `reconciliation_required`, with the code
/// `status_change_unapproved` it had before the input ((cc) of T7a).
fn assert_held_for_the_status_change_only(ledger: &Ledger) {
    assert_eq!(
        ledger.state.issues[&number(ISSUE)]
            .holds
            .iter()
            .collect::<Vec<_>>(),
        [(
            &(HoldReason::ReconciliationRequired, None),
            &Hold {
                code: Some(ReconciliationCode::StatusChangeUnapproved)
            }
        )]
    );
}

#[test]
fn cc_an_unlinked_pull_request_of_an_issue_held_for_reconciliation_is_only_named() {
    // I15, (cc) of T7a (#515, decided by the maintainer on 2026-12-28), as (y) for R79: the issue
    // is already held with `reconciliation_required`, here for an unapproved status change. The
    // unlinked pull request is recorded and named by its `reconciliation_required`
    // (`pull_request_unlinked`), with no second hold and no `issue_blocked`, and the hold held
    // keeps its code, so that only a person removes it. A pull request that closes its issue is
    // decided as before, and leaves the hold and its code as they are.
    let mut ledger = held_for_a_status_change(verified_without_a_pull_request(
        RiskTier::Substantial,
        &["rust"],
    ));
    let unlinked = opened('a', BRANCH, &[]);
    assert_eq!(selected(&ledger, &unlinked), [TransitionId::I15]);
    let mut linked_ledger = ledger.clone();
    let events = accepted(&mut ledger, &unlinked);
    assert_eq!(
        kinds(&events),
        ["pull_request_opened", "reconciliation_required"]
    );
    let required = payload(&events[1]);
    assert_eq!(required["code"], "pull_request_unlinked");
    assert_eq!(
        required["detail"],
        format!(
            "The pull request 32 on the branch {BRANCH} does not close this issue alone: its body \
             closes no issue."
        )
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(issue.pull_request.is_some());
    assert_held_for_the_status_change_only(&ledger);
    let events = accepted(&mut linked_ledger, &opened('a', BRANCH, &[ISSUE]));
    assert_eq!(kinds(&events), ["pull_request_opened"]);
    assert_held_for_the_status_change_only(&linked_ledger);
}

#[test]
fn cc_an_unlinked_pull_request_after_a_close_of_an_issue_held_for_reconciliation() {
    // I15, (cc) of T7a (#515, decided by the maintainer on 2026-12-28): after a close, the
    // unlinked pull request removes the hold `pull_request_closed`, is named by its
    // `reconciliation_required`, and enters no second hold; the issue stays held with the code
    // it had, so no `issue_unblocked`.
    let mut ledger = held_for_a_status_change(closed_at_merge());
    let events = accepted(&mut ledger, &opened('a', BRANCH, &[13]));
    assert_eq!(
        kinds(&events),
        [
            "pull_request_opened",
            "reconciliation_required",
            "hold_removed"
        ]
    );
    assert_eq!(
        payload(&events[1])["detail"],
        format!(
            "The pull request 32 on the branch {BRANCH} does not close this issue alone: its body \
             closes #13."
        )
    );
    assert_eq!(payload(&events[2])["reason"], "pull_request_closed");
    assert_held_for_the_status_change_only(&ledger);
    assert!(
        ledger.state.issues[&number(ISSUE)]
            .closed_pull_request
            .is_none()
    );
}

#[test]
fn i15_the_reconciliation_of_another_payload_is_a_failure_of_the_engine() {
    // The `reconciliation_required` of I15 names the pull request from the `pull_request_opened`
    // that the input carries; for another payload, which `payload_defect` refuses before any
    // row, it is a failure of the engine, never a text that names no pull request (review of
    // #552).
    let ledger = verified_without_a_pull_request(RiskTier::Substantial, &[]);
    let mut input = opened('a', BRANCH, &[]);
    input.payload = None;
    let issue = &ledger.state.issues[&number(ISSUE)];
    let cause = Cause::Observation {
        external_id: input.external_id.clone().unwrap(),
    };
    let context = super::super::context_of(&ledger.state, &input, number(ISSUE), issue, cause);
    let failure = super::super::merge::unlinked(&context).unwrap_err();
    let report = serde_json::to_value(&*failure).unwrap();
    assert_eq!(report["errors"][0]["code"], "internal_error");
}
