//! `apply`: the one way the state changes (SPEC-0002 R1, R2, R57; section The functions of the
//! core; task T5).
//!
//! `apply` records each event as a fact. It is total over the kinds this version registers, one
//! arm per variant of the closed enum [`EventPayload`] (plan rule 2): it never refuses and never
//! panics, whatever the sequence, an event that names an issue the state does not know or a
//! release of a checkout that is absent included (R57). It is not idempotent: the loader alone
//! applies each event once (SPEC-0003 R60).
//!
//! What an event does to an issue is what the rows that record it write in their column To, read
//! from the event and from the state it meets, never from the row: an event does not name its
//! row. The rules that several rows apply are the rules of [`Cycle`], written once for the view
//! and the state, among them the rule of `seen_checks` ([`Cycle::record_head`]), which every
//! event that records a head calls. The clauses that choose what a row does are the predicates of
//! the views, evaluated on the projection of the state ([`State::view`]), and the effects of the
//! removal of a hold and of the answer to a question are those of the table Holds
//! ([`holds`]). After every event of an issue, the shared move of I39 runs once,
//! written once here (section The functions of the core), and the wait for checks of R38 is kept.
//!
//! The model step of the explorer (`state/explore/step.rs`) interprets the effects of the rows on
//! the views; `apply` interprets the events on the state. Both call the rules of [`Cycle`] and the
//! predicates of the views.

use wayloop_schemas::IssueStep;
use wayloop_schemas::artifact::ArtifactKind;
use wayloop_schemas::event::checklist::{
    ChecklistItemChecked, ChecklistItemConfirmed, ChecklistItemRefuted, ChecklistItemsDefined,
};
use wayloop_schemas::event::kinds::{
    CheckoutAcquired, CheckoutReleased, PullRequestChecksCompleted, PullRequestOpened,
    PullRequestReopened, ReleaseReason,
};
use wayloop_schemas::event::machine::{
    AttemptFailed, BranchChangesObserved, FailureSource, GateOpened, HoldRemoved, InputName,
    IssueBlocked, PlanItem, PolicySet, QuestionAnswered, StepCompleted, StepOutcome, StepStarted,
};
use wayloop_schemas::event::values::Lens;
use wayloop_schemas::event::{Cause, Event, EventPayload};
use wayloop_schemas::hash::{CommitSha, DispatchRef, GateRef};
use wayloop_schemas::state::document::{Deadlines, item_index, item_position};
use wayloop_schemas::state::{
    GateKind, HoldReason, IssueState, QuestionCategory, ReconciliationCode, Resolution, Step,
};
use wayloop_schemas::tokens::ProviderTokens;
use wayloop_schemas::value::IssueNumber;

use super::checklist::refuted_step;
use super::conditions::ConditionId;
use super::holds::{self, Removal};
use super::model::{
    Caused, ChangedPaths, Checkout, ChecksWait, ClosedPullRequest, Dispatch, Gate, GateStanding,
    Hold, Issue, LastEvent, MergeGate, Overlap, Policy, PullRequest, Session, State, VerifyLists,
};
use super::rules::Cycle;
use super::selectors::SelectorId;
use super::transitions::Effect;
use super::view::{
    Answer, AnswerOption, HeldQuestion, InputView, ItemState, ItemView, lane_occupied, lanes,
};

/// Applies `event` to `state` (R1): the state after the event.
#[must_use]
pub fn apply(mut state: State, event: &Event<EventPayload>) -> State {
    state.apply(event);
    state
}

/// The lens of `review` after which the issue leaves `review`: the last of the order `presence`,
/// `behaviour`, `proof` (R49), which every tier that runs `review` dispatches (R8, R11).
const LAST_LENS: Lens = Lens::Proof;

impl State {
    /// Applies `event` in place (R1).
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per kind of the closed enum, so that no kind is left out (plan rule 2)"
    )]
    pub fn apply(&mut self, event: &Event<EventPayload>) {
        self.record_identity(event);
        let issue = event.issue;
        let head_before = issue
            .and_then(|n| self.issues.get(&n))
            .and_then(Cycle::recorded_head);
        match &event.payload {
            EventPayload::LimitsSet(set) => {
                self.settings = Some(set.settings.clone());
            }
            EventPayload::PolicySet(set) => self.policy_set(set),
            EventPayload::PlanObserved(plan) => {
                self.plan_items_observed(&plan.items);
                if plan.sprint.is_some() {
                    self.plan.sprint.clone_from(&plan.sprint);
                }
            }
            EventPayload::CoveragePlanned(planned) => {
                self.plan
                    .units
                    .insert(planned.specification.clone(), planned.units.clone());
            }
            EventPayload::SessionStarted(started) => {
                if let Some(id) = &event.session {
                    self.sessions.insert(
                        id.clone(),
                        Session {
                            holder: started.holder.clone(),
                            executor: started.executor.clone(),
                            open: true,
                            lease_from: event.recorded_at.clone(),
                        },
                    );
                }
            }
            EventPayload::SessionEnded(_) => {
                if let Some(id) = &event.session {
                    if let Some(session) = self.sessions.get_mut(id) {
                        session.open = false;
                    }
                    for issue in self.issues.values_mut() {
                        issue
                            .cancelled_dispatches
                            .retain(|_, session| session.as_ref() != Some(id));
                    }
                }
            }
            EventPayload::LeaseRenewed(_) => {
                if let Some(session) = event
                    .session
                    .as_ref()
                    .and_then(|id| self.sessions.get_mut(id))
                {
                    session.lease_from = event.recorded_at.clone();
                }
            }
            EventPayload::ExecutorCallRecorded(call) => {
                let tokens = call
                    .call
                    .tokens_in
                    .get()
                    .saturating_add(call.call.tokens_out.get());
                match self.issue_mut(issue) {
                    Some(i) => {
                        i.provider_tokens =
                            ProviderTokens::new(i.provider_tokens.get().saturating_add(tokens));
                        if let Some(Cause::Result { dispatch }) = &event.cause {
                            i.cancelled_dispatches.remove(dispatch);
                        }
                    }
                    None => {
                        self.unassigned_provider_tokens = ProviderTokens::new(
                            self.unassigned_provider_tokens.get().saturating_add(tokens),
                        );
                    }
                }
            }
            EventPayload::BudgetExhausted(exhausted) => {
                let scope = &exhausted.count.scope;
                self.exhausted.insert((scope.kind, scope.id.clone()));
            }
            EventPayload::BudgetRestored(restored) => {
                let scope = &restored.count.scope;
                self.exhausted.remove(&(scope.kind, scope.id.clone()));
            }
            EventPayload::ArtifactStatusChanged(changed) => {
                if let Some(item) = self.plan.items.get_mut(changed.artifact.as_str()) {
                    item.status = changed.to;
                }
            }
            EventPayload::GateOpened(opened) => self.gate_opened(event, opened),
            EventPayload::GateResolved(resolved) => {
                let gate = resolved.gate.clone();
                self.close_gate(&gate, GateStanding::Resolved(resolved.resolution));
            }
            EventPayload::GateWithdrawn(withdrawn) => {
                self.close_gate(&withdrawn.gate, GateStanding::Withdrawn);
            }
            EventPayload::GateWaived(waived) => {
                if waived.kind == GateKind::Merge
                    && let Some(i) = self.issue_mut(issue)
                {
                    i.merge_gate = MergeGate::Waived;
                    move_to(i, IssueState::Step(IssueStep::Merge));
                }
            }
            EventPayload::QuestionAnswered(answered) => self.question_answered(issue, answered),
            EventPayload::CheckoutAcquired(acquired) => {
                self.checkout_acquired(issue, event, acquired);
            }
            EventPayload::CheckoutReleased(released) => self.checkout_released(issue, released),
            EventPayload::StepStarted(started) => self.step_started(event, started),
            EventPayload::StepCompleted(completed) => self.step_completed(issue, completed),
            EventPayload::StepRetried(retried) => {
                if let Some(i) = self.issue_mut(issue) {
                    i.close_dispatch();
                    i.retries = retried.retries.get().get();
                }
            }
            EventPayload::StepFailed(failed) => {
                if let Some(i) = self.issue_mut(issue) {
                    i.close_dispatch();
                    i.retries = failed.retries.get();
                }
            }
            EventPayload::ResultRejected(_) => {
                // AC16 of SPEC-0003: the retries and the closed dispatch, nothing else.
                if let Some(i) = self.issue_mut(issue) {
                    i.close_dispatch();
                    i.retries = i.retries.saturating_add(1);
                }
            }
            EventPayload::AttemptFailed(failed) => {
                if let Some(i) = self.issue_mut(issue) {
                    attempt_failed(i, failed);
                }
            }
            EventPayload::HandoverRecorded(recorded) => {
                // The latest hand-over of the issue, from which its next claim resumes (I2).
                if let Some(i) = self.issue_mut(issue) {
                    i.latest_handover = Some(recorded.record.identity.id.clone());
                }
            }
            EventPayload::IssueBlocked(blocked) => {
                if let Some(i) = self.issue_mut(issue) {
                    issue_blocked(i, blocked);
                }
            }
            EventPayload::HoldRemoved(removed) => {
                if let Some(i) = self.issue_mut(issue) {
                    hold_removed(i, removed);
                }
            }
            // The holds are removed by their `hold_removed` events, the one source (R31).
            EventPayload::IssueUnblocked(unblocked) => {
                if let Some(i) = self.issue_mut(issue) {
                    move_to(i, unblocked.resumed_at);
                }
            }
            EventPayload::IssueDone(_) => {
                if let Some(i) = self.issue_mut(issue) {
                    // I24: a dispatch open at the merge is cancelled (R75).
                    removal_effects(
                        i,
                        Removal {
                            effects: &[Effect::DispatchCancelled],
                            to: &[],
                        },
                        None,
                    );
                    i.holds.clear();
                    i.closed_pull_request = None;
                    i.enter(IssueState::Done);
                }
            }
            EventPayload::ReconciliationRequired(required) => {
                if let Some(i) = self.issue_mut(issue) {
                    i.reconciliation = Some(required.code);
                    match required.code {
                        ReconciliationCode::LaneOccupied => i.lane_yielded = true,
                        ReconciliationCode::PullRequestChecksOverdue => {
                            if let Some(wait) = i.checks_wait.as_mut() {
                                wait.deadlines = wait.deadlines.raised();
                            }
                        }
                        ReconciliationCode::IssueClosedWithoutMerge
                        | ReconciliationCode::IssueReopened
                        | ReconciliationCode::MergedWithoutApproval
                        | ReconciliationCode::MergedAfterEnd
                        | ReconciliationCode::StatusConflict
                        | ReconciliationCode::PullRequestUnlinked
                        | ReconciliationCode::IssueInTwoLanes
                        | ReconciliationCode::ObservationInconsistent
                        | ReconciliationCode::StatusChangeUnapproved
                        | ReconciliationCode::ChecklistUnconfirmed => {}
                    }
                }
            }
            EventPayload::PullRequestOpened(opened) => {
                if let Some(i) = self.issue_mut(issue) {
                    pull_request_opened(i, opened);
                }
            }
            EventPayload::PullRequestSynchronized(synchronized) => {
                if let Some(i) = self.issue_mut(issue)
                    && i.pull_request.is_some()
                {
                    moved_head(i, &synchronized.head_sha);
                }
            }
            EventPayload::PullRequestChecksCompleted(completed) => {
                if let Some(i) = self.issue_mut(issue) {
                    checks_completed(i, completed);
                }
            }
            EventPayload::PullRequestClosed(_) => {
                if let Some(i) = self.issue_mut(issue)
                    && let Some(pull_request) = i.pull_request.take()
                {
                    let checks = std::mem::take(&mut i.checks);
                    i.closed_pull_request = Some(ClosedPullRequest {
                        pull_request,
                        checks,
                    });
                }
            }
            EventPayload::PullRequestReopened(reopened) => {
                if let Some(i) = self.issue_mut(issue) {
                    pull_request_reopened(i, reopened);
                }
            }
            EventPayload::BranchChangesObserved(observed) => {
                if let Some(i) = self.issue_mut(issue) {
                    branch_changes_observed(i, observed);
                }
            }
            EventPayload::ChecklistItemsDefined(defined) => {
                if let Some(i) = self.issue_mut(issue) {
                    items_defined(i, defined);
                }
            }
            EventPayload::ChecklistItemChecked(checked) => self.item_checked(issue, checked),
            EventPayload::ChecklistItemConfirmed(confirmed) => {
                if let Some(i) = self.issue_mut(issue) {
                    item_confirmed(i, confirmed);
                }
            }
            EventPayload::ChecklistItemRefuted(refuted) => {
                if let Some(i) = self.issue_mut(issue) {
                    item_refuted(i, refuted);
                }
            }
            // Facts that no field of the state of section Machines and state holds: the ledger,
            // its versions and its tail, the rulings and approvals (the resolution
            // of a gate is its own event), the observations that a row records with no effect
            // of their own, the verdicts of coverage and the ignored inputs.
            EventPayload::LedgerCreated(_)
            | EventPayload::MinEngineVersionRaised(_)
            | EventPayload::TornTailDiscarded(_)
            | EventPayload::RulingRecorded(_)
            | EventPayload::ApprovalRecorded(_)
            | EventPayload::GateBypassed(_)
            | EventPayload::InputIgnored(_)
            | EventPayload::PullRequestMerged(_)
            | EventPayload::PullRequestReviewSubmitted(_)
            | EventPayload::CoverageVerdict(_) => {}
        }
        if let Some(number) = issue {
            self.after_issue_event(number, event, head_before);
        }
    }

    /// Records the identity of `event`: the last event, the hash of the current segment, the
    /// `external_id` of an observation and the `seq` of a command (R1, R33; SPEC-0003 R52).
    fn record_identity(&mut self, event: &Event<EventPayload>) {
        self.last = Some(LastEvent {
            seq: event.seq,
            hash: event.hash.clone(),
        });
        self.segment.insert(event.hash.clone(), event.seq);
        if let Some(number) = event.issue {
            self.issue_touched.insert(number, event.seq);
        }
        if super::revision::touches_project(&event.kind) {
            self.project_touched = Some(event.seq);
        }
        if let Some(session) = &event.session
            && super::revision::touches_session(&event.kind)
        {
            self.session_touched.insert(session.clone(), event.seq);
        }
        match &event.cause {
            Some(Cause::Observation { external_id }) => {
                self.external_ids.insert(external_id.clone());
            }
            // A lease renewal repeats its content, so its `input_hash`, at every heartbeat: it is
            // never a retry, and it is not entered, so that renewals neither overwrite an entry
            // nor grow the map (SPEC-0003 R52; second counter-review B8 and check N-S4).
            Some(Cause::Command { .. })
                if matches!(event.payload, EventPayload::LeaseRenewed(_)) => {}
            Some(Cause::Command { input_hash }) => {
                self.commands
                    .entry((input_hash.clone(), event.session.clone()))
                    .and_modify(|caused| caused.last = event.seq)
                    .or_insert(Caused {
                        first: event.seq,
                        last: event.seq,
                    });
            }
            Some(Cause::Result { .. }) | None => {}
        }
    }

    /// The issue `number`, known from now on when the state did not know it: an event names an
    /// issue the plan has not listed yet only after a gap, and `apply` records it as a fact
    /// (R57).
    fn issue_mut(&mut self, number: Option<IssueNumber>) -> Option<&mut Issue> {
        number.map(|n| self.issues.entry(n).or_default())
    }

    /// `policy_set`: the recorded policy, and R87: each item of the kind `command` whose check
    /// the new policy removes from `verify_checks` or `required_checks` is dropped, in every
    /// issue.
    fn policy_set(&mut self, set: &PolicySet) {
        let listed = |rules: &wayloop_schemas::event::machine::PolicyRules, check| {
            rules.verify_checks.items().binary_search(check).is_ok()
                || rules.required_checks.items().binary_search(check).is_ok()
        };
        if let Some(before) = self.policy.as_ref() {
            for issue in self.issues.values_mut() {
                for (item, target) in issue.items.iter_mut().zip(&issue.item_targets) {
                    if let Some(check) = &target.check
                        && listed(&before.rules, check)
                        && !listed(&set.rules, check)
                    {
                        item.state = ItemState::Dropped;
                    }
                }
            }
        }
        self.policy = Some(Policy {
            revision: set.policy_revision.clone(),
            rules: set.rules.clone(),
            approved_by: set.approved_by.clone(),
        });
    }

    /// `gate_opened`: the gate, pending; a merge gate moves its issue to `merge` (I16); a
    /// question counts in `agent_questions` when R83 counts its category.
    fn gate_opened(&mut self, event: &Event<EventPayload>, opened: &GateOpened) {
        let at = GateRef::new(event.hash.clone());
        let category = opened.question.as_ref().map(|q| q.category);
        // The question of I46 is the one `needs_validation` question that a request of
        // `review` (a command) opens; I38 opens it on a result.
        let no_unit = category == Some(QuestionCategory::NeedsValidation)
            && matches!(event.cause, Some(Cause::Command { .. }));
        let question = category.map(|c| {
            if no_unit {
                HeldQuestion::NoCoverageUnit
            } else {
                HeldQuestion::Of(c)
            }
        });
        self.gates.insert(
            at.clone(),
            Gate {
                kind: opened.kind,
                issue: event.issue,
                question,
                standing: GateStanding::Pending,
                overlap: opened.question.as_ref().and_then(|q| {
                    Some(Overlap {
                        lane: q.lane.clone()?,
                        paths: q.paths.as_ref()?.items().to_vec(),
                    })
                }),
            },
        );
        if let Some(i) = self.issue_mut(event.issue) {
            if opened.kind == GateKind::Merge {
                i.merge_gate = MergeGate::Pending(at);
                move_to(i, IssueState::Step(IssueStep::Merge));
            }
            // R83 counts the categories that its threshold and its limit read, the selector
            // `question_counted` of I27.
            if category.is_some_and(QuestionCategory::takes_redo_turns)
                && matches!(event.cause, Some(Cause::Result { .. }))
            {
                i.agent_questions = i.agent_questions.saturating_add(1);
            }
        }
    }

    /// A gate resolved or withdrawn: its state, and for the merge gate of an issue, approved
    /// with its reference when approved, none otherwise. The rows that withdraw a merge gate move
    /// the issue by their other events: the observed head of I22 and I39, which precedes the
    /// withdrawal, `attempt_failed` of I20; I25 keeps the state.
    fn close_gate(&mut self, at: &GateRef, to: GateStanding) {
        let Some(gate) = self.gates.get_mut(at) else {
            return;
        };
        gate.standing = to;
        let (kind, number) = (gate.kind, gate.issue);
        let Some(issue) = self.issue_mut(number) else {
            return;
        };
        if kind == GateKind::Merge {
            issue.merge_gate = if to == GateStanding::Resolved(Resolution::Approved) {
                MergeGate::Approved(at.clone())
            } else {
                MergeGate::None
            };
        }
    }

    /// `question_answered`: the effects of the answer (table Holds, Answers); the hold of its
    /// question is removed by its `hold_removed`, which records the target of the answer.
    fn question_answered(&mut self, number: Option<IssueNumber>, answered: &QuestionAnswered) {
        let question = self.question_of(&answered.gate);
        let overlap = self
            .gates
            .get(&answered.gate)
            .and_then(|g| g.overlap.clone());
        let option = answered
            .option
            .as_ref()
            .and_then(|o| AnswerOption::from_id(o.as_str()));
        let Some(issue) = self.issue_mut(number) else {
            return;
        };
        if let Some(question) = question {
            removal_effects(issue, holds::answer(question, option), overlap.as_ref());
        }
    }

    /// `checkout_acquired`: the checkout, `awaited_lane` cleared, `open` to `claim` (I1), and the
    /// resumption of R91 when the base moved (I2).
    fn checkout_acquired(
        &mut self,
        number: Option<IssueNumber>,
        event: &Event<EventPayload>,
        acquired: &CheckoutAcquired,
    ) {
        let base_moved = number
            .and_then(|n| self.issues.get(&n))
            .is_some_and(|i| i.base_moved);
        let resumes = base_moved
            && number.is_some_and(|n| {
                self.view(n).is_some_and(|v| {
                    SelectorId::ResumesFromBase
                        .holds(&v, &InputView::new(InputName::ClaimRequested))
                })
            });
        let Some(issue) = self.issue_mut(number) else {
            return;
        };
        if issue.state() == IssueState::Open {
            issue.enter(IssueState::Step(IssueStep::Claim));
        }
        issue.stage.set_checkout(Some(Checkout {
            holder: acquired.holder.clone(),
            session: event.session.clone(),
            executor: acquired.executor.clone(),
            branch: acquired.branch.clone(),
            worktree: acquired.worktree.clone(),
        }));
        if issue.names.is_none() {
            issue.names = Some((acquired.branch.clone(), acquired.worktree.clone()));
        }
        issue.base_moved = false;
        issue.awaited_lane = None;
        if resumes {
            issue.verified_head = None;
            let _gap = issue.reopen_items(IssueStep::Build);
            issue.enter(IssueState::Step(IssueStep::Build));
        }
    }

    /// `checkout_released`: no checkout; at the end of a lease, an open dispatch is cancelled
    /// (I31, R75).
    fn checkout_released(&mut self, number: Option<IssueNumber>, released: &CheckoutReleased) {
        let Some(issue) = self.issue_mut(number) else {
            return;
        };
        let session = issue.stage.checkout().and_then(|c| c.session.clone());
        issue.stage.set_checkout(None);
        if released.reason == ReleaseReason::LeaseExpired
            && let Some(dispatch) = issue.close_dispatch()
        {
            issue.cancelled_dispatches.insert(dispatch.at, session);
        }
    }

    /// `step_started` of an issue step: the dispatch, a turn when it counts one, the attempt,
    /// the verifier and `items_due` of `review`.
    fn step_started(&mut self, event: &Event<EventPayload>, started: &StepStarted) {
        let Step::Issue(step) = started.step else {
            return;
        };
        let verifier = started.verifier.as_ref().map(|v| self.agent_of(v));
        // The agent of a dispatch without a verifier: its executor and the holder of its
        // session (R49, R81).
        let runner = started.verifier.clone().or_else(|| {
            let holder = event
                .session
                .as_ref()
                .and_then(|s| self.sessions.get(s))
                .map(|s| s.holder.clone())?;
            Some(wayloop_schemas::event::checklist::AgentIdentity {
                executor: started.executor.clone()?,
                holder,
            })
        });
        let agent = runner.clone();
        let runner = runner.map(|r| self.agent_of(&r));
        let Some(issue) = self.issue_mut(event.issue) else {
            return;
        };
        // The lists that the result of a dispatch of `verify` is judged against (R96, Q68).
        let verify = match (step, &started.checks, &started.items_due) {
            (IssueStep::Verify, Some(checks), Some(items_due)) => Some(VerifyLists {
                checks: checks.clone(),
                items_due: items_due.clone(),
            }),
            _other_step => None,
        };
        let opened = issue.stage.set_dispatch(Dispatch {
            at: DispatchRef::new(event.hash.clone()),
            step,
            lens: started.lens,
            session: event.session.clone(),
            agent,
            verify,
        });
        if !opened {
            return;
        }
        if started.turn {
            issue.turns = issue.turns.saturating_add(1);
        }
        issue.attempt = started.attempt.get().get();
        if step == IssueStep::Review {
            issue.review_dispatches = issue.review_dispatches.saturating_add(1);
        }
        issue.verifiers.extend(verifier);
        issue.ran.entry(step).or_default().extend(runner);
        // The items due for a confirmation by `review` (R70), the effect `items_due_set` of I3;
        // the `items_due` of a dispatch of `verify` lists what its result reports (R96) and is
        // read from its `step_started`, not kept as items due for a confirmation.
        issue.items_due = started
            .items_due
            .as_ref()
            .filter(|_| step == IssueStep::Review)
            .map(|due| due.items().iter().map(|id| item_index(*id)).collect())
            .unwrap_or_default();
    }

    /// The items of a `plan_observed`, each replacing the item held under its identifier, in two
    /// passes so that the order of the plan does not decide (SPEC-0002 section Machines and
    /// state). First, a task that no longer names the issue it held leaves it. Then each task that
    /// names an issue opens its cycle and takes the issue when no other task holds it: an issue
    /// keeps the task that named it first until that task leaves it. Only an item of kind
    /// `task` maps an issue or opens an issue cycle (SPEC-0002 section Machines and state; #528,
    /// decided by the maintainer on 2026-12-26). The hold of an issue that two tasks of one
    /// observation name, and the plan that replaces the plan held, are T10b-2c; until then the
    /// first of those tasks in the plan takes the issue.
    fn plan_items_observed(&mut self, items: &[PlanItem]) {
        for item in items {
            let id = item.id.as_str();
            if let Some(former) = self
                .plan
                .items
                .get(id)
                .and_then(task_issue)
                .filter(|former| Some(*former) != task_issue(item))
                .filter(|former| self.plan.tasks.get(former).is_some_and(|task| task == id))
            {
                self.plan.tasks.remove(&former);
            }
        }
        for item in items {
            let id = item.id.as_str();
            if let Some(number) = task_issue(item) {
                self.plan
                    .tasks
                    .entry(number)
                    .or_insert_with(|| id.to_owned());
                self.issues.entry(number).or_default();
            }
            self.plan.items.insert(id.to_owned(), item.clone());
        }
    }

    /// `step_completed`: the dispatch closed, `retries` reset (R23), and the move its step and
    /// outcome write in the rows that record it.
    fn step_completed(&mut self, number: Option<IssueNumber>, completed: &StepCompleted) {
        let Step::Issue(step) = completed.step else {
            return;
        };
        let refuted_to = number.and_then(|n| self.refuted_target(n));
        let Some(issue) = self.issue_mut(number) else {
            return;
        };
        let dispatch = issue.close_dispatch();
        issue.retries = 0;
        issue.panel_repeated = false;
        if let Some(sha) = &completed.head_sha
            && step == IssueStep::Verify
        {
            let head = issue.head_of(sha);
            issue.verified_head = Some(head);
            // R27, I10: the counts of the passing checks reset, those of the checks of its
            // dispatch, which a passing result reports, every one passing (R78); a check that
            // the verification does not run, a required check of the pull request, keeps its
            // count.
            if let Some(lists) = dispatch.as_ref().and_then(|d| d.verify.as_ref()) {
                for check in lists.checks.items() {
                    let _reset = issue.failures.remove(check);
                }
            }
        }
        match completed.outcome {
            StepOutcome::QuestionRaised => {}
            // I52: back to the step that checked the earliest refuted item, the items of R71
            // reopened by the row itself, and `verified_head` cleared before `verify`; without a
            // refutation (I14), `review` returns to `build` by its `attempt_failed`.
            StepOutcome::ChangesRequested => {
                if let Some(to) = refuted_to {
                    let _gap = issue.reopen_items(to);
                    if to < IssueStep::Verify {
                        issue.verified_head = None;
                    }
                    issue.verifiers.clear();
                    issue.enter(IssueState::Step(to));
                }
            }
            StepOutcome::Completed => {
                let last_lens = dispatch
                    .as_ref()
                    .is_none_or(|d| d.lens.is_none_or(|l| l == LAST_LENS));
                if step == IssueStep::PullRequest {
                    // I44: same state.
                    issue.pull_request_pass_completed = true;
                    issue.pull_request_step_completed = true;
                } else if step == IssueStep::Review && !last_lens {
                    // R49: a lens before the last keeps the issue at `review`.
                    issue.lenses_completed = issue.lenses_completed.saturating_add(1);
                } else {
                    let to = next_state(step, completed.skipped.as_slice());
                    if to == IssueState::Step(IssueStep::PullRequest) {
                        issue.pull_request_pass_completed = false;
                    }
                    move_to(issue, to);
                }
            }
        }
        issue.refuted.clear();
    }

    /// The step that checked the earliest item refuted by the result being applied (I52), read
    /// by the rule of the core on the projection.
    fn refuted_target(&self, number: IssueNumber) -> Option<IssueStep> {
        let issue = self.issues.get(&number)?;
        if issue.refuted.is_empty() {
            return None;
        }
        let view = self.view(number)?;
        let mut input = InputView::new(InputName::StepResult);
        input.checklist.answers = issue
            .refuted
            .iter()
            .map(|at| (*at, Answer::Refute))
            .collect();
        refuted_step(&view, &input)
    }

    /// `checklist_item_checked`: the item checked by the step and the agent of the event.
    fn item_checked(&mut self, number: Option<IssueNumber>, checked: &ChecklistItemChecked) {
        let by = checked.by.as_ref().map(|a| self.agent_of(a));
        let Some(item) = self
            .issue_mut(number)
            .and_then(|i| i.items.get_mut(item_index(checked.item)))
        else {
            return;
        };
        if item.state != ItemState::Dropped {
            item.state = ItemState::Checked;
            item.checked_by = by;
            item.checked_at = Some(checked.step);
        }
    }

    /// What every event of an issue ends with: the shared move of I39, the wait for checks of
    /// R38, and the lane a yielding issue gets back (R89).
    fn after_issue_event(
        &mut self,
        number: IssueNumber,
        event: &Event<EventPayload>,
        head_before: Option<super::view::Head>,
    ) {
        if self.shared_move_due(number)
            && let Some(issue) = self.issues.get_mut(&number)
        {
            back_to_verify(issue);
        }
        self.yielded_lanes_freed(number);
        let awaiting = self.awaiting_checks(number);
        if let Some(issue) = self.issues.get_mut(&number) {
            let head_changed = issue.recorded_head() != head_before;
            if !awaiting {
                issue.checks_wait = None;
            } else if issue.checks_wait.is_none() || head_changed {
                issue.checks_wait = Some(ChecksWait {
                    since: event.recorded_at.clone(),
                    deadlines: Deadlines::ZERO,
                });
            }
        }
    }

    /// R89: in each lane (of the sprint, or of an area without one) that lists the issue, once no issue occupies the lane,
    /// `lane_yielded` of the first yielding issue of the lane, by issue number, is cleared. The
    /// scan reads every lane of the sprint once to find those that list the issue, then the
    /// issues of those lanes: linear in the size of the sprint, for each event of an issue.
    fn yielded_lanes_freed(&mut self, number: IssueNumber) {
        let mut freed = Vec::new();
        for lane in lanes(self).iter().filter(|l| l.issues.contains(&number)) {
            let occupied = lane_occupied(self, lane, None);
            let first = lane
                .issues
                .iter()
                .filter(|n| self.issues.get(n).is_some_and(|i| i.lane_yielded))
                .min();
            if let (false, Some(first)) = (occupied, first) {
                freed.push(*first);
            }
        }
        for n in freed {
            if let Some(issue) = self.issues.get_mut(&n) {
                issue.lane_yielded = false;
            }
        }
    }

    /// Whether the issue waits for its required checks with no hold (field `checks_wait`): the
    /// named condition `awaiting_required_checks` on the projection, read only once the cheap
    /// facts of the state allow it.
    fn awaiting_checks(&self, number: IssueNumber) -> bool {
        let Some(issue) = self.issues.get(&number) else {
            return false;
        };
        let candidate = issue.holds.is_empty()
            && issue.pull_request_pass_completed
            && issue.state() == IssueState::Step(IssueStep::PullRequest)
            && issue.stage.dispatch().is_none();
        candidate
            && self.view(number).is_some_and(|v| {
                ConditionId::AwaitingRequiredChecks
                    .holds(&v, &InputView::new(InputName::PlanObserved))
            })
    }

    /// Whether the shared move of I39 applies to the issue: the predicate of the view, on the
    /// projection, read only once the cheap facts of the state allow it.
    fn shared_move_due(&self, number: IssueNumber) -> bool {
        let Some(issue) = self.issues.get(&number) else {
            return false;
        };
        let candidate = issue.state() == IssueState::Step(IssueStep::PullRequest)
            && issue.stage.dispatch().is_none()
            && issue
                .pull_request
                .as_ref()
                .is_some_and(|pr| !pr.head_pending);
        candidate && self.view(number).is_some_and(|v| v.shared_move_due())
    }
}

/// The state after a completed `step`, skipping the steps of `skipped`, in the order of the
/// cycle (I5 to I10, I13).
fn next_state(step: IssueStep, skipped: &[IssueStep]) -> IssueState {
    IssueStep::ALL
        .iter()
        .copied()
        .skip_while(|s| *s != step)
        .skip(1)
        .find(|s| !skipped.contains(s))
        .map_or(IssueState::Done, IssueState::Step)
}

/// Moves `issue` to `to` and starts the later pass of a return (section Checklists, Later
/// passes), the one move of `apply`.
fn move_to(issue: &mut Issue, to: IssueState) {
    let before = issue.state();
    issue.enter(to);
    let _gap = issue.later_pass(before, to);
}

/// The effects of the removal of a hold or of the answer to a question (table Holds) that change
/// the state of the issue; their targets (`removal.to`) are recorded by `hold_removed`, and the effects on
/// the counters against their limits are facts of other events (`limits_set`, `step_started`).
fn removal_effects(issue: &mut Issue, removal: Removal, overlap: Option<&Overlap>) {
    for effect in removal.effects {
        match effect {
            Effect::AttemptsReset => {
                issue.attempt = 1;
                issue.failures.clear();
            }
            Effect::RetriesReset => {
                issue.retries = 0;
                issue.panel_repeated = false;
            }
            Effect::ClosedPullRequestDropped => issue.closed_pull_request = None,
            Effect::DispatchCancelled => {
                let session = issue.stage.checkout().and_then(|c| c.session.clone());
                if let Some(dispatch) = issue.close_dispatch() {
                    issue.cancelled_dispatches.insert(dispatch.at, session);
                }
            }
            Effect::Hold(reason) => {
                issue.holds.insert((*reason, None), Hold { code: None });
            }
            Effect::NoUnitAcknowledged => issue.no_unit_acknowledged = true,
            Effect::AwaitedLaneSet => issue.awaited_lane = overlap.map(|o| o.lane.clone()),
            Effect::OverlapsAccepted => {
                if let Some(o) = overlap {
                    issue
                        .accepted_overlaps
                        .extend(o.paths.iter().map(|p| (o.lane.clone(), p.clone())));
                }
            }
            // The turns are counted by `step_started`; the limit is the recorded one.
            Effect::TurnsBelowLimit
            | Effect::CheckedOut
            | Effect::Released
            | Effect::DispatchOpened
            | Effect::DispatchClosed
            | Effect::Question(_)
            | Effect::StatusChangeHeld
            | Effect::HoldRemoved(_)
            | Effect::NoUnitQuestionWithdrawn
            | Effect::NamedHoldRemoved
            | Effect::HoldsCleared
            | Effect::AttemptPlusOne
            | Effect::RetriesPlusOne
            | Effect::AgentQuestionsPlusOne
            | Effect::ItemsDueSet
            | Effect::FailuresReset
            | Effect::FailuresCounted
            | Effect::HeadRecorded
            | Effect::HeadPending
            | Effect::HeadPendingCleared
            | Effect::ChecksUpdated
            | Effect::PendingChecksKept
            | Effect::SeenChecksKept
            | Effect::VerifiedHeadSet
            | Effect::VerifiedHeadCleared
            | Effect::MergeGateOpened
            | Effect::MergeGateWaived
            | Effect::MergeGateCleared
            | Effect::PullRequestRecorded
            | Effect::PullRequestClosedKept
            | Effect::ClosedPullRequestRestored
            | Effect::PullRequestStepCompleted
            | Effect::PullRequestPassCompleted
            | Effect::PullRequestPassCleared
            | Effect::ChangedPathsRecorded
            | Effect::ItemsReopened
            | Effect::ReviewAbandoned
            | Effect::BaseResumed
            | Effect::BaseMovedCleared
            | Effect::AwaitedLaneCleared
            | Effect::ReviewItemsConfirmed(_)
            | Effect::LeaseExtended
            | Effect::ForInput(..)
            | Effect::If(..) => {}
        }
    }
}

/// `attempt_failed`: the attempt counted, the consecutive failures of each check (R27),
/// `head_pending` for a failed required check (I20), and the issue back to `build` from `build`
/// or a later state, except at the end of a lease (I31), which keeps its state.
fn attempt_failed(issue: &mut Issue, failed: &AttemptFailed) {
    issue.attempt = failed.attempt.get().get().saturating_add(1);
    // R27 (#505, decided by the maintainer on 2026-12-22): a check that passed resets its count,
    // a failing check counts one more, and a check the run does not report keeps its count. Only
    // the sources that run checks name passing checks; the others change no count but those of
    // the failing checks they name.
    for check in failed.passing_checks.items() {
        let _reset = issue.failures.remove(check);
    }
    for check in failed.failing_checks.items() {
        let count = issue.failures.entry(check.clone()).or_insert(0);
        *count = count.saturating_add(1);
    }
    // I11: the failure of a verification is the one event of its row, so it closes the dispatch
    // it answers (the effect `dispatch_closed`).
    if failed.source == FailureSource::Verification {
        let _closed = issue.close_dispatch();
    }
    if failed.source == FailureSource::PullRequestChecks
        && let Some(pr) = issue.pull_request.as_mut()
    {
        pr.head_pending = true;
    }
    let build = IssueState::Step(IssueStep::Build);
    if failed.source != FailureSource::LeaseExpired && issue.state() >= build {
        move_to(issue, build);
    }
}

/// `issue_blocked`: the hold, keyed by its reason and its gate; a hold
/// `reconciliation_required` with the code of the `reconciliation_required` before it.
fn issue_blocked(issue: &mut Issue, blocked: &IssueBlocked) {
    let code = (blocked.reason == HoldReason::ReconciliationRequired)
        .then(|| issue.reconciliation.take())
        .flatten();
    issue
        .holds
        .insert((blocked.reason, blocked.gate.clone()), Hold { code });
}

/// `hold_removed` (R31, table Holds): the one source of the removal of a hold. The hold is
/// removed with the effects of its removal by a person or by the input that names it; a
/// question has none here, since its answer applied them (`question_answered`). A hold that is
/// not held changes nothing and applies no effect: the hold `pull_request_closed` that a new or
/// reopened pull request already removed with `closed_pull_request` (invariant 9), or a hold
/// that a gap of a replay left out (R57: `apply` never refuses). The issue is then at the
/// state of the event, the final state of its input.
fn hold_removed(issue: &mut Issue, removed: &HoldRemoved) {
    let held = issue
        .holds
        .remove(&(removed.reason, removed.gate.clone()))
        .is_some();
    if held && removed.reason != HoldReason::Question {
        removal_effects(issue, holds::removal(removed.reason), None);
    }
    move_to(issue, removed.issue_state);
}

/// `pull_request_opened`: a new pull request recorded at its head (I15, I39), which drops a
/// closed one and its hold; at `merge`, the issue returns to `pull_request` (I15).
fn pull_request_opened(issue: &mut Issue, opened: &PullRequestOpened) {
    let head = issue.head_of(&opened.head_sha);
    // The checks of the new pull request are those the rule of `seen_checks` gives a head with
    // no pull request recorded: the runs of `pending_checks` at its head.
    issue.pull_request = None;
    issue.record_head(head);
    issue.pull_request = Some(PullRequest {
        number: opened.number,
        head,
        heads: std::iter::once(head).collect(),
        head_pending: false,
        seen_checks: std::collections::BTreeMap::new(),
    });
    issue.closed_pull_request = None;
    issue.remove_holds(HoldReason::PullRequestClosed);
    if !returns_to_verify(issue, head) && issue.state() == IssueState::Step(IssueStep::Merge) {
        move_to(issue, IssueState::Step(IssueStep::PullRequest));
    }
}

/// A head of the branch of the issue observed on its pull request (I21, I22, I39, I41, I43): the
/// head recorded as the field `seen_checks` says and `head_pending` cleared when it is a new
/// head; at `review`, `pull_request` or `merge`, a head other than `verified_head` returns the
/// issue to `verify` (I39, I43); at `merge`, a new head at `verified_head` returns it to
/// `pull_request` (I22); leaving `merge` clears its merge gate (`Cycle::enter`).
fn moved_head(issue: &mut Issue, sha: &CommitSha) {
    let head = issue.head_of(sha);
    if issue.recorded_head() == Some(head) {
        return;
    }
    issue.record_head(head);
    if let Some(pr) = issue.pull_request.as_mut() {
        pr.head_pending = false;
    }
    if !returns_to_verify(issue, head) && issue.state() == IssueState::Step(IssueStep::Merge) {
        move_to(issue, IssueState::Step(IssueStep::PullRequest));
    }
}

/// The one rule of the return to `verify` (I39, I43, the shared move of I39): the open dispatch
/// cancelled and kept (R75), `verified_head` cleared, no attempt counted; from `merge`, the
/// merge gate is cleared by the move (`Cycle::enter`).
fn back_to_verify(issue: &mut Issue) {
    removal_effects(
        issue,
        Removal {
            effects: &[Effect::DispatchCancelled],
            to: &[],
        },
        None,
    );
    issue.verified_head = None;
    move_to(issue, IssueState::Step(IssueStep::Verify));
}

/// I39, I43: at `review`, `pull_request` or `merge`, a head of the pull request other than
/// `verified_head` returns the issue to `verify` ([`back_to_verify`]): also while
/// `verified_head` is not in `heads`, which the shared move of I39 does not cover, and at `merge`
/// under a waived merge gate, which no `gate_withdrawn` returns to `pull_request` (the gaps of
/// `apply` found in T7a). Returns whether it moved the issue.
fn returns_to_verify(issue: &mut Issue, head: super::view::Head) -> bool {
    let at = |step| issue.state() == IssueState::Step(step);
    let returns = (at(IssueStep::Review) || at(IssueStep::PullRequest) || at(IssueStep::Merge))
        && issue.verified_head != Some(head);
    if returns {
        back_to_verify(issue);
    }
    returns
}

/// `pull_request_checks_completed`: the run applied to `checks` at the recorded head (I16,
/// I17, I20, I42, I49, I51, I54), to `seen_checks` at another head of `heads` (I23), or to
/// `pending_checks` at a head not yet observed (I47), each by the one rule of a run (R38).
fn checks_completed(issue: &mut Issue, completed: &PullRequestChecksCompleted) {
    let head = issue.head_of(&completed.head_sha);
    let run: super::model::Checks = completed
        .checks
        .items()
        .iter()
        .map(|c| (c.name.clone(), c.conclusion))
        .collect();
    let recorded = issue.recorded_head();
    if recorded == Some(head) {
        issue.checks = super::rules::Runs::after(&issue.checks, &run);
        return;
    }
    let none = issue.no_checks();
    let kept = match issue.pull_request.as_mut() {
        Some(pr) if pr.heads.contains(head) => &mut pr.seen_checks,
        Some(_) | None => &mut issue.pending_checks,
    };
    let before = kept.remove(&head).unwrap_or(none);
    kept.insert(head, super::rules::Runs::after(&before, &run));
}

/// `pull_request_reopened` (I26): the closed pull request restored with its hold removed; at a
/// new head, the head recorded as for a moved head; at `merge` at the same head, the issue at
/// `pull_request`.
fn pull_request_reopened(issue: &mut Issue, reopened: &PullRequestReopened) {
    closed_pull_request_restored(issue);
    let head = issue.head_of(&reopened.head_sha);
    if issue.pull_request.is_some() && issue.recorded_head() != Some(head) {
        moved_head(issue, &reopened.head_sha);
    } else if issue.state() == IssueState::Step(IssueStep::Merge) {
        move_to(issue, IssueState::Step(IssueStep::PullRequest));
    }
}

/// I26: the pull request kept in `closed_pull_request` restored as the pull request of `issue`,
/// with its head, `heads`, `checks`, `seen_checks` and `head_pending` as at the close, and
/// dropped, with the hold `pull_request_closed` removed. The one rule of the restore: `apply`
/// reads it at the reopen, and `decide` reads it for the state in which the row of a moved head
/// is selected (`Record::MovedHeadRow`).
pub(super) fn closed_pull_request_restored(issue: &mut Issue) {
    if let Some(closed) = issue.closed_pull_request.take() {
        issue.pull_request = Some(closed.pull_request);
        issue.checks = closed.checks;
    }
    issue.remove_holds(HoldReason::PullRequestClosed);
}

/// `branch_changes_observed`: the changed paths at their head, the parts of one observation
/// joined; at `review`, a head other than `verified_head` returns the issue to `verify` (I43). The
/// hold of the code `status_change_unapproved` it removes (I43, I48, I50) is removed by its
/// `hold_removed`.
fn branch_changes_observed(issue: &mut Issue, observed: &BranchChangesObserved) {
    let head = issue.head_of(&observed.head_sha);
    let paths = observed.paths.items().iter().cloned();
    match issue.changed_paths.as_mut() {
        Some(changed) if changed.head == head && observed.part.get().get() > 1 => {
            changed.paths.extend(paths);
        }
        Some(_) | None => {
            issue.changed_paths = Some(ChangedPaths {
                head,
                paths: paths.collect(),
            });
        }
    }
    // I43: at `review`, the changed paths of a head other than `verified_head` return the issue
    // to `verify`; at the other states they are recorded only (I48, I50).
    if issue.state() == IssueState::Step(IssueStep::Review) && issue.verified_head != Some(head) {
        back_to_verify(issue);
    }
}

/// `checklist_items_defined`: the items, open, at the positions of their identifiers; an item
/// already defined is left as it is (the loader refuses a definition out of order, SPEC-0003
/// R64).
fn items_defined(issue: &mut Issue, defined: &ChecklistItemsDefined) {
    for item in &defined.items {
        if item_index(item.id) != issue.items.len() {
            continue;
        }
        issue.items.push(ItemView {
            phase: item.target.phase,
            kind: item.target.kind,
            state: ItemState::Open,
            checked_by: None,
            checked_at: None,
        });
        issue.item_targets.push(item.target.clone());
    }
}

/// `checklist_item_confirmed`: the item confirmed.
fn item_confirmed(issue: &mut Issue, confirmed: &ChecklistItemConfirmed) {
    if let Some(item) = issue.items.get_mut(item_index(confirmed.item))
        && item.state != ItemState::Dropped
    {
        item.state = ItemState::Confirmed;
    }
}

/// `checklist_item_refuted`: the item noted as refuted by the result being applied, which its
/// `step_completed` reads (I52).
fn item_refuted(issue: &mut Issue, refuted: &ChecklistItemRefuted) {
    if let Some(at) = item_position(refuted.item, issue.items.len()) {
        issue.refuted.insert(at);
    }
}

/// The issue `item` maps to its task: the issue it names when it is an item of kind `task`;
/// none for any other kind (SPEC-0002 section Machines and state; #528, decided by the
/// maintainer on 2026-12-26).
pub(crate) fn task_issue(item: &PlanItem) -> Option<IssueNumber> {
    item.issue.filter(|_| item.kind == ArtifactKind::Task)
}

#[cfg(test)]
mod tests;
