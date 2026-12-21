//! What a result carries, as the runtime gives it to `decide` (SPEC-0002 section Input classes,
//! R21, R23; SPEC-0003 R21; task T6b), and the facts of the view of an input that it gives.
//!
//! The schemas of the results of the executor steps belong to SPEC-0008, and the parts of the
//! results that SPEC-0002 has not yet given a form (the checklist part, the rulings, the outcomes
//! of the items of `verify`) come with task T2e (plan, Contract changes). Until then the slice
//! drives the core with the types of this module, which are not contracts: a result is either the
//! failure of its executor, a result that does not validate against the schema of its step (the
//! errors of the schema interpreter, R23, second counter-review B7), or a result whose content
//! this task decides. A result of another content is not representable yet, so no row decides it
//! by a guess.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::ExecutorCallRecorded;
use wayloop_schemas::event::machine::{ExecutorError, InputName};
use wayloop_schemas::event::values::StoredFile;
use wayloop_schemas::value::ToolName;

use super::codes;
use super::decide::Input;
use super::model::Issue;
use super::transitions::{InputKind, ResultOutcome};
use super::view::InputView;
use crate::{Code, Error, ErrorReport, Pointer, Reason};

/// A result of a dispatch (section Input classes, class Result).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carried {
    /// The record of the call of the executor that produced the result, when the executor ran
    /// (R21, R29): recorded first, also for a result that is refused or rejected.
    pub call: Option<ExecutorCallRecorded>,
    /// The output of the executor as stored, or the code of SPEC-0020 that withheld it; absent
    /// for an `executor_failure`, which has no output.
    pub output: Option<Output>,
    /// What the result says.
    pub body: Body,
}

/// The output of an executor as the runtime stored it (SPEC-0003 R21, SPEC-0020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// The stored file.
    Stored(StoredFile),
    /// The code by which the secret check withheld it.
    Withheld(Code),
}

/// The content of a result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// The executor failed or did not answer in time (`executor_failure`, I28, I29).
    Failure(ExecutorError),
    /// The result does not validate against the schema of its step: the errors the schema
    /// interpreter gives in one pass, under the code `result_schema` (R23, B7).
    Invalid(Box<ErrorReport>),
    /// A result of `claim`, outcome `completed`: the branch and the worktree of the checkout
    /// it reports (I5).
    Claim {
        /// The branch it reports.
        branch: ToolName,
        /// The worktree it reports.
        worktree: ToolName,
    },
}

impl Body {
    /// The outcome a `step_result` reports; an invalid result reports none that can be read, and
    /// is taken as `completed`, the outcome its rows check the schema of.
    #[must_use]
    pub const fn outcome(&self) -> ResultOutcome {
        match self {
            Self::Failure(_) | Self::Invalid(_) | Self::Claim { .. } => ResultOutcome::Completed,
        }
    }
}

/// The defect of the form of a result that the runtime built: its name and its content disagree,
/// or a content that is no failure has no stored output (R4). The runtime builds the input, so
/// this is a defect of the runtime, not output of a model, refused as an internal error and never
/// as `result_schema` (#48, decided by the orchestrator on 2026-12-21); none when the form holds.
#[must_use]
pub fn shape_defect(name: InputName, carried: &Carried) -> Option<&'static str> {
    let failure = matches!(carried.body, Body::Failure(_));
    if (name == InputName::ExecutorFailure) != failure {
        Some(
            "The runtime built a result whose content does not match its name: an \
             executor_failure carries a failure, and no other result does.",
        )
    } else if !failure && carried.output.is_none() {
        Some(
            "The runtime built a result other than a failure without its stored output or the \
             code that withheld it.",
        )
    } else {
        None
    }
}

/// Whether a result carries an executor call that its step does not have: a result of `claim`,
/// which is not an executor step (I5). It fails the schema of its step, at `/call` (R23; #48,
/// reading confirmed by the orchestrator on 2026-12-21). An executor failure is decided by I28
/// and I29.
#[must_use]
pub fn call_not_allowed(name: InputName, carried: &Carried, step: Option<IssueStep>) -> bool {
    step == Some(IssueStep::Claim) && name != InputName::ExecutorFailure && carried.call.is_some()
}

/// The error of [`call_not_allowed`]: `result_schema`, reason `conflict`, at `/call`.
#[must_use]
pub fn call_error() -> Error {
    Error::new(
        codes::RESULT_SCHEMA,
        "A result of claim carries no executor call: claim is not an executor step.",
        Pointer::root().join("call"),
        Reason::Conflict,
    )
}

/// The input kind of the table that `input` is (section Issue transitions): a `step_result` by
/// the outcome it reports, any other input by its name.
#[must_use]
pub fn kind_of(input: &Input) -> InputKind {
    match (&input.result, input.name) {
        (Some(result), InputName::StepResult) => InputKind::StepResult(result.body.outcome()),
        _not_a_step_result => InputKind::Input(input.name),
    }
}

/// The facts of a result in the view of its input: the dispatch it cites (R21), the step of that
/// dispatch, whether it validates against the schema of its step (R23), and the names of a
/// result of `claim` (I5). A result that does not validate reports no names, so that it is never
/// taken as the completion of its step.
pub(super) fn project(input: &Input, issue: &Issue, out: &mut InputView) {
    let Some(result) = &input.result else {
        return;
    };
    let dispatch = issue.stage.dispatch();
    out.dispatch_current =
        input.dispatch.is_some() && input.dispatch.as_ref() == dispatch.map(|d| &d.at);
    out.step = dispatch.map(|d| d.step);
    out.schema_valid =
        !matches!(result.body, Body::Invalid(_)) && !call_not_allowed(input.name, result, out.step);
    out.checkout_names_match = match &result.body {
        Body::Claim { branch, worktree } => issue
            .stage
            .checkout()
            .is_some_and(|c| c.branch == *branch && c.worktree == *worktree),
        Body::Failure(_) | Body::Invalid(_) => false,
    };
}
