//! The records of the reopening of a closed pull request (SPEC-0002 I26; task T7a, third part,
//! moved to T7a by the maintainer on 2026-12-24) that no other row of T7a builds: the row of a
//! moved head ([`Record::MovedHeadRow`](super::super::transitions::Record::MovedHeadRow)), the
//! move of R49 ([`Record::MoveOfR49`](super::super::transitions::Record::MoveOfR49)) and a clause
//! read on the state the input has reached
//! ([`Record::IfReached`](super::super::transitions::Record::IfReached)). Each reads the rule of
//! the core that the model step of the explorer reads too.

use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::{InputName, StepCompleted, StepOutcome};
use wayloop_schemas::state::{IssueState, Step};
use wayloop_schemas::time::Timestamp;

use super::super::apply::closed_pull_request_restored;
use super::super::conditions::ConditionId;
use super::super::config::{engine_actor, internal};
use super::super::rules::Cycle;
use super::super::selection::select;
use super::super::selectors::Select;
use super::super::transitions::{InputKind, Record, Source};
use super::super::view::view_of;
use super::{Context, Row, Sink, chained_input, draft, is_built, record, removed_holds};
use crate::ErrorReport;

/// Records `entry` of the column Recorded of the row of `row` when it is one of the records of
/// this module: the row of a moved head, the move of R49, or the records under a clause on the
/// state reached, when it holds. Whether `entry` is one of them.
pub(super) fn recorded(
    context: &Context<'_>,
    row: &Row<'_>,
    entry: &Record,
    at: &Timestamp,
    sink: &mut Sink,
) -> Result<bool, Box<ErrorReport>> {
    match entry {
        Record::MovedHeadRow => moved_head_row(context, at, sink)?,
        Record::MoveOfR49 => move_of_r49(context, row, at, sink)?,
        Record::IfReached(clause, inner) => {
            if reached(context, *clause, sink)? {
                record(context, row, inner, at, sink)?;
            }
        }
        Record::Event(_)
        | Record::ChecklistEvents
        | Record::ChecklistEventsOf(_)
        | Record::FailingRowThrough(_)
        | Record::SelectedRow
        | Record::ResolutionEvents
        | Record::ApprovalRow
        | Record::Chain(_)
        | Record::ChainOneOf(_)
        | Record::ObservedEvent
        | Record::ArtifactTransitions
        | Record::If(..)
        | Record::ForInput(..) => return Ok(false),
    }
    Ok(true)
}

/// The row that a `pull_request_synchronized` at the head of the reopen selects in the state the
/// issue is in once its pull request is restored (I26: "decided by the row that a
/// `pull_request_synchronized` at that head selects in the state the issue is in"), when `new_head`
/// holds for that head against the restored pull request; chained without its observed event,
/// which the reopen replaces, and recorded after `pull_request_reopened`, whose `apply` already
/// recorded the head as that synchronisation does. Nothing at the head of the close, and nothing
/// when no row takes that synchronisation, the head being recorded by the reopen alone. The holds
/// that the effects of that row remove are kept in `sink`, so that the `hold_removed` of I26 names
/// them (R31); a row of the checks that it chains is the one row of the checks of the input.
///
/// The state is cloned once for the row it chains: the cost grows with the issues and the gates of
/// the state, not with the input.
fn moved_head_row(
    context: &Context<'_>,
    at: &Timestamp,
    sink: &mut Sink,
) -> Result<(), Box<ErrorReport>> {
    let mut restored = context.state.clone();
    let Some(issue) = restored.issues.get_mut(&context.number) else {
        return Err(internal(
            "The row of a moved head chained for an issue the state does not hold.",
        ));
    };
    closed_pull_request_restored(issue);
    let Some(issue) = restored.issues.get(&context.number) else {
        return Err(internal(
            "The row of a moved head chained for an issue the state does not hold.",
        ));
    };
    let view = view_of(&restored, context.number, issue);
    let mut push = context.input_view.clone();
    push.input = InputName::PullRequestSynchronized;
    if !ConditionId::NewHead.holds(&view, &push) {
        return Ok(());
    }
    let on = InputKind::Input(InputName::PullRequestSynchronized);
    let source = Source::Issue(view.state);
    let one = match select(source, on, &view, &push).as_slice() {
        [] => return Ok(()),
        [one] => *one,
        _two_or_more => {
            return Err(internal(
                "A synchronisation at the head of the reopen selects more than one row.",
            ));
        }
    };
    if !is_built(one.row.id, one.failing) {
        return Err(internal(&format!(
            "The row {} of the moved head of the reopen is decided by a later task of SPEC-0002 \
             and is not built yet.",
            one.row.id.id()
        )));
    }
    let input = chained_input(context, InputName::PullRequestSynchronized);
    let chained = Context {
        state: &restored,
        input: &input,
        number: context.number,
        issue,
        view,
        input_view: push,
        reading: None,
        verdict: None,
        failing: one.failing,
        selected: None,
        source,
        on,
        cause: context.cause.clone(),
    };
    let row = Row {
        taken: one.row,
        on,
        rejection: &[],
        chained: true,
    };
    let removed = super::removed_by_effects(&chained, one.row);
    sink.removed.extend(removed);
    record(&chained, &row, one.row.records, at, sink)
}

/// The move of R49 at the removal of the last hold (table Holds; I26, I32): while
/// `no_unit_acknowledged` is set and the issue is at `review` with no hold left once the row has
/// removed its holds, `step_completed` of `review` by the engine, `completed`, with no step
/// skipped after it, no output and no head; its `apply` moves the issue to `pull_request` and
/// clears `pull_request_pass_completed`. Read by the one rule of the move,
/// [`Cycle::move_of_r49`], on the issue after the events so far with the holds the row removes
/// taken away. Nothing otherwise.
fn move_of_r49(
    context: &Context<'_>,
    row: &Row<'_>,
    at: &Timestamp,
    sink: &mut Sink,
) -> Result<(), Box<ErrorReport>> {
    let Some(issue) = sink.state.issues.get(&context.number) else {
        return Err(internal(
            "The move of R49 recorded for an issue the state does not hold.",
        ));
    };
    let mut probe = issue.clone();
    for key in removed_holds(context, row, sink) {
        let _removed = probe.holds.remove(&key);
    }
    if !probe.move_of_r49() {
        return Ok(());
    }
    let completed = StepCompleted {
        step: Step::Issue(IssueStep::Review),
        outcome: StepOutcome::Completed,
        skipped: Vec::new(),
        output: None,
        head_sha: None,
    };
    sink.push(draft(context, &engine_actor(), at, &completed))?;
    let moved = sink.state.issues.get(&context.number).map(Cycle::state);
    if moved == Some(IssueState::Step(IssueStep::PullRequest)) {
        Ok(())
    } else {
        Err(internal(
            "The step_completed of the move of R49 left the issue outside pull_request.",
        ))
    }
}

/// Whether `clause` holds on the state that the input has reached after the events so far (I26:
/// "at `pull_request` with no dispatch", after the row of a moved head and the move of R49), as
/// the model step of the explorer reads it.
fn reached(context: &Context<'_>, clause: Select, sink: &Sink) -> Result<bool, Box<ErrorReport>> {
    let Some(issue) = sink.state.issues.get(&context.number) else {
        return Err(internal(
            "A clause on the state reached read for an issue the state does not hold.",
        ));
    };
    let view = view_of(&sink.state, context.number, issue);
    Ok(clause.holds(
        Source::Issue(view.state),
        context.on,
        &view,
        &context.input_view,
    ))
}
