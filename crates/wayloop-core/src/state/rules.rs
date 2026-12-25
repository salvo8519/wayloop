//! The rules of the state of one issue that the specification writes once and several rows apply
//! (SPEC-0002 section Machines and state and section Checklists; task T5), each one function on
//! the view of an issue: the move into a state and what leaving `review` clears, the head
//! recorded as the field `seen_checks` says, the reopening of R71, the later pass of a return,
//! the checklist part of a result, the derived items of `review`, the condition of the shared
//! move of I39 and the move of R49. The model
//! of the explorer applies the table through them, and `apply` reads the same rules.

use std::collections::BTreeMap;

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, IssueState};

use super::checklist::{confirmation, phase_of};
use super::conditions::{ConditionId, after_run};
use super::transitions::TransitionId;
use super::view::{
    Answer, Conclusions, Head, InputView, IssueView, ItemState, ItemView, PullRequestView,
};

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

/// A run applied over the conclusions held at a head (R38): the one operation of the rule of
/// `seen_checks` on conclusions, in the form of the view (one conclusion per required check) and
/// in the form of the state (one conclusion per check name).
pub trait Runs: Sized {
    /// The conclusions after `run`: a check the run does not report, and a `cancelled`
    /// conclusion, leave the entry held unchanged.
    #[must_use]
    fn after(&self, run: &Self) -> Self;
}

impl Runs for Conclusions {
    fn after(&self, run: &Self) -> Self {
        after_run(self, run).collect()
    }
}

/// The accessors of [`Cycle`] that read a field of the same name in the view and in the state of
/// an issue, written once for both implementations.
macro_rules! cycle_fields {
    () => {
        fn no_unit_acknowledged(&mut self) -> &mut bool {
            &mut self.no_unit_acknowledged
        }

        fn pass_completed(&mut self) -> &mut bool {
            &mut self.pull_request_pass_completed
        }

        fn held(&self) -> bool {
            !self.holds.is_empty()
        }

        fn items(&mut self) -> &mut Vec<ItemView> {
            &mut self.items
        }

        fn checks(&mut self) -> &mut Self::Checks {
            &mut self.checks
        }

        fn seen_checks(&mut self) -> Option<&mut BTreeMap<Head, Self::Checks>> {
            self.pull_request.as_mut().map(|pr| &mut pr.seen_checks)
        }

        fn pending_checks(&mut self) -> &mut BTreeMap<Head, Self::Checks> {
            &mut self.pending_checks
        }
    };
}
pub(super) use cycle_fields;

/// The facts of one issue that the rules below change, which the view of the issue and the
/// state of the issue both hold: the rules are written once, as provided methods of this trait,
/// and `apply` and the model of the explorer call the same ones (task T5, design choice of #48:
/// the rules that change the state are written once over this trait; the predicates, which only
/// read, are written once over [`IssueView`] and read the projection of the state).
pub trait Cycle {
    /// The form in which the issue holds the conclusions of the checks at one head.
    type Checks: Runs;

    /// `issue_state`.
    fn state(&self) -> IssueState;
    /// Sets `issue_state`, with nothing else.
    fn set_state(&mut self, state: IssueState);
    /// `no_unit_acknowledged`.
    fn no_unit_acknowledged(&mut self) -> &mut bool;
    /// `pull_request_pass_completed`.
    fn pass_completed(&mut self) -> &mut bool;
    /// Clears the merge gate, opened, approved or waived, in the form the issue holds it.
    fn clear_merge_gate(&mut self);
    /// Whether the issue holds a hold.
    fn held(&self) -> bool;
    /// The checklist, in the order of the identifiers of its items.
    fn items(&mut self) -> &mut Vec<ItemView>;
    /// The recorded head, when a pull request is recorded.
    fn recorded_head(&self) -> Option<Head>;
    /// The conclusions of a head at which no run is recorded.
    fn no_checks(&self) -> Self::Checks;
    /// Makes `head` the recorded head and adds it to `heads`, in the form the issue holds them;
    /// a pull request not recorded is recorded at `head` where the form allows it.
    fn move_head(&mut self, head: Head);
    /// `checks`: the conclusions at the recorded head.
    fn checks(&mut self) -> &mut Self::Checks;
    /// `seen_checks`, while a pull request is recorded.
    fn seen_checks(&mut self) -> Option<&mut BTreeMap<Head, Self::Checks>>;
    /// `pending_checks`.
    fn pending_checks(&mut self) -> &mut BTreeMap<Head, Self::Checks>;

    /// Moves the issue into `state`; leaving `merge` clears the merge gate, since a gate passed
    /// for one head and one run no longer holds once the issue leaves `merge`, a waived gate
    /// included, which no `gate_withdrawn` names (section Machines and state, field `merge_gate`;
    /// Q8 (a) of #515, decided by the orchestrator on 2026-12-24); leaving `review` clears
    /// `no_unit_acknowledged` (field `no_unit_acknowledged`).
    fn enter(&mut self, state: IssueState) {
        let merge = IssueState::Step(IssueStep::Merge);
        if self.state() == merge && state != merge {
            self.clear_merge_gate();
        }
        self.set_state(state);
        if state != IssueState::Step(IssueStep::Review) {
            *self.no_unit_acknowledged() = false;
        }
    }

    /// Records `head` as the head of the pull request, as the field `seen_checks` says (final
    /// check 5): `checks` kept in `seen_checks` at the head it replaces, then `checks` the entry
    /// of `head`, removed from it, or empty when `head` was never recorded, with the runs of
    /// `pending_checks` at `head` applied over it (R38). A pull request not recorded is recorded
    /// at `head`; the recorded head appends nothing (`head_unchanged`). The one function of the
    /// rule, which every row that records a head calls (I15, I21, I22, I26, I39, I41, I43).
    fn record_head(&mut self, head: Head) {
        let before = self.recorded_head();
        if before == Some(head) {
            return;
        }
        let none = self.no_checks();
        let replaced = std::mem::replace(self.checks(), none);
        if let (Some(old), Some(seen)) = (before, self.seen_checks()) {
            seen.insert(old, replaced);
        }
        self.move_head(head);
        let kept = self.seen_checks().and_then(|seen| seen.remove(&head));
        let kept = kept.unwrap_or_else(|| self.no_checks());
        let runs = self.pending_checks().remove(&head);
        *self.checks() = match runs {
            Some(runs) => kept.after(&runs),
            None => kept,
        };
    }

    /// R71: reopens the items for a return to `to`: those of the phase of `to` checked at `to` or
    /// after it, and every item of the later phases, a dropped item never (R87).
    ///
    /// # Errors
    ///
    /// The gaps of the rule, the reopening applied as far as it goes.
    fn reopen_items(&mut self, to: IssueStep) -> Result<(), Gap> {
        let Some(phase) = phase_of(to) else {
            return Err(Gap::NoPhase(to));
        };
        let mut gap = Ok(());
        for item in self.items() {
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
    fn later_pass(&mut self, before: IssueState, target: IssueState) -> Result<(), Gap> {
        if target >= before {
            return Ok(());
        }
        if target == IssueState::Step(IssueStep::Build) {
            return self.reopen_items(IssueStep::Build);
        }
        if target == IssueState::Step(IssueStep::Verify) {
            for item in self.items() {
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

    /// The derived items of the phase `review` of `kind` confirmed, `count` of them defined
    /// first while the checklist holds none of that kind (section Checklists, Later passes; critic
    /// finding 17): a `requirement` item checked by the work of `build`, and a `command` item for
    /// each required check, checked by the engine at the step `pull_request` with no agent (R70,
    /// I16, I17); an item dropped under R87 is never checked again.
    fn confirm_review_items(&mut self, kind: EvidenceKind, count: usize) {
        let checked_at = if kind == EvidenceKind::Command {
            IssueStep::PullRequest
        } else {
            IssueStep::Build
        };
        let items = self.items();
        let of_kind = |i: &ItemView| i.phase == CyclePhase::Review && i.kind == kind;
        if items.iter().any(of_kind) {
            for item in items
                .iter_mut()
                .filter(|i| of_kind(i) && i.state != ItemState::Dropped)
            {
                item.state = ItemState::Confirmed;
                if kind == EvidenceKind::Command {
                    // Checked again by the engine at the run (R70).
                    item.checked_by = None;
                    item.checked_at = Some(checked_at);
                }
            }
        } else {
            items.extend((0..count).map(|_| ItemView {
                phase: CyclePhase::Review,
                kind,
                state: ItemState::Confirmed,
                checked_by: None,
                checked_at: Some(checked_at),
            }));
        }
    }

    /// The move of R49 at the removal of the last hold (table Holds): while
    /// `no_unit_acknowledged` is set and the issue is at `review` with no hold left, the issue
    /// moves to `pull_request` and `pull_request_pass_completed` is cleared. Returns whether it
    /// moved, which records `step_completed` of `review`.
    fn move_of_r49(&mut self) -> bool {
        let moves = *self.no_unit_acknowledged()
            && self.state() == IssueState::Step(IssueStep::Review)
            && !self.held();
        if moves {
            *self.pass_completed() = false;
            self.enter(IssueState::Step(IssueStep::PullRequest));
        }
        moves
    }
}

impl Cycle for IssueView {
    type Checks = Conclusions;

    fn state(&self) -> IssueState {
        self.state
    }

    fn set_state(&mut self, state: IssueState) {
        if state != self.state {
            // A later pass of `review` has a reserve of its own (section Limits and budgets).
            self.counters.review_reserve_at_limit = false;
        }
        self.state = state;
    }

    cycle_fields!();

    fn clear_merge_gate(&mut self) {
        self.merge_gate_opened = false;
        self.merge_gate_passed = false;
        self.merge_gate_waived = false;
    }

    fn recorded_head(&self) -> Option<Head> {
        IssueView::recorded_head(self)
    }

    fn no_checks(&self) -> Conclusions {
        vec![None; self.checks.len()]
    }

    fn move_head(&mut self, head: Head) {
        match self.pull_request.as_mut() {
            Some(pr) => {
                pr.head = head;
                pr.heads.insert(head);
            }
            None => self.pull_request = Some(PullRequestView::opened_at(head)),
        }
    }
}

impl IssueView {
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
}

#[cfg(test)]
mod tests {
    use super::Cycle;
    use crate::state::model::{Issue, MergeGate};
    use crate::state::view::IssueView;
    use wayloop_schemas::IssueStep;
    use wayloop_schemas::state::IssueState;

    const MERGE: IssueState = IssueState::Step(IssueStep::Merge);

    /// Every state but `merge` that an issue at `merge` can leave for.
    const OUT_OF_MERGE: [IssueState; 4] = [
        IssueState::Step(IssueStep::Build),
        IssueState::Step(IssueStep::Verify),
        IssueState::Step(IssueStep::PullRequest),
        IssueState::Done,
    ];

    #[test]
    fn leaving_merge_clears_the_merge_gate_of_the_state() {
        // One rule for every way out of `merge` (Q8 (a) of #515, decided by the orchestrator on
        // 2026-12-24): a gate passed for one head and one run no longer holds once the issue
        // leaves `merge`, a waived gate included, which no `gate_withdrawn` names.
        for to in OUT_OF_MERGE {
            let mut issue = Issue::default();
            issue.enter(MERGE);
            issue.merge_gate = MergeGate::Waived;
            issue.enter(to);
            assert_eq!(issue.merge_gate, MergeGate::None, "{to:?}");
        }
        // Staying at `merge` keeps it, as I25 keeps a waived gate.
        let mut issue = Issue::default();
        issue.enter(MERGE);
        issue.merge_gate = MergeGate::Waived;
        issue.enter(MERGE);
        assert_eq!(issue.merge_gate, MergeGate::Waived);
    }

    #[test]
    fn leaving_merge_clears_the_merge_gate_of_the_view() {
        // The same rule on the view of the model of the explorer, through the same function.
        for to in OUT_OF_MERGE {
            let mut view = IssueView {
                state: MERGE,
                merge_gate_opened: true,
                ..IssueView::default()
            };
            view.enter(to);
            assert!(!view.merge_gate_opened, "{to:?}");
            let mut view = IssueView {
                state: MERGE,
                merge_gate_passed: true,
                merge_gate_waived: true,
                ..IssueView::default()
            };
            view.enter(to);
            assert!(!view.merge_gate_passed && !view.merge_gate_waived, "{to:?}");
        }
        let mut view = IssueView {
            state: MERGE,
            merge_gate_passed: true,
            merge_gate_waived: true,
            ..IssueView::default()
        };
        view.enter(MERGE);
        assert!(view.merge_gate_passed && view.merge_gate_waived);
    }
}
