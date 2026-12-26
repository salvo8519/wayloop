//! The invariants of SPEC-0002 section Invariants, each written once (R56, AC56; task T5).
//!
//! The invariants of one issue are predicates of its view ([`of_issue`]): the explorer checks
//! them on every model state it reaches (property E2 of plan rule 10), and
//! [`State::check_invariants`] checks them on the projection of every issue of the state, so
//! that one predicate serves both. The invariants that need more than one issue, the sessions or
//! the ledger, and the forms of the state that the view does not keep (the order of `heads`, the
//! counts), are checked on the state.
//!
//! Invariants 1, 2 and 3 hold by construction of the state, as the page on the architecture
//! says: [`Stage`](super::model::Stage) holds a checkout only while the issue is open or at a
//! step before `merge`, a dispatch only at such a step, and the holds are keyed by
//! `(reason, gate)`; `apply` moves an issue only through [`Stage::moved_to`](super::model::Stage::moved_to),
//! which never builds a step at `merge`. A stage built by hand at `merge` with a checkout or a
//! dispatch still breaks invariant 1 or 2, which the predicate of the view reports.

use std::collections::BTreeMap;

use wayloop_schemas::IssueStep;
use wayloop_schemas::state::{HoldReason, IssueState};
use wayloop_schemas::value::{IssueNumber, ToolName};

use super::checklist::confirmed_or_dropped;
use super::model::State;
use super::view::{IssueView, ItemState};

wayloop_schemas::closed_enum! {
    /// An invariant of section Invariants, or a fact of the model that the invariants of one
    /// issue rest on.
    pub enum Invariant {
        /// 1: no checkout and no dispatch at `merge`, `done` or `superseded`.
        NoCheckoutAfterPullRequest = "no_checkout_after_pull_request",
        /// 2: a dispatch only from `claim` to `pull_request`.
        DispatchInAStep = "dispatch_in_a_step",
        /// 4: no hold and no pending gate at `done` or `superseded`.
        NothingHeldAtTheEnd = "nothing_held_at_the_end",
        /// 5: no lane has two issues that occupy it.
        OneIssuePerLane = "one_issue_per_lane",
        /// 6: a checkout names an open session, and no two issues share a worktree.
        CheckoutOfAnOpenSession = "checkout_of_an_open_session",
        /// 7: `attempt` is at least 1.
        AttemptFromOne = "attempt_from_one",
        /// 8: the last event of the state is the event last applied.
        LastEventApplied = "last_event_applied",
        /// 9: `closed_pull_request` only while the hold `pull_request_closed` is held.
        ClosedPullRequestHeld = "closed_pull_request_held",
        /// 10: the recorded head is the last entry of `heads`.
        RecordedHeadLast = "recorded_head_last",
        /// 11: every item confirmed or dropped at `merge`.
        ItemsConfirmedAtMerge = "items_confirmed_at_merge",
        /// 12: a confirmed or checked item was checked by a step, and an open item has no
        /// agent that checked it.
        ItemCheckedBeforeConfirmed = "item_checked_before_confirmed",
        /// The hold `question` is held exactly while a question holds the issue (section
        /// Machines and state, field `holds`).
        QuestionHeld = "question_held",
        /// No item stays refuted after a complete decision: `refuted` holds the items of the
        /// result being applied until its `step_completed` returns the issue (I52), so the
        /// contract of the state leaves it out (#528, contract audit of 2026-12-26).
        NoRefutationPending = "no_refutation_pending",
    }
}

impl Invariant {
    /// The number of the invariant in section Invariants; none for a fact of the model.
    #[must_use]
    pub const fn number(self) -> Option<u8> {
        match self {
            Self::NoCheckoutAfterPullRequest => Some(1),
            Self::DispatchInAStep => Some(2),
            Self::NothingHeldAtTheEnd => Some(4),
            Self::OneIssuePerLane => Some(5),
            Self::CheckoutOfAnOpenSession => Some(6),
            Self::AttemptFromOne => Some(7),
            Self::LastEventApplied => Some(8),
            Self::ClosedPullRequestHeld => Some(9),
            Self::RecordedHeadLast => Some(10),
            Self::ItemsConfirmedAtMerge => Some(11),
            Self::ItemCheckedBeforeConfirmed => Some(12),
            Self::QuestionHeld | Self::NoRefutationPending => None,
        }
    }
}

/// An invariant broken, with the issue that breaks it when it is one issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Broken {
    /// The invariant.
    pub invariant: Invariant,
    /// The issue, when one issue breaks it.
    pub issue: Option<IssueNumber>,
}

/// The invariants of one issue that its view breaks: 1, 2, 4 (the questions held standing for
/// its pending gates), 9, 10 (the recorded head in `heads`), 11 and 12, and the hold `question`
/// held exactly while a question is.
#[must_use]
pub fn of_issue(v: &IssueView) -> Vec<Invariant> {
    let mut out = Vec::new();
    let at = |step| v.state == IssueState::Step(step);
    let terminal = v.state.is_terminal();
    if (at(IssueStep::Merge) || terminal) && (v.checked_out || v.dispatch_open) {
        out.push(Invariant::NoCheckoutAfterPullRequest);
    }
    if v.dispatch_open && !matches!(v.state, IssueState::Step(step) if step != IssueStep::Merge) {
        out.push(Invariant::DispatchInAStep);
    }
    if terminal && (!v.holds.is_empty() || !v.questions.is_empty()) {
        out.push(Invariant::NothingHeldAtTheEnd);
    }
    if v.closed_pull_request.is_some() != v.holds.contains(&HoldReason::PullRequestClosed) {
        out.push(Invariant::ClosedPullRequestHeld);
    }
    if v.pull_request
        .as_ref()
        .is_some_and(|pr| !pr.heads.contains(&pr.head))
    {
        out.push(Invariant::RecordedHeadLast);
    }
    if v.questions.is_empty() == v.holds.contains(&HoldReason::Question) {
        out.push(Invariant::QuestionHeld);
    }
    if at(IssueStep::Merge) && !confirmed_or_dropped(v) {
        out.push(Invariant::ItemsConfirmedAtMerge);
    }
    let unchecked = v.items.iter().any(|item| match item.state {
        ItemState::Open => item.checked_by.is_some(),
        ItemState::Checked | ItemState::Confirmed => item.checked_at.is_none(),
        ItemState::Dropped => false,
    });
    if unchecked {
        out.push(Invariant::ItemCheckedBeforeConfirmed);
    }
    out
}

/// Invariant 6 for one checkout: the session it names is recorded and open; `open` is whether
/// that session is open, none when the checkout names no recorded session. The one test of a
/// checkout's session, which [`State::check_invariants`] reads on the state and the explorer on
/// the two sessions of its model (plan rule 10; task T16b).
pub(crate) const fn names_an_open_session(open: Option<bool>) -> bool {
    matches!(open, Some(true))
}

impl State {
    /// Checks the invariants of section Invariants (R56, AC56), each written once: those of one
    /// issue on its projection ([`of_issue`]), the others on the state.
    ///
    /// # Errors
    ///
    /// Every invariant broken, in the order of the issues, then those of the state.
    pub fn check_invariants(&self) -> Result<(), Vec<Broken>> {
        let mut broken = Vec::new();
        let mut worktrees: BTreeMap<&ToolName, IssueNumber> = BTreeMap::new();
        for (number, issue) in &self.issues {
            let one = |invariant| Broken {
                invariant,
                issue: Some(*number),
            };
            if let Some(view) = self.view(*number) {
                broken.extend(of_issue(&view).into_iter().map(one));
            }
            if issue.state().is_terminal() && self.gate_pending(*number) {
                broken.push(one(Invariant::NothingHeldAtTheEnd));
            }
            if issue.attempt < 1 {
                broken.push(one(Invariant::AttemptFromOne));
            }
            if !issue.refuted.is_empty() {
                broken.push(one(Invariant::NoRefutationPending));
            }
            if issue
                .pull_request
                .as_ref()
                .is_some_and(|pr| pr.heads.as_slice().last() != Some(&pr.head))
            {
                broken.push(one(Invariant::RecordedHeadLast));
            }
            if let Some(checkout) = issue.stage.checkout() {
                let open = checkout
                    .session
                    .as_ref()
                    .and_then(|s| self.sessions.get(s))
                    .map(|s| s.open);
                let shared = worktrees.insert(&checkout.worktree, *number).is_some();
                if !names_an_open_session(open) || shared {
                    broken.push(one(Invariant::CheckoutOfAnOpenSession));
                }
            }
        }
        for lane in &super::view::lanes(self) {
            let occupying = lane
                .issues
                .iter()
                .filter(|n| self.issues.get(n).is_some_and(super::view::occupies_lane))
                .count();
            if occupying > 1 {
                broken.push(Broken {
                    invariant: Invariant::OneIssuePerLane,
                    issue: None,
                });
            }
        }
        let last_applied = match &self.last {
            None => self.segment.is_empty(),
            Some(last) => {
                self.segment.get(&last.hash) == Some(&last.seq)
                    && self.segment.values().all(|seq| *seq <= last.seq)
            }
        };
        if !last_applied {
            broken.push(Broken {
                invariant: Invariant::LastEventApplied,
                issue: None,
            });
        }
        if broken.is_empty() {
            Ok(())
        } else {
            Err(broken)
        }
    }
}
