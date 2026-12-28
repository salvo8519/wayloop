//! The events of the row that holds an issue for a conflict of its changed paths (SPEC-0002 I53;
//! task T7a, pull request 3d of #515): the row that the observation selects without its
//! conflict (I43, I48 or I50), `reconciliation_required` for each status change that no approval
//! of the ledger allows (R79), and the question `lane_overlap` for the paths that overlap another
//! lane that an issue occupies (R85).

use serde_json::Value;
use wayloop_schemas::event::machine::{
    BranchChangesObserved, GateOpened, Question, ReconciliationRequired,
};
use wayloop_schemas::event::values::SortedSet;
use wayloop_schemas::event::{EventKind, EventPayload, Payload};
use wayloop_schemas::state::{GateKind, QuestionCategory, ReconciliationCode};
use wayloop_schemas::time::Timestamp;
use wayloop_schemas::value::{ProjectPath, SubjectId, Text};

use super::super::config::{engine_actor, internal};
use super::super::conflicts::{lane_overlaps, unapproved};
use super::super::selection::select;
use super::super::transitions::{Asked, Effect, Transition, effects_flat};
use super::super::view::{AnswerOption, view_of};
use super::{Context, Row, Sink, draft};
use crate::ErrorReport;

/// The row that the observation selects without the conflict of `taken` (I53): the one row,
/// among those that `taken` is evaluated before, that the selection of the core gives on the
/// view of the input without its conflicts. An internal error when it selects none or more than
/// one, a defect of the selectors that the explorer excludes.
pub(super) fn selected_row(
    context: &Context<'_>,
    taken: &Transition,
) -> Result<&'static Transition, Box<ErrorReport>> {
    let mut plain = context.input_view.clone();
    plain.status_change_unapproved = false;
    plain.lane_overlap = false;
    let chosen: Vec<&'static Transition> =
        select(context.source, context.on, &context.view, &plain)
            .into_iter()
            .map(|s| s.row)
            .filter(|r| taken.evaluated_before().contains(&r.id))
            .collect();
    match chosen.as_slice() {
        [one] => Ok(*one),
        _none_or_more => Err(internal(&format!(
            "The observation of the row {} selects {} rows without its conflict.",
            taken.id.id(),
            chosen.len()
        ))),
    }
}

/// The drafts of an event of I53: `reconciliation_required` for each status change that R79
/// holds the issue for, and `gate_opened` of the question `lane_overlap`; none for another
/// event or for a row that asks no such question.
pub(super) fn conflict_event(
    context: &Context<'_>,
    row: &Row<'_>,
    kind: &EventKind,
    at: &Timestamp,
    sink: &Sink,
) -> Result<Option<Vec<serde_json::Map<String, Value>>>, Box<ErrorReport>> {
    let Some(EventPayload::BranchChangesObserved(observed)) = &context.input.payload else {
        return Ok(None);
    };
    let effects = effects_flat(row.taken.effects);
    if *kind == ReconciliationRequired::KIND && effects.contains(&Effect::StatusChangeHeld) {
        let drafts = unapproved(context.state, observed)
            .map(|change| {
                let required = ReconciliationRequired {
                    subject: Some(SubjectId::new(change.artifact.as_str())),
                    code: ReconciliationCode::StatusChangeUnapproved,
                    detail: Some(Text::new(format!(
                        "The head {} changes the status of {} from {} to {}, a person \
                         transition that no approval and no waiver of the ledger allows.",
                        observed.head_sha.as_str(),
                        change.artifact.as_str(),
                        change.from.id(),
                        change.to.id()
                    ))),
                };
                draft(context, &engine_actor(), at, &required)
            })
            .collect();
        return Ok(Some(drafts));
    }
    let asks = effects.contains(&Effect::Question(Asked::Category(
        QuestionCategory::LaneOverlap,
    )));
    if *kind == GateOpened::KIND && asks {
        let drafts = lane_overlap(context, observed, sink)?
            .into_iter()
            .map(|question| {
                let opened = GateOpened {
                    kind: GateKind::Question,
                    subject: None,
                    question: Some(question),
                    proposal: None,
                    configuration: None,
                };
                draft(context, &engine_actor(), at, &opened)
            })
            .collect();
        return Ok(Some(drafts));
    }
    Ok(None)
}

/// The questions `lane_overlap` of the observation `observed` (R85): one for each other occupied
/// lane that its paths overlap, in the order of the lanes ((w) of T7a; #515, decided by the
/// maintainer on 2026-12-28), each with its lane and its paths, the options that G4 gives in the
/// state the issue is in after the row the observation selects (`proceed`; `rebuild` at `build`
/// or a later state; `wait` while the issue has no pull request), and no recommendation.
fn lane_overlap(
    context: &Context<'_>,
    observed: &BranchChangesObserved,
    sink: &Sink,
) -> Result<Vec<Question>, Box<ErrorReport>> {
    let overlaps = lane_overlaps(
        context.state,
        context.number,
        context.issue,
        observed.paths.items(),
    );
    if overlaps.is_empty() {
        return Err(internal(
            "The question lane_overlap is asked while the paths overlap no lane.",
        ));
    }
    let Some(issue) = sink.state.issues.get(&context.number) else {
        return Err(internal(
            "A lane overlap asked of an issue the state does not hold.",
        ));
    };
    let view = view_of(&sink.state, context.number, issue);
    let options: Vec<Text> = AnswerOption::of(QuestionCategory::LaneOverlap, &view)
        .iter()
        .map(|o| Text::new(o.id()))
        .collect();
    overlaps
        .into_iter()
        .map(|(lane, paths)| {
            let named: Vec<&str> = paths.iter().map(ProjectPath::as_str).collect();
            Ok(Question {
                category: QuestionCategory::LaneOverlap,
                text: Text::new(format!(
                    "The changed paths of the issue at the head {} overlap the lane {}, which \
                     another issue occupies: {}. Answer proceed to accept these paths for the \
                     issue, rebuild to return it to build, or wait to release it until the lane \
                     is free; the options offered are those of the state the issue is in.",
                    observed.head_sha.as_str(),
                    lane.as_str(),
                    named.join(", ")
                )),
                options: options.clone(),
                recommendation: None,
                redo_turns: None,
                lane: Some(lane),
                paths: Some(
                    SortedSet::new(paths)
                        .map_err(|_| internal("The overlapping paths are not in order."))?,
                ),
            })
        })
        .collect()
}
