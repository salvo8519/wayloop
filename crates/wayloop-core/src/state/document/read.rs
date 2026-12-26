//! The state of the core read from its contract (SPEC-0003 R31, section Replay and snapshots;
//! task T10b-2b): [`read`], the inverse of [`full`](super::full), for the snapshot reader, which
//! takes the `seq` and the `revision` of the state from the snapshot file.
//!
//! The reader keeps the rules of the contract that its schema cannot state: first the shared
//! predicates of `wayloop-schemas` ([`StateDocument::check`]), which the writer checks too, then
//! the rules that only the core can check, each refused as a failure of the engine, since a
//! snapshot is written by the engine (tasks of SPEC-0002, T10b-2b):
//!
//! - an issue is named by one task only (SPEC-0002 section Machines and state);
//! - a checkout only while the issue is open or at a step before `merge`, a dispatch only at
//!   such a step (invariants 1 and 2);
//! - a dispatch of `verify` gives both its lists or neither;
//! - an opened merge gate names a pending or an approved gate;
//! - an item due names an item of the checklist.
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
use wayloop_schemas::hash::{CommitSha, Revision, Sha256};
use wayloop_schemas::state::document::{
    ChangedPathsDocument, ChecklistItemDocument, DispatchDocument, Full, GateDocument,
    HoldDocument, InputHash, IssueDocument, MergeGateDocument, MergeGateKind, NamesDocument,
    PlanDocument, PullRequestDocument, StateDocument,
};
use wayloop_schemas::state::{GateState, IssueState, Resolution};
use wayloop_schemas::value::{IssueNumber, SessionId};

use super::super::apply::task_issue;
use super::super::model::{
    Caused, ChangedPaths, Checkout, ClosedPullRequest, Dispatch, Gate, GateStanding, Hold, Issue,
    LastEvent, MergeGate, Plan, PullRequest, Stage, State, VerifyLists,
};
use super::super::view::{Agent, ItemView};
use super::{Fault, internal};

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
    document
        .check()
        .map_err(|rule| internal(format!("The state breaks a rule of its contract: {rule}.")))?;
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
    let mut state = State {
        last: Some(LastEvent {
            seq,
            hash: revision.sha256().clone(),
        }),
        settings: settings.clone(),
        policy: policy.clone(),
        plan: plan_of(plan)?,
        sessions: sessions.0.clone(),
        gates: gates
            .0
            .iter()
            .map(|(at, gate)| (at.clone(), gate_of(gate)))
            .collect(),
        external_ids: external_ids.items().iter().cloned().collect(),
        commands: input_hashes.items().iter().map(command_of).collect(),
        exhausted: exhausted
            .items()
            .iter()
            .map(|scope| (scope.kind, scope.id.clone()))
            .collect(),
        unassigned_provider_tokens: *unassigned_provider_tokens,
        issue_touched: issue_touched
            .items()
            .iter()
            .map(|t| (t.issue, t.seq))
            .collect(),
        project_touched: *project_touched,
        session_touched: session_touched.0.clone(),
        ..State::default()
    };
    // Agents numbered by identity, before any issue names one.
    let met: BTreeSet<&AgentIdentity> = issues.items().iter().flat_map(agents_of).collect();
    for agent in numbering.order(met) {
        state.agent_of(agent);
    }
    for document in issues.items() {
        let issue = issue_of(document, &mut state, numbering)?;
        state.issues.insert(document.number, issue);
    }
    Ok(state)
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

/// A gate, its standing from its state and its resolution, which [`GateDocument::check`] keeps
/// together.
fn gate_of(gate: &GateDocument) -> Gate {
    let GateDocument {
        kind,
        issue,
        held_question,
        gate_state,
        resolution,
        overlap,
    } = gate;
    let standing = match (gate_state, resolution) {
        (GateState::Resolved, Some(resolution)) => GateStanding::Resolved(*resolution),
        (GateState::Withdrawn, _) => GateStanding::Withdrawn,
        (GateState::Pending | GateState::Resolved, _) => GateStanding::Pending,
    };
    Gate {
        kind: *kind,
        issue: *issue,
        question: *held_question,
        standing,
        overlap: overlap.clone(),
    }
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

/// The agents of `identities`, met by the state, as a set of indices.
fn agents(identities: &SortedSet<AgentIdentity>, state: &mut State) -> BTreeSet<Agent> {
    identities
        .items()
        .iter()
        .map(|identity| state.agent_of(identity))
        .collect()
}

/// A pull request of the issue `issue`, whose heads it has met.
fn pull_request_of(document: &PullRequestDocument, issue: &mut Issue) -> PullRequest {
    let PullRequestDocument {
        number,
        head_sha,
        heads,
        head_pending,
        checks: _,
        seen_checks,
    } = document;
    PullRequest {
        number: *number,
        head: issue.head_of(head_sha),
        heads: heads.iter().map(|sha| issue.head_of(sha)).collect(),
        head_pending: *head_pending,
        seen_checks: seen_checks
            .0
            .iter()
            .map(|(sha, checks)| (issue.head_of(sha), checks.0.clone()))
            .collect(),
    }
}

/// The open dispatch, and for `review` the positions of its items due.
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
    let verify = match (*step == IssueStep::Verify, checks, items_due) {
        (true, Some(checks), Some(items_due)) => Some(VerifyLists {
            checks: checks.clone(),
            items_due: items_due.clone(),
        }),
        (true, None, None) | (false, _, _) => None,
        (true, _, _) => {
            return Err(internal(
                "A dispatch of verify gives both its lists or neither.",
            ));
        }
    };
    let mut due = BTreeSet::new();
    if *step == IssueStep::Review {
        for id in items_due.iter().flat_map(SortedSet::items) {
            let position = usize::try_from(id.number().get() - 1)
                .ok()
                .filter(|p| *p < items)
                .ok_or_else(|| internal("An item due names no item of the checklist."))?;
            due.insert(position);
        }
    }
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

/// The stage of `state` with its checkout and its dispatch: a checkout only while the issue is
/// open or at a step before `merge`, a dispatch only at such a step (invariants 1 and 2).
fn stage_of(
    state: IssueState,
    checkout: Option<&Checkout>,
    dispatch: Option<Dispatch>,
) -> Result<Stage, Fault> {
    let checkout = checkout.cloned();
    match state {
        IssueState::Open if dispatch.is_none() => Ok(Stage::Open { checkout }),
        IssueState::Step(step) if step != IssueStep::Merge => Ok(Stage::Step {
            step,
            checkout,
            dispatch,
        }),
        IssueState::Open => Err(internal("An issue at open holds no dispatch.")),
        _ if checkout.is_some() => Err(internal(
            "An issue at merge, done or superseded holds no checkout.",
        )),
        _ if dispatch.is_some() => Err(internal(
            "An issue at merge, done or superseded holds no dispatch.",
        )),
        IssueState::Step(_) => Ok(Stage::Merge),
        IssueState::Done => Ok(Stage::Done),
        IssueState::Superseded => Ok(Stage::Superseded),
    }
}

/// The merge gate, pending or approved as its gate stands.
fn merge_gate_of(document: Option<&MergeGateDocument>, state: &State) -> Result<MergeGate, Fault> {
    let Some(MergeGateDocument { kind, gate }) = document else {
        return Ok(MergeGate::None);
    };
    match (kind, gate) {
        (MergeGateKind::Waived, _) => Ok(MergeGate::Waived),
        (MergeGateKind::Opened, Some(at)) => match state.gates.get(at).map(|g| g.standing) {
            Some(GateStanding::Pending) => Ok(MergeGate::Pending(at.clone())),
            Some(GateStanding::Resolved(Resolution::Approved)) => {
                Ok(MergeGate::Approved(at.clone()))
            }
            _ => Err(internal(
                "An opened merge gate names a pending or an approved gate.",
            )),
        },
        (MergeGateKind::Opened, None) => Err(internal("An opened merge gate names its gate.")),
    }
}

/// The issue of `document`, its heads numbered by commit.
#[expect(
    clippy::too_many_lines,
    reason = "one destructuring of every member of an issue, so that none is forgotten"
)]
fn issue_of(
    document: &IssueDocument,
    state: &mut State,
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
    let mut issue = Issue::default();
    // Heads numbered by commit, before any member names one.
    for sha in numbering.order(commits_of(document)) {
        issue.head_of(sha);
    }
    let (dispatch, items_due) = match dispatch {
        Some(d) => {
            let (dispatch, due) = dispatch_of(d, checklist.len())?;
            (Some(dispatch), due)
        }
        None => (None, BTreeSet::new()),
    };
    issue.stage = stage_of(*issue_state, checkout.as_ref(), dispatch)?;
    issue.items_due = items_due;
    issue.holds = holds
        .items()
        .iter()
        .map(|HoldDocument { reason, gate, code }| ((*reason, gate.clone()), Hold { code: *code }))
        .collect();
    issue.reconciliation = *reconciliation_code;
    issue.turns = *turns;
    issue.attempt = *attempt;
    issue.failures = failures.0.clone();
    issue.retries = *retries;
    issue.panel_repeated = *panel_repeated;
    issue.verifiers = agents(verifiers, state);
    issue.lenses_completed = usize::try_from(*lenses_completed)
        .map_err(|_| internal("An issue counts more review lenses than the platform holds."))?;
    issue.review_dispatches = *review_dispatches;
    issue.ran = ran
        .items()
        .iter()
        .map(|r| (r.step, agents(&r.agents, state)))
        .collect();
    if let Some(pr) = pull_request {
        issue.checks = pr.checks.0.clone();
        issue.pull_request = Some(pull_request_of(pr, &mut issue));
    }
    if let Some(closed) = closed_pull_request {
        issue.closed_pull_request = Some(ClosedPullRequest {
            pull_request: pull_request_of(closed, &mut issue),
            checks: closed.checks.0.clone(),
        });
    }
    issue.pending_checks = pending_checks
        .0
        .iter()
        .map(|(sha, checks)| (issue.head_of(sha), checks.0.clone()))
        .collect();
    issue.changed_paths = changed_paths
        .as_ref()
        .map(|ChangedPathsDocument { head_sha, paths }| ChangedPaths {
            head: issue.head_of(head_sha),
            paths: paths.items().iter().cloned().collect(),
        });
    issue.verified_head = verified_head.as_ref().map(|sha| issue.head_of(sha));
    issue.pull_request_step_completed = *pull_request_step_completed;
    issue.pull_request_pass_completed = *pull_request_pass_completed;
    for ChecklistItemDocument {
        id: _,
        target,
        state: item_state,
        checked_by,
        checked_at,
    } in checklist
    {
        issue.items.push(ItemView {
            phase: target.phase,
            kind: target.kind,
            state: *item_state,
            checked_by: checked_by.as_ref().map(|agent| state.agent_of(agent)),
            checked_at: *checked_at,
        });
        issue.item_targets.push(target.clone());
    }
    issue.cancelled_dispatches = cancelled_dispatches
        .items()
        .iter()
        .map(|c| (c.dispatch.clone(), c.session.clone()))
        .collect();
    issue.lane_yielded = *lane_yielded;
    issue.accepted_overlaps = accepted_overlaps
        .items()
        .iter()
        .map(|o| (o.lane.clone(), o.path.clone()))
        .collect();
    issue.awaited_lane.clone_from(awaited_lane);
    issue.base_moved = *base_moved;
    issue.checks_wait.clone_from(checks_wait);
    issue.agent_questions = *agent_questions;
    issue.no_unit_acknowledged = *no_unit_acknowledged;
    issue.merge_gate = merge_gate_of(merge_gate.as_ref(), state)?;
    issue.provider_tokens = *provider_tokens;
    issue.names = names
        .as_ref()
        .map(|NamesDocument { branch, worktree }| (branch.clone(), worktree.clone()));
    issue.latest_handover.clone_from(latest_handover);
    Ok(issue)
}

#[cfg(test)]
mod tests;
