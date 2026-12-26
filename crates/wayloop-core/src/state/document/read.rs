//! The state of the core read from its contract (SPEC-0003 R31, section Replay and snapshots;
//! task T10b-2b): [`read`], the inverse of [`full`](super::full), for the snapshot reader, which
//! takes the `seq` and the `revision` of the state from the snapshot file.
//!
//! The reader keeps the rules of the contract that its schema cannot state, each refused as a
//! failure of the engine, since a snapshot is written by the engine. The rules readable from
//! the document alone are the shared predicates of `wayloop-schemas`
//! ([`StateDocument::check`]), which the writer checks too: a resolution exactly for a resolved
//! gate; an opened merge gate naming a pending or approved gate of kind `merge`, a waived one
//! naming none; a checkout only while the issue is open or at a step before `merge`, a dispatch
//! only at such a step; the lists of a dispatch (`review` gives its items due, `verify` both
//! lists or neither, no other step either); every item due an item of the checklist; the
//! checklist numbered from `C1`; a plan item held under its identifier (#528, decided by the
//! orchestrator on 2026-12-26, under the principle the maintainer approved for #536). One rule
//! stays in the core, which alone knows which items map an issue: an issue is named by one task
//! only (SPEC-0002 section Machines and state).
//!
//! The indices of the core are numbered in the sorted order of what they name, agents by
//! identity and the heads of an issue by commit, never in the order the core first met them:
//! decision A requires that no decision depends on that order (#528, decided by the maintainer
//! on 2026-12-26), and the tests of this module read every state again in this other order.

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::checklist::AgentIdentity;
use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::hash::{CommitSha, GateRef, Revision, Sha256};
use wayloop_schemas::state::document::{
    ChangedPathsDocument, ChecklistItemDocument, DispatchDocument, Full, GateDocument,
    HoldDocument, InputHash, IssueDocument, MergeGateDocument, MergeGateKind, NamesDocument,
    PlanDocument, PullRequestDocument, StateDocument, item_position,
};
use wayloop_schemas::state::{IssueState, Resolution};
use wayloop_schemas::value::{IssueNumber, SessionId};

use super::super::apply::task_issue;
use super::super::model::{
    Caused, ChangedPaths, Checkout, ClosedPullRequest, Dispatch, Gate, GateStanding, Hold, Issue,
    LastEvent, MergeGate, Plan, PullRequest, Stage, State, VerifyLists,
};
use super::super::view::{Agent, Head, ItemView};
use super::{Fault, checked, internal};

/// The state of `document`, whose last event is `seq` with the hash of `revision`. The map of
/// the events of the segment is empty: a snapshot holds none, since `snapshot_taken` empties it
/// (SPEC-0003 section Storage).
///
/// # Errors
///
/// A failure of the engine when the document breaks a rule of its contract.
pub fn read(document: &StateDocument<Full>, seq: Seq, revision: &Revision) -> Result<State, Fault> {
    read_numbered(document, seq, revision, Numbering::Ascending)
}

/// The order in which the reader numbers agents and heads: ascending for [`read`], descending
/// for the tests of decision A, which compare decisions on two numberings of one state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Numbering {
    /// By identity and by commit, ascending.
    Ascending,
    /// By identity and by commit, descending.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used by the tests of decision A")
    )]
    Descending,
}

impl Numbering {
    /// `items`, sorted, in this order.
    fn order<T: Ord>(self, items: BTreeSet<T>) -> Vec<T> {
        match self {
            Self::Ascending => items.into_iter().collect(),
            Self::Descending => items.into_iter().rev().collect(),
        }
    }
}

/// [`read`], agents and heads numbered in the order `numbering`.
pub(crate) fn read_numbered(
    document: &StateDocument<Full>,
    seq: Seq,
    revision: &Revision,
    numbering: Numbering,
) -> Result<State, Fault> {
    checked(document)?;
    let StateDocument {
        growing: Full {
            input_hashes,
            external_ids,
        },
        settings,
        policy,
        plan,
        sessions,
        gates,
        issues,
        exhausted,
        unassigned_provider_tokens,
        issue_touched,
        project_touched,
        session_touched,
    } = document;
    // Agents numbered by identity, before any issue names one.
    let mut met = State::default();
    let identities: BTreeSet<&AgentIdentity> = issues.items().iter().flat_map(agents_of).collect();
    for identity in numbering.order(identities) {
        met.agent_of(identity);
    }
    let gates = gates
        .0
        .iter()
        .map(|(at, gate)| Ok((at.clone(), gate_of(gate)?)))
        .collect::<Result<BTreeMap<_, _>, Fault>>()?;
    let issues = issues
        .items()
        .iter()
        .map(|issue| Ok((issue.number, issue_of(issue, &met, &gates, numbering)?)))
        .collect::<Result<_, Fault>>()?;
    Ok(State {
        last: Some(LastEvent {
            seq,
            hash: revision.sha256().clone(),
        }),
        // A snapshot holds no map of the events of the segment: `snapshot_taken` empties it.
        segment: BTreeMap::new(),
        settings: settings.clone(),
        policy: policy.clone(),
        plan: plan_of(plan)?,
        sessions: sessions.0.clone(),
        gates,
        issues,
        external_ids: external_ids.items().iter().cloned().collect(),
        commands: input_hashes.items().iter().map(command_of).collect(),
        exhausted: exhausted
            .items()
            .iter()
            .map(|scope| (scope.kind, scope.id.clone()))
            .collect(),
        unassigned_provider_tokens: *unassigned_provider_tokens,
        // The agents the issues name, numbered above, and their lookup.
        agents: met.agents,
        agent_index: met.agent_index,
        issue_touched: issue_touched
            .items()
            .iter()
            .map(|t| (t.issue, t.seq))
            .collect(),
        project_touched: *project_touched,
        session_touched: session_touched.0.clone(),
    })
}

/// The plan: the task of each issue derived from the items of kind `task`, one task per issue.
fn plan_of(plan: &PlanDocument) -> Result<Plan, Fault> {
    let PlanDocument {
        items,
        sprint,
        units,
    } = plan;
    let mut tasks: BTreeMap<IssueNumber, String> = BTreeMap::new();
    for item in items.0.values() {
        if let Some(issue) = task_issue(item)
            && tasks.insert(issue, item.id.as_str().to_owned()).is_some()
        {
            return Err(internal(format!(
                "The plan has the issue #{issue} named by two tasks."
            )));
        }
    }
    Ok(Plan {
        items: items
            .0
            .iter()
            .map(|(key, item)| (key.as_str().to_owned(), item.clone()))
            .collect(),
        tasks,
        sprint: sprint.clone(),
        units: units.0.clone(),
    })
}

/// An entry of the commands.
fn command_of(entry: &InputHash) -> ((Sha256, Option<SessionId>), Caused) {
    (
        (entry.input_hash.clone(), entry.session.clone()),
        Caused {
            first: entry.first,
            last: entry.last,
        },
    )
}

/// A gate, its standing from its state and its resolution.
fn gate_of(gate: &GateDocument) -> Result<Gate, Fault> {
    let GateDocument {
        kind,
        issue,
        held_question,
        gate_state,
        resolution,
        overlap,
    } = gate;
    let standing = GateStanding::from_contract(*gate_state, *resolution).ok_or_else(|| {
        internal("A gate gives its resolution exactly when its gate_state is resolved.")
    })?;
    Ok(Gate {
        kind: *kind,
        issue: *issue,
        question: *held_question,
        standing,
        overlap: overlap.clone(),
    })
}

/// The agents an issue names by index in the core: its verifiers, those that ran its steps and
/// those that checked its items.
fn agents_of(issue: &IssueDocument) -> impl Iterator<Item = &AgentIdentity> {
    issue
        .verifiers
        .items()
        .iter()
        .chain(issue.ran.items().iter().flat_map(|r| r.agents.items()))
        .chain(issue.checklist.iter().filter_map(|i| i.checked_by.as_ref()))
}

/// The commits an issue names by head in the core.
fn commits_of(issue: &IssueDocument) -> BTreeSet<&CommitSha> {
    let pull_requests = issue.pull_request.iter().chain(&issue.closed_pull_request);
    pull_requests
        .flat_map(|pr| {
            std::iter::once(&pr.head_sha)
                .chain(&pr.heads)
                .chain(pr.seen_checks.0.keys())
        })
        .chain(issue.pending_checks.0.keys())
        .chain(issue.changed_paths.iter().map(|c| &c.head_sha))
        .chain(&issue.verified_head)
        .collect()
}

/// The agent of `identity`, numbered before the issues are read.
fn agent(identity: &AgentIdentity, met: &State) -> Result<Agent, Fault> {
    met.agent_index
        .get(identity)
        .copied()
        .ok_or_else(|| internal("The reader meets an agent it did not number."))
}

/// The agents of `identities`, as a set of indices.
fn agents(identities: &SortedSet<AgentIdentity>, met: &State) -> Result<BTreeSet<Agent>, Fault> {
    identities.items().iter().map(|i| agent(i, met)).collect()
}

/// The head of `sha`, numbered in `heads` before the members of the issue are read.
fn head(sha: &CommitSha, heads: &Issue) -> Result<Head, Fault> {
    heads
        .head_index
        .get(sha)
        .copied()
        .ok_or_else(|| internal("The reader meets a commit it did not number."))
}

/// A pull request, its heads from `heads`.
fn pull_request_of(document: &PullRequestDocument, heads: &Issue) -> Result<PullRequest, Fault> {
    let PullRequestDocument {
        number,
        head_sha,
        heads: recorded,
        head_pending,
        // The conclusions at the recorded head, which the issue holds as `checks`.
        checks: _,
        seen_checks,
    } = document;
    Ok(PullRequest {
        number: *number,
        head: head(head_sha, heads)?,
        heads: recorded
            .iter()
            .map(|sha| head(sha, heads))
            .collect::<Result<_, _>>()?,
        head_pending: *head_pending,
        seen_checks: seen_checks
            .0
            .iter()
            .map(|(sha, checks)| Ok((head(sha, heads)?, checks.0.clone())))
            .collect::<Result<_, Fault>>()?,
    })
}

/// The open dispatch, and for `review` the positions of its items due; the shared predicates
/// have checked its lists and that each item due is an item of the checklist.
fn dispatch_of(
    document: &DispatchDocument,
    items: usize,
) -> Result<(Dispatch, BTreeSet<usize>), Fault> {
    let DispatchDocument {
        at,
        step,
        lens,
        session,
        agent,
        items_due,
        checks,
    } = document;
    let verify = match (checks, items_due) {
        (Some(checks), Some(items_due)) => Some(VerifyLists {
            checks: checks.clone(),
            items_due: items_due.clone(),
        }),
        _ => None,
    };
    let due = if *step == IssueStep::Review {
        items_due
            .iter()
            .flat_map(SortedSet::items)
            .map(|id| {
                item_position(*id, items)
                    .ok_or_else(|| internal("An item due names no item of the checklist."))
            })
            .collect::<Result<_, _>>()?
    } else {
        BTreeSet::new()
    };
    let dispatch = Dispatch {
        at: at.clone(),
        step: *step,
        lens: *lens,
        session: session.clone(),
        agent: agent.clone(),
        verify,
    };
    Ok((dispatch, due))
}

/// The stage of `state` with its checkout and its dispatch, which the shared predicates allow
/// only while the issue is open or at a step before `merge` (invariants 1 and 2).
fn stage_of(state: IssueState, checkout: Option<&Checkout>, dispatch: Option<Dispatch>) -> Stage {
    let checkout = checkout.cloned();
    match state {
        IssueState::Open => Stage::Open { checkout },
        IssueState::Step(IssueStep::Merge) => Stage::Merge,
        IssueState::Step(step) => Stage::Step {
            step,
            checkout,
            dispatch,
        },
        IssueState::Done => Stage::Done,
        IssueState::Superseded => Stage::Superseded,
    }
}

/// The merge gate, pending or approved as its gate stands; the shared predicates have checked
/// that an opened merge gate names a pending or an approved gate of kind `merge`.
fn merge_gate_of(
    document: Option<&MergeGateDocument>,
    gates: &BTreeMap<GateRef, Gate>,
) -> Result<MergeGate, Fault> {
    let Some(MergeGateDocument { kind, gate }) = document else {
        return Ok(MergeGate::None);
    };
    let standing = gate
        .as_ref()
        .and_then(|at| gates.get(at))
        .map(|g| g.standing);
    match (kind, gate, standing) {
        (MergeGateKind::Waived, None, _) => Ok(MergeGate::Waived),
        (MergeGateKind::Opened, Some(at), Some(GateStanding::Pending)) => {
            Ok(MergeGate::Pending(at.clone()))
        }
        (MergeGateKind::Opened, Some(at), Some(GateStanding::Resolved(Resolution::Approved))) => {
            Ok(MergeGate::Approved(at.clone()))
        }
        _ => Err(internal(
            "The merge gate breaks a rule of its contract: an opened merge gate names a pending \
             or an approved gate of kind merge, a waived one names none.",
        )),
    }
}

/// The issue of `document`, its heads numbered by commit in the order `numbering`.
#[expect(
    clippy::too_many_lines,
    reason = "one destructuring of every member of an issue, so that none is forgotten"
)]
fn issue_of(
    document: &IssueDocument,
    met: &State,
    gates: &BTreeMap<GateRef, Gate>,
    numbering: Numbering,
) -> Result<Issue, Fault> {
    let IssueDocument {
        number: _,
        issue_state,
        checkout,
        dispatch,
        holds,
        reconciliation_code,
        turns,
        attempt,
        failures,
        retries,
        panel_repeated,
        verifiers,
        lenses_completed,
        review_dispatches,
        ran,
        pull_request,
        closed_pull_request,
        pending_checks,
        changed_paths,
        verified_head,
        pull_request_step_completed,
        pull_request_pass_completed,
        checklist,
        cancelled_dispatches,
        lane_yielded,
        accepted_overlaps,
        awaited_lane,
        base_moved,
        checks_wait,
        agent_questions,
        no_unit_acknowledged,
        merge_gate,
        provider_tokens,
        names,
        latest_handover,
    } = document;
    // Heads numbered by commit, before any member names one; only the numbering of this issue
    // is read from `heads`.
    let mut heads = Issue::default();
    for sha in numbering.order(commits_of(document)) {
        heads.head_of(sha);
    }
    let (dispatch, items_due) = match dispatch {
        Some(d) => {
            let (dispatch, due) = dispatch_of(d, checklist.len())?;
            (Some(dispatch), due)
        }
        None => (None, BTreeSet::new()),
    };
    let mut items = Vec::with_capacity(checklist.len());
    let mut item_targets = Vec::with_capacity(checklist.len());
    for ChecklistItemDocument {
        id: _,
        target,
        state: item_state,
        checked_by,
        checked_at,
    } in checklist
    {
        items.push(ItemView {
            phase: target.phase,
            kind: target.kind,
            state: *item_state,
            checked_by: checked_by.as_ref().map(|a| agent(a, met)).transpose()?,
            checked_at: *checked_at,
        });
        item_targets.push(target.clone());
    }
    Ok(Issue {
        stage: stage_of(*issue_state, checkout.as_ref(), dispatch),
        holds: holds
            .items()
            .iter()
            .map(|HoldDocument { reason, gate, code }| {
                ((*reason, gate.clone()), Hold { code: *code })
            })
            .collect(),
        reconciliation: *reconciliation_code,
        closed_pull_request: closed_pull_request
            .as_ref()
            .map(|closed| {
                Ok::<_, Fault>(ClosedPullRequest {
                    pull_request: pull_request_of(closed, &heads)?,
                    checks: closed.checks.0.clone(),
                })
            })
            .transpose()?,
        turns: *turns,
        attempt: *attempt,
        failures: failures.0.clone(),
        retries: *retries,
        panel_repeated: *panel_repeated,
        verifiers: agents(verifiers, met)?,
        lenses_completed: usize::try_from(*lenses_completed)
            .map_err(|_| internal("An issue counts more review lenses than the platform holds."))?,
        review_dispatches: *review_dispatches,
        pull_request: pull_request
            .as_ref()
            .map(|pr| pull_request_of(pr, &heads))
            .transpose()?,
        // The conclusions at the recorded head, held in the pull request by the contract.
        checks: pull_request
            .as_ref()
            .map(|pr| pr.checks.0.clone())
            .unwrap_or_default(),
        pending_checks: pending_checks
            .0
            .iter()
            .map(|(sha, checks)| Ok((head(sha, &heads)?, checks.0.clone())))
            .collect::<Result<_, Fault>>()?,
        changed_paths: changed_paths
            .as_ref()
            .map(|ChangedPathsDocument { head_sha, paths }| {
                Ok::<_, Fault>(ChangedPaths {
                    head: head(head_sha, &heads)?,
                    paths: paths.items().iter().cloned().collect(),
                })
            })
            .transpose()?,
        verified_head: verified_head
            .as_ref()
            .map(|sha| head(sha, &heads))
            .transpose()?,
        pull_request_step_completed: *pull_request_step_completed,
        pull_request_pass_completed: *pull_request_pass_completed,
        items,
        item_targets,
        // A fact of one result, empty once a decision is complete (`Issue::refutation_pending`).
        refuted: BTreeSet::new(),
        items_due,
        cancelled_dispatches: cancelled_dispatches
            .items()
            .iter()
            .map(|c| (c.dispatch.clone(), c.session.clone()))
            .collect(),
        lane_yielded: *lane_yielded,
        accepted_overlaps: accepted_overlaps
            .items()
            .iter()
            .map(|o| (o.lane.clone(), o.path.clone()))
            .collect(),
        awaited_lane: awaited_lane.clone(),
        base_moved: *base_moved,
        checks_wait: checks_wait.clone(),
        agent_questions: *agent_questions,
        no_unit_acknowledged: *no_unit_acknowledged,
        merge_gate: merge_gate_of(merge_gate.as_ref(), gates)?,
        provider_tokens: *provider_tokens,
        // The commits the issue names, numbered above, and their lookup.
        shas: heads.shas,
        head_index: heads.head_index,
        ran: ran
            .items()
            .iter()
            .map(|r| Ok((r.step, agents(&r.agents, met)?)))
            .collect::<Result<_, Fault>>()?,
        names: names
            .as_ref()
            .map(|NamesDocument { branch, worktree }| (branch.clone(), worktree.clone())),
        latest_handover: latest_handover.clone(),
    })
}

#[cfg(test)]
mod tests;
