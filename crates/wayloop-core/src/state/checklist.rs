//! The data of section Checklists of SPEC-0002 that the table of the issue cycle reads, held
//! once (#376; the map of the cycle phases, #393, decided by the maintainer on 2026-11-30):
//!
//! - [`CYCLE_PHASES`], the table Cycle phases: the issue states of each phase, the rows at which
//!   the issue leaves it, and who checks its items;
//! - [`confirmation`], the column Confirmed by of the table Evidence kinds. The evidence given
//!   when an item is checked, the column Evidence of that table, is
//!   [`EvidenceForm::of`](wayloop_schemas::event::checklist::EvidenceForm::of), a contract of
//!   `wayloop-schemas`, not repeated here.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::ConfirmationSource;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, IssueState};

use super::transitions::TransitionId;

/// Who checks the items of a cycle phase (table Cycle phases, column Items checked by).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckedBy {
    /// The results of these steps.
    Results(&'static [IssueStep]),
    /// The engine derives them: the work of `build` for the `requirement` items, confirmed on
    /// the tally of the votes, and the runs of the required checks for the `command` items.
    Engine,
}

/// A row of the table Cycle phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseRow {
    /// The phase.
    pub phase: CyclePhase,
    /// The issue states it spans, in the order of the cycle.
    pub states: &'static [IssueState],
    /// The rows at which the issue leaves it, the last executor step of the phase first.
    pub left_at: &'static [TransitionId],
    /// Who checks its items.
    pub checked_by: CheckedBy,
}

/// The table Cycle phases, in the order of the cycle: each phase a view of the issue states,
/// not a state (R68).
pub const CYCLE_PHASES: [PhaseRow; 4] = [
    PhaseRow {
        phase: CyclePhase::Exploration,
        states: &[IssueState::Step(IssueStep::Reanalysis)],
        left_at: &[TransitionId::I6],
        checked_by: CheckedBy::Results(&[IssueStep::Reanalysis]),
    },
    PhaseRow {
        phase: CyclePhase::AnalysisAndPlanning,
        states: &[
            IssueState::Step(IssueStep::CounterReview),
            IssueState::Step(IssueStep::Checklist),
        ],
        left_at: &[TransitionId::I8],
        checked_by: CheckedBy::Results(&[IssueStep::CounterReview, IssueStep::Checklist]),
    },
    PhaseRow {
        phase: CyclePhase::Development,
        states: &[
            IssueState::Step(IssueStep::Build),
            IssueState::Step(IssueStep::Verify),
        ],
        left_at: &[TransitionId::I9, TransitionId::I10],
        checked_by: CheckedBy::Results(&[IssueStep::Build]),
    },
    PhaseRow {
        phase: CyclePhase::Review,
        states: &[
            IssueState::Step(IssueStep::Review),
            IssueState::Step(IssueStep::PullRequest),
            IssueState::Step(IssueStep::Merge),
        ],
        left_at: &[TransitionId::I18],
        checked_by: CheckedBy::Engine,
    },
];

/// The cycle phase of `state`; none for `open`, `claim`, `done` and `superseded`, which hold no
/// item.
#[must_use]
pub fn phase_of(state: IssueState) -> Option<CyclePhase> {
    CYCLE_PHASES
        .iter()
        .find(|row| row.states.contains(&state))
        .map(|row| row.phase)
}

/// Who confirms an item, and at which rows (table Evidence kinds, column Confirmed by).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Confirmation {
    /// Who confirms it.
    pub source: ConfirmationSource,
    /// The rows that record the confirmation.
    pub at: &'static [TransitionId],
}

/// Who confirms an item of `kind` in `phase` (R70): the engine on a passing verification for
/// `command`, `file` and `test`, and for the phase `review` at `required_checks_green` for
/// `command` and at the tally for `requirement`; a verifier of `review` for a `requirement`
/// item of another phase. A `file` or `test` item of the phase `review` is not declared (section
/// Checklists, Sources of the items): none.
#[must_use]
pub const fn confirmation(kind: EvidenceKind, phase: CyclePhase) -> Option<Confirmation> {
    let in_review = matches!(phase, CyclePhase::Review);
    match (kind, in_review) {
        (EvidenceKind::Command, true) => Some(Confirmation {
            source: ConfirmationSource::Engine,
            at: &[TransitionId::I16, TransitionId::I17],
        }),
        (EvidenceKind::Requirement, true) => Some(Confirmation {
            source: ConfirmationSource::Engine,
            at: &[TransitionId::I13],
        }),
        (EvidenceKind::File | EvidenceKind::Test, true) => None,
        (EvidenceKind::Command | EvidenceKind::File | EvidenceKind::Test, false) => {
            Some(Confirmation {
                source: ConfirmationSource::Engine,
                at: &[TransitionId::I10],
            })
        }
        // The answer of the verifier is one of the checklist events of the result of its
        // dispatch of `review`: the rows of a result at `review` that record them.
        (EvidenceKind::Requirement, false) => Some(Confirmation {
            source: ConfirmationSource::Agent,
            at: &[
                TransitionId::I13,
                TransitionId::I14,
                TransitionId::I27,
                TransitionId::I38,
                TransitionId::I52,
            ],
        }),
    }
}
