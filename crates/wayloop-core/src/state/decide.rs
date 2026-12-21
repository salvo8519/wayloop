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
//! with a failure of the engine that names the row, never decided by a guess.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use wayloop_schemas::event::checklist::AgentIdentity;
use wayloop_schemas::event::kinds::{CheckoutAcquired, CheckoutReleased, ReleaseReason};
use wayloop_schemas::event::machine::{
    ArtifactStatusChanged, GateOpened, InputName, IssueBlocked, Question, StepStarted,
};
use wayloop_schemas::event::values::{Attempts, Lens, SortedSet};
use wayloop_schemas::event::{Actor, Cause, Event, EventKind, EventPayload, Payload};
use wayloop_schemas::hash::{DispatchRef, Revision, Sha256};
use wayloop_schemas::state::{
    EvidenceKind, GateKind, HoldReason, IssueState, QuestionCategory, Step,
};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::validate::Status;
use wayloop_schemas::value::{
    ArtifactId, ExternalId, IssueNumber, PolicyName, SessionId, ToolName,
};
use wayloop_schemas::{CheckoutHolder, IssueStep};

use super::apply::apply;
use super::codes;
use super::config::{engine_actor, finished, header, internal};
use super::guards::{GuardId, LEVEL_ONE};
use super::model::{Issue, State};
use super::revision;
use super::selection::{Outcome, failing_guards, outcome, select};
use super::transitions::{
    Asked, Effect, InputClass, InputKind, Record, Source, Transition, TransitionId, class,
    counts_a_turn, effects_flat, row,
};
use super::view::{
    APPROVED, DONE, IssueView, ItemState, SPECIFIED, entry_checklist_missing, view_of,
};
use crate::ledger::encode::Last;
use crate::naming::branch::branch_name;
use crate::{Error, ErrorReport, Pointer, Reason};

/// The rows that `decide` builds (tasks T6a and T6b); the others come with T7a to T7c.
pub const BUILT: &[TransitionId] = &[
    TransitionId::I0,
    TransitionId::I1,
    TransitionId::I2,
    TransitionId::I3,
    TransitionId::I4,
    TransitionId::I46,
];

/// The steps whose `step_started` names a verifier (the contract of `step_started`; R49, R81);
/// the agent of another step is the executor of its dispatch and the holder of its session.
pub const VERIFIED_STEPS: [IssueStep; 2] = [IssueStep::CounterReview, IssueStep::Review];

/// The branch type of a task that has no `branch_type` (section Names of a checkout; Q16, B10).
pub const DEFAULT_BRANCH_TYPE: &str = "feat";

/// What a command asks of an issue: the step requested, its verifier and its lens, and for a
/// claim the `branch_type` of the task, which the plan does not carry until T13.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// The step a `step_requested` asks for.
    pub step: Option<IssueStep>,
    /// The verifier of the dispatch, `(executor, holder)` (R49, R81).
    pub verifier: Option<AgentIdentity>,
    /// The lens of a dispatch of `review` (R49).
    pub lens: Option<Lens>,
    /// The `branch_type` of the task; `feat` while the task has none (T13 adds the member).
    pub branch_type: Option<PolicyName>,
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
                ],
            ),
        };
    let Some(cause) = cause else {
        return Err(refuse(required, Reason::Missing));
    };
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

/// The decision of `input` on `state` at `at` (R1): the events to record, finished from the last
/// event of the state and in the order of the column Recorded of the row, or the refusal.
///
/// # Errors
///
/// The refusal of a command (R4, R6, R18, R41), of an input that does not fit its class (R4), or a
/// failure of the engine for an input whose row is not built yet.
pub fn decide(
    state: &State,
    input: &Input,
    at: &Timestamp,
) -> Result<Vec<Event<EventPayload>>, Box<ErrorReport>> {
    let cause = cause_of(input).map_err(|e| Box::new(ErrorReport::single(*e)))?;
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
    let view = view_of(state, number, &issue);
    let input_view = super::view::project_input(state, input, &issue);
    let context = Context {
        state,
        input,
        number,
        issue: &issue,
        source: Source::Issue(view.state),
        on: InputKind::Input(input.name),
        view,
        input_view,
        cause,
    };
    let chosen = select(
        context.source,
        context.on,
        &context.view,
        &context.input_view,
    );
    match outcome(
        &chosen,
        context.source,
        context.on,
        &context.view,
        &context.input_view,
    ) {
        Outcome::Row(id) if BUILT.contains(&id) => {
            let Some(taken) = row(id) else {
                return Err(internal("A row of the selection is not in the table."));
            };
            build(&context, taken, at)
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
        Outcome::Row(id) => Err(internal(&format!(
            "The row {} is decided by a later task of SPEC-0002 and is not built yet.",
            id.id()
        ))),
        other @ (Outcome::Rejected { .. }
        | Outcome::Ignored(_)
        | Outcome::Reconciliation
        | Outcome::Unselected
        | Outcome::NotApplicable
        | Outcome::Ambiguous(_)) => Err(internal(&format!(
            "The outcome {other:?} of the input {} is decided by a later task of SPEC-0002.",
            input.name.id()
        ))),
    }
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
            .and_then(|h| context.issue.shas.get(usize::try_from(h.0).ok()?))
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
    at: &Timestamp,
) -> Result<Vec<Event<EventPayload>>, Box<ErrorReport>> {
    let mut sink = Sink {
        state: context.state.clone(),
        events: Vec::new(),
    };
    record(context, taken, taken.records, at, &mut sink)?;
    Ok(sink.events)
}

/// The events of a row as they are built: each draft is finished from the last event and applied
/// before the next is built, so that an event can name an earlier one (R1; plan, Order inside
/// `decide`, step 5).
struct Sink {
    /// The state after the events built so far.
    state: State,
    /// The events built so far, in order.
    events: Vec<Event<EventPayload>>,
}

impl Sink {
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

    /// The gate of the latest `gate_opened` of the row, which its `issue_blocked` names.
    fn opened_gate(&self) -> Option<wayloop_schemas::hash::GateRef> {
        self.events
            .iter()
            .rev()
            .find(|e| e.kind == GateOpened::KIND)
            .map(|e| wayloop_schemas::hash::GateRef::new(e.hash.clone()))
    }
}

/// The events of `records`, entries of the column Recorded of `taken`, in order: an event, the
/// artifact transitions of R43, and the records under a clause of the table when the clause holds
/// on the views before the row.
fn record(
    context: &Context<'_>,
    taken: &Transition,
    records: &[Record],
    at: &Timestamp,
    sink: &mut Sink,
) -> Result<(), Box<ErrorReport>> {
    for entry in records {
        if let Record::Event(kind) = entry {
            for draft in event_of(context, taken, kind, at, sink)? {
                sink.push(draft)?;
            }
        } else if *entry == Record::ArtifactTransitions {
            for draft in artifact_transitions(context, taken.id, at) {
                sink.push(draft)?;
            }
        } else if let Record::If(clause, inner) = entry {
            if clause.holds(
                context.source,
                context.on,
                &context.view,
                &context.input_view,
            ) {
                record(context, taken, inner, at, sink)?;
            }
        } else {
            return Err(internal(&format!(
                "The record {entry:?} of the row {} is built by a later task.",
                taken.id.id()
            )));
        }
    }
    Ok(())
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
    taken: &Transition,
    kind: &EventKind,
    at: &Timestamp,
    sink: &Sink,
) -> Result<Vec<serde_json::Map<String, Value>>, Box<ErrorReport>> {
    let input = context.input;
    if *kind == CheckoutAcquired::KIND {
        let acquired = checkout_acquired(context)?;
        return Ok(vec![draft(context, &input.actor, at, &acquired)]);
    }
    if *kind == CheckoutReleased::KIND {
        let Some(checkout) = context.issue.stage.checkout() else {
            return Err(internal("A release selected with no checkout."));
        };
        let released = CheckoutReleased {
            holder: checkout.holder.clone(),
            reason: ReleaseReason::Held,
            lease_ended_at: None,
        };
        return Ok(vec![draft(context, &engine_actor(), at, &released)]);
    }
    if *kind == StepStarted::KIND {
        let started = step_started(context, taken)?;
        return Ok(vec![draft(context, &input.actor, at, &started)]);
    }
    if *kind == IssueBlocked::KIND {
        let reason = taken.effects.iter().find_map(|e| e.entered_hold());
        let Some(reason) = reason else {
            return Err(internal("A row records issue_blocked without a hold."));
        };
        // A hold `question` names the gate of the question that the row opened before it.
        let gate = if reason == HoldReason::Question {
            let Some(gate) = sink.opened_gate() else {
                return Err(internal("A row holds a question it did not open."));
            };
            Some(gate)
        } else {
            None
        };
        let blocked = IssueBlocked { reason, gate };
        return Ok(vec![draft(context, &engine_actor(), at, &blocked)]);
    }
    if *kind == GateOpened::KIND {
        let opened = gate_opened(context, taken)?;
        return Ok(vec![draft(context, &engine_actor(), at, &opened)]);
    }
    Err(internal(&format!(
        "The event {} of the row {} is built by a later task.",
        kind.id(),
        taken.id.id()
    )))
}

/// `gate_opened` of the question that the row `taken` asks (column To, `Effect::Question`).
fn gate_opened(context: &Context<'_>, taken: &Transition) -> Result<GateOpened, Box<ErrorReport>> {
    let asked = effects_flat(taken.effects).into_iter().find_map(|e| {
        if let Effect::Question(asked) = e {
            Some(asked)
        } else {
            None
        }
    });
    let question = match asked {
        Some(Asked::NoCoverageUnit) => no_coverage_unit(context),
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
                    .map(|r| format!("{spec}/{}", r.as_str()))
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

/// The branch and the worktree of the first claim (section Names of a checkout): the producer of
/// SPEC-0001 R11 for the `branch_type` and the title of the task, `feat` while it has no type, and
/// `<project>-<issue>` from the `project_name` of the recorded policy.
fn derived_names(context: &Context<'_>) -> Result<(ToolName, ToolName), Box<ErrorReport>> {
    let request = &context.input.request;
    let kind = request
        .branch_type
        .clone()
        .unwrap_or_else(|| PolicyName::new(DEFAULT_BRANCH_TYPE));
    // The title as the plan carries it, required for a task (#48, decided by the maintainer on
    // 2026-12-19, and by the orchestrator on 2026-12-20).
    let Some(title) = task_of(context).and_then(|t| t.title.as_ref()) else {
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
/// attempt, the lens, the verifier, and `items_due` of `review` when the clause of the table that
/// sets it holds (R70): the items of the kind `requirement` checked and not confirmed.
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
    let items_due = if effect_holds(context, taken.effects, Effect::ItemsDueSet) {
        let due: Vec<_> = context
            .issue
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.kind == EvidenceKind::Requirement && item.state == ItemState::Checked
            })
            .filter_map(|(i, _)| {
                u32::try_from(i.saturating_add(1))
                    .ok()
                    .and_then(wayloop_schemas::event::checklist::ItemId::from_number)
            })
            .collect();
        Some(SortedSet::new(due).map_err(|_| internal("The items due are not in order."))?)
    } else {
        None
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
