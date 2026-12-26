//! The tests of `decide` for the rows that open, waive or hold the merge (task T7a, third part,
//! #515, Tests first): the cases of AC1 for I16, I17 and I54 on a check run and chained by I44,
//! AC100 (the `command` items of `review` confirmed before the merge gate), AC108 (its merge gate
//! clause: no required check, no waiver, R78), AC121 (I54, and an item dropped under R87 counted
//! as confirmed), the later pass, which checks the items already defined again, and I16 and I54
//! chained by I22 and I44.

use serde_json::json;
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::ItemTarget;
use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::state::{AutonomyProfile, CyclePhase, EvidenceKind, HoldReason, IssueState};

use super::super::super::model::{ChangedPaths, MergeGate};
use super::super::super::transitions::TransitionId;
use super::super::super::view::{ItemState, ItemView};
use super::pull_request::{checks_at, commit, conclusions, pull_request_dispatched, synchronized};
use super::pull_request_step::result_at;
use super::reports::sha;
use super::{ISSUE, Ledger, accepted, kinds, number, payload, selected};

/// The ledger at `pull_request` after the result of the step at `verified_head` H1 (I44), with
/// no conclusion recorded: the step completed, the checkout released, the issue waiting for its
/// required checks `docs` and `rust`.
fn awaiting_checks() -> Ledger {
    let mut ledger = pull_request_dispatched(&['1'], '1');
    let input = result_at(&ledger, '1');
    let _events = accepted(&mut ledger, &input);
    ledger
}

/// Both required checks `success` at H1.
fn green(id: &str) -> super::super::Input {
    checks_at(id, '1', &[("docs", "success"), ("rust", "success")])
}

/// The issue of the tests.
fn issue(ledger: &Ledger) -> &super::super::super::model::Issue {
    &ledger.state.issues[&number(ISSUE)]
}

/// The policy of the ledger under `profile`, with the changed paths recorded at H1, so that the
/// merge gate of the tier may be waived when the profile waives it (R25, R60, R66).
fn under(ledger: &mut Ledger, profile: AutonomyProfile) {
    if let Some(policy) = ledger.state.policy.as_mut() {
        policy.rules.autonomy_profile = profile;
    }
    let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let head = i.pull_request.as_ref().unwrap().head;
    i.changed_paths = Some(ChangedPaths {
        head,
        paths: std::iter::once(wayloop_schemas::value::ProjectPath::new("src/entry.rs")).collect(),
    });
}

/// Adds an item of `phase` and `kind` in `state` to the checklist of the issue.
fn with_item(ledger: &mut Ledger, phase: CyclePhase, kind: EvidenceKind, state: ItemState) {
    let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    i.items.push(ItemView {
        phase,
        kind,
        state,
        checked_by: None,
        checked_at: Some(IssueStep::Build),
    });
    i.item_targets.push(ItemTarget {
        phase,
        kind,
        check: None,
        path: Some(wayloop_schemas::value::ProjectPath::new("src/entry.rs")),
        test: None,
        requirement: None,
        covers: None,
    });
}

#[test]
fn ac100_i16_confirms_the_command_items_of_review_then_opens_the_merge_gate() {
    // AC100, R70: every required check `success` at `verified_head`, the step completed, not
    // checked out, the merge gate class a person gate (the tier `substantial` under
    // `supervised`): the run, the `command` items of `review` defined, one for each required
    // check in the order of their names, checked and confirmed by the engine at H1, then
    // `gate_opened` of kind `merge`.
    let mut ledger = awaiting_checks();
    let input = green("run:1");
    assert_eq!(selected(&ledger, &input), [TransitionId::I16]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_checks_completed",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "checklist_item_confirmed",
            "gate_opened"
        ]
    );
    let defined = payload(&events[1]);
    assert_eq!(
        defined["items"],
        json!([
            {"id": "C1", "phase": "review", "kind": "command", "check": "docs"},
            {"id": "C2", "phase": "review", "kind": "command", "check": "rust"}
        ])
    );
    let checked = payload(&events[2]);
    assert_eq!(checked["item"], "C1");
    assert_eq!(checked["step"], "pull_request");
    assert!(checked.get("by").is_none());
    assert_eq!(
        checked["evidence"],
        json!({"form": "head_sha", "head_sha": sha('1')})
    );
    let confirmed = payload(&events[5]);
    assert_eq!(
        confirmed,
        json!({"item": "C2", "source": "engine", "head_sha": sha('1')})
    );
    assert_eq!(payload(&events[6]), json!({"kind": "merge"}));
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Merge));
    assert!(matches!(i.merge_gate, MergeGate::Pending(_)));
    assert!(
        i.items
            .iter()
            .all(|item| item.state == ItemState::Confirmed)
    );
}

#[test]
fn ac1_i17_waives_the_merge_gate_under_the_profile_with_the_items_confirmed() {
    // I17, G7: the class of the merge of the tier `substantial` is waived under `delegated`, the
    // changed paths recorded at H1, none security-sensitive, two required checks (R61, R66, R78):
    // the checklist events of I16, then `gate_waived` with the tier, the profile, the policy and
    // the mark `critical` of the table Profiles; the issue at `merge` with the gate waived.
    let mut ledger = awaiting_checks();
    under(&mut ledger, AutonomyProfile::Delegated);
    let input = green("run:1");
    assert_eq!(selected(&ledger, &input), [TransitionId::I17]);
    let policy = ledger.state.policy.clone().unwrap();
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_checks_completed",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "checklist_item_confirmed",
            "gate_waived"
        ]
    );
    assert_eq!(
        payload(events.last().unwrap()),
        json!({
            "kind": "merge", "tier": "substantial", "profile": "delegated", "critical": false,
            "policy_revision": policy.revision, "policy_approved_by": policy.approved_by
        })
    );
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::Merge));
    assert_eq!(i.merge_gate, MergeGate::Waived);
}

#[test]
fn ac108_without_a_required_check_the_merge_gate_is_never_waived() {
    // AC108, R78, R61: with no required check the merge is in the floor, so under `delegated` a
    // check run at H1 opens the gate (I16), and no `command` item is defined, since no check
    // runs for it.
    let mut ledger = awaiting_checks();
    under(&mut ledger, AutonomyProfile::Delegated);
    if let Some(policy) = ledger.state.policy.as_mut() {
        policy.rules.required_checks = SortedSet::default();
    }
    let input = checks_at("run:1", '1', &[("docs", "success")]);
    assert_eq!(selected(&ledger, &input), [TransitionId::I16]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["pull_request_checks_completed", "gate_opened"]
    );
}

#[test]
fn ac121_i54_holds_the_issue_naming_the_first_item_not_confirmed() {
    // AC121, I54: a `development` item checked and not confirmed, a state that R70 makes
    // unreachable, built by hand: `reconciliation_required` with `checklist_unconfirmed` naming
    // C1, `issue_blocked`, and neither `gate_opened` nor `gate_waived`.
    let mut ledger = awaiting_checks();
    with_item(
        &mut ledger,
        CyclePhase::Development,
        EvidenceKind::File,
        ItemState::Checked,
    );
    let input = green("run:1");
    assert_eq!(selected(&ledger, &input), [TransitionId::I54]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_checks_completed",
            "reconciliation_required",
            "issue_blocked"
        ]
    );
    let required = payload(&events[1]);
    assert_eq!(required["code"], "checklist_unconfirmed");
    assert!(
        required["detail"].as_str().unwrap().contains("C1"),
        "{required}"
    );
    assert_eq!(payload(&events[2])["reason"], "reconciliation_required");
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(i.holds_reason(HoldReason::ReconciliationRequired));
}

#[test]
fn ac121_an_item_dropped_under_r87_counts_as_confirmed() {
    // AC121, R87: a dropped item does not hold the merge: I16, as with every item confirmed.
    let mut ledger = awaiting_checks();
    with_item(
        &mut ledger,
        CyclePhase::Development,
        EvidenceKind::Command,
        ItemState::Dropped,
    );
    assert_eq!(selected(&ledger, &green("run:1")), [TransitionId::I16]);
}

#[test]
fn a_later_pass_checks_the_command_items_of_review_again_without_defining_them() {
    // Section Checklists, Later passes: the `command` items of `review` defined by an earlier
    // pass, reopened by the return, are checked and confirmed again, by identifier, and none is
    // defined twice; one dropped under R87 is never checked again.
    let mut ledger = awaiting_checks();
    with_item(
        &mut ledger,
        CyclePhase::Review,
        EvidenceKind::Command,
        ItemState::Open,
    );
    with_item(
        &mut ledger,
        CyclePhase::Review,
        EvidenceKind::Command,
        ItemState::Dropped,
    );
    let events = accepted(&mut ledger, &green("run:1"));
    assert_eq!(
        kinds(&events),
        [
            "pull_request_checks_completed",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "gate_opened"
        ]
    );
    assert_eq!(payload(&events[1])["item"], "C1");
}

#[test]
fn ac1_i44_chains_i16_when_every_required_check_passed_during_the_dispatch() {
    // I44 chains I16 (decided by the maintainer on 2026-11-28, final check 6): both checks
    // `success` at H1 during the dispatch; at its close, after the release, the events of I16
    // without its observed event.
    let mut ledger = pull_request_dispatched(&['1'], '1');
    let run = green("run:1");
    let _run = accepted(&mut ledger, &run);
    let result = result_at(&ledger, '1');
    let events = accepted(&mut ledger, &result);
    assert_eq!(
        kinds(&events),
        [
            "step_completed",
            "checkout_released",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "checklist_item_confirmed",
            "gate_opened"
        ]
    );
    assert_eq!(issue(&ledger).state(), IssueState::Step(IssueStep::Merge));
}

/// [`awaiting_checks`] with `verified_head` at H2, which the tracker has not reported yet, and
/// both required checks `success` at H2 kept in `pending_checks` (I47).
fn green_at_an_unreported_verified_head() -> Ledger {
    use wayloop_schemas::event::kinds::CheckConclusion;
    let mut ledger = awaiting_checks();
    let i = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let h2 = i.head_of(&commit('2'));
    i.verified_head = Some(h2);
    i.pending_checks.insert(
        h2,
        conclusions(&[
            ("docs", CheckConclusion::Success),
            ("rust", CheckConclusion::Success),
        ]),
    );
    ledger
}

#[test]
fn ac1_i22_chains_i16_for_green_checks_kept_at_the_verified_head() {
    // I22 chains I16 (decided by the maintainer on 2026-11-28, final check 6): the
    // synchronisation records H2, whose conclusions kept in `pending_checks` are green, then the
    // events of I16 without its observed event.
    let mut ledger = green_at_an_unreported_verified_head();
    let input = synchronized("sync:2", '2', '1');
    assert_eq!(selected(&ledger, &input), [TransitionId::I22]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "pull_request_synchronized",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_checked",
            "checklist_item_confirmed",
            "checklist_item_confirmed",
            "gate_opened"
        ]
    );
    assert_eq!(payload(&events[2])["evidence"]["head_sha"], sha('2'));
    assert_eq!(issue(&ledger).state(), IssueState::Step(IssueStep::Merge));
}

#[test]
fn ac121_i22_chains_i54_for_an_item_not_confirmed() {
    // I22 chains I54 (AC121): the same synchronisation with a `development` item checked and not
    // confirmed holds the issue at `pull_request`, with no gate.
    let mut ledger = green_at_an_unreported_verified_head();
    with_item(
        &mut ledger,
        CyclePhase::Development,
        EvidenceKind::File,
        ItemState::Checked,
    );
    let events = accepted(&mut ledger, &synchronized("sync:2", '2', '1'));
    assert_eq!(
        kinds(&events),
        [
            "pull_request_synchronized",
            "reconciliation_required",
            "issue_blocked"
        ]
    );
    let i = issue(&ledger);
    assert_eq!(i.state(), IssueState::Step(IssueStep::PullRequest));
    assert!(i.holds_reason(HoldReason::ReconciliationRequired));
}
