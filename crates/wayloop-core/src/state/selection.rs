//! The selection of the row of an input and the evaluation of its guards, on the views of one
//! issue and of one input (SPEC-0002 plan, Order inside `decide`, steps 1 to 4; R6, R18, R32,
//! R55; task T15). `decide` (T6a to T7c) calls [`evaluate`] on the projection of the state and of
//! the input, and the explorer of the table (plan rule 10) calls it on the model, so that the
//! table is read in one place.
//!
//! The rows of the pair of source state and input kind are selected by their clauses, then the
//! precedence of the column Guard applies: a row evaluated before every other (I0), before the
//! rows it names (`before`), and G6 before the rows whose guards it evaluates. A failure that
//! reaches the limits of R27 takes I12 in place of its row, with the precedence of that row. The
//! guards of the one row selected are evaluated in the two levels of R6, and the class of the
//! input says what a failure becomes.

use wayloop_schemas::event::machine::InputName;

use super::codes;
use super::guards::{GuardId, LEVEL_ONE, RuleId};
use super::selectors::{Select, SelectorId, selects};
use super::transitions::{
    Before, EVALUATED_BY_G6, GuardContext, InputClass, InputKind, ResultInput, Source, TRANSITIONS,
    Transition, TransitionId, row,
};
use super::view::{InputView, IssueView};
use crate::Code;

/// The observations that no row takes and that are ignored with `no_effect` rather than held
/// for reconciliation (R32): a review of a pull request, `changes_requested` outside `merge` and a
/// review at a head not yet in `heads` included, which changes nothing and lets the issue proceed
/// (section Gates and approval states; #358, decided by the maintainer on 2026-12-17).
pub const IGNORED_WITHOUT_A_ROW: &[InputName] = &[InputName::PullRequestReviewSubmitted];

/// What an input becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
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
    /// A command or a result that a row names and that no row selects, or a refused result that
    /// neither I28 nor I29 selects: a defect of the selectors (R55), never an outcome of `decide`.
    /// The explorer of the table shows that no model state gives it; an observation is never
    /// this outcome, since R32 decides every observation that no row takes.
    Unselected,
    /// A trigger that does not arise in this state.
    NotApplicable,
    /// More than one row selected: the selectors of the pair are not exclusive (R55).
    Ambiguous(Vec<TransitionId>),
}

/// A row selected for an input.
#[derive(Debug, Clone, Copy)]
pub struct Selected {
    /// The row.
    pub row: &'static Transition,
    /// For I12, the row of the failure that reached the limits of R27.
    pub failing: Option<&'static Transition>,
}

impl Selected {
    /// The row whose selection this is: the failing row that I12 replaces, or the row itself.
    #[must_use]
    pub fn taken(&self) -> &'static Transition {
        self.failing.unwrap_or(self.row)
    }
}

/// The rows that take the pair `(source, on)`, in the order of the table.
pub fn candidates(source: Source, on: InputKind) -> impl Iterator<Item = &'static Transition> {
    TRANSITIONS
        .iter()
        .filter(move |r| r.from.contains(&source) && r.takes(on))
}

/// The rows the clauses select for `(source, on)`, after the precedence of the table and of G6;
/// I12 replaces a failing row whose only unmet clause is "limits of R27 not reached".
#[must_use]
pub fn select(
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Vec<Selected> {
    let limits = Select::Not(SelectorId::AttemptLimitsReached);
    let i12 = row(TransitionId::I12).filter(|r| r.from.contains(&source));
    let mut chosen: Vec<Selected> = Vec::new();
    for candidate in candidates(source, on) {
        if selects(candidate, source, on, issue, input) {
            chosen.push(Selected {
                row: candidate,
                failing: None,
            });
        } else if let Some(i12) = i12 {
            let at_limits = candidate.selectors.contains(&limits)
                && SelectorId::AttemptLimitsReached.holds(issue, input)
                && candidate
                    .selectors
                    .iter()
                    .filter(|clause| **clause != limits)
                    .all(|clause| clause.holds(source, on, issue, input));
            if at_limits {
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
    let mut preceded: Vec<TransitionId> = Vec::new();
    for s in &chosen {
        if let Before::Rows(rows) = s.row.before {
            preceded.extend_from_slice(rows);
        }
        if s.row.id == TransitionId::G6 {
            preceded.extend_from_slice(EVALUATED_BY_G6);
        }
    }
    chosen.retain(|s| !preceded.contains(&s.taken().id));
    chosen
}

/// The rows of `rows`, the rows of the checks (I12, I16, I17, I20, I54), that the conclusions
/// recorded at the recorded head of `issue` select in `source`, for a row that chains one of them
/// (I15, I22, I26, I44): each with the input kind it is taken as, and the view of the input it
/// reads. The conclusions recorded at the head are read as the run (decided by the maintainer on
/// 2026-12-24), and `same_failure_at_limit` is the limit of R27 on the same check that the
/// failures of that run reach, which the caller reads from the counts it holds (the state for
/// `decide`; the model of the explorer folds it into its dimension of the attempts). Selected as a
/// check run at that head, or as a chained row; each row once. The one selection of the row of the
/// checks, which `decide` and the model step of the explorer call.
#[must_use]
pub fn checks_selection(
    source: Source,
    issue: &IssueView,
    rows: &[TransitionId],
    same_failure_at_limit: bool,
) -> (InputView, Vec<(Selected, InputKind)>) {
    let mut run = InputView::new(InputName::PullRequestChecksCompleted);
    run.head = issue.recorded_head();
    run.set_run(issue.checks.clone());
    run.same_failure_at_limit = same_failure_at_limit;
    let mut found: Vec<(Selected, InputKind)> = Vec::new();
    for on in [
        InputKind::Input(InputName::PullRequestChecksCompleted),
        InputKind::Chained,
    ] {
        for s in select(source, on, issue, &run) {
            if rows.contains(&s.row.id) && !found.iter().any(|(f, _)| f.row.id == s.row.id) {
                found.push((s, on));
            }
        }
    }
    (run, found)
}

/// The row of the outcome of a result that I52 takes: the row the result selects when it
/// refutes nothing, or the failing row that I12 replaces at the limits of R27 (I52, "the guards
/// of the row of its outcome"); none when the result selects no row without its refutations, and
/// [`Outcome::Ambiguous`] when it selects two, a defect of the selectors.
fn outcome_row(
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Result<Option<&'static Transition>, Outcome> {
    let mut without = input.clone();
    super::checklist::drop_refutations(&mut without.checklist);
    match select(source, on, issue, &without).as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.taken())),
        rows @ [_, _, ..] => Err(Outcome::Ambiguous(rows.iter().map(|s| s.row.id).collect())),
    }
}

/// The guards of `selected` that fail, in the order of the column Guard; a defect of the
/// selectors that the row of the outcome of I52 reveals is returned as its outcome.
///
/// # Errors
///
/// [`Outcome::Ambiguous`] when the result that I52 takes selects two rows without its
/// refutations.
pub fn failing_guards(
    selected: Selected,
    source: Source,
    on: InputKind,
    issue: &IssueView,
    input: &InputView,
) -> Result<Vec<GuardId>, Outcome> {
    let outcome = if selected.taken().id == TransitionId::I52 {
        outcome_row(source, on, issue, input)?
    } else {
        None
    };
    let at = GuardContext::of(on, input, selected.failing, outcome);
    Ok(selected.row.failing_guards(&at, issue, input))
}

/// What `input`, taken as `on`, becomes for the machine in `source`.
#[must_use]
pub fn evaluate(source: Source, on: InputKind, issue: &IssueView, input: &InputView) -> Outcome {
    outcome(&select(source, on, issue, input), source, on, issue, input)
}

/// What the input becomes once its rows are selected ([`select`]).
#[must_use]
pub fn outcome(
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
    let failing = match failing_guards(selected, source, on, issue, input) {
        Ok(failing) => failing,
        Err(defect) => return defect,
    };
    let Some(first) = failing.first() else {
        return Outcome::Row(selected.row.id);
    };
    // The codes of the failing guards in their order, each once: two guards of one code (the
    // items of the prefix and R71, I52) give the errors of that code once.
    let codes = || {
        let mut out: Vec<crate::Code> = Vec::new();
        for code in failing.iter().map(|g| g.code()) {
            if !out.contains(&code) {
                out.push(code);
            }
        }
        out
    };
    match on.class() {
        Some(InputClass::Command) => match failing.iter().find(|g| LEVEL_ONE.contains(g)) {
            Some(level_one) => Outcome::Refused(vec![level_one.code()]),
            None => Outcome::Refused(codes()),
        },
        // A result that does not validate against the schema of its step is rejected with
        // `result_schema` alone: its other guards would read content that is not validated, and
        // model output enters the state only after schema validation (R23, B7).
        Some(InputClass::Result) if failing.contains(&GuardId::ResultSchemaValid) => rejected(
            source,
            issue,
            input,
            vec![GuardId::ResultSchemaValid.code()],
        ),
        Some(InputClass::Result) => rejected(source, issue, input, codes()),
        Some(InputClass::Observation) | None => Outcome::Ignored(first.code()),
    }
}

/// A result that its step does not take, or that fails a guard of its row: refused with
/// `dispatch_stale` when it does not cite the open dispatch (R21), otherwise recorded by the row
/// I28 or I29 that its retries select (R18, R23).
fn rejected(source: Source, issue: &IssueView, input: &InputView, codes: Vec<Code>) -> Outcome {
    if !GuardId::DispatchCurrent.holds(issue, input) {
        return Outcome::Refused(vec![GuardId::DispatchCurrent.code()]);
    }
    let refused = InputKind::Refused(ResultInput::of(input.input));
    let rows: Vec<&Transition> = candidates(source, refused)
        .filter(|r| selects(r, source, refused, issue, input))
        .collect();
    match rows.as_slice() {
        [one] => Outcome::Rejected { row: one.id, codes },
        [] => Outcome::Unselected,
        [_, _, ..] => Outcome::Ambiguous(rows.iter().map(|r| r.id).collect()),
    }
}

/// An input that no row selects. A result that cites no open dispatch is stale (R21). A command
/// or a result that a row names in its column Input is a defect of the selectors
/// ([`Outcome::Unselected`]); a trigger that no row selects does not arise. Otherwise: a command
/// is refused with `transition_not_allowed`, or `step_mismatch` when it requests a step other
/// than the current state (R18); a result is of a kind or an outcome its step does not accept,
/// rejected with `result_kind_mismatch` (R18); an observation of a non-terminal issue is held for
/// reconciliation (R32), whether or not a row names it, except those of
/// [`IGNORED_WITHOUT_A_ROW`], and of a terminal issue, which I36 takes when it is inconsistent,
/// ignored with `no_effect`.
fn unmatched(source: Source, on: InputKind, issue: &IssueView, input: &InputView) -> Outcome {
    let class = on.class();
    if class == Some(InputClass::Result) && !GuardId::DispatchCurrent.holds(issue, input) {
        return Outcome::Refused(vec![GuardId::DispatchCurrent.code()]);
    }
    let named = candidates(source, on).any(|r| r.input.contains(&on));
    if named && matches!(class, Some(InputClass::Command | InputClass::Result)) {
        return Outcome::Unselected;
    }
    match class {
        Some(InputClass::Command) => {
            let another_step = on == InputKind::Input(InputName::StepRequested)
                && issue.step().is_some()
                && input.step != issue.step();
            if another_step {
                Outcome::Refused(vec![codes::STEP_MISMATCH])
            } else {
                Outcome::Refused(vec![RuleId::PairAbsent.code()])
            }
        }
        Some(InputClass::Result) => rejected(
            source,
            issue,
            input,
            vec![RuleId::ResultKindMismatch.code()],
        ),
        Some(InputClass::Observation) => match source {
            Source::Issue(state)
                if !state.is_terminal() && !IGNORED_WITHOUT_A_ROW.contains(&input.input) =>
            {
                Outcome::Reconciliation
            }
            Source::Issue(_) | Source::Session(_) | Source::Gate(_) => {
                Outcome::Ignored(RuleId::NoEffect.code())
            }
        },
        None => Outcome::NotApplicable,
    }
}
