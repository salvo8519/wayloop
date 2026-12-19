//! The rules of the state of one issue that the specification writes once and several rows apply
//! (SPEC-0002 section Machines and state and section Checklists; task T5), each one function on
//! the view of an issue: the move into a state and what leaving `review` clears, the head
//! recorded as the field `seen_checks` says, the reopening of R71, the later pass of a return,
//! the checklist part of a result, the derived items of `review`, the condition of the shared
//! move of I39 and the move of R49. The model
//! of the explorer applies the table through them, and `apply` reads the same rules.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, IssueState};

use super::checklist::{confirmation, phase_of};
use super::conditions::{ConditionId, after_run};
use super::transitions::TransitionId;
use super::view::{Answer, Head, InputView, IssueView, ItemState, ItemView, PullRequestView};

/// What a rule could not apply as the specification writes it: an item reopened with no step that
/// checked it, or a step with no cycle phase. The state is still changed; the explorer reports
/// the gap as a problem of its step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// The step has no cycle phase.
    NoPhase(IssueStep),
    /// An item of the phase was reopened with no step that checked it.
    NoCheckingStep(CyclePhase),
}

impl IssueView {
    /// Moves the issue into `state`; leaving `review` clears `no_unit_acknowledged` (section
    /// Machines and state, field `no_unit_acknowledged`).
    pub fn enter(&mut self, state: IssueState) {
        self.state = state;
        if state != IssueState::Step(IssueStep::Review) {
            self.no_unit_acknowledged = false;
        }
    }

    /// Records `head` as the head of the pull request, as the field `seen_checks` says (final
    /// check 5): `checks` kept in `seen_checks` at the head it replaces, then `checks` the entry
    /// of `head`, removed from it, or empty when `head` was never recorded, with the runs of
    /// `pending_checks` at `head` applied over it (R38). A pull request not recorded is recorded
    /// at `head`; the recorded head appends nothing (`head_unchanged`).
    pub fn record_head(&mut self, head: Head) {
        let n = self.checks.len();
        let pr = match self.pull_request.as_mut() {
            Some(pr) if pr.head == head => return,
            Some(pr) => {
                let replaced = std::mem::take(&mut self.checks);
                pr.seen_checks.insert(pr.head, replaced);
                pr.head = head;
                pr.heads.insert(head);
                pr
            }
            None => self.pull_request.insert(PullRequestView::opened_at(head)),
        };
        let kept = pr
            .seen_checks
            .remove(&head)
            .unwrap_or_else(|| vec![None; n]);
        let runs = self.pending_checks.remove(&head).unwrap_or_default();
        self.checks = after_run(&kept, &runs).collect();
    }

    /// R71: reopens the items for a return to `to`: those of the phase of `to` checked at `to` or
    /// after it, and every item of the later phases, a dropped item never (R87).
    ///
    /// # Errors
    ///
    /// The gaps of the rule, the reopening applied as far as it goes.
    pub fn reopen_items(&mut self, to: IssueStep) -> Result<(), Gap> {
        let Some(phase) = phase_of(to) else {
            return Err(Gap::NoPhase(to));
        };
        let mut gap = Ok(());
        for item in &mut self.items {
            if item.state == ItemState::Dropped {
                continue;
            }
            let by = item.checked_at;
            let reopens = item.phase > phase
                || (item.phase == phase
                    && by.is_none_or(|by| by >= to)
                    && item.state != ItemState::Open);
            if reopens {
                if by.is_none() && item.phase == phase {
                    gap = Err(Gap::NoCheckingStep(item.phase));
                }
                item.state = ItemState::Open;
                item.checked_by = None;
            }
        }
        gap
    }

    /// The later pass that a return from `before` to `target` starts (section Checklists, Later
    /// passes), with no event of its own: a return to `build` reopens the items of R71; a return
    /// to `verify` sets the items that `verify` confirms back to `checked` and reopens those of
    /// `review`.
    ///
    /// # Errors
    ///
    /// The gaps of the reopening of R71.
    pub fn later_pass(&mut self, before: IssueState, target: IssueState) -> Result<(), Gap> {
        if target >= before {
            return Ok(());
        }
        if target == IssueState::Step(IssueStep::Build) {
            return self.reopen_items(IssueStep::Build);
        }
        if target == IssueState::Step(IssueStep::Verify) {
            for item in &mut self.items {
                let by_verify = confirmation(item.kind, item.phase)
                    .is_some_and(|c| c.at.contains(&TransitionId::I10));
                if item.state == ItemState::Dropped {
                    continue;
                }
                if item.phase == CyclePhase::Review {
                    item.state = ItemState::Open;
                    item.checked_by = None;
                } else if by_verify && item.state == ItemState::Confirmed {
                    item.state = ItemState::Checked;
                }
            }
        }
        Ok(())
    }

    /// Applies the checklist part of a result (R68 to R70): the items it declares, then what it
    /// does to the items already declared, each check by the step the issue is at; a refutation
    /// is applied by the reopening of R71.
    pub fn apply_checklist(&mut self, input: &InputView) {
        let step = self.step();
        for d in &input.checklist.declared {
            self.items.push(ItemView {
                phase: d.phase,
                kind: d.kind,
                state: if d.checked {
                    ItemState::Checked
                } else {
                    ItemState::Open
                },
                checked_by: d.checked.then_some(input.agent).flatten(),
                checked_at: step.filter(|_| d.checked),
            });
        }
        for (at, answer) in &input.checklist.answers {
            let Some(item) = self.items.get_mut(*at) else {
                continue;
            };
            match answer {
                Answer::Check => {
                    item.state = ItemState::Checked;
                    item.checked_by = input.agent;
                    item.checked_at = step;
                }
                Answer::Confirm => item.state = ItemState::Confirmed,
                Answer::Refute => {}
            }
        }
    }

    /// The derived items of the phase `review` of `kind` confirmed, defined first while the
    /// checklist holds none of that kind, checked by the work of `build` (section Checklists,
    /// Later passes; critic finding 17).
    pub fn confirm_review_items(&mut self, kind: EvidenceKind) {
        if let Some(item) = self
            .items
            .iter_mut()
            .find(|i| i.phase == CyclePhase::Review && i.kind == kind)
        {
            item.state = ItemState::Confirmed;
        } else {
            self.items.push(ItemView {
                phase: CyclePhase::Review,
                kind,
                state: ItemState::Confirmed,
                checked_by: None,
                checked_at: Some(IssueStep::Build),
            });
        }
    }

    /// Whether the shared move of I39 applies to the state reached (section The functions of the
    /// core): at `pull_request` with no open dispatch, `head_pending` false and
    /// `moved_after_verify`.
    #[must_use]
    pub fn shared_move_due(&self) -> bool {
        self.state == IssueState::Step(IssueStep::PullRequest)
            && !self.dispatch_open
            && self
                .pull_request
                .as_ref()
                .is_some_and(|pr| !pr.head_pending)
            && ConditionId::MovedAfterVerify.holds(self, &InputView::new(InputName::PlanObserved))
    }

    /// The move of R49 at the removal of the last hold (table Holds): while
    /// `no_unit_acknowledged` is set and the issue is at `review` with no hold left, the issue
    /// moves to `pull_request` and `pull_request_pass_completed` is cleared. Returns whether it
    /// moved, which records `step_completed` of `review`.
    pub fn move_of_r49(&mut self) -> bool {
        let moves = self.no_unit_acknowledged
            && self.state == IssueState::Step(IssueStep::Review)
            && self.holds.is_empty();
        if moves {
            self.pull_request_pass_completed = false;
            self.enter(IssueState::Step(IssueStep::PullRequest));
        }
        moves
    }
}
