//! The decision of an input on the state (SPEC-0002 R1, R3, R4, R6, R18 to R20, R41, R43, R54,
//! R55; plan, Order inside `decide`; task T6a: rows I0 to I4).
//!
//! `decide` reads the table and never encodes a transition of its own (plan rule 1): it checks
//! the class of the input (R4) and its revision (R41), projects the state and the input once to
//! their views, lets the selection of the core ([`select`], [`outcome`]) choose the row or the
//! refusal on the predicates of the table, and builds the events of the column Recorded of the
//! row in order, each finished from the last event and applied before the next is built (R1). An
//! effect of the column To is applied by `apply` from those events; a clause of the table that
//! decides whether a member is written is evaluated by the predicate of the table.
//!
//! The rows of later tasks (T6b to T7c) are not built yet: an input that selects one is refused
//! with a failure of the engine that names the row, never decided by a guess. The step report of
//! a result is read by [`report`](super::report): its facts, its errors and the payloads of its
//! rulings and its checklist events.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use wayloop_schemas::event::checklist::{
    AgentIdentity, ChecklistItemConfirmed, ConfirmationSource,
};
use wayloop_schemas::event::kinds::{
    CheckoutAcquired, CheckoutReleased, ExecutorCallRecorded, RESULT_ERRORS_MAX, RejectedError,
    ReleaseReason, ResultRejected, RulingRecorded,
};
use wayloop_schemas::event::machine::{
    ArtifactStatusChanged, AttemptFailed, ExecutorError, FailureCause, FailureSource, GateOpened,
    GateWithdrawn, HoldRemoved, InputName, IssueBlocked, IssueUnblocked, Question, StepCompleted,
    StepFailed, StepOutcome, StepRetried, StepStarted, WithdrawalReason,
};
use wayloop_schemas::event::values::{Attempts, Lens, Retries, RetryNumber, SortedSet, StoredFile};
use wayloop_schemas::event::{Actor, Cause, Event, EventKind, EventPayload, Payload};
use wayloop_schemas::hash::{DispatchRef, Revision, Sha256};
use wayloop_schemas::state::{
    EvidenceKind, GateKind, HoldReason, IssueState, QuestionCategory, Step,
};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::validate::Status;
use wayloop_schemas::value::{
    ArtifactId, ErrorCount, ExternalId, IssueNumber, PolicyName, SessionId, ToolName,
};
use wayloop_schemas::{CheckoutHolder, DefaultApplied, IssueStep, RESULT_HEAD_MISMATCH};

use super::apply::apply;
use super::codes;
use super::config::{ENGINE_DEFAULT, engine_actor, finished, header, internal};
use super::failure;
use super::guards::{GuardId, LEVEL_ONE};
use super::model::{Issue, State, VerifyLists};
use super::report::{Reading, checklist_events, rejection_errors, rulings};
use super::results::{Body, Carried, Output, form_defect, frame_errors, kind_of, shape_defect};
use super::revision;
use super::selection::{Outcome, failing_guards, outcome, select};
use super::transitions::{
    Asked, CHANGES_REQUESTED, Effect, InputClass, InputKind, Record, ResultInput, ResultOutcome,
    Source, Transition, TransitionId, class, counts_a_turn, effects_flat, row,
};
use super::verification::{self, Verdict};
use super::view::{
    APPROVED, DONE, IssueView, ItemState, SPECIFIED, entry_checklist_missing, view_of,
};
use crate::ledger::encode::Last;
use crate::naming::branch::branch_name;
use crate::{Error, ErrorReport, Pointer, Reason};
use wayloop_schemas::result::VerifyResult;

mod conflicts;
mod merge;
mod reopen;

/// The rows that `decide` builds (tasks T6a, T6b and T7a); the others come with T7b and T7c.
pub const BUILT: &[TransitionId] = &[
    TransitionId::I0,
    TransitionId::I1,
    TransitionId::I2,
    TransitionId::I3,
    TransitionId::I4,
    TransitionId::I5,
    TransitionId::I6,
    TransitionId::I7,
    TransitionId::I8,
    TransitionId::I9,
    TransitionId::I10,
    TransitionId::I11,
    TransitionId::I12,
    TransitionId::I15,
    TransitionId::I16,
    TransitionId::I17,
    TransitionId::I20,
    TransitionId::I21,
    TransitionId::I22,
    TransitionId::I23,
    TransitionId::I25,
    TransitionId::I26,
    TransitionId::I27,
    TransitionId::I28,
    TransitionId::I29,
    TransitionId::I39,
    TransitionId::I41,
    TransitionId::I42,
    TransitionId::I43,
    TransitionId::I44,
    TransitionId::I46,
    TransitionId::I47,
    TransitionId::I48,
    TransitionId::I49,
    TransitionId::I50,
    TransitionId::I51,
    TransitionId::I52,
    TransitionId::I53,
    TransitionId::I54,
    TransitionId::I56,
];

/// Whether `decide` builds the row `id` for an input whose failing row, for I12, is `failing`:
/// the row is in [`BUILT`], and so is the failing row that I12 replaces, whose events up to
/// `attempt_failed` I12 records.
#[must_use]
pub fn is_built(id: TransitionId, failing: Option<&Transition>) -> bool {
    let taken = failing.map_or(id, |f| f.id);
    BUILT.contains(&id) && BUILT.contains(&taken)
}

/// The steps whose `step_started` names a verifier (the contract of `step_started`; R49, R81);
/// the agent of another step is the executor of its dispatch and the holder of its session.
pub const VERIFIED_STEPS: [IssueStep; 2] = [IssueStep::CounterReview, IssueStep::Review];

/// The branch type of a task that has no `branch_type` (section Names of a checkout; Q16, B10).
pub use crate::policy::DEFAULT_BRANCH_TYPE;

/// The type of the branch of `task`: its `branch_type`, or [`DEFAULT_BRANCH_TYPE`] when it
/// names none; the one rule that the derived names, the view (I56) and the default reported
/// read (section Names of a checkout; #529).
pub(crate) fn branch_type_of(task: &wayloop_schemas::event::machine::PlanItem) -> &str {
    task.branch_type
        .as_ref()
        .map_or(DEFAULT_BRANCH_TYPE, PolicyName::as_str)
}

/// What a command asks of an issue: the step requested, its verifier and its lens. The type of
/// the branch of a claim is not asked: it is the `branch_type` of the task in the plan (section
/// Names of a checkout; #529).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// The step a `step_requested` asks for.
    pub step: Option<IssueStep>,
    /// The verifier of the dispatch, `(executor, holder)` (R49, R81).
    pub verifier: Option<AgentIdentity>,
    /// The lens of a dispatch of `review` (R49).
    pub lens: Option<Lens>,
}

/// An input of the engine, as the entry point gives it to `decide` (section Input classes): its
/// name, its subject, its actor and the members of each class, every one optional so that a
/// member its class requires or forbids is refused by R4 rather than unrepresentable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// The input of the table Inputs.
    pub name: InputName,
    /// The issue the input concerns.
    pub issue: Option<IssueNumber>,
    /// Who sent it.
    pub actor: Actor,
    /// The session of the sender.
    pub session: Option<SessionId>,
    /// `meta.input_hash` of a command (SPEC-0004 R11).
    pub input_hash: Option<Sha256>,
    /// The revision a command read.
    pub expected_revision: Option<Revision>,
    /// The dispatch a result answers.
    pub dispatch: Option<DispatchRef>,
    /// The identity of an observed fact.
    pub external_id: Option<ExternalId>,
    /// What a command asks.
    pub request: Request,
    /// What a result carries (section Input classes, class Result).
    pub result: Option<Carried>,
    /// What an observation carries: the payload of the event that records it, read once by the
    /// projection of the input (section Input classes, class Observation; #48, decided by the
    /// orchestrator on 2026-12-23, question (m) of T6b). An observation whose row reads none of
    /// its members, such as one already recorded (I0), may carry none.
    pub payload: Option<EventPayload>,
}

/// The pointer `/<member>` of the input.
fn at(member: &str) -> Pointer {
    Pointer::root().join(member)
}

/// R4: the class of `input` and its cause, or the first error of its members.
fn cause_of(input: &Input) -> Result<Cause, Box<Error>> {
    let refuse = |member: &str, reason: Reason| {
        let error = Error::new(
            codes::INPUT_CLASS,
            format!("The input {} does not fit its class.", input.name.id()),
            at(member),
            reason,
        );
        Box::new(if reason == Reason::Missing {
            error.with_expected([member])
        } else {
            error
        })
    };
    // The member the class requires, as the cause it gives, and the members it forbids.
    let (required, cause, forbidden): (&str, Option<Cause>, Vec<(&str, bool)>) =
        match class(input.name) {
            InputClass::Command => (
                "input_hash",
                input
                    .input_hash
                    .clone()
                    .map(|input_hash| Cause::Command { input_hash }),
                vec![
                    ("dispatch", input.dispatch.is_some()),
                    ("external_id", input.external_id.is_some()),
                    ("result", input.result.is_some()),
                    ("payload", input.payload.is_some()),
                ],
            ),
            InputClass::Result => (
                "dispatch",
                input
                    .dispatch
                    .clone()
                    .map(|dispatch| Cause::Result { dispatch }),
                vec![
                    ("input_hash", input.input_hash.is_some()),
                    ("expected_revision", input.expected_revision.is_some()),
                    ("external_id", input.external_id.is_some()),
                    ("payload", input.payload.is_some()),
                ],
            ),
            InputClass::Observation => (
                "external_id",
                input
                    .external_id
                    .clone()
                    .map(|external_id| Cause::Observation { external_id }),
                vec![
                    ("input_hash", input.input_hash.is_some()),
                    ("expected_revision", input.expected_revision.is_some()),
                    ("dispatch", input.dispatch.is_some()),
                    ("result", input.result.is_some()),
                ],
            ),
        };
    let Some(cause) = cause else {
        return Err(refuse(required, Reason::Missing));
    };
    // A result carries its content besides its dispatch, in the form of its name.
    if class(input.name) == InputClass::Result && input.result.is_none() {
        return Err(refuse("result", Reason::Missing));
    }
    match forbidden.iter().find(|(_, given)| *given) {
        Some((member, _)) => Err(refuse(member, Reason::UnknownField)),
        None => Ok(cause),
    }
}

/// What `decide` reads once (plan, Order inside `decide`, step 0).
struct Context<'s> {
    state: &'s State,
    input: &'s Input,
    number: IssueNumber,
    issue: &'s Issue,
    view: IssueView,
    input_view: super::view::InputView,
    /// The reading of a step report, built once for its view and its errors.
    reading: Option<Reading<'s>>,
    /// The verdict of a `verification_result` against its dispatch, read once for its view, its
    /// errors and its events (R96).
    verdict: Option<Verdict>,
    /// The failing row that I12 replaces at the limits of R27, when I12 is selected.
    failing: Option<&'static Transition>,
    /// The row that the observation selects without its conflict, when the row taken applies
    /// one (I53), selected once for its events and for the holds it removes.
    selected: Option<&'static Transition>,
    source: Source,
    on: InputKind,
    cause: Cause,
}

/// The issue the state holds for `number`, or an issue it does not know, at `open` and with no
/// task, whose readiness fails (R19).
fn issue_of(state: &State, number: IssueNumber) -> std::borrow::Cow<'_, Issue> {
    state.issues.get(&number).map_or_else(
        || std::borrow::Cow::Owned(Issue::default()),
        std::borrow::Cow::Borrowed,
    )
}

/// What `decide` gives for one input (R1, R21): the events to record, and the refusal of the input
/// when it is refused. A refused input records only what a rule records for it anyway: the cost
/// of a stale result, its `executor_call_recorded` (R21). One entry point, so that the writer
/// appends the cost and reports the refusal of one decision (#48, decided by the maintainer on
/// 2026-12-21). `E` is the form of an event: finished by the core, or a draft that the writer
/// finishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision<E> {
    /// The events to record, in order.
    pub events: Vec<E>,
    /// The refusal of the input; none when it is accepted.
    pub refusal: Option<Box<ErrorReport>>,
    /// The defaults applied on the user's behalf, in order, empty when none: the branch type
    /// `feat` of a first claim of a task without `branch_type` (section Names of a checkout).
    /// The entry point of the command reports them in `meta.defaults_applied`; no event carries
    /// them (#529, decided by the maintainer on 2026-12-26).
    pub defaults_applied: Vec<DefaultApplied>,
}

impl<E> Decision<E> {
    /// An accepted input and its events, with no default applied.
    #[must_use]
    pub const fn accepted(events: Vec<E>) -> Self {
        Self {
            events,
            refusal: None,
            defaults_applied: Vec::new(),
        }
    }

    /// A refused input that records nothing.
    #[must_use]
    pub const fn refused(refusal: Box<ErrorReport>) -> Self {
        Self {
            events: Vec::new(),
            refusal: Some(refusal),
            defaults_applied: Vec::new(),
        }
    }
}

/// The decision of `input` on `state` at `at` (R1): the events to record, finished from the last
/// event of the state and in the order of the column Recorded of the row, and the refusal of a
/// command (R4, R6, R18, R41), of an input that does not fit its class (R4), of a stale result
/// with its cost (R21), or a failure of the engine for an input whose row is not built yet.
#[must_use]
pub fn decide(state: &State, input: &Input, at: &Timestamp) -> Decision<Event<EventPayload>> {
    decided(state, input, at).unwrap_or_else(Decision::refused)
}

/// The row `id` of the table; an internal error when the selection names a row it does not have.
fn row_of(id: TransitionId) -> Result<&'static Transition, Box<ErrorReport>> {
    row(id).ok_or_else(|| internal("A row of the selection is not in the table."))
}

/// [`decide`], with a refusal that records nothing as the error.
fn decided(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Result<Decision<Event<EventPayload>>, Box<ErrorReport>> {
    let cause = cause_of(input).map_err(|e| Box::new(ErrorReport::single(*e)))?;
    if let Some(defect) = input
        .result
        .as_ref()
        .and_then(|r| shape_defect(input.name, r))
    {
        return Err(internal(defect));
    }
    if let Some(error) = revision::stale(
        state,
        input.name,
        input.issue,
        input.session.as_ref(),
        input.expected_revision.as_ref(),
    ) {
        return Err(Box::new(ErrorReport::single(error)));
    }
    let Some(number) = input.issue else {
        return Err(internal(&format!(
            "The input {} names no issue, and only rows of an issue are built.",
            input.name.id()
        )));
    };
    let issue = issue_of(state, number);
    if let Some(defect) = runtime_form(input, &issue) {
        return Err(internal(defect));
    }
    let mut context = context_of(state, input, number, &issue, cause);
    let chosen = select(
        context.source,
        context.on,
        &context.view,
        &context.input_view,
    );
    if let [one] = chosen.as_slice() {
        context.failing = one.failing;
    }
    let found = outcome(
        &chosen,
        context.source,
        context.on,
        &context.view,
        &context.input_view,
    );
    if let Some(waiting) = not_decided_yet(&context, &found) {
        return Err(waiting);
    }
    match found {
        Outcome::Row(id) if is_built(id, context.failing) => {
            let taken = at_the_limits(&mut context, row_of(id)?)?;
            taken_row(&context, taken, at)
        }
        Outcome::Rejected { row: id, codes } if BUILT.contains(&id) => {
            let refused = InputKind::Refused(ResultInput::of(input.name));
            build(&context, row_of(id)?, refused, &codes, at).map(Decision::accepted)
        }
        Outcome::Refused(codes) if class(input.name) == InputClass::Result => {
            let refusal = Box::new(ErrorReport::single(stale_result(&context, &codes)?));
            Ok(Decision {
                events: cost(&context, at)?,
                ..Decision::refused(refusal)
            })
        }
        Outcome::Refused(codes) => {
            let guards = match chosen.as_slice() {
                [one] => failing_guards(
                    *one,
                    context.source,
                    context.on,
                    &context.view,
                    &context.input_view,
                )
                .unwrap_or_default(),
                _ => Vec::new(),
            };
            Err(Box::new(refusal(&context, &guards, &codes)?))
        }
        Outcome::Row(id) | Outcome::Rejected { row: id, .. } => {
            let row = context.failing.map_or(id, |f| f.id);
            Err(internal(&format!(
                "The row {} is decided by a later task of SPEC-0002 and is not built yet.",
                row.id()
            )))
        }
        // Section Input classes: an observation that fails a guard of its row, or that no row
        // changes anything for, records `input_ignored` with that code and nothing else, built
        // once here for every row (final check 5).
        Outcome::Ignored(code) if class(input.name) == InputClass::Observation => {
            let ignored = super::pull_request::ignored(input, &issue, &code)
                .map_err(|text| internal(&text))?;
            let mut sink = Sink::new(&context);
            sink.push(draft(&context, &engine_actor(), at, &ignored))?;
            Ok(Decision::accepted(sink.events))
        }
        Outcome::Reconciliation => Err(reconciliation_awaited(input)),
        other @ (Outcome::Ignored(_)
        | Outcome::Unselected
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_)) => Err(internal(&format!(
            "The outcome {other:?} of the input {} is decided by a later task of SPEC-0002.",
            input.name.id()
        ))),
    }
}

/// The failure of the engine for an observation of a non-terminal issue that no row takes: R32
/// holds the issue for reconciliation, a row of T7b; until then the observation is refused with a
/// message that says so, never decided by a guess.
fn reconciliation_awaited(input: &Input) -> Box<ErrorReport> {
    internal(&format!(
        "The observation {} is taken by no row of its issue: R32 holds the issue for \
         reconciliation, which T7b builds, so it is not decided yet.",
        input.name.id()
    ))
}

/// The guards of a result of `review` that read the votes of its lens (R24, SPEC-0003 R17), whose
/// members SPEC-0008 adds to the result of `review` (Q73): the guards of I13, which its rows I13,
/// I14 and I38 and the completed refutation of I52 at `review` read.
const READ_THE_VOTES: [GuardId; 3] = [
    GuardId::VotePerUnit,
    GuardId::VerdictCommitCurrent,
    GuardId::VerdictTreeClean,
];

/// The failure of the engine for a result rejected by a guard of [`READ_THE_VOTES`]: until
/// SPEC-0008 gives the votes, such a guard cannot be read, so the result is refused as an
/// internal error that names those guards by their codes, never decided by a guess (Q73); none
/// for any other outcome.
fn awaiting_votes(found: &Outcome) -> Option<Box<ErrorReport>> {
    let Outcome::Rejected { codes, .. } = found else {
        return None;
    };
    let waiting: Vec<String> = READ_THE_VOTES
        .iter()
        .map(|guard| guard.code())
        .filter(|code| codes.contains(code))
        .map(|code| code.id().to_owned())
        .collect();
    (!waiting.is_empty()).then(|| {
        internal(&format!(
            "The result of review is judged by the guards {} of its outcome row, which read the \
             votes of its lens that SPEC-0008 adds (Q73); it is not decided before them.",
            waiting.join(", ")
        ))
    })
}

/// The failure of the engine for a `branch_changes_observed` that a row decides on its payload
/// and that is not decided before T7b; none for any other outcome, and for an observation already
/// recorded (I0), which decides nothing and reads no payload. The cases are those of
/// [`changes_awaited`](super::pull_request::changes_awaited), which gives none for any other
/// payload, and the waiver of the question `lane_overlap` (R62, G7), whose resolutions, `rebuild`
/// and `wait` with the release of R88, T7b builds ((z) of T7a; Q6 of #515; #515, decided by the
/// maintainer on 2026-12-28).
fn awaiting_changes(context: &Context<'_>, found: &Outcome) -> Option<Box<ErrorReport>> {
    let Outcome::Row(id) = found else {
        return None;
    };
    if *id == TransitionId::I0 {
        return None;
    }
    let waived = super::selectors::SelectorId::LaneOverlapWaived
        .holds(&context.view, &context.input_view)
        .then_some(
            "The class of the question lane_overlap is waived (R62, G7), and its resolutions, \
             rebuild and wait with the release of R88, are built in T7b ((z) of T7a, #515, \
             decided by the maintainer on 2026-12-28): the observation is not decided before it.",
        );
    super::pull_request::changes_awaited(context.state, context.input)
        .or(waived)
        .map(internal)
}

/// The failure of the engine for an input whose outcome is not decided yet, never decided by a
/// guess: a result judged by the votes of its lens ([`awaiting_votes`]), or the changed paths of
/// a branch that are not decided yet ([`awaiting_changes`]).
fn not_decided_yet(context: &Context<'_>, found: &Outcome) -> Option<Box<ErrorReport>> {
    awaiting_votes(found).or_else(|| awaiting_changes(context, found))
}

/// I12 in place of `taken` when its effects count an attempt at the limits of R27 under a clause
/// of the row (I52 returning to `build`), with `taken` as its failing row: the one rule
/// [`Transition::fails_at_the_limits`], which the model step of the explorer reads as well. A row
/// whose selector is "limits of R27 not reached" (I11) is replaced by the selection itself.
fn at_the_limits(
    context: &mut Context<'_>,
    taken: &'static Transition,
) -> Result<&'static Transition, Box<ErrorReport>> {
    if taken.fails_at_the_limits(
        context.source,
        context.on,
        &context.view,
        &context.input_view,
    ) {
        context.failing = Some(taken);
        return row_of(TransitionId::I12);
    }
    // I53: the row that the observation selects without its conflict, selected once.
    if applies_the_selected_row(taken) {
        context.selected = Some(conflicts::selected_row(context, taken)?);
    }
    Ok(taken)
}

/// The context of `input` on `issue`, the issue `number` of `state`, each view and each reading
/// built once (plan, Order inside `decide`, step 0).
fn context_of<'s>(
    state: &'s State,
    input: &'s Input,
    number: IssueNumber,
    issue: &'s Issue,
    cause: Cause,
) -> Context<'s> {
    let view = view_of(state, number, issue);
    let reading = Reading::of(state, input, issue);
    let verdict = verified(input).and_then(|r| verification::verdict(issue, r));
    let input_view =
        super::view::project_input_with(state, input, issue, reading.as_ref(), verdict.as_ref());
    Context {
        state,
        input,
        number,
        issue,
        reading,
        verdict,
        failing: None,
        selected: None,
        source: Source::Issue(view.state),
        on: kind_of(input),
        view,
        input_view,
        cause,
    }
}

/// The head that the result `input` names: the head a verification verified (I10), or the head
/// of the branch that the result of `pull_request` names (I44); none for another result.
fn named_head(input: &Input) -> Option<&wayloop_schemas::hash::CommitSha> {
    match &input.result.as_ref()?.body {
        Body::Verification(result) => Some(&result.head_sha),
        Body::PullRequest(result) => Some(&result.head_sha),
        Body::Failure(_) | Body::Invalid(_) | Body::Claim { .. } | Body::Report(_) => None,
    }
}

/// The facts of a `verification_result` that `input` carries, valid against its schema.
fn verified(input: &Input) -> Option<&VerifyResult> {
    input.result.as_ref()?.body.verification()
}

/// The defect of the form of an input that the runtime built: a payload of an observation that
/// is not that of the event of its name ([`payload_defect`](super::pull_request::payload_defect)),
/// or a result whose form the step of the open dispatch it answers does not admit
/// ([`form_defect`]); none for a stale result, read against a dispatch the issue no longer holds.
fn runtime_form(input: &Input, issue: &Issue) -> Option<&'static str> {
    if let Some(defect) = super::pull_request::payload_defect(input) {
        return Some(defect);
    }
    let open = issue.stage.dispatch()?;
    let carried = input.result.as_ref()?;
    if input.dispatch.as_ref() == Some(&open.at) {
        form_defect(open.step, &carried.body)
    } else {
        None
    }
}

/// The cost of a stale result (R21): the `executor_call_recorded` it carries, caused by the
/// dispatch it cites; nothing when it carries no call.
fn cost(
    context: &Context<'_>,
    at: &Timestamp,
) -> Result<Vec<Event<EventPayload>>, Box<ErrorReport>> {
    let mut sink = Sink::new(context);
    for draft in carried_call(context, at) {
        sink.push(draft)?;
    }
    Ok(sink.events)
}

/// The draft of the `executor_call_recorded` of the call a result carries, by the engine; none
/// when it carries none: "when carried", an executor that never ran has no call to record (R21,
/// I28, I29). The one rule, which the cost of a stale result and the rows of a result read.
fn carried_call(context: &Context<'_>, at: &Timestamp) -> Vec<serde_json::Map<String, Value>> {
    context
        .input
        .result
        .iter()
        .filter_map(|r| r.call.as_ref())
        .map(|call| draft(context, &engine_actor(), at, call))
        .collect()
}

/// The refusal of a result that cites a dispatch other than the open dispatch of its issue
/// (R21): `dispatch_stale`, with the open dispatch in `expected` when one exists.
fn stale_result(context: &Context<'_>, codes: &[crate::Code]) -> Result<Error, Box<ErrorReport>> {
    if codes != [codes::DISPATCH_STALE] {
        return Err(internal(&format!(
            "A result refused with {codes:?}, which only a command can be."
        )));
    }
    let error = Error::new(
        codes::DISPATCH_STALE,
        "The result cites a dispatch that is not the open dispatch of its issue.",
        at("dispatch"),
        Reason::Stale,
    );
    Ok(match context.issue.stage.dispatch() {
        Some(open) => error.with_expected([open.at.as_str()]),
        None => error,
    })
}

/// The refusal of a command: the failing guards of its row in the two levels of R6, or, with no
/// row selected, the codes of the selection (`transition_not_allowed`, `step_mismatch`, R18).
fn refusal(
    context: &Context<'_>,
    guards: &[GuardId],
    codes: &[crate::Code],
) -> Result<ErrorReport, Box<ErrorReport>> {
    let level_one = guards.iter().find(|g| LEVEL_ONE.contains(g));
    let errors: Vec<Error> = match (level_one, guards.is_empty()) {
        (Some(first), _) => vec![guard_error(context, *first)?],
        (None, false) => guards
            .iter()
            .map(|g| guard_error(context, *g))
            .collect::<Result<_, _>>()?,
        (None, true) => codes.iter().map(|c| code_error(context, c)).collect(),
    };
    ErrorReport::from_errors(errors).ok_or_else(|| internal("A refusal with no code."))
}

/// The error of a code of the selection with no row (R18).
fn code_error(context: &Context<'_>, code: &crate::Code) -> Error {
    if *code == codes::STEP_MISMATCH {
        return Error::new(
            code.clone(),
            "The requested step is not the current state of the issue.",
            at("step"),
            Reason::State,
        )
        .with_expected([context.view.state.id()]);
    }
    let allowed: Vec<&str> = IssueState::ALL
        .iter()
        .filter(|s| allowed(**s, context.on))
        .map(|s| s.id())
        .collect();
    Error::new(
        code.clone(),
        format!(
            "The table allows no {} from the state {}.",
            context.input.name.id(),
            context.view.state.id()
        ),
        at("issue"),
        Reason::State,
    )
    .with_expected(allowed)
}

/// The guards whose error points at the session of the input.
const AT_SESSION: [GuardId; 2] = [GuardId::SessionOpen, GuardId::SenderHoldsCheckout];
/// The guards of the reason `conflict` (section Errors).
const CONFLICT: [GuardId; 4] = [
    GuardId::NoCheckout,
    GuardId::LaneFree,
    GuardId::CounterReviewerIndependent,
    GuardId::ReviewerIndependent,
];
/// The guards of the reason `missing`.
const MISSING: [GuardId; 2] = [GuardId::InOneLane, GuardId::EntryChecklistComplete];
/// The guards of the reason `range`.
const RANGE: [GuardId; 2] = [GuardId::IssueBudgetAvailable, GuardId::StepBudgetAvailable];
/// The guards whose error points at the verifier of the input.
const AT_VERIFIER: [GuardId; 2] = [
    GuardId::CounterReviewerIndependent,
    GuardId::ReviewerIndependent,
];

/// The error of a failing guard, with its pointer, its reason and the members its row of the
/// table Errors gives (section Errors); `state` at `/issue` unless a list above says otherwise.
fn guard_error(context: &Context<'_>, guard: GuardId) -> Result<Error, Box<ErrorReport>> {
    let message = format!(
        "The guard {} of the input {} does not hold.",
        guard.id(),
        context.input.name.id()
    );
    let pointer = if AT_SESSION.contains(&guard) {
        at("session")
    } else if AT_VERIFIER.contains(&guard) {
        at("verifier")
    } else if guard == GuardId::StepIsCurrent {
        at("step")
    } else if guard == GuardId::LensExpected {
        at("lens")
    } else {
        at("issue")
    };
    let reason = if CONFLICT.contains(&guard) {
        Reason::Conflict
    } else if MISSING.contains(&guard) {
        Reason::Missing
    } else if RANGE.contains(&guard) {
        Reason::Range
    } else {
        Reason::State
    };
    if let Some(found) = with_found(context, guard, &message, &pointer, reason)? {
        return Ok(found);
    }
    let error = Error::new(guard.code(), message, pointer, reason);
    let ids = |statuses: &[Status]| statuses.iter().map(|s| s.id()).collect::<Vec<_>>();
    Ok(if guard == GuardId::StepIsCurrent {
        error.with_expected([context.view.state.id()])
    } else if guard == GuardId::TaskApproved || guard == GuardId::PlanApproved {
        error.with_expected(ids(&APPROVED))
    } else if guard == GuardId::SpecificationsApproved {
        error.with_expected(ids(&SPECIFIED))
    } else if guard == GuardId::DependenciesDone {
        error.with_expected(ids(&DONE))
    } else if guard == GuardId::EntryChecklistComplete {
        let missing = task_of(context)
            .map(|task| entry_checklist_missing(context.state, task))
            .unwrap_or_default();
        error.with_expected(missing)
    } else if guard == GuardId::PathsAtVerifiedHead {
        let sha = context
            .view
            .verified_head
            .and_then(|h| context.issue.sha_of(h))
            .ok_or_else(|| internal("head_not_observed with no verified head."))?;
        error.with_expected([sha.as_str()])
    } else if guard == GuardId::LensExpected {
        let next = super::view::expected_lens(context.view.tier, context.issue.lenses_completed);
        error.with_expected(next.map(Lens::id))
    } else if guard == GuardId::CounterReviewerIndependent {
        error.with_pointers([Pointer::root().join(IssueStep::Reanalysis.id())])
    } else {
        error
    })
}

/// The error of a guard whose code carries `found` (section Errors), when the state holds it:
/// the holder of the checkout and the end of the lease of its session, the issue that occupies the
/// lane, the open dispatch.
fn with_found(
    context: &Context<'_>,
    guard: GuardId,
    message: &str,
    pointer: &Pointer,
    reason: Reason,
) -> Result<Option<Error>, Box<ErrorReport>> {
    let p = pointer.clone();
    let missing = |what: &str| internal(&format!("The guard {} failed with {what}.", guard.id()));
    if guard == GuardId::NoCheckout {
        let checkout = context
            .issue
            .stage
            .checkout()
            .ok_or_else(|| missing("no checkout"))?;
        let session = checkout
            .session
            .as_ref()
            .and_then(|s| context.state.sessions.get(s))
            .ok_or_else(|| missing("no session of the checkout"))?;
        let minutes = context
            .state
            .settings
            .as_ref()
            .ok_or_else(|| missing("no recorded limits"))?
            .limits
            .lease_minutes
            .get()
            .get();
        let lease_ends_at = crate::time::plus_minutes(&session.lease_from, minutes)
            .ok_or_else(|| missing("a lease end past the last instant"))?;
        let holder = CheckoutHolder {
            holder: checkout.holder.clone(),
            lease_ends_at,
        };
        return Ok(Some(
            codes::CHECKOUT_HELD.error(message, p, reason, &holder),
        ));
    }
    if guard == GuardId::SenderHoldsCheckout {
        // SPEC-0003 R48: the holder of the checkout of another session; none when the issue is
        // not checked out, which has no holder to name.
        return Ok(context.issue.stage.checkout().map(|checkout| {
            codes::CHECKOUT_NOT_HELD.error(message, p.clone(), reason, &checkout.holder)
        }));
    }
    if guard == GuardId::LaneFree {
        let other = occupant(context).ok_or_else(|| missing("no issue in its lanes"))?;
        return Ok(Some(codes::LANE_BUSY.error(message, p, reason, &other)));
    }
    if guard == GuardId::NoOpenDispatch {
        let open = context
            .issue
            .stage
            .dispatch()
            .ok_or_else(|| missing("no dispatch"))?;
        return Ok(Some(
            codes::DISPATCH_OPEN.error(message, p, reason, &open.at),
        ));
    }
    Ok(None)
}

/// The task of the issue in the plan.
fn task_of<'s>(context: &Context<'s>) -> Option<&'s wayloop_schemas::event::machine::PlanItem> {
    let plan = &context.state.plan;
    plan.tasks
        .get(&context.number)
        .and_then(|id| plan.items.get(id))
}

/// The issue that occupies the lane of the issue or the lane it awaits (R85), for `found` of
/// `lane_busy`.
fn occupant(context: &Context<'_>) -> Option<IssueNumber> {
    let state = context.state;
    let awaited = context.issue.awaited_lane.as_ref();
    super::view::lanes(state)
        .into_iter()
        .filter(|lane| lane.issues.contains(&context.number) || Some(&lane.name) == awaited)
        .flat_map(|lane| lane.issues)
        .find(|other| {
            *other != context.number
                && state
                    .issues
                    .get(other)
                    .is_some_and(super::view::occupies_lane)
        })
}

/// Whether the effects of `taken` hold `wanted`, at its top or under a clause that holds for the
/// input (the one reading of a clause of the column To).
fn effect_holds(context: &Context<'_>, effects: &[Effect], wanted: Effect) -> bool {
    effects.iter().any(|e| {
        if let Effect::If(clause, inner) = e {
            clause.holds(
                context.source,
                context.on,
                &context.view,
                &context.input_view,
            ) && effect_holds(context, inner, wanted)
        } else if let Effect::ForInput(kind, inner) = e {
            *kind == context.on && effect_holds(context, inner, wanted)
        } else {
            *e == wanted
        }
    })
}

/// The events of the column Recorded of `taken`, in order, each finished and applied before the
/// next is built (R1).
fn build(
    context: &Context<'_>,
    taken: &Transition,
    on: InputKind,
    rejection: &[crate::Code],
    at: &Timestamp,
) -> Result<Vec<Event<EventPayload>>, Box<ErrorReport>> {
    let mut sink = Sink::new(context);
    let row = Row {
        taken,
        on,
        rejection,
        chained: false,
    };
    record(context, &row, taken.records, at, &mut sink)?;
    Ok(sink.events)
}

/// The row being built: the transition, the input kind it takes the input as (a refused result
/// is taken as [`InputKind::Refused`] by I28 and I29), and the codes of a rejection.
struct Row<'r> {
    taken: &'r Transition,
    on: InputKind,
    rejection: &'r [crate::Code],
    /// The row is chained by another row: it records its events except its own observed event,
    /// which it did not receive (I15, I22, I26, I44).
    chained: bool,
}

/// The events of a row as they are built: each draft is finished from the last event and applied
/// before the next is built, so that an event can name an earlier one (R1; plan, Order inside
/// `decide`, step 5).
struct Sink {
    /// The state after the events built so far.
    state: State,
    /// The events built so far, in order.
    events: Vec<Event<EventPayload>>,
    /// Whether a row of the checks was chained: the checks are decided once for each input
    /// (I26, after the row of a moved head; #358, decided by the maintainer on 2026-12-18).
    checks_chained: bool,
    /// The holds that the effects of a row chained as the row of a moved head remove (I26), which
    /// the `hold_removed` of the row of the input names (R31).
    removed: Vec<super::model::HoldKey>,
}

impl Sink {
    /// The sink of a decision on the state of `context`, with no event built yet.
    fn new(context: &Context<'_>) -> Self {
        Self {
            state: context.state.clone(),
            events: Vec::new(),
            checks_chained: false,
            removed: Vec::new(),
        }
    }

    /// Finishes `draft` from the last event, applies it and keeps it.
    fn push(&mut self, draft: serde_json::Map<String, Value>) -> Result<(), Box<ErrorReport>> {
        let last = self.state.last.as_ref().map(|l| Last {
            seq: l.seq,
            hash: l.hash.clone(),
        });
        let mut one = finished(vec![draft], last.as_ref())?;
        let Some(event) = one.pop() else {
            return Err(internal("A finished draft gave no event."));
        };
        self.state = apply(std::mem::take(&mut self.state), &event);
        self.events.push(event);
        Ok(())
    }

    /// The gates of the questions that the events so far opened, in order, which the
    /// `issue_blocked` of their holds name.
    fn opened_questions(&self) -> Vec<wayloop_schemas::hash::GateRef> {
        self.events
            .iter()
            .filter(|e| {
                matches!(&e.payload, EventPayload::GateOpened(opened)
                    if opened.kind == wayloop_schemas::state::GateKind::Question)
            })
            .map(|e| wayloop_schemas::hash::GateRef::new(e.hash.clone()))
            .collect()
    }
}

/// The events of `records`, entries of the column Recorded of `taken`, in order: an event, the
/// artifact transitions of R43, and the records under a clause of the table when the clause holds
/// on the views before the row.
fn record(
    context: &Context<'_>,
    row: &Row<'_>,
    records: &[Record],
    at: &Timestamp,
    sink: &mut Sink,
) -> Result<(), Box<ErrorReport>> {
    let taken = row.taken;
    for entry in records {
        // I26: the row of a moved head, the move of R49 and a clause on the state reached.
        if reopen::recorded(context, row, entry, at, sink)? {
            continue;
        }
        if let Record::Event(kind) = entry {
            if row.chained && kind.id() == context.input.name.id() {
                continue;
            }
            for draft in event_of(context, row, kind, at, sink)? {
                sink.push(draft)?;
            }
        } else if *entry == Record::ArtifactTransitions {
            for draft in artifact_transitions(context, taken.id, at) {
                sink.push(draft)?;
            }
        } else if *entry == Record::ChecklistEvents {
            for draft in checklist_drafts(context, at)? {
                sink.push(draft)?;
            }
        } else if let Record::If(clause, inner) = entry {
            if clause.holds(
                context.source,
                context.on,
                &context.view,
                &context.input_view,
            ) {
                record(context, row, inner, at, sink)?;
            }
        } else if let Record::ForInput(kind, inner) = entry {
            if *kind == row.on {
                record(context, row, inner, at, sink)?;
            }
        } else if let Record::FailingRowThrough(kind) = entry {
            // I12: the events of the failing row up to its event of `kind`, that event included.
            let Some(failing) = context.failing else {
                return Err(internal("I12 selected with no failing row."));
            };
            let through = failing
                .records
                .iter()
                .position(|r| *r == Record::Event(kind.clone()))
                .map_or(failing.records.len(), |p| p.saturating_add(1));
            let failing_row = Row {
                taken: failing,
                on: row.on,
                rejection: row.rejection,
                chained: row.chained,
            };
            record(
                context,
                &failing_row,
                failing.records.split_at(through).0,
                at,
                sink,
            )?;
        } else if *entry == Record::ObservedEvent {
            // I39: the observation that the row received (`pull_request_opened`,
            // `pull_request_synchronized` or `pull_request_checks_completed`); a row chained by
            // another row received none.
            if !row.chained {
                sink.push(observed(context, at)?)?;
            }
        } else if let Record::ChecklistEventsOf(of) = entry {
            // I17: the checklist events of I16, under the clauses of I16, which hold here (R78
            // waives the merge gate only with a required check).
            let Some(of) = super::transitions::row(*of) else {
                return Err(internal(
                    "The checklist events of a row the table does not hold.",
                ));
            };
            record(
                context,
                row,
                &merge::checklist_entries(of.records),
                at,
                sink,
            )?;
        } else if let Record::ChainOneOf(rows) = entry {
            if !sink.checks_chained {
                chain_checks(context, rows, at, sink)?;
            }
        } else if *entry == Record::SelectedRow {
            // I53: the events of the row that the observation selects without its conflict,
            // other than its observed event, which I53 recorded.
            let Some(selected) = context.selected else {
                return Err(internal(&format!(
                    "The row {} applies a selected row that was not selected.",
                    taken.id.id()
                )));
            };
            let chained = Row {
                taken: selected,
                on: row.on,
                rejection: row.rejection,
                chained: true,
            };
            record(context, &chained, selected.records, at, sink)?;
        } else if *entry == Record::Chain(TransitionId::I39) && taken.id != TransitionId::I13 {
            // The shared move of I39 that a row chains is the step of `apply` that follows every
            // event of the issue (section The functions of the core), so it records nothing
            // beyond the events of its row: at the close of the dispatch (I44), and when the
            // skip of `review` reaches `pull_request` (I48). After I10 it never applies: it
            // needs `moved_after_verify` after the row, the verified head `h` in `heads` and not
            // the recorded head; I10 sets the verified head to the head `h` its result names and
            // changes neither `heads` nor the recorded head, and its guard
            // `result_head_mismatch` refuses exactly that `h` (`stale_head(h)`: `h` in `heads`,
            // not the recorded head). The conformance compares this with the model on every
            // explored world. I13 stays apart: its row reads the votes of SPEC-0008 (Q73) and
            // is refused below until its task builds it.
        } else {
            return Err(internal(&format!(
                "The record {entry:?} of the row {} is built by a later task.",
                taken.id.id()
            )));
        }
    }
    Ok(())
}

/// The row of `rows`, the rows of the checks (I12, I16, I17, I20, I54), that the checks recorded at
/// the recorded head select in the state after the events of `sink`, chained by the row being
/// built (I15, I22, I44): selected as a check run at that head that reports nothing, or as a
/// chained row, as the model step of the explorer selects it, and recorded without its observed
/// event. Nothing when they select none; an internal failure when they select more than one, a
/// defect of the selectors, or a row not built yet, whose events are never guessed.
fn chain_checks(
    context: &Context<'_>,
    rows: &[TransitionId],
    at: &Timestamp,
    sink: &mut Sink,
) -> Result<(), Box<ErrorReport>> {
    // The state after the events of the row so far, cloned once for the row it chains: the cost
    // grows with the issues and the gates of the state, not with the input, and a row chains at
    // most one row of the checks.
    let state = sink.state.clone();
    let Some(issue) = state.issues.get(&context.number) else {
        return Err(internal(
            "A row of the checks chained for an issue the state does not hold.",
        ));
    };
    let view = view_of(&state, context.number, issue);
    let source = Source::Issue(view.state);
    let recorded = super::pull_request::recorded_run(issue);
    let failing = super::pull_request::read_run(&state, &recorded).failing;
    let at_limit = verification::same_failure_at_limit(&state, issue, &failing);
    let (run, found) = super::selection::checks_selection(source, &view, rows, at_limit);
    let (chosen, on) = match found.as_slice() {
        [] => return Ok(()),
        [one] => *one,
        _two_or_more => {
            return Err(internal(
                "The checks select more than one row of the checks.",
            ));
        }
    };
    sink.checks_chained = true;
    record_chained(
        context,
        Chained {
            state: &state,
            issue,
            view,
            input_view: run,
            chosen,
            on,
            by: "the checks",
        },
        at,
        sink,
    )
}

/// A row chained by the row of the input, as the selection of the core chose it: the state it is
/// decided on (the state after the events so far, or the restored state of I26), its issue, its
/// views, the row and the input kind it takes, and what selected it, for the failure of a row not
/// built yet.
struct Chained<'s> {
    state: &'s State,
    issue: &'s Issue,
    view: IssueView,
    input_view: super::view::InputView,
    chosen: super::selection::Selected,
    on: InputKind,
    by: &'static str,
}

/// The events of the row of `chained`, chained by the row of `context` (I15, I22, I26, I44):
/// recorded without its observed event, on the input of its kind ([`chained_input`]), the holds
/// its effects remove kept in `sink` for the `hold_removed` of the row of the input (R31). An
/// internal failure for a row not built yet, whose events are never guessed. The one form of a
/// chained row, for the row of the checks and for the row of a moved head.
fn record_chained(
    context: &Context<'_>,
    chained: Chained<'_>,
    at: &Timestamp,
    sink: &mut Sink,
) -> Result<(), Box<ErrorReport>> {
    let Chained {
        state,
        issue,
        view,
        input_view,
        chosen,
        on,
        by,
    } = chained;
    if !is_built(chosen.row.id, chosen.failing) {
        return Err(internal(&format!(
            "The row {} that {by} select is decided by a later task of SPEC-0002 and is not \
             built yet.",
            chosen.taken().id.id()
        )));
    }
    // A row of the checks chained as such takes the input kind `chained`, and is decided on a
    // check run at the recorded head (I39, I54).
    let name = if let InputKind::Input(name) = on {
        name
    } else {
        InputName::PullRequestChecksCompleted
    };
    let input = chained_input(context, name);
    let source = Source::Issue(view.state);
    let chained = Context {
        state,
        input: &input,
        number: context.number,
        issue,
        view,
        input_view,
        reading: None,
        verdict: None,
        failing: chosen.failing,
        selected: None,
        source,
        on,
        cause: context.cause.clone(),
    };
    let row = Row {
        taken: chosen.row,
        on,
        rejection: &[],
        chained: true,
    };
    sink.removed
        .extend(removed_by_effects(&chained, chosen.row));
    record(&chained, &row, chosen.row.records, at, sink)
}

/// The input of the name `name` that a row chained by the row of `context` is decided on: the
/// issue, the actor and the session of the input, with no payload, since a chained row records no
/// observed event of its own (I15, I22, I26, I44).
fn chained_input(context: &Context<'_>, name: InputName) -> Input {
    Input {
        name,
        issue: context.input.issue,
        actor: context.input.actor.clone(),
        session: context.input.session.clone(),
        input_hash: None,
        expected_revision: None,
        dispatch: None,
        external_id: None,
        request: Request::default(),
        result: None,
        payload: None,
    }
}

/// The draft of an event of the issue of the input, caused by it.
fn draft<P: Payload + serde::Serialize>(
    context: &Context<'_>,
    actor: &Actor,
    at: &Timestamp,
    payload: &P,
) -> serde_json::Map<String, Value> {
    header(
        P::KIND.id(),
        actor,
        context.input.session.as_ref(),
        Some(context.number),
        Some(&context.cause),
        at,
        &json!(payload),
    )
}

/// The drafts of the event of `kind` that the row `taken` records, after the events of `sink`.
fn event_of(
    context: &Context<'_>,
    row: &Row<'_>,
    kind: &EventKind,
    at: &Timestamp,
    sink: &Sink,
) -> Result<Vec<serde_json::Map<String, Value>>, Box<ErrorReport>> {
    let taken = row.taken;
    let input = context.input;
    // R26: the failure of an attempt, of a result (I11, I52) or of a check run (I20).
    if *kind == AttemptFailed::KIND {
        let failed = attempt_failed(context, row.taken)?;
        return Ok(vec![draft(context, &engine_actor(), at, &failed)]);
    }
    if let Some(drafts) = result_event(context, row, kind, at)? {
        return Ok(drafts);
    }
    if let Some(drafts) = observation_event(context, row, kind, at)? {
        return Ok(drafts);
    }
    if let Some(drafts) = merge::merge_event(context, row, kind, at, sink)? {
        return Ok(drafts);
    }
    if let Some(drafts) = conflicts::conflict_event(context, row, kind, at, sink)? {
        return Ok(drafts);
    }
    if *kind == HoldRemoved::KIND || *kind == IssueUnblocked::KIND {
        return Ok(unblocked(context, row, kind, at, sink));
    }
    if *kind == CheckoutAcquired::KIND {
        let acquired = checkout_acquired(context)?;
        return Ok(vec![draft(context, &input.actor, at, &acquired)]);
    }
    if *kind == CheckoutReleased::KIND {
        let Some(checkout) = context.issue.stage.checkout() else {
            return Err(internal("A release selected with no checkout."));
        };
        // R35: the close of the dispatch of `pull_request` releases the checkout while the
        // issue waits for its checks (I44); the close of the pull request releases it (R36,
        // I25); a hold releases it otherwise (R88, I4).
        let reason = if taken.id == TransitionId::I44 {
            ReleaseReason::AwaitingChecks
        } else if taken.id == TransitionId::I25 {
            ReleaseReason::PullRequestClosed
        } else {
            ReleaseReason::Held
        };
        let released = CheckoutReleased {
            holder: checkout.holder.clone(),
            reason,
            lease_ended_at: None,
        };
        return Ok(vec![draft(context, &engine_actor(), at, &released)]);
    }
    if *kind == StepStarted::KIND {
        let started = step_started(context, taken)?;
        return Ok(vec![draft(context, &input.actor, at, &started)]);
    }
    if *kind == IssueBlocked::KIND {
        return Ok(blocked(context, taken, sink)?
            .iter()
            .map(|blocked| draft(context, &engine_actor(), at, blocked))
            .collect());
    }
    if *kind == GateOpened::KIND {
        let opened = gate_opened(context, taken)?;
        return Ok(vec![draft(context, &engine_actor(), at, &opened)]);
    }
    if *kind == GateWithdrawn::KIND
        && let Some(withdrawn) = gate_withdrawn(context, taken)?
    {
        return Ok(vec![draft(context, &engine_actor(), at, &withdrawn)]);
    }
    Err(internal(&format!(
        "The event {} of the row {} is built by a later task.",
        kind.id(),
        taken.id.id()
    )))
}

/// `issue_blocked` for each hold that the row `taken` enters (R30; one for each hold, (v) of
/// T7a, #515, decided by the maintainer on 2026-12-28), in the order of its effects: a hold
/// `question` once for each question gate that the row opened before it, naming that gate, in
/// their order (one for each lane overlapped, (w)); any other hold once, with no gate.
fn blocked(
    context: &Context<'_>,
    taken: &Transition,
    sink: &Sink,
) -> Result<Vec<IssueBlocked>, Box<ErrorReport>> {
    let entered = entered_holds(context, taken);
    if entered.is_empty() {
        return Err(internal("A row records issue_blocked without a hold."));
    }
    let mut out = Vec::new();
    for reason in entered {
        if reason != HoldReason::Question {
            out.push(IssueBlocked { reason, gate: None });
            continue;
        }
        let gates = sink.opened_questions();
        if gates.is_empty() {
            return Err(internal("A row holds a question it did not open."));
        }
        out.extend(gates.into_iter().map(|gate| IssueBlocked {
            reason,
            gate: Some(gate),
        }));
    }
    Ok(out)
}

/// The reason with which a row withdraws the merge gate of its issue (R16, G5): a failed required
/// check (I20), a new head (I22, I39) or the close of the pull request (I25, R36); none for a row
/// that withdraws another gate, or the merge gate for another reason, which its task builds.
fn merge_withdrawal(id: TransitionId) -> Option<WithdrawalReason> {
    if id == TransitionId::I20 {
        Some(WithdrawalReason::ChecksFailed)
    } else if id == TransitionId::I22 || id == TransitionId::I39 {
        Some(WithdrawalReason::HeadChanged)
    } else if id == TransitionId::I25 {
        Some(WithdrawalReason::PullRequestClosed)
    } else {
        None
    }
}

/// `gate_withdrawn` of the merge gate of the issue by the row `id`, whose clause
/// `merge_gate_to_withdraw` holds: the opened gate, pending or approved, that the state keeps,
/// with the reason of the row ((p) of T7a, decided by the maintainer on 2026-12-23). None for a
/// row of another withdrawal; an internal error when the state keeps no opened merge gate, which
/// the clause excludes.
fn merge_gate_withdrawn(
    context: &Context<'_>,
    id: TransitionId,
) -> Result<Option<GateWithdrawn>, Box<ErrorReport>> {
    let Some(reason) = merge_withdrawal(id) else {
        return Ok(None);
    };
    let Some(gate) = context.issue.merge_gate.opened() else {
        return Err(internal(&format!(
            "The row {} withdraws a merge gate that the state does not keep opened.",
            id.id()
        )));
    };
    Ok(Some(GateWithdrawn {
        gate: gate.clone(),
        reason,
    }))
}

/// `gate_withdrawn` of the row `taken`: of the question of I46, which a move out of `review`
/// withdraws with `review_left` (I43, I48; [`no_unit_gate`]), or of the merge gate
/// ([`merge_gate_withdrawn`]). None for a row of another withdrawal.
fn gate_withdrawn(
    context: &Context<'_>,
    taken: &Transition,
) -> Result<Option<GateWithdrawn>, Box<ErrorReport>> {
    match no_unit_gate(context, taken) {
        Some(gate) => Ok(Some(GateWithdrawn {
            gate: gate.clone(),
            reason: WithdrawalReason::ReviewLeft,
        })),
        None => merge_gate_withdrawn(context, taken.id),
    }
}

/// R31 (#48, decided by the maintainer on 2026-12-19): one `hold_removed` for each hold that the
/// events of the row so far removed, by the row of the input and never by a row it chains, each
/// naming the final state of the input, which its column To reaches; and `issue_unblocked` last,
/// at that state, when the row removed the last hold. Nothing when it removed none. The holds of
/// an issue are few, keyed by reason and gate, so the comparison is bounded by them.
fn unblocked(
    context: &Context<'_>,
    row: &Row<'_>,
    kind: &EventKind,
    at: &Timestamp,
    sink: &Sink,
) -> Vec<serde_json::Map<String, Value>> {
    if row.chained {
        return Vec::new();
    }
    let now = sink.state.issues.get(&context.number).map(|i| &i.holds);
    // A hold that an event of the row removed already, or that its effects remove under a
    // clause that holds, by this `hold_removed` itself.
    let by_effects = removed_holds(context, row, sink);
    let held = |key: &super::model::HoldKey| {
        now.is_some_and(|h| h.contains_key(key)) && !by_effects.contains(key)
    };
    // The state the column To of the row reaches (the source for a target `same`); none for a
    // target that the effects of the row compute (I32, I52, I53) or of another machine, whose
    // final state the rows that build it name, so that the issue is taken where it is.
    // A row that chains the shared move of I39 ends where that step of `apply` left the issue
    // after its events so far, a reopen that chains the row of a moved head ends where that
    // row, the move of R49 and the row of the checks left it (I26), and a row that applies the
    // row its observation selects ends where that row left it: the final state of the input
    // (R31; I26, I48, I53).
    let moved = (chains_a_move(row.taken) || applies_the_selected_row(row.taken))
        .then(|| sink.state.issues.get(&context.number).map(Issue::state))
        .flatten();
    let target = moved
        .or_else(|| {
            row.taken
                .reached(context.source, row.on, &context.view, &context.input_view)
        })
        .unwrap_or(context.view.state);
    if *kind == IssueUnblocked::KIND {
        let none_left = now.is_none_or(std::collections::BTreeMap::is_empty);
        return if none_left && !context.issue.holds.is_empty() {
            vec![draft(
                context,
                &engine_actor(),
                at,
                &IssueUnblocked { resumed_at: target },
            )]
        } else {
            Vec::new()
        };
    }
    context
        .issue
        .holds
        .keys()
        .filter(|key| !held(key))
        .map(|(reason, gate)| {
            let removed = HoldRemoved {
                reason: *reason,
                gate: gate.clone(),
                issue_state: target,
            };
            draft(context, &engine_actor(), at, &removed)
        })
        .collect()
}

/// Whether the row `taken` chains a move that its column To does not name: the shared move of
/// I39 (section The functions of the core), which `apply` applies after its events, or the row of
/// a moved head (I26), which ends where its events leave the issue (the row of the moved head,
/// the move of R49 and the row of the checks).
fn chains_a_move(taken: &Transition) -> bool {
    taken
        .records
        .iter()
        .any(|r| *r == Record::Chain(TransitionId::I39) || *r == Record::MovedHeadRow)
}

/// The holds of the issue that the row being built removes by its effects and not by an event of
/// its own (R31): those of the row ([`removed_by_effects`]), of the row its observation selects
/// (I53) and of the row of a moved head that it chains (I26). The one reading for its
/// `hold_removed` and for the move of R49.
fn removed_holds(context: &Context<'_>, row: &Row<'_>, sink: &Sink) -> Vec<super::model::HoldKey> {
    let mut out = removed_by_effects(context, row.taken);
    if let Some(selected) = context.selected {
        out.extend(removed_by_effects(context, selected));
    }
    out.extend(sink.removed.iter().cloned());
    out
}

/// Whether the row `taken` applies the row that its observation selects without its conflict
/// (I53).
fn applies_the_selected_row(taken: &Transition) -> bool {
    taken.to.contains(&super::transitions::Target::SelectedRow)
}

/// The holds that the effects of `taken` enter, under the clauses that hold, in their order.
fn entered_holds(context: &Context<'_>, taken: &Transition) -> Vec<HoldReason> {
    effects_flat(taken.effects)
        .into_iter()
        .filter(|e| effect_holds(context, taken.effects, *e))
        .filter_map(Effect::entered_hold)
        .collect()
}

/// The gate of the question of I46 (R49) that holds the issue, when the effects of `taken`
/// withdraw it under a clause that holds (`no_unit_question_withdrawn`: I43, I48); none
/// otherwise. The one reading for its `gate_withdrawn` and for its `hold_removed`.
fn no_unit_gate<'c>(
    context: &'c Context<'_>,
    taken: &Transition,
) -> Option<&'c wayloop_schemas::hash::GateRef> {
    if !effect_holds(context, taken.effects, Effect::NoUnitQuestionWithdrawn) {
        return None;
    }
    context
        .issue
        .holds
        .keys()
        .filter_map(|(_, gate)| gate.as_ref())
        .find(|gate| {
            context.state.question_of(gate) == Some(super::view::HeldQuestion::NoCoverageUnit)
        })
}

/// The holds of the issue that the effects of `taken` remove under the clauses that hold, and
/// that no event of the row removes but their `hold_removed` (R31): the hold of a reason that an
/// effect names (`reconciliation_required` of the code `status_change_unapproved`, by the clause
/// of I43, I48 and I50, R79), and the hold of the question of I46 that a move out of `review`
/// withdraws (I43, I48). A hold that an event of the row removes is among them too and is
/// counted once. Bounded by the holds of the issue.
fn removed_by_effects(context: &Context<'_>, taken: &Transition) -> Vec<super::model::HoldKey> {
    let no_unit = no_unit_gate(context, taken);
    context
        .issue
        .holds
        .keys()
        .filter(|(reason, gate)| {
            effect_holds(context, taken.effects, Effect::HoldRemoved(*reason))
                || (no_unit.is_some() && gate.as_ref() == no_unit)
        })
        .cloned()
        .collect()
}

/// The draft of the observed event of an observation, by the actor of the observation: the
/// payload it carries, as the event of its name records it (section Input classes).
fn observed(
    context: &Context<'_>,
    at: &Timestamp,
) -> Result<serde_json::Map<String, Value>, Box<ErrorReport>> {
    let Some(payload) = &context.input.payload else {
        return Err(internal(&format!(
            "The runtime built the observation {} without its payload, which its row records.",
            context.input.name.id()
        )));
    };
    Ok(header(
        payload.kind().id(),
        &context.input.actor,
        context.input.session.as_ref(),
        Some(context.number),
        Some(&context.cause),
        at,
        &json!(payload),
    ))
}

/// The `step_completed` of `step` that the engine records with no result: `completed`, the steps
/// `skipped`, no output and no head. The one form of the skip of `review` by the tier (I48,
/// `skipped` `[review]`, Q17) and of the move of R49, which closes `review` by the
/// acknowledgement with no step skipped (#515, confirmed by the maintainer on 2026-12-28).
fn completed_by_the_engine(step: IssueStep, skipped: Vec<IssueStep>) -> StepCompleted {
    StepCompleted {
        step: Step::Issue(step),
        outcome: StepOutcome::Completed,
        skipped,
        output: None,
        head_sha: None,
    }
}

/// The drafts of an event of an observation that its row records: the observed event, an event
/// of the kind of its name, the `step_completed` of a step that the observation skips (I48), and
/// `input_ignored` with the code the row names (`head_stale`, I23); none for an event of another
/// kind.
fn observation_event(
    context: &Context<'_>,
    row: &Row<'_>,
    kind: &EventKind,
    at: &Timestamp,
) -> Result<Option<Vec<serde_json::Map<String, Value>>>, Box<ErrorReport>> {
    if class(context.input.name) != InputClass::Observation {
        return Ok(None);
    }
    if kind.id() == context.input.name.id() {
        return Ok(Some(vec![observed(context, at)?]));
    }
    // I48 (Q17): the skip of the step the issue is at, `review`, decided by the engine on the
    // observation: `completed`, the step itself skipped, with no output and no head.
    if *kind == StepCompleted::KIND
        && let Some(step) = context.view.step()
    {
        let skipped = completed_by_the_engine(step, vec![step]);
        return Ok(Some(vec![draft(context, &engine_actor(), at, &skipped)]));
    }
    if *kind == wayloop_schemas::event::machine::InputIgnored::KIND {
        let code = super::guards::RuleId::ignored_code(row.taken.id)
            .ok_or_else(|| internal("A row records input_ignored without its code."))?;
        let ignored = super::pull_request::ignored(context.input, context.issue, &code)
            .map_err(|text| internal(&text))?;
        return Ok(Some(vec![draft(context, &engine_actor(), at, &ignored)]));
    }
    Ok(None)
}

/// The drafts of an event of a result (R21, R23, I5, I28, I29): the record of the executor call
/// it carries, its rejection, the retry or the failure of its step, and the completion of
/// `claim`; none for an event of another kind.
fn result_event(
    context: &Context<'_>,
    row: &Row<'_>,
    kind: &EventKind,
    at: &Timestamp,
) -> Result<Option<Vec<serde_json::Map<String, Value>>>, Box<ErrorReport>> {
    let Some(carried) = &context.input.result else {
        return Ok(None);
    };
    let engine = engine_actor();
    if *kind == ExecutorCallRecorded::KIND {
        return Ok(Some(carried_call(context, at)));
    }
    if *kind == RulingRecorded::KIND {
        let Body::Report(reported) = &carried.body else {
            return Err(internal(
                "ruling_recorded for a result that is no step report.",
            ));
        };
        let drafts = rulings(reported)
            .map(|(kind, payload)| by_the_agent(context, &kind, at, &payload))
            .collect();
        return Ok(Some(drafts));
    }
    if *kind == ChecklistItemConfirmed::KIND
        && let Body::Verification(result) = &carried.body
    {
        return confirmed_by_verify(context, result, at).map(Some);
    }
    let known = [
        ResultRejected::KIND,
        StepRetried::KIND,
        StepFailed::KIND,
        StepCompleted::KIND,
    ];
    if !known.contains(kind) {
        return Ok(None);
    }
    let Some(dispatch) = context.issue.stage.dispatch() else {
        return Err(internal("A result row selected with no open dispatch."));
    };
    let step = Step::Issue(dispatch.step);
    let payload = if *kind == ResultRejected::KIND {
        json!(rejected(context, row, carried, step)?)
    } else if *kind == StepRetried::KIND {
        let Body::Failure(error) = carried.body else {
            return Err(internal("step_retried for a result that is no failure."));
        };
        let retries = context.issue.retries.saturating_add(1);
        let Some(retries) = core::num::NonZeroU64::new(retries) else {
            return Err(internal("A retry numbered 0."));
        };
        json!(StepRetried {
            step,
            error,
            retries: RetryNumber::new(retries),
        })
    } else if *kind == StepFailed::KIND {
        // The retries of the step before this failure, the reference count: a rejected result
        // that exhausts them leaves `retries` at this count (I29; SPEC-0003 AC16).
        let cause = match carried.body {
            Body::Failure(ExecutorError::Error) => FailureCause::Error,
            Body::Failure(ExecutorError::Timeout) => FailureCause::Timeout,
            Body::Invalid(_)
            | Body::Claim { .. }
            | Body::Report(_)
            | Body::Verification(_)
            | Body::PullRequest(_) => FailureCause::ResultRejected,
        };
        json!(StepFailed {
            step,
            cause,
            retries: Retries::new(context.issue.retries),
        })
    } else {
        // `changes_requested` is an outcome that only the engine records, for the rows that
        // return the issue to the work (I14, I52); otherwise the outcome of the result.
        let outcome = if CHANGES_REQUESTED.contains(&row.taken.id) {
            StepOutcome::ChangesRequested
        } else {
            carried.body.outcome().outcome()
        };
        json!(StepCompleted {
            step,
            outcome,
            skipped: skipped(context, row.taken, dispatch.step),
            output: stored(carried).0,
            // I10: the head that `verify` verified, which `apply` sets as `verified_head`; I44:
            // the head of the branch on the tracker that the result of `pull_request` names.
            head_sha: named_head(context.input).cloned(),
        })
    };
    Ok(Some(vec![header(
        kind.id(),
        &engine,
        context.input.session.as_ref(),
        Some(context.number),
        Some(&context.cause),
        at,
        &payload,
    )]))
}

/// `checklist_item_confirmed` of each item that a passing verification confirms, by the engine,
/// with the head it verified, by item identifier (R70, I10).
fn confirmed_by_verify(
    context: &Context<'_>,
    result: &VerifyResult,
    at: &Timestamp,
) -> Result<Vec<serde_json::Map<String, Value>>, Box<ErrorReport>> {
    let Some(verdict) = &context.verdict else {
        return Err(internal(
            "A verification confirms items with no dispatch of verify.",
        ));
    };
    verdict
        .confirmed
        .iter()
        .map(|position| {
            let confirmed = ChecklistItemConfirmed {
                item: super::report::id_of(*position)?,
                source: ConfirmationSource::Engine,
                by: None,
                head_sha: Some(result.head_sha.clone()),
            };
            Ok(draft(context, &engine_actor(), at, &confirmed))
        })
        .collect()
}

/// `attempt_failed` of the failure of the input that the row `taken` records (R26): the source of
/// the row, the failing and the passing checks, the failing items, and the note of the one
/// generator of the core (Q75): a failing verification (I11), whose verdict names the checks
/// and the items, a failed run of the required checks (I20), whose reading names the checks
/// ([`read_run`](super::pull_request::read_run)), and the refutation of an item checked at
/// `build` (I52, R71), which names none and whose note points to the first refuted item. The
/// failures of later rows come with them.
fn attempt_failed(
    context: &Context<'_>,
    taken: &Transition,
) -> Result<AttemptFailed, Box<ErrorReport>> {
    let attempt = core::num::NonZeroU64::new(context.issue.attempt)
        .ok_or_else(|| internal("An attempt numbered 0."))?;
    let Some(source) = failure::source_of(taken.id) else {
        return Err(internal(&format!(
            "The attempt_failed of the row {} is built by a later task.",
            taken.id.id()
        )));
    };
    let (checks, passing, items, refuted, first_error) =
        match (source, verified(context.input), &context.verdict) {
            (FailureSource::Verification, Some(result), Some(verdict)) => (
                verdict.failing_checks.clone(),
                verdict.passing_checks.clone(),
                verdict.failing_items.clone(),
                None,
                result.first_error.as_ref(),
            ),
            (FailureSource::PullRequestChecks, None, None) => {
                let run = checks_run(context);
                (run.failing, run.passing, Vec::new(), None, None)
            }
            (FailureSource::Checklist, None, None) => (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                first_refuted(context)?,
                None,
            ),
            _other => {
                return Err(internal(&format!(
                    "The attempt_failed of the row {} has no facts of its source.",
                    taken.id.id()
                )));
            }
        };
    let note = failure::note(&failure::Failure {
        attempt: attempt.get(),
        source,
        failing_checks: &checks,
        failing_items: &items,
        refuted,
        first_error,
    });
    Ok(AttemptFailed {
        attempt: Attempts::new(attempt),
        source,
        failing_checks: SortedSet::new(checks)
            .map_err(|_| internal("The failing checks are not in order."))?,
        passing_checks: SortedSet::new(passing)
            .map_err(|_| internal("The passing checks are not in order."))?,
        failing_items: SortedSet::new(items)
            .map_err(|_| internal("The failing items are not in order."))?,
        uncovered_units: None,
        note,
    })
}

/// The reading of the check run that the input carries at the recorded head (I20), for its
/// `attempt_failed`; a row of the checks chained by another row (I22, I44) reads the conclusions
/// recorded at the head as its run ([`recorded_run`](super::pull_request::recorded_run)).
fn checks_run(context: &Context<'_>) -> super::pull_request::RunReading {
    if let Some(EventPayload::PullRequestChecksCompleted(completed)) = &context.input.payload {
        return super::pull_request::read_run(context.state, completed.checks.items());
    }
    let recorded = super::pull_request::recorded_run(context.issue);
    super::pull_request::read_run(context.state, &recorded)
}

/// The identifier of the first item that the result refutes, by number (R71, R92): the item that
/// the failure note names.
fn first_refuted(
    context: &Context<'_>,
) -> Result<Option<wayloop_schemas::event::checklist::ItemId>, Box<ErrorReport>> {
    super::checklist::refuted(&context.input_view.checklist)
        .next()
        .map(super::report::id_of)
        .transpose()
}

/// The draft of an event of validated agent input, by the actor of the input (SPEC-0003,
/// Header: the agent holder for validated agent input): a ruling or a checklist event of a
/// result.
fn by_the_agent(
    context: &Context<'_>,
    kind: &EventKind,
    at: &Timestamp,
    payload: &Value,
) -> serde_json::Map<String, Value> {
    header(
        kind.id(),
        &context.input.actor,
        context.input.session.as_ref(),
        Some(context.number),
        Some(&context.cause),
        at,
        payload,
    )
}

/// The drafts of the checklist events of the result (R92), by the agent of its dispatch.
fn checklist_drafts(
    context: &Context<'_>,
    at: &Timestamp,
) -> Result<Vec<serde_json::Map<String, Value>>, Box<ErrorReport>> {
    let (Some(Body::Report(reported)), Some(dispatch)) = (
        context.input.result.as_ref().map(|r| &r.body),
        context.issue.stage.dispatch(),
    ) else {
        return Err(internal(
            "The checklist events of a result that is no step report of an open dispatch.",
        ));
    };
    Ok(checklist_events(
        context.issue,
        dispatch.step,
        dispatch.agent.as_ref(),
        reported,
    )?
    .iter()
    .map(|(kind, payload)| by_the_agent(context, kind, at, payload))
    .collect())
}

/// The steps that the row `taken` skips after `step` (R25, `step_completed`): those between
/// `step` and the issue state its column To reaches for the input, in the order of the cycle.
fn skipped(context: &Context<'_>, taken: &Transition, step: IssueStep) -> Vec<IssueStep> {
    let Some(IssueState::Step(to)) = taken.reached(
        context.source,
        context.on,
        &context.view,
        &context.input_view,
    ) else {
        return Vec::new();
    };
    IssueStep::ALL
        .iter()
        .copied()
        .filter(|s| *s > step && *s < to)
        .collect()
}

/// The output of a result as `result_rejected` and `step_completed` record it: the stored file,
/// or the code that withheld it.
fn stored(carried: &Carried) -> (Option<StoredFile>, Option<crate::Code>) {
    match &carried.output {
        Some(Output::Stored(file)) => (Some(file.clone()), None),
        Some(Output::Withheld(code)) => (None, Some(code.clone())),
        None => (None, None),
    }
}

/// `result_rejected` of a refused result (R18, R23): its errors in the order of the codes of the
/// rejection, the errors of the schema interpreter for `result_schema`, the first
/// [`RESULT_ERRORS_MAX`] listed and the others counted.
fn rejected(
    context: &Context<'_>,
    row: &Row<'_>,
    carried: &Carried,
    step: Step,
) -> Result<ResultRejected, Box<ErrorReport>> {
    // The report of the schema interpreter is itself bounded (#416), so the list built here is.
    let mut errors: Vec<RejectedError> = Vec::new();
    let mut omitted: u64 = 0;
    // Each code once: the selection lists the codes of the failing guards without repetition.
    for code in row.rejection {
        if *code == codes::RESULT_SCHEMA {
            if let Body::Invalid(report) = &carried.body {
                errors.extend(report.errors().map(RejectedError::from));
                omitted = omitted.saturating_add(report.omitted().get());
            }
            let step = context.issue.stage.dispatch().map(|d| d.step);
            let frame = frame_errors(context.input.name, carried, step);
            errors.extend(frame.iter().map(RejectedError::from));
            if errors.is_empty() {
                return Err(internal("result_schema for a result that validates."));
            }
        } else {
            let room = RESULT_ERRORS_MAX.saturating_sub(errors.len());
            let (built, beyond) = rejection_error(context, code, room)?;
            errors.extend(built.iter().map(RejectedError::from));
            omitted = omitted.saturating_add(beyond);
        }
    }
    let beyond = errors.len().saturating_sub(RESULT_ERRORS_MAX);
    errors.truncate(RESULT_ERRORS_MAX);
    omitted = omitted.saturating_add(u64::try_from(beyond).unwrap_or(u64::MAX));
    let (output, output_withheld) = stored(carried);
    if output.is_none() && output_withheld.is_none() {
        return Err(internal("A rejected result with no stored output."));
    }
    Ok(ResultRejected {
        step,
        errors,
        errors_omitted: ErrorCount::new(omitted),
        output,
        output_withheld,
    })
}

/// The errors of a code of a rejection other than `result_schema`, at the places of the output
/// they concern (section Errors): one, or one per entry of the checklist part that section
/// Checklists does not admit (`checklist_item_invalid`, R68, R92); for a verification, at most
/// `room` (R96), with the count of the entries not built, which `errors_omitted` counts.
fn rejection_error(
    context: &Context<'_>,
    code: &crate::Code,
    room: usize,
) -> Result<(Vec<Error>, u64), Box<ErrorReport>> {
    if let (Some(result), Some(verdict)) = (verified(context.input), &context.verdict)
        && let Some((errors, entries)) = verification::rejection_errors(verdict, result, code, room)
    {
        let beyond = u64::try_from(entries.saturating_sub(errors.len())).unwrap_or(u64::MAX);
        return if entries == 0 {
            Err(internal(&format!(
                "The rejection with {code} names no entry of the verification."
            )))
        } else {
            Ok((errors, beyond))
        };
    }
    if let Some(Body::Report(reported)) = context.input.result.as_ref().map(|r| &r.body)
        && let Some(reading) = &context.reading
        && let Some(errors) = rejection_errors(reading, &context.input_view, reported, code)?
    {
        return if errors.is_empty() {
            Err(internal(&format!(
                "The rejection with {code} names no entry of the result."
            )))
        } else {
            Ok((errors, 0))
        };
    }
    single_rejection_error(context, code).map(|e| (vec![e], 0))
}

/// The error of a code of a rejection that a result of `claim` or of any kind gives.
fn single_rejection_error(
    context: &Context<'_>,
    code: &crate::Code,
) -> Result<Error, Box<ErrorReport>> {
    if *code == codes::CHECKOUT_MISMATCH {
        let Some(checkout) = context.issue.stage.checkout() else {
            return Err(internal("checkout_mismatch with no checkout."));
        };
        return Ok(Error::new(
            code.clone(),
            "The result of claim does not report the branch and the worktree of the checkout.",
            Pointer::root(),
            Reason::Conflict,
        )
        .with_expected([checkout.branch.as_str(), checkout.worktree.as_str()]));
    }
    if *code == codes::RESULT_KIND_MISMATCH {
        return Ok(kind_mismatch(context));
    }
    // I44, R37: the result of `pull_request` names a head other than `verified_head`; the head
    // named in `found`, `verified_head` in `expected` (section Errors).
    if code == RESULT_HEAD_MISMATCH.code()
        && let Some(Body::PullRequest(result)) = context.input.result.as_ref().map(|r| &r.body)
    {
        // The guard fails only against a verified head the issue met: a result of
        // `pull_request` rejected while no verified head is recorded, or one whose commit the
        // issue never met, is an incoherent state, never an error built by a guess.
        let Some(verified) = context
            .issue
            .verified_head
            .and_then(|h| context.issue.sha_of(h))
        else {
            return Err(internal(
                "result_head_mismatch for a result of pull_request while the issue records no \
                 verified head that it met: the state is incoherent.",
            ));
        };
        let named = &result.head_sha;
        return Ok(RESULT_HEAD_MISMATCH
            .error(
                "The result of pull_request names a head other than the head that verify \
                 verified, while the pull request has not moved after verify.",
                at("head_sha"),
                Reason::State,
                named,
            )
            .with_expected([verified.as_str()]));
    }
    Err(internal(&format!(
        "The rejection with {code} is built by a later task."
    )))
}

/// `result_kind_mismatch` (R18): the outcomes the step accepts for a `step_result` of an outcome
/// it does not take, at `/outcome`; otherwise the results it accepts, at the root.
fn kind_mismatch(context: &Context<'_>) -> Error {
    let takes = |on: InputKind| {
        super::selection::candidates(context.source, on)
            .next()
            .is_some()
    };
    let outcomes: Vec<&str> = ResultOutcome::ALL
        .iter()
        .filter(|o| takes(InputKind::StepResult(**o)))
        .map(|o| o.outcome().id())
        .collect();
    let error = |pointer: Pointer, expected: Vec<&str>| {
        Error::new(
            codes::RESULT_KIND_MISMATCH,
            "The step of the dispatch does not accept this result.",
            pointer,
            Reason::Enum,
        )
        .with_expected(expected)
    };
    if context.input.name == InputName::StepResult && !outcomes.is_empty() {
        return error(at("outcome"), outcomes);
    }
    let mut kinds: Vec<&str> = Vec::new();
    if !outcomes.is_empty() {
        kinds.push(InputName::StepResult.id());
    }
    if takes(InputKind::Input(InputName::VerificationResult)) {
        kinds.push(InputName::VerificationResult.id());
    }
    error(Pointer::root(), kinds)
}

/// `gate_opened` of the merge gate that the row `taken` opens (I16, `Effect::MergeGateOpened`),
/// or of the question that it asks (column To, `Effect::Question`).
fn gate_opened(context: &Context<'_>, taken: &Transition) -> Result<GateOpened, Box<ErrorReport>> {
    if effects_flat(taken.effects).contains(&Effect::MergeGateOpened) {
        return Ok(GateOpened {
            kind: GateKind::Merge,
            subject: None,
            question: None,
            proposal: None,
            configuration: None,
        });
    }
    let asked = effects_flat(taken.effects).into_iter().find_map(|e| {
        if let Effect::Question(asked) = e {
            Some(asked)
        } else {
            None
        }
    });
    let question = match asked {
        Some(Asked::NoCoverageUnit) => no_coverage_unit(context),
        Some(Asked::Category(QuestionCategory::RepeatedFailure)) => repeated_failure(context),
        Some(Asked::RaisedByTheResult) => {
            let raised = context.input.result.as_ref().and_then(|r| match &r.body {
                Body::Report(reported) => reported.report.question.as_ref(),
                Body::Failure(_)
                | Body::Invalid(_)
                | Body::Claim { .. }
                | Body::Verification(_)
                | Body::PullRequest(_) => None,
            });
            let Some(raised) = raised else {
                return Err(internal("A question raised by a result that carries none."));
            };
            raised.0.clone()
        }
        Some(other) => {
            return Err(internal(&format!(
                "The question {other:?} of the row {} is built by a later task.",
                taken.id.id()
            )));
        }
        None => return Err(internal("A row records gate_opened without a question.")),
    };
    Ok(GateOpened {
        kind: GateKind::Question,
        subject: None,
        question: Some(question),
        proposal: None,
        configuration: None,
    })
}

/// The question of I12 (R27): the attempt that failed reached the limits of R27, with the options
/// `retry` and `stop` of table Holds, the one list of the options of the category.
fn repeated_failure(context: &Context<'_>) -> Question {
    let options = super::view::AnswerOption::of(QuestionCategory::RepeatedFailure, &context.view)
        .iter()
        .map(|o| wayloop_schemas::value::Text::new(o.id()))
        .collect();
    Question {
        category: QuestionCategory::RepeatedFailure,
        text: wayloop_schemas::value::Text::new(format!(
            "Attempt {} failed and reached the limits of R27: limits.attempts, or one check \
             failed on limits.same_failure consecutive attempts. Answer retry to start again \
             from build at attempt 1 with the failure counts reset, or stop to stop the issue.",
            context.issue.attempt
        )),
        options,
        recommendation: None,
        redo_turns: None,
        lane: None,
        paths: None,
    }
}

/// The question of I46 (R49): the task has no coverage unit, so `review` has nothing to vote on.
/// It names the requirements the task cites, none of which gives a unit (section Review by risk
/// tier: no requirement cited, a requirement without acceptance criteria, or a specification
/// without `coverage_planned`). Free text: an approver's answer is the acknowledgement.
fn no_coverage_unit(context: &Context<'_>) -> Question {
    let cited: Vec<String> = task_of(context)
        .and_then(|t| t.specification.as_ref())
        .into_iter()
        .flatten()
        .flat_map(|c| {
            let spec = c.spec.as_str();
            if c.requirements.is_empty() {
                vec![spec.to_owned()]
            } else {
                c.requirements
                    .iter()
                    .map(|r| crate::schema::format::requirement_ref(spec, r.as_str()))
                    .collect()
            }
        })
        .collect();
    let named = if cited.is_empty() {
        "it cites no requirement".to_owned()
    } else {
        format!("no coverage unit is planned for {}", cited.join(", "))
    };
    Question {
        category: QuestionCategory::NeedsValidation,
        text: wayloop_schemas::value::Text::new(format!(
            "The task of this issue has no coverage unit, so review has no unit to vote on: \
             {named}. Answer to acknowledge that the task has no coverage unit; the issue then \
             moves to pull_request (R49)."
        )),
        options: Vec::new(),
        recommendation: None,
        redo_turns: None,
        lane: None,
        paths: None,
    }
}

/// `checkout_acquired` of a claim (R20, section Names of a checkout): the holder and the executor
/// of the session, and the names derived at the first claim and reused after it.
fn checkout_acquired(context: &Context<'_>) -> Result<CheckoutAcquired, Box<ErrorReport>> {
    let Some(session) = context
        .input
        .session
        .as_ref()
        .and_then(|s| context.state.sessions.get(s))
    else {
        return Err(internal("A claim selected with no open session."));
    };
    let (branch, worktree) = match &context.issue.names {
        Some(names) => names.clone(),
        None => derived_names(context)?,
    };
    Ok(CheckoutAcquired {
        holder: session.holder.clone(),
        executor: session.executor.clone(),
        branch,
        worktree,
        resumed_from: context.issue.latest_handover.clone(),
    })
}

/// The decision of the row `taken` for the input of `context`: its events, and the defaults it
/// applied.
fn taken_row(
    context: &Context<'_>,
    taken: &'static Transition,
    at: &Timestamp,
) -> Result<Decision<Event<EventPayload>>, Box<ErrorReport>> {
    let events = build(context, taken, context.on, &[], at)?;
    Ok(Decision {
        defaults_applied: defaults_applied(context, taken),
        ..Decision::accepted(events)
    })
}

/// The defaults that the row `taken` applies (section Names of a checkout): `feat` for a row
/// that derives the names of a first claim from a task without `branch_type`, at the member
/// `/branch_type` of the task, with the reason `engine_default`; none otherwise.
fn defaults_applied(context: &Context<'_>, taken: &Transition) -> Vec<DefaultApplied> {
    let derives = context.issue.names.is_none()
        && taken
            .records
            .contains(&Record::Event(CheckoutAcquired::KIND));
    let Some(task) = task_of(context).filter(|t| derives && t.branch_type.is_none()) else {
        return Vec::new();
    };
    let applied = branch_type_of(task);
    let pointer = Pointer::root().join(crate::artifacts::members::BRANCH_TYPE);
    DefaultApplied::new(pointer, applied, ENGINE_DEFAULT)
        .map(|d| {
            d.with_message(format!(
                "The task {} names no branch_type: the branch of its issue takes the type \
                 {applied}.",
                task.id.as_str()
            ))
        })
        .into_iter()
        .collect()
}

/// The branch and the worktree of the first claim (section Names of a checkout): the producer of
/// SPEC-0001 R11 for the `branch_type` and the title of the task as the plan carries them, `feat`
/// when the task has no type, and `<project>-<issue>` from the `project_name` of the recorded
/// policy.
fn derived_names(context: &Context<'_>) -> Result<(ToolName, ToolName), Box<ErrorReport>> {
    let Some(task) = task_of(context) else {
        return Err(internal(
            "A claim selected for an issue with no task in the plan.",
        ));
    };
    // The type as the plan carries it, its one source (#529, decided by the maintainer on
    // 2026-11-25, SPEC-0002 Q16).
    let kind = PolicyName::new(branch_type_of(task));
    // The title as the plan carries it, required for a task (#48, decided by the maintainer on
    // 2026-12-19, and by the orchestrator on 2026-12-20).
    let Some(title) = task.title.as_ref() else {
        return Err(internal(
            "A claim selected for a task the plan gives no title.",
        ));
    };
    let title = title.as_str();
    let Some(branch) = branch_name(&kind, context.number, title) else {
        return Err(internal(
            "The producer of SPEC-0001 R11 gave no branch name.",
        ));
    };
    let Some(policy) = context.state.policy.as_ref() else {
        return Err(internal("A claim selected with no recorded policy."));
    };
    let worktree = format!("{}-{}", policy.rules.project_name.as_str(), context.number);
    Ok((ToolName::new(branch), ToolName::new(worktree)))
}

/// The triggers of section Artifact transitions taken by the engine (R43) among the rows built:
/// the row, the transition of the task, and whether the plan of the task moves with it (the
/// first claim).
const R43_TRIGGERS: [(TransitionId, Status, Status, bool); 3] = [
    (
        TransitionId::I1,
        Status::Approved,
        Status::Implementing,
        true,
    ),
    (
        TransitionId::I2,
        Status::Approved,
        Status::Implementing,
        false,
    ),
    // The release of R88 at a hold, as I31 (I4).
    (
        TransitionId::I4,
        Status::Implementing,
        Status::Approved,
        false,
    ),
];

/// The artifact transitions that the row `row` takes (R43), in the order of that section: the
/// task, then, at the first claim, its story, its cited specifications by identifier in code point
/// order, its epic and its milestone. An artifact not in the status the transition leaves has no
/// transition.
fn artifact_transitions(
    context: &Context<'_>,
    row: TransitionId,
    at: &Timestamp,
) -> Vec<serde_json::Map<String, Value>> {
    let Some((_, from, to, with_plan)) = R43_TRIGGERS.iter().find(|t| t.0 == row) else {
        return Vec::new();
    };
    let Some(task) = task_of(context) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = vec![task.id.as_str().to_owned()];
    if *with_plan {
        ids.extend(task.story.iter().map(|s| s.as_str().to_owned()));
        let specs: BTreeSet<String> = task
            .specification
            .iter()
            .flatten()
            .map(|c| c.spec.as_str().to_owned())
            .collect();
        ids.extend(specs);
        ids.extend(task.epic.iter().map(|e| e.as_str().to_owned()));
        ids.extend(task.milestone.iter().map(|m| m.as_str().to_owned()));
    }
    let plan = &context.state.plan;
    ids.iter()
        .filter_map(|id| plan.items.get(id))
        .filter(|item| item.status == *from)
        .map(|item| {
            let changed = ArtifactStatusChanged {
                artifact: ArtifactId::new(item.id.as_str()),
                from: *from,
                to: *to,
                by: None,
                waiver: None,
            };
            draft(context, &engine_actor(), at, &changed)
        })
        .collect()
}

/// `step_started` of a dispatch (I3): the step, its executor, whether it counts a turn, the
/// attempt, the lens, the verifier, `items_due` of `review` when the clause of the table that
/// sets it holds (R70): the items of the kind `requirement` checked and not confirmed; and for
/// `verify`, its `items_due`, the items of the kind `file` or `test` checked and not confirmed,
/// and its `checks`, the `verify_checks` of the recorded policy (R96).
fn step_started(
    context: &Context<'_>,
    taken: &Transition,
) -> Result<StepStarted, Box<ErrorReport>> {
    let request = &context.input.request;
    let Some(step) = request.step else {
        return Err(internal("A dispatch selected with no step requested."));
    };
    let executor = request
        .verifier
        .as_ref()
        .map(|v| v.executor.clone())
        .or_else(|| {
            context
                .input
                .session
                .as_ref()
                .and_then(|s| context.state.sessions.get(s))
                .map(|s| s.executor.clone())
        });
    let attempt =
        core::num::NonZeroU64::new(context.issue.attempt).unwrap_or(core::num::NonZeroU64::MIN);
    let (items_due, checks) = if effect_holds(context, taken.effects, Effect::ItemsDueSet) {
        let due = checked_items(context.issue, |kind| kind == EvidenceKind::Requirement)?;
        (Some(due), None)
    } else if step == IssueStep::Verify {
        let lists = verify_lists(context.state.policy.as_ref(), context.issue)?;
        (Some(lists.items_due), Some(lists.checks))
    } else {
        (None, None)
    };
    Ok(StepStarted {
        step: Step::Issue(step),
        subject: None,
        executor,
        turn: counts_a_turn(step),
        attempt: Attempts::new(attempt),
        lens: request.lens,
        verifier: request
            .verifier
            .clone()
            .filter(|_| VERIFIED_STEPS.contains(&step)),
        items_due,
        checks,
    })
}

/// The items of the issue of `context` of a kind that `kind` accepts, checked and neither
/// confirmed nor dropped, by identifier: the items due of a dispatch, for their confirmation by
/// `review` (R70) or their report by `verify` (R96; #426, decided by the maintainer on
/// 2026-12-21, Q67).
fn checked_items(
    issue: &Issue,
    kind: impl Fn(EvidenceKind) -> bool,
) -> Result<SortedSet<wayloop_schemas::event::checklist::ItemId>, Box<ErrorReport>> {
    let due: Vec<_> = issue
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| kind(item.kind) && item.state == ItemState::Checked)
        .map(|(i, _)| super::report::id_of(i))
        .collect::<Result<_, _>>()?;
    SortedSet::new(due).map_err(|_| internal("The items due are not in order."))
}

/// The lists of a dispatch of `verify` of `issue` (R96; #426, decided by the maintainer on
/// 2026-12-21, Q67 and Q68): its `items_due`, the items of the kind `file` or `test` checked and
/// neither confirmed nor dropped, and its `checks`, the `verify_checks` of the recorded policy
/// `policy`.
///
/// # Errors
///
/// An internal error with no recorded policy, or with items due out of order.
pub fn verify_lists(
    policy: Option<&super::model::Policy>,
    issue: &Issue,
) -> Result<VerifyLists, Box<ErrorReport>> {
    let Some(policy) = policy else {
        return Err(internal(
            "A dispatch of verify selected with no recorded policy.",
        ));
    };
    Ok(VerifyLists {
        checks: policy.rules.verify_checks.clone(),
        items_due: checked_items(issue, |kind| {
            matches!(kind, EvidenceKind::File | EvidenceKind::Test)
        })?,
    })
}

/// Whether `state` is an issue state from which `on` is taken by a row (for `expected` of
/// `transition_not_allowed`).
#[must_use]
pub fn allowed(state: IssueState, on: InputKind) -> bool {
    super::selection::candidates(Source::Issue(state), on)
        .next()
        .is_some()
}

#[cfg(test)]
pub(crate) mod tests;
