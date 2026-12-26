//! The state of the core written as the contract of the state (SPEC-0003 section Storage, R25,
//! R31; #528, decided by the maintainer on 2026-12-26): [`full`], the state with the members
//! that grow with the ledger in full, and [`projection`], the document `state.yaml` with their
//! sizes.
//!
//! The conversion writes facts by value: a head as the commit it names in the issue, an agent as
//! its identity, an item as its identifier `C<k>`. It destructures [`State`] and [`Issue`]
//! without `..`, so a field added to the core does not compile until it is placed in the
//! contract or left out here with its reason. A fact the contract cannot hold (an index with no
//! value, an item refuted after a complete decision, checks without a pull request) is a failure
//! of the engine, never a value dropped in silence.

use std::collections::{BTreeMap, BTreeSet};

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::Seq;
use wayloop_schemas::event::checklist::{AgentIdentity, ItemId, ItemTarget};
use wayloop_schemas::event::machine::{BudgetKind, BudgetScope};
use wayloop_schemas::event::values::{SortKey, SortedSet};
use wayloop_schemas::hash::{CommitSha, Revision, Sha256};
use wayloop_schemas::state::document::{
    AcceptedOverlap, CancelledDispatch, ChangedPathsDocument, ChecklistItemDocument,
    CheckoutDocument, Checks as ChecksDocument, ChecksWaitDocument, Counted, Deadlines,
    DispatchDocument, Full, GateDocument, HoldDocument, InputHash, IssueDocument, IssueTouched,
    KeyedMap, MergeGateDocument, MergeGateKind, NamesDocument, OverlapDocument, PlanDocument,
    PolicyDocument, Projection, PullRequestDocument, RanStep, SessionDocument, StateDocument,
};
use wayloop_schemas::value::{CoverageUnit, ExternalId, ScopeId};

use super::model::{
    Caused, ChangedPaths, Checkout, Checks, ChecksWait, ClosedPullRequest, Dispatch, Gate, Issue,
    MergeGate, Plan, Policy, PullRequest, Session, State,
};
use super::view::{Agent, Head};
use crate::{Error, ErrorReport};

/// A failure of the engine: the state holds a fact the contract cannot hold.
type Fault = Box<ErrorReport>;

/// The failure of the engine `message`.
fn internal(message: impl Into<String>) -> Fault {
    Box::new(ErrorReport::single(Error::internal(message)))
}

/// The state with the members that grow with the ledger in full, as a snapshot holds it: the
/// map of the events of the segment is left out, since `snapshot_taken` empties it.
///
/// # Errors
///
/// A failure of the engine when the state holds a fact the contract cannot hold.
pub fn full(state: &State) -> Result<StateDocument<Full>, Fault> {
    document(state, |commands, external_ids, _segment| {
        Ok(Full {
            input_hashes: sorted(commands.iter().map(input_hash).collect(), "input_hashes")?,
            external_ids: sorted(
                external_ids.iter().cloned().collect::<Vec<ExternalId>>(),
                "external_ids",
            )?,
        })
    })
}

/// The projection `state.yaml` of the state: its revision and `seq`, and the state with the
/// sizes of the members that grow with the ledger (SPEC-0003 R25, Q16); none before the
/// genesis event.
///
/// # Errors
///
/// A failure of the engine when the state holds a fact the contract cannot hold.
pub fn projection(state: &State) -> Result<Option<Projection>, Fault> {
    let Some(last) = &state.last else {
        return Ok(None);
    };
    let state = document(state, |commands, external_ids, segment| {
        Ok(Counted {
            input_hashes_count: count(commands.len()),
            external_ids_count: count(external_ids.len()),
            segment_count: count(segment.len()),
        })
    })?;
    Ok(Some(Projection {
        revision: Revision::new(last.hash.clone()),
        seq: last.seq,
        state,
    }))
}

/// A length as a count of the contract.
fn count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// The document of `state`, the members that grow with the ledger written by `growing`.
fn document<'a, G>(
    state: &'a State,
    growing: impl FnOnce(
        &'a BTreeMap<(Sha256, Option<wayloop_schemas::value::SessionId>), Caused>,
        &'a BTreeSet<ExternalId>,
        &'a BTreeMap<Sha256, Seq>,
    ) -> Result<G, Fault>,
) -> Result<StateDocument<G>, Fault> {
    let State {
        // The `seq` and `revision` of the document that holds the state.
        last: _,
        segment,
        settings,
        policy,
        plan,
        sessions,
        gates,
        issues,
        external_ids,
        commands,
        exhausted,
        unassigned_provider_tokens,
        // Agents are written by identity; `agents` gives the identity of an index, and
        // `agent_index` is its lookup.
        agents,
        agent_index: _,
        issue_touched,
        project_touched,
        session_touched,
    } = state;
    let issues = issues
        .iter()
        .map(|(number, issue)| issue_document(*number, issue, agents))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(StateDocument {
        growing: growing(commands, external_ids, segment)?,
        settings: settings.clone(),
        policy: policy.as_ref().map(policy_document),
        plan: plan_document(plan)?,
        sessions: KeyedMap(
            sessions
                .iter()
                .map(|(id, session)| (id.clone(), session_document(session)))
                .collect(),
        ),
        gates: KeyedMap(
            gates
                .iter()
                .map(|(at, gate)| (at.clone(), gate_document(gate)))
                .collect(),
        ),
        issues: sorted(issues, "issues")?,
        exhausted: sorted(
            exhausted
                .iter()
                .map(|(kind, id)| budget_scope(kind, id))
                .collect::<Result<Vec<_>, _>>()?,
            "exhausted",
        )?,
        unassigned_provider_tokens: *unassigned_provider_tokens,
        issue_touched: sorted(
            issue_touched
                .iter()
                .map(|(issue, seq)| IssueTouched {
                    issue: *issue,
                    seq: *seq,
                })
                .collect(),
            "issue_touched",
        )?,
        project_touched: *project_touched,
        session_touched: KeyedMap(session_touched.clone()),
    })
}

/// `items` sorted by their key into the set of the member `member`; a failure of the engine when
/// two share a key, which the state, keyed itself, never holds.
fn sorted<T: SortKey>(mut items: Vec<T>, member: &str) -> Result<SortedSet<T>, Fault> {
    items.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    SortedSet::new(items).map_err(|_| {
        internal(format!(
            "The state holds two entries of {member} with one key."
        ))
    })
}

/// An entry of `input_hashes`.
fn input_hash(
    ((input_hash, session), caused): (
        &(Sha256, Option<wayloop_schemas::value::SessionId>),
        &Caused,
    ),
) -> InputHash {
    InputHash {
        input_hash: input_hash.clone(),
        session: session.clone(),
        first: caused.first,
        last: caused.last,
    }
}

/// A scope of `exhausted`, held by the core as the spelling of its kind and its identifier.
fn budget_scope(kind: &str, id: &str) -> Result<BudgetScope, Fault> {
    let kind = BudgetKind::from_id(kind)
        .ok_or_else(|| internal(format!("The state holds the unknown budget kind {kind}.")))?;
    Ok(BudgetScope {
        kind,
        id: ScopeId::new(id),
    })
}

/// The recorded policy.
fn policy_document(policy: &Policy) -> PolicyDocument {
    let Policy {
        revision,
        rules,
        approved_by,
    } = policy;
    PolicyDocument {
        revision: revision.clone(),
        rules: rules.clone(),
        approved_by: approved_by.clone(),
    }
}

/// The plan: the task of each issue is read from the items, so `tasks` is left out.
fn plan_document(plan: &Plan) -> Result<PlanDocument, Fault> {
    let Plan {
        items,
        tasks: _,
        sprint,
        units,
    } = plan;
    let mut keyed = BTreeMap::new();
    for (key, item) in items {
        if key != item.id.as_str() {
            return Err(internal(format!(
                "The plan holds the item {} under the key {key}.",
                item.id.as_str()
            )));
        }
        keyed.insert(item.id.clone(), item.clone());
    }
    // The units come from `coverage_planned`, whose format the loader checked against the
    // schema of the event; the plan keeps them as text.
    let units = units
        .iter()
        .map(|(spec, units)| {
            let units = units
                .iter()
                .map(|unit| CoverageUnit::new(unit.as_str()))
                .collect();
            Ok((spec.clone(), sorted(units, "units")?))
        })
        .collect::<Result<BTreeMap<_, _>, Fault>>()?;
    Ok(PlanDocument {
        items: KeyedMap(keyed),
        sprint: sprint.clone(),
        units: KeyedMap(units),
    })
}

/// A session.
fn session_document(session: &Session) -> SessionDocument {
    let Session {
        holder,
        executor,
        open,
        lease_from,
    } = session;
    SessionDocument {
        holder: holder.clone(),
        executor: executor.clone(),
        open: *open,
        lease_from: lease_from.clone(),
    }
}

/// A gate: its state and its resolution from its standing.
fn gate_document(gate: &Gate) -> GateDocument {
    let Gate {
        kind,
        issue,
        question,
        standing,
        overlap,
    } = gate;
    GateDocument {
        kind: *kind,
        issue: *issue,
        held_question: *question,
        gate_state: standing.gate_state(),
        resolution: standing.resolution(),
        overlap: overlap.as_ref().map(|o| OverlapDocument {
            lane: o.lane.clone(),
            paths: o.paths.clone(),
        }),
    }
}

/// The identity of the agent `agent`, from the agents the state met.
fn identity(agent: Agent, agents: &[AgentIdentity]) -> Result<AgentIdentity, Fault> {
    usize::try_from(agent.0)
        .ok()
        .and_then(|i| agents.get(i))
        .cloned()
        .ok_or_else(|| internal("The state names an agent it never met."))
}

/// The identities of `agents`, as a set sorted by identity.
fn identities(
    agents: &BTreeSet<Agent>,
    met: &[AgentIdentity],
    member: &str,
) -> Result<SortedSet<AgentIdentity>, Fault> {
    let identities = agents
        .iter()
        .map(|agent| identity(*agent, met))
        .collect::<Result<Vec<_>, _>>()?;
    sorted(identities, member)
}

/// The commit of the head `head` of an issue.
fn commit(head: Head, issue: &Issue) -> Result<CommitSha, Fault> {
    issue
        .sha_of(head)
        .cloned()
        .ok_or_else(|| internal("The state names a head its issue never met."))
}

/// Checks keyed by head, keyed by the commit of each head.
fn by_commit(
    checks: &BTreeMap<Head, Checks>,
    issue: &Issue,
) -> Result<KeyedMap<CommitSha, ChecksDocument>, Fault> {
    let keyed = checks
        .iter()
        .map(|(head, checks)| Ok((commit(*head, issue)?, KeyedMap(checks.clone()))))
        .collect::<Result<BTreeMap<_, _>, Fault>>()?;
    Ok(KeyedMap(keyed))
}

/// A pull request, with the checks at its recorded head.
fn pull_request_document(
    pull_request: &PullRequest,
    checks: &Checks,
    issue: &Issue,
) -> Result<PullRequestDocument, Fault> {
    let PullRequest {
        number,
        head,
        heads,
        head_pending,
        seen_checks,
    } = pull_request;
    Ok(PullRequestDocument {
        number: *number,
        head_sha: commit(*head, issue)?,
        heads: heads
            .as_slice()
            .iter()
            .map(|h| commit(*h, issue))
            .collect::<Result<_, _>>()?,
        head_pending: *head_pending,
        checks: KeyedMap(checks.clone()),
        seen_checks: by_commit(seen_checks, issue)?,
    })
}

/// The identifier `C<k>` of the item at `position`.
fn item_id(position: usize) -> Result<ItemId, Fault> {
    u32::try_from(position)
        .ok()
        .and_then(|p| p.checked_add(1))
        .and_then(ItemId::from_number)
        .ok_or_else(|| internal("The checklist of an issue has too many items."))
}

/// The open dispatch, with the items due of `review` from the issue and those of `verify` from
/// the lists of its `step_started`.
fn dispatch_document(
    dispatch: &Dispatch,
    items_due: &BTreeSet<usize>,
) -> Result<DispatchDocument, Fault> {
    let Dispatch {
        at,
        step,
        lens,
        session,
        agent,
        verify,
    } = dispatch;
    let items_due = if *step == IssueStep::Review {
        Some(sorted(
            items_due
                .iter()
                .map(|p| item_id(*p))
                .collect::<Result<_, _>>()?,
            "items_due",
        )?)
    } else {
        verify.as_ref().map(|v| v.items_due.clone())
    };
    Ok(DispatchDocument {
        at: at.clone(),
        step: *step,
        lens: *lens,
        session: session.clone(),
        agent: agent.clone(),
        items_due,
        checks: verify.as_ref().map(|v| v.checks.clone()),
    })
}

/// The checklist: each item with its target, whose phase and kind are those of its view.
fn checklist(
    items: &[super::view::ItemView],
    targets: &[ItemTarget],
    agents: &[AgentIdentity],
) -> Result<Vec<ChecklistItemDocument>, Fault> {
    if items.len() != targets.len() {
        return Err(internal(
            "The checklist of an issue holds a target for each item, and does not.",
        ));
    }
    items
        .iter()
        .zip(targets)
        .enumerate()
        .map(|(position, (item, target))| {
            if item.phase != target.phase || item.kind != target.kind {
                return Err(internal(
                    "An item of a checklist has another phase or kind than its target.",
                ));
            }
            Ok(ChecklistItemDocument {
                id: item_id(position)?,
                target: target.clone(),
                state: item.state,
                checked_by: item.checked_by.map(|a| identity(a, agents)).transpose()?,
                checked_at: item.checked_at,
            })
        })
        .collect()
}

/// The merge gate of an issue: opened, pending or approved alike, since the gate holds which.
fn merge_gate_document(merge_gate: &MergeGate) -> Option<MergeGateDocument> {
    match merge_gate {
        MergeGate::None => None,
        MergeGate::Pending(at) | MergeGate::Approved(at) => Some(MergeGateDocument {
            kind: MergeGateKind::Opened,
            gate: Some(at.clone()),
        }),
        MergeGate::Waived => Some(MergeGateDocument {
            kind: MergeGateKind::Waived,
            gate: None,
        }),
    }
}

/// The checkout of an issue.
fn checkout_document(checkout: &Checkout) -> CheckoutDocument {
    let Checkout {
        holder,
        session,
        executor,
        branch,
        worktree,
    } = checkout;
    CheckoutDocument {
        holder: holder.clone(),
        session: session.clone(),
        executor: executor.clone(),
        branch: branch.clone(),
        worktree: worktree.clone(),
    }
}

/// The issue `number`.
#[expect(
    clippy::too_many_lines,
    reason = "one destructuring of every field of an issue, so that none is forgotten"
)]
fn issue_document(
    number: wayloop_schemas::value::IssueNumber,
    issue: &Issue,
    agents: &[AgentIdentity],
) -> Result<IssueDocument, Fault> {
    let Issue {
        stage,
        holds,
        reconciliation,
        closed_pull_request,
        turns,
        attempt,
        failures,
        retries,
        panel_repeated,
        verifiers,
        lenses_completed,
        review_dispatches,
        pull_request,
        checks,
        pending_checks,
        changed_paths,
        verified_head,
        pull_request_step_completed,
        pull_request_pass_completed,
        items,
        item_targets,
        refuted,
        items_due,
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
        // Heads are written as commits: `shas` gives the commit of a head, and `head_index` is
        // its lookup.
        shas: _,
        head_index: _,
        ran,
        names,
        latest_handover,
    } = issue;
    if !refuted.is_empty() {
        return Err(internal(
            "An item stays refuted after a complete decision (invariant no_refutation_pending).",
        ));
    }
    let dispatch = stage
        .dispatch()
        .map(|d| dispatch_document(d, items_due))
        .transpose()?;
    if !items_due.is_empty()
        && dispatch
            .as_ref()
            .is_none_or(|d| d.step != IssueStep::Review)
    {
        return Err(internal(
            "An issue holds items due with no open dispatch of review.",
        ));
    }
    let pull_request = match pull_request {
        Some(pr) => Some(pull_request_document(pr, checks, issue)?),
        None if checks.is_empty() => None,
        None => {
            return Err(internal(
                "An issue holds the checks of a head with no pull request.",
            ));
        }
    };
    let closed_pull_request = closed_pull_request
        .as_ref()
        .map(
            |ClosedPullRequest {
                 pull_request,
                 checks,
             }| { pull_request_document(pull_request, checks, issue) },
        )
        .transpose()?;
    let ran = ran
        .iter()
        .map(|(step, agents_of)| {
            Ok(RanStep {
                step: *step,
                agents: identities(agents_of, agents, "ran")?,
            })
        })
        .collect::<Result<Vec<_>, Fault>>()?;
    Ok(IssueDocument {
        number,
        issue_state: stage.state(),
        checkout: stage.checkout().map(checkout_document),
        dispatch,
        holds: sorted(
            holds
                .iter()
                .map(|((reason, gate), hold)| HoldDocument {
                    reason: *reason,
                    gate: gate.clone(),
                    code: hold.code,
                })
                .collect(),
            "holds",
        )?,
        reconciliation_code: *reconciliation,
        turns: *turns,
        attempt: *attempt,
        failures: KeyedMap(failures.clone()),
        retries: *retries,
        panel_repeated: *panel_repeated,
        verifiers: identities(verifiers, agents, "verifiers")?,
        lenses_completed: count(*lenses_completed),
        review_dispatches: *review_dispatches,
        ran: sorted(ran, "ran")?,
        pull_request,
        closed_pull_request,
        pending_checks: by_commit(pending_checks, issue)?,
        changed_paths: changed_paths
            .as_ref()
            .map(|ChangedPaths { head, paths }| {
                Ok::<_, Fault>(ChangedPathsDocument {
                    head_sha: commit(*head, issue)?,
                    paths: sorted(paths.iter().cloned().collect(), "changed_paths")?,
                })
            })
            .transpose()?,
        verified_head: verified_head.map(|h| commit(h, issue)).transpose()?,
        pull_request_step_completed: *pull_request_step_completed,
        pull_request_pass_completed: *pull_request_pass_completed,
        checklist: checklist(items, item_targets, agents)?,
        cancelled_dispatches: sorted(
            cancelled_dispatches
                .iter()
                .map(|(dispatch, session)| CancelledDispatch {
                    dispatch: dispatch.clone(),
                    session: session.clone(),
                })
                .collect(),
            "cancelled_dispatches",
        )?,
        lane_yielded: *lane_yielded,
        accepted_overlaps: sorted(
            accepted_overlaps
                .iter()
                .map(|(lane, path)| AcceptedOverlap {
                    lane: lane.clone(),
                    path: path.clone(),
                })
                .collect(),
            "accepted_overlaps",
        )?,
        awaited_lane: awaited_lane.clone(),
        base_moved: *base_moved,
        checks_wait: checks_wait
            .as_ref()
            .map(|ChecksWait { since, deadlines }| {
                Deadlines::new(*deadlines)
                    .map(|deadlines| ChecksWaitDocument {
                        since: since.clone(),
                        deadlines,
                    })
                    .ok_or_else(|| internal("A wait for checks raised more than two deadlines."))
            })
            .transpose()?,
        agent_questions: *agent_questions,
        no_unit_acknowledged: *no_unit_acknowledged,
        merge_gate: merge_gate_document(merge_gate),
        provider_tokens: *provider_tokens,
        names: names.as_ref().map(|(branch, worktree)| NamesDocument {
            branch: branch.clone(),
            worktree: worktree.clone(),
        }),
        latest_handover: latest_handover.clone(),
    })
}

#[cfg(test)]
mod tests;
