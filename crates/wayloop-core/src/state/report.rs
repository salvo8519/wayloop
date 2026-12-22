//! The step report of a result of an executor step (SPEC-0002 R24, R68 to R70, R80, R83, R84,
//! R92 to R95, R97; #426, decided by the maintainer on 2026-12-21; task T6b): the facts it gives
//! the view of its input, the errors of its rejection, and the payloads of the events it
//! records. Each rule is read once here, from the contracts of `wayloop-schemas`, and the
//! predicates of section Checklists in [`checklist`](super::checklist) are the one reading of an
//! entry for the guard and for the error alike.
//!
//! Every scan is linear in the result and the checklist of its issue: the coverage of the task is
//! built once per result, the items of the issue are read by position, and no error copies a list
//! that grows with the input beyond the entries it names.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::artifact::Ruling;
use wayloop_schemas::event::checklist::{
    AgentIdentity, ChecklistItem, ChecklistItemChecked, ChecklistItemConfirmed,
    ChecklistItemRefuted, ChecklistItemsDefined, ConfirmationSource, DeclaredItem, EvidenceForm,
    ISSUE_ITEMS_MAX, ItemId, ItemTarget, Mark,
};
use wayloop_schemas::event::kinds::RulingRecorded;
use wayloop_schemas::event::values::{ItemCount, Questions};
use wayloop_schemas::event::{EventKind, Payload};
use wayloop_schemas::state::{CyclePhase, EvidenceKind};
use wayloop_schemas::{
    CHECKLIST_CONFIRMATION_MISSING, CHECKLIST_ITEM_INVALID, CHECKLIST_ITEMS_UNCHECKED,
    CONTEXT_NOT_FRESH, QUESTION_BELOW_THRESHOLD, QUESTION_LIMIT,
};

use super::checklist::{DeclaredDefect, answer_admitted, declared_defect, declares, phase_of};
use super::codes;
use super::decide::Input;
use super::model::{Issue, State};
use super::results::Reported;
use super::transitions::ResultOutcome;
use super::view::{Answer, ChecklistPart, Coverage, Declared, InputView, QuestionView, coverage};
use crate::{Code, Error, Pointer, Reason};

/// What the rules of a report read of the state once: the step and the agent of the open
/// dispatch, the coverage of the task, and the checks a `command` item may name.
struct Reading<'s> {
    step: IssueStep,
    issue: &'s Issue,
    coverage: Coverage,
    checks: &'s [wayloop_schemas::value::ToolName],
}

impl<'s> Reading<'s> {
    /// The reading of a result of the open dispatch of `issue`; none without one.
    fn of(state: &'s State, input: &Input, issue: &'s Issue) -> Option<Self> {
        let step = issue.stage.dispatch()?.step;
        let task = input
            .issue
            .and_then(|n| state.plan.tasks.get(&n))
            .and_then(|id| state.plan.items.get(id));
        Some(Self {
            step,
            issue,
            coverage: task.map(|t| coverage(state, t)).unwrap_or_default(),
            checks: state
                .policy
                .as_ref()
                .map_or(&[], |p| p.rules.verify_checks.items()),
        })
    }

    /// The pointer, under the declared item, of the first part of `target` that the task or the
    /// policy does not admit (section Checklists, Targets; R97): the target member, or a unit of
    /// `covers`; none when it is admitted. A `command` item names a check of `verify_checks`, a
    /// `requirement` item a cited requirement or a coverage unit of the task, and each unit of
    /// `covers` is a coverage unit of the task; a path and a test are any of the project.
    fn target_defect(&self, target: &ItemTarget) -> Option<Pointer> {
        let member = Pointer::root().join(ItemTarget::target_member(target.kind));
        let admitted = match target.kind {
            EvidenceKind::Command => target
                .check
                .as_ref()
                .is_some_and(|c| self.checks.binary_search(c).is_ok()),
            EvidenceKind::Requirement => target.requirement.as_ref().is_some_and(|r| {
                self.coverage.requirements.contains(r.as_str())
                    || self.coverage.units.contains(r.as_str())
            }),
            EvidenceKind::File | EvidenceKind::Test => true,
        };
        if !admitted {
            return Some(member);
        }
        let covers = target.covers.as_ref().map_or(&[][..], |c| c.items());
        covers
            .iter()
            .position(|unit| !self.coverage.units.contains(unit.as_str()))
            .map(|j| Pointer::root().join("covers").join_index(j))
    }

    /// The view of the declared item `item` (R68).
    fn declared(&self, item: &DeclaredItem) -> Declared {
        Declared {
            phase: item.target.phase,
            kind: item.target.kind,
            target_admitted: self.target_defect(&item.target).is_none(),
            checked: item.evidence.is_some(),
        }
    }

    /// The kind of the item at `at`, when the issue defines it.
    fn kind_at(&self, at: usize) -> Option<EvidenceKind> {
        self.issue.items.get(at).map(|item| item.kind)
    }
}

/// The position of the item `id` in the checklist: `C<k>` at `k - 1`.
fn position(id: ItemId) -> usize {
    usize::try_from(id.number().get())
        .unwrap_or(usize::MAX)
        .saturating_sub(1)
}

/// The identifier of the item at the position `at`.
fn id_at(at: usize) -> Option<ItemId> {
    u32::try_from(at.saturating_add(1))
        .ok()
        .and_then(ItemId::from_number)
}

/// The answer that a mark gives.
const fn answer_of(mark: Mark) -> Answer {
    match mark {
        Mark::Checked => Answer::Check,
        Mark::Confirmed => Answer::Confirm,
        Mark::Refuted => Answer::Refute,
    }
}

/// The items that agents declared for the issue: every item but those that the engine derives
/// for the phase `review` (R92, Q71).
fn agent_items(issue: &Issue) -> usize {
    issue
        .items
        .iter()
        .filter(|item| item.phase != CyclePhase::Review)
        .count()
}

/// Whether the declared items of `reported` would bring the items that agents declared for the
/// issue above [`ISSUE_ITEMS_MAX`] (R92), and the count they would reach.
fn over_bound(issue: &Issue, reported: &Reported) -> (bool, usize) {
    let total = agent_items(issue).saturating_add(reported.report.declared.len());
    (total > ISSUE_ITEMS_MAX, total)
}

/// The checklist part of `reported` in the view of its input (R68 to R70, R92).
fn checklist_part(reading: &Reading<'_>, reported: &Reported) -> ChecklistPart {
    let report = &reported.report;
    let declared: Vec<Declared> = report
        .declared
        .iter()
        .map(|d| reading.declared(d))
        .collect();
    let answers: Vec<(usize, Answer)> = report
        .marks
        .items()
        .iter()
        .map(|m| (position(m.item), answer_of(m.mark)))
        .collect();
    let forms = report
        .declared
        .iter()
        .all(|d| d.evidence.as_ref().is_none_or(|e| e.fits(d.target.kind)))
        && report.marks.items().iter().all(|m| {
            m.evidence
                .as_ref()
                .is_none_or(|e| reading.kind_at(position(m.item)).is_none_or(|k| e.fits(k)))
        });
    ChecklistPart {
        declared,
        answers,
        malformed: !forms || over_bound(reading.issue, reported).0,
    }
}

/// The coverage units of the task that no `covers` of a `test` item of `development` names,
/// then the cited requirements without acceptance criteria that no `requirement` item of
/// `development` targets, in the checklist of the issue after the result (R24 as amended, R97),
/// each in code point order.
fn uncovered(reading: &Reading<'_>, reported: &Reported) -> (Vec<String>, Vec<String>) {
    let existing = reading
        .issue
        .items
        .iter()
        .zip(&reading.issue.item_targets)
        .filter(|(item, _)| item.state != super::view::ItemState::Dropped)
        .map(|(_, target)| target);
    let declared = reported.report.declared.iter().map(|d| &d.target);
    let mut covered: BTreeSet<&str> = BTreeSet::new();
    let mut targeted: BTreeSet<&str> = BTreeSet::new();
    for target in existing
        .chain(declared)
        .filter(|t| t.phase == CyclePhase::Development)
    {
        if let Some(covers) = &target.covers {
            covered.extend(
                covers
                    .items()
                    .iter()
                    .map(wayloop_schemas::value::CoverageUnit::as_str),
            );
        }
        if let Some(requirement) = &target.requirement {
            targeted.insert(requirement.as_str());
        }
    }
    let units = reading
        .coverage
        .units
        .iter()
        .filter(|u| !covered.contains(u.as_str()))
        .cloned()
        .collect();
    let requirements = reading
        .coverage
        .bare()
        .filter(|r| !targeted.contains(r.as_str()))
        .cloned()
        .collect();
    (units, requirements)
}

/// The facts of a step report in the view of its input (R24, R68 to R70, R83, R84, R92 to R95):
/// its context against the dispatch it answers, its checklist part, whether its objections are
/// ruled, whether the checklist after a result of `checklist` covers the task, and its question.
pub(super) fn project(
    state: &State,
    input: &Input,
    issue: &Issue,
    reported: &Reported,
    out: &mut InputView,
) {
    let Some(reading) = Reading::of(state, input, issue) else {
        return;
    };
    let report = &reported.report;
    out.context_fresh = input.dispatch.as_ref() == Some(&report.context);
    out.checklist = checklist_part(&reading, reported);
    out.objections_ruled = unruled(reported).next().is_none();
    out.cited_requirements_listed = reading.step != IssueStep::Checklist || {
        let (units, requirements) = uncovered(&reading, reported);
        units.is_empty() && requirements.is_empty()
    };
    let min = state
        .settings
        .as_ref()
        .map(|s| s.limits.question_min_redo_turns.get());
    out.question = report.question.as_ref().map(|q| QuestionView {
        category: q.0.category,
        valid: missing_members(&q.0).is_empty(),
        redo_turns_at_threshold: q
            .0
            .redo_turns
            .zip(min)
            .is_some_and(|(given, min)| given.get() >= min),
    });
}

/// The positions of the objections without a ruling, which stand only when the result raises a
/// question (R24); none for a result of another step.
fn unruled(reported: &Reported) -> impl Iterator<Item = usize> + '_ {
    let raised = reported.outcome == ResultOutcome::QuestionRaised;
    reported
        .objections
        .iter()
        .flatten()
        .enumerate()
        .filter(move |(_, o)| !raised && o.ruling.is_none())
        .map(|(i, _)| i)
}

/// The members of a question that SPEC-0007 R1 requires and the question leaves out: its
/// options, with their cost, and its recommendation; its context, the text, is required by its
/// schema (R95).
fn missing_members(question: &wayloop_schemas::event::machine::Question) -> Vec<&'static str> {
    let mut out = Vec::new();
    if question.options.is_empty() {
        out.push("options");
    }
    if question.recommendation.is_none() {
        out.push("recommendation");
    }
    out
}

/// The pointer `/<member>` of the result.
fn at(member: &str) -> Pointer {
    Pointer::root().join(member)
}

/// The errors of the rejection of `reported` with `code` (section Errors), at the places of the
/// result they concern; none for a code that a step report does not give.
#[must_use]
pub fn rejection_errors(
    state: &State,
    input: &Input,
    issue: &Issue,
    reported: &Reported,
    code: &Code,
) -> Option<Vec<Error>> {
    let reading = Reading::of(state, input, issue)?;
    let report = &reported.report;
    if *code == CONTEXT_NOT_FRESH {
        return Some(vec![Error::new(
            code.clone(),
            "The context of the result is not the dispatch it answers.",
            at("context"),
            Reason::Conflict,
        )]);
    }
    if code == CHECKLIST_ITEM_INVALID.code() {
        return Some(invalid_entries(&reading, reported));
    }
    if *code == CHECKLIST_ITEMS_UNCHECKED {
        return Some(vec![
            Error::new(
                code.clone(),
                "The result leaves an item of the phase of its step unchecked.",
                Pointer::root(),
                Reason::Missing,
            )
            .with_expected(unchecked(&reading, reported)),
        ]);
    }
    if *code == CHECKLIST_CONFIRMATION_MISSING {
        return Some(vec![
            Error::new(
                code.clone(),
                "The result does not answer every item due at its dispatch of review.",
                at("marks"),
                Reason::Missing,
            )
            .with_expected(unanswered(&reading, reported)),
        ]);
    }
    if *code == codes::OBJECTION_UNRULED {
        let pointers: Vec<Pointer> = unruled(reported)
            .map(|i| at("objections").join_index(i))
            .collect();
        return Some(vec![
            Error::new(
                code.clone(),
                "An objection has no ruling, and the result raises no question.",
                at("objections"),
                Reason::Missing,
            )
            .with_pointers(pointers),
        ]);
    }
    if *code == codes::CHECKLIST_INCOMPLETE {
        let (units, requirements) = uncovered(&reading, reported);
        return Some(vec![
            Error::new(
                code.clone(),
                "The checklist does not cover every coverage unit and every cited requirement \
                 without acceptance criteria of the task.",
                at("declared"),
                Reason::Missing,
            )
            .with_expected(units.into_iter().chain(requirements)),
        ]);
    }
    let question = &report.question.as_ref()?.0;
    if *code == codes::QUESTION_INVALID {
        return Some(vec![
            Error::new(
                code.clone(),
                "The question has no options with their cost or no recommendation.",
                at("question"),
                Reason::Missing,
            )
            .with_expected(missing_members(question)),
        ]);
    }
    if code == QUESTION_BELOW_THRESHOLD.code() {
        let given = question.redo_turns?;
        return Some(vec![QUESTION_BELOW_THRESHOLD.error(
            "The question costs fewer turns to redo than limits.question_min_redo_turns.",
            at("question").join("redo_turns"),
            Reason::Range,
            &given,
        )]);
    }
    if code == QUESTION_LIMIT.code() {
        return Some(vec![QUESTION_LIMIT.error(
            "The issue has reached limits.questions_per_issue questions of this category.",
            at("question").join("category"),
            Reason::Range,
            &Questions::new(issue.agent_questions),
        )]);
    }
    None
}

/// The identifiers of the items of `items_due` of the dispatch of `review` that the result
/// answers neither `confirmed` nor `refuted` (R70).
fn unanswered(reading: &Reading<'_>, reported: &Reported) -> Vec<String> {
    let answered: BTreeSet<usize> = reported
        .report
        .marks
        .items()
        .iter()
        .filter(|m| matches!(m.mark, Mark::Confirmed | Mark::Refuted))
        .map(|m| position(m.item))
        .collect();
    reading
        .issue
        .items_due
        .iter()
        .filter(|at| !answered.contains(at))
        .filter_map(|at| id_at(*at))
        .map(|id| id.to_string())
        .collect()
}

/// The identifiers of the items of the phase of the step that the result leaves unchecked
/// (R69): items of the issue left open, then declared items without their check, under the
/// identifiers they would take.
fn unchecked(reading: &Reading<'_>, reported: &Reported) -> Vec<String> {
    let Some(phase) = phase_of(reading.step) else {
        return Vec::new();
    };
    let checked: BTreeSet<usize> = reported
        .report
        .marks
        .items()
        .iter()
        .filter(|m| m.mark == Mark::Checked)
        .map(|m| position(m.item))
        .collect();
    let items = &reading.issue.items;
    let open = items.iter().enumerate().filter(|(at, item)| {
        item.phase == phase && item.state == super::view::ItemState::Open && !checked.contains(at)
    });
    let declared = reported
        .report
        .declared
        .iter()
        .enumerate()
        .filter(|(_, d)| d.target.phase == phase && d.evidence.is_none())
        .map(|(j, _)| items.len().saturating_add(j));
    open.map(|(at, _)| at)
        .chain(declared)
        .filter_map(id_at)
        .map(|id| id.to_string())
        .collect()
}

/// An error of `checklist_item_invalid` at `pointer`, with no `expected` and no `found`.
fn invalid(message: &str, pointer: Pointer, reason: Reason) -> Error {
    Error::new(
        CHECKLIST_ITEM_INVALID.code().clone(),
        message,
        pointer,
        reason,
    )
}

/// The errors of `checklist_item_invalid` (R68, R92, R97; section Errors): the bound of the
/// declared items, then one error for each entry that section Checklists does not admit, at the
/// pointer of the entry, by the first rule it breaks.
fn invalid_entries(reading: &Reading<'_>, reported: &Reported) -> Vec<Error> {
    let mut out = Vec::new();
    let (over, total) = over_bound(reading.issue, reported);
    if over {
        out.push(CHECKLIST_ITEM_INVALID.error(
            "The declared items would bring the items of the issue above ISSUE_ITEMS_MAX.",
            at("declared"),
            Reason::Length,
            &ItemCount::new(u64::try_from(total).unwrap_or(u64::MAX)),
        ));
    }
    declared_errors(reading, reported, &mut out);
    mark_errors(reading, reported, &mut out);
    out
}

/// The errors of the declared items of `reported` that section Checklists does not admit, one
/// per item, by the first rule it breaks (R68, R92, R97).
fn declared_errors(reading: &Reading<'_>, reported: &Reported, out: &mut Vec<Error>) {
    let step = reading.step;
    for (i, item) in reported.report.declared.iter().enumerate() {
        let here = at("declared").join_index(i);
        let form = item
            .evidence
            .as_ref()
            .filter(|e| !e.fits(item.target.kind))
            .map(|_| EvidenceForm::of(item.target.kind));
        match (declared_defect(step, &reading.declared(item)), form) {
            (Some(DeclaredDefect::Phase), _) => {
                let phases = CyclePhase::ALL
                    .iter()
                    .filter(|p| declares(step, **p))
                    .map(|p| p.id());
                out.push(
                    invalid(
                        "The step may not declare an item of this phase.",
                        here.join("phase"),
                        Reason::Enum,
                    )
                    .with_expected(phases),
                );
            }
            (Some(DeclaredDefect::Unchecked), _) => out.push(invalid(
                "An item of this phase is checked in the result that declares it.",
                here,
                Reason::Missing,
            )),
            (Some(DeclaredDefect::CheckedOutOfPhase), _) => out.push(invalid(
                "The step does not check the items of this phase.",
                here.join("evidence"),
                Reason::Conflict,
            )),
            (_, Some(form)) => out.push(
                invalid(
                    "The evidence is not of the form of the kind of the item.",
                    here.join("evidence").join("form"),
                    Reason::Enum,
                )
                .with_expected([form.id()]),
            ),
            (Some(DeclaredDefect::Target), None) => {
                let part = reading
                    .target_defect(&item.target)
                    .unwrap_or_else(Pointer::root);
                out.push(invalid(
                    "The task or the policy does not admit this target.",
                    part.under(&here),
                    Reason::Requires,
                ));
            }
            (None, None) => {}
        }
    }
}

/// The errors of the marks of `reported` that section Checklists does not admit, one per mark:
/// an act the item does not admit (`state`), or evidence of another form (`enum`).
fn mark_errors(reading: &Reading<'_>, reported: &Reported, out: &mut Vec<Error>) {
    let (step, issue) = (reading.step, reading.issue);
    for (i, mark) in reported.report.marks.items().iter().enumerate() {
        let here = at("marks").join_index(i);
        let at_item = position(mark.item);
        let form = mark
            .evidence
            .as_ref()
            .zip(reading.kind_at(at_item))
            .filter(|(e, kind)| !e.fits(*kind))
            .map(|(_, kind)| EvidenceForm::of(kind));
        if !answer_admitted(
            &issue.items,
            &issue.items_due,
            step,
            at_item,
            answer_of(mark.mark),
        ) {
            out.push(invalid(
                "The rules of section Checklists do not let the result act on this item so.",
                here.join("item"),
                Reason::State,
            ));
        } else if let Some(form) = form {
            out.push(
                invalid(
                    "The evidence is not of the form of the kind of the item.",
                    here.join("evidence").join("form"),
                    Reason::Enum,
                )
                .with_expected([form.id()]),
            );
        }
    }
}

/// The payloads of the `ruling_recorded` events of `reported`, in order (R80, R94): its
/// `rulings`, then the ruling of each objection, in the order of the objections.
pub fn rulings(reported: &Reported) -> impl Iterator<Item = (EventKind, Value)> + '_ {
    let own = reported.report.rulings.iter();
    let objections = reported
        .objections
        .iter()
        .flatten()
        .filter_map(|o| o.ruling.as_ref());
    own.chain(objections).map(|ruling: &Ruling| {
        (
            RulingRecorded::KIND,
            json!(RulingRecorded {
                ruling: ruling.clone()
            }),
        )
    })
}

/// The checklist events of `reported`, a result of `step` by `agent` on `issue`, in the three
/// groups of R92: `checklist_items_defined` for the declared items, from the next free
/// identifier; by identifier, `checklist_item_checked` or `checklist_item_confirmed` for each item
/// the result checks or confirms, a declared item with `evidence` checked under its new
/// identifier; by identifier, `checklist_item_refuted` for each item it refutes.
#[must_use]
pub fn checklist_events(
    issue: &Issue,
    step: IssueStep,
    agent: Option<&AgentIdentity>,
    reported: &Reported,
) -> Vec<(EventKind, Value)> {
    let report = &reported.report;
    let first = issue.items.len();
    let mut out = Vec::new();
    let defined: Vec<ChecklistItem> = report
        .declared
        .iter()
        .enumerate()
        .filter_map(|(j, d)| {
            Some(ChecklistItem {
                id: id_at(first.saturating_add(j))?,
                target: d.target.clone(),
            })
        })
        .collect();
    if !defined.is_empty() {
        out.push((
            ChecklistItemsDefined::KIND,
            json!(ChecklistItemsDefined { items: defined }),
        ));
    }
    let checked = |item: ItemId, evidence: &wayloop_schemas::event::checklist::CheckEvidence| {
        (
            ChecklistItemChecked::KIND,
            json!(ChecklistItemChecked {
                item,
                step,
                by: agent.cloned(),
                evidence: evidence.clone(),
            }),
        )
    };
    for mark in report.marks.items() {
        match (mark.mark, &mark.evidence) {
            (Mark::Checked, Some(evidence)) => out.push(checked(mark.item, evidence)),
            (Mark::Confirmed, _) => out.push((
                ChecklistItemConfirmed::KIND,
                json!(ChecklistItemConfirmed {
                    item: mark.item,
                    source: ConfirmationSource::Agent,
                    by: agent.cloned(),
                    head_sha: None,
                }),
            )),
            (Mark::Checked | Mark::Refuted, _) => {}
        }
    }
    for (j, d) in report.declared.iter().enumerate() {
        if let (Some(evidence), Some(id)) = (&d.evidence, id_at(first.saturating_add(j))) {
            out.push(checked(id, evidence));
        }
    }
    for mark in report.marks.items() {
        if let (Mark::Refuted, Some(reason), Some(by)) = (mark.mark, &mark.reason, agent) {
            out.push((
                ChecklistItemRefuted::KIND,
                json!(ChecklistItemRefuted {
                    item: mark.item,
                    by: by.clone(),
                    reason: reason.clone(),
                }),
            ));
        }
    }
    out
}
