//! The table Holds of SPEC-0002 as data (section Holds; task T5): for each reason of a hold,
//! whether a person may remove it with `unblock_requested`, and the effects and the target of its
//! removal, computed from the state at that moment; and the effects of the answer to each
//! question (table Questions). Row I32 removes the holds that its input names ([`removed_by`])
//! and applies them; `decide` and the model of the explorer read this one table, and
//! `tests/process/test_state_table.py` keeps its column "A person may remove it" equal to the
//! specification.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::{HoldReason, IssueState, QuestionCategory};

use super::transitions::{AT_BUILD_OR_LATER, Effect, Target, at};
use super::view::{AnswerOption, HeldQuestion, InputView, IssueView};

/// What the removal of a hold, or the answer to a question, does: its effects, then its target,
/// computed at the removal from the state the issue is in (table Holds). No target leaves the
/// issue where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Removal {
    /// The effects, in order.
    pub effects: &'static [Effect],
    /// The target: the first [`Target::When`] whose clause holds, otherwise the other target;
    /// none for an empty list.
    pub to: &'static [Target],
}

/// No effect and no target.
const NONE: Removal = Removal {
    effects: &[],
    to: &[],
};

/// The step of `build`.
const BUILD: IssueState = at(IssueStep::Build);

/// The target of the answer `retry` and of the removal of `stopped_by_policy`: `build` from
/// `build` or a later state, otherwise the state the issue is in (#359, decided on 2026-12-19).
const RETRY: Removal = Removal {
    effects: &[Effect::AttemptsReset],
    to: &[Target::When(AT_BUILD_OR_LATER, BUILD)],
};

/// A row of the table Holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldRow {
    /// The reason.
    pub reason: HoldReason,
    /// A person may remove it with `unblock_requested` (the column "A person may remove it").
    pub person_may_remove: bool,
    /// The effects and the target of its removal by a person or by the input that names it; for
    /// `question`, those of the answer ([`ANSWERS`]).
    pub removal: Removal,
}

/// The table Holds, in its order.
pub const HOLDS: &[HoldRow] = &[
    HoldRow {
        reason: HoldReason::Question,
        person_may_remove: false,
        removal: NONE,
    },
    HoldRow {
        reason: HoldReason::TurnLimit,
        person_may_remove: false,
        removal: Removal {
            effects: &[Effect::TurnsBelowLimit],
            to: &[],
        },
    },
    HoldRow {
        reason: HoldReason::ExecutorFailure,
        person_may_remove: true,
        removal: Removal {
            effects: &[Effect::RetriesReset],
            to: &[],
        },
    },
    HoldRow {
        reason: HoldReason::PullRequestClosed,
        person_may_remove: true,
        // After an unblock: `build` from `build` or a later state, otherwise the step the issue
        // is at (#48, decided by the orchestrator under the rule of #359 on 2026-12-19),
        // `closed_pull_request` dropped and an open dispatch closed (R75). The reopen (I26) and a
        // new pull request (I15, I39) remove it in their rows.
        removal: Removal {
            effects: &[Effect::ClosedPullRequestDropped, Effect::DispatchCancelled],
            to: RETRY.to,
        },
    },
    HoldRow {
        reason: HoldReason::ReconciliationRequired,
        person_may_remove: true,
        // The approval of the status changes of the code `status_change_unapproved` is recorded
        // by I32 (R79).
        removal: NONE,
    },
    HoldRow {
        reason: HoldReason::StoppedByPerson,
        person_may_remove: true,
        removal: NONE,
    },
    HoldRow {
        reason: HoldReason::StoppedByPolicy,
        person_may_remove: true,
        removal: RETRY,
    },
    HoldRow {
        reason: HoldReason::AwaitingValidBlock,
        person_may_remove: true,
        removal: NONE,
    },
    // Removed by a `plan_observed` or a `policy_set` that corrects the task or the policy, never
    // by a person (#529, decided by the maintainer on 2026-12-26).
    HoldRow {
        reason: HoldReason::BranchTypeOutsidePolicy,
        person_may_remove: false,
        removal: NONE,
    },
];

/// The answer to a question: the question it resolves, the option it chooses (none for any
/// option), and its effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnswerRow {
    /// The question.
    pub question: HeldQuestion,
    /// The option, or none for any option and for an answer in free text.
    pub option: Option<AnswerOption>,
    /// Its effects and its target.
    pub removal: Removal,
}

/// The effects of the answers that change the state (tables Holds and Questions); an answer to
/// any other question removes it and changes nothing else.
pub const ANSWERS: &[AnswerRow] = &[
    AnswerRow {
        question: HeldQuestion::Of(QuestionCategory::RepeatedFailure),
        option: Some(AnswerOption::Retry),
        removal: RETRY,
    },
    AnswerRow {
        question: HeldQuestion::Of(QuestionCategory::RepeatedFailure),
        option: Some(AnswerOption::Stop),
        removal: Removal {
            effects: &[Effect::Hold(HoldReason::StoppedByPerson)],
            to: &[],
        },
    },
    // An attempt under R26, counted and recorded by I32; at the limits of R27, I12 applies in
    // its place with I32 as its failing row.
    AnswerRow {
        question: HeldQuestion::Of(QuestionCategory::LaneOverlap),
        option: Some(AnswerOption::Rebuild),
        removal: Removal {
            effects: &[],
            to: &[Target::Issue(BUILD)],
        },
    },
    AnswerRow {
        question: HeldQuestion::Of(QuestionCategory::LaneOverlap),
        option: Some(AnswerOption::Proceed),
        removal: Removal {
            effects: &[Effect::OverlapsAccepted],
            to: &[],
        },
    },
    AnswerRow {
        question: HeldQuestion::Of(QuestionCategory::LaneOverlap),
        option: Some(AnswerOption::Wait),
        removal: Removal {
            effects: &[Effect::AwaitedLaneSet],
            to: &[],
        },
    },
    // The question of I46: no target; the move of R49 applies at the removal of the last hold.
    AnswerRow {
        question: HeldQuestion::NoCoverageUnit,
        option: None,
        removal: Removal {
            effects: &[Effect::NoUnitAcknowledged],
            to: &[],
        },
    },
];

/// The effects and the target of the removal of a hold of `reason` other than `question`.
#[must_use]
pub fn removal(reason: HoldReason) -> Removal {
    row_of(reason).map_or(NONE, |row| row.removal)
}

/// The row of the table Holds of `reason`.
#[must_use]
pub fn row_of(reason: HoldReason) -> Option<&'static HoldRow> {
    HOLDS.iter().find(|row| row.reason == reason)
}

/// The holds of `issue` that `input` removes as an input of the table Holds (I32): the hold it
/// names, and for an `unblock_requested` that names none, every hold that a person may remove
/// (R31), in the order of the table.
#[must_use]
pub fn removed_by(issue: &IssueView, input: &InputView) -> Vec<HoldReason> {
    let held = |reason: &HoldReason| issue.holds.contains(reason);
    match input.hold {
        Some(reason) if held(&reason) => vec![reason],
        None if input.input == InputName::UnblockRequested => HOLDS
            .iter()
            .filter(|row| row.person_may_remove && held(&row.reason))
            .map(|row| row.reason)
            .collect(),
        Some(_) | None => Vec::new(),
    }
}

/// The question that the answer `input` resolves: the question of I46 for an answer of its
/// category while it is pending, otherwise the question of the category the answer names.
#[must_use]
pub fn answered(issue: &IssueView, input: &InputView) -> Option<HeldQuestion> {
    let category = input.question.map(|q| q.category)?;
    if issue.no_unit_question_pending() && category == QuestionCategory::NeedsValidation {
        Some(HeldQuestion::NoCoverageUnit)
    } else {
        Some(HeldQuestion::Of(category))
    }
}

/// The effects of the answer `option` to `question`: those of its row of [`ANSWERS`], or none.
#[must_use]
pub fn answer(question: HeldQuestion, option: Option<AnswerOption>) -> Removal {
    ANSWERS
        .iter()
        .find(|row| row.question == question && row.option.is_none_or(|o| Some(o) == option))
        .map_or(NONE, |row| row.removal)
}
