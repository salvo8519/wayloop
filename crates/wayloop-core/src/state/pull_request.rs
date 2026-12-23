//! The observations of the pull request of an issue as `decide` reads them (SPEC-0002 R37, R38;
//! SPEC-0003 R9; task T7a): the facts of the payload of an observation in the view of its input,
//! and the members of the `input_ignored` of an observation that a guard or a row ignores.
//!
//! An observation carries the payload of the event that records it ([`Input::payload`]; #48,
//! decided by the orchestrator on 2026-12-23, question (m) of T6b). The projection reads it once:
//! the head it names, by the one reading of a head of the issue ([`Issue::head_named`]), and for a
//! check run the conclusion of each required check of the recorded policy, in its order. Every
//! scan is bounded by the required checks of the policy, each found by a binary search in the
//! sorted checks of the run.

use serde_json::Value;
use wayloop_schemas::event::EventPayload;
use wayloop_schemas::event::kinds::{CheckRun, ReviewState};
use wayloop_schemas::event::machine::InputIgnored;
use wayloop_schemas::hash::CommitSha;

use super::codes;
use super::decide::Input;
use super::model::{Issue, State};
use super::view::InputView;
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
/// changed paths of a branch; none for any other payload. The kinds are named one by one, not
/// matched with a wildcard (plan rule 2), so that a kind added later names no head until it is
/// listed here.
#[must_use]
pub fn head_sha(payload: &EventPayload) -> Option<&CommitSha> {
    if let EventPayload::PullRequestOpened(p) = payload {
        Some(&p.head_sha)
    } else if let EventPayload::PullRequestSynchronized(p) = payload {
        Some(&p.head_sha)
    } else if let EventPayload::PullRequestChecksCompleted(p) = payload {
        Some(&p.head_sha)
    } else if let EventPayload::PullRequestReviewSubmitted(p) = payload {
        Some(&p.head_sha)
    } else if let EventPayload::PullRequestReopened(p) = payload {
        Some(&p.head_sha)
    } else if let EventPayload::PullRequestMerged(p) = payload {
        Some(&p.head_sha)
    } else if let EventPayload::BranchChangesObserved(p) = payload {
        Some(&p.head_sha)
    } else {
        None
    }
}

/// The conclusion that `runs`, the checks of one run sorted by name, report for `name`; none when
/// the run does not report it. One binary search.
fn reported<'r>(runs: &'r [CheckRun], name: &str) -> Option<&'r CheckRun> {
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
        out.run = state
            .required_checks()
            .iter()
            .map(|name| reported(runs, name.as_str()).map(|r| r.conclusion))
            .collect();
    } else if let EventPayload::PullRequestReviewSubmitted(review) = payload {
        out.changes_requested = review.state == ReviewState::ChangesRequested;
    }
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
    let recorded = issue
        .pull_request
        .as_ref()
        .and_then(|pr| issue.shas.get(usize::try_from(pr.head.0).ok()?))
        .ok_or_else(|| format!("The code {code} for an issue with no recorded head."))?;
    Ok(InputIgnored {
        input: input.name,
        code: code.clone(),
        pointer: Some(Pointer::root().join("payload").join("head_sha")),
        expected: Some(vec![Value::String(recorded.as_str().to_owned())]),
    })
}
