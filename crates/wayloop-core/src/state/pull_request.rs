//! The observations of the pull request of an issue as `decide` reads them (SPEC-0002 R37, R38;
//! SPEC-0003 R9; task T7a): the facts of the payload of an observation in the view of its input,
//! and the members of the `input_ignored` of an observation that a guard or a row ignores.
//!
//! An observation carries the payload of the event that records it ([`Input::payload`]; #48,
//! decided by the orchestrator on 2026-12-23, question (m) of T6b). The projection reads it once:
//! the head it names, by the one reading of a head of the issue ([`Issue::head_named`]), and for a
//! check run the conclusion of each required check of the recorded policy, in its order. Every
//! scan is bounded by the required checks of the policy, each found by a binary search in the
//! sorted checks of the run. The changed paths of the branch of an issue (`branch_changes_observed`;
//! R25, I43, I48, I50, I53) are read here too: the tier computed with the paths of the
//! observation, and its conflicts (R79, R85), read by [`conflicts`].

use serde_json::Value;
use wayloop_schemas::event::EventPayload;
use wayloop_schemas::event::kinds::{CheckRun, ReviewState};
use wayloop_schemas::event::machine::InputIgnored;
use wayloop_schemas::hash::CommitSha;
use wayloop_schemas::state::{HoldReason, ReconciliationCode};
use wayloop_schemas::value::ToolName;

use super::codes;
use super::conditions::fails;
use super::conflicts;
use super::decide::Input;
use super::model::{Issue, State};
use super::verification::{passes, same_failure_at_limit};
use super::view::{InputView, skips_review, tier_with};
use crate::{Code, Pointer};

/// The defect of the form of an observation that the runtime built: a payload that is not the
/// payload of the event of its name. The runtime builds the input, so this is a defect of the
/// runtime, refused as an internal error as a result built wrong is (section Input classes); none
/// when the form holds or the observation carries no payload.
#[must_use]
pub fn payload_defect(input: &Input) -> Option<&'static str> {
    let payload = input.payload.as_ref()?;
    (payload.kind().id() != input.name.id()).then_some(
        "The runtime built an observation whose payload is not the payload of the event of its \
         name.",
    )
}

/// The commit that the payload of an observation names as its head: the head of a pull request,
/// the commit a check run ran on or a review was submitted on, the head of a merge or of the
/// changed paths of a branch; none for any other payload. Every kind is named (plan rule 2), so
/// that a kind added later fails to compile until it is decided here.
#[must_use]
pub const fn head_sha(payload: &EventPayload) -> Option<&CommitSha> {
    match payload {
        EventPayload::PullRequestOpened(p) => Some(&p.head_sha),
        EventPayload::PullRequestSynchronized(p) => Some(&p.head_sha),
        EventPayload::PullRequestChecksCompleted(p) => Some(&p.head_sha),
        EventPayload::PullRequestReviewSubmitted(p) => Some(&p.head_sha),
        EventPayload::PullRequestReopened(p) => Some(&p.head_sha),
        EventPayload::PullRequestMerged(p) => Some(&p.head_sha),
        EventPayload::BranchChangesObserved(p) => Some(&p.head_sha),
        EventPayload::LedgerCreated(_)
        | EventPayload::MinEngineVersionRaised(_)
        | EventPayload::TornTailDiscarded(_)
        | EventPayload::LimitsSet(_)
        | EventPayload::PolicySet(_)
        | EventPayload::PlanObserved(_)
        | EventPayload::CoveragePlanned(_)
        | EventPayload::SessionStarted(_)
        | EventPayload::SessionEnded(_)
        | EventPayload::LeaseRenewed(_)
        | EventPayload::ExecutorCallRecorded(_)
        | EventPayload::BudgetExhausted(_)
        | EventPayload::BudgetRestored(_)
        | EventPayload::ArtifactStatusChanged(_)
        | EventPayload::GateOpened(_)
        | EventPayload::GateResolved(_)
        | EventPayload::GateWithdrawn(_)
        | EventPayload::GateWaived(_)
        | EventPayload::GateBypassed(_)
        | EventPayload::QuestionAnswered(_)
        | EventPayload::ApprovalRecorded(_)
        | EventPayload::RulingRecorded(_)
        | EventPayload::CheckoutAcquired(_)
        | EventPayload::CheckoutReleased(_)
        | EventPayload::StepStarted(_)
        | EventPayload::StepCompleted(_)
        | EventPayload::StepRetried(_)
        | EventPayload::StepFailed(_)
        | EventPayload::ResultRejected(_)
        | EventPayload::AttemptFailed(_)
        | EventPayload::HandoverRecorded(_)
        | EventPayload::IssueBlocked(_)
        | EventPayload::HoldRemoved(_)
        | EventPayload::IssueUnblocked(_)
        | EventPayload::IssueDone(_)
        | EventPayload::ReconciliationRequired(_)
        | EventPayload::PullRequestClosed(_)
        | EventPayload::ChecklistItemsDefined(_)
        | EventPayload::ChecklistItemChecked(_)
        | EventPayload::ChecklistItemConfirmed(_)
        | EventPayload::ChecklistItemRefuted(_)
        | EventPayload::InputIgnored(_)
        | EventPayload::CoverageVerdict(_) => None,
    }
}

/// The check that `runs`, the checks of one run sorted by name, report for `name`; none when the
/// run does not report it. One binary search; the one lookup of a check by its name, for a check
/// run of the pull request and for a verification alike.
#[must_use]
pub fn reported<'r>(runs: &'r [CheckRun], name: &str) -> Option<&'r CheckRun> {
    runs.binary_search_by(|r| r.name.as_str().cmp(name))
        .ok()
        .and_then(|at| runs.get(at))
}

/// The facts of the payload of an observation in the view of its input: the head it names, for a
/// check run the conclusion of each required check of the recorded policy in its order (absent
/// when the run does not report it), and for a review whether it asks for changes.
pub(super) fn project(state: &State, input: &Input, issue: &Issue, out: &mut InputView) {
    let Some(payload) = &input.payload else {
        return;
    };
    out.head = head_sha(payload).map(|sha| issue.head_named(sha));
    if let EventPayload::PullRequestChecksCompleted(completed) = payload {
        let runs = completed.checks.items();
        out.set_run(
            state
                .required_checks()
                .iter()
                .map(|name| reported(runs, name.as_str()).map(|r| r.conclusion))
                .collect(),
        );
        // R27: the failure of the run leaves a check failed on `limits.same_failure` attempts,
        // the other limit besides the attempt number, read as for a verification.
        let failing = read_run(state, runs).failing;
        out.same_failure_at_limit = same_failure_at_limit(state, issue, &failing);
    } else if let EventPayload::PullRequestReviewSubmitted(review) = payload {
        out.changes_requested = review.state == ReviewState::ChangesRequested;
    } else if let EventPayload::BranchChangesObserved(observed) = payload {
        // R11, R25, I48: the tier computed with the paths of the observation, by the one rule of
        // the tier of an issue, skips `review`, by the one rule of that skip.
        out.tier_small = input
            .issue
            .is_some_and(|n| skips_review(tier_with(state, n, observed.paths.items())));
        // R79, R85, I53: the conflicts of the head, by their one reading.
        out.status_change_unapproved = conflicts::unapproved(state, observed).next().is_some();
        out.lane_overlap = input.issue.is_some_and(|n| {
            !conflicts::lane_overlaps(state, n, issue, observed.paths.items()).is_empty()
        });
    }
}

/// Why a `branch_changes_observed` that a row decides on its payload (I43, I48, I50, I53) is not
/// decided yet; none when it is, and for any other input. Each is refused as a failure of the
/// engine, never decided by a guess:
///
/// - an observation in parts: the parts other than the last are kept apart in the state and the
///   last is selected with the paths of every part ((l) of T6b, decided by the maintainer on
///   2026-12-23); the member of the state that keeps them is a change of its contract, built in
///   T7b ((u) of T7a, answered: #515, decided by the maintainer on 2026-12-27), and without it a
///   tier would read half the paths of a head;
/// - a status change that R79 cannot compare with the ledger yet (question (x) of T7a): of an
///   artifact that the plan does not hold, or of a specification to `approved` while a gate of
///   kind `specification` is pending, whose subject the state does not keep;
/// - an observation that R79 and R85 both hold (question (v)): the row records `issue_blocked`
///   once, and one `issue_blocked` names one hold;
/// - changed paths that overlap more than one other occupied lane (question (w)): the question
///   `lane_overlap` names one lane;
/// - an unapproved status change while the issue is held with `reconciliation_required` of
///   another code (question (y)): a hold is keyed by its reason, so the new hold would replace
///   that code, and a later head would remove it.
///
/// The scans are those of [`conflicts`]: bounded by the status changes of the observation, and
/// by its paths times the path patterns of the lanes.
#[must_use]
pub fn changes_awaited(state: &State, input: &Input, issue: &Issue) -> Option<&'static str> {
    let Some(EventPayload::BranchChangesObserved(observed)) = &input.payload else {
        return None;
    };
    if observed.parts.get().get() > 1 {
        return Some(
            "The parts of a branch_changes_observed are kept apart in a member of the state that \
             T7b builds ((u) of T7a, answered: #515, decided by the maintainer on 2026-12-27): \
             an observation in parts is not decided before it.",
        );
    }
    if conflicts::status_undecided(state, observed) {
        return Some(
            "A status change of the branch_changes_observed cannot be compared with the ledger \
             yet (R79; question (x) of T7a): the plan does not hold its artifact, or it approves \
             a specification while a gate of kind specification is pending, whose subject the \
             state does not keep.",
        );
    }
    let unapproved = conflicts::unapproved(state, observed).next().is_some();
    let overlaps = input.issue.map_or_else(Vec::new, |n| {
        conflicts::lane_overlaps(state, n, issue, observed.paths.items())
    });
    if unapproved && !overlaps.is_empty() {
        return Some(
            "The branch_changes_observed holds both an unapproved status change (R79) and an \
             overlap of another lane (R85): one issue_blocked names one hold (question (v) of \
             T7a), so the observation is not decided before its answer.",
        );
    }
    if overlaps.len() > 1 {
        return Some(
            "The changed paths overlap more than one other occupied lane (R85), and the question \
             lane_overlap names one lane (question (w) of T7a): the observation is not decided \
             before its answer.",
        );
    }
    let other_code = issue
        .holds
        .get(&(HoldReason::ReconciliationRequired, None))
        .is_some_and(|hold| hold.code != Some(ReconciliationCode::StatusChangeUnapproved));
    (unapproved && other_code).then_some(
        "The issue is held with reconciliation_required of another code, which the hold of an \
         unapproved status change (R79) would replace (question (y) of T7a): the observation is \
         not decided before its answer.",
    )
}

/// The checks of a run of the required checks that `attempt_failed` names (R27, I20), as for a
/// verification (#505 and note (j) of T6b; decided by the maintainer on 2026-12-24, the
/// orchestrator's earlier reading (q) withdrawn): the required checks the run reported `success`,
/// whose counts reset, and those the run reported `failure` or `timed_out`, whose counts grow. A
/// check the run does not report, or reports `cancelled`, is in neither and keeps its count. Each
/// list in the order of the policy, which is sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunReading {
    /// The required checks the run reported passing.
    pub passing: Vec<ToolName>,
    /// The required checks the run reported failed.
    pub failing: Vec<ToolName>,
}

/// The reading of the checks `runs` of one run ([`RunReading`]): one binary search in the run for
/// each required check of the policy.
#[must_use]
pub fn read_run(state: &State, runs: &[CheckRun]) -> RunReading {
    let mut out = RunReading::default();
    for name in state.required_checks() {
        match reported(runs, name.as_str()).map(|r| r.conclusion) {
            Some(c) if passes(c) => out.passing.push(name),
            Some(c) if fails(c) => out.failing.push(name),
            Some(_) | None => {}
        }
    }
    out
}

/// The conclusions recorded at the recorded head of `issue` (`checks`), as the run that a row of
/// the checks chained by another row reads (I22, I44): the conclusions that arrived while no row
/// counted them, applied when the row is chained (decided by the maintainer on 2026-12-24). Sorted
/// by name, as `checks` is.
#[must_use]
pub fn recorded_run(issue: &Issue) -> Vec<CheckRun> {
    issue
        .checks
        .iter()
        .map(|(name, conclusion)| CheckRun {
            name: name.clone(),
            conclusion: *conclusion,
        })
        .collect()
}

/// The codes of the `input_ignored` that [`ignored`] builds: `head_unchanged` (R37), `head_stale`
/// (I23) and `no_effect` (R32); the others come with their rows (T7b).
pub const IGNORED_CODES: [Code; 3] = [
    wayloop_schemas::HEAD_UNCHANGED,
    codes::HEAD_STALE,
    codes::NO_EFFECT,
];

/// The `input_ignored` of an observation ignored with `code` (section Input classes): by a guard
/// of its row (`head_unchanged`, R37), by its row (`head_stale`, I23), or with no row that changes
/// anything (`no_effect`, R32). A code that concerns the head names it at `/payload/head_sha`, with
/// the recorded head in `expected` (section Errors: "The recorded head"); `no_effect` concerns
/// the whole input and carries neither; any other code is built with its rows (T7b).
///
/// # Errors
///
/// The text of the internal failure for a code whose members are built by a later task, or for a
/// head code while no head is recorded.
pub fn ignored(input: &Input, issue: &Issue, code: &Code) -> Result<InputIgnored, String> {
    if *code == codes::NO_EFFECT {
        return Ok(InputIgnored {
            input: input.name,
            code: code.clone(),
            pointer: None,
            expected: None,
        });
    }
    if !IGNORED_CODES.contains(code) {
        return Err(format!(
            "The input_ignored of the code {code} is built by a later task of SPEC-0002."
        ));
    }
    // The head the observation names, read from its payload: an observation that names none is
    // a defect of the runtime, never recorded as a fact.
    if input.payload.as_ref().and_then(head_sha).is_none() {
        return Err(format!(
            "The runtime built the observation {} without the payload that names its head, which \
             the code {code} reads.",
            input.name.id()
        ));
    }
    let recorded = issue
        .pull_request
        .as_ref()
        .and_then(|pr| issue.sha_of(pr.head))
        .ok_or_else(|| format!("The code {code} for an issue with no recorded head."))?;
    Ok(InputIgnored {
        input: input.name,
        code: code.clone(),
        pointer: Some(Pointer::root().join("payload").join("head_sha")),
        expected: Some(vec![Value::String(recorded.as_str().to_owned())]),
    })
}
