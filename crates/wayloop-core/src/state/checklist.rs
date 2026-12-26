//! The data of section Checklists of SPEC-0002 that the table of the issue cycle reads, held
//! once (#376; the map of the cycle phases, #393, decided by the maintainer on 2026-11-30):
//!
//! - [`CYCLE_PHASES`], the table Cycle phases: the issue states of each phase, the rows at which
//!   the issue leaves it, and who checks its items;
//! - [`confirmation`], the column Confirmed by of the table Evidence kinds. The evidence given
//!   when an item is checked, the column Evidence of that table, is
//!   [`EvidenceForm::of`](wayloop_schemas::event::checklist::EvidenceForm::of), a contract of
//!   `wayloop-schemas`, not repeated here;
//! - the predicates of the rules R68 to R72 and R87 on the views of an issue and of a result
//!   (task T15), which the guards and selectors of the checklist call.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::checklist::ConfirmationSource;
use wayloop_schemas::state::{CyclePhase, EvidenceKind, IssueState};

use super::transitions::TransitionId;
use std::collections::BTreeSet;

use super::view::{
    Agent, Answer, ChecklistPart, Declared, InputView, IssueView, ItemState, ItemView,
};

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

/// The row of the table Cycle phases that spans `state`.
#[must_use]
pub fn phase_row(state: IssueState) -> Option<&'static PhaseRow> {
    CYCLE_PHASES.iter().find(|row| row.states.contains(&state))
}

/// The cycle phase of `step` (R68).
#[must_use]
pub fn phase_of(step: IssueStep) -> Option<CyclePhase> {
    phase_row(IssueState::Step(step)).map(|row| row.phase)
}

/// Whether the result of `step` checks the items of `phase` (table Cycle phases, column Items
/// checked by).
pub(crate) fn checks_phase(step: IssueStep, phase: CyclePhase) -> bool {
    CYCLE_PHASES.iter().any(|row| {
        row.phase == phase
            && match row.checked_by {
                CheckedBy::Results(steps) => steps.contains(&step),
                CheckedBy::Engine => false,
            }
    })
}

/// Whether the result of `step` may declare an item of `phase` (section Checklists, Sources of
/// the items): its own phase, and for `checklist` also `development`; the agents of `review`
/// declare none.
pub(crate) fn declares(step: IssueStep, phase: CyclePhase) -> bool {
    checks_phase(step, phase) || (step == IssueStep::Checklist && phase == CyclePhase::Development)
}

/// Whether an item of `phase` is checked in the result that declares it: those of
/// `exploration` and `analysis_and_planning`, which no later step of the phase would check.
const fn checked_when_declared(phase: CyclePhase) -> bool {
    matches!(
        phase,
        CyclePhase::Exploration | CyclePhase::AnalysisAndPlanning
    )
}

/// Why section Checklists does not admit a declared item (R68, R92), in the order of the rules:
/// the reason of its `checklist_item_invalid` follows from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclaredDefect {
    /// Of a phase its step does not declare (`enum`).
    Phase,
    /// Of `exploration` or `analysis_and_planning`, declared without its check (`missing`).
    Unchecked,
    /// Checked in the result, of a phase whose items the step does not check (`conflict`).
    CheckedOutOfPhase,
    /// A target, or a unit of `covers`, that the task or the policy does not admit
    /// (`requires`).
    Target,
}

/// The first rule of section Checklists that the item `item`, declared by a result of `step`,
/// breaks; none when it is admitted. The one reading of a declared item, which the guard of R68
/// and the errors of its rejection share.
#[must_use]
pub fn declared_defect(step: IssueStep, item: &Declared) -> Option<DeclaredDefect> {
    if !declares(step, item.phase) {
        Some(DeclaredDefect::Phase)
    } else if !item.checked && checked_when_declared(item.phase) {
        Some(DeclaredDefect::Unchecked)
    } else if item.checked && !checks_phase(step, item.phase) {
        Some(DeclaredDefect::CheckedOutOfPhase)
    } else if !item.target_admitted {
        Some(DeclaredDefect::Target)
    } else {
        None
    }
}

/// Whether section Checklists lets a result of `step` give `answer` to the item at `at`: a
/// checked item is open and of a phase whose items the step checks; a confirmed item is due at
/// the dispatch of `review` (`items_due`); a refutation is admitted by [`refutations_admitted`]
/// (R71), the guard of I52, the one row that takes a result that refutes. The one reading of an
/// answer, which the guard of R68 and the errors of its rejection share.
#[must_use]
pub fn answer_admitted(
    items: &[ItemView],
    items_due: &BTreeSet<usize>,
    step: IssueStep,
    at: usize,
    answer: Answer,
) -> bool {
    let Some(item) = items.get(at) else {
        return false;
    };
    match answer {
        Answer::Check => item.state == ItemState::Open && checks_phase(step, item.phase),
        Answer::Confirm => step == IssueStep::Review && items_due.contains(&at),
        Answer::Refute => true,
    }
}

/// R68, R69, R70, R92: every item the result declares, checks or confirms is one that section
/// Checklists admits ([`declared_defect`], [`answer_admitted`]), and no entry has a form that
/// the rules refuse (`malformed`).
#[must_use]
pub fn items_admitted(issue: &IssueView, input: &InputView) -> bool {
    let part = &input.checklist;
    let Some(step) = input.step else {
        return part.declared.is_empty() && part.answers.is_empty() && !part.malformed;
    };
    !part.malformed
        && part
            .declared
            .iter()
            .all(|item| declared_defect(step, item).is_none())
        && part
            .answers
            .iter()
            .all(|(at, answer)| answer_admitted(&issue.items, &issue.items_due, step, *at, *answer))
}

/// The positions of the items of `items_due` that a result of `step` with the checklist part
/// `part` answers neither `confirmed` nor `refuted`, in order (R70); none for a step other than
/// `review`, which has no item due. The answers are read once into a set, so the scan is linear
/// in the answers and the items due; the guard and the error of
/// `checklist_confirmation_missing` read this one list.
pub fn unanswered_due<'a>(
    items_due: &'a BTreeSet<usize>,
    step: Option<IssueStep>,
    part: &ChecklistPart,
) -> impl Iterator<Item = usize> + 'a {
    let review = step == Some(IssueStep::Review);
    let answered: BTreeSet<usize> = part
        .answers
        .iter()
        .filter(|(_, answer)| review && matches!(answer, Answer::Confirm | Answer::Refute))
        .map(|(at, _)| *at)
        .collect();
    items_due
        .iter()
        .copied()
        .filter(move |at| review && !answered.contains(at))
}

/// The positions of the items of the cycle phase of `step` that a result with the checklist part
/// `part` leaves unchecked (R69): the open items of `items` that it does not check, in order,
/// then its declared items without their check, at the positions they would take after `items`;
/// none for a step without a cycle phase. The checks are read once into a set, so the scan is
/// linear in the answers, the items and the declared items; the guard and the error of
/// `checklist_items_unchecked` read this one list.
pub fn unchecked_items<'a>(
    items: &'a [ItemView],
    step: Option<IssueStep>,
    part: &'a ChecklistPart,
) -> impl Iterator<Item = usize> + 'a {
    let phase = step.and_then(phase_of);
    let checked: BTreeSet<usize> = part
        .answers
        .iter()
        .filter(|(_, answer)| phase.is_some() && *answer == Answer::Check)
        .map(|(at, _)| *at)
        .collect();
    let open = items
        .iter()
        .enumerate()
        .filter(move |(at, item)| {
            Some(item.phase) == phase && item.state == ItemState::Open && !checked.contains(at)
        })
        .map(|(at, _)| at);
    let declared = part
        .declared
        .iter()
        .enumerate()
        .filter(move |(_, d)| Some(d.phase) == phase && !d.checked)
        .map(|(j, _)| items.len().saturating_add(j));
    open.chain(declared)
}

/// R70: a result of a dispatch of `review` answers every item of `items_due` with `confirmed`
/// or `refuted`; a result of any other step has no item due.
#[must_use]
pub fn items_due_answered(issue: &IssueView, input: &InputView) -> bool {
    unanswered_due(&issue.items_due, input.step, &input.checklist)
        .next()
        .is_none()
}

/// R69: after the result, every item of the cycle phase of its step is checked: declared and
/// checked in the result, checked by it, or already checked, confirmed or dropped.
#[must_use]
pub fn phase_items_checked(issue: &IssueView, input: &InputView) -> bool {
    unchecked_items(&issue.items, input.step, &input.checklist)
        .next()
        .is_none()
}

/// R71: each item the result refutes was checked by another agent, and, when it is confirmed,
/// the result is of a dispatch of `review`; an open or dropped item is never refuted.
#[must_use]
pub fn refutations_admitted(issue: &IssueView, input: &InputView) -> bool {
    refuted(&input.checklist)
        .all(|at| refutation_admitted(issue.items.get(at), input.agent, input.step))
}

/// The positions of the items that the checklist part `part` refutes, in the order of its marks:
/// the one reading of a refutation in a result (R71), which the guard, the selectors, the row I52
/// and the conformance read.
pub fn refuted(part: &ChecklistPart) -> impl Iterator<Item = usize> + '_ {
    part.answers
        .iter()
        .filter(|(_, answer)| *answer == Answer::Refute)
        .map(|(at, _)| *at)
}

/// The checklist part `part` without its refutations: the result as the row of its outcome reads
/// it (I52, "the guards of the row of its outcome").
pub fn drop_refutations(part: &mut ChecklistPart) {
    part.answers.retain(|(_, answer)| *answer != Answer::Refute);
}

/// R71: whether a result of `step` by `agent` may refute `item`: checked by another agent, and,
/// when confirmed, refuted by a result of `review`; an open, dropped or undefined item never. The
/// one reading of a refutation, which the guard of I52 and the errors of its rejection share.
#[must_use]
pub fn refutation_admitted(
    item: Option<&ItemView>,
    agent: Option<Agent>,
    step: Option<IssueStep>,
) -> bool {
    item.is_some_and(|item| match item.state {
        ItemState::Checked => item.checked_by != agent,
        ItemState::Confirmed => item.checked_by != agent && step == Some(IssueStep::Review),
        ItemState::Open | ItemState::Dropped => false,
    })
}

/// R71: the result refutes at least one item.
#[must_use]
pub fn refutes_an_item(input: &InputView) -> bool {
    refuted(&input.checklist).next().is_some()
}

/// R71, I52: the step that checked the earliest refuted item of `input`, in the order of the
/// issue states, the step the refutation returns the issue to; none when the result refutes no
/// item that a step checked.
#[must_use]
pub fn refuted_step(issue: &IssueView, input: &InputView) -> Option<IssueStep> {
    refuted(&input.checklist)
        .filter_map(|at| issue.items.get(at).and_then(|item| item.checked_at))
        .min()
}

/// Whether `item` is a derived item of the phase `review` of `kind`: a `requirement` item of I13,
/// a `command` item of I16 and I17 (R70). The one test of a derived item of `review`.
pub(crate) fn is_review_item(item: &ItemView, kind: EvidenceKind) -> bool {
    item.phase == CyclePhase::Review && item.kind == kind
}

/// Whether the item counts for the merge: every item other than the `command` items of the
/// phase `review`, which I16 and I17 confirm themselves.
pub(crate) fn counts_before_merge(item: &ItemView) -> bool {
    !is_review_item(item, EvidenceKind::Command)
}

/// R70, R87: every item of the checklist other than the `command` items of the phase `review`
/// is confirmed or dropped, a dropped item counting as confirmed.
#[must_use]
pub fn confirmed_or_dropped(issue: &IssueView) -> bool {
    issue
        .items
        .iter()
        .filter(|item| counts_before_merge(item))
        .all(|item| matches!(item.state, ItemState::Confirmed | ItemState::Dropped))
}

/// R72: the tier may skip `review` only while every item checked and not yet confirmed is of a
/// kind that `verify` confirms: an item of the kind `requirement` that is checked and not
/// confirmed prevents the skip, since only a verifier of `review` can confirm it.
#[must_use]
pub fn review_skip_allowed(issue: &IssueView) -> bool {
    !issue
        .items
        .iter()
        .any(|item| item.state == ItemState::Checked && item.kind == EvidenceKind::Requirement)
}

/// Whether the derived items of `review` of `kind` are defined: the checklist holds an item of the
/// phase `review` of that kind. The one condition of I13 (`requirement`), I16 and I17
/// (`command`), which define the items of their kind at the first such row only and later check
/// and confirm them again (section Checklists, Later passes; #358, decided by the maintainer on
/// 2026-12-18, once per kind on 2026-12-19).
#[must_use]
pub fn review_items_defined(issue: &IssueView, kind: EvidenceKind) -> bool {
    issue.items.iter().any(|item| is_review_item(item, kind))
}

#[cfg(test)]
mod tests {
    use wayloop_schemas::IssueStep;
    use wayloop_schemas::event::machine::InputName;
    use wayloop_schemas::state::{CyclePhase, EvidenceKind, IssueState};

    use super::{
        confirmed_or_dropped, items_admitted, items_due_answered, phase_items_checked,
        refutations_admitted, review_skip_allowed, unanswered_due, unchecked_items,
    };
    use crate::state::view::{Agent, Answer, Declared, InputView, IssueView, ItemState, ItemView};

    const AUTHOR: Agent = Agent(1);
    const VERIFIER: Agent = Agent(2);

    fn item(phase: CyclePhase, kind: EvidenceKind, state: ItemState) -> ItemView {
        ItemView {
            phase,
            kind,
            state,
            checked_by: (state != ItemState::Open).then_some(AUTHOR),
            checked_at: None,
        }
    }

    fn result(step: IssueStep, agent: Agent) -> InputView {
        let mut input = InputView::new(InputName::StepResult);
        input.step = Some(step);
        input.agent = Some(agent);
        input
    }

    fn declared(phase: CyclePhase, checked: bool) -> Declared {
        Declared {
            phase,
            kind: EvidenceKind::Requirement,
            target_admitted: true,
            checked,
        }
    }

    #[test]
    fn a_result_declares_only_items_of_the_phases_its_step_declares() {
        // R68, section Checklists, Sources of the items.
        let issue = IssueView::default();
        let mut input = result(IssueStep::Checklist, AUTHOR);
        input.checklist.declared = vec![
            declared(CyclePhase::AnalysisAndPlanning, true),
            declared(CyclePhase::Development, false),
        ];
        assert!(items_admitted(&issue, &input));
        input.checklist.declared = vec![declared(CyclePhase::Development, true)];
        assert!(
            !items_admitted(&issue, &input),
            "an item of development checked by the step that only declares it"
        );
        input.checklist.declared = vec![declared(CyclePhase::Review, false)];
        assert!(
            !items_admitted(&issue, &input),
            "a phase the step does not declare"
        );
        input.checklist.declared = vec![declared(CyclePhase::AnalysisAndPlanning, false)];
        assert!(
            !items_admitted(&issue, &input),
            "declared without its check"
        );
        let mut target = declared(CyclePhase::Development, false);
        target.target_admitted = false;
        input.checklist.declared = vec![target];
        assert!(!items_admitted(&issue, &input), "a target not admitted");
        let mut review = result(IssueStep::Review, VERIFIER);
        review.checklist.declared = vec![declared(CyclePhase::Review, false)];
        assert!(
            !items_admitted(&issue, &review),
            "the agents of review declare none"
        );
    }

    #[test]
    fn an_item_is_checked_by_the_step_of_its_phase_and_confirmed_only_when_due() {
        // R69, R70.
        let mut issue = IssueView {
            items: vec![
                item(CyclePhase::Development, EvidenceKind::Test, ItemState::Open),
                item(
                    CyclePhase::Development,
                    EvidenceKind::Requirement,
                    ItemState::Checked,
                ),
            ],
            ..IssueView::default()
        };
        let mut build = result(IssueStep::Build, AUTHOR);
        build.checklist.answers = vec![(0, Answer::Check)];
        assert!(items_admitted(&issue, &build));
        let mut checklist = result(IssueStep::Checklist, AUTHOR);
        checklist.checklist.answers = vec![(0, Answer::Check)];
        assert!(
            !items_admitted(&issue, &checklist),
            "checklist does not check development"
        );
        build.checklist.answers = vec![(1, Answer::Check)];
        assert!(!items_admitted(&issue, &build), "an item already checked");
        build.checklist.answers = vec![(1, Answer::Confirm)];
        assert!(
            !items_admitted(&issue, &build),
            "only a verifier of review confirms"
        );
        let mut review = result(IssueStep::Review, VERIFIER);
        review.checklist.answers = vec![(1, Answer::Confirm)];
        assert!(!items_admitted(&issue, &review), "an item not due");
        issue.state = IssueState::Step(IssueStep::Review);
        issue.items_due.insert(1);
        assert!(items_admitted(&issue, &review));
        assert!(items_due_answered(&issue, &review));
        review.checklist.answers.clear();
        assert!(
            !items_due_answered(&issue, &review),
            "an item due without its answer"
        );
        assert!(
            items_due_answered(&issue, &build),
            "no step but review has items due"
        );
        build.checklist.answers = vec![(7, Answer::Check)];
        assert!(
            !items_admitted(&issue, &build),
            "an item that does not exist"
        );
    }

    #[test]
    fn a_step_leaves_its_phase_only_with_every_item_of_it_checked() {
        // R69.
        let issue = IssueView {
            items: vec![item(
                CyclePhase::Development,
                EvidenceKind::Test,
                ItemState::Open,
            )],
            ..IssueView::default()
        };
        let mut build = result(IssueStep::Build, AUTHOR);
        assert!(!phase_items_checked(&issue, &build));
        build.checklist.answers = vec![(0, Answer::Check)];
        assert!(phase_items_checked(&issue, &build));
        build.checklist.declared = vec![declared(CyclePhase::Development, false)];
        assert!(
            !phase_items_checked(&issue, &build),
            "a declared item left unchecked"
        );
        let checklist = result(IssueStep::Checklist, AUTHOR);
        assert!(phase_items_checked(&issue, &checklist), "another phase");
    }

    #[test]
    fn a_refutation_comes_from_another_agent_and_of_a_confirmed_item_from_review() {
        // R71.
        let issue = IssueView {
            items: vec![
                item(
                    CyclePhase::Development,
                    EvidenceKind::Test,
                    ItemState::Checked,
                ),
                item(
                    CyclePhase::Development,
                    EvidenceKind::Test,
                    ItemState::Confirmed,
                ),
                item(CyclePhase::Development, EvidenceKind::Test, ItemState::Open),
                item(
                    CyclePhase::Development,
                    EvidenceKind::Test,
                    ItemState::Dropped,
                ),
            ],
            ..IssueView::default()
        };
        let refute = |step, agent, at| {
            let mut input = result(step, agent);
            input.checklist.answers = vec![(at, Answer::Refute)];
            refutations_admitted(&issue, &input)
        };
        assert!(refute(IssueStep::Build, VERIFIER, 0));
        assert!(
            !refute(IssueStep::Build, AUTHOR, 0),
            "the agent that checked it"
        );
        assert!(
            !refute(IssueStep::Build, VERIFIER, 1),
            "confirmed, outside review"
        );
        assert!(refute(IssueStep::Review, VERIFIER, 1));
        assert!(!refute(IssueStep::Review, VERIFIER, 2), "an open item");
        assert!(!refute(IssueStep::Review, VERIFIER, 3), "a dropped item");
    }

    #[test]
    fn the_merge_waits_for_every_item_but_the_commands_of_review_and_a_dropped_one_counts() {
        // R70, R87, R72.
        let mut issue = IssueView {
            items: vec![
                item(CyclePhase::Review, EvidenceKind::Command, ItemState::Open),
                item(
                    CyclePhase::Development,
                    EvidenceKind::Command,
                    ItemState::Dropped,
                ),
                item(
                    CyclePhase::Development,
                    EvidenceKind::Test,
                    ItemState::Confirmed,
                ),
            ],
            ..IssueView::default()
        };
        assert!(confirmed_or_dropped(&issue));
        assert!(review_skip_allowed(&issue));
        issue.items.push(item(
            CyclePhase::Development,
            EvidenceKind::File,
            ItemState::Checked,
        ));
        assert!(!confirmed_or_dropped(&issue));
        assert!(review_skip_allowed(&issue), "verify confirms a file item");
        issue.items.push(item(
            CyclePhase::AnalysisAndPlanning,
            EvidenceKind::Requirement,
            ItemState::Checked,
        ));
        assert!(
            !review_skip_allowed(&issue),
            "only review confirms a requirement"
        );
    }

    #[test]
    fn the_missing_items_of_many_are_listed_once_in_order() {
        // R69, R70: the guard and the error read one list, built from one set of the answers;
        // with many items each is listed once, in the order of the checklist.
        const MANY: usize = 4_096;
        let open = item(CyclePhase::Development, EvidenceKind::Test, ItemState::Open);
        let issue = IssueView {
            items: vec![open; MANY],
            items_due: (0..MANY).collect(),
            ..IssueView::default()
        };
        let mut build = result(IssueStep::Build, AUTHOR);
        build.checklist.answers = (0..MANY).step_by(2).map(|at| (at, Answer::Check)).collect();
        build.checklist.declared = vec![
            declared(CyclePhase::Development, true),
            declared(CyclePhase::Development, false),
        ];
        let left: Vec<usize> =
            unchecked_items(&issue.items, build.step, &build.checklist).collect();
        let expected: Vec<usize> = (1..MANY).step_by(2).chain([MANY + 1]).collect();
        assert_eq!(left, expected);
        assert!(!phase_items_checked(&issue, &build));
        let mut review = result(IssueStep::Review, VERIFIER);
        review.checklist.answers = (0..MANY)
            .filter(|at| at % 3 != 0)
            .map(|at| {
                (
                    at,
                    if at % 2 == 0 {
                        Answer::Confirm
                    } else {
                        Answer::Refute
                    },
                )
            })
            .collect();
        let due: Vec<usize> =
            unanswered_due(&issue.items_due, review.step, &review.checklist).collect();
        assert_eq!(due, (0..MANY).step_by(3).collect::<Vec<_>>());
        assert!(!items_due_answered(&issue, &review));
        assert_eq!(
            unanswered_due(&issue.items_due, build.step, &build.checklist).count(),
            0,
            "no item is due of another step"
        );
    }
}
