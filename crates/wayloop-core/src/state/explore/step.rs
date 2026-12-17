//! The model step (plan rule 10, Model; task T15): interprets the transition table on the views
//! of one issue and one input, as `decide` will (plan, Order inside `decide`, steps 1 to 4). It
//! selects the rows of the pair of source state and input kind, applies their precedence, then
//! evaluates the guards of the one row selected in the two levels of R6, and says what the
//! input becomes: a row, a refusal, a recorded rejection, or the case of R32.

use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::state::IssueState;

use super::super::codes;
use super::super::guards::{GuardId, RuleId};
use super::super::selectors::{Select, SelectorId, selects};
use super::super::transitions::{
    Before, GuardContext, InputClass, InputKind, ResultInput, Source, TRANSITIONS, Transition,
    TransitionId, class, row,
};
use super::super::view::{Answer, InputView, IssueView};
use crate::Code;

/// What an input becomes in a model state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The row applies: it is selected and its guards hold.
    Row(TransitionId),
    /// A command refused with these codes, or a stale result refused with `dispatch_stale`
    /// (R6, R18, R21): nothing recorded.
    Refused(Vec<Code>),
    /// A result recorded as `result_rejected` by the row I28 or I29, with these codes (R18,
    /// R23).
    Rejected {
        /// I28 or I29.
        row: TransitionId,
        /// The codes of the rejection, in the order of the column Guard.
        codes: Vec<Code>,
    },
    /// An observation recorded as `input_ignored` with this code (section Input classes).
    Ignored(Code),
    /// An observation that no row of its non-terminal issue takes: held with
    /// `reconciliation_required` (R32).
    Reconciliation,
    /// A trigger that does not arise in this state.
    NotApplicable,
    /// More than one row selected: a defect of the table (R55, AC1).
    Ambiguous(Vec<TransitionId>),
}

/// A row selected for an input, with the failing row whose limits made it I12.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Selected {
    /// The row.
    pub(crate) row: &'static Transition,
    /// For I12, the row of the failure that reached the limits of R27.
    pub(crate) failing: Option<&'static Transition>,
}

/// The rows of the pair whose selectors are G2 to G4 and whose guards G6 evaluates: G6 is the
/// recorded rejection of an approval or an answer that fails them (the row G6, "failing G2 to
/// G4"), so it is taken before them.
pub(crate) const REJECTED_BY_G6: &[TransitionId] =
    &[TransitionId::G2, TransitionId::G3, TransitionId::G4];

/// The guards of level 1 (R6): the state checks of the transition, the first failure of which
/// stops the evaluation.
const LEVEL_ONE: &[GuardId] = &[GuardId::NotTerminal, GuardId::StepIsCurrent];

/// The rows that take the pair `(source, on)`, in the order of the table.
pub(crate) fn candidates(
    source: Source,
    on: InputKind,
) -> impl Iterator<Item = &'static Transition> {
    TRANSITIONS
        .iter()
        .filter(move |r| r.from.contains(&source) && r.takes(on))
}

/// The class of an input kind; none for a trigger that is not an input.
pub(crate) const fn class_of(on: InputKind) -> Option<InputClass> {
    match on {
        InputKind::Input(input) => Some(class(input)),
        InputKind::StepResult(_) | InputKind::Refused(_) => Some(InputClass::Result),
        InputKind::AnyObservation => Some(InputClass::Observation),
        InputKind::LeaseEnded
        | InputKind::ApprovalState
        | InputKind::WithdrawalTrigger
        | InputKind::AttemptEnded
        | InputKind::HoldsInput
        | InputKind::Chained => None,
    }
}

/// The rows the selectors choose for `(source, on)`, after the precedence of the column Guard
/// (`before`) and of G6: I12 replaces a failing row whose only unmet clause is "limits of R27
/// not reached".
pub(crate) fn select(
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Vec<Selected> {
    let limits = Select::Not(SelectorId::AttemptLimitsReached);
    let mut chosen: Vec<Selected> = Vec::new();
    for candidate in candidates(source, on) {
        if selects(candidate, source, on, issue, input) {
            chosen.push(Selected {
                row: candidate,
                failing: None,
            });
        } else if candidate.selectors.contains(&limits)
            && SelectorId::AttemptLimitsReached.holds(issue, input)
            && candidate
                .selectors
                .iter()
                .filter(|clause| **clause != limits)
                .all(|clause| clause.holds(source, on, issue, input))
        {
            if let Some(i12) = row(TransitionId::I12).filter(|r| r.from.contains(&source)) {
                chosen.push(Selected {
                    row: i12,
                    failing: Some(candidate),
                });
            }
        }
    }
    if chosen.iter().any(|s| s.row.before == Before::All) {
        chosen.retain(|s| s.row.before == Before::All);
    }
    let preceded: Vec<TransitionId> = chosen
        .iter()
        .flat_map(|s| match s.row.before {
            Before::Rows(rows) => rows.to_vec(),
            Before::None | Before::All => Vec::new(),
        })
        .chain(
            chosen
                .iter()
                .filter(|s| s.row.id == TransitionId::G6)
                .flat_map(|_| REJECTED_BY_G6.iter().copied()),
        )
        .collect();
    // I12 takes the place of its failing row, and the precedence of that row with it.
    chosen.retain(|s| !preceded.contains(&s.failing.map_or(s.row.id, |f| f.id)));
    chosen
}

/// The row of the outcome of a result that I52 takes: the row the result selects when it
/// refutes nothing, or the failing row that I12 replaces at the limits of R27 (I52, "the guards
/// of the row of its outcome").
fn outcome_row(
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Option<&'static Transition> {
    let mut without = input.clone();
    without
        .checklist
        .answers
        .retain(|(_, answer)| *answer != Answer::Refute);
    match select(source, on, issue, &without).as_slice() {
        [one] => Some(one.failing.unwrap_or(one.row)),
        [] | [_, _, ..] => None,
    }
}

/// The guards of `selected` that fail, in the order of the column Guard.
pub(crate) fn failing_guards(
    selected: Selected,
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Vec<GuardId> {
    let outcome = if selected.failing.unwrap_or(selected.row).id == TransitionId::I52 {
        outcome_row(source, on, issue, input)
    } else {
        None
    };
    let at = GuardContext {
        on,
        gate: input.gate.map(|g| g.kind),
        failing: selected.failing,
        outcome,
    };
    selected
        .row
        .resolved_guards(&at)
        .into_iter()
        .filter(|guard| !guard.holds(issue, input))
        .collect()
}

/// The model step: what `input`, of the kind `on`, becomes for the machine in `source`.
pub(crate) fn decide(
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Outcome {
    outcome(&select(source, on, issue, input), source, on, issue, input)
}

/// What the input becomes once its rows are selected ([`select`]).
pub(crate) fn outcome(
    chosen: &[Selected],
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Outcome {
    match chosen {
        [] => unmatched(source, on, issue, input),
        [one] => guarded(*one, source, on, issue, input),
        [_, _, ..] => Outcome::Ambiguous(chosen.iter().map(|s| s.row.id).collect()),
    }
}

/// The outcome of a row selected for an input: the row when its guards hold; otherwise, by the
/// class of the input, a refusal in the two levels of R6, a rejection under I28 or I29, or an
/// `input_ignored` with the code of the first failing guard.
fn guarded(
    selected: Selected,
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Outcome {
    let failing = failing_guards(selected, source, on, issue, input);
    if failing.is_empty() {
        return Outcome::Row(selected.row.id);
    }
    match class_of(on) {
        Some(InputClass::Command) => {
            if let Some(first) = failing.iter().find(|g| LEVEL_ONE.contains(g)) {
                return Outcome::Refused(vec![first.code()]);
            }
            Outcome::Refused(failing.iter().map(|g| g.code()).collect())
        }
        Some(InputClass::Result) => {
            if failing.contains(&GuardId::DispatchCurrent) {
                return Outcome::Refused(vec![GuardId::DispatchCurrent.code()]);
            }
            rejected(
                source,
                on,
                issue,
                input,
                failing.iter().map(|g| g.code()).collect(),
            )
        }
        Some(InputClass::Observation) | None => failing
            .first()
            .map_or(Outcome::NotApplicable, |g| Outcome::Ignored(g.code())),
    }
}

/// A result that its step does not take, or that fails a guard of its row: recorded by the
/// row I28 or I29 that its retries select (R18, R23).
fn rejected(
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
    codes: Vec<Code>,
) -> Outcome {
    let refused = match on {
        InputKind::Input(InputName::VerificationResult) => {
            InputKind::Refused(ResultInput::VerificationResult)
        }
        InputKind::Input(_)
        | InputKind::StepResult(_)
        | InputKind::Refused(_)
        | InputKind::AnyObservation
        | InputKind::LeaseEnded
        | InputKind::ApprovalState
        | InputKind::WithdrawalTrigger
        | InputKind::AttemptEnded
        | InputKind::HoldsInput
        | InputKind::Chained => InputKind::Refused(ResultInput::StepResult),
    };
    if !input.dispatch_current {
        return Outcome::Refused(vec![GuardId::DispatchCurrent.code()]);
    }
    let rows: Vec<&Transition> = candidates(source, refused)
        .filter(|r| selects(r, source, refused, issue, input))
        .collect();
    match rows.as_slice() {
        [one] => Outcome::Rejected { row: one.id, codes },
        [] => Outcome::Refused(vec![GuardId::DispatchCurrent.code()]),
        [_, _, ..] => Outcome::Ambiguous(rows.iter().map(|r| r.id).collect()),
    }
}

/// An input that no row selects: a command refused with `transition_not_allowed`, or
/// `step_mismatch` when it requests a step other than the current state (R18); a result of a
/// kind or an outcome its step does not accept, rejected with `result_kind_mismatch` (R18); an
/// observation of a non-terminal issue held for reconciliation (R32), and of a terminal one
/// ignored with `no_effect`, since I36 takes every inconsistent one.
fn unmatched(source: Source, on: InputKind, issue: &IssueView, input: &InputView) -> Outcome {
    match class_of(on) {
        Some(InputClass::Command) => {
            let requests_another_step = matches!(source, Source::Issue(IssueState::Step(_)))
                && input.step.is_some()
                && input.step != issue.step();
            if requests_another_step && on == InputKind::Input(InputName::StepRequested) {
                Outcome::Refused(vec![codes::STEP_MISMATCH])
            } else {
                Outcome::Refused(vec![RuleId::PairAbsent.code()])
            }
        }
        Some(InputClass::Result) => rejected(
            source,
            on,
            issue,
            input,
            vec![RuleId::ResultKindMismatch.code()],
        ),
        Some(InputClass::Observation) => match source {
            Source::Issue(state) if state.is_terminal() => {
                Outcome::Ignored(RuleId::NoEffect.code())
            }
            Source::Issue(_) => Outcome::Reconciliation,
            Source::Session(_) | Source::Gate(_) => Outcome::Ignored(RuleId::NoEffect.code()),
        },
        None => Outcome::NotApplicable,
    }
}
