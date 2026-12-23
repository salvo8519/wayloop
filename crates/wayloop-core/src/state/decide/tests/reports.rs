//! The tests of `decide` for the results of the executor steps other than `verify` (task T6b,
//! second part, Tests first): the cases of AC1 for the rows I6 to I9 and I27, with the
//! exclusivity of their selectors, and AC26 (its checklist and counter-review clauses), AC27 and
//! AC102 (the skip of `counter_review`), AC98, AC110 (its result clauses), AC113, AC114, AC118
//! (its clauses of the steps before `review`), AC126 (its clauses of `build`), AC127, AC129 and
//! AC130. The clauses of these criteria on `review`, `verify`, the refutations of I52 and the
//! schema of a result document belong to the rows and the contracts that decide them.

use serde_json::{Value, json};
use wayloop_schemas::IssueStep;
use wayloop_schemas::event::machine::InputName;
use wayloop_schemas::event::{Event, EventPayload};
use wayloop_schemas::hash::{DispatchRef, Sha256};
use wayloop_schemas::result::{Objection, StepReport};
use wayloop_schemas::state::{HoldReason, IssueState, RiskTier};

use super::super::super::config::LimitKey;
use super::super::super::results::{Body, Reported};
use super::super::super::rules::Cycle;
use super::super::super::transitions::{ResultOutcome, TransitionId};
use super::super::super::view::{ItemState, ItemView};
use super::super::decide;
use super::steps::{call, result_of};
use super::{
    ISSUE, Ledger, SESSION_A, accepted, answer, at, claim, configuration, issue_state, items,
    kinds, ledger_of, number, payload, selected, step,
};

/// A commit of the tests.
pub(crate) fn sha(c: char) -> String {
    c.to_string().repeat(40)
}

/// The evidence of a check of an item of the kind `kind` (table Evidence kinds).
pub(crate) fn evidence(kind: &str) -> Value {
    match kind {
        "test" => json!({"form": "red_commit", "red_commit": sha('b')}),
        "requirement" => json!({"form": "citations", "citations":
            [{"role": "code", "file": "src/lib.rs", "line": 1, "end_line": 2}]}),
        _command_or_file => json!({"form": "head_sha", "head_sha": sha('a')}),
    }
}

/// A ruling named `decision`.
pub(crate) fn ruling(decision: &str) -> Value {
    json!({"decision": decision, "reason": "The plan says so.", "cost_if_wrong": "One turn."})
}

/// A question of `category`, with its options and its recommendation, and `redo_turns` when
/// given.
pub(crate) fn question(category: &str, redo_turns: Option<u64>) -> Value {
    let mut q = json!({"category": category, "text": "Which store keeps the entries?",
        "options": ["files: one turn", "database: two turns"],
        "recommendation": "files: one turn"});
    if let Some(turns) = redo_turns {
        q["redo_turns"] = json!(turns);
    }
    q
}

/// The step report of the document `document`, the context of the dispatch `context` unless it
/// names one, with no ruling, item or mark unless it gives them.
pub(crate) fn report(context: &DispatchRef, document: &Value) -> StepReport {
    let mut full = json!({"context": context, "rulings": [], "declared": [], "marks": []});
    if let (Some(full), Some(given)) = (full.as_object_mut(), document.as_object()) {
        for (key, value) in given {
            full.insert(key.clone(), value.clone());
        }
    }
    serde_json::from_value(full).unwrap()
}

/// A step report of the dispatch `context` with the outcome `outcome`, the members of
/// `document`, and the objections of `counter_review` when given.
pub(crate) fn reported(
    context: &DispatchRef,
    outcome: ResultOutcome,
    document: &Value,
    objections: Option<Value>,
) -> Body {
    Body::Report(Box::new(Reported {
        outcome,
        report: report(context, document),
        objections: objections.map(|o| serde_json::from_value::<Vec<Objection>>(o).unwrap()),
    }))
}

/// The dispatch of the event `started`.
fn dispatch_of(started: &Event<EventPayload>) -> DispatchRef {
    DispatchRef::new(started.hash.clone())
}

/// The `step_result` of the dispatch `started`, with `outcome`, the members of `document` and
/// the objections when given, carrying an executor call of its step.
pub(crate) fn result(
    started: &Event<EventPayload>,
    outcome: ResultOutcome,
    document: &Value,
    objections: Option<Value>,
) -> super::super::Input {
    let dispatch = dispatch_of(started);
    let step = payload(started)["step"].as_str().unwrap().to_owned();
    result_of(
        dispatch.clone(),
        InputName::StepResult,
        reported(&dispatch, outcome, document, objections),
        Some(call(&step)),
    )
}

/// The ledger of an area of `tier`, `limits` given, with the issue claimed by the agent
/// `(claude, agent-1)` in the session A, its `claim` completed, and at `to`.
pub(crate) fn at_step(to: IssueStep, tier: RiskTier, limits: &[(LimitKey, u64)]) -> Ledger {
    let mut c = configuration(limits);
    c.policy.get_or_insert_default().areas = Some(vec![
        serde_json::from_value(json!({"name": "core", "paths": ["src/"], "tier": tier})).unwrap(),
    ]);
    let mut ledger = ledger_of(&c, &items());
    let first = claim(&mut ledger, SESSION_A);
    accepted(&mut ledger, &first);
    let input = step(&mut ledger, IssueStep::Claim, None);
    let started = accepted(&mut ledger, &input);
    answer(&mut ledger, SESSION_A, &started[0], "step_completed");
    if to != IssueStep::Reanalysis {
        let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
        issue.enter(IssueState::Step(to));
    }
    ledger
}

/// [`at_step`] with the step `to` dispatched (for `counter_review`, to the verifier
/// `(codex, agent-9)`); the event of the dispatch.
pub(crate) fn dispatched(
    to: IssueStep,
    tier: RiskTier,
    limits: &[(LimitKey, u64)],
) -> (Ledger, Event<EventPayload>) {
    let mut ledger = at_step(to, tier, limits);
    let verifier = (to == IssueStep::CounterReview).then_some(("codex", "agent-9"));
    let input = step(&mut ledger, to, verifier);
    let started = accepted(&mut ledger, &input).remove(0);
    (ledger, started)
}

/// The items of `items`, `(phase, kind, target)`, defined for the issue, open.
pub(crate) fn define(ledger: &mut Ledger, items: &[(&str, &str, Value)]) {
    let first = ledger.state.issues[&number(ISSUE)].items.len();
    let defined: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, (phase, kind, target))| {
            let mut item = json!({"id": format!("C{}", first + i + 1), "phase": phase,
                "kind": kind});
            if let (Some(item), Some(target)) = (item.as_object_mut(), target.as_object()) {
                for (key, value) in target {
                    item.insert(key.clone(), value.clone());
                }
            }
            item
        })
        .collect();
    ledger.push(
        "checklist_items_defined",
        Some(ISSUE),
        Some(SESSION_A),
        None,
        &json!({"items": defined}),
    );
}

/// The target of a `test` item covering `units`.
fn test_target(units: &[&str]) -> Value {
    json!({"test": {"file": "tests/entries.rs", "name": "records_an_entry"}, "covers": units})
}

/// The errors of the `result_rejected` among `events`, as `(code, reason, pointer)`.
pub(crate) fn rejected(events: &[Event<EventPayload>]) -> Vec<(String, String, String)> {
    let Some(found) = events.iter().find(|e| e.kind.id() == "result_rejected") else {
        panic!("no result_rejected in {:?}", kinds(events));
    };
    let found = payload(found);
    found["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let text = |member: &str| e[member].as_str().unwrap_or_default().to_owned();
            (text("code"), text("reason"), text("pointer"))
        })
        .collect()
}

/// The first error of the `result_rejected` among `events`, whole.
pub(crate) fn first_error(events: &[Event<EventPayload>]) -> Value {
    let found = events
        .iter()
        .find(|e| e.kind.id() == "result_rejected")
        .map(payload)
        .unwrap();
    found["errors"][0].clone()
}

#[test]
fn ac1_each_result_of_an_executor_step_selects_exactly_its_row() {
    // AC1, R55: a completed result of a step and a question of any executor step select one row
    // each, its own; the same result refuting an item selects I52 alone (built with I52).
    for (step, row) in [
        (IssueStep::Reanalysis, TransitionId::I6),
        (IssueStep::CounterReview, TransitionId::I7),
        (IssueStep::Checklist, TransitionId::I8),
        (IssueStep::Build, TransitionId::I9),
    ] {
        let (ledger, started) = dispatched(step, RiskTier::Substantial, &[]);
        let objections = (step == IssueStep::CounterReview).then(|| json!([]));
        let done = result(
            &started,
            ResultOutcome::Completed,
            &json!({}),
            objections.clone(),
        );
        assert_eq!(selected(&ledger, &done), [row], "{step:?}");
        let raised = result(
            &started,
            ResultOutcome::QuestionRaised,
            &json!({"question": question("broken_plan", None)}),
            objections,
        );
        assert_eq!(selected(&ledger, &raised), [TransitionId::I27], "{step:?}");
    }
}

#[test]
fn ac98_a_reanalysis_that_declares_and_checks_its_items_moves_to_counter_review() {
    // AC1 (I6), AC98, R92: identifiers from C1 in the order declared, the checks in item order,
    // by the agent of the dispatch.
    let (mut ledger, started) = dispatched(IssueStep::Reanalysis, RiskTier::Substantial, &[]);
    let document = json!({"declared": [
        {"phase": "exploration", "kind": "requirement", "requirement": "SPEC-0003/R1",
         "evidence": evidence("requirement")},
        {"phase": "exploration", "kind": "file", "path": "src/lib.rs",
         "evidence": evidence("file")},
    ]});
    let input = result(&started, ResultOutcome::Completed, &document, None);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_checked",
            "step_completed"
        ]
    );
    let defined = payload(&events[1]);
    assert_eq!(defined["items"][0]["id"], "C1");
    assert_eq!(defined["items"][0]["kind"], "requirement");
    assert_eq!(defined["items"][1]["id"], "C2");
    assert_eq!(defined["items"][1]["phase"], "exploration");
    let checked = payload(&events[2]);
    assert_eq!(checked["item"], "C1");
    assert_eq!(checked["step"], "reanalysis");
    assert_eq!(
        checked["by"],
        json!({"executor": "claude", "holder": "agent-1"})
    );
    assert_eq!(payload(&events[3])["item"], "C2");
    // The agent's input is recorded with its actor, the decision of the step by the engine.
    assert_eq!(events[1].actor.id.as_str(), "agent-1");
    assert_eq!(payload(&events[4])["outcome"], "completed");
    assert_eq!(payload(&events[4])["skipped"], json!([]));
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::CounterReview)
    );
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.items.len(), 2);
    assert!(issue.items.iter().all(|i| i.state == ItemState::Checked));
    assert!(issue.stage.dispatch().is_none());
}

#[test]
fn ac98_an_item_of_exploration_declared_without_its_check_is_rejected() {
    // AC98, AC126: `missing` at the pointer of the item; the issue stays and one retry counts.
    let (mut ledger, started) = dispatched(IssueStep::Reanalysis, RiskTier::Substantial, &[]);
    let document = json!({"declared": [
        {"phase": "exploration", "kind": "requirement", "requirement": "SPEC-0003/R1",
         "evidence": evidence("requirement")},
        {"phase": "exploration", "kind": "file", "path": "src/lib.rs"},
    ]});
    let input = result(&started, ResultOutcome::Completed, &document, None);
    assert_eq!(selected(&ledger, &input), [TransitionId::I6]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["executor_call_recorded", "result_rejected"]
    );
    // The guards of the prefix first, then those of the row (R6, level 2): the item is invalid
    // and, as a consequence, the phase is left unchecked.
    assert_eq!(
        rejected(&events),
        [
            (
                "checklist_item_invalid".to_owned(),
                "missing".to_owned(),
                "/declared/1".to_owned()
            ),
            (
                "checklist_items_unchecked".to_owned(),
                "missing".to_owned(),
                String::new()
            ),
        ]
    );
    assert_eq!(payload(&events[1])["errors"][1]["expected"], json!(["C2"]));
    assert_eq!(
        issue_state(&ledger),
        IssueState::Step(IssueStep::Reanalysis)
    );
    assert_eq!(ledger.state.issues[&number(ISSUE)].retries, 1);
    assert_eq!(ledger.state.issues[&number(ISSUE)].items.len(), 0);
}

#[test]
fn ac102_a_small_tier_skips_counter_review_after_reanalysis() {
    // AC27, AC102, R25: the skip is recorded in `step_completed`; R72 applies to `review` only,
    // so a checked `requirement` item does not prevent it.
    let (mut ledger, started) = dispatched(IssueStep::Reanalysis, RiskTier::Small, &[]);
    let document = json!({"declared": [
        {"phase": "exploration", "kind": "requirement", "requirement": "SPEC-0003/R1",
         "evidence": evidence("requirement")},
    ]});
    let input = result(&started, ResultOutcome::Completed, &document, None);
    let events = accepted(&mut ledger, &input);
    let completed = payload(events.last().unwrap());
    assert_eq!(completed["skipped"], json!(["counter_review"]));
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Checklist));
}

#[test]
fn ac110_the_rulings_follow_the_call_in_order_and_precede_the_checklist_events() {
    // AC110, AC126, R80, R92, R94: a result of `build` with the rulings K1 and K2 that marks C1
    // checked and declares one `test` item with its evidence: the definition, then the checks by
    // identifier, then `step_completed`.
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    define(
        &mut ledger,
        &[(
            "development",
            "test",
            test_target(&["SPEC-0001/R2/AC1", "SPEC-0003/R1/AC1"]),
        )],
    );
    let mut declared = test_target(&["SPEC-0003/R1/AC1"]);
    declared["phase"] = json!("development");
    declared["kind"] = json!("test");
    declared["evidence"] = evidence("test");
    let document = json!({
        "rulings": [ruling("K1"), ruling("K2")],
        "marks": [{"item": "C1", "mark": "checked", "evidence": evidence("test")}],
        "declared": [declared],
    });
    let input = result(&started, ResultOutcome::Completed, &document, None);
    assert_eq!(selected(&ledger, &input), [TransitionId::I9]);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "ruling_recorded",
            "checklist_items_defined",
            "checklist_item_checked",
            "checklist_item_checked",
            "step_completed"
        ]
    );
    assert_eq!(payload(&events[1])["decision"], "K1");
    assert_eq!(payload(&events[2])["decision"], "K2");
    assert_eq!(payload(&events[2])["cost_if_wrong"], "One turn.");
    assert_eq!(payload(&events[3])["items"][0]["id"], "C2");
    assert_eq!(payload(&events[4])["item"], "C1");
    assert_eq!(payload(&events[5])["item"], "C2");
    assert_eq!(payload(&events[5])["step"], "build");
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Verify));
}

#[test]
fn ac98_a_build_that_leaves_an_item_of_development_unchecked_is_rejected() {
    // AC98, R69: `checklist_items_unchecked` with the items left in `expected`.
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    define(
        &mut ledger,
        &[
            (
                "development",
                "test",
                test_target(&["SPEC-0001/R2/AC1", "SPEC-0003/R1/AC1"]),
            ),
            ("development", "file", json!({"path": "src/entries.rs"})),
        ],
    );
    let document =
        json!({"marks": [{"item": "C1", "mark": "checked", "evidence": evidence("test")}]});
    let input = result(&started, ResultOutcome::Completed, &document, None);
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        ["executor_call_recorded", "result_rejected"]
    );
    let error = first_error(&events);
    assert_eq!(error["code"], "checklist_items_unchecked");
    assert_eq!(error["expected"], json!(["C2"]));
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Build));
}

#[test]
fn ac126_evidence_of_another_form_and_the_bound_of_the_items_are_refused() {
    // AC126, R92: a mark whose evidence is not of the form of its item; declarations beyond
    // ISSUE_ITEMS_MAX, the derived items of `review` not counted.
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    define(
        &mut ledger,
        &[(
            "development",
            "test",
            test_target(&["SPEC-0001/R2/AC1", "SPEC-0003/R1/AC1"]),
        )],
    );
    let document =
        json!({"marks": [{"item": "C1", "mark": "checked", "evidence": evidence("file")}]});
    let input = result(&started, ResultOutcome::Completed, &document, None);
    let events = decide(&ledger.state, &input, &at()).events;
    let error = first_error(&events);
    assert_eq!(error["code"], "checklist_item_invalid");
    assert_eq!(error["reason"], "enum");
    assert_eq!(error["pointer"], "/marks/0/evidence/form");
    assert_eq!(error["expected"], json!(["red_commit"]));
    // 1,023 items declared by agents and one derived for `review`: one more reaches the bound,
    // two exceed it.
    let issue = ledger.state.issues.get_mut(&number(ISSUE)).unwrap();
    let item = |phase| ItemView {
        phase,
        kind: wayloop_schemas::state::EvidenceKind::File,
        state: ItemState::Checked,
        checked_by: None,
        checked_at: None,
    };
    issue.items = vec![item(wayloop_schemas::state::CyclePhase::Development); 1_023];
    issue
        .items
        .push(item(wayloop_schemas::state::CyclePhase::Review));
    let target = issue.item_targets.first().cloned().unwrap();
    issue.item_targets = vec![target; issue.items.len()];
    let file = json!({"phase": "development", "kind": "file", "path": "src/a.rs",
        "evidence": evidence("file")});
    let one = result(
        &started,
        ResultOutcome::Completed,
        &json!({"declared": [file]}),
        None,
    );
    assert_eq!(selected(&ledger, &one), [TransitionId::I9]);
    let two = result(
        &started,
        ResultOutcome::Completed,
        &json!({"declared": [file, file]}),
        None,
    );
    let events = decide(&ledger.state, &two, &at()).events;
    let error = first_error(&events);
    assert_eq!(error["code"], "checklist_item_invalid");
    assert_eq!(error["reason"], "length");
    assert_eq!(error["pointer"], "/declared");
    assert_eq!(error["found"], 1_025);
}

#[test]
fn ac118_the_entries_that_section_checklists_does_not_admit_name_their_reason() {
    // AC118: a phase the step may not declare (`enum`, the phases it may declare in
    // `expected`), an item of `analysis_and_planning` not checked (`missing`), and a mark on an
    // item that is not due (`state`).
    let (ledger, started) = dispatched(IssueStep::CounterReview, RiskTier::Substantial, &[]);
    let declare = |items: Value| {
        let input = result(
            &started,
            ResultOutcome::Completed,
            &json!({"declared": items}),
            Some(json!([])),
        );
        first_error(&decide(&ledger.state, &input, &at()).events)
    };
    let development = declare(json!([{"phase": "development", "kind": "file",
        "path": "src/a.rs"}]));
    assert_eq!(development["code"], "checklist_item_invalid");
    assert_eq!(development["reason"], "enum");
    assert_eq!(development["pointer"], "/declared/0/phase");
    assert_eq!(development["expected"], json!(["analysis_and_planning"]));
    let unchecked = declare(json!([{"phase": "analysis_and_planning", "kind": "file",
        "path": "src/a.rs"}]));
    assert_eq!(unchecked["reason"], "missing");
    assert_eq!(unchecked["pointer"], "/declared/0");
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    define(
        &mut ledger,
        &[(
            "development",
            "test",
            test_target(&["SPEC-0001/R2/AC1", "SPEC-0003/R1/AC1"]),
        )],
    );
    let confirm = result(
        &started,
        ResultOutcome::Completed,
        &json!({"marks": [{"item": "C1", "mark": "confirmed"}]}),
        None,
    );
    let error = first_error(&decide(&ledger.state, &confirm, &at()).events);
    assert_eq!(error["code"], "checklist_item_invalid");
    assert_eq!(error["reason"], "state");
    assert_eq!(error["pointer"], "/marks/0/item");
    let unknown = result(
        &started,
        ResultOutcome::Completed,
        &json!({"marks": [{"item": "C9", "mark": "checked", "evidence": evidence("test")}]}),
        None,
    );
    let error = first_error(&decide(&ledger.state, &unknown, &at()).events);
    assert_eq!(error["reason"], "state");
    assert_eq!(error["pointer"], "/marks/0/item");
}

/// The ledger at `checklist` with the task citing also SPEC-0003/R4, which has no planned unit.
fn checklist_with_a_bare_requirement() -> (Ledger, Event<EventPayload>) {
    let (mut ledger, started) = dispatched(IssueStep::Checklist, RiskTier::Substantial, &[]);
    let task = ledger
        .state
        .plan
        .items
        .get_mut("TASK-0001")
        .and_then(|t| t.specification.as_mut())
        .and_then(|cited| cited.first_mut())
        .unwrap();
    task.requirements
        .push(wayloop_schemas::value::RequirementId::new("R4"));
    (ledger, started)
}

#[test]
fn ac129_a_checklist_completes_only_when_it_covers_the_task() {
    // AC26 (its checklist clause), AC129, R24, R97: the units in no `covers`, then the cited
    // requirements without acceptance criteria that no `requirement` item of `development`
    // targets.
    let (mut ledger, started) = checklist_with_a_bare_requirement();
    let mut first = test_target(&["SPEC-0003/R1/AC1"]);
    first["phase"] = json!("development");
    first["kind"] = json!("test");
    let partial = result(
        &started,
        ResultOutcome::Completed,
        &json!({"declared": [first]}),
        None,
    );
    let events = decide(&ledger.state, &partial, &at()).events;
    let error = first_error(&events);
    assert_eq!(error["code"], "checklist_incomplete");
    assert_eq!(error["reason"], "missing");
    assert_eq!(
        error["expected"],
        json!(["SPEC-0001/R2/AC1", "SPEC-0003/R4"])
    );
    let mut second = test_target(&["SPEC-0001/R2/AC1"]);
    second["phase"] = json!("development");
    second["kind"] = json!("test");
    let requirement = json!({"phase": "development", "kind": "requirement",
        "requirement": "SPEC-0003/R4"});
    let complete = result(
        &started,
        ResultOutcome::Completed,
        &json!({"declared": [first, second, requirement]}),
        None,
    );
    assert_eq!(selected(&ledger, &complete), [TransitionId::I8]);
    let events = accepted(&mut ledger, &complete);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "checklist_items_defined",
            "step_completed"
        ]
    );
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Build));
}

#[test]
fn ac118_ac129_a_target_the_task_or_the_policy_does_not_admit_is_refused_with_requires() {
    // AC118, AC129, section Checklists, Targets; R97.
    let (ledger, started) = checklist_with_a_bare_requirement();
    let declare = |item: Value| {
        let input = result(
            &started,
            ResultOutcome::Completed,
            &json!({"declared": [item]}),
            None,
        );
        first_error(&decide(&ledger.state, &input, &at()).events)
    };
    let mut foreign = test_target(&["SPEC-0003/R1/AC1", "SPEC-0009/R1/AC1"]);
    foreign["phase"] = json!("development");
    foreign["kind"] = json!("test");
    let error = declare(foreign);
    assert_eq!(error["code"], "checklist_item_invalid");
    assert_eq!(error["reason"], "requires");
    assert_eq!(error["pointer"], "/declared/0/covers/1");
    let error = declare(json!({"phase": "development", "kind": "command", "check": "docs"}));
    assert_eq!(error["reason"], "requires");
    assert_eq!(error["pointer"], "/declared/0/check");
    let error = declare(json!({"phase": "development", "kind": "requirement",
        "requirement": "SPEC-0009/R1"}));
    assert_eq!(error["reason"], "requires");
    assert_eq!(error["pointer"], "/declared/0/requirement");
}

#[test]
fn ac130_a_counter_review_completes_with_every_objection_ruled() {
    // AC1 (I7), AC130, R24, R80, R94: the rulings of the result, then those of the objections.
    let (mut ledger, started) = dispatched(IssueStep::CounterReview, RiskTier::Substantial, &[]);
    let objections = json!([
        {"text": "The store is not named.", "ruling": ruling("K2")},
        {"text": "The order is not stated.", "ruling": ruling("K3")},
    ]);
    let input = result(
        &started,
        ResultOutcome::Completed,
        &json!({"rulings": [ruling("K1")]}),
        Some(objections),
    );
    let events = accepted(&mut ledger, &input);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "ruling_recorded",
            "ruling_recorded",
            "step_completed"
        ]
    );
    let decisions: Vec<Value> = events[1..4]
        .iter()
        .map(|e| payload(e)["decision"].clone())
        .collect();
    assert_eq!(decisions, [json!("K1"), json!("K2"), json!("K3")]);
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Checklist));
}

#[test]
fn ac130_an_objection_without_a_ruling_stands_only_with_a_question() {
    // AC26 (its counter-review clause), AC130, R24: `objection_unruled` with the objection in
    // `pointers`; with the outcome `question_raised`, the gate of I27 opens.
    let (mut ledger, started) = dispatched(IssueStep::CounterReview, RiskTier::Substantial, &[]);
    let objections = json!([
        {"text": "The store is not named.", "ruling": ruling("K2")},
        {"text": "The order is not stated."},
    ]);
    let completed = result(
        &started,
        ResultOutcome::Completed,
        &json!({}),
        Some(objections.clone()),
    );
    let error = first_error(&decide(&ledger.state, &completed, &at()).events);
    assert_eq!(error["code"], "objection_unruled");
    assert_eq!(error["reason"], "missing");
    assert_eq!(error["pointer"], "/objections");
    // The objections without a ruling are in `pointers` of the error of `result_rejected`
    // (#48, decided by the maintainer on 2026-12-22): the event records them, reads back with
    // them, and `apply` keeps the event as it is.
    assert_eq!(error["pointers"], json!(["/objections/1"]));
    let mut rejecting = ledger.clone();
    let events = accepted(&mut rejecting, &completed);
    let recorded = events
        .iter()
        .find(|e| e.kind.id() == "result_rejected")
        .unwrap();
    let read = EventPayload::read(&serde_json::to_value(recorded).unwrap()).unwrap();
    assert_eq!(&read, recorded);
    assert_eq!(
        payload(&read)["errors"][0]["pointers"],
        json!(["/objections/1"])
    );
    assert_eq!(rejecting.events.last(), Some(recorded));
    assert_eq!(rejecting.state.issues[&number(ISSUE)].retries, 1);
    let raised = result(
        &started,
        ResultOutcome::QuestionRaised,
        &json!({"question": question("broken_plan", None)}),
        Some(objections),
    );
    assert_eq!(selected(&ledger, &raised), [TransitionId::I27]);
    let events = accepted(&mut ledger, &raised);
    assert_eq!(
        kinds(&events),
        [
            "executor_call_recorded",
            "ruling_recorded",
            "step_completed",
            "gate_opened",
            "issue_blocked"
        ]
    );
    assert_eq!(payload(&events[2])["outcome"], "question_raised");
    assert_eq!(payload(&events[3])["question"]["category"], "broken_plan");
    assert_eq!(payload(&events[4])["gate"], json!(events[3].hash));
    // Same state, held by the question, the dispatch closed.
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.state(), IssueState::Step(IssueStep::CounterReview));
    assert!(issue.holds.keys().any(|(r, _)| *r == HoldReason::Question));
    assert!(issue.stage.dispatch().is_none());
}

#[test]
fn ac113_a_question_of_an_agent_is_bounded_by_its_redo_turns_and_its_count() {
    // AC113, R83: below the threshold, at the threshold, at the limit of the count, and a
    // category that neither binds.
    let limits = [
        (LimitKey::QuestionMinRedoTurns, 3),
        (LimitKey::QuestionsPerIssue, 2),
    ];
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &limits);
    let raise = |q: Value| {
        result(
            &started,
            ResultOutcome::QuestionRaised,
            &json!({"question": q}),
            None,
        )
    };
    let below = raise(question("decision", Some(2)));
    let error = first_error(&decide(&ledger.state, &below, &at()).events);
    assert_eq!(error["code"], "question_below_threshold");
    assert_eq!(error["reason"], "range");
    assert_eq!(error["pointer"], "/question/redo_turns");
    assert_eq!(error["found"], 2);
    let at_threshold = raise(question("decision", Some(3)));
    let events = decide(&ledger.state, &at_threshold, &at()).events;
    let opened = events
        .iter()
        .find(|e| e.kind.id() == "gate_opened")
        .unwrap();
    assert_eq!(payload(opened)["question"]["redo_turns"], 3);
    // Two questions of those categories recorded: the third is refused, and a question of
    // another category is opened whatever the count.
    ledger
        .state
        .issues
        .get_mut(&number(ISSUE))
        .unwrap()
        .agent_questions = 2;
    let third = raise(question("methodology_choice", Some(5)));
    let error = first_error(&decide(&ledger.state, &third, &at()).events);
    assert_eq!(error["code"], "question_limit");
    assert_eq!(error["pointer"], "/question/category");
    assert_eq!(error["found"], 2);
    let other = raise(question("security_sensitive_action", None));
    let events = accepted(&mut ledger, &other);
    assert!(kinds(&events).contains(&"gate_opened"));
    assert_eq!(ledger.state.issues[&number(ISSUE)].agent_questions, 2);
}

#[test]
fn i27_a_question_without_its_options_or_its_recommendation_is_invalid() {
    // I27, SPEC-0007 R1, section Errors: the missing members in `expected`.
    let (ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    let free = json!({"category": "broken_plan", "text": "The plan cites a removed file.",
        "options": []});
    let input = result(
        &started,
        ResultOutcome::QuestionRaised,
        &json!({"question": free}),
        None,
    );
    let error = first_error(&decide(&ledger.state, &input, &at()).events);
    assert_eq!(error["code"], "question_invalid");
    assert_eq!(error["pointer"], "/question");
    assert_eq!(error["expected"], json!(["options", "recommendation"]));
}

#[test]
fn ac113_a_question_counts_in_agent_questions_and_holds_the_issue() {
    // I27, R83: a question of a counted category adds one to `agent_questions`.
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    let input = result(
        &started,
        ResultOutcome::QuestionRaised,
        &json!({"question": question("decision", Some(4))}),
        None,
    );
    accepted(&mut ledger, &input);
    let issue = &ledger.state.issues[&number(ISSUE)];
    assert_eq!(issue.agent_questions, 1);
    assert_eq!(issue.state(), IssueState::Step(IssueStep::Build));
}

#[test]
fn r95_the_question_follows_the_outcome_of_the_frame() {
    // R95: required with `question_raised` (`requires`), refused with any other (`conflict`),
    // under `result_schema` alone.
    let (ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    let missing = result(&started, ResultOutcome::QuestionRaised, &json!({}), None);
    let events = decide(&ledger.state, &missing, &at()).events;
    assert_eq!(
        rejected(&events),
        [(
            "result_schema".to_owned(),
            "requires".to_owned(),
            "/question".to_owned()
        )]
    );
    let extra = result(
        &started,
        ResultOutcome::Completed,
        &json!({"question": question("broken_plan", None)}),
        None,
    );
    let events = decide(&ledger.state, &extra, &at()).events;
    assert_eq!(
        rejected(&events),
        [(
            "result_schema".to_owned(),
            "conflict".to_owned(),
            "/question".to_owned()
        )]
    );
}

#[test]
fn ac114_ac127_a_result_of_another_context_is_rejected_with_context_not_fresh() {
    // AC114, AC127, R84, R93: the context of the dispatch is decided by its row; another context
    // is rejected at `/context` and counts one retry.
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    let other = DispatchRef::new(Sha256::from_digest(&[3; 32]));
    let dispatch = dispatch_of(&started);
    let stale_context = result_of(
        dispatch.clone(),
        InputName::StepResult,
        reported(&other, ResultOutcome::Completed, &json!({}), None),
        Some(call("build")),
    );
    let events = accepted(&mut ledger, &stale_context);
    assert_eq!(
        rejected(&events),
        [(
            "context_not_fresh".to_owned(),
            "conflict".to_owned(),
            "/context".to_owned()
        )]
    );
    assert_eq!(ledger.state.issues[&number(ISSUE)].retries, 1);
    let again = step(&mut ledger, IssueStep::Build, None);
    let started = accepted(&mut ledger, &again).remove(0);
    let fresh = result(&started, ResultOutcome::Completed, &json!({}), None);
    assert_eq!(selected(&ledger, &fresh), [TransitionId::I9]);
    accepted(&mut ledger, &fresh);
    assert_eq!(issue_state(&ledger), IssueState::Step(IssueStep::Verify));
}

#[test]
fn r4_a_result_whose_form_does_not_match_its_step_is_an_internal_error() {
    // A result of `claim` at another step, and objections at a step other than
    // `counter_review`: defects of the runtime, never a rejection of the agent.
    let (ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    let dispatch = dispatch_of(&started);
    let checkout = ledger.state.issues[&number(ISSUE)]
        .stage
        .checkout()
        .unwrap()
        .clone();
    let claim_body = Body::Claim {
        branch: checkout.branch,
        worktree: checkout.worktree,
    };
    for body in [
        claim_body,
        reported(
            &dispatch,
            ResultOutcome::Completed,
            &json!({}),
            Some(json!([])),
        ),
    ] {
        let input = result_of(dispatch.clone(), InputName::StepResult, body, None);
        let decision = decide(&ledger.state, &input, &at());
        assert_eq!(decision.events.len(), 0);
        let refusal = serde_json::to_value(&*decision.refusal.unwrap()).unwrap();
        assert_eq!(refusal["errors"][0]["reason"], "internal");
    }
}

/// The dispatch of `review` of the lens `proof` to the verifier `(codex, agent-7)` in `ledger`.
pub(crate) fn review_dispatched(ledger: &mut Ledger) -> Event<EventPayload> {
    let request = super::super::Request {
        step: Some(IssueStep::Review),
        verifier: Some(wayloop_schemas::event::checklist::AgentIdentity {
            executor: wayloop_schemas::value::ExecutorName::new("codex"),
            holder: wayloop_schemas::value::ActorId::new("agent-7"),
        }),
        lens: Some(wayloop_schemas::event::values::Lens::Proof),
        ..super::super::Request::default()
    };
    let input = super::command(ledger, InputName::StepRequested, SESSION_A, request);
    accepted(ledger, &input).remove(0)
}

#[test]
fn r70_a_question_of_review_answers_every_item_due_first() {
    // R70, I27 at `review`: the prefix of every result of an executor step requires an answer to
    // each item due, so a question that leaves one is rejected with
    // `checklist_confirmation_missing` and the items in `expected`.
    let mut ledger = super::steps::at_review(RiskTier::Substantial, &[]);
    define(
        &mut ledger,
        &[(
            "analysis_and_planning",
            "requirement",
            json!({"requirement": "SPEC-0003/R1"}),
        )],
    );
    ledger.push(
        "checklist_item_checked",
        Some(ISSUE),
        Some(SESSION_A),
        None,
        &json!({"item": "C1", "step": "checklist", "evidence": evidence("requirement"),
            "by": {"executor": "claude", "holder": "agent-1"}}),
    );
    let started = review_dispatched(&mut ledger);
    assert_eq!(payload(&started)["items_due"], json!(["C1"]));
    let raised = result(
        &started,
        ResultOutcome::QuestionRaised,
        &json!({"question": question("broken_plan", None)}),
        None,
    );
    assert_eq!(selected(&ledger, &raised), [TransitionId::I27]);
    let error = first_error(&decide(&ledger.state, &raised, &at()).events);
    assert_eq!(error["code"], "checklist_confirmation_missing");
    assert_eq!(error["pointer"], "/marks");
    assert_eq!(error["expected"], json!(["C1"]));
}

#[test]
fn r92_a_refutation_without_the_agent_of_its_dispatch_is_an_internal_error() {
    // R92: `checklist_item_refuted` names the agent that refutes; a dispatch of an executor step
    // always has one, so a refutation without it is a defect of the engine, never an event left
    // out in silence.
    let (mut ledger, started) = dispatched(IssueStep::Build, RiskTier::Substantial, &[]);
    define(
        &mut ledger,
        &[("development", "test", test_target(&["SPEC-0001/R2/AC1"]))],
    );
    let refuting = Reported {
        outcome: ResultOutcome::Completed,
        report: report(
            &dispatch_of(&started),
            &json!({"marks": [{"item": "C1", "mark": "refuted", "reason": "The test is empty."}]}),
        ),
        objections: None,
    };
    let issue = &ledger.state.issues[&number(ISSUE)];
    let events =
        super::super::super::report::checklist_events(issue, IssueStep::Build, None, &refuting);
    let report = serde_json::to_value(&*events.unwrap_err()).unwrap();
    assert_eq!(report["errors"][0]["reason"], "internal");
}
