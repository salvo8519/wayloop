//! What a result carries, as the runtime gives it to `decide` (SPEC-0002 section Input classes,
//! R21, R23; SPEC-0003 R21; task T6b), and the facts of the view of an input that it gives.
//!
//! A result is the failure of its executor, a result that does not validate against the schema
//! of its step (the errors of the schema interpreter, R23, second counter-review B7), the result
//! of `claim` (I5), or the result of an executor step other than `verify`: its outcome and its
//! step report, with the objections of `counter_review` (R92 to R95, the contracts of
//! `wayloop-schemas`, read by [`report`](super::report)), and the facts of a `verification_result`
//! (R96, read by [`verification`](super::verification), rows I10 to I12).

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::kinds::ExecutorCallRecorded;
use wayloop_schemas::event::machine::{ExecutorError, InputName};
use wayloop_schemas::event::values::StoredFile;
use wayloop_schemas::result::{Objection, PullRequestResult, StepReport, VerifyResult};
use wayloop_schemas::value::ToolName;

use super::codes;
use super::decide::Input;
use super::model::{Issue, State};
use super::transitions::{InputKind, ResultOutcome, counts_a_turn};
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
    /// A result of an executor step other than `verify`, valid against the schema of its step
    /// (I6 to I9, I27): its outcome, from the frame of the result, and its document.
    Report(Box<Reported>),
    /// A `verification_result`, valid against the schema of `results/verify` (R96; I10 to I12):
    /// facts only, whose outcome the engine decides ([`verification`](super::verification)).
    Verification(Box<VerifyResult>),
    /// A result of `pull_request`, outcome `completed`, valid against the schema of its step: the
    /// pull request and the head of the branch of the issue on the tracker after the step (I44).
    PullRequest(Box<PullRequestResult>),
}

/// The result of an executor step other than `verify` (R92 to R95; #426, decided by the
/// maintainer on 2026-12-21, Q73): the outcome its frame carries, the step report at its root,
/// and for `counter_review` its objections (R24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reported {
    /// The outcome of the `step_result`.
    pub outcome: ResultOutcome,
    /// The step report: context, rulings, checklist part and question.
    pub report: StepReport,
    /// The objections of a result of `counter_review`, each with its ruling; none for the
    /// result of any other step, whose schema has no such member.
    pub objections: Option<Vec<Objection>>,
}

impl Body {
    /// The facts of a `verification_result` valid against its schema; none for any other content.
    #[must_use]
    pub fn verification(&self) -> Option<&VerifyResult> {
        match self {
            Self::Verification(result) => Some(result),
            Self::Failure(_)
            | Self::Invalid(_)
            | Self::Claim { .. }
            | Self::Report(_)
            | Self::PullRequest(_) => None,
        }
    }

    /// The outcome a `step_result` reports; an invalid result reports none that can be read, and
    /// is taken as `completed`, the outcome its rows check the schema of.
    #[must_use]
    pub fn outcome(&self) -> ResultOutcome {
        match self {
            Self::Failure(_)
            | Self::Invalid(_)
            | Self::Claim { .. }
            | Self::Verification(_)
            | Self::PullRequest(_) => ResultOutcome::Completed,
            Self::Report(reported) => reported.outcome,
        }
    }
}

/// The steps whose result is a step report (R92 to R95): the executor steps other than `verify`.
///
/// A deliberate copy of the registry of `wayloop-schemas`, whose contracts of the area `results`
/// name their step by a text and their type by a private constant, so a `const` of steps cannot
/// be derived from them; the test `reported_steps_are_the_registered_step_reports` keeps it equal
/// to the contracts registered with the type of a step report.
pub const REPORTED_STEPS: [IssueStep; 5] = [
    IssueStep::Reanalysis,
    IssueStep::CounterReview,
    IssueStep::Checklist,
    IssueStep::Build,
    IssueStep::Review,
];

/// The defect of the form of a result that the runtime built: its name and its content disagree,
/// or a content that is no failure has no stored output (R4). The runtime builds the input, so
/// this is a defect of the runtime, not output of a model, refused as an internal error and never
/// as `result_schema` (#48, decided by the orchestrator on 2026-12-21); none when the form holds.
#[must_use]
pub fn shape_defect(name: InputName, carried: &Carried) -> Option<&'static str> {
    let failure = matches!(carried.body, Body::Failure(_));
    let verification = matches!(carried.body, Body::Verification(_));
    if (name == InputName::ExecutorFailure) != failure {
        Some(
            "The runtime built a result whose content does not match its name: an \
             executor_failure carries a failure, and no other result does.",
        )
    } else if verification != (name == InputName::VerificationResult)
        && !matches!(carried.body, Body::Invalid(_))
    {
        Some(
            "The runtime built a result whose content does not match its name: a \
             verification_result carries the facts of a verification, and no other result does.",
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

/// The defect of the form of a result that the runtime read against the schema of `step`, the
/// step of the open dispatch it answers: a result of `claim` at another step, a completed step
/// report at a step whose result is not one, or objections given exactly when the step is not
/// `counter_review`. The runtime chose the type by the step, so this is a defect of the runtime,
/// refused as an internal error like [`shape_defect`] (section Input classes; #48, reading
/// confirmed by the orchestrator on 2026-12-22, after the rule of 2026-12-21); a step report with the outcome
/// `question_raised` at a step that takes none is a result of a kind its step does not accept
/// (`result_kind_mismatch`, R18), not a defect.
#[must_use]
pub fn form_defect(step: IssueStep, body: &Body) -> Option<&'static str> {
    match body {
        Body::Claim { .. } if step != IssueStep::Claim => {
            Some("The runtime built a result of claim for a dispatch of another step.")
        }
        Body::PullRequest(_) if step != IssueStep::PullRequest => {
            Some("The runtime built a result of pull_request for a dispatch of another step.")
        }
        Body::Report(reported) if !REPORTED_STEPS.contains(&step) => {
            (reported.outcome == ResultOutcome::Completed).then_some(
                "The runtime built a completed step report for a step whose result is not one.",
            )
        }
        Body::Report(reported)
            if reported.objections.is_some() != (step == IssueStep::CounterReview) =>
        {
            Some(
                "The runtime built a step report whose objections do not match its step: only \
                 the result of counter_review has them.",
            )
        }
        Body::Claim { .. }
        | Body::Report(_)
        | Body::Verification(_)
        | Body::PullRequest(_)
        | Body::Failure(_)
        | Body::Invalid(_) => None,
    }
}

/// The errors of `result_schema` that the frame of a result gives with its document, which the
/// runtime cannot see when it validates the document alone (R23): an executor call carried by a
/// result of an engine step, `claim`, `verify` or `pull_request`, which runs no executor (I5; #48,
/// reading confirmed by the orchestrator on 2026-12-21), at `/call`; and the question of a step report, required with the
/// outcome `question_raised` (`requires`) and refused with any other (`conflict`), at
/// `/question` (R95). None for an executor failure, decided by I28 and I29, and for a valid
/// result.
#[must_use]
pub fn frame_errors(name: InputName, carried: &Carried, step: Option<IssueStep>) -> Vec<Error> {
    let mut out = Vec::new();
    if name == InputName::ExecutorFailure {
        return out;
    }
    // An engine step (`claim`, `verify`, `pull_request`) runs no executor, so its result carries
    // no call (I5; the same rule for every engine step, #48, reading of the orchestrator on
    // 2026-12-22, question (g) of T6b, third part).
    if step.is_some_and(|s| !counts_a_turn(s)) && carried.call.is_some() {
        out.push(Error::new(
            codes::RESULT_SCHEMA,
            "The result of an engine step carries no executor call: the step runs no executor.",
            Pointer::root().join("call"),
            Reason::Conflict,
        ));
    }
    if let Body::Report(reported) = &carried.body {
        let raised = reported.outcome == ResultOutcome::QuestionRaised;
        let given = reported.report.question.is_some();
        if raised != given {
            let (message, reason) = if raised {
                (
                    "A result with the outcome question_raised carries its question.",
                    Reason::Requires,
                )
            } else {
                (
                    "Only a result with the outcome question_raised carries a question.",
                    Reason::Conflict,
                )
            };
            out.push(Error::new(
                codes::RESULT_SCHEMA,
                message,
                Pointer::root().join("question"),
                reason,
            ));
        }
    }
    out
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

/// The facts of a result in the view of its input: the dispatch it cites (R21), the step and the
/// agent of that dispatch, whether it validates against the schema of its step (R23), the names
/// of a result of `claim` (I5), and the facts of a step report (R24, R83, R84, R92 to R95). A
/// result that does not validate reports no names and no report, so that it is never taken as
/// the completion of its step.
pub(super) fn project(
    state: &State,
    input: &Input,
    issue: &Issue,
    (reading, verdict): (
        Option<&super::report::Reading<'_>>,
        Option<&super::verification::Verdict>,
    ),
    out: &mut InputView,
) {
    let Some(result) = &input.result else {
        return;
    };
    let dispatch = issue.stage.dispatch();
    out.dispatch_current =
        input.dispatch.is_some() && input.dispatch.as_ref() == dispatch.map(|d| &d.at);
    out.step = dispatch.map(|d| d.step);
    out.agent = dispatch
        .and_then(|d| d.agent.as_ref())
        .and_then(|a| state.agent_index.get(a).copied());
    out.schema_valid = !matches!(result.body, Body::Invalid(_))
        && frame_errors(input.name, result, out.step).is_empty();
    match &result.body {
        Body::Claim { branch, worktree } => {
            out.checkout_names_match = issue
                .stage
                .checkout()
                .is_some_and(|c| c.branch == *branch && c.worktree == *worktree);
        }
        Body::Report(reported) if out.schema_valid => {
            if let Some(reading) = reading {
                super::report::project(state, input, reading, reported, out);
            }
        }
        Body::Verification(verified) if out.schema_valid => {
            super::verification::project(state, issue, verified, verdict, out);
        }
        Body::PullRequest(result) if out.schema_valid => {
            out.head = Some(issue.head_named(&result.head_sha));
        }
        Body::Report(_)
        | Body::Verification(_)
        | Body::PullRequest(_)
        | Body::Failure(_)
        | Body::Invalid(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use wayloop_schemas::contract::{Area, BUILD_RESULT, CONTRACTS, COUNTER_REVIEW_RESULT};

    use super::REPORTED_STEPS;

    #[test]
    fn reported_steps_are_the_registered_step_reports() {
        // The types of a step report: that of `build`, shared by the other executor steps but
        // `verify`, and that of `counter_review`, which adds the objections (R24, R92 to R95).
        let reports: BTreeSet<&str> = [BUILD_RESULT, COUNTER_REVIEW_RESULT]
            .iter()
            .flat_map(|c| c.files.iter().map(|f| f.registered.name))
            .collect();
        let registered: BTreeSet<&str> = CONTRACTS
            .iter()
            .filter(|c| c.area == Area::Results)
            .filter(|c| c.files.iter().any(|f| reports.contains(f.registered.name)))
            .map(|c| c.name)
            .collect();
        let copied: BTreeSet<&str> = REPORTED_STEPS.iter().map(|s| s.id()).collect();
        assert_eq!(copied, registered);
        assert_eq!(copied.len(), REPORTED_STEPS.len(), "each step once");
    }
}
