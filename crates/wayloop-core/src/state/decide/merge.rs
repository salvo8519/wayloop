//! The events of the rows that open, waive or hold the merge of an issue (SPEC-0002 I15, I16,
//! I17 and I54; task T7a, third part, #515): the derived `command` items of the phase `review`,
//! defined, checked and confirmed by the engine at the required checks (R70), the merge gate
//! waived under the policy (G7, R60, R61, R66, R78), the hold of an item neither confirmed nor
//! dropped (I54, R87), and the reconciliation of a pull request that does not close its issue
//! (I15, SPEC-0001 R10).

use serde_json::Value;
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::{
    CheckEvidence, ChecklistItem, ChecklistItemChecked, ChecklistItemConfirmed,
    ChecklistItemsDefined, ConfirmationSource, EvidenceForm, ItemTarget,
};
use wayloop_schemas::event::machine::{GateWaived, ReconciliationRequired};
use wayloop_schemas::event::{EventKind, EventPayload, Payload};
use wayloop_schemas::hash::CommitSha;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, GateKind, ReconciliationCode};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::Text;

use super::super::checklist::counts_before_merge;
use super::super::config::{engine_actor, internal};
use super::super::model::Issue;
use super::super::pull_request::is_on_its_branch;
use super::super::report::id_of;
use super::super::transitions::{Record, TransitionId, records_flat};
use super::super::view::{ItemState, ItemView};
use super::{Context, Row, Sink, draft};
use crate::ErrorReport;

/// The rows that record the derived `command` items of the phase `review`: I16, and I17 through
/// the checklist events of I16 (R70).
const DERIVES_COMMANDS: [TransitionId; 2] = [TransitionId::I16, TransitionId::I17];

/// The drafts of an event of the merge rows: `checklist_items_defined`, `checklist_item_checked`
/// and `checklist_item_confirmed` of I16 and I17, `gate_waived` of I17 and
/// `reconciliation_required` of I15 and I54; none for another event or row.
pub(super) fn merge_event(
    context: &Context<'_>,
    row: &Row<'_>,
    kind: &EventKind,
    at: &Timestamp,
    sink: &Sink,
) -> Result<Option<Vec<serde_json::Map<String, Value>>>, Box<ErrorReport>> {
    let id = row.taken.id;
    if DERIVES_COMMANDS.contains(&id) && CHECKLIST_KINDS.contains(kind) {
        let Some(issue) = sink.state.issues.get(&context.number) else {
            return Err(internal(
                "The items of review of an issue the state does not hold.",
            ));
        };
        return review_commands(context, issue, kind, at).map(Some);
    }
    if id == TransitionId::I17 && *kind == GateWaived::KIND {
        return Ok(Some(vec![draft(
            context,
            &engine_actor(),
            at,
            &merge_waived(context)?,
        )]));
    }
    if id == TransitionId::I15 && *kind == ReconciliationRequired::KIND {
        return Ok(Some(vec![draft(
            context,
            &engine_actor(),
            at,
            &unlinked(context)?,
        )]));
    }
    if id == TransitionId::I54 && *kind == ReconciliationRequired::KIND {
        return Ok(Some(vec![draft(
            context,
            &engine_actor(),
            at,
            &unconfirmed(context)?,
        )]));
    }
    Ok(None)
}

/// The kinds of the checklist events of the derived `command` items of `review` (R70), the one
/// list of [`merge_event`] and of [`checklist_entries`].
const CHECKLIST_KINDS: [EventKind; 3] = [
    ChecklistItemsDefined::KIND,
    ChecklistItemChecked::KIND,
    ChecklistItemConfirmed::KIND,
];

/// Whether `item` is a derived `command` item of the phase `review` that a run can check: one
/// that is not dropped (R87).
fn review_command(item: &ItemView) -> bool {
    !counts_before_merge(item) && item.state != ItemState::Dropped
}

/// The drafts of `kind` for the derived `command` items of the phase `review` of `issue`, the
/// state after the events of the row so far (R70; section Checklists, Later passes):
/// `checklist_items_defined` with one item for each required check of the recorded policy, from
/// the next free identifier, in the order of the names; then, for each such item not dropped,
/// by identifier, `checklist_item_checked` by the engine at the step `pull_request`, with no
/// agent and the recorded head as its evidence, and `checklist_item_confirmed` by the engine at
/// that head.
fn review_commands(
    context: &Context<'_>,
    issue: &Issue,
    kind: &EventKind,
    at: &Timestamp,
) -> Result<Vec<serde_json::Map<String, Value>>, Box<ErrorReport>> {
    let engine = engine_actor();
    if *kind == ChecklistItemsDefined::KIND {
        let Some(policy) = context.state.policy.as_ref() else {
            return Err(internal("The items of review of a policy not recorded."));
        };
        let first = issue.items.len();
        let items = policy
            .rules
            .required_checks
            .items()
            .iter()
            .enumerate()
            .map(|(j, check)| {
                Ok(ChecklistItem {
                    id: id_of(first.saturating_add(j))?,
                    target: ItemTarget {
                        phase: CyclePhase::Review,
                        kind: EvidenceKind::Command,
                        check: Some(check.clone()),
                        path: None,
                        test: None,
                        requirement: None,
                        covers: None,
                    },
                })
            })
            .collect::<Result<Vec<_>, Box<ErrorReport>>>()?;
        return Ok(vec![draft(
            context,
            &engine,
            at,
            &ChecklistItemsDefined { items },
        )]);
    }
    let head = recorded_sha(issue)?;
    issue
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| review_command(item))
        .map(|(position, _)| {
            let item = id_of(position)?;
            Ok(if *kind == ChecklistItemChecked::KIND {
                let checked = ChecklistItemChecked {
                    item,
                    step: IssueStep::PullRequest,
                    by: None,
                    evidence: CheckEvidence {
                        form: EvidenceForm::HeadSha,
                        head_sha: Some(head.clone()),
                        red_commit: None,
                        citations: None,
                    },
                };
                draft(context, &engine, at, &checked)
            } else {
                let confirmed = ChecklistItemConfirmed {
                    item,
                    source: ConfirmationSource::Engine,
                    by: None,
                    head_sha: Some(head.clone()),
                };
                draft(context, &engine, at, &confirmed)
            })
        })
        .collect()
}

/// The commit of the recorded head of the pull request of `issue`, which the required checks ran
/// on and which I16 and I17 require to be `verified_head`.
fn recorded_sha(issue: &Issue) -> Result<CommitSha, Box<ErrorReport>> {
    issue
        .pull_request
        .as_ref()
        .and_then(|pr| issue.sha_of(pr.head))
        .cloned()
        .ok_or_else(|| internal("The items of review checked with no recorded head."))
}

/// `gate_waived` of the merge gate of I17 (G7): the tier of the issue at the recorded head, the
/// profile, the revision and the approver of the recorded policy, and the mark `critical` read
/// from the table Profiles (R63), never chosen.
fn merge_waived(context: &Context<'_>) -> Result<GateWaived, Box<ErrorReport>> {
    let Some(policy) = context.state.policy.as_ref() else {
        return Err(internal("A merge gate waived under a policy not recorded."));
    };
    let tier = context.view.tier;
    Ok(GateWaived {
        kind: GateKind::Merge,
        subject: None,
        tier: Some(tier),
        question: None,
        resolution: None,
        proposal: None,
        profile: policy.rules.autonomy_profile,
        critical: GateKind::Merge.kept_by_critical(Some(tier)),
        policy_revision: policy.revision.clone(),
        policy_approved_by: policy.approved_by.clone(),
    })
}

/// `reconciliation_required` of I15 (SPEC-0001 R10): the code `pull_request_unlinked`, about the
/// issue of the header, naming the pull request and the issues its body closes, and, when it is
/// on another branch, its branch and the branch of the issue, so that the text tells the two
/// causes apart. A failure of the engine for an input that carries no `pull_request_opened`,
/// which `payload_defect` refuses before any row (review of #552).
pub(super) fn unlinked(context: &Context<'_>) -> Result<ReconciliationRequired, Box<ErrorReport>> {
    let Some(EventPayload::PullRequestOpened(opened)) = &context.input.payload else {
        return Err(internal(
            "The reconciliation of an unlinked pull request (I15) of an input that carries no \
             pull_request_opened.",
        ));
    };
    let closes = if opened.closing_issues.items().is_empty() {
        "no issue".to_owned()
    } else {
        opened
            .closing_issues
            .items()
            .iter()
            .map(|n| format!("#{n}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let detail = if is_on_its_branch(context.issue, opened) {
        format!(
            "The pull request {} on the branch {} does not close this issue alone: its body \
             closes {closes}.",
            opened.number,
            opened.branch.as_str(),
        )
    } else {
        let expected = context.issue.names.as_ref().map_or_else(
            || "which no claim derived yet".to_owned(),
            |(branch, _)| branch.as_str().to_owned(),
        );
        format!(
            "The pull request {} is on the branch {}, not on the branch of this issue, \
             {expected}; its body closes {closes}.",
            opened.number,
            opened.branch.as_str(),
        )
    };
    Ok(ReconciliationRequired {
        subject: None,
        code: ReconciliationCode::PullRequestUnlinked,
        detail: Some(Text::new(detail)),
    })
}

/// `reconciliation_required` of I54 (R70, critic finding 15): the code `checklist_unconfirmed`,
/// about the issue of the header, naming the first item, by identifier, other than the derived
/// `command` items of the phase `review`, that is neither confirmed nor dropped.
fn unconfirmed(context: &Context<'_>) -> Result<ReconciliationRequired, Box<ErrorReport>> {
    let first = context.issue.items.iter().position(|item| {
        counts_before_merge(item)
            && !matches!(item.state, ItemState::Confirmed | ItemState::Dropped)
    });
    let Some(first) = first else {
        return Err(internal(
            "I54 selected with every item confirmed or dropped.",
        ));
    };
    let item = id_of(first)?;
    Ok(ReconciliationRequired {
        subject: None,
        code: ReconciliationCode::ChecklistUnconfirmed,
        detail: Some(Text::new(format!(
            "Item {item} is neither confirmed nor dropped while every required check passed at \
             the verified head; see its events in the ledger."
        ))),
    })
}

/// The entries of `records` that record checklist events, those under a clause kept with their
/// clause: the checklist events of a row, which another row records as its own
/// (`Record::ChecklistEventsOf`, I17 of I16).
pub(super) fn checklist_entries(records: &'static [Record]) -> Vec<Record> {
    let is_checklist =
        |r: &Record| matches!(r, Record::Event(kind) if CHECKLIST_KINDS.contains(kind));
    records
        .iter()
        .filter(|r| {
            if let Record::If(_, inner) = r {
                records_flat(inner).into_iter().any(is_checklist)
            } else {
                is_checklist(r)
            }
        })
        .cloned()
        .collect()
}
