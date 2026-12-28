//! The transition table of the core equals the tables of SPEC-0002 (task T14: AC54, AC55; R54,
//! R55; plan rules 1, 4 and 10, Table).
//!
//! A test of the core reads no file outside its crate, so the specification reaches this test as
//! `state_table.txt`, a copy of its tables in a fixed text form that
//! `tests/process/test_state_table.py` keeps equal to `spec.md`. This test renders the table of
//! the core in the same form and compares it with the copy, line by line, each line named by
//! the identifier of its row: a row added, removed or changed on one side fails with that
//! identifier (AC54); each line holds the effects and the selectors of the row, so that a row
//! losing an effect or a selector fails too. It also checks the map of guards and codes both
//! ways (AC55), the named conditions and the places that cite them, the retired row I40 and the
//! project rows outside the slice, and the data of the profiles and of the checklists.

// A test stops at the line that failed: the restriction lints of the shipped code do not apply.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};

use wayloop_core::state::checklist::{CYCLE_PHASES, CheckedBy, confirmation};
use wayloop_core::state::conditions::ConditionId;
use wayloop_core::state::guards::{GuardId, HOLDS_TABLE, READY, RuleId, subject_guards};
use wayloop_core::state::holds::{ANSWERS, HOLDS, Removal};
use wayloop_core::state::profiles::{Decision, FLOOR, GateClass, NOT_HELD, PROFILES, decision};
use wayloop_core::state::selectors::{Select, SelectorId};
use wayloop_core::state::transitions::{
    Before, Effect, Guard, InputClass, InputKind, LAST_PROJECT_ROW, Prefix, RETIRED, Record,
    ResultInput, ResultOutcome, Source, TRANSITIONS, Target, Transition, TransitionId,
    class as input_class, effects_flat, pending, records_flat, row,
};
use wayloop_core::state::view::HeldQuestion;
use wayloop_schemas::contract::EVENTS;
use wayloop_schemas::event::kinds::{
    CheckoutAcquired, CheckoutReleased, ExecutorCallRecorded, LeaseRenewed, PullRequestClosed,
    PullRequestMerged, PullRequestOpened, PullRequestSynchronized, ResultRejected,
};
use wayloop_schemas::event::machine::{
    AttemptFailed, HoldRemoved, InputName, IssueBlocked, IssueUnblocked, StepRetried, StepStarted,
};
use wayloop_schemas::event::{EventKind, Payload};
use wayloop_schemas::state::{
    AutonomyProfile, CyclePhase, EvidenceKind, GateKind, HoldReason, IssueState,
};
use wayloop_schemas::{IssueStep, RESULT_HEAD_MISMATCH};

/// The copy of the tables of the specification.
const COPY: &str = include_str!("state_table.txt");

/// The lines of the copy, by their key: the first two words of a line.
fn copy() -> BTreeMap<String, String> {
    let mut lines = BTreeMap::new();
    for line in COPY
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        assert!(lines.insert(key(line), line.to_owned()).is_none(), "{line}");
    }
    lines
}

/// The key of a line: its first two words.
fn key(line: &str) -> String {
    let head = line.split(" | ").next().unwrap();
    head.split(' ').take(2).collect::<Vec<_>>().join(" ")
}

/// The lines of the copy whose key starts with `kind`.
fn copy_of(kind: &str) -> BTreeMap<String, String> {
    copy()
        .into_iter()
        .filter(|(key, _)| key.split(' ').next() == Some(kind))
        .collect()
}

/// `words` sorted, each once, joined by spaces; `-` when there is none.
fn set(words: impl IntoIterator<Item = String>) -> String {
    let words: BTreeSet<String> = words.into_iter().collect();
    if words.is_empty() {
        return "-".to_owned();
    }
    words.into_iter().collect::<Vec<_>>().join(" ")
}

/// `words` in order, joined by `separator`; `-` when there is none.
fn list(words: impl IntoIterator<Item = String>, separator: &str) -> String {
    let words: Vec<String> = words.into_iter().collect();
    if words.is_empty() {
        return "-".to_owned();
    }
    words.join(separator)
}

fn source(source: Source) -> String {
    match source {
        Source::Issue(state) => state.id().to_owned(),
        Source::Session(phase) => format!("session:{phase}"),
        Source::Gate(phase) => format!("gate:{phase}"),
    }
}

fn target(target: Target) -> String {
    match target {
        Target::Same => "same".to_owned(),
        Target::Issue(state) => state.id().to_owned(),
        Target::RefutedStep => "refuted_step".to_owned(),
        Target::HoldsTarget => "holds_target".to_owned(),
        Target::SelectedRow => "selected_row".to_owned(),
        Target::Session(phase) => format!("session:{phase}"),
        Target::Gate(phase) => format!("gate:{phase}"),
        Target::When(clause, state) => {
            format!("if:{}/{}", selector(clause).join(" "), state.id())
        }
    }
}

/// The name of an input in the copy: `step_result:<outcome>` for a `step_result` the row takes,
/// `refused:<input>` for a result its step does not accept, and the name of the input otherwise,
/// so that a row taking another outcome, or an accepted result instead of a refused one, differs
/// from the copy. `InputKind::id` stays the name of the input in the table Inputs.
fn input(kind: InputKind) -> String {
    match kind {
        InputKind::StepResult(outcome) => format!("{}:{}", kind.id(), outcome_id(outcome)),
        InputKind::Refused(result) => format!("refused:{}", result.input().id()),
        InputKind::Input(_)
        | InputKind::AnyObservation
        | InputKind::LeaseEnded
        | InputKind::ApprovalState
        | InputKind::WithdrawalTrigger
        | InputKind::AttemptEnded
        | InputKind::HoldsInput
        | InputKind::Chained => kind.id().to_owned(),
    }
}

/// The names of a record in the copy, `if:<clause>/<record>` for each record of a condition and
/// `<input>/<record>` for each record of one input.
fn record(record: &Record) -> Vec<String> {
    let name = match record {
        Record::Event(kind) => kind.id().to_owned(),
        Record::ChecklistEvents => "checklist_events".to_owned(),
        Record::ChecklistEventsOf(row) => format!("checklist_events_of:{row}"),
        Record::FailingRowThrough(kind) => format!("failing_row_through:{}", kind.id()),
        Record::SelectedRow => "selected_row".to_owned(),
        Record::MovedHeadRow => "moved_head_row".to_owned(),
        Record::ResolutionEvents => "resolution_events".to_owned(),
        Record::ApprovalRow => "approval_row".to_owned(),
        Record::Chain(row) => format!("chain:{row}"),
        Record::ChainOneOf(rows) => {
            let rows: Vec<&str> = rows.iter().map(|row| row.id()).collect();
            format!("chain:{}", rows.join("|"))
        }
        Record::ObservedEvent => "observed_event".to_owned(),
        Record::ArtifactTransitions => "artifact_transitions".to_owned(),
        // The move of R49 records `step_completed` of `review` (table Holds).
        Record::MoveOfR49 => "step_completed".to_owned(),
        Record::If(clause, inner) | Record::IfReached(clause, inner) => {
            let clause = selector(*clause).join(" ");
            return inner
                .iter()
                .flat_map(self::record)
                .map(|r| format!("if:{clause}/{r}"))
                .collect();
        }
        Record::ForInput(on, inner) => {
            let on = input(*on);
            return inner
                .iter()
                .flat_map(self::record)
                .map(|r| format!("{on}/{r}"))
                .collect();
        }
    };
    vec![name]
}

/// One case of a row: for each atomic clause of its columns To and Recorded (a selector or a
/// named condition), whether it holds; a compound clause holds as its parts do. Empty for a row
/// whose records and effects name no clause.
type Case<'a> = &'a [(Select, bool)];

/// The atomic clause of a clause and whether the clause is its negation.
fn atom(clause: Select) -> (Select, bool) {
    match clause {
        Select::Is(s) => (Select::Is(s), false),
        Select::Not(s) => (Select::Is(s), true),
        Select::When(c) => (Select::When(c), false),
        Select::Unless(c) => (Select::When(c), true),
        other => panic!(
            "a clause of a record or an effect is a selector, a condition, or All or Any of them: {other:?}"
        ),
    }
}

/// Whether `clause` holds in `case`.
fn holds_in(clause: Select, case: Case<'_>) -> bool {
    match clause {
        Select::All(parts) => parts.iter().all(|p| holds_in(*p, case)),
        Select::Any(parts) => parts.iter().any(|p| holds_in(*p, case)),
        other => {
            let (atom, negated) = atom(other);
            let held = case.iter().any(|(a, h)| *a == atom && *h);
            held != negated
        }
    }
}

/// The atomic clauses of `clause`, added to `out` once each.
fn atoms_of(clause: Select, out: &mut Vec<Select>) {
    match clause {
        Select::All(parts) | Select::Any(parts) => {
            for p in parts {
                atoms_of(*p, out);
            }
        }
        other => {
            let (atom, _) = atom(other);
            if !out.contains(&atom) {
                out.push(atom);
            }
        }
    }
}

/// The cases of a row: every assignment of its atomic clauses; one case without a clause when
/// the row names none.
fn cases(row: &Transition) -> Vec<Vec<(Select, bool)>> {
    let mut atoms: Vec<Select> = Vec::new();
    for clause in row.clauses() {
        atoms_of(clause, &mut atoms);
    }
    (0..1_u32 << atoms.len())
        .map(|bits| {
            atoms
                .iter()
                .enumerate()
                .map(|(i, a)| (*a, bits & (1 << i) != 0))
                .collect()
        })
        .collect()
}

/// Where a finding is: the row, the input when one is named, and the clauses of the case.
fn at(row: &Transition, on: Option<InputKind>, case: Case<'_>) -> String {
    let mut at = row.id.to_string();
    if let Some(on) = on {
        at = format!("{at} on {}", input(on));
    }
    for (clause, held) in case {
        let clause = selector(*clause).join(" ");
        at = format!("{at} {}{clause}", if *held { "if " } else { "unless " });
    }
    at
}

/// Every row of the table with each of its cases.
fn every_case() -> impl Iterator<Item = (&'static Transition, Vec<(Select, bool)>)> {
    TRANSITIONS
        .iter()
        .flat_map(|row| cases(row).into_iter().map(move |case| (row, case)))
}

/// The records of a row for one input in one case, in order: its records for every input and
/// every case, those for that input and those under the clause of that case.
fn records_at(row: &Transition, on: InputKind, case: Case<'_>) -> Vec<&'static Record> {
    fn walk(records: &'static [Record], on: InputKind, case: Case<'_>) -> Vec<&'static Record> {
        records
            .iter()
            .flat_map(|r| match r {
                Record::ForInput(input, inner) if *input == on => walk(inner, on, case),
                Record::If(clause, inner) | Record::IfReached(clause, inner)
                    if holds_in(*clause, case) =>
                {
                    walk(inner, on, case)
                }
                Record::ForInput(..) | Record::If(..) | Record::IfReached(..) => vec![],
                other => vec![other],
            })
            .collect()
    }
    walk(row.records, on, case)
}

/// The codes of `guard`, a reference resolved to the guards it names; the guards of a failing
/// row or of the row of an outcome are named by a word, since they depend on the input.
fn guard_codes(guard: Guard) -> Vec<String> {
    let codes = |guards: &[GuardId]| guards.iter().map(|g| g.code().id().to_owned()).collect();
    match guard {
        Guard::Check(guard) => vec![guard.code().id().to_owned()],
        Guard::ForInput(on, guard) => vec![format!("{}@{}", guard.code(), input(on))],
        Guard::OfRow(id) => row(id)
            .unwrap()
            .guards
            .iter()
            .flat_map(|g| guard_codes(*g))
            .collect(),
        Guard::OfFailingRow => vec!["failing_row".to_owned()],
        Guard::OfOutcomeRowExceptItems => vec!["outcome_row".to_owned()],
        Guard::Ready => codes(READY),
        Guard::HoldsTable => codes(HOLDS_TABLE),
        Guard::Subject => GateKind::ALL
            .iter()
            .flat_map(|kind| codes(subject_guards(*kind)))
            .collect(),
    }
}

fn precedence(before: Before) -> String {
    match before {
        Before::None => "-".to_owned(),
        Before::All => "all".to_owned(),
        Before::Rows(rows) => list(rows.iter().map(|row| row.id().to_owned()), " "),
    }
}

/// The names of an effect in the copy, `<input>/<effect>` for each effect of one input and
/// `if:<clause>/<effect>` for each effect of a condition. The match
/// names every effect, so a new effect fails to compile until the copy can name it.
fn effect(effect: Effect) -> Vec<String> {
    let name = match effect {
        Effect::CheckedOut => "checked_out",
        Effect::Released => "released",
        Effect::DispatchOpened => "dispatch_opened",
        Effect::DispatchClosed => "dispatch_closed",
        Effect::DispatchCancelled => "dispatch_cancelled",
        Effect::Hold(reason) => return vec![format!("hold:{}", reason.id())],
        Effect::HoldRemoved(reason) => return vec![format!("hold_removed:{}", reason.id())],
        Effect::NamedHoldRemoved => "named_hold_removed",
        Effect::HoldsCleared => "holds_cleared",
        Effect::AttemptPlusOne => "attempt_plus_one",
        Effect::RetriesPlusOne => "retries_plus_one",
        Effect::AgentQuestionsPlusOne => "agent_questions_plus_one",
        Effect::ItemsDueSet => "items_due_set",
        Effect::FailuresReset => "failures_reset",
        Effect::FailuresCounted => "failures_counted",
        Effect::HeadRecorded => "head_recorded",
        Effect::HeadPending => "head_pending",
        Effect::HeadPendingCleared => "head_pending_cleared",
        Effect::ChecksUpdated => "checks_updated",
        Effect::PendingChecksKept => "pending_checks_kept",
        Effect::SeenChecksKept => "seen_checks_kept",
        Effect::VerifiedHeadSet => "verified_head_set",
        Effect::VerifiedHeadCleared => "verified_head_cleared",
        Effect::MergeGateOpened => "merge_gate_opened",
        Effect::MergeGateWaived => "merge_gate_waived",
        Effect::MergeGateCleared => "merge_gate_cleared",
        Effect::PullRequestRecorded => "pull_request_recorded",
        Effect::PullRequestClosedKept => "pull_request_closed_kept",
        Effect::ClosedPullRequestRestored => "closed_pull_request_restored",
        Effect::ClosedPullRequestDropped => "closed_pull_request_dropped",
        Effect::PullRequestStepCompleted => "pull_request_step_completed",
        Effect::PullRequestPassCompleted => "pull_request_pass_completed",
        Effect::PullRequestPassCleared => "pull_request_pass_cleared",
        Effect::ChangedPathsRecorded => "changed_paths_recorded",
        Effect::ItemsReopened => "items_reopened",
        Effect::ReviewAbandoned => "review_abandoned",
        Effect::BaseResumed => "base_resumed",
        Effect::LeaseExtended => "lease_extended",
        Effect::Question(_) => "hold:question",
        Effect::StatusChangeHeld => "hold:reconciliation_required",
        Effect::NoUnitQuestionWithdrawn => "hold_removed:question",
        Effect::BaseMovedCleared => "base_moved_cleared",
        Effect::AwaitedLaneCleared => "awaited_lane_cleared",
        Effect::ReviewItemsConfirmed(kind) => {
            return vec![format!("review_items_confirmed:{}", kind.id())];
        }
        Effect::AttemptsReset => "attempts_reset",
        Effect::RetriesReset => "retries_reset",
        Effect::TurnsBelowLimit => "turns_below_limit",
        Effect::AwaitedLaneSet => "awaited_lane_set",
        Effect::OverlapsAccepted => "overlaps_accepted",
        Effect::NoUnitAcknowledged => "no_unit_acknowledged",
        Effect::ForInput(on, inner) => {
            let on = input(on);
            return inner
                .iter()
                .flat_map(|e| self::effect(*e))
                .map(|e| format!("{on}/{e}"))
                .collect();
        }
        Effect::If(clause, inner) => {
            let clause = selector(clause).join(" ");
            return inner
                .iter()
                .flat_map(|e| self::effect(*e))
                .map(|e| format!("if:{clause}/{e}"))
                .collect();
        }
    };
    vec![name.to_owned()]
}

/// The names of a clause of the selection in the copy: `<selector>`, `not:<selector>`,
/// `when:<condition>`, `unless:<condition>`, `not_row:<row>`, and `<input>/<clause>` for each
/// clause of one input.
fn selector(select: Select) -> Vec<String> {
    match select {
        Select::Is(s) => vec![s.id().to_owned()],
        Select::Not(s) => vec![format!("not:{}", s.id())],
        Select::When(c) => vec![format!("when:{}", c.id())],
        Select::Unless(c) => vec![format!("unless:{}", c.id())],
        Select::NotRow(row) => vec![format!("not_row:{}", row.id())],
        Select::ForInput(on, inner) => inner
            .iter()
            .flat_map(|clause| selector(*clause))
            .map(|clause| format!("{}/{clause}", input(on)))
            .collect(),
        Select::All(inner) | Select::Any(inner) => {
            let word = if matches!(select, Select::All(_)) {
                "all"
            } else {
                "any"
            };
            let parts: Vec<String> = inner.iter().flat_map(|c| selector(*c)).collect();
            vec![format!("{word}({})", parts.join(","))]
        }
    }
}

/// The line of a row of the table, in the form of the copy.
fn render(id: TransitionId) -> String {
    let row = row(id).unwrap();
    let every = effects_flat(row.effects);
    let holds = every
        .iter()
        .filter_map(|effect| effect.entered_hold().map(|reason| reason.id().to_owned()));
    let attempt = every.contains(&Effect::AttemptPlusOne);
    [
        format!("row {id}"),
        format!("from {}", set(row.from.iter().map(|s| source(*s)))),
        format!("input {}", set(row.input.iter().map(|i| input(*i)))),
        format!("guards {}", list(row.guards().flat_map(guard_codes), " ")),
        format!("before {}", precedence(row.before)),
        format!("to {}", set(row.to.iter().map(|t| target(*t)))),
        format!("holds {}", set(holds)),
        format!("attempt {}", if attempt { "yes" } else { "no" }),
        format!("records {}", list(row.records.iter().flat_map(record), " ")),
        format!(
            "effects {}",
            set(row.effects.iter().flat_map(|e| effect(*e)))
        ),
        format!(
            "selectors {}",
            set(row.selectors.iter().flat_map(|s| selector(*s)))
        ),
    ]
    .join(" | ")
}

#[test]
fn every_row_equals_its_row_in_the_specification() {
    // AC54: the same identifier, source states, inputs, targets and recorded events in the same
    // order, the holds and the attempt of the column To, the effects of the row (the column To
    // and the effects that its other columns write) and the clauses of its selection (the
    // conditions of the columns From and Input and the selectors of the column Guard).
    let expected = copy_of("row");
    let found: BTreeMap<String, String> = TransitionId::ALL
        .iter()
        .map(|id| (format!("row {id}"), render(*id)))
        .collect();
    let mut differences = Vec::new();
    for name in expected.keys().chain(found.keys()).collect::<BTreeSet<_>>() {
        if expected.get(name) != found.get(name) {
            differences.push(format!(
                "{name}:\n  spec: {:?}\n  core: {:?}",
                expected.get(name),
                found.get(name)
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// The kind of the event of the payload `P`.
fn kind<P: Payload>() -> EventKind {
    P::KIND
}

/// The implications of the test below, each with its name, whether its premise holds and
/// whether its conclusion holds, for the effects and the records of one case of a row.
fn implications(
    effects: &[Effect],
    all: &[&Record],
    result_row: bool,
    no_pull_request: bool,
    removes: bool,
) -> [(&'static str, bool, bool); 17] {
    let records = |kind: EventKind| all.contains(&&Record::Event(kind));
    let has = |effect: Effect| effects.contains(&effect);
    let holds = effects.iter().any(|e| e.entered_hold().is_some());
    [
        (
            "checkout_acquired: checked out",
            records(kind::<CheckoutAcquired>()),
            has(Effect::CheckedOut),
        ),
        (
            "checkout_released: released",
            records(kind::<CheckoutReleased>()),
            has(Effect::Released),
        ),
        (
            "step_started: dispatch opened",
            records(kind::<StepStarted>()),
            has(Effect::DispatchOpened),
        ),
        (
            "issue_blocked: a hold set",
            records(kind::<IssueBlocked>()),
            holds,
        ),
        (
            "a hold set: issue_blocked",
            holds,
            records(kind::<IssueBlocked>()),
        ),
        (
            "issue_unblocked: a hold removed",
            records(kind::<IssueUnblocked>()),
            removes,
        ),
        // R31 (#48, decided by the maintainer on 2026-12-19): every removal records
        // `hold_removed`, with `issue_unblocked` when it is the last.
        (
            "hold_removed: a hold removed",
            records(kind::<HoldRemoved>()),
            removes,
        ),
        (
            "issue_unblocked: hold_removed",
            records(kind::<IssueUnblocked>()),
            records(kind::<HoldRemoved>()),
        ),
        (
            "attempt_failed: attempt plus one",
            records(kind::<AttemptFailed>()),
            has(Effect::AttemptPlusOne),
        ),
        (
            "attempt plus one: attempt_failed",
            has(Effect::AttemptPlusOne),
            records(kind::<AttemptFailed>()),
        ),
        (
            "step_retried: retries plus one",
            records(kind::<StepRetried>()),
            has(Effect::RetriesPlusOne),
        ),
        (
            "lease_renewed: lease extended",
            records(kind::<LeaseRenewed>()),
            has(Effect::LeaseExtended),
        ),
        (
            "pull_request_opened: pull request recorded",
            records(kind::<PullRequestOpened>()),
            has(Effect::PullRequestRecorded),
        ),
        // A push before the pull request is observed is deferred: no pull request holds a head
        // (I55; #358, decided by the maintainer on 2026-12-17).
        (
            "pull_request_synchronized: head recorded",
            records(kind::<PullRequestSynchronized>()) && !no_pull_request,
            has(Effect::HeadRecorded),
        ),
        (
            "pull_request_closed: pull request kept and held",
            records(kind::<PullRequestClosed>()),
            has(Effect::PullRequestClosedKept) && has(Effect::Hold(HoldReason::PullRequestClosed)),
        ),
        (
            "pull_request_merged: holds cleared and closed pull request dropped",
            records(kind::<PullRequestMerged>()),
            has(Effect::HoldsCleared) && has(Effect::ClosedPullRequestDropped),
        ),
        (
            "a result row closes its own dispatch, any other row cancels it",
            has(Effect::DispatchClosed) || result_row,
            result_row && has(Effect::DispatchClosed) && !has(Effect::DispatchCancelled),
        ),
    ]
}

#[test]
fn the_events_a_row_records_imply_the_effects_that_they_report() {
    // A second guard of the effects, independent of the copy: an event reports a change of the
    // state, so the row that records it has the effect of that change, and an effect that only a
    // result or a failure causes comes with its event. Each case of a row is checked apart: the
    // records and the effects under a clause of the selection (I15) go together, condition by
    // condition.
    let mut wrong = Vec::new();
    for (row, case) in every_case() {
        let at = at(row, None, &case);
        // The effects and the records of the row for any of its inputs, in this case.
        let effects: Vec<Effect> = row
            .input
            .iter()
            .flat_map(|i| effects_at(row, *i, &case))
            .collect();
        let all: Vec<&Record> = row
            .input
            .iter()
            .flat_map(|i| records_at(row, *i, &case))
            .collect();
        let no_pull_request = row
            .selectors
            .contains(&Select::Not(SelectorId::PullRequestRecorded));
        // `issue_unblocked` is recorded under R31, when the input removed the last hold: the
        // row removes a hold in some case, or applies the row an observation selects (I53),
        // which removes the holds that row removes (I43, I48, I50).
        let removes = effects_flat(row.effects).iter().any(|e| {
            matches!(
                e,
                Effect::HoldRemoved(_) | Effect::NamedHoldRemoved | Effect::NoUnitQuestionWithdrawn
            )
        }) || records_flat(row.records).contains(&&Record::SelectedRow);
        let rules = implications(
            &effects,
            &all,
            row.prefix != Prefix::None,
            no_pull_request,
            removes,
        );
        for (rule, when, then) in rules {
            if when && !then {
                wrong.push(format!("{at}: {rule}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn result_rejected_is_recorded_for_a_refused_result_only() {
    // I28 and I29 record `result_rejected` for a result its step does not accept, and an
    // executor failure records `step_retried` or `step_failed` instead (R18, R23).
    let rejected = Record::Event(kind::<ResultRejected>());
    let mut wrong = Vec::new();
    for (row, case) in every_case() {
        for on in row.input {
            if records_at(row, *on, &case).contains(&&rejected)
                && !matches!(on, InputKind::Refused(_))
            {
                wrong.push(format!("{} on {}", row.id, input(*on)));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "result_rejected for an accepted input: {wrong:?}"
    );
}

/// The effects of a row for one input in one case: its effects for every input and every case,
/// those for that input and those under the clause of that case.
fn effects_at(row: &Transition, on: InputKind, case: Case<'_>) -> Vec<Effect> {
    fn walk(effects: &[Effect], on: InputKind, case: Case<'_>, found: &mut Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::ForInput(input, inner) if *input == on => walk(inner, on, case, found),
                Effect::If(clause, inner) if holds_in(*clause, case) => {
                    walk(inner, on, case, found);
                }
                Effect::ForInput(..) | Effect::If(..) => {}
                other => found.push(*other),
            }
        }
    }
    let mut found = Vec::new();
    walk(row.effects, on, case, &mut found);
    found
}

/// Pairs of effects that write the same field. A row holds both only where the pair is listed
/// in `ORDERED_PAIRS`, with the order in which `apply` (T15) applies them.
const CONFLICTING_PAIRS: &[(Effect, Effect)] = &[
    (Effect::HeadRecorded, Effect::ChecksUpdated),
    (Effect::HeadPending, Effect::HeadPendingCleared),
    (Effect::VerifiedHeadSet, Effect::VerifiedHeadCleared),
    (Effect::MergeGateWaived, Effect::MergeGateCleared),
    (Effect::MergeGateOpened, Effect::MergeGateWaived),
    (Effect::MergeGateOpened, Effect::MergeGateCleared),
    (
        Effect::PullRequestPassCompleted,
        Effect::PullRequestPassCleared,
    ),
    (Effect::CheckedOut, Effect::Released),
    (Effect::DispatchOpened, Effect::DispatchClosed),
    (Effect::DispatchOpened, Effect::DispatchCancelled),
    (Effect::DispatchClosed, Effect::DispatchCancelled),
    (
        Effect::ClosedPullRequestRestored,
        Effect::PullRequestClosedKept,
    ),
    (
        Effect::ClosedPullRequestRestored,
        Effect::ClosedPullRequestDropped,
    ),
];

/// The pairs of `CONFLICTING_PAIRS` that a row may hold, first applied first: I39 records the
/// head of a check run as `seen_checks` says, then updates `checks` with the run (R38), and I26
/// restores `closed_pull_request` as the pull request, then drops it.
const ORDERED_PAIRS: &[(Effect, Effect)] = &[
    (Effect::HeadRecorded, Effect::ChecksUpdated),
    (
        Effect::ClosedPullRequestRestored,
        Effect::ClosedPullRequestDropped,
    ),
];

#[test]
fn no_row_repeats_an_effect_or_writes_one_field_twice_out_of_a_stated_order() {
    let mut wrong = Vec::new();
    for row in TRANSITIONS {
        for (on, case) in row
            .input
            .iter()
            .flat_map(|i| cases(row).into_iter().map(move |case| (i, case)))
        {
            let at = at(row, Some(*on), &case);
            let effects = effects_at(row, *on, &case);
            for (i, a) in effects.iter().enumerate() {
                if effects.iter().skip(i + 1).any(|b| b == a) {
                    wrong.push(format!("{at}: {a:?} twice"));
                }
            }
            for (a, b) in CONFLICTING_PAIRS {
                if effects.contains(a) && effects.contains(b) && !ORDERED_PAIRS.contains(&(*a, *b))
                {
                    wrong.push(format!("{at}: {a:?} and {b:?}"));
                }
            }
            for reason in HoldReason::ALL {
                let pair = (Effect::Hold(reason), Effect::HoldRemoved(reason));
                if effects.contains(&pair.0) && effects.contains(&pair.1) {
                    wrong.push(format!("{at}: {pair:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Each ordered pair writes one field and is held by a row.
    for pair in ORDERED_PAIRS {
        assert!(CONFLICTING_PAIRS.contains(pair), "{pair:?}");
        assert!(
            TRANSITIONS.iter().any(|row| row
                .input
                .iter()
                .any(|i| effects_at(row, *i, &[]).contains(&pair.0)
                    && effects_at(row, *i, &[]).contains(&pair.1))),
            "{pair:?} is held by no row"
        );
    }
}

#[test]
fn every_identifier_has_one_row_in_the_order_of_the_tables() {
    let ids: Vec<TransitionId> = TRANSITIONS.iter().map(|row| row.id).collect();
    assert_eq!(ids, TransitionId::ALL);
}

#[test]
fn the_retired_row_and_the_project_rows_are_absent() {
    // The retired row I40 keeps its number and is absent; P1 to P17 are absent until R45 to R48
    // are built (plan rule 10, Table). A row chained or named by another row is a row of the
    // table, by its type, so neither is ever chained.
    let projects: Vec<String> = (1..=LAST_PROJECT_ROW).map(|k| format!("P{k}")).collect();
    assert_eq!(
        copy()["outside P1"],
        format!("outside {}", projects.join(" "))
    );
    assert_eq!(RETIRED, ["I40"]);
    for id in projects
        .iter()
        .map(String::as_str)
        .chain(RETIRED.iter().copied())
    {
        assert!(TransitionId::from_id(id).is_none(), "{id}");
    }
}

#[test]
fn no_row_names_its_own_guards() {
    for row in TRANSITIONS {
        for guard in row.guards {
            if let Guard::OfRow(id) = guard {
                assert_ne!(*id, row.id);
            }
        }
    }
}

/// The codes of section Errors of the copy, each with its severities.
fn errors() -> BTreeMap<String, BTreeSet<String>> {
    copy_of("code")
        .into_iter()
        .map(|(key, line)| {
            let code = key.split(' ').nth(1).unwrap().to_owned();
            let severities = line.split(" | ").nth(1).unwrap();
            (code, severities.split(' ').map(str::to_owned).collect())
        })
        .collect()
}

#[test]
fn every_guard_names_one_code_of_the_table_errors() {
    // AC55: one code per guard, by its type; that code is a code of the table.
    let errors = errors();
    for guard in GuardId::ALL {
        let code = guard.code();
        assert!(errors.contains_key(code.id()), "{guard}: {code}");
    }
    for rule in RuleId::ALL {
        let code = rule.code();
        assert!(errors.contains_key(code.id()), "{rule}: {code}");
    }
}

#[test]
fn a_rule_is_written_as_its_code() {
    // A named rule has no spelling of its own: a message that names it writes its code.
    for rule in RuleId::ALL {
        assert_eq!(rule.to_string(), rule.code().id());
    }
    assert_eq!(RuleId::HeadStale.to_string(), "head_stale");
}

#[test]
fn every_refused_or_recorded_code_is_produced_by_a_guard_or_a_rule() {
    // AC55: every code with the severity `refusal` or `recorded` is named by a guard or a named
    // rule. A selector has no code: its type has none.
    let produced: BTreeSet<String> = GuardId::ALL
        .iter()
        .map(|g| g.code().id().to_owned())
        .chain(RuleId::ALL.iter().map(|r| r.code().id().to_owned()))
        .collect();
    for (code, severities) in errors() {
        if severities.contains("refusal") || severities.contains("recorded") {
            assert!(produced.contains(&code), "{code} is produced by nothing");
        }
    }
}

#[test]
fn result_head_mismatch_is_the_code_of_the_guards_of_i10_and_i44_only() {
    let mut rows = BTreeSet::new();
    for row in TRANSITIONS {
        for guard in row.guards() {
            if let Guard::Check(guard) | Guard::ForInput(_, guard) = guard
                && guard.code().id() == RESULT_HEAD_MISMATCH.code().id()
            {
                rows.insert(row.id);
            }
        }
    }
    assert_eq!(rows, BTreeSet::from([TransitionId::I10, TransitionId::I44]));
}

#[test]
fn every_guard_is_used_by_a_row_by_readiness_or_by_the_subject_guards() {
    let mut used: BTreeSet<GuardId> = READY.iter().copied().collect();
    for kind in GateKind::ALL {
        used.extend(subject_guards(kind));
    }
    for row in TRANSITIONS {
        for guard in row.guards() {
            if let Guard::Check(guard) | Guard::ForInput(_, guard) = guard {
                used.insert(guard);
            }
        }
    }
    let all: BTreeSet<GuardId> = GuardId::ALL.iter().copied().collect();
    assert_eq!(used, all);
}

/// The order of a row identifier: its table, then its number.
fn order(id: TransitionId) -> (char, u32) {
    let (table, number) = id.id().split_at(1);
    (table.chars().next().unwrap(), number.parse().unwrap())
}

#[test]
fn each_named_condition_is_cited_by_exactly_the_places_of_its_column_cited_by() {
    // The rows that name a condition, the codes of the guards and rules that read it, and the
    // places outside the tables, equal the column Cited by of section Named conditions.
    let expected = copy_of("condition");
    for condition in ConditionId::ALL {
        let mut rows: Vec<TransitionId> = TRANSITIONS
            .iter()
            .filter(|row| row.conditions.contains(&condition))
            .map(|row| row.id)
            .collect();
        rows.sort_by_key(|id| order(*id));
        let codes = GuardId::ALL
            .iter()
            .filter(|g| g.condition() == Some(condition))
            .map(|g| g.code().id().to_owned())
            .chain(
                RuleId::ALL
                    .iter()
                    .filter(|r| r.condition() == Some(condition))
                    .map(|r| r.code().id().to_owned()),
            );
        let elsewhere = condition.cited_elsewhere();
        let line = [
            format!("condition {condition}"),
            format!(
                "rows {}",
                list(rows.iter().map(|id| id.id().to_owned()), " ")
            ),
            format!("errors {}", set(codes)),
            format!(
                "elsewhere {}",
                list(elsewhere.iter().map(|place| (*place).to_owned()), "; ")
            ),
        ]
        .join(" | ");
        assert_eq!(
            Some(&line),
            expected.get(&format!("condition {condition}")),
            "{condition}"
        );
    }
    assert_eq!(expected.len(), ConditionId::ALL.len());
}

#[test]
fn a_clause_reads_the_named_condition_it_names_and_a_selector_reads_none() {
    // `When` and `Unless` read their condition; a selector, the selection of another row and
    // the clauses of one input read none of their own.
    const INNER: &[Select] = &[Select::When(ConditionId::StaleHead)];
    let condition = ConditionId::StaleHead;
    assert_eq!(Select::When(condition).condition(), Some(condition));
    assert_eq!(Select::Unless(condition).condition(), Some(condition));
    for clause in [
        Select::Is(SelectorId::Held),
        Select::Not(SelectorId::Held),
        Select::NotRow(TransitionId::I4),
        Select::ForInput(InputKind::Chained, INNER),
    ] {
        assert_eq!(clause.condition(), None, "{clause:?}");
    }
}

#[test]
fn a_row_names_every_condition_its_selectors_and_guards_read() {
    for row in TRANSITIONS {
        let mut read: Vec<ConditionId> = Vec::new();
        for select in clauses(row.selectors) {
            read.extend(select.condition());
            if let Select::Is(selector) | Select::Not(selector) = select {
                read.extend(selector.conditions());
            }
        }
        read.extend(row.guards().filter_map(|g| match g {
            Guard::Check(guard) | Guard::ForInput(_, guard) => guard.condition(),
            _ => None,
        }));
        for condition in read {
            assert!(
                row.conditions.contains(&condition),
                "{}: {condition}",
                row.id
            );
        }
    }
}

#[test]
fn the_kinds_not_yet_registered_are_kinds_no_contract_holds() {
    // Each pending kind is replaced by the kind of its payload when its contract is added.
    for kind in pending::ALL {
        assert!(
            EVENTS.iter().all(|contract| contract.name != kind.id()),
            "{kind} is registered: use the kind of its payload"
        );
    }
}

fn class(class: GateClass) -> String {
    match class {
        GateClass::Kind(kind) => kind.id().to_owned(),
        GateClass::Merge(tier) => format!("merge:{tier}"),
        GateClass::Question(category) => format!("question:{category}"),
        GateClass::NoCoverageUnit => "question:needs_validation (no coverage unit)".to_owned(),
    }
}

fn decided(decision: Decision) -> &'static str {
    match decision {
        Decision::PersonGate => "person_gate",
        Decision::Waived => "waived",
        Decision::WaivedCritical => "waived_critical",
    }
}

#[test]
fn the_table_profiles_equals_its_table_in_the_specification() {
    let held: BTreeSet<&str> = NOT_HELD.iter().map(|(name, _)| *name).collect();
    let expected: Vec<String> = copy()
        .into_values()
        .filter(|line| line.starts_with("profile "))
        .filter(|line| {
            let classes = line.strip_prefix("profile ").unwrap().split(" | ").next();
            !held.contains(classes.unwrap())
        })
        .collect();
    let found: Vec<String> = PROFILES
        .iter()
        .map(|row| {
            let classes: Vec<String> = row.classes.iter().map(|c| class(*c)).collect();
            let decisions: Vec<&str> = row.decisions.iter().map(|d| decided(*d)).collect();
            format!("profile {} | {}", classes.join(" "), decisions.join(" "))
        })
        .collect();
    let expected: BTreeSet<String> = expected.into_iter().collect();
    let found: BTreeSet<String> = found.into_iter().collect();
    assert_eq!(found, expected);
}

#[test]
fn the_floor_is_a_person_gate_in_every_profile_and_no_row_holds_it() {
    for class in FLOOR {
        assert!(PROFILES.iter().all(|row| !row.classes.contains(class)));
        for profile in AutonomyProfile::ALL {
            assert_eq!(decision(*class, profile), Some(Decision::PersonGate));
        }
    }
    let small = GateClass::Merge(wayloop_schemas::state::RiskTier::Small);
    assert_eq!(
        decision(small, AutonomyProfile::Supervised),
        Some(Decision::PersonGate)
    );
    assert_eq!(
        decision(small, AutonomyProfile::Critical),
        Some(Decision::Waived)
    );
}

#[test]
fn the_cycle_phases_and_the_evidence_kinds_equal_their_tables() {
    let expected = copy();
    for row in CYCLE_PHASES {
        let checked = match row.checked_by {
            CheckedBy::Results(steps) => list(steps.iter().map(|s| s.id().to_owned()), " "),
            CheckedBy::Engine => "engine".to_owned(),
        };
        let line = [
            format!("phase {}", row.phase),
            format!(
                "states {}",
                list(row.states.iter().map(|s| s.id().to_owned()), " ")
            ),
            format!(
                "left {}",
                list(row.left_at.iter().map(|t| t.id().to_owned()), " ")
            ),
            format!("checked {checked}"),
        ]
        .join(" | ");
        assert_eq!(Some(&line), expected.get(&format!("phase {}", row.phase)));
    }
    assert_eq!(copy_of("phase").len(), CYCLE_PHASES.len());
    for kind in EvidenceKind::ALL {
        let render = |phase| match confirmation(kind, phase) {
            None => "-".to_owned(),
            Some(c) => {
                let who = match c.source {
                    wayloop_schemas::event::checklist::ConfirmationSource::Engine => "engine",
                    wayloop_schemas::event::checklist::ConfirmationSource::Agent => "agent",
                };
                let rows: Vec<&str> = c.at.iter().map(|t| t.id()).collect();
                [who, &rows.join(" ")].join(" ").trim().to_owned()
            }
        };
        let line = format!(
            "evidence {kind} | outside {} | review {}",
            render(CyclePhase::Development),
            render(CyclePhase::Review)
        );
        assert_eq!(
            Some(&line),
            expected.get(&format!("evidence {kind}")),
            "{kind}"
        );
        // The confirmation outside `review` is the same in every phase that holds the kind.
        assert_eq!(
            confirmation(kind, CyclePhase::Exploration),
            confirmation(kind, CyclePhase::Development)
        );
    }
}

/// Every clause of `selectors`, the clauses for one input included.
fn clauses(selectors: &[Select]) -> Vec<Select> {
    selectors
        .iter()
        .flat_map(|select| match select {
            Select::ForInput(_, inner) => clauses(inner),
            other => vec![*other],
        })
        .collect()
}

#[test]
fn rollback_blocked_is_no_category_yet_so_its_row_stays_not_held() {
    // The row of `rollback_blocked` is held once SPEC-0023 adds the category: this test fails
    // then, and the exemption of `NOT_HELD` is removed with it.
    use wayloop_schemas::state::QuestionCategory;
    assert!(
        QuestionCategory::ALL
            .iter()
            .all(|c| c.id() != "rollback_blocked")
    );
    assert_eq!(NOT_HELD.len(), 1);
}

// The selection of one row per state and input (R55; AC1 on the table, before the predicates of
// T15). Two rows that share a source state and an input must be told apart by their clauses or
// by their precedence. A clause excludes another when both cannot hold together: a selector and
// its negation, a condition and its negation, the selection of a row and that row, and the pairs
// of section Named conditions that never hold together.

/// The clauses of a row for one input: its clauses for every input and those for that input,
/// with the clauses a selector stands for, and the state as a clause.
fn clauses_at(row: &Transition, input: InputKind, state: Source) -> Vec<Select> {
    let mut found = Vec::new();
    for select in row.selectors {
        match select {
            Select::ForInput(on, inner) if *on == input => found.extend(clauses(inner)),
            Select::ForInput(..) => {}
            other => found.push(*other),
        }
    }
    let implied: Vec<Select> = found
        .iter()
        .flat_map(|select| match select {
            Select::Is(SelectorId::CheckRunAtThePullRequest) => vec![
                Select::Is(SelectorId::PullRequestRecorded),
                Select::Not(SelectorId::DispatchIsOpen),
                Select::Is(SelectorId::ObservedAtRecordedHead),
            ],
            Select::When(ConditionId::AtVerifiedHead | ConditionId::MovedAfterVerify) => {
                vec![Select::Unless(ConditionId::VerifiedHeadUnpublished)]
            }
            _ => vec![],
        })
        .collect();
    found.extend(implied);
    let at_pull_request = state == Source::Issue(IssueState::Step(IssueStep::PullRequest));
    found.push(if at_pull_request {
        Select::Is(SelectorId::AtPullRequest)
    } else {
        Select::Not(SelectorId::AtPullRequest)
    });
    found
}

/// Pairs of named conditions that never hold together (section Named conditions): at most one of
/// the three positions of `verified_head`, and a failed required check never with all of them
/// green.
const EXCLUSIVE_CONDITIONS: &[(ConditionId, ConditionId)] = &[
    (ConditionId::AtVerifiedHead, ConditionId::MovedAfterVerify),
    (
        ConditionId::AtVerifiedHead,
        ConditionId::VerifiedHeadUnpublished,
    ),
    (
        ConditionId::MovedAfterVerify,
        ConditionId::VerifiedHeadUnpublished,
    ),
    (
        ConditionId::RequiredChecksGreen,
        ConditionId::RequiredCheckFailed,
    ),
];

/// Where a head stands against the heads of the pull request (section Named conditions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    /// The recorded head, the last entry of `heads` (invariant 10).
    Recorded,
    /// A head of `heads` other than the recorded head.
    Earlier,
    /// A head not in `heads`.
    Outside,
}

/// The conclusion of a required check in `checks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Success,
    Failure,
    Pending,
}

/// The state that the named conditions of `EXCLUSIVE_CONDITIONS` read, small enough to
/// enumerate: an independent oracle of their definitions, so that a pair is exclusive only when
/// no state makes both hold.
#[derive(Debug, Clone, Copy)]
struct World {
    pull_request: bool,
    verified: Option<At>,
    observed: At,
    required: [Option<Run>; 2],
}

impl World {
    /// Every state, without the ones invariant 10 rules out: with no pull request, `heads` is
    /// empty, so every head is outside it.
    fn all() -> Vec<Self> {
        let at = [At::Recorded, At::Earlier, At::Outside];
        let runs = [
            None,
            Some(Run::Success),
            Some(Run::Failure),
            Some(Run::Pending),
        ];
        let mut all = Vec::new();
        for pull_request in [false, true] {
            for verified in [
                None,
                Some(At::Recorded),
                Some(At::Earlier),
                Some(At::Outside),
            ] {
                for observed in at {
                    for first in runs {
                        for second in runs {
                            let heads_empty = !pull_request
                                && (verified.is_some_and(|v| v != At::Outside)
                                    || observed != At::Outside);
                            if !heads_empty {
                                all.push(Self {
                                    pull_request,
                                    verified,
                                    observed,
                                    required: [first, second],
                                });
                            }
                        }
                    }
                }
            }
        }
        all
    }

    /// Whether the named condition holds, as section Named conditions defines it.
    fn holds(self, condition: ConditionId) -> bool {
        let required = self.required.iter().flatten();
        match condition {
            ConditionId::AtVerifiedHead => self.pull_request && self.verified == Some(At::Recorded),
            ConditionId::MovedAfterVerify => {
                self.pull_request && self.verified == Some(At::Earlier)
            }
            ConditionId::VerifiedHeadUnpublished => self.verified == Some(At::Outside),
            ConditionId::RequiredChecksGreen => required.clone().all(|r| *r == Run::Success),
            ConditionId::RequiredCheckFailed => required.clone().any(|r| *r == Run::Failure),
            ConditionId::StaleHead => self.observed == At::Earlier,
            ConditionId::NewHead => self.observed != At::Recorded,
            // Paired with no condition: add it to the model when a pair names it.
            ConditionId::AwaitingRequiredChecks => {
                panic!("awaiting_required_checks is not in the model of `World`; add it")
            }
        }
    }
}

#[test]
fn the_exclusive_conditions_never_hold_together_in_a_model_of_their_definitions() {
    for (p, q) in EXCLUSIVE_CONDITIONS {
        let both = World::all()
            .into_iter()
            .find(|w| w.holds(*p) && w.holds(*q));
        assert!(
            both.is_none(),
            "{} and {} hold together in {both:?}",
            p.id(),
            q.id()
        );
    }
}

/// Pairs of selectors that never hold together, by their definition: the recorded head is in
/// `heads`; a tally with a unit `uncovered` is not one without (I38). A lens still to vote
/// excludes a tally only at the last lens, a rule of `excluded_by_definition`.
const EXCLUSIVE_SELECTORS: &[(SelectorId, SelectorId)] = &[
    (
        SelectorId::ObservedAtRecordedHead,
        SelectorId::HeadNotInHeads,
    ),
    (SelectorId::TallyUncovered, SelectorId::TallyNeedsValidation),
];

/// Whether the clauses `a` and `b` of two rows never hold together.
fn exclusive(a: &[Select], b: &[Select]) -> bool {
    let has = |list: &[Select], clause: Select| list.contains(&clause);
    for x in a {
        let excluded = match *x {
            Select::Is(s) => {
                has(b, Select::Not(s))
                    || EXCLUSIVE_SELECTORS.iter().any(|(p, q)| {
                        (*p == s && has(b, Select::Is(*q))) || (*q == s && has(b, Select::Is(*p)))
                    })
            }
            Select::Not(s) => has(b, Select::Is(s)),
            Select::When(c) => {
                has(b, Select::Unless(c))
                    || EXCLUSIVE_CONDITIONS.iter().any(|(p, q)| {
                        (*p == c && has(b, Select::When(*q)))
                            || (*q == c && has(b, Select::When(*p)))
                    })
            }
            Select::Unless(c) => has(b, Select::When(c)),
            Select::NotRow(_) | Select::ForInput(..) | Select::All(_) | Select::Any(_) => false,
        };
        if excluded {
            return true;
        }
    }
    false
}

/// Whether the definitions of some selectors exclude the clauses at `state`: a check run that
/// decides nothing yet, or at an unpublished head (I51), against a decided run at a published
/// head; a run at a stale head against one at the recorded head or at a head not in `heads`; a
/// lens still to vote, or a tally with every unit `covered`, against the last lens with a unit
/// `uncovered` or `needs_validation`; at `merge` only, no failure against a failure; at `review`
/// only, the head of `verified_head` against another; the failure of the guards of G2 to G4 (G6)
/// against a row whose guards pass.
fn excluded_by_definition(
    a: &Transition,
    ca: &[Select],
    b: &Transition,
    cb: &[Select],
    state: Source,
) -> bool {
    let at = |step| state == Source::Issue(IssueState::Step(step));
    let decided = |c: &[Select]| {
        (c.contains(&Select::When(ConditionId::RequiredChecksGreen))
            || c.contains(&Select::When(ConditionId::RequiredCheckFailed)))
            && c.contains(&Select::Unless(ConditionId::VerifiedHeadUnpublished))
    };
    let last_lens_not_covered = |c: &[Select]| {
        c.contains(&Select::Is(SelectorId::LastLens))
            && (c.contains(&Select::Is(SelectorId::TallyUncovered))
                || c.contains(&Select::Is(SelectorId::TallyNeedsValidation)))
    };
    let pairs = |x: &[Select], y: &[Select]| {
        // I51 takes also green checks at `verified_head` before the `pull_request` step (#359):
        // a decided row excludes it when it needs that step done, a failure, or a head moved
        // after `verify`.
        (x.contains(&Select::Is(SelectorId::ChecksUndecidedOrStepPending))
            && decided(y)
            && (y.contains(&Select::Is(SelectorId::PullRequestStepDone))
                || y.contains(&Select::When(ConditionId::RequiredCheckFailed))
                || y.contains(&Select::When(ConditionId::MovedAfterVerify))))
            || (x.contains(&Select::When(ConditionId::StaleHead))
                && (y.contains(&Select::Is(SelectorId::ObservedAtRecordedHead))
                    || y.contains(&Select::Is(SelectorId::HeadNotInHeads))))
            || (x.contains(&Select::Is(SelectorId::LensPendingOrAllCovered))
                && last_lens_not_covered(y))
            || (at(IssueStep::Merge)
                && x.contains(&Select::Is(SelectorId::NoFailureAtMerge))
                && y.contains(&Select::When(ConditionId::RequiredCheckFailed)))
            || (at(IssueStep::Review)
                && x.contains(&Select::Is(SelectorId::ReviewAtVerifiedHead))
                && y.contains(&Select::Not(SelectorId::ObservedHeadIsVerified)))
    };
    let fails = |r: &Transition, other: &Transition| {
        r.selectors.contains(&Select::Is(SelectorId::GuardsFail)) && !other.guards.is_empty()
    };
    pairs(ca, cb) || pairs(cb, ca) || fails(a, b) || fails(b, a)
}

/// Whether `a` is evaluated before `b`, or `a` is selected only when `b` is not.
fn ordered(a: &Transition, b: &Transition) -> bool {
    let first = match a.before {
        Before::All => true,
        Before::Rows(rows) => rows.contains(&b.id),
        Before::None => false,
    };
    first || a.selectors.contains(&Select::NotRow(b.id))
}

#[test]
fn no_two_rows_select_the_same_state_and_input() {
    let mut overlaps = Vec::new();
    for (i, a) in TRANSITIONS.iter().enumerate() {
        for b in TRANSITIONS.iter().skip(i + 1) {
            if ordered(a, b) || ordered(b, a) {
                continue;
            }
            for state in a.from.iter().filter(|s| b.from.contains(s)) {
                for input in a.input {
                    for other in b.input.iter().filter(|o| *input == **o) {
                        let ca = clauses_at(a, *input, *state);
                        let cb = clauses_at(b, *other, *state);
                        if !exclusive(&ca, &cb)
                            && !exclusive(&cb, &ca)
                            && !excluded_by_definition(a, &ca, b, &cb, *state)
                        {
                            overlaps.push(format!(
                                "{} and {} at {} on {}",
                                a.id,
                                b.id,
                                source(*state),
                                input.id()
                            ));
                        }
                    }
                }
            }
        }
    }
    overlaps.dedup();
    assert!(overlaps.is_empty(), "{}", overlaps.join("\n"));
}

#[test]
fn checkout_held_carries_the_holder_and_the_end_of_its_lease() {
    // SPEC-0003 R10, table of the shapes of `found`: `{holder, lease_ends_at}`.
    use wayloop_core::state::codes::CHECKOUT_HELD;
    use wayloop_core::{Pointer, Reason};
    use wayloop_schemas::CheckoutHolder;
    let found: wayloop_schemas::time::Timestamp =
        serde_json::from_value(serde_json::json!("2026-11-30T10:00:00Z")).unwrap();
    let holder = CheckoutHolder {
        holder: wayloop_schemas::value::ActorId::new("agent-lane-1"),
        lease_ends_at: found,
    };
    let error = CHECKOUT_HELD.error("Held.", Pointer::root(), Reason::Conflict, &holder);
    assert_eq!(
        error.found(),
        Some(
            &serde_json::json!({"holder": "agent-lane-1", "lease_ends_at": "2026-11-30T10:00:00Z"})
        )
    );
}

#[test]
fn only_a_rejection_or_a_change_request_at_the_recorded_head_returns_a_merge_to_build() {
    // Section Gates and approval states: only an approval rejecting the merge gate, or a review
    // `changes_requested` at the recorded head, rejects it (I19); any other review has no effect
    // and is recorded as `input_ignored` with `no_effect`, the rule of section Input classes.
    use wayloop_schemas::event::machine::InputName;
    let i19 = row(TransitionId::I19).unwrap();
    let merge = Source::Issue(IssueState::Step(IssueStep::Merge));
    let approval = clauses_at(i19, InputKind::Input(InputName::Approval), merge);
    assert!(
        approval.contains(&Select::Not(SelectorId::DecisionApprove)),
        "I19 selects an approval that approves the merge gate: {approval:?}"
    );
    let review = InputKind::Input(InputName::PullRequestReviewSubmitted);
    let clauses = clauses_at(i19, review, merge);
    for needed in [
        SelectorId::ChangesRequested,
        SelectorId::ObservedAtRecordedHead,
    ] {
        assert!(
            clauses.contains(&Select::Is(needed)),
            "I19 selects a review without {}: {clauses:?}",
            needed.id()
        );
    }
    // No other row takes a review at `merge` but the stale one of I23.
    let others: Vec<TransitionId> = TRANSITIONS
        .iter()
        .filter(|r| {
            r.id != TransitionId::I19 && r.from.contains(&merge) && r.input.contains(&review)
        })
        .map(|r| r.id)
        .collect();
    assert_eq!(
        others,
        [TransitionId::I23],
        "rows that take a review at merge"
    );
    assert_eq!(RuleId::NoEffect.code().id(), "no_effect");
}

/// The rows that take `input` at `state`.
fn rows_taking(state: Source, input: InputKind) -> BTreeSet<TransitionId> {
    TRANSITIONS
        .iter()
        .filter(|row| row.from.contains(&state) && row.input.contains(&input))
        .map(|row| row.id)
        .collect()
}

#[test]
fn a_result_its_step_does_not_accept_is_recorded_by_i28_or_i29_only() {
    // AC60 (R18), on the table: a result of a kind or an outcome the step of its dispatch does
    // not accept reaches only I28 or I29, which record `executor_call_recorded` and then
    // `result_rejected`, and count a retry (I28) or hold the issue (I29); no row of an accepted
    // result takes it, and the kinds and outcomes each step accepts are those of the
    // introduction of the table Issue transitions.
    use wayloop_schemas::event::machine::{InputName, StepRetried};
    let completed = InputKind::StepResult(ResultOutcome::Completed);
    let question = InputKind::StepResult(ResultOutcome::QuestionRaised);
    let verification = InputKind::Input(InputName::VerificationResult);
    let refused_rows = BTreeSet::from([TransitionId::I28, TransitionId::I29]);
    let accepted_by: [(IssueStep, &[InputKind]); 8] = [
        (IssueStep::Claim, &[completed]),
        (IssueStep::Reanalysis, &[completed, question]),
        (IssueStep::CounterReview, &[completed, question]),
        (IssueStep::Checklist, &[completed, question]),
        (IssueStep::Build, &[completed, question]),
        (IssueStep::Verify, &[verification]),
        (IssueStep::Review, &[completed, question]),
        (IssueStep::PullRequest, &[completed]),
    ];
    // Every step from `claim` to `pull_request`, each once, in the order of the cycle.
    let steps: Vec<IssueStep> = accepted_by.iter().map(|(step, _)| *step).collect();
    let cycle: Vec<IssueStep> = IssueState::ALL
        .iter()
        .filter_map(|state| match state {
            IssueState::Step(step) if *step != IssueStep::Merge => Some(*step),
            _ => None,
        })
        .collect();
    assert_eq!(steps, cycle);
    for (step, accepted) in accepted_by {
        let state = Source::Issue(IssueState::Step(step));
        for result in ResultInput::ALL {
            assert_eq!(
                rows_taking(state, InputKind::Refused(result)),
                refused_rows,
                "{step} on refused:{}",
                result.input()
            );
        }
        for kind in [completed, question, verification] {
            let taken = !rows_taking(state, kind).is_empty();
            assert_eq!(taken, accepted.contains(&kind), "{step} on {}", input(kind));
        }
    }
    // I28 records the call of the executor before the rejection, counts a retry and reopens no
    // item; `step_retried` is for an `executor_failure` only.
    let i28 = row(TransitionId::I28).unwrap();
    assert!(!i28.effects.contains(&Effect::ItemsReopened));
    assert!(i28.effects.contains(&Effect::RetriesPlusOne));
    let call = Record::Event(kind::<ExecutorCallRecorded>());
    let rejected = Record::Event(kind::<ResultRejected>());
    let retried = Record::Event(kind::<StepRetried>());
    for result in ResultInput::ALL {
        let records = records_at(i28, InputKind::Refused(result), &[]);
        let first = |r: &Record| records.iter().position(|x| *x == r);
        assert!(
            first(&call) < first(&rejected) && first(&call).is_some(),
            "{records:?}"
        );
        assert!(!records.contains(&&retried), "{records:?}");
    }
    let failure = records_at(i28, InputKind::Input(InputName::ExecutorFailure), &[]);
    assert!(
        failure.contains(&&retried) && !failure.contains(&&rejected),
        "{failure:?}"
    );
    // I29 records `result_rejected` for a refused result only, never for an executor failure.
    let i29 = row(TransitionId::I29).unwrap();
    let failure = records_at(i29, InputKind::Input(InputName::ExecutorFailure), &[]);
    assert!(!failure.contains(&&rejected), "{failure:?}");
    // The outcomes of a `step_result` that the rows take are those of the table Inputs, as the
    // copy holds them: `completed` and `question_raised`, never `changes_requested`, which only
    // the engine records in `step_completed` (I14, I52).
    let accepted: BTreeSet<String> = TRANSITIONS
        .iter()
        .flat_map(|row| row.input.iter())
        .filter_map(|input| match input {
            InputKind::StepResult(outcome) => Some(outcome_id(*outcome).to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(
        format!("outcomes step_result | {}", set(accepted)),
        copy()["outcomes step_result"]
    );
}

/// The name of an outcome of a `step_result` in the copy. The match names every outcome, so a
/// new outcome fails to compile until the copy can name it.
fn outcome_id(outcome: ResultOutcome) -> &'static str {
    match outcome {
        ResultOutcome::Completed => "completed",
        ResultOutcome::QuestionRaised => "question_raised",
    }
}

#[test]
fn an_unlinked_pull_request_records_its_hold_once_and_chains_no_row_of_the_checks() {
    // I15: a pull request whose branch or body does not close the issue records
    // `reconciliation_required`, and `issue_blocked` when it enters the hold, which an issue
    // already held with `reconciliation_required` does not ((cc) of T7a, #515, decided by the
    // maintainer on 2026-12-28), and nothing more: no row of the checks, so no merge gate, and no
    // `issue_unblocked`.
    use wayloop_schemas::event::machine::{GateOpened, ReconciliationRequired};
    let i15 = row(TransitionId::I15).unwrap();
    let unlinked = Select::Not(SelectorId::PullRequestClosesIssue);
    let linked = Select::Is(SelectorId::PullRequestClosesIssue);
    let under = |clause: Select| -> Vec<Record> {
        i15.records
            .iter()
            .filter_map(|r| match r {
                Record::If(c, inner) if *c == clause => Some(inner.to_vec()),
                _ => None,
            })
            .flatten()
            .collect()
    };
    let when_unlinked = under(unlinked);
    let reconciliation = Record::Event(kind::<ReconciliationRequired>());
    assert_eq!(
        when_unlinked
            .iter()
            .filter(|r| **r == reconciliation)
            .count(),
        1
    );
    let blocked = [Record::Event(kind::<IssueBlocked>())];
    assert!(when_unlinked.iter().any(|r| matches!(
        r,
        Record::If(Select::Is(SelectorId::UnlinkedEntersHold), inner) if *inner == blocked
    )));
    for r in &when_unlinked {
        assert!(
            !matches!(r, Record::Chain(_) | Record::ChainOneOf(_)),
            "{r:?}"
        );
        assert_ne!(*r, Record::Event(kind::<GateOpened>()));
        assert_ne!(*r, Record::Event(kind::<IssueUnblocked>()));
    }
    // The row of the checks, which may open the merge gate, is chained only when it is linked.
    let when_linked = under(linked);
    assert!(when_linked.contains(&Record::ChainOneOf(&[
        TransitionId::I12,
        TransitionId::I16,
        TransitionId::I17,
        TransitionId::I20,
        TransitionId::I54
    ])));
    for r in i15.records {
        assert!(
            !matches!(r, Record::Chain(_) | Record::ChainOneOf(_)),
            "I15 chains a row outside its conditions: {r:?}"
        );
    }
}

#[test]
fn the_class_of_every_input_equals_the_table_inputs() {
    // R4, section Input classes: the column Class of the table Inputs, from the copy.
    let expected: BTreeSet<String> = copy()
        .into_values()
        .filter(|line| line.starts_with("input "))
        .collect();
    let found: BTreeSet<String> = InputName::ALL
        .iter()
        .map(|input| {
            let name = match input_class(*input) {
                InputClass::Command => "command",
                InputClass::Result => "result",
                InputClass::Observation => "observation",
            };
            format!("input {} | class {name}", input.id())
        })
        .collect();
    assert_eq!(found, expected);
}

/// The effects and the targets of a removal of the table Holds, in the form of the copy.
fn removal(removal: Removal) -> String {
    format!(
        "effects {} | to {}",
        set(removal.effects.iter().flat_map(|e| effect(*e))),
        set(removal.to.iter().map(|t| target(*t)))
    )
}

#[test]
fn the_table_holds_equals_its_table_in_the_specification() {
    // Table Holds and table Questions: for each reason, whether a person may remove it, and the
    // effects and the target of its removal; for each answer that changes the state, its
    // effects and its target (task T5).
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    for row in HOLDS {
        let line = format!(
            "hold {} | person {} | {}",
            row.reason.id(),
            if row.person_may_remove { "yes" } else { "no" },
            removal(row.removal)
        );
        found.insert(key(&line), line);
    }
    for row in ANSWERS {
        let question = match row.question {
            HeldQuestion::Of(category) => category.id(),
            HeldQuestion::NoCoverageUnit => "no_coverage_unit",
        };
        let option = row.option.map_or("any", |o| o.id());
        let line = format!("answer {question}:{option} | {}", removal(row.removal));
        found.insert(key(&line), line);
    }
    let mut expected = copy_of("hold");
    expected.extend(copy_of("answer"));
    assert_eq!(expected, found);
}
