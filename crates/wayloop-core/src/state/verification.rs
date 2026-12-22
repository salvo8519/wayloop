//! The reading of a `verification_result` against the dispatch of `verify` it answers
//! (SPEC-0002 R27, R70, R78, R96; rows I10 to I12; task T6b, third part).
//!
//! The runtime reports facts and decides none (Q66): the engine reads each check and each item
//! the result reports against the lists of its dispatch, `checks` and `items_due` (Q67, Q68),
//! once, into a [`Verdict`]. The view of the input (`project`), the errors of its rejection
//! ([`rejection_errors`]) and the events of its rows (`decide`) read that one verdict, so that the
//! guards `checks_reported`, `checks_expected` and `verified_items_due`, the selector
//! `verification_passed` and the lists of `attempt_failed` cannot disagree. Every lookup is a
//! binary search in a sorted list of the dispatch or of the result, so the reading stays within
//! `O(n log n)` of the result and the checklist.

use wayloop_schemas::event::checklist::ItemId;
use wayloop_schemas::event::kinds::CheckConclusion;
use wayloop_schemas::hash::CommitSha;
use wayloop_schemas::result::{TestOutcome, VerifiedItem, VerifyResult};
use wayloop_schemas::state::{CyclePhase, EvidenceKind};
use wayloop_schemas::value::ToolName;
use wayloop_schemas::{
    CHECK_UNEXPECTED, CHECKLIST_ITEM_INVALID, CHECKS_INCOMPLETE, RESULT_HEAD_MISMATCH,
};

use super::model::{Issue, State, VerifyLists};
use super::report::{id_of, position};
use super::view::{Answer, Head, InputView, ItemState};
use crate::{Code, Error, ErrorReport, Pointer, Reason};

/// Why an entry of `items` of a verification is not admitted (R96, section Errors, row of
/// `checklist_item_invalid`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryDefect {
    /// The item is not in `items_due` of the dispatch (`state` at `/items/<i>/item`).
    NotDue,
    /// The entry is of another kind than its item (`enum` at `/items/<i>/kind`), with the kind
    /// of the item.
    Kind(EvidenceKind),
}

/// What a verification says against its dispatch, read once (R96).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    /// The positions in `checks` of the result of the checks that the dispatch does not list.
    pub unexpected: Vec<usize>,
    /// The positions in `items` of the result of the entries not admitted, with their defect.
    pub invalid: Vec<(usize, EntryDefect)>,
    /// The checks of the dispatch that the result does not report, in order.
    pub missing_checks: Vec<ToolName>,
    /// The items of `items_due` that the result does not report, in order.
    pub missing_items: Vec<ItemId>,
    /// The checks of the dispatch that the result reports with a conclusion other than
    /// `success`, in order.
    pub failing_checks: Vec<ToolName>,
    /// The items that failed, sorted by number: the `file` and `test` items reported failing,
    /// and the `command` items whose check the result reports failing (R96).
    pub failing_items: Vec<ItemId>,
    /// The positions in the checklist of the items the result confirms, in order: the `file`
    /// and `test` items reported passing and the `command` items whose check passed (R70, R96).
    pub confirmed: Vec<usize>,
}

impl Verdict {
    /// R96: the result passes when every check and every item it reports passes.
    #[must_use]
    pub const fn passed(&self) -> bool {
        self.failing_checks.is_empty() && self.failing_items.is_empty()
    }

    /// R78, R96: the result reports every check of the dispatch and every item of `items_due`.
    #[must_use]
    pub const fn complete(&self) -> bool {
        self.missing_checks.is_empty() && self.missing_items.is_empty()
    }
}

/// Whether `run` passes: its conclusion is `success` (R96).
fn passes(conclusion: CheckConclusion) -> bool {
    conclusion == CheckConclusion::Success
}

/// Whether the facts of `entry` confirm its item (R96): a `file` present at the head; a `test`
/// whose red commit is an ancestor of the head and not of the base, failed at it and passed at
/// the head. An entry of another kind confirms nothing.
fn confirms(entry: &VerifiedItem) -> bool {
    match entry.kind {
        EvidenceKind::File => entry.present == Some(true),
        EvidenceKind::Test => {
            entry.red_commit_ancestor_of_head == Some(true)
                && entry.red_commit_ancestor_of_base == Some(false)
                && entry.at_red_commit == Some(TestOutcome::Failed)
                && entry.at_head == Some(TestOutcome::Passed)
        }
        EvidenceKind::Command | EvidenceKind::Requirement => false,
    }
}

/// The verdict of `result` against `lists`, the lists of the dispatch of `verify` of `issue`.
#[must_use]
pub fn read(issue: &Issue, lists: &VerifyLists, result: &VerifyResult) -> Verdict {
    let mut out = Verdict::default();
    let dispatched = lists.checks.items();
    let runs = result.checks.items();
    let run_of = |name: &ToolName| {
        runs.binary_search_by(|r| r.name.as_str().cmp(name.as_str()))
            .ok()
            .and_then(|at| runs.get(at))
    };
    let listed = |name: &ToolName| {
        dispatched
            .binary_search_by(|c| c.as_str().cmp(name.as_str()))
            .is_ok()
    };
    for (at, run) in runs.iter().enumerate() {
        if !listed(&run.name) {
            out.unexpected.push(at);
        } else if !passes(run.conclusion) {
            out.failing_checks.push(run.name.clone());
        }
    }
    out.missing_checks = dispatched
        .iter()
        .filter(|c| run_of(c).is_none())
        .cloned()
        .collect();
    let due = lists.items_due.items();
    let entries = result.items.items();
    for (at, entry) in entries.iter().enumerate() {
        let item = issue.items.get(position(entry.item));
        match item {
            Some(item)
                if due
                    .binary_search_by(|d| d.number().cmp(&entry.item.number()))
                    .is_ok() =>
            {
                if entry.kind != item.kind {
                    out.invalid.push((at, EntryDefect::Kind(item.kind)));
                } else if confirms(entry) {
                    out.confirmed.push(position(entry.item));
                } else {
                    out.failing_items.push(entry.item);
                }
            }
            Some(_) | None => out.invalid.push((at, EntryDefect::NotDue)),
        }
    }
    out.missing_items = due
        .iter()
        .filter(|id| {
            entries
                .binary_search_by(|e| e.item.number().cmp(&id.number()))
                .is_err()
        })
        .copied()
        .collect();
    // R70, R96: a `command` item, checked and of a phase that `verify` confirms, is read from its
    // check; a check the result does not report leaves it as it is.
    for (at, item) in issue.items.iter().enumerate() {
        let command = item.kind == EvidenceKind::Command
            && item.phase != CyclePhase::Review
            && item.state == ItemState::Checked;
        let check = issue.item_targets.get(at).and_then(|t| t.check.as_ref());
        let (true, Some(run)) = (command, check.and_then(&run_of)) else {
            continue;
        };
        if !listed(&run.name) {
            continue;
        }
        if passes(run.conclusion) {
            out.confirmed.push(at);
        } else if let Ok(id) = id_of(at) {
            out.failing_items.push(id);
        }
    }
    out.confirmed.sort_unstable();
    out.failing_items.sort_unstable_by_key(|id| id.number());
    out
}

/// The verdict of a verification of the open dispatch of `issue`; none when the dispatch is not
/// one of `verify` with its lists.
#[must_use]
pub fn verdict(issue: &Issue, result: &VerifyResult) -> Option<Verdict> {
    let lists = issue.stage.dispatch()?.verify.as_ref()?;
    Some(read(issue, lists, result))
}

/// The head that `sha` is for `issue`: the head it met, or the next head it would meet, which no
/// recorded fact names yet.
fn head_named(issue: &Issue, sha: &CommitSha) -> Head {
    issue
        .head_index
        .get(sha)
        .copied()
        .unwrap_or_else(|| Head(u32::try_from(issue.shas.len()).unwrap_or(u32::MAX)))
}

/// R27: the failure leaves a check failed on `limits.same_failure` consecutive attempts, its
/// count before the failure plus this one.
fn same_failure_at_limit(state: &State, issue: &Issue, failing: &[ToolName]) -> bool {
    let Some(limit) = state
        .settings
        .as_ref()
        .map(|s| s.limits.same_failure.get().get())
    else {
        return !failing.is_empty();
    };
    failing.iter().any(|check| {
        issue
            .failures
            .get(check)
            .copied()
            .unwrap_or(0)
            .saturating_add(1)
            >= limit
    })
}

/// The facts of a verification valid against its schema in the view of its input, from its
/// `verdict` read once ([`verdict`]; none for a dispatch that is not one of `verify`): the head it
/// verified, whether it passes, is complete and names only what its dispatch lists (the guards of
/// R96 on I10 and I11), the items it confirms, and whether its failure reaches the limit of R27 on
/// the same check.
pub(super) fn project(
    state: &State,
    issue: &Issue,
    result: &VerifyResult,
    verdict: Option<&Verdict>,
    out: &mut InputView,
) {
    out.head = Some(head_named(issue, &result.head_sha));
    let Some(verdict) = verdict else {
        return;
    };
    out.verification_passed = verdict.passed();
    out.reports_every_check = verdict.complete();
    out.names_only_dispatch_checks = verdict.unexpected.is_empty();
    out.names_only_items_due = verdict.invalid.is_empty();
    out.checklist.answers = verdict
        .confirmed
        .iter()
        .map(|at| (*at, Answer::Confirm))
        .collect();
    out.same_failure_at_limit = same_failure_at_limit(state, issue, &verdict.failing_checks);
}

/// The errors of the rejection of `result` with `code` (section Errors), at the places of the
/// result they concern; none for a code that the rows of a verification do not give
/// (`result_schema`, `result_kind_mismatch`, built by `decide` for every result).
///
/// # Errors
///
/// An internal error when the open dispatch is not one of `verify`, or when an item that an error
/// names has no identifier `C<k>`.
pub fn rejection_errors(
    issue: &Issue,
    result: &VerifyResult,
    code: &Code,
) -> Result<Option<Vec<Error>>, Box<ErrorReport>> {
    let given = code == RESULT_HEAD_MISMATCH.code()
        || *code == CHECKS_INCOMPLETE
        || *code == CHECK_UNEXPECTED
        || code == CHECKLIST_ITEM_INVALID.code();
    if !given {
        return Ok(None);
    }
    let Some(verdict) = verdict(issue, result) else {
        return Err(super::config::internal(
            "A verification_result read with no dispatch of verify.",
        ));
    };
    let lists = issue
        .stage
        .dispatch()
        .and_then(|d| d.verify.as_ref())
        .map(|l| l.checks.items())
        .unwrap_or_default();
    if code == RESULT_HEAD_MISMATCH.code() {
        return Ok(Some(vec![RESULT_HEAD_MISMATCH.error(
            "The result names a head that verify must not check: a head of the pull request \
             other than the recorded head, or the recorded head while a new head is pending.",
            Pointer::root().join("head_sha"),
            Reason::State,
            &result.head_sha,
        )]));
    }
    if *code == CHECKS_INCOMPLETE {
        let expected = verdict
            .missing_checks
            .iter()
            .map(|c| c.as_str().to_owned())
            .chain(verdict.missing_items.iter().map(ToString::to_string));
        return Ok(Some(vec![
            Error::new(
                code.clone(),
                "A passing result does not report every check and every item due of its \
                 dispatch.",
                Pointer::root(),
                Reason::Missing,
            )
            .with_expected(expected),
        ]));
    }
    if *code == CHECK_UNEXPECTED {
        return Ok(Some(
            verdict
                .unexpected
                .iter()
                .map(|at| {
                    Error::new(
                        code.clone(),
                        "The result names a check that its dispatch does not list.",
                        Pointer::root().join("checks").join_index(*at).join("name"),
                        Reason::Enum,
                    )
                    .with_expected(lists.iter().map(ToolName::as_str))
                })
                .collect(),
        ));
    }
    if code == CHECKLIST_ITEM_INVALID.code() {
        return Ok(Some(
            verdict
                .invalid
                .iter()
                .map(|(at, defect)| {
                    let entry = Pointer::root().join("items").join_index(*at);
                    match defect {
                        EntryDefect::NotDue => Error::new(
                            code.clone(),
                            "The item is not in items_due of the dispatch of verify.",
                            entry.join("item"),
                            Reason::State,
                        ),
                        EntryDefect::Kind(kind) => Error::new(
                            code.clone(),
                            "The entry is of another kind than its item.",
                            entry.join("kind"),
                            Reason::Enum,
                        )
                        .with_expected([kind.id()]),
                    }
                })
                .collect(),
        ));
    }
    Ok(None)
}
